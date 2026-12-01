//! `BAREMETAL_TRACE_MIRROR_COST=1` (#537): where `NativeHost::remirror_tables` spends its time,
//! from inside the process (a sampler must not be attached to a game run). One table check in
//! [`EVERY`], picked at random, is timed in pieces: the pass that reads its records and compares
//! them with the stamps (the finding, which a dirty-slot index would replace), the classifying of
//! each changed record, each mirror of a changed entry by what the entry turned out to be, and
//! what is left of the check (the work a table costs whatever it holds). The frame log prints,
//! for each kind, the pieces a frame (the sampled count times [`EVERY`]), the mean time of one,
//! and the time a frame that makes. A second line says why the general path's timed mirrors
//! found no usable snapshot in the mirror cache ([`Why`]), and how often the pool table changed
//! and released pools in a frame.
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
    /// One changed record classified that turned out a plain view of a buffer object (the
    /// resource is looked up for each of its words); the others are under `Classify`.
    ClassifyObject,
    /// The quick path of a plain buffer view in a table whose quick mirrors are timed in four
    /// parts (half of the sampled tables), so that `QuickBuffer` holds no clock reads of theirs.
    QuickBufferSplit,
    /// Part of a quick buffer mirror: released pools forgotten, the pool mapping resolved.
    QuickResolve,
    /// Part of a quick buffer mirror: the entry's old notes dropped, its address and stride
    /// words written, its title range noted.
    QuickNotes,
    /// Part of a quick buffer mirror: the backend's entry written.
    QuickWrite,
    /// Part of a quick buffer mirror: the typed and image notes cleared, the stamp written.
    QuickStamp,
}

impl Kind {
    const ALL: [Kind; 19] = [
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
        Kind::ClassifyObject,
        Kind::QuickBufferSplit,
        Kind::QuickResolve,
        Kind::QuickNotes,
        Kind::QuickWrite,
        Kind::QuickStamp,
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
            Kind::ClassifyObject => "classify_object",
            Kind::QuickBufferSplit => "quick_buffer_split",
            Kind::QuickResolve => "quick_resolve",
            Kind::QuickNotes => "quick_notes",
            Kind::QuickWrite => "quick_write",
            Kind::QuickStamp => "quick_stamp",
        }
    }
}

const KINDS: usize = Kind::ALL.len();

/// What the mirror cache held of a record when a timed general mirror began: why it decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Why {
    /// No snapshot of the record.
    Cold,
    /// A snapshot from an earlier pool-table generation, of a buffer view over title memory
    /// whose own pages are mapped as they were then (the same signature).
    SamePages,
    /// The same, but the mappings under the view did change.
    MovedPages,
    /// A snapshot from an earlier pool-table generation, of a texture view.
    Texture,
    /// A snapshot from an earlier pool-table generation, of anything else.
    OtherMemory,
    /// The pool table is as it was; the view's resource, or any for a view that names none,
    /// changed.
    Resource,
    /// The span buffer the snapshot shows was made again.
    Span,
    /// A usable snapshot: the mirror replays it.
    Hit,
}

impl Why {
    #[cfg(target_os = "macos")]
    const ALL: [Why; 8] = [
        Why::Cold,
        Why::SamePages,
        Why::MovedPages,
        Why::Texture,
        Why::OtherMemory,
        Why::Resource,
        Why::Span,
        Why::Hit,
    ];

    #[cfg(target_os = "macos")]
    fn name(self) -> &'static str {
        match self {
            Why::Cold => "cold",
            Why::SamePages => "same_pages",
            Why::MovedPages => "moved_pages",
            Why::Texture => "texture",
            Why::OtherMemory => "other_memory",
            Why::Resource => "resource",
            Why::Span => "span",
            Why::Hit => "hit",
        }
    }
}

/// The general mirrors of the second line, by what they turned out to be: decoded (a texture
/// view, a typed buffer view, anything else) or replayed from a snapshot of one of those.
#[cfg(target_os = "macos")]
const GROUPS: [&str; 6] = ["image", "typed", "other", "replay_image", "replay_typed", "replay_other"];

