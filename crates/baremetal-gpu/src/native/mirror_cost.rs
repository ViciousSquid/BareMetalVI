//! `BAREMETAL_TRACE_MIRROR_COST=1` (#537): where `NativeHost::remirror_tables` spends its time,
//! from inside the process (a sampler must not be attached to a game run). One table check in
//! [`EVERY`], picked at random, is timed in pieces: the pass that reads its records and compares
//! them with the stamps (the finding, which a dirty-slot index would replace), the classifying of
//! each changed record, each mirror of a changed entry by what the entry turned out to be, and
//! what is left of the check (the work a table costs whatever it holds). The frame log prints,
//! for each kind, the pieces a frame (the sampled count times [`EVERY`]), the mean time of one,
//! and the time a frame that makes.
//!
//! The clock reads are in the times. Their cost is measured once, at the first use, and taken off
//! each timed piece. Only sampled checks read the clock, so the run itself slows by about a
//! sixteenth of the trace's own cost; `BAREMETAL_TRACE_FRAME_TIME` adds counters to every mirror
//! and is best left off beside this. Off, the cost is one read of the switch a table.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

/// One table check in this many is timed.
pub(crate) const EVERY: u64 = 16;

/// What a timed piece was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A table skipped as clean (checked earlier in the submission, nothing moved): the whole call.
    Clean,
    /// A table's records read and compared with their stamps, less the classifying: the finding.
    /// Counted in tables and in entries.
    Compare,
    /// One changed record classified (its view looked up and decoded for the quick path).
    Classify,
    /// What is left of a table's check: its span, the clean-table note, the borrows, the trace's
    /// own calls.
    Table,
    /// The quick path: a plain buffer view one pool mapping holds.
    QuickBuffer,
    /// The quick path: a record that is no view.
    QuickNothing,
    /// The general path, replayed from the mirror cache.
    Replay,
    /// The general path, decoded: a typed buffer view.
    Typed,
    /// The general path, decoded: a buffer view the quick path left (a span, a wrap, unmapped).
    Buffer,
    /// The general path, decoded: the null buffer view.
    Null,
    /// The general path, decoded: a texture view.
    Image,
    /// The general path: anything else (a sampler, a view that decodes to nothing).
    Other,
    /// A mirror that failed.
    Failed,
}

impl Kind {
    const ALL: [Kind; 13] = [
        Kind::Clean,
        Kind::Compare,
        Kind::Classify,
        Kind::Table,
        Kind::QuickBuffer,
        Kind::QuickNothing,
        Kind::Replay,
        Kind::Typed,
        Kind::Buffer,
        Kind::Null,
        Kind::Image,
        Kind::Other,
        Kind::Failed,
    ];

    #[cfg(any(target_os = "macos", test))]
    fn name(self) -> &'static str {
        match self {
            Kind::Clean => "clean",
            Kind::Compare => "compare",
            Kind::Classify => "classify",
            Kind::Table => "table",
            Kind::QuickBuffer => "quick_buffer",
            Kind::QuickNothing => "quick_nothing",
            Kind::Replay => "replay",
            Kind::Typed => "typed",
            Kind::Buffer => "buffer",
            Kind::Null => "null",
            Kind::Image => "image",
            Kind::Other => "other",
            Kind::Failed => "failed",
        }
    }
}

const KINDS: usize = Kind::ALL.len();

/// Sampled pieces since the last log line: how many, and their nanoseconds (clock cost taken off).
static COUNT: [AtomicU64; KINDS] = [const { AtomicU64::new(0) }; KINDS];
static NANOS: [AtomicU64; KINDS] = [const { AtomicU64::new(0) }; KINDS];
/// Entries the sampled `Compare` pieces checked, and every table check seen (sampled or not).
static COMPARED: AtomicU64 = AtomicU64::new(0);
static TABLES: AtomicU64 = AtomicU64::new(0);
/// Whether the general mirror in progress was replayed from the cache (`note_replayed`).
static REPLAYED: AtomicU64 = AtomicU64::new(0);

pub(crate) fn on() -> bool {
    #[cfg(test)]
    if FORCED.with(|f| f.get()) {
        return true;
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("BAREMETAL_TRACE_MIRROR_COST").is_some())
}

/// What one clock read costs, in nanoseconds: the mean over many in a row (the clock's own step
/// is coarser than a read, so no single gap says it).
fn clock_cost() -> u64 {
    static COST: OnceLock<u64> = OnceLock::new();
    *COST.get_or_init(|| {
        const READS: u32 = 4096;
        let start = Instant::now();
        for _ in 0..READS {
            std::hint::black_box(Instant::now());
        }
        (start.elapsed().as_nanos() / u128::from(READS)) as u64
    })
}

/// Whether to time the table check that starts now: `None` when the trace is off or this check
/// is not sampled, else its start.
#[inline]
pub(crate) fn table() -> Option<Instant> {
    if !on() {
        return None;
    }
    // A xorshift, not a counter: a title's draws repeat in patterns a fixed stride could follow.
    static SEED: AtomicU64 = AtomicU64::new(0x9e37_79b9_7f4a_7c15);
    let mut x = SEED.load(Relaxed);
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    SEED.store(x, Relaxed);
    TABLES.fetch_add(1, Relaxed);
    let sampled = x.is_multiple_of(EVERY);
    #[cfg(test)]
    let sampled = sampled || FORCED.with(|f| f.get());
    sampled.then(|| {
        clock_cost();
        Instant::now()
    })
}

