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
command preparation, descriptor mirrors and draws.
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


def window(path):
    on, vic, bm, fresh, giveups = False, [], [], 0, 0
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
            if "frame time: wall=" in line:
                bm.append({k: float(v) for k, v in FIELD.findall(line.split("frame time:", 1)[1])})
                continue
            m = VICTORY.search(line)
            if m:
                t, _fps, ms, prep, gpu, back, draws = m.groups()
                vic.append((t, float(ms), float(prep), float(gpu), float(back), int(draws)))
    return vic, bm, fresh, giveups


def med(rows, key):
    vals = [r[key] for r in rows if key in r]
    return st.median(vals) if vals else float("nan")


for path in sys.argv[1:]:
    vic, bm, fresh, giveups = window(path)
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
    else:
        print(f"{name}: no frame lines in a marked window")
WINDOW_PY
