# Fork handoff: optimising for Apple Silicon unified memory

**Started:** 2026-11-30
**Repository:** ViciousSquid/BareMetalVI (private), the one repository of this fork: BareMetalVI at the root (based on BareMetalVI/BareMetalVI `dev` at `76c23fa6`), VIctory-macOS in `victory/` with its history (merged 2026-11-30)
**Goal:** 15+ fps in the world on an M5 MacBook Air (24 GB, fanless), combining this code base with what works in VIctory-macOS where appropriate.

Remotes in the local clone: `origin` is this private repository, `upstream` is BareMetalVI/BareMetalVI. `dev` tracks `upstream/dev`; the fork's work goes on `main`.

**Layout.** The root is BareMetalVI's workspace (`crates/`, `apps/`, `tools/`). `victory/` is VIctory-macOS (ViciousSquid/VIctory-macOS up to `1f4e990a`, which included pragyaangaur/VIctory-macOS `main` as merged on 2026-11-30), imported with `git subtree` so its history is kept; it is its own Cargo workspace and builds and runs from inside `victory/` as before (`victory/setup.sh`, `victory/tools/macos/victory.sh`). Its other branches are kept as `victory-archive/*` (low-power profile, runtime-patch-data, two local backups). The public ViciousSquid/VIctory-macOS fork is retired. To take a later pragyaangaur/VIctory-macOS change: `git subtree pull --prefix=victory https://github.com/pragyaangaur/VIctory-macOS.git main`. Ten VIctory files of types the asset policy does not list (Wine patches, SVG drawings, its BCPack tables, the wide-store list, a marker and a Python script) are named one by one in `xtask/src/policy.rs` `EXCEPTIONS`, each with its reason.

## Why this base

VIctory-macOS runs the title under Wine and draws through D3DMetal. D3DMetal refuses `OpenExistingHeapFromAddress`, so VIctory keeps host copies of title memory, tracks the title's writes with guarded pages and copies GPU writes back, and its submit thread waits for each submission to land before preparing the next. Every zero-copy attempt on that path failed to pay off (aliasing read 0 % of what the GPU asked for in place; loose aliasing 14 % slower on an M5 Air; the physical-tiles path does not run on 16 GB and was running when this Mac reset). BareMetalVI is the unified-memory design: its own process with no Wine, its own Metal backend through Apple's Metal Shader Converter, title memory wrapped zero-copy per physical-page pool, many submissions in flight, and an arm64 recompile of the title.

The full investigation history (Rosetta wide-store faults, the copy architecture, every run) is in [`victory/FINDINGS/finding.md`](../victory/FINDINGS/finding.md) sections 13–14 and [`victory/FINDINGS/HANDOFF.md`](../victory/FINDINGS/HANDOFF.md). It quotes a few decoded title instructions (from the Rosetta fault work) in prose; it is kept as VIctory-macOS's own history rather than copied into this folder.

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

## Status at the end of 2026-11-30

