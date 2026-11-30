## What this changes

Refs #537. First step of the work on the plain-store descriptor writes: the existing `BAREMETAL_TRACE_DESCRIPTORS` line now also splits the tables `NativeHost::remirror_tables` checks by what is known of the shader stages that read them.

Why: the trace's "past the shaders' bound" figures only cover tables whose stages are all known, which was about 1 scan in 600 in the steady-world run on #537 (1,038 tables in 640 frames against about 9,440 scans a frame). So they cannot size the idea of mirroring only what the shaders read, nor say which shaders stand in its way.

The new part of the line, `by shader stages (tables/entries checked/mirror attempts/attempts past the placed entries)`, counts each checked table under the first of these that holds:

- `no binding`: no shader metadata
- `sampler`: a sampler heap's table
- `split mesh`: a mesh program run as more than one pass
- `computed index`: a stage reads the heap or a table at an index it computes
- `as data`: a stage reads descriptors as data
- `known`: every read is at an entry the metadata places

The last figure is the mirror attempts past the entries the stages' metadata places (`placed_reach`, the former body of `known_reach`): the most a check of each table only that far could leave out. Another table may still need those entries, and only for `known` stages is that bound what the shaders read.

No behaviour change with the switch off or on: counters only. The fix itself will follow behind a new switch, off by default, with before/after numbers.

## How it was tested

- [x] `BAREMETAL_AMBIENT=0 cargo test -p baremetal-gpu --lib` on the arm64 host: 883 passed, 0 failed (ambient off for the `list_local` tests of #598). New: `checked_tables_count_by_what_is_known_of_their_stages`, and the count through `remirror_tables` itself in `entries_past_the_shaders_bound_are_counted_with_what_else_needs_them`
- [x] `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-gnullvm -- -D warnings`
- [x] `cargo xtask policy`
- [x] Ran the game: Rosetta build, base M5 Air 24 GB, Series S, 1280x720, into the prologue cell, 3 minutes standing still with `BAREMETAL_TRACE_DESCRIPTORS=1 BAREMETAL_TRACE_FRAME_TIME=1`. 0 refused shaders, no GPU errors, clean exit

## Switch

- Variable: `BAREMETAL_TRACE_DESCRIPTORS` (existing diagnostic, extended; no new switch)
- Default: off

## Measurement

Not a performance change. The before numbers for #537 on this Mac are in the issue (untraced: frame 229 ms, 82.5k entries mirrored, `remirror` 47.8 ms a frame).

## Evidence

From that run, per frame over 640 frames (10 trace lines), 79,205 entries mirrored again of 170,131 checked:

| stages | tables | checked | mirrored again | past the placed entries | share of mirrors |
| --- | ---: | ---: | ---: | ---: | ---: |
| computed index | 7,773 | 137,113 | 67,174 | 17,759 | 84.8% |
| as data | 1,656 | 32,001 | 11,586 | 2,876 | 14.6% |
| split mesh | 62 | 992 | 423 | 21 | 0.5% |
| known | 2 | 24 | 22 | 19 | 0.0% |

So in this scene the stages are known for 2 tables of about 9,500 a frame, and 26% of the attempts lie past the entries the metadata places. The line's other figures agree with the steady-world run on #537 (90.2% `bytes`, 79.6% made, 20.4% put off).

## Checklist

- [x] No game files, game code, disassembly listings or SDK files are included
- [x] Guesses about undocumented console behaviour are marked in the code and in docs/native-host.md (none added)
- [x] New diagnostics are behind a `BAREMETAL_*` variable and documented (`docs/native-host.md`)
