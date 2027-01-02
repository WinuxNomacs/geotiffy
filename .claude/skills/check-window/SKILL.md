---
name: check-window
description: Open the real Geotiffy window on Windows, in WSL and on macOS, capture it and look at it. Use after any change to the app, its graphics or its dependencies, since the automated tests draw without a real window and miss driver crashes.
---

# Check the real window

The tests in `crates/geotiffy/src/app/` run the interface without a window. They passed while the program crashed
inside a graphics driver on start, so a change to the app is not done until the real window has been seen.

Put every output in a scratch folder (`$out` below), never in the repository. Run from the repository root.

## Settings

Every script sets `GEOTIFFY_SETTINGS` to a file in its scratch folder, so the program never reads or writes the user's own settings
(`%APPDATA%\geotiffy\data\app.ron` on Windows, `~/.local/share/geotiffy/app.ron` on Linux), and each check starts as a new user
would. The runs of `check-windows.ps1` share `settings.ron` beside the picture, so the second lists under "Opened last:" the file the
first opened. `press-buttons.ps1`, `edit.ps1` and `basemap.ps1` start from no settings, since their steps expect the panels where they first are. A
program started by hand writes the user's settings: set `GEOTIFFY_SETTINGS` first.

## Windows

```powershell
cargo build --release
uv run --no-project --with rasterio==1.5.2 python -I .claude/skills/check-window/make_sample.py "$out\hills.tif"
powershell -NoProfile -ExecutionPolicy Bypass -File .claude/skills/check-window/check-windows.ps1 -Out "$out\view.png" -File "$out\hills.tif"
powershell -NoProfile -ExecutionPolicy Bypass -File .claude/skills/check-window/check-windows.ps1 -Out "$out\empty.png"
powershell -NoProfile -ExecutionPolicy Bypass -File .claude/skills/check-window/press-buttons.ps1 -Out $out -File "$out\hills.tif"
powershell -NoProfile -ExecutionPolicy Bypass -File .claude/skills/check-window/edit.ps1 -Out $out -File "$out\hills.tif"
powershell -NoProfile -ExecutionPolicy Bypass -File .claude/skills/check-window/basemap.ps1 -Out $out -File "$out\hills.tif"
```

Expect `console windows: none` and `exit code 0x0`. `0xC0000005` is a crash: the Application event log names the module.
Then read the pictures: two bright hills, the grid around them and through a round hole at the top right, the panels
"Layers" and "Results" on the left. `press-buttons.ps1` clicks on the map (`values.png`), keeps the hills to the scales up to the one the map is at, with "Closest: 1:" and "Farthest: 1:" in their row, each a whole number (`scales.png`), then from 1:1000000, where the hills are not drawn and their row says "Not drawn at this scale" (`scales-out.png`),
adds a group named "Group" (`groups.png`, a row above the hills that says it has no layers yet) and a map theme "Theme 1" (`themes.png`,
the section "Map themes" at the top of "Layers"), gives the hills the ramp
batlow in the panel "Style" (`style.png`, and the lists it opens in `list-*.png`), shades them (`shaded.png`), shows
them as classes, unique values (grey, since nearly every pixel has its own) and relief (`as-*.png`), opens "Finishing" (`finishing.png`), saves
the style beside the file (`kept.png`) and elsewhere, loads it again (`loaded.png`, the relief), exports a drawn rectangle
(`export.png`, `export-rectangle.png`) that becomes a layer in grey on top (`exported.png`), shows a histogram and a profile
below the map, each with the values under the pointer (`histogram.png`, `profile.png`), the profile with its line of sight, dashed, solid where the hills hide it (`sight.png`), tries to count the values, which are too
many (`counted.png`), measures the volume inside a drawn outline (`volume.png`) and sums up the values in it (`zones.png`), fills a hollow of the hills with water, blue over the map, with its numbers in "Results" and the area and volume for each height below the map (`water.png`), what an eye sees from the same place, light where it is seen and dark where not, with the eye marked and its numbers in "Analyse" (`viewshed.png`), and how high a thing must be to be seen, darker the higher (`viewshed-heights.png`), calculates the square root of the hills (`functions.png`, `calculate.png`) into a file that becomes a layer in
grey on top (`calculated.png`), shows the tool "What is not ground", which finds nothing on the smooth hills and says so in a message (`not-ground.png`, `mask.png`,
"mask.tif exists: False"), shows the tools for a table of new values (`reclassify.png`) and for small patches (`patches.png`, which
says that only whole numbers form them), shows the tool for colours (`colours.png`), draws contours into a DXF file and says how
many (`contours.png`, `drawn.png`), shows the tool "Polygons" (`polygons.png`), the tool "Line up" with what it finds against another layer of the hills (`lineup.png`), the tool "Cut and fill" since another layer, with its numbers in "Results" (`cut-and-fill.png`), the change on the map in red and blue (`change.png`) and its areas written to a file that becomes a layer with their numbers (`numbered.png`), makes a hillshade (`terrain.png`) that becomes a layer on top (`shade.png`), the median within 30 m in "Around each pixel" (`around.png`), a smooth
layer in grey on top (`median.png`), shows the way of water from a place on the hills, dashed through the hollows on the way (`downhill.png`), which becomes a layer of a blue line on top (`way.png`), and what drains to that place, outlined in orange (`watershed.png`), shows the tool "Water flow" making files (`flow.png`) and writes the drained area of the hills, which becomes a layer on top, light on the slopes and dark blue along the valleys (`drained.png`), and the streams of the hills as lines on top, darker as their order rises (`streams-tool.png`, `streams.png`), measures an area (`area.png`) and a line that turns down, with the bearing of its last part (about 180°) under its length (`length.png`), shows each background behind the hills (`background-*.png`: a sky, stars with a faint band, plain, a colour, and the grid again),
saves a picture from the menu "File" (`file-menu.png`, `saved.png`, see-through around the hills), saves the map as a project,
empties the map (`new.png`), opens the project again (`project.png`, the hills as they were), shows "About Geotiffy" with the icon (`about.png`, `licences.png`) and opens the file dialog. Expect "style file exists: True", "roots.tif exists: True",
"lines.dxf exists: True", "areas.gpkg exists: False" (the heights are fractions, which "Polygons" refuses: `refused.png` says so), "changes.gpkg exists: True", "shade.tif exists: True", "median.tif exists: True", "drained.tif exists: True", "streams.gpkg exists: True",
"style saved elsewhere: True", "exported.tif exists: True", "way.gpkg exists: True", "saved.png exists: True", "hills.geotiffy exists: True", "about closed: True" and
"dialog: Open files", and "Results" floating at the end (`after.png`).

