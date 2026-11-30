#!/bin/sh
# Medians of the marked window of attended run logs: FINDINGS/scripts/window.sh <log>...
# (Python inside: this repository allows no .py files.)
exec python3 -I - "$@" <<'WINDOW_PY'
"""Summarise the marked window of an attended run log.

    FINDINGS/scripts/window.sh <log>...

Reads the lines between `# mark start` and `# mark end`.

VIctory-macOS logs (its own FINDINGS/scripts/bench.sh): the 5-second frame-rate lines,
all of them (tools/perf/world-report.sh skips the first 60 s). Prints medians
of frame, preparing, GPU (submission-to-landing wall time), copy-back and
draws, fresh shader translations, host-copy give-ups under memory pressure,
and reports whose frame time exceeds preparing + GPU + copy-back by over 2x.

BareMetalVI logs (FINDINGS/scripts/bench.sh here, with
BAREMETAL_TRACE_FRAME_TIME=1): the per-frame `frame time:` lines. Prints
medians of wall, the host lock held and its biggest parts, GPU execution
(sum of Metal command-buffer GPU times), a frame's texture probe and prepare
times (sync_probe is the worker thread's time under BAREMETAL_PROBES_ASYNC=1),
command preparation, descriptor mirrors and draws, then a line on the descriptor
work alone (upstream #537): the time and count of table remirrors and of
mirrors, tables scanned and skipped as clean, and the mirror cache's misses.
With BAREMETAL_TRACE_DESCRIPTORS=1 a third line gives the window's
`descriptor remirror` lines (one every 64 frames) as figures a frame: entries
checked, mirrored again and why, and how those mirrors ended, and a fourth
splits the checked tables by what is known of their shader stages. The trace has a
cost of its own: take frame times from a run without it.

Every BareMetalVI log, traced or not, also gets a `frame log` line: the frame
time from the timestamps of the `native draws so far frame=N` lines (one every
64 frames), which needs no switch. With BENCH_NO_FRAME_TRACE=1 (bench.sh) it is
the only frame time there is, and the one free of the frame-time trace's cost.
"""
import re
import statistics as st
import sys

ANSI = re.compile(r"\x1b\[[0-9;]*m")
VICTORY = re.compile(
    r"^\S+T(\d\d:\d\d:\d\d).*victory_gpu::host: ([0-9.]+) fps, ([0-9.]+) ms/frame "
    r"\(([0-9.]+) preparing.*?; ([0-9.]+) on the GPU; ([0-9.]+) copying back.*?\), ([0-9]+) draws/frame"
)
FIELD = re.compile(r"(\w+)=([0-9.]+)")
REMIRROR = re.compile(
    r"descriptor remirror: (\d+) records changed of (\d+) checked over (\d+) frames \(\d+ a frame\), "
    r"(\d+) submissions, most in one (\d+); why: (.*?); mirrors: (\d+) made, (\d+) put off, (\d+) failed; "
    r"reads failed: (\d+);.*?past the shaders' bound: (\d+) tables, (\d+) entries checked, (\d+) mirror attempts"
)
STAGES = re.compile(r"by shader stages \([^)]*\): (.*?); by heap")
STAGE = re.compile(r"([a-z][a-z ]*?) (\d+)/(\d+)/(\d+)/(\d+)(?:, |$)")
FRAMELOG = re.compile(r"^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?)Z .*native draws so far frame=(\d+) ")
WHY = re.compile(r"([a-z][a-z ]*?) (\d+)(?:, |$)")
COST = re.compile(r"descriptor mirror cost: .*?: (.*)$")
DECODES = re.compile(r"descriptor mirror decodes: .*?: (.*?)(?: frame=\d+)?$")
DECODE_FIELD = re.compile(r"(\w+)=([0-9.]+)")
COST_PIECE = re.compile(r"(\w+)=([0-9.]+)x([0-9.]+)ns=([0-9.]+)ms")
COST_FIELD = re.compile(r"(?:^| )(tables|total|clock_ns|compared|compare_entry_ns)=([0-9.]+)")


