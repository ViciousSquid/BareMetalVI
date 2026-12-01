# Prompt for the next agent: the cost of keeping textures in step with title memory

Copy everything below the line into a new session opened in `~/Developer/BareMetalVI`.

---

I want you to investigate, measure and then reduce the CPU time BareMetalVI spends keeping its texture copies in step with the title's memory. This is now the largest host-side cost in a frame on my Mac. Measure before you change anything, and do not start a rewrite.

## Read first

- `AGENTS.md` and `CONTRIBUTING.md` on upstream `main` (https://github.com/BareMetalVI/BareMetalVI). The rules changed with the freeze on 2026-11-30 and they bind you: one issue a pull request, at most 400 changed non-test lines, at most 50 net non-test lines added to `glue.rs`, `textures.rs`, `gfx.rs` or `native/host.rs` and one open pull request a person touching each, no diagnostics added to those four files by agents, `docs/native-host*.md` frozen (notes go in the issue), the number of switches must not rise, and a speed change needs three `tools/macos/bench.sh` runs a side.
- In my private fork's work branch (`claude/cpu-bottleneck-descriptor-writes-20afd0`, worktree `.claude/worktrees/cpu-bottleneck-descriptor-writes-20afd0`): `FINDINGS/NEXT-SESSION.md`, `FINDINGS/README.md` (the investigation log) and `FINDINGS/descriptor-dirty-tracking.md` (the report of the work that came before this). That branch is private: it carries history that must never be pushed to a public fork. Code for upstream goes on a new branch off upstream `main`, pushed to my fork `ViciousSquid/BareMetalVI-pr`.

## The problem

Buffers are zero-copy here: title memory is wrapped for the GPU where it lies. Textures are not. The title stores them in the console's tiled layout, the host keeps a detiled Metal copy of each, and the title rewrites its own copy with plain stores that nothing reports. So the host polls: every submission it reads sample pages of thousands of textures to see whether the title wrote to them ("probes"), decides which copies are stale, reads, hashes and detiles those, and uploads them.

On my Mac (base M5 MacBook Air, 24 GB, fanless, macOS 26.7.2, Rosetta build, Series S, 1280x720, standing in the prologue cell), medians a frame with `BAREMETAL_TRACE_FRAME_TIME=1` on current `main` (run E2, 2026-11-30): frame 252 ms, GPU 102 ms, `sync_probe` 56 ms (about 11,800 probe reads), `hold_sync` 50 ms, `sync_prepare` 16 ms. That is about 120 ms of serial work on the one thread that submits and presents. The descriptor mirror path, which the previous work was about, is about 34 ms. The frame-time trace has a cost of its own, so treat these as upper bounds and re-measure.

## What is already known and done (do not redo it)

- **Probes on a worker thread:** `BAREMETAL_PROBES_ASYNC=1`, opt-in, upstream PR #103 (merged) and #130. My A/B on this Mac (on, off, off, on): 189 and 222 ms against 229 and 262 ms, about 40 ms a frame. The intro video showed tearing in one of the two runs with it on and in neither run with it off; never settled. It fits a movie plane's write being noticed one submission late. Posted at https://github.com/BareMetalVI/BareMetalVI/issues/23#issuecomment-7289762925.
- **One probe budget a frame, not a submission:** `BAREMETAL_PROBE_PER_FRAME`, Olima34's open draft PR #653 turns it on by default (`Refs #23`), measured on an M5 Pro. Not measured on this Mac.
- **Texture sync under the lock:** issue #128 (uploads made while holding the title lock, the lists' segments built twice a submission, per-submission keep passes; 19 to 36 ms a world frame). Assigned to derz92, labelled `needs owner`.
- **Write tracking in place of polling:** issue #559 says write-fault page tracking (`crates/baremetal-platform/src/watch.rs`) is off because Rosetta does not restart some faulting stores, and proposes patching only the masked AVX stores it cannot restart; assigned to opelly27, whose open draft PR #572 is step 1 (which faulting stores Rosetta restarts). `crates/baremetal-loader/src/native/pool_watch.rs` is an exact per-store watch built on the trap flag. I measured what a write fault costs: 15.5 us under Rosetta on 4 KiB pages, 2.7 us natively on 16 KiB pages (`FINDINGS/bench/page_watch.c`). Size any tracking scheme with that: pages written a frame times 15.5 us.
- **No second copy at all:** issue #617, the translated shader reading the console's tiled bytes in place. Unassigned, needs triage.
- **The frame is one thread's serial work:** Olima34's lock map on #537 (taking draws and dispatches off the global lock cut lock waits but not the frame). So moving work off the lock does not help unless it also leaves that thread.
- **Frame time overall:** issue #23, assigned to bulbulogludemir and Ketan-Kapse.
- **The descriptor work, for context only:** issue #537 and my draft PR #648 (https://github.com/BareMetalVI/BareMetalVI/pull/648). Its state is in `FINDINGS/NEXT-SESSION.md`; leave it alone unless I ask.

## What I want from you

1. **Claim before you work.** #128, #559 and #23 have assignees: do not start on someone else's issue. Read their comments, then tell me which piece is free (or which issue to open) before writing code.
2. **A fresh, split measurement on this Mac.** Where do the 120 ms go: probe reads by kind of texture, deciding what is stale, reading, hashing, detiling, uploading, and the bookkeeping passes? How many textures are probed, how many turn out changed, and how many of the changed ones the frame then uses? No sampler may be attached to a game run, so time it from inside the process on a sample, the way `crates/baremetal-gpu/src/native/mirror_cost.rs` on my work branch does for the mirror path (one item in sixteen timed, the clock's cost measured and taken off). Keep such a trace on the private branch: upstream does not take agent diagnostics in `textures.rs` or `glue.rs`.
3. **Sort the work into unavoidable, repeated and wasted**, with counts, as the report for #537 does.
4. **Compare the routes with numbers, not preference:** the worker thread and the per-frame budget (already built: measure both here, together and apart), a smarter choice of what to probe, write tracking by page protection (fault cost above, and what #559 and #572 say about Rosetta), and one-copy textures (#617). Say what each would save here and what it risks for the picture.
5. **Only then a prototype**, small, behind a switch, off by default, with tests that hold it to the existing behaviour, and benchmarks. Check picture correctness: a texture write noticed late is a visible fault (the intro video is the test case I already have).
6. **Evidence the project accepts:** three `tools/macos/bench.sh` runs a side with tracing off. A scene profile exists at `~/BareMetalBench/prologue` (`BENCH_PROFILES=~/BareMetalBench`, scene `prologue`: my own saved data, outside the repository; never commit or upload it).

## Rules on this Mac

- One game run at a time; never force-kill a run; never attach a debugger or sampler to one. Ask me before starting a run. Windowed runs are attended: I play; I say "go" and "stop" and you mark the window (`FINDINGS/scripts/bench.sh`, `mark.sh`, `window.sh`).
- The Mac is fanless: the same switches ran at 215 ms cool and 265 ms warm. Compare only neighbouring runs, alternate them (off, on, on, off), and say when a set shows nothing.
- Never set physical-tiles switches (one reset this Mac).
- Nothing from the game goes into the repository or to any external service: no dumps, shaders, screenshots or traces. `cargo xtask policy` must pass.
- No AI attribution lines in commits or pull requests. No history rewrites, no force-push. Ask me before posting anything on GitHub or Discord.
- Keep `FINDINGS/` up to date and commit after each run.

## Be explicit

Say for every figure whether it was measured in the game, measured in a benchmark, or estimated, and what remains unproven. The aim is not a faster probe loop: it is to find out how much of this work the frame needs at all.
