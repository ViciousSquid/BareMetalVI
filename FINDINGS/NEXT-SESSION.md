# Next session: start here

**Written:** 2026-11-30, end of session; the #537 section updated the same night. Read this first, then [README.md](README.md) (the fork's full handoff and investigation log). VIctory-macOS's own history is in [`victory/FINDINGS/`](../victory/FINDINGS/).

**Since 2026-11-30 the owner works with the BareMetalVI team: keep this private fork, but contribute everything back to https://github.com/BareMetalVI/BareMetalVI. Read [CONTRIBUTING-UPSTREAM.md](CONTRIBUTING-UPSTREAM.md) before any commit, PR or Discord post** (no AI attribution lines in commits or PRs; code via a GitHub fork named other than `BareMetalVI` and a draft PR to `main` (upstream retired `dev` on 2026-11-30); test reports as PR comments and #test-reports forum posts using the channel template).

## The goal

15+ fps in the world on the owner's **M5 MacBook Air (24 GB, fanless, 10-core GPU, macOS 26.7.2)**, using one fork that combines BareMetalVI and VIctory-macOS where appropriate, optimised for Apple Silicon's unified memory. **Picture parity with VIctory-macOS comes before speed.**

## Where everything is

| What | Where |
|---|---|
| The one repository | **ViciousSquid/BareMetalVI** (private). Local clone `~/Developer/BareMetalVI`. Work on `main`. Upstream retired `dev` (their #604): follow `upstream/main`. |
| Remotes | `origin` = ViciousSquid/BareMetalVI, `upstream` = BareMetalVI/BareMetalVI |
| Layout | root = BareMetalVI (its own Cargo workspace); `victory/` = VIctory-macOS with full history (separate workspace); `victory-archive/*` branches = old VIctory branches |
| `main` head at writing | `74e148b3` (upstream `dev` `b7854733` + PR #440 + fork findings, scripts and policy exceptions) |
| Build | `PATH="$(rustup run 1.98.1 rustc --print sysroot)/bin:$PATH" cargo build --release --target x86_64-apple-darwin -p baremetal` (or `tools/macos/native-setup.sh`). x86_64 binary under Rosetta. |
| Run logs | `runs/<date>-<id>/baremetal.log` (git-ignored). The BM5 pass trace (334 MB, game content) is in `runs/trace-bm5/`: never commit or upload it. |
| Game folder | Not in the repository. Ask the owner, or check the session memory; pass it as `BAREMETAL_GAME_DIR`. |
| Old VIctory-macOS checkout | `~/Developer/VIctory-macOS` (worktree `claude/victory-game-optimization-cbfbbf` has VIctory's built Wine and warm caches in its `target/`). |
| Public fork ViciousSquid/VIctory-macOS | **Gone** (GitHub: repository not found, checked 2026-11-30). Every branch of it and of the old local checkout is reachable from this repository. The old checkout's `origin` remote now points nowhere; use this repository. |

## Rules that bind every session

- **Every game run is attended.** The owner starts the intro by hand. Prepare a run, then ask before starting it; they say "in the cell" when standing in the prologue cell facing the window.
- **Never force-kill a BareMetalVI run and never attach a sampler** (upstream rule: it can strand GPU memory until a reboot). The owner closes the game window.
- **One game run at a time.** Never set `VICTORY_PHYSICAL_TILES` / physical-tiles switches on this Mac (a run with it reset the machine on 2026-11-30).
- **Check a diagnostic actually fires (its log line) before asking for a run** (BM7 lesson).
- **Keep `FINDINGS/` updated after every run, then commit and push** (the owner asked for this).
- **Repository policy** (`cargo xtask policy` must pass): no `.py` files (wrap Python in `.sh` like `FINDINGS/scripts/window.sh`), nothing from the title (no disassembly, dumps, shaders, screenshots), files under 512 KiB. `HANDOFF.md` is git-ignored by upstream's `.gitignore`.
- **Sharing with upstream (details in CONTRIBUTING-UPSTREAM.md):** test reports go as a **comment on the PR they test** and/or a **new post in the Discord forum #test-reports** (one post per test run; the channel's template: Build/commit, Mac, Native or CrossOver, Save/scene, FPS, Works?, What broke, Logs or screenshot; tags Native/CrossOver + Works/Crash/Graphics/Performance/Audio). Not in #dev-chat, no gists, no captures in PRs. Code goes as a branch on a **GitHub fork in BareMetalVI's network** plus a draft PR to `dev`. This private repo was created, not forked, so it cannot open PRs: fork under another name (e.g. `ViciousSquid/BareMetalVI-pr`), push only that change, draft PR, `Refs #…`. Ask the owner before posting anything.
- **Discord via computer use:** background typing does not register in Discord's editor; full-screen keystrokes are needed (ask for full-screen control). Use shift+Return for line breaks; beware macOS's "double space adds a full stop" inside code blocks.

## How to run and measure

```bash
cd ~/Developer/BareMetalVI
BAREMETAL_GAME_DIR=<game folder> FINDINGS/scripts/bench.sh <label>   # README lit-world switches + BAREMETAL_TRACE_FRAME_TIME=1 BAREMETAL_AMBIENT=1, Series S
FINDINGS/scripts/mark.sh start "user: in the cell"                    # when the owner says so; wait 3 minutes
FINDINGS/scripts/mark.sh end "3 min window"
FINDINGS/scripts/window.sh runs/<run>/baremetal.log                  # medians: frame, gpu, lock_held and parts, mirrors, draws
tools/macos/run-summary.sh runs/<run>/baremetal.log                   # upstream's summary: refused shaders, GPU errors, end of run
```

Extra `BAREMETAL_*` variables in the environment pass through. Warm caches: a run reaches the cell in a few minutes; after a translator change the first run is cold (about 15 minutes).

## Where things stand

**Speed (prologue cell, Series S, 1280x720, warm):** BareMetalVI 202–242 ms (4.1–4.9 fps); with `BAREMETAL_AMBIENT=1` 218 ms (4.6 fps). VIctory-macOS (D3DMetal, `VICTORY_SET=24gb`) 318–328 ms. Metal reports only 80–87 ms of GPU execution a frame (106 ms with ambient); the **host lock** (150–180 ms: `hold_submit` 76–94, `hold_sync` 38–50, about 82k descriptor mirrors a frame) is the limit. Ceiling with host work hidden: about 11–12 fps; 15 fps also needs about 20–25 % less GPU work.

**Picture against VIctory, same view:**

| Fault | State |
|---|---|
| Character drawn as a dark silhouette | **Fixed** by upstream draft PR #440 (three skinned-mesh culling programs no longer refused). Merged into our `main`. |
| Interior near black | **Fixed** with `BAREMETAL_AMBIENT=1` (upstream #544, merged; now in `bench.sh`). |
| Shirt dark with red/blue patches | **Fixed** by the same ambient light (it was missing indirect light). Component mapping ruled out: no `:map` in a traced frame. |
| Window over-bright with speckle | **Open, main lead below.** |
| Hair blotchy | Open (upstream #308). |

## Current workstream: #537, descriptor writes (2026-11-30 late)

**State on 2026-12-01 (read this first; the paragraphs below are the history):** the findings are on #537 (comment 7296137771) and the fix is **draft PR #648** (https://github.com/BareMetalVI/BareMetalVI/pull/648, branch `ViciousSquid/selective-descriptor-cache-invalidation` on the fork `ViciousSquid/BareMetalVI-pr`, switch `BAREMETAL_MIRROR_CACHE_KEEP`). #619 is closed. **Upstream's rules changed with its freeze: read upstream's `CONTRIBUTING.md` and `AGENTS.md` again** (README's 2026-12-01 entry lists what changed). **#648 is a draft with a CHANGES_REQUESTED review (debug30157) on two rule points:** the bench evidence (three `tools/macos/bench.sh` runs a side; a scene profile is needed, this Mac has none) and the switch count (an exception is asked of a maintainer on #537, comment 7297366146: check for the answer first, link it on the PR and follow it). The switch was checked in the game: 1.25 million replays of kept snapshots agreed with a decode (`BAREMETAL_TRACE_MIRROR_KEEP_CHECK=1`, this branch only); a walking pair showed no frame gain either way, so the 6 % is unproven. The quick path has no single slow step (README, 2026-12-01). Next on the path: the 2,700 decodes a frame that find no snapshot with the switch on, then the plain buffer views.

The coordinator (Discord #dev-chat) gave the owner upstream issue #537: about 80k descriptor entries mirrored again a frame, `remirror` 43–56 ms and `mirror` 20–32 ms of a frame here. Claimed on the issue (https://github.com/BareMetalVI/BareMetalVI/issues/537#issuecomment-7291338020); buddybot89 had asked for it earlier and keeps #536. **Progress goes in the Discord #dev-logs thread "Task: CPU bottleneck"** (what you are on, before/after numbers, PR links), code goes to **draft PR #619** (https://github.com/BareMetalVI/BareMetalVI/pull/619, `Refs #537`, against upstream `main`) from the fork **ViciousSquid/BareMetalVI-pr** (remote `pr`), branch `vicioussquid/descriptor-trace-stages`; its first commit is the trace's by-stages counts. Split agreed on the issue: buddybot89 keeps the resolve path (their PR #613), we keep the rest. Baselines D1 (untraced, unlit) and D2 (trace on, lit) are run and posted; The 16k put-offs a frame are records that are no view (README, "what the mirrors cost"). **Next: a pair of runs with and without the frame-time trace (`BENCH_NO_FRAME_TRACE=1 FINDINGS/scripts/bench.sh <label>`; `window.sh`'s `frame log` line gives the frame time without any switch), then the breakdown of `mirror_record` from a profile taken elsewhere (the coordinator's, or buddybot89's) before writing the fix.** Upstream and the fork are public repositories.

**2026-11-30, later still: the dense dirty-tracking question is answered in [descriptor-dirty-tracking.md](descriptor-dirty-tracking.md).** Finding the changed records costs about 1 ms a frame in the benchmark that models the measured frame, so a dirty bitmap, a page watch (10 ms a frame under Rosetta) or store-site hooks cannot be the speed fix; the cost is in processing 79k entries. No dirty-tracking prototype was built. Built instead: `BAREMETAL_TRACE_MIRROR_COST=1` (times the pieces of the mirror path in process), `world_mix_mirror_benchmark`, two benchmarks under `FINDINGS/bench/`. **Runs E1, E2 and E5 are done (the report has them): the finding is 1.4 ms of a 35 ms path; about 4,000 decodes a frame come from `refresh_spans` emptying the mirror cache at every pool-table change. The prototype `BAREMETAL_MIRROR_CACHE_KEEP=1` is built, tested and A/B'd in the game: 268 against 252 ms a frame (6 %), picture fine. Not shared upstream yet (ask the owner first): the three code commits on the work branch (`4a2ba34c`, `b2cc6763`, `35964642`) would go to the PR fork as a branch on upstream `main`, with the A/B as a comment on #537 and a note in the Discord thread. Open: the 2,700 decodes a frame that still find no snapshot; the plain buffer views (the largest piece, 13 ms a frame warm).** Earlier plan, for the record: the four attended runs E1 to E4 at the end of that report, then choose the fix from its figures (candidates: stale decodes and mapping re-mirrors through the pool table's change log, a view-indexed mirror cache, one packed state record a slot). The work branch has upstream `main` `f546486a` merged in; the changes are in the working tree or committed there, not yet on the PR fork.

The coordinator confirmed the claim and the method (compare only runs side by side on this fanless Mac) and set the terms for the fix: **behind a new `BAREMETAL_*` switch, off by default, in the registry (`crates/baremetal-core/src/switches/list.rs`, `cargo xtask switches` rewrites `docs/switches.md`), and before/after numbers posted in the thread with the draft PR link (`Refs #537`).**

Work branch: `claude/cpu-bottleneck-descriptor-writes-20afd0` (`main` + upstream `main` `1d71c093`). Measure with `BAREMETAL_TRACE_DESCRIPTORS=1 FINDINGS/scripts/bench.sh <label>`; `window.sh` prints the descriptor figures. State and numbers: README's investigation log, "#537, descriptor writes".

## Speed lead: texture polling (2026-11-30 night)

Of BM4's 242 ms frame, 229 ms is the submitting thread's serial work: texture sync 139 ms (`sync_probe` 72, `hold_sync` 50, `sync_prepare` 17) and `hold_submit` 90 (mostly 82k descriptor mirrors). Textures are the one thing not zero-copy: the host keeps detiled copies and polls title memory for writes. Details and leads in README's investigation log.

**A/B done (2026-11-30, on, off, off, on):** `BAREMETAL_PROBES_ASYNC=1` gives 189 and 222 ms against 229 and 262 ms off: about 40 ms a frame (16 %). No glitches in the cell; the intro video showed some tearing in run 4 (on) only: one of two on runs, neither off run, so likely but not shown to be the switch (it halves the probe rounds during the intro). Heat slowed like runs by 33 ms within 25 minutes (GPU time flat), so only compare neighbouring runs. Table in README's investigation log.

**Next:** watch the intro video with the switch on and off to see whether the tearing comes from it (movie planes are written every frame; the worker notices a write one submission later) before adding it to `bench.sh`; the #23 comment and the #test-reports post are both up (see "Shared upstream so far"); then try `BAREMETAL_PROBE_PER_FRAME=1` the same way; then write tracking in place of polling (the large change).

## The open lead: window glare and speckle

1. The scene's 853x480 R11G11B10 target `u1.13` (key `0x7f8f7c8a5c90`, address `0xd27d60000`) holds about 1,100–1,500 non-finite texels and values at 65,024. Read by `CS_ScreenProbes_TemporalResolve_ReflectiveCaustics` (`34fb51b8a0312e82`) and `CS_SpatialFilter_Std` (`63381c3250b287fa`); bound as a UAV by `CS_FinalGather_0/1` and the bent-cones dilate, which do not change it (BM6 snapshots).
2. **Ruled out (README investigation log):** a stale descriptor mirror (entries are current at submit: `PASSSUB` lists nothing for the final gathers), aliasing within the frame (nothing else touches that memory), a skipped UAV clear (no warning in any log).
3. **What it holds:** raw words that are 32-bit floats (0.833, −0.667, −0.5, 0.667, 0.333): another resource's data from an earlier use of that memory. As R11G11B10 the negative ones are NaN/Inf. Nothing in the traced frame writes or clears it.
4. **Open question:** what should initialise or write it before it is read (the picture is right on VIctory/D3DMetal), and when the float data got there.

**Next step (needs an attended run, check each diagnostic fires first):** (a) a pass trace over several presents from the first world frame, searching for the first write or clear of `0xd27d60000`; (b) a debug log line, off by default, when this texture's host copy is created and from what; (c) to test the effect only, an off-by-default switch that zero-fills it once when created, then compare the window glare. A fix here would go to upstream #329.

Note: `BAREMETAL_DEBUG_FILL_INPUT` silently does nothing for this binding (`NativeHost::table_texture` returns `None`).

## Shared upstream so far

- PR #440 comment (A/B on this Mac): https://github.com/BareMetalVI/BareMetalVI/pull/440#issuecomment-7286124778
- #23 comment (lock counters): https://github.com/BareMetalVI/BareMetalVI/issues/23#issuecomment-7286125441
- PR #544 comment (ambient test): https://github.com/BareMetalVI/BareMetalVI/pull/544#issuecomment-7286873750
- #23 comment (async-probe A/B, heat drift, intro tearing): https://github.com/BareMetalVI/BareMetalVI/issues/23#issuecomment-7289762925
- Discord #test-reports post: "M5 Air 24 GB - prologue cell - BAREMETAL_PROBES_ASYNC=1 A/B - 4.5-5.3 fps on, 3.8-4.4 off" (async-probe A/B; tags Works, Performance, Native).
- Discord #test-reports posts: "M5 Air 24 GB - prologue cell - #440 test - 4.1 fps" (plus a reply with `run-summary.sh` output: 0 refused, and the shirt-colour correction) and "M5 Air 24 GB - prologue cell - BAREMETAL_AMBIENT=1 (#544) - 4.3 fps".
- Maintainer Olima34 said they'd check the component-mapping and `still_null` questions; the mapping one is answered (not the cause).
- A secret gist of an early report exists on the owner's account (redundant; the owner may delete it).

## Possible first code PR

Add the M5 Air measurement to `docs/switches/BAREMETAL_AMBIENT.md` (their rules ask for measured effect): with ambient, 218 ms median against 202–242 ms without, GPU 106 against 80–87 ms, lock-bound so no frame-time change; picture: interior lit, shirt colour right. Ideally after a clean on/off A/B pair. Follow the fork-and-draft-PR steps above.
