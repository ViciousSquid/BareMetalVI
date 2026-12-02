# Descriptor mirroring and dense dirty tracking (#537): findings

**Written:** 2026-11-30, late. Branch `claude/cpu-bottleneck-descriptor-writes-20afd0` (upstream `main` `f546486a` merged in). Machine: base M5 MacBook Air, 24 GB, macOS 26.7.2.

Every figure below is marked **measured in game**, **measured in a benchmark** (synthetic, no title, a fake backend unless said), or **estimated**. Nothing new was run in the game for this report: game runs are attended, and the runs that would settle the open points are listed at the end.

## The answer in short

1. **Finding the changed descriptors is not where the time goes.** On current code the record check costs about 1 ms a frame in the benchmark that models the measured frame (0.8 ms native, 1.2 ms under Rosetta), against about 48 ms a frame the game spends in `remirror_tables`. Upstream's three host-lock passes already made the check cheap (plain loads, dense stamps, clean tables). A dirty-slot index of any shape can only remove that 1 ms, and marking costs 0.1 to 0.2 ms back. *Benchmark figures; run E1 has since measured 1.36 ms a frame in the game (next section).*
2. **The time is in processing about 79,000 changed entries a frame**, and they are mostly real: the title's ring heap gets fresh records at fresh slots every frame. A bitmap does not make those fewer.
3. **Page-level write tracking loses outright under Rosetta:** 15.5 µs a write fault, about 10 ms a frame, to replace a 1 ms check (measured in a benchmark).
4. **Store-site instrumentation is feasible but is a correctness tool, not a speed one.** The patching machinery exists; the six sites are not recorded anywhere in this repository; a hook would cost about 0.2 to 0.8 ms a frame (estimated from the measured mark cost). Its real value is that it would see writes to entries no bound table covers, which heap-indexing shaders read and which today's check misses by design.
5. **`miss_uncacheable` is not a cache failure.** It is the label the quick path's mirrors are counted under: 54,664 a frame against 54,512 quick mirrors (measured in game).
6. **A correctness trap found on the way:** "skip the mark if the bit is already set" (the natural way to coalesce repeated writes) can lose a store: on arm64 with relaxed ordering it did in 3 benchmark runs of 5. The mark must be an unconditional locked instruction, placed after the store.
7. **The fix that the measurements did support is built and measured:** `BAREMETAL_MIRROR_CACHE_KEEP=1` (below) stops the mirror cache being emptied at every pool-table change. In an off, on, on, off set in the game it takes the frame from 268 to 252 ms (6 %) and the mirror path from 52.9 to 45.8 ms; the picture looked fine to the owner.
8. **No dirty-tracking prototype was built**, because the evidence does not support one for speed. What was built instead is the measuring tool that was missing: `BAREMETAL_TRACE_MIRROR_COST=1`, which times the pieces of the mirror path from inside the process (a sampler may not be attached to a game run), with a test, and a benchmark that models the measured frame.

## Run E1: the split measured in the game (2026-11-30, 22:57:59 to 23:01:07 UTC)

`BAREMETAL_TRACE_MIRROR_COST=1`, no frame-time trace, the usual recipe, prologue cell, standing still; binary from `4a2ba34c`; log `runs/20261130-225606-igtkkK`; 768 frames, 13 trace lines; all three ambient passes encoded. Frame **215 ms** median (4.7 fps; blocks 193 to 246). A clock read cost 39 ns. Means of the 13 lines, a frame:

| Piece | a frame | each | ms a frame | share |
|---|---:|---:|---:|---:|
| `quick_buffer` | 37,635 | 259 ns | 9.75 | 28 % |
| `image` (a texture view decoded) | 1,841 | 3.69 µs | 6.80 | 20 % |
| `replay` (general path from the cache) | 21,021 | 252 ns | 5.30 | 15 % |
| `typed` (a typed buffer view decoded) | 2,229 | 1.68 µs | 3.74 | 11 % |
| `classify` | 79,086 | 46 ns | 3.64 | 11 % |
| `table` (per-table work) | 9,508 | 229 ns | 2.18 | 6 % |
| **`compare` (the finding)** | 9,508 tables, 170,451 entries | 143 ns a table, 8 ns an entry | **1.36** | **4 %** |
| `quick_nothing` | 16,201 | 59 ns | 0.95 | 3 % |
| `clean` | 8,191 | 54 ns | 0.45 | 1 % |
| `buffer` (a buffer the quick path left) | 156 | 2.77 µs | 0.43 | 1 % |
| **Total** | 17,671 table checks | | **34.6** | |

