#!/bin/sh
# One attended run of the merged tree, Series S profile (FINDINGS/finding.md §14).
#   VICTORY_GAME_DIR=<folder with game_scarlett_master.exe> FINDINGS/scripts/bench.sh <label> A|B
# A = upstream's 24gb set. B = the pre-merge known-good switches (args.txt).
# The user drives the menus and the intro by hand: no VICTORY_KEYS and no
# input replay. When they stand in the playable area, mark the log with
# FINDINGS/scripts/mark.sh start, wait 3 minutes, mark end, and read the
# window's frame lines with tools/perf/world-report.sh. The game does not exit
# by itself; quit it, or end it with
#   WINEPREFIX="$PWD/target/wineprefix-play" target/wine-cx/bin/wineserver -k
set -eu
[ $# -eq 2 ] || { echo "usage: $0 <label> A|B" >&2; exit 2; }
label=$1 cfg=$2
: "${VICTORY_GAME_DIR:?set VICTORY_GAME_DIR to the folder holding game_scarlett_master.exe}"
export VICTORY_GAME_DIR
ROOT=$(CDPATH= cd "$(dirname "$0")/../.." && pwd)
LOGS="$ROOT/target/runs"   # git-ignored, survives a restart (unlike /tmp)
mkdir -p "$LOGS"
stamp=$(date +%Y%m%d-%H%M%S)
log="$LOGS/$stamp-$label.log"

export VICTORY_OUTPUT=1280x720
# Series S at 1280x720: FSR4 refuses the size ("maxUpscaleSize must be
# 1920x1080") and the scene plane stays black (run 1b). The title's own
# upscaler works, as every Series S report in the README uses.
export VICTORY_UPSCALER=6
# No automatic bench exit: on Series S the credits sequence already draws
# 3,000-6,000 draws a frame, so a draw-count warm-up ended run 1 before the
# playable area.
unset VICTORY_BENCH_WARM_DRAWS VICTORY_BENCH_WARMUP VICTORY_BENCH_EXIT_FRAMES VICTORY_BENCH_OUT
# Never on the M5 Air: a run with it reset the machine on 2026-11-30.
unset VICTORY_PHYSICAL_TILES

case "$cfg" in
  A) export VICTORY_SET=24gb ;;
  # B's wide-store lists come from the cache like A's: runtime-patches/ has
  # the same main and BVH-builder lists but none for bink2scarlett,
  # libhttpclient or the Series S upscaler, which would leave B open to a
  # Rosetta stop that A is protected from.
  B) export VICTORY_FAULT_TRACKING=1 VICTORY_PATCH_MASKED=all VICTORY_FLIGHT1=1 ;;
  *) echo "config must be A or B" >&2; exit 2 ;;
esac

{
  echo "# run $label config $cfg  start $(date -u +%FT%TZ)  rev $(git -C "$ROOT" rev-parse --short HEAD)$(git -C "$ROOT" diff --quiet || echo -dirty)"
  echo "# console series-s"
  env | grep -E '^(VICTORY_|WINE)' | grep -v '^VICTORY_GAME_DIR=' | sort | sed 's/^/# env /'
  pmset -g therm | sed 's/^/# therm /'
} > "$log"
echo "logging to $log"
"$ROOT/tools/macos/victory.sh" run --console series-s \
  --execute "$VICTORY_GAME_DIR/game_scarlett_master.exe" >> "$log" 2>&1 || echo "# victory exited with $?" >> "$log"
echo "# end $(date -u +%FT%TZ)" >> "$log"
echo "done: $log"