/// Sampled general mirrors since the last log line, by group and by [`Why`], and those of each
/// group that were put off (no view made).
static WHYS: [[AtomicU64; 8]; 6] = [const { [const { AtomicU64::new(0) }; 8] }; 6];
static PUT_OFF: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
/// Pool-table generations seen to change at a table check, and calls that found pools released.
static GENERATIONS: AtomicU64 = AtomicU64::new(0);
static RELEASES: AtomicU64 = AtomicU64::new(0);
static LAST_GENERATION: AtomicU64 = AtomicU64::new(0);
/// Whether the table check in progress times its quick buffer mirrors in parts ([`splitting`]).
static SPLIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Quick buffer mirrors of split tables that name a buffer object, and that name none.
static QUICK_OBJECT: AtomicU64 = AtomicU64::new(0);
static QUICK_PLAIN: AtomicU64 = AtomicU64::new(0);
/// Snapshots a pool-table change kept (`BAREMETAL_MIRROR_CACHE_KEEP`) and dropped.
static KEPT: AtomicU64 = AtomicU64::new(0);
static DROPPED: AtomicU64 = AtomicU64::new(0);
/// `BAREMETAL_TRACE_MIRROR_KEEP_CHECK`: replays of kept snapshots decoded again and compared, by
/// kind of snapshot (texture, typed buffer, other), and those that differed.
static CHECKED: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static DIFFERED: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
/// The kind of snapshot (+1) the general mirror in progress replayed after it was kept across a
/// pool-table change; 0: none.
static KEPT_REPLAY: AtomicU64 = AtomicU64::new(0);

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
    // Half of the sampled checks also time the parts of their quick buffer mirrors.
    SPLIT.store(sampled && (x >> 9) & 1 == 0, Relaxed);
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

/// Whether the table check in progress times its quick buffer mirrors in parts.
#[inline]
pub(crate) fn splitting() -> bool {
    on() && SPLIT.load(Relaxed)
}

/// A quick buffer mirror of a split table names a buffer object (`object`) or none.
pub(crate) fn quick_names(object: bool) {
    if object { &QUICK_OBJECT } else { &QUICK_PLAIN }.fetch_add(1, Relaxed);
}

/// A table check runs at pool-table generation `generation`: counts the changes of it.
#[inline]
pub(crate) fn generation(generation: u64) {
    if on() && LAST_GENERATION.swap(generation, Relaxed) != generation {
        GENERATIONS.fetch_add(1, Relaxed);
    }
}

/// A change of the pool table kept `kept` snapshots of the mirror cache and dropped `dropped`.
#[inline]
pub(crate) fn purged(kept: u64, dropped: u64) {
    if on() {
        KEPT.fetch_add(kept, Relaxed);
        DROPPED.fetch_add(dropped, Relaxed);
    }
}

/// The host found pools released since it last looked (it then purges the mirror cache).
#[inline]
pub(crate) fn released() {
    if on() {
        RELEASES.fetch_add(1, Relaxed);
    }
}

/// A timed general mirror that turned out `kind`, with what the cache held of its record before
/// (`why`) and whether it was put off.
pub(crate) fn general(kind: Kind, why: Why, put_off: bool, replayed: Option<usize>) {
    let group = match (kind, replayed) {
        (Kind::Replay, Some(snapshot)) => 3 + snapshot.min(2),
        (Kind::Replay, None) => 5,
        (Kind::Image, _) => 0,
        (Kind::Typed, _) => 1,
        _ => 2,
    };
    WHYS[group][why as usize].fetch_add(1, Relaxed);
    PUT_OFF[group].fetch_add(u64::from(put_off), Relaxed);
}

/// The second line: the general mirrors since the last call by group and why, a frame.
#[cfg(target_os = "macos")]
pub(crate) fn whys(frames: u64) -> String {
    let frames = frames.max(1) as f64;
    let a_frame = |n: u64| (n * EVERY) as f64 / frames;
    let mut parts = vec![format!(
        "generations={:.1} releases={:.2} snapshots_kept={:.0} snapshots_dropped={:.0}",
        GENERATIONS.swap(0, Relaxed) as f64 / frames,
        RELEASES.swap(0, Relaxed) as f64 / frames,
        KEPT.swap(0, Relaxed) as f64 / frames,
        DROPPED.swap(0, Relaxed) as f64 / frames
    )];
    let (object, plain) = (QUICK_OBJECT.swap(0, Relaxed), QUICK_PLAIN.swap(0, Relaxed));
    if object + plain != 0 {
        parts.push(format!("quick_object_share={:.3}", object as f64 / (object + plain) as f64));
    }
    // Every check is counted, not one in sixteen: totals since the last line, not a frame's.
    let names = ["image", "typed", "other"];
    for (kind, name) in names.iter().enumerate() {
        let (checked, differed) = (CHECKED[kind].swap(0, Relaxed), DIFFERED[kind].swap(0, Relaxed));
        if checked != 0 {
            parts.push(format!("kept_checked_{name}={checked} kept_differed_{name}={differed}"));
        }
    }
    for (group, name) in GROUPS.iter().enumerate() {
        let counts: Vec<String> = Why::ALL
            .iter()
            .filter_map(|why| {
                let n = WHYS[group][*why as usize].swap(0, Relaxed);
                (n != 0).then(|| format!("{name}_{}={:.0}", why.name(), a_frame(n)))
            })
            .collect();
        let put_off = PUT_OFF[group].swap(0, Relaxed);
        if !counts.is_empty() {
            parts.push(counts.join(" "));
        }
        if put_off != 0 {
            parts.push(format!("{name}_put_off={:.0}", a_frame(put_off)));
        }
    }
    parts.join(" ")
}

