#!/bin/bash
# Turns the 3D view in the real window on macOS (Metal) by keys, the compass and "Light", clicks for the values and a measured line on the
# ground, opens features above the ground (a file of make_lifted.py, if given) through the system's dialog, resizes, and captures each.
# Run from the repository root, with the built program. Needs the permissions to record the screen and to control the computer
# (Accessibility) for the program that runs this.
# Usage: view3d-macos.sh <out folder> <file.tif> [lifted.geojson]
set -u
out=$(cd "$1" && pwd)
lifted=${3:+$(cd "$(dirname "$3")" && pwd)/$(basename "$3")}
here=$(cd "$(dirname "$0")" && pwd)
export GEOTIFFY_SETTINGS="$out/settings.ron"
rm -f "$GEOTIFFY_SETTINGS"
log="$out/3d.log"
target/release/geotiffy view "$2" >"$log" 2>&1 &
pid=$!
failures=0
ax() { osascript "$here/ax-macos.applescript" "$pid" "$@"; }
# A key by its key code (System Events), which reaches the program as a real key does.
key() {
    osascript -e "tell application \"System Events\"
        if unix id of (first process whose frontmost is true) is not $pid then error \"another program is in front\"
        key code $1
    end tell" || failures=$((failures + 1))
    sleep 0.5
}
click() { swift "$here/click-macos.swift" "$pid" "$1" "$2" || failures=$((failures + 1)); sleep 0.5; }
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
    failures=$((failures + 1))
else
    # WINDOW_AT="600 60" moves the window, away from another program's question that waits on the screen.
    [ -n "${WINDOW_AT:-}" ] && osascript -e "tell application \"System Events\" to tell (first process whose unix id is $pid) to set position of window 1 to {${WINDOW_AT/ /, }}"
    sleep 3
    shot 3d-2d
    ax press 3D; sleep 5
    shot 3d
    # A pressed button keeps the keys: a click on the map takes them back.
    read -r x y w h <<<"$(ax frame Map)"
    cx=$((x + w / 2)) cy=$((y + h / 2))
    click $cx $cy
    key 12; key 12; sleep 2 # Q twice
    shot 3d-turned
    ax press "Turn north up"; sleep 2
    shot 3d-north
    ax press Light; sleep 2
    shot 3d-unlit
    ax press Light; click $cx $cy
    key 116; key 116; sleep 2 # Page Up twice
    shot 3d-tilted
    key 24; key 24; sleep 3 # + (the key of = and +) twice
    shot 3d-nearer
    key 126; key 126; sleep 3 # the arrow up twice
    shot 3d-ahead
    key 115; sleep 3 # Home
    shot 3d-home
    # Below the middle, on the hills: the values there, and a line measured over them, finished with Enter.
    click $cx $((cy + 120)); sleep 2
    shot 3d-values
    ax press "Measure on the map" >/dev/null && sleep 0.5 && ax press "Measure length"
    for by in -150 0 150; do click $((cx + by)) $((cy + 80 + ${by#-} / 3)); done
    key 36; sleep 2
    shot 3d-measured
    ax press "Measure on the map" >/dev/null && sleep 0.5 && ax press "Measure length"
    if [ -n "$lifted" ]; then
        ax press File; sleep 0.5; ax press Open; sleep 2
        # The system's dialog: Cmd+Shift+G takes a whole path, and Return opens it.
        osascript -e 'tell application "System Events" to keystroke "g" using {command down, shift down}'; sleep 1
        osascript -e "tell application \"System Events\" to keystroke \"$lifted\""; sleep 1
        key 36; sleep 1; key 36; sleep 5
        shot 3d-lifted
    fi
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
    failures=$((failures + 1))
fi
echo "log: $(wc -l <"$log" | tr -d ' ') lines"
echo "$failures failed"
[ "$failures" = 0 ]
