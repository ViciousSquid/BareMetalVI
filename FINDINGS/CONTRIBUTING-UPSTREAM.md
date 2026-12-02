# Contributing back to BareMetalVI (read before any commit, PR or Discord post)

**Since 2026-11-30 the owner works with the BareMetalVI team (https://github.com/BareMetalVI/BareMetalVI). The plan: keep this private fork (ViciousSquid/BareMetalVI) as the working repository, and contribute everything useful back upstream.** Upstream's own rules are in `CONTRIBUTING.md`, `AGENTS.md` and `docs/multi-agent.md` at the root of this repository (they come from `dev`); this file adds how they apply to this fork and to the owner's Discord. Ask the owner before posting anything on GitHub or Discord.

**Upstream retired `dev` (their #604, seen 2026-11-30 night): all work is on `main`.** Branch from `upstream/main`, open the draft PR against `main`. The steps below say `main`; older notes in this folder that say `dev` mean `main` now.

## Hard rules from upstream

- **Nothing from the game is ever committed or posted:** executables, DLLs, shaders, textures, audio, keys, dumps, decrypted files, disassembly listings, screenshots of game content. Findings in our own words ("the boot waits on the record at this address") are fine. `cargo xtask policy` checks the repository.
- **No AI attribution lines in commits or PRs** (`Co-Authored-By`, "Generated with …"). This applies to every commit in this repository, private ones included, since anything here may be sent upstream. Older commits on `main` (before 2026-11-30 evening) carry such lines: strip them from any patch sent upstream (see below).
- New diagnostics are off by default, behind a `BAREMETAL_*` variable, registered in `crates/baremetal-core/src/switches/list.rs` (`cargo xtask switches` rewrites `docs/switches.md`), with a longer note in `docs/switches/<NAME>.md`.
- Guesses about undocumented console behaviour are marked in a comment and in `docs/native-host.md`'s list of guesses.
- One game run at a time; builds polite (`-j6` or fewer, under `nice`).
- Contributions are GPL-3.0.

## What goes where

| You have | Where it goes | Not |
|---|---|---|
| **Code** (a fix, a diagnostic, docs) | A branch off upstream `main` on a **GitHub fork in BareMetalVI's network**, then a **draft PR against `main`** with `Refs #<issue>` (`Closes #N` only if it fully resolves it). Describe the change and before/after numbers in the PR. **No screenshots in PRs.** | Patches in Discord, gists, links to this private repo |
| **A test of someone's PR** | A **comment on that PR** (setup, build/commit, switches, numbers, `run-summary.sh` excerpt; no captures), and/or a post in Discord **#test-reports** | #dev-chat |
| **A test run / tester report** | A **new post in the Discord forum #test-reports** (one post per test run, the channel's template) | #dev-chat |
| **Measurements backing an issue** | A comment on that issue (e.g. #23 for frame time, #329 for non-finite HDR texels, #230 for black/null textures) | — |
| **Chat, questions, pings** | Discord **#dev-chat** (short; link the PR or post) | Long write-ups ("put the write-up in the PR description or your #test-reports thread, not here") |

## Submitting code: the steps (from maintainer Olima34, adapted to this fork)

The owner has **no push access** upstream (`permissions.push: false`), so code goes through a fork. **ViciousSquid/BareMetalVI is already taken by this private repository**, so the fork needs another name, and it must be made with GitHub's Fork button (or `gh repo fork`) so it is in BareMetalVI's network: a repository created by hand, like this one, cannot open PRs into BareMetalVI.

1. **Claim the work.** Find or open the issue; assign it or comment that you take it (one assignee per issue, never work on someone else's). Read the issue's comments first: a comment asking for it counts as a claim there, even with no assignee (#537 had one, 2026-11-30).
2. **Make the patch in this private repo:** commit the change on its own (one change per PR, no AI attribution lines), then `git format-patch -1 <commit>` (or `-N` for N commits). If a commit carries a `Co-Authored-By` or "Generated with" line, remove it from the `.patch` file before applying.
3. **The fork (once):** `gh repo fork BareMetalVI/BareMetalVI --fork-name BareMetalVI-pr --clone=false`, then clone it outside this folder: `git clone https://github.com/ViciousSquid/BareMetalVI-pr.git && cd BareMetalVI-pr && git remote add upstream https://github.com/BareMetalVI/BareMetalVI.git && git fetch upstream`.
4. **Branch from current upstream `main`, named `<GitHub login>/<short-slug>`:** `git checkout -b vicioussquid/<short-slug> upstream/main`.
5. **Apply:** `git am /path/to/*.patch`.
6. **Check before pushing** (fill these into the PR template's "How it was tested"):
   - `cargo xtask policy`
   - `rustup run 1.98.1 cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-gnullvm -- -D warnings` (the merge gate)
   - `tools/macos/test-native.sh -p baremetal-hle -p baremetal -p baremetal-gpu -p xtask` (or `tools/macos/verify.sh full` before marking ready; CI has no GPU or converter)
   - a build and a quick attended run that still works (the owner must be present), with `tools/macos/run-summary.sh` on its log
7. **Push and open a draft PR:** `git push -u origin vicioussquid/<short-slug>`, then on GitHub "Compare & pull request": base `BareMetalVI/BareMetalVI` `main`, **Draft**, description = the change, why, before/after numbers (no screenshots), `Refs #<issue>`, the template's checklist.
8. **Ping the maintainer in Discord #dev-chat with the PR number** (Olima34 offered to review and test on an M5 Pro).
9. Keep the branch up to date by merging upstream `main` into it (never rebase someone else's branch; force-push only your own, with `--force-with-lease`).
10. After it merges, pull upstream `main` into this private repo's `main` (`git fetch upstream && git merge upstream/main`) so the fork does not drift.

## Submitting a test report in Discord #test-reports (the right way)

The server is BareMetalVI's Discord. **#test-reports is a forum channel**: one post per test run. Read its pinned post "How test-reports works (read first)" and the **Post Guidelines** (the icon next to "New Post"). Only members with the tester role can post (apply in #role-apply).

1. **Search first.** If someone already has the same crash or bug, reply in their post instead of opening a new one. A follow-up to your own earlier run (more numbers, a correction) goes as a **reply in your own post's thread**.
2. **New Post.** Title: your Mac and what you tested, e.g. `M5 Air 24 GB - prologue cell - BAREMETAL_AMBIENT=1 (#544) - 4.3 fps`.
3. **Body: the template, filled in:**
   ```
   Build / commit:
   Mac (chip, RAM):
   Native or CrossOver:
   Save / scene:
   FPS (avg / low):
   Works? (yes / partly / no):
   What broke:
   Logs or screenshot:
   ```
   Include the exact commit(s) and every switch. Confirm refused shaders with `tools/macos/run-summary.sh <log>`: it counts the `title shader refused` lines (the warm-up's "refused" before the title does not count). Link the matching PR or issue comment for full numbers. Screenshots of the game are acceptable in Discord test reports (the template asks for "Logs or screenshot"), never in the repository or PRs.
4. **Tags:** `Native` or `CrossOver`, plus `Works`, `Crash`, `Graphics`, `Performance` or `Audio` as they fit.
5. **No gists.** Paste the content into the post or the PR comment.

### Posting through computer use (for agents)

- Discord's message editor does not register text set through accessibility in the background (the placeholder stays and Post stays greyed out). Ask the owner for full-screen control and type real keystrokes.
- Line breaks: shift+Return (plain Return sends a message; in a forum post body it is safe to use shift+Return everywhere).
- macOS turns two spaces into ". " ("add full stop with double-space"): avoid double spaces, or fix them before sending (it changed `3  translation` to `3. translation` once).
- `#123` and `:word` can open autocomplete popups; keep a space or punctuation after them.
- Before clicking Post or pressing Return, zoom on the composer and check the text and tags; Discord's 2,000-character limit applies per message.

## Already shared upstream (2026-11-30)

Which upstream PR did what (checked on GitHub 2026-11-30; neither contains code from this fork, our contribution to both is test evidence):

| PR | What it is | Effect in the prologue cell | Status |
|---|---|---|---|
| #440 | `shader(lockstep)`: launch-EXEC masks and first lanes of lane-wide values are alike (#308); opened by Olima34, branch `lakshan/i308-uneven-barriers` | the three skinned-mesh culling programs translate; the character's body renders instead of a dark silhouette | open, draft (merged into this fork's `main` for testing) |
| #544 | `gpu(native)`: Metal ambient lighting for RT-off interiors, by bulbulogludemir | with `BAREMETAL_AMBIENT=1` the interior is lit and the clothing colour is right | merged into upstream `dev` |


- PR #440 test: https://github.com/BareMetalVI/BareMetalVI/pull/440#issuecomment-7286124778
- #23 lock counters: https://github.com/BareMetalVI/BareMetalVI/issues/23#issuecomment-7286125441
- PR #544 ambient test: https://github.com/BareMetalVI/BareMetalVI/pull/544#issuecomment-7286873750
- #23 async-probe A/B (`BAREMETAL_PROBES_ASYNC=1`: about 40 ms a frame less on the M5 Air; heat drift; intro tearing once): https://github.com/BareMetalVI/BareMetalVI/issues/23#issuecomment-7289762925
- #test-reports post: "M5 Air 24 GB - prologue cell - BAREMETAL_PROBES_ASYNC=1 A/B - 4.5-5.3 fps on, 3.8-4.4 off" (the async-probe A/B, linking the #23 comment).
- #test-reports posts: "M5 Air 24 GB - prologue cell - #440 test - 4.1 fps" (with a reply holding the `run-summary.sh` confirmation and the shirt-colour correction) and "M5 Air 24 GB - prologue cell - BAREMETAL_AMBIENT=1 (#544) - 4.3 fps".
- Candidate first code PR: the M5 Air measurement in `docs/switches/BAREMETAL_AMBIENT.md` (see NEXT-SESSION.md).
