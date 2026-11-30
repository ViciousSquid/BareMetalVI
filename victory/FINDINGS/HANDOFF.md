# VIctory macOS — Investigation handoff

**Updated:** 2026-11-30
**Repository:** `victory/` of ViciousSquid/BareMetalVI (private), since 2026-11-30; before that ViciousSquid/VIctory-macOS (retired). The fork's current handoff is the repository's top-level `FINDINGS/README.md`.
**Purpose:** Continue the Rosetta compatibility and Apple Silicon performance investigation from the current evidence. Read this file, then the report and captures in FINDINGS/.

## Start here

1. Read [FINDINGS/finding.md](FINDINGS/finding.md) for the full investigation history, executable identity, fault analysis, generated patches, launch configuration and the latest telemetry addendum.
2. Read [FINDINGS/results.txt](FINDINGS/results.txt) for the earlier process CPU/RSS capture, memory-pressure snapshot and truncated sample-profiler excerpt.
3. Read [FINDINGS/results2.txt](FINDINGS/results2.txt) for the complete 30-second powermetrics capture.

The diagnostics are now grouped under FINDINGS/. The root-level results.txt, results2.txt and FINDINGS.md have been moved; the canonical findings document is now FINDINGS/finding.md.

## Current execution status

- **Current baseline (2026-11-30, merged tree):** `VICTORY_SET=24gb`, `--console series-s`, `VICTORY_UPSCALER=6`, 1280x720: about 290–330 ms a frame (3.0–3.4 fps) in the prologue cell with a warm shader cache; the Air slowed 13 % over 40 minutes of runs from heat alone.
- **BareMetalVI** (no Wine, own Metal backend, zero-copy) is the root of this repository (this folder is `victory/` in it) and ran the same prologue cell at 239 ms (4.2 fps) in its first run, with Metal reporting only about 86 ms of GPU execution a frame; host CPU work under its central lock (169 ms) is its limit. Round 2 (BM, A, A, BM, 2026-11-30) compared them: BareMetalVI 202 and 237 ms (mean 4.6 fps) against VIctory 318 and 322 ms (mean 3.1 fps), about 1.45x the frame rate at the same scene; picture quality not yet compared (finding.md 14.10). The user's goal is a fork reaching 15+ fps on this Mac, combining both code bases where appropriate. **Decided 2026-11-30: the fork is based on BareMetalVI** — private repository ViciousSquid/BareMetalVI (`main`; `upstream` = BareMetalVI/BareMetalVI); since the same day this VIctory-macOS tree lives in its `victory/` folder, one repository for both. Its `FINDINGS/README.md` carries the goal, baseline, picture comparison and next tasks; performance work continues there, with this repository as the picture-correctness reference.
- Tested game build: 1.0.2.1. Runs up to the morning of 2026-11-30 were on pre-merge code. From the afternoon of 2026-11-30 the game runs on the merged tree with the **Series S** profile; see finding.md section 14 for those runs.
- **Series S needs `VICTORY_UPSCALER=6` at 1280x720.** Without it FSR4 refuses the size and the 3D scene stays black behind the credits (finding.md 14.3).
- **Game runs are attended.** The user starts the unskippable intro by hand and must be at the Mac for every run; prepare a run, then ask before starting it. Use [FINDINGS/scripts/bench.sh](scripts/bench.sh) and [mark.sh](scripts/mark.sh).
- Tested executable BLAKE3 hash (what VIctory checks, `apps/victory/src/run.rs`; earlier versions of this file called it SHA-256): b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93.
- Platform: Apple M5 MacBook Air with 24 GB unified memory, macOS Tahoe.
- The user reported visible rendered frames at approximately 4 FPS after enabling fault tracking and applying generated wide-store manifests to both the main image and xboxbvhbuilder.dll.
- The current investigation phase is performance profiling and repeatability, not speculative addition of individual Rosetta fault addresses.

## Repository state — 2026-11-30

