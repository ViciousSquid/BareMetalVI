//! Microbenchmark for #537: what the candidate dirty-slot structures cost against the record
//! scan the host does today, on a workload shaped like the measured one (ring heap, about 9,400
//! tables of 8 fresh records a frame, 16 entries checked a table, 29 submissions a frame).
//!
//! Synthetic: it has no title, no Metal and no mirror in it. It sizes the *finding* of changed
//! slots only. Build and run (native, then under Rosetta):
//!
//!   rustc -O -C target-cpu=native FINDINGS/bench/dirty_tracking.rs -o <out>/dirty_native
//!   rustc -O --target x86_64-apple-darwin FINDINGS/bench/dirty_tracking.rs -o <out>/dirty_x86
//!
//! Arguments: heap slots (default 2359296); `race` as the first argument runs part 6 alone,
//! five times.
use std::hint::black_box;
use std::sync::atomic::{AtomicPtr, AtomicU64, Ordering, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// The ordering of every mark, clear and bit load: sequentially consistent, or relaxed when built
/// with `--cfg relaxed` (to see what the weaker one loses on arm64; part 6).
const ORD: Ordering = if cfg!(relaxed) { Relaxed } else { Ordering::SeqCst };
const TABLES: usize = 9_400;
const FRESH: usize = 8;
const SPAN: usize = 16;
const SUBMISSIONS: usize = 29;
const FRAMES: usize = 40;

// ---- A: one bit a slot --------------------------------------------------------------------
struct Flat { words: Vec<AtomicU64> }
impl Flat {
    fn new(slots: usize) -> Self { Self { words: (0..slots.div_ceil(64)).map(|_| AtomicU64::new(0)).collect() } }
    fn bytes(&self) -> usize { self.words.len() * 8 }
    #[inline(always)]
    fn mark(&self, i: usize) { self.words[i >> 6].fetch_or(1 << (i & 63), ORD); }
    /// A load first: a repeated write to a marked slot takes no locked instruction. NOT safe as
    /// the mark after a title store: the store may still sit in the writer's store buffer when
    /// the load sees the old bit, while the reader clears the bit and reads the old record (the
    /// store-buffering case, on x86 too). Part 6 shows it losing stores. Safe only where the
    /// thing written before it is itself a locked or sequentially consistent write (the
    /// hierarchy's summary bit, after the leaf's).
    #[inline(always)]
    fn mark_checked(&self, i: usize) {
        let (w, b) = (&self.words[i >> 6], 1u64 << (i & 63));
        if w.load(ORD) & b == 0 { w.fetch_or(b, ORD); }
    }
    /// Sets the bit; whether this call set it.
    #[inline(always)]
    fn mark_new(&self, i: usize) -> bool {
        let b = 1u64 << (i & 63);
        self.words[i >> 6].fetch_or(b, ORD) & b == 0
    }
    #[inline(always)]
    fn clear(&self, i: usize) { self.words[i >> 6].fetch_and(!(1 << (i & 63)), ORD); }
    /// The marked slots of `a..b`, cleared before `f` sees them (so a mark that lands after the
    /// clear is kept for the next call).
    #[inline(always)]
    fn take_range(&self, a: usize, b: usize, mut f: impl FnMut(usize)) {
        let (mut w, last) = (a >> 6, (b - 1) >> 6);
        while w <= last {
            let lo = if w == a >> 6 { a & 63 } else { 0 };
            let hi = if w == last { ((b - 1) & 63) + 1 } else { 64 };
            let mask = (if hi == 64 { u64::MAX } else { (1 << hi) - 1 }) & !((1u64 << lo) - 1);
            if self.words[w].load(ORD) & mask != 0 {
                let mut got = self.words[w].fetch_and(!mask, ORD) & mask;
                while got != 0 { f(w * 64 + got.trailing_zeros() as usize); got &= got - 1; }
            }
            w += 1;
        }
    }
    /// Every marked slot, cleared a word at a time.
    fn drain(&self, mut f: impl FnMut(usize)) {
        for (w, word) in self.words.iter().enumerate() {
            if word.load(ORD) != 0 {
                let mut got = word.swap(0, ORD);
                while got != 0 { f(w * 64 + got.trailing_zeros() as usize); got &= got - 1; }
            }
        }
    }
}

// ---- B: pages of bits, made when first marked ---------------------------------------------
const PAGE_WORDS: usize = 64; // 4,096 slots a page
struct PagedBits { pages: Vec<AtomicPtr<[AtomicU64; PAGE_WORDS]>> }
impl PagedBits {
    fn new(slots: usize) -> Self {
        Self { pages: (0..slots.div_ceil(64 * PAGE_WORDS)).map(|_| AtomicPtr::new(std::ptr::null_mut())).collect() }
    }
    fn bytes(&self) -> usize {
        self.pages.len() * 8 + self.pages.iter().filter(|p| !p.load(ORD).is_null()).count() * PAGE_WORDS * 8
    }
    #[inline(always)]
    fn page(&self, p: usize, make: bool) -> Option<&[AtomicU64; PAGE_WORDS]> {
        let mut at = self.pages[p].load(ORD);
        if at.is_null() {
            if !make { return None; }
            let new = Box::into_raw(Box::new(std::array::from_fn(|_| AtomicU64::new(0))));
            match self.pages[p].compare_exchange(std::ptr::null_mut(), new, Relaxed, ORD) {
                Ok(_) => at = new,
                // SAFETY: `new` was never shared.
                Err(theirs) => { drop(unsafe { Box::from_raw(new) }); at = theirs; }
            }
        }
        // SAFETY: a page, once made, lives as long as the table.
        Some(unsafe { &*at })
    }
    #[inline(always)]
    fn mark(&self, i: usize) {
        let w = i >> 6;
        self.page(w / PAGE_WORDS, true).expect("made")[w % PAGE_WORDS].fetch_or(1 << (i & 63), ORD);
    }
    #[inline(always)]
    fn take_range(&self, a: usize, b: usize, mut f: impl FnMut(usize)) {
        let (mut w, last) = (a >> 6, (b - 1) >> 6);
        while w <= last {
            if let Some(page) = self.page(w / PAGE_WORDS, false) {
                let lo = if w == a >> 6 { a & 63 } else { 0 };
                let hi = if w == last { ((b - 1) & 63) + 1 } else { 64 };
                let mask = (if hi == 64 { u64::MAX } else { (1 << hi) - 1 }) & !((1u64 << lo) - 1);
                let word = &page[w % PAGE_WORDS];
                if word.load(ORD) & mask != 0 {
                    let mut got = word.fetch_and(!mask, ORD) & mask;
                    while got != 0 { f(w * 64 + got.trailing_zeros() as usize); got &= got - 1; }
                }
            }
            w += 1;
        }
    }
    fn drain(&self, mut f: impl FnMut(usize)) {
        for p in 0..self.pages.len() {
            let Some(page) = self.page(p, false) else { continue };
            for (w, word) in page.iter().enumerate() {
                if word.load(ORD) != 0 {
                    let mut got = word.swap(0, ORD);
                    while got != 0 { f((p * PAGE_WORDS + w) * 64 + got.trailing_zeros() as usize); got &= got - 1; }
                }
            }
        }
    }
}

// ---- C: a summary bit for each word of the bitmap ------------------------------------------
struct Hier { leaf: Flat, summary: Flat }
impl Hier {
    fn new(slots: usize) -> Self { Self { leaf: Flat::new(slots), summary: Flat::new(slots.div_ceil(64)) } }
    fn bytes(&self) -> usize { self.leaf.bytes() + self.summary.bytes() }
    /// The leaf first, then the summary: `drain` clears the summary first, then the leaf, so a
    /// mark is never left under a clear summary bit.
    #[inline(always)]
    fn mark(&self, i: usize) {
        self.leaf.mark(i);
        self.summary.mark_checked(i >> 6);
    }
    fn drain(&self, mut f: impl FnMut(usize)) {
        self.summary.drain(|w| {
            let mut got = self.leaf.words[w].swap(0, ORD);
            while got != 0 { f(w * 64 + got.trailing_zeros() as usize); got &= got - 1; }
        });
    }
}

// ---- D: a list of the slots written, a bitmap keeping each in it once ----------------------
struct Worklist { queued: Flat, list: Mutex<Vec<u32>> }
impl Worklist {
    fn new(slots: usize) -> Self { Self { queued: Flat::new(slots), list: Mutex::new(Vec::with_capacity(1 << 17)) } }
    #[inline(always)]
    fn mark(&self, i: usize) {
        if self.queued.mark_new(i) { self.list.lock().unwrap().push(i as u32); }
    }
    /// The slot's bit is cleared before `f` reads the slot: a store after that queues it again.
    fn drain(&self, scratch: &mut Vec<u32>, mut f: impl FnMut(usize)) {
        std::mem::swap(&mut *self.list.lock().unwrap(), scratch);
        for &i in scratch.iter() { self.queued.clear(i as usize); f(i as usize); }
        scratch.clear();
    }
}

// ---- today's check: 12-byte records in 32-byte slots against per-entry stamps --------------
#[derive(Clone, Copy)]
#[allow(dead_code)]
struct Stamp { record: [u8; 12], memory: u64, fixed_null: bool, resources: Option<(usize, u64)>, epoch: u64 }
const STAMP_PAGE: usize = 256;
struct Scan { records: Vec<[u32; 8]>, stamps: Vec<Option<Box<[Option<Stamp>]>>> }
impl Scan {
    fn new(slots: usize) -> Self {
        Self { records: vec![[0; 8]; slots], stamps: (0..slots.div_ceil(STAMP_PAGE)).map(|_| None).collect() }
    }
    #[inline(always)]
    fn record(&self, i: usize) -> [u8; 12] {
        // SAFETY: twelve bytes of a 32-byte slot; volatile as the host's plain load is.
        unsafe { (self.records.as_ptr().add(i) as *const [u8; 12]).read_volatile() }
    }
    /// One table: every record compared with its stamp, the changed ones stamped (the mirror
    /// itself is not in this benchmark). Returns how many changed.
    #[inline(always)]
    fn check(&mut self, at: usize, end: usize, memory: u64, epoch: u64) -> usize {
        let mut changed = 0;
        for i in at..end {
            let record = self.record(i);
            let page = &mut self.stamps[i / STAMP_PAGE];
            let current = match page.as_ref().and_then(|p| p[i % STAMP_PAGE].as_ref()) {
                Some(s) => s.record == record && (s.fixed_null || (s.memory == memory && s.epoch == epoch)),
                None => record == [0; 12],
            };
            if !current {
                changed += 1;
                let page = page.get_or_insert_with(|| vec![None; STAMP_PAGE].into_boxed_slice());
                page[i % STAMP_PAGE] = Some(Stamp { record, memory, fixed_null: false, resources: None, epoch });
            }
        }
        changed
    }
}

/// Part 6. No store is lost: writers store then mark; the reader clears then reads. The title's
/// store is a plain one (relaxed here); the mark and the clear are locked instructions.
/// `checked`: the writers use the load-first mark. Returns the drains, the slots read, and the
/// slots whose last store the reader never saw and whose bit is not set.
fn race(checked: bool) -> (u64, u64, usize) {
        let (records, bits) = (Arc::new((0..4096).map(|_| AtomicU64::new(0)).collect::<Vec<_>>()), Arc::new(Hier::new(4096)));
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let writers: Vec<_> = (0..3).map(|k| { let (records, bits, stop) = (records.clone(), bits.clone(), stop.clone()); std::thread::spawn(move || {
            let mut x = 0x9e37_79b9u64 + k;
            while !stop.load(Relaxed) {
                x ^= x << 13; x ^= x >> 7; x ^= x << 17;
                let i = (x % 4096) as usize;
                records[i].fetch_add(1, Relaxed); // the store
                // then the mark
                if checked { bits.leaf.mark_checked(i); bits.summary.mark_checked(i >> 6); } else { bits.mark(i); }
            }
        }) }).collect();
        let mut seen = vec![0u64; 4096];
        let (mut drains, mut slots_seen) = (0u64, 0u64);
        let t = Instant::now();
        while t.elapsed().as_millis() < 1500 { bits.drain(|i| { seen[i] = records[i].load(Relaxed); slots_seen += 1; }); drains += 1; }
        stop.store(true, Relaxed);
        writers.into_iter().for_each(|h| h.join().unwrap());
        // No final drain: a slot whose last store the reader never saw has lost it for good
        // unless its bit is still set.
        let mut left = vec![false; 4096];
        bits.drain(|i| left[i] = true);
        let lost = (0..4096).filter(|&i| seen[i] != records[i].load(Relaxed) && !left[i]).count();
        (drains, slots_seen, lost)
    }

fn median(mut v: Vec<f64>) -> f64 { v.sort_by(f64::total_cmp); v[v.len() / 2] }

/// `run(frame)` timed over FRAMES frames, 7 times; the median in microseconds a frame.
fn time_frames(mut run: impl FnMut(usize)) -> f64 {
    for f in 0..3 { run(f); }
    median((0..7).map(|_| {
        let t = Instant::now();
        for f in 0..FRAMES { run(f); }
        t.elapsed().as_nanos() as f64 / 1000.0 / FRAMES as f64
    }).collect())
}

/// The first slot of table `t` of frame `f`: tables follow each other round the ring.
#[inline(always)]
fn table_at(slots: usize, f: usize, t: usize) -> usize { ((f * TABLES + t) * FRESH) % (slots - SPAN) }

fn main() {
    if std::env::args().nth(1).as_deref() == Some("race") {
        for _ in 0..5 {
            let ((_, read, lost), (_, read_first, lost_first)) = (race(false), race(true));
            println!("locked mark: {lost} lost of {read} slot reads; load-first mark: {lost_first} lost of {read_first}");
        }
        return;
    }
    let slots: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(2_359_296);
    let writes = TABLES * FRESH;
    println!("heap slots {slots}; a frame: {TABLES} tables x {FRESH} fresh records = {writes} writes, {SPAN} entries checked a table, {SUBMISSIONS} submissions");
    println!("arch {}", std::env::consts::ARCH);
    let per = |us: f64, n: usize| us * 1000.0 / n as f64;

    // 1. Marking alone (what a store site would add to each store), one thread.
    println!("\n-- mark, one thread: us a frame (ns a write)");
    let flat = Flat::new(slots);
    let us = time_frames(|f| for t in 0..TABLES { let at = table_at(slots, f, t); for i in at..at + FRESH { flat.mark(black_box(i)); } });
    println!("A flat, fetch_or            {us:8.1} ({:.2})", per(us, writes));
    flat.drain(|_| ());
    let us = time_frames(|f| for t in 0..TABLES { let at = table_at(slots, f, t); for i in at..at + FRESH { flat.mark_checked(black_box(i)); } });
    println!("A flat, load first (UNSAFE)  {us:8.1} ({:.2})", per(us, writes));
    flat.drain(|_| ());
    // Each slot written three times before it is read: the repeats coalesce.
    let us = time_frames(|f| for t in 0..TABLES { let at = table_at(slots, f, t); for _ in 0..3 { for i in at..at + FRESH { flat.mark(black_box(i)); } } });
    println!("A flat, 3 writes a slot     {us:8.1} ({:.2})", per(us, writes * 3));
    flat.drain(|_| ());
    let us = time_frames(|f| for t in 0..TABLES { let at = table_at(slots, f, t); for _ in 0..3 { for i in at..at + FRESH { flat.mark_checked(black_box(i)); } } });
    println!("A flat, 3 writes, load first{us:8.1} ({:.2})", per(us, writes * 3));
    flat.drain(|_| ());
    let paged = PagedBits::new(slots);
    let us = time_frames(|f| for t in 0..TABLES { let at = table_at(slots, f, t); for i in at..at + FRESH { paged.mark(black_box(i)); } });
    println!("B paged                     {us:8.1} ({:.2})", per(us, writes));
    paged.drain(|_| ());
    let hier = Hier::new(slots);
    let us = time_frames(|f| for t in 0..TABLES { let at = table_at(slots, f, t); for i in at..at + FRESH { hier.mark(black_box(i)); } });
    println!("C hierarchical              {us:8.1} ({:.2})", per(us, writes));
    hier.drain(|_| ());
    let work = Worklist::new(slots);
    let mut scratch = Vec::with_capacity(1 << 17);
    let us = time_frames(|f| {
        for t in 0..TABLES { let at = table_at(slots, f, t); for i in at..at + FRESH { work.mark(black_box(i)); } }
        work.drain(&mut scratch, |_| ());
    });
    println!("D worklist (mark + drain)   {us:8.1} ({:.2})", per(us, writes));

    // 2. A whole frame of finding: marks, then at each table the changed slots of its span.
    println!("\n-- mark + find at each table (span {SPAN}): us a frame (ns a table)");
    let mut found = 0usize;
    let us = time_frames(|f| for t in 0..TABLES {
        let at = table_at(slots, f, t);
        for i in at..at + FRESH { flat.mark(i); }
        flat.take_range(at, at + SPAN, |i| found += black_box(i) & 1);
    });
    println!("A flat                      {us:8.1} ({:.1})", per(us, TABLES));
    let us = time_frames(|f| for t in 0..TABLES {
        let at = table_at(slots, f, t);
        for i in at..at + FRESH { paged.mark(i); }
        paged.take_range(at, at + SPAN, |i| found += black_box(i) & 1);
    });
    println!("B paged                     {us:8.1} ({:.1})", per(us, TABLES));

    // 3. Finding everything written since the last submission, wherever it is in the heap
    // (what a shader that indexes the heap needs): marks, then a drain at each submission.
    println!("\n-- mark + drain the whole heap at each of {SUBMISSIONS} submissions: us a frame");
    let run = |name: &str, mark: &dyn Fn(usize), drain: &mut dyn FnMut(&mut usize)| {
        let mut found = 0usize;
        let us = time_frames(|f| for s in 0..SUBMISSIONS {
            for t in s * TABLES / SUBMISSIONS..(s + 1) * TABLES / SUBMISSIONS {
                let at = table_at(slots, f, t);
                for i in at..at + FRESH { mark(i); }
            }
            drain(&mut found);
        });
        println!("{name:27} {us:8.1}");
        black_box(found);
    };
    run("A flat", &|i| flat.mark(i), &mut |n| flat.drain(|i| *n += i & 1));
    run("B paged", &|i| paged.mark(i), &mut |n| paged.drain(|i| *n += i & 1));
    run("C hierarchical", &|i| hier.mark(i), &mut |n| hier.drain(|i| *n += i & 1));
    run("D worklist", &|i| work.mark(i), &mut |n| work.drain(&mut scratch, |i| *n += i & 1));
    // The drains alone with nothing marked: the cost of a submission that wrote nothing.
    let idle = |drain: &mut dyn FnMut()| median((0..7).map(|_| { let t = Instant::now(); for _ in 0..200 { drain(); } t.elapsed().as_nanos() as f64 / 200_000.0 }).collect());
    println!("   an empty drain, us: flat {:.2}, paged {:.2}, hierarchical {:.2}, worklist {:.3}",
        idle(&mut || flat.drain(|_| ())), idle(&mut || paged.drain(|_| ())), idle(&mut || hier.drain(|_| ())), idle(&mut || work.drain(&mut scratch, |_| ())));

    // 4. Today's check of the same tables: 16 records compared with their stamps, 8 of them fresh.
    println!("\n-- today's record check, same tables: us a frame (ns a table)");
    let mut scan = Scan::new(slots);
    let mut serial = 1u32;
    let us = time_frames(|f| for t in 0..TABLES {
        let at = table_at(slots, f, t);
        for i in at..at + FRESH { serial += 1; scan.records[i][..3].copy_from_slice(&[0x4549_5676, serial, 1]); }
        black_box(scan.check(at, at + SPAN, 7, 9));
    });
    println!("writes + check + stamp      {us:8.1} ({:.1})", per(us, TABLES));
    let us = time_frames(|f| for t in 0..TABLES {
        let at = table_at(slots, f, t);
        for i in at..at + FRESH { serial += 1; scan.records[i][..3].copy_from_slice(&[0x4549_5676, serial, 1]); }
    });
    println!("the writes alone            {us:8.1} ({:.1})", per(us, TABLES));
    // All sixteen unchanged: the pure cost of looking.
    for i in 0..slots { let r = scan.record(i); let p = scan.stamps[i / STAMP_PAGE].get_or_insert_with(|| vec![None; STAMP_PAGE].into_boxed_slice()); p[i % STAMP_PAGE] = Some(Stamp { record: r, memory: 7, fixed_null: false, resources: None, epoch: 9 }); }
    let us = time_frames(|f| for t in 0..TABLES { let at = table_at(slots, f, t); black_box(scan.check(at, at + SPAN, 7, 9)); });
    println!("check, nothing changed      {us:8.1} ({:.1}; {:.2} ns an entry)", per(us, TABLES), per(us, TABLES * SPAN));

    // 5. Marking from four threads at once (each its own stretch of the ring).
    println!("\n-- mark from 4 threads, each {} writes: ns a write", writes / 4);
    let threads = |mark: Arc<dyn Fn(usize) + Send + Sync>| median((0..7).map(|round| {
        let t = Instant::now();
        let hs: Vec<_> = (0..4).map(|k| { let mark = mark.clone(); std::thread::spawn(move || {
            for f in 0..FRAMES { for t in 0..TABLES / 4 { let at = table_at(slots / 4, f + round, t) + k * (slots / 4); for i in at..at + FRESH { mark(i); } } }
        }) }).collect();
        hs.into_iter().for_each(|h| h.join().unwrap());
        t.elapsed().as_nanos() as f64 / (FRAMES * (TABLES / 4) * FRESH) as f64
    }).collect());
    let (f2, h2, w2) = (Arc::new(Flat::new(slots)), Arc::new(Hier::new(slots)), Arc::new(Worklist::new(slots)));
    println!("A flat          {:.2}", threads({ let f = f2.clone(); Arc::new(move |i| f.mark(i)) }));
    println!("C hierarchical  {:.2}", threads({ let h = h2.clone(); Arc::new(move |i| h.mark(i)) }));
    println!("D worklist      {:.2} (one shared list under a mutex; the marks are never drained here, so only first writes queue)", threads({ let w = w2.clone(); Arc::new(move |i| w.mark(i)) }));

    let (drains, slots_seen, lost) = race(false);
    println!("\n-- store, then a locked mark, against clear-then-read: 3 writers, {drains} drains, {slots_seen} slots read: {lost} stores lost");
    assert_eq!(lost, 0);
    let (_, _, lost) = race(true);
    println!("-- the same with the load-first mark: {lost} slots lost their last store (any number above 0 is the race)");

    println!("\n-- memory: flat {} KB, paged {} KB (all pages made after a lap of the ring), hierarchical {} KB, worklist {} KB + 4 bytes a queued slot; stamps today {} bytes a slot",
        flat.bytes() / 1024, paged.bytes() / 1024, hier.bytes() / 1024, work.queued.bytes() / 1024, std::mem::size_of::<Option<Stamp>>());
}
