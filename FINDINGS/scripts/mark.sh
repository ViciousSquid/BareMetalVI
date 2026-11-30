#!/bin/sh
# Mark the newest run log in target/runs: FINDINGS/scripts/mark.sh <start|end|note> [text]
ROOT=$(CDPATH= cd "$(dirname "$0")/../.." && pwd)
log=$(ls -t "$ROOT"/target/runs/*.log | grep -v '/setup-' | head -1)
echo "# mark $1 $(date -u +%FT%TZ) ${2:-}" >> "$log"
echo "marked $1 in $log"