- The fork's `main` was merged with upstream `pragyaangaur/VIctory-macOS:main` (235 commits) and pushed as merge commit `d55ca7d`. The merge had no conflicts. The fork is 0 commits behind upstream and differs from it only in `FINDINGS/`, `Launch.sh`, `args.txt`, `docs/updating-macos.md` and the two manifests under `runtime-patches/`.
- The `patch/runtime-patch-data` branch was not changed. It is one commit on an older base, and both of its manifests are already in `main` byte for byte.
- The merged tree builds for `x86_64-pc-windows-gnullvm`. `tools/macos/test-wine.sh -p victory-gpu --lib -- --skip tiled_tests` gave 854 passed, 1 failed, 45 ignored. The failure, `bindless::tests::worker_width::heap_worker_limits_ready_backing_width_and_resumes_after_drain`, passed three times out of three when run alone, so it appears load-dependent. Its cause has not been investigated.
- `setup.sh` was re-run on the merged tree in the worktree `claude/victory-game-optimization-cbfbbf` (Wine rebuilt for the new fullscreen-mask patch). The main checkout is still at pre-merge `b7ee975` with its own pre-merge build. Upstream's `victory-metal` crate and the optional winemetal step (`VICTORY_WINEMETAL=1`) have not been installed or exercised.
- The game has been run on the merged tree (three warm-up runs, finding.md 14.5); no controlled baseline exists yet. Measurements in the sections below this one are pre-merge.
- Upstream generates the wide-store lists itself into `<cache>/wide/`. They match `runtime-patches/` for the main image and `xboxbvhbuilder.dll`, and add `libhttpclient.gdk.dll`, `bink2scarlett.dll` and the Series S upscaler, so leave `VICTORY_PATCH_WIDE`/`VICTORY_PATCH_WIDE_DIR` unset (finding.md 14.2).
- Upstream has its own M5 Air (16 GB) study, `docs/m5-air.md`: warm prologue cell at 331 ms (Series X), GPU, preparing and copy-back running one after another, and the CPU side not the limit (56 ms a frame with draws left out). Read it before choosing an optimisation.

### What upstream now contains

Read from upstream's `docs/backend.md` and `crates/victory-gpu/src/backend.rs` after the merge; none of it was exercised in this investigation:

- `HostCommands` (buffer copies, buffer barriers, shader-write barriers), `HostCompute`, `HostTextures`, `HostGraphics`, `HostRenderTargets` and `HostPresent` traits, each marked done or partial in that document.
- `HostMemory::title_buffer` and `make_title_memory_resident` for title memory in place, which the document marks done.
- A `victory-metal` crate that reaches Metal through DXMT's winemetal bridge, with a test (`crates/victory-metal/tests/no_copy.rs`) that wraps 64 KiB of `VirtualAlloc` memory in a Metal buffer without a copy. It needs no game files and needs `tools/macos/install-winemetal.sh` to have been run.
- A `VICTORY_HOST` selection switch; D3D12 remains the default and the Metal host is described as planned.
- GPU texture detiling is listed there as still to come.

A local, unpushed branch `backup/hostcommands-local-371363a` holds an earlier, independent attempt at a `HostCommands` trait and a "zero-copy coverage" frame-report line. It conflicted with upstream's own traits in 13 files and was left out of the merge. Upstream's version supersedes the trait; the coverage line would need re-applying by hand if it is wanted.

## WARNING: `VICTORY_PHYSICAL_TILES=1` and a full system reset

On 2026-11-30 the test Mac (M5 MacBook Air, 24 GB) reset about two and a half minutes into a run started with `VICTORY_PHYSICAL_TILES=1` added to the known-good configuration. The panic report reads "SOCD report detected: (iBoot panic)" with boot faults `wdog,reset_in_1` and no stackshot: a hardware watchdog reset with no kernel backtrace.