`edit.ps1` edits a copy of the hills, `edited.tif`, in the panel "Edit" (`edit.png`): it gives one pixel the value 400 (`edit-pixel.png`), takes
the data out of a drawn triangle, through which the grid shows (`edit-outline.png`), undoes that (`edit-undone.png`) and does it again, paints a
light line across the hills with the brush while the map stays where it is (`edit-brush.png`), fills a drawn square from around it (`edit-filled.png`,
whose fill shows a cross of seams, as GDAL's does without smoothing), fills it once more with "Smooth what is filled" (`edit-filled-smooth.png`, the
seams are soft), sets one pixel to 900 and finds it as a spike (`edit-spikes-found.png`: "1 pixel stands out", marked on the map), fills it
from around (`edit-spikes-filled.png`: "1 spike filled", the mark gone), smooths everything keeping edges (`edit-kept-edges.png`:
"... pixels smoothed", the hills as before), saves it with the old file
kept (`edit-saved.png`), undoes it once more and closes the window, which then asks (`edit-question.png`). Expect "True" in all of its lines.

`basemap.ps1` uses the network: it downloads some dozens of real tiles, as the user allowed for this, and keeps them in `$out\cache`, so keep
`$out` between runs. It puts OpenStreetMap under the hills (`basemap-menu.png`, `basemap.png`: the map around them and in the round hole, with
writing that can be read and the credit at the bottom right), saves that as a picture (`basemap-saved.png`, `basemap-message.png`) and a project,
shows the window for another service (`basemap-form.png`, and `basemap-form-empty.png` with what is wrong) and the world on satellite pictures
(`basemap-world.png`). Then it opens the project with new settings, which asks (`basemap-question.png`). Expect the
hills alone after "Leave it out" (`basemap-left-out.png`) and the map under them after "Show it" (`basemap-shown.png`).
After a change to the panel "Style", `style-handles.ps1` (same arguments) lights the hills from several sides (`several-sides.png`: no
"Light from:", and the legend says so) and moves the lower end of the range on its histogram with the arrow keys (`handles-before.png`,
`handles-moved.png`: "Typed in", a lower end near 19, the handle blue and the hills still in place). Then it ticks "Show only values
between two limits" (`only.png`: the hilltops and the low ground see-through, orange handles with their grips at the top, the histogram darker
outside them, and the area and the two volumes below) and lowers the lower limit (`only-moved.png`: more ground, a larger area). Expect
"direction hidden: True", "moved", "area shown: True" and "limit moved".
It clicks the handle rather than dragging it: a posted drag of a small handle is lost, since Windows says between the posted moves that the
mouse has left the window while the real pointer is elsewhere.
After a change to live layers, `live.ps1` (same arguments, on a copy of the file) adds the slope of the hills as a live layer (`live-slope.png`:
the slope in grey over the hills, "Worked out from live" under it), raises a drawn outline of the hills to 5000 in the panel "Edit" (`live-edited.png`:
the slope black inside it, where the ground is level now), takes that back (`live-undone.png`: the slope as before) and opens "Make a file" for it (`live-make.png`: the
panel "Export" for "Slope of live"). Expect "True" in all of its lines.
After a change to indices, `indices.ps1` (same arguments, with the file that `make_spectral.py` writes) picks NDVI in "Calculate"
(`index-ndvi.png`: near infrared and red found by the names of bands 4 and 3, and the formula), adds it as a live layer (`index-live.png`:
"NDVI" from sand to dark green, the pond pale at -0.333, the field dark), and picks EVI (`index-evi.png`: a warning that band 4 holds whole
numbers) with the factor 0.0001 (`index-factor.png`: the warning gone, the factor in the formula). Expect "live layer: True".
After a change to shading, `shading.ps1` (with the project that `make_shaded.py` writes, run with the Python of `crates/python/.venv`)
shades the photo with the heights below it in "Style" (`shade-plain.png`: fields in three flat colours; `shade-on.png`: the same fields
with hills and ripples lit from the top left, shadows on their far sides, and "Strength:" at 60%), lights them from several sides
(`shade-several.png`: ridges lit whichever way they run), and removes the heights (`shade-removed.png`: the flat fields again, and the
message), then closes without saving the changed project. Expect "strength shown: True", "unshaded: True" and "exit code 0x0".
After a change to contour lines, `contours.ps1` (with the hills of `make_sample.py`) ticks "Contour lines" in "Style" (`contours-on.png`:
brown lines every 10 over the grey hills at 1:95000, the heavier ones every 50 with their heights, which no line crosses), ticks
"Lines alone" (`contours-alone.png`: the same lines and heights over the grid, the hills gone), and goes three steps closer
(`contours-closer.png`: about 1:12000, lines every 2 with heights every 10, no seam where tiles meet). Expect "every shown: True" and
"exit code 0x0".
After a change to water, `water.ps1` (same arguments, best on a large file, with `-X` and `-Y` inside a dark hollow) fills a hollow (`water.png`: a line around the
water, or a ring where it is too small to see), zooms to it (`water-near.png`), shows it in 3D (`water-3d.png`), and asks where water flows: `flow-ring.png` has the
ring with how far it has come, unless the file is so small that it was done by then, and `flow.png` the way.
After a change to the panel "Findings", `findings.ps1` with the same site (`-File` the site of `make_ponds.py`): it opens the panel (`findings-empty.png`), keeps the
findings in `findings.gpkg`, adds two with clicks on the map, says that the second is a "Safety hazard" with a measurement beyond its limit (`findings-two.png`: two
numbered marks, the second red with a ring, and its fields below the list), chooses the first by its mark (`findings-first.png`), and takes a pond as the third
(`findings-pond.png`: "Standing water" in the list, and its mark at the pond). Expect "findings.gpkg exists: True", "fails: True", "first chosen by its mark: True",
the three findings listed by the command at the end, and "exit code 0x0". With `-Photos` and the folder that `make_photos.py` wrote (run as `make_sample.py` is,
with the folder as its argument), it then takes two photos of a visit by their places: `findings-offer.png` has both, "crack.jpg" offered to finding 3, the pond in the middle, at 3 m and
"gate.jpg" as a new finding, with a mark and a wedge on the map for each; `findings-photos.png` has "Added 2 photos, 1 of them as new findings." and finding 4, "gate",
with its small picture; `findings-large.png` shows that photo large, with the tools "Arrow", "Circle", "Text" and "Blur" above it. It then draws an arrow and a blur
on it (`findings-marked.png`: a red arrow, large squares at the top right, and "Marks:" with both in the list). Expect "copies: crack.jpg, gate.jpg" and "marks beside
the photo: True"; at the end the command lists the two marks, and "the photo in the pack is another file than the copy here: True", since the blur is in its pixels there
(the panel "Pack to share" says so in orange).
With or without photos it ends with the section "Report" (`findings-report.png`: "Title:", "On each page:" with "Two findings", and the two buttons), and saves
`site-report.html` and `site-list.csv` through the dialogs (`findings-saved.png` says "Saved" for both). Expect "pages that begin anew in the report: 2" (for three findings, and for the
four with the photos), and a row of the table for each finding and one of titles. Open the report in a browser and look at it.
Last it packs the map: "Pack to share" in the menu "File" (`pack.png`: how many files and how large, the folding list "Files", what the photos say of themselves in
orange, the ticks "As one zip file" and "With the report", which is ticked), then the button and the dialog for the new folder `To share` (`packed.png` says "Packed").
Expect "in the pack:" with `To share.geotiffy`, the report and the table, `files\` with the files of the layers, and `findings\findings.gpkg` with the photos in
`findings\findings-photos\`; and the list of `geotiffy pack --list` at the end, whose files all lie in the folder `To share`.

After a change to the job "Find standing water", `ponds.ps1` with the site of `make_ponds.py` (run as `make_sample.py` is, `-File` the site): it finds the ponds
(`ponds-full.png`: a hollow in the middle, a small one to the south-west, and the roof of the building in blue, with a list that fits the panel), lets
less rain fall (`ponds-rain.png`: the roof's water only along its west side, and "Fell", "Stands here" and "Ran off"), shows a pond (`ponds-one.png`), sets a drain
in the middle hollow, whose water goes (`ponds-drain.png`), shows the building in orange (`ponds-kinds.png`), the water in 3D (`ponds-3d.png`), says what was
seen on site (`ponds-seen.png`: the hollow in the middle with a white outline and a yellow triangle, the small one faded, "On site" below the list), shows the saved
outlines (`ponds-saved.png`) and the step "The report" (`ponds-report.png`), and saves the report: open `ponds-report.html` in a browser, or read its map.
Expect "groups: ground True, roof True", "drain taken away: True", "seen: confirmed True", "ponds.gpkg exists: True", "report exists: True" and "exit code 0x0".
After a change to the ground of the map, `ground.ps1` takes a project of a photo over its surface model, made with the Python of `crates/python/.venv`:
`geotiffy.Project([geotiffy.Layer(photo, name="photo"), geotiffy.Layer(surface, name="surface")]).save(f"{out}/site.geotiffy")`, run with `-File`, `-Photo photo
-Surface surface`, and `-X` and `-Y` in the middle of it. Expect the photo with the shape of the ground (`ground-3d.png`: "Heights from:" shows "surface"), the same with the
surface hidden and its height under "Results" (`ground-hidden.png`), and the water of "Fill with water", whose "Heights:" shows "surface" (`ground-water.png`).
Expect "hidden ground told: True", "water found: True" and "exit code 0x0".
`make_ground.py <folder>` writes such a project of made-up files (`site.geotiffy`). In WSL, `ground-wsl.sh <program> <that folder> <out folder> 490,18 850,490 122,127 1558,93 1507,692`
does the same by places in a window of 1700 x 1133 (the button "3D", the hollow, "Analyse", the list "Tool:", "Fill with water"; without them it only captures the window, to read
new places from): expect the photo with a building and hollows in 3D (`wsl-ground-3d.png`) and the water with "Heights: surface" (`wsl-ground-water.png`).

Before a release, `upgrade.ps1 -Out $out -File <two.geotiffy> -Old <geotiffy.exe of the last release>` rehearses the upgrade: the earlier release sets the light theme and 125 %
and closes, and the program built here starts with its settings (`upgrade-settings.png`: "Light" and "125 %") on a project that the earlier release wrote, and saves it. Make
that project with `make_two.py`, run by a scratch Python environment that holds the earlier release's package and rasterio. Expect two times "exit code 0x0".

After a failure, `failed.png` shows the window as it was. The scripts share `drive-window.ps1`, which starts the program and presses its buttons.

After a change to how the window closes, or to the version of eframe or winit, also ask it to close as an installer does. Expect
"answer to the installer: 351" (it stays open), "window stays open: True" and "closes when told so: True":

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .claude/skills/check-window/asked-by-installer.ps1 -Out $out -File "$out\hills.tif"
```

