#!/bin/sh
# One attended BareMetalVI run for the side-by-side with VIctory-macOS (finding.md §14.9).
#   VICTORY_GAME_DIR=<game folder> BAREMETAL_DIR=<BareMetalVI checkout> FINDINGS/scripts/bench-baremetal.sh <label>
# Uses the switches of BareMetalVI's README ("Run into the lit world", dev 76c23fa6), Series S,
# plus BAREMETAL_TRACE_FRAME_TIME=1 for its per-frame counters. Its run-native.sh writes the log
# under $BAREMETAL_DIR/runs/; this script records the log's path in target/runs/<stamp>-<label>.path
# so FINDINGS/scripts/mark.sh-style marks can be appended to it.
# BareMetalVI's rules: one run at a time, never force-kill a run, never attach a sampler.
# Close the game window to end it.
set -eu
[ $# -eq 1 ] || { echo "usage: $0 <label>" >&2; exit 2; }
label=$1
: "${VICTORY_GAME_DIR:?set VICTORY_GAME_DIR to the folder holding game_scarlett_master.exe}"
: "${BAREMETAL_DIR:?set BAREMETAL_DIR to the BareMetalVI checkout}"
ROOT=$(CDPATH= cd "$(dirname "$0")/../.." && pwd)
mkdir -p "$ROOT/target/runs"
if pgrep -f 'victory.exe|baremetal.app/Contents/MacOS/baremetal' >/dev/null; then
  echo "another game run is still going; end it first" >&2; exit 1
fi
stamp=$(date +%Y%m%d-%H%M%S)
before=$(ls -d "$BAREMETAL_DIR"/runs/*/ 2>/dev/null | sort | tail -1 || true)

export BAREMETAL_CONSOLE_PIPELINES=0 BAREMETAL_METAL_RESIDENCY_SETS=1 BAREMETAL_TEXTURE_DROP_TOP_MIP=1 \
  BAREMETAL_OUTPUT=1280x720 BAREMETAL_UPSCALER=6 BAREMETAL_STEP_OVER=pool BAREMETAL_PIPELINE_TIMEOUT_S=15 \
  BAREMETAL_TRACE_FRAME_TIME=1
unset BAREMETAL_PHYSICAL_TILES VICTORY_PHYSICAL_TILES

( sleep 5
  log=$(ls -d "$BAREMETAL_DIR"/runs/*/ 2>/dev/null | sort | tail -1)
  [ "$log" != "$before" ] && echo "${log}baremetal.log" > "$ROOT/target/runs/$stamp-$label.path"
  echo "# run $label start $(date -u +%FT%TZ) baremetal $(git -C "$BAREMETAL_DIR" rev-parse --short HEAD)" >> "${log}baremetal.log"
) &
"$BAREMETAL_DIR/tools/macos/run-native.sh" --console series-s "$VICTORY_GAME_DIR"
