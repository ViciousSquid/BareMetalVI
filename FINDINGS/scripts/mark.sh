#!/bin/sh
# Mark the newest run log: FINDINGS/scripts/mark.sh <start|end|note> [text]
# The newest entry in target/runs is either a VIctory log (*.log) or, for a
# BareMetalVI run, a *.path file naming that run's log (bench-baremetal.sh).
ROOT=$(CDPATH= cd "$(dirname "$0")/../.." && pwd)
newest=$(ls -t "$ROOT"/target/runs/*.log "$ROOT"/target/runs/*.path 2>/dev/null | grep -vE '/(setup-|window-)' | head -1)
case "$newest" in
  *.path) log=$(cat "$newest") ;;
  *) log=$newest ;;
esac
[ -n "$log" ] && [ -f "$log" ] || { echo "no run log found" >&2; exit 1; }
echo "# mark $1 $(date -u +%FT%TZ) ${2:-}" >> "$log"
echo "marked $1 in $log"