- The switch was the only difference from the baseline run that preceded it, which had reached the in-world scene without a Rosetta error.
- Causation is **not** proven. There is no backtrace, the run's log was lost in the reset, and the run was not repeated.
- The switch is off by default upstream, and `docs/macos.md` records it only on an M1 Max.
- Leave it off on this machine. Do not repeat the run to confirm the cause without accepting that it may reset the machine again and lose unsaved work.
- Write run logs somewhere that survives a restart (for example under the checkout's git-ignored `target/`), not under `/tmp`.

## Zero-copy coverage measured on 2026-11-30 (pre-merge code)

A temporary frame-report line counted, at submission time, the bytes of title memory asked of zero-copy aliases against the bytes asked of host copies. With the known-good configuration (fault tracking on, both wide-store manifests, `VICTORY_FLIGHT1=1`) and default aliasing:

| Measure, in-world, median of 14 five-second reports | Median | Range |
|---|---:|---:|
| Frame rate | 2.7 fps | 1.8–5.3 |
| Frame time | 369 ms | 187–546 |
| Host preparing (CPU) | 156 ms | 61–238 |
| Title-memory copies | 48 ms, 84 MB | 20–97 ms |
| Texture preparation | 78 ms, 23 MB | 2–208 ms |
| Host submission-to-landing wall time ("on the GPU") | 138 ms | 93–159 |
| Copying back | 25 ms | 12–46 |
| Draws per frame | 3,400 | 1,219–4,682 |
| Draws dropped without a host pipeline | 350 | 142–1,024 |
| Title memory aliased zero-copy (live) | 4,821 MB in 9 regions | constant |
| Title memory held as host copies (live) | 2,452 MB | 2,280–2,805 |
| Title memory asked per frame, read in place | 0 MB | — |
| Title memory asked per frame, through host copies | 2,568 MB | 2,037–2,815 |

- The 4.8 GB of `mach_vm_remap` aliases were never what submissions asked for: 0% of the bytes asked were read in place.
- The refreshed-copies lines showed why. The memory the GPU reads is mostly mapped section views of the title's physical pages, often shown at several addresses, and the default aliasing only remaps private `XMemVirtualAlloc` commits.
- Most of the held copies were "loose windows" (about 1.7 GB in roughly 4,400 windows). In the pre-merge code, `shadow::loose` always made a copied host buffer and did not consult `tiled::make`, so even with physical tiles on, loose windows would not have been read in place. Whether upstream's merged code changes this has not been checked.
- The categories overlap (copies and texture preparation are inside "preparing") and must not be summed. "On the GPU" is wall time from submission to landing, not GPU execution time.
- The asked bytes count every range a submission names, so overlapping ranges are counted more than once; it is a volume of requests, not distinct memory.
- The raw log for this run was lost in the reset described above. These figures were transcribed from it beforehand and cannot be re-derived.
- One Wine diagnostic from that run recorded 8.6 GB of file-backed memory dirtied in 389 seconds and a footprint growing from 6.5 GB to 13.8 GB.

## Compatibility fix already established

The earlier recurring Rosetta synchronous-exception path was associated with unaligned 256-bit stores encountered while fault-based title-memory tracking was enabled. The broad generated manifests were applied successfully in the tested run:

| Patch path | Sites applied | Refused |
|---|---:|---:|
| Masked/vector-store patcher on main image | 1,234 | No refused count in supplied summary |
| Generated wide-store manifest for main image | 117,413 | 0 |
| Generated wide-store manifest for xboxbvhbuilder.dll | 122 | 0 |

The two wide-store manifests total 117,535 entries and are associated with upstream [PR #656](https://github.com/pragyaangaur/VIctory-macOS/pull/656). The exact launch configuration and source locations are documented in FINDINGS/finding.md.

Treat this as mitigation for the tested executable and observed run, not a guarantee that every possible Rosetta exception is fixed for all scenes or future builds.

## Latest hardware evidence

The 30-second results2.txt capture contains one-second samples from 04:07:50 to 04:08:19 UTC:

- Wine PID 48560 averaged 2,841 CPU ms/s (~2.84 logical-core equivalents).
- Two MTLCompilerService processes averaged 2,985 CPU ms/s combined (~2.99 core equivalents).
- ReportCrash averaged 930 CPU ms/s (~0.93 core equivalent), but this is not evidence that the Metal compiler crashed.
- GPU hardware active residency averaged 7.95%, ranging from 0.41% to 23.16%; GPU power averaged 126 mW and peaked at 859 mW.
- CPU power averaged 13.59 W.

Interpretation: substantial host CPU and Metal compiler-service activity is present, while the GPU is mostly idle across this capture but does become active intermittently. This points toward CPU-side runtime/driver/compiler work as a major lead. It does **not** establish that Metal compilation is the sole cause, that the GPU can never bottleneck, or that the 4 FPS result is caused by one component.

### Important correction: no Metal compiler crash

The user's DiagnosticReports search returned no matching compiler crash report, and the user confirmed that MTLCompilerService is not crashing. Do not repeat the earlier suspicion that the compiler is crashing. A ReportCrash process appears in powermetrics, but its presence alone does not identify a crashed process or establish a link to MTLCompilerService.

## Measurement caveats

- results.txt and results2.txt were captured about five minutes apart. Do not correlate their PIDs or per-process values as simultaneous measurements.
- results.txt contains a 30-second process sampler and only a truncated sample-profiler excerpt (first 140 lines). Its visible stack excerpt is dominated by AppKit and Wine/Rosetta syscall-dispatch frames, not useful gameplay hotspots.
- results2.txt is the complete 30-second hardware telemetry stream, not a full Instruments trace.
- GPU residency is a hardware activity indicator, not a direct per-frame GPU execution-time measurement.
- Keep host submission/fence wall time distinct from physical GPU execution time. The existing backend notes explain that D3D12 timestamp queries may not provide useful advancing timestamps on this macOS/D3DMetal path.
- The previous memory-pressure capture showed substantial available system memory; do not assume that 24 GB unified-memory capacity itself is the current bottleneck. Measure the relevant per-process footprint, allocations, copy traffic and eviction/recreation behaviour together.

## Next tasks, in order

0. ~~Re-establish everything on the merged tree first.~~ Done 2026-11-30 (finding.md 14.1, 14.5): setup re-run, patch counts and zero refusals confirmed, shader cache warmed for Series S. Keep `VICTORY_PHYSICAL_TILES` off (see the warning above).
1. ~~Establish a reproducible baseline.~~ Round 1 done 2026-11-30 (finding.md 14.6): `VICTORY_SET=24gb` + Series S + `VICTORY_UPSCALER=6` at 1280x720 ran the prologue cell at 290 and 328 ms (mean 309 ms, 3.2 fps), about 10 % faster than the pre-merge switches (348 and 335 ms). This is the baseline. Next: single switches against it in A, A+x, A+x, A rounds from a cool Mac, starting with `VICTORY_FLIGHT1=1` and `VICTORY_AMBIENT=1` (finding.md 14.7).
2. **Synchronise the measurements.** Capture the VIctory log, process CPU/RSS, full powermetrics output and a useful process profile over the same interval. Record start/end timestamps and PIDs.
3. **Test cold versus warm pipeline compilation.** Run once with the existing cache state, then repeat the same scene with the cache retained. Compare MTLCompilerService CPU time, pipeline creation counters, GPU residency and FPS. Do not delete caches as part of the comparison.
4. **Identify actual Wine CPU hotspots.** The previous macOS sample excerpt is not sufficient. Capture a full profile or use Instruments/targeted runtime markers if Rosetta/Wine stack unwinding hides the real functions.
5. **Check whether the GPU receives work consistently.** Correlate command submission, pipeline readiness, dropped draws, GPU active residency and rendered frames. Do not infer GPU saturation from CPU-side submission time.
6. **Only then choose an optimisation.** Candidate areas include pipeline cache/readiness and compilation scheduling, Wine/runtime CPU work, memory shadow/copy preparation, texture staging and GPU workload. Change one variable at a time.

## Do not regress the known-good configuration

- Keep fault tracking enabled for the tested compatibility path.
- Verify the wide-store patched/refused counts of the executable and every title DLL on every test run, and that no "no list of this image" warning appears.
- Preserve the tested executable hash and patch configuration during performance comparisons.
- Do not add guessed fault RVAs or widen patching further without a reproducible fault and instruction/module attribution.
- Do not describe the current evidence as proof that the game is GPU-bound, compiler-crashing, or memory-capacity-bound.
- Do not describe the 2026-11-30 reset as proven to be caused by `VICTORY_PHYSICAL_TILES=1`; it is the leading suspect on timing alone.

## Relevant implementation locations

- apps/victory/src/run.rs — executable identification, patch selection and startup diagnostics.
- crates/victory-gpu/src/watch.rs — Rosetta detection and fault-based title-memory tracking.
- crates/victory-loader/src/masked.rs — masked/vector-store patching.
- crates/victory-loader/src/wide.rs — wide-store validation and splitting.
- crates/victory-loader/src/windows.rs — title-owned DLL mapping and per-image manifest application.
- crates/victory-gpu/src/memory.rs and crates/victory-gpu/src/host.rs — title-memory shadows and host-copy preparation.
- crates/victory-gpu/src/alias.rs — `mach_vm_remap` aliasing of private title memory, and the CPU-visible heaps behind `VICTORY_PHYSICAL_TILES`.
- crates/victory-gpu/src/tiled.rs — title buffers read in place on physical pages (`VICTORY_PHYSICAL_TILES=1`; see the warning above).
- crates/victory-gpu/src/backend.rs and crates/victory-metal — upstream's host traits and the Metal bridge crate.
- crates/victory-gpu/src/shadow.rs — low-memory host-copy release/recreation.
- crates/victory-gpu/src/texture.rs — texture preparation and staging.
- crates/victory-gpu/src/pipeline/schedule.rs and crates/victory-gpu/src/pipeline/make.rs — asynchronous host-pipeline compilation and dropped-draw scheduling.
- docs/backend.md — host backend traits, their status, and the Metal bridge. Rewritten upstream; re-read it after the merge.

## Privacy note

The current copies of the diagnostic files were sanitised before being placed in FINDINGS/. The earlier unsanitised versions may still be present in Git history from commits preceding the sanitisation. Rewriting public history is a separate operation and should be coordinated carefully; do not claim historical copies have been erased.
