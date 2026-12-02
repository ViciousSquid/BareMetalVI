## What this changes

Refs #537

**The problem.** The mirror cache keeps, for each descriptor record it has decoded, a snapshot that later mirrors of the same record replay. `NativeHost::refresh_spans`, which starts every `execute`, dropped *every* snapshot made under an earlier pool-table generation as soon as the generation moved. In the steady world the pool table changes about twice a frame (streaming) with no pool released, so the frame's working set of about 3,100 records was dropped and decoded again about twice a frame: about 4,000 decodes a frame at 1.7 us (a typed buffer view) to 3.7 us (a texture view) on an M5 Air under Rosetta, against 0.25 us for a replay. Measurements: https://github.com/BareMetalVI/BareMetalVI/issues/537#issuecomment-7296137771

**Why unrelated changes destroyed valid snapshots.** A snapshot is stamped with the pool-table generation it was made under, and the generation is one number for the whole table. Any mapping change anywhere moves it, so a remap in one corner of title memory threw away the snapshot of a texture view, which does not depend on the pool table at all, and of a buffer view over pages nobody touched.

**What the change does.** With `BAREMETAL_MIRROR_CACHE_KEEP=1` (an experiment, off by default), a snapshot from an earlier generation stays, stamped with the new generation, when the change cannot have touched it. Without the switch nothing changes: the purge is the same code moved from `host.rs` into `mirror_cache.rs` (`drop_moved_snapshots`).

**How it decides whether backing memory was affected.** The pool table already logs the title ranges whose mappings changed (`PoolTable::changed_since`, which `follow_title_pages` and `refresh_spans` use). Two kinds of snapshot are judged; everything else is dropped as before:

- *A buffer view over title memory in one pool run or a wrap.* The snapshot carries the view's followed range. It stays when no logged range reaches that range, rounded out to the title's 64 KiB pages (the rounding `refresh_spans` uses). Before its next replay it takes the signature of its mappings again, since a mapping cut beside the view changes the signature though the view's own pages did not move, and `follow_title_pages` compares it.
- *A view of one registered texture.* Its decode reads the texture the host registered under the view's resource and never the pool table; the stamp's resource version already says when that registration changes.

**How resource and span lifetime stay safe.**

- A snapshot whose resource was registered again since is dropped at the purge (it could never replay), so it does not hold the old texture or buffer until its record comes round again.
- A released texture or buffer drops its snapshots at once, as before (`forget_cached_resource`).
- A view through a span is never kept; spans keep their own version check.
- A null view left for an unmapped gap, and a view that names no single resource, are never kept.
- While a released pool is still to be forgotten, nothing is kept, and `forget_released` then drops what names the pool's buffers, as before. So no kept snapshot outlives its pool.
- When the change log does not reach back to the last look (16,384 changes), nothing is kept.

**The one assumption** is the second kind above: that a texture's registration changes whenever what its entry must show changes. It is a statement about this host's code, not about the console, and the tests hold it against the fake backend only.

**Not in this PR:** the in-process cost trace the measurements came from (it hooks into `native/host.rs` and `glue.rs`, where agents add no diagnostics) and any docs text (`docs/native-host*.md` are frozen); `docs/switches.md` is regenerated.

**Size:** 113 changed non-test lines; `native/host.rs` gets one line fewer (four added, five removed: a field, its initialiser, and a call in place of the inline purge).

## Evidence