- **The finding is 1.36 ms a frame in the game: 4 % of the mirror path, 0.6 % of the frame.** The estimate above (1.2 to 3 ms) holds. A dirty-slot index cannot be the fix.
- **The dearest thing is decoding:** 4,226 entries a frame (5 % of the mirrors) that miss the cache cost 11.0 ms, 32 % of the path. A texture view costs 3.7 µs, fifteen times a replay.
- **The plain buffer views are the largest single piece** (9.75 ms) by their number, at 259 ns each.
- The path's time rose through the window with heat (the last two lines read 39 and 42 ms), so 34.6 ms is the window's mean, not a constant. The counts agree with D1 and D2 (79k mirrored, 170k checked, 9.5k tables, 8.2k clean).

## Run E2: a fresh baseline of the counters (2026-11-30, 23:05:37 to 23:08:38 UTC)

The usual recipe with `BAREMETAL_TRACE_FRAME_TIME=1`, same binary, log `runs/20261130-230355-U2leg8`, 717 frames, three ambient passes encoded. The Mac was warmer than in E1 and the frame-time trace adds its own cost, so its times are not E1's: frame 252 ms median (4.0 fps), GPU 102 ms, `remirror` 52.1 ms (8,412 calls), `mirror` 30.9 ms. The counts are the ones to keep, medians a frame:

| | a frame |
|---|---:|
| Mirrors | 83,062 |
| Quick path | 54,929 (`miss_uncacheable` 55,102) |
| Cache hits | 32,988 |
| Cache misses that decode: stale / cold | 2,437 / 2,061 |
| by kind: typed buffer / texture | 2,292 / 2,243 |
| Tables checked / clean | 9,459 / 8,219 |
| Distinct cached records in use | 3,133 (no evictions) |
| Texture views made / reused by the backend | 0 / 1,118 |
| Typed buffer views made / reused | 1,013 / 735 |
| Device-announced mirrors | 19,009, 4.7 ms |
| `follow_title_pages` | 5.2 ms, 94,235 entries visited |

They match D1 almost figure for figure, so yesterday's baseline stands on current code. Against E1's 34.6 ms for the same path without the frame-time trace, the traced `remirror` (52.1 ms) carries roughly 15 ms of trace cost and heat.

## Run E5: why the general path decodes (2026-11-30, 23:16:01 to 23:19:02 UTC)

The cost trace with its second line (binary from `b2cc6763`), no frame-time trace, log `runs/20261130-231422-Moshnp`, 640 frames, three ambient passes encoded. The Mac was warmer than in E1: frame 254 ms median (3.9 fps), the mirror path 51.6 ms a frame with the same counts as E1 (so E1 against E5 is a measure of heat, 215 against 254 ms with the same switches, not of anything else). What the cache held when each general mirror began, a frame:

| | a frame |
|---|---:|
| Replayed from a usable snapshot | 20,941 |
| Texture view decoded: **no snapshot** | 1,851 |
| Typed buffer view decoded: **no snapshot** | 2,206 |
| Decoded with a snapshot of an earlier pool-table generation still there | 65 (46 texture, 19 buffer with its pages unmoved) |
| Decoded because the resource changed | 13 |
| Pool-table changes / pools released | 1.8 / 0 |

- **My first reading was wrong in its mechanism.** I expected snapshots found stale in place; almost none are. The snapshots are gone.
- **Why they are gone (read in the code, then reproduced):** `NativeHost::refresh_spans`, which starts every `execute`, drops *every* snapshot made under an earlier pool-table generation as soon as the generation moves. The world changes the pool table about twice a frame (streaming), with no pool released, so about twice a frame the whole working set (3,133 records) is thrown away and decoded again on next use. `world_mix_mirror_benchmark` with two unrelated pool-table changes a frame reproduces the game's signature: 1,678 texture and 2,800 typed decodes a frame with no snapshot.
- **The frame-time trace's "stale" and "cold" labels** (2,437 and 2,061 in E2) are history, not cause: "stale" means the record's snapshot was dropped at some earlier time.

## The prototype: `BAREMETAL_MIRROR_CACHE_KEEP=1` (built, tested; the A/B is the next section)

A pool-table change drops only the snapshots it can have touched. Kept, and stamped with the new generation:

- a buffer view over title memory with a followed range (one pool run or a wrap), when no range in the pool table's change log (`PoolTable::changed_since`) reaches the view's range rounded out to 64 KiB pages;
- a view of one registered texture: its decode reads the texture registered under the view's resource and never the pool table, and the stamp's resource version already says when that registration changes.

Everything else is dropped as before: views through spans, null views left for gaps, views that name no single resource; and every snapshot when the log does not reach back to the last look, or a released pool is still to be forgotten. A kept buffer view takes the signature of its mappings again before its next replay (a mapping cut beside it changes the signature though its own pages did not move).

