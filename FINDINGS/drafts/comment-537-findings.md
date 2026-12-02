**Where the mirror path's time goes, measured in the game, and one cause found.** Base M5 MacBook Air, 24 GB, fanless, macOS 26.7.2, Rosetta; prologue cell, standing still, Series S, 1280x720, 3-minute windows; `main` f546486a (before #613) plus the open #440 and #619, which my working tree carries, and the trace below. All runs 2026-11-30, attended, no sampler.

**How it was measured.** A sampler may not be attached to a run, so I timed the path from inside: one table check in 16, picked at random, is timed in pieces (the compare pass, the classifying, the per-table work, each mirror by what the entry turned out to be), with the clock's own cost measured and taken off. The pieces sum to within 5 % of the untraced time in a benchmark. The trace hooks into `remirror_tables`, so it is not in a PR (diagnostics in `native/host.rs`); the figures are here instead.

**1. The split, a frame** (no frame-time trace, 768 frames, frame 215 ms median):

| Piece | a frame | each | ms a frame |
| --- | ---: | ---: | ---: |
| Plain buffer views (quick path) | 37,635 | 259 ns | 9.75 |
| Texture views decoded (no cache hit) | 1,841 | 3.69 us | 6.80 |
| Replays from the mirror cache | 21,021 | 252 ns | 5.30 |
| Typed buffer views decoded (no cache hit) | 2,229 | 1.68 us | 3.74 |
| Classifying changed records | 79,086 | 46 ns | 3.64 |
| Per-table work (span, clean-table map, borrows) | 9,508 | 229 ns | 2.18 |
| Comparing records with stamps | 170,451 entries | 8 ns | 1.36 |
| Records that are no view | 16,201 | 59 ns | 0.95 |
| Tables skipped as clean | 8,191 | 54 ns | 0.45 |
| Total | | | 34.6 |

- **Finding the changed records is 1.4 ms a frame**, 4 % of the path. So neither idea in the issue text can be the speed fix on current code: a store-site hook or any dirty-slot index replaces only that compare.
- @Olima34, on reading and classifying off the lock: compare plus classify is 5.0 ms of the 34.6 here (14 %), which fits @buddybot89's "under a fifth outside the per-entry closure". That is the most parallel reading could take off this path on this Mac.
- **About 4,000 decodes a frame, 5 % of the mirrors, cost 10.5 ms, 30 % of the path.**
- The counters with the frame-time trace on match my earlier baseline on current code (83,062 mirrors, 54,929 quick, 9,459 tables checked, 8,219 clean). That run's `remirror` reads 52 ms: against the 34.6 above, roughly 15 ms of it is the frame-time trace's own cost and heat.

**2. `miss_uncacheable` (55k a frame) is not a cache failure.** `count_quick` counts every quick-path mirror under it: 24.8k plain buffer views and 13.8k constant buffer views, left out of the cache on purpose, plus 14.2k records that are no view and 2.0k cleared ones.

**3. Dirty tracking, sized in benchmarks** (synthetic, no title; 2.36 million slots, 75,200 writes a frame, native / Rosetta):

| | Cost a frame |
| --- | --- |
| Flat bitmap, mark and find at each table | 0.14 / 0.16 ms |
| Hierarchical bitmap, whole-heap drain at each submission | 0.16 / 0.18 ms (flat: 0.41 / 0.40) |
| Worklist with a dedup bitmap | 0.46 / 0.67 ms |
| Page-level write watch (the `=sites` mechanism as a tracker) | 9.9 ms under Rosetta: 15.5 us a write fault, about 640 pages a frame |

- A mark is one locked `or`, 1.6 to 2.4 ns a write. Paging the bitmap gains nothing on a ring heap.
- One trap: a mark that first loads the bit and skips the locked `or` when it is set lost a store in 3 arm64 runs of 5 (relaxed ordering; the store-buffering case). Store, then an unconditional locked mark; clear, then read: none lost in 140 million slot reads.
- Store-site hooks would still be worth having for correctness (entries no bound table covers, which heap-indexing shaders read), not for time. The six sites are not recorded anywhere I could find, and I have not run `=sites`.

**4. Why 4,000 views a frame decode.** A second trace line records what the mirror cache held when each general-path mirror began (640 frames, a frame):

| | a frame |
| --- | ---: |
| Replayed from a usable snapshot | 20,941 |
| Texture view decoded, no snapshot | 1,851 |
| Typed buffer view decoded, no snapshot | 2,206 |
| Decoded with a snapshot of an earlier pool-table generation still there | 65 |
| Decoded because the resource changed | 13 |
| Pool-table changes / pools released | 1.8 / 0 |

Cause, read in the code and reproduced in a benchmark: `refresh_spans` drops every snapshot made under an earlier pool-table generation as soon as the generation moves. The table changes about twice a frame here, with no pool released, so the frame's working set (about 3,100 records) is dropped and decoded again about twice a frame. The frame-time trace's `miss_stale` and `miss_cold` are history, not cause: "stale" means the snapshot was dropped at some earlier time.

**5. A change that keeps the snapshots a pool-table change cannot have touched** (`BAREMETAL_MIRROR_CACHE_KEEP`, an experiment, off by default). Kept: a buffer view over title memory whose followed range no change in the pool table's log reaches; a view of one registered texture, whose decode never reads the pool table. Everything else goes as before, and all of them when the log does not reach back or a pool was released.

First measurement in the game, **not yet the evidence the rules ask for** (two runs a side, attended, my own recipe, not `bench.sh`; off, on, on, off; the prototype build with the trace on in all four):

| Run | Switch | Frame, median | Mirror path a frame | Texture decodes | Typed decodes |
| --- | --- | ---: | ---: | ---: | ---: |
| 1 | off | 269 ms | 54.2 ms | 1,802 at 4.7 us | 2,155 |
| 2 | on | 250 ms | 46.5 ms | 1,088 at 1.2 us | 1,746 |
| 3 | on | 255 ms | 45.0 ms | 1,074 at 1.1 us | 1,742 |
| 4 | off | 267 ms | 51.5 ms | 1,866 at 4.5 us | 2,163 |

268 against 252 ms a frame (6 %), the path 52.9 against 45.8 ms; the picture looked the same to me in both runs with it on; no refused shaders or GPU errors in any run. The Mac was warm for all four (a cool run with the switch off was 215 ms), so compare within the set only. The frame gains more than the path, and I have not measured where the rest comes from.

**State.** The change is on a branch off `main` 163182ac with its tests (unchanged and changed mappings, a view over two mappings, spans, a texture replaced and released, the change log overflowing, a pool released with work in flight, and a keeping host held to the same entries, stamps and notes as a dropping one through 2,500 random steps). Its one edit in `native/host.rs` is a call (a net line less); the logic is in `mirror_cache.rs`. A draft PR follows; it waits on my open #619, which also touches `native/host.rs` (one such PR a person). It will be a draft until three `bench.sh` runs a side exist.

**Still open on this path:** about 2,700 decodes a frame that find no snapshot even with the switch on (cheap texture mirrors that end without a snapshot, and typed views new every frame); the plain buffer views, the largest piece; and the one assumption the switch rests on, that a texture's registration changes whenever what its entry must show changes, which wants watching in streaming-heavy scenes.
