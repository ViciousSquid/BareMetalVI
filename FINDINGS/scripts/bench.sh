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
unset BAREMETAL_PHYSICAL_TILES VICTORY_PHYSICAL_TILES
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