- **Off by default**, experimental, in the registry and the docs; the existing behaviour is the reference path.
- **Tests:** `a_pool_change_keeps_the_snapshots_it_cannot_have_touched` (what is kept and what is not, and after a pool release nothing), and `kept_snapshots_match_the_dropping_host_through_random_changes`: a keeping host against a dropping one over the same records through 2,500 random steps of writes, remaps, unmaps, pool releases and buffer and texture changes, with the same backend entries and details, stamps, retries and per-entry notes after every step. Both tests fail when the rule is broken on purpose (keeping every buffer view; not re-signing), so they have teeth. Suite: 899 passed one at a time; both clippy lints and the policy check clean.
- **Benchmark (native, fake backend, two pool-table changes a frame):** 10.87 ms a frame without the switch, 8.70 ms with it (20 % less); decodes fall from about 4,500 to about 550 a frame.
- **Expected in the game (the estimate made before the A/B):** if the 4,000 decodes become replays, about 9 of E1's 34.6 ms, about 4 % of the frame. The A/B found fewer decodes gone (about 1,170 of 3,990, the dear ones) and more frame time (6 %).
- **What it does not prove:** that a texture's registration always changes when what the entry must show changes. That is the one assumption (stated in the code); the picture has to be watched with the switch on.

## The A/B in the game: `BAREMETAL_MIRROR_CACHE_KEEP=1` (2026-11-30, 23:36 to 23:56 UTC)

Four runs one after another, off, on, on, off, the same binary (`35964642`), the usual recipe with the cost trace on and no frame-time trace, prologue cell, standing still, a 3-minute window each; three ambient passes encoded in every run. Logs: `runs/20261130-233423-gtxjH3` (K1), `-234024-tHZBBn` (K2), `-234552-Y8Po1E` (K3), `-235129-XlokAu` (K4).

| Run | Switch | Frame, median (mean) | Frames in 3 min | Mirror path a frame | Texture decodes | Typed decodes | Snapshots kept / dropped a frame |
|---|---|---:|---:|---:|---:|---:|---:|
| K1 | off | 269 ms (273) | 576 | 54.2 ms | 1,802 at 4.7 us = 8.5 ms | 2,155 at 2.0 us = 4.4 ms | 0 / 2,426 |
| K2 | on | 250 ms (254) | 640 | 46.5 ms | 1,088 at 1.2 us = 1.4 ms | 1,746 at 1.8 us = 3.2 ms | 7,497 / 27 |
| K3 | on | 255 ms (258) | 640 | 45.0 ms | 1,074 at 1.1 us = 1.2 ms | 1,742 at 2.0 us = 3.4 ms | 7,718 / 22 |
| K4 | off | 267 ms (277) | 576 | 51.5 ms | 1,866 at 4.5 us = 8.4 ms | 2,163 at 2.2 us = 4.8 ms | 0 / 2,489 |

- **Frame time: 268 ms off against 252 ms on (medians), 16 ms or 6 % less; by the means 275 against 256, 19 ms or 7 % less.** Each neighbouring pair agrees (K1 to K2: 19 ms; K4 against K3: 12 ms), and the two off runs and the two on runs each sit within 5 ms of each other, so heat did not make this.
- **The mirror path: 52.9 ms off against 45.8 ms on, 7.1 ms or 13 % less.** The decodes fall from about 3,990 to about 2,825 a frame. The ones that went were the dear ones: a texture decode falls from 4.6 us to 1.2 us on average, and texture decoding from 8.5 ms a frame to 1.3.
- **The frame gains more than the path** (16 to 19 ms against 7): what else the switch saves was not measured here. The typed buffer views the backend makes for kept snapshots (`materialize_typed_buffers`, outside `remirror_tables`) are the likely part.
- **What is left:** about 1,030 texture and 1,650 typed decodes a frame still find no snapshot with the switch on. They are cheap texture mirrors (1.2 us: likely the kinds that end without a snapshot, a null or covered texture) and typed views that are new every frame or not cacheable. Not looked into yet.
- **Picture (the owner, runs K2 and K3):** looked fine.
- **Failed mirrors** are as rare with the switch as without (a sampled one in 5 of K3's 11 lines and in 5 of K4's 10, none in K1 or K2).
- The Mac was warm throughout (E1, cool, was 215 ms with the same switches as K1 and K4).

## Walking runs with the check, and the quick path split in the game (2026-12-01, 00:52 to 01:08 UTC)

