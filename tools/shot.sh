#!/bin/sh
# Launch railplan in a given demo state, capture its window, quit.
#   tools/shot.sh <out.png> [demo-spec]      e.g. tools/shot.sh /tmp/a.png loop,dark
set -e
OUT=$1; DEMO=${2:-}
HERE=$(cd "$(dirname "$0")/.." && pwd)
WINID=${WINID_BIN:-$HERE/target/winid}
if [ ! -x "$WINID" ]; then swiftc -O "$HERE/tools/winid.swift" -o "$WINID"; fi
RAILPLAN_DEMO=$DEMO "$HERE/target/debug/railplan" >/dev/null 2>&1 &
PID=$!
sleep "${DELAY:-3}"
screencapture -x -o -l "$("$WINID")" "$OUT"
kill $PID
