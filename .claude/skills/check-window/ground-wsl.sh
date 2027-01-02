#!/bin/bash
# The ground of the map in WSL: a project of a photo over its surface model (make_ground.py) opens, shows in 3D with the shape of the
# surface, and "Fill with water" from the photo finds the hollow in its middle. Presses are given as "x,y" in the order: the button "3D",
# a place over the hollow, the tab "Analyse" of the layer, the list "Tool:", its entry "Fill with water".
# Usage: ground-wsl.sh <program> <folder of make_ground.py> <out folder> [x,y ...]
here=$(dirname "$(realpath "$0")")
out=$(realpath "$3")
folder=$(mktemp -d)
trap 'rm -r "${folder:?}"' EXIT
cp "$1" "$folder/geotiffy" && cp -r "$2" "$folder/site" && chmod +x "$folder/geotiffy" || exit 1
cd "$folder" || exit 1
shift 3
export GEOTIFFY_SETTINGS="$folder/settings.ron" WAYLAND_DISPLAY=
press() { python3 -I "$here/press-x11.py" "$@" >/dev/null; }
shot() { python3 -I "$here/capture-x11.py" "$out/$1.png"; }
at() { press click ${1%,*} ${1#*,}; }
timeout 60 ./geotiffy site/site.geotiffy &
sleep 6
# WSL chooses the size of the window, 1700 x 1133 when this was written, whatever is asked.
press size 1200 800; sleep 3
shot wsl-ground-flat
if [ $# -ge 5 ]; then
  at "$1"; sleep 6; shot wsl-ground-3d
  at "$1"; sleep 2
  at "$3"; sleep 2; shot wsl-ground-analyse
  at "$4"; sleep 1; shot wsl-ground-tools
  at "$5"; sleep 1
  at "$2"; sleep 5; shot wsl-ground-water
fi
wait $!
code=$?
[ $code = 124 ] && echo "still open when its time was up: good" || echo "ended by itself, exit code $code"
