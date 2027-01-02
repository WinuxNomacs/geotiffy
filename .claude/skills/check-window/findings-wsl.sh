#!/bin/bash
# The panel "Findings" in WSL, on a pack that "Pack to share" made on Windows: the packed project opens with its findings, a finding is chosen by its
# mark on the map, its photo is shown large, and an arrow is drawn on it with real input (XTest). Usage: findings-wsl.sh <program> <pack folder> <out folder>
here=$(dirname "$(realpath "$0")")
out=$(realpath "$3")
folder=$(mktemp -d)
trap 'rm -r "${folder:?}"' EXIT
cp "$1" "$folder/geotiffy" && cp -r "$2" "$folder/pack" && chmod +x "$folder/geotiffy" || exit 1
cd "$folder" || exit 1
project=$(ls pack/*.geotiffy | head -1)
photo=pack/findings/findings-photos/gate.jpg
export GEOTIFFY_SETTINGS="$folder/settings.ron" WAYLAND_DISPLAY=
press() { python3 -I "$here/press-x11.py" "$@" >/dev/null; }
shot() { python3 -I "$here/capture-x11.py" "$out/$1.png"; }
./geotiffy findings pack/findings/*.gpkg | head -4
timeout "${4:-40}" ./geotiffy "$project" &
sleep 6
# WSL chooses the size of the window, 1700 x 1133 when this was written, whatever is asked: the places below are for that size.
press size 1200 800; sleep 2
shot wsl-findings
# The mark of the fourth finding on the map, "gate", which shows it below the list. Its photo is below the fold.
press click 1289 420; sleep 2
shot wsl-finding
press wheel 200 900 -12; sleep 2
shot wsl-photos
press click 90 830; sleep 3
shot wsl-large
# "Arrow", and a drag on the photo with a real pointer.
press click 68 82; sleep 1
press drag 150 620 300 -200; sleep 2
shot wsl-marked
wait $!
code=$?
[ $code = 124 ] && echo "still open when its time was up: good" || echo "ended by itself, exit code $code"
./geotiffy marks "$photo"
