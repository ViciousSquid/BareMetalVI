# VIctory macOS — Rosetta runtime findings

**Updated:** 2026-11-30 (section 14 added: first runs on the merged tree, Series S; sections 1–12 describe runs up to 2026-11-28)  
**Platform:** Apple M5 MacBook Air, 24 GB unified memory, macOS Tahoe  
**Game build:** 1.0.2.1  
**Game executable BLAKE3 (VIctory's build hash; not SHA-256):** \`b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93\`  
**Investigation source revision:** \`87917243b0560571e9ff8ab39479031cc5e4b70c\` (\`8791724\`)  

----

branch: https://github.com/ViciousSquid/VIctory-macOS/tree/patch/runtime-patch-data works at 4FPS on Macbook Air M5 

run VIctory's `setup.sh` first
then use `Launch.sh` and select the EXE

----


## Current result

**The game now runs with visible rendered frames without the recurring Rosetta crash, at approximately 4 FPS.** This is the latest user-reported runtime result.

The change that got past the recurring crash was to enable fault-based title-memory tracking and apply generated wide-store patch lists to both the main executable and the title-owned \`xboxbvhbuilder.dll\`.

The runtime confirmed that the generated lists were applied:

| Runtime patch path | Sites applied | Refused |
|---|---:|---:|
| Main executable — masked/vector-store patcher | 1,234 | No refused count in the supplied summary |
| Main executable — generated wide-store list | 117,413 | 0 |
| \`xboxbvhbuilder.dll\` — generated DLL wide-store list | 122 | 0 |

The two generated wide-store manifests contain **117,535 entries** in total. They are contributed upstream in [PR #656](https://github.com/pragyaangaur/VIctory-macOS/pull/656).

This is a meaningful change in execution status: the earlier run repeatedly stopped on Rosetta synchronous exceptions; with both wide-store lists applied, the inspected log no longer contained a later \`rosetta error:\` line, actual frames were visible, and the latest run remained active at about 4 FPS.

The crash issue is therefore **mitigated for the tested build and observed run**, not proven impossible in every scene or future session. Performance is still poor. A 4 FPS result is approximately 250 ms per frame and is not yet a usable performance target.

## Executive summary

The investigation began with the game reaching world startup but rendering either a black window with audio or extremely slowly. Initial frame reports were approximately **0.1–0.2 FPS**, with multi-second frame times and very large title-memory copy volumes.

The first run had fault-based title-memory tracking disabled. Victory consequently refreshed title-memory copies wholesale rather than relying on changed-page tracking. The supplied baseline reports showed approximately **27–28 GB of title-memory copy traffic per reported frame**, alongside expensive texture preparation.

Enabling fault tracking exposed a Rosetta limitation: certain unaligned 256-bit AVX stores could not be resumed after a guarded-page synchronous exception. The faults were not limited to the main executable. One recurring fault was attributed to the title-owned \`xboxbvhbuilder.dll\`.

The investigation moved from chasing individual faulting instruction addresses to generating complete wide-store manifests for the relevant images. At runtime, Victory's existing patcher split the listed 256-bit stores into 128-bit halves. The main-image list applied 117,413 sites, and the DLL list applied 122 sites, both with zero refusals.

After both lists were active, the observed process progressed into actual rendering without the previously recurring Rosetta exception. The current user-reported result is approximately 4 FPS. The primary remaining task is now performance profiling, not further speculative fault-site patching.

## 1. Test identity and baseline behaviour

The tested executable was identified as:

- **Game build:** Series 1.0.2.1
- **BLAKE3** (labelled SHA-256 before 2026-11-30; the file's SHA-256 is `e95020b2fa4a721db3df59fdecf75621730ac559d8835252f6c3b658d5a08993`): \`b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93\`
- **Main image base in the captured runs:** \`0x6fffed550000\`
- **Preferred image base:** \`0x140000000\`
- **CLWB handling:** eight loops were made NOPs.

The initial warm log showed that Victory was doing substantial work before the rendering failure:

- D3D12 host pipelines were being created.
- Shader translation was progressing.
- DirectStorage read batches were completing.
- Host mesh pipelines were being created.
- The game reached world-stage frame reports.

The window was initially black while audio was audible. The early frame reports showed approximately 0.2 FPS and 0.1 FPS, with frame times of 4.38 seconds and 7.95 seconds.

Those early samples also reported approximately 27,018.7 MB and 28,092.7 MB of title-memory copies per frame. This was the key performance lead before the Rosetta fault-tracking work began.

## 2. Why fault tracking mattered

The initial startup explicitly reported:

~~~text
fault tracking off (title memory copied whole;
VICTORY_FAULT_TRACKING=1 turns it on, which also patches the stores Rosetta cannot resume)
~~~

Victory's normal title-memory tracking uses guarded 64 KiB pages to identify which pages have changed. The host can then refresh only the changed portions of title memory instead of copying every tracked range wholesale.

With fault tracking off, the supplied baseline logs show very large copy volumes. Enabling tracking was therefore important for reducing memory-copy overhead, but it also required the runtime to deal with Rosetta's inability to resume certain AVX stores after a synchronous page fault.

The relevant implementation is in:

- \`crates/victory-gpu/src/watch.rs\` — fault-tracking selection, Rosetta detection and store-patching requirement.
- \`crates/victory-loader/src/masked.rs\` — masked/vector-store scanning and trampoline patching.
- \`crates/victory-loader/src/wide.rs\` — validation and runtime splitting of plain 256-bit stores.
- \`apps/victory/src/run.rs\` — startup selection, patch configuration and diagnostics.

Fault tracking does not mean every title-memory range becomes page-tracked. Some memory remains on whole-range copy paths, so tracking is not expected to eliminate all memory-copy work.

## 3. Rosetta fault investigation

With fault tracking enabled, the recurring error was:

~~~text
rosetta error: unexpectedly need to EmulateForward on a synchronous exception
~~~

The exception reports supplied an x86 instruction pointer (RIP), ARM program counter, and instruction bytes. Converting the reported RIP to an image-relative address, then inspecting the bytes in the corresponding cached image, identified unaligned 256-bit \`vmovups\` stores.

### 3.1. Main-executable faults

The initial tracking-enabled runs identified a sequence of stores in the main executable:

| Main-image RVA | Decoded instruction |
|---|---|
| \`0x22f7e6\` | \`vmovups [r12+0x60], ymm0\` |
| \`0x22f7ed\` | \`vmovups [r12+0x40], ymm0\` |
| \`0x22f7f4\` | \`vmovups [r12+0x78], ymm0\` |

Later exceptions identified another pair of candidate stores:

| Main-image RVA | Decoded instruction |
|---|---|
| \`0xdd821a\` | \`vmovups [rax+0x320], ymm0\` |
| \`0xdd8222\` | \`vmovups [rax+0x340], ymm0\` |

A further reported instruction decoded as:

~~~asm
vmovups [rsi], ymm4
~~~

Its candidate main-image RVA was \`0x4f48e54\`, using the main-image base confirmed in that investigation sequence.

The instruction bytes and image-base arithmetic established that these faults were associated with plain 256-bit stores. Adding individual RVAs one at a time advanced the patch count, but another store could fault later. The investigation therefore moved to generating a complete list of eligible wide-store sites in the cached image.

### 3.2. DLL fault attribution

Patching the main executable alone did not clear the recurring exception. A later fault occurred at:

~~~text
x86_rip=0x6fffed474b2f
~~~

The module trace identified the cached image \`victory-image-2d3fbea0ca5034e7.dll\`, mapped at \`0x6fffed460000\`, as the title-owned \`xboxbvhbuilder.dll\`.

The module-relative fault address is:

~~~text
0x6fffed474b2f - 0x6fffed460000 = 0x14b2f
~~~

The faulting instruction at DLL RVA \`0x14b2f\` was:

~~~asm
vmovups [rax], ymm0
~~~

This established that the recurring exception was not confined to the main executable. The relevant title DLL needed its own wide-store manifest.

## 4. Generated patch data

The generator was run against the cached mapped images rather than against an assumed on-disk game executable path.

### 4.1. Main executable manifest

The cached main image was found under the checkout's Wine prefix:

~~~text
target/wineprefix-play/drive_c/users/crossover/AppData/Local/victory/cache/images/
~~~

The cached image was:

~~~text
victory-image-b99f876b74d4a77f.dll
~~~

It was 120,181,760 bytes (approximately 114.6 MiB).

The generator command was:

~~~bash
PATH="$(brew --prefix llvm)/bin:$PATH" cargo xtask wide-stores \
  "$PWD/target/wineprefix-play/drive_c/users/crossover/AppData/Local/victory/cache/images/victory-image-b99f876b74d4a77f.dll" \
  > /tmp/victory-wide-sites.txt
~~~

Generation completed and produced:

- **117,413 lines**
- **117,413 generated main-image patch-site entries**

The generated file contains site metadata (image-relative offsets, overwrite lengths and instruction pieces). It does not contain the game executable or game assets.

### 4.2. DLL manifest

The corresponding cached image for \`xboxbvhbuilder.dll\` had image size \`0xDE000\`. The recurring fault was at RVA \`0x14b2f\` in executable section \`.text\`.

The DLL generator produced:

- **122 patch-site entries**
- One generated site covering RVA \`0x14b2f\`
- **0 four-byte stores left uncovered**, according to the generator output

The exact site covering the observed fault was:

~~~text
14b2f 10 s4 c6
~~~

The site begins with the four-byte store and includes six adjacent movable bytes. The runtime applied all 122 generated DLL sites.

### 4.3. Committed repository files

The generated files are now committed in the fork:

| Repository path | Entries |
|---|---:|
| \`runtime-patches/victory-wide-sites.txt\` | 117,413 |
| \`runtime-patches/victory-wide-dlls/2d3fbea0ca5034e7.txt\` | 122 |
| **Total** | **117,535** |

The two manifests are submitted to the original project in:

**[PR #656 — Add generated Rosetta wide-store patch-site manifests](https://github.com/pragyaangaur/VIctory-macOS/pull/656)**

The PR contributes the generated data files. It does not add new runtime patching code or modify the executable. The existing loader consumes the manifests and performs the in-memory transformation during launch.

## 5. Runtime patch application

The successful tested configuration used:

~~~bash
VICTORY_FAULT_TRACKING=1
VICTORY_PATCH_MASKED=all
VICTORY_PATCH_WIDE=/tmp/victory-wide-sites.txt
VICTORY_PATCH_WIDE_DIR=/tmp/victory-wide-dlls
~~~

The settings serve separate purposes:

- \`VICTORY_FAULT_TRACKING=1\` enables guarded-page title-memory tracking.
- \`VICTORY_PATCH_MASKED=all\` applies the existing masked/vector-store patch path to the scanned candidates.
- \`VICTORY_PATCH_WIDE\` supplies the generated wide-store site list for the main executable.
- \`VICTORY_PATCH_WIDE_DIR\` supplies per-image lists for title-owned DLLs. The file is selected using the image hash prefix.

The runtime reported:

~~~text
fault tracking on
masked stores 1234 patched to plain stores

wide stores split into 128-bit halves
  patched=117413 refused=0

wide stores 117413 split into 128-bit halves (0 refused)

wide stores split into 128-bit halves
  patched=122 refused=0

wide stores of a title DLL split
  image=victory-image-2d3fbea0ca5034e7.dll
  n=122 refused=0

title dll xboxbvhbuilder.dll at 0x6fffed460000
~~~

The masked-store count and wide-store counts are different patch paths. The 117,413 and 122 figures refer to the generated wide-store manifests; they should not be confused with the 1,234 masked/vector-store count.

The wide-store patcher rewrites each accepted 256-bit store into two 128-bit halves. The loader validates the listed sites against the mapped image and can refuse a site if the expected bytes or patch conditions do not match. In this run, both generated lists were applied with zero refusals.

## 6. Runtime outcome after the patches

The observed result changed materially after both image manifests were applied:

- The process progressed into actual game rendering.
- Visible frames appeared rather than only a black window with audio.
- The inspected patched-run log contained no later \`rosetta error:\` line.
- The user reported that the game remained running, with the latest observed rate around **4 FPS**.

The absence of a later exception in the inspected log, together with the runtime's zero-refusal counts and the current running session, is strong evidence that these manifests address the recurring wide-store fault path encountered during this investigation.

It is not proof that every possible Rosetta fault has been eliminated. The result is established for the tested executable build and observed run.

## 7. Performance after the crash fix

The crash is no longer the immediate blocker, but the frame rate remains very low.

The earlier baseline reports, with fault tracking off, were:

| Report | FPS | Frame time | Title-memory copies |
|---|---:|---:|---:|
| Around frame 1611 | 0.2 | 4,375.4 ms | 27,018.7 MB |
| Around frame 1612 | 0.1 | 7,950.8 ms | 28,092.7 MB |

After fault tracking and both wide-store manifests were active, the supplied instrumented reports included:

| Timestamp UTC | FPS | Frame time | Preparing | Title-memory copies | Texture preparation | GPU time |
|---|---:|---:|---:|---:|---:|---:|
| 01:28:48.585 | 2.7 | 372.4 ms | 142.0 ms | 64.0 ms / 191.4 MB | 28.8 ms / 7.6 MB | 163.2 ms |
| 01:29:03.913 | 0.5 | 2,189.9 ms | 351.5 ms | 232.9 ms / 269.8 MB | 291.7 ms / 58.0 MB | 295.7 ms |
| 01:29:09.301 | 0.2 | 5,385.7 ms | 482.0 ms | 244.2 ms / 282.6 MB | 376.9 ms / 105.7 MB | 1,470.5 ms |

These samples are highly variable and are not a controlled benchmark. The latest user-reported runtime result is approximately **4 FPS**, which is an improvement in the current session but still far below the intended performance.

The earlier baseline's tens-of-gigabytes copy volume is consistent with the fault-tracking-off whole-copy path. The later reports show much smaller title-memory copy volumes in the sampled frames. This supports the conclusion that enabling tracking reduced that particular source of work. It does not establish that title-memory copies are now the only or dominant performance bottleneck.

### Remaining performance leads

1. **GPU execution varies substantially.** The supplied GPU-time reports ranged from 163.2 ms to 1,470.5 ms. This is large enough to warrant further investigation of GPU work and scene complexity.
2. **Texture preparation is still measurable.** The supplied samples show 7.6–105.7 MB of texture preparation per report frame.
3. **Host pipeline availability is incomplete in some samples.** The reports showed 388, 348 and 716 draws dropped without a host pipeline, while 3, 4 and 1 pipelines respectively were still being made. Those counters do not by themselves identify whether each missing pipeline was refused, still compiling, or unavailable for another reason.
4. **Memory pressure remains present.** The log reported host copies of title memory being released while memory was low. One event reported 183 copies and 81 MB released, with 831 copies subsequently made again. This confirms eviction/recreation activity, but not its exact contribution to frame time.
5. **Shader compatibility still has known limitations.** Some wave64 operations cannot be safely lowered to a 32-lane host in all synchronization/control-flow contexts. At least one mesh shader requested 34,816 bytes of output, exceeding Metal's 32,768-byte limit by 2,048 bytes. These can cause individual pipelines or draws to be unavailable, but they are separate from the Rosetta wide-store exception.

The frame-time categories are instrumented separately and should not be added together as though they are guaranteed to be disjoint. The supplied reports also show little or no queue/fence waiting in their title-submission breakdowns; this does not rule out long GPU execution.

## 8. What is established, and what is not

### Established by supplied logs and generated artifacts

- The tested executable is Series 1.0.2.1 with the BLAKE3 hash recorded above.
- Fault tracking was off in the original baseline and on in the successful patched run.
- The original tracking-enabled exceptions included unaligned 256-bit stores in the main executable.
- A further recurring fault was attributed to \`xboxbvhbuilder.dll\` at RVA \`0x14b2f\`.
- The main manifest contains 117,413 entries and the DLL manifest contains 122.
- The runtime reported 117,413 main-image wide-store patches and 122 DLL wide-store patches, with zero refusals for both lists.
- The runtime separately reported 1,234 masked/vector stores patched.
- After both wide-store lists were applied, the inspected log showed no later Rosetta exception and actual rendered frames appeared.
- The latest user-reported state is a running game at approximately 4 FPS.

### Not yet established

- That the game will never encounter another Rosetta exception in a different scene, session or executable build.
- That every generated site is necessary; the manifests are broad generated lists, not a minimal fault-only list.
- That the current frame rate is stable across a longer session or a repeatable benchmark.
- Which exact GPU workloads account for the remaining frame-time spikes.
- Whether dropped host-pipeline draws are primarily due to translation refusals, host-pipeline creation refusals, compilation latency, or a combination.
- Whether the memory-pressure copy-release path contributes materially to the remaining stalls.
- Whether the remaining wave64 and mesh-output limitations explain any specific visible rendering defect in the current run.

## 9. Current launch configuration

From the repository root, the committed manifests can be selected directly instead of relying on the temporary files in \`/tmp\`:

~~~bash
VICTORY_FAULT_TRACKING=1 \
VICTORY_PATCH_MASKED=all \
VICTORY_PATCH_WIDE="$PWD/runtime-patches/victory-wide-sites.txt" \
VICTORY_PATCH_WIDE_DIR="$PWD/runtime-patches/victory-wide-dlls" \
./Launch.sh
~~~

This is the configuration corresponding to the successful runtime patch application described above. Confirm the startup output on every run; patch counts and refusal counts are the check that the manifests were actually loaded and applied.

Do not change the game executable, generated lists, or patch-selection settings during a performance comparison. Keep the executable hash and full run log with each measurement.

## 10. Next investigation priorities

The next phase should focus on performance and longer-session stability, not adding speculative individual fault RVAs.

1. **Confirm persistence:** run the current patched configuration through a longer repeatable gameplay segment and retain the complete log. Record whether the process remains free of Rosetta exceptions.
2. **Measure FPS and frame time consistently:** capture several consecutive reports in the same scene and distinguish rendered frames from simulation/update ticks.
3. **Profile GPU work:** identify expensive command lists, passes, and pipelines. Do not rely on \`VICTORY_GPU_TIMING\` for per-command attribution on macOS/D3DMetal where the source notes D3D12 timestamps may read as zero.
4. **Investigate dropped draws:** retain shader hashes and the actual translation or host-creation refusal reasons. Separate unsupported shader operations from pipelines that are merely not ready.
5. **Correlate memory pressure:** collect process memory, host video-memory budget/use, texture counts, descriptor-view counts and host-copy release/recreation counters in the same run.
6. **Avoid premature tuning:** do not disable host-copy release or increase memory retention without measuring the memory budget and determining whether eviction/recreation is responsible for the observed stalls.

## 11. Relevant source locations

- \`apps/victory/src/run.rs\` — executable identification, masked-store scan, fault-tracking report and patch selection.
- \`crates/victory-gpu/src/watch.rs\` — Rosetta detection and guarded-page title-memory tracking.
- \`crates/victory-loader/src/masked.rs\` — masked/vector-store scanning and patching.
- \`xtask/src/wide_stores.rs\` — offline generation of wide-store patch-site manifests.
- \`crates/victory-loader/src/wide.rs\` — runtime validation and splitting of plain 256-bit stores into 128-bit halves.
- \`crates/victory-loader/src/windows.rs\` — title-owned DLL mapping and per-image wide-store list application.
- \`crates/victory-gpu/src/memory.rs\` and \`crates/victory-gpu/src/host.rs\` — title-memory shadows, refresh/copy preparation and frame diagnostics.
- \`crates/victory-gpu/src/shadow.rs\` — low-memory release and recreation of title-memory host copies.
- \`crates/victory-gpu/src/texture.rs\` — texture preparation and staging.
- \`crates/victory-shader/src/emit/lower/halves.rs\` — wave64-on-wave32 lowering and unsupported cross-half cases.
- \`crates/victory-shader/src/emit/mesh_size.rs\` and \`crates/victory-gpu/src/pipeline/host.rs\` — mesh-output sizing and Metal-limit rejection.
- \`crates/victory-gpu/src/pipeline/schedule.rs\` and \`crates/victory-gpu/src/pipeline/make.rs\` — asynchronous host-pipeline compilation, wait budgets and dropped draws.

---

## Upstream contribution

The generated manifests described in this report are submitted for upstream review:

**[PR #656 — Add generated Rosetta wide-store patch-site manifests](https://github.com/pragyaangaur/VIctory-macOS/pull/656)**

The PR contains exactly these two generated data files:

- \`runtime-patches/victory-wide-sites.txt\` — 117,413 main-executable patch sites.
- \`runtime-patches/victory-wide-dlls/2d3fbea0ca5034e7.txt\` — 122 \`xboxbvhbuilder.dll\` patch sites.

The manifests preserve the generated site data. Runtime patching is performed by the existing VIctory loader when the corresponding environment settings are enabled.

---

## 12. Follow-up hardware telemetry — 2026-11-28

The full 30-second hardware telemetry capture is preserved in **FINDINGS/results2.txt**. It contains one-second powermetrics samples from 04:07:50 through 04:08:19 UTC. The earlier, separate process/profile capture is preserved in **FINDINGS/results.txt**.

### Measured across the 30-second telemetry capture

| Metric | Result |
|---|---:|
| Wine process (PID 48560) CPU use | 2,841 CPU ms/s average (~2.84 logical-core equivalents); range 1,081–4,699 ms/s |
| MTLCompilerService processes (PIDs 48700 and 48695) | 2,985 CPU ms/s combined average (~2.99 core equivalents); range 651–4,010 ms/s |
| ReportCrash process (PID 724) | 930 CPU ms/s average (~0.93 core equivalent) |
| GPU hardware active residency | 7.95% average; range 0.41–23.16% |
| GPU power | 126 mW average; peak 859 mW |
| CPU power | 13.59 W average; range 12.97–14.99 W |

The GPU was not continuously idle: it became more active in several samples, including 23.16% active residency and 859 mW at 04:08:16. Across the whole sample it was idle for about 92% of measured time. This does not look like sustained GPU saturation, but the capture alone cannot prove the GPU is never a frame-time bottleneck.

The two MTLCompilerService processes consumed substantial CPU throughout much of the sample. This is evidence of significant host-side Metal compiler activity during the run. It does not, by itself, identify which shader or pipeline work was being compiled, prove that compilation is the only CPU bottleneck, or establish a causal relationship with individual frame stalls.

### Metal compiler crash status — corrected

A search of the recent DiagnosticReports directory returned no matching Metal/MTLCompilerService crash report. The user has confirmed that the Metal compiler is not crashing. Do **not** describe the MTLCompilerService activity as a crash.

A process named ReportCrash appears in the powermetrics task list at roughly 0.93 CPU core on average. That listing is not proof that MTLCompilerService crashed, and no causal link has been established. Treat it as a separate unexplained process observation unless further evidence identifies what it was handling.

### Capture limitations

- This 30-second powermetrics capture occurred around 04:07:50–04:08:19 UTC. The separate process CPU/RSS and sample-profiler capture in results.txt was around 04:02:52 UTC. They are not time-aligned and must not be correlated as if they were simultaneous.
- The process sampler and hardware telemetry use different PIDs because they were captured in separate sessions.
- The earlier sample-profiler excerpt is truncated to its first 140 lines and is dominated by AppKit event handling and repeated Wine/Rosetta syscall-dispatch frames. It does not provide a reliable gameplay hotspot breakdown.
- The current data supports investigating CPU-side runtime/driver/compiler work first, while retaining GPU-side measurement. It does not justify declaring a single definitive bottleneck.

### Immediate profiling priorities

1. Repeat a controlled run in the same scene and capture frame-time/FPS logs and the full powermetrics stream at the same time.
2. Compare a cold shader/pipeline-cache run with a subsequent warm run without deleting caches between the two measurements. Record whether MTLCompilerService CPU use falls and whether frame time improves.
3. Capture a useful Wine process profile over the same interval. Preserve the complete profile rather than only the first 140 lines; if stack unwinding still resolves mostly to Wine/Rosetta trampolines, use Instruments or targeted in-process markers to identify actual work.
4. Keep GPU active residency, GPU power, CPU utilisation, pipeline creation counters, copy volume and rendered FPS in the same timestamped run. Do not infer GPU execution time from a host submission/fence wall-time field.
5. Do not change resolution, shader implementations, memory-retention policy or patch manifests until a repeatable measurement shows which subsystem is limiting progress.

---

## 13. Follow-up — 2026-11-30: zero-copy coverage, a system reset, and the upstream merge

This section records one further session. The canonical summary, including what to do next, is in **FINDINGS/HANDOFF.md**.

### 13.1. How much title memory the GPU reads in place

A temporary frame-report line was added to count, when each submission is prepared, the bytes of title memory asked of zero-copy aliases against the bytes asked of host copies. The run used the configuration of section 9 plus `VICTORY_FLIGHT1=1`, default aliasing, on the code as it stood before the upstream merge.

Start-up again reported fault tracking on, 1,234 masked stores patched, 117,413 main-image wide stores split with 0 refused, and 122 DLL wide stores split with 0 refused. No `rosetta error:` line appeared in the run.

In the loading screens (6–11 draws a frame) the rate was 20–30 FPS. In the world, over 14 consecutive five-second reports:

| Measure | Median | Range |
|---|---:|---:|
| Frame rate | 2.7 FPS | 1.8–5.3 |
| Frame time | 369 ms | 187–546 |
| Host preparing (CPU) | 156 ms | 61–238 |
| Title-memory copies | 48 ms, 84 MB | 20–97 ms |
| Texture preparation | 78 ms, 23 MB | 2–208 ms |
| Submission-to-landing wall time ("on the GPU") | 138 ms | 93–159 |
| Copying back | 25 ms | 12–46 |
| Draws per frame | 3,400 | 1,219–4,682 |
| Draws dropped without a host pipeline | 350 | 142–1,024 |
| Title memory aliased zero-copy, live | 4,821 MB in 9 regions | constant |
| Title memory held as host copies, live | 2,452 MB | 2,280–2,805 |
| Title memory asked per frame, read in place | 0 MB | — |
| Title memory asked per frame, through host copies | 2,568 MB | 2,037–2,815 |

Preparing-phase medians from the same reports: uploads 53 ms, heap views synced 30 ms, refreshes 29 ms, list steps 18 ms, evicting 15 ms.

What this establishes:

- The `mach_vm_remap` aliasing was active and covered 4.8 GB, but none of the memory that submissions asked for lay inside it.
- The "host copies refreshed" lines named the memory actually used: mostly mapped section views of the title's physical pages, many shown at several addresses. Default aliasing remaps only private `XMemVirtualAlloc` commits, so it does not reach them.
- About 1.7 GB of the held copies were loose windows (roughly 4,400 of them). In the pre-merge code, loose windows always received a copied host buffer.

What it does not establish:

- The categories overlap and must not be summed. Copies and texture preparation are parts of "preparing".
- "On the GPU" is wall time between submission and landing. It is not GPU execution time, and section 12's low GPU residency still applies.
- The asked bytes count each range a submission names, so overlapping ranges are counted more than once.
- It was one run of one scene. The raw log was lost (13.2); the figures above were transcribed from it beforehand.
- The frame rate here is lower than the roughly 4 FPS reported in section 6. The two were different sessions and are not a controlled comparison.

### 13.2. System reset during a `VICTORY_PHYSICAL_TILES=1` run

The same scene was then started with `VICTORY_PHYSICAL_TILES=1` added, to see how much memory that opt-in path would move in place. About two and a half minutes in, the Mac reset.

- Panic report: "SOCD report detected: (iBoot panic)", boot faults `wdog,reset_in_1`, no stackshot. This is a hardware watchdog reset; there is no kernel backtrace.
- The switch was the only change from the run in 13.1.
- The cause is not proven. The run's log was lost with the reset and the run was not repeated.
- Upstream leaves the switch off by default, and `docs/macos.md` records it only on an M1 Max.

The switch should stay off on this machine. No coverage figure exists for it here.

A separate Wine diagnostic from the 13.1 run, unrelated to the reset, recorded 8.6 GB of file-backed memory dirtied in 389 seconds and the Wine footprint growing from 6.5 GB to 13.8 GB.

### 13.3. Upstream merge

The fork's `main` was merged with upstream `main` (235 commits, no conflicts) and pushed as `d55ca7d`.

- The merged tree builds. The GPU crate's tests, with the physical-tiles tests skipped, gave 854 passed, 1 failed, 45 ignored; the one failure passed three times out of three when run alone.
- Upstream's `docs/backend.md` now lists host traits for commands, compute, textures, graphics, render targets and presentation, an in-place title-buffer API with residency marked done, a `victory-metal` crate bridging to Metal, and GPU texture detiling as still to come. None of this was exercised here.
- The game has not been run on the merged tree. Sections 1–13.2 all describe pre-merge code, and source locations in section 11 may have moved.
- `setup.sh` has not been re-run since the merge.

### 13.4. Corrections to earlier sections

- Section 7, lead 4 ("memory pressure remains present"): the 13.1 run showed host copies of 2.3–2.8 GB held live and a 13.8 GB footprint. This is more evidence that copy volume matters, but still not a measured contribution to frame time.
- Section 10, item 6 ("avoid premature tuning"): still stands. The 13.2 reset is an example of what an unmeasured switch change can cost.
- "Investigation source revision" at the top of this file refers to the runs of sections 1–12. The 13.1 run was on fork commit `b7ee975` plus the temporary coverage line.


---

## 14. Merged tree, Series S profile — 2026-11-30 (afternoon)

The first runs on the merged tree (fork `main` = `6e03b93`, release build), all with `--console series-s` at `VICTORY_OUTPUT=1280x720`. The run script is [FINDINGS/scripts/bench.sh](scripts/bench.sh); logs are under the checkout's git-ignored `target/runs/`.

### 14.1. Setup on the merged tree

- Run from the worktree `claude/victory-game-optimization-cbfbbf`. Its `target/` was seeded with APFS clones (`cp -c`, no extra disk) of the main checkout's Wine, deps and `wineprefix-play` (with the warm caches of the pre-merge runs), then `setup.sh` was run. The main checkout itself was not changed and is still at pre-merge `b7ee975`.
- Wine had to be rebuilt: the merge added `tools/macos/patches/winemac-fullscreen-mask-origin.patch` to the two existing patches (`ntdll-skip-host-mappings`, `wineserver-view-tree`). D3DMetal is 4.0b3 from `Game_Porting_Toolkit_4.0_beta_3.dmg`.
- CrossOver Preview (27.0.0, `cxpreview-20261111-rc1`) is installed on this Mac. It is not usable in place of VIctory's Wine: it ships the same D3DMetal 4.0b3, lacks the VIctory Wine patches, and CodeWeavers has published no 27.x source to patch (the source URLs return 404).
- `setup.sh` printed `wine: failed to start L"C:\\windows\\syswow64\\rundll32.exe": c0000135`; VIctory built and ran regardless.

### 14.2. Corrections

- **The recorded executable hash is BLAKE3, not SHA-256.** `b99f876b…` is `blake3::hash` of the file (`crates/victory-loader/src/prepare.rs:115`, compared at `apps/victory/src/run.rs:106`). The file's SHA-256 is `e95020b2fa4a721db3df59fdecf75621730ac559d8835252f6c3b658d5a08993`. Labels in this file and HANDOFF.md are corrected.
- **Upstream now makes the wide-store lists itself.** With `VICTORY_FAULT_TRACKING=1`, `tools/macos/victory.sh run` lists every cached image into `<cache>/wide/` unless `VICTORY_PATCH_WIDE` or `VICTORY_PATCH_WIDE_DIR` is set. Generated here with `cargo xtask wide-stores --cache <cache>`, the main-image and `xboxbvhbuilder.dll` lists are byte-identical (sorted) to `runtime-patches/`. The generated set also covers images `runtime-patches/` does not:

| Image | DLL | Sites |
|---|---|---:|
| `45d7eba75627fecc` | `libhttpclient.gdk.dll` | 326 |
| `cb71456919aada87` | `bink2scarlett.dll` | 58 |
| `f44b2f3a6ef11c20` | `amd_fidelityfx_upscaler_xbox.dll` (loaded only with Series S) | 213 |

  So setting `VICTORY_PATCH_WIDE_DIR=runtime-patches/victory-wide-dlls` now leaves three DLLs unpatched. The run script leaves both variables unset for both configurations.

### 14.3. Series S: black 3D at 1280x720 unless `VICTORY_UPSCALER=6`

With the Series S profile at 1280x720 the title logs:

~~~text
FSR_API_DEBUG_ERROR: Shipping FSR4 configuration mismatch: maxUpscaleSize must be 1920x1080; received 1280x720.
~~~

- The game then drew 3,000–5,500 draws a frame while the window showed only the UI plane (credits over black). Series S presents two planes (scene at the output size, UI at 3840x2160; `docs/macos.md`); the scene plane stayed black.
- It did not crash: the merged tree clamps the upscaler's divide by zero (`resolution: patched … div-by-zero clamp`), where older builds crashed about a minute later (README #619).
- `VICTORY_UPSCALER=6` (the title's own upscaler) fixed it: no FSR4 error, and 3D frames through the intro to player control. Every Series S report in upstream's README uses it.
- Series X does not go through FSR4 here, which is why the earlier Series X runs showed 3D.

### 14.4. Bench harness notes for attended runs

- `VICTORY_KEYS` and `VICTORY_INPUT_REPLAY` were not used: the intro must be started by hand, and the replay replaces all keyboard and pad input once the world latches (`gameinput_script.rs`).
- A draw-count warm-up (`VICTORY_BENCH_WARM_DRAWS=1500`, `VICTORY_BENCH_WARMUP=300`) does not work on Series S: the credits sequence already draws 3,000–6,000 a frame, so run 1 measured and exited about 25 s into the 3D cutscene. Runs now have no automatic exit; the user reports reaching the playable area, the log is marked (`FINDINGS/scripts/mark.sh`) and a 3-minute window of frame-rate lines is read.

### 14.5. Runs so far

All three are warm-up runs with switch set A (`VICTORY_SET=24gb`). None is a baseline measurement.

| Run | Start (UTC) | What happened |
|---|---|---|
| 1 `warmup-seriess` | 13:30 | 2,785 shaders translated (0 from cache: the merge changed the translator). FSR4 error; credits but no 3D. Bench exited early (14.4). |
| 1b `warmup2-seriess` | 13:36 | Shader cache warm (2,803 cached, 9 new). Same FSR4 error and black scene. Ended by hand. |
| 1c `warmup3-seriess-up6` | 13:41 | `VICTORY_UPSCALER=6`. 3D frames, intro, player control. 112 shaders still translated fresh inside the measured window. Ended by hand at 13:55. |

Every run: fault tracking on, 1,234 masked stores, 117,413 main-image wide stores and every DLL list applied with 0 refused, no `rosetta error:` line. 16 compute shaders do not translate (lane-mask, first-lane and resource-waterfall cases), the same in every run.

**Run 1c, player control (marked 13:51:05–13:54:19 UTC):**

| Measure | Window (22 reports, world-report.sh) | After the "prologue" title card (7 reports, 13:53:43–13:54:18) |
|---|---:|---:|
| Frame time, median | 408 ms (2.5 fps) | 412 ms (2.4 fps); range 318–438 |
| Preparing | 132 ms | 133 ms |
| On the GPU (submission to landing) | 147 ms | 172 ms |
| Copying back | 46 ms | 45 ms |
| Draws per frame | 3,168 | 4,462 |

- The user saw about 1 fps at times. Three reports held single very long frames (5.5 s, 2.7 s, 2.2 s) while preparing + GPU + copy-back stayed near 400 ms; with 112 shaders translated in the window, these are most likely shader/pipeline compilation stalls. Run A1 (same switches, 0 shaders translated, no stalls) supports this; it is not proven per frame.
- Host copies of title memory were given up and made again under memory pressure throughout (about 1,480 remade by the end of run 1), although `memory_pressure` reported 69 % free system memory during 1c. The `24gb` set gives up host textures below 20 % free.
- For context only (different Mac, profile and day): upstream's M5 Air 16 GB, Series X, warm, in the prologue cell: 331 ms, GPU 174, preparing 104, copy-back 38, 4,857 draws (`docs/m5-air.md`). The GPU part here is about the same; preparing is about 30 ms higher.

### 14.6. Measured round 1 (A B B A)

Switch set A = `VICTORY_SET=24gb`; B = fault tracking, masked stores and `VICTORY_FLIGHT1=1` (the pre-merge switches). Both: Series S, `VICTORY_UPSCALER=6`, 1280x720, wide-store lists from the cache. Each window is 3 minutes of five-second frame-rate lines from the moment the user reports standing in the prologue cell with control, summarised with [FINDINGS/scripts/window.py](scripts/window.py) (all reports in the window; `tools/perf/world-report.sh` skips the first 60 s). The round started 9 minutes after run 1c ended, not after the recommended 20–30 minute cool-down, at the user's choice.

| Run | Window (UTC) | Frame, median | Range | Preparing | On the GPU | Copying back | Draws | Fresh shaders | Memory give-ups |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| A1 | 14:08:09–14:11:15 (33 reports) | **290 ms (3.4 fps)** | 279–300 | 86 | 152 | 32 | 4,443 | 0 | 6 |
| B1 | 14:18:40–14:21:45 (34 reports) | **348 ms (2.9 fps)** | 274–427 | 101 | 172 | 23 | 4,580 | 6 | 0 |
| ~~B2~~ (invalid: view turned) | 14:27:02–14:30:12 (35 reports) | 434 ms (2.3 fps) | 408–1,336 | 132 | 205 | 24 | 5,894 | 81 | 0 |
| B2b | 14:38:46–14:41:47 (33 reports) | **335 ms (3.0 fps)** | 324–423 | 98 | 170 | 23 | 4,574 | 0 | 0 |
| A2 | 14:46:04–14:49:08 (34 reports) | **328 ms (3.1 fps)** | 317–362 | 96 | 163 | 36 | 4,524 | 0 | 0 |

- A1 against warm-up 1c (same switches, 404 ms): the stalls are gone (no report over twice its preparing + GPU + copy-back), no shader was translated in the window, and host-copy give-ups under memory pressure fell from 311 to 6. 1c's window was still translating 111 shaders.
- `world-report.sh` on the same window (22 reports after its 60 s skip): 290 ms, preparing 85, GPU 151, copy-back 32, 4,396 draws, 34 µs of GPU per draw.
- System memory was 40 % free shortly after the window, with the game still running.
- B1 against A1: 58 ms (20 %) slower at about the same draws (4,580 against 4,443). GPU wall time 172 against 152 ms and preparing 101 against 86 ms; copy-back lower (23 against 32 ms). B1 ran second and so warmer; the round's order (A B B A) is there to separate heat from switches, so do not read A1 against B1 alone.
- B2 is excluded: the character was turned about 180° by accident during the window, so the scene differed. Facing the other way drew 29 % more (5,894 against 4,580), needed 81 shaders never translated before, and had two stalls (1.3 s and 0.9 s). It shows how much the view alone moves these figures; it is repeated as B2b. B2b (same switches, view untouched) measured 335 ms at 4,574 draws, within 4 % of B1.
- B leaves buffer aliasing at its default (on above 20 GiB): B1 aliased three large title buffers (1.34 GB, 1.22 GB, 21 MB) with `mach_vm_remap`. System memory was 26 % free after B1's window, against 40 % after A1's. B1 logged no host-copy give-ups under memory pressure (its memory thresholds are the defaults, not the `24gb` set's 20 %/26 %).
- For context only: upstream's warm M5 Air 16 GB, Series X, prologue cell, 331 ms (preparing 104, GPU 174, copy-back 38, 4,857 draws). A different Mac, profile and switch set; not a comparison.

**Round 1 result.** A (`24gb`) 290 and 328 ms, mean 309 ms (3.2 fps); B (pre-merge switches) 348 and 335 ms, mean 342 ms (2.9 fps). **A is about 32 ms (10 %) a frame faster** at the same scene (4,443–4,580 draws in all four valid runs).

- The order A B B A puts heat on both sides: A1 ran coolest and A2 warmest, and the mean run times of the two sides are within a minute of each other (A 14:28, B 14:29 UTC), so a steady warming cancels out of the means. A1 to A2 alone slowed by 38 ms (13 %) with identical switches, which is the size of the heat effect on this fanless Mac over 40 minutes; `pmset -g therm` recorded no warning.
- Per pair: A1 was 58 ms faster than B1 (next run); A2 was 7 ms faster than B2b (previous run). A won both pairs, by much less in the warm pair.
- Where A gains: GPU wall time (152/163 against 172/170 ms) and preparing (86/96 against 101/98 ms). B copies back less (23 against 32/36 ms), consistently.
- A differs from B in many switches at once (`VICTORY_NO_HANG_WATCHDOG`, `VICTORY_STEP_OVER=pool`, `VICTORY_ALIAS_BUFFERS=0`, the 20 %/26 % memory marks, `VICTORY_EVICT_HEAP_UAV`, `VICTORY_SPILL_SHADERS`, `WINEMSYNC`, `VICTORY_ASYNC_SUBMIT`, `VICTORY_QUICK_SYNC`, `VICTORY_DISJOINT_SPANS`, `VICTORY_CENSUS_FAST`), and B adds `VICTORY_FLIGHT1`. This round does not say which of them makes the difference.
- One round, one scene, four valid runs. A 10 % gap with a 13 % heat drift inside the round is a lead, not a settled figure; a second round from a cool Mac would firm it up.

**Baseline for further work on this Mac: `VICTORY_SET=24gb`, Series S, `VICTORY_UPSCALER=6`, 1280x720, prologue cell: about 290–330 ms a frame (3.0–3.4 fps), GPU about 150–165 ms, preparing about 85–95 ms, copy-back about 32–36 ms.**

### 14.7. Next

1. Take A as the base and test single switches against it, one per pair of runs (A, A+x, A+x, A), in particular `VICTORY_FLIGHT1=1` on top of A (B's lower copy-back) and `VICTORY_AMBIENT=1` (in upstream's `m5air-16gb` set, part of a 3.9 % gain there).
2. Start rounds from a Mac idle for 20–30 minutes; this round showed a 13 % drift in 40 minutes.
3. Keep the view untouched in the window (B2 showed +29 % draws and +25 % frame time from turning around).

### 14.8. Why the copies cannot be tuned away on the D3DMetal path

The console has unified memory: the title keeps its GPU data in its own address space and the console GPU reads it there. VIctory keeps host copies of that memory, tracks the title's writes with guarded pages and copies GPU writes back because its host is D3D12, and on macOS D3DMetal refuses `OpenExistingHeapFromAddress`, the call that would let a D3D12 heap sit over title memory (`crates/victory-gpu/src/alias.rs`). Metal itself can (`newBufferWithBytesNoCopy`; upstream's `crates/victory-metal/tests/no_copy.rs`). Every zero-copy route tried on the D3DMetal path so far has not paid off:

| Attempt | Result | Source |
|---|---|---|
| `mach_vm_remap` buffer aliasing (default on ≥ 20 GiB) | 4.8 GB aliased, 0 % of the bytes submissions asked for read in place | 13.1 |
| `VICTORY_ALIAS_BUFFERS=0` (in the `24gb` set) against aliasing on | the set with aliasing off was about 10 % faster and left more memory free | 14.6 (confounded with the set's other switches) |
| `VICTORY_ALIAS_LOOSE=1` | 14 % slower on a 16 GB M5 Air | upstream `docs/m5-air.md` |
| `zerocopy` set | no gain on a 32 GB M1 Max, more time copying | upstream `tools/macos/sets/zerocopy.txt` |
| `VICTORY_PHYSICAL_TILES=1` | does not run on 16 GB (Metal's wired-memory limit); running when this Mac reset | upstream `docs/m5-air.md`, 13.2 |

Run A1's frame (290 ms) by what a Metal host reading title memory in place would remove, from its flight and phase reports (medians of the window): refreshes 19 ms and copy-back 32 ms would go; the 119 ms the host GPU sits idle waiting for preparation would mostly go, because preparation waits for the last submission to land only to keep the shared copies consistent (`crates/victory-gpu/src/host/flight.rs`); heap sync 27 ms and list steps 22 ms would stay but could run while the GPU works; texture detiling would stay, as a GPU pass. The submit worker spent 138 ms a frame waiting for submissions to land and 91 ms preparing, so neither side is saturated: they take turns.

BareMetalVI (github.com/BareMetalVI/BareMetalVI, GPL-3.0, a descendant of this code base with rewritten history, so no common commits) is built this way: its own process with no Wine, its own Metal backend through Apple's Metal Shader Converter, title memory wrapped zero-copy per physical-page pool, many submissions in flight, and an arm64 recompile of the title. Its README (30 November) gives about 4 fps in the world with Series S, `UPSCALER=6`, 1280x720, without naming the Mac; its other measurements are on an M5 Pro. It has not been measured on this Mac.


BareMetalVI's own notes show where its frame went once the copies were gone: on an M5 Pro, Series S, its host held one central lock for about 157–231 ms a frame, much of it mirroring the roughly 94,000 descriptor entries the title writes a frame into Metal's form (its `docs/host-lock-*-pass.md`). VIctory does the same job as "heap sync" (27 ms a frame in A1). Descriptor translation is likely the next limit after copying, whichever code base is used.

### 14.9. BareMetalVI on this Mac

Cloned to a sibling folder of this checkout at `dev` `76c23fa6` and built with its `tools/macos/native-setup.sh` (Rust 1.98.1, `x86_64-apple-darwin`, release; Apple's Metal Shader Converter was already installed in `/usr/local`). Runs use [FINDINGS/scripts/bench-baremetal.sh](scripts/bench-baremetal.sh): the switches of its README's "lit world" recipe, `--console series-s`, plus `BAREMETAL_TRACE_FRAME_TIME=1`. That recipe differs from VIctory's A in ways that matter for a comparison: it drops the top texture mip (`BAREMETAL_TEXTURE_DROP_TOP_MIP=1`) and turns console pipelines off.

**Run BM1 (15:12 UTC, from a Mac idle 23 minutes).** The first world frames took 11–12 s each while Metal compiled compute pipelines one by one (1–6 s each, no disk-cache hits) with a black window; the user reached player control in the prologue about 15 minutes after start. The window was presented larger on screen than VIctory's, but the title rendered at 1280x720 (main depth target 1280x720; scene 853x480, upscaled). Window 15:24:32–15:27:58 UTC, 861 per-frame `frame time:` reports (`BAREMETAL_TRACE_FRAME_TIME=1`), 1 shader translated fresh inside it:

| Measure (median per frame) | BM1 (BareMetalVI) | A1 (VIctory, `24gb`) |
|---|---:|---:|
| Frame time (`wall`) | **239 ms (4.2 fps)**; range 206–862 | 290 ms (3.4 fps) |
| Draws | 4,521 (dispatches 3,935) | 4,443 |
| GPU execution, from Metal's command-buffer times (`gpu`) | **86 ms** (42–139) | not available through D3DMetal |
| Host lock held (`lock_held`) | 169 ms: submit 90, sync 49, timer 13, lists 11 | — |
| Descriptor entries mirrored (`mirrors`) | 82,065 (32.6 ms general path, 42.7 ms re-mirrors) | heap sync 27 ms |
| Command buffers / submits | 51 / 21 | ~32 submissions |

- **The GPU executes for about 86 ms of a 239 ms frame (about 36 %).** The rest of the frame is host CPU work under BareMetalVI's central lock: translating submissions, syncing descriptors and timers. This is the first direct GPU execution figure on this Mac; VIctory's "on the GPU" (152 ms in A1) is wall time from submission to landing and includes waiting inside D3DMetal.
- With that GPU time, removing and overlapping the host CPU work would put a ceiling near 11–12 fps at this scene and these settings; 15 fps (67 ms) would also need about 25 % less GPU work. Not measured, an estimate from the counters.
- BM1 was 18 % faster than A1, but not a controlled comparison: BM1 started from a cool Mac, A1 followed a warm-up run, the two drop different work (top texture mip), and each is one run. Round 2 (BM, A, A, BM) is set up to compare them.
- BM1 exited cleanly (exit code 0). During its cold start two compute shaders were refused because Metal's compiler took over 60 s on them (its `BAREMETAL_PIPELINE_TIMEOUT_S`-style guard); their work was dropped in that run.
- The `gpu` counter is the sum, over the command buffers completed in the frame, of Metal's `GPUEndTime − GPUStartTime` (`baremetal-metal/src/frame_time.rs`, `completed`). Command buffers that overlap on the GPU would be counted twice and idle gaps inside one would be counted, so it is GPU busy time to within those effects, not a hardware-counter residency.

### 14.10. Round 2: BareMetalVI against VIctory (BM A A BM)

Each project at its own recommended settings, both Series S, 1280x720, the title's own upscaler, warm caches, prologue cell, 3-minute marked windows, summarised with `FINDINGS/scripts/window.py`. BM = BareMetalVI `76c23fa6` with its README's lit-world switches; A = VIctory-macOS `VICTORY_SET=24gb`. BM2 started 11 minutes after BM1 closed (no cool-down, at the user's choice).

| Run | Window (UTC) | Frame, median | Range | GPU | Host side | Draws | Fresh shaders |
|---|---|---:|---:|---:|---|---:|---:|
| BM2 | 15:44:54–15:48:00 (902 frames) | **202 ms (4.9 fps)** | 170–314 | 80 ms executing (Metal) | lock held 150: submit 76, sync 42, timer 14, lists 10 | 4,564 | 0 |
| A3 | 15:58:04–16:01:06 (33 reports) | **318 ms (3.1 fps)** | 307–424 | 162 ms submission to landing | preparing 92, copy-back 34 | 4,476 | 0 |
| A4 | 16:07:13–16:10:10 (34 reports) | **322 ms (3.1 fps)** | 315–395 | 161 ms submission to landing | preparing 94, copy-back 36 | 4,560 | 0 |
| BM3 | 16:13:47–16:16:52 (769 frames) | **237 ms (4.2 fps)** | 199–383 | 87 ms executing (Metal) | lock held 179: submit 94, sync 49, timer 15, lists 11 | 4,575 | 0 |

Picture, from a user screenshot of A3 in the prologue cell (the image is not kept in the repository): the character, clothing and hair render and are shaded; the interior lighting and the sunset through the window look plausible. The view through the window is soft and blotchy (trees, tower and figures with dithered, cut-out edges), consistent with the 853x480 scene upscaled to 1280x720 or the title's own low-resolution glass or depth-of-field effect; not determined. The presented image has black bars at the left, right and bottom of the window.

**Round 2 result.** BareMetalVI 202 and 237 ms, mean 220 ms (4.6 fps); VIctory 318 and 322 ms, mean 320 ms (3.1 fps). **BareMetalVI took about 31 % less time a frame (about 1.45x the frame rate) at the same scene** (4,476–4,575 draws in all four runs). It was faster in both the coolest (BM2) and the warmest (BM3) slot; BM2 to BM3 slowed by 35 ms (17 %) with the same switches, VIctory's two middle runs differed by 4 ms.

- BareMetalVI's GPU executed for 80–87 ms a frame (Metal command-buffer times), about 36–40 % of its frame. Its limit is the host CPU work under its central lock (150–179 ms a frame: submitting about 76–94 ms, descriptor and timer sync about 55–64 ms), with about 83,000 descriptor entries mirrored a frame.
- VIctory's A3/A4 reproduced round 1's A2 (328 ms), so the D3DMetal path sits near 320 ms a frame warm on this Mac with the `24gb` set.
- The settings are each project's own recommendation, not identical: BareMetalVI drops the top texture mip and leaves console pipelines off. Picture quality has not yet been compared side by side.
- Memory: about 25 % of system memory was free during BareMetalVI's windows against 43–45 % during VIctory's.

**What this means for the 15 fps goal.** On this Mac the GPU itself is not the limit: about 80–87 ms of real GPU work a frame bounds the frame rate near 11–12 fps at this scene and these settings if all host CPU work were overlapped. The host CPU work (descriptor translation, submission) is what to attack next; in BareMetalVI it is already the visible bottleneck, in VIctory it is hidden behind D3DMetal and the copy-and-wait cycle. 15 fps would also need about 20–25 % less GPU work.


**Picture, BM3 against A3** (user screenshots of the same window view in the prologue cell; images not kept in the repository). BareMetalVI's picture is clearly less correct than VIctory's:

- The scene is heavily over-exposed: the window frame and the view outside are blown out to orange-white, with bright speckle over the ground, where A3 shows a graded sunset.
- The character is a dark silhouette with blotchy, noisy hair and bright speckles; the orange shirt that A3 shows is not visible. The interior walls are near black.
- The view outside is washed out and noisy rather than soft.

This matches open faults BareMetalVI lists itself (indoor light without its structure builder, white patches and speckle, exposure saturating when its histogram stays empty, hair). Part of its speed may therefore come from work it does not do or does wrongly (dropped top mip, refused shaders whose work is dropped, its structure builder off), so the 1.45x is an upper bound on what its architecture gives at equal picture until the picture matches.
