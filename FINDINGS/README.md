# Fork handoff: optimising for Apple Silicon unified memory

**Started:** 2026-11-30
**Repository:** ViciousSquid/BareMetalVI (private), based on BareMetalVI/BareMetalVI `dev` at `76c23fa6`
**Goal:** 15+ fps in the world on an M5 MacBook Air (24 GB, fanless), combining this code base with what works in VIctory-macOS where appropriate.

Remotes in the local clone: `origin` is this private repository, `upstream` is BareMetalVI/BareMetalVI. `dev` tracks `upstream/dev`; the fork's work goes on `main`.

## Why this base

VIctory-macOS runs the title under Wine and draws through D3DMetal. D3DMetal refuses `OpenExistingHeapFromAddress`, so VIctory keeps host copies of title memory, tracks the title's writes with guarded pages and copies GPU writes back, and its submit thread waits for each submission to land before preparing the next. Every zero-copy attempt on that path failed to pay off (aliasing read 0 % of what the GPU asked for in place; loose aliasing 14 % slower on an M5 Air; the physical-tiles path does not run on 16 GB and was running when this Mac reset). BareMetalVI is the unified-memory design: its own process with no Wine, its own Metal backend through Apple's Metal Shader Converter, title memory wrapped zero-copy per physical-page pool, many submissions in flight, and an arm64 recompile of the title.

The full investigation history (Rosetta wide-store faults, the copy architecture, every run) is in the VIctory-macOS checkout, `FINDINGS/finding.md` sections 13–14 and `FINDINGS/HANDOFF.md`, on the local branch `claude/victory-game-optimization-cbfbbf` (not pushed as of 2026-11-30). It quotes title instructions and so is not copied here (this repository's rule: nothing from the title).

## Measurements on this Mac, 2026-11-30

Apple M5 (4P + 6E CPU, 10-core GPU), 24 GB, macOS 26.7.2. Both projects: Series S, 1280x720, the title's own upscaler (`UPSCALER=6`), warm caches, standing still in the prologue cell, 3-minute windows marked when the user reports player control. Each project at its own recommended switches: BareMetalVI's README "lit world" set; VIctory's `VICTORY_SET=24gb`.

| Run | Order | Frame, median | GPU | Host side | Draws |
|---|---|---:|---:|---|---:|
| BM2 (BareMetalVI) | 1st | **202 ms (4.9 fps)** | 80 ms executing (Metal command-buffer times) | central lock held 150 ms: submit 76, sync 42, timer 14, lists 10 | 4,564 |
| A3 (VIctory) | 2nd | 318 ms (3.1 fps) | 162 ms submission to landing (D3DMetal gives no execution time) | preparing 92, copy-back 34 | 4,476 |
| A4 (VIctory) | 3rd | 322 ms (3.1 fps) | 161 ms submission to landing | preparing 94, copy-back 36 | 4,560 |
| BM3 (BareMetalVI) | 4th, warmest | **237 ms (4.2 fps)** | 87 ms executing | lock held 179 ms: submit 94, sync 49, timer 15, lists 11 | 4,575 |

- BareMetalVI averaged 220 ms (4.6 fps) against VIctory's 320 ms (3.1 fps): about 1.45x the frame rate in the same scene. It won in the coolest and the warmest slot.
- **The GPU is not the limit here.** It executed 80–87 ms of a 202–237 ms frame (36–40 %). The limit is host CPU work under the central lock: submission and about 83,000 descriptor entries mirrored a frame.
- Heat matters on this fanless Mac: the same switches slowed 13–17 % over 30–40 minutes of runs, with no thermal warning from `pmset -g therm`. Alternate runs (A B B A) and compare only within a round.
- A cold first run (BM1) spent about 15 minutes before player control, with 11–12 s frames while Metal compiled compute pipelines one by one; two compute shaders hit the 60 s compile limit and were refused for that run.
- Memory: about 25 % of system memory was free during BareMetalVI's windows, 43–45 % during VIctory's.

## Picture: BareMetalVI is less correct

Same window view in the prologue cell (user screenshots, not kept here). VIctory (A3): graded sunset, the character's clothing and hair shaded, interior dim but lit. BareMetalVI (BM3): over-exposed to orange-white with bright speckle on the ground, the character a dark silhouette with blotchy hair and no visible clothing colour, interior walls near black. These match faults upstream lists (indoor light without the structure builder, white patches and speckle, exposure saturating when the histogram stays empty, hair). Part of the speed lead may come from work not done or done wrongly (top texture mip dropped, refused shaders' work dropped, structure builder off), so 1.45x is an upper bound on the architecture's gain at equal picture.

## Budget for 15 fps (67 ms a frame)

- GPU execution today: 80–87 ms. Even with every host cost hidden that bounds this scene near 11–12 fps; 15 fps needs about 20–25 % less GPU work as well.
- Host CPU work under the lock: 150–179 ms. It must shrink and overlap with GPU work. Descriptor mirroring (`mirrors`, `remirror`, `hold_sync`) and submission (`hold_submit`) are the largest parts. Upstream's `docs/host-lock-*-pass.md` record earlier cuts.
- The title's own CPU work: about 56 ms a frame on a 16 GB M5 Air under VIctory with draws left out (upstream VIctory-macOS `docs/m5-air.md`). It fits, barely; the arm64 recompile (`--lifted`) may be needed to keep it there.

## Next tasks, in order

1. **Picture parity first, measured against VIctory.** Lighting and exposure (histogram, tone map), hair, speckle. VIctory renders this scene correctly with the same shader lineage, so it is the reference for each fault. A faster wrong picture is not progress.
2. **Host CPU under the lock.** Profile `hold_submit` and `hold_sync` with `BAREMETAL_TRACE_FRAME_TIME=1`; cut descriptor mirroring and move work out of the lock so preparation overlaps GPU execution.
3. **GPU work.** With `BAREMETAL_PASS_TIMING` find the expensive passes (in VIctory's sweep on an M5 Air the top GPU programs were depth-only shadow mesh draws).
4. **Port from VIctory-macOS where it is ahead,** case by case: stability fixes, shader translator fixes (shared lineage), the attended run tooling.
5. Re-measure after every change with the A B B A method against this baseline (BM2/BM3: 202–237 ms).

## Safety rules on this Mac

- **Every game run is attended.** The user starts the intro by hand and must be at the Mac; prepare a run, then ask before starting it.
- **Never force-kill a run and never attach a sampler to it** (upstream rule: a stopped run can strand GPU memory until a reboot). Close the window to end a run.
- **One run at a time**, across both projects.
- On 2026-11-30 this Mac reset (watchdog panic, no backtrace) during a VIctory run with `VICTORY_PHYSICAL_TILES=1`. Leave physical-tiles style switches off on this Mac.
- Write run logs where they survive a restart (`runs/`, git-ignored), not `/tmp`.

## Running and measuring

- `FINDINGS/scripts/bench.sh <label>` (with `BAREMETAL_GAME_DIR` set to the game folder): the README's lit-world switches, Series S, 1280x720, `BAREMETAL_TRACE_FRAME_TIME=1`, log under `runs/`.
- `FINDINGS/scripts/mark.sh start|end` marks the newest run log when the user reports player control and 3 minutes later.
- `FINDINGS/scripts/window.sh <log>...` prints the marked window's medians: frame, GPU execution, lock held and its parts, mirrors, draws, fresh shader translations.