/// The general mirror in progress was served from the mirror cache, from a snapshot of kind
/// `snapshot` (0: a texture view, 1: a typed buffer view, 2: anything else).
#[inline]
pub(crate) fn note_replayed(snapshot: usize) {
    if on() {
        REPLAYED.store(snapshot as u64 + 1, Relaxed);
    }
}

/// The kind of snapshot a general mirror since the last call was replayed from, if one was.
pub(crate) fn take_replayed() -> Option<usize> {
    REPLAYED.swap(0, Relaxed).checked_sub(1).map(|n| n as usize)
}

/// `BAREMETAL_TRACE_MIRROR_KEEP_CHECK=1` (#537, with `BAREMETAL_MIRROR_CACHE_KEEP`): every replay
/// of a snapshot that was kept across a pool-table change is followed by a decode of the same
/// record into the same entry, and what the two left is compared (`NativeHost::mirror_record`).
/// The decode's result stands, so the picture is the dropping host's; the run pays for both.
pub(crate) fn checking_kept() -> bool {
    #[cfg(test)]
    if CHECK_FORCED.with(|f| f.get()) {
        return true;
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("BAREMETAL_TRACE_MIRROR_KEEP_CHECK").is_some())
}

/// The general mirror in progress replayed a snapshot of kind `snapshot` that had been kept.
#[inline]
pub(crate) fn note_kept_replay(snapshot: usize) {
    if checking_kept() {
        KEPT_REPLAY.store(snapshot as u64 + 1, Relaxed);
    }
}

/// The kind of kept snapshot the general mirror just done replayed, if it did.
pub(crate) fn take_kept_replay() -> Option<usize> {
    KEPT_REPLAY.swap(0, Relaxed).checked_sub(1).map(|n| n as usize)
}

/// A kept snapshot of kind `snapshot` was checked against a decode: `same`, or not.
pub(crate) fn kept_checked(snapshot: usize, same: bool) -> (u64, u64) {
    let kind = snapshot.min(2);
    (CHECKED[kind].fetch_add(1, Relaxed) + 1, DIFFERED[kind].fetch_add(u64::from(!same), Relaxed) + u64::from(!same))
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
    tracing::info!(
        frame,
        "descriptor mirror decodes: a frame, general mirrors by what the cache held: {}",
        whys(frames)
    );
}

#[cfg(test)]
thread_local! {
    /// [`capture`] is running on this thread: the trace is on and every table check is timed.
    static FORCED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// A test asked for the kept-snapshot check on this thread ([`check_kept_for_test`]).
    static CHECK_FORCED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Turns the kept-snapshot check on or off for this thread's tests.
#[cfg(test)]
pub(crate) fn check_kept_for_test(on: bool) {
    CHECK_FORCED.with(|f| f.set(on));
}

/// The tests of the counters, one at a time (the counters are the process's).
#[cfg(test)]
static CAPTURING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Runs `f` with the trace on and every table check timed; the line for what it did, as one frame.
#[cfg(all(test, target_os = "macos"))]
pub(crate) fn capture(f: impl FnOnce()) -> String {
    let _one = CAPTURING.lock().unwrap_or_else(|e| e.into_inner());
    summary(1);
    whys(1);
    FORCED.with(|c| c.set(true));
    f();
    FORCED.with(|c| c.set(false));
    format!("{} | {}", summary(1), whys(1))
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
