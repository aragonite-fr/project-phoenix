#!/bin/sh
set -eu
BIN=${PHX_BIN:-$HOME/discord-phoenix/int-bin}
OUT=${1:-/mnt/windata/project-phoenix/qa/$(date +%Y%m%d-%H%M)}
PY=${PHX_QA_PY:-$HOME/discord-phoenix-ref/.venv/bin/python}
"$PY" "$(dirname "$0")/qa.py"
mkdir -p "$OUT"
export PHX_AUTOMATION=1 PHX_QA_REAL=1 PHX_AUTOMATION_NAME=qa PHX_MCP_SESSION="qa-run-$$"
export PHX_MCP="$BIN/phoenix-mcp"
sock="$XDG_RUNTIME_DIR/discord-phoenix-automation/qa.sock"
phoenix-nice "$BIN/automation_host" >"$OUT/host.log" 2>&1 &
host=$!
trap '"$PHX_MCP" call restart >/dev/null 2>&1 || true; sleep 1; kill "$host" 2>/dev/null || true' EXIT INT TERM
n=0
until [ -S "$sock" ]; do
  n=$((n + 1))
  [ "$n" -lt 240 ] || { echo "qa host did not start, see $OUT/host.log"; exit 1; }
  kill -0 "$host" 2>/dev/null || { echo "qa host exited, see $OUT/host.log"; exit 1; }
  sleep 0.5
done
"$PY" "$(dirname "$0")/scenarios.py" "$OUT"
