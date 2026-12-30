#!/bin/bash
# Runs the real app on a Mac with its own empty data folder, uses it like a person, and saves a picture of each step.
# [KAITO_FAKE_NOTCH=185x32] tools/mac-shot.sh path/to/kaito out-folder
set -euo pipefail
app=$1; out=$2; mkdir -p "$out"
data=$(mktemp -d); export APPDATA="$data" LOCALAPPDATA="$data"
here=$(cd "$(dirname "$0")" && pwd)
swiftc -O -o "$data/drive" "$here/mac-drive.swift"
d() { "$data/drive" "$@"; }
read -r w h <<<"$(d size)"; mid=$((w / 2)); echo "screen ${w}x${h}, notch ${KAITO_FAKE_NOTCH:-its own}"
shot() { screencapture -x "$out/$1.png"; }
d move "$mid" $((h / 2))
"$app" >"$out/kaito.log" 2>&1 & pid=$!
core() { sed -n 's/.*"pid": *\([0-9]*\).*/\1/p' "$data/Kaito/core.json" 2>/dev/null; }
trap 'kill $pid $(core) 2>/dev/null || true; pkill -f "$data/Player.app" || true' EXIT
start=$SECONDS
bad() { echo "FAILED: $1"; sample $pid 1 -file "$out/stack.txt" >/dev/null 2>&1 || true; cat "$out/kaito.log"; exit 1; }
alive() { kill -0 $pid 2>/dev/null || bad "Kaito stopped at: $1"; }
sleep 3; shot 1-start; alive start
sleep 7
# processor time used in 5 s, in % of one core (ps's own %cpu is an average that lags behind)
secs() { ps -o cputime= -p $pid | awk -F: '{s=0; for(i=1;i<=NF;i++) s=s*60+$i; print s}'; }
cpu() { local a b; a=$(secs); sleep 5; b=$(secs); echo "cpu $1: $(echo "$a $b" | awk '{printf "%.0f", ($2-$1)*20}')%"; }
cpu "at rest"; shot 2-rest
d move "$mid" 6; sleep 1; shot 3-hover; alive hover
d click "$mid" 6; sleep 1; d click "$mid" 6; sleep 1.5; shot 4-open; alive click
d key 53; sleep 1.5; shot 5-escape
d key 40 ctrlopt; sleep 1.5; d type "héllo kaito 🙂"; sleep 0.5; shot 6-shortcut-typed; alive type
grep -q FocusTellKaito "$out/kaito.log" || bad "the shortcut did nothing"
d click $((w / 3)) $((h - 200)); sleep 1.5; shot 7-outside; alive outside
d right "$mid" 6; sleep 3; shot 8-menu; cpu "menu open"; sample $pid 2 -file "$out/menu-profile.txt" >/dev/null 2>&1 || true; alive menu
grep -q "menu: shown" "$out/kaito.log" || bad "the menu did not open"
d click $((w / 4)) $((h - 160)); sleep 1
# music and volume, when the helper is built (tools/mac-media.sh)
if [ -d "$here/../out/mediaremote" ]; then
  p="$data/Player.app/Contents"; mkdir -p "$p/MacOS"
  swiftc -O -o "$p/MacOS/player" "$here/mac-player.swift"
  /usr/libexec/PlistBuddy -c 'Add :CFBundleIdentifier string test.kaito.player' -c 'Add :CFBundleExecutable string player' -c 'Add :CFBundleName string Player' "$p/Info.plist" >/dev/null
  open --stdout "$data/player.log" "$data/Player.app"; sleep 4; shot 8a-song; alive song
  helper() { /usr/bin/perl "$here/../out/mediaremote/mediaremote-adapter.pl" "$here/../out/mediaremote/MediaRemoteAdapter.framework" "$@"; }
  echo "macOS says: $(helper get --no-artwork | cut -c1-300)"
  helper send 2 || true; sleep 2; shot 8b-paused; echo "player: $(tr '\n' ' ' <"$data/player.log")"
  osascript -e 'set volume output volume 70' -e 'delay 1' -e 'set volume output volume 30' || true; sleep 0.7; shot 8c-volume; alive volume
  pkill -f "$data/Player.app" || true; sleep 1
fi
d move "$mid" 6; sleep 1; d drag "$mid" 6 $((w - 10)) $((h / 2)); sleep 2; shot 9-dragged-right; alive drag
grep -q '"edge": *"right"' "$data/Kaito/notch.json" || bad "dragging to the right edge did nothing"
while [ $((SECONDS - start)) -lt 30 ]; do sleep 1; done
alive "30 seconds"
[ ! -e "$data/Kaito/crash.log" ] || { cat "$data/Kaito/crash.log"; bad "crash.log"; }
# where the menu window is now: left, top, right, bottom. Points inside it count from its corners, with a 30 px title bar (ui/menu.slint)
window() { read -r wl wt wr wb < <(d window $pid) || bad "no menu window"; echo "window $wl $wt $wr $wb"; }
# the chat inside the window, when the backend is built (out/core-pub): switch AI on, open the Chat page, type
if [ -x "$here/../out/core-pub/Kaito.Core" ]; then
  [ -n "$(core)" ] || bad "Kaito.Core did not start"
  ps -o rss= -p "$(core)" | awk '{printf "backend memory %d MB\n", $1/1024}'
  kill $pid; wait $pid 2>/dev/null || true
  "$app" --open-menu-at 2 >>"$out/kaito.log" 2>&1 & pid=$!
  sleep 5; window; d click $((wl + 153)) $((wb - 36)); sleep 6; shot 9b-ai-on; alive "AI on"
  d click $((wl + 64)) $((wt + 291)); sleep 6; shot 10-chat; d click $((wl + 500)) $((wb - 38)); sleep 0.5; d type "héllo from the Mac"; sleep 0.5; shot 11-chat-typed; alive chat
  d drag $((wl + 300)) $((wt + 12)) $((wl + 340)) $((wt + 52)); sleep 1; shot 11b-chat-moved
  echo "agents: $(pgrep -fl agents/index.js || echo none)"
fi
ps -o rss= -p $pid | awk '{printf "memory %d MB\n", $1/1024}'
# Settings, Quit Kaito: Kaito, its backend, its agents and its music helper all end
if [ -x "$here/../out/core-pub/Kaito.Core" ]; then
  kill $pid; wait $pid 2>/dev/null || true
  rm -f "$data/Kaito/notch.json" # back to the top edge
  "$app" >>"$out/kaito.log" 2>&1 & pid=$!
  sleep 5; d right "$mid" 6; sleep 2; window; d click $((wl + 64)) $((wb - 78)); sleep 1; shot 12-settings; alive settings
  c=$(core); m=$(pgrep -P $pid perl || true); [ -n "$c" ] || bad "no backend to quit"
  [ -n "$m" ] || [ ! -d "$here/../out/mediaremote" ] || bad "no music helper to quit"
  d click $((wr - 53)) $((wt + 446)); sleep 3
  for p in $pid $c $m $(pgrep -f agents/index.js || true); do ! kill -0 "$p" 2>/dev/null || { ps -p "$p"; shot 13-still-here; bad "still running after Quit"; }; done
  echo "quit: Kaito, backend and music helper ended"
fi
cat "$out/kaito.log"
