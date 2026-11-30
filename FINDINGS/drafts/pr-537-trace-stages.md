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

No behaviour change with the switch off or on: counters only. The fix itself will follow in this pull request behind a new switch, off by default, with before/after numbers.

## How it was tested

- [x] `cargo test -p baremetal-gpu` on the arm64 host: 876 passed with `native::list_local` left out (the trace's unit tests, and the count through `remirror_tables` itself in `mirror_tests`). Three `native::list_local` tests fail with and without this change (#598)
- [x] `cargo test -p baremetal-hle -p baremetal -p xtask`
- [x] `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-gnullvm -- -D warnings`
- [x] `cargo xtask policy`
- [ ] Ran the game: a steady run with the trace on (prologue cell, base M5 Air 24 GB) comes next; numbers will be posted here and on #537

## Switch

- Variable: `BAREMETAL_TRACE_DESCRIPTORS` (existing diagnostic, extended; no new switch yet)
- Default: off

## Measurement

Not a performance change yet. Where this Mac stands before any fix (prologue cell, standing still, Series S, 1280x720, 3-minute windows, medians a frame over four runs): 81.4k to 82.9k entries mirrored, `remirror` 43 to 56 ms, `mirror` 20 to 32 ms, of a 189 to 262 ms frame. Details on #537.

## Evidence

The new part of the line, from the unit test: `by shader stages (tables/entries checked/mirror attempts/attempts past the placed entries): known 2/32/9/4, computed index 1/24/20/14, as data 0/0/0/0, split mesh 0/0/0/0, no binding 1/16/2/2, sampler 0/0/0/0`.

## Checklist

- [x] No game files, game code, disassembly listings or SDK files are included
- [x] Guesses about undocumented console behaviour are marked in the code and in docs/native-host.md (none added)
- [x] New diagnostics are behind a `BAREMETAL_*` variable and documented (`docs/native-host.md`)