- **Speed change:** the three `bench.sh` runs a side that the rules ask for **do not exist yet**, so this is a draft and claims no frame-rate gain. I have no bench scene profile yet (my runs are attended, from the intro).

  What exists, as a first measurement only (base M5 MacBook Air 24 GB, Rosetta, prologue cell, standing still, 3-minute windows, off, on, on, off, 2026-11-30): frame 269, 250, 255, 267 ms median; the mirror path 54.2, 46.5, 45.0, 51.5 ms a frame; texture decodes 1,802, 1,088, 1,074, 1,866 a frame. That was a prototype of this change on `main` f546486a (before #613), with a trace that is not in this PR, and without the purge of snapshots whose resource was registered again. Details in the #537 comment linked above.

  Synthetic (`world_mix_mirror_benchmark`, added here, ignored; native arm64, a fake backend, two pool-table changes a frame, three runs): 9.6 to 10.1 ms a frame without the switch, 7.8 to 8.0 ms with it. A benchmark, not a game result.

- **The tests** (in `mirror_tests.rs`), each run against a host that keeps and a host that drops, with the same backend entries required of both:
  - `a_pool_change_keeps_the_snapshots_it_cannot_have_touched`: unchanged and changed mappings (another pool; a 64 KiB piece cut out of one mapping), a texture registered again, a texture released.
  - `a_view_over_two_mappings_goes_when_either_changes`: a view across two mappings of one pool run, and a view through a span.
  - `snapshots_go_when_the_change_log_does_not_reach_back`: 16,400 changes between two looks.
  - `a_released_pool_leaves_no_kept_snapshot`: a pool released while GPU work is in flight, then the range mapped on another pool.
  - `kept_snapshots_match_the_dropping_host_through_random_changes`: 2,500 random steps of record writes, remaps, unmaps, pool releases, span changes, buffer and texture releases and replacements; after every step the same entries with their details, stamps, pending retries and per-entry notes.
  - Broken on purpose three ways (every buffer view counted as untouched; no re-signing; the pending release and the log's reach ignored), each is caught by at least two of these tests.

## Commands run and the tail of each output

```
$ tools/macos/verify.sh full        # on 8c4ee695; every suite with --test-threads=1, BAREMETAL_REQUIRE_GPU=1; gpu, metal, shader and rt native arm64, hle/loader/app x86_64 under Rosetta
== native baremetal verification gate (full) ==
suite-hle      ... PASS (509 passed, 0 failed)
suite-shader   ... PASS (632 passed, 0 failed)
suite-rt       ... PASS (14 passed, 0 failed)
suite-metal    ... PASS (187 passed, 0 failed)
suite-gpu      ... PASS (900 passed, 0 failed)
policy         ... PASS (0 passed, 0 failed)
clippy-mac     ... PASS (0 passed, 0 failed)
clippy-mac-x86 ... PASS (0 passed, 0 failed)
clippy-win     ... PASS (0 passed, 0 failed)
== gate PASSED ==

$ cargo test --workspace --locked --no-run
  Executable unittests src/lib.rs (target/debug/deps/baremetal_shader-6302efda4b9050fa)
  Executable unittests examples/sweep.rs (target/debug/examples/sweep-5dcfc1228c99c293)
  Executable unittests src/main.rs (target/debug/deps/xtask-38d59a2c2c2c5057)

$ tools/macos/clippy-macos.sh
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.10s

$ cargo xtask policy
asset policy: 650 files ok

$ cargo xtask switches && cargo xtask switches --check
wrote docs/switches.md: 293 switches
switch check: 44 warning(s), 293 switches in the registry     # advisory; none names the new row (--verbose)

$ cargo test --release -p baremetal-gpu --lib -- --test-threads=1 a_pool_change_keeps a_view_over_two_mappings snapshots_go_when a_released_pool_leaves_no kept_snapshots_match
test a_pool_change_keeps_the_snapshots_it_cannot_have_touched ... ok
test a_released_pool_leaves_no_kept_snapshot ... ok
test a_view_over_two_mappings_goes_when_either_changes ... ok
test kept_snapshots_match_the_dropping_host_through_random_changes ... ok
test snapshots_go_when_the_change_log_does_not_reach_back ... ok
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 913 filtered out

$ cargo test --release -p baremetal-gpu --lib -- --ignored --nocapture world_mix_mirror_benchmark     # three times
world mix, 2 pool-table changes a frame, snapshots kept: false: median 9.81 ms a frame (130.4 ns a fresh record, 75200 fresh a frame)
world mix, 2 pool-table changes a frame, snapshots kept: true: median 7.98 ms a frame (106.1 ns a fresh record, 75200 fresh a frame)
world mix, 2 pool-table changes a frame, snapshots kept: false: median 10.08 ms a frame (134.1 ns a fresh record)
world mix, 2 pool-table changes a frame, snapshots kept: true: median 7.91 ms a frame (105.2 ns a fresh record)
world mix, 2 pool-table changes a frame, snapshots kept: false: median 9.62 ms a frame (128.0 ns a fresh record)
world mix, 2 pool-table changes a frame, snapshots kept: true: median 7.78 ms a frame (103.4 ns a fresh record)
```

## Switch

`BAREMETAL_MIRROR_CACHE_KEEP`: Bool, default off, experiment, owner issue #537, expires 2026-12-15 (14 days) with a bench verdict in #537, or it is deleted. Read through the registry (`switches::MIRROR_CACHE_KEEP`). It adds one row (292 to 293); the rules say the number must not rise, so if that holds for experiments too, say which row should go or whether this should land without a switch.

## Checklist

- [x] No game files, game code, disassembly listings, dumps or SDK files are included
- [ ] I read the diff myself (agent-written code included), and no review is left unanswered
- [x] Guesses about undocumented console behaviour are marked in the code with a comment that cites an issue number (none here: the change is about this host's cache, not console behaviour)