- **One repository.** BareMetalVI at the root, VIctory-macOS in `victory/` with its history (see Layout above). `main` = upstream `dev` `76c23fa6` + upstream draft PR #440 + this fork's FINDINGS, README note and policy exceptions. Upstream `dev` `b7854733` (ambient lighting #544, compute buffer barriers #526) was merged in as `e59a77ee`.
- **Picture.** With #440 the three skinned-mesh culling programs run and the character's body renders (BM4). Still wrong against VIctory in the same view: the shirt's colour (dark with red and blue patches, VIctory orange), the window over-bright with speckle, the interior near black, the hair blotchy (Investigation log below).
- **Speed.** BareMetalVI 202–242 ms (4.1–4.9 fps) in the prologue cell against VIctory 318–322 ms; Metal GPU execution 80–87 ms a frame; the host lock (150–179 ms, mostly `hold_submit` and `hold_sync`) is the limit.
- **Shared with upstream (2026-11-30).** The #440 test (base against #440 on this Mac: the three programs bind from frame 1,347, `no_pipeline` drops +29 a frame on base against 0, the body renders, `wall` unchanged, whole-game sweep) is a comment on PR #440: https://github.com/BareMetalVI/BareMetalVI/pull/440#issuecomment-7286124778. The lock counters (BM2/BM3/BM4 table, VIctory breakdown for scale) are a comment on #23: https://github.com/BareMetalVI/BareMetalVI/issues/23#issuecomment-7286125441. The ambient test (BM5) is a comment on PR #544: https://github.com/BareMetalVI/BareMetalVI/pull/544#issuecomment-7286873750, and a #test-reports post ("M5 Air 24 GB - prologue cell - BAREMETAL_AMBIENT=1 (#544) - 4.3 fps", tags Works, Graphics, Native). The #440 thread also has the `tools/macos/run-summary.sh` confirmation the maintainers asked for (`refused shaders: 0 lines` on `76c23fa6` + #440, against 3 on base; the 6 before the title are the warm-up and do not count) and the correction that the shirt colour was missing indirect light. Maintainers' guidance: write-ups go in the PR description or the #test-reports thread, not in #dev-chat. The same test report was posted by the owner in the Discord forum channel #test-reports ("M5 Air 24 GB - prologue cell - #440 test - 4.1 fps", tags Graphics, Performance, Native, in the channel's template). The maintainers' rules: test reports go in a post in the Discord channel #test-reports and/or as a comment on the PR they test; code goes as a branch on a fork plus a draft PR; no gists (an earlier secret gist of the same report is redundant). A PR must come from a GitHub fork in BareMetalVI's network: this repository was created, not forked, so it cannot open PRs into BareMetalVI/BareMetalVI; fork under another name, push only that change, draft PR to `dev`.
- **Open housekeeping.**
  - The public ViciousSquid/VIctory-macOS fork is to be deleted now that everything is here (verified: its `main`, the findings branch and both other branches are reachable from this repository). The GitHub login lacks the `delete_repo` scope: `gh auth refresh -h github.com -s delete_repo`, then `gh repo delete ViciousSquid/VIctory-macOS --yes`, or delete it in its Settings. Waiting for the owner.
  - To run VIctory from `victory/`, it needs its own `target/` (CrossOver Wine, D3DMetal, Wine prefix): APFS-clone it (`cp -c -R`) from the old VIctory-macOS checkout's `target/`, or run `victory/setup.sh`.

## Next tasks, in order