After a change to comparing two layers:

```powershell
crates\python\.venv\Scripts\python -I .claude/skills/check-window/make_two.py $out
powershell -NoProfile -ExecutionPolicy Bypass -File .claude/skills/check-window/compare.ps1 -Out $out -File "$out\two.geotiffy"
```

Expect the line right of the middle in `compare-dragged.png`, one range for both layers in `compare-same.png`, "new minus old" under "Results" in
`compare-values.png`, "compare-saved.png exists: True", "They differ." with numbers in `compare-panel.png`, and a whole layer in each of `compare-space-1.png` (old) and `-2.png` (new). When the line has
not moved, run it again with the real mouse outside the window: Windows then sometimes says that the mouse has left.

After a change to the sections across a line, with the same project:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .claude/skills/check-window/sections.ps1 -Out $out -File "$out\two.geotiffy"
```

Expect the sections drawn across the heap in white, the first in the colour of what is chosen, with the counts, the cut and fill "From the
sections" beside "From every pixel" in the panel and the first section in the chart (`sections.png`), the fifth (`sections-chart.png`; the values under the
pointer do not show in this capture, and the window test checks them), the fill as cut when "new" is the earlier (`sections-swapped.png`), the sections over the ground in 3D, up and down with it
(`sections-3d.png`), and "compared said: True" and
"sections.dxf exists: True".

After a change to "Map tiles" (delete `$out\pieces` first, since a folder is never replaced):

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .claude/skills/check-window/tiles.ps1 -Out $out -File "$out\hills.tif"
powershell -NoProfile -ExecutionPolicy Bypass -File .claude/skills/check-window/check-windows.ps1 -Out "$out\opened.png" -File "$out\hills.mbtiles"
```

