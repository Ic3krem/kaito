#!/bin/bash
# Runs the real app on a Mac with its own empty data folder, uses it like a person, and saves a picture of each step.
# tools/mac-shot.sh path/to/kaito out-folder
set -euo pipefail
app=$1; out=$2; mkdir -p "$out"
data=$(mktemp -d); export APPDATA="$data" LOCALAPPDATA="$data"
here=$(cd "$(dirname "$0")" && pwd)
swiftc -O -o "$data/drive" "$here/mac-drive.swift"
d() { "$data/drive" "$@"; }
read -r w h <<<"$(d size)"; mid=$((w / 2)); echo "screen ${w}x${h}"
shot() { screencapture -x "$out/$1.png"; }
d move "$mid" $((h / 2))
"$app" >"$out/kaito.log" 2>&1 & pid=$!
trap 'kill $pid 2>/dev/null || true' EXIT
start=$SECONDS
alive() { kill -0 $pid 2>/dev/null || { echo "Kaito stopped at: $1"; cat "$out/kaito.log"; exit 1; }; }
sleep 4; shot 1-rest; alive start
d move "$mid" 6; sleep 1; shot 2-hover; alive hover
d click "$mid" 6; sleep 1.5; shot 3-open; alive click
d type "hello kaito"; sleep 0.5; shot 4-typed; alive type
d key 53; sleep 1; d key 53; sleep 1.5; shot 5-escape; alive escape
d key 40 ctrlopt; sleep 1.5; shot 6-shortcut; alive shortcut
d click $((mid + 500)) $((h - 200)); sleep 1.5; shot 7-outside; alive outside
d drag "$mid" 6 $((w - 10)) $((h / 2)); sleep 2; shot 8-dragged-right; alive drag
while [ $((SECONDS - start)) -lt 30 ]; do sleep 1; done
alive "30 seconds"
if [ -e "$data/Kaito/crash.log" ]; then cat "$data/Kaito/crash.log"; exit 1; fi
ps -o rss=,%cpu= -p $pid | awk '{printf "memory %d MB, cpu %s%%\n", $1/1024, $2}'
cat "$out/kaito.log"
