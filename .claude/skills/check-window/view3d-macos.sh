#!/bin/bash
# Turns the 3D view in the real window on macOS (Metal) by keys and resizes, and captures it. Run from the repository root, with the built
# program. Needs the permissions to record the screen and to control the computer (Accessibility) for the program that runs this.
# Usage: view3d-macos.sh <out folder> <file.tif>
set -u
out=$(cd "$1" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
export GEOTIFFY_SETTINGS="$out/settings.ron" GEOTIFFY_3D=1
rm -f "$GEOTIFFY_SETTINGS"
log="$out/3d.log"
target/release/geotiffy view "$2" >"$log" 2>&1 &
pid=$!
ax() { osascript "$here/ax-macos.applescript" "$pid" "$@"; }
# A key by its key code (System Events), which reaches the program as a real key does.
key() { osascript -e "tell application \"System Events\" to key code $1"; sleep 0.5; }
size() { osascript -e "tell application \"System Events\" to tell (first process whose unix id is $pid) to set size of window 1 to {$1, $2}"; }
shot() { screencapture -x -o -l "$window" "$out/$1.png" && echo "$1: $(sips -g pixelWidth -g pixelHeight "$out/$1.png" | awk '/pixel/ { printf "%s ", $2 }')"; }
window=
for _ in $(seq 1 60); do
    window=$(swift "$here/window-macos.swift" "$pid" 2>/dev/null | awk '$NF == "Geotiffy" { print $1; exit }')
    [ -n "$window" ] && break
    kill -0 "$pid" 2>/dev/null || break
    sleep 0.25
done
if [ -z "$window" ]; then
    echo "no window whose title ends in Geotiffy (without the permission to record the screen, titles are hidden)"
else
    sleep 3
    shot 3d-2d
    ax press 3D; sleep 5
    shot 3d
    # A pressed button keeps the keys: a click on the map takes them back.
    read -r x y w h <<<"$(ax frame Map)"
    swift "$here/click-macos.swift" $((x + w / 2)) $((y + h / 2)); sleep 1
    key 12; key 12; sleep 2 # Q twice
    shot 3d-turned
    key 116; key 116; sleep 2 # Page Up twice
    shot 3d-tilted
    key 24; key 24; sleep 3 # + (the key of = and +) twice
    shot 3d-nearer
    key 126; key 126; sleep 3 # the arrow up twice
    shot 3d-ahead
    key 115; sleep 3 # Home
    shot 3d-home
    size 900 600; sleep 3
    shot 3d-small
    size 1900 1150; sleep 3
    shot 3d-large
    ax press 3D; sleep 3
    shot 3d-off
fi
if kill -0 "$pid" 2>/dev/null; then
    echo "still open: good"
    # Only the program started here, by its own number: `$!` of a plain command is the program itself.
    [ "$(ps -o comm= -p "$pid")" = "target/release/geotiffy" ] && kill "$pid"
    wait "$pid" 2>/dev/null
else
    wait "$pid"
    echo "ended by itself, exit code $?"
fi
echo "log: $(wc -l <"$log" | tr -d ' ') lines"