Expect "hills.mbtiles exists: True" and "tiles.json exists: True", the levels, the count and the size above the button (`tiles.png`,
`tiles-folder.png`), and in `opened.png` the hills in their place, turned by a hair, with the grid through the round hole.

After a change to "Volume" or to the report of the piles, with three piles on a slope:

```powershell
crates\python\.venv\Scripts\python -I .claude/skills/check-window/make_piles.py $out
powershell -NoProfile -ExecutionPolicy Bypass -File .claude/skills/check-window/report.ps1 -Out $out -File "$out\piles.geotiffy"
```

Expect "tonnes said: True", the three piles by name under "Results" with "Save report" beside "Save the volume as CSV" (`volume-tonnes.png`; the
table scrolls sideways to "Above, t" and "Area"), "piles.html exists: True" and "Saved ..." over the map (`report-saved.png`). Then look at
`piles.html` in a browser (headless Edge with `--screenshot` and a fresh `--user-data-dir` in `$out`): the tables, "Gravel <fine>" written as
text, and for each pile a picture with its outline and a section.

After a change to the record of how a file was made, the page "Settings" or "About this file", with the hills of `make_sample.py`:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .claude/skills/check-window/made-by.ps1 -Out $out -File "$out\hills.tif"
```

It makes `made.tif` with `convert --record` first. Expect the page "Settings" with "Files" and the switch off (`settings.png`), then on
(`settings-on.png`), "About made" with the file's size, compression, coordinate system and band, and under "How it was made" the line of
`convert`, its settings and "Read hills.tif" (`about-file.png`), and "record shown: True".

After a change to the views of the map ("Split", the bar of each view, following), with the hills of `make_sample.py`:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .claude/skills/check-window/views.ps1 -Out $out -File "$out\hills.tif"
```

Expect "maps: 2, bars: 2" and two views of the hills side by side, a line between them, each with "Follow the other view" and "Close this
view" in its top right corner, and the left one framed as the one in use (`views-beside.png`); the left one in 3D over the hills, the right
one flat (`views-3d.png`); with following on, a dot and a line on the flat map where the camera is and what it looks at (`views-following.png`);
the frame on the right view after a click there (`views-in-use.png`); the views one above the other, the upper one still in 3D
(`views-below.png`); "theme lists: 2", the lower view with "Theme:" in its bar showing "Theme 1" and without the hills, the upper one as before
(`views-theme.png`); and after the upper view closes, one flat view of the whole window with the hills again and "maps after closing: 1"
(`views-closed.png`). Run it again with `-Warp` into another `-Out` folder.

After a change to the panels "Bookmarks" or "Whole map", with the same hills:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .claude/skills/check-window/bookmarks.ps1 -Out $out -File "$out\hills.tif"
```

Expect the panel "Bookmarks" on the right with the row "Bookmark 1" (`bookmarks-added.png`); the hills larger after "Actual size"
(`bookmarks-actual.png`); the whole hills again after a click on the bookmark (`bookmarks-back.png`); the panel "Whole map" below it with the
hills small and a framed rectangle where the view is (`whole-map.png`), its size as "whole map: W x H"; the view moved towards the top left
of the hills after a click there, and the rectangle with it (`whole-map-clicked.png`); and in 3D, a dot with a line to where the camera looks
in place of the rectangle (`whole-map-3d.png`). Run it again with `-Warp` into another `-Out` folder.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .claude/skills/check-window/decorations.ps1 -Out $out -File "$out\hills.tif"
```

Expect the panel "Decorations" on the right with five check boxes, all off, and a line under the title of the panel saying where they
are drawn (`decorations-panel.png`). Then (`decorations.png`) the title "Hills" on a white box at the top middle of the map, a north
arrow at the top right with an upright "N", a scale bar at the bottom left in black and white parts with "0" and a length in ft or mi,
the note "Made with Geotiffy" above it, and grey lines of the grid with their degrees in minutes (such as `3°01'E` and `45°N`) on white
boxes along the bottom and left edges, none of the texts leaving its box; the panel lists each one's settings under it. With "Crosses
only", small crosses in place of the lines (`decorations-crosses.png`). "decorated.png exists: True", and that picture shows the same
over the hills. In 3D (`decorations-3d.png`), the map has none of them and the panel says "The 3D view shows none of them." Run it
again with `-Warp` into another `-Out` folder.

After a change to how the window keeps layouts, make a project of the hills with a layout, with the Python of `crates/python/.venv`, then
open it, save it from the menu "File" and print it:

```powershell
& crates\python\.venv\Scripts\python.exe -I .claude/skills/check-window/make_layout.py $out
powershell -NoProfile -ExecutionPolicy Bypass -File .claude/skills/check-window/layouts.ps1 -Out $out -File "$out\site.geotiffy"
```

Expect the window titled "site - Geotiffy" with the hills (`layouts-opened.png`), "saved again: True", "layouts kept: True" and "print
exit code: 0". `layouts-page.png` is an A5 page: the hills in a frame, below it the legend "hills" with its ramp from -4.9 to 647.1, a
scale bar to 5 km, a north arrow, and "site, " with the date of today at the bottom.

