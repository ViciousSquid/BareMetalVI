#!/bin/sh
# Mark the newest run log: FINDINGS/scripts/mark.sh <start|end|note> [text]
ROOT=$(CDPATH= cd "$(dirname "$0")/../.." && pwd)
log=$(ls -d "$ROOT"/runs/2*/ 2>/dev/null | sort | tail -1)baremetal.log
[ -f "$log" ] || { echo "no run log found" >&2; exit 1; }
echo "# mark $1 $(date -u +%FT%TZ) ${2:-}" >> "$log"
echo "marked $1 in $log"
