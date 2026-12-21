#!/bin/bash
# Turns the 3D view in WSL with real input (XTest), and captures it. Usage: view3d-wsl.sh <program> <file.tif> <out folder>
here=$(dirname "$(realpath "$0")")
out=$(realpath "$3")
folder=$(mktemp -d)
trap 'rm -r "${folder:?}"' EXIT
cp "$1" "$folder/geotiffy" && cp "$2" "$folder/sample.tif" && chmod +x "$folder/geotiffy" || exit 1
cd "$folder" || exit 1
export GEOTIFFY_SETTINGS="$folder/settings.ron" WAYLAND_DISPLAY=
press() { python3 -I "$here/press-x11.py" "$@" >/dev/null; }
shot() { python3 -I "$here/capture-x11.py" "$out/$1.png"; }
timeout 45 ./geotiffy view sample.tif &
sleep 6
# WSL chooses the size of a new window: at this one the button "3D" is at 926, 25.
press size 1200 800; sleep 2
shot wsl-2d
press click 926 25; sleep 5
shot wsl-3d
# A click on the map takes the keys back from the button, and tells the values there.
press click 900 500; sleep 2
shot wsl-3d-values
for key in q q Prior Prior; do press key $key; sleep 0.5; done; sleep 2
shot wsl-3d-turned
press drag 740 450 -250 0; sleep 2
shot wsl-3d-dragged
press wheel 740 450 5; sleep 2
shot wsl-3d-wheel
press click 926 25; sleep 2
shot wsl-3d-off
wait $!
code=$?
[ $code = 124 ] && echo "still open when its time was up: good" || echo "ended by itself, exit code $code"
