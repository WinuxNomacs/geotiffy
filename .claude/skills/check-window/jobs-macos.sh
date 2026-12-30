#!/bin/bash
# On macOS: the units and the light theme in "Settings", and two of a surveyor's jobs through the panel "Job", each saved by the system's dialog.
# Run from the repository root, with the built program and the files of make_jobs.py. Needs the permissions to record the screen and to control
# the computer (Accessibility) for the program that runs this. Keep other windows from coming to the front meanwhile.
# Usage: jobs-macos.sh <out folder> <folder of make_jobs.py> settings|page|stockpiles
set -u
out=$(cd "$1" && pwd)
files=$(cd "$2" && pwd)
job=$3
here=$(cd "$(dirname "$0")" && pwd)
export GEOTIFFY_SETTINGS="$out/$job-settings.ron"
rm -f "$GEOTIFFY_SETTINGS" "$out/$job-result."*
failures=0
ax() { osascript "$here/ax-macos.applescript" "$pid" "$@"; }
# Presses a widget by its name, and counts one that is not there.
press() {
    local said
    said=$(ax press "$1")
    case $said in pressed*) ;; *) echo "FAILED: $said"; failures=$((failures + 1)) ;; esac
    sleep "${2:-1}"
}
shot() { screencapture -x -o -l "$window" "$out/$job-$1.png" && echo "$job-$1.png"; }
# Keys for the program only: another program's question that came to the front (a firewall's, say) must not get them.
keys() {
    osascript -e "tell application \"System Events\"
        if unix id of (first process whose frontmost is true) is not $pid then error \"another program is in front\"
        $1
    end tell" || { echo "FAILED: keys not sent"; failures=$((failures + 1)); return 1; }
}
# Names the file in the system's dialog: Cmd+Shift+G takes the folder, then the name replaces the one offered.
save_as() {
    sleep 2
    keys 'keystroke "g" using {command down, shift down}' && sleep 1 &&
        keys "keystroke \"$out\"" && sleep 1 && keys 'key code 36' && sleep 1 &&
        keys 'keystroke "a" using command down' && keys "keystroke \"$1\"" && sleep 0.5 && keys 'key code 36'
    sleep 4
}
project=$job
[ "$job" = settings ] && project=page
target/release/geotiffy view "$files/$project.geotiffy" >"$out/$job.log" 2>&1 &
pid=$!
window=
for _ in $(seq 1 60); do
    window=$(swift "$here/window-macos.swift" "$pid" 2>/dev/null | awk '$NF == "Geotiffy" { print $1; exit }')
    [ -n "$window" ] && break
    kill -0 "$pid" 2>/dev/null || break
    sleep 0.25
done
if [ -z "$window" ]; then
    echo "FAILED: no window whose title ends in Geotiffy"
    failures=$((failures + 1))
else
    sleep 2
    case $job in
        settings)
            press File; press Settings; shot units
            press Theme:; press Light; shot light
            press Close; shot map ;;
        page)
            press Jobs; press "Make a page to print" 2; press "Go on" 2; shot page
            press "Save as PDF" 0; save_as page-result
            press "Step 3: The paper"; shot paper
            press "Go on"; press "Open in Layouts" 4; shot end ;;
        stockpiles)
            press Jobs; press "Measure stockpiles" 2; shot asked
            press Measure 3; shot measured
            press "Save the report" 0; save_as stockpiles-result; shot end ;;
        *) echo "FAILED: no job $job"; failures=$((failures + 1)) ;;
    esac
fi
if [ "$job" != settings ]; then
    ls "$out/$job-result."* 2>/dev/null || { echo "FAILED: no file was saved"; failures=$((failures + 1)); }
fi
if kill -0 "$pid" 2>/dev/null; then
    # Only the program started here, by its own number: `$!` of a plain command is the program itself.
    [ "$(ps -o comm= -p "$pid")" = "target/release/geotiffy" ] && kill "$pid"
    wait "$pid" 2>/dev/null
else
    wait "$pid"
    echo "FAILED: ended by itself, exit code $?"
    failures=$((failures + 1))
fi
echo "log: $(wc -l <"$out/$job.log" | tr -d ' ') lines"
echo "$failures failed"
[ "$failures" = 0 ]