/// A timed piece of `kind` from `start` to `end`, less the `nested` other pieces timed inside it,
/// which took `inside` nanoseconds (each measured from the clock read before it to the one
/// after). The clock's cost is taken off: one read for the piece, and one for each nested piece
/// (the part of its first read that falls before its own start).
pub(crate) fn piece(kind: Kind, start: Instant, end: Instant, inside: u64, nested: u64) {
    let nanos = end.duration_since(start).as_nanos() as u64;
    add(
        kind,
        nanos
            .saturating_sub(inside)
            .saturating_sub(clock_cost() * (1 + nested)),
    );
}

/// [`piece`] for a table's compare pass over `entries` entries.
pub(crate) fn compared(start: Instant, end: Instant, inside: u64, nested: u64, entries: u64) {
    piece(Kind::Compare, start, end, inside, nested);
    COMPARED.fetch_add(entries, Relaxed);
}

fn add(kind: Kind, nanos: u64) {
    COUNT[kind as usize].fetch_add(1, Relaxed);
    NANOS[kind as usize].fetch_add(nanos, Relaxed);
}

/// The general mirror in progress was served from the mirror cache.
#[inline]
pub(crate) fn note_replayed() {
    if on() {
        REPLAYED.store(1, Relaxed);
    }
}

/// Whether a general mirror since the last call was replayed from the cache.
pub(crate) fn take_replayed() -> bool {
    REPLAYED.swap(0, Relaxed) != 0
}

/// The counts since the last call as the frame log's line, over `frames` frames.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn summary(frames: u64) -> String {
    let frames = frames.max(1) as f64;
    let mut total = 0.0;
    let mut parts = Vec::new();
    for kind in Kind::ALL {
        let (n, nanos) = (
            COUNT[kind as usize].swap(0, Relaxed),
            NANOS[kind as usize].swap(0, Relaxed),
        );
        if n == 0 {
            continue;
        }
        let a_frame = (n * EVERY) as f64 / frames;
        let ms = (nanos * EVERY) as f64 / 1e6 / frames;
        total += ms;
        let mean = nanos as f64 / n as f64;
        if kind == Kind::Compare {
            let entries = COMPARED.swap(0, Relaxed);
            parts.push(format!(
                "compare={a_frame:.0}x{mean:.0}ns={ms:.2}ms compared={:.0} compare_entry_ns={:.1}",
                (entries * EVERY) as f64 / frames,
                nanos as f64 / entries.max(1) as f64,
            ));
        } else {
            parts.push(format!(
                "{}={a_frame:.0}x{mean:.0}ns={ms:.2}ms",
                kind.name()
            ));
        }
    }
    let tables = TABLES.swap(0, Relaxed) as f64 / frames;
    format!(
        "a frame, from one table check in {EVERY}: tables={tables:.0} total={total:.2}ms clock_ns={} {}",
        clock_cost(),
        parts.join(" ")
    )
}

/// Logs the sampled costs since the last call (from the frame log, at `frame`) and starts again.
#[cfg(target_os = "macos")]
pub(crate) fn log(frame: u64) {
    if !on() {
        return;
    }
    static LAST: AtomicU64 = AtomicU64::new(0);
    let frames = frame.saturating_sub(LAST.swap(frame, Relaxed));
    tracing::info!(frame, "descriptor mirror cost: {}", summary(frames));
}

#[cfg(test)]
thread_local! {
    /// [`capture`] is running on this thread: the trace is on and every table check is timed.
    static FORCED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The tests of the counters, one at a time (the counters are the process's).
#[cfg(test)]
static CAPTURING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Runs `f` with the trace on and every table check timed; the line for what it did, as one frame.
#[cfg(all(test, target_os = "macos"))]
pub(crate) fn capture(f: impl FnOnce()) -> String {
    let _one = CAPTURING.lock().unwrap_or_else(|e| e.into_inner());
    summary(1);
    FORCED.with(|c| c.set(true));
    f();
    FORCED.with(|c| c.set(false));
    summary(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The line scales the sampled pieces to a frame and keeps the finding apart from the mirrors.
    #[test]
    fn the_summary_scales_samples_to_a_frame() {
        let _one = CAPTURING.lock().unwrap_or_else(|e| e.into_inner());
        summary(1);
        TABLES.store(640, Relaxed);
        add(Kind::QuickBuffer, 100);
        add(Kind::QuickBuffer, 300);
        add(Kind::Compare, 160);
        COMPARED.store(16, Relaxed);
        let line = summary(2);
        // Two quick mirrors sampled over two frames: 16 a frame, 200 ns each, 0.0032 ms a frame.
        assert!(line.contains("tables=320 "), "{line}");
        assert!(line.contains("quick_buffer=16x200ns=0.00ms"), "{line}");
        assert!(
            line.contains("compare=8x160ns=0.00ms compared=128 compare_entry_ns=10.0"),
            "{line}"
        );
        assert!(!line.contains("replay="), "{line}");
        // Taken: the next line starts from nothing.
        assert!(!summary(1).contains("quick_buffer"));
    }
}