1. ~~**Merge upstream `dev` (`b7854733`) into `main`.**~~ Done (`e59a77ee`), builds, policy passes. Five commits, none in the shader translator (warm shader caches stay valid). Two matter for the picture: #544 ports a Metal ambient-lighting stand-in for RT-off interiors (off by default: `BAREMETAL_AMBIENT=1`, or `estimate`; no shader-cache rebuild; check the log for `native ambient pass encoded`), and #526 turns compute buffer barriers on by default (the setting upstream used in #230's black-surface runs). Expect a conflict-free merge; re-run `cargo xtask policy` and rebuild.
2. ~~**BM5, one attended run on the merged build:**~~ Done (Investigation log): ambient on lights the interior and fixes the shirt's colour; no `:map` anywhere in the frame. the usual scene and recipe plus `BAREMETAL_AMBIENT=1` and `BAREMETAL_TRACE_PASSES=<dir under runs/>,0,1 BAREMETAL_TRACE_PASSES_KEY=1`. The user presses F9 once in the cell facing the window. From the trace: the G-buffer albedo target, the character's (ped) draws, the views they read with format and `:map<hex>` (non-`0x1688` component mappings; printed by `native/host.rs`), and whether any of their table entries are `:mir=none`/`stale`. Also a screenshot for the interior and the speckle after #544/#526. Trace dumps hold game content: keep them under `runs/` (git-ignored), never commit or upload them.
3. ~~**If the ped views carry non-identity mappings:**~~ They do not; next picture leads are the window glare/speckle (the `:mir=stale`/`none` entries and #329's non-finite HDR texels) and the hair (#308). Make `BAREMETAL_AMBIENT=1` part of this fork's run recipe. Original note: add an off-by-default diagnostic switch that forces `native/descriptors.rs` `swizzle()` to the identity (VIctory's behaviour), document it in `docs/switches/`, and A/B it in the same scene with screenshots. If they do not, follow the shirt draw's textures in the trace (format, BCPack/detile path, `still_null` entries, #230).
4. **Host CPU under the lock.** Profile `hold_submit` and `hold_sync` with `BAREMETAL_TRACE_FRAME_TIME=1`; cut descriptor mirroring (about 82k mirrors a frame, about 55k `miss_uncacheable`) and move work out of the lock so preparation overlaps GPU execution.
5. **GPU work.** With `BAREMETAL_PASS_TIMING` find the expensive passes (in VIctory's sweep on an M5 Air the top GPU programs were depth-only shadow mesh draws).
6. **Port from VIctory-macOS where it is ahead,** case by case: picture correctness, stability fixes, shader translator fixes (shared lineage).
7. Re-measure after every change with the A B B A method against this baseline (BM2/BM3: 202–237 ms); picture parity comes before speed.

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

## Investigation log

### 2026-11-30: over-exposure and the dark character in the prologue cell

- Upstream #329's trace of a white frame found the 5×1 exposure texture finite but the 853×480 HDR target already holding about 42,000 non-finite texels before tone mapping: the blow-out is likely invalid values spreading through bloom and temporal passes, not the exposure maths itself.
- In BM3 (base `76c23fa6`) exactly three compute programs were refused, every frame, all with "an s_barrier the console waves of a lockstep group may reach unevenly": `9f017d9011377efa`, `87bf9e3f2bf2f052`, `0452fc2d2e2fc4c3`. VIctory-macOS translates and runs all three from frame 1,653 of the same scene.
- Their names (read locally from the shader containers, not kept here) say they are the meshlet culling passes for pre-skinned meshes: the main view, the paraboloid shadow view, and the previous-frame variant (likely feeding motion vectors). Characters are skinned, which fits the character drawn as a dark silhouette; a culling pass whose work is dropped can leave its outputs unwritten, which could seed the non-finite values. Not yet shown.
- Upstream's draft PR #440 (branch `lakshan/i308-uneven-barriers`, refs #308 and #273) names these three programs: `group_split` counted a flag masked with the launch EXEC, and the first lane of a lane-wide value, as different between waves, though both are the same in every wave.
- Branch `test/pr-440` of this fork is `main` plus a merge of PR #440 (clean; upstream `dev` had not moved). Offline, `baremetal translate` translates all three and `baremetal translate --sets` makes their Metal compute pipelines (3 made, 0 refused). The translator change invalidates the shader cache, so the first run on it is cold.
- **Run BM4 on `test/pr-440` (16:34 UTC start, window 16:38:45–16:42:12, 842 frames).** No shader was refused in the whole run (BM3: these three, every frame); all three were first bound at frame 1,347. Frame 242 ms (4.1 fps; range 210–398), GPU 85 ms, lock held 162 ms (submit 90, sync 50), 4,527 draws: within BM2–BM3 (202–237 ms), so restoring the three passes costs no measurable time.
- Picture (user screenshot, same window view): the character is now drawn as a body (neck, ear, shoulders, the shirt's folds) instead of BM3's dark silhouette. Still wrong against VIctory's A3: the shirt's colour (dark with red and blue patches where A3 is orange), the hair (blotchy and pixelated; upstream #308), the window still over-bright with speckle at the bottom though less blown out than BM3, and the interior near black.
- BM4's start-up line `shaders translated before the title containers=19108 … translated=19102 refused=6` (the cache had been invalidated by the translator change, so everything was translated again). None of the six was bound in the run (0 "title shader refused" events). An offline `baremetal translate --list` of the whole game folder on `test/pr-440`: 25,985 containers, 25,781 translated (2,757 compute, 8,765 mesh, 12,067 pixel, 2,192 vertex), 198 hold no program, and 6 refused, all with the uneven-`s_barrier` reason: two fire-effect and two projected-decal classification programs and two decal-trail builders (`2365ac7d30dd6f0c`, `4869d261ac95b961`, `dbf247e6efc048df`, `ea5d5c9a44e9cd1f`, `1d434307d981352a`, `3b02415f67c6b0d8`). All six are on upstream #288's list (barriers inside loops whose trip count is not proved alike across the group); VIctory-macOS did not load any of them in today's prologue-cell runs either. They will matter in scenes with fire or decal trails, not in this one.
- So the dropped skinned-mesh culling explained the missing character body, but not the over-exposure or the dark interior. Next leads: the clothing colour (texture or material on skinned meshes), the remaining non-finite values in the HDR target (#329), and indoor light without the structure builder (#244, #246).

### 2026-11-30 (evening): BM5, ambient lighting and a pass trace

- Build `main` after merging upstream `dev` `b7854733` (binary from `e59a77ee`), the usual scene and recipe plus `BAREMETAL_AMBIENT=1` and `BAREMETAL_TRACE_PASSES=runs/trace-bm5,0,1 BAREMETAL_TRACE_PASSES_KEY=1`; all 19,108 shaders from cache; `native ambient enabled level=0.6`; 3 `native ambient pass encoded` lines.
- **Picture** (user screenshot, same view): the interior is lit (walls, blue bunk, posters, notes), where BM4 was near black. **The shirt now reads orange-red with its lettering visible**, close to VIctory's A3 (a little redder and darker). Still wrong: the window over-bright with speckle along the bottom, the hair blotchy.
- So the shirt's "dark with red and blue patches" in BM4 was mostly missing indirect light, not a texture fault.
- **Component mapping ruled out.** The F9 trace (`PASSWINDOW start present=1770 … key`, 9,511 `PASS` lines, 517 `PASSTEX`, 334 MB under `runs/trace-bm5`) has not one view with a non-`0x1688` mapping (`:map`). The question put to upstream (gist, Discord) is answered: not the mapping.
- **Mirror state:** the frame's table entries carry 49,865 `:mir=stale` and 16,306 `:mir=none` marks (the GPU's mirror of the entry not current when the draw ran), a lead for #230's null/stale entries and possibly the speckle.
- **Where the window glare and speckle come from (from the same trace).** Of 146 HDR/10-bit textures with statistics at the frame's last present, one scene-sized target is bad: key `0x7f8f7c8a5c90` at `0xd27d60000`, DXGI 26 (R11G11B10 float), 853x480, `nonfinite_texels=1126`, `max=65024` (the format's largest finite value), 17 % lit. Four tiny 16x8/16x4 RGBA16F targets hold a few infinities too (likely lookup tables). The PASS records touching the 853x480 target, in queue order (of 9,511):
  - 8247 `compute 2dc364df5d3278b8` `indirect_diffuse_lighting:CS_FinalGather_0_1_1_0`, indirect, writes it
  - 8248 `compute 940c2635dc1312f4` `CS_FinalGather_1_1_1_0`, indirect, writes it
  - 8249 `compute 3811b0734e389cd6` `CS_ScreenSpaceBentCones_DisocclusionDilate`, 14x8 groups, writes it
  - 8251 `compute 34fb51b8a0312e82` `CS_ScreenProbes_TemporalResolve_ReflectiveCaustics`, 107x120 groups (853x480 at 8x4), reads it
  - 8252 `compute 63381c3250b287fa` `sr_denoising:CS_SpatialFilter_Std`, indirect, reads it
  So the bounced-light final gather writes saturated and non-finite values that the temporal resolve and denoiser then spread, consistent with #329 (about 42k non-finite texels in the HDR target before tone mapping). Likely cause, not shown: final gather sampling ray-traced probe / radiance-cache data that is empty or stale with the structure builder off (#54), or the `:mir=stale`/`none` table entries.
- **BM6 (flow snapshots, 17:57 UTC, `BAREMETAL_TRACE_FLOW=0,2 BAREMETAL_TRACE_FLOW_WHEN=runs/flow-go BAREMETAL_TRACE_FLOW_SNAP=<the five hashes>`, ambient on) corrects the line above.** Before/after each pass's first dispatch:
  - `u1.13` (DXGI 26, 853x480) holds `not_finite=1483` and `hdr_max=65024` **before** `CS_FinalGather_0` runs, and is unchanged after it and after `CS_FinalGather_1`; their real outputs, `u1.12` (DXGI 26, max 97 then 67) and `u1.14` (DXGI 42), are finite or integer.
  - `CS_ScreenSpaceBentCones_DisocclusionDilate` writes a 107x60 DXGI 34 buffer, unchanged in kind; the temporal resolve's UAVs are integer/unorm (no float statistics); the spatial filter's `u1.9` (DXGI 26, max 154) and `u1.10` (DXGI 10, max 10000) stay finite.
  - With BM5's trace (the target's key in only these five passes, none of the frame's 45 clears on it): **the non-finite and saturated texels are stale contents of that texture, not written this frame.** Candidate cause: the host creates it as a Metal texture with undefined initial contents, where the console's memory (and D3D12's committed resources, which VIctory/D3DMetal uses) start zeroed. This is #329's open question ("an earlier shader write or inherited/stale contents"); the evidence here points to stale contents.
- **Clean ambient cost (BM6 window 17:5x–18:0x, no pass trace):** 218 ms median (4.6 fps; range 181–2,968 with the snapshot frames), 4,550 draws, GPU 106 ms against 80–87 ms without ambient, lock held 178 ms. Frame time is within the no-ambient range (202–242 ms) because the frame is lock-bound. This is the measurement for a `docs/switches/BAREMETAL_AMBIENT.md` PR (M5 Air).
- **Next:** BM7 with `BAREMETAL_DEBUG_FILL_INPUT=2dc364df5d3278b8:1.13:0` (fills `u1.13` with zeros from the CPU before each `CS_FinalGather_0` dispatch). If the window glare and speckle go, stale contents are confirmed, and the fix is to initialise such host textures (zero-fill on creation, as the console memory and D3D12 committed resources are) or find the console-side clear/initialisation the host misses.
- Frame 232 ms median (4.3 fps; one 32 s frame while the trace was written), 4,534 draws, GPU 106 ms (ambient passes plus trace), lock held 174 ms. Not a clean speed measurement because of the trace.
