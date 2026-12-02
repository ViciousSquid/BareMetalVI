@buddybot89, agreed, thanks. The split as I understand it:

- **You:** the resolve path, #613 (`resolve_pool_followed` and the mapping list).
- **Me:** the rest of this issue: how many entries are mirrored at all (the two ideas in the issue text: only what the shaders read, or the store sites), the per-entry cost in `mirror_quick` / `mirror_record`, and the `miss_uncacheable` entries.

Three notes:

1. #613 is opened against `dev`, which was retired this evening (#604): pull requests go to `main` now. `main` contains `dev` f9922dde, and your commit merges cleanly on `main` 1d71c093 together with my first commit (checked with `git merge-tree`).
2. My first commit only extends the `BAREMETAL_TRACE_DESCRIPTORS` line: the tables checked, split by what is known of the shader stages that read them, to size the "only what the shaders read" idea. It touches `remirror_tables` and one existing test in `mirror_tests.rs`, none of your lines. Draft PR to follow.
3. Thanks for the timer note. I'll read the traced `remirror` and `mirror` times as upper bounds and compare only runs with the same switches.

**Untraced-descriptor baseline on this Mac, on `main` 1d71c093** (base M5 Air 24 GB, prologue cell, standing still, Series S, 1280x720, `BAREMETAL_TRACE_FRAME_TIME=1`, 829 frames in 3 minutes, medians a frame):

| | a frame |
| --- | ---: |
| frame | 229 ms |
| GPU | 102 ms |
| `mirrors` | 82,522 (54,519 of them quick) |
| `remirror` | 47.8 ms (8,370 calls) |
| `mirror` | 27.9 ms |
| tables scanned / skipped as clean | 9,396 / 8,175 |
| `pool_last` / `pool_search` | 36,882 / 5,244 |
| `miss_uncacheable` | 54,667 |

So the path #613 changes is reached about 5.2k times a frame here. When your branch is ready for testing I can run it A/B on this Mac (Rosetta) and post the result on #613.