Three attended runs on one route (turn round, walk forward, turn back, walk back to the start), the cost trace on, no frame-time trace, binary from `aea4e295` (the work branch with PR #648's logic); three ambient passes encoded, exit code 0, no refused shaders or GPU errors in each. Logs: `runs/20261201-005238-gjoPOC` (S1), `-010002-E2jUp5` (S2), `-010434-4GCa1k` (S3). The owner cannot go far at 4 fps, so this is movement inside the opening scene, not travel through the world.

**The check (S1: the switch on with `BAREMETAL_TRACE_MIRROR_KEEP_CHECK=1`).** Every replay of a snapshot that had been kept across a pool-table change was followed by a decode of the same record into the same entry, and the two compared (the words the GPU reads, the stamp, the followed range, span, typed and image notes, twin notes).

| | Texture views | Typed buffer views | Differed |
|---|---:|---:|---:|
| Whole run: launch, the world loading, the cell, the walk (2,432 frames) | 828,023 | 425,916 | **0** |
| Of that, the walk (512 frames) | 504,947 | 258,605 | **0** |

The owner saw nothing wrong in the picture in any of the three runs.

**The three runs, a frame, during the walk:**

| | S1: on, with the check | S2: off | S3: on |
|---|---:|---:|---:|
| Frames in the window | 512 | 448 | 384 |
| Frame, median (mean) | 251 ms (281) | 265 ms (274) | 270 ms (278) |
| Pool-table changes / pools released | 1.44 / 0 | 1.41 / 0 | 1.24 / 0 |
| Snapshots kept / dropped at those changes | 7,412 / 20 | 0 / 1,670 | 8,327 / 16 |
| Texture views: replayed / decoded | 5,656 / 1,047 | 4,861 / 1,754 | 5,832 / 1,019 |
| Typed buffer views: replayed / decoded | 10,528 / 1,634 | 9,818 / 1,990 | 10,607 / 1,565 |
| Other replays (null views mostly) | 4,318 | 4,209 | 4,488 |
| Decoded with no snapshot: texture / typed | 1,024 / 1,565 | 1,744 / 1,932 | 1,016 / 1,504 |
| Decoded with a snapshot of an earlier generation still there | 38 | 16 | 7 |
| Decoded because the resource changed | 54 | 52 | 57 |
| Failed mirrors (in the sampled tables) | 0 | 0 | 0 |
| A texture decode, each | 0.6 us | 3.5 us | 0.55 us |
| Mirror path (the trace's sum, less the split parts) | 39.9 ms, with the check's decodes | 41.3 ms | 38.4 ms |

- **Correctness: nothing found.** 1.25 million kept replays agreed with a decode, through the world's load and the walk.
- **The mechanism holds while moving:** the decodes fall from 3,744 to 2,584 a frame and the dear texture decodes go (3.5 us each to 0.55).
- **Frame time: this set shows no gain** (265 ms off, 270 ms on, medians). It is one run a side, off before on with the Mac warming (every per-entry time in S3 is above S2's), and windows of different length, so it neither confirms nor refutes the 6 % of the standing off, on, on, off set. That figure still rests on two runs a side with tracing on. The rules' evidence (three `bench.sh` runs a side, no tracing) does not exist.
- **Not covered:** travel through streamed areas, pools being released (none was in any run here), and the typed views the backend replays when it makes texture-buffer views (`cached_typed`; same mapping dependency as the buffer view that was checked).

**The quick path in the game (S2 and S3; half of the sampled tables time its four parts):** a plain buffer view costs 261 to 269 ns whole. The parts, by their measured shares: resolving the pool mapping 25 % (about 66 ns), dropping the old notes and writing the address, stride and title-range notes 28 % (74 ns), the Metal entry write 27 % (72 ns), the typed and image notes and the stamp 20 % (53 ns). **Nothing dominates.** Each part costs 2.5 to 7 times what it does in the Rosetta benchmark (9, 26, 40 for the fake write, 20 ns), and so do the replay (347 against 122 ns), the classifying (71 against 11 to 15) and the compare (20 against 8 ns an entry): the same factor everywhere says memory and heat, not one slow step.

- **6 to 7 % of quick buffer views name a buffer object** (about 1,950 records a frame, classified at 154 to 163 ns against 69 to 71 for the others). The repeated resource lookups found by reading cost about 0.2 ms a frame here.
- **The benchmark's replay pieces** (`quick_mirror_components_benchmark`, Rosetta): the cache's lookup by the 12 bytes 16 ns, classifying a record that then replays 8 ns, `forget_entry` 20 ns, of a 122 ns replay. A cache indexed by view index would save about a fifth of a replay, about 1 ms a frame in the game by the same factor.

**The path with the switch on (S3), a frame, largest first:** plain buffer views 9.4 ms (35,100 at 269 ns), replays 7.3 ms (21,000 at 347 ns), classifying 5.4 ms, per-table work 4.8 ms, comparing 3.1 ms, the decodes left 2.7 ms, records that are no view 1.4 ms: about 34 ms, spread over 80,000 entries at 0.25 to 0.35 us each.

**What follows for the next step (mine, from these figures):**
1. No single operation in the quick path is worth a switch by itself: the candidates found each save 0.2 to 1 ms of a 265 ms frame (one resource lookup in place of five; a cache indexed by view index; a cheaper hash for the clean-table map).
2. The one structural candidate is one packed state record a slot in place of about ten side tables: the notes and the stamp are 48 % of a quick mirror and a like share of a replay, so halving them would be worth about 4 ms a frame. That is an estimate, the benchmark cannot show it (its memory is warm), and it is a large change to files the rules cap at 50 lines a pull request. Not started.
3. The same host code costs 2.1 to 2.7 times more under Rosetta than native arm64 in every benchmark here (92 to 197 ns, 85 to 122, 8 to 11 to 15). Running the host natively would do more for this path than anything inside it.
4. The mirror path is now about 34 ms of a 265 ms frame. E2's counters put texture sync at about 120 ms of the same frame (`sync_probe` 56, `hold_sync` 50, `sync_prepare` 16): the next expensive thing is there, not in descriptors.

## 1. The pipeline as it is, and where it spends

**How a descriptor reaches the GPU.** When the title makes a view, the host writes a 12-byte record into the 32-byte slot: a tag, a dense index into the host's view list, and that entry's generation (`descriptor.rs`, `record`). Equal views share one index. The title then copies slots into its shader-visible heap with plain stores, which no call reports. At every draw and dispatch, when the work is encoded (`NativeHost::prep`, from `execute`), `remirror_tables` checks each bound table over `max(16, what the shaders' metadata counts)` entries: it reads each record, compares it with the entry's stamp (the record last mirrored, the pool-table generation and the resource epoch), and mirrors the ones that differ. A table already checked in the same `execute` with nothing moved is skipped as clean.

**A frame in the prologue cell (measured in game, run D1 and D2 of 2026-11-30, `main` `1d71c093` and `9cdc28df`, Rosetta, frame-time trace on; medians a frame).** Today's upstream changes do not touch this path, but these are yesterday's runs, not a fresh baseline.

| | a frame |
|---|---:|
| Frame | 229 ms |
| `remirror_tables` (inclusive) | 47.9 ms, 8,370 calls |
| of it the general path (`mirror` timer, which also holds about 4,000 device-announced mirrors) | 27.9 ms |
| Tables checked / skipped as clean | 9,396 / 8,175 |
| Entries checked | 170,131 |
| Entries mirrored again | 79,205 |
| why: new bytes / mappings moved / retry / epoch | 90.2 % / 8.4 % / 1.3 % / 0.1 % |
| Quick path mirrors | 54,512 |
| of them plain buffers / constant buffers / no view | 24,770 / 13,781 / 16,148 |
| General path mirrors in table checks | about 25,000 (79,205 less the quick ones) |
| of them decoded (cache misses): typed buffer / texture | 2,300 / 2,225 (2,041 cold, 2,443 stale) |
| Neighbours, not in `remirror`: device-announced mirrors | 4.7 ms, 18,869 |
| `follow_title_pages` | 5.0 ms, 104,041 entries visited |
| `refresh_spans` | 2.9 ms |

The issue's figures (400,000 slots looked at, 40,000 writes) are from older code and other scenes. Today the check looks at 170,000 entries a frame and mirrors 79,000.

**What `miss_uncacheable` is.** `count_quick` counts every quick mirror under `Miss::Uncacheable` unless the record has a recorded miss reason; the general path counts a record that decodes to nothing the same way. So the 54,664 are: 24,770 plain buffer views and 13,781 constant buffer views, which are left out of the mirror cache on purpose ("just a pool lookup and entry words", `mirror_record`), plus 14,181 records that are not views and 1,967 cleared records. The name suggests a fault; it is the normal path. The real cache misses are the 4,500 a frame in the table above.

**The split of the cost (measured in a benchmark, estimated for the game).** `world_mix_mirror_benchmark` (new, in `mirror_tests.rs`) replays the measured mix through the real `remirror_tables`: 9,400 tables, 16 entries checked, 8 fresh records each (half plain buffers, a fifth no-view bytes, the rest general-path views that repeat). The new cost trace gives its pieces:

| Piece | native arm64 | under Rosetta |
|---|---:|---:|
| Whole frame, untraced | 7.9 ms | 17.8 ms |
| `compare`: records read and compared (the finding) | 0.8 ms, 5 ns an entry | 1.2 ms, 8 ns an entry |
| `classify`: changed records decoded for the quick path | 1.1 ms | 1.9 ms |
| `table`: per-table work (span, clean-table map, borrows) | 0.9 ms | 1.8 ms |
| `quick_buffer` | 2.6 ms, 69 ns each | 6.9 ms, 185 ns each |
| `quick_nothing` | 0.25 ms, 18 ns | 0.5 ms, 34 ns |
| `replay` (general path from the cache) | 2.4 ms, 103 ns | 4.5 ms, 190 ns |
| decoding a typed view / a texture view | 0.2 / 1.1 µs | 0.4 / 1.6 µs |

The trace's pieces sum to within 5 % of the untraced time. The fake backend's entry write is 40 ns of each `quick_buffer` natively, so these are not the game's costs: the game spends 48 ms where the Rosetta benchmark spends 18, the rest being the real Metal backend, cold memory, the cache misses' view creation and the frame-time trace's own counters. **Estimate:** the finding is 1.2 to 3 ms a frame in the game, 2.5 to 6 % of `remirror`, about 1 % of the frame. *Unproven until the cost trace runs in the game.*

## 2. The dense structures that exist, and what they already do

- **`Paged<T>`** (`descriptor/paged.rs`): a table of optional entries in pages of 256 slots, a page made when a slot in it first holds something and never freed. `get`, `slot`, `page_of`, `iter`.
- **`Entries<T>`** (`native/entries.rs`): per-entry host state by slot index, on `Paged<T>`, with a `BTreeMap` as the reference under `BAREMETAL_DENSE_ENTRIES=0` and a cursor that finds a page once for a run of neighbours. A heap keeps about ten of these side by side: stamps (56 bytes a slot), pending retries, spans, twins, depth views, images shown, own buffers, title views, plus two bitsets for typed views.
- **What they bought** (upstream's third pass, benchmark figures): a fresh ring mirror from 256 to about 125 ns, with the quick path and plain record loads.
- **Can they carry dirty bits?** Not for marks made by the title. `Entries` is plain single-threaded state behind the host's lock (`RefCell`); a title thread storing a record cannot touch it. Marks from title threads need atomics and a lock-free way to find the heap, so a separate structure. `Entries` is the right home only for host-side state, which is where the remaining cost is (section 8).

## 3. The candidate architectures compared

**Measured in a benchmark** (`FINDINGS/bench/dirty_tracking.rs`, 2,359,296 slots, 75,200 writes a frame in 9,400 tables, 29 submissions; microseconds a frame, native / Rosetta):

| | Mark only | Mark + find at each table | Mark + drain the whole heap, 29 times | An empty drain |
|---|---:|---:|---:|---:|
| A. Flat bitmap | 178 / 120 | 136 / 162 | 411 / 397 | 8.7 µs |
| B. Paged bitmap (4,096 slots a page) | 119 / 122 | 140 / 166 | 431 / 463 | 9.5 µs |
| C. Hierarchical (a summary bit a word) | 119 / 122 | as A | 162 / 181 | 0.14 µs |
| D. Worklist with a dedup bitmap | 470 / 604 (with its drain) | not applicable | 458 / 667 | 0.005 µs |
| Today's check, a standalone copy of its loop | | 144 / 202 | | |
| Today's check, the real code (`compare`) | | 770 / 1,170 | | |

A mark is one locked `or`: 1.6 to 2.4 ns a write alone, 1.7 ns (native) to 4.2 ns (Rosetta) with four threads marking at once. Repeated writes to one slot coalesce by themselves (the bit is already set).

- **A, flat bitmap.** The cheapest answer to "which entries of this table changed": two word operations a table. 49 KB for 400,000 slots, 152 KB for the 1,245,184-slot heap a log names, 288 KB for 2.36 million.
- **B, paged.** No gain here. The bitmap is already small, and a ring heap touches every page within a lap, so all pages get made. It only pays for a heap that is huge and mostly never written.
- **C, hierarchical.** Worth its second level only when everything written must be found wherever it is in the heap, which is what a shader that indexes the heap needs: 2.5 times cheaper than scanning the flat bitmap at each submission, and an idle submission costs nothing.
- **D, worklist.** The dearest mark (a shared list needs a lock or a queue per thread) and it gives write order, which nothing here needs.
- **E, page-level tracking** (`FINDINGS/bench/page_watch.c`, measured): under Rosetta (4 KiB pages) one write fault with its `mprotect` costs 15.5 µs; a frame's records span about 640 pages, so **9.9 ms a frame**, plus 1.3 µs to re-arm at each submission. Natively 2.7 µs a fault on 16 KiB pages, but the existing watch only works under Rosetta (the lifted arm64 fault handler never calls it). A 4 KiB page holds 128 slots, so the check inside each dirty page is still needed. It costs ten times what it could save.
- **F, store sites:** section 5.

**The ceiling.** The most any of A to D can save is today's `compare` less its own cost: about 0.6 to 1.0 ms a frame in the benchmark. And not all of `compare` can go: 10 % of the mirrors come from stamps gone stale (mappings, retries), not from writes, so each table still has to be checked against the generations.

## 4. Which is most promising

If one is built: **C**, a flat bitmap with one summary level, per heap. Its lower level answers the per-table question as A does; its summary makes "everything written since the last `execute`" cheap. But see section 8: it is not the next thing to build for speed.

## 5. The six store sites

- **They are not known in this repository.** No document or log here names them; the issue cites Windows forks. `BAREMETAL_TRACE_DESCRIPTORS=sites` exists to find them (it lists the title instructions that store into heap pages), and no result of it is recorded. Its limit: it sees the first store into each page per submission only.
- **The machinery to patch them exists.** Load-time patches by image offset, checked against the original bytes and keyed by the executable's BLAKE3 hash (`baremetal-game`, `CodePatch`); trampolines to stubs within 2 GiB (`rosetta_loops.rs`). For the arm64 recompile, the lifter emits C per instruction and already splits a 32-byte store into two 16-byte ones (`lift/vex.rs`), so a per-site call can be emitted there; patches in the mapped image are not executed on that path.
- **Machine cost (estimated from measured parts):** a hook is a jump out and back, a subtract and shift to get the slot, a bounds check against the heap, and the locked `or`: about 3 to 10 ns a store, so 0.2 to 0.8 ms a frame for 79,000 stores. Cheap enough.
- **What makes it safe or not:**
  1. *Completeness.* Any writer that is not one of the patched sites (another copy loop, `memcpy`, a different build of the executable) is invisible. So the check must stay as the fallback, which means the hook saves nothing until coverage is proven. The existing page watch is the tool to prove it: run it with the sites patched and see whether any other site still faults.
  2. *The mark goes after the store* (section 7).
  3. The hook runs on any title thread: no lock, no allocation, and it must find the heap's bitmap through a table that the host can replace while hooks run (the watch already does this with two tables behind sequence counts).
  4. A heap placed in title memory can be written through another mapping of the same pages; a hook that derives the slot from the address would miss that. Fallback again.
- **Verdict:** safe to instrument only together with the existing check, and then it buys correctness (entries outside bound tables), not time.

## 6. Memory and CPU overhead

| | Memory | CPU a frame |
|---|---|---|
| Flat bitmap | 1 bit a slot: 49 KB at 400,000, 152 KB at 1.25 million | marks 0.12 to 0.18 ms; find 0.14 to 0.16 ms (measured) |
| Hierarchical | + 1/64 | marks as flat; a whole-heap drain at each of 29 submissions 0.16 to 0.18 ms in all (measured) |
| Worklist | bitmap + 4 bytes a queued slot (about 320 KB at 80,000) | 0.5 to 0.7 ms (measured) |
| Page watch | none | 9.9 ms under Rosetta (measured) |
| Store-site hooks | a few hundred bytes of stubs | 0.2 to 0.8 ms (estimated) |
| Today's per-slot state, for scale | 56 bytes a stamp, about ten tables, in 256-slot pages | |

## 7. Correctness: what any design must hold to

- **Where the synchronisation points are.** Not the frame and not the recording of a list: `remirror_tables` runs when a held segment is encoded, per draw and dispatch, inside `execute`, which the submitting thread, the timer and fence waits all reach. D1 had 38 `execute` calls and 17 submissions a frame. Dirty state must be consumed there, per `execute`.
- **Clear, then read; store, then mark.** The reader clears a slot's bit before it reads the record; the writer stores before it marks. Then a store is either read, or its mark survives for the next round. Benchmark: three writers against a reader, 29 million slot reads on each architecture, no store lost.
- **Do not skip the mark when the bit looks set.** A writer that loads the bit, sees it set and skips the locked `or` can lose its store: its store may still be in its store buffer while the reader clears the bit and reads the old record. Measured (`dirty_tracking race`, five 1.5 s runs each, about 26 million slot reads a run): on arm64 with relaxed ordering the load-first mark lost a store in 3 runs of 5, the unconditional mark in none (140 million reads). With sequentially consistent bit loads on arm64, and under Rosetta, the load-first mark lost none in 5 runs each; x86's rules still allow the loss, so that is rarity, not safety. The unconditional mark already coalesces repeats, at 1.6 ns a write.
- **Partly written records.** A 32-byte store is one instruction under Rosetta but two 16-byte stores in the recompile, and other copy loops may write bytes. The record is the first 12 bytes; today's check has the same exposure and reads again at the next check. A hook must mark after the last byte.
- **Dirty bits do not replace stamps.** An entry also goes stale when the pool table or a resource changes with the record untouched (8.4 % and 1.3 % of today's mirrors). Either the stamp check stays, or those events mark the affected slots dirty.
- **Failed and put-off mirrors** keep their retry state (`pending_mirror`); a consumed dirty bit must not be the only memory of an entry that still needs work.
- **Heap lifetime.** A bitmap belongs to one heap object and dies with it under the host's lock; hooks running at that moment must not write freed memory (the two-table scheme above).
- **Bindless.** Today an entry outside every bound table's checked span is not mirrored when the title plain-stores it (`native-host.md` says so), and 99.4 % of the mirrors sit under shaders that compute an index or read descriptors as data. `keep_heap_draw_sources` covers part of it by guessing which words are heap indices. Tracking only bound ranges would keep that hole; tracking every store would close it.
- **Records that are data.** 16,000 mirrors a frame are bytes that are no view. They need no GPU entry, and already cost little (18 to 34 ns).

## 8. Recommendation

1. **Do not build dirty tracking for speed.** Measured ceiling: about 1 ms a frame, under 1 % of the frame, and only once every writer is known.
2. **Run the cost trace in the game** (ready, section 9) before choosing the fix. It ranks the real pieces: quick buffers, cache replays, the 4,500 decodes a frame, per-table work.
3. **Where dense structures should pay, in the order the evidence so far suggests** (none built yet; the trace decides):
   - *The stale decodes and mapping re-mirrors.* Any pool-table change makes every stamp and every cached snapshot stale: 6,662 re-mirrors and 2,443 re-decodes a frame, the decodes being the dearest mirrors there are. The pool table already keeps a log of changed ranges (`PoolTable::changed_since`); a stamp that is checked against the ranges that changed, not the global generation, would keep most of them. This borders on buddybot89's #613 (same table, other lines), so it needs a word with them first.
   - *A view-indexed mirror cache.* The record already carries a dense view index, yet the cache is a hash map keyed by the 12 bytes, and plain buffers skip it. A table indexed by view index, validated by generation, makes a replay an index and a copy.
   - *One packed state record a slot* in place of ten side tables, so a mirror touches one cache line of host state.
4. **Keep store-site tracking as a correctness project** for heap-indexing shaders: a hierarchical bitmap drained at each `execute`, hooks at the proven sites, today's check kept as the fallback. First step: one `=sites` run to learn how many sites there are.

## 9. What was built, and the runs to do

**Built (on this branch, not yet a PR):**

- `BAREMETAL_TRACE_MIRROR_COST=1` (`native/mirror_cost.rs`, off by default, in the switch registry and `docs/native-host.md`): times one table check in 16 and logs a `descriptor mirror cost` line a 64 frames: `compare`, `classify`, `table`, `clean`, and each mirror by kind. Test: `the_cost_trace_counts_each_mirror_by_its_kind`. The built game binary carries it.
- `world_mix_mirror_benchmark` (ignored test): the measured frame's mix through the real `remirror_tables`.
- `FINDINGS/bench/dirty_tracking.rs` and `page_watch.c`: the structure and page-fault benchmarks.
- `window.sh` prints the cost line's figures.

**Checks:** `baremetal-gpu` lib 897 passed, 0 failed, one test at a time (the documented way; `BAREMETAL_AMBIENT=0`); `baremetal-core` and `xtask` tests pass; `cargo xtask policy` ok; Windows clippy (`-D warnings`) and `tools/macos/clippy-macos.sh` clean; rustfmt clean on the new file. Run in parallel instead, `own_buffer_backing_memory_waits_for_in_flight_work_and_idle_heap_flush` fails now and then (once in five runs here) on a process-wide counter that other tests move; it was not seen in three parallel runs without the new test, so the new test shifts the timing, but it makes no own-buffer wrap itself.

**Runs to do (each attended, a 3-minute window in the cell):**

| Run | Command | What it settles |
|---|---|---|
| E1 | `BENCH_NO_FRAME_TRACE=1 BAREMETAL_TRACE_MIRROR_COST=1 FINDINGS/scripts/bench.sh E1` | The in-game split: how much is finding, how much each kind of mirror |
| E2 | `FINDINGS/scripts/bench.sh E2` | A fresh baseline of the counters on current code |
| E3 | `BENCH_NO_FRAME_TRACE=1 FINDINGS/scripts/bench.sh E3` | The frame time with no trace, beside E1, for the trace's own cost |
| E4 | `BENCH_NO_FRAME_TRACE=1 BAREMETAL_TRACE_DESCRIPTORS=sites FINDINGS/scripts/bench.sh E4` | The store sites: how many, and whether six carry the writes |

The cost line appears with the first frame log, a few seconds after launch (`tables=0` until the world draws), so the first seconds of E1 show whether it fires.

**Not measured, and why:** unique dirty slots, duplicate writes and store-site interceptions a frame need the hooks or E4; time in `mirror_quick` and `mirror_record` in the game needs E1 (the benchmark figures above use a fake backend); the effect of any fix on frame time needs a prototype and paired runs.