def window(path):
    on, vic, bm, fresh, giveups, trace, blocks, cost, decodes = False, [], [], 0, 0, [], [], [], []
    with open(path, errors="replace") as f:
        for line in f:
            line = ANSI.sub("", line)
            if line.startswith("# mark start"):
                on = True
                continue
            if line.startswith("# mark end"):
                break
            if not on:
                continue
            if ("shader translated" in line and "cached=false" in line) or "hit=false" in line:
                fresh += 1
            if "given up under memory pressure" in line:
                giveups += 1
            m = FRAMELOG.search(line)
            if m:
                from datetime import datetime
                blocks.append((datetime.fromisoformat(m.group(1)).timestamp(), int(m.group(2))))
                continue
            m = DECODES.search(line)
            if m:
                decodes.append(m.group(1))
                continue
            m = COST.search(line)
            if m:
                cost.append(m.group(1))
                continue
            m = REMIRROR.search(line)
            if m:
                by = STAGES.search(line)
                trace.append(m.groups() + (by.group(1) if by else "",))
                continue
            if "frame time: wall=" in line:
                bm.append({k: float(v) for k, v in FIELD.findall(line.split("frame time:", 1)[1])})
                continue
            m = VICTORY.search(line)
            if m:
                t, _fps, ms, prep, gpu, back, draws = m.groups()
                vic.append((t, float(ms), float(prep), float(gpu), float(back), int(draws)))
    return vic, bm, fresh, giveups, trace, blocks, cost, decodes


def med(rows, key):
    vals = [r[key] for r in rows if key in r]
    return st.median(vals) if vals else float("nan")