After a change to the page "Layouts", drive it on the hills:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .claude/skills/check-window/designer.ps1 -Out $out -File "$out\hills.tif"
```

Expect "page.pdf exists: True" and `exit code 0x0`. `designer-map.png` shows the page "Layouts" with the lists on the left, an A4 page
across with the hills in "Map 1" and the settings of the page on the right; `designer-undone.png` has the items "Text: Text", "Legend of
Map 1" and "Map 1", the legend (hills, -4.9 to 647.1) drawn on the page, and the text chosen with its handles at 62.9 mm from the left
(five steps right, one undone). `page.pdf` is the page as printed, with the legend and "Text".
`designer-back.png` is the map again, saying where the page was saved. The script adds items by clicks: the page follows a drag only
where the pointer hovers, and the driver's posted movements leave the real mouse elsewhere, so drags are left to the window tests.

After a change to atlases on that page, drive one on a file of `make_fields.py`:

```powershell
uv run --no-project python -I .claude/skills/check-window/make_fields.py "$out\fields.geojson"
powershell -NoProfile -ExecutionPolicy Bypass -File .claude/skills/check-window/atlas.ps1 -Out $out -File "$out\fields.geojson"
```

Expect "files: field 3.pdf, path 1.pdf, well 4.pdf, wood 2.pdf, wood 5.pdf" and `exit code 0x0`. `atlas-on.png` has "Page 1 of 5"
above the page, and "Atlas" in the settings: "fields", "In the order of: trees", "Highest first" on a line of its own, "5 pages." and
the hint that no map follows, all within the column. `atlas-next.png` is page 2: the field of 10 trees in the middle, the others faded;
`atlas-text.png` adds "Textwood" at the bottom and the buttons `{page}`, `{pages}`, `{feature.kind}` and `{feature.trees}`;
`atlas-export.png` is the dialog with "Pages of the atlas:", "Each in a file of its own" chosen and "Page 2 only".

## macOS

Visual Studio Code, or the terminal that runs the checks, needs the permission to record the screen (System Settings > Privacy & Security >
Screen & System Audio Recording): without it a window has no title, and `screencapture` cannot take it. Pressing keys and clicking also needs
Accessibility there; `osascript` says "not allowed to send keystrokes" without it. Swift comes with Xcode's command line tools.

```bash
cargo build --release
uv run --no-project --with rasterio==1.5.2 python -I .claude/skills/check-window/make_sample.py "$out/hills.tif"
bash .claude/skills/check-window/check-macos.sh "$out/view.png" "$out/hills.tif"
bash .claude/skills/check-window/check-macos.sh "$out/empty.png"
```

`vectors.ps1` styles a vector layer, after `python -I .claude/skills/check-window/make_fields.py "$out\fields.geojson"` and with that file as
`-File`: it colours three fields, a path and a well by the column "trees" as a ramp (`vector-ramp.png`) and as five classes
(`vector-classes.png`, with the legend under the layer), then by "kind" with a colour for each value and the well as a diamond
(`vector-values.png`), labels them by "kind" (`vector-labels.png`: "wood", "field", "wood" inside the fields, "well" to the right of the
well when the map shows it, "path" turned along one side of the path, each in black with a white edge, and sharp), saves the style beside the file (`vector-kept.png`) and clicks on the right field, which is outlined in white with
its columns under "Results" (`vector-clicked.png`). Expect "style file exists: True". `check-windows.ps1` with the same file then shows it
in the saved colours, with its labels.

`features-table.ps1` takes the same file (delete its style first, or the fields keep the colours of `vectors.ps1`): it opens the panel
"Table" below the map (`table.png`: five rows, kind and trees), sorts by "trees" (`table-sorted.png`, a triangle after the title and the
summary below), selects the second row (`table-row.png`: that row highlighted and its feature drawn around in yellow), picks in a
rectangle on the map (`table-rectangle.png`), selects `kind = 'wood'` (`table-expression.png`: the two woods), shows only those
(`table-only.png`) and saves them through the dialog (`table-saved.png`, a new layer "woods" on top). Expect "woods.gpkg exists: True".

`features-editing.ps1` takes a new file of `make_fields.py`, which it changes: "Edit" in the menu of the layer (`edit-start.png`: the row
"Editing:" in the panel "Table"), adds the column "note" (`edit-added.png`), calculates "half" as `trees / 2` (`edit-calculated.png`: 5,
10, 20, 0 and 15; "Edited, and not saved yet." under the layer), takes it back and makes it again (`edit-undone.png`, `edit-redone.png`),
double-clicks the kind of the first row (`edit-cell.png`: a field over "wood"), types "meadow" (`edit-typed.png`) and saves
(`edit-saved.png`: "Saved ...", "Save" greyed, "Done" enabled, no mark under the layer). Expect "saved half: True" and "saved
meadow: True". A double-click is posted as one burst (`[Shot]::DoubleClick`): between two posted clicks Windows says that the pointer left.

After a change to the shape tools, `shape-tools.ps1` takes a file of `make_fields.py` too: "Analyse" in the menu of the layer opens "Shape
tools" in the panel "Analyse" (`shapes-panel.png`), a buffer of 100 m (`shapes-buffer.png`) is saved through the dialog and becomes the layer
"around" (`shapes-around.png`: rounded polygons around the fields, the path and the well, and "Made 5 features from 5"), hulls of the same
"kind" (`shapes-hull.png`, `shapes-hulls.png`: 3 polygons, the two woods in one, and "1 gave no shape", the lone well), and "Check shapes"
says "No problems found." (`shapes-checked.png`). "Clip" takes "With: around", the lowest layer other than the fields (`shapes-clip.png`),
and its result becomes the layer "clipped" (`shapes-clipped.png`: "Made 5 features from 5"). "Join by location" shows its tests, "Matches:"
and "Leave out those without a match" (`shapes-join.png`), and in the panel "Table", the row "Those that intersect around" selects all 5
features (`shapes-located.png`: "5 selected"). Expect "around.gpkg exists: True", "hulls.gpkg exists: True" and "clipped.gpkg exists: True".

After a change to the shape tools that take a raster, `rasters-into-features.ps1` takes a project of the hills and the fields, made with the
Python of `crates/python/.venv`: `geotiffy.Project([geotiffy.Layer(hills), geotiffy.Layer(fields)]).save(f"{out}/site.geotiffy")`. "Statistics
in polygons" shows a box for each statistic, the last two greyed for the fractions of the hills, and "Columns start with:" showing "hills"
(`raster-statistics.png`); making a file is refused, since the fields hold a line (`raster-refused.png`: "feature 3 is a line"). "Heights
from a raster" along the edges (`raster-heights.png`) becomes the layer "draped" (`raster-draped.png`: "Made 5 features from 5"), and
"Values at points" shows "From the nearest pixel" and "Column:" (`raster-values.png`). Closing asks about the project, which has a new layer,
and the script answers "Close without saving". Expect "summed.gpkg exists: False", "draped.gpkg exists: True" and `exit code 0x0`.

`polygon-layers.ps1` uses those fields as the polygons of a layer. The program opens one file from the command line, so make a project of
the fields over the hills with the Python of `crates/python/.venv`:
`geotiffy.Project([geotiffy.Layer(fields), geotiffy.Layer(hills)]).save(f"{out}/two.geotiffy")`, and give it as `-File`. It chooses "The
polygons of a layer" in "Zones" (`zones-layer.png`, then summed by "kind": `zones-summed.png`, with "wood", "field", "wood" under
"Results"), in "Volume" (`volume-layer.png`), in "Export" (`export-layer.png`: about 111 x 112 pixels) and in "Edit" (`edit-layer.png`).
Expect "left out said: True": 2 features without polygons. The fields lie under the panel "Layers", at the west edge of the hills.

`tables.ps1` opens tables of points over the hills, after `python -I .claude/skills/check-window/make_points.py $out` and with
`-Tables $out`: through "Open" and the system's dialog it opens `points.txt`, which has no header and its northing before its easting, and
the dialog "Points from a table" finds the two columns by where the points fall (`table-found.png`; expect "found on the map: True").
"Add as a layer" puts 85 points on the hills (`table-layer.png`). Then `survey.csv`, with semicolons, decimal commas and a header
(`table-named.png`: x, y and z, and 40 of its 41 rows are points), read with commas, which leaves nothing to choose and "Add as a layer"
greyed (`table-commas.png`), with semicolons again and no height (`table-flat.png`), and left with "Cancel" (`table-left.png`, the map as before).

After a change to the tool "Check against points", `survey.ps1` opens a survey of the hills, after
`python -I .claude/skills/check-window/make_survey.py $out` and with `-Tables $out`: through "Open" it adds `survey.csv` as a layer of 60
points, and the tool in "Analyse" checks the hills against it (`survey.png`: the numbers, "Largest -4 at S7", and pale points on the hills
but for S7 in blue and S13 in dark red; expect "largest said: True"). A click on S13 in the table goes there, ringed (`survey-point.png`),
and in 3D the points lie on the ground (`survey-3d.png`).

`geopackage.ps1` opens a GeoPackage with two rasters and a layer of points, after
`uv run --no-project --with rasterio==1.5.2 python -I .claude/skills/check-window/make_geopackage.py "$out\site.gpkg"` and with that file as
`-File`: the dialog "Layers of a GeoPackage" lists "wells" (points, 3 features), "ground" (raster, 1 band) and "shade" (raster, 4 bands), all
ticked (`gpkg-dialog.png`; expect "dialog: True"). "Add 3 layers" puts them on the map with the points on top (`gpkg-layers.png`); without
"shade" the two hills show in grey with three red points on them (`gpkg-ground.png`), and the panel "Edit" says that a raster of a
GeoPackage is only read (`gpkg-edit.png`).

`markup.ps1` opens a KML or a GPX file, after `python -I .claude/skills/check-window/make_markup.py $out`: with `-File "$out\site.kml" -Kind KML
-Count 2`, the dialog "Layers of a KML file" lists "Fields" (polygons, 1 feature) and "Survey - Wells" (points, 7 features) (`KML-dialog.png`;
expect "dialog: True"), and "Add 2 layers" shows an ellipse as its style in the file says, half-covering green with a wide yellow
outline, filled everywhere inside, also in its middle, with a row of points across it, and "As the file says" under "Fields"
(`KML-layers.png`, and `KML-later.png` 8 seconds on). With `-File "$out\walk.gpx" -Kind GPX -Count 3`, the dialog lists "waypoints",
"tracks" and "track_points", and the map shows the whole track with its points. With `-File "$out\site.kmz" -Kind KMZ -Count 3`, the dialog
lists "Photo" too (raster, 64 x 32 pixels, 3 bands, WGS 84), and the map shows a picture in bands of colour under the ellipse,
turned 20 degrees against the clock (its top edge rises to the right), with a white corner at its top left.

The file may also be a vector file (GeoJSON, Shapefile, DXF) or a project: after a change to vector layers, capture a GeoJSON alone (its
shapes in one colour, its line under "Layers") and a project of a raster with a vector layer above it (the shapes on the raster, in the
raster's coordinate system). The Python package writes such a project: `geotiffy.Project([geotiffy.Layer(shapes), geotiffy.Layer(raster)]).save(...)`.

Expect "captured 2400 1664" on a Retina screen (twice the points), "still open: good" and an empty log, then the same pictures as on Windows,
with sharp text. `window-macos.swift <pid>` lists the windows of a process for `screencapture -l`. The script ends the program with a signal,
so it saves no settings, and the second picture lists nothing under "Opened last:". `$!` of a plain command started in the background is the
program itself; the shell line that `ps` may show for an instant becomes the program.

After a change to closing, quitting, the menu bar or what asks before work is lost, also check the keys of the menu bar. macOS sends quitting
to the program and not to its window:

```bash
bash .claude/skills/check-window/keys-macos.sh "$out" "$out/hills.tif"
```

Expect twelve lines "ok:" and "0 failed". It edits a copy of the file through Accessibility, then quits with Cmd+Q and with the event that
logging out sends and closes with Cmd+W, each with an edit and without, and tries Cmd+M and Ctrl+Cmd+F. Accessibility's `AXFullScreen` can read
false in full screen: the script looks for the windows of the menu bar's height that full screen adds instead. `ax-macos.applescript <pid> press|has|set|frame <name>` drives a widget by the name egui gives
it (AccessKit). It works only on the frontmost window: keep other windows from coming to the front meanwhile. Accessibility's own click
does not reach the map, so `click-macos.swift` clicks as a mouse does. The "..." of a layer has no name of its own either: take the frame of a
widget with a name (`frame File`), work out from a first picture where the "..." lies from there, in points (a picture has twice as many pixels
on a Retina screen), click it with `click-macos.swift <pid> <x> <y>`, then `press Style` for an entry of the menu that opened.

The scripts press no key and click nowhere unless the program is in front there: a question of another program, such as a firewall's, must
not be answered by them. Little Snitch asks when the program first uses the network (a background map, a height model), and holds the connection
until the user answers, so that the program says "the service took too long to answer". Leave the question to the user, never run what
uses the network beside a script that clicks, and move the window away from a question that waits: `WINDOW_AT="600 60"` for `view3d-macos.sh`.

The settings and two of the jobs, with the files of `make_jobs.py` (below), one at a time:

```bash
bash .claude/skills/check-window/jobs-macos.sh "$out" "$jobs" settings
bash .claude/skills/check-window/jobs-macos.sh "$out" "$jobs" page
bash .claude/skills/check-window/jobs-macos.sh "$out" "$jobs" stockpiles
```

Expect "0 failed" each time: "Units:" as the region of the Mac says (`settings-units.png`), the light theme (`settings-light.png`,
`settings-map.png`), the paper of that region (`page-paper.png`), the page in "Layouts" (`page-end.png`), the volumes of two piles
(`stockpiles-measured.png`), and `page-result.pdf` and `stockpiles-result.html`, saved through the system's dialog.

### The 3D view

On Windows:

```powershell
uv run --no-project python -I .claude/skills/check-window/make_lifted.py $out
powershell -NoProfile -ExecutionPolicy Bypass -File .claude/skills/check-window/view3d.ps1 -Out $out -File "$out\hills.tif" -Lifted "$out\lifted.geojson"
```

Expect the hills tilted over the dark floor of the grid, lit from the north-west, with the compass at the bottom right (`3d.png`), tilted until the horizon shows with each background (`3d-background-*.png`: the sky,
stars all round, plain, a colour, and the grid's floor under the hills up to the horizon, each also through the round hole), turned with the
compass's red needle turned too (`3d-turned.png`), north up again after a click on the compass (`3d-north.png`), without the light
(`3d-unlit.png`), tilted until the blue of the sky shows
(`3d-tilted.png`), nearer (`3d-nearer.png`), further north (`3d-ahead.png`), back as at first (`3d-home.png`), with the values of a
click below the middle in "Results" and its mark on the ground (`3d-values.png`), with a line of three corners measured over the hills, white
on dark and following their heights, and its length (`3d-measured.png`), the water of "Fill with water" in blue over a hollow below the middle (`3d-water.png`), what an eye there sees draped over the hills, light and dark (`3d-viewshed.png`), the features of `make_lifted.py` above the ground in orange
(`3d-lifted.png`): the hall between the hills raised with walls and a roof, the ridge line high over the first hill, a point over each
hill, and their labels in white, then "lifted.geotiffy exists: True", in a smaller and a larger window (`3d-small.png`, `3d-large.png`), and the 2D map again, with all of the features flat on it (`3d-off.png`). A drag sent this way leaves the view as it
was (`3d-dragged.png`): Windows says at once that the mouse has left the window, so the drag, the wheel and hovering are checked
by the tests, and by hand with the real mouse. Run it again with `-Warp`, which draws on Windows' software adapter (WARP, through
`WGPU_ADAPTER_NAME`), into another `-Out` folder: the pictures should be the same.

The time of a frame, on the graphics card, with an optimised build: set `GEOTIFFY_3D_FRAMES` to the files, separated by `;`, and run
`cargo nextest run --release --locked -p geotiffy --run-ignored only --no-capture -E 'test(frame_times)'`.

On macOS (Metal), first the tests, which take the graphics card there (the Mac has no software adapter). Expect every test to pass,
and "drawn with" naming the Apple GPU in their output:

```bash
cargo nextest run --release --locked -p geotiffy -p geotiffy-core --no-capture -E 'test(scene)'
python3 -I .claude/skills/check-window/make_lifted.py "$out"
bash .claude/skills/check-window/view3d-macos.sh "$out" "$out/hills.tif" "$out/lifted.geojson"
```

The script presses "3D" through Accessibility, clicks the map with `click-macos.swift` (a pressed button keeps the keys), and presses keys
through System Events' `key code`. Expect "still open: good", "log: 0 lines", "0 failed" and: the 2D map (`3d-2d.png`), the hills tilted under a grey
sky with the compass at the bottom right (`3d.png`), turned with "height" in the status bar and the compass turned too (`3d-turned.png`),
north up again (`3d-north.png`), without the light (`3d-unlit.png`), tilted with the sky lighter at the top (`3d-tilted.png`), nearer
(`3d-nearer.png`), further north (`3d-ahead.png`), back as at first (`3d-home.png`), the values of a click below the middle in "Results"
with its mark on the ground (`3d-values.png`), a line of three corners measured over the hills with its length (`3d-measured.png`), the
features of `make_lifted.py` above the ground in orange with their labels, opened through the system's dialog (`3d-lifted.png`), in a
smaller and a larger window (`3d-small.png`, `3d-large.png`; the screen may cap the larger one), and the 2D map again with the features
flat on it (`3d-off.png`). `click-macos.swift` cannot drag: a drag on the map
(the surface follows the pointer), a right-drag (turns and tilts), the wheel and the trackpad (two fingers to scroll nearer, a pinch to
zoom) are tried by hand by the user, who says what each did, with the list "Heights from:", "Save picture" in 3D, and a project
saved in 3D opening in 3D. Then the frame times on the Apple GPU, as on Windows above, with the hills and
a large file (16384 x 16384 float32, tiled, DEFLATE, overviews 2 to 64).

Expect no crash, an empty log, and pictures like those of Windows, with sharp text on a Retina screen.

`toolbar.ps1 -Out $out -File <a raster>` opens the menus of the toolbar (`toolbar-measure.png`, `toolbar-view.png`, with the backgrounds) and the
list "Tool:" (`tools.png`, under headings), and searches it (`tools-found.png`: what the map has no layer for is grey, last, and says what it needs once).

`look.ps1 -Out $out -File <a layer of features>` sets a light theme and a size of 125% in "Settings" (`look-settings.png`), opens the picker of a colour (`look-picker.png`:
no symbol is missing in it), goes to the map with Tab, naming each stop (`look-ring.png`: a ring around the map), makes the window narrow (`look-narrow.png`: "Layers"
and "Results" are a strip), and starts again (`look-again.png`: still light and large).

The six jobs of a surveyor: `make_jobs.py <folder>` (run with the Python of `crates/python/.venv`) writes synthetic files and a project for each,
and `jobs.ps1 -Files <folder> -Out <a folder for this job> -Job accuracy` (or `stockpiles`, `drawn`, `change`, `ground`, `corrected`, `cad`, `page`) does one and counts
its clicks, fields and named files. The folder is empty at first: a `result` that is there makes the dialog ask, and the script waits for ever. `accuracy`, `stockpiles` and `change` go by the panel "Job" (`jobs.png`, `asked.png`; `change` moves a shifted survey first: `shifted.png`, `lined-up.png`), and `drawn` draws two piles in it (`drawn.png`, `measured.png`) and saves them as a layer (`saved.png`, `outlines.gpkg`). `ground` finds four houses (`found.png`: red) and takes them off,
and `corrected` keeps the second one, unmarked with the brush (`painted.png`). `cad` writes contours (`contours.dxf`, a layer in `written.png`) and draws a line across for sections, with their chart. `page` saves the map as a PDF (`page.png`, `result.pdf`), shows the choice of paper (`paper.png`) and opens the page in "Layouts" (`end.png`); its paper and units are those of the computer's region. A drag is lost while the real mouse is outside the window, so strokes are clicks. Expect the job's `result` file, `end.png` and `exit code 0x0`. Several can run at once: a dialog is
looked for only in the script's own program. The counts before the interface changed are in `upcoming-changes.md`.

After a change to what heights count from, `heights.ps1 -File <folder>/may.tif`, with the same samples, converts a surface to heights above the sea and back
(`sea.png`: the message says by how much), shows the models for France (`models.png`) and what is said before one is downloaded (`download.png`; nothing is),
and the warning of "Cut and fill" for the two files (`mismatch.png`), which "Leave them as they are" takes away (`left.png`). Expect "exists: True" twice,
"asks before a download: True", "offers to convert: True" and `exit code 0x0`.

## Linux

Build in the container, copying the program out of the cache volume to `$out`:

```powershell
docker run --rm -v "${PWD}:/src:ro" -v geotiffy-cargo-el9:/cache -v "${out}:/out" geotiffy-build:el9 sh -c "cargo build --release --locked && cp /cache/target/release/geotiffy /out/"
```

Then in WSL: `run-in-wsl.sh <program> <file.tif> <picture.png>`. Expect "still open when its time was up" twice, and the
same picture as on Windows. After a change to what the window remembers, also
`restart-in-wsl.sh <program> <file.tif> <picture.png>`: expect "closed when asked: good", the file in `recent`, and the picture of
an empty map that lists it under "Opened last:". Mesa's `libEGL` warnings are normal in WSL.

If both runs end at once ("Connection reset by peer", "Failed to open connection to X server") and `/tmp/.X11-unix` is empty, WSLg
restarted after the distro did, and its sockets are only under `/mnt/wslg`. Don't restart WSL, which stops Docker and whatever else the
user runs there: point the run at them, in a mount namespace of its own that changes nothing else:

```bash
WAYLAND_DISPLAY=/mnt/wslg/runtime-dir/wayland-0 unshare --user --map-root-user --mount sh -c \
  'mount --bind /mnt/wslg/.X11-unix /tmp/.X11-unix && bash .claude/skills/check-window/run-in-wsl.sh <program> <file.tif> <picture.png>'
