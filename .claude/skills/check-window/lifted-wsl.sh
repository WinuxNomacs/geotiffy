#!/bin/bash
# Opens the project that view3d.ps1 -Lifted saved, which opens in 3D with features above the ground, and captures it there and on the flat
# map. Usage: lifted-wsl.sh <program> <lifted.geotiffy> <out folder>
here=$(dirname "$(realpath "$0")")
out=$(realpath "$3")
project=$(realpath "$2")
folder=$(mktemp -d)
trap 'rm -r "${folder:?}"' EXIT
cp "$1" "$folder/geotiffy" && chmod +x "$folder/geotiffy" || exit 1
export GEOTIFFY_SETTINGS="$folder/settings.ron" WAYLAND_DISPLAY=
press() { python3 -I "$here/press-x11.py" "$@" >/dev/null; }
shot() { python3 -I "$here/capture-x11.py" "$out/$1.png"; }
timeout 30 "$folder/geotiffy" view "$project" &
sleep 6
# At this size the button "3D" is at 926, 25.
press size 1200 800; sleep 4
shot wsl-lifted
press click 926 25; sleep 3
shot wsl-lifted-flat
wait $!
code=$?
[ $code = 124 ] && echo "still open when its time was up: good" || echo "ended by itself, exit code $code"