for path in sys.argv[1:]:
    vic, bm, fresh, giveups, trace, blocks, cost, decodes = window(path)
    # Frame time from the frame log alone: each pair of neighbouring lines is one block.
    per = [1000 * (t1 - t0) / (f1 - f0) for (t0, f0), (t1, f1) in zip(blocks, blocks[1:]) if f1 > f0]
    if per:
        whole = 1000 * (blocks[-1][0] - blocks[0][0]) / (blocks[-1][1] - blocks[0][1])
        print(
            f"{path.rsplit('/', 1)[-1]} frame log: {len(per)} blocks of 64 frames, {blocks[-1][1] - blocks[0][1]} frames  "
            f"frame {st.median(per):.0f} ms median of blocks ({1000 / st.median(per):.1f} fps; "
            f"range {min(per):.0f}-{max(per):.0f}), {whole:.0f} ms mean"
        )
    if cost:
        # BAREMETAL_TRACE_MIRROR_COST: each line is already a frame's figures over 64 frames;
        # the mean of the lines, and a piece's time as its milliseconds over its count.
        pieces, fields = {}, {}
        for line in cost:
            for kind, n, _ns, ms in COST_PIECE.findall(line):
                row = pieces.setdefault(kind, [0.0, 0.0])
                row[0] += float(n)
                row[1] += float(ms)
            for key, v in COST_FIELD.findall(line):
                fields[key] = fields.get(key, 0.0) + float(v)
        n = len(cost)
        print(
            f"{path.rsplit('/', 1)[-1]} mirror cost ({n} lines, one table check in 16 timed), a frame: "
            f"tables {fields.get('tables', 0) / n:.0f}  total {fields.get('total', 0) / n:.1f} ms  "
            f"compared {fields.get('compared', 0) / n:.0f} entries  clock {fields.get('clock_ns', 0) / n:.0f} ns a read"
        )
        print(
            "  pieces a frame x mean ns = ms: "
            + ", ".join(
                f"{kind} {c / n:.0f} x {1e6 * ms / c if c else 0:.0f} = {ms / n:.2f}"
                for kind, (c, ms) in sorted(pieces.items(), key=lambda kv: -kv[1][1])
            )
        )
    if decodes:
        sums = {}
        for line in decodes:
            for key, v in DECODE_FIELD.findall(line):
                sums[key] = sums.get(key, 0.0) + float(v)
        print(
            f"  general mirrors by what the cache held, a frame ({len(decodes)} lines): "
            + ", ".join(f"{key} {v / len(decodes):.1f}" for key, v in sums.items())
        )
    name = path.rsplit("/", 1)[-1]
    if bm:
        walls = sorted(r["wall"] for r in bm)
        w = med(bm, "wall")
        print(
            f"{name} [BareMetalVI]: n={len(bm)} frames  frame {w:.0f} ms ({1000 / w:.1f} fps; "
            f"range {walls[0]:.0f}-{walls[-1]:.0f})  gpu {med(bm, 'gpu'):.0f}  lock_held {med(bm, 'lock_held'):.0f} "
            f"(submit {med(bm, 'hold_submit'):.0f}, sync {med(bm, 'hold_sync'):.0f}, timer {med(bm, 'hold_timer'):.0f}, "
            f"list {med(bm, 'hold_list'):.0f})  sync_probe {med(bm, 'sync_probe'):.0f} "
            f"({med(bm, 'probe_reads'):.0f} reads)  sync_prepare {med(bm, 'sync_prepare'):.0f}  "
            f"prep {med(bm, 'prep'):.0f}  mirrors {med(bm, 'mirrors'):.0f}  draws {med(bm, 'draws'):.0f}  "
            f"fresh shaders {fresh}"
        )
        print(
            f"  descriptors: remirror {med(bm, 'remirror'):.1f} ms ({med(bm, 'remirrors'):.0f} calls)  "
            f"mirror {med(bm, 'mirror'):.1f} ms ({med(bm, 'mirrors'):.0f})  tables scanned {med(bm, 'table_scan'):.0f}, "
            f"clean {med(bm, 'table_clean'):.0f}, entries skipped {med(bm, 'table_entries_skipped'):.0f}  "
            f"cached {med(bm, 'mirror_cached'):.0f}  misses: uncacheable {med(bm, 'miss_uncacheable'):.0f}, "
            f"stale {med(bm, 'miss_stale'):.0f}, cold {med(bm, 'miss_cold'):.0f}  submits {med(bm, 'submits'):.0f}"
        )
        if trace:
            frames = sum(int(t[2]) for t in trace)
            per = lambda n: n / max(frames, 1)
            tot = lambda i: sum(int(t[i]) for t in trace)
            why = {}
            for t in trace:
                for name, n in WHY.findall(t[5]):
                    why[name] = why.get(name, 0) + int(n)
            again = tot(0)
            causes = ", ".join(
                f"{name} {per(n):.0f} ({100 * n / max(again, 1):.1f}%)"
                for name, n in sorted(why.items(), key=lambda kv: -kv[1])
                if n
            )
            print(
                f"  descriptor trace ({len(trace)} lines, {frames} frames), a frame: checked {per(tot(1)):.0f}  "
                f"mirrored again {per(again):.0f}  why: {causes}  made {per(tot(6)):.0f}, put off {per(tot(7)):.0f}, "
                f"failed {per(tot(8)):.0f}  reads failed {per(tot(9)):.0f}  submissions {per(tot(3)):.1f}, "
                f"most in one {max(int(t[4]) for t in trace)}  past the shaders' bound: {tot(10)} tables, "
                f"{tot(11)} entries, {tot(12)} attempts in the window"
            )
            stages = {}
            for t in trace:
                for name, *nums in STAGE.findall(t[13]):
                    row = stages.setdefault(name, [0, 0, 0, 0])
                    for i, n in enumerate(nums):
                        row[i] += int(n)
            if stages:
                print(
                    "  by shader stages, a frame (tables, checked, mirrored again, of those past the placed entries): "
                    + ", ".join(
                        f"{name} {per(r[0]):.0f}/{per(r[1]):.0f}/{per(r[2]):.0f}/{per(r[3]):.0f} "
                        f"({100 * r[2] / max(again, 1):.1f}% of mirrors)"
                        for name, r in sorted(stages.items(), key=lambda kv: -kv[1][2])
                        if r[0]
                    )
                )
    elif vic:
        m = lambda i: st.median(r[i] for r in vic)
        ms = sorted(r[1] for r in vic)
        print(
            f"{name} [VIctory]: n={len(vic)} {vic[0][0]}-{vic[-1][0]}  frame {m(1):.0f} ms "
            f"({1000 / m(1):.1f} fps; range {ms[0]:.0f}-{ms[-1]:.0f})  prep {m(2):.0f}  "
            f"gpu {m(3):.0f}  back {m(4):.0f}  draws {m(5):.0f}  "
            f"fresh shaders {fresh}  memory give-ups {giveups}"
        )
        for t, ms_, prep, gpu, back, _ in vic:
            if ms_ > 2 * (prep + gpu + back):
                print(f"  stall {t}: {ms_:.0f} ms against {prep + gpu + back:.0f} prep+gpu+back")
    elif not per:
        print(f"{name}: no frame lines in a marked window")
WINDOW_PY