```

Don't capture WSL's windows from Windows: that
once kept showing the first frame while the program had long gone on.

The 3D view: `view3d-wsl.sh <program> <file.tif> <out folder>` presses through XTest (`press-x11.py`), which, unlike Windows,
reaches the window as a real mouse would. Expect "still open when its time was up" and: the 2D map (`wsl-2d.png`), the hills in 3D
(`wsl-3d.png`), the values of a click in "Results" with its mark on the ground (`wsl-3d-values.png`), turned and tilted with "height" in the status bar (`wsl-3d-turned.png`), moved to the left by a drag
(`wsl-3d-dragged.png`), nearer towards the pointer by the wheel (`wsl-3d-wheel.png`), and the 2D map again (`wsl-3d-off.png`).
The panel "Findings": `findings-wsl.sh <program> <pack folder> <out folder>`, with a folder that "Pack to share" made on Windows (`findings.ps1 -Photos` leaves
`To share` in its output folder), so that it also shows that a pack opens on another system. Expect the packed project with its findings in the panel and their marks
on the map (`wsl-findings.png`), the fourth finding, "gate", below the list after a click on its mark (`wsl-finding.png`), its photo small (`wsl-photos.png`) and large with the
marks that came along and the blur in its pixels (`wsl-large.png`), an arrow drawn on it by a drag (`wsl-marked.png`), "still open when its time was up", and the list
of marks with the new arrow last. Its clicks are at fixed places for a window of 1700 x 1133, the size WSL gave it: when a capture is another size, find them anew.

Then `lifted-wsl.sh <program> <lifted.geotiffy> <out folder>`, with the project that `view3d.ps1 -Lifted` saved: expect "still open when its
time was up", the project opened in 3D with the features above the ground as in `3d-lifted.png` (`wsl-lifted.png`), and flat on the 2D map
(`wsl-lifted-flat.png`).

Delete `$out` afterwards.
