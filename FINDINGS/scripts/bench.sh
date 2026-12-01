#!/bin/sh
# One attended run of this fork (FINDINGS/README.md, "Running and measuring").
#   BAREMETAL_GAME_DIR=<folder with the title's main executable> FINDINGS/scripts/bench.sh <label>
# Switches of upstream's README "lit world" recipe, Series S, 1280x720, plus
# BAREMETAL_TRACE_FRAME_TIME=1 for the per-frame counters window.py reads.
# Rules: one run at a time, never force-kill a run, never attach a sampler.
# Close the game window to end it.
set -eu
[ $# -eq 1 ] || { echo "usage: $0 <label>" >&2; exit 2; }
label=$1
: "${BAREMETAL_GAME_DIR:?set BAREMETAL_GAME_DIR to the game folder}"
ROOT=$(CDPATH= cd "$(dirname "$0")/../.." && pwd)
if pgrep -f 'victory.exe|baremetal.app/Contents/MacOS/baremetal' >/dev/null; then
  echo "another game run is still going; end it first" >&2; exit 1
fi
export BAREMETAL_CONSOLE_PIPELINES=0 BAREMETAL_METAL_RESIDENCY_SETS=1 BAREMETAL_TEXTURE_DROP_TOP_MIP=1 \
  BAREMETAL_OUTPUT=1280x720 BAREMETAL_UPSCALER=6 BAREMETAL_STEP_OVER=pool BAREMETAL_PIPELINE_TIMEOUT_S=15 \
  BAREMETAL_TRACE_FRAME_TIME=1 BAREMETAL_AMBIENT=1
# Since upstream #597, BAREMETAL_AMBIENT=1 takes its pass selectors from the console pipeline
# profile, and a selector replaces the match by name (upstream #598). With stream pipelines
# (BAREMETAL_CONSOLE_PIPELINES=0, above) the passes have other hashes, so nothing was lit (run D1).
# These are the three passes this recipe binds at the first world frame, at the places the match
# by name used before: resolve root slot 1 entry 22, reflection root slot 1 entry 5, sky.
# Check the log for three "native ambient pass encoded" lines.
export BAREMETAL_AMBIENT_PASS="${BAREMETAL_AMBIENT_PASS:-34fb51b8a0312e82:r1.22}" \
  BAREMETAL_AMBIENT_REFLECT_PASS="${BAREMETAL_AMBIENT_REFLECT_PASS:-6fad2980c2774c90:r1.5}" \
  BAREMETAL_AMBIENT_SKY_PASS="${BAREMETAL_AMBIENT_SKY_PASS:-a7cfe758751c20aa}"
unset BAREMETAL_PHYSICAL_TILES VICTORY_PHYSICAL_TILES
# BENCH_NO_FRAME_TRACE=1: without BAREMETAL_TRACE_FRAME_TIME, whose timers and counters run at
# every mirror. window.sh then gives the frame time from the frame log alone.
[ "${BENCH_NO_FRAME_TRACE:-0}" = 1 ] && unset BAREMETAL_TRACE_FRAME_TIME
before=$(ls -d "$ROOT"/runs/2*/ 2>/dev/null | sort | tail -1 || true)
( sleep 5
  log=$(ls -d "$ROOT"/runs/2*/ 2>/dev/null | sort | tail -1)
  [ "$log" != "$before" ] && {
    echo "# run $label start $(date -u +%FT%TZ) $(git -C "$ROOT" rev-parse --short HEAD)"
    # Every switch of this run but the game folder, so an A/B log says which side it is.
    echo "# switches $(env | grep '^BAREMETAL_' | grep -v '^BAREMETAL_GAME_DIR=' | grep -v '^BAREMETAL_KEYS=' | sort | tr '\n' ' ')"
  } >> "${log}baremetal.log"
) &
"$ROOT/tools/macos/run-native.sh" --console series-s "$BAREMETAL_GAME_DIR"
