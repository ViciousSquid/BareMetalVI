"""Summarise the marked window of an attended run log (FINDINGS/scripts/bench.sh).

    python3 -I FINDINGS/scripts/window.py <log>...

For each log, takes the 5-second frame-rate lines between `# mark start` and
`# mark end` (all of them, unlike tools/perf/world-report.sh, which skips the
first 60 s) and prints medians of frame, preparing, GPU, copy-back and draws,
the frame-time range, how many shaders were translated fresh in the window,
how many host-copy give-ups under memory pressure it logged, and reports whose
frame time exceeds preparing + GPU + copy-back by more than 2x (stalls).
"""
import re
import statistics as st
import sys

ANSI = re.compile(r"\x1b\[[0-9;]*m")
FRAME = re.compile(
    r"^\S+T(\d\d:\d\d:\d\d).*victory_gpu::host: ([0-9.]+) fps, ([0-9.]+) ms/frame "
    r"\(([0-9.]+) preparing.*?; ([0-9.]+) on the GPU; ([0-9.]+) copying back.*?\), ([0-9]+) draws/frame"
)


def window(path):
    on, rows, fresh, giveups = False, [], 0, 0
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
            if "shader translated" in line and "cached=false" in line:
                fresh += 1
            if "given up under memory pressure" in line:
                giveups += 1
            m = FRAME.search(line)
            if m:
                t, fps, ms, prep, gpu, back, draws = m.groups()
                rows.append((t, float(ms), float(prep), float(gpu), float(back), int(draws)))
    return rows, fresh, giveups


for path in sys.argv[1:]:
    rows, fresh, giveups = window(path)
    name = path.rsplit("/", 1)[-1]
    if not rows:
        print(f"{name}: no frame lines in a marked window")
        continue
    med = lambda i: st.median(r[i] for r in rows)
    ms = sorted(r[1] for r in rows)
    print(
        f"{name}: n={len(rows)} {rows[0][0]}-{rows[-1][0]}  frame {med(1):.0f} ms "
        f"({1000 / med(1):.1f} fps; range {ms[0]:.0f}-{ms[-1]:.0f})  prep {med(2):.0f}  "
        f"gpu {med(3):.0f}  back {med(4):.0f}  draws {med(5):.0f}  "
        f"fresh shaders {fresh}  memory give-ups {giveups}"
    )
    for t, ms_, prep, gpu, back, _ in rows:
        if ms_ > 2 * (prep + gpu + back):
            print(f"  stall {t}: {ms_:.0f} ms against {prep + gpu + back:.0f} prep+gpu+back")
