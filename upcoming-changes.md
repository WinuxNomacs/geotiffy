# Upcoming changes

## Phases (current and upcoming)

**Goal (user, 2026-12-26):** the simplest tool for drone surveyors and photogrammetry to work with GeoTIFFs. A surveyor finishes
[six jobs](#the-six-jobs) without a manual: check accuracy, measure stockpiles, compare two surveys, clean to bare ground, contours and sections for
CAD, a page for the client. What helps these comes first.

It takes the place of the goal of 2026-12-12, to cover 90% of what QGIS does, which no longer decides what comes next. What was agreed under it is in
[docs/qgis-raster-features.md](docs/qgis-raster-features.md), and what is built stays.

**Up next**

The order up to the next release, agreed by the user on 2026-12-26 for the goal above. It changes that of 2026-12-20
([what that planning pass found](#done-planning-up-to-the-release)). Each phase takes the raster features that [the feature list](docs/qgis-raster-features.md#where-the-features-marked-later-go)
gives it. The user's priorities of 2026-12-17 (comparing surveys, seeing while changing, water and sight, vector viewing) set the start
([why that order](#why-this-order)).

1. ~~Fix: widgets that share an ID in egui~~: done on 2026-12-26.
2. ~~Maps for print~~ (the user, 2026-12-20): done on 2026-12-26.
3. ~~A tag line for Geotiffy~~ (the user, 2026-12-26, [request](#request-a-tag-line)): done on 2026-12-26.
4. ~~Fix: "Layouts" and edits that are not saved~~ (found on 2026-12-26): done the same day. The page and its dialog "Export" name the layers whose edits
   are not in the files yet, and the page is printed again once a file is saved or read anew: before, it went on showing the old picture. Code:
   `lacking_edits` in `app/projects.rs`, `app/designer/page.rs`; tests in `app/tests/designer.rs`.
5. Done on 2026-12-27: the interface, built around surveyors' jobs ([planned](#planning-the-interface-built-around-surveyors-jobs), with the user's three decisions; [its part 1](#plan-of-part-1-layers-toolbar-and-the-list-of-tools-2026-12-26) is done and merged, and [part 2](#plan-of-part-2-the-panel-job-with-measure-stockpiles-2026-12-26), the panel "Job" with "Measure stockpiles", is done, tried by the user and merged; [part 3](#plan-of-part-3-check-accuracy-and-compare-two-surveys-2026-12-26), "Check accuracy" and "Compare two surveys", is done and merged; [part 4](#plan-of-part-4-bare-ground-cad-and-a-page-for-the-client-2026-12-26), "Clean to bare ground", "Contours and sections for CAD" and "Make a page to print", is done and merged; parts 5 and 6 below): the review of the whole interface
   that the user asked for on 2026-12-22, so that it is one cohesive and intuitive setup.
   Before the map tiles, by the user's choice (2026-12-26). [Part 5](#plan-of-part-5-units-and-settings-2026-12-26), units and settings, is done and merged on 2026-12-27. [Part 6](#plan-of-part-6-the-review-of-the-whole-drafted-2026-12-27), the review of the whole interface, is done and merged the same day, which ends this phase. Code: `app/look.rs`, `app/keyboard.rs`, `app/settings_page.rs`; tests: `app/tests/every_stop.rs`, `keyboard.rs`, `settings.rs`.
6. ~~More formats~~ ([plan](#planning-more-formats), agreed on 2026-12-26): done on 2026-12-27. Parts 1 to 3 are WebP, JPEG 2000 and JPEG XL, saving as other formats and XYZ
   text; part 4 is map tiles and opening MBTiles ([results](#results-of-part-4-map-tiles-and-mbtiles)). Part 5, the conversions, is moved to after the release.
7. ~~Height systems~~ ([plan and progress](#planning-height-systems), with the user's three decisions): done on 2026-12-27. Heights above the ellipsoid become heights above the
   sea, or back, for surfaces and points: the tool "Convert heights", `geotiffy heights` and `convert_heights`. Code: `heights.rs` and `heights/` in the core, `heights.rs`
   and `app/heights.rs` in the program, `heights.rs` in the Python package; tests: `core/tests/heights.rs`, `app/tests/heights.rs`, `command_line.rs`.
8. ~~Open DJI missions, read only~~ ([request](#request-dji-missions-and-flight-planning), [plan and results](#plan-of-open-missions-2026-12-27), with the user's three
   decisions): done on 2026-12-28. The routes, waypoints and survey area of a KMZ with WPML, on the map and in 3D, and the lowest clearance above a surface. Code:
   `crates/dji-mission`, `features/mission.rs`, `over_surface.rs` and `clearance.rs` in the core, `clearance.rs` and `app/clearing.rs` in the program, `measuring.rs` in
   the Python package; tests: `core/tests/missions.rs`, `core/tests/clearance.rs`, `app/tests/clearing.rs`, `command_line.rs`, `python/tests/test_measuring.py`.
9. ~~Fix: the same coordinate system can come in two wordings~~ (found on 2026-12-28): done the same day. When the first thing that a thread asked of PROJ 9.9.0 was to read
   a GeoTIFF, PROJ kept the datum of WGS 84 (and others that are ensembles) in its plain form for that thread, since both forms had one key in its cache. Comparisons of `Crs` by
   `==`, in the window, the engine and Python, then said that equal systems differ. Corrected at its root: `keep_ensembles_apart` in `crates/gdal-src/build.rs` gives each form a key of
   its own. Tests in `crs.rs` and `core/tests/tiled.rs`, seen failing with PROJ as released. Not reported to PROJ: that is the user's to decide.
10. Done on 2026-12-28: a folder of tiles as one layer, as large orthophotos and surfaces are often delivered
   ([plan](#planning-a-folder-of-tiles-as-one-layer), with the user's four decisions of 2026-12-28; all three parts are done: the engine, commands and Python; the window and projects; writing a raster as tiles).
11. ~~The review before the release, and 0.2.0~~: published on 2026-12-31, on GitHub and PyPI. The review: everything since 0.1.0 was read in eight areas, and what was found is corrected and
   merged ([results](#the-review-before-020-what-it-found)). The corrections were read a second time on 2026-12-30, and what that found is corrected too. The check on the user's Mac is done too (2026-12-30). How the release went is [below](#next-on-the-users-mac-and-then-the-release).
12. ~~The user's feedback on 0.2.0~~ (2026-12-31): done and merged the same day. The full suites pass on Windows and Linux.
   - **Kinds of files:** the installers named GeoTIFFs only. They now offer Geotiffy for all that it opens: "Map types, pictures and tables" (the user), without `.json`, `.txt` and
     `.img`. Windows lets no installer replace a program that was chosen for a kind. Code: `installer/`; tests: `app/file_types.rs` compares the lists with what the engine opens, and
     `installer/test-installer.ps1` tries each kind, which has not run on GitHub yet. The kinds on macOS are to be looked at on the user's Mac.
   - **"Fill with water"** could not be seen. Water from most places gathers in hollows smaller than a pixel of the map. It has a shore, a label with its height and depth, a ring when it is
     too small to see, and "Zoom to the water". Code: `app/water.rs`.
   - **"Water flow" lagged** through a flaw, not only the scale: 95% of the time or more went into measuring the same hollows again for each place of the pointer. Measured hollows are kept now
     (`flow/field.rs`), with the same results. On 11790 x 9825 pixels a way takes 0.03 s in the middle case where it took 1.9 s (artificial hills), and 0.11 s where it took 1.4 s (an
     orthophoto). The first visit of a huge hollow still takes up to about 2 s, so a ring turns at the pointer (`app/waiting.rs`).
   - **Found on the way:** the file of the user's trial is an orthophoto of reflectances, which the tools took for heights. They warn now on three or more bands.
13. ~~One ground for the whole map~~ (the user, 2026-12-31, [plan](#planning-one-ground-for-the-whole-map)): done the same day. An orthophoto over its surface
   model is how most surveys are looked at, and Geotiffy took the heights of the 3D view and of its tools from the orthophoto. Seen in the real window with the orthophoto
   and the surface model of a drone survey of a forest. Code: `app/ground.rs`, `choose_heights` in `app/sources.rs`, `ground` in `project.rs`; tests: `app/tests/ground.rs`,
   `core/tests/projects.rs`, `python/tests/test_maps.py`; `check-window/ground.ps1`.
14. **Next: properties, water and findings** (the user, 2026-12-31), in [an order of eleven phases](#the-order) that starts with the ponding map and ends with point clouds
   ([designs, trial and what is open](#planning-properties-water-and-findings)). The ponding map is [planned in detail](#plan-of-the-ponding-map-the-job-find-standing-water-2026-12-31),
   with the user's decisions, and is built: all five parts are done and merged (2027-01-01). Next in that order is "Findings", [planned in seven parts](#plan-of-findings-2027-01-01)
   with the user's decisions (2027-01-01). Part 1 (the file of findings, its command and Python) and part 2 (the panel "Findings", its marks on the map, and ponds as findings) are built. Part 3 (the project remembers its file of findings, and photos) is built too. Part 4 (the report with its pages, and the CSV) is built as well, on my reading of how the pages are set. Part 5, "Pack to share", is built too. Part 6, drawing on photos and blurring by hand, is built too. Part 7, documents and the real window, is built as well: the phase is done, and the review before 0.3.0 is next. After all seven parts: release 0.3.0 ([the order](#the-order)).

**Before 0.2.0** (the user, 2026-12-17, 2026-12-20 and 2026-12-26), of which only the signing is left:

- Done 2026-12-28: `zbus` 5.19.1 corrects RUSTSEC-2026-0724, so `Cargo.lock` has it and `deny.toml` has no exception any more.
- Signed programs for Windows: the user applies to the SignPath Foundation, which takes only projects that have been released. 0.1.0 is, so this need
  not wait for 0.2.0. Starts once they accept.

**After the release**

- **First: [the order of 2026-12-31](#the-order)**, which holds these three as well:
  - Point clouds (LAS, LAZ), last in that order: a surface made from one, of all points or the ground only, and a picture of its colours
    ([plan](#planning-point-clouds), with the user's three decisions). Without a view of the points themselves.
  - Ground from the web (the user, 2026-12-31), before the storm: also for an orthophoto without a surface model. The user's planner for WebODM takes the lidar of the USGS where there is
    some, which has trees and buildings, and coarser terrain elsewhere. To be planned: which services, their terms, and what is downloaded only when asked for.
  - Thermal images of DJI's drones as temperatures ([request](#request-thermal-images-of-djis-drones)), ported from the user's own `dji-thermal-cli`: single photos first, maps later.
- Where a mission takes its photos, as estimated points along the routes (the user, 2026-12-27: "plan it for a future phase"). A mission says only the
  distance or time between photos, not the places.
- Plan flights, a large phase of its own ([request](#request-dji-missions-and-flight-planning)): draw a survey area, follow the terrain, which is the ground of the map, write a mission.
- Moved here on 2026-12-26, to be built when users ask: the conversions of "More formats" ([its part 5](#planning-more-formats): palette and RGB, black or
  white borders, pansharpening), of which the borders come first if asked for; remote files (cloud-optimized GeoTIFF over HTTP) with WMS and WMTS; coming from QGIS (its
  styles and projects, raster attribute tables); the georeferencer; other languages, once the text of the interface has settled.
- Python SDK, concurrent and async: threads that never wait for each other, no extra copies, stopping, `geotiffy.aio`
  ([plan](#planned-python-sdk-concurrent-and-async)). With it, assess where the engine itself would gain from working asynchronously inside (the user,
  2026-12-20).
- Perhaps a view of point clouds, if it makes sense to support (the user, 2026-12-20). 3D models are in [the order](#the-order) now.

**Performance** (the user, 2026-12-20): the scope keeps growing, and heavy performance improvements are to be planned as phases throughout. Each is
placed when it is planned.

**For every phase planned before 3D is built** (the user, 2026-12-19): keep the later 3D view in mind in the design, so that nothing has to be built twice.
Say in each plan what that means for it. What it means in general is [below](#later-3d).

The surveys phase (done), "Water and sight", "Can I trust this surface" and "From raw surface to clean ground" come from research into ArcGIS: [docs/arcgis-features.md](docs/arcgis-features.md).

**Where to go on** (2026-12-20): the 3D trial is merged and its check on the Mac (Metal) passed, by script and by hand
([results](#results-merged-2026-12-20)); the Mac session did only that check, as the user asked. The flaky test
`a_band_chosen_for_a_part_is_kept_in_the_style_of_its_layer_and_no_other_band_plays_it` (`app/tests/indices.rs`) is fixed (branch
`fix-indices-copy-style`, merged; the full suite passed 3 times over afterwards). It failed once, in the first full run of a fresh clone ("No nodes found" for the button "other" of the menu "Copy to"),
and could not be made to fail again: 1,820 passes of the app's tests on the old code, and none with each job of the window delayed by 0 to
240 ms. That error is what a missed click on "Style" gives, since the panel then still shows the other layer. The fix waits for the panel
before "Copy to", as other tests of the panel do, and checks that it shows the layer, so a missed click names itself. Then plan "What changed
between two surveys" with the user: planned, with the user's two decisions ([planning](#planning-what-changed-between-two-surveys)). All four parts are done and merged, and the phase is complete (see "Done"). 3D is planned with the user, with their four decisions
([planning](#planning-3d)). Part 1, the 3D view in its place, is done and merged (see "Done"). Part 2, tools on the surface, is done and merged (see "Done"). Part 3, vectors at their heights, is done and merged (see "Done"). The user's check on the Mac (Metal) of all three parts passed on 2026-12-21, by script and by hand ([results](#the-check-on-the-mac-of-all-three-parts)), so the 3D phase is done (see "Done"). The one test that failed there showed a bug in live layers, now fixed (see "Done"). Next: plan phase 1, water and sight, with the user: planned, with the user's three decisions ([planning](#planning-water-and-sight)). Part 1, "Fill with water", is done and merged (see "Done"). Part 2, what can be seen, is done and merged (see "Done"). Part 3, water flow, tiled, is done and merged (see "Done"). Parts 4 and 5 are done and merged too, so the phase is complete (see "Done"). Next: phase 1, background themes: planned, with the user's four decisions ([planning](#planning-background-themes)), on branch `background-themes`. Both parts are done and merged, so the phase is complete (see "Done"). Next: plan phase 1, "Can I trust this surface", with the user: drafted ([planning](#planning-can-i-trust-this-surface)), on branch `surface-trust`, with the user's four decisions. All five parts are done and merged, so the phase is complete (see "Done"). Next: phase 1, "From raw surface to clean ground": planned, with the user's two decisions ([planning](#planning-from-raw-surface-to-clean-ground)), on branch `clean-ground`. Part 1, terrain over a distance and curvature, is done, merged and pushed ([results](#results-of-part-1-terrain-over-a-distance-and-curvature)). Part 2, statistics around each pixel, is done and merged ([results](#results-of-part-2-statistics-around-each-pixel)). Part 3, repairs in "Edit" (levelling, copying from another layer, spikes), is done and merged ([results](#results-of-part-3-repairs-in-edit)). Part 4, smoothing that keeps edges, is done and merged ([results](#results-of-part-4-smoothing-that-keeps-edges)). Part 5, index contours without tiny rings, is done and merged ([results](#results-of-part-5-index-contours-without-tiny-rings)). Part 6, suggest what is not ground, is done and merged ([results](#results-of-part-6-suggest-what-is-not-ground)), so the phase is complete (see "Done"). Next: plan phase 1, vector layers: editing and analysis, with the user: drafted ([planning](#planning-vector-layers-editing-and-analysis)), on branch `vector-editing`, with the user's four decisions. Part 1, the table and selection, is done and merged ([progress](#progress-of-part-1-the-table-and-selection)). Part 2, editing values and columns, is done and merged ([plan and progress](#plan-of-part-2-editing-values-and-columns-2026-12-23)). Part 3, editing shapes, is done and merged ([plan and progress](#plan-of-part-3-editing-shapes-drafted-2026-12-23)). Part 4, shapes from shapes, is done and merged ([plan and progress](#plan-of-part-4-shapes-from-shapes-drafted-2026-12-23)). Part 5, overlay and location, is done and merged ([plan and progress](#plan-of-part-5-overlay-and-location-drafted-2026-12-24)). Part 6, triangles and interpolation, is done and merged ([plan and progress](#plan-of-part-6-triangles-and-interpolation-drafted-2026-12-24)). Part 7, densities and distance, is done and merged ([plan and progress](#plan-of-part-7-densities-and-distance-drafted-2026-12-24)). Part 8, rasters into features, is done and merged ([plan and progress](#plan-of-part-8-rasters-into-features-drafted-2026-12-24)), so the phase is complete (see "Done"). Next: plan phase 1, the map, arranged, with the user: drafted ([planning](#planning-the-map-arranged)), on branch `map-arranged`, with the user's four decisions. Part 1, bearings and angles, is done and merged. Part 2, layers shown by scale, is done and merged. Part 3, groups and map themes, is done and merged. Part 4, several views, is done and merged. Part 5, bookmarks and a "Whole map" panel, is done and merged, so the phase is complete (see "Done"). Next: plan phase 1, maps for print, with the user: drafted ([planning](#planning-maps-for-print)), on branch `maps-for-print`, with the user's four decisions. Part 1, decorations, is done and merged ([plan and progress](#plan-of-part-1-decorations-2026-12-25)). Part 2, 3D outside the window, is done and merged ([plan and progress](#plan-of-part-2-3d-outside-the-window-2026-12-25)). Part 3, legends in the core and the layout model, is done and merged ([plan and progress](#plan-of-part-3-legends-in-the-core-and-the-layout-model-drafted-2026-12-25)). Part 4, the designer in the window, is done and merged ([plan and progress](#plan-of-part-4-the-designer-in-the-window-drafted-2026-12-26)). Part 5, PDF output, is done and merged ([plan and progress](#plan-of-part-5-pdf-drafted-2026-12-26)). Part 6, the atlas, is done and merged ([plan and progress](#plan-of-part-6-the-atlas-drafted-2026-12-26)), so the phase is complete (see "Done"). Next: the fix of the ID clash in the panel "Analyse", then plan "More formats" with the user. macOS is merged, and nothing since 0.1.0 is released. Still to try
on the Mac by a person, when the user chooses: the trackpad on the 2D map, and light mode.

**Done**

- Fix: widgets that shared an ID in egui, and so their state (2026-12-26, branch `fix-analyse-id-clash`). Scopes of their own have: each panel
  (`panels.rs`), the list of polygon layers (`polygon_choice.rs`), each table of "Sum up" (`summing.rs`), the handles of each channel, which
  clashed where two channels show the same band, and the light of "Shade with:" beside that of a relief (both `styling.rs`; test
  `a_relief_shaded_by_another_layer_has_a_light_of_its_own`). The window tests turn on egui's warning in every build (`stop_at_id_clashes` in
  `app/tests.rs`), so the optimised runs fail on a new clash. Also fixed: an overflow in a test's own arithmetic (`crates/core/tests/flow.rs`),
  and three tests that stopped the building of overviews, which in a slow window ended first (`hold_overviews`). Full suites passed on Windows
  (1660) and in el9 (1657); the real window was checked. The debug suite passes but for
  `streams_and_basins_come_out_the_same_in_tiles_of_any_size`, which passes the limit of 60 s beside the others, and takes 8 s alone.

- Maps for print (2026-12-26, branches `maps-for-print` to `maps-for-print-6`, [plan and decisions](#planning-maps-for-print)), in six
  parts: decorations on the map, 3D outside the window, legends in the core and the layout model, the designer (the page "Layouts"),
  PDF output, and the atlas. Where the code and tests of each part are is in its plan's "Progress". Full suites before the last merge
  passed on Windows (1659, Python 256) and in el9 (1656, Python 267); the real window was checked (`designer.ps1`, `atlas.ps1`).

- The map, arranged (2026-12-25, branches `map-arranged` to `map-arranged-5`, [plan and decisions](#planning-the-map-arranged)), in five
  parts: bearings and angles, layers shown by scale, groups and map themes, two views (each 2D or 3D, with a theme of its own), and
  bookmarks with the panel "Whole map". Where the code and tests of each part are is in its plan's "Progress". Full suites before the
  last merge passed on Windows (1555, Python 246) and in el9 (1552, Python 254); the real window was checked on the graphics card and on WARP.

- Vector layers: editing and analysis (2026-12-24, branches `vector-editing` to `vector-editing-8`, [plan and decisions](#planning-vector-layers-editing-and-analysis)),
  in eight parts: the table and selection, editing values and columns, editing shapes, shapes from shapes, overlay and location,
  triangles and interpolation, densities and distance, and rasters into features; the hard operations with `geo`, GEOS kept out.
  Where the code and tests of each part are is in its plan's "Progress". Full suites before the last merge passed on Windows (1508,
  Python 240) and in el9 (1505, Python 249).

- From raw surface to clean ground (2026-12-23, branch `clean-ground`, [plan and decisions](#planning-from-raw-surface-to-clean-ground)), in six
  parts: terrain over a distance and curvature, statistics around each pixel, repairs in "Edit" (levelling, copying from another layer,
  spikes), smoothing that keeps edges, index contours without tiny rings, and what is not ground (SMRF) with the pixels another layer marks.
  Where the code and tests of each part are is in its "Results of part N" under the planning. Full suites before the last merge passed on
  Windows (1303, Python 216) and in el9 (1300, Python 224).

- Can I trust this surface, and hand it over (2026-12-22, branch `surface-trust`, [plan and decisions](#planning-can-i-trust-this-surface)):
  the check against surveyed points with its hints (EGM96 inside), the area of each value in each zone, sections across a line with a DXF,
  the stockpile report in one HTML file, and the record of how a file was made (off unless asked) with the new page "Settings" and "About
  this file". Where the code and tests of each part are is under "Design, in five parts" of its planning. Full suites passed on Windows
  (1248, Python 208) and in el9 (1245, Python 216). Left for later: the line of a layer as the line of sections; the plane of the rim
  drawn in a pile's section and a writer for PDF; a record for overviews and for Python's `NewRaster`; and whether a copy made through
  translate's VRT drops band metadata of the IMAGERY domain (untested).

- Background themes (2026-12-22, branch `background-themes`, [plan and decisions](#planning-background-themes)): a list "Background:" on
  the toolbar of the map chooses Grid, Sky, Deep space, Plain or a colour of one's own for the 2D map and the 3D view, kept in the settings.
  2D in `app/background.rs` (tests there and in `app/tests/settings.rs`); 3D in `fs_sky` of `app/scene3d/scene.wgsl`, given the background
  through the frame's uniform (`gpu::Backdrop`, tests in `scene3d/gpu.rs` and `app/tests/scene3d.rs`). The real window was checked on Windows
  and in WSL. Found on the way, for a branch of its own: in `check-window/view3d.ps1`, the 3D view takes no keys after "Light" is pressed
  and the map clicked (on `main` too), so `3d-tilted.png` is not tilted; the backgrounds are captured before that.
- Water and sight, part 5: "Where does water from here go?" and "What drains to here?" (2026-12-21, branch `water-5-questions`), which
  completes the phase ([plan and decisions](#planning-water-and-sight)). The engine (`crates/core/src/flow/field.rs`, `placed.rs`, tests
  in `flow/tests.rs` and `crates/core/tests/flow.rs`): a `FlowField` keeps part 3's directions, drained area and filled depth in tiled
  scratch files; `downhill` follows the water to where it leaves the layer, with its length and drop on the ground and the hollows it runs
  through, the first deeper than the least depth named; `drains_to` moves the place onto the cell that drains most within `snap` pixels and
  gives the land that drains there as a mask, an outline and an area. `geotiffy flow --path-from --path --drains-to --snap --watershed`
  (`crates/geotiffy/src/flow.rs`, tests in `tests/command_line.rs`), Python's `raster.flow_field()` with `downhill` and `drains_to`
  (`crates/python/geotiffy/_flow.py`, tests in `test_measuring.py` and `test_forked.py`). In the window (`app/flowing.rs`, tests in
  `app/tests/analysing.rs` and `app/tests/scene3d.rs`), "Water flow" starts with "Ask:"; the first click works out the flow, then the way
  follows the pointer, dashed through hollows, and a click keeps it; "What drains to here?" outlines the land that drains to a click; both
  are drawn over the map and the ground in 3D, their numbers in the panel "Analyse", and "Make a file" writes a GeoPackage that becomes a
  layer. Found and fixed on the way: forgetting another layer dropped the kept place, and a click while the flow was worked out was lost.
  Windows 1182 Rust tests and 199 Python tests pass, Linux (el9) 1179 and 207; clippy, fmt, deny, ruff and mypy are clean (ruff would
  reformat `crates/python/README.md`, as on `main`: for a branch of its own); the real window checked on Windows in 2D and 3D (`downhill.png`,
  `way.png` and `watershed.png` in `check-window`) and in WSL.
- Water and sight, part 4: streams and basins (2026-12-21, branch `water-4-streams`). The engine (`crates/core/src/flow/streams.rs`,
  `flow/basins.rs`, one more pass in `flow.rs`, tests in `flow/tests.rs` and `crates/core/tests/flow.rs`): streams are traced in pieces
  within each tile, their Strahler orders worked out on the graph of pieces of the whole layer, and the pieces between two joins written as
  one line with `strahler`, `drains` and `length` (on the ground), its points gathered in memory or, past the bound, in a file of the store.
  Basins, as the user decided, only for outlets that drain at least the stream threshold, found over tiles from the graph of the drained
  area; outlines through `polygonize.rs` with corners joined, so each basin is one polygon, in a layer called `basins`. Checked against
  whole-layer versions for tile sizes from 1 x 1 up, and each new test seen to fail with the code broken. `geotiffy flow --streams
  --stream-area --most-streams --basins --basin-outlines`, Python's `raster.flow(streams=, stream_area=, basins=, basin_outlines=)`, and in
  "Water flow" the choices "Streams" (with "Streams drain at least:", in hectares), "Basins" and "Basin outlines". Streams are coloured
  darker as their order rises; drawing them wider by order would need a new kind of vector style (only a KML's own looks set widths now).
  Streams go to GeoJSON, Shapefiles and GeoPackages, not DXF, which keeps no columns. Timed with the optimised build, the drained area,
  streams, basins and outlines: 6000 x 6000 pixels in 16 s with 0.9 GB at most (22 178 lines, orders up to 8, 256 basins), 12000 x 12000 in
  64 s with 1.5 GB (86 633 lines, 518 basins); VS Code, Docker, Logi Options and Discord were running. Windows 1172 Rust tests and 198
  Python tests pass, Linux (el9) 1169 and 205; clippy, fmt, deny, ruff and mypy are clean; the real window checked on Windows (`streams.png`
  in `check-window`) and in WSL.
- Water and sight, part 3: water flow over a layer of any size (2026-12-21, branch `water-3-flow`). The engine (`crates/core/src/flow.rs`,
  `flow/`: `layout.rs`, `fill.rs`, `directions.rs`, `drained.rs`, `store.rs`, tests in `flow/tests.rs` and `crates/core/tests/flow.rs`) works
  in tiles of 1024 pixels, at most 8 at once: Barnes's tiled Priority-Flood fills the hollows, D8 directions follow the steepest fall, level
  ground drains by the shortest way to lower ground and away from higher ground also across tiles (our own graph of level pieces, settled
  above), and Barnes's tiled accumulation gives the drained area in square metres. Tiles wait in memory up to 512 MB, then in files of a
  folder beside the first output. Checked against whole-layer versions in tests for tile sizes from 1 x 1 up. The command `geotiffy flow`
  (`crates/geotiffy/src/flow.rs`, `docs/command-line.md`), `raster.flow` in Python, and the tool "Water flow" in the panel "Analyse"
  (`computing.rs`, `making.rs`), which writes one of the three files as a layer, the drained area as a ramp up to the 99th percentile. Timed
  with the optimised build, all three files: 6000 x 6000 pixels in 13 s with 0.9 GB at most, 12000 x 12000 in 55 s with 1.5 GB, 24000 x 24000
  in 177 s with 1.5 GB (GDAL's cache and the store each stop at 512 MB). Windows 1161 Rust tests and 197 Python tests pass, Linux (el9) 1158
  and 204; clippy, fmt, deny, ruff and mypy are clean; the real window checked on Windows (`flow.png`, `drained.png` in `check-window`) and
  in WSL. The list "Tool:" has 18 tools now: grouping it may be worth a decision.
- Water and sight, part 2: what can be seen (2026-12-21, branch `water-2-viewshed`). The engine (`crates/core/src/viewshed.rs`, tests in
  `crates/core/tests/viewshed.rs`) works out from an eye at a place what it sees, with the eye's and the target's heights, a distance or the
  whole layer, and the curvature of the earth with refraction; how high a thing must be to be seen at each cell; on coarser cells for a large
  layer, and says so. `Profile::line_of_sight` gives the line from an eye over the first corner of a profile to the top of the target over
  the last, and where the ground hides it. The command `geotiffy viewshed` and `geotiffy profile --line-of-sight`
  (`crates/geotiffy/src/viewshed.rs`, `profile.rs`, `docs/command-line.md`), `raster.viewshed` and `raster.line_of_sight` in Python
  (`crates/python/src/measuring.rs`, `docs/python.md`), and in the window (`crates/geotiffy/src/app/viewshed.rs`, `overlay.rs`, `analysing.rs`,
  `chart.rs`): the tool "Viewshed" follows the pointer on cells as large as the map's pixels, a click keeps the eye there at full detail, it
  is drawn over the map and over the ground in 3D, "Show:" switches to how high a thing must be, and "Make a file" writes either; the profile
  has "Line of sight", drawn on its chart, in the pointer's tooltip and in its CSV. The list "Tool:" now opens tall enough for all 17 tools
  (`default_area_size` in `App::new`). Window tests in `app/tests/analysing.rs` and `app/tests/scene3d.rs`; each was seen to fail with the code
  broken on purpose. `check-window` has steps for both on the map and in 3D. Full suites passed on Windows (1144) and in the el9 container
  (1141), Rust and Python (the forked test included), and the real window was seen on Windows and in WSL.
- Water and sight, part 1: "Fill with water" (2026-12-21, branch `water-1-fill`). The engine (`crates/core/src/water.rs`, tests in
  `crates/core/tests/water.rs`) runs water from a place down to its bottom and raises it until the hollow spills over, over a pass, off the
  edge or into no data, with the area, volume, depths and a curve of 200 levels; a level above the spill spreads as a bathtub, hollows less
  deep than "Pass over hollows less deep than:" (0.1 at first) are passed over, and past 40 million cells it works on a coarser level and
  says so. The command `geotiffy water` (`crates/geotiffy/src/water.rs`, `docs/command-line.md`), `raster.water` in Python
  (`crates/python/src/measuring.rs`, `docs/python.md`), and the tool in the panel "Analyse" (`crates/geotiffy/src/app/water.rs`, `summing.rs`,
  `chart.rs`): a click on the map or on the ground in 3D, the water in blues over the map and as a surface at its level in 3D, the numbers in
  "Results", the curve in "Chart", "Water at:" for another height and "Make a file" for the depths. Window tests in `app/tests/analysing.rs`
  and `app/tests/scene3d.rs`; `check-window` has steps for it on the map and in 3D. Full suites passed on Windows and in the el9 container,
  Rust and Python, and the real window was seen on Windows and in WSL.
- Live layers left no data where a file on other pixels does not reach (2026-12-21, branch `fix-live-warp-edge`). They read 0 there, so
  "surface - shifted" over two surveys of different extents, and the change map of "Cut and fill", gave values outside the second survey.
  The warped copy of such a file had an alpha band of the file's type, which GDAL takes as the mask only when it is Byte or UInt16: for
  heights in Float32 every pixel counted as covered. It is now warped into floating-point numbers with NaN as no data (`warp_level` in
  `crates/core/src/live.rs`). The test (`live::a_source_on_other_pixels_is_brought_onto_those_of_the_first_as_gdalwarp_does`) shifted the
  second file by half a pixel, so only the first pixel was in doubt and rounding decided it: the Mac's left it uncovered and showed the bug.
  It now shifts by 1.3 pixels, leaving the first row and column uncovered; it failed on Windows with the old code.
- 3D, the phase (2026-12-21, [plan and decisions](#planning-3d)): its three parts below, and the check on the Mac of all three
  ([results](#the-check-on-the-mac-of-all-three-parts)), by script (`view3d-macos.sh`, now with the steps of parts 1 to 3) and by hand.
- 3D, part 3: vectors at their heights (2026-12-21, [plan](#planning-3d)). Features with a height at every corner stand at them in 3D, the
  others lie on the ground; "In 3D:" in the panel "Style" of a vector layer lays them all on the ground or raises its polygons by a height or a
  column from the lowest ground under their corners, with walls and a roof (`In3d` in `VectorStyle`, kept by style files, projects of version 5
  and Python's `in_3d`). The engine makes the shapes (`crates/core/src/features_3d.rs`; polygons cut by our own ear clipping in `triangles.rs`;
  at most `MOST_IN_3D` corners, over which the layer lies on the ground and says why); the window draws them on the card (`scene3d/lifted.wgsl`,
  `gpu.rs`: lit triangles, lines widened on the card, points as their symbol), leaves them out of the pictures over the ground
  (`PlacedFeatures::draw_leaving_out`), writes their labels where the ground does not hide them (`Scene::show_labels`), and a click names what is
  drawn above the ground when it is nearer than the ground (`Placing::clicked`). KML `relativeToGround` heights stand on the ground in 3D and count
  as none elsewhere (`Features::above_ground`). Tests in `features_3d.rs`, `triangles.rs`, `placed_features.rs`, `scene3d/mod.rs`, `gpu.rs`,
  `app/tests/scene3d.rs`, `app/tests/vectors.rs`, `tests/kml_and_gpx.rs` and Python's `test_vectors.py`; every new test was seen to fail with the
  code broken. Checked on Windows (1107 passed, Python 193), on Linux (el9: 1104, Python 199), and in the real window on Windows
  (`view3d.ps1 -Lifted`, `3d-lifted.png`) and in WSL (`lifted-wsl.sh`). Not released yet.
- 3D, part 2: tools on the surface (2026-12-21, [plan](#planning-3d)). A point of the window answers with a place that can be none
  (`Placing` in `app/view.rs`): on the flat map always one, in 3D where a ray meets the drawn heights (`InSight` in `scene3d/mod.rs`), none over
  the sky. Values at a click, "Measure length" and "Measure area" take their places from it, with the results of the flat map for the same
  places; their lines, outlines and marks, and the outlines of clicked features, are drawn over the ground following its heights (at most
  20,000 points for a whole line), and left out where it has none. Measuring goes on across a switch between 2D and 3D. A shape drawn for a
  panel (Export, Analyse, Edit), the brush and comparing end 3D when chosen, and starting 3D puts them down. The lines lie over everything,
  also where a hill stands in front of them. Tests in `scene3d/mod.rs` and `app/tests/scene3d.rs`. Checked on Windows (1089 passed), on
  Linux (el9: 1086, Python 198) and in the real window on Windows (`view3d.ps1`, now with `3d-values.png` and `3d-measured.png`, and
  `press-buttons.ps1`) and in WSL (`wsl-3d-values.png`). Not released yet.
- 3D, part 1: the 3D view in its place (2026-12-20, [plan](#planning-3d)). The button "3D" always on the toolbar, with "Heights from:",
  "× heights" and "Light" beside it (on a second row when the first has no room); every visible raster, live, vector and basemap layer draped in
  its order and opacity; a compass whose click turns north up; "Save picture" of the 3D view; projects of version 5 that keep it, and open in 2D
  saying why when the layer of its heights or a graphics card is missing. The edges: a finer tile takes the heights of the coarser one beside it,
  each corner those of the coarsest tile touching it, and skirts of a tenth of a cell cover what rounding leaves; deep skirts had hung out below
  the edge of the ground, at the sides and at holes. Code in `crates/geotiffy/src/app/scene3d/`, `app/projects.rs`, `crates/core/src/project.rs`
  and `scene.rs`; tests in `scene3d/gpu.rs`, `scene3d/mod.rs`, `app/tests/scene3d.rs`, `crates/core/tests/projects.rs` and
  `crates/python/tests/test_maps.py`. Checked on Windows (1083 passed, Python 198 in el9), on Linux (el9: 1080) and in the real window on
  Windows and in WSL. Still open: a single pixel of sky at the same place of one view (`3d-turned.png` of `view3d.ps1`, at 611, 878), there
  before these changes and not reproduced by the tests. Not released yet.
- What changed between two surveys (2026-12-20), in four parts ([planning and design](#planning-what-changed-between-two-surveys)):
  onto one grid and statistics across layers (`--like`, `calculate`'s `mean` and the rest), raster to polygons (`geotiffy polygons`,
  `crates/core/src/polygonize.rs`), line up (`geotiffy lineup`, `crates/core/src/lineup.rs`, the tool "Line up"), and cut and fill
  (`geotiffy change`, `crates/core/src/change.rs`, the tool "Cut and fill" with the change on the map and numbered areas,
  `raster.cut_and_fill` and `raster.change_areas` in Python). Tests in `crates/core/tests/change.rs`, `lineup.rs`, `polygonize.rs`,
  `command_line.rs`, `app/tests/analysing.rs` and `crates/python/tests/test_tools.py`. Part 4 checked on Windows (1068 passed, Python 191),
  on Linux (el9: 1065, Python 197) and in the real window on Windows and in WSL. Not released yet.
- The 3D trial (2026-12-20): the hills tilted and turned in the real window, behind `GEOTIFFY_3D`, on Windows (graphics card and WARP), in the
  Linux tests (Mesa) and in WSL; a frame in 2 to 8 ms ([plan and results](#done-the-3d-trial)). Code in `crates/core/src/scene.rs` and
  `crates/geotiffy/src/app/scene3d/`. Checked on the Mac (Metal) too, by script and by hand.
- See it while you change it, part 7 (2026-12-20): contour lines as a style ([design](#part-7-contour-lines-as-a-style-design-2026-12-20)).
  "Contour lines" under any style of one band in "Style": lines at a difference that follows the zoom (1, 2 or 5 times a power of ten, about
  32 pixels apart across the band's range) or a typed difference, their colour and width, every fifth twice as wide with its height along
  it ("Values on the heavier lines"), and "Lines alone". Traced per tile with a border, so they meet at tile edges. Kept in style files
  (version 2), projects, saved pictures, `geotiffy picture --style` and Python's styles. With it, the phase is complete
  ([design and results](#done-see-it-while-you-change-it)). Not released yet. Code in `crates/core/src/map_contours.rs`, `placed.rs`
  (`values_at`, `band_range`), `contours.rs` (`trace`), `labels.rs` (`along_lines`), `style.rs`, `style_file.rs`, `map_picture.rs`,
  `crates/geotiffy/src/app/styling.rs`, `reader.rs`, `labels.rs` and `canvas.rs`; tests in `crates/core/tests/contour_lines.rs`,
  `style_file.rs`, `map_contours.rs`, `app/tests/contours.rs`, `app/reader.rs` and `crates/python/tests/test_maps.py`. Each new test was
  seen to fail with the code it covers broken (16 breaks). Checked on Windows (1004 passed, Python 187), on Linux (el9: 1001, Python 193) and in the
  real window (`contours.ps1` of the skill check-window: lines every 10 at 1:95000 and every 2 at 1:12000).
- See it while you change it, part 6 (2026-12-20): shading with a height layer ([design](#part-6-shading-with-a-height-layer-design-2026-12-20)).
  "Shade with:" in "Style" names another raster or live layer, also a hidden one, whose heights light and darken the colours, with the light
  of a relief and "Strength:" (60% at first); the layer follows edits of the heights and says so when they are removed. Saved pictures,
  projects (version 4, a `shade` entry) and `geotiffy picture` of a project draw it; Python's `Layer(shade=..., strength=...)`. Style files do
  not keep it (the user's decision). Not released yet. Code in `crates/core/src/relief.rs`, `placed.rs`, `map.rs`, `map_picture.rs`,
  `project.rs`, `crates/geotiffy/src/app/reader.rs`, `mod.rs`, `styling.rs`, `projects.rs`, `saving.rs`, `crates/python/src/projects.rs`
  and `geotiffy/_projects.py`; tests in `crates/core/tests/shading.rs`, `projects.rs`, `app/tests/shading.rs`, `reader.rs` and
  `crates/python/tests/test_maps.py`. Each test was seen to fail with the code it covers broken (44 breaks). Checked on Windows (991
  passed, Python 186), on Linux (el9: 988, Python 192) and in the real window (`shading.ps1` of the skill check-window). A window test
  that clicked while the histograms were still counted failed now and then on Linux; it waits for the panel now.
- See it while you change it, part 5 (2026-12-20): indices, NDVI, NDRE, NDWI, SAVI, EVI, VARI, ExG and GLI
  ([design](#part-5-indices-design-2026-12-20)): "Index:" in "Calculate", the bands that play the parts found by what files say or
  chosen and kept in styles (style file version 2), results in a ramp that suits them, `geotiffy index`, `role` and `wavelength` in
  `info`, and Python's `index`, `index_formula` and `Band.wavelength`. Not released yet. Code in `crates/core/src/indices.rs`,
  `style.rs`, `style_file.rs`, `crates/geotiffy/src/compute.rs`, `app/computing.rs` and `crates/python/geotiffy/_tools.py`; tests in
  `crates/core/tests/indices.rs`, `app/tests/indices.rs`, `crates/geotiffy/tests/command_line.rs` and `crates/python/tests/test_tools.py`.
  Each test was seen to fail with the code it covers broken (34 breaks). Checked on Windows (981 passed), on Linux (el9: 978, and Python
  190) and in the real window (`indices.ps1` of the skill check-window). Seen there: a file whose bands are named Blue, Green, Red and NIR
  first shows bands 1 to 3 as red, green and blue, as before; its first style could follow the parts now (a later idea, not planned).
- See it while you change it, part 4 (2026-12-20): live layers in projects (version 4), `picture` and Python (`Layer(formula=...,
  of=...)`, `Layer(terrain=..., of=...)`, `live_formula`, `live_terrain`). Not released yet. Code in `crates/core/src/project.rs`,
  `crates/geotiffy/src/app/projects.rs`, `crates/python/geotiffy/_projects.py` and `_tools.py`; tests in `crates/core/tests/projects.rs`,
  `app/tests/live.rs`, `crates/geotiffy/tests/command_line.rs`, `crates/python/tests/test_maps.py` and `test_tools.py`; what was found
  [in the plan](#part-4-live-layers-in-projects-picture-and-python). Checked on Windows, on Linux (el9) and in the real window.
- Vector layers, viewing, parts 6 to 8 (2026-12-20): GeoPackage layers and rasters ([part 6](#part-6-geopackage)), KML, KMZ and
  GPX with a reader of our own ([part 7](#part-7-kml-kmz-and-gpx)), and the polygons of a layer of the map in "Export", "Edit", "Zones" and
  "Volume", with files of polygons in every format but DXF, `--polygons-layer` and Python's `polygons=` taking a vector
  ([part 8](#part-8-polygon-layers-in-the-tools)). With it, the phase is complete ([design and results](#done-vector-layers-viewing)). Not released yet. Part 8's code is in `crates/core/src/cut.rs`,
  `crates/geotiffy/src/app/polygon_choice.rs`, `app/file_layers.rs`, `crates/geotiffy/src/convert.rs` (`polygons`) and
  `crates/python/src/lib.rs` (`read_polygons`); its tests in `crates/core/tests/polygon_layers.rs`, the app's `tests/analysing.rs`,
  `exporting.rs`, `editing.rs` and `file_layers.rs`, `crates/geotiffy/tests/command_line.rs` and `crates/python/tests/test_measuring.py`.
- Vector layers, part 5 (2026-12-19): labels. "Label by:" in the panel "Style" writes at each feature what a column holds, or its height: beside a
  point, inside a polygon, along a line. Style files, projects, pictures and Python's `VectorStyle(label=...)` carry them. Not released yet. Code
  in `crates/core/src/text.rs`, `crates/core/src/labels.rs`, `crates/geotiffy/src/app/labels.rs` and `show_labels` in `app/vector_styling.rs`, tests
  in those core files, `crates/core/tests/labels.rs`, `app/tests/vectors.rs` and `crates/python/tests/test_vectors.py`, results
  [below](#part-5-labels).
- Vector layers, part 4 (2026-12-19): a CSV or TXT file with coordinates is a layer of points. The window asks how it is read in the dialog "Points
  from a table", `info` and `picture` take `--columns`, `--separator`, `--decimal` (and `picture` `--crs`), Python has `open_points`, and a project
  keeps how each table is read. Not released yet. Code in `crates/core/src/features/points.rs`, `crates/geotiffy/src/table.rs` and
  `crates/geotiffy/src/app/tables.rs`, tests in `crates/core/tests/point_tables.rs`, `app/tests/tables.rs`, `crates/geotiffy/tests/command_line.rs`
  and `crates/python/tests/test_points.py`, results [below](#part-4-points-from-csv).
- Vector layers, part 3 (2026-12-19): a click tells what the features there hold, the panel "Style" gives a vector layer its colour, widths, shape of
  points and fill, colours by a column or the height (a ramp, classes, or a colour for each value) with a legend, and styles are kept as files, in
  `picture --style` and in Python. Not released yet. Code in `crates/core/src` (`feature_colours.rs`, `look_file.rs`, `placed_features.rs`) and
  `crates/geotiffy/src/app` (`vector_styling.rs`, `vectors.rs`, `identify.rs`), tests beside them, in `app/tests/vectors.rs`,
  `crates/geotiffy/tests/command_line.rs` and `crates/python/tests/test_vectors.py`, results [below](#part-3-clicks-style-colour-by-column-or-height).
- macOS (2026-12-19): Geotiffy builds, passes its tests and runs on Apple silicon, as `Geotiffy.app` in a signed and notarized disk image made by
  the release workflow, or by hand with the skill `macos-release-by-hand`. Cmd+Q and logging out ask before edits are lost, files open from the
  Finder, the menu bar has the usual items. Not released yet. Code in `crates/geotiffy/src/app/macos` and `app/shutdown`, packaging in
  `crates/xtask/src/package.rs` and `installer/macos`, checks in the skill `check-window`, results [below](#macos-for-the-session-on-the-users-mac).
- Compare two layers (2026-12-17): a line between two layers on the map, the space bar, "Same colours", the command `compare`, "Compare" in the panel
  "Analyse" and `compare` in Python. Not released yet. Code in `comparing.rs` of `crates/core/src` and of `crates/geotiffy/src/app`, and
  `crates/geotiffy/src/compare.rs`, tests in the files named `comparing.rs`, plan and results [below](#done-compare-two-layers).
- Packaging and first release (2026-12-16): version 0.1.0 for Windows and Linux is on
  [GitHub](https://github.com/WinuxNomacs/geotiffy/releases/tag/v0.1.0) and [PyPI](https://pypi.org/project/geotiffy/). Packages are made by
  `crates/xtask/src/package.rs`, `installer` and `.github/workflows`. Design and results [below](#done-packaging-and-first-release).
- Python SDK (2026-12-15): the package `geotiffy` reads, writes, edits, analyses and draws files from Python 3.11 on, and opens and makes projects. Code in
  `crates/python`, tests in `crates/python/tests`, the guide in [docs/python.md](docs/python.md), design and results [below](#done-python-sdk). It goes to PyPI with the
  first release.
- The editor no longer checks the code without end after a change to GDAL's build (2026-12-15, reported by the user): the build unpacks GDAL and
  PROJ without their `.md` and `.toml` files (`unpack` in `crates/gdal-src/build.rs`). rust-analyzer watches the folder they went to, and each
  change there made it start its check, and with it the build of GDAL, again. Shown with rust-analyzer on a copy of the repository and a script in
  the place of the editor: 93 checks in two minutes before, and 4 until GDAL was built after.
- Files written at the same time no longer wait forever (2026-12-15, found by a test that hung): a fault in GDAL, repaired in our build
  (`repair_threads` in `crates/gdal-src/build.rs`), test in `crates/core/tests/converting.rs`. All files that are being written share GDAL's
  threads, and a finished job woke only one of those waiting. It showed when several conversions were stopped, or failed on damaged files, at the
  same moment: the test of files cut short hung in 13 of 40 runs. It matters most for the Python SDK, where scripts run several conversions side by
  side. GDAL's development branch has the fault too (seen on 2026-12-15).
- Smoothing what is filled (2026-12-15, asked for by the user): "Smooth what is filled" with a radius in the panels "Edit" and "Export", and
  `--smooth` for `fill` and `edit --fill`. Off unless asked for. Code in `crates/core/src` (`gaps.rs`, `smooth.rs`), results
  [below](#results-of-smoothing-what-is-filled).
- Basemap, part 2 (2026-12-15): basemaps in the window, from "Add a basemap" in the "..." menu of the panel "Layers", with the user's own
  services, the credit on the map, and a question before a project connects to a service. Code in `crates/geotiffy/src/app` (`basemaps.rs`,
  `downloads.rs`) and `crates/core/src/basemap.rs`, tests beside the code and in `crates/geotiffy/src/app/tests/basemaps.rs`, results
  [below](#results-of-basemap-part-2). With it, the phase is complete.
- Basemap, part 1 (2026-12-15): map tiles of OpenStreetMap, Sentinel-2 cloudless or a service given by its address, drawn in any
  coordinate system, kept on the disk, in `picture --basemap` and in projects. Code in `crates/core/src` (`basemap.rs`, `web.rs`,
  `tile_cache.rs`, `project.rs`, `map_picture.rs`) and `crates/geotiffy/src/picture.rs`, tests beside the code, in
  `crates/core/tests/basemaps.rs`, `crates/core/tests/projects.rs` and `crates/geotiffy/tests/command_line.rs`, with the test server in
  `crates/test-files/src/tile_server.rs`, results [below](#results-of-basemap-part-1).
- Projects and settings, part 3 (2026-12-15): the window remembers its size and place, the panels, the folder of each file dialog
  and the files and projects opened last ("Recent" in the menu "File", and "Opened last:" on the empty map). `GEOTIFFY_SETTINGS`
  names another settings file. Code in `crates/geotiffy/src/app` (`settings.rs`, `open_dialog.rs`, `canvas.rs`), tests in
  `crates/geotiffy/src/app/tests/settings.rs` and beside `open_dialog.rs`, results [below](#results-of-projects-part-3). With it, the
  phase is complete.
- Projects and settings, part 2 (2026-12-14): projects in the window, from a menu "File" that replaces "Open" and "Save picture",
  layers whose file is missing, files on other computers, the questions before changes are lost, the title. Code in
  `crates/geotiffy/src/app` (`projects.rs`, `canvas.rs`, `layers.rs`, `editing/window.rs`) and `crates/core/src/map.rs`, tests in
  `crates/geotiffy/src/app/tests/projects.rs`, results [below](#results-of-projects-part-2).
- Projects and settings, part 1 (2026-12-14): the project file and `geotiffy picture` of a project. Code in `crates/core/src/project.rs`
  (and `crs.rs` for reading a system without file or network access) and `crates/geotiffy/src/picture.rs`, tests beside the code, in
  `crates/core/tests/projects.rs` and `crates/geotiffy/tests/command_line.rs`, results [below](#results-of-projects-part-1).
- Editing with undo, part 3 (2026-12-14): filling from around, raising, multiplying and smoothing, in the panel "Edit" and the command
  `edit`, and a brush on the map. Code in `crates/core/src` (`retouch.rs`, `repaint.rs`, `edit.rs`), `crates/geotiffy/src/edit.rs` and
  `crates/geotiffy/src/app` (`editing.rs`, `editing/`, `canvas.rs`), tests beside them, in `crates/core/tests/editing/retouching.rs`,
  `crates/geotiffy/tests/command_line.rs` and `crates/geotiffy/src/app/tests/editing.rs`, results
  [below](#results-of-editing-part-3). With it, the phase is complete.
- Review of all tests (2026-12-14), asked by the user before part 3: the run takes 22 s instead of 29, tests that repeated each other
  are merged, and tests check what their names say. Results [below](#results-of-the-review-of-the-tests).
- Editing with undo, part 2 (2026-12-14): the panel "Edit", one way for the map and every tool to open the file of a layer with
  its unsaved edits, and the questions before edits are lost. Code in `crates/geotiffy/src/app` (`files.rs`, `editing.rs`,
  `editing/`), tests in `crates/geotiffy/src/app/tests/editing.rs` and beside the code, results [below](#results-of-editing-part-2).
- Editing with undo, part 1 (2026-12-14): the engine for edits, undo and saving, what a file says about itself, and the command `edit`.
  Code in `crates/core/src` (`edit.rs`, `pieces.rs`, `repaint.rs`, `shrink.rs`, `overlay.rs`, `saving.rs`, `description.rs`,
  `new_file.rs`) and `crates/geotiffy/src/edit.rs`, tests beside them, in `crates/core/tests/editing` and in
  `crates/geotiffy/tests/command_line.rs`, results [below](#results-of-editing-part-1).
- Analysis, part 4 (2026-12-14): numbers for each of several zones, and volumes against a level, a base from an outline or another
  surface, in the panel "Analyse" and as the commands `zones` and `volume`. Code in `crates/core/src` (`zones.rs`, `volumes.rs`,
  `within.rs`, `cut.rs`, `task.rs`), `crates/geotiffy/src/zones.rs` and `crates/geotiffy/src/app` (`summing.rs`, `sources.rs`),
  tests in `crates/core/tests` (`zones.rs`, `volumes.rs`), `crates/geotiffy/tests/command_line.rs` and
  `crates/geotiffy/src/app/tests.rs`, results [below](#results-of-analysis-part-4). With it, the phase is complete.
- Analysis, part 3 (2026-12-14): the shape of the ground, contours as GeoJSON, Shapefile and DXF, and colours as a style shows them, in
  the panel "Analyse" and as the commands `terrain`, `contours` and `colours`. Code in `crates/core/src` (`terrain.rs`, `contours.rs`,
  `lines.rs`, `colouring.rs`, `relief.rs`, `compute.rs`, `new_file.rs`), `crates/geotiffy/src/terrain.rs` and
  `crates/geotiffy/src/app` (`computing.rs`, `making.rs`), tests in `crates/core/tests` (`terrain.rs`, `contours.rs`),
  `crates/geotiffy/tests/command_line.rs` and `crates/geotiffy/src/app/tests.rs`, results [below](#results-of-analysis-part-3).
- Analysis, part 2 (2026-12-14): the calculator, tables of new values, and removing small patches, in the panel "Analyse" and as the
  commands `calculate`, `reclassify` and `sieve`. Code in `crates/core/src` (`formula.rs`, `reclassify.rs`, `patches.rs`, `task.rs`,
  `compute.rs`), `crates/geotiffy/src/compute.rs` and `crates/geotiffy/src/app` (`computing.rs`, `making.rs`, which "Export" uses
  too), tests beside them, in `crates/core/tests/computing.rs`, `crates/geotiffy/tests/command_line.rs` and
  `crates/geotiffy/src/app/tests.rs`, results [below](#results-of-analysis-part-2).
- Analysis, part 1 (2026-12-14): histogram, profile, and counted values with their areas, in the panels "Analyse" and "Chart" and in
  the commands `stats` and `profile`. Code in `crates/core/src` (`counting.rs`, `profile.rs`, `areas.rs`, `table.rs`),
  `crates/geotiffy/src/app` (`analysing.rs`, `chart.rs`, `panels.rs`) and `crates/geotiffy/src` (`stats.rs`, `profile.rs`), tests
  beside them, in `crates/core/tests/charts.rs`, `crates/geotiffy/tests/command_line.rs` and `crates/geotiffy/src/app/tests.rs`,
  results [below](#results-of-analysis-part-1).
- A new name (2026-12-14): "geotiffication" became "geotiffy" everywhere. Style files with the old mark still open: code and
  test in `crates/core/src/style_file.rs`. Details [below](#done-a-new-name).
- Convert, part 3 (2026-12-13): `merge`, `stack`, `fill` and `overviews`, the same in the window, and opening PNG, JPEG, ERDAS
  Imagine and ASCII grid files. Code in `crates/core/src` (`sheets.rs`, `gaps.rs`, `compute.rs`, `convert.rs`),
  `crates/gdal-src/build.rs`, `crates/geotiffy/src` (`convert.rs`, `overviews.rs`, `app/exporting.rs`), tests in
  `crates/core/tests` (`joining.rs`, `formats.rs`), `crates/geotiffy/tests/command_line.rs` and
  `crates/geotiffy/src/app/tests.rs`, results [below](#results-of-convert-part-3).
- Convert, part 2 (2026-12-13): the correction grids of eight countries in the program, and how accurate a conversion is in the
  Export panel, `convert` and `info`. Code in `crates/gdal-src` (`build.rs`, `downloads.rs`, `border.*`) and
  `crates/core/src/accuracy.rs`, tests in `crates/core/tests/datums.rs`, `crates/geotiffy/tests/command_line.rs` and
  `crates/geotiffy/src/app/tests.rs`, results [below](#results-of-convert-part-2).
- Convert, part 1 (2026-12-13): the Export panel, and `convert` with an area, polygons, coordinate system, pixel size, bands,
  kind of number, JPEG and LERC. Code in `crates/core/src` (`convert.rs`, `compute.rs`, `cut.rs`, `numbers.rs`,
  `translate.rs`), `crates/geotiffy/src/app/exporting.rs` and `crates/geotiffy/src/convert.rs`, tests beside them, in
  `crates/core/tests/exporting.rs` and in `crates/geotiffy/src/app/tests.rs`, results [below](#results-of-convert-part-1).
- Styling, part 3 (2026-12-13): finishing, styles kept as files, and the command `picture`. Code in `crates/core/src`
  (`finish.rs`, `style_file.rs`, `picture.rs`), `crates/geotiffy/src/app` (`styling.rs`, `saving.rs`) and
  `crates/geotiffy/src/picture.rs`, tests beside them, in `crates/core/tests/finishing.rs` and in
  `crates/geotiffy/tests/command_line.rs`, results [below](#results-of-styling-part-3).
- Styling, part 2 (2026-12-13): classes, unique values and relief. Code in `crates/core/src` (`classes.rs`, `relief.rs`,
  `ranges.rs`, `picture.rs`) and `crates/geotiffy/src/app` (`styling.rs`, `legend.rs`), tests beside them and in
  `crates/core/tests` (`classes.rs`, `relief.rs`), results [below](#results-of-styling-part-2).
- Styling, part 1 (2026-12-13): bands, colour ramps, palettes and ranges, the Style panel and the legend. Code in
  `crates/core/src` (`style.rs`, `ranges.rs`, `ramps.rs`, `picture.rs`) and `crates/geotiffy/src/app` (`styling.rs`,
  `legend.rs`), tests beside them and in `crates/core/tests/styling.rs`, results [below](#results-of-styling-part-1).
- Map view, part 2 (2026-12-13): the status bar, the values at a click, measuring, and saving the map as a picture. Code in
  `crates/core/src` (`identify.rs`, `ruler.rs`, `map_picture.rs`) and `crates/geotiffy/src/app`, tests beside them and
  in `crates/core/tests/map_tools.rs`, results [below](#results-of-part-2).
- Map view, part 1 (2026-12-13): several large rasters on one map, with layers, panels that float or dock, the 3D grid and
  automatic overviews. Code in `crates/core/src` (`map.rs`, `placed.rs`, `picture.rs`, `overviews.rs`) and
  `crates/geotiffy/src/app`, tests beside them and in `crates/core/tests`, results [below](#results-of-part-1).
- Core library and CLI (2026-12-12): `info`, `stats`, `validate` and `convert`, JSON output, and opening a file by its
  name alone. Code in `crates/core/src` and `crates/geotiffy/src`, tests in both `tests` folders, described in
  [docs/command-line.md](docs/command-line.md), results [below](#done-core-library-and-cli).
- Transparent pixels (2026-12-12): an opacity band or a mask in the file hides pixels, in the window and in `info`.
  Code in `crates/core/src/raster.rs` and `picture.rs`, tests in `crates/core/tests`.
- Proof of the stack (2026-12-12): one program, on Windows and Linux, that opens a GeoTIFF with nothing else installed.
  Code in `crates/`, tests in `crates/core/tests` and `crates/geotiffy/tests`, results
  [below](#done-proof-of-the-stack).
- Project setup and stack research (2026-12-12): this file, `CLAUDE.md`, `README.md`.

Each phase is planned with the user before it is built.

## Why this order

Read in the code on 2026-12-17. Two pieces carry the rest, and the order builds each before it is needed, so that nothing is built twice:

- **Vector data on the map.** Today a layer is a raster, a basemap or a missing file (`LayerData` in `crates/core/src/map.rs`). `zones`, `volume`,
  `edit` and `contours` read or write vector files already, but the map cannot show them. The numbered areas of a change map, the shore of a lake, streams,
  contours and surveyed points all need it.
- **Live layers:** rasters that are computed and have no file. The threads that draw (`reader.rs` in the app) open a file for each layer. "Surface minus
  surface" for the change map, and the depth of water, are such layers.

So comparing surveys is in two phases. Swipe and `compare` need neither piece, and come first. The change map comes after both.

## Planning: height systems

**Drafted on 2026-12-27** (branch `height-systems`); with the user's three decisions of the same day. All three parts are done and merged.

**What was found (2026-12-27)**

- **Published models:** PROJ's server (`cdn.proj.org`, its list `files.geojson`) has 191 height grids, 597 MB together. The newest of each country with one
  come to about 94 MB, of which the United States 29, Australia 19, Canada 14; most countries of Europe are under 1 MB each. The list gives a SHA-256 of
  each. Licences read: public domain (NGA, NOAA), CC BY 4.0 (Australia, Germany, Japan, Argentina, New Zealand), the open licences of Canada and
  France, BSD (Great Britain). The others are to be read when the list is made.
- **PROJ's server** is run for PROJ and hosted by the public dataset programme of AWS; its page invites other software to use it.
- **The world's EGM2008** (2.5', public domain) is 80.6 MB because it is stored as 32-bit numbers. Measured, rounded to steps of 5 mm (at most
  2.5 mm off) it is **19.2 MB** as a TIFF of 16-bit numbers, and 8.6 MB with a prediction and LZMA, which we would have to unpack ourselves. At 1 cm:
  14.9 and 7.1 MB. Thinned to 5' it would be off by up to 31 cm, so it is not thinned.
- **EGM96, which is inside today,** differs from EGM2008 by 0.54 m (root mean square, by area) and by up to 12 m; 29% of the world is within 0.1 m. It is good enough for
  a hint, not for converting a survey.
- **In the program:** `Crs::heights` names the height system of a file, and `geoid_height` reads EGM96. A file can be given another system only by one EPSG
  code, so not by one for the map and one for the heights. `web.rs` downloads tiles only, of at most 2 MB.

**Draft of the design**

- Pixels stay where they are: only heights change, by the model's height at each pixel, block by block, into a new file that names its height system.
- "From" is what the file names, and is asked for when it names none; "to" lists the systems that cover the area, the country's first.
- A model is never left out in silence, as PROJ does by itself: without it there is an error that names it.
- A national model is counted from its own datum (NAD83(2011) in the United States, over a metre from WGS 84 in places): the tool says so when the file's
  system is another one.
- A list built into the program holds each model's address, size, SHA-256 and credit. A download that does not match is refused.
- To check in part 1: that PROJ reads the 16-bit file with its scale, and a downloaded model from the program's own folder, on all systems.

**Parts:** 1. the engine: models, height systems, converting a surface; tests against PROJ. 2. `geotiffy` and Python. 3. The window, and the jobs that
compare heights.

**Decided by the user (2026-12-27)**

- **Models:** the world's EGM2008 is inside, packed. A country's model is downloaded once from PROJ's server when the user agrees to it, checked, and kept.
- **Two files that name different height systems:** "Check accuracy", "Compare two surveys" and "Check against points" warn, name both systems, and offer
  "Convert the heights". Nothing is converted before that is pressed, and the report says what was.
- **"Convert heights"** works on surfaces, and on layers of points with their height in the shape or in a column.

**Progress of part 1, the engine** (branch `height-systems`)

- **Built:** `heights.rs` in the core: `HeightModel` (the list), `ModelFolder` (downloads, kept only when they are the published file), `HeightsFrom`,
  `Raster::convert_heights`, `Features::convert_heights` (`features/recounting.rs`) and `SurveyedPoints::recounted`, which a check can use without
  writing a file. `geoid_height`, behind the hint of "Check against points", now goes by EGM2008.
- **The models are read by the engine, not by PROJ,** which is built so that no file can name a grid on disk. `cargo xtask fetch` packs the two of the
  world to 12.3 MB (EGM2008) and 0.7 MB (EGM96, 2.7 before), at most 2.5 mm off, and compares every number with the published file.
- **The list** (`heights/models.txt`, written by `heights/list_models.py`) has 54 national files, 124 MB in all. Left out: Cyprus, whose file names
  Latvian heights on the server, and Hawaii, which has no height system in PROJ's database.
- **Checked once** with all 54 files: 2,733 heights at 40 places each are within 1 mm of PROJ's. At 7 places on the edge of a model only PROJ gives a value.
- **To mind for part 3:** the boxes of countries overlap (Canada's reaches down to 38 degrees north), so the window must not guess the country there: it
  prefers the model whose system is the file's, and otherwise shows the list with its areas. And before a download it says that PROJ's server learns
  which model was asked for.
- **Tests:** `heights/tests.rs` and `core/tests/heights.rs`, each seen failing on a deliberate break. The full suite passes on Windows (1868).

**Progress of part 2, the command line and Python** (same branch): `geotiffy heights` (`crates/geotiffy/src/heights.rs`) and `convert_heights` of rasters
and layers with `height_models` (`crates/python/src/heights.rs`, `_heights.py`). `HeightsFrom::asked` and `way` in the engine take the names for both:
`ellipsoid`, a model, or an EPSG code. A download needs `--download` or `download=True`. Found on the way: a Shapefile and GeoJSON lose what heights
count from, which saving now says. All tests pass on Linux too (1870, and 280 of Python).

**Progress of part 3, the window and the jobs** (same branch), built:

- **The tool "Convert heights"** of the panel "Analyse" (`app/heights.rs`), for rasters and for layers of points, lines and polygons. "Convert to:" starts empty,
  and each model in the lists has its area, so no country is guessed. A model to download is named with its size and server first, and the button then
  says so. "They count from:" follows the file, but for a column, of which nothing says it.
- **`HeightMismatch`** in the engine compares two files, only when both name their heights. "Check accuracy" and "Compare two surveys" do not go past
  it until the user presses "Convert the heights" or "Leave them as they are"; "Check against points" and "Cut and fill" warn and offer the same.
- A check converts the points in memory. For two surveys a copy of the later one is written, as "Line them up" does, and becomes the later one.
- **Reports** say what was converted, or that the two do not match. That of a change reads it from the record of how the file was made. `sample` and
  `change` give a note. The hint of a shift by the height of the sea leads to the tool.
- **Tests:** `app/tests/heights.rs`, three more in `core/tests/heights.rs`, and one place in `every_stop.rs`, each seen failing on a deliberate break.
- **Found in the real window:** a file with heights above the ellipsoid looked like one that says nothing of its heights, in the list of layers, "About this
  file", `info` and `compare`. `Crs::text` in the engine now names them, for all of these.

## Planning: more formats

Drafted 2026-12-26, on branch `more-formats`. The feature list gives it: JPEG 2000, WebP and JPEG XL, saving as other formats, map tiles
(XYZ folders, MBTiles), XYZ text, RGB and palette, black or white borders, and pansharpening.

### What the code has today (read 2026-12-26)

- **Opened:** GeoTIFF, PNG, JPEG, ERDAS Imagine, ASCII grid (`FORMATS` in `raster.rs`), rasters of a GeoPackage, pictures of a KML or KMZ.
  A GeoTIFF with WebP or JPEG XL inside, and a GeoPackage with WebP tiles, are refused with a message that names the codec.
- **Written:** GeoTIFF only (`Store` in `convert.rs`), read back and compared. "Save picture" and `picture` write a PNG of the map.
- **Computed while read:** `live.rs` makes virtual rasters whose blocks a function of ours fills, with a level for each overview.
- **Map tiles:** the arithmetic of web map tiles is in `basemap.rs`, and `draw_map` draws every kind of layer for any area.

### Libraries, checked at their sources on 2026-12-26

| Library | State | Security | Verdict |
|---|---|---|---|
| libwebp 1.6.0 (BSD-3-Clause, Google) | Released 2025-07-08, commits this week, 6 open issues | Last CVE listed: 2023-09 | **Take it.** GDAL uses it for WebP in GeoTIFF, GeoPackage and MBTiles |
| OpenJPEG 2.5.4 (BSD-2-Clause) | Its README says since 2026-07-07: "should be considered unmaintained". Last release 2025-09-20 | A heap overflow while decoding is fixed only in its repository (2026-02-10), and the CVEs of 2026 name 2.5.4 | **No:** it would be someone else's debt, reading untrusted files |
| `hayro-jpeg2000` 0.6.0 (MIT or Apache-2.0), decodes only | 2026-12-07, a release every month or two, effectively one maintainer; already in our tests through `hayro` | Unsafe code forbidden but for its SIMD library. Open: no limit on memory (#1549), small files that take long or gigabytes (#2207) | Take it for JPEG 2000, with limits of ours before it |
| libjxl 0.13.0 (BSD-3-Clause) | 2026-11-11, active. Brings highway, brotli and a colour library | Six CVEs or fuzzing finds listed since 2026-04 | No |
| `jxl` 0.8.0 (BSD-3-Clause), decodes only | 2026-10-19, by the JPEG XL project; its README says Chrome and Firefox use it | Memory-safe but for reviewed SIMD; has a limit on samples | **Take it:** its trial passed (below) |

Others: Grok, the other free JPEG 2000 library GDAL can use, is AGPL, which does not fit our licence (from memory, not looked up again).

### Trial: one tile of a JPEG 2000 file at a time (2026-12-26, code deleted)

`hayro-jpeg2000` decodes whole images only (#1559 asks for regions). A tile is independent of the others, so it can be handed over as an
image of its own: the main header with the size, origin and tile origin in SIZ set to those of the tile (TLM and PLM left out), then the
parts of that tile with their number set to 0. Compared with OpenJPEG in GDAL 3.12.2 on synthetic files:

- Lossless, 16 bits and RGB of 8 bits: every pixel the same. Lossy: 1 apart at most, in 1% of the pixels.
- Reduced 2 and 4 times: every pixel the same, once values are cut off at the range of the numbers, which the decoder leaves to us.
- 10980 x 10980 pixels of 16 bits in tiles of 1024 (the size of a Sentinel-2 scene): 1.1 s with 8 threads, at most 84 ms for a tile
  (OpenJPEG 0.6 s).
- To mind: the reduced size asked for has to be rounded down, or a narrow tile comes out twice as large.

### Trial: JPEG XL with `jxl` 0.8.0 (2026-12-26, code deleted)

Compared with libjxl 0.13.0 on synthetic files:

- Lossless: every pixel the same. Lossy: whole numbers at most 1 apart, floats at most 0.002 on values of about 780.
- 48 megapixels in 0.13 to 0.22 s with 8 threads, 0.6 to 1.0 s with one.
- 8,542 damaged files: no panic, the slowest took 49 ms.

### Design

- **WebP** through GDAL and libwebp, built as libpng is (`downloads.rs`): opens `.webp`, GeoTIFFs and GeoPackages with WebP inside, and
  becomes a compression beside JPEG, for photographs with 3 or 4 bands of 8 bits. Unlike JPEG it keeps an opacity band, and can be lossless.
- **Blocks decoded by Rust** (`crates/core/src/decoded.rs`): GDAL reads a TIFF without compression that is not on the disk, through a
  file handler of ours (`/vsigeotiffy/`), and its tiles are decoded when they are asked for. The levels of a JPEG 2000 file are its
  overviews, so nothing is written beside it. The same way serves JPEG XL, and GeoTIFFs with it inside. (Planned at first as a virtual
  raster as in `live.rs`: GDAL does not tell a function of ours how much a read is reduced, and masks, palettes and files beside the
  picture would have been ours to do.)
  - Its place: GeoJP2 (a small GeoTIFF in a box, which GDAL reads for us), GMLJP2, or a world file (`.j2w`).
  - Untrusted: sizes, bands, layers, tile parts and changes of progression are bounded before the decoder sees them; a tile that takes
    too long is stopped through its cancel handle and is an error.
  - **Limit:** a file without tiles is one block, so it is refused at full size from 1 GB decoded on (as blocks of a GeoTIFF are): about
    9,400 x 9,400 pixels in RGB. Lifted when the decoder can read regions.
  - Only read: nothing here writes JPEG 2000 or JPEG XL.
- **Save as other formats:** the ending of the name chooses, in `convert`, `merge` and the other commands that make a raster, in Python and in
  the panel "Export" ("Format:"). PNG (8 or 16 bits), JPEG, WebP, ERDAS Imagine, ASCII grid, GeoPackage and XYZ text. What a format
  cannot hold (heights in a JPEG, several bands in an ASCII grid) is refused before the work, and says what would fit. PNG, JPEG and WebP
  get a world file, and their coordinate system in GDAL's `.aux.xml` (a `.prj` could take that of a Shapefile with the same name). Each is read back and compared, within a tolerance where the format loses detail.
- **XYZ text:** written by rows, with the choice of separator, a header and pixels without data. Read as a raster when its points lie on a
  grid; otherwise "Points from a table" stays the way.
- **Map tiles:** one maker, two results: a folder `{z}/{x}/{y}` with a small page that lists the area and levels (`tilejson`), or one MBTiles
  file. PNG, JPEG or WebP, 256 or 512 pixels, from a coarsest to a finest level (at first those that suit the pixels). Drawn by `draw_map` in
  Web Mercator, with labels drawn over areas larger than a tile so that they do not break at its edges. The number of tiles and an
  estimate of the size are shown first; at most 1 million.
  - **Basemaps are never in them:** OpenStreetMap forbids bulk downloading and offline use of its tiles (its policy, read 2026-12-26).
- **MBTiles are opened too,** as rasters that are only read. GDAL's reader needs its reader of vector tiles built in; those are refused.
- **Conversions,** in "Export" and as options of `convert`: palette to RGB; RGB to a palette of at most 256 colours; black or white borders
  become no data or opacity (within a tolerance, only from the edges inwards); pansharpening with a finer grey band.
- **3D:** nothing new to build. Each format is a raster like any other, so it can be draped or be the ground.

### Parts

1. WebP: libwebp built in, reading and the compression. Measured: what the program grows by.
2. JPEG 2000 (and JPEG XL): the blocks decoded by Rust.
3. Saving as other formats, XYZ text, and the further formats that need no library.
4. Map tiles, and opening MBTiles.
5. The conversions. Moved to after the release (the user, 2026-12-26), since none of [the six jobs](#the-six-jobs) needs them.

### Decisions

By the user, 2026-12-26:

1. **JPEG 2000:** the Rust decoder, read only.
2. **JPEG XL:** read only, with the Rust decoder of the JPEG XL project, both `.jxl` and GeoTIFFs with it inside. Back to the user if its trial fails.
3. **Map tiles:** made from the map as shown, with vectors and labels, without basemaps.
4. **Further formats to open:** SRTM heights (`.hgt`) and XYZ text on a grid. Not DTED or Surfer grids.

### Progress

- **Part 1, WebP: done, 2026-12-26** (branch `more-formats`): 1663 tests pass there, 1660 on Linux; Python and the
  real window passed too. The program grew by 0.8 MB, from 94.2 to 95.0 MB.
  - libwebp 1.6.0 is built in (`downloads.rs`, `build_webp` in `crates/gdal-src/build.rs`). `.webp`, and GeoTIFFs and GeoPackages with WebP inside, open.
  - `Compression::Webp` in `convert.rs`, with a level or lossless: "WebP, loses detail" and "WebP, lossless" in the forms, `webp` and
    `webp-lossless` in the command line and Python. Edits of a lossy file change only the blocks they touch, a lossless one stays lossless.
  - Tests: `formats.rs`, `exporting.rs`, `editing/saving.rs`, `geopackages.rs` in `crates/core/tests`, the program's `command_line.rs` and
    `app/tests`, and Python's `test_editing.py` and `test_tools.py`.
- **Part 2, JPEG 2000 and JPEG XL: done, 2026-12-26.** The real window shows both kinds.
  - 22 synthetic files compared with OpenJPEG and libjxl: the lossless ones the same (signed, 12 bits, 6 bands, odd tiles, big-endian,
    strips, separate planes), the lossy one at most 1 apart; places, coordinate systems and smaller levels the same.
  - 10980 x 10980 pixels of 16 bits: opened in 0.02 s, a small view in 0.18 s, read whole in 1.8 s (OpenJPEG 1.1 s with all threads,
    12.2 s with one). Read in order, the next tiles are decoded ahead on all processors.
  - A file without tiles is refused from 1 GB decoded on, as planned.
  - On Windows 1679 tests pass, and 261 of Python; on Linux 1676 and 273. The program grew by 3.5 MB, from 95.0 to 98.5 MB.
  - Tests: `decoded.rs`, `live.rs` and `editing/saving.rs` in `crates/core/tests`, the program's `command_line.rs`, Python's
    `test_reading.py` and `test_forked.py`. The files they read are made by `crates/core/tests/data/decoded/make.py`.
- **Part 3, saving as other formats, XYZ text and `.hgt`: done, 2026-12-26.** The real window shows it.
  - Reading is built: XYZ text on a grid (`decoded/xyz.rs`) and SRTM heights (`decoded/srtm.rs`). On 4 synthetic files of 4 million points the
    pixels are those of GDAL's reader; opening one takes 0.5 s (GDAL 5.4 s).
  - Writing is built: `formats.rs` in the core gives finished pixels to PNG, JPEG, WebP, ERDAS Imagine, ASCII grid, GeoPackage or XYZ text,
    reads the file back and compares it. Every tool that makes a raster and "Save as" of edits use it, but for water, view and flow, whose
    files stay GeoTIFFs. In the window ("Format:"), the commands (`docs/command-line.md`, "Other kinds of file") and Python.
  - Tests: `other_formats.rs`, `decoded.rs`, `lineup.rs` and `editing/saving.rs` in `crates/core/tests`, the program's `command_line.rs` and
    `app/tests/exporting.rs`, and Python's `test_writing.py`.
  - 36 million pixels take 2 s as JPEG or Imagine, 4 s as a GeoPackage of heights, 17 s as PNG, 27 s as WebP, 16 s as an ASCII grid and 27 s
    as XYZ text (1.1 GB), each read back.
  - On Windows 1709 tests pass, and 262 of Python; on Linux 1706 and 274. The program is 99.0 MB, 0.4 MB more.
- Part 4, map tiles, and opening MBTiles ([its plan](#plan-of-part-4-map-tiles-and-opening-mbtiles-2026-12-26)). Done and merged on
  2026-12-27 ([results](#results-of-part-4-map-tiles-and-mbtiles)), which ends the phase.

### Plan of part 4: map tiles, and opening MBTiles (2026-12-26)

Read for it: `map_picture.rs`, `labels.rs`, `project.rs`, `basemap.rs`, `new_file.rs`, and the MBTiles reader of GDAL 3.13.4. It needs no new
library and no decision.

**What the code showed, and what follows from it**

- **Colours:** a style whose range is "of the view" finds it from the area drawn (`find_ranges`). Drawn tile by tile, each tile would get colours of its own. So
  the ranges are found once, for the whole map, and used at every level.
- **Labels are cut at the edge of a picture:** `is_in_picture` only asks whether a label touches it. Drawing larger areas makes this rarer but does not end it. So a level
  is labelled in regions of at most 16,384 x 16,384 pixels, one after the other: a label that reaches from one region into the next is drawn in both and keeps
  its place there, and none may reach back into a region that is finished. A survey of 800 m at 5 cm is one region.
- **At most 2,000 labels are placed in a picture** (`MOST`). That is meant for a screen, so for a region it grows with the area.
- **Scales of layers:** the scale of a level is worked out once, at the middle of the map. Otherwise a layer could be there in one region and not in the next.
- **GDAL's writer of MBTiles does not fit:** it takes one raster and shrinks it for the coarser levels, so lines and labels would shrink too. The
  file is a small SQLite database, so its tables are written by us, through GDAL's SQLite driver, which is built in.

**The maker** (`crates/core/src/map_tiles.rs`), for a project or one file:

1. The map is placed in Web Mercator (EPSG:3857). A map without a coordinate system is refused. Basemaps are left out, and the result says so. So
   are decorations: a scale bar or title would be repeated or cut.
2. Levels: the finest is the one whose pixels are closest to those of the finest raster, the coarsest the one where the map fits in one tile. At most
   level 22, which is as far as GDAL reads. Maps of vectors only start with a finest level of 18.
3. The number of tiles is counted, and refused above 1 million. The size is estimated from a few tiles that are really drawn, and is called an estimate.
4. Each level is drawn in rows of tiles, at most 16,384 pixels wide, and cut up. Drawing uses one thread, as now; packing the tiles uses all (`join_all`).
   Tiles with nothing in them are not written.
5. **256 or 512 pixels:** a tile of 512 covers the same ground twice as finely, with lines and letters twice as large, for screens of high density.
6. **PNG** (at first), **JPEG** (white where the map is see-through) or **WebP**, the last two with `--quality`.
7. Read back: the count for each level, and that every tile opens with its size, before the result gets its name.

**The results**

- **A folder** `{z}/{x}/{y}.png` with `tiles.json` (TileJSON: area, levels, name), rows counted from the north. It is written beside the target and renamed when
  complete. **An existing folder with anything in it is refused, also with `--overwrite`:** replacing it could delete files that are not ours.
- **One `.mbtiles` file,** rows counted from the south as its specification asks, through `new_file.rs` like every other file.

**Where:** `geotiffy tiles <file or project> <result>` with `--levels 14-21`, `--format`, `--tile-size`, `--quality`, `--theme`; Python `save_tiles` of a project and a
raster; in the window "Save map tiles" below "Save picture" in the menu "File", with the count and estimate above the button. Edits that are not saved are
not in the tiles, since a project names its files as they are on the disk: the form names those layers, with `lacking_edits`, as "Layouts" does.

**Opening `.mbtiles`:** GDAL's driver is switched on, which needs its driver for vector tiles (`OGR_ENABLE_DRIVER_MVT`) built too. That one is never offered a
file. The result is a raster of four bands with its levels as overviews, only read. A file of vector tiles gets a message of ours, since GDAL gives none.

**Order:** opening first (small, and it then reads what the maker writes), the maker with the command line, Python, the window, documents. Measured: what the
program grows by, and the time and size for 36 million pixels in each format.

**What can go wrong (each gets a test)**

- Tiles put together again are the picture of the whole level, within a tolerance; so are the colours of a style whose range is of the view.
- A label across two regions is whole (with small regions, set in the test).
- Rows: a mark in the north of the map is in the north of both results; GDAL places the MBTiles where the map is.
- Stopped halfway or a full disk: nothing under the final name, no folder left.
- A folder with a file of the user's is left as it was.
- A damaged `.mbtiles`: tiles of another size than the first, levels above 22, no tiles, a tile that claims to be huge. A message, no crash and no large allocation.
- A basemap in the map: no tile of it in the result, and nothing is downloaded.

### Results of part 4: map tiles and MBTiles

Code: `crates/core/src/map_tiles.rs` (the maker), `mbtiles.rs`, `database.rs` (SQLite), `labels.rs`, `new_file.rs` (`NewFolder`); `crates/geotiffy/src/tiles.rs`,
`drawn.rs` (the file a command draws, shared with `picture`) and `app/map_tiles.rs`. Tests: `crates/core/tests/map_tiles.rs`, `app/tests/map_tiles.rs`, `command_line.rs`.

Built differently from the plan:

- **Labels** are placed once for a whole level, not in regions: what is taken is kept in blocks that exist only where a label is. At most 2,000 labels for each 4
  million pixels, and 200,000 in all. A label that reaches past the map adds a tile there, so the count that is foretold is "about".
- **The file is written with SQLite directly** (`libsqlite3-sys`, which GDAL and PROJ already link to), not through GDAL's driver.
- **Drawing goes in pieces** of at most 4 million pixels of a row of tiles.
- **The panel is a job beside the map,** opened by "Save map tiles", as the interface has had them since its review.
- **Found on the way:** GDAL took a damaged tile of an MBTiles or GeoPackage raster for an empty one when another was read after it. `repair_readers` in
  `build.rs` changes that: check after an update of GDAL whether it is still needed.

Measured on Windows, 2026-12-27, with a synthetic picture of 6000 x 6000 pixels of 5 cm with overviews, levels 16 to 22, 1498 tiles, each read back:

| Tiles | Time | Size |
|---|---|---|
| WebP | 10 s | 14.0 MB |
| JPEG of 512 pixels (409 tiles) | 6 s | 16.2 MB |
| JPEG | 5 s | 16.5 MB |
| PNG, one file or a folder | 6 to 7 s | 134.9 MB |

- The program is 100.0 MB, about 0.6 MB more for this part.
- On Windows 1848 tests pass (one, a list of kinds that MBTiles was missing from, after its correction), and 264 of Python; on Linux 1844 and 276. Each new
  test of the engine was seen to fail when what it checks was broken. The real window made both results and opened the file (`tiles.ps1` of the skill `check-window`).

## Planning: maps for print

Drafted 2026-12-25, on branch `maps-for-print`. The feature list gives it "Scale bar, north arrow, grid and title" and "Print layouts"
(a page designer with legends and PDF output), with "A 3D view on a page"; the user added pictures of the 3D view from the command line
and Python (2026-12-20).

### What the code has today (read 2026-12-25)

- **Pictures:** `map_picture::draw_map` draws rasters, basemaps, vector layers and their labels into RGBA pixels, in strips of 4 million
  pixels, at most 100 million in all. Text is written by `text.rs` (Ubuntu Light, the window's font, its outlines filled by `ink.rs`).
- **Labels in the window** are a picture the core draws for the view at the pixels of the screen, which the window shows
  (`app/labels.rs`): the way to draw anything that must look the same on the screen and in a picture.
- **Legend:** only in the window, with egui (`app/legend.rs`). The core has `feature_colours::Legend` for vector styles only.
- **3D:** the renderer is in the app (`app/scene3d/`), on wgpu 30.0.2 through eframe's `egui_wgpu::RenderState`. The tests draw it with
  no window, on software adapters (WARP on Windows, Mesa in the el9 container). `picture --bookmark` draws a bookmark seen from above,
  also one kept in 3D.
- **Pages:** the page "Settings" takes the place of the map while it is open (`app/settings_page.rs`).
- **No PDF writer.** The stockpile report (`report.rs`) writes HTML with PNG pictures and SVG charts inside.
- **Projects** are of version 7 (views, themes, groups, bookmarks).

### Design

- **Drawn by the core, once.** Every decoration, legend and page is placed and drawn by the core. The window shows what the core
  draws, as it does labels, so the screen, `picture`, `print` and Python give the same result.
- **Decorations on the map**, as QGIS's: a scale bar, a north arrow, a grid with its coordinates at the edges, a title and a line of
  small text (author, date, source). They are kept per map and shown in every 2D view, in "Save picture", and by `picture` of a project.
  - Scale bar: metres and kilometres, feet and miles, or nautical miles; a length rounded to 1, 2 or 5 times a power of ten; its
    corner. On a map without a coordinate system it measures in map units and says so.
  - North arrow: true north, worked out at the middle of the view (geographiclib, as bearings), or grid north; its corner. On a
    map without a coordinate system it points up, and its tooltip says why.
  - Grid: in the map's system, in degrees, or another EPSG code. Its spacing follows the zoom (1, 2 or 5 times a power of ten, as
    contour lines do) or is typed; lines or crosses; degrees as decimals or as degrees, minutes and seconds. In another system
    than the map's, the lines bend: each is drawn through enough points to stay within a pixel.
  - The 3D view keeps its compass and shows no other decoration: a scale bar means nothing in perspective. A grid draped over the
    ground is for later.
- **Legends** move to the core: what `app/legend.rs` shows today (bands, ramps, classes, unique values, vector styles) becomes a list of
  entries that the window, pictures and pages draw alike.
- **3D outside the window:** the renderer moves out of the app into a crate of its own (`crates/scene`), on wgpu directly (the same
  pinned version), which the window, the command line and Python share. The window gives it eframe's device; the others ask wgpu for
  one, a software one included. With none (a Linux server without Mesa), it fails with a message that names the package to install;
  2D pictures and PDFs without a 3D item still work (the user's decision). `picture` of a project draws a bookmark kept in 3D with its camera, and `--view 1` or `--view 2` draws a
  view as the project keeps it, 2D or 3D. A picture larger than the card takes is drawn in tiles, each with its own part of the camera's
  frustum, so the joins do not show. To measure: how much larger the Python package becomes.
- **Print layouts**, kept in the project (version 8), each under a name, at most 100.
  - **Page:** A5 to A0, Letter, Legal, Tabloid, or a size of one's own; portrait or landscape; a margin. Sizes in millimetres.
  - **Items,** each a rectangle on the page with an optional frame and background:
    - **Map:** a view of the map with its theme, the place of a bookmark, or a place of its own; a scale typed (1:N) or fitted to the
      place; 2D or 3D (with a camera); a grid on its frame with coordinates on its edges, with the decoration grid's settings.
    - **Legend** of the layers a map item shows: a title, columns, and layers left out.
    - **Scale bar** and **north arrow**, each of a map item.
    - **Text**, with fields filled in when printed: `{date}`, `{project}`, and `{scale}` and `{crs}` of a map item.
    - **Picture** from a PNG or JPEG file (a logo), kept by its path as layers are.
  - **The designer,** a page that takes the place of the map, as "Settings" does (the user's decision): a list of layouts (add, duplicate, rename, delete), the page in the middle with items moved and
    resized by handles that snap to the margins and to other items' edges, the settings of the item chosen beside it, and a bar with
    "Add:" (Map, Legend, Scale bar, North arrow, Text, Picture), "Export", and the way back to the map. Ctrl+Z undoes changes to the page.
  - **Output:** PDF and PNG. Rasters, basemaps and 3D views are pictures at the resolution chosen (300 dots per inch at first, 72 to
    600). The layout's own items are lines and text: frames, scale bars, north arrows, legends, grids and their coordinates, texts.
    Vector layers inside a map item are lines and shapes too (the user's decision), so the core places each feature, symbol and label
    once and then either fills pixels or writes PDF paths: the drawing of vector styles and labels is split into those two steps in
    part 5, with a test that the two agree pixel for pixel within a tolerance written in it. Text is written with the built-in font inside the PDF (360 KB, whole), so it can be
    searched and copied. A map item larger than the 100-million-pixel bound goes into the PDF as several pictures side by side; a PNG
    that large is refused, with the largest resolution that fits.
  - **PDF writer:** `pdf-writer` (typst's: 0.16.0 of 2026-12-14, MIT or Apache-2.0, 12.7 million downloads, no RustSec advisory,
    no maintenance notice; it needs `bitflags`, `itoa`, `memchr` and `ryu`, of which only `ryu` is new to the build). It only writes
    PDF objects; the pages are ours. Weighed against: `krilla` (0.8.2 of 2026-06-04, higher level, but it brings a second skrifa (0.42
    beside our 0.49), a font subsetter and more), `printpdf` (0.14.0 of 2026-12-19, MIT and BSD-3-Clause, brings lopdf, allsorts and
    more), and a writer of our own (the object, cross-reference and font tables that pdf-writer already writes, for nothing gained).
    Read from crates.io, GitHub and RustSec on 2026-12-25.
  - **Command line:** `geotiffy print project.geotiffy --layout NAME out.pdf` (or `.png`), with `--dpi`. **Python:** `project.layouts`, a
    class for the page and for each kind of item (as `Bookmark`), and `project.print(layout, path, dpi=)`.
- **Atlas** (the user's decision: the last part of this phase): one page per feature of a vector layer, the map item following each feature, and text fields taking its
  columns (`{feature.name}`); one PDF of all the pages, or one file per feature.

### Decided by the user, 2026-12-25

- **The designer is a page in the window,** in the place of the map, as "Settings" is (not a window of its own).
- **Vector layers go into a PDF as lines and shapes,** not as pixels.
- **An atlas is part of this phase,** as its last part.
- **3D pictures without a graphics adapter fail with a message naming Mesa,** rather than with a software renderer of our own.

### Parts (proposed order)

1. **Decorations** on the map: the panel "Decorations" (opened by a button on the toolbar, after "Whole map"), drawn by the core, kept in
   projects (version 8), in "Save picture", `picture` (`--scale-bar`, `--north-arrow`, `--grid`, `--title` for a file) and Python.
2. **3D outside the window:** the renderer in `crates/scene`, `picture --view` and bookmarks with their camera, Python's
   `picture(view=)`. Every existing 3D test passes unchanged first.
3. **Legends in the core,** drawn by the window from the core's entries (the window looks as before), and the layout model: pages,
   items, the file format, `geotiffy print` to PNG, Python.
4. **The designer** in the window.
5. **PDF**, from the designer, `print` and Python.
6. **Atlas.**

### What can go wrong (each gets a test)

- A map without a coordinate system (scale bar in map units, north up); a grid in degrees over a pole or across the date line; a grid
  in a system that does not reach the whole view; a spacing that would draw millions of lines (bounded).
- A layout whose map item names a view, theme or bookmark that was removed; a picture item whose file is missing; a page with no items.
- A 3D map item with its heights layer missing; no graphics adapter (the message names Mesa); a picture larger than the card's largest texture.
- A PDF of a page larger than the pixel bound; text with letters the font lacks; names with characters PDF must escape.
- A project of version 7 opens as before.

### Plan of part 1: decorations (2026-12-25)

- **The core places, each output draws.** `crates/core/src/decorations.rs`: `Decorations` (scale bar, north arrow, grid, title, note,
  each optional) gives for a view (its area, the map's system, its size in points) a `Sketch`: lines, convex fills and texts in points
  from the top left, with notes. The core prints a sketch into a picture (`ink.rs`, `text.rs`, in strips, as labels are); the window
  draws the same sketch with egui's painter each frame, which costs nothing while the map moves (a picture of the whole window would
  be drawn and sent to the card at every frame). Part 5 writes the same sketch as PDF paths. Texts stand on boxes, not on halos, so
  that egui's letters and ours need not match to the pixel.
- **Sizes are in points;** a picture from the window counts its pixels per point, one from `picture` or Python one pixel a point, as
  labels do.
- **Scale bar:** its length on the ground across 100 points at the middle of the view, on the ellipsoid (`Ruler`); a length of 1, 2 or
  5 times a power of ten that is at most a fifth of the view (kilometres from 1000 m, miles from 5280 ft, nautical miles always), in four
  parts, black and white. Without a coordinate system in map units, and the panel says so.
- **North arrow:** true north is the bearing of "up" at the middle of the view (`Ruler::bearing`), turned back; grid north points up.
  Without a coordinate system it points up.
- **Grid:** in the map's system, the lines are straight. In another system (degrees, or an EPSG code), the view's edges and inside
  are converted to find its range (with the poles, and longitudes across the date line unwrapped), and each line is converted point by
  point, halved where its middle leaves the straight piece by more than half a point; where a point cannot be converted the line
  breaks. Spacing: typed, or 1, 2 or 5 times a power of ten (in degrees also 15 and 30 seconds and minutes, 15, 30 and 45 degrees) near
  100 points apart; lines are never closer than 6 points, and a typed spacing that would be is coarsened, with a note. Coordinates on
  boxes inside the left and bottom edges, one leaving out another it would cover; degrees as decimals or degrees, minutes and seconds,
  with N, S, E and W.
- **Places:** top left, top, top right, bottom left, bottom, bottom right; items in one place are stacked. At first: title top, north
  arrow top right, scale bar bottom left, note bottom left above it.
- **Window:** the panel "Decorations" (a button "Decorations" on the toolbar after "Whole map"), every 2D view, "Save picture"; kept in
  projects (version 8, `decorations`); a change counts as a change of the project, a new map has none.
- **`picture`:** a project's decorations are drawn; `--scale-bar [UNITS]`, `--north-arrow [true|grid]`, `--grid [map|degrees|EPSG]`,
  `--grid-spacing`, `--title TEXT` and `--note TEXT` add or replace them, for a project or a file.
- **Python:** `geotiffy.Decorations`, `ScaleBar`, `NorthArrow`, `Grid`, `Caption`; `project.decorations` and
  `Project(..., decorations=)`.

Progress (on `maps-for-print`):
- **Built and tested, 2026-12-25: the engine.** `crates/core/src/decorations.rs`, kept in `Arranged::decorations` and drawn by
  `Project::draw`; tests in `crates/core/tests/decorations.rs` (scale bar against UTM's scale on its middle meridian, the north arrow
  against PROJ's meridian convergence at 6 degrees east, grids in the map's system, in degrees over UTM, across the date line and around
  the pole, coarsened spacing, stacking, pictures, the file) and `projects.rs`. Each was seen to fail with the code broken. Found on the
  way: PROJ gives numbers for UTM 92 degrees from its middle, so a grid keeps to the area of use of its system; and a clipped piece
  ended a rounding away from where the next began, which split lines.
- **Built and tested, 2026-12-25: `picture`'s options** (`--scale-bar`, `--north-arrow`, `--grid`, `--grid-spacing`, `--title`, `--note`,
  each replacing what a project keeps; `crates/geotiffy/src/picture.rs`, test in `crates/geotiffy/tests/command_line.rs`).
- **Built and tested, 2026-12-25: the window.** The panel "Decorations" (toolbar button after "Whole map", `app/decorating.rs`), drawn
  in each flat view with egui's painter from the engine's sketch, which a kept `Decorator` makes again only when something changes (a
  sketch made anew took 5.5 ms over UTM with a grid in degrees, a kept one 2.1 ms). Projects keep them, "Save picture" shows them and
  says what could not be drawn. A typed grid spacing goes back to automatic when the grid's system changes. Tests in
  `app/tests/decorations.rs`, each seen to fail with its code broken. Docs: `docs/command-line.md`, CHANGELOG, README.
- **Built and tested, 2026-12-25: Python.** `geotiffy.Decorations`, `ScaleBar`, `NorthArrow`, `MapGrid` (since `geotiffy.Grid` is
  taken) and `Caption` (`crates/python/geotiffy/_decorations.py`), handed to the engine as JSON (`Decorations::from_json`, which checks
  them as a project's are); `Project(decorations=)` and `project.decorations`; test in `test_maps.py`, example in `docs/python.md`.
- **Seen in the real window, 2026-12-25** (`decorations.ps1` of `check-window`, new). It showed the toolbar over the title and north
  arrow, and the scale bar's text over a grid label: `Decorator::sketch_in` now places the items in the room the window leaves below its
  toolbar, and the grid leaves out labels under the items and under what covers the view around the room.
- **Part 1 is done and merged, 2026-12-25.** The real window showed the N of the north arrow half outside its disc too: the disc now
  reaches past the letter however the arrow turns. Seen again in the real window (`decorations.ps1`, `check-windows.ps1`,
  `press-buttons.ps1`). Full suites passed on Windows (1578, Python 247) and in el9 (1575, Python 255); clippy, fmt, deny, ruff and mypy
  are clean.

### Plan of part 2: 3D outside the window (2026-12-25)

What the code has (read 2026-12-25): `app/scene3d/gpu.rs` (the `Renderer`, on wgpu 30.0.2) uses only wgpu and the core; `Scene` in
`app/scene3d/mod.rs` chooses tiles (`tiles_in_sight` of the core, with coarser tiles standing in while finer ones come) and makes the
renderer's frame, mixed with egui input and painting; the reader threads (`app/reader.rs`) draw each layer's picture of a tile at 512
pixels and read its 64-cell heights; vectors at their heights come from `PlacedFeatures::shapes_3d_within`; labels in 3D are placed and
drawn with egui (`show_labels`), so "Save picture" in 3D has none. `picture --bookmark` ignores a bookmark's camera. A project keeps
`ProjectScene` (heights layer, camera, exaggeration, light) for each view; the background is a setting of the window, not of the project.

- **`crates/scene`** (new): `gpu.rs` and its shaders moved as they are, and the part of `Scene` without egui: following the layers,
  choosing tiles, taking drawn tiles and made shapes, and making a frame (`Scene::frame(size, backdrop)`, out of `Scene::show`). The
  window keeps input, the compass, the `Paint` callback and its jobs, and `app::scene3d` re-exports what its tests name. wgpu stays
  pinned to eframe's version. First step: every existing 3D test passes unchanged.
- **The core draws a tile as the reader does** (`Project`'s layer opening shared by `draw` and a new tile drawing: raster with its
  shading and contours, vectors leaving out what is lifted, basemaps), so the reader threads and pictures make the same tiles. A test
  checks the two agree.
- **Labels in 3D placed in `crates/scene`** (nearest first, hidden behind the ground, no overlaps, at most 200), drawn by the window with
  egui as now and printed by the core into pictures, so "Save picture" in 3D gets them too. The compass stays a control of the window.
- **`scene::picture`**: asks wgpu for an adapter (a software one too); with none, an error naming Mesa (the user's decision). Reads every
  tile in sight before one render, then reads the texture back. A picture larger than the adapter's largest texture (or its largest
  buffer) is drawn in tiles, each with its own part of the camera's frustum. The sky is see-through, as a 2D picture is around the map.
- **`picture`**: `--view 1|2` draws a view as the project keeps it, 2D or 3D; `--bookmark` draws a bookmark kept in 3D with its camera
  (heights from the view's scene, else the first layer of heights). **Python:** `project.picture(path, view=)`, and bookmarks as above.
- **To measure:** the Python wheel before (34,294,946 bytes on Windows, 2026-12-25) and after; a 3D picture in a forked Python process
  (the fork rule); the el9 container draws with Mesa's software adapter.
- **Tests:** the window's "Save picture" in 3D and `scene::picture` of the same camera agree; a picture drawn in tiles equals one drawn
  whole; no adapter gives the message; a view or bookmark that names a removed layer of heights is an error that says so.

Progress (on `maps-for-print-2`):
- **Built and tested, 2026-12-25: `crates/scene`.** The renderer (`gpu.rs`, its shaders) and the part of `Scene` without egui
  (`scene.rs`: following layers, choosing tiles, `Scene::frame`, `Scene::lift` and `Scene::made`, `make_shapes`), the names of tiles
  (`tiles.rs`), and `scene::card`, which asks wgpu for an adapter itself (software first, or a card; DirectX 12 only on Windows; with
  none, a message naming Mesa). The window's `Scene` wraps it and derefs to it. All 532 tests of the app and the moved ones pass as before.
- **Built and tested, 2026-12-25: `scene::picture_on`** (`crates/scene/src/picture.rs`): opens a project's shown layers with
  `Project::open_shown` (shared with `Project::draw`), reads every tile in sight round by round (rasters through `draw_raster_tiles`,
  which the reader threads use too; vectors leaving out what is lifted; basemaps through `Web`), lifts vectors with `shapes_with`, then
  draws one frame over a clear sky (`Backdrop::Clear`) and reads it back. Tests: its ground equals that of the window's "Save picture" in
  3D (within 2 of 255 per channel), the sky is see-through, a missing or non-raster layer of heights and a size beyond the adapter are
  errors that say so; each seen to fail on a break.
- **Built and tested, 2026-12-25: pictures in parts.** A picture is drawn in squares of the largest side the adapter both draws in and
  reads back in one buffer (`largest_part`), each with its part of the camera's frustum (`gpu::Part`: a matrix after the projection,
  and the sky's directions from the whole picture). Up to 10,000 pixels a side (`MOST_SIDE`), as `picture --size`. Tests: parts of 128
  pixels equal the picture drawn whole, in the renderer (sky, floor of squares, deep space, lines and points sized in pixels) and in
  `picture_on`; each seen to fail on a break.
- **Built and tested, 2026-12-25: labels in 3D.** `place_labels` in `crates/scene/src/seen.rs` (nearest first, hidden behind the
  ground, none over another, 200 at most) over `Seen` (the ground of a frame in pixels, which the window's `InSight` now wraps), into
  the core's `LabelsAt` (labels at pixels, each with its own look, measured and printed with the core's font, which is the window's;
  printed 256 rows at a time). The window draws the placed labels with egui; `picture_on` prints them; the window's "Save picture" in 3D
  places them at pixel size and prints them too. Tests: placement and printing in the core, a raised point labelled and a hidden one
  not in `picture_on`, the window's saved picture has the letters it shows; each seen to fail on a break.
- **Built and tested, 2026-12-25: `picture --view 1|2`, and `--bookmark` with a camera.** `Project::as_drawn(view, theme, bookmark)`
  in the core says what a picture draws: as it is from above; a view as the window kept it, from above or in 3D, with its map theme
  (`--theme` takes its place); at a bookmark, its place from above, or its camera when it was kept in 3D, over the heights of the view's
  3D view, or else of the top raster layer. A picture in 3D is `--size` wide and two thirds of that high, on a graphics card where there
  is one (`scene::card(false)`); decorations are left out of it, with a note. Tests: `as_drawn` in the core, and the command, each seen
  to fail on a break (the test of the command was made stronger when the camera's break passed it).
- **Built and tested, 2026-12-25: Python and the documents.** `project.picture(..., view=)` and `save_picture(..., view=)` draw a view
  as kept, and a bookmark kept in 3D with its camera, through `as_drawn` and `picture_on` (Ctrl+C still interrupts). The note about
  decorations moved into `picture_on`, so the command and Python both give it. A test in `test_forked.py` draws in 3D in a fork after its
  parent did (Linux and macOS). Python 248 passed, 10 skipped; ruff and mypy clean. README, CHANGELOG, `docs/command-line.md` and
  `docs/python.md` updated.
- **Measured, 2026-12-25: the Python wheel for Windows** grows from 34,294,946 to 36,982,777 bytes (+2,687,831, 7.8%) with wgpu and
  `crates/scene` in it.
- **Found and fixed, 2026-12-25: drawing in 3D in a fork.** In el9, a fork of a process that had drawn in 3D aborted with damaged
  memory (`malloc_consolidate`) inside `eglInitialize`: Mesa's OpenGL does not start again in a fork, and its Vulkan does (both seen
  with `WGPU_BACKEND`). `scene::card` now starts Vulkan first, alone, and the other backends only when Vulkan has no adapter (a graphics
  card with OpenGL and no Vulkan then draws in software, if Mesa's Vulkan is there); a fork of a process that started another backend
  (OpenGL, Metal) is refused with an error that says why (`FORKED`). Untested: Metal in a fork of a process that never drew, and
  Vulkan drivers other than Mesa's in a fork. Also: `crates/scene` was missing from the Python package's `cache-keys`, so uv did not
  build it again after a change there. Tests in `test_forked.py` (each in a new Python): forks draw after a parent that drew with
  Vulkan, are refused after OpenGL (Vulkan's drivers hidden), and draw after a parent that never drew; each seen to fail on a break.
- **Measured, 2026-12-25: el9.** Rust 1587 passed, 5 skipped (the scene tests draw on Mesa there).
- **Done and merged on 2026-12-25.** Full suites before the merge passed on Windows (1590, Python 248 with 12 skipped) and in el9 (1587,
  Python 259); clippy, fmt and `cargo deny` clean. `check-window` passed on Windows (exit 0x0) and in WSL (Wayland and X11). Next: part 3.

### Plan of part 3: legends in the core, and the layout model (drafted 2026-12-25)

What the code has (read 2026-12-25): the window's legend (`app/legend.rs`) works out its texts with egui around them (`class_names`,
`number`, `value_name`), and the core's `ColourBy::legend` gives entries for vector styles only. `Project::draw` counts a pixel a point,
and the window scales vector styles to its pixels itself (`app/vectors.rs`: `in_pixels`). Decorations place a `Sketch` that pictures print
and the window paints. Map themes are kept in the core's `Map` by layer ids, and in projects by places (`Theme<L, G>`).

- **Legends in the core** (`crates/core/src/legend.rs`): for a raster's style and a vector layer's, a key: a note (bands as red, green
  and blue; relief; "As the file says"), a ramp (its colours after finishing, and the texts of both ends), or swatches (colour and text,
  with what they are by: "By height"), and for a vector layer of one colour, that colour. The number texts move from the window into the
  core. Swatches of vector layers take the shape of their features: a point, a line, a filled square. The window draws the keys as
  before (its tests pass unchanged); a vector layer of one colour still shows none there.
- **A legend placed as a sketch:** a title, then each layer's name and its key, in columns, inside a rectangle in points; what does not
  fit is left out with a note that says how much. Groups are headings.
- **Layouts** (`crates/core/src/layout.rs`), kept in projects (version 9, `layouts`; a project without layouts is written as before),
  at most 100, each with a name. Positions and sizes in millimetres from the top left of the page; texts and lines in points.
  - **Page:** A5 to A0, Letter, Legal, Tabloid, or a size of one's own (10 to 5000 mm a side); portrait or landscape; a margin.
  - **Items** (at most 1000), each a rectangle with an optional frame and background, drawn in order, the first at the bottom:
    - **Map,** with a name: the place of view 1 or 2 as the window kept it (from above or in 3D, with its map theme), a bookmark (with its
      camera when kept in 3D), or a rectangle of its own seen from above; a map theme in place of the view's; a scale 1:N at its middle,
      or the place fitted into the item; a grid with the decorations' settings.
    - **Legend** of a map item, by its name: a title, columns (1 to 10), layers left out.
    - **Scale bar** and **north arrow** of a map item, each filling its rectangle.
    - **Text,** with a size, alignment and colour, and fields filled in when printed: `{date}` (the computer's date, as 2026-12-25),
      `{project}` (its file's name), and `{scale}` and `{crs}` of a map item (the first, or the one the text names).
    - **Picture** from a PNG or JPEG file, kept by its path as layers are, fitted into its rectangle.
  - A map item that names a removed view, bookmark or theme, a legend or bar of a missing map item, and a picture whose file is missing
    are errors that name the item, so `print` never writes a page with a hole in it.
- **Printing to a picture:** the core draws a page at a resolution (72 to 600 dots per inch, 300 at first): map items through
  `Project::draw` of an exact area, with vector styles, labels and contour labels scaled to the pixels (the window's `in_pixels` moves
  into the core), so a line one point wide on screen is one point on paper. A page beyond the 100-million-pixel bound is refused, with the
  highest resolution that fits. 3D map items are drawn by a function the caller gives (the command line and Python give `crates/scene`'s
  `picture_on`): the core does not depend on the renderer.
- **`geotiffy print project.geotiffy out.png --layout NAME --dpi 300`** (`--layout` may be left out when the project has one layout; a
  wrong name lists those it has). PDF comes in part 5, and `.pdf` is refused until then with a message saying so.
- **Python:** `geotiffy.Layout`, `Page`, `MapItem`, `LegendItem`, `ScaleBarItem`, `NorthArrowItem`, `TextItem`, `PictureItem`, `Frame`;
  `project.layouts` and `Project(..., layouts=)`; `project.print(layout, path, dpi=300)`. Handed to the engine as JSON, as decorations are.
- **The window** keeps the layouts of a project it opens and writes them back, following layer moves and removals (as map themes do) and
  renamed bookmarks and themes. The designer to make them is part 4.
- **Tests:** the keys of each kind of style (and the window's legend tests unchanged); a legend that does not fit; layouts read, written
  and refused (each mistake); version 7 and 8 projects open as before; a map item at 1:N covers N times its width on the ground (UTM); a
  map item equals `Project::draw` of its area; a line of a vector layer is as many pixels wide as its points at the resolution; text
  fields filled; a picture item; each missing thing an error naming it; the pixel bound with the resolution that fits; `print` and Python.

Progress (on `maps-for-print-3`):
- Planned, 2026-12-25.
- **Built and tested, 2026-12-25: legends in the core.** `crates/core/src/legend.rs`: `raster_key` and `vector_key` (with what a key is
  by, and the symbol of its swatches from the kinds of features), and the number texts moved from the window. The window's legend draws
  the core's keys; its 431 tests pass unchanged. Tests in `crates/core/tests/legends.rs`, each seen to fail on a break (the one of unique
  values was made sharper when its break passed it: quarters print the same either way, 0.1 in 32 bits does not).
- **Built and tested, 2026-12-25: the layout model.** `crates/core/src/layout.rs` (`PrintLayout`, `Page`, `Paper`, `PageItem` and the
  six kinds of item), kept in projects as version 9 only when there are layouts, picture files named from the project's folder. Tests in
  `crates/core/tests/layouts.rs` (kept and read back, the sizes of paper, the lines of a text, every mistake refused when saved and when
  read), each seen to fail on a break. Not yet: the window and Python drop a project's layouts when they save it (their steps of this
  part).
- **Built and tested, 2026-12-25: printing a page to a picture.** `crates/core/src/page.rs` (`Project::print`, `Printing`): map items
  through `Project::draw_on_page` (contour lines and vector styles scaled to the pixels, layers shown by their scale on paper at 72
  points an inch, basemap tiles a pixel a point), legends in columns with their notes, scale bars and north arrows fitted to their items,
  texts with their fields, pictures from PNG and JPEG fitted and centred, frames and backgrounds; a map item partly off the page draws the
  part on it. 3D map items go through the `in_3d` hook the caller gives. Tests in `crates/core/tests/layouts.rs` and `page.rs`, each seen
  to fail on a break (the one of a map item partly off the page was given a line at a known column when a break of one pixel passed it,
  since that break moved its reference too).
- **Built and tested, 2026-12-25: `geotiffy print`** (`crates/geotiffy/src/print.rs`): `--layout` (left out for a project of one layout),
  `--dpi` (72 to 600, 300 at first), `--other-computers` (which now counts the pictures of layouts too) and `--overwrite`; `.pdf` refused
  until part 5; `{date}` is the computer's date (`GetLocalTime`, `localtime_r`). Maps in 3D go through `geotiffy_scene::picture_on`, whose
  credits now reach the page. In project files, the layers a legend leaves out count from 1 and item kinds are snake_case (`scale_bar`),
  as everywhere else in them. Docs in `docs/command-line.md` (the command, and `layouts` under Projects), README and CHANGELOG. Tests in
  `crates/geotiffy/tests/command_line.rs` (a page of a project, and one of a view in 3D) and `print.rs`, each seen to fail on a break.
- **Built and tested, 2026-12-25: Python.** `crates/python/geotiffy/_layouts.py` (`Layout`, `Page`, `Frame` and the six items, each
  with its `rectangle` in mm), `project.layouts`, `Project(layouts=)`, `project.print(path, layout=None, dpi=300, overwrite=False)`,
  `{project}` from the file the project was read from or last written to. Handed over as JSON (`ProjectLayout::to_json`, `from_json`:
  layers from 0, whole file names). A printed legend now finds the ranges of rasters as its map does, so a ramp has the numbers of its
  ends (seen missing on a page printed to look at). Tests in `crates/python/tests/test_layouts.py`, an example in `docs/python.md`, and
  `layouts::a_legend_writes_the_values_at_the_ends_of_a_ramp_as_its_map_finds_them`, each seen to fail on a break.
- **Built and tested, 2026-12-25: the window keeps layouts** (`App.layouts`, `projects.rs`: `layouts_as_project`, `arranged_of`): a
  project's layouts come back as its layers open and are saved with it; a legend loses a removed layer and follows the others' places;
  map items follow renamed bookmarks and map themes (`PrintLayout::rename_bookmark`, `rename_theme`); a new map has none. Test in
  `app/tests/layouts.rs`, each of its six parts seen to fail on a break. `check-window` passed on Windows (exit 0x0; the new
  `layouts.ps1` opens a project with a layout, saves it unchanged and prints it).
- **Done and merged, 2026-12-25.** Full suites before the merge: Windows 1618 Rust tests and Python 252, el9 1615 and Python 263, all
  passing; clippy, fmt and `cargo deny` clean; no personal data in what the branch adds.

### Plan of part 4: the designer in the window (drafted 2026-12-26)

What the code has (read 2026-12-26): `App.layouts` (kept and saved, part 3); `Project::print_layout` prints a whole page at 72 to 600
dots per inch and refuses a page with any item it cannot draw; `current_project` gives the map as a project; `geotiffy_scene::picture_on`
draws 3D on a `Card` (a device and queue, which eframe's `RenderState` has). "Settings" is a dialog over the map
(`app/settings_page.rs`), not a page in its place, so the designer is the first page that takes the map's place.

- **Opening:** a button "Layouts" on the toolbar after "Decorations", selected while the designer shows; it takes the place of the map
  (the central area), and "Back to the map" in its bar, the button again, or Escape with nothing chosen goes back. The map's tools on the
  toolbar (measuring, split, 3D) are off while it shows.
- **The page "Layouts":** a column on the left with the list of layouts (Add, Duplicate, Rename, Delete, which asks) and, below it, the
  items of the chosen layout, topmost first (click to choose; Forward, Back, To the top and To the bottom in the item's settings reorder
  it). The page in
  the middle on grey, fitted at first; the wheel zooms about the pointer, a drag with the middle button or with Space held pans, "Fit"
  fits again. A column on the right with the settings of the chosen item, or of the page when none is (paper, landscape, a size of one's
  own, margin). A bar above: "Add:" Map, Legend, Scale bar, North arrow, Text, Picture; "Export"; "Back to the map".
- **Drawn by the core:** each item is printed by the core on its own (`Project::print_item`, new: the item alone, see-through around
  what it draws, at a resolution from 10 dots per inch for previews, so a whole A0 page fits a screen), in a job, at the resolution the
  zoom asks for, and shown as a picture. Moving an item moves its picture at once; a change of its size or settings, of the map item it
  belongs to, of the map's layers or styles, or of the zoom prints it again, with the old picture stretched until the new one comes. An
  item that cannot be drawn (a removed bookmark or theme, a missing file, a map item of 3D with no graphics card) shows a hatched box with
  the reason, so the page shows what `print` would refuse and why. 3D map items are drawn on the window's own graphics card.
- **Adding:** "Add:" then a drag on the page draws the item's rectangle (a click gives it a size of its own there); Escape stops. Legend,
  scale bar and north arrow are of the chosen map item, or the topmost one, and are off while there is none. Map items are named "Map 1",
  "Map 2" and so on, and renaming one renames it in the items that name it (`PrintLayout::rename_map`, new).
- **Moving and sizing:** a drag moves the chosen item; eight handles size it; both snap within 6 points of the screen to the page's edges,
  middle and margins and to other items' edges and middles, with a line where it snaps; Alt held does not snap. Arrow keys move it by 1 mm
  (10 with Shift), Delete removes it, Ctrl+D duplicates it. Its x, y, width and height are fields in mm too.
- **Settings of each item:** a frame (width, colour) and a background (colour) for all.
  - Map: its name; its place (View 1, View 2, a bookmark, or an area of its own), "Take the place of view 1/2" (which makes it an area of
    its own); its map theme or that of the view; its scale (fitted, or 1:N typed); its grid, with the panel "Decorations"' grid settings.
  - Legend: its map item, title, columns, and a tick for each layer the map item shows (unticked are left out).
  - Scale bar: map item, units. North arrow: map item, true or grid north.
  - Text: the text (several lines), size, alignment, colour, the map item of `{scale}` and `{crs}`, and buttons that put in each field.
  - Picture: the file (PNG or JPEG, chosen in a dialog).
- **Undo:** Ctrl+Z and Ctrl+Shift+Z (and Ctrl+Y) undo and redo changes to the chosen layout, 100 steps each; a drag is one step, and so is
  typing in a field until it loses focus. Every change counts as a change of the project.
- **Export:** a dialog with the resolution (72 to 600, 300 at first) and the file (PNG; PDF in part 5); printed in a job, as "Save
  picture" is, through `Project::print_layout` of `current_project`, so the file equals what `geotiffy print` gives.
- **Tests:** in the core, an item printed alone equals its rectangle of the printed page; previews below 72 dots per inch; `rename_map`.
  In the window (kittest): opening and going back; adding each kind by a drag; moving and sizing with snapping (and Alt); keys; settings
  of each kind changing the layout; deleting a map item; undo and redo of a drag as one step; an item that cannot be drawn says why;
  export equals `print` of the saved project; layouts made in the designer are saved and come back. `check-window` with a script that opens
  the designer, adds a map and a legend and exports.

Decided by the user, 2026-12-26:
- **The docked panels stay** beside the page "Layouts" (Layers, Style and the others), so map items follow changes made there.
- **A new layout starts with a map of view 1**, A4 landscape, filling the page within its margins.
- **Deleting a map item deletes its legend, scale bar and north arrow** in the same step (Ctrl+Z brings them back); texts that named it
  take the first map item.
- **"Move the map" is in this part:** a switch in a map item's settings; a drag inside the item pans what it shows (it becomes an area of
  its own), the wheel changes its scale.

Steps: (1) the core: `print_item`, previews from 10 dots per inch, `rename_map`; (2) the page with its lists, the page drawn, choosing,
moving and sizing with snapping, undo; (3) adding and the settings of each kind, "Move the map"; (4) export; (5) docs, check-window, the
full suites.

Progress (on `maps-for-print-4`):
- Planned, 2026-12-26, with the user's four decisions.
- **Built and tested, 2026-12-26: the core.** `Project::print_item` (`crates/core/src/page.rs`): an item alone, see-through around
  what it draws and cut to it, at 10 to 600 dots per inch (`PREVIEW_DOTS_PER_INCH`), with the area a map item shows. The printer now lays
  out each item as marks and pictures in order, which a page lays on white and an item on nothing, so the two agree (a test lays every
  item printed alone on white and gets the page, at 72 and 150). `PrintLayout::rename_map`, `remove_item`, `new_map_name`. Tests in
  `crates/core/tests/layouts.rs`, each seen to fail on a break (nine breaks).
- **Built and tested, 2026-12-26: the page, adding, the settings of each kind, "Move the map", undo and export** (steps 2 to 4), in
  `crates/geotiffy/src/app/designer/`: `mod.rs` (the page "Layouts", its bar, lists, keys, export), `page.rs` (the page drawn, zoom,
  gestures), `previews.rs` (items printed in jobs, at a resolution from the zoom, at most 3 at once), `settings.rs`, `snapping.rs` and
  `history.rs` (each with unit tests). Undo and redo are no change of their own (a first build took them as one, which cleared what
  could be redone). Window tests in `app/tests/designer.rs` (six), each seen to fail on a break (six breaks); all 523 tests of the
  program pass. Note for tests: at the window size of the tests the page is drawn at about 0.7 pixels a millimetre, so a handle reaches
  about 10 mm: grab items away from their corners and the middles of their edges.
- **Built and tested, 2026-12-26: the docs and check-window.** README and CHANGELOG describe the page "Layouts". The page is named "The
  page" for screen readers; `check-window/designer.ps1` uses it to add a legend and a text by clicks, move with the keys, undo, export
  (3508 x 2480 at 300 dots per inch) and go back, all seen right in the real window. It adds by clicks: the driver posts movements and
  leaves the real mouse elsewhere, so Windows says at once that the mouse has left and the page, which follows a drag only where it is
  hovered, sees none; the window tests drag. `press-buttons.ps1` now waits for the result of cut and fill (once 9 s on a busy machine,
  0 s on a quiet one, on `main` as here).
- **Done and merged, 2026-12-26.** Full suites before the merge: Windows 1631 Rust tests and Python 252, el9 1628 and Python 263, all
  passing; clippy, fmt, `cargo deny`, ruff and mypy clean; `check-window` passed on Windows (view, empty, press-buttons, designer); no
  personal data in what the branch adds.

### Plan of part 5: PDF (drafted 2026-12-26)

What the code has (read 2026-12-26):
- A page is printed as `Laid` items in order (`page.rs`): marks in points (lines with round ends, convex fills, text in the built-in
  font) and pictures in pixels, laid over white. Every item but a map item is marks already, or a picture (3D, picture items).
- A map item is one picture: `draw_on_page` and `map_picture::draw_map` draw its layers from the bottom up, in strips. Rasters carry
  their shading, contour lines and contour labels in their pixels. Vector layers (`PlacedFeatures::draw_leaving_out`) are drawn in
  three passes, fills, then lines, then points. Each pass is laid down together in one colour, so overlaps do not darken, or feature by
  feature when a rule gives the colours. Each layer is laid over at its opacity. Labels are placed once for the whole picture and
  printed over edges ("halos").
- Polygons are filled even-odd. Letters are their outlines filled, with a line of 1 pixel around them, since the font is a light one.
- `geotiffy print`, the designer's "Export" and Python's `print` refuse `.pdf`. GDAL is built with its JPEG driver.

Design:
- **One walk, two outputs.** The drawing of vector layers, contour lines and labels is split in two:
  - a walk that chooses what is drawn: the shapes within reach, the passes, each shape's paint, the pieces cut to the item, and
    labels placed once;
  - a `Canvas` that it draws on (`crates/core/src/canvas.rs`): the pixel canvas is today's ink, unchanged, and the PDF canvas
    writes paths and text.
  The walk is generic over the canvas, so pixels cost what they do now (the timing test of a million corners). Every existing test
  passes unchanged first.
- **The PDF** (`crates/core/src/pdf.rs`, written with `pdf-writer`): one page, of the layout's size in points. Its items are written
  in order:
  - **Marks:** lines stroked with round ends and corners, fills, and text.
  - **A map item**, clipped to its rectangle, with its layers from the bottom up:
    - Pixel layers that follow each other (rasters with their shading, basemaps) become one picture at the chosen resolution, its
      see-through parts in a soft mask. A vector layer between two pixel layers splits them.
    - Vector layers are paths: polygons filled even-odd, and points in their shapes (circles as curves). A pass laid down together is
      a transparency group, faded once as the pixels are, and so is a layer's opacity.
    - Contour lines are lines. Their labels, and those of features, are text. Halos are paths around the letters' outlines, under
      all letters, so that text is copied once.
    - The grid is marks.
  - **A 3D map item** is a picture.
  - **A picture item** is kept at its own pixels, and made smaller only when it has more than the chosen resolution needs.
  - **A picture past the size bound** is split into pictures side by side, each reaching a pixel under the next, so that no hairline
    shows where they meet. Memory is held per piece, so the 100-million-pixel bound of a PNG page does not apply.
- **Text:** the built-in font is embedded whole (Type 0, by glyph, with its widths), with a ToUnicode map. Each piece of text also
  carries its text as written (ActualText), so copying a label gives it exactly, letters the font lacks included (they are drawn as
  the font's sign for those). The 1-pixel line around letters is kept at the chosen resolution: the text is filled and stroked.
- **JPEG, as a choice** (the user's decision): pictures are lossless at first. "Export" (a tick and a quality), `print --jpeg 85` and
  Python's `print(..., jpeg=85)` make the pictures of rasters, basemaps and 3D views JPEG at that quality (1 to 100), through GDAL's JPEG
  driver into memory; their soft masks stay lossless. Picture items keep their own pixels. It is refused for a PNG, with a message saying
  so.
- **Georeferenced maps** (the user's decision): each map item seen from above that has a coordinate system is a viewport of the page
  with the geospatial measure of ISO 32000-2 (`/VP`, `/Measure` of subtype `/GEO`): its rectangle on the page, its corners in
  degrees (`/GPTS`, through PROJ), and its system (`/GCS`, with its EPSG code where it has one and its WKT). For a map item partly off
  the page, the part on it. Without a coordinate system, or in 3D, a map item carries none, and the notes say so.
- **The document:** its title is the layout's name and its creator "Geotiffy" with the version. The credits of the basemaps go in the
  document's information, as the PNG's Copyright. It has no date, so the same layout gives the same file. PDF 1.7, colours as RGB.
- **Where:**
  - `geotiffy print project.geotiffy out.pdf`, with `--dpi` as the resolution of the pictures in it;
  - "Export" on the page "Layouts", whose dialog offers PNG and PDF and goes by the file's name;
  - Python's `project.print("out.pdf")`.
  Each file is written through `new_file.rs`, as a PNG is.
- **Tests:**
  - every existing test, unchanged;
  - each item's PDF, rendered by a reader, against the PNG of the same page at the same resolution, within a tolerance written in
    the test: overlapping fills of one layer, a layer at half opacity over another, labels with halos, contour lines, a grid;
  - the text of labels and text items, as a PDF reader extracts it, including a label with a letter the font lacks;
  - names that PDF must escape (parentheses, a backslash, letters beyond Latin) in the title and in texts;
  - a map item past the bound, as several pictures whose joins do not show;
  - the same layout gives the same bytes twice;
  - JPEG pictures within a tolerance of the lossless ones, smaller, and refused for a PNG;
  - the corners of a georeferenced map item, read back, against PROJ (a UTM map and one in degrees), and none for a map without a
    system or in 3D;
  - the window's "Export" to PDF; `print` and Python.
- **Readers for the tests only** (in `[dev-dependencies]` and the Python test group, never in the program):
  - `hayro` 0.10.0, which renders PDFs in Rust. Released 2026-12-07, MIT or Apache-2.0, last pushed 2026-12-25, no advisory in OSV.
    One main author (2187 commits, the next has 34). It brings `vello_cpu`, `kurbo`, `hayro-interpret` and its font, cmap and
    colour crates.
  - `pypdf` 7.4.2, which extracts text in Python. Released 2026-12-19, BSD-3-Clause, needing nothing on Python 3.11 and later. OSV
    lists 120 advisories over its history, about hostile files, which the tests' own files are not.
  - Weighed against a reader of our own: it would check only that we read back what we wrote.
  - Read from crates.io, GitHub, PyPI and OSV on 2026-12-26.
- **What can go wrong** (each gets a test):
  - hairlines between pictures;
  - a page of 5000 mm a side, which is 14173 points, within the 14400 that Acrobat takes (from memory: to be checked against the
    PDF reference);
  - a layer with millions of corners: corners closer than half a pixel at the chosen resolution are left out, as in pixels;
  - thousands of features coloured by a rule: a group for a feature only where it is faded and has more than one shape;
  - readers that draw a line of no length as nothing: points are curves, not such lines.

Steps:
1. The canvas split, with pixels unchanged.
2. The PDF writer for marks, pictures and the font.
3. Map items in layers.
4. JPEG pictures and georeferencing.
5. `print`, the designer and Python.
6. Docs, check-window and the full suites.

Decided by the user, 2026-12-26:
- **Pictures are lossless, with JPEG as a choice** in "Export", `print` and Python.
- **Map items seen from above are georeferenced** in the PDF.
- **No PDF layers to show and hide in this part** (optional content): everything always shows. They could come later.
- **Only layouts write PDF:** "Save picture", `geotiffy picture` and Python's `picture()` stay PNG.

Progress (on `maps-for-print-5`):
- Planned, 2026-12-26, with the user's four decisions.
- **Built and tested, 2026-12-26: step 1, the canvas split.** `crates/core/src/canvas.rs`: the trait `Canvas` (sides and fills, lines,
  the edges of letters, letters, laying down) and `Pixels`, today's ink, with the tile's cutting of sides moved into it unchanged. The
  walk of features (`PlacedFeatures::draw_on`), contour lines (`draw_contours_on`) and labels (`Labels::draw_on`) draw on it. All 1072
  tests of the core pass unchanged; the timing of a million corners is as on `main` (polygons, all of them: 40.6 ms here, 40.8 there).
- **Built and tested, 2026-12-26: step 2, the PDF writer** (`crates/core/src/pdf.rs`, `Project::print_layout_pdf` and `print_pdf` in
  `page.rs`). Each object is written to the file as it is made, with a table of where they begin written by us (pdf-writer builds a
  whole file in memory). Marks, pictures with a soft mask, the font embedded whole with its widths and a ToUnicode map, text with
  ActualText, groups faded once, and a canvas that writes paths (used from step 3). The page is laid out once for both outputs
  (`lay_out`); a picture item keeps its own pixels in a PDF where the page would only make them larger. Map items are still one
  picture each until step 3. Tests in `crates/core/tests/printing_pdf.rs`, each seen to fail on a break: hayro draws the PDF of a page of
  every kind of item as its PNG (measured: a mean difference of 0.54 of 255 and 0.16% of pixels far apart at 72 dots per inch), the
  title with characters to escape, the table finding every object, the same bytes twice. `hayro` is in the core's dev-dependencies only,
  without its fonts, so a font we failed to embed is not drawn in another.
- **Built and tested, 2026-12-26: step 3, map items in layers** (`crates/core/src/map_pdf.rs`, `draw_placed_with` and the `pdf` of
  `draw_on_page` in `project.rs`, `Output::Pdf` and `Laid::Ops` in `page.rs`). The PDF is opened before the page is laid out, and each
  map writes its pictures into it as it is drawn. Rasters and basemaps that follow each other are one picture, in pieces of at most 4096
  pixels a side, each reaching a pixel under the next. A vector layer is paths and text; a raster with contour lines is its picture
  without them, its lines traced a piece at a time. A layer below full opacity is one group. A map is cut to the part of its item on
  the page. Shapes stay at the item's resolution, since nothing in drawing them grows with it; labels, of features and of contour lines,
  are placed over the whole map, whose grid of places takes a byte for 16 pixels (870 MB for a page 5 m a side at 600 dots per inch), so
  past 100 million pixels they are placed in as many times fewer and drawn that much larger. Tests, each seen to fail on a break: a map of polygons that overlap, a line, points,
  labels and contour lines with theirs is drawn by hayro as its PNG, at full opacity and at 0.5 over 0.7 (measured: 0.25 and 0.29 of
  255; fills that got darker where they overlap make 1.43); the labels are text, in order; written at 72 dots per inch and drawn at 288,
  the features stay sharp (0.0000005 far apart, against 0.0018 for pictures of them made larger); a map of 5669 by 2764 pixels is two
  pictures that overlap by a pixel, and with contour lines and features shows what its PNG does at 600 dots per inch (0.2; a piece out
  of place makes 3 or more). hayro draws no hairline between pictures side by side even without the overlap, so that is checked in the
  file. The labels of a map of 547 million pixels (a page 1 m a side at 600) show as at 72 dots per inch, drawn at 20 (0.004; labels left
  small or too large make 0.022 and 0.046). All 1077 tests of the core passed before that last change.
- **Built and tested, 2026-12-26: step 4, first half, JPEG pictures.** `Printing.jpeg` (a quality from 1 to 100, `None` by default)
  makes the pictures of maps, from above and in 3D, JPEG through GDAL's MEM and JPEG drivers in `/vsimem` (`pdf.rs`); what they cover
  stays a lossless soft mask, and picture items are always kept as they are (in a PDF they are always "stretched", never JPEG). A
  picture of a page, or of an item, refuses a quality ("only a PDF can have JPEG pictures: a picture of a page is lossless"), and so
  does a PDF one out of range. Tests, each seen to fail on a break: the kinds of the pictures (a lossless mask, a JPEG, the picture item
  lossless), the JPEG half the size of the lossless one (16980 bytes against 35067), 0.14 apart and 3 at most when drawn; the refusals.
  Tried and left out: filling the colours under see-through pixels from their neighbours before the JPEG, against a dark seam at the
  edge. Measured at an edge from black to grey 215, the seam is 2 levels at quality 85 and 3 at 30, and the filling changed the largest
  difference from 8 to 6, so it was not worth its code.
- **Built and tested, 2026-12-26: step 4, second half, georeferencing.** Each map item seen from above in a coordinate system is
  a viewport of its page (`/VP`, with `/Measure /GEO` as ISO 32000-2 describes): its box is the part of the item on the page, and its four
  corners are given in degrees of the system's own geographic base (`crs.rs`, `on_earth`), with the system's EPSG code and WKT. The
  viewports are written by hand, with nine decimals, since `pdf-writer` writes only f32 numbers (about a metre off). A map with no
  coordinate system, in 3D, or in a system neither projected nor in degrees carries none, and the notes of the print say why. Tests,
  each seen to fail on a break (latitude and longitude swapped, the whole item instead of its part, the box not turned upright, corners
  not converted, the note for 3D left out): a map in UTM half off the page on either side, a map in degrees, and the two without.
  Not yet read by a geospatial PDF reader: this machine has none (the GDAL of rasterio has no PDF driver; no QGIS). The user can open
  a printed PDF in QGIS, Acrobat or Avenza to check it.
- **Built, 2026-12-26: step 5, `print` to a PDF, "Export" and Python.** `geotiffy print out.pdf [--jpeg Q]` (`print.rs`, refusing
  `--jpeg` for a PNG), the dialog "Export" on the page "Layouts" (resolution, a tick "JPEG pictures in a PDF" and its quality; the file
  dialog offers PDF first and PNG, and goes by the name: `saving::page_name`), and Python's `project.print("out.pdf", jpeg=85)`, read
  back in its tests with pypdf 7.4.2 (the text with a letter the font lacks, the viewport, the kinds of pictures). Found on the way: the
  system of the EPSG register (`registered` in `crs.rs`) comes out in other words (WKT without some AUTHORITY) in a thread that has used
  PROJ before than in a new one, so the same page gave other bytes in the window's job thread; the WKT of a viewport is now written
  from the file's own definition. Other uses of `reference()` may differ the same way between threads (the same system, other words):
  not looked into further. The page size: Annex C of ISO 32000 says pages should be at most 14,400 units a side, and 5000 mm is 14,173
  points, so no `UserUnit` is needed (read 2026-12-26 at kb.datalogics.com and pdfa.org, which says PDF 2.0 sets no limit).
- **Step 6, 2026-12-26:** README, CHANGELOG, `docs/command-line.md` and `docs/python.md` say how to print to PDF. THIRD-PARTY.txt names
  `pdf-writer` and `ryu`. Windows: 1642 tests passed, 5 skipped; Python: all passed (253, 12 skipped); clippy, fmt, deny, ruff and mypy
  clean; check-window as expected, and the dialog "Export" seen drawn (rendered in a test). Linux (el9): 1639 tests passed, 5 skipped;
  Python 264 passed, 1 skipped. Merged into `main`.
  Not measured, from the plan's list of what can go wrong: the time and memory of a PDF of features with millions of corners, and
  of thousands of features coloured by a rule. Worth a measurement in a performance phase.


### Plan of part 6: the atlas (drafted 2026-12-26)

What the code has (read 2026-12-26): a layout is one page (`layout.rs`); `page.rs` draws each map item from its place (a view, a
bookmark or an area) at a typed scale or fitted, and fills `{date}`, `{project}`, `{scale}` and `{crs}`; `pdf.rs` writes the file as it
goes but ends after one page (`Pdf::finish` writes the page, its resources, the font, the page tree and the catalog together); the
panel "Table" filters features by an expression (`Features::select`) and sorts them by a column (`Features::sorted`).

- **The model** (`layout.rs`, project version 9, as the layouts are, which is not released yet): `PrintLayout::atlas`, an `Atlas` with a vector layer of the
  project (`L`, as legends name layers), a filter (an expression, as in the panel "Table"), an order by a column (up or down), and how
  the map shows the layer's other features (`Others`: faded, as styled, hidden; faded at first, the user's decision). Each feature
  that passes the filter is a page; at most 10,000 pages (a bound of our own, so that no layer makes a print without end). A layer
  removed takes the atlas with it (as `with_layers` does with what it cannot name); the layout stays a page.
- **The map that follows:** `MapItem::follows`, the margin around the feature in percent (10 at first); one map item of a layout at
  most. Without a typed scale it fits the feature's extent in the map's system with the margin; with one it is centred on the feature
  at that scale. A point, or a feature without width or height, is centred at the size the item's own place gives it. A map seen in 3D
  cannot follow: the page says so when printed, and the designer beside the setting.
- **The locator** (the user's decision: in this part): `MapItem::marks`, another map item by its name, with a colour and a width: a
  rectangle where that map is, in this map's system (both are of the project's map). Renaming or removing the map item it names
  renames it or takes the mark away, as for legends.
- **Text fields:** `{feature.COLUMN}` (empty where the feature has no entry), `{page}` and `{pages}`. A column the layer lacks is an
  error naming the item when printed, as a missing bookmark is. Without an atlas the fields are left as typed, with a note.
- **Printing** (`page.rs`): the pages of an atlas are worked out first (filter, order, each feature's extent in the map's system);
  each page is printed as a page is today, with the map of the feature, the other features as `Others` says (faded at 30% of the
  layer's opacity), and the fields filled in. Notes that repeat are said once, with the pages they concern.
- **Output, the same rule everywhere:** a file name with fields (`pages/{feature.name}.pdf`) gives one file for each page, a PDF or a
  PNG; one without gives a PDF of all the pages, each map placed on the earth; a PNG without a field, for an atlas of more than one
  page, is refused with a message saying to add `{page}`. Every name is worked out, and checked against the files there and the
  sources, before a page is printed. Values of columns become safe file names: path separators, `..`, the characters Windows refuses,
  control characters and reserved names (`CON`, `NUL`, ...) are replaced, so that no value writes outside the folder chosen (path
  traversal); an empty name takes the page's number, and two pages of one name get `(2)`, `(3)`.
- **PDF of many pages** (`pdf.rs`): `finish` split into a step for each page (its content, resources and viewports) and an end (the
  font once, the page tree, the catalog), so a long atlas never holds more than a page in memory.
- **Command line:** `geotiffy print project.geotiffy --layout NAME out.pdf` follows the rule above. **Python:** `geotiffy.Atlas(layer,
  where=None, order=None, descending=False, others="faded")`, `Layout(atlas=)`, `MapItem(follows=10, marks=...)`, and
  `project.print(path)` following the rule.
- **The designer** (the user's decision: the settings beside the page): the settings column, when no item is chosen, shows "Atlas"
  under "Page": a tick "One page for each feature of:" with the vector layers, "Only where:" (an expression), "In the order of:" (a
  column, up or down), "Other features:" (faded, as styled, hidden). A map item's settings gain "Follows the atlas feature" with its
  margin, and "Marks where … is" with another map item. A text item's "Add:" list gains `{page}`, `{pages}` and the layer's columns.
  When the layout has an atlas, the bar shows "Page 3 of 40" with buttons for the previous and the next page, and the page in the
  middle shows that feature. "Export" offers "All pages in one PDF", "One file for each page, named: `{layout} {page}`" and "This page
  only"; printing many pages shows its progress page by page and can be stopped.

What can go wrong (each gets a test): a filter that is wrong or selects nothing; a column named in a text that the layer lacks; a
feature without a place, a point, a feature across the date line; more pages than the bound; two pages of one file name, a name made
only of forbidden characters, a value holding `../`; a file that exists; a following map seen in 3D; a locator naming itself or a
missing map; the atlas layer removed or moved in the list; a project of version 9 without an atlas opens as before.

Steps: (1) the model and projects; (2) printing an atlas page in the core, with the fields, the others and the locator; (3) PDF of
many pages and the file names; (4) `print` and Python; (5) the designer; (6) docs, full suites on Windows and el9, check-window, merge.

Progress (on `maps-for-print-6`):
- **Built and tested, 2026-12-26: step 1, the model.** `Atlas`, `Others`, `MapItem::follows` and `Marks` in `layout.rs`, kept in projects
  (the layer counted from 1, as legends count them), checked when saved and read; renaming or removing a map renames or takes away the
  marks of it. Tests in `crates/core/tests/layouts.rs`, each seen to fail with its code broken.
- **Built and tested, 2026-12-26: step 2, an atlas page in the core.** `atlas.rs` makes the pages (`Project::atlas_pages`: the filter,
  the order, without features that have no place, at most 10,000); `Printing::page` says which page to print, the first without one.
  The map that follows fits the feature with its room around it (at a scale of its own only its middle counts; a point is centred in
  the map's own place); every map of the page draws the other features of the layer as the atlas says (`draw_on_page`'s focus: the
  layer drawn twice, the others at 30 % of its opacity, through a list of features left out that the drawing and the labels of
  pictures and PDF now take); texts fill in `{feature.COLUMN}`, `{page}` and `{pages}`; a locator draws the rectangle of the map it
  marks, cut at its own edges (`clipped_pieces`, shared with the grid). Tests in `crates/core/tests/atlas.rs`, each seen to fail with
  its code broken; the core's 1093 tests pass.
- **Built and tested, 2026-12-26: step 3, PDF of many pages and the file names.** `pdf.rs` writes a page at a time (`add_page`, then
  `finish`), and a picture the same on many pages (a locator's) once, known by a hash with keys of its own (`RandomState`), so no file
  can be made to look the same. `print_layout_pdf` of an atlas is a page for each feature; a note of some pages names them ("pages 1
  and 3: ..."). `print_files.rs`: `Project::print_files` and `print_layout_files` follow the rule above, with `{page}`, `{pages}`,
  `{feature.COLUMN}`, `{layout}`, `{project}` and `{date}` in the name of the file (not its folder); values lose what no system's
  name holds (`/ \ : * ? " < > |`, control letters), device names get `_`, an empty name takes the page's number, a long one is cut
  at 200 bytes, names that differ only in case get " (2)". `NewFile::check` checks every name against the files there and the
  sources before the first is written. Tests in `crates/core/tests/atlas.rs`, each seen to fail with its code broken; the core's
  1098 tests pass, clippy clean.
- **Built and tested, 2026-12-26: step 4, `print` and Python.** `Project::print_files` takes a page by its number (counted from 0) and
  makes the atlas's pages itself, so the command line and Python only pass it on. `geotiffy print` writes through it, gains `--page N`
  (from 1), and prints the name of each file it wrote when the name asks for a file of each page; one file says nothing, as before.
  Python: `geotiffy.Atlas(layer, where=None, order=None, descending=False, others="faded")` (`where`, as everywhere in Python, is the
  engine's `only`), `Layout(atlas=)`, `MapItem(follows=, marks=geotiffy.Marks(map, colour, width))`, and `project.print(path, page=)`
  returns the files written, as `pathlib.Path`s. Tests: `print_writes_an_atlas_...` in `crates/geotiffy/tests/command_line.rs`, three in
  `crates/python/tests/test_layouts.py`, and the guide's layout example now has an atlas; each seen to fail with its code broken. The
  documents (`docs/command-line.md`, `docs/python.md`, README, CHANGELOG) say all but the window's part.
- **Built and tested, 2026-12-26: step 5, the designer.** `designer/atlas.rs` makes the pages in a job whenever the map or the atlas
  changes, and keeps the page shown; the previews print that page. The settings of the page (no item chosen) have "Atlas": "One page
  for each feature of:" a vector layer, "Only where:" (given when the field loses focus), "In the order of:" with "Highest first",
  "Other features:", and how many pages there are or why there are none. A map's settings have "Follows the feature" with the room
  around it (one map at most) and "Marks where" another map lies, with its colour and width; a text's "Add:" has `{page}`, `{pages}`
  and `{feature.COLUMN}`. The bar has "Previous", "Page N of M" and "Next". "Export" asks for all pages in one PDF, each in a file of
  its own (suggested `{layout} {page}.pdf`, with "Replace files of the same names", since the file dialog asked about none of them),
  or the page shown; an atlas exports through `print_layout_files`, with a progress bar and "Stop" in the bar. Test
  `an_atlas_turns_its_pages_...` in `app/tests/designer.rs`, seen to fail with each of four breaks; the program's 525 tests pass,
  clippy clean. README and CHANGELOG say the window's part. In the real window (`atlas.ps1`, new), "Highest first" beside the list
  was wider than the settings column and clipped it: it has a line of its own.
- **Built and tested, 2026-12-26: step 6.** Full suites, optimised: Windows 1659 passed, Python 256; el9 1656, Python 267. Clippy, fmt,
  deny, ruff and mypy clean; no personal data in the branch. An atlas of 200 points printed as one PDF at 72 dots per inch (best of 3):
  a plain page 29 ms, each page of the atlas 5.5 ms more, so opening its file again for each page costs little at that size (a large
  file was not measured). The debug suite showed the ID clash now first in "Up next", which is older than this part.

Decided by the user, 2026-12-26: the atlas settings beside the page, under "Page"; the other features faded at first; a locator map
in this part.

## Planning: the interface, built around surveyors' jobs

Drafted 2026-12-26, on branch `surveyor-plan`. It takes the place of "A review of the whole interface" (the user, 2026-12-22), and gives it an
aim: a drone surveyor finishes the usual jobs without a manual. Parts 1 and 2 are built.

### The six jobs

| Job | In the window today | What is in the way |
|---|---|---|
| Is this survey accurate? | "Analyse", tool "Check against points" | Ends in a CSV, no report |
| How much is in these stockpiles? | "Analyse", tool "Volume", then "Save report" | Little: the model for the others |
| What changed since the last flight? | Tools "Cut and fill" and "Line up" | A warning says that the surveys look shifted; lining up is another tool, whose new file then has to be chosen. Ends in a CSV, no report |
| Clean this surface to bare ground | Tool "What is not ground", then the panel "Edit" twice: the mask, then the surface | Two panels and a mask file in between; only a note says what comes next |
| Contours and sections for CAD | Tools "Contours" and "Sections across a line" | Two tools far apart in the list |
| A page for the client | "Layouts" on the toolbar | Starts from an empty page |

### What the code has today (read 2026-12-26, at 25cb24e; the window was not opened for this)

- **Tools are found by their name only.** The list "Tool:" in "Analyse" (`Tool::ALL` in `app/analysing.rs`) is flat and holds 28, of which 23 are
  offered when the map holds only rasters. Its last entry, "Shape tools", opens a second list of 28 (`app/shaping.rs`). "Analyse" opens on "Histogram".
- **The way to them is hidden.** "Style", "Analyse", "Edit" and "Export" open only from the "..." menu of a layer (`app/layers.rs`). For a raster it
  has 16 entries, of which "Table" and "Save as" are always grey, since they are for vector layers.
- **The toolbar** (`show_buttons` in `app/canvas.rs`) is one row of text buttons, in which "Whole map" and "Decorations" weigh as much as "Measure area".
  No analysis is on it.
- **The empty map** says to drop files or choose "Open", and lists those opened last. It does not say what Geotiffy can do.
- **Results are metric.** Scale bars can be in feet, but nothing gives cubic yards, acres or square feet.
- **"Settings"** holds one switch (`app/settings_page.rs`).
- **To build on:** panels dock, float and remember their places (`app/panels.rs`); `core/src/report.rs` holds a report apart from how it is written, and
  so far only `stockpiles.rs` makes one; layouts have legends, scale bars and PDF.

### Design

1. **Jobs, the way in.** A button "Jobs" beside "File", and the same six on the empty map, in a surveyor's words: "Check accuracy", "Measure
   stockpiles", "Compare two surveys", "Clean to bare ground", "Contours and sections for CAD", "Make a page to print".
   - A job opens the panel "Job": its steps from top to bottom, the one at hand open, those done folded with their answer. It asks for the layers it
     needs by what they are for ("The surface", "The surveyed points"), offers those of the map that fit, and opens files from there.
   - It asks only what has no safe answer. The rest is under "More", with the values that the tools start with.
   - **A job is made of the tools there are.** It holds no raster logic and no form of its own where a tool has one, so both stay the same.
   - A step left halfway keeps what is done; closing the panel loses no file.
2. **Jobs that are joined up, and end in something to hand over.**
   - "Compare two surveys": when they look shifted, "Line them up" is a step of the job, whose result is used from there on. Never without asking.
   - "Clean to bare ground": suggests what stands on the ground, shows it to be corrected with the brush, and writes the ground to a new file. The mask is
     a step, not a file to look after.
   - Reports, as that of the stockpiles, for accuracy and for change: one HTML file, from `report.rs`. Also for the command line and Python.
   - "Make a page to print" starts from a page with the map, its legend, scale bar, north arrow and title in place.
3. **All tools, easier to find.** "Tool:" gets a field to search, by name and by words people use ("DTM", "cut", "hydrology"), and headings:

   | Heading | Tools |
   |---|---|
   | Measure and check | Volume, Cut and fill, Check against points, Profile along a line, Sections across a line, Compare, Line up |
   | Ground | Contours, Terrain, What is not ground, Around each pixel |
   | Water and sight | Fill with water, Water flow, Viewshed |
   | Values and classes | Histogram, Count values, Zones, Calculate, Reclassify, Remove small patches, Polygons, Colours of the style |
   | From points and shapes | Interpolate, Heatmap, Line density, Rasterize, Distance, Shape tools |

   The shape tools get headings too: Shapes, Two layers, Joins and counts, Values of a raster. No tool is removed, and names stay where they are clear.
4. **Layers and toolbar.** A click on a row chooses the layer, and "Style", "Analyse", "Edit" and "Export" stand under it as buttons ("Table" for
   a vector layer). The menu keeps what is used less, without entries that are always grey. On the toolbar: "File", "Jobs", the view ("Zoom to all",
   "Back", "Forward", "3D", "Split"), "Measure" (length or area), "Layouts", and "View" with the rest ("Actual size", "Bookmarks", "Whole map",
   "Decorations", "Background").
5. **Units and settings.** "Units:" in "Settings": metric, or US (feet, square feet and acres, cubic yards, US tons), for lengths, areas, volumes and
   weights in the window and in reports. The numbers are converted when shown: files, JSON and Python keep their units, since scripts depend on them.
   Which foot is meant (US survey or international) is said wherever it matters. "Settings" gets sections: "Units", "Files", "Map".

3D: jobs work over the ground as the tools do, and the chosen layer is the same in both views.

### Parts (proposed order)

1. Layers and toolbar (4), and the list of tools (3): what everything else opens from.
2. The panel "Job" with "Measure stockpiles", the job that is nearly whole today, as the trial of the design. **The user tries it before the others are built.**
3. "Check accuracy" and "Compare two surveys", with their reports.
4. "Clean to bare ground", "Contours and sections for CAD" and "Make a page to print".
5. Units and settings.
6. The review of the whole: every place by keyboard alone, at a small window and at 200%, in light and dark; then the README, by job.

### Plan of part 1: layers, toolbar and the list of tools (2026-12-26)

**Done and merged on 2026-12-26** (branch `surveyor-interface-1`), all six items: `layers.rs`, `canvas.rs`, `background.rs`, `tool_list.rs` and `designer/mod.rs` in the app;
tests in `app/tests/choosing.rs`, `tool_list.rs`, `map.rs` and `designer.rs`. What turned out otherwise than planned:
- With no layer chosen, as after opening a project, the topmost one with a style is; when the chosen one is removed, the one in its place.
  A basemap that is added is not chosen, since it lies below what is worked on.
- A search also finds tools that lack their layer, grey and last, and says what they need.
- "Back to the map" stands first in the bar of "Layouts", where it is always in sight. While "Colour" is the background, its button is on the toolbar.
- The scripts of `check-window`, which press as a screen reader does, found that the new menus of the toolbar stayed open then: egui closes a menu
  by itself only at a click of the pointer. Each entry now closes its menu.
- Checked: 1727 tests on Windows; on Linux (el9) 1723 and 274 in Python, before that last fix; every job in the real window on Windows.
- Seen, not changed: the button that copies a colour in egui's colour picker shows a symbol that the font lacks. For part 6.

The draft above was checked against the code on 2026-12-26: its counts hold (28 tools, all under a heading; 16 entries in the menu of a raster).
No decision is open for this part.

1. **Before anything changes:** the clicks and fields of the six jobs are counted in the real window, on synthetic files, and written here.
   Done on 2026-12-26, with `make_jobs.py` and `jobs.ps1` of the skill `check-window`. From the layers on the map to the file, with every
   setting left as it is where that works; a choice from a list is two clicks, and naming files is counted apart:

   | Job | Clicks | Fields | Files named | Ends in |
   | --- | --- | --- | --- | --- |
   | Compare two surveys, lined up first | 16 | 0 | 2 | CSV, no report |
   | Clean to bare ground | 13 | 0 | 2 | GeoTIFF |
   | Contours and sections for CAD | 13 | 0 | 2 | two DXF files |
   | A page for the client | 12 | 1 | 1 | PDF |
   | Measure stockpiles | 10 | 1 | 1 | report |
   | Check accuracy | 5 | 0 | 1 | CSV, no report |

   After part 1: 15, 12, 12, 12, 10 and 5 clicks, since a chosen layer has its buttons in sight. The panel "Job" is what is to shorten them.
2. **The chosen layer.** There is none today: each panel has its own. A click on the name of a row chooses it, and a layer just opened is chosen. Kept
   in the window, not in projects.
   - The panel "Style" follows the chosen layer. "Analyse", "Edit" and "Export" hold forms that may be half filled in, so they change only when
     their button is pressed.
   - Dragging stays on the handle, so a click never moves a layer.
3. **Buttons under the chosen row:** "Style", "Analyse", "Edit", "Export" ("Make a file" for a live layer); "Table" in place of "Export" for a vector layer. They leave the
   "..." menu, which keeps the rest and loses what is always grey. For screen readers and tests each names its layer ("Style of hills"), since
   the panels have the same titles.
4. **The toolbar** as in the design, without "Jobs", which comes with part 2. "Measure" and "View" become menus, whose buttons show when something in them is on.
5. **The list "Tool:"** gets the field to search and the headings. A search also finds the shape tools and opens them directly. Words people use are
   kept beside each tool's name in `analysing.rs` and `shaping.rs`. Arrow keys and Enter choose; Escape closes.

6. **The bar of "Layouts"** (found on 2026-12-26): in a window 1000 wide with a panel on each side, "Export" and "Back to the map" have no room and
   cannot be pressed. It goes on in a second row, as the toolbar does.

**What it costs in tests:** about 130 places in the window tests open a layer's menu by "More for ...", and the scripts of `check-window` do too. Those that go on to
"Style", "Analyse", "Edit" or "Export" are moved to one helper first, on the window as it is, so that the change itself touches one place.

**Tests:** choosing a row and what follows it; a chosen layer that is removed; every tool found by its own name and by its words; a search without results; each
tool under exactly one heading; the whole by keyboard; a window 800 wide, where the toolbar must not cut a button off.

**To mind for part 3:** a report on accuracy would state height differences between a surface and points that may not have the same zero. Until "Height systems"
is built, the report says which systems the two files name, or that they name none.

### Plan of part 2: the panel "Job", with "Measure stockpiles" (2026-12-26)

**Done and merged on 2026-12-26** (branch `surveyor-interface-2`; 1732 tests on Windows, 1729 on Linux): `app/guide.rs` (the jobs, and steps for any of them), `guide/stockpiles.rs`, and
`summing/piles.rs`; tests in `app/tests/guide.rs`. **The user tries it before the other jobs are built.**

- **"Jobs"** beside "File" on the toolbar, and on the empty map. Only jobs that are built are offered: so far one.
- **Steps:** 1 "The surface", 2 "The piles", 3 "How to measure them", 4 "The report". The first without an answer is open, the ones before it are
  folded with their answers and can be opened again. A step that is changed asks those after it again: numbers show only while they are
  those of the answers above them.
- **What is not asked:** the surface when one layer shows heights (photos and classes do not count), and the piles when one layer has polygons. With several
  the step asks. A file opened from a step is its answer.
- **What is asked:** the density, which may stay empty. The base (the plane through each outline) and the column of the names (the one called "name")
  are under "More".
- **One state with the tool "Volume":** the job fills in the same fields, so it cannot give other numbers. So "Job" and "Analyse" are never open
  together: opening one closes the other, and each finds what the other left.
- In the real window, from the layers on the map to the report: **4 clicks and 1 field, from 10 and 1.**

**The user's answers after the trial (2026-12-26):** the steps read well; "Results" beside the total stays as it is; and "a job should allow you to
draw several different areas/piles that are related to the job, as one job may have 12 piles of material".

**Several piles drawn: done and merged on 2026-12-26** (branch `stockpiles-several-piles`; 1734 tests on Windows, 1731 on Linux): `app/areas.rs`, `Outlines::save` in the core; tests in `app/tests/guide.rs`,
`analysing.rs` and `core/tests/zones.rs`.
- "Draw on the map" goes on with the next outline after each, until "Done", Escape or another step. Each has a name that can be changed ("Pile 1"),
  shown on the map, and "Remove". One that crosses itself is not kept, and the others stay.
- One list for the job and for the tools "Volume", "Zones" and "Line up", which took one outline before.
- "Save as a layer" writes them with their names; the layer then takes their place, and its corners can be changed with "Edit". Until then
  they are lost when Geotiffy closes, which the panel says. They are not kept in projects.

### Plan of part 3: "Check accuracy" and "Compare two surveys" (2026-12-26)

Both are built on what there is: `SurveyCheck` (`surveyed.rs`), `CutAndFill` and `find_shift` (`change.rs`, `lineup.rs`), and `report.rs`.

1. **Reports in the engine**, one HTML file each, as that of the stockpiles, also for the command line and Python:
   - *Accuracy:* what was checked against what; the numbers (mean, standard deviation, RMSE, mean absolute, largest); what may explain them (the
     hints); a picture of the surface with the points in the colours of their differences; a table of the points, the furthest first.
   - *Change:* the two surveys; cut, fill and net, with their areas, and what was ignored; whether they look shifted; a picture of the change with
     what its colours mean. With outlines, the same for each area, such as each part of a site.
   - Both say which coordinate and height systems the files name, or that they name none. No verdict is given that was not asked for.
2. **"Check accuracy":** 1 "The surface", 2 "The surveyed points", 3 "What is allowed" (a largest RMSE, may stay empty; with one the report says whether it is met),
   4 "The report".
3. **"Compare two surveys":** 1 "The later survey", 2 "The earlier survey", 3 "Do they line up?" (only when they look shifted: "Line them up" writes a
   moved copy, used from there on, or "Leave them as they are"), 4 "What to ignore" (changes smaller than so much; areas, drawn or of a layer, or
   everything), 5 "The report".
4. As before, a job fills in the fields of its tool ("Check against points", "Cut and fill"), so both give the same numbers.

**What was built** (branch `surveyor-interface-3`):
- *Item 1, the reports, is built and tested* on Windows: `survey_report.rs` and `change_report.rs` in the core, with `Raster::cut_and_fill_within`
  for areas; `sample --report --allowed` and `change --polygons --report` on the command line; `sample` and `cut_and_fill` in Python. Tests in
  `core/tests/surveyed.rs`, `core/tests/change.rs`, `crates/geotiffy/tests/command_line.rs` and the Python tests.
- *Items 2 to 4, the jobs, are built and tried in the real window* on Windows: `guide/accuracy.rs`, `guide/surveys.rs` and what jobs share in `guide.rs`;
  `summing/changes.rs` and `surveying.rs` for the tools, which save the same reports; "Areas:" in "Cut and fill". Tests in `app/tests/guide.rs`.
- Clicks from the layers to the file, by `jobs.ps1`: "Compare two surveys" 6 (15 before) and now ends in a report; "Check accuracy" 4 and one field (5 before,
  and a CSV); "Measure stockpiles" 4 and one field, as in part 2.
- Found on the way and fixed: reports bore the date in UTC, tomorrow's in an American evening. They bear that of the computer now
  (`today` in `made_by.rs`, through GDAL's `VSILocalTime`).
- **Done and merged on 2026-12-26:** 1747 tests on Windows and 1744 on Linux, and 262 and 274 in Python. Not tried on macOS.

### Plan of part 4: bare ground, CAD, and a page for the client (2026-12-26)

Three jobs that share little, so each is a branch of its own, tested and merged before the next. In the order in which one feeds the next: contours
are drawn of the bare ground, and the page shows them.

1. **"Clean to bare ground"** (branch `surveyor-interface-4-ground`): 1 "The surface", 2 "What stands on it" (the widest building, and how high above the
   ground; the rest under "More"; "Find it"), 3 "Correct it" (what was found is red on the map; the brush marks more or takes marks away, with undo),
   4 "The ground" (filled from the ground around, or no data; one file).
   - The mask is a layer in a folder for temporary files, painted with the brush of the panel "Edit". It is no file to name or look after: it is hidden
     when the ground is written, seen again in step 3, and gone when Geotiffy closes, which the panel says. Projects leave it out.
     "Save as" in the panel "Edit" keeps it for those who want it.
   - In the engine, writing the ground is one step (`bare_ground.rs`): also `geotiffy ground` and `raster.bare_ground`. A wood too wide to fill from its
     edges has no data in its middle; filling with "Edit" leaves the height of its trees there.
2. **"Contours and sections for CAD"** (branch `surveyor-interface-4-cad`): 1 "The ground", 2 "The contours" (every so many metres, suggested; index lines and tiny
   rings under "More"; "Write the contours", DXF first), 3 "The sections" (may be left out: a line drawn on the map, every so many metres and so wide), whose
   DXF is written. Both are the tools "Contours" and "Sections across a line".
3. **"Make a page to print"** (branch `surveyor-interface-4-page`): 1 "What it shows" (the view of the map, or the whole of a layer), 2 "What it says" (title, and
   a line for the client and the site), 3 "The paper" (A4 or A3, or Letter and Tabloid where the region uses them; the scale: round, or as the map is seen), 4 "The page": a new
   layout with map, title, legend, scale bar, north arrow and the coordinate system in place, exported as PDF, or opened in "Layouts" to change it.

**What is built:**
- *Item 1, "Clean to bare ground":* built. The engine (`bare_ground.rs`), `geotiffy ground` and `raster.bare_ground`, with tests in `core/tests/ground.rs`,
  `command_line.rs` and `test_tools.py`; the job in `app/guide/ground.rs`, with tests in `app/tests/guide.rs`. 5 clicks and one file to name instead of
  12 clicks and two (`jobs.ps1 -Job ground`), and 100 million pixels are written in 13 seconds. What is filled is not smoothed unless asked:
  its seams hardly show. A surface that is live, has edits that are not saved or is one of several in its file is refused, with what to do.
- *Item 2, "Contours and sections for CAD":* built, in `app/guide/cad.rs`, with tests in `app/tests/guide.rs`. 8 clicks instead of 12 (`jobs.ps1 -Job cad`), and no
  field. The settings of contours are a form of their own (`ContourForm` in `computing.rs`), so that what is typed in the tool does not reach the job.
  Contours can be left out, and the size of the pixels, for smoother lines, is under "More". The chart of the sections opens and goes with its step.
- *Item 3, "Make a page to print":* built. The page itself is made in the engine (`ready_page.rs`: where everything goes on any paper, and round scales), the job in
  `app/guide/page.rs`, with tests in both and in `app/tests/guide.rs` and `scene3d.rs`. 4 clicks instead of 12 (`jobs.ps1 -Job page`), and no field that has to be filled in.
  Paper and units go by the region of the system (`region.rs`, for part 5 too): for feet, round scales are 1 inch to 10, 20 or 50 feet.
  The region on macOS (`NSLocale`) is written and not tried: it needs a run of the tests on the Mac.
  An idea, not planned: remembering the logo of the company, so that each page has it.
- **Done and merged on 2026-12-26:** 1770 tests on Windows and 1766 on Linux, and 274 in Python on Linux (not run again on Windows after item 1, as no
  Python code changed). Not tried on macOS.

### Plan of part 5: units and settings (2026-12-26)

**Done and merged on 2026-12-27** (branch `surveyor-interface-5`; 1796 Rust tests and 262 Python tests on Windows, 1792 and 274 on Linux). Code: `measures.rs` in the core,
`app/sizes.rs`, `app/settings_page.rs`, `Units` in `output.rs`; tests in `app/tests/units.rs`, `guide.rs` and `settings.rs`, and in `command_line.rs`. Seen in the real window over
files in metres and in feet: five jobs in US units, and one switched to metric, whose volume was the same. `jobs.ps1 -Units` chooses the units.

**First, a fix** (done and merged on 2026-12-26, branch `fix-heights-in-feet`; 1777 tests on Windows, 1772 on Linux before a last change to the panel "Results"): a surface on a grid in feet that does not name the unit of its heights had them counted as metres: a pile of
113 m³ on a US state plane came out as 372 m³. By the user's decision such heights count in the unit of the grid, and every result says so.
`BandInfo::height_unit` and `about_heights` in `raster.rs` decide it for all; a coordinate system with heights of its own goes before the grid.
Left as it is: a file reprojected from such a grid into one in metres does not name the unit either, and its heights then count as metres, since a file does not say
whether its values are heights. The window's note says what they count as.

**Decided by the user, 2026-12-26:**
1. Heights without a unit on a grid in feet count in the grid's unit, and results say so.
2. With "Units: US", what a tool works out is in feet, heights too: differences at checkpoints, RMSE, the depth of a cut. What the file holds stays in
   the file's unit, which is named: the value under the pointer, "Style", the legend, the heights of contours.
3. Fields take US units too: distances in feet, density in US tons per cubic yard, heights as the results beside them. Each names its unit, and a number already
   typed is converted when "Units:" changes. Heights that go into a file, such as the interval of contours, stay in the file's unit.

**Settled while planning:**
- The foot is the international one (0.3048 m), which replaced the US survey foot in 2023 (NIST, <https://www.nist.gov/pml/us-surveyfoot>, read 2026-12-26). "Settings"
  and reports say so. The two are 2 parts in a million apart, less than any number shown; coordinates are never converted.
- A US ton is 2000 pounds, 907.18474 kg.
- "Units:" converts differences, depths and heights above the ground. Elevations stay in the file's unit, to match the value under the pointer: the level of water, a typed base,
  the height at which water spills, the ground at the eye. The table of points in a report and in the window is converted whole, so that its columns can be subtracted.
- "Metric" shows results in metres too for a file in feet, and "m" where heights count as metres without saying so.
- The difference between two layers under the pointer, and what a file of results holds, stay in the file's unit.
- Files, JSON, CSV and Python keep metres. Reports follow "Units:" in the window; `--report` on the command line and in Python stays metric unless asked (`--units us`, `units="us"`).
- A new scale bar, and the page of the job, follow "Units:". Those in projects stay as they are.

**Steps:**
1. (built, 2026-12-26) The engine: a type for the two systems, with the texts of lengths, areas, volumes, weights and heights in one place, and the three reports in either. `Measures` in `measures.rs`.
2. (built, 2026-12-27) "Units:" in "Settings" (kept, at first by the region), and every number in the window through that place: `app/sizes.rs`. The fields that are compared
   with results came along: the RMSE allowed, the changes ignored and the density. A field keeps the number it was converted from, so that a change of units measures nothing again.
3. (built, 2026-12-27) The fields: their units and the conversion of what is typed. Each holds its size in metres, and the engine is asked in the unit of the
   grid or the heights. An eye over a surface in feet was 1.6 ft high before, and is 1.6 m now. Tests: `app/tests/units.rs`.
4. (built, 2026-12-27) "Settings" in the sections "Units", "Files" and "Map" (what shows behind the layers, which stays in the menu "View" too); `--units`, `units=`, documents.
5. (done, 2026-12-27) The real window in both systems, then merge.

**For part 6:** with a job open, the toolbar takes two rows in a window of the usual size, since "View" has no room. Messages and results that name metres in the engine's own
errors stay metric whatever "Units:" says.

### Plan of part 6: the review of the whole (drafted 2026-12-27)

**Decided by the user, 2026-12-27:** the toolbar is a bar across the top of the window; when the map would get too narrow, "Layers" and "Results" fold to a
strip at the left edge by themselves; "Settings" gets a section "Look" with "Theme:" (as the system, light, dark) and "Size:" (80% to 200%).

On branch `surveyor-interface-6`. Looked at first: 26 places of the window (the map, menus, jobs, panels, "Layouts", "Settings"), each at 1200 x 800 in
dark and light, at 800 x 600, and at 200% on a screen of 1366 x 768, drawn by a test without a real window, and walked through with Tab. Three of them also at the
smallest size, 480 x 320. Tools other than "Histogram", the steps of jobs after the one they open at, and 3D were not looked at yet.

**Found:**

| What | Where it is seen |
|---|---|
| With a panel open on the right, the toolbar wraps and covers the map: two rows at the usual size, five at 800 x 600, and at 200% a column over nearly all that is left of the map | Every panel and job |
| At 200% two panels leave the map 108 points of 683 | Every panel and job |
| "No layouts yet" is written one letter below the other, and the page has no room; in "Table" the features are out of sight, below the fields | "Layouts" at 800 x 600 and 200%, "Table" at 200% |
| The text of the empty map lies over the panel "Layers" at 200%, and is cut at 480 x 320 | Empty map |
| Ctrl and Plus makes the text larger and also zooms the map in to twice its scale. Nothing says that the keys are there | Map |
| Faint text has a contrast of 2.7 (dark) and 2.9 (light), warnings and links 2.8 in light; 4.5 is the least for text (WCAG 2.2, 1.4.3) | Hints, notes, answers of steps, units |
| In light, an empty checkbox (1.2) and a field (1.1) hardly differ from what is behind them; 3 is the least (WCAG 2.2, 1.4.11) | All panels |
| A panel opened by keyboard is 16 stops of Tab away from its button. After Esc in a menu, the focus is lost | All panels, menus |
| What has the focus can be out of sight, since nothing scrolls to it | "Style" at 200%, lists of tools, several panels at once |
| The title of a panel is a stop of Tab without a name, and does nothing by keyboard | All panels |

All else is in reach by Tab, and Esc closes menus and "Settings".

**Steps:**
1. (built, 2026-12-27) The toolbar and narrow windows, as decided above; the empty map stays beside the panels; "Layouts" and "Table" give their room to the page and the features.
   While the left side is folded, "Results" is shown at the bottom of the right side when it has something to say. The settings of the 3D view are in a bar over the map, so that the
   toolbar keeps its height. What selects features in "Table" is behind a button "Select features", which starts closed in a narrow window and while features are edited.
2. (built, 2026-12-27) Contrast: faint text, warnings, errors and links have at least 4.5, and checkboxes, choices and fields an edge with at least 3, in both themes, in one
   place (`app/look.rs`). Buttons have no edge: their text says what they are. egui is now also a direct dependency, for its feature `experimental`, which lets a widget be drawn so.
3. (built, 2026-12-27) Keyboard: the focus goes to a panel that is opened and back to its button when it is closed, and back to the button of a menu after Esc; what gets the focus is scrolled to;
   titles of panels are no stop; Ctrl and Plus no longer moves the map; Ctrl+S saves the project when nothing is being edited; menus show their keys.
   In `app/keyboard.rs`. The focus moves only for what a key opened, so a click still leaves the keys to the map, and a chart that is ready later takes nothing from where
   the user types. Ctrl+Shift+S saves the project under another name. While a page waits for an answer, the keys do nothing. A panel that opens on the left while that side is folded opens it.
4. (built, 2026-12-27) "Settings", as decided above; egui keeps the theme and the size, and the page scrolls in a small window. The engine's errors name lengths in metres and feet,
   since they do not know what their reader measures in, and how accurate a conversion is follows "Units:". The symbol in the colour picker is only missing in the tests: the
   program takes it from the fonts of the system (to be seen in step 7).
5. (built, 2026-12-27) The same look at the 27 other tools, four more menus, the later steps of three jobs, the split map and 3D. It found, and what was done:
   - Explanations in small letters were 9 points: 10.5 now. "Opacity" had no name beside its slider, and some questions were cut or read badly ("Where does it flow?").
   - The focus was lost in a long list of checked points and of areas of change, since egui numbers rows by their place: each row has an ID of its own (`keyboard::in_row`).
   - The bar below a narrow map drew its texts over each other: what has no room is left out, and the coordinate system takes at most half.
   - Renaming and removing a column of "Table" needed a right click: "..." beside the title has the same menu. Changing one cell still takes a double-click; "Calculate" for
     the selected features does it by keyboard.
6. (built, 2026-12-27) Tests that stay (`app/tests/every_stop.rs`): in 16 places at 200%, Tab comes around, every stop has a name and is in sight, and it looks different while it has
   the focus. The last found what the looks had missed: the map, the edges that resize panels, the line between two maps and the rows of "Table" did not show it. A ring is now
   drawn around whatever a key gives the focus, in one place (`keyboard::ring`), and a click takes it away. Contrasts in both themes are tested in `look.rs`.
7. (done, 2026-12-27) The README by job (built: the six jobs with their commands first, then the window by purpose, then the command line). The real window on Windows passed, 2026-12-27:
   the eight runs of `jobs.ps1`, `toolbar.ps1`, and a new `look.ps1` (theme and size kept after a restart, each stop of Tab named for Windows, the symbol of the colour picker there).
   All 1831 tests pass on Windows. On Linux 1827 tests and 274 of Python, and the window
   on Wayland and X11. A test of the job for CAD pressed "Go on" while the button was still moving, which failed once there: it waits now.

### How it is judged

- For each job: from an empty map to the file handed over, count the clicks and the fields that must be filled in, before and after.
  Measured in part 1 for the window as it is.
- Best of all, two or three surveyors who do not know Geotiffy try the jobs on their own data, without help. Finding them is the user's; the
  notes hold no names, places or data of theirs.

### What can go wrong (each gets a test)

- A layer that a job uses is removed, reloaded or edited halfway: the step says so, and later steps are asked again.
- Units: a volume shown in cubic yards is that of the CSV in cubic metres, converted once; heights whose band is in feet are not converted twice.
- A search that finds nothing says so; every tool is found by its own name.
- Panels of an earlier version, kept in the settings, open where they were, and the new one has a place.
- Two widgets that share an ID, as in "Analyse" before: the window tests stop at one.
- A job gives other numbers than its tool: both are run in one test and compared.

### Decided by the user, 2026-12-26

1. **A job is steps in a panel beside the map,** not a window of its own and not only a shortcut to a tool.
2. **Reports for accuracy and change belong to this phase.**
3. **Units follow the system's region at first:** US units where it is the United States, metric elsewhere; "Settings" changes them.

## Request: DJI missions and flight planning

The user's request (2026-12-23, for later): DJI WPML in KMZ files, for better editing and writing of KMZ, and with it route planning for drone
flights, mirrored from the open-source web mission planner that the user owns. Placed on 2026-12-26 with the user, in two parts. Not designed yet.

**What the code has today** (read 2026-12-26): nothing reads or writes WPML. Saving a KMZ keeps every file in it that the edit does not change
(`a_kmz_keeps_every_other_file_in_it` in `crates/core/tests/editing_features.rs`, with a made-up `wpmz/waylines.wpml`). A KMZ without a KML at its top
is refused (`features/markup.rs`: "it holds no KML at its top").

**Checked on 2026-12-27**, in missions the user exported (in `data/`, three different ones, all from mapping templates) and in DJI's documentation
(`dji-sdk/Cloud-API-Doc` on GitHub, `docs/en/60.api-reference/00.dji-wpml`; no licence is stated there):

- `wpmz/template.kml` is the plan (the area to survey, overlaps, the takeoff point for reference), `wpmz/waylines.wpml` what the drone flies: a
  `Folder` for each route, a `Placemark` for each waypoint. An oblique mission has five routes. There is no KML at the top, so `geotiffy info` refuses
  them today: "it holds no KML at its top, as a KMZ does".
- What the heights of the waypoints count from is said for each route, in `executeHeightMode`: `WGS84` (above the ellipsoid), `relativeToStartPoint`
  (above the takeoff point) or `realTimeFollowSurface`. All of the user's files say `WGS84`, so the other two are known from the documentation only.
- The template's `heightMode` says `EGM96` in the same files: it is about the heights of the plan, not of the waypoints, and must not be used for them.
- The files hold the terrain they were planned with (`wpmz/res/dsm`), and its heights are above the ellipsoid too, though the GeoTIFF does not say so:
  the waypoints lie 18.5 m above it in the middle (median) where 20.5 m was planned, and 25.2 m where 28 m was. Taken for heights above the sea,
  they would be wrong by the height of the geoid.
- **The height of the takeoff point can be wrong:** in 3 of the 46 different missions it is 0, 7.6 or 8.1 m, two of them with routes above 215 m. All three lack
  `takeOffRefPointAGLHeight`, and every file with a likely height has it. So the height counts only together with that field.
- `takeOffRefPoint` is latitude, longitude, height above the ellipsoid, in that order, while `coordinates` begins with the longitude. DJI says
  that it is only for reference: the drone counts from where it really takes off.
- The drone (99) and cameras (88 and 89) of these files are not in the documentation's tables. The planner below knows them: Matrice 4E and 4T. A number
  that is not known is shown as a number.
- (Solved in part 2.) The 3D view did not bring layers whose heights count from different things together: a mission over a surface
  above the sea would hang wrong by the height of the geoid. This phase has to solve that.

1. **Open missions** (before 0.2.0, small, after "Height systems"): the route and waypoints as a layer that is only read, on the map and over the
   ground in 3D. What its heights are relative to is always shown, and a height that cannot be placed is not guessed.
2. **Plan flights** (after 0.2.0, a large phase of its own): draw a survey area, follow the terrain of a raster, write a mission. It widens the goal from
   working with GeoTIFFs to preparing the flight.
   - **Safety:** a drone flies what is written. A wrong height reference can fly it into the ground, so each mission is read back and compared,
     and its lowest height above the terrain is shown before it is saved.

**The user's mission planner** (the user, 2026-12-27): they own `webodm-dji-mission-planner` (github.com/WinuxNomacs/webodm-dji-mission-planner), based on a lot
of testing, and much of its design is to be used for "Plan flights". Read at 2.2.0:

- **Its 43 missions** (`mission_planner/tests/fixtures/dji-kmz`, with a README of what each one is) are exports of DJI Pilot 2 and FlightHub 2 for the Matrice 4E
  and 4T. The heights of the waypoints count from the ellipsoid in 25, from the takeoff point in 17 and from the ground in 1. They hold area, oblique, strip,
  slope, geometric, patrol, Smart 3D and waypoint routes. 41 name a takeoff point, and 2 do not. A copy is in `data/kmz/planner`, for checks by hand: our
  tests still write their own.
- **A template that says `aboveGroundLevel` has waypoints above the ellipsoid** (7 files): one more reason to go by `executeHeightMode` alone.
- **`relativeToStartPoint` can hold a ground offset:** one file flies at 49.63 m where 50 m was asked, as the ground of its area lies 0.37 m below the takeoff point.
- **`drones.json`** has the numbers of 29 drones and their cameras, each with its source.
- **DJI Fly, the app of the consumer drones,** has no published format. By the planner's notes it uses another namespace (`http://www.uav.com/wpmz/1.0.2`) and
  heights above the takeoff point only. So elements are found by their names without the namespace. No file made by DJI Fly is at hand.
- **For "Plan flights":** `wpml.py` and `djifly.py` write missions, `terrain.py` follows the ground, `planning.py` and the files beside it lay out each kind of route,
  `air.py` places a route in the air. Its rule for importing fits ours: what it cannot fly again exactly is refused, with the reason.
- **Porting is allowed** (the user, 2026-12-27), under Geotiffy's licence, though the planner itself is AGPL-3.0.
- **What is ported becomes a Rust package of its own,** freely available and not only built into Geotiffy (the user, 2026-12-27): `crates/dji-mission`, with the name
  `dji-mission`, free on crates.io on that day. It is published when the user says so. A package `wpml` with the same aim is there since 2026-11-22
  (MIT or Apache-2.0, one version, 6 downloads, one author): too young to depend on, and ours rests on the user's tested planner.

**Still of use, but nothing waits for it:** a mission made by DJI Fly, and one for a drone before the Matrice 4.

### Plan of "Open missions" (2026-12-27)

**The user's decisions:**

1. **A route above the takeoff point** is placed in 3D at the file's reference takeoff point, and always says "assumes takeoff at the planned point".
   Without such a point it is only on the map.
2. **The lowest clearance above an open surface is part of this phase,** and its place on the map.
3. **The places of the photos are for a later phase.** The setting for them is shown as text.

**Design,** in three parts, each tested and merged:

1. **The engine reads a mission.** Done on 2026-12-27: `crates/dji-mission`, `features/mission.rs` in the core; tests in `core/tests/missions.rs` and
   `dji-mission/tests`. All 47 files at hand open, with every layer. The planned takeoff point is a layer too. A KMZ with `wpmz/waylines.wpml` opens as layers that are only read: "Routes" (a line for each, with its length worked out
   by us, speed and what its heights count from), "Waypoints" (number, height, speed) and "Survey area" from the template. Heights above the ellipsoid
   get a system of three dimensions, so that "Convert heights" and everything else that names heights works with them. A height mode that is not known is
   said, and those heights are not used. A KMZ with a KML at its top opens as today. In `info`, Python and the window.
2. **On the map and in 3D.** Done on 2026-12-28. Each route of a mission with several has a colour of its own, and its waypoints the same one. In 3D, heights that say what they
   count from are brought to those of the surface, for every layer and in its unit (`over_surface.rs` in the core). When the surface does not say it, a mission lies on the ground and the
   bar over the map asks ("The ground counts from:"); other layers stay as they were. The answer belongs to the layer of the surface and is kept in the project (`heights_from`,
   version 10), also from Python. A model that is not on the computer is downloaded with a button there. Heights above the takeoff point are added to that of the planned one when the
   layer is read, so everything that uses heights has them, and the column `assumes` says so, as the 3D view and the notes of a picture do; without a height that can be trusted
   the route is only on the map. `realTimeFollowSurface` follows the surface between the waypoints too, every 2 m or more, and is left out where the surface has no data.
   Tests: `core/tests/missions.rs`, `core/tests/projects.rs`, `app/tests/scene3d.rs`, `app/tests/every_stop.rs`, `scene/src/picture.rs`, `python/tests/test_maps.py`. Real missions were looked at
   in the window over a made-up surface. Windows 1919 and Linux passed whole. Not tried: the download button against the real server, and macOS. Part 3 can use `SurfaceHeights::over` and the answer.
3. **Clearance.** Done on 2026-12-28. The lowest height of each route above a surface, measured along the whole line and not only at the waypoints, since the ground can rise
   between two. Where the surface has no data it says how much of the route was not checked. It is a check of the plan, not a promise that a flight is
   safe: turns are flown as curves, and a route above the takeoff point moves with it.
   `clearance.rs` in the core, `geotiffy clearance`, the tool "Clearance of routes" in the panel "Analyse" (`app/clearing.rs`), `Raster.clearance` in Python.
   The full runs passed on Windows (1937, Python 271) and Linux (1933, Python 283). All 47 real missions were measured over made-up surfaces: 49 routes above
   the ellipsoid came within 0.12 m of a calculation of its own with numpy, and none took longer than half a second. The tool was used in the real window with one of them. One of
   the 47 follows the ground, so such a file is at hand. Not tried: macOS, a mission over a real surface of its site, and a file of DJI Fly.
   Not asked for, but near: the highest height of a route above the ground, for legal limits.

**Tests** write their own missions, with made-up places: each height mode, five routes, latitude first in `takeOffRefPoint`, a damaged zip, a file with too
many waypoints, a DTD in the XML. Clearance is checked against a surface whose answer is known by hand.

## Planning: a folder of tiles as one layer

Agreed on 2026-12-28. **The user's decisions:**

1. **A folder becomes one layer.** When several files opened together lie side by side and match, Geotiffy asks once: one layer, or one each.
2. **Tiles that do not fit are left out and named,** with the reason. The largest group that fits becomes the layer.
3. **Its values are only read in this phase.** To edit, "Export" makes one file of the tiles first, and the panel says so.
4. **A raster can be exported as a folder of tiles** too, as the last part: in "Export", as a command and in Python.

**What the code has today** (read on that day)

- `geotiffy merge` makes one file from several, with all of them open at once. Its rules say which files fit together: `arrange` and `Choice::of` in `convert.rs` and `sheets.rs`.
- A live layer is a virtual raster that this program writes into a temporary folder. It is a `Raster` like any other, so drawing, styles and most tools read it without
  knowing. Only what needs a file of its own refuses it: editing, "Clean to bare ground", and keeping a style beside it.
- A raster of 50 million pixels or more without overviews gets them on opening, in a file `.ovr` beside it, or in a temporary folder when that cannot be written.
- A folder that is dropped on the window goes the way of a file. Several files that are opened together become a layer each.
- Projects are at version 10.

**Trial** (400 made-up tiles of 2000 x 2000 pixels in three bands, JPEG, 53 MB in all; with rasterio's GDAL 3.12.2, not ours; code deleted)

| Overviews | The whole map at 900 pixels | Making them |
|---|---|---|
| One file for all tiles | 0.01 s | 23.5 s |
| In each tile | 0.29 s | 7.6 s (8 threads) |
| None | 1.36 s | - |

A part of 900 pixels at full detail took 0.01 s or less in each case, and reading what the 400 files say about themselves 2.8 s. Real tiles hold more, so the differences grow.

**Design**

- **In the engine:** `Tiles`, made from a list of files. It reads what each says about itself, checks that they fit, and writes a virtual raster of our own over them into a temporary
  folder. Virtual rasters and tile indexes of others stay refused, since one file could name any other. GDAL keeps a limited number of files open, so 1000 tiles are no problem as
  they are for `merge`: to be tested, also with several threads.
- **Fitting:** the same coordinate system, bands, kind of number, scale and unit, as `merge` asks. Where two overlap, the later one by name lies on top, and shows the other where it has no data.
- **One overview file** for all tiles, in their folder, made on opening as for a large file today; in a temporary folder when that one cannot be written. It is old when a tile is newer
  or the list of tiles has changed.
- **In the window:** one row in "Layers", with the number of tiles. "About" lists them. A tile that is gone or damaged is named, and the others stay.
- **In a project:** the folder and the files in it that make the layer, a new kind of content (version 11).
- **Everywhere:** commands and Python take a folder where they take a raster, so `geotiffy info tiles/` and `geotiffy.open("tiles/")` work.
- **3D and later remote files:** a layer of tiles is a `Raster`, so 3D reads it as any other. A list of files is also what remote tiles would need.

**Parts:** 1 the engine, commands and Python; 2 the window and projects; 3 writing a raster as tiles.

**Part 1 is done (2026-12-28).** `TiledRaster` in `crates/core/src/tiled.rs` (tests: `crates/core/tests/tiled.rs`, against what `join` writes from the same files);
`Raster::open` takes a folder. The commands open rasters through `crates/geotiffy/src/sources.rs`, which notes each file left out; `info` lists them
(test in `command_line.rs`). Python: `Raster.tiles`, `Raster.left_out`, the warning `LeftOutTiles` (`crates/python/tests/test_tiles.py`). Editing refuses a folder and says what to do.
What differs from the design: GDAL is built to refuse a named overview file, so each level is a virtual raster of our own. Reading 300 tiles with 8 threads works,
since GDAL keeps 100 files open at most. Checked on Windows (1952 Rust tests, 274 Python) and Linux (1948 and 286).

**Part 2 is done (2026-12-28).** In the window: `crates/geotiffy/src/app/tile_folders.rs` (the question, the menu, a dropped folder) and `LayerFile` in `app/files.rs`; tests in
`app/tests/tile_folders.rs`. The question comes only for files that lie side by side (`TiledRaster::lie_side_by_side`), so two surveys of one place open as before.
Projects (version 11): `tiles` in `LayerContent::File`; a name that leads out of the folder is refused; pictures and maps note what is left out (tests: `core/tests/tiled.rs`).
Python: `Layer(tiles=...)`. A layer keeps the tiles found when it was opened until "Reload". Tiles that are named but are not the whole folder have overviews of their own,
`geotiffy-tiles-<mark>.ovr`, which stay in the folder when no project uses them any more. Checked on Windows (1962 Rust tests, 276 Python, and the real window with
eleven made-up tiles) and Linux (1958 and 288).

**Part 3 is done (2026-12-28), and with it the phase.** `convert_split` and `join_split` in `crates/core/src/split.rs` (tests: `core/tests/split.rs`, against the one file
that `convert` or `join` makes). `--split PIXELS` and `--tile-name` for `convert`, `merge` and `stack`, since the command `split` cuts features; `split=` and `tile_name=` in Python;
"A folder of tiles" at "Make:" in the panel "Export". Tiles are named by column and row from the top left (`ortho_c02_r11.tif`), those without data are left out, and only a new
or empty folder is written. When pixels change, the whole result is made first and then cut, since what stands for no data and a stretched range follow from all pixels.
Timed with 16000 x 16000 made-up pixels in three bands: 5.5 s for 16 tiles, 7.9 s for one file. When the folder becomes a layer and is large, its overviews are written into it
(`geotiffy-tiles.ovr`), as beside any large file. Checked on Windows (1977 Rust tests, 278 Python, and the real window) and Linux (1973 and 290).

## Planning: one ground for the whole map

Asked for by the user on 2026-12-31, and built from the same day. On the orthophoto of a survey they expected the heights of the surface model under it to count: "as if the image was
overlayed on 3d height/depth/terrain model, making the tops of trees/buildings/objects clear". Built as designed below. The 3D view was nearly flat, and "Fill with water" said that there are no heights.

**What was found**

- The 3D view already lays every layer over one ground. Drawn over the surface model, the user's orthophoto shows each treetop. But the view chose its ground when it was
  switched on, and kept it when a surface model was added afterwards: the reflectances of the orthophoto, from 0 to 1.
- The tools chose for themselves: the uppermost raster that is shown, which is the orthophoto. The second surface of "Volume" and "Cut and fill" was chosen in the same way.
- The user's planner for WebODM has one ground for its 3D view, its tools and the height at the pointer. It is under the AGPL: its behaviour is followed, and none of its code is copied.

**Design**

- **The map has one ground**, a raster. Geotiffy finds it: never a picture (three bands or more), rather one with a unit of length or a name such as DSM, DTM or DEM, and rather a file
  of heights than shades, bytes or a live layer. Among equals, the uppermost that is shown.
- **It stays** once the 3D view or a tool uses it, so that a result laid on top does not become the ground, unless it does not look like heights and a layer that does is added.
- **The user can say it:** in the menu "..." of a layer, or by "Heights from:" in the 3D view. With two views, "Heights from:" is for that view only. What the user says stays, and
  is kept in the project.
- **The tools that work on heights start with it**, shown or hidden, and offer the others. One chosen there counts for these tools only, and the choice for the tools
  about values, such as "Histogram", is another one.
- **A click on the map** tells the height of the ground too when its layer is hidden.
- **With pictures only,** "3D" says that a layer with heights is missing, in place of a flat view.

## Planning: properties, water and findings

Discussed with the user on 2026-12-31, and nothing of it is built. It sets the order after "One ground". Each phase is still planned in detail with the user before it is built.

**What it is for (the user):** abilities "which can be used to protect property and areas on the maps are directly useful to the surveyor and the property manager they represent".
Drone surveyors who are no survey engineers have to find these tools easy, and engineers still useful.

**What the user told us**

- Every job starts with a drone survey, with normal and thermal photos (Matrice 4E and 4T), from 100 to over 2,000 of them. They are processed in WebODM today.
- They deliver flooding and measurements about equally. The area shows how large a flood is; its height and depth show the water against a thing such as a retaining wall.
- Clients get marked-up photos, maps and written reports, in a mix, and a WebODM that they can only view, which is "extremely lacking in many areas". Reports serve compliance and action
  items. Clients with an engineer work with the data themselves. Clients use the flat map and the 3D model, both.
- Thermal photos serve many ends: moisture in roofs, drainage, solar panels, leaks of heat, cold and air, damp insulation, power lines (under 90 C at full load), crops, invasive plants,
  livestock (number and health) and wildlife.

**Decided by the user (2026-12-31)**

- Point clouds come after the work on water and properties. This changes their decision of 2026-12-30, which put point clouds first.
- Geotiffy stays one program that needs nothing else, for all work with existing files. What makes maps out of photos may be an optional download, which Geotiffy fetches and sets up
  by itself when it is wanted.
- The order below is written down with the user's yes.

### The order

1. **Ponding map:** where water stands, where it flows, a slider for rain, and a check for ice on paths.
2. **Findings:** one list of what was found, with a report, and "Pack to share".
   - **Then ["Geotiffy for AI agents"](#geotiffy-for-ai-agents-asked-2027-01-01), parts 1 to 3** (the user, 2027-01-01), after the release.
   - **Then release 0.3.0** (the user, 2027-01-01), before "Create a map from photos": with all seven parts of "Findings" done, it is a whole inspection for water, from the survey
     to the client's report. The tag and the release need the user's yes, as always. [What its review has to cover](#before-030).
3. **Create a map from photos,** with ODX as the optional download.
4. **Single thermal photos:** temperatures and limits, kept as findings.
5. **Measure a property,** with its heights compared to those of water.
6. **Open 3D models:** those with pictures on them, from ODX and WebODM.
7. **Save as a web page,** with the map and the 3D model, in place of a WebODM that can only be viewed. On 2026-12-16 a web page for sharing was decided
   against; what clients get today is why it is back.
8. **Ground from the web:** the storm needs it, for rain that comes from uphill, outside the survey.
9. **Storm over time:** with drains that work or are blocked, walls, and fixes to compare.
10. **Thermal maps.**
11. **Point clouds** ([planned](#planning-point-clouds)).

["The README and the splash image"](#the-readme-and-the-splash-image-asked-2027-01-01), asked for on 2027-01-01, comes some time after "Geotiffy for AI agents": its place is the user's to say.

### Before 0.3.0

The review before the release branch (skill `package-release`) covers these as well:

- **Two checks of "One ground" that were not done** (merged 2026-12-31, `0369e18`; the user, 2027-01-01):
  1. The real window on Linux (WSL): an orthophoto over its surface model in 3D, and "Fill with water" from it. Only the automated tests ran there; `check-window/ground.ps1` does this on Windows.
  2. The Python test of the ground in `crates/python/tests/test_maps.py` was never seen to fail: break the code that it covers on purpose, see it fail at its own assertion, then restore it.
- The window of "Findings" on macOS (WSL was done in part 7, with `findings-wsl.sh`), a zip of "Pack to share" opened on a Mac (Explorer was done in part 7), and a real photo of a phone,
  upright and on its side, which the user offered to take (2027-01-02). The report printed from a browser other than Edge.
- The upgrade from 0.2.0, with a project and settings written by it.

### The review before 0.3.0 (started 2027-01-02, branch `review-0.3.0`)

Everything since 0.2.0 (110 commits) is read by six fresh reviewers, each in one area: the engine for water, water in the window, the engine for findings, "Pack to share",
the panel "Findings", and commands, Python and documents. Each point is checked by me before it is corrected, with a test that fails first.

**The owed checks**
- Done: the ground in the real window on Linux (WSL). A made-up photo over its surface model (`make_ground.py`) shows in 3D with the shape of the surface, "Heights from:" says
  "surface", and "Fill with water" on the photo finds the hollow with "Heights: surface". New script `ground-wsl.sh`; `ground.ps1` passes on Windows with the same sample.
- Done: the upgrade from 0.2.0 (`upgrade.ps1`, with the zip and the wheel of the release, checksums right): 0.2.0 sets the light theme and 125 % and closes, the new
  program starts with its settings on a project that 0.2.0's Python wrote, shows both layers, and saves the project. Both exit codes 0.
- Done: the Python test of the ground (`test_a_project_keeps_the_ground_that_was_said_in_the_window`) fails at its own assertion when `open_project` takes the wrong layer
  for the ground, and passes with the code restored.
- Open, for the user: the window of "Findings", a zip of a pack and the kinds of files on a Mac; a real photo of a phone; the report printed from another browser than
  Edge (Firefox and Brave are on this machine, but printing from them without a person needs a local driver that listens, which needs the user's yes; Safari can do it in the Mac session).

**What the six reviewers found, and what became of it** (48 points; no crash of the program on a damaged file, no wrong exit code, no broken JSON)

Corrected, with tests that were each seen to fail on the code before, at the assertion meant for it (commits `44c7c6c` and those after it). Without a test: the
sharper picture asked for with every frame and tried again with new ponds, the wording in inches, an empty range of steps in `flow/rain.rs`, and the documents:
- The engine for water: an endless loop on a surface of more than 25 million pixels whose pixels are coarser than the cells of the work; the water that leaves a pond
  counted its largest exit only, and is now the sum over all; soft ground from a picture of fewer than three bands says so.
- Water in the window: a stroke on soft ground dropped the ponds and found them from the beginning; a surface read anew (overviews done) sent the job back to its first step
  and lost what was seen on site; "Take what was seen on site" lost the depth of the chosen pond; after a finding that was stopped, the sharper picture was asked for with every frame;
  a part that could not be made sharper is tried again with new ponds; "over the last half metre" is in inches for US units.
- The engine for findings: another table or layer in the GeoPackage is named in `not_kept`, as columns are; a column of dates is read; photo names that end in a dot are refused;
  the longitude and latitude of the CSV have 8 decimals; a picture that claims more than 400 million pixels is refused; PNGs with a palette or of 16 bits show their colours;
  a blur covers its whole box; the marks of a photo are found by any spelling of its name on Windows; a file named as marks are is not taken for a photo.
- "Pack to share": only the style, overviews and mask of a file go along by name (before, everything that began with its name); a folder of tiles whose name is a number no
  longer clashes; a blur drawn while the pack is written stops it; a KML that names pictures gets a note; the file of findings counts for "on other computers"; the command notes
  files from outside the folder of the project.
- The panel "Findings": a save that failed is tried again at exit, at a pack and with the next change; Ctrl+Z in a field stays with its finding; one field that is refused no
  longer holds back the others; photos offered by place follow their finding when another is deleted.
- Commands, Python and documents: a report or table that exists is refused before findings change, and the report of `ponds` before its result is written; `marks` refuses what is
  no photo, takes places that start with a hyphen, wants `--longest` of 1 or more, and `--clear` takes away marks that are damaged; places are listed to a millimetre;
  `photo_folder` gives text in Python; `docs/command-line.md` lists `ponds`, the key `findings` of a project and the rule for what goes beside a file.

Left as it is, on purpose (small, or a decision for later):
- Pack: a layer's file is not checked to be a map file (the note and the list say where files come from); sidecars of the sources of a VRT and `.csvt` do not go along; two names
  that differ by capitals only clash on Linux.
- Findings panel: a project whose file of findings is missing loses the link at the next save; the large photo is only drawn while a finding is chosen; renaming a level needs
  the field to lose the focus; the distance in the list of offered photos is always in metres.
- Water in the window: a taking that lands on another surface; the slider of a hollow without depth; "Zoom to the water" in 3D; the ground chosen from a layer that is gone.
- Commands and Python: the kinds of files on a Linux desktop (`text/csv`, `.ndjson`, `.xyz`) are untried on a real desktop; `ponds(picture=)` without `soaks` is ignored;
  `nearest(nan)`; saving findings under another name leaves the photos behind; `soft-ground` and `marks --save` go by the content they write and not by the ending of the name;
  the wording of the note for `--rain 0`; a level named `none`; copies left by a `--photo` that failed later; `ponds` has no warning for three bands; two JSON keys undocumented.
- The engine for water: extremes of Float32 print as Infinity; a depth of `-0.0`.

**Checks** (2027-01-01 by the clock of the machine, on the branch before the merge)
- Windows: 2,239 tests of `cargo nextest run --release --locked` pass, 299 of the Python package (14 skipped); clippy, fmt, ruff and mypy clean.
- el9 container: 2,234 Rust tests and 312 Python tests pass.
- The whole Python suite found one fault of the corrections themselves: the check for other tables opened a file of findings named from the current folder at the root
  of the drive. Corrected in `database.rs`, with a command test of relative names. 0.2.0 was not affected (tried with its program on an MBTiles file).
- The real window on Windows: `findings.ps1 -Photos`, `ponds.ps1` and `ground.ps1` all end with what they expect and exit code 0; the pictures were looked at.
- The real window in WSL: the pack made on Windows opens with its four findings, the photo shows the blur in its pixels, and a drag draws a second arrow
  (`findings-wsl.sh`, whose click now goes to the fourth mark, where this pack has it).
- The branch's changes hold no names, paths or places of the user.

**What is left for 0.3.0,** with the user: the Mac session (tests, the window of "Findings", a zip of a pack, the kinds of files, the report printed from Safari), a real
photo of a phone, then the branch `release/0.3.0` (version, lock file, the section of the changelog), its checks, and the tag, which needs the user's yes.
The upgrade from 0.2.0 was rehearsed before the corrections: run `upgrade.ps1` once more on the release branch, since the code changed.

### Geotiffy for AI agents (asked 2027-01-01)

**The request:** someone lets an AI agent, such as Claude, do work with Geotiffy: look at an orthophoto and its surface model, and make a report. Does that need a module of its own: an
MCP server, agent skills, or another form?

**Who it is for, corrected by the user (2027-01-01):** Geotiffy is for drone surveyors and aerial inspection operators. AI is not the focal point and must not overshadow that. It is a
critical set of features: everything Geotiffy does can be automated through code or through an agent, which makes it the best choice for GIS work with an agent, and easier to reach for the
people it is for. "At AI's fingertips, for maximum control and optimal results." So: the window and the jobs stay what phases are designed around; every feature stays reachable from the
command line and Python (the rule "One engine"), and this phase makes that reach good for an agent. It does not change who the later phases are built for.

**What it builds on** (in the code today): every feature is in the engine, so the command line and Python reach what the window does; the commands have `--json`, fixed exit codes and
`docs/command-line.md`; `geotiffy picture` and the 3D picture give an agent something to look at; long work reports through `job.rs`.

**A first answer, not researched yet** (from what is known of agents, to be vetted from primary sources when the phase is planned): an agent that can run commands needs no server. It
needs to know that Geotiffy is there, what to call, and to see results. So the smallest useful form is instructions, not code: an agent skill and a page for agents that ship with the program. An
MCP server is for agents that cannot run commands (chat apps on the desktop), and could be the same program (`geotiffy mcp`, over stdin and stdout, so no listener on the network and still one file).

**Proposed parts**
1. Research, with dated evidence: what the main agents read and how (skills, `AGENTS.md`, `llms.txt`, MCP), and a trial: an agent with only the installed program and its help does a whole
   inspection for water. What it gets wrong or cannot find is the list of work.
2. What the trial shows as missing in the commands: most likely one command that says what a file is and what can be done with it, JSON wherever it lacks, pictures sized for a model,
   and errors that say what to do next.
3. The instructions: a skill (and what other agents read) that `geotiffy` itself can write out or install, kept in step with the commands by a test, as the guide's examples are.
4. Only if part 1 says so: `geotiffy mcp`. Files an agent names are untrusted input as they are now; what it may write and where needs rules (never over a source file, as everywhere).

**Decided by the user (2027-01-01):** parts 1 to 3 come right after 0.3.0, before "Create a map from photos", since they are small and every later phase then comes out ready for agents. Part 4 as the research says.

**Open decisions (the user's):** whether the window gets anything of it, or
stays the place to look at what an agent made; a new dependency for MCP needs the user's agreement, as every one does.

### The README and the splash image (asked 2027-01-01)

A later phase: the README and the splash image say what Geotiffy is good at more exactly. Corrected by the user (2027-01-01): it leads with whom Geotiffy is for, drone surveyors and aerial inspection operators, and what they get done with it. AI is one strength among them, pitched
without overshadowing: designed by AI, with AI support and full programmatic access in mind, so that any of it can be automated through code or an agent. It comes after "Geotiffy for AI agents", so that it claims only what was tried. To settle when planned: which strengths lead (one file to install, files larger than memory, jobs
for surveyors, agents), which pictures, and that every claim has a check behind it.

### Ponding map

- All low spots as a list, by size and depth. A slider hides the tiny ones.
- **It says what it could not see:** ground under trees and roofs is faded or hatched, as "not seen from above", as are the weak edges of a survey. Trees are taken away, buildings stay.
- "Water can leave here": a click for a drain or a gap that the survey does not show.
- Each pond is confirmed or rejected, with the depth seen on site.
- **It gives the cause,** not only the water: "Water is held here because the next slab is higher." The cause points to the fix.
- Ponds on paths are marked as places for ice, and steps between slabs as places to trip.
- Builds on `flow/`, `water.rs` and the panel "Water flow".

### Plan of the ponding map: the job "Find standing water" (2026-12-31)

A job in the panel "Job", beside "Measure stockpiles". Parts 1 to 3 are done and merged (2026-12-31). Part 4, the window, is done and merged (2026-12-31): the picture in the core (`crates/core/src/pond_picture.rs`), the job with the ponds on the map and in its list (`crates/geotiffy/src/app/standing.rs`, `guide/water.rs`), the two sliders, drains and the brushes (`guide/pond_tools.rs`), saving as a layer, a sharper picture of what is in view, and the water in 3D. Tests: `app/tests/standing.rs`, two in `app/tests/every_stop.rs`, and `crates/core/tests`. Checked on Windows (2,124 passed, Python 285) and in the el9 container (2,118 and Python 298 before the last fixes, then the program's own tests again), and in the real window with the new `ponds.ps1` of the skill `check-window`, which showed three things the tests had not: the list was wider than the panel (its areas are whole numbers now, and the titles of the groups lie across the row), the unit after "Hide smaller than:" went to the next line, and buildings were shown in the colour and under the name of trees while corrected. All three are fixed. Not timed yet on the trial files: the picture and the slider in the window. Next: part 5 (confirming, the report, the guide), planned with the user first.

**Decided by the user (2026-12-31)**

- It shows every low spot full at first, the worst case. The slider "Rain:" then goes down to an amount, and shows which spots fill and which stay partly empty.
- All rain runs off at first. A second slider, "Soaks into soft ground:", lowers that for lawns, told from paving by colour, and corrected by hand. It is an estimate of the user, and called one.
- Water on roofs is part of it. The list has three groups: "On the ground", "Against a building" and "On a roof".

**What there is to build on:** `flow/` fills hollows of a layer of any size over tiles, and gives directions and drained area. `FlowField` keeps them, but measures a hollow only on the way of the
water from one place: no list of all of them. "What is not ground" (`ground.rs`) takes off trees and buildings alike. `report.rs`, the job panels (`app/guide/`), feature layers with their table, and
the ground of the map are used as they are.

**Trees from buildings: tried on the trial's surface** (at 10 cm, in Python, the code not in the repository)

- What stands over 30 cm above the bare ground is a building where it is smooth (within 5 cm of a plane, over 0.9 m) and not green, on more than 1.5 m2. It then grows to the edge of the roof, and
  holes such as chimneys belong to it. All else that stands is taken for a tree.
- Two pitched roofs and a garden shelter came out whole. Trees and bushes were told from them, one that touches a roof too. Without the colours the roofs were nearly the same (216 in place of 213 m2), so a surface alone may do.
- A first rule, by smoothness alone and without growing, cut the edges of roofs and a chimney away, and made a false pond 7.7 m deep. So buildings have to be kept whole.
- With the better rule: 53 ponds of at least 0.25 m2 and over 2 cm deep. 33 of them were seen from above, 9 touch a building, none is on a roof. The deepest is 0.76 m, where the surface as it is gave 5.9 m.
- **Not known:** flat roofs, large trees with smooth crowns, hedges, cars, winter. One survey is no proof: made-up surfaces of each kind become the tests, and the user can correct each thing with a click.

**Design**

1. **The surface for water:** trees off, buildings kept, and a mask of what was "not seen from above": under trees, and the edge of the survey. Shown hatched.
2. **All hollows at once:** place, deepest point, depth, area, volume, the height at which it runs over and where, its group, how much of it was not seen, and its cause. Hollows within hollows are kept as a tree,
   as rain needs it. "Hide smaller than:" hides by area and depth; what it starts with is measured first, against the noise of real surfaces.
3. **The cause,** from the ground around the place where it runs over: a step ("the next slab or edge is higher"), a rise ("the ground rises towards ..."), or a building or wall. Where the ground was not seen, no cause is given.
4. **Rain:** each hollow gets the rain of the land that drains to it; a full one runs over into the next, and two full ones side by side become one. The method is published as Fill-Spill-Merge (Barnes, Callaghan and
   Wickert, 2021, [Earth Surface Dynamics 9, 105](https://esurf.copernicus.org/articles/9/105/2021/)): own code from the paper. Once the tree is made, the slider needs no new pass over the raster.
   It has no time and no speed, and the job says so.
5. **"Water can leave here":** a click for a drain or a gap. The water of that place leaves the layer, and the hollows it changes are worked out again. Pipes from one place to another wait for the storm.
6. **Each pond can be confirmed or rejected,** with a depth measured on site and a note. "On a path" marks it as a place for ice. Kept as a GeoPackage of polygons with columns, a layer like any other, which "Findings"
   can take over later.
7. **The report:** a map, the ponds with depth, area, volume, cause and state, and what was not seen. It says that it is a look at the shape of the ground, no study of drainage.

**Parts**

1. ~~Trees and buildings~~: done on 2026-12-31. `not-ground --kinds` marks trees and buildings apart, and `ground --keep-buildings` takes off all but the buildings; the same in Python. Told by
   smoothness alone, so no colours are needed. Code: `buildings.rs`, `ground.rs`, `bare_ground.rs` and `edit_marked_as` in the core; tests: the module `yard` in `core/tests/ground.rs`, `command_line.rs`,
   `python/tests/test_tools.py`. On the surface of the trial: 1.7 s to mark and 5.2 s to take off, 218 m2 of buildings and 390 m2 of trees, no building changed. Bushes under 0.5 m stay, and what is filled
   under trees shows streaks, which can hold false ponds: they count as not seen. "What was not seen" is moved to part 2, which uses it.
2. ~~The list of hollows~~, with causes, drains and what was not seen, over tiles: done on 2026-12-31, and the full suites pass on Windows and Linux. `geotiffy ponds`, and `raster.ponds` in Python. Code:
   `flow/ponds.rs` and `standing_water.rs` in the core, `ponds.rs` in the program; tests: `flow/tests.rs` (against a plain version, in tiles of any size), `core/tests/standing_water.rs`, `command_line.rs`,
   `python/tests/test_measuring.py`. On the trial at full detail, 2 cm: 6 s, 114 ponds, 78 of them mostly seen. The usual limits of 2 cm and 0.25 m2 stay: with 1 cm there are 17 more seen
   ones that hold 1% more water. The cause is that of the place where a pond runs over. On the paved path that is at the edge of the lawn, which rises too gently for a step, and not at the joint of the slabs measured with a tape, over which water would
   run later. A step has to rise 1.5 cm at once and level off behind: without that, noise made 35 steps where there are 13 now. No cause names a wall, since water never runs over one first.
3. ~~Rain, with soft ground~~: done on 2026-12-31 (branch `standing-water-3`), with all suites passing on Windows and Linux. `geotiffy ponds --rain MM --soaks PERCENT --picture FILE`,
   `geotiffy soft-ground`, and the same in Python. Code: `flow/rain.rs`, `rainfall.rs` and `soft_ground.rs` in the core, `ponds.rs` and `soft_ground.rs` in the program; tests: `flow/tests.rs`
   (against a plain version that moves the water one body at a time, in tiles of any size), `core/tests/standing_water.rs`, `command_line.rs`, `python/tests/test_measuring.py`.
   - **The tree over tiles is exact,** and nothing is worked on coarser. Each tile keeps only those passes between its waters that its own shortest tree needs, and the tree of the layer comes
     from these. More than 10 million lowest places are refused; 116 million pixels of a forest have about 0.4 million.
   - **Fast enough for a slider:** on the trial 0.3 s to prepare and 3 ms for each amount of rain, on the forest 4 s and 80 ms.
   - **Small hollows hold water too.** On the trial they take up about 0.5 mm of 25 mm of rain, about what a real surface does.
   - **For the slider "Rain:"** on the trial, 2 mm fill 49 of 114 ponds, 10 mm fill 100 and 25 mm 110. So what matters lies below about an inch.
   - **Soft ground is what is green:** the index ExG, which Geotiffy had already, over cells of 25 cm, from 0.05 on. On the trial's picture, paving lies near 0 and grass from 0.1 to 0.4, and the walk, drives,
     patio and roof came out right. Not known: dry grass, winter, bare soil. Trees count as soft. "Soaks into soft ground:" is a percentage, and only of the rain that falls there.
   - **With the real picture of the trial,** two thirds of the ground count as soft. Of 25 mm of rain, all 114 ponds get some water; with half of it soaking in, still all, and with all of it soaking in, 87. In each case what fell is what
     stands, soaked in and left. The command takes 8 to 12 s there, most of it to find the ground, the buildings and the ponds.
4. **The window:** the job, the ponds on the map and in 3D, the list, the sliders, the clicks.
5. **Confirming, the report,** the guide and the README.

**Plan of part 4, the window (drafted 2026-12-31, branch `standing-water-4`)**

What the user does, in the panel "Job", under "Find standing water":

1. **"The surface":** chosen as in the other jobs, and the only one with heights is taken at once. The button "Find standing water" starts the work, with its progress and "Stop".
2. **"Where water stands":** the result, and where the user stays.
   - **On the map:** the water in blues by its depth, on one scale for all ponds, so that the dark ones are the deep ones. The largest have their number and depth, the others when they are chosen. Hatched where
     the ground was not seen.
   - **In 3D:** the same water, each pond flat at its own level.
   - **"Rain:"** a slider whose right end is "Every low spot full", where it starts. Left of that it has an amount, from 0 to 100 mm or 4 inches, in round stops, with more than half of them for the first 25 mm or inch, where most of the change is.
     An amount can also be typed. Beside it stands "All at once: this says nothing about how long it takes".
   - **"Soaks into soft ground:"** 0 to 100 %, there once an amount of rain is set, and called "your own estimate". It takes a picture in colour that lies over the surface, and says which. "Show soft ground" puts it on the map in green, and the brush
     paints "Soft" or "Paved".
   - **One line on the water:** how much fell, stands, soaked in and ran off.
   - **The list,** in the three groups, each with its count: number, depth, area, volume and how full. A click goes to the pond, and a click on the map chooses it in the list. Below it stands all about the chosen one: what holds the water, where it runs over,
     how much land drains to it, and how much of it was not seen.
   - **"Hide smaller than:"** depth and area, from 2 cm and 0.25 m2. It says how many are hidden.
   - **"Water can leave here":** then a click on the map sets a drain, and another one on it takes it away. The ponds are found again, which takes about 1 s on the trial.
   - **"Correct trees and buildings":** shows what was found on the map in two colours. A brush paints "Building", "Tree" or "Ground", with undo, as in "Clean to bare ground". "Find the ponds again" then does so.
   - **"Save the ponds as a layer":** polygons with their columns, full or after the rain that is set.

How it is built:

- **The slider does not read the raster again.** The engine gives a picture of the area once (at most 2048 cells along a side): for each cell its hollow and its height. Any rain then colours it from the tree, which takes milliseconds. Zoomed in, a sharper
  one is made of what is in view. Numbers never come from the picture.
- New in the core: that picture, the pond at a place, and the water in 3D. All else is in `standing_water.rs` and `rainfall.rs`. New in the program: `app/guide/water.rs` for the steps, and `app/standing.rs` for the work in the background and the drawing.
- Everything that is worked out belongs to one surface, its version and its marks. When one changes, the old ponds go at once. The work can be stopped, and only the newest answer counts.
- Marks and soft ground are files of the job, as in "Clean to bare ground": they go when Geotiffy closes, and belong to no project. Kept results are the saved layer, and in part 5 the confirmed ponds.
- Sizes are metric or US, as everywhere. All of it works with the keyboard, and has names for those who hear the window.

Measured on the trial (8 million pixels): 4.4 s for all of it, 0.9 s for what a new drain repeats, 3 ms for each amount of rain. The time of the picture is not measured yet. 36 of the 114 ponds lie mostly where the ground was not seen, with 30% of the water.

In steps, each tested and committed: (a) the picture and the pond at a place in the core; (b) the job with the surface, the ponds on the map, the list and the clicks; (c) the two sliders with soft ground; (d) drains and correcting; (e) 3D, saving, the keyboard and a look at
the real window. Confirming, the report and the guide are part 5.

Decided by the user (2026-12-31):

- **Water first:** one press shows the ponds. The job does not stop to have trees and buildings checked; they are corrected when a pond looks wrong.
- **What was not seen stays in its group, marked:** after those that were seen, with "mostly not seen", and hatched on the map.

**Plan of part 5, confirming and the report (drafted 2027-01-01, branch `standing-water-5`; done and merged 2027-01-01)**

What the user does, in the panel "Job", under "Find standing water":

1. **Below the list, for the chosen pond, "On site":**
   - "Not checked", "Confirmed" or "Not there". A pond starts as "Not checked".
   - "Depth measured:", a size as everywhere (cm or inches), empty until typed. The list then shows it in place of the survey's depth, marked as measured, and the text below gives both.
   - "On a path", a tick: a place for ice. A pond on a path that a step holds is named as a place to trip too.
   - "Note:", one line of text.
   - The keys Up and Down go through the list, so that a sheet from the site can be typed in without the mouse.
2. **On the map:** a confirmed pond has a firm outline, one that is not there is faded, and one on a path has a mark. The list has a column for the state, and its groups count what is confirmed.
3. **A new step, "The report",** as in "Measure stockpiles": a title, and "Save the report". One HTML file that loads nothing from elsewhere:
   - a map of the ponds with their numbers, over the picture of the site where there is one, else over the shaded surface;
   - what was set: the rain and what soaks in, or "every low spot full", the drains, and what is hidden as too small;
   - a table for each group: number, depth (the survey's, and the measured one), area, volume, how full, what holds it, the state and the note;
   - "Places for ice": the ponds on a path;
   - "Not seen from above": how many ponds and how much of the water lie there, and that they need a look on site;
   - what it is: a look at the shape of the ground, no study of drainage, with the date and the name of the survey. No folder and no user name, as in the other reports.

How it is built:

- **A pond is known again by its place,** not by its number: numbers change with a drain, a correction or another survey. What is confirmed is kept with the deepest point of the pond, and belongs to the pond
  that holds that point. Two that became one keep both records and show the newer; one that is gone is listed as "No longer found", and never dropped without being shown.
- **Four new columns in the layer of ponds:** `state`, `measured` (in the unit of the heights), `on_path` and `note`. The layer stays one like any other, which "Findings" can take over later.
- **The engine makes the report** (`standing_water.rs` with `report.rs`, as `stockpiles.rs` does), so the command line and Python have it too: `geotiffy ponds --report FILE.html`, with `--checked FILE` for
  a layer of ponds whose states it takes, and `--units`. In Python `report=` and `checked=`. The map in it comes from the picture of cells that the window uses.
- README, CHANGELOG, `docs/command-line.md` and `docs/python.md`; a place in `every_stop.rs`; and the new step in `ponds.ps1` of the skill `check-window`.
- Left for "Findings": photos, who does what, and a state over time (open, fixed, checked again).

In steps, each tested and committed: (a) the records and their matching by place in the core, with the columns; (b) "On site" in the job, the list and the map; (c) the report in the core, the command and Python;
(d) the step "The report" in the window; (e) the documents, and a look at the real window. Before (e), the picture and the slider are timed on the trial files, which part 4 left open.

Progress (2027-01-01, on `standing-water-5`):

- (a) done: `pond_checks.rs` in the core (`PondCheck`, `read_pond_checks`, the columns), `RainSurface::ponds_at`, and `write_checked` beside `write`. Tests in `core/tests/standing_water.rs`.
- (b) done: "On site" below the list in `guide/water.rs`, the checks in `app/standing.rs` (each stays at its place, and the worker says which pond it belongs to now), fading on the map and out of the water in 3D,
  and the sums. Tests in `app/tests/standing.rs` and `every_stop.rs`. Three things differ from the draft: the list now stands above the chosen pond, so that it does not move when one is chosen;
  "Previous" and "Next" go through the list in place of the keys Up and Down; and the checks of a layer are taken with the button "Take what was seen on site", shown when a layer on the map
  has the column `state`, not by themselves.
- (c) done: `pond_report.rs` in the core (`RainSurface::pond_report`), `geotiffy ponds --report FILE.html --checked FILE [--checked-layer NAME] --units`, and `report=`, `checked=`, `checked_layer=` and `units=` in Python,
  with `seen` for each pond and `not_found`. `--picture` may now come without `--soaks` when there is a report, whose map shows it. Tests in `core/tests/standing_water.rs`, `command_line.rs` and `python/tests/test_measuring.py`.
- (d) done: the step "The report" in `guide/water.rs`, with `Standing::report` in `app/standing.rs`. The ponds stay open when they are found, and "Go on to the report" or a click on step 3 goes on.
  The map of the report lies over the picture of the site that is on the map ("Map over:" chooses among several), else over the surface in grey. Its file is named after the survey. The draft's field for a
  title is left out: the title is "Standing water:" with the name of the survey, as on the command line. Tests in `app/tests/standing.rs` and `every_stop.rs`.
- (e) done: README, CHANGELOG, `docs/command-line.md` and `docs/python.md`; `ponds.ps1` of the skill `check-window` says what was seen on site and saves the report. In the real window on Windows
  the confirmed pond has its white outline and its triangle, the one that is not there fades and leaves the sums, and the report is written. Timed there on the trial survey (2549 by 3155 pixels of 2 cm):
  the ponds after 6.2 s, another amount of rain after 0.1 s, the report after 1.0 s.
- Checked: on Windows 2,134 tests passed and 286 of Python, with ruff, mypy, clippy and fmt clean; in the el9 container 2,130 and 299 of Python.

Decided by the user (2027-01-01):

- **Kept in the layer of ponds.** "Save the ponds as a layer" writes what was confirmed with each pond, and the job takes it back from that layer when it is on the map. Not in the project.
- **"Not there" stays, faded,** at the end of its group, and its water is out of the totals. The report lists these in a short table of their own.
- **The report holds all ponds that are shown,** each with its state, so it can be made before the visit to the site too.
- **"On a path" is a tick on each pond.** No layer of paths.

What can go wrong (each gets a test): a pond confirmed, then split by a drain; two confirmed ones that merge under more rain; a record whose place now lies outside every pond; a layer of ponds from another survey,
or in another system of coordinates; a note with HTML in it (escaped in the report); a depth typed in inches on a survey in metres; a report with no pond at all; a report of thousands of ponds.

**What can go wrong (each gets a test)**

- A roof cut away and a moat around it; a tree against a wall; a surface without a picture, or with one of another date; trees without leaves; a flat roof with a rim; a car.
- A hollow across tiles, within another, at the edge, or beside ground without data; ground that is level; a layer without any hollow; millions of tiny ones.
- Rain of 0; more rain than all hollows hold; a drain in the deepest place, on a slope, or outside; two hollows that run into each other. The water has to add up: what fell is what stands, soaked in and left.
- Heights in feet and in degrees; an orthophoto taken for heights; stopping each step; a layer that changes while its ponds are shown.

### Findings

- A finding has a place, photos, a measurement with its limit and whether it passes, how serious it is, what to do, who does it, and its state: open, fixed, or checked again. With it goes
  the evidence: date, equipment and conditions. One place can have more than one problem, such as a pond and a trip hazard at the same joint.
- **A measurement says where it comes from:** "measured from the survey", or "measured on site", typed in. A tape reads a low step exactly, which the surface of a drone blurs.
- Photos of a phone count too, and are matched to findings by their place and direction.
- One list for water, thermal and property. It comes out as a report, a CSV with marked-up photos, a packed project, or the web page.
- **Privacy:** photos that leave the computer lose their hidden place and other personal data, and Geotiffy offers to blur homes, cars and signs. How to blur is not worked out.
- A limit names its source, and Geotiffy does not say which rules apply to a place: that depends on the place.

### Plan of "Findings" (2027-01-01)

One list of what was found on a site, whatever found it (water now, thermal and property later), with a report and a way to hand it all over. Nothing is built yet.

**Decided by the user (2027-01-01)**

- **How serious a finding is, in the user's own words.** The file of findings keeps the list of levels, which the user types once. It starts with "Watch", "Repair", "Urgent" and "Safety hazard".
- **The report is an HTML page made to print,** and who makes it says what is on each page, so that the browser does not break pages where it likes when it saves a PDF. Read by Claude as: the
  summary and the map have a page of their own, a choice "On each page:" of one finding, two, or as many as fit, and a tick "Starts a new page" on each finding. Nothing is ever cut across two pages.
  A PDF written by Geotiffy itself is not part of this phase.
- **A photo that is added is copied** into a folder beside the file of findings. The original stays as it is.
- **"Pack to share" (2027-01-01):** a folder, and one zip file instead when asked ("Folder, zip on request"). Photos go **as they are**, with what they say of
  place, time and camera, and the window says so before it packs ("As they are"). The report and the CSV go along with a tick "With the report", for who has no Geotiffy
  ("Yes, with a tick").
- **Drawing on photos (arrow, circle, text) and blurring by hand** (a rectangle over homes, cars and signs) are the last part before the documents. The original is never changed. Blurring found by itself is left for later.

**Design**

- **The file of findings** is a GeoPackage with one point for each finding, a layer like any other, as the ponds are. Columns: `title`, `kind`, `level`, `state` ("open", "fixed", "checked again"), `to_do`, `who`,
  `measured`, `unit`, `measured_by` ("survey" or "site"), `limit`, `limit_is` ("at most" or "at least"), `limit_from` (the source of the limit, typed), `passes` (worked out), `found` (the date), `note`, `new_page`
  and `photos`. One place can hold several findings. The limit is in the unit of the measurement, so the two cannot disagree. The levels, and the date, equipment and conditions of the survey, are kept once in the
  file, with the layer (GeoPackage's own table for metadata). Changed while building part 1: photos are no table of their own but the column `photos`, the plain names of files in the folder beside, one on
  each line. The place and direction of a photo stay in the photo itself, and what is drawn on it will be kept beside it (part 6).
- **In the window:** a panel "Findings" on the left, beside "Layers" and "Results": the list, "Add a finding" and then a click on the map, and the fields of the chosen one below. Each finding is a numbered mark on the map.
  In the job "Find standing water", step "Where water stands", under "On site", "Add to findings" takes the place, depth, note and "On a path" of the pond along.
- **Photos:** "Add photos" on a finding. A photo that holds its place is shown on the map with its direction, and offered to the nearest finding.
- **The report:** "Save the report" in the panel: a summary by level and state, a map with the numbers, then each finding with its photos, the measurement against its limit, what to do and who. A CSV as well.
- **"Pack to share",** beside "Save project as": the project, every file of its layers, the findings and their photos in one folder or zip that opens on another computer.
- A limit is typed with its source, and Geotiffy never says which rule applies to a place. Photos in the report lose their hidden place and other personal data; in a pack they go as they are (the user, 2027-01-01).

**Checked in the code (2027-01-01)**

- A photo of a phone opens as a picture without a place (`geotiffy info` on a made-up JPEG with a place in its EXIF: "CRS none", and nothing of the place). Reading it is new.
- Reports are HTML only (`report.rs`), with rules for printing that only keep figures and tables whole. Projects know files of another computer (`other_computers`), and nothing packs them.
- `image` and `zune-jpeg`, `flate2` and `pdf-writer` are in the lock file already; no crate for zip or for EXIF is.
- **Not checked:** that GDAL as we build it gives the EXIF of a JPEG (tried in part 3; else a small reader of our own, or a crate, vetted first). iPhones save HEIC unless set to "Most Compatible" (from memory). Geotiffy does
  not read HEIC, and the library that does brings patent questions: left out, and the window says so when such a file is added.

**Parts**

1. **Done and merged (2027-01-01):** the file of findings in the engine (`crates/core/src/findings.rs`, tests in `crates/core/tests/findings.rs`): making, reading, adding, changing, the levels, which
   can be renamed but not dropped while findings have them, and the name of a photo, which is refused when it could lead out of its folder. `geotiffy findings` (`crates/geotiffy/src/findings.rs`, a test in
   `tests/command_line.rs`, `docs/command-line.md`), and in Python `geotiffy.Findings` and `geotiffy.Finding` (`crates/python/geotiffy/_findings.py`, `tests/test_findings.py`, `docs/python.md`). A file with columns
   of another program is read and listed, and changed only with `--drop-others`, since saving writes the whole file anew and does not keep them. Photos have no option on the command line yet: they come with part 3. Checked: Windows 2,143 tests and 290 of Python, the el9 container 2,139 and 303; ruff, mypy, clippy and fmt clean. The window is untouched, so `check-window` was not run.
2. **Done and merged (2027-01-01).** Checked: Windows 2,156 tests, the el9 container 2,152 and 303 of Python; clippy and fmt clean; the real window on Windows with `findings.ps1` of the skill `check-window`, which showed that the list "How serious" was a button to screen readers (repaired). Built: the panel "Findings" in the menu "View" (`crates/geotiffy/src/app/findings.rs`, tests in `app/tests/findings.rs` and two places in
   `every_stop.rs`): "New file of findings" and "Open a file of findings", the list, "Add a finding" and then a click on the map, a numbered mark for each finding whose colour says how serious it
   is (grey once fixed, green once checked again), a click on a mark or a row to choose, the fields of the chosen one, "Move it", "Show it", "Delete" which asks twice, "Levels" and "The survey". The
   file is written with every change, once nobody types. A file in another coordinate system than the map has its marks where they were clicked. In the job "Find standing water", "Add to findings"
   takes the place, the depth (that measured on site when there is one), the note and "On a path" of the chosen pond along. Found by a window test and repaired in the engine, with a test of its own:
   a finding with a limit and no measurement, or with "on site" said before its number, could not be saved; how it was measured now goes with the measurement, and the side with the limit.
   Each new test was seen to fail once, at the assertion its break aimed at (three rounds of breaks). No window test for the warning about columns of another program: the window tests have no way
   to write such a file, and the engine's test covers reading it.
   **Not in this part: a project does not remember its file of findings yet,** so it is opened again with "Open a file of findings" after a restart. That needs a new version of the project file
   (`crates/core/src/project.rs`, now 12), and is the first step of part 3, before the photos, whose folder lies beside the same file.
3. **Done and merged (2027-01-01, branch `findings-3`).** Built: a project keeps its file of findings (`findings` in the project file, version 13 only with one; `Arranged::findings` in
   `crates/core/src/project.rs`, a test in `tests/projects.rs`; `project.findings` in Python; the window opens the panel with it, and says when the file is gone instead of making it anew:
   a test in `app/tests/findings.rs`). Checked (2027-01-01): GDAL as we build it gives the EXIF of a JPEG (place, height, direction, time and camera), so no new library is needed for it.
   Photos, built: the engine (`crates/core/src/photos.rs`, tests in `tests/photos.rs`): `photo_facts` (place, height, direction, time, camera and orientation from GDAL's EXIF, a drone's direction from
   its XMP; JPEG and PNG only, HEIC refused with what to do), `keep_photo` (a copy in `site-photos` beside `site.gpkg`; the same picture twice is one copy, another picture of the same name gets `-2`),
   `photo_picture` (reduced and upright), `Findings::add_photo`, `remove_photo` and `nearest`. The command (`--photo`, `--remove-photo`, `--at-photo`; the list says "(gone)", the JSON `photos_gone` and
   `photo_folder`). Python (`read_photo`, `Photo`, `Findings.keep_photo`, `Findings.photo_folder`, `findings.nearest`, an example in the guide that its test runs). The window
   (`app/findings/photos.rs`, tests in `app/tests/finding_photos.rs`): "Add photos" under a finding, small pictures, one large on a click, "Take away" (the copy stays), "Add photos by their place"
   (each offered to the nearest finding within 15 m, else a new finding at its place, and one without a place to the chosen finding; nothing is added before "Add them"), and marks on the map with
   the direction of the camera. Decided while building, not asked: 15 m for "near", 500 photos at most at once, 512 MB at most for one.
   Checked (2027-01-01): Windows 2,170 tests passed and 5 skipped, Python 292 passed and 14 skipped; the el9 container 2,166 passed and 5 skipped, Python 305 passed and 1 skipped; clippy, fmt, ruff and
   mypy clean. Each new test was seen failing at the assertion its break aims at. The real window on Windows (`findings.ps1 -Photos`, with the photos of `make_photos.py`): both photos offered with
   their distances, marks with wedges on the map, "Added 2 photos, 1 of them as new findings.", the copies beside the file, and the photo large; exit code 0x0. Not tried: WSL and macOS, and a real phone's photo.
   Not built here, and for the later parts: photos in the report and the pack lose their hidden place (parts 4 and 5); drawing and blurring (part 6).
4. **Done (2027-01-01):** the report with its pages, and the CSV. The pages follow my reading of the user's answer, told three times and not corrected; the user
   said "continue" (2027-01-01): the summary, the map and the list come first, then "On each page:" one finding, two, or as many as fit; a finding can begin a page; none is cut in two.
   The engine (`crates/core/src/findings_report.rs`, tests in `tests/findings_report.rs`; `report.rs` has photos, new pages, blocks kept together and two columns), the command
   (`--report`, `--report-title`, `--per-page`, `--under`, `--csv`; test in `crates/geotiffy/tests/command_line.rs`), Python (`findings.save_report`, `findings.save_csv`; test in
   `crates/python/tests/test_findings.py`), and the panel: the section "Report" with "Title:", "On each page:", "Save the report" and "Save as CSV" (`app/findings.rs`; tests in
   `app/tests/findings.rs` and `every_stop.rs`). Photos go in as pixels alone (no place, no camera), and a CSV cell that looks like a formula is text. The map of the window's report has
   the topmost raster that the map shows under the findings.
   Checked: every new test seen failing once at the line its break aims at (the walk with Tab was not broken on purpose). Windows: 2,182 Rust tests passed, 5 skipped; Python 293 passed, 14 skipped;
   clippy, fmt, ruff and mypy clean. In the el9 container: 2,178 Rust tests passed, 5 skipped; Python 306 passed, 1 skipped.
   Seen printed to PDF by headless Edge, on Letter paper with made-up findings and photos: 8 pages for one on a page (3 of summary, map and list, then 5), 6 for two, 6 for as many as fit; nothing cut.
   The real window on Windows (`findings.ps1 -Photos`): the section opened, "Two findings" chosen, report and table saved through their dialogs; that report printed to 4 pages, two findings on each.
   Not tried: WSL and macOS; a real phone's photo; a browser other than Edge. Not built: the project does not keep the title and "On each page:", which start anew with the program.
   Seen on the way, not changed: the first page of the printed report is half empty when the map does not fit under the counts; the numbers on the map sit close to their dots.
5. **Done (2027-01-01):** "Pack to share". The engine (`crates/core/src/pack.rs`, tests in `tests/packing.rs`; the zip is written by
   `zip_out.rs`, stored and of any size, with no new library): `Project::packing` lists what goes in and what does not, `Packing::save` writes a folder, or a zip when the name
   ends in `.zip`. In the pack: the project under the name of the pack, `files/` (the file of every layer with what belongs to it: what GDAL names beside it, and what is
   named after it whole, as its style; a second file of the same name goes to `files/2/`), folders of tiles as folders, `pictures/` of the layouts, `findings/` with the
   photos that findings name, and the report and CSV when asked. Said, not packed: basemaps, and files that a virtual raster names in other folders. A layer whose file is
   gone is an error. The command is `geotiffy pack` (`crates/geotiffy/src/pack.rs`, `docs/command-line.md`), Python has `Project.pack_list()` and `Project.pack()`
   (`tests/test_packing.py`, where Python's `zipfile` reads the zip), and the window the panel "Pack to share", opened from the menu "File" (`app/packing.rs`, tests in
   `app/tests/packing.rs` and `every_stop.rs`): how many files and how large, the folders they come from, the list "Files", what is not packed, the ticks "As one zip file"
   and "With the report", which takes the title and "On each page:" of the panel "Findings".
   A risk, and what is done about it: a project made by somebody else can name any file of the computer as a layer or a picture, and a pack copies it. So the panel says
   in sight which folders the files come from, the list names each, and beside a layer only what GDAL names in its folder or what carries its whole name goes along.
   Checked: every new test seen failing once at the line its break aims at (not the test of free space, nor the walk with Tab). Windows: 2,203 Rust tests passed, 5 skipped;
   Python 296 passed, 14 skipped; clippy, fmt, ruff and mypy clean. In the el9 container: 2,199 Rust tests passed, 5 skipped; Python 309 passed, 1 skipped.
   By hand: a zip with a made-up file of 4.5 GB and a small one after it, packed in 14 s, read whole by Python's `zipfile`, and listed by Windows' `tar` and .NET. That
   showed the old date of a zip hours off in programs that read it as local time, so it is written as local time now (the time in UTC is in the extended field).
   The real window on Windows (`findings.ps1 -Photos`, which now ends with the pack): packed 7 files into a new folder, and `geotiffy pack --list` of the packed project
   names only files inside that folder.
   Not tried: WSL and macOS; Explorer itself on the zip; a disk too full (the refusal has no test, since a full disk cannot be made in one); layers on two drives.
   Seen on the way, not changed: with a job open on the right, the ticks of the panel lie below the fold and need scrolling.
6. **Done (2027-01-01):** drawing on photos and blurring by hand. The engine is `photo_marks.rs` (tests in `crates/core/tests/photo_marks.rs` and `packing.rs`), the command
   `geotiffy marks` (`marks.rs`), Python `read_photo_marks`, `write_photo_marks` and `save_marked_photo`, and the window `findings/marking.rs` (tests in
   `app/tests/finding_photos.rs` and `every_stop.rs`).
   **Decided by the user (2027-01-01):** in a pack, a photo with a blur goes as a new picture with the blur in its pixels, keeping only its place, direction and time;
   photos without a blur go as they are, and arrows, circles and text stay changeable ("Blur burnt in"). A blur is large squares of the average colour ("Pixelated").
   **Design:** the large photo of the panel "Findings" gets the tools "Arrow", "Circle", "Text" and "Blur", a colour (red, yellow, white, black), "Undo" and "Take away".
   The marks are kept in a file beside the copy of the photo (`crack.jpg.marks`), with places as fractions of the upright picture; the photo is never changed. The engine
   alone puts marks onto pixels (text with `text.rs`), so the window, the small pictures, the report, the command and Python show the same. "Save a copy with the marks"
   writes one marked photo as pixels alone. The pack takes the marks files along.
   **Checked (2027-01-01):** GDAL 3.13.4 writes EXIF into a JPEG from the metadata given to it (`EXIFCreate` in `jpgdataset.cpp`, `WRITE_EXIF_METADATA` on by default),
   with the tags of place, direction and time (`gdalexif.cpp`). Read in its source, not run yet: the test of the pack will show it.
   **What can go wrong (each gets a test):** a marks file that is damaged or of a newer version; a mark outside the picture; a photo that is gone while its marks remain;
   a photo that lies on its side; a blur too small to hide anything; very long text; a blur that could be undone from the result.
   **Checked:** every new test seen failing once at the line its break aims at. Windows: 2,215 Rust tests passed, 5 skipped; Python 297 passed, 14 skipped; clippy, fmt,
   ruff and mypy clean. In the el9 container: 2,211 Rust tests passed, 5 skipped; Python 310 passed, 1 skipped. GDAL's EXIF is read back in the test of the pack: place,
   direction and time. The real window on Windows (`findings.ps1 -Photos`, which now draws an arrow and a blur on a photo): both are kept beside the photo, the small
   picture shows them, and the packed photo is another file than the copy. That run found two things: the photo lost a drag while the pointer was outside the window
   (it read the pointer through the response; fixed), and the drag of `drive-window.ps1` never let go (fixed; the scripts of "Compare", "Edit" and 3D use it and were
   not run again).
   **Limits:** a blurred photo in a pack is at most 4096 pixels long; a PNG with a blur keeps no place; marks are drawn with the pointer only, and are taken away and
   drawn again, not moved; a mark is chosen in the list, not on the photo. Not tried: WSL and macOS; a printed report with a marked photo (the test reads its pixels);
   negative numbers as values of `geotiffy marks`. Seen, not changed: the photo gets smaller when the lines of the hint and of the marks appear above it.
7. **Done (2027-01-02):** documents, and the real window. **Decided by the user (2027-01-02):** a guide page for the whole way, linked from the README; the check
   on macOS waits for the review before 0.3.0, in one session on the Mac. A real photo of a phone: the user offered to take one and asked what for (answered:
   orientation, place and time as a phone writes them, and the size); none has come yet, so it stays on the list before 0.3.0.
   - **The guide** is `docs/findings.md`; a test runs its Python example (`test_readme.py`). Every documented option of `findings`, `marks` and `pack` was run once.
   - **Found by that, and fixed with tests:** in Python, a finding that one holds was no longer the one in the list after `save`, so a change to it was lost with the
     next save; `geotiffy marks` said "No marks" of a photo that is not there. The command page said that every file of a pack goes as it is, which a photo with a blur
     does not.
   - **Linux:** `check-window/findings-wsl.sh` opens a pack made on Windows with the Linux program in WSL: the project opens with its findings, a click on a mark
     chooses one, its photo shows large with the blur in its pixels and the marks that came along, and an arrow drawn with a real pointer is kept.
   - **The zip** of a pack is listed and unpacked by Explorer's own code (`Shell.Application`) and listed by Windows' `tar`.
   - **The drag of `drive-window.ps1`,** changed in part 6: `compare.ps1`, `edit.ps1` and `view3d.ps1` run again, and their drags work. `edit.ps1` failed for a reason
     of its own, older than that change: it pressed "Save" while the smoothing still ran. It waits now.
   - **Checked:** Windows: 2,215 Rust tests passed, 5 skipped; Python 299 passed, 14 skipped; clippy, fmt, ruff and mypy clean. In the el9 container: 2,211 Rust tests
     passed, 5 skipped; Python 312 passed, 1 skipped.
   - **Not done:** the report printed from Firefox: as far as I know it prints only through a driver, which is not installed (not looked up). Seen, not changed:
     `geotiffy findings` lists places with all their decimals ("At 500057.0005578653, ..."); `pack --list` does not name the marks that stay with a blurred photo
     (the command page says so now); Python's `read_photo_marks` gives an empty list for a photo that is not there.

What can go wrong (each gets a test): a file of findings of another coordinate system than the map; a finding outside every layer; a level that is deleted while findings have it; a limit without a measurement; text with HTML in it; a photo that is gone, twice the same, with the same name as another, without a place, or that is no picture; a report without findings, and one of thousands;
a pack whose layers lie on two drives, or whose files have the same name; a pack over an existing folder.

### Create a map from photos

- Drop a folder. **It is checked before the long run:** normal photos without thermal partner, or the reverse, mixed sizes, missing or weak RTK, normal and thermal photos mixed.
- Three choices: "Quick look", "Standard" and "Best detail". The result is a project in a folder, with its GeoTIFFs beside it. Weak edges are trimmed or marked.
- **ODX** is the engine of WebODM (3.8.9 of 2026-12-21, read on GitHub on 2026-12-31). It is under the AGPL-3.0, so it runs as a program of its own, never linked, in a pinned and checked version. Its setup is
  228 MB for Windows and 218 MB for a Mac with Apple silicon; Linux has it only through Docker. Mostly one person develops it, which is a risk. How it installs beside a WebODM that is already
  there has to be read first.
- **Others looked at:** COLMAP 4.2.1 needs an NVIDIA card for its dense part; OpenMVS is under the AGPL too; OpenSfM and GLOMAP are archived. No mature library in Rust was found.
- **Advice before a flight for drainage:** angled photos too, and leaves off the trees where possible.

### Thermal

- Four questions: is it too hot; does it stand out from what surrounds it; how many are there and where; what changed.
- Temperatures come from the user's `dji-thermal-cli` ([request](#request-thermal-images-of-djis-drones)). A thermal photo gets its place through the camera position that ODX finds for the normal photo
  taken with it. The two are usually about 10 cm apart, and up to 27 cm in the flight that was measured.
- **It says what heat cannot tell:** the material changes the reading, thin wires read too cold, animals move between photos, a species needs more than heat, and weather and time of day count.

### Measure a property

- Click a roof, a lot or a lawn: area, height and pitch of the roof, in one table.
- The slope of the ground around a building, against the 6 inches within 10 feet of the International Residential Code (R401.3).
- A level of water that rises, and what it reaches.

### Storm over time

- A job, "Check a property for storm water". Pick a storm: "Heavy", "Severe", "Extreme", or inches and hours. NOAA's Atlas 14 is looked up only when asked, since that sends the place.
- Mark drains, pipes (a click on both ends), and hard and soft ground. A wall can be drawn with a typed height, and the tops of walls have to stay when cells are coarse.
- A timeline with arrows, the deepest water at each place, and the answer in words: "Water stops 4 in below the top", or "Goes over by 2 in after 35 minutes". Every storm runs with the drains working, and blocked.
- Try a fix, compare, and make the page for the client. Results are kept in the project, so that who only views does not have to run it.
- **Two stages:** a map at once from the filled hollows, then a real simulation. The way proposed is the local inertial form of the shallow water equations. It is weaker on ground that is very flat and smooth. Its speed
  on real surveys has to be measured first: for two hours on half an acre with 15 cm of water, about 3.5e8 updates of a cell with cells of 0.5 m, 5.5e9 with 0.2 m and 4.4e10 with 0.1 m (calculated).
- **It says what it is:** a first look, and no engineering study.
- What others do: Propeller has rain with intensity and duration, without water that soaks in or underground drains. SCALGO has a slider for rain, without time. Virtual Surveyor has lines of flow and the volume of ponds.

### The trial (2026-12-31, nothing of it in the repository)

A flight of 164 normal photos with RTK, processed without a network by ODX 3.8.8 in Docker, on a computer with 10 cores and 64 GB.

| | Time | Memory |
|---|---|---|
| Quick look | 7 min 39 s | 9.4 GB |
| Standard: both surfaces at 2 cm, picture at 1 cm | 17 min 46 s | 16.6 GB |

- All 164 photos were placed, about 1 cm on average from their RTK positions.
- **Quick look is no surface to measure on:** the middle difference to "Standard" is 0, but only 55% of it lies within 5 cm, and 21.6% is off by more than 50 cm, at trees and edges.
- ODX's own classification of points failed, since its model is a download. It has to be fetched at setup; its licence and quality are not checked.
- **Ponds:** filled in 0.8 s. 787 spots are deeper than 2 cm, and 56 of them larger than 0.25 m2. Among trees there are false ponds up to 7 m deep.
- **Checked on site on a paved path:** two pools are real, and one, at the weak edge of the survey, is false. The survey's depths of 1 to 2 inches agree with what was seen, mostly below 1 to 2 and up to 3. The path falls in the direction that
  the survey says.
- **The cause of one:** the next slab is higher. A tape shows a step of about 1 to 1¼ inches, which holds the water and is a place to trip.
- What this asks of Geotiffy is in the designs above: the cause in words, a mark on what was not seen, a pond to confirm or reject, and measurements from the site.

### Open, and not checked

- A second trial with a flight that has angled photos, to see how much more of the ground under trees it shows. Offered, not decided.
- The depth of the pools with a tape after rain.
- How fast the storm runs, and how much water soaks into which ground: the tables of the SCS could not be read yet.
- The legal limits for steps in paths, to be read at their source before a finding names one.
- Some states ask for a surveyor's licence for maps from drones (North Carolina does, upheld by a court in 2024). What the reports should say about it.

## Planning: point clouds

Planned on 2026-12-30, while 0.2.0 waited for its release workflow. The libraries are tried, and part 1 is planned. Nothing is built yet.
Since 2026-12-31 it comes last in [the order](#the-order), by the user's choice.

**The user's decisions (2026-12-30)**

- **Opening** a LAS or LAZ file, or dropping it on the window, offers to make a surface: a short form with good values filled in, which writes a GeoTIFF. That is a
  layer like any other, for every tool and job.
- **Surfaces:** of all points, or only of those classified as ground. A cloud without ground points says so, and names the job "Clean to bare ground", which works on the
  finished surface. Geotiffy does not classify points itself.
- **Colours are included:** "too useful not to include as the color provides the visual representation needed to identify objects. If necessary add the phases necessary to do
  it right." So the colours of the points become a picture on the same pixels as the surface, as a part of its own.

**What was found**

- **Libraries** (crates.io, GitHub and osv.dev, 2026-12-30): `las` 0.11.3 (2026-12-15, MIT, allows no unsafe code) with `laz` 0.14.0 (2026-11-15, Apache-2.0) for the compressed
  kind. Each has one main maintainer; both had releases every few months in 2026, and neither has an advisory. They bring `byteorder`, `chrono`, `log`, `num-traits`, `thiserror` and
  `uuid`. `laz` is fuzzed since 0.14.0, and reads with little unsafe code. Its two open bugs that matter (79, 80) are reported in writing, which Geotiffy would not do.
  `copc-rs` had its last release in May 2025 and is not needed: `las` reads COPC files, which are also ordinary LAZ files.
  Our own reader of plain LAS would be small, but LAZ is what is delivered, and its decompression is not small. So: `las` with `laz`, pinned.
- **To check first** (done, see [the trial](#the-trial-of-the-libraries-2026-12-31-code-not-in-the-repository)): `las` sets memory aside by sizes from the header of a file in several places (`crs.rs`, `raw/header.rs`, `copc.rs`). Rasters are untrusted input
  here, and so are clouds: malformed files are tried before anything is built on it, and sizes are checked before the library sees them where needed.
- **What real files look like** (headers of 360 local files, of drone surveys): LAZ, version 1.2 with format 3, or 1.4 with format 7, both with colours; thousandths of the
  unit; around 60 to 280 points in a square unit. One whole cloud has about 15 million points. The other 359 are the pieces of a single cloud in Entwine's tiles, with
  levels of detail: a folder of that kind is not a set of neighbours, so it must not be taken for one.
- **What there is to build on:** "Interpolation" makes a surface from points on triangles or by distance, but keeps all in memory and takes at most 10 million. A cloud needs
  another way: read once, in pieces, into the pixels. "Fill gaps" (`gaps.rs`), `NewFile`, `job.rs`, overviews and "Convert heights" are used as they are.

**Design**

- **The engine** gets `point_cloud.rs`: what a file holds (points, area, density, classes, colours, system), and the writing of a surface or a picture. No type of the libraries in its
  public API. Points are read in pieces and gathered by pixel; where the result does not fit in memory, by strips of it, so memory stays bounded whatever the size of the file.
- **A pixel gets** the highest, mean or lowest height of its points. Which one the form starts with is decided by measuring on synthetic clouds with noise, not by taste. Points marked
  as noise (classes 7 and 18) or as withheld are always left out.
- **Pixel size:** worked out from the density, so that nearly every pixel has points, and rounded to a plain number. Small gaps are filled, large ones stay without data, and the
  form says how large a gap is filled.
- **The system** comes from the file, as WKT or GeoTIFF keys, with that of the heights. Without one, the user is asked, as for a table of points.
- **For 3D later:** nothing here stands in the way of a view of the points. The reader in pieces is what it would need too.

**Parts**

1. **Reading:** the libraries, malformed files, what a file holds; `geotiffy info` on a cloud, and Python.
2. **A surface:** the gridding, all points or ground only, gaps; the command and Python. Compared with a reference made by PDAL's `writers.gdal`, with the tolerance written in the
   test (PDAL only on the developer's machine, never a dependency).
3. **Colours:** a picture with red, green, blue and see-through where no point lies. A pixel takes the colour of the points that make its surface, so that a roof's colour is not mixed
   with that of the ground beneath it. Colours are stored in 16 bits, and some programs write only 8 into them: found from all values, not guessed from the first. Gaps are filled as
   those of the surface, so both cover the same pixels.
4. **The window:** opening and dropping, the form, both results as layers with the picture over the surface, and the shaded and 3D views of them; the guide and the README.

### The trial of the libraries (2026-12-31, code not in the repository)

Four small made-up clouds (LAS and LAZ; version 1.2 with format 3, and 1.4 with format 7 and an extended record) were damaged in many ways, mostly in the header and the
records after it, and read to the end, watching memory and time.

- **One line has to be guarded:** `las` 0.11.3 sets aside memory for an extended record (version 1.4) by the 64-bit length written in the file (`raw/vlr.rs:86`). One changed bit makes it ask for
  millions of gigabytes, which ends the program. So Geotiffy checks first, from the header, that all extended records lie inside the file.
- **With that check, about 680,000 damaged files gave no crash, no endless reading and no large request for memory:** each was read or refused, in at most 58 ms and 66 MB. Half of them ran
  with checks for overflow, which found one more: `offset_to_end_of_points` in `raw/header.rs` can overflow. It stops only a debug build; its value does no other harm that was seen.
- **Memory goes by the length of a point:** the header may claim 65,535 bytes for each, so a piece is a number of bytes, not a number of points.
- **Time:** a cloud of 14.9 million points (LAZ) was read whole in 3.3 s on one thread and in 0.6 s with the library's parallel reader (20 threads). The parallel reader was not tried on damaged files, and it brings
  `rayon`, whose waiting threads do not survive in a process forked by Python. So part 1 uses one thread. If the time matters in part 2, our own threads each read their own part of the file.
- That cloud keeps 8-bit colours in the 16-bit fields, so part 3 has to handle both kinds, as planned.

### Plan of part 1: reading (drafted 2026-12-31)

1. `las` and `laz`, pinned, in `crates/core`, with their notices in `THIRD-PARTY.txt`.
2. `point_cloud.rs`: opening with the check above, and reading in pieces of a bounded number of bytes, with progress and stopping through `job.rs`. The coordinate system comes from WKT or GeoTIFF keys, read by GDAL as
   for rasters, with that of the heights.
3. What a file holds. From the header at once: points, area, heights, system, version, compression, program. By reading all points: how many of each class, density, the real area and heights, and whether colours
   are there, and in 8 or 16 bits. A header that disagrees with the points is reported.
4. `geotiffy info` on a `.las` or `.laz` file, as text and JSON, and the same in Python. It reads the header only, and all points with `--points`, since that takes seconds. The documents say so.
5. Tests: made-up clouds in each kind that drones deliver; the damaged files above, a fixed number of them, as a test of the engine; an extended record that lies outside the file, by its message; a cloud cut
   short, which says how many points are missing.

Entwine folders and neighbouring files play no part here: they are decided before part 2.

**Left to decide when each part starts:** several LAZ files that are neighbours as one surface (likely, as with folders of tiles), and whether Entwine folders are read or refused with a
pointer to the whole file.

## Request: thermal images of DJI's drones

The user's note (2026-12-27): they own `dji-thermal-cli`, which has a full port of DJI's thermal SDK in Python, and as much of it as needed can be
ported to Rust. Not designed yet.

**The user's decision (2026-12-27):** the port is allowed. They own the licence of that project (AGPL-3.0), so the ported code can be under Geotiffy's (MIT or
Apache-2.0), and they say they got permission before it was published. It has shipped and other projects depend on it. Nothing is left to settle here.

**What it has** (1.16.0, read on GitHub on 2026-12-27; a first reading was of an old copy and wrong):

- `tsdk/` is the port of DJI's Thermal SDK 1.8: temperatures and pictures in false colour from R-JPEG images, with nothing of DJI's needed. Its README says that
  the results are the same as the SDK's, bit for bit. Its tests hold digests of the expected results, which a port to Rust can be checked against.
- `mosaic.py` puts the images of a flight together into a GeoTIFF of temperatures. This is the part nearest to Geotiffy's goal.
- `powf32.py` has tables from Arm's optimized-routines (MIT, or Apache-2.0 with the LLVM exception): if they are ported, `THIRD-PARTY.txt` names them.

**To decide when it is planned:** what of it surveyors need here: opening a single thermal image, temperature files for a photogrammetry program, the mosaic
of a flight, or only showing temperature orthophotos made elsewhere well (which needs no port).

## Request: a tag line

The user's request (2026-12-26, from `new.md`): a tag line along the lines of "better than basic support for GeoTIFF formats on all
operating systems". The idea is that Geotiffy is meant to be almost as simple and easy to reach for as Paint on Windows, so that people
don't expect it to replace ArcGIS or QGIS entirely. A short, attractive statement of its intentions, to advertise it to people who might
use it.

- Builds on: what Geotiffy says of itself today: "View, edit and analyse GeoTIFF files" (the README's first line, the program's and
  the Python package's descriptions, so PyPI's), and "Reads, analyses and edits GeoTIFF rasters" (the core's).
- Proposed: one change on `main` (a doc tweak), after part 5 of maps for print: a few wordings for the user to choose from, then the
  same line in the README, the splash's alt text, the descriptions in `Cargo.toml` and `pyproject.toml`, `crates/python/README.md`, and
  the installer's and the Linux desktop file's comments, where each has one.
- **Done, 2026-12-26:** the user chose "GeoTIFFs made simple: open, fix, analyse and map them on Windows, Linux and macOS, from one
  small program", with "self-contained" in place of "small", since the program is 103 MB. Written into each place above (PyPI shows it
  from the next release). Was open: the wording (the user's to choose). Note against it: the goal of 2026-12-12 is 90% of what QGIS does, so a line that promises
  less than QGIS should still not undersell that: "simple to reach for" rather than "basic".

## Planning: the map, arranged

Drafted 2026-12-24, on branch `map-arranged`. What the code has today (read 2026-12-24):
- **One view of the map.** `App` holds one `View { centre, scale }` (`app/view.rs`, north up, no rotation), one `History` for "Back"
  and "Forward", one map rectangle (`App.canvas`), one pointer and one measurement. The 3D view (`scene3d`) is drawn in place of the
  map, never beside it, with its own `Camera { target, height, heading, tilt, distance }` (`core/scene.rs`); the flat view is not
  kept up while in 3D.
- **Things made for one view:** the tile reader and the basemaps each keep one list of what is wanted, which each call replaces
  (`Reader::want`, `Basemaps::want`); labels keep one drawing per layer; the 3D renderer has one target of the view's size
  (`scene3d/gpu.rs`); several egui ids are fixed (`"map"`, `"tools"`, the compass). The 2D tiles (`tiles.rs`) are keyed by tile and can
  be shared.
- **Layers:** `core::Map { layers: Vec<Layer> }`, flat, from the top down, each with shown, opacity, name; no groups, no scales.
- **Projects:** JSON, version 6, every part `deny_unknown_fields`, so a new field is a new version; the view is saved as a rectangle
  and the 3D camera as `SceneEntry`. `geotiffy picture` and Python's `Project.picture` draw a project.
- **Measuring:** length, area and rectangle (`app/measuring.rs`, numbers from `core::Ruler` on the ellipsoid), in 2D and on the ground in
  3D. No bearings. The scale in the status bar is worked out in the app (`app/status.rs`: 100 points across the middle, on the
  ellipsoid, 96 points to the inch).
- "Overviews" already names raster pyramids, and "Compare" (`comparing.rs`) already shows two layers on either side of a line: the
  new names must not clash with them.

Design, in five parts, each merged on its own. Projects go to version 7 once, for the whole phase (nothing is released between the
parts). Every saved addition reaches the command line and Python, as the rule "One engine" asks.

1. **Bearings and angles.** "Measure length" also gives the bearing of each segment from true north (the forward azimuth on the
   ellipsoid, through `Ruler`, from PROJ's `geod_inverse`, which should be linked in already: checked when building) and, at each corner between two segments, the angle turned. In the
   "Results" panel and beside the line on the map, in degrees, with the compass name (NNE), in 2D and in 3D. The map itself is not
   turned in 2D (the 3D view turns already). Tests: bearings against GeographicLib's values for known pairs (written in the test),
   on a UTM grid and in degrees, across the date line, near a pole; angles at a right turn and a straight line.
2. **Layers shown by scale.** In the layer's "..." menu, "Show between scales..." with "Smallest:" and "Largest:" (1:N, each may be
   empty) and "Use the current scale". A layer outside its scales is skipped when drawing, in 2D, in 3D (by the distance of the
   camera) and in `picture`, and its name greyed in "Layers" with a hint. The scale's sum moves into the core (`Map::scale_of`), so
   that the window, `picture` and Python agree. Saved in projects (`scales`), `geotiffy.Layer(..., scales=(None, 50000))`. Tests: drawn
   and skipped either side of each limit, in the window and in `picture`, a project kept and read, the greyed name.
3. **Groups and map themes.** "Layers" gets groups: "New group" in its menu, a group's name, its box to show or hide all its layers,
   folded or open, its layers dragged in and out, groups dragged as one. A layer in a hidden group is not drawn. The core's `Map`
   keeps the tree, the draw order still from the top down. **Map themes**: "Themes" in the menu of "Layers" saves the current state
   under a name, and choosing a theme brings it back; a theme changed afterwards can be updated or deleted. Saved in projects;
   `geotiffy picture project.geotiffy --theme NAME`; Python `Group(...)` in `Project` and `project.themes`. Tests: drawing with groups
   hidden, drags into, out of and between groups, themes saved, chosen, updated, missing layers in a theme, older programs refusing.
4. **Several views.** First the groundwork, with no change seen: what a view needs moves from `App` into a `MapView` (view, history,
   rectangle, pointer, measuring, 3D scene and camera), the reader and the basemaps take what each view wants (by view, and drop what
   no view wants), labels and the 3D renderer keep one drawing and one target per view, the fixed ids take the view's. Then the
   views: "Split" in the toolbar puts a second view beside or below (a drag between them sets the share), each 2D or 3D with its own
   small bar (2D or 3D, "Follow the other view", close). Following: two 2D views keep the same middle and scale; a 2D and a 3D view
   keep the 2D middle on the 3D target, and the 2D view shows where the camera looks from. Each view shows all layers, or a map theme
   (part 3). The tools work in the view where they start; the toolbar acts on the last view clicked; the status bar follows the
   pointer. Saved in projects. Tests: the groundwork with every existing test passing unchanged; two views drawn, each with its
   theme; following both ways; a measurement in one while the other moves; closing a view; tiles wanted by both and by one; two 3D
   views on the software renderer; projects.
5. **Bookmarks and the overview panel.** A panel "Bookmarks": "Add" keeps the view in the last view clicked (its rectangle and CRS
   in 2D, its camera in 3D) under a name; a click goes back to it, renaming and deleting as in "Layers". A panel "Whole map" (not
   "Overview", which names pyramids) shows every layer shown, small, with the views' rectangles on it; a click or a drag there moves
   the last view clicked. Bookmarks saved in projects; `geotiffy picture project.geotiffy --bookmark NAME`; Python
   `project.bookmarks`. Tests: a bookmark in 2D and in 3D, one in another CRS than the map's, the panel's drag, projects.

The later phases: "Maps for print" places views (part 4) and bookmarks on a page; "Coming from QGIS" reads groups, themes, scales and
bookmarks from QGIS projects into what parts 2, 3 and 5 build.

Decided by the user, 2026-12-24:
- **Two views at most,** beside or below each other, each 2D or 3D (not a grid, nor views as panels).
- **A map theme keeps each layer's shown, opacity and style,** as QGIS's do (not only shown and opacity).
- **Groups can hold groups,** as in QGIS (not one level only).
- **Bookmarks are kept in the project,** not also in this computer's settings.

Progress (on `map-arranged`):
- **Built and tested, 2026-12-24: part 1, bearings and angles.** `Ruler::bearing` and `Ruler::angle` (`crates/core/src/ruler.rs`),
  on the ellipsoid of WGS 84 with `geographiclib-rs` (0.2.7, which `geo` brought in already; without its defaults, as `geo` takes
  it), rather than PROJ's `geod_inverse`, which needs no binding of our own this way. On a map without a coordinate system, from the
  top of the map. The angle is the one between the two parts at the corner (180 straight on), rather than the angle turned.
  "Measure length" shows "Bearing" (of the last part, with the compass name) and "Angle" (at the corner before it) in "Results",
  and the bearing under the length beside the line, in 2D and in 3D. Measuring stays in the window only, as before. Tests: the
  bearings against PROJ 9.8.1's (pyproj 3.8.0), across the date line, near the pole, north on a UTM grid away from the middle of
  the zone, and angles there (a line straight on the grid bends by 0.0003 degrees on the earth, and not along the middle); the grid
  bearings; the window's rows, the label, an area with neither, and the same in 3D. Each of the 13 breaks seen to fail.
  `check-window` passed on Windows (exit 0x0; `press-buttons.ps1` now measures a line that turns, which showed "Bearing 180.13°,
  south" and "Angle 90.00°"). Full suites passed on Windows (1510, Python 241) and in el9 (1507, Python 249). Merged into `main`.
  Next: part 2, layers shown by scale, on branch `map-arranged-2`.
- **Built and tested, 2026-12-24: part 2, layers shown by scale.** `Scales` and
  `Layer::is_seen_at` (`crates/core/src/map.rs`), `Ruler::scale` (the ground under 100 points of a window, 96 dpi, in the middle;
  `crates/core/src/ruler.rs`, moved from the status bar), projects at version 7 with `scales` per layer, and `draw_placed` leaving out
  what is not drawn at the picture's scale (`crates/core/src/project.rs`). The window: "Scales" in the "..." menu of a layer opens
  "Closest: 1:" and "Farthest: 1:" in its row, each with "Now", and "Every scale" and "Done" (in the row, as a menu closes when its
  text field is clicked); a layer outside its scales is left out of the map, 3D, labels, selection, snapping, clicks and the credits,
  and its row says "Not drawn at this scale: only ..." (`app/layers.rs`, `App::scale_now` in `app/mod.rs`: in 3D at the camera's
  target). Python: `Layer(..., scales=(closest, farthest))`. Choices: both ends included; on a map of no known scale, every layer
  is drawn; a layer not drawn still counts for the part of the map a picture shows. Tests: `scales_take_in_both_their_ends...` (map.rs),
  `the_scale_is_that_on_the_ground_in_any_projection` (map_tools.rs), `a_layer_is_drawn_only_at_its_scales...` (projects.rs), the
  window's `a_layer_is_drawn_only_between_the_scales_typed_in_its_menu` (map.rs) and `the_scale_of_the_3d_view...` (scene3d.rs),
  Python `test_a_layer_is_drawn_only_at_its_scales_which_the_project_keeps` and a live layer's scales kept. 14 breaks seen to fail at
  their own assertions. clippy, fmt, ruff and mypy clean. `check-window` passed on Windows (exit 0x0); its pictures showed the
  fields cut "95000" short in a grid, so each end now has a row of its own ("Closest: 1:" and a field 90 points wide), and
  `press-buttons.ps1` now types a closest scale that hides the hills (`scales-out.png`). The full suite on Windows then failed
  `overviews_are_not_built_while_a_file_is_edited_nor_the_other_way_round` in 2 of 3 runs, never alone, and passed 4 of 4 on
  `main`: the window worked the scale out afresh about 13 times a frame, each through GDAL's geodesic length, which reprojects, so
  frames were slower (the suite took 70 s against 58 s) and the overviews were built before "Stop" reached them. `App::scale_now`
  now keeps the last scale with its place and the length of a point (`KnownScale`), as the status bar's cache did before; then
  1515 of 1515 passed in 4 runs, in 59 s. A cache that misses a zoom is caught by the window's scale tests (seen). el9 passed
  before the cache (1512, Python 250) and after it (1512); Python on Windows 242. Merged into `main`.
  Part 3, groups and map themes, is done and merged (its plan and progress below). Part 4, several views, is done and merged
  (its plan and progress below). Part 5, bookmarks and a "Whole map" panel, is done and merged (its plan and progress below).
  The phase is complete.

Plan of part 3, groups and map themes (drafted 2026-12-24, on `map-arranged-3`), within the user's decisions above:
- **The core keeps the tree.** `Map` keeps its flat list of layers from the top down, which everything that draws reads, and beside
  it the rows of "Layers" in order: a group's row comes before its own rows, layers and groups, which follow it without a gap. The
  flat list always follows the rows. A group has a name, is shown or hidden, open or folded, and may be empty, as in QGIS. A layer in
  a hidden group, at any depth, is not drawn: `Layer::is_seen_at` asks it, so every place that draws follows without a change.
  Moving a row moves a group with all its rows; a drop decides the group the row lands in (that of the row it lands under, or the
  group itself when it lands right under an open group's row). A group cannot go into itself. Removing a group removes its layers
  too, after the same question about edits as removing a layer.
- **The window.** "New group" in the menu of "Layers" puts an empty group on top, named "Group", "Group 2"..., renamed by a
  double click as a layer is. A group's row: the drag handle, its box (shown), a triangle (open or folded), its name, and its "..."
  menu: "Rename", "Remove group and its layers", "Ungroup" (its rows take its place). The rows of a group are indented under it.
- **Map themes.** A theme keeps, for each layer, shown, opacity and style, and for each group, shown. "Themes" in the menu of
  "Layers" lists them: choosing one brings it back; "Save as a theme..." names a new one; each theme has "Update" (from the map as
  it is now), "Rename" and "Delete". A layer that a theme does not know, added after it, is hidden when the theme is chosen, as in
  QGIS; a layer that is gone is left out of it. The menu shows the theme in use while the map matches it.
- **Projects** (version 7): `layers` may hold a group, `{ "group": { "name": "Survey", "shown": true, "open": true, "layers": [...] } }`,
  at any depth; `layer` in sources, shading and the scene still counts the layers from the top, from 1, inside groups too.
  `"themes": [{ "name": "Ground", "layers": [{ "layer": 1, "shown": true, "opacity": 1, "style": {...} }], "groups": [{ "group": 1,
  "shown": false }] }]`, groups counted from the top, from 1. `geotiffy picture project.geotiffy --theme Ground` draws a theme.
- **Python:** `geotiffy.Group("Survey", [layer, ...], visible=True)` inside `Project([...])` and inside other groups; `project.layers`
  stays the flat list, `project.groups` the groups; `project.themes` a dictionary of name to `geotiffy.Theme`, made with
  `project.theme()` from the layers as they are, and `project.picture(theme="Ground")`.
- **Tests:** drawing with a group hidden, nested too; moves into, out of and between groups, a group moved as one, never into
  itself; a group removed with its layers; themes saved, chosen, updated, renamed, deleted, with a layer added after and one gone;
  projects kept and read, older programs refusing; `picture --theme`, and a theme not in the project named in the error; Python.

Progress of part 3 (on `map-arranged-3`, committed):
- Built and tested: groups in the core map (`map.rs`: rows with depth, moves that keep a group whole and never put it inside
  itself, one step up or down into the next group and out of its own, hidden groups hiding their layers at any depth); groups in
  projects (`project.rs`, version 7, nested entries, at most 32 deep); the window keeps a project's groups as it opens; the panel
  "Layers" (`app/layers.rs`): "New group" in its "..." menu (named at once), rows indented under their group, a triangle to fold,
  a box to hide all, drags into an open group or below the list, and a group's menu "Move up", "Move down", "Rename", "Ungroup",
  "Remove with its layers" (which asks about edits first). Tests: `map.rs`, `crates/core/tests/projects.rs`,
  `app/tests/groups.rs` (each seen to fail on a break).
- Built and tested: map themes in the core (`theme.rs`: saved, chosen, updated, renamed and deleted by name; a layer a theme does not
  name is hidden by it, a group it does not name stays as it is; a layer that takes the place of a missing one keeps its entries), in
  projects (`project.rs`: `themes`, at most 1000, checked before they are written and as they are read; `Project::with_theme`), the
  section "Map themes" at the top of "Layers" (`app/layers.rs`, opened by "Themes" in the panel's "..." menu), `picture --theme`
  (`picture.rs`, which also fixed `--basemap` on a project with groups), and Python (`geotiffy.Group`, `Theme`, `ThemeLayer`,
  `project.themes`, `picture(theme=...)`). Tests: `theme.rs`, `crates/core/tests/projects.rs`, `app/tests/themes.rs`,
  `crates/geotiffy/tests/command_line.rs`, `crates/python/tests/test_maps.py`, 21 breaks seen to fail at their own assertions.
  Docs: command-line.md, python.md, README, CHANGELOG. `check-window` passed on Windows (exit 0x0), with a new step for a group
  and a theme (`groups.png`, `themes.png`); the project it saved kept both. Full suite on Windows 1532 of 1532, Python 244 (9
  skipped), cargo deny clean; el9 1529 of 1529, Python 252 (1 skipped). Merged into `main`.

Plan of part 4, several views (drafted 2026-12-24, on `map-arranged-4`), within the user's decisions above (two at most, beside or
below, each 2D or 3D). Read in the code first: `App` holds one `View`, `History`, map rectangle (`canvas`), scale cache, pointer,
measurement, 3D `Scene`, labels and compare line; the tile cache (`tiles.rs`) is keyed by tile and shared as it is; what is per view
besides `App`'s fields: the reader's one list of wanted tiles (`Reader::want` replaces it), each basemap's one seen area and its
3D drapings (`basemaps.rs`), the 3D card's one target (`scene3d/gpu.rs`), and the ids `"map"`, `"compass in 3D"` and
`"problem in 3D"`.
- **Groundwork, with nothing seen to change.** A `MapView` holds what a view has: its view and history, its rectangle, scale cache,
  pointer, measuring, 3D scene and camera, labels and compare line. `App.here` is the view in use (the last one clicked) and
  `App.other` the second one, if any: the other is drawn by swapping it in, drawing, and swapping back, so all the code that draws
  and takes clicks keeps working on `here`, for either view. What is shared takes what each view wants: the reader and the
  basemaps gather the wishes of both views in a frame (each view's most urgent first, in turn) and drop what neither wants; a
  basemap keeps a seen area and drapings per view; the 3D card a target per view; the ids take the view's number. Every existing
  test passes unchanged.
- **The views.** "Split" in the toolbar, a menu with "Beside" and "Below", opens a second view as a copy of the one in use (same
  place, 2D or 3D); a drag on the line between them sets their shares. Each view has a small bar in its top right corner: "2D"/"3D",
  "Follow the other view", and "Close this view". The toolbar, the panels and the status bar act on the view in use, which a click
  or a drag in a view makes it; a thin line in the colour of selection frames it. Following: two 2D views keep the same middle
  and scale; a 2D and a 3D view keep the 2D middle on the 3D target, and the 2D view marks the camera. Tools work in the view
  where they start.
- **A map theme per view.** A view's bar gets "Theme:" (all layers, or a theme of the map), which draws the view with the theme's
  shown and opacity, and its styles.
- **Projects** (still version 7, unreleased): `"views": { "split": "beside" | "below", "share": 0.5, "other": { "view": ...,
  "scene": ..., "theme": "Ground", "follows": true } }`, the first view staying where it is now (`view`, `scene`); `theme` for the
  first view too. `picture` draws the first view, as now.
- **Tests:** the groundwork with every test unchanged; two views drawn, each with its theme; following both ways; a measurement
  in one view while the other moves; closing a view; tiles wanted by both views and by one; two 3D views on the software
  renderer; projects kept and read.

Progress of part 4 (on `map-arranged-4`, committed):
- Groundwork built and tested: `MapView` in `app/mod.rs`, held as `App.here`, with its number (all 430 window tests passed
  unchanged); the reader and the basemaps keep what each view wants and take it in turn (`in_turn`), and a basemap keeps a seen
  area and drapings per view (tests in `reader.rs` and `basemaps.rs`, each seen to fail on a break).
- The 3D renderer keeps a canvas per view (frame buffer, draws, lifts, target, shapes in use), drops a view's canvas once it is not
  drawn, and forgets shapes no canvas uses (test in `scene3d/gpu.rs`, seen to fail on three breaks); the ids of the map, the 3D problem
  and the compass carry the view's number.
- Tiles of a look: a tile key names the map's look or a view's own (`Look` in `reader.rs`), so a 3D view's draped tiles and the
  features it leaves out (lifted) no longer touch the tiles a 2D view beside it shows (tests in `reader.rs`, seen to fail on two breaks).
  434 window tests pass.
- The second view (`app/views.rs`, tests in `app/tests/views.rs` and one in `app/tests/scene3d.rs`, each seen to fail on its own
  break): "Split" on the toolbar (Beside, Below) copies the view in use; a press or a scroll makes a view the one in use, which
  alone takes the keys and the toolbar, framed in the colour of selection; each view's bar ("Follow the other view", "Close this
  view") sits in its top right corner, below the toolbar where they would meet (leaving room for it instead made the toolbar a tall
  column); the line between the views sets their shares; following is one switch for both views. 439 window tests pass.
- A theme per view ("Theme:" in its bar, only when the map has themes): while a themed view is drawn, the map takes the theme's shown,
  opacity and groups and gets its own back afterwards; styles of the theme that differ from the map's are drawn from the view's own
  look; "Save picture" takes the theme of the view in use; renaming and deleting a theme in the panel "Layers" follow in the views
  at once; a view that is left alone drops its theme (tests in `app/tests/themes.rs` and core `theme.rs`, each seen to fail on its
  own break). 440 window tests pass.
- Projects keep the views (version 7): the top-level `"theme"` of the first view, and `"views"` with `split`, `share`, `follows` and
  `other` (its `view`, `scene` and `theme`); `follows` sits beside the split rather than inside `other`. How the window is shared is
  no change of the project, like the view and the 3D view; a first view's theme is kept only beside a second view. The second
  view opens in 3D once its heights are on the map. Python keeps the views, dropping a theme that is gone and a 3D view whose
  heights are gone (tests: core `projects.rs`, window `scene3d.rs`, Python `test_maps.py`, each seen to fail on its own break).
- The real window (`check-window`'s `views.ps1`, on the graphics card and on WARP): beside and below, a 3D view beside a flat one that
  marks its camera, the view in use framed, a theme for one view, and closing. Full suites passed on Windows (1545, Python 245) and in
  el9 (1542, Python 253). Merged into `main`.

Plan of part 5, bookmarks and the panel "Whole map" (drafted 2026-12-25, on `map-arranged-5`), within the user's decision that bookmarks
are kept in the project only:
- **What the code has:** panels are a fixed list (`panels` in `app/mod.rs`, places kept in the settings), "Style" and the others open on
  the right and close again; each view has its `History` for "Back" and "Forward"; "Save picture" draws the map from the window's open
  layers in the background (`saving::save` over a `saving::Order`); `Project::with_theme` is how `picture --theme` and Python draw a theme.
- **The engine:** `Bookmark { name, area, crs, camera }`: the rectangle a view showed, in the coordinate system of the map then, and the
  camera when it was in 3D. `Bookmark::area_in(map)` gives the rectangle in another system (its edges reprojected at several points,
  then their bounds) and `camera_in(map)` the camera's target there, heading and the rest kept. Projects keep them, as version 7:
  `"bookmarks": [{ "name": "Site", "view": {...}, "crs": {...}, "camera": { "target", "height", "heading", "tilt", "distance" } }]`,
  at most 1000, each name once. `Project::at_bookmark(name)` gives the project with its view there (an error that lists the names
  when it has no such bookmark), for `geotiffy picture --bookmark NAME` (with or without `--theme`) and Python `picture(bookmark=...)`.
- **The window:** "Bookmarks" and "Whole map" on the toolbar, after "Back" and "Forward", open and close the two panels, on the right.
  "Bookmarks": "Add" keeps the view in use under "Bookmark 1", "Bookmark 2"... with its name field open at once; a click on a name goes
  there in the view in use; its "..." menu has "Update" (to the view in use as it is now), "Rename" and "Delete". Going there: a 2D
  view shows the whole rectangle; a 3D view takes the camera of a 3D bookmark, or else looks at the middle of the rectangle from as far
  as shows it, with its heading and tilt as they were. Going there can be undone with "Back". Bookmarks are a change of the project,
  unlike the views. A new map has none.
- **"Whole map":** every layer the map shows, small, over the extent of all of them, drawn in the background from the open layers as
  "Save picture" draws (basemaps at the level that suits its size), again when the map has changed and the drawing is half a second
  old. On it, the rectangle of each view, the view in use's in the colour of selection, and a 3D view's target with the line from its
  eye. A click or a drag there puts the middle of the view in use at that place, its scale or distance kept. Without layers it says so.
- **Python:** `project.bookmarks` holds them by name: `geotiffy.Bookmark((west, south, east, north), crs=None)`; one from the window
  keeps its camera as it is. `picture(bookmark=...)` and `save_picture(bookmark=...)`.
- **Tests:** a bookmark kept and read, in another system than the map's (against PROJ), refusals (a bad rectangle, a name twice, an
  unknown field); `picture --bookmark` against `picture` of the same rectangle; in the window: add in 2D and in 3D, go there in each
  kind of view, "Back", update, rename, delete, a project change, saved and opened; the whole map's drawing of a raster, a click and a
  drag that move the view in use, the rectangles of two views; Python's bookmarks and pictures.
- **What can go wrong:** a rectangle that reprojects to nothing (outside the area of the system) is an error message, not a jump; a
  bookmark of a map without a coordinate system on a map with one, and the reverse, is used as its numbers; a camera whose target lies
  outside the heights still goes there; a whole map of a map whose layers lie far apart is small but drawn; the drawing is never started
  while one is still being drawn.

Progress of part 5 (branch `map-arranged-5`):
- Built and tested: the engine and `picture --bookmark` (commit 1aa23f8); the panel "Bookmarks" in the window, with its toolbar button,
  in 2D and 3D, kept in projects (commit 92ac3b0, `app/bookmarks.rs`, tests in `app/tests/bookmarks.rs`, each seen to fail on a break).
  "Back" after going to a bookmark comes from the view's history, which keeps a view once it has settled.
- The panel "Whole map" (commit b8804ee, `app/whole_map.rs`, tests in `app/tests/whole_map.rs`): drawn through `saving::draw`, which
  `saving::save` now calls, with basemaps at `screen_level` for its size; drawn again when what it shows changes (compared at most every
  half second), never twice at once. Python (commit 3e86154): `geotiffy.Bookmark`, `project.bookmarks`, `picture(bookmark=)`. Documents and
  the check-window step `bookmarks.ps1` (commit a427d4b). Each new test was seen to fail on a break (8 window bookmark breaks, 7 whole map,
  5 Python). Full suites: Windows 1555 and Python 246; el9 1552 and Python 254; `cargo deny` ok; the real window on the card and on WARP.

## Planning: vector layers, editing and analysis

Drafted 2026-12-23 from reading the code, the research of 2026-12-20 ([below](#later-vector-layers-editing-and-analysis)) and a new check of
the libraries. The list of features, with what is in this phase, is [docs/qgis-vector-features.md](docs/qgis-vector-features.md). Branch
`vector-editing`.

### What the code has today

- **Read only.** `Features` (`crates/core/src/features.rs`) holds a whole layer in memory in columns of its own: corners, a height per corner
  (NaN for none), rings, shapes of three kinds (multi-shapes are flattened as they are read), typed columns (text, whole, number), within
  `MOST_BYTES` and `MOST_MEMORY` (1 GiB each). It has no way to change a feature; `PlacedFeatures` keeps them in the map's system with its own
  index of boxes.
- **Writing** is `LineFile::write_features` (`lines.rs`), made for the lines and polygons of tools (contours, polygons, streams, cut and fill):
  one kind of shape, values given as numbers or fixed texts, GeoJSON always in degrees (RFC 7946), DXF by a writer of our own. No code writes
  a `Features`.
- **No geometry library.** Point in polygon (`PlacedFeatures::touches`), the scanline fill (`cut::Fill`), planar and geodesic area and length
  (`ruler.rs`, GDAL), ear clipping (`triangles.rs`), crossing segments (`sections.rs`). `geo-types` 0.7.21 is in the lock only through `gdal`.
- **Window:** a vector layer has "Zoom to layer", "Style", "Move up", "Move down", "Reload" and "Remove from the map"; the panels "Analyse",
  "Edit" and "Export" take rasters only. Shapes are drawn with `Measuring` (`app/measuring.rs`): a click adds a corner, a double-click or
  Enter ends, Backspace takes the last one back; corners cannot be dragged, and nothing snaps.
- **Python** reads a vector's columns and the features at a place (`Vector.at`), with no coordinates and no writing.

### Libraries, checked 2026-12-23

From crates.io, GitHub and the RustSec database (all fetched that day):

| Crate | Latest | Upkeep | Note |
|---|---|---|---|
| `geo` | 0.34.0, 2026-11-30 | 4 releases in a year, about 20 people with commits, issues answered | Rust 1.90 at least (ours: 1.95). Open crashes: `relate` and `interior_point` on -0.0 (#1663, #1578), `voronoi_edges` (#1558), overflow in `contains` (#921) |
| `i_overlay` 9.4.0 (in `geo`) | 2026-12-20 | One author writes 94% of it, 5 major versions in 2026, answers within days | No open crash; XOR of two equal regions is not empty (#110). Its old advisory (RUSTSEC-2025-0165) is for `i_tree` below 0.10; it takes 0.20 |
| `rstar` 0.14.0 (in `geo`) | 2026-11-01 | Several maintainers, answered | The R-tree for nearest and within |
| `spade` 2.15.1 (in `geo` by default) | 2026-03-24 | One maintainer, no answer to any of 14 issues since 2026-09, 4 open crashes | `geo` needs it for `MakeValid`, Voronoi and Delaunay |
| `clipper2-rust` 2.0.4 | 2026-12-17 | One main author, answers in days | BSL-1.0, the fallback for boolean operations |

GDAL's own Delaunay triangulation (`GDALTriangulationCreateDelaunay`, through the qhull inside GDAL) is in our build: tried on 2026-12-23,
5 points gave the 4 triangles expected. With it, `geo` can do without `spade` (and without `earcut`, which our ear clipping replaces).
Since `geo` crashes on -0.0 in places, every shape is cleaned of -0.0 before it goes to `geo`, and each call of it is run so that a panic
becomes the message "the operation failed on feature N", never a crash.

### Design

- **A layer that changes.** `Features` gets a way to change: a feature is replaced, added or removed whole, with its values, and a column is
  added, removed or renamed. Each change is a step of undo (the old and the new feature), kept in memory as the layer is. The layer is
  checked against the limits after each change, so an edit can never make a layer that could not be opened again.
- **One writer of layers** for GeoPackage, GeoJSON and Shapefile, which the tools' writer becomes: every kind of shape (several kinds in a
  GeoPackage; one per Shapefile, which then asks how to split), every column, heights kept, read back and compared before it takes its
  place. What a format cannot hold is said before saving: names of Shapefile columns longer than 10 letters, texts over 254 bytes, a layer in
  metres that GeoJSON turns into degrees.
- **Writers of our own for KML, KMZ, GPX and CSV** (the user, 2026-12-23). They keep everything of the original file that the edit did not
  change: a KML's styles, folders, overlays and elements our reader passes over stay as they were, and only the features changed are
  written anew; a KMZ keeps its pictures and every other file in it, such as a DJI mission's WPML ([request](#request-dji-missions-and-flight-planning)). GPX holds waypoints, routes and tracks with a few fixed fields, so other columns go into its
  extensions, and a CSV holds points only: what does not fit is said before saving.
- **Selection** lives with the layer in the window, drawn over the map and in 3D. Every tool takes "Only the selected features" when there are
  some; the command line takes `--where <expression>`, and Python a list of rows or the expression.
- **Expressions over columns** with a reader of our own beside that of the raster calculator: numbers, texts in quotes, comparisons, `and`,
  `or`, `not`, `+ - * /`, `length`, `area`, `x`, `y`, `height`, and functions such as `round` and `lower`. Selecting, filtering the table and
  calculating a column share it.
- **The panel "Table"** below the map, beside "Chart": the features of the layer chosen in "Layers", sorted by a click on a column, filtered by
  an expression, a click on a row selects and Ctrl+click adds; with editing on, a cell is changed in place; the statistics of a column below.
  Only the rows on screen are made, so a million features scroll as fast as ten.
- **Editing in the window.** "Edit" in the menu of a vector layer starts it (the panel "Edit" then shows the tools for features: add, move
  corners, move, copy, delete, merge), saving and undo as for rasters: "Save" asks before what the format cannot hold, and the questions before
  closing know of it. Corners are dragged; a click on an edge adds one, Delete removes the one under the pointer. Snapping to corners and edges
  of the layers shown, within 10 pixels of the screen, on unless turned off. In 3D, a corner is moved over the ground and takes the height of
  the ground, or of the layer named in "Heights from:", or keeps its own.
- **The tools** go in the panel "Analyse", which then shows the tools that fit the layer chosen: those for vector layers when it is one, and
  those that make rasters from features (interpolation, heatmap, line density, rasterize, distance). Each writes a new file that becomes a
  layer, as the raster tools do. The list "Tool:" is grouped under headings; where everything goes for good is the review of the interface
  (phase 8).
- **Heights.** `geo` is flat. A tool keeps the heights of the corners it keeps (simplify, clip of a line, reproject), gives new corners on an
  edge the height between its ends (densify, intersections of lines), and leaves the rest without (buffer, hulls, union). "Heights of a raster
  onto the corners" gives any layer heights again.
- **Rasters from points** are made tile by tile for a raster of any size: inverse distance with the nearest points from the R-tree (a
  radius, a number of points, a power), triangles (TIN) from GDAL's Delaunay, a heatmap with a quartic kernel (as QGIS's default, from
  training knowledge, to be checked) and a weight column, line density by length within a radius. Distance to cells through
  `GDALComputeProximity`; distance to features rasterizes them first. The pixel size, extent and system come from a raster named with
  `--like` or are typed.
- **Command line:** one command per tool, as for rasters (`select`, `buffer`, `dissolve`, `clip`, `interpolate`, `heatmap`, `rasterize`,
  `proximity`, ...), with `--where`, and `edit` taking vector files for values and columns. **Python:** a `Vector` gives its features with
  their coordinates, as dicts with `__geo_interface__` so that Shapely and GeoPandas read them (from training knowledge, to be checked),
  changes them, saves, and has a method for each tool.
- **3D** (kept in mind since 2026-12-19): the selection and the shape being edited are drawn over the ground; corners moved in 3D take heights
  as above. Results of tools are layers like any other, so 3D shows them without more work.

### Parts (proposed order)

1. **The table and selection:** the writer of layers, "Save as", the panel "Table" (read only), selecting by click, rectangle, polygon and
   expression, zoom to and save the selection; `select` and `--where`; Python's features with coordinates.
2. **Editing values and columns:** a layer that changes, with undo and saving, back into each format the layer came from (the writers of
   KML, KMZ, GPX and CSV); editing in the table, calculating a column, new layers.
3. **Editing shapes:** adding, moving corners, moving, copying, deleting and merging features, snapping, in 2D and in 3D.
4. **Shapes from shapes,** with `geo`: buffer, dissolve, hulls, centroids and a point on each surface, simplify, densify, check and fix,
   polygons and lines, parts to features, reproject and merge layers.
5. **Overlay and location:** clip, intersection, union, difference, symmetrical difference, points where lines cross, select and join by
   location, count points and sum lengths in polygons, distance to the nearest, join by a column.
6. **Triangles and interpolation:** Delaunay and Voronoi layers, interpolation by triangles and by inverse distance.
7. **Densities and distance:** heatmap, line density, rasterize, distance to cells and to features.
8. **Rasters into features:** values of a raster at points and statistics in polygons as new columns, heights of a raster onto corners.

Each part comes in the window, the command line and Python, with its tests, the documents and the check of the real window.

### Decided by the user, 2026-12-23

- **The list and the order** are left to Claude, for the best outcome. The order stays as drafted: the table and selection bring the writer
  of layers that every later part needs, and the rasters from features come last, since they only add tools.
- **An edited layer of KML, KMZ, GPX or CSV is written back in its own format,** with writers of our own. DXF stays read only: an edited DXF
  layer is saved as a GeoPackage, GeoJSON or Shapefile.
- **An edited GeoPackage is saved as a new copy,** read back and checked, then swapped in, as the rule for edits says; slow only for large files.
- **`spade` stays out.** `geo` comes without its default features; GDAL's triangles serve TIN, Delaunay and Voronoi, and shapes are fixed with
  `i_overlay`, to be tried in part 4.

### Progress of part 1: the table and selection

Built and tested, on `vector-editing`:
- Expressions over columns (`crates/core/src/expression.rs`, tests beside it): bare or double-quoted columns, single-quoted texts,
  comparisons, `and`, `or`, `not`, arithmetic, `||`, `like`, `ilike`, `in`, `is null`, `$area`, `$perimeter`, `$length` (on the
  ellipsoid), `$x`, `$y`, and functions; checked against the kinds of the columns before anything is worked out; nulls as in SQL.
  `Features::select`.
- The writer of layers (`crates/core/src/features/writing.rs`, tests in `crates/core/tests/saving_features.rs`): `Features::save` to a
  GeoPackage, GeoJSON or Shapefile through `NewFile`, read back and compared; `Features::not_kept` says what a format loses, and refuses
  what it cannot hold. GeoJSON and Shapefiles turn rings to their own direction, which the tests allow.
- Sorting and the summary of a column (`crates/core/src/features/columns.rs`).
- The command `select` with `--where` (`crates/geotiffy/src/select.rs`, test in `tests/command_line.rs`, guide with the expressions in
  `docs/command-line.md`).

- Python (`crates/python/src/vectors.rs`, `_vector.py`, tests in `tests/test_vectors.py`): `Vector.features()` with their shapes as
  GeoJSON and `__geo_interface__` (Shapely 2.2.0 read them in a throwaway environment; GeoPandas not tried), `Vector.select`, `Vector.save`
  with the warning `NotKept`.
- The window (`app/table.rs`, `app/selection.rs`, tests in `app/tests/table.rs`): the panel "Table" below the map (rows drawn only in
  sight, sorting and the summary of a column, "Filter" and "Select" by an expression, a click and Ctrl+click on rows, "Invert", "Clear",
  "Only the selected"), picking on the map by a click, a rectangle or a polygon (`PlacedFeatures::touching` in the core), the selected
  features drawn around in yellow on the map and in 3D (the first 200,000 corners of them), "Zoom to them", "Save them as", and "Table"
  and "Save as" in the menu of a vector layer. Saving asks before what the format does not keep, and never replaces a file the map shows.

- Checked: the real window (`features-table.ps1` of the skill check-window, and its usual steps), and each new test seen to fail once.
  That found a bug, fixed: in RFC 7946 mode GDAL cuts shapes at the date line, which without GEOS drops points that share a feature with
  other shapes, so saving such a feature as GeoJSON was refused. The cutting is turned off (`WRAPDATELINE=NO`), since the writer already
  turns the corners into longitudes and latitudes.

Done and merged on 2026-12-23. Full suites before the merge passed on Windows (1339, Python 219) and in el9 (1336, Python 227); clippy, fmt,
ruff, mypy and cargo deny are clean.

### Plan of part 2: editing values and columns (2026-12-23)

On branch `vector-editing-2`. "New layers" moves to part 3: an empty layer is of no use until shapes can be drawn into it.

- **Features that are cheap to copy.** The corners, rings, shapes and each column are shared (`Arc`), so the window and the editing each hold
  their own `Features`, and a change copies only the column it touches. Layers read through GDAL keep the number GDAL gives each feature
  (its FID), so saving can find it again.
- **`VectorEditing` in the core**, as `Editing` is for rasters: set a value in some features, calculate a column from an expression (into a
  column there, or a new one whose kind the expression gives; a number into a column of whole numbers is rounded, and said so), add, remove and
  rename a column. Each is a step of undo that keeps only the old values it replaced. Limits are checked before a change. It refuses to save
  when the file changed outside since editing began.
- **Saving back in its own format,** always into a new file first, checked, then swapped in:
  - GeoPackage, GeoJSON and Shapefile: a copy of the file (with all of its parts) is changed through GDAL, feature by feature by its FID, and
    column by column; then read back and compared. Other layers of a GeoPackage and everything GDAL does not touch stay as they were.
  - KML, KMZ and GPX: a writer of our own copies the text of the file and writes anew only the values that changed, in the elements they
    came from (`name`, `description`, `Data`, `SimpleData`, GPX's own fields and its extensions); a new column becomes `Data` in KML and an
    extension in GPX. A KMZ keeps every other file in it as it was. A file not in UTF-8 is written in UTF-8, which is said before saving.
  - CSV: rows that did not change are copied as they are; the others are written with the file's separator, quotes and decimal mark.
  - DXF is read only: "Save as" instead.
- **Command line:** `edit` takes a vector file: `--set column=expression` (with `--where`), `--add-column name:text|whole|number`,
  `--remove-column`, `--rename old=new`. **Python:** `Vector.edit()`, with the same, undo and `save`.
- **Window:** "Edit" in the menu of a vector layer starts editing in the panel "Table": a double-click on a cell changes it, a column's name
  has "Rename" and "Remove" on a right click, and the panel has "Add column", "Calculate" (an expression into a column, for the selected
  features or all), "Undo", "Redo" and "Save". Ctrl+Z, closing and the questions before closing work as for rasters.

Steps, each committed when tested: the shared `Features` and FIDs; `VectorEditing`; saving through GDAL; KML, KMZ and GPX; CSV; the command
line; Python; the window; the documents and the check of the real window.

Progress (on `vector-editing-2`):

- **Built and tested, 2026-12-23:** the shared `Features` and FIDs (`Shared` in `features.rs`); `VectorEditing` (`features/editing.rs`, 7
  unit tests); saving through GDAL into a GeoPackage, GeoJSON or Shapefile (`features/updating.rs`, `NewFile::copy_from`; 6 tests in
  `crates/core/tests/editing_features.rs`: a GeoPackage with another layer, undo after saving and saving again, GeoJSON in UTM, a
  Shapefile with the files beside it and what it cuts short, a file changed outside, DXF refused, stopped halfway). Each test was seen to fail
  on a break of the code it covers. Columns carry ids that never change while edited, so a step undone after a save still finds its column
  in the file. Only the values that changed are written, so a date or a list read as a text stays as the file has it. Saving checks the
  file's size and time against those when it was read (or last saved), and refuses if they differ.
- **Built and tested, 2026-12-23: KML, KMZ and GPX** (`features/markup/rewriting.rs`; 6 more tests in `editing_features.rs`, each seen to
  fail on a break). The readers now note where each value of a feature is in the text (`Spots` in `markup.rs`), and saving copies the text
  with only the changed values written anew: replaced in place, taken out with their line, or added where the schema puts them (KML's
  `name` and `description`, GPX's own elements in their order; other columns as `Data` in `ExtendedData`, or in GPX's `extensions`). A
  KMZ is written anew by GDAL with every other file in it unpacked and packed again, the same bytes. A file not in UTF-8 is saved in UTF-8,
  its declaration changed, and `not_kept` says so; it also says which columns without values a KML or GPX cannot keep. Refused: a GPX
  column whose name is not an element's name, or that of one of GPX's own elements (`ele`, `link`, ...), and changes to `track` and
  `segment` of track points, which the file does not hold. Read back, the columns are compared by name, since such a file has no order or
  kind of its own for them.
- **Built and tested, 2026-12-23: CSV and TXT** (`features/table_writing.rs`; 3 more tests, each seen to fail on a break). Features read
  from a table now keep how it was read (`VectorInfo::table`). Rows that did not change, empty lines and rows without a place are copied
  as they are; a changed row is written anew with the file's separator, quotes where a field needs them, and its decimal mark. A column
  that goes or comes changes every row and the header; the columns of the place then move, and the editing reads the table so from then
  on. `not_kept` says when a table without a header loses the names of columns, and when a file not in UTF-8 is saved in UTF-8.
- **Built and tested, 2026-12-23: the command line** (`crates/geotiffy/src/edit_features.rs`; a test in `command_line.rs`, seen to fail on
  four breaks). `edit` takes `--set` (with `--where`), `--add-column`, `--remove-column` and `--rename` for a file of features, made in
  that order, into the file itself with `--in-place` or into a new GeoPackage, GeoJSON or Shapefile; with options for rasters it is
  refused. Documented in `docs/command-line.md` ("edit", "Features").
- **Built and tested, 2026-12-23: Python** (`crates/python/src/vector_editing.rs`, `geotiffy/_vector_editing.py`; 4 tests in
  `test_vector_editing.py`, seen to fail on seven breaks, and an example in `docs/python.md`). `Vector.edit()` reads the file again and
  returns a `VectorEditing`: `calculate` (with `where` or `rows`), `set`, `add_column`, `remove_column`, `rename_column`, undo and redo,
  `columns`, `features` and `select` as edited, `save` (with `NotKept` warnings first; the `Vector` tells of the new file afterwards, and
  a table without a header is read with its place columns where they moved), `save_as` and `with`, which warns of unsaved edits.
- **Built and tested, 2026-12-23: the window** (`crates/geotiffy/src/app/feature_editing.rs`, the panel "Table" in `app/table.rs`; 2 tests
  in `app/tests/table.rs`, seen to fail on eight breaks). "Edit" in the menu of a vector layer opens the panel "Table" with a row "Editing:"
  ("Undo", "Redo", "Save", "Done", "Add column", "Calculate" for the selected or all); a double-click on a cell changes it, a right click on a
  column's name renames or removes it. Each step runs in the background; the map shows the features as edited. Ctrl+Z, Ctrl+Y and Ctrl+S,
  the mark of unsaved edits in the panel "Layers", and the questions before removing the layer or closing work as for rasters. A GeoJSON now
  keeps a new column that has no values yet (GDAL leaves a field out of a feature that was never given it), with a test.
- **Done, 2026-12-23:** the documents (README, CHANGELOG, `docs/command-line.md`) and the check of the real window (`features-editing.ps1` in
  the skill `check-window`: adds and calculates columns, undoes, changes a cell by a double-click, and saves). Windows: 1365 Rust tests and
  223 Python tests pass; Linux (el9): 1362 and 231. clippy, fmt, ruff, mypy and cargo deny are clean. Merged into `main`.

### Plan of part 3: editing shapes (drafted 2026-12-23)

On branch `vector-editing-3`. From reading the code: `Features` keeps the shapes of a layer flat, in the file's coordinates, and
`PlacedFeatures` places them again in the map's; `VectorEditing` matches the features as read with those edited by their row, which holds
only while none is added or removed; drawing (`Measuring`) adds corners by clicks and cannot drag them; drawing a shape in 3D returns to the
flat map; "Save as" already builds each kind of shape for GDAL (`writing.rs`, `geometry_kind`).

- **Features that come and go.** Each feature gets an id while it is edited, as columns did in part 2, so saving knows which were changed,
  added and removed, also after undo. New steps of `VectorEdit`: `Reshape` (a feature's shapes replaced, with its corners and heights),
  `Add` (features with their shapes and values), `Remove` and `Merge`. A step keeps only the features it replaced. Limits are checked first.
- **Saving shapes in each format:**
  - GeoPackage, GeoJSON, Shapefile: through GDAL by FID (`SetGeometry`, `CreateFeature`, `DeleteFeature`), the kind of shape the layer
    declares (a polygon into a layer of multipolygons is made one); a Shapefile refuses a kind other than its own, said before.
  - KML and KMZ: our writer replaces the text of `coordinates` of a placemark, takes a removed placemark out with its lines, and adds a new
    one at the end of its folder, with `name`, `description` and `ExtendedData` as part 2 writes them. The readers note where each
    placemark and its coordinates lie (`Spots`).
  - GPX: `lat`, `lon` and `ele` of waypoints and of the points of routes and tracks; a new waypoint, route or track at the end of the
    file in the order GPX wants; the layer "track points" moves and removes points, and refuses new ones (they belong to a track).
  - CSV and TXT: points only; the columns of the place are rewritten, a new row goes at the end, a removed row is taken out.
  - DXF stays read only.
- **Window.** "Edit" in the menu of a vector layer opens the panel "Edit" with the tools for its features, and the panel "Table" keeps its
  row "Editing:"; both share one history of undo, Ctrl+Z and "Save". The tools:
  - "Add": click corners on the map (a double-click or Enter ends, Backspace takes one back), a point by one click; a layer that holds
    several kinds asks which; the new feature's values are typed in the table, where it is selected.
  - "Corners": drag a corner of a selected feature; a click on an edge adds one, Delete removes the one under the pointer. The drag is drawn
    over the map, and the layer changes when it ends.
  - "Move": drag the selected features. "Copy": Ctrl+C copies the selected ones, Ctrl+V puts them into the layer being edited (also
    another one), values by the names of columns, placed in its system.
  - "Delete" the selected (also the Delete key while no corner is under the pointer), "Merge" the selected into one feature of several
    parts. Overlapping parts are not united until part 4 brings `geo`'s union.
  - "Snap to corners and edges" of the layers shown, within 10 pixels of the screen, on at first; the place snapped to is marked.
  - "New layer" in the "..." menu of "Layers": a GeoPackage, GeoJSON or Shapefile by the ending chosen in the dialog, in the map's
    system, with the kind of shapes (any, for a GeoPackage), no columns at first; it opens for editing.
- **3D:** the edits show over the ground as they are made. Moving and adding corners in 3D comes last, as its own step: a corner is picked
  in the scene, moved over the ground, and takes the height there.
- **Command line and Python:** `edit` takes `--remove-where EXPRESSION` and `--move DX,DY` (with `--where`); Python's `VectorEditing`
  gets `reshape`, `add`, `remove`, `move` and `merge`, with shapes as GeoJSON-like dicts (`__geo_interface__`), so Shapely's go in.
- **What can go wrong:** a polygon left with fewer than 3 corners or a line with fewer than 2 is refused, with a message; a ring that
  crosses itself is said (as "Measure area" says it) and allowed; moving the last corner of a point removes nothing; a merge of
  different kinds (a point and a polygon) makes a collection where the format holds one (GeoPackage, GeoJSON) and is refused otherwise.

Steps, each committed when tested: feature ids and the new steps; saving through GDAL; KML, KMZ and GPX; CSV; the window (add, corners,
move, delete, merge, snapping); copy and paste; new layers; the command line and Python; 3D; the documents and the check of the real window.

Decided by the user, 2026-12-23:

- **A merged feature keeps the values of the feature selected first;** those of the others go (undo brings them back).
- **A corner added on the flat map, in a layer with heights,** gets the height between the ends of the edge it is added on; any other new
  corner takes the height of the raster under it named in the 3D view's "Heights from:" (or a raster chosen in the panel "Edit"), and
  none where no raster is.

Progress (on `vector-editing-3`):

- **Built and tested, 2026-12-23: feature ids and the new steps** (`crates/core/src/features/editing/shaping.rs`; 3 unit tests, seen to fail
  on eight breaks). `VectorEdit` has `Reshape`, `Move`, `Add`, `Remove` and `Merge`; a step takes whole features out at their rows and puts
  others in, and keeps only those. Each feature has an id while edited, so `feature_origins` tells which feature of the file each one is.
  Shapes are checked first (corners that are places, 2 different corners for a line, 3 for a polygon, whose outline is closed). Saving
  refuses changed shapes until the writers learn them.
- **Built and tested, 2026-12-23: saving shapes through GDAL** (`features/updating.rs`; 3 tests in `crates/core/tests/editing_shapes.rs`,
  seen to fail on seven breaks). Features are found in the file by their FID through their ids, so a step undone after saving still finds
  its feature; one that the file no longer has is added again. New features are created before the removed ones are deleted, since
  GeoJSON would give a new one the number of one deleted and list it first. GDAL numbers the features of a GeoJSON or a Shapefile
  again as it writes them, so the read-back check matches them by number, and the editing takes the new numbers. A GeoPackage layer
  or Shapefile refuses a kind of shape it does not declare (a GeoPackage layer of points takes no multipoint, a Shapefile of lines or
  polygons takes several in one); GeoJSON takes any. Points merged are one shape of several points, as files read them back.
- **Built and tested, 2026-12-23: saving shapes into KML, KMZ and GPX** (`features/markup/rewriting/reshaping.rs`, the readers note where
  shapes and points lie; 4 tests in `crates/core/tests/editing_shapes.rs`, seen to fail on fourteen breaks). Corners are written in the
  text where they are while a shape keeps its kinds and runs, so the rest of the file stays as it was to the byte; a shape that changes
  its kind or runs is written anew, which loses what KML says of it besides its corners and `altitudeMode` (such as `extrude`). Heights
  say they are `absolute` or `relativeToGround`, and an altitudeMode that would drop them is refused. A removed feature goes with its
  line; a new one goes beside the feature before it (or after it), so the file keeps the order of the edits. Points of a placemark are
  now read as one shape of several, as other files keep them. In GPX the points of routes and tracks that did not move are left as they
  are, those moved keep what else they hold, and a merged track gets a segment for each line; each layer refuses what it cannot hold (a
  waypoint is one point, a route one line, a track point cannot be added), and heights above the ground. The read-back check now
  compares shapes and heights too.
- **Built and tested, 2026-12-23: saving points into CSV and TXT** (`features/table_writing.rs`; 2 tests in `editing_shapes.rs`, seen to
  fail on seven breaks). A moved point is written into the columns of its place; a removed row goes with the end of its line; a new
  row goes beside the feature before it (or after it), with the file's line ending. A table without a column of heights says that it
  keeps none. Anything but one point per row is refused. The read-back check of a table no longer reads rows past the end of a shorter
  file (one break made it panic).
- **Built and tested, 2026-12-23: the window** (`crates/geotiffy/src/app/editing/shapes.rs`, finding corners and edges in
  `placed_features.rs`, changing corners in `shaping.rs`; 2 unit tests and 3 window tests in `app/tests/shapes.rs`, seen to fail on
  fifteen breaks). "Edit" in the menu of a vector layer opens the panel "Edit" on it, whose "Layer:" lists rasters and vector layers
  together; it shares the row "Editing:" and one undo with the panel "Table". The tools "Add", "Corners" and "Move" take the clicks on the
  flat map (they end the 3D view, until its own step); with "Corners" or "Move" a click selects (Ctrl adds or takes out), "Delete" and
  "Merge" act on the selected, Delete over a corner removes it. Snapping finds the nearest corner, or else edge, of the layers seen within
  10 points. A new feature is selected; after a merge, the merged one; the selection follows undo. New corners in a layer with heights
  above the sea take those of the raster of the 3D view, or of "Heights from:" in the panel (read in the thread of the step); in one
  with heights above the ground they lie on it. The one selected first is remembered, for "Merge".
- **Built and tested, 2026-12-23: copy and paste** (`crates/geotiffy/src/app/feature_copying.rs`; 1 unit test and 1 window test, seen to
  fail on five breaks). Ctrl+C copies the selected features of the layer of the panel "Edit" (or else "Table"), and puts a line saying so on
  the clipboard: the system gives the window Ctrl+V only with text on the clipboard, and while it is that line, Ctrl+V puts the features
  into the layer being edited, this one or another: corners converted into its coordinate system, values into the columns of the same
  name (a value that does not fit the kind of its column is left out, and said). The pasted features are selected.
- **Built and tested, 2026-12-23: new layers** (`Features::create` in `features/writing.rs`, `crates/geotiffy/src/app/new_layer.rs`; 1
  engine test in `editing_shapes.rs` and 1 window test in `app/tests/shapes.rs`, seen to fail on nine breaks). "New layer" in the "..." menu
  of "Layers" offers points, lines, polygons or any kind, asks where, and makes an empty GeoPackage, GeoJSON or Shapefile (by the ending;
  a Shapefile needs one kind) in the map's system (GeoJSON in degrees), which opens in the panel "Edit". A file the map shows is not
  replaced. A Shapefile starts with the column "id": GDAL otherwise adds "FID" with the first feature. A layer of a Shapefile or a
  GeoPackage made for one kind now says so (`VectorInfo::declared`), and "Add" draws that kind without asking, even in an empty layer.
  Not tested by a click: the menu itself, which opens the system's file dialog (left to `check-window`).
- **Built and tested, 2026-12-23: the command line** (`crates/geotiffy/src/edit_features.rs`; a test in `command_line.rs`, seen to fail
  on five breaks). `edit` takes `--move DX,DY` (the features `--where` picks, or all; in the file's units) and `--remove-where
  EXPRESSION`, made after the values, so it can name one just set. `--where` alone is refused. Documented in `docs/command-line.md`.
- **Built and tested, 2026-12-23: Python** (`crates/python/src/vector_editing.rs`, `geotiffy/_vector_editing.py`; 3 tests in
  `test_vector_editing.py` and an example in `docs/python.md`, seen to fail on nine breaks). `VectorEditing` gets `add(shape, values)`,
  `reshape(feature, shape)`, `move(east, north, where=, rows=)`, `remove(rows)` or `remove(where=)`, and `merge(rows)`. Shapes are GeoJSON
  dicts or anything with `__geo_interface__` (a `Feature` too), read in Python into rings of corners. Not tested with Shapely itself,
  which is no dependency: a class with `__geo_interface__` stands in for it.
- **Built and tested, 2026-12-23: 3D** (`canvas.rs`, `editing/shapes.rs`, `feature_editing.rs`, `scene3d/mod.rs`; a window test in
  `app/tests/scene3d.rs`, seen to fail on eight breaks). The tools of the panel "Edit" for shapes work over the ground of the 3D view
  and no longer end it; starting the 3D view keeps the tool chosen. A drag of a corner or of features holds the camera still. A
  corner moved over the ground, in a layer with heights above the sea, takes the height of the raster of the 3D view there (one in
  a layer with heights above the ground keeps its own); new corners take theirs as on the flat map. Selected corners and the
  previews are drawn on the ground, also for a layer drawn at its own heights, which is picked where `clicked` finds it.
- **Built and tested, 2026-12-23: the documents** (README, CHANGELOG, `docs/command-line.md`, `docs/python.md`), and window tests for the
  warning of an outline that crosses itself and for snapping to a layer in another coordinate system (two rows of "What can go wrong"),
  each seen to fail on a break.
- **Checked and merged, 2026-12-23:** `check-window` on Windows (both windows, the buttons, no console windows) and in WSL (both
  still open, the same picture; WSLg's sockets had to be reached under `/mnt/wslg`, now in the skill). Full suites passed on Windows
  (1390, Python 226) and in el9 (1387, Python 234).

### Plan of part 4: shapes from shapes (drafted 2026-12-23)

Branch `vector-editing-4`. What `geo` 0.34.0 offers was read in its documentation on docs.rs that day (the trait pages of `Buffer`,
`ConcaveHull`, `Simplify`, `SimplifyVwPreserve`, `Validation`, `MakeValid`, `BooleanOps`, `InteriorPoint`, and its `Cargo.toml`). Not read
there, so to be checked when building: the signatures of `ConvexHull`, `Centroid`, `Densify` and `unary_union`, and whether any of them is
behind a feature.

- **`geo` comes in** as 0.34.0, pinned, `default-features = false`: that leaves out `spade` (as decided), `earcut` and `multithreading`.
  `i_overlay` and `rstar` always come with it. `multithreading` stays off, since it hands `i_overlay` a thread pool of its own and the
  rule for threads is that we join them ourselves: features are shared out over threads by `compute.rs`, each thread a share of them.
- **One engine module, `crates/core/src/shape_tools.rs`** (with a folder for the tools), turns a feature into a `geo` shape and back: a
  feature's shapes become a `MultiPoint`, `MultiLineString` or `MultiPolygon`, cleaned of -0.0 first, and each call into `geo` runs under
  `catch_unwind`, so a panic is "the operation failed on feature N". Every tool takes a `Features`, the rows to use (`--where`, the
  selection, or all) and its options, reports through `job.rs`, and gives a new `Features` that is saved with `Features::save` (GeoPackage,
  GeoJSON, Shapefile), so writing, reading back and the checks are those of part 1. A result keeps the columns of its source unless the tool
  says otherwise.
- **Layers in degrees.** A distance (buffer, simplify, densify) is in metres: each feature is worked on in an azimuthal equidistant
  projection centred on it, through PROJ as reprojecting does, and brought back. In a projected layer the distance is in its units.
- **The tools:**
  - **Buffer:** a distance (negative shrinks polygons), ends round, square or flat, corners round, mitred or bevelled, each feature on its
    own or dissolved into one.
  - **Dissolve:** all features into one, or one per value of a column (or of several). A dissolved feature keeps the values of the first
    of its features, as "Merge" in the panel "Edit" does (the user's decision for merging, 2026-12-23). Polygons are joined with
    `unary_union`; lines and points are gathered into one feature.
  - **Hulls:** convex or concave (`geo`'s concavity, 2 by default, smaller is tighter), for each feature, all of them, or one per value of a
    column.
  - **Centroids** and **a point on each surface** (`InteriorPoint`, which always lies inside a polygon).
  - **Simplify** with a tolerance, and **densify** with a longest edge. **Borders stay shared** (the user's decision, 2026-12-23):
    simplify is our own, not `geo`'s. Rings are cut into arcs where the polygons that share them change; each arc is simplified once
    (Douglas-Peucker), so the polygons on both sides of it get the same corners and no gap or overlap opens between them; a corner is
    kept where dropping it would make a ring cross itself or another arc. Lines are simplified the same way, an arc each.
  - **Check shapes:** `Validation` lists each feature's problems (a ring that crosses itself, too few corners, a hole outside its outline).
    **Fix shapes:** without `spade` there is no `MakeValid`; a polygon is fixed by `i_overlay`'s union of it with itself, to be tried on the
    problems `Validation` names, and a feature it cannot fix is said and kept as it was.
  - **Polygons to lines** (each ring a line), **lines to polygons** (each line closed by joining its ends, as QGIS does; a line of fewer than
    three corners is left out and counted), **parts to features** (each shape of a feature its own feature, with the values of its feature).
    Polygons made from a network of lines that only together enclose an area need lines cut where they cross: left for part 5, which brings
    that.
  - **Reproject** a layer into another coordinate system, and **merge layers** into one: columns joined by name, a column "layer" naming the
    source, each layer reprojected into the system of the first. Several kinds of shape go into a GeoPackage or GeoJSON; a Shapefile says
    before saving that it holds one kind.
- **Heights,** as the phase says: kept where a corner is kept (simplify, reproject, parts, polygons and lines), between the ends on a new
  corner of an edge (densify), none for new shapes (buffer, hulls, dissolved polygons, fixed polygons, centroids).
- **Window:** when the layer chosen in "Layers" is a vector layer, the panel "Analyse" lists these tools under the heading "Shapes", each
  with its options, "Only the selected features" when some are selected, a file name and "Make"; the result becomes a layer, as with the
  raster tools. "Check shapes" makes no file: it lists the problems in the panel, and a click on one selects its feature and zooms to it.
- **Command line:** `buffer`, `dissolve`, `hull`, `centroids` (with `--inside` for a point on each surface), `simplify`, `densify`, `fix`,
  `outlines` (polygons to lines), `parts`; `polygons` takes a file of lines as well as a raster, `convert --crs` and `merge` take vector files
  as `edit` does, and `validate` checks the shapes of a vector file (exit code 1 when one has a problem, as damage is). Each has `--where`
  and `--json`.
- **Python:** a method of `Vector` for each tool, writing a result file as the raster tools do, with `where` and `rows`.
- **3D:** results are layers like any other, at the heights above.

What can go wrong, each with a test: a shape `geo` panics on (the -0.0 of #1663 and #1578); a buffer in degrees near a pole and across the
date line; a negative buffer that makes a polygon vanish (left out and counted, not an empty feature); dissolving by a column with no value
in some features (one group of its own); simplify with a tolerance larger than the feature; a fix that cannot fix (kept and said); merging
layers whose columns share a name with different kinds (a text column); stopping a long tool (no file left behind).

Steps, each committed when tested: (1) `geo` in, the module that turns features into its shapes and back, the threads and the local
projection; (2) the tools in the engine but simplify; (3) simplify with shared borders; (4) the command line; (5) Python; (6) the window;
(7) the documents, `check-window`, the full suites, the merge.

Progress (on `vector-editing-4`):
- **Built and tested, 2026-12-23: step 1.** `geo` 0.34.0 without its defaults (17 crates come in, `cargo deny` passes); `shape_tools.rs`
  turns shapes into `geo`'s and back without -0.0, guards each feature (`guarded`), works in rounds of threads that are joined
  (`each_row`), and measures in metres around features in degrees (`Local`: an azimuthal equidistant projection for each degree,
  made with `OSRSetAE`). A tool's layer is made by `Features::made` (`features/editing/shaping.rs`), with the checks of editing.
- **Built and tested, 2026-12-23: step 2, but for merging layers.** In `shape_tools/`: buffer (`buffer.rs`), dissolve and hulls
  (`groups.rs`), centroids and points on surfaces, outlines, lines to polygons, parts, densify and reproject (`conversions.rs`), check
  and fix (`checking.rs`). Tests in `crates/core/tests/shape_tools.rs` against formulas, geographiclib and PROJ, and in
  `shape_tools.rs`; each seen to fail on a break. A hole outside its outline is fixed into a polygon of its own, as GEOS's MakeValid
  by linework does.
- **Built and tested, 2026-12-23: merging layers** (`Features::merge` in `conversions.rs`, `Features::merged` in
  `features/editing/shaping.rs`), with its test; each break seen to fail.
- **Built and tested, 2026-12-23: step 3, simplify with shared borders** (`shape_tools/simplify.rs`). Corners are numbered by place,
  rings cut into arcs at junctions (where the rings through a point part, the ends of lines, and the lowest corner of a ring that
  nothing meets), each arc simplified once by Douglas-Peucker, in metres around it for a layer in degrees. Three guards put corners
  back until all hold: each polygon ring keeps 3 corners, no simplified edge crosses or touches another, and a feature that was right
  stays right (a hole that a shorter outline would leave outside, which no crossing tells: its arcs keep all their corners, so its
  neighbours keep the borders they share). Four tests, worked out by hand; each break of the seven seen to fail at its assertion.
- **Built and tested, 2026-12-23: step 4, the command line** (`crates/geotiffy/src/shapes.rs`): `buffer`, `dissolve`, `hull`,
  `centroids`, `simplify`, `densify`, `fix`, `outlines` and `parts`, each with `--where`, `--layer`, `--as-layer`, the options for tables,
  `--overwrite` and `--json`; `convert` (with `--crs` or without), `merge` and `polygons` take files of features, refusing the options for
  rasters by name, and `validate` checks shapes (exit code 1 on a problem). `merge` takes no `--where`: select each file first. Three tests
  in `crates/geotiffy/tests/command_line.rs`, and `docs/command-line.md` ("Shape tools", and the sections of the four commands).
- **Built and tested, 2026-12-24: step 5, Python** (`crates/python/src/shapes.rs`, `Vector` in `geotiffy/_vector.py`): `buffer`,
  `dissolve`, `hull`, `centroids`, `simplify`, `densify`, `fix`, `outlines`, `lines_to_polygons`, `parts` and `reproject` write a new file
  and return `MadeShapes` (the layer, how many were made and left out, and for `fix` the problems it could not mend); `check_shapes`
  returns `ShapeProblem`s; `merge` joins layers. Each takes `where` or `rows`; a table of points keeps the system it was read in
  (`Features::assuming`). Four tests in `crates/python/tests/test_shape_tools.py`, an example in `docs/python.md`; each of the 13 breaks
  seen to fail at its assertion.
- **Built and tested, 2026-12-24: step 6, the window** (`crates/geotiffy/src/app/shaping.rs`). "Analyse" in the menu of a
  vector layer opens "Shape tools" in the panel "Analyse" (the only tool there without rasters, and not offered without features):
  "Make:" chooses the tool, with its options, "Only the selected features", and "Make a new file", which runs the tool in the thread of
  the save-features flow (`selection.rs`, after the dialog, with a progress bar and "Stop making shapes"), then writes the result, which
  becomes a layer, and says what was made. "Check shapes" lists the problems; a click selects the feature and zooms to it. Left out of
  the window, on the command line and in Python only: reproject (a layer is shown in the map's system already: "Save as" after
  `convert --crs`) and merging layers. A table of points without a system is worked on in the one the map takes it in. Five tests
  in `app/tests/shape_tools.rs`, each of the 22 breaks seen to fail at its assertion. README and CHANGELOG written.
- **Done, 2026-12-24: step 7.** `THIRD-PARTY.txt` has the notices of `geo` and what it brings (no GPL). The real window checked on
  Windows (`check-window`, with the new `shape-tools.ps1`) and in WSL. Full suites passed on Windows (1419, Python 230) and in el9 (1416,
  Python 238); clippy, fmt, `cargo deny`, ruff and mypy clean. Merged into `main`.

### Plan of part 5: overlay and location (drafted 2026-12-24)

Branch `vector-editing-5`. What `geo` 0.34.0 offers was read in its source as it builds here (`bool_ops`, `relate`, `indexed`, `sweep`):
`BooleanOps` (intersection, union, difference, xor, and `clip` for lines), `Relate` with the DE-9IM tests (intersects, touches, within,
contains, crosses, overlaps, covers, equal), `PreparedGeometry` for testing one shape against many, and `Intersections`, a sweep that
finds where segments cross. **`rstar` 0.14.0 becomes a direct dependency** (pinned), for the index of the second layer: it is in the build
already, through `geo`. Checked 2026-12-24 on crates.io and GitHub: 0.14.0 released 2026-11-01, MIT or Apache-2.0, commits up to
2026-11-30, in the georust organisation with several contributors, not archived.

- **Two layers.** Every tool here takes a second layer ("the other"), which may be the same file. Each side takes its own `--where`, or
  in the window its own "Only the selected features". The other is reprojected into the system of the first; a layer without a system
  against one with is refused, as `merge` does, until it is given one (in the window, a table of points takes the map's, as in part 4). The other's features go into an R-tree of their bounding boxes, so each feature is tested only against those
  near it, and the work is shared over threads as in part 4.
- **Columns from both.** A result that holds values of both layers has the columns of the first, then those of the other; a name the first
  already has gets `_2` (then `_3`), as QGIS does. Shapefiles say before saving what is cut to 10 letters, as `not_kept` does now.
- **Units.** Lengths and distances are in metres on the ellipsoid in a layer with a system, as `$length` is; shapes are cut in the layer's
  own coordinates, as QGIS does, since a file's edges are straight in them.
- **Overlay** (polygons of the other; the first may hold any kind):
  - **Clip:** the parts of the features inside the other's polygons, with their own values.
  - **Difference:** the parts outside them, with their own values.
  - **Intersection:** a feature for each overlapping pair, with the values of both. The kind is the lower of the two (lines over
    polygons give lines).
  - **Symmetrical difference** (two layers of polygons): what only one of them covers, with that one's values and none of the other's.
  - **Union** (two layers of polygons): intersection and both differences together, so every area is covered once.
  A piece that is left with no area (polygons that only touch) is left out and counted, as part 4 counts.
- **Lines:**
  - **Points where lines cross** (two layers of lines, or one with itself, then between different features): a point each, with the
    values of both lines.
  - **Split with lines:** lines or polygons cut where the other's lines cross them, each piece a feature with the values of its own.
  - **Polygons from a network of lines** (left over from part 4): lines noded where they cross, then each area they enclose together
    becomes a polygon (as QGIS's "Polygonize"), without values. On the command line, `polygons --enclosed`.
- **Location:**
  - **Select by location:** the features that intersect, touch, are within, contain, cross, overlap, or are apart from the other's
    (one test or several). In the window: a new selection, added to it, or only within it.
  - **Join by location:** the values of the other's features that pass the test. Three ways, chosen in the tool: each match a feature of
    its own (the default, as QGIS: nothing is lost, features may be repeated), only the match that overlaps most (by area, by length or
    the first point), or summaries of the matches (their count, and sum, mean, lowest and highest of each column of numbers).
    A feature without a match is kept with empty values, unless "Leave out those without a match".
  - **Count points in polygons** and **sum lengths of lines in polygons:** a new column ("count", or "length", in metres) for each
    polygon; points may be weighted by a column, then summed.
  - **Distance to the nearest:** for each feature, the nearest of the other's, with its values and a column "distance" in metres
    (between the closest points of the two shapes); optionally only within a distance, and the nearest few.
  - **Join by a column:** the values of the other where a column of each holds the same: numbers by value (a whole number and a number
    alike), texts exactly, an empty value never matching. A key the other holds more than once: the same three ways as above, but by the
    first match instead of the most overlap.
- **Heights,** as the phase says: points and the corners of a line that are kept keep theirs (clip, difference and split of lines); a
  point where lines cross takes the height between the ends of the edge of the first layer's line there; polygons made by overlay or
  from a network have none.
- **Window:** the panel "Analyse", "Shape tools": "Make:" lists the new tools, each with "With:" (the other layer, from the layers
  shown) and "Only its selected features" when it has some. Join by a column chooses the column of each, and the other may be a plain table, chosen
  from a file. **Select by location** is in the panel "Table", beside "Pick on the map:" and "Select" by an expression (the user's
  decision): a test, the other layer, and "Select", "Add", "Take out" or "Only within". Results become layers, as in part 4.
- **Command line:** `clip`, `difference`, `intersection`, `symmetrical-difference`, `union`, `crossings`, `split`, `join` (by a column,
  `--on`), `join-location`, `count-in`, `nearest`, each with `--with FILE`, `--with-layer`, `--with-where`, `--where`, `--json`;
  `select` takes `--location TEST --with FILE` beside `--where`; `polygons --enclosed`. Names and options to be checked against
  `docs/command-line.md` when building.
- **Python:** a method of `Vector` for each, taking the other as a `Vector` with `where`, `rows`, `other_where` and `other_rows`;
  `select_by_location` gives rows, as `select` does.

What can go wrong, each with a test: layers in two systems, and one without; the other empty; polygons that only touch (no piece, counted);
the XOR of two equal regions (`i_overlay` #110: must give nothing); invalid polygons in the other (reported by feature, as the check of
part 4 says); a point on an outline (touches, not within); lines that cross at a shared corner (one point, not two); a column name in both;
a key of a whole number against a number, a text against a number, an empty key; the nearest across the date line and near a pole;
stopping a long overlay (no file left behind).

Steps, each committed when tested: (1) pairing layers (reprojecting the other, the index, the columns of both) and the relations, with
select by location, in the engine; (2) overlay; (3) crossings, noding, split and polygons from a network; (4) joins: by location, counts and
lengths, nearest, by a column, and the reader of plain tables; (5) the command line; (6) Python; (7) the window; (8) the documents, `check-window`, the full suites, the
merge.

Progress (on `vector-editing-5`):
- **Built and tested, 2026-12-24: step 1.** `rstar` 0.14.0 is a direct dependency. `shape_tools/pairing.rs`: the other layer, taken into
  the system of the first (refused, as `merge` does, when only one has a system), with its shapes as `geo`'s and an R-tree of their
  bounds. `shape_tools/location.rs`: `Relation` (intersects, touches, within, contains, crosses, overlaps, equals, apart from all) and
  `Features::related`, select by location, any of several tests passing. Three tests in `crates/core/tests/overlay_and_location.rs`,
  each of the 8 breaks seen to fail at its assertion.
- **Fixed, 2026-12-24, on its own branch, merged into `main` and pushed:** dissolve (part 4) dropped a polygon whose outline turned the
  other way from the first's, since `geo`'s union takes the first ring's way for all. `Parts::of` now turns outlines counter-clockwise
  and holes clockwise; a test in `crates/core/tests/shape_tools.rs` failed before the fix.
- **Built and tested, 2026-12-24: step 2, overlay** (`shape_tools/overlay.rs`, `Features::overlay` with `Overlay`): clip and difference by
  the union of the other's polygons near each feature, intersection (a feature for each pair), symmetrical difference and union (two
  layers of polygons). Points and the kept corners of lines keep their heights; a cut gets the height between the ends of its edge.
  A layer of both layers' columns is made by `Features::paired` (`features/editing/shaping.rs`), a taken name getting `_2`. Three
  tests, each of the 12 breaks seen to fail at its assertion.
- **Built and tested, 2026-12-24: step 3, lines** (`shape_tools/lines.rs`, `shape_tools/noding.rs`). `Features::crossings` (a point for each
  place two lines meet, with the values of both; without another layer, the lines of one against one another, each pair once),
  `Features::split` (lines and polygons cut by the other's lines, each piece a feature), `Features::enclosed` (polygons from a network,
  without values). `geo`'s sweep is not used: its iterator calls itself again for each interval it ends, so many segments could take it
  past the stack, which cannot be caught; segments go into an R-tree and meet through `geo`'s `line_intersection`. The polygonizer is our
  own: lines cut where they meet, dangles and bridges (Tarjan's, without recursion) taken out, faces traced, holes given to the smallest
  face around them. Four unit tests and three engine tests; each of the 13 breaks seen to fail at its assertion.
- **Built and tested, 2026-12-24: step 4a, joins by location** (`shape_tools/joins.rs`). `Features::join_by_location` with
  `LocationJoin` (tests, `Matches::Each`, `Most` or `Summaries`, keep those without a match), `count_in` (a column "count", and with a
  weight "<column>_sum"; points on an outline count for both polygons), `lengths_in` ("length" as `$length` measures, and "count"),
  `nearest` with `Nearest` (how many, within what distance; "distance" in metres around a feature in degrees, as buffers are, else in
  the layer's units, as QGIS gives it: this replaces "on the ellipsoid" above for distances). The search widens a window until enough
  are found or it holds all. Columns are added by `Features::with_added`. Three tests, checked against geographiclib for lengths and
  for distances across the 180th meridian and near a pole; each of the 10 breaks seen to fail at its assertion.
- **Built and tested, 2026-12-24: step 4b, join by a column** (`shape_tools/joins.rs`). `Features::join_by_column` with `ColumnJoin`
  (the column of each side, the three ways of matching, `Most` taking the first match, keep those without a match). Numbers match by
  value, whole or not; against a column of texts a number is the text the table shows; an empty value never matches. Plain tables come
  through `Features::open_table`: a CSV or TXT without places (`PointTable::open_values`, every column a value, each row a feature
  without a shape) or any layer of a GeoPackage, tables without shapes included; `Features::open` still refuses both. The rows of a table
  without shapes stay when it is the first layer of a join. The summaries are shared with the join by location. Two tests (a CSV, and a
  GeoPackage table written by `test_files::write_database`); each of the 10 breaks seen to fail at its assertion.
- **Built and tested, 2026-12-24: step 5, the command line** (`crates/geotiffy/src/two_layers.rs`, and `select.rs`, `compute.rs`,
  `shapes.rs`). `clip`, `difference`, `intersection`, `symmetrical-difference`, `union`, `split` and `crossings` (`--with` optional:
  the file with itself); `join` (`--on`, `--with-column`, `--matches each|first|summaries`); `join-location` (`--test`, several or with
  commas, `--matches each|most|summaries`); `count-in` (`--weight`, or `--lengths` for lines); `nearest` (`--count`, `--within`); all
  with `--with`, `--with-layer`, `--with-where`, `--only-matched` where it counts, and the options of the shape tools. `select` takes
  `--location TEST --with FILE`, and `polygons --enclosed`. Added while building: `--crs EPSG` and `--with-crs EPSG` for a file that
  names no coordinate system, as `sample`'s `--crs` does, since a table of points has none on the command line and would otherwise
  always be refused against a file that has one; given before `--where`, so `$area` uses it. `--json` adds `with`, `with_features` and
  `with_used`. One test in `tests/command_line.rs`; each of the 15 breaks seen to fail at its assertion. `docs/command-line.md` has the
  commands (section "Tools that take two files").
- **Built and tested, 2026-12-24: step 6, Python** (`crates/python/src/shapes.rs`: `pair_shapes` and `select_by_location`;
  `_vector.py`). `Vector.clip`, `difference`, `intersection`, `symmetrical_difference`, `union`, `split`, `crossings` (`other=None`
  for the layer with itself), `join` (the other a `Vector` or the path of a plain table, `other_layer` for a GeoPackage table),
  `join_location`, `count_in`, `nearest`, `lines_to_polygons(enclosed=True)` and `select_by_location`, which gives rows. Each takes
  `path` first, as `buffer` does, then `other`, with `other_where` and `other_rows`. A table of points takes its system from
  `open_points(crs=)`. Building it found a bug of step 3: crossings told a layer with itself by the address of its features, so the
  same layer given as the other lost pairs; it now goes by whether another was given (a test added, seen to fail first). Four tests in
  `test_shape_tools.py` and an example in `docs/python.md`; each of the 16 breaks seen to fail at its assertion.
- **Built and tested, 2026-12-24: step 7, the window** (`app/shaping.rs`, `selection.rs`, `table.rs`). Panel "Analyse", "Shape tools":
  "Clip", "Difference", "Intersection", "Symmetrical difference", "Union", "Points where lines cross" ("With: Its own lines" too),
  "Split with lines", "Join by location" (a box for each test, "Matches:", "Leave out those without a match"), "Join by a column"
  ("Column:", "Column of the other:", whose default is the column of the same name, and "Choose a table" for a CSV or GeoPackage
  file), "Count points in polygons" ("Weight:"), "Lengths of lines in polygons" and "Nearest" ("How many:", "Within:"), each with
  "With:" and "Only its selected features"; "Lines to polygons" has "Every area that the lines enclose". The other layer is taken in the
  system the map takes it in, as the first is. Until one is chosen, "With:" is the lowest layer other than the first, which stays as
  results come on top. A join that leaves out features says they have no match. Panel "Table": a row "Those that [test] [layer] [its
  selected ones] Select", combined with the selection as "Picked features" says. Four tests in `app/tests/shape_tools.rs` and one in
  `app/tests/table.rs`; each of the 20 breaks seen to fail at its assertion. README and CHANGELOG written; `THIRD-PARTY.txt` already
  has `rstar` 0.14.0.
- **Done, 2026-12-24: step 8.** The real window checked on Windows (`check-window`, with `shape-tools.ps1` extended to clip, the join
  by location and select by location in the panel "Table"; `features-table.ps1` and `press-buttons.ps1` as before) and in WSL. Full
  suites passed on Windows (1443, Python 234) and in el9 (1440, Python 242); clippy, fmt, `cargo deny`, ruff and mypy clean. Merged
  into `main`.

Decided by the user, 2026-12-24:
- **Join by a column also takes plain tables:** a CSV without columns of coordinates, and a table of a GeoPackage without shapes. Until
  now neither was read (`with_shapes` in `features.rs` skips such tables, and a CSV needs its coordinates): a reader of tables without
  shapes comes with step 4, for the join only, so such a table is no layer on the map.
- **Select by location is in the panel "Table",** beside "Pick on the map:" and "Select" by an expression, where the other ways of
  selecting are.

### Plan of part 6: triangles and interpolation (drafted 2026-12-24)

Branch `vector-editing-6`. What the code has today: no triangulation of points (`triangles.rs` is the ear clipping of polygons). GDAL
3.13.4's `GDALTriangulationCreateDelaunay` (qhull inside GDAL) is in the build and in `gdal-sys`'s bindings, with the neighbours of each
triangle and its barycentric coefficients; `geo`'s Delaunay and Voronoi need `spade`, which stays out. A new raster on a chosen grid is
`convert`'s already: `Like` (the system and pixels of another file), `--crs`, `--pixel-size`, `--area`, and the storage options; in the
window, the form of the panels "Export" and "Analyse" ("Keep:", "Grid:", "System:", "Pixel size:", "Compress:", "Layout:",
`app/making/form.rs`).

- **The points.** Every corner of the features taken (`--where`, or the selection) is a point. Its value is its height, or that of a
  column of numbers. A corner without one is left out and counted. Points at one place become one, with the mean of their values, and
  are counted. Fewer than three points, or all on one line: a message, and no file. The corners of lines and polygons are points too,
  and their edges are breaklines (the user's decision, below).
- **The triangulation** (`triangulation.rs`) is our own (changed while building, 2026-12-24): breaklines need a mesh whose edges can
  be flipped, qhull leaves out points closer together than its tolerance without a word, and its triangulated output can hold triangles
  of no area where points lie in a row along the outside, as on a grid. Points are put in one by one as Bowyer and Watson do, in the
  order of a Hilbert curve, with triangles at infinity around the outside, and the tests exact, from `robust`. GDAL's Delaunay stays
  the reference of the tests. At most 10,000,000 points; -0.0 cleaned before.
- **Breaklines,** of our own, since GDAL's triangulation cannot keep an edge: each edge of a line, and of a polygon's outline and holes,
  is put into the triangles by flipping the edges it crosses (Sloan's way), and then the other edges are flipped back towards Delaunay,
  never one of the lines. The tests of which side a point is on and whether it is inside a circle are exact, from `robust` 1.2.0, which
  becomes a direct dependency (below). Two lines that cross get a point where they cross, with the height between the ends of the
  first's edge there, as in part 5; an edge that runs through a point is cut there; edges that overlap become one. No triangle then crosses a line.
- **Delaunay layer:** a polygon for each triangle, following the breaklines, its corners with the heights of the points when they have
  them, so the 3D view shows it as a surface. No values.
- **Voronoi layer:** a polygon for each point, the area nearer to it than to any other, with the values of its feature (of the first, for
  points at one place), from every corner but without breaklines, since the cells of triangles bent by lines are not the nearest
  areas. Each cell is made from the centres of the circles through the triangles around its point, in order through the neighbours. Cells at the outside are cut by a rectangle: the bounds of the points widened by a margin, 10% of their size by default.
- **Interpolation:** a raster of one band, 32-bit floats, empty where there is no value. It is written tile by tile through `NewFile` with
  the threads of `compute.rs`, so memory does not bound its size. Each pixel takes the value at its centre, so tiles meet without seams.
  - **By triangles** (linear, as GDAL's `linear` and QGIS's TIN): the value on the plane through the three points of the triangle the
    centre lies in; empty outside the triangles. The triangles go into an R-tree of their bounds, and each tile takes those that touch it.
  - **By inverse distance:** the mean of the nearest points (12 by default), weighted by 1/distance^power (power 2 by default), only within
    a distance if one is given; empty with none within it. A pixel on a point takes that point's value. The points go into an R-tree.
    Lines do not block the way between a pixel and a point.
  - Distances are in the grid's units. On a grid in degrees they are in metres, by the local scale (east-west shortened by the cosine of
    the latitude), and "within" is in metres too.
- **The grid,** as `convert`'s: `--like FILE` (its system, pixels and extent), or `--pixel-size` in the system of the layer (or `--crs`),
  over the bounds of the points rounded out to whole pixels, or `--area`. The limits of any new file hold. In the window, the form of
  the panel "Export": "Grid:" (its own, or like a raster layer), "Pixel size:" (suggested: the longer side of the bounds over 1,000,
  rounded), "Keep:", "Compress:" and "Layout:".
- **Window:** panel "Analyse", "Shape tools", "Make:" gets "Delaunay triangles" and "Voronoi polygons" ("Margin:"), whose results become
  layers as in part 4. "Interpolate" is a new entry of "Tool:", offered when a layer of features is on the map: the layer ("Only the
  selected features"), "Values:" (the heights, or a column of numbers), "By:" (triangles, or inverse distance with "Power:",
  "Points:" and "Within:"), and the form for the grid; the raster becomes a layer.
- **Command line:** `delaunay IN OUT`; `voronoi IN OUT [--margin PERCENT]`; `interpolate IN OUT.tif --by triangles|distance [--values
  COLUMN] [--power 2] [--points 12] [--within D]`, with `--like` or `--pixel-size`, `--crs`, `--area`, `--where`, the storage options
  of `convert` and `--json`. To be checked against `docs/command-line.md` when building.
- **Python:** `Vector.delaunay(path)`, `Vector.voronoi(path, margin=)`, `Vector.interpolate(path, by=, values=, like=, pixel_size=,
  power=, points=, within=)`, which gives the raster.

What can go wrong, each with a test: fewer than three points, or all on one line (a message); points at one place (one point, the mean,
counted); corners without a value (left out, counted); a raster of several tiles, compared with the same made in one piece; values
against GDAL's own `GDALGridCreate` (`linear`, and `invdistnn` with the same power, count and distance), with the tolerance in the test;
the Voronoi cells tile the rectangle (their areas add up to its area) and each holds its point; no point inside the circle through any
triangle, but for those of a breakline; no triangle crossing a line; lines that cross, an edge through a point, edges that overlap,
a line of one corner; contours made into a surface give the height of each contour along it; a grid in degrees; stopping (no file left
behind).

Steps, each committed when tested: (1) the triangulation, the Delaunay and Voronoi layers, in the engine; (2) breaklines; (3)
interpolation in the engine; (4) the command line; (5) Python; (6) the window; (7) the documents, `check-window`, the full suites, the
merge.

Progress (on `vector-editing-6`):
- **Built and tested, 2026-12-24: step 1.** `robust` 1.2.0 is a direct dependency. `triangulation.rs`: `Mesh`, five unit tests (the
  triangles of 400 scattered points are GDAL's; a grid, whose cells lie on circles and whose edges are rows of points; points in a line
  and too few refused, a line of points with one off it, a cluster a millionth of a metre across beside points kilometres away; a
  stop while points are put in; the Hilbert curve). `shape_tools/triangulated.rs`: `Features::delaunay` and `Features::voronoi`
  (the cell of each corner made by cutting the rectangle with the line halfway to each of its neighbours in the triangles), with
  `left_out` counting corners of features at the place of another's. Two engine tests in `crates/core/tests/triangles_and_interpolation.rs`;
  each of the 13 breaks seen to fail at its assertion.
- **Built and tested, 2026-12-24: step 2, breaklines** (`triangulation/breaklines.rs`: `Mesh::keep`, each line followed from one end,
  the edges it crosses flipped as Sloan does, then Delaunay again by flips that never cross a line kept; a line through a point kept as
  its pieces; one across a line kept refused with the place). `Corners::cut_lines` in `shape_tools/triangulated.rs` cuts the edges of
  lines and polygons where they cross or meet a corner, the new corner taking the value between the ends of the first's edge, so that
  `Features::delaunay` keeps them all. Two unit tests and one engine test; each of the 9 breaks seen to fail at its assertion.
- **Built and tested, 2026-12-24: step 3, interpolation in the engine** (`shape_tools/interpolation.rs`: `Features::interpolate` with
  `Interpolating { by: Interpolation::Triangles | Distance { power, points, within }, values: PointValues::Heights | Column, options:
  ConvertOptions }`, giving `Interpolated { points, merged, without_value, outside, width, height }`). The points are moved into the
  system of the result, and scaled to metres there when it is in degrees (`Corners::rebuilt`), before the lines are cut and the
  triangles made. Parts of 256 x 256 pixels are worked out in threads joined with `join_all`, and written through `NewRaster`, which
  can now record how a file was made. A cut of polygons, or a cut on the pixels of another file, leaves the pixels outside it empty.
  Three unit tests and six engine tests: a plane in a raster of several parts, and on the pixels of that raster cut in half; the same
  pixels as `gdal_grid` (`linear`, `invdistnn`); contours with the height of each along it, and a contour between two points that as
  points alone would be joined across it; values of a column of whole numbers and one of fractions, with points at one place made one,
  those without a value counted, a cut of a triangle and the record; distances in metres on pixels in degrees; the refusals and a stop
  that leaves no file. Each of the 16 breaks seen to fail.
- **Built and tested, 2026-12-24: step 4, the command line:** `delaunay`, `voronoi [--margin PERCENT]` (in `shapes.rs`, with `merged`
  in their JSON and a note on stderr) and `interpolate` (`interpolate.rs`: `--by triangles|distance`, triangles by default, `--values`,
  `--power`, `--points`, `--within`, `--pixel-size` or `--like`, `--crs`, `--area` or `--polygons`, the storage options of `convert`,
  `--where`, `--json`), documented in `docs/command-line.md`. One test in `command_line.rs`; each of the 6 breaks seen to fail.
- **Built and tested, 2026-12-24: step 5, Python:** `Vector.delaunay`, `Vector.voronoi(margin=10)` (with `MadeShapes.merged`) and
  `Vector.interpolate(path, by=, values=, power=, points=, within=, where=, rows=, **Grid)`, which returns a `geotiffy.Interpolated`
  with the raster opened; `geotiffy.Grid` holds the options of the pixels and of storing. Documented in `docs/python.md`, with an
  example that the guide's test runs. Two tests in `test_shape_tools.py`; each of the 6 breaks seen to fail.
- **Built and tested, 2026-12-24: step 6, the window.** Panel "Analyse", "Shape tools", "Make:" has "Delaunay triangles" and
  "Voronoi polygons" ("Margin:", 10 at first), whose corners at the place of another's are told as such (`shaping.rs`). "Interpolate"
  is an entry of "Tool:" offered with a layer of features (`app/interpolating.rs`): "Layer:", "Only the selected features", "Values:"
  (the heights, or a column of numbers), "By:" (triangles, or distance with "Power:", "Points:", "Within:"), then the form of a new
  file ("Keep:", "Grid:", "System:", "Pixel size:", "Compress:", "Layout:"), whose pixel size begins as the longer side of the layer
  over 1,000 with one digit; "Write to a file" makes a raster layer. The form tells the size before writing through a new
  `Features::interpolation_outlook` in the engine; its `Model` now takes a layer of features as well as a raster. One engine test,
  one unit test, three window tests; each of the 13 breaks seen to fail at its assertion.
- **Done, 2026-12-24: step 7.** README and CHANGELOG. `check-window` on Windows passed (exit 0x0), and the new panel was driven in the
  real window by hand-written steps: a raster of 108 points written and shown as a layer. Full suites passed on Windows (1468, Python
  236) and in el9 (1465, Python 244), with clippy, fmt, `cargo deny`, ruff and mypy clean. Merged into `main`.

Decided by the user, 2026-12-24:
- **The corners of lines and polygons are points, and their edges breaklines,** so that contours make a surface whose triangles never
  cross a contour (I had recommended corners alone). Told the user: breaklines keep triangles from joining one contour to the one past
  the next, but a triangle with all three corners on one contour is still possible inside a tight bend or on a hilltop within the last
  contour (from training knowledge, a known limit of surfaces from contours).

`robust` 1.2.0, checked 2026-12-24 on crates.io, GitHub and RustSec: released 2025-05-10, MIT or Apache-2.0, no dependencies but those of
its tests, in the georust organisation with 3 owners on crates.io and about 8 people with commits, not archived, no commit since its
release, no open issue about a wrong result or a crash, no advisory. A port of Shewchuk's exact predicates, which are finished work, so
quiet upkeep is no debt; it is in the build already through `geo`. Pinned exactly.

### Plan of part 7: densities and distance (drafted 2026-12-24)

Branch `vector-editing-7`. What the code has today: a new raster on a chosen grid from features, tile by tile in threads through
`NewRaster`, with degrees made metres at the middle latitude (`shape_tools/interpolation.rs`, part 6), and its form in the window
(`app/making`, `app/interpolating.rs`); our own fill of polygons on pixels, by their middles (`cut.rs`, `Fill`); R-trees of shapes
(`rstar`, part 5, for "distance to the nearest"). GDAL's `GDALComputeProximity` is in the build, but measures in pixels or in the units
of the grid (its documentation, read 2026-12-24, says nothing of degrees), so a grid in degrees would get distances in degrees. No heatmap, line density or rasterizing yet.

- **Heatmap** of points (the points of a layer, each corner of a multipoint; lines and polygons refused, with "Line density" or
  "Centroids" named): the quartic kernel, as QGIS's default and ArcGIS's (both documentations, read 2026-12-24; ArcGIS's from
  Silverman 1986), within a radius, each point weighted by a column of numbers if one is named. Values: points (or weights) per square kilometre, whatever the unit of the grid, so that the heatmap adds up over its
  area to the number of points or the sum of the weights (the user's decision, below).
  The radius suggested in the window from the spread of the points, by Silverman's rule as ArcGIS adapts it (its formula is a picture
  in its documentation: from training knowledge, to be checked against its examples when building).
- **Line density:** for each pixel, the length of the lines within the radius of its middle, each weighted by a column if named, over
  the area of the circle, as ArcGIS's (its documentation, read 2026-12-24): kilometres per square kilometre on a grid in metres or
  degrees. Polygons refused, with "Polygons to lines" named.
- **Rasterize:** the value of each feature on the pixels it covers: 1, a column of numbers, or the heights (of points, and along lines
  between their corners; polygons have none to give). Polygons take the pixels whose middle is inside (our `Fill`), lines one pixel
  per step along them, points the pixel they are in; "Every pixel touched" takes all the pixels a shape crosses. Where features
  overlap: the last, the sum (with 1, the count of features in each pixel), the lowest or the highest. Elsewhere empty, or a number
  given. The smallest type that holds the values (bytes for 1), with a nodata value not among them.
- **Distance to cells** of a raster band: from each pixel to the middle of the nearest cell with a value, or with one of the values
  listed. Our own, exact, Meijster's two passes (from training knowledge, 2000): down the columns, then along each row, which reads and
  writes row by row through a scratch file, so memory does not bound the size. A row of a grid in degrees has one latitude, so its
  distances are in metres by its own scale, as part 6's are. GDAL's proximity stays the reference of the tests on a grid in metres.
- **Distance to features:** from each pixel's middle to the nearest shape, exact (not to the pixels of the shapes rasterized, as first
  drafted, which is off by up to half a pixel): the edges go into an R-tree, and each tile takes those near enough. 0 inside polygons.
- Both distances: "Within:" leaves farther pixels empty. 32-bit floats, in metres on grids in degrees, each row by the length of a
  degree across at its own latitude (not the middle one of the grid, as interpolation's), so that a tall grid in degrees stays exact.
- **The grid,** for all four, as part 6's: like a raster, or a pixel size over the bounds of the features (widened by the radius for the
  heatmap and line density), `--crs`, `--area`; distance to cells takes the grid of its raster.
- **Window:** panel "Analyse", "Tool:" gets "Heatmap", "Line density" and "Rasterize", offered with a layer of features, each with
  "Layer:", "Only the selected features", their own fields, and the form of a new file of part 6; "Distance", offered with any layer:
  "Layer:" a raster ("Band:", "To cells with:" any value or the values listed) or a layer of features ("Only the selected features"),
  "Within:". Each raster becomes a layer.
- **Command line:** `heatmap IN OUT.tif --radius R [--weight COLUMN]`, `line-density IN OUT.tif --radius R [--weight COLUMN]`,
  `rasterize IN OUT.tif [--values 1|heights|COLUMN] [--overlap last|sum|lowest|highest] [--all-touched] [--elsewhere V]`, and
  `distance IN OUT.tif [--band N] [--to-values LIST] [--within D]`, with the grid and storage options of `interpolate`, `--where` and
  `--json`. To be checked against `docs/command-line.md` when building.
- **Python:** `Vector.heatmap`, `Vector.line_density`, `Vector.rasterize`, `Vector.distance` and `Raster.distance`, each giving the
  raster opened, with `geotiffy.Grid`.

What can go wrong, each with a test: a heatmap whose sum over the pixels times their area is the number of points (or the sum of the
weights); line density of one straight line through the middle of a circle (twice the radius over the circle's area); rasterize
against `gdal_rasterize` (polygons by middle and all touched, lines, points, sum), and a whole-number column getting the smallest type;
distance to cells against GDAL's proximity on a grid in metres, and against measured distances on a grid in degrees near a pole and at
the equator; distance to features against `geo`'s distance at each pixel; a raster of several tiles the same as one made in one piece;
weights without a value, an empty layer, a radius of 0, no cell with a value (messages); stopping (no file left behind).

Steps, each committed when tested: (1) rasterize in the engine; (2) the heatmap and line density in the engine; (3) the distances in
the engine; (4) the command line; (5) Python; (6) the window; (7) the documents, `check-window`, the full suites, the merge.

Progress (on `vector-editing-7`):
- **Built and tested, 2026-12-24: step 1, rasterize in the engine.** `shape_tools/on_pixels.rs` now holds what interpolation had of
  its own: the grid (`Pixels::of`, with a margin for the radius to come), the metres of degrees, the cut, the new file and the tiles
  in threads (`write_all`); interpolation uses it, and its tests pass as before. `shape_tools/rasterize.rs`: `Features::rasterize`
  and `Features::rasterize_outlook` with `Rasterizing { values: FeatureValues::One | Heights | Column, overlap: Overlap::Last | Sum
  | Lowest | Highest, all_touched, elsewhere, options }`, giving `Rasterized { features, without_value, outside, width, height,
  numbers }`. Polygons by our `Fill`, lines by Bresenham's steps as GDAL's `GDALdllImageLine` takes them (read in GDAL 3.13.4's
  source: it walks each line from its last corner, so a line halfway between two pixels takes the one GDAL takes), and every pixel
  passed through with "all touched"; a feature counts once in a pixel it covers twice. The smallest kind of whole numbers that holds
  the values and leaves one free for none (0, else the highest or lowest), or 32-bit fractions. Three unit tests and four engine
  tests (`crates/core/tests/densities_and_distance.rs`): the same pixels as GDAL's rasterize for polygons with a hole, lines and
  points over 2 x 2 parts, by middle and all touched; overlaps, the count, the kinds; heights of points and along lines as GDAL burns
  Z; the refusals, a cut on the pixels of another file, the outlook and a stop. Each of the 11 breaks seen to fail, at its assertion
  (that of "elsewhere" at the cut's, where it is 5: in the count, 0 and none are the same byte).
- **Built and tested, 2026-12-24: step 2, the heatmap and line density in the engine** (`shape_tools/densities.rs`):
  `Features::heatmap`, `Features::line_density` and their outlooks, with `Density { radius, weight, options }`, giving `MadeDensity
  { used, without_value, outside, width, height }`; 32-bit fractions per square kilometre (kilometres per square kilometre for lines),
  whatever the unit of the grid (its metres per unit from PROJ; metres on grids in degrees). The grid without another file's pixels
  is widened by the radius, in degrees across and up on a grid in degrees. Lines' lengths within each circle are exact (where the
  edge crosses it). `Features::suggested_radius`: Silverman's rule as ArcGIS adapts it, from training knowledge, for the window.
  Two unit tests and four engine tests: a heatmap whose pixels add up to the number of points and to the sum of their weights, over
  two parts, with values by hand beside a lone point; per square kilometre on a grid in US feet and one in degrees at 60 north; the
  density on and beside a straight line, and lengths that add up (to 0.12%, how pixel middles sample the edge of a circle of 20
  pixels); the refusals of other shapes and the rest, and stops. Each of the 10 breaks seen to fail, at its assertion.
- **Built and tested, 2026-12-24: step 3, the distances in the engine.** `distance.rs`: `Raster::distance` with `DistanceToCells {
  band, values, within, options }`, giving `MadeDistance { found, width, height }`, on the pixels of the raster. Exact: a pass down
  and one up each column (rows to the nearest such cell, kept in a scratch file of 4 bytes a pixel beside the result, removed
  after), then along each row the lower envelope of parabolas (Felzenszwalb and Huttenlocher), each row with its own lengths
  (`Lengths`, shared with the features). Cells hidden or without data are never measured to; values listed are compared with the
  file's scale and offset. `shape_tools/distances.rs`: `Features::distance` and `distance_outlook` with `DistanceToFeatures {
  within, options }`: exact to the edges and points (an R-tree of them in pixels, searched nearest first until no nearer can be
  left), 0 inside polygons (`Fill`), the grid widened by "within". `on_pixels` now takes `EARTH_RADIUS` from `distance.rs`. Two
  unit tests (the envelope against every column over 200 random rows; the cosine per row) and five engine tests: to cells over 2 x 2
  parts exact against the nearest tried one by one, never more than GDAL's `GDALComputeProximity` and the same on over 99% of the
  pixels (GDAL's passes do not always find the nearest), to some values within a distance, no scratch file left; in degrees from 80
  to 77 north against the formula by each row's latitude; to features against `geo`'s distance at every pixel, the hole, within
  10 m with the grid and the outlook; in degrees to a point; the refusals and stops. Each of the 12 breaks seen to fail, at its
  assertion.
- **Built and tested, 2026-12-24: step 4, the command line** (`crates/geotiffy/src/on_pixels.rs`, `docs/command-line.md`): `heatmap`
  and `line-density` (`--radius`, `--weight COLUMN`), `rasterize` (`--values COLUMN` or `--heights`, rather than the drafted
  `--values 1|heights|COLUMN`, so that no column name is taken; `--overlap`, `--all-touched`, `--elsewhere`) and `distance` (a raster:
  `--band`, `--to-values LIST`; features: the pixels; both `--within`), each with `--json`. The pixels' options are now one `Grid`,
  which `interpolate` shares; without `--pixel-size` or `--like` the command line is wrong (exit 2) as before. A raster refuses
  the pixels' options and `--where`, features `--band` and `--to-values`. `--radius` is needed: the suggested one is for the window.
  One test (`command_line.rs`) runs each, with values checked (the grid widened by the radius, twice a peak, an Int16 with -1
  elsewhere, sum and highest in one pixel, 400 cells of a value, the grid within 3 m) and nine refusals. Each of the 7 breaks seen
  to fail, at its assertion.
- **Built and tested, 2026-12-24: step 5, Python** (`crates/python/src/shapes.rs`, `making.rs`, `geotiffy/_vector.py`, `_raster.py`,
  `docs/python.md`): `Vector.heatmap`, `line_density`, `suggested_radius`, `rasterize` and `distance`, on the pixels of a `Grid`, and
  `Raster.distance` with the options of storing of `line_up`; they return `Density`, `Rasterized` and `Distances`, each with the
  raster opened. Two tests in `test_shape_tools.py` (sums over the area, the weights, a line's length, the kind of numbers, sum,
  highest and lowest in one pixel, distances to features and to cells, within, refusals) and an example in the guide that the
  guide's test runs. Each of the 7 breaks seen to fail, at its assertion. All 238 Python tests pass; ruff and mypy clean.
- **Built and tested, 2026-12-24: step 6, the window** (`crates/geotiffy/src/app/on_pixels.rs`, `analysing.rs`, `making.rs`). Panel
  "Analyse", "Tool:" has "Heatmap" ("Weight:", "Radius:", left empty for the radius suggested, shown in the field with two digits),
  "Line density" ("Weight:", "Radius:", required) and "Rasterize" ("Values:" 1, the heights or a column, "Where they overlap:",
  "Every pixel they touch", "Elsewhere:"), offered with a layer of features, and "Distance", offered with any layer: on a raster
  "Band:", "To cells with:" (any value, or one of the values typed) and "Within:", on its own pixels with the choice of storage; on
  features "Only the selected features", "Within:" and the form of a new file. "Interpolate" now shares the choice of the layer and
  the form with them (`FeaturePick`, `show_form`), and one recipe (`Recipe::FromFeatures`) makes all five. Five window tests
  (`app/tests/densities.rs`: the suggested radius and the sums of a heatmap, weighed; a line's density beside it; the sum of a
  column where polygons overlap; distances to cells, within; distances to the selected points) and two unit tests. Each of the 7
  breaks seen to fail, at its assertion. All 418 window tests pass.
- **Done, 2026-12-24: step 7.** README and CHANGELOG. `check-window` passed on Windows (exit 0x0) and in WSL (Wayland and X11); the
  new tools were exercised by the window tests only, not driven by hand in the real window. Full suites passed on Windows (1497,
  Python 238) and in el9 (1494, Python 246), with clippy, fmt, `cargo deny`, ruff and mypy clean. Merged into `main`.

Decided by the user, 2026-12-24:
- **A heatmap gives a density per square kilometre** (as ArcGIS), not QGIS's raw sum of kernels; line density likewise kilometres per
  square kilometre.
- **The distance tools give the distance only,** not the value of the nearest cell or feature; that stays with part 5's tools on
  features. Our own algorithm for distance to cells stays, for metres on grids in degrees.

### Plan of part 8: rasters into features (drafted 2026-12-24)

Branch `vector-editing-8`. What the code has today (read 2026-12-24): `PlacedRaster::sample` (`surveyed.rs`) reads a band at places
on the map, between the middles of the four nearest pixels weighed by nearness, or from the nearest pixel for whole numbers, which may
be classes; `geotiffy sample` prints these values, or checks heights against surveyed points. `Raster::zones` with `Zones::Outlines`
(`zones.rs`, through `Within`) sums up a band inside each polygon, by the pixels whose middle lies inside, in one pass over the window
that the polygons cover: pixels, area, sum, lowest, highest, mean, standard deviation, and for whole numbers the most common value and
the area of each; `geotiffy zones` and the tool "Zones" give it as a table. New corners drawn while editing take heights from the
nearest pixel (`values_at_places`). `Features::with_added` gives the chosen rows new columns, a clashing name getting `_2` (part 5).
The shape tools (`app/shaping.rs`) save a new file that becomes a layer; the panel "Table" adds and calculates columns of a layer
being edited, with undo. Nothing yet puts a raster's values into columns, or heights from a raster onto a whole layer.

- **Values at points:** each point gets the value of a band at its place, in a new column named after the raster (`dem`), or one
  column for each band (`dem_1`, `dem_2`, ...) with "All bands". Read between the four nearest pixels, or from the nearest one
  ("The nearest pixel"; always so for whole numbers), as `sample` reads them. A point beside the raster or on a pixel without data
  gets none, and is counted. A feature of several points gets none and is counted, with "Parts" named; lines and polygons are
  refused, with "Centroids" named. Points in another coordinate system are brought into the raster's, as `sample` does.
- **Statistics in polygons:** each polygon gets a column for each statistic chosen of a band inside it: pixels, sum, mean, median,
  lowest, highest, range, standard deviation, and for whole numbers the most common value and the share of each value in percent
  (one column each, such as for classes; at most 100 values). Named after the raster (`dem_mean`), or after a prefix typed. The
  pixels whose middle lies inside count, as in `zones`; a polygon too small to hold a middle takes the pixel under its middle (the
  user's decision, below). One pass over the raster, as `zones`. The median is exact, with a bound on the pixels of
  all polygons together set when building. A polygon without a pixel with data gets none, and is counted.
- **Heights from a raster:** every corner of every feature (points, lines, polygons) takes the value of a band as its height, read as
  values at points are, plus "Above the raster by:" (0 unless typed, such as for a flight over the ground). "Also along the edges"
  first adds corners a pixel apart along each edge, as "Densify" does, so that a line follows the ground. A corner without a value
  takes the height between the nearest corners of its line or ring that have one; a feature with none keeps its own heights, and is
  counted. Which formats hold the heights is checked when building (CSV and GPX).
- **Window:** panel "Analyse", "Tool:", with the tools for a layer of features: "Values at points", "Statistics in polygons" and
  "Heights from a raster", each with "Layer:", "Only the selected features", "Raster:" (the raster layers), "Band:" and its own
  fields. The result is saved in a new file that becomes a layer, as the other shape tools do (the user's decision, below).
- **Command line:** `geotiffy values-at IN OUT --raster FILE [--band N | --all-bands] [--nearest] [--name NAME]`,
  `geotiffy stats-in IN OUT --raster FILE [--band N] [--stats LIST] [--prefix NAME]` and
  `geotiffy drape IN OUT --raster FILE [--band N] [--above M] [--along-edges] [--nearest]`, with `--where`, `--json` and the options of
  the other shape tools. `sample` and `zones` stay as they are.
- **Python:** `Vector.values_at`, `Vector.stats_in` and `Vector.drape`, each taking a `Raster` or its path and giving the new
  `Vector` with what counted.

What can go wrong, each with a test: values at points against GDAL's `gdallocationinfo` (the nearest pixel) and by hand (between
four); a raster in another coordinate system than the points; points beside the raster and on pixels without data; statistics against
`zones` for the same polygons, and against a count by hand; a polygon smaller than a pixel; overlapping polygons, a hole, several
parts; a band of classes whose shares add up to 100; heights along a line over a sloping plane, every new corner on the plane with
"Also along the edges"; a corner beside the raster; the refusals, an empty layer, stopping (no file left behind).

Steps, each committed when tested: (1) values at points and heights from a raster in the engine; (2) statistics in polygons in the
engine; (3) the command line; (4) Python; (5) the window; (6) the documents, `check-window`, the full suites, the merge.

Decided by the user, 2026-12-24:
- **Pixels in a polygon count by their middle,** as the tool "Zones" counts them, so the two give the same numbers; a polygon too
  small to hold a middle takes the pixel under it (not weighed by the share covered, nor every pixel touched).
- **The result is a new layer,** saved in a new file as every other tool's; not put into a layer being edited.

Progress (on `vector-editing-8`):
- **Built and tested, 2026-12-24: step 1, values at points and heights from a raster in the engine**
  (`shape_tools/from_raster.rs`). `Features::values_at` with `ValuesAt { bands, nearest, name }`, giving `PointsValued { features,
  without_value, several }`; `Features::drape` with `Draping { band, nearest, above, along_edges }`, giving `Draped { features, kept,
  between }`. Both read through `sample_pixels` (`surveyed.rs`), the part of `PlacedRaster::sample` that reads places already in
  pixels, now told whether to take the nearest pixel; `sample` uses it as before. A layer without a coordinate system is refused
  against a raster with one, as in parts 6 and 7. Heights above the ground (KML's) are replaced by the heights given. One unit test
  (corners between others, along a line and round a ring) and three engine tests (`crates/core/tests/rasters_into_features.rs`):
  values on a plane between four pixels, a neighbour without data left out, the nearest pixel in two bands, classes as whole
  numbers, names and `_2`; points in degrees on a raster in metres, the refusals and a stop; a line over a ridge with and without
  corners along its edges and a height above, a corner beside the raster between its neighbours, a point beside it keeping its own.
  Each of the 10 breaks seen to fail, at its assertion.
- **Built and tested, 2026-12-24: step 2, statistics in polygons in the engine** (`shape_tools/polygon_statistics.rs`):
  `Features::statistics_in` with `StatisticsIn { band, statistics, prefix }` and `PolygonStatistic` (pixels, sum, mean, median,
  lowest, highest, range, spread, most common, shares; the names of "Around each pixel"), giving `PolygonsSummed { features,
  without_value, too_small }`. One pass over the raster through `Within`, as `zones`; the median exact, for at most
  `MOST_FOR_MEDIANS` (50 million) pixels in all polygons together; the shares by area on the ground, a column for each value, at
  most `MOST_SHARES` (100). A polygon that holds no pixel's middle takes the pixel under a point inside it (`geo`'s
  `InteriorPoint`); one beside the raster gets no values but 0 pixels. Lowest, highest, range and the most common value are whole
  numbers for a band of whole numbers that stand for themselves. One unit test (the median, ties, -0) and two engine tests:
  polygons with a hole, several parts, overlapping, too small and beside, against values worked out by hand and against
  `Raster::zones`; classes with the most common and the share of each; the refusals and a stop. Each of the 8 breaks seen to fail,
  at its assertion.
- **Built and tested, 2026-12-24: step 3, the command line** (`crates/geotiffy/src/from_raster.rs`): `values-at`, `stats-in`
  and `drape`, each with `--raster FILE`, `--band`, `--crs` and the options of the shape tools; `values-at` with `--all-bands`,
  `--nearest` and `--name`, `stats-in` with `--stats` (pixels,mean,lowest,highest by default) and `--prefix`, `drape` with
  `--nearest`, `--above` and `--along-edges`. JSON adds `raster` and the counts of each tool (`without_value`, `several`,
  `too_small`, `kept`, `between`); notes on stderr say the same in words. Documented in `docs/command-line.md` ("Tools that take
  a raster"). One test (`features_take_the_values_of_a_raster_at_points_in_polygons_and_on_their_corners`): values in JSON and a
  table in a coordinate system given, statistics with a prefix and a polygon too small, draping along edges with a height above,
  and the refusals with their exit codes, leaving no file. Each of the 8 breaks seen to fail.
- **Built and tested, 2026-12-24: step 4, Python:** `Vector.values_at(path, raster, band=1 or several, nearest, name)`,
  `Vector.stats_in(path, raster, stats, prefix, band)` and `Vector.drape(path, raster, above, along_edges, nearest, band)`, the raster
  a `Raster` or its path, with `where`, `rows`, `layer`, `overwrite` and `progress` as the shape tools; they return
  `geotiffy.PointsValued`, `PolygonsSummed` and `Draped` (`vector`, `made` and the two counts). One binding,
  `_engine.from_raster` (`crates/python/src/shapes.rs`), which reads the raster in its turn as `sample` does. Documented in
  `docs/python.md`, whose new example runs in `test_readme.py`. Three tests in `test_shape_tools.py`: values between pixels and
  of the nearest, several bands, a path, the column's name; statistics with a prefix, of classes, a polygon too small and two
  beside; draping with a height above and along the edges, a line's end and points beside. Each of the 12 breaks of the Python
  side seen to fail. ruff and mypy clean; the whole Python suite passes.
- **Built and tested, 2026-12-24: step 5, the window** (`app/shaping.rs`, `app/selection.rs`): in the panel "Analyse", "Shape
  tools", "Make:" offers "Values at points", "Statistics in polygons" and "Heights from a raster", after "Layer:" and "Only the
  selected features": "Raster:" and "Band:" (the uppermost visible raster unless chosen), then for values "All bands, a column
  each", "From the nearest pixel" and "Column:"; for statistics a box for each ("most common value" and "share of each value"
  only for whole numbers) and "Columns start with:"; for heights "Above the raster by:", "Along the edges, a pixel apart" and "From
  the nearest pixel". The empty name fields show the raster's file name, which the engine takes. "Make a new file" asks where, as
  the other shape tools do, and the new file becomes a layer; the message adds what the tool counted. The raster is opened in the
  job, while the map does not replace it. Three window tests in `app/tests/shape_tools.rs`: the recipes the options make, the
  values read at the well, statistics in three fields (one beside the raster), the heights with corners along the edges, the
  refusal of polygons, a map without a raster, and choosing the raster and the band. Each of the 10 breaks seen to fail.
  `Numbers::named` is public now, for the panel to know whole numbers.
- **Done, 2026-12-24: step 6.** README, CHANGELOG and `docs`. `check-window` passed on Windows (exit 0x0), with a new script
  `rasters-into-features.ps1` that drives the three tools in the real window (the refusal of a line, then heights made), and in WSL
  (Wayland and X11). Full suites passed on Windows (1508, Python 240) and in el9 (1505, Python 249), with clippy, fmt, `cargo deny`,
  ruff and mypy clean. Merged into `main`.

### What can go wrong (each gets a test)

| What | What happens |
|---|---|
| A shape `geo` panics on (-0.0, a hole wound like its outline, a line of one point) | A message naming the feature, no crash |
| Saving is stopped or fails halfway | The file is as it was |
| A Shapefile with mixed kinds of shape, long column names or long texts | Said before saving, nothing lost without asking |
| A layer in metres saved as GeoJSON | Turned into degrees, and said so |
| An edit that would pass a limit of the layer | Refused with the limit named |
| Undo after saving | Goes back past the save, as for rasters, and the layer counts as changed |
| A GeoPackage with rasters and other layers beside the one edited | They are as they were |
| Points that all lie on one line, or fewer than three, for triangles | A message, no raster |
| Interpolation of a raster larger than memory | Made tile by tile, with the same values at tile edges as in one piece |
| A table of a million features | Scrolls without waiting |
| Snapping across layers in other coordinate systems | Snaps to where the corner is drawn |
| A KML or KMZ with styles, folders, overlays and elements we do not read, edited and saved | All of them are as they were, and only the changed features differ |
| A GPX or CSV edited with a column or shape it cannot hold | Said before saving |

## Planning: from raw surface to clean ground

Drafted 2026-12-22 from theme 4 of [docs/arcgis-features.md](docs/arcgis-features.md) and the rows "Ground filter and smoothing", "Total
curvature" and "Blur and other neighbourhood filters" of [the feature list](docs/qgis-raster-features.md). The surface of a drone survey
holds noise, spikes, buildings and trees; this phase repairs it, smooths it without losing its edges, and measures its shape over a
chosen distance. On branch `clean-ground`.

### Decided by the user, 2026-12-22

- Smoothing that keeps edges goes in the panel "Edit" (the answer: In "Edit" (Recommended)), a choice of how the pixels change, next to
  "Smoothed", with undo and for any area, "Everything" included (`geotiffy edit` on the command line).
- Suggesting what is not ground is in this phase: "Last part of this phase (Recommended)", built alone after parts 1 to 5.

### What the code has today

Read on 2026-12-22.

- **Terrain** (`crates/core/src/terrain.rs`): slope, aspect, hillshade, ruggedness, roughness and position, each from a pixel and the
  eight around it only, as a file or a live layer (the tool "Terrain" in the panel "Analyse", `geotiffy terrain`, Python). No curvature.
- **Edit** (`crates/core/src/retouch.rs`, `app/editing.rs`): where (the pixel clicked, a drawn rectangle or outline, the polygons of a
  layer or a file, a brush, everything) and how (set to a value, to no data, filled from around them up to 100 pixels away
  (`gaps.rs`), raised or lowered, multiplied, smoothed with a bell curve of at most 50 pixels (`smooth.rs`)), with undo.
  Filling from around falls short for a large building, and on a slope.
- **Contours** (`contours.rs`, `lines.rs`): every line on one DXF layer, `CONTOURS`; rings are kept however short. The style "Contour
  lines" already draws every fifth line heavier.
- **Nothing yet** for spikes, copying from another layer, smoothing that keeps edges, statistics around each pixel, or telling ground
  from what stands on it. `warp_level` in `live.rs` already brings a file onto the pixels of another, which copying needs.
- The list "Tool:" of the panel "Analyse" has 20 tools.

### Design, in six parts

Each part works in the window, the command line and Python, from one engine, by tiles with a margin, so a file of any size works.

1. **Terrain over a distance, and curvature.** Built (see [Results of part 1](#results-of-part-1-terrain-over-a-distance-and-curvature),
   which say where it differs from this design: a square, not a circle, and mean curvature, not total). "Over a distance of: ... m" in the tool "Terrain" (empty: the eight around, as today). A
   quadratic surface is fitted by least squares to the heights within that circle (Evans and Young; Wood, 1996: from training knowledge,
   to be checked against their papers and Esri's Surface Parameters when built), and slope, aspect and hillshade come from it. New kinds:
   profile curvature (along the fall), plan curvature (across it) and total curvature. Live layers work in metres, so a live slope over 30 m
   looks the same zoomed in and out. `geotiffy terrain --over 30`, Python's `over=`. Tests against surfaces whose slope and curvature are
   known (a plane, a sphere, a paraboloid), and against today's results when the distance is one pixel.
2. **Statistics around each pixel.** Built (see [Results of part 2](#results-of-part-2-statistics-around-each-pixel)). A new tool "Around each pixel" in the panel "Analyse": within a circle in metres, the mean (a blur),
   median, lowest, highest, range or spread of the pixels with data; the most common value for classes. A file or a live layer,
   `geotiffy around`, Python's `raster.around`. The radius is bounded in pixels (a number set by timing it), and the median uses a running
   histogram so that a wide circle stays fast. Tests against a direct count for each pixel.
3. **Repairs in "Edit"**. Built (see [Results of part 3](#results-of-part-3-repairs-in-edit)), each with undo, for any "where":
   - "Levelled to the ground around": a plane fitted to the pixels just outside the chosen ones, or level at the lowest of them, for a
     building on a slope where filling from around falls short.
   - "Copied from another layer": the values of another raster layer, brought onto these pixels, with "Meet the heights at the edge"
     (adds the median difference along the edge, for a patch from another survey).
   - "Spikes filled from around": pixels that stand more than "Higher or lower than the ground around by: ... m" above or below the
     median within "... m" are found in the chosen area, shown on the map with their count before anything changes, then filled.
   `geotiffy edit --level`, `--copy-from`, `--spikes`, and the same in Python's edits.
4. **Smoothing that keeps edges**. Built (see [Results of part 4](#results-of-part-4-smoothing-that-keeps-edges), which say where it
   differs: squares between four pixels as the faces, and two more settings). (Sun and others, 2007, as Lindsay's tool does it: from training knowledge, to be checked against the
   paper): the normals of the surface are smoothed where they differ by less than an angle, then the heights follow them, round after round.
   Ours stops each pixel at "Change heights by at most: ... m" in total, where ArcGIS limits each round. In the panel "Edit" (the user's
   decision): "Smoothed, keeping edges", with "Edges sharper than: ...°", for any "where"; `geotiffy edit --smooth-keeping-edges`, Python.
5. **Index contours without tiny rings.** "Every fifth line on its own layer" in the tool "Contours" (DXF layer `INDEX`, and a column
   `index` in the other formats) and "Leave out rings shorter than: ... m". `geotiffy contours --index-every 5 --shortest-ring 20`, Python.
6. **Suggest what is not ground** (L): a simple morphological filter (Pingel and others, 2013: from training knowledge, to be checked) on
   the surface gives a mask of what stands above the ground: buildings, trees, machines. The user corrects it with the brush, and "Filled
   from around them" then gives the bare ground. The last part of this phase, built alone (the user's decision).

**Left for the [review of the interface](#planning-the-interface-built-around-surveyors-jobs):** grouping the list "Tool:", which grows to 21 with part 2.

**3D:** every result is a raster or a vector layer, which the 3D view already drapes; the spikes found in part 3 are drawn over the ground
as other marks are. Nothing is built twice.

### Results of part 1: terrain over a distance, and curvature

Built and tested on `clean-ground`, 2026-12-22 (commits "Terrain over a distance, and curvature" and the tests after it).

- **Checked against the sources** (read 2026-12-22): Esri's Surface Parameters and Curvature pages, and the source of GRASS's
  `r.slope.aspect` and `r.param.scale` (GPL: only their formulas were used, as mathematics). Esri fits over a square window, the distance
  rounded up to whole cells; GRASS's window is square too. So ours is a **square** reaching `ceil(distance / pixel)` columns and rows on each
  side (each counted on its own, for oblong pixels), at most 100 (`FARTHEST_FIT`), not the circle of the design.
- **Curvatures:** profile (along the fall), plan (of the contour lines) and **mean**, in 1/m, above 0 where convex, as Esri and GRASS sign
  them; no single definition of "total curvature" was found in the sources read, so it is the mean curvature of the surface. Profile and
  plan are 0 where the ground is level (a gradient below 0.001, as in GRASS). Without a distance, the curvatures come from Evans's fit of the
  3x3 square, in closed form; slope, aspect and hillshade stay Horn's, as GDAL.
- **Engine:** `crates/core/src/fitted.rs` (the fit: sums across each row, then down, so a window costs its width plus its height; a
  precomputed inverse for whole windows, elimination otherwise; a pixel with under a quarter of its window, or without data, has none);
  `terrain.rs` (`Survey::over`, its checks and messages, the formulas); `relief.rs` (`Steps::bends`, turning the bends from pixels to the
  ground, for turned and oblong pixels). Live layers fit each level over the same distance in metres, so zoomed out they look the same
  until the pixels are larger than the distance. Projects with such a live layer are version 6.
- **Everywhere:** `geotiffy terrain ... --over METRES` and the words `profile-curvature`, `plan-curvature`, `mean-curvature`; in the
  window, "Over a distance of:" in "Terrain" (shown for the kinds that take it) and the three curvatures in "Find:"; Python's `over=` in
  `raster.terrain`, `live_terrain` and `Layer`. `--record` keeps "Over a distance of".
- **Tests** (each seen to fail when its code was broken on purpose): `fitted.rs` (against a fit of each pixel by itself, with gaps, edges,
  and top and bottom rows; a quadratic found exactly; Evans's square), `tests/terrain.rs` (a sphere, also on pixels turned 30 degrees and
  8 by 5 m; a hollow; a plane fitted best in a large file worked out in pieces; gaps; refused distances), `tests/live.rs`,
  `tests/projects.rs`, `tests/made_by.rs`, `command_line.rs`, `app/tests/live.rs` and Python's `test_tools.py`.

### Results of part 2: statistics around each pixel

Built on `clean-ground`, 2026-12-22 (commits "Statistics around each pixel: the engine, ...", "The command geotiffy around" and "The tool
\"Around each pixel\" in the window").

- **What counts:** the pixels whose middles lie within the distance on the ground, a circle there; for oblong or turned pixels an ellipse
  in the grid (from `Steps::gram`), worked out again for each row where the pixels change size, as in degrees. Pixels without data and
  those beyond the edge are left out, and a pixel without data stays without. At most 100 pixels on each side (`FARTHEST_AROUND`), and at
  least the side of a pixel; the messages say how far it may go.
- **The statistics:** mean, median (of an even count, the mean of the two in the middle), lowest, highest, range, spread (the standard
  deviation over the count, not the count less one) and the most common value (the lowest of those that tie), only for whole numbers with
  no scale or offset. A file of classes (a palette, or few whole numbers) refuses the others, which mix values.
- **Engine:** `crates/core/src/around.rs`. Mean and spread from sums along each row, so each pixel costs the rows of its circle; lowest and
  highest by van Herk's and Gil and Werman's runs, a few steps a pixel whatever the width; the median and the most common value from a
  tree of ranks (Fenwick's, with a tree of the most held for the mode) that slides along each row, which stands in for the running
  histogram of the design and works for fractions too. The mean and spread of a piece read alone can differ from the whole in the last
  digits (1e-12 relative), since the sums start where the piece does. Live layers work each level out within the same distance in metres;
  only level 0 is checked against the bounds. MostCommon keeps the band's numbers; the others write Float32, or Float64 where the band has
  more digits.
- **Timing** (2026-12-22, this Windows machine, 20 threads, the window check's sample of 2200 x 1500 pixels of 10 m, the program built
  optimised; idle desktop apps only): within 1000 m, 100 pixels on each side, the median takes 4.9 s (20.1 s before the median stopped
  keeping the tree of the most held, which only the most common value needs), the mean 0.7 s, the spread 0.7 s, the range 1.5 s, and the
  most common value of 22 classes 1.8 s; the median within 500 m 1.9 s. So 100 pixels stays the bound: a drone surface of 20,000 x 20,000
  pixels would take about 10 minutes for the widest median (scaled from this, not measured).
- **Everywhere:** `geotiffy around mean|median|lowest|highest|range|spread|most-common ... --within METRES`; the tool "Around each pixel" in
  the panel "Analyse", with "Find:" and "Within:", as a file or a live layer ("Median of map"); Python's `raster.around`,
  `geotiffy.live_around` and `Layer(around=..., within=...)`. Projects keep it as `"around"` and `"within"` (version 6), and `--record` keeps
  "Statistic" and "Within".
- **Tests** (each seen to fail when its code was broken on purpose, 23 breaks; three first missed led to the tests of sheared grids and
  of rows in degrees): `around.rs` (each statistic against a list of the values around each pixel, with gaps and edges; rows and columns
  of a part the same as in the whole; the circle of pixel middles, also oblong and sheared; rows in degrees, each with its own circle), `tests/around.rs` (a large file against a direct count,
  classes, refused distances), `tests/live.rs`, `tests/projects.rs`, `tests/made_by.rs`, `command_line.rs`, `app/tests/live.rs` and
  Python's `test_tools.py`. Suites: Windows 1274 Rust and 210 Python (9 skipped), el9 1271 Rust and 218 Python, all passed; the window
  check on Windows passed, with a new step for "Around each pixel".
- **Window check fixed on the way** (branch `fix-window-check-volume`, merged): its scripts ended drawn outlines with a double-click whose
  clicks were sometimes lost, which stopped `press-buttons.ps1` at "Measure" of "Volume" one run in two, also on `main`. Enter ends them now.

### Results of part 3: repairs in "Edit"

Built on `clean-ground` and merged into `main`, 2026-12-22.

- **Levelled to the ground around** (commits "Levelling to the ground around, in the engine" and "Levelled to the ground around: geotiffy
  edit --level, ..."): `Change::Level(Level::Plane | Level::Lowest)` in `edit.rs`. The ground around is the pixels with data that are not
  chosen and touch a chosen one at a side or a corner (the hidden ones and those without data left out). The plane is fitted to them by
  least squares, from sums centred on the middle of the window; on one line it is refused, with a message that offers the lowest. Pixels
  without data stay so, a file of classes and "everything" are refused. `geotiffy edit --level plane|lowest`, "Levelled to the ground
  around" with "Level:" in the panel "Edit", Python's `edit.level(to=...)`.
- **Its tests**: `tests/editing/retouching.rs` (a building on a plane, with gaps on its edge and beside it: the plane and the lowest, every
  other pixel the same, a spike levelled back to the plane, the refusals), `command_line.rs`, `app/tests/editing.rs`, Python's
  `test_editing.py` (against numpy's least squares). Ten breaks, nine caught; the one missed made the test of a line exact (`== 0`): ring
  pixels lie on half pixels, so their sums are exact and a line gives a determinant of exactly 0. The tolerance stays as a guard against
  rounding in very large windows, which no small test reaches.
- **Copied from another layer** (commits "Copying from another file, in the engine and with geotiffy edit --copy-from", "Copied from
  another layer, in the panel Edit and Python's edit.copy_from" and "Copying: tests that catch every break, and the docs"):
  `Change::CopyFrom { file, bands, meets_edge }`. The other file is read on the pixels of the edited one through `values_together`
  (as the line-up of two surfaces reads them), by tile: bilinearly, or from the nearest pixel when either holds classes; a file on
  the same grid, or shifted by whole pixels, is read as it is. Its values are converted to the band's unit when both say a unit of
  length (`relief::metres`), and refused when they say different other units. Pixels it has no data for stay, and are counted
  (`out_of_reach`); pixels without data, and hidden ones, get data and are shown. "Meet the heights at the edge" adds the median of
  the differences over the ring that levelling uses (`around_chosen`, shared now), where both have data; `Edited::shifted` says how
  much. Bands: by their numbers, one for all, or one for each. `geotiffy edit --copy-from FILE [--copy-bands ...] [--meet-edge]`;
  in the panel "Edit", "Copied from another layer" with "From:", "Its band:" (when one band changes) and "Meet the heights at the
  edge", only from a layer whose file holds what it shows (a live layer, one with unsaved edits and a raster among several in a
  file say what to do first); Python's `edit.copy_from(file, copy_bands=..., meet_edge=...)` (`copy_bands`, since `bands` already
  says which bands of the edited file change).
- **Its tests**: `tests/editing/retouching.rs` (a survey in feet, 5 m lower and wobbling, covering part of a building, with a gap:
  what is copied, what stays, the gap of the building filled, the median at the edge, the refusals and a unit that is not one of
  length), `command_line.rs`, `app/tests/editing.rs` and `work.rs`, Python's `test_editing.py` (bands by number and as asked, a ramp
  copied into classes from its nearest pixels, the file's own offset at the edge). 27 breaks, all caught; three were missed first
  and led to the wobble, the ramp into classes (classes copied from classes are read from the nearest pixel anyway) and a copy onto
  pixels that the other file does not cover.
- **Spikes filled from around** (commits "Spikes filled from around: in the engine, geotiffy edit --spikes, the panel Edit and Python"
  and those after it): `Change::Spikes { within, by }`, in `spikes.rs`. Among the chosen pixels, those more than `by` (in what the band
  means, so its scale counts) above or below the median of the pixels with data within `within` metres stand out; the median is that of
  "Around each pixel" (`around::Neighbourhood`), worked out step by step with its reach as margin, in threads joined one by one. Their
  places are kept sorted (at most 1000000, more is refused), and filled as filling from around fills (100 pixels), with a mask of them
  as the chosen pixels (`Chosen::Places`), so that spikes beside each other are not filled from each other. One band, no classes.
  `Editing::spikes` finds them without changing anything, with their middles in the file's coordinates. `geotiffy edit --spikes HEIGHT
  --spikes-within METRES`; in the panel "Edit", "Spikes filled from around" with "Within:" and "Standing out by:" (the plan's labels
  were longer), and "Find them", which marks them on the map (one in so many past 5000) until the panel asks for something else or the
  pixels change; Python's `edit.find_spikes()` and `edit.fill_spikes()`. The marks are drawn as the other marks of the map are, so the
  3D view shows them over the ground.
- **Its tests**: `tests/editing/retouching.rs` (a spike, a pit, four together across pieces, a bump too low, a gap, a building whose
  corners stand out, a wall that ends at the edge of a step of 1024 columns, a spike beyond it, and a hidden half: against a median
  worked out by hand for every pixel, and the fill against GDAL's; a triangle, the refusals, classes and several bands),
  `command_line.rs`, `app/tests/editing.rs` (marks, cleared when the height changes, one band) and `work.rs`, Python's
  `test_editing.py` (a band's scale, bands passed on). 24 breaks, all caught; three were missed first and led to the triangle, the run
  with two spikes and the file with several bands. Not tested: the limit of 1000000 (no small file reaches it), and the conversion of
  the marks to the map's coordinate system when it differs from the file's.
- **Suites** before the merge: Windows 1281 Rust and 213 Python (9 skipped), el9 1278 Rust and 221 Python, all passed. The window check
  on Windows passed, with new steps in `edit.ps1` that find a spike, mark it and fill it.

### Results of part 4: smoothing that keeps edges

Built on `clean-ground` and merged into `main`, 2026-12-23.

- **Checked against a source** (read 2026-12-22): John Lindsay's FeaturePreservingSmoothing in WhiteboxTools (MIT licence). It gives
  each pixel a way it faces from Horn's slope, mixes those within an 11 x 11 square with weights `(cos - cos edge)²` where they lie
  less than the angle apart, then moves each pixel to the mean of its eight neighbours' planes, three times in place, going back to
  its first height when it would move more than the limit. Its defaults differ between its description and its code (15 or 8
  degrees, 0.5 or no limit). Sun and others (2007) is still known only from training knowledge.
- **Ours differs**, since a test of a noisy roof showed Horn's way spans a step: the two pixels beside a 3 m step both face the way
  of a wall and meet halfway, which halved the step there. Ours takes the squares between four pixel middles as the faces, as a
  mesh has them: a wall is a square of its own, so a clean step stays, and each pixel moves only along the ways of the squares at
  its corners (a wall barely moves it). Each round starts from the heights of the round before, so pieces of any size give the
  same; a height that would move more than the limit stops at it.
- **Engine:** `crates/core/src/edges.rs`, `Change::SmoothKeepingEdges { edges, within, rounds, at_most }`: angle from more than 0 to
  90 degrees, 1 to 10 squares on each side (`WIDEST_KEEPING_EDGES`), 1 to 100 rounds (`MOST_ROUNDS`), the limit in what the band
  means. Distances on the ground as slope takes them, heights in the band's unit (one of length, or none for metres; another is
  refused). Pixels without data stay so; classes are refused. The margin is the rounds plus the squares plus one, and the chosen
  pixels in the margin move too, since those of the piece depend on them.
- **`geotiffy edit --smooth-keeping-edges DEGREES`**, with `--keeping-edges-within PIXELS` (5), `--keeping-edges-rounds COUNT` (5)
  and `--keeping-edges-at-most HEIGHT`. The defaults are ours: Lindsay's 11 x 11 square, and more rounds than his three, since ours
  move each pixel less in a round.
- **In the window:** "Smoothed, keeping edges" in "They are:" of the panel "Edit", with "Edges sharper than:" (15 at first), "Over:"
  (5 pixels), "Rounds:" (5) and "Change heights by at most:" (empty: no limit). **Python:** `edit.smooth_keeping_edges(edges, within=5,
  rounds=5, at_most=None, ...)`.
- **Its tests:** `tests/editing/retouching.rs` (against the whole file worked out at once by a second version written plainly,
  across the 1024 columns of a step and pieces, with gaps, a triangle chosen and everything with a limit; a noisy roof on 0.5 m pixels
  whose noise falls to under a third while the pixels beside its edge stay within 10 cm, where plain smoothing moves them more than
  50 cm; the same ground in feet; the refusals), `command_line.rs` (a plane stays as it is, a bump moves by the limit, each option
  changes the result), `app/tests/editing.rs` (the panel gives what the engine gives, the limit, what is missing or wrong), Python's
  `test_editing.py` (the ground turned with its pixels of 10 by 5 m gives the same turned, so both steps on the ground count; the
  limit in what a band with a scale means). 29 breaks, all caught; three were missed first and led to the triangle (a rectangle leaves
  no unchosen pixel in its window) and to the runs of the command without a limit, which had hidden its rounds and reach. Not tested:
  the words of the record, as for the other edits, and files in degrees, where the steps differ from row to row.
- **Suites** before the merge: Windows 1285 Rust and 214 Python (9 skipped), el9 1282 Rust and 222 Python, all passed. The window
  check on Windows passed, with a new step in `edit.ps1`; it showed the placeholder "as much as it takes" cut off, now "no limit".

### Results of part 5: index contours without tiny rings

Built on `clean-ground` and merged into `main`, 2026-12-23.

- **Engine:** `ContourOptions { index_every, shortest_ring }` for `write_contours` in `crates/core/src/contours.rs`; the files in
  `lines.rs`. An index line is every so many counted from the base (on both sides of it), or from the lowest of the heights given,
  in order. A drawing puts index lines on the layer `INDEX` and the others on `CONTOURS`; the other files get an integer column
  `index` (1 or 0), only when lines are marked. A ring (a line that ends where it began, before it is placed) shorter than the length,
  measured on the ground as `Ground` measures slope, is left out and counted in `Contours::left_out`; lines that run to the edge of
  the data stay. The lowest and highest heights reported are those of the lines kept. Refused: 0 lines between index lines, a
  length that is not a number above 0, and a result where every line was a ring left out ("every line is a ring shorter than ...").
- **`geotiffy contours --index-every COUNT --shortest-ring METRES`**, which notes how many rings were left out.
- **In the window:** "Mark every fifth line" (every fifth, as the style "Contour lines" draws them heavier) and "Leave out rings
  shorter than:" (empty: "keep all") in the tool "Contours" of the panel "Analyse"; the result says how many rings were left out.
  The plan named it "Every fifth line on its own layer"; the tick box says what it does in every file, not only in a drawing.
- **Python:** `raster.contours(..., index_every=None, shortest_ring=None)`, and `Contours.left_out`.
- **Its tests:** `crates/core/tests/contours.rs` (index lines in each kind of file, counted from a base above half the interval and
  below 0, heights given out of order; rings left out against lengths measured from the lines written, open lines kept, both
  together; the refusals and the error when all are left out), `command_line.rs`, `app/tests/analysing.rs` (the tick box, the field
  and its refusal of text and 0, the result text), Python's `test_tools.py` (a spike whose rings go, on a slope whose lines stay).
  23 breaks, all caught; one was missed first (a count from 0 gave the same with a base of 2 on 5), which led to the base of 3, and
  the window now refuses 0 as well as text. The window check on Windows passed; its step that saves a picture now waits for the file,
  which took longer than its two seconds with all the layers that the earlier steps add.
- **Suites** before the merge: Windows 1289 Rust and 215 Python (9 skipped), el9 1286 Rust and 223 Python, all passed.

### Part 6: suggest what is not ground (draft, 2026-12-23)

**Checked against sources** (read 2026-12-23): Pingel's own MATLAB code (github.com/thomaspingel/smrf-matlab, BSD-2-Clause: `smrf.m`,
`progressiveFilter.m`) and PDAL's `filters.smrf` (`SMRFilter.cpp`, BSD, by Bradley Chambers) with its documentation. The paper (Pingel,
Clarke and McBride 2013, ISPRS J. 77, 21-30) was not reachable; what it says is known only as PDAL's comments quote it. Both codes agree:

1. The lowest surface on a grid of "cell" (1 m), its empty cells filled (PDAL: the mean of the 8 nearest; Pingel: `inpaint_nans`).
2. Openings with a disk (PDAL uses a diamond, against its own comment) whose radius grows by one cell from 1 to `window / cell`; a cell
   is marked when an opening lowers it by more than `slope * cell * radius` (slope as rise over run), at any step.
3. Low outliers: the same on the surface turned upside down, with slope 5 and a window of one cell.
4. The provisional ground: the surface without the marked cells, filled again, and its slope (rise over run).
5. A place is not ground when it lies more than `threshold + scalar * slope of the ground` from that ground.

Defaults (PDAL): cell 1 m, window 18 m, slope 0.15, threshold 0.5 m, scalar 1.25. Pingel's example: window 16, slope 0.2, threshold 0.45,
scalar 1.2. Ours: steps 1 to 4 on the coarse grid (the lowest pixel of each cell, read through overviews or by window), step 5 at every
pixel of the file, with the ground and its slope interpolated between cells (PDAL takes the nearest cell; the paper prefers a cubic
spline, as PDAL quotes it). Weakness the sources name: a building wider than the window stays ground; Pingel's "net" cut is left out.

**Decided by the user, 2026-12-23:** the tool gives a mask to correct (the answer: "A mask to correct (Recommended)"), and it is a
tool in the panel "Analyse" ("A tool in Analyse (Recommended)"). So the design below stands.

**Design:**
- A tool "What is not ground" in the panel "Analyse", with "Widest building or tree: 18 m", "Ground slopes up to: 15 %" and "Higher
  than the ground by: 0.5 m" (cell and scalar in "Area and pixels"). It writes a mask on the pixels of the file: 1 where it is not
  ground, no data elsewhere. The mask becomes a layer, drawn in one colour over the surface.
- The user corrects the mask with "Edit" on the mask layer: a brush that sets 1 adds, one that sets no data takes away.
- "Edit" of the surface gets a new place, "The pixels another layer marks" (pixels where that layer has data other than 0, brought onto
  these pixels), with which "Filled from around them" (reach up to 1000 pixels) gives the bare ground.
- `geotiffy not-ground dsm.tif mask.tif [--window 18 --slope 0.15 --threshold 0.5]`, `geotiffy edit ... --where-marked mask.tif`, and
  `raster.not_ground(...)` and `where=` of the edits in Python.
- Tests: a synthetic slope with boxes (buildings), cones (trees) and a steep bank that must stay ground; against a second version written
  plainly, and the boxes found within a pixel of their walls; tiles of any size giving the same.

### Results of part 6: suggest what is not ground

Built on `clean-ground` and merged into `main`, 2026-12-23.

- **Engine:** `crates/core/src/ground.rs`: `GroundFilter` (window as PDAL's radius, slope as rise over run, threshold, scalar, cell),
  `Provisional::of` (the lowest pixel of each cell, read a few rows at a time; filled; chained openings with exact disks, van Herk/Gil-Werman
  along rows, threaded with `join_all`; low points on the surface turned over; the ground filled again and its slope), written aside as a
  two-band GeoTIFF; then `Task::NotGround` in `task.rs` judges every pixel against it, mixed bilinearly, through `compute` (`WorkRule::NotGround`):
  a mask of 8 bits, 1 or no data (0). Heights in feet are converted. Bounded: at most 25 million cells (the message names the cell size
  that fits) and 200 steps. Refused: other pixels or numbers, a file that does not say where it lies, and an empty result ("nothing stands
  out from the ground: allow less height above it"). `Spot::Marked { file }` in `edit.rs` chooses the pixels another file marks, kept as
  runs along rows (`Chosen::Runs` in `retouch.rs`).
- **Command line:** `geotiffy not-ground` (`--window`, `--slope` in percent, `--threshold`, `--scalar`, `--cell`, `--band`, and the area and
  storage options of `convert`), and `edit --marked-by FILE`.
- **Window:** "What is not ground" in the panel "Analyse" ("Widest building or tree" across, which is twice PDAL's window; "Ground slopes
  up to"; "Higher than the ground by"; cells and what the slope adds under "Area, cells and storage"); the mask becomes a layer in one
  colour. "The pixels another layer marks" in the panel "Edit", which refuses a live layer, one with unsaved edits, and one of several
  rasters in a file.
- **Python:** `raster.not_ground(path, window=18, slope=15, threshold=0.5, scalar=1.25, cell=1, band=1, **options)` and `marked_by=` of
  the edits.
- **Its tests:** `crates/core/tests/ground.rs` (buildings, a tree and a pit on rising, waving ground; feet; the window against a 50 m hall;
  a pointed hill steeper than allowed; the refusals), unit tests in `ground.rs`, `crates/core/tests/editing/mod.rs`, `command_line.rs`,
  `app/tests/analysing.rs` and `app/tests/editing.rs`, Python's `test_tools.py`. 25 breaks, all caught; the slope, the cell size and the
  refusal of a mask with unsaved edits got their tests only when the breaks were planned. The window check on Windows passed, with a new
  step that opens the tool (nothing stands out on the smooth sample hills, which it says).
- **Found on the way:** the record said "wider than 18 m" for PDAL's window of 18, which is a radius: it now says 36 m, and the window asks
  for the width across. The method keeps what is wider than twice the window as ground, and on ground near the slope allowed a roof can
  keep a corner; the docs say so.
- **Suites** before the merge: Windows 1303 Rust and 216 Python (9 skipped), el9 1300 Rust and 224 Python, all passed.

### What can go wrong (each gets a test)

- A distance or radius smaller than a pixel, or larger than the bound: a plain message, never a crash.
- The edge of the file and pixels without data inside the circle: they do not count, and a pixel with too few around has none.
- Tiles: the result is the same for any tile size (checked against a whole-layer version, as for water flow).
- Pixels that are not square, and a file in degrees: distances in metres on the ground, row by row, as `Ground` does for slope today.
- Copying from a layer that does not cover the chosen pixels: those keep their values, and the panel says how many.
- A file of classes: smoothing, levelling and statistics that mix values refuse it, as smoothing does today; "most common" works.

## Planning: can I trust this surface

Drafted 2026-12-22 from reading the code, with the user's four decisions below. Phase 1 of "Up next". The features are those of theme 2 in
[docs/arcgis-features.md](docs/arcgis-features.md#2-can-i-trust-this-surface-and-hand-it-over), with "sample values at points", "zonal
histogram" and "history of the tools run" from [the feature list](docs/qgis-raster-features.md#where-the-features-marked-later-go).

### What the code has today

- **Points:** a CSV or TXT table opens as points (`features/points.rs`, our own reader: separator, decimal comma and header are guessed; east,
  north and height columns found by name or given). Other columns, such as a point's name, are kept. A table has no CRS of its own: the window
  asks ("Points from a table", `app/tables.rs`), Python takes `crs=`, the command line only in `info` and `picture`. Points show on the map, and
  in 3D at their heights (`features_3d.rs`).
- **Values at places:** one click identifies every layer (`identify.rs`); `values_at_places` reads many places, nearest pixel, and serves only
  profiles and the 3D view. No command or Python call samples many points.
- **Zones** (`zones.rs`): per polygon or per value of another raster, the pixels, area, sum, mean, lowest, highest, spread and most common
  value. `count_values` gives the area of each value, for the whole file only. No area of each value in each zone.
- **Profiles** (`profile.rs`): one line; the window draws several layers along it and saves a CSV. No cross-sections.
- **Volumes** (`volumes.rs`): per outline, against a level, the rim (a plane, the lowest or the mean) or another surface, one base per run. No
  density, no report.
- **Writing:** DXF only for contours (`lines.rs`, layer "CONTOURS"); no HTML anywhere. `map_picture.rs` draws the whole extent, not an area.
- **How a file was made:** nothing is recorded. New files copy their source's metadata; computed ones keep only `AREA_OR_POINT`. `info --json`
  shows the metadata, the text of `info` does not.
- **Heights:** no vertical CRS and no geoid model; the 17 grids shipped are horizontal. Units of height are known (`relief::metres_of`). On
  PROJ's CDN (2026-12-22), the world geoid EGM96 at 15' is 2.7 MB (`us_nga_egm96_15.tif`), EGM2008 at 2.5' is 80.6 MB.

### Decided by the user, 2026-12-22

- **Heights:** a hint, with the world geoid EGM96 (2.7 MB) inside, so that the check can tell an offset by the geoid's height from others.
  No conversion of heights in this phase.
- **DXF of cross-sections:** drawn sections, each a flat drawing (distance across, height up) one under the other at true scale, labelled
  with its distance along the line.
- **Record of how a file was made:** off unless asked.
- **Report:** one HTML file first, designed so that other forms, such as PDF, can be added later.

### Design, in five parts

1. **Values at points, and the check against surveyed points.** The engine reads the surface at each point, between the four nearest pixels
   (nearest for whole numbers). With heights in the points: for each, the surface's height and the difference; for all, the count used, those
   outside or on no data, the mean difference (the offset), its spread, RMSE, mean absolute and largest. Hints in plain words, each with its
   number: an offset much larger than the spread (a shift: a wrong height system or base point), an offset close to the geoid's height there
   (heights above the ellipsoid against heights above sea level), a ratio of about 0.3048 (feet and metres), most points outside (the table's
   CRS), and errors that grow across the area (a tilt). Window: "Check against points" in "Analyse", the points coloured by their error on
   the map and in 3D, a table that goes to each point, "Save" as CSV. `geotiffy sample <raster> <points>` (text, `--json`, `--csv`, the table
   options of `info`), Python `raster.sample(points)`.
   Built so far: the engine (`crates/core/src/surveyed.rs`: `PlacedRaster::sample` and `check`, `SurveyedPoints`, the hints;
   `crs::geoid_height` through PROJ with EGM96 in `downloads.rs`; tests in `crates/core/tests/surveyed.rs`) and `geotiffy sample`
   (`crates/geotiffy/src/sample.rs`, documented, tested in `tests/command_line.rs`), and Python's `raster.sample` (`crates/python/src/measuring.rs`,
   `_raster.py`, results `Sample`, `SampleSummary`, `Hint`; in `docs/python.md`; tested in `test_measuring.py` and the guide's test),
   and the tool "Check against points" in the panel "Analyse" (`crates/geotiffy/src/app/surveying.rs`: points from a layer of the map,
   checked as soon as both are chosen, the numbers and hints, a table from the largest difference down that goes to each point, "Save as
   CSV", the points in the colours of Vik over the map and the ground in 3D; tested in `app/tests/analysing.rs`).
   Seen in the real window on Windows (`survey.ps1` of `check-window`, new), in README and CHANGELOG. Part 1 is done: the full suite on
   Windows (1206) and in el9 (1203, and Python 208), and the window in WSL.
   Part 2 is built and tested on Windows (2026-12-22): `Zone::value_areas` and `Zoned::value_table` (`crates/core/src/zones.rs`, tests
   in `crates/core/tests/zones.rs`), `zones --values` (text below the zones in their unit, JSON `values`, CSV a row per value in each
   zone; `tests/command_line.rs`), "Area of each value" in the panel "Results" with "Save the area of each value as CSV" (`app/summing.rs`,
   `app/tests/analysing.rs`, and seen in the real window with `polygon-layers.ps1` on byte classes), and Python `zones(..., values=True)`
   (`ZoneValue`). By data type, as the most common value: a band of fractions is refused. Full suites passed on Windows (1208) and in
   el9 (Python 209; the Rust run stopped at a styling test that clicked too early, fixed on `main` in 537e683 and merged in).
   Part 3 so far (2026-12-22): the engine (`crates/core/src/sections.rs`: `Sections::across`, `values`, `compare`, `volumes_in_strip`,
   `table`, `write_drawing`; tests in `crates/core/tests/sections.rs`), the drawing through `lines.rs` (now with layers and plain TEXT,
   which GDAL's MTEXT escapes), and `geotiffy sections` (`crates/geotiffy/src/sections.rs`, documented, tested in
   `tests/command_line.rs`; 16 breaks seen failing). The DXF passes ezdxf's audit. Values are those of the nearest pixel, as profiles
   have them, which puts areas up to half a pixel off: the grid check shows it. Python's `geotiffy.sections` (`_tools.py`, results
   `Sections`, `Section`, `SectionVolumes`; `test_tools.py`, in `docs/python.md`) is built and tested. The window's tool "Sections across
   a line" (`app/sectioning.rs`, wired in `app/analysing.rs`, drawn by `canvas.rs`, saved through `Action::SaveSections` in `app/mod.rs`;
   tested in `app/tests/analysing.rs`, 7 breaks seen failing) shares the line and layers of the profile, with "Every:", "Width:" (a round
   tenth of the line and twice that until typed), "Earlier:" for two, the chart of one section with "Previous" and "Next", and "Save as
   CSV", "Save the areas as CSV" and "Save as DXF". The sections lie on the map and over the ground in 3D. Seen in the real window on
   Windows with `sections.ps1` of the skill `check-window` (new); the DXF it saved passes ezdxf's audit. Full suites passed on Windows
   (1221, Python 202) and in el9 (1218). Left for later: the line of a layer as the line, in the window, the command line and Python.
   Part 4 so far (2026-12-22): the engine. `crates/core/src/report.rs` holds the document (headings, text, tables, figures, charts) and
   its writer for one HTML file (pictures as PNG inside, SVG charts, a content policy that loads nothing, every name escaped);
   `crates/core/src/stockpiles.rs` builds the report of piles: every base side by side (plane, lowest and mean of the rim, a chosen level
   or surface), tonnes with a density, and for the first 50 piles a picture of the outline and a section along the longest axis. Tests in
   `crates/core/tests/volumes.rs` (11 breaks seen failing). `volume --density --report` (`crates/geotiffy/src/zones.rs`, documented, tested
   in `tests/command_line.rs`, 10 breaks), Python's `volume` and `volumes` with `density=` and `report=` (`measuring.rs`, `_raster.py`,
   `Volume.above_tonnes` and the rest; `test_measuring.py`, 7 breaks), and in the window "Density:" in "Volume" with the tonnes under
   "Results" and "Save report" there (`app/summing.rs`, `Reported`, `Action::SaveReport`; `app/tests/analysing.rs`, 10 breaks). Seen in
   headless Edge (an axis that read 0.000 at one end and 92.0 at the other was fixed) and in the real window with `report.ps1` of
   `check-window` (new). Left for later: the plane of the rim drawn in the section of each pile (the engine keeps only its lowest and
   highest), and a writer for PDF. Full suites passed on Windows (1231, Python 203) and in el9 (1228, Python 211); pushed.
   Part 5 (2026-12-22): built and tested (commit 0975627). The engine: `crates/core/src/made_by.rs`, and each writer gets a `Recording`;
   tests in `crates/core/tests/made_by.rs` (10) and its unit tests (5), 15 pass. The command line: `--record` (convert and the commands
   that take its options, lineup, edit, water, viewshed, flow), `info` shows "Made by" and `made_by` in JSON; tested in
   `tests/command_line.rs` (a gap found by it: `Changes::options` dropped the flag). Python: `record=True`, `raster.made_by`,
   `geotiffy.MadeBy` and `FileRead`; `tests/test_made_by.py` (5, 8 breaks seen failing). The window: the new page "Settings" in the menu
   "File" (`app/settings_page.rs`, the switch kept with the other settings), and "About this file" in a layer's "..." menu
   (`app/about_file.rs`; not offered for live layers, which have no file); tested in `app/tests/settings.rs` (3 breaks). Documented in
   `docs/command-line.md` (`### How a file was made`), `docs/python.md`, the README and the CHANGELOG. Next: the full suites, the real
   window, el9, the check for personal data, the merge: all done, and merged. Left for later: overviews and Python's `NewRaster` write no record, and a copy
   made through translate's VRT may drop band metadata of the IMAGERY domain (untested).
2. **Area of each value in each zone.** For a raster of whole numbers, "Zones" adds the area of each value in each zone, in hectares (square
   metres on the command line, as its zones) and percent of the zone. `zones --values`, Python `zones(..., values=True)`.
3. **Cross-sections along a line.** A drawn line or a line of a layer; "every ... m, ... m wide"; sections across it, and all chosen layers
   along each. The chart shows one section, with buttons to step through them, and the sections are drawn on the map. With two surfaces, the
   area of cut and of fill in each section, and the volume between sections (average end areas), beside the volume from the grid as a check.
   CSV, and DXF as drawn sections (the user's decision). `geotiffy sections`, Python `geotiffy.sections([rasters], line, every, width)`.
4. **Stockpile report.** "Volume" computes several bases side by side (the plane of the rim, its lowest, its mean, a level, another surface),
   and with a density in t/m3 the tonnes. "Save report" writes one HTML file, pictures inside, with the table, and for each pile a picture
   of its outline and a section along its longest axis. The engine builds the report as a document of its own (headings, text, tables,
   pictures, sections as lines), and a writer turns it into HTML, so that a writer for PDF can be added later without changing what the
   report holds. Names taken from files are escaped. `volume --report <file> --density`, Python `volumes(..., report=)`.
   Needs a picture of an area (not only the whole extent) from `map_picture.rs`, which "Maps for print" will use too.
5. **How a file was made.** Each raster a tool writes records the program and version, the tool, its settings, the date, and the names of
   the files it read, without folders and without user names. A source's own record is kept inside, so a chain of steps can be followed, with
   its length bounded. Shown by `info` (text and JSON), in the window's "About this file", and in Python as `raster.made_by`. Off unless
   asked (the user's decision): a switch in the settings, `--record` and `record=True` turn it on. "Run again" is left for later.
   Decided by the user, 2026-12-22:
   - **"About this file"**, a new entry in a layer's "..." menu, opens a window with what `geotiffy info` says (size, coordinate system,
     bands, compression) and the record: tool, settings, date, files read, and the steps before.
   - **A settings page,** new, for what is each user's own: the window has reached the point where it needs one. The switch "Record how
     files are made" goes there, in a section that fits it. The page keeps what `Settings` (`app/settings.rs`) keeps, on this computer
     only. Where the page opens from, and its other sections, are for the [review of the whole interface](#planning-the-interface-built-around-surveyors-jobs).
   - **Settings in words:** each tool describes its own options in the engine, the same from the window, the command line and Python
     (the formula, the coordinate system, the pixel size, the compression and so on). About 16 commands write rasters.

   Design (2026-12-22, from GDAL 3.13.4's source and an inventory of the writers):
   - **Where it is kept:** JSON in the item `MADE_BY` of the GeoTIFF's metadata domain `GEOTIFFY` (`crates/core/src/made_by.rs`). A
     domain of its own, since `gdal_translate` copies only the default domain from a source: a file made without a record then never
     carries its source's as its own. A direct copy of a GeoTIFF carries every domain, so a copy made without recording from a file
     that has a record goes through translate's VRT, which drops it (`-dmo GEOTIFFY:MADE_BY=`).
   - **How it is written:** before the file is closed, since a COG cannot be changed afterwards without losing its layout. Files made
     by `Computed::create` (convert, fill, merge, stack, calculate, index, reclassify, sieve, terrain, colours, lineup) get it there; a
     COG made from those pixels carries it from the file aside. A plain copy gets it from translate (`-dmo` with `COPY_SRC_MDD=YES`).
     Flow, viewshed and water set it on their own new files; an edit saved sets it in the same update that writes the description.
   - **What it holds:** program, version, the tool by its command's name, the date and time in UTC, the settings in words, the files
     read by name only (no folders), each with its own record, a count of names left out past 100, and `cut` where older steps were
     left out. At most 20 steps and 32,000 bytes: older steps go first. A record that cannot be read counts as none; names lose control
     characters and folders when read.
   - **Asking for it:** `ConvertOptions::record` (convert, join, compute, line_up), and a `record` for flow, viewshed, water and saving an
     edit. Not for overviews (a `.ovr` beside the file) nor Python's `NewRaster` (pixels of one's own).

- **One engine:** each part is a function of the core, reached from the window, the command line and Python.
- **3D:** the points of part 1 at their heights, coloured by error; the sections of part 3 drawn on the ground.
- **Privacy:** the record of part 5 names the files read and travels with the file; that is why it holds no folders or user names, and is
  off unless asked.
- **EGM96:** goes in with the other grids (`downloads.rs`, its licence in `THIRD-PARTY.txt`); the check reads it as PROJ does, and a file
  without it (a build that left the grids out) gives the hint from the numbers only.

### What can go wrong (each gets a test)

- Points in another CRS than the surface, or with no CRS: converted, or asked for; never compared in the wrong place.
- A point on the edge of the raster or next to no data: between fewer pixels, or counted as left out, never a made-up height.
- A table of a million points: read by window, bounded memory, with a job that can be stopped.
- A wrong height system: the hint names it, and a test with points shifted by the geoid's height finds it.
- Cross-sections on a curved line: sections that would cross each other are reported; a width beyond the raster gives no data, not zero.
- A report with a name such as `<script>`: written as text. A thousand piles: the file stays bounded, pictures small.
- A record that would grow without end through a chain of steps: cut at a bound, and says so. A source file whose record is malformed:
  the new file is still written, with a record of its own.

## Planning: background themes

Drafted 2026-12-21 from reading the code. Phase 1 of "Up next", asked for on 2026-12-13. No new library.

### What the code has today

- **2D:** `app/background.rs` paints a floor of squares seen from above and behind, in light or dark colours by the window's mode, wherever the
  map has nothing to show. It belongs to the window and stays still when the map moves (`canvas.rs` calls it before the layers).
- **3D:** `fs_sky` in `app/scene3d/scene.wgsl` draws a sky by the direction of view, in one triangle over the whole target before the ground:
  blue at the zenith, pale at the horizon, grey below it. The tests in `scene3d/gpu.rs` tell sky from ground by its colour (`is_sky`).
- **Pictures:** "Save picture" of the 2D map leaves the background out (see-through where there is no data); of the 3D view it writes what the
  window shows, sky included. `picture` and Python draw no background.
- **Kept:** nothing chooses a background. `Settings` (`app/settings.rs`) keeps panels, recent files, folders and basemaps; projects keep none.

### Decided by the user, 2026-12-21

- Five backgrounds: Grid (today's, and the default), Sky, Deep space, Plain (light or dark by the window's mode), and a colour of one's own.
- One choice for both views, each drawing it the way it sees it.
- Kept on this computer, with the window's other settings; projects don't keep it.
- Chosen in a list "Background:" on the toolbar of the map, beside the button "3D".

### Design

| Background | 2D map | 3D view |
|---|---|---|
| Grid | as today | today's sky above the horizon; below it, a floor of squares at a little under the lowest height of the ground, reaching to the horizon, in place of today's grey |
| Sky | blue at the top to pale at the bottom | as today |
| Deep space | stars of varied brightness on black, with a faint band across; still, as the grid is | stars all round, below the horizon too, that turn with the camera, and the band along a great circle |
| Plain | the floor colour of the grid, light or dark | the same colour all round |
| A colour | the colour chosen, opaque | the same |

- **The choice:** a list "Background:" on the toolbar of the map beside "3D", shown in 2D and 3D. With "Colour", a colour button beside it.
  Changing it redraws at once and reads nothing again.
- **Light and dark:** Grid and Plain follow the window's mode, as the grid does today; Sky and Deep space look the same in both.
- **2D drawing** stays in `background.rs`, with egui's painter: the sky as a mesh with a colour at each corner; stars placed by our own small
  hash in cells fixed to the centre of the window, so they don't jump when the window is resized, and bounded in number on a very large window.
- **3D drawing** stays in `fs_sky`, which gets the background (kind and colour) and the camera's place in the frame's uniform. The floor of
  the grid is where the ray of each pixel meets a level plane, drawn in the sky's pass, so the ground always covers it. Its lines are smoothed
  by their width on the screen and fade into the horizon's colour far off, so they don't shimmer. Stars come from a hash of the direction.
- **Kept:** `Settings` gets `background`, with the colour. An unknown name in the file (changed by hand, or from a later version) is the grid.
- **Pictures:** "Save picture" of the 3D view keeps writing what the window shows, the chosen background with it. The 2D picture stays
  see-through around the data, since the background belongs to the window. `picture` and Python stay without one.
- **For later phases:** the 3D view's pictures from the command line and Python (the phase "Maps for print") take the renderer into the
  engine; the background is a plain value given to the shader, so it goes with it.

### Parts

1. The choice, kept in the settings, and the five backgrounds on the 2D map.
   Built: `app/background.rs` (the list, the drawing, the words the settings keep), `Settings::background` and `background_colour`. Tests in
   `background.rs` and `app/tests/settings.rs`. The list makes the toolbar wrap into one more row on a narrow map: three tests that clicked
   or looked near the top of the map now do so lower.
2. The five backgrounds in the 3D view, and the check of the real window in 2D and 3D.
   Built: `fs_sky` draws the floor of the grid where each pixel's ray meets a level plane a little under the lowest ground, with lines
   smoothed by their width on the screen and faded into the horizon, and stars from a hash of the direction; `gpu::Backdrop` carries the
   choice. Tests in `scene3d/gpu.rs` (behind the ground, from straight above, stars that turn with the camera) and `app/tests/scene3d.rs`.

### What can go wrong (each gets a test)

- A settings file with an unknown background, or a colour that is not one: the grid, and the rest of the settings are still read.
- Stars that move when the window is resized, or when the map moves; too many on a window of 8K.
- The floor of the grid in 3D drawn over the ground, or showing where the ground is: the ground hides it from every side and from straight above.
- Lines of the floor that shimmer near the horizon: far off, the floor has the horizon's colour.
- Looking straight up or down in each background: no seam, nothing undefined (a ray parallel to the floor).
- The tests that tell sky from ground by its colour (`is_sky`) still tell them apart in every background.
- A change of light or dark mode changes the grid and Plain, and not the others.

## Planning: water and sight

Drafted 2026-12-21 from reading the code and GDAL 3.13.4's source; the open decisions are the user's. Phase 1 of "Up next". The features
are those the [feature list](docs/qgis-raster-features.md#where-the-features-marked-later-go) gives it (viewshed, hydrology) and the three of
[docs/arcgis-features.md](docs/arcgis-features.md) ("5. Water and sight").

### What the code has today

- **Volumes:** above and below a level, a rim or another raster, within outlines (`crates/core/src/volumes.rs`, the tool "Volume"), with
  areas in square metres also in degrees (`relief.rs`, `within.rs`). "Values between two limits" gives area and volume too.
- **Places from the map:** a tool draws a line, an outline or a rectangle (`Measuring` in `app/measuring.rs`); none takes a single point yet.
  In 3D a point is where a ray meets the drawn heights (`Placing::clicked`), so a tool that takes a point works there too.
- **Layers to show results:** files, and live layers of a formula or of terrain (`live.rs`); vector layers for lines and polygons.
- **GDAL 3.13.4** has a viewshed (`GDALViewshedGenerate` in `alg/gdal_alg.h`): an observer height, a target height, a largest distance,
  the curvature of the earth with refraction, and as output either seen and unseen or how high a thing must be to be seen there
  (`GVOT_MIN_TARGET_HEIGHT_FROM_GROUND`). It reads the heights line by line and works on GDAL's pool of threads (`repair_threads` in
  `build.rs` already mends that pool for forked processes). Also `GDALIsLineOfSightVisible`. It has no hydrology.
- **Timed here** (2026-12-21, synthetic hills in memory, VS Code, Docker and Logi Options running, so rough): the viewshed of a whole
  raster of 1024 x 1024 in 40 ms, 2048 x 2048 in 130 ms, 4096 x 4096 in 490 ms; within 300 pixels of the observer 14 ms at any size.
  So it can follow the pointer on the level the map shows, a few times a second, and a click can work it out at full detail.
- **Bounds:** the tools that cannot work tile by tile hold at most about 1 to 1.3 GB (`MOST_PIECES` in `change.rs`, `MOST_PIXELS_READ` in
  `lineup.rs`).

### Decided by the user, 2026-12-21

- "Fill with water" may set the water above the spill height: it then spreads over the pass to all connected ground below the level, as in
  a bathtub, and says that real water would run out at the spill height.
- The curve of height, area and volume is only inside "Fill with water" (it stays "Out" as a tool of its own).
- "Water flow" takes a layer of any size at full detail in this phase: tiled methods, not a bound.
- Basins are made only for outlets that drain at least the stream threshold: land that runs off elsewhere (the slivers one pixel wide
  along the edge and beside no data) gets no basin (asked when planning part 4).
- "Where does water from here go?" runs on to where water leaves the layer; the stretches through hollows are dashed, and the first hollow
  deeper than "Pass over hollows less deep than:" is named, since water gathers there first (asked when planning part 5).
- Its path follows the pointer once the layer's flow is worked out, as the viewshed does, and a click fixes it; "What drains to here?"
  takes a click only (asked when planning part 5).

### Design, in five parts

Each part: the engine, the command line, Python, the window, and 3D (each tool that takes a point takes it on the surface too). Cancelling
and progress go through `job.rs`. Heights in feet or degrees are handled as `terrain` does.

**1. Fill with water.** The tool "Fill with water" in "Analyse": a click in a hollow. The engine raises the water from the click, the lowest
ground at its shore first (a priority queue), until it would run out: that is the height at which the hollow spills over, and where. It gives
the deepest point, and at a level ("Water at:", from the bottom up, at first the spill height, and higher as a bathtub) the area, the volume,
the greatest and the mean depth, with a chart below the map of the area and the volume under each level. The water is drawn on the map as a depth in blues, and in 3D as a flat, half see-through surface at its level. "Make a file" writes
the depth. It says that it is the water a hollow holds, not a flood: no rain, no flow, no time. `geotiffy water <file> --at <x,y> [--level]`
(JSON as the other commands), `Raster.water(at=..., level=...)` in Python. Bound: the water covers at most a set number of cells, over which
it is worked out on a coarser level and says so.

**2. What can be seen.** The tool "Viewshed" in "Analyse": "Eye height:" (1.6 m at first), "Target height:" (0 m), "As far as:" (a distance, or
the whole layer), "Show:" seen and unseen, or how high a thing must be to be seen. While the tool is open, what can be seen follows the pointer,
worked out on the level the map shows (the newest place once the one before is done); a click fixes the eye and works it out at full detail.
Seen and unseen are drawn over the map and draped in 3D, with the eye marked. "Make a file". The profile along a line gains "Line of sight":
the line from an eye over the first corner to the last, and where the ground hides it. `geotiffy viewshed`, `Raster.viewshed(...)`.

**3. Water flow: filled, directions, drained area.** The tool "Water flow" in "Analyse", from a heights layer of any size, at full detail:
the heights with their hollows filled, the direction of flow (D8: to the steepest of the eight neighbours), and the area that drains through
each cell (in square metres), each as a file. Our own code, tiled, from the published methods (not from RichDEM's code): Priority-Flood
(Barnes, Lehman and Mulla, 2014, [arXiv 1511.04463](https://arxiv.org/abs/1511.04463)) over tiles, which pass only their edges to each other
(Barnes, 2016, Computers & Geosciences 96, [arXiv 1606.06204](https://arxiv.org/abs/1606.06204)), and the drained area over tiles in the same
way (Barnes, 2017, Environmental Modelling & Software 92, [arXiv 1608.04431](https://arxiv.org/abs/1608.04431); it is for flow to one
neighbour, as D8 is, and leaves out D-infinity). Tiles not in use wait in files of the job's scratch folder, so memory stays bounded. To settle
from the papers before building: flat ground across tiles (routed towards the lower edge and away from the higher one, as in Barnes, Lehman
and Mulla's companion paper of 2014; filling with a tiny rise in Float64 is the fallback). No data counts as an outlet, as the edge does.
`geotiffy flow`, Python. Checked against a version that works on the whole layer at once, on layers small enough for it, and on tiles of
odd sizes.

Settled from the papers (2026-12-21, their HTML on arXiv; the PDFs could not be read): none of the three leads level ground across tiles.
Barnes (2016) fills only, and says that a rise of ε "requires more complex methods"; Barnes (2017) takes the directions as given and
chooses the way towards lower ground alone "for computational efficiency". So, our own: after filling, each tile's pieces of level ground
that reach its edge form a graph with those of the tiles beside; a piece that drains within its tile, or straight into a lower cell of
the next, counts 0, and each other piece counts one more than the neighbour piece nearest to lower ground. Within each tile, water then
runs towards lower ground (or out of the tile into that nearer piece) and away from higher, the first counting twice, as Barnes, Lehman
and Mulla (2014) do; neither ever runs in a circle. Over level ground that crosses tiles the ways are valid but can be longer than the
shortest, at most about twice (tested). Directions are written as ESRI's D8 codes (1 east, 2 south-east, ... 128 north-east), 0 where
water leaves the layer, 255 without data.

**4. Streams and basins.** From part 3: streams, where the drained area is at least "Streams drain at least:" (hectares), as lines with their
order (Strahler, 1957), followed across tiles; basins, each the land that drains to one outlet, as a raster and as polygons (`polygonize.rs`).
`geotiffy flow --streams --basins`, Python.

Planned in detail (2026-12-21, from the code of part 3):
- **Streams:** each stretch between two joins (a link) is one line, from the centre of its first cell to that of the cell it joins, so lines
  meet; with its order (`strahler`), the area it `drains` at its lower end and its `length` on the ground. In the pass of the drained area, each tile traces its
  stretches and keeps their points in the Store; what crosses its edge goes into a small graph of pieces, on which the orders are worked out
  for the whole layer; then the pieces are joined across edges and written. To GeoJSON, a Shapefile or a GeoPackage by the ending
  (`lines.rs`); not to DXF, which keeps no columns. More than 1 000 000 lines are refused unless more are allowed, as polygons are. The threshold at first is the area of about
  1000 cells, rounded to 1, 2 or 5 times a power of ten hectares; on a raster not in metres, hectares are 10 000 of its square units.
- **Basins:** each cell gets the number of the outlet its water leaves by (the edge of the layer or ground without data), worked out over
  tiles as the drained area is: each tile labels its cells by where their water leaves it, the labels are linked across edges, and a second
  pass writes the numbers (UInt32, 0 for no basin). Polygons from that raster with `polygonize.rs`.
- **Command line and Python:** `geotiffy flow ground.tif --streams streams.gpkg --stream-area 5 --basins basins.tif --basin-outlines
  basins.gpkg`; `raster.flow(streams=..., stream_area=..., basins=..., basin_outlines=...)`.
- **Window:** "Make:" in "Water flow" gains "Streams" (with "Streams drain at least:", coloured and thicker as the order rises), "Basins"
  (each its own colour) and "Basin outlines".

**5. Two plain questions at a click.** In "Water flow" too, without filling anything first: "Where does water from here go?" (the path
downhill to an outlet or a hollow, drawn as a line, with its length and drop) and "What drains to here?" (the watershed of the place, moved
onto the strongest stream within a few pixels, drawn as an outline with its area; "Make a file" writes the polygon). From part 3's
directions, worked out once for the layer and kept while it is unchanged; reading only the tiles the path or the watershed reaches.

Planned in detail (2026-12-21, from the code of parts 3 and 4):
- **The engine:** a `FlowField` of a heights band: part 3's passes write the directions, the area drained (Float32) and the depth that
  filling adds (Float32, mostly 0) into tiled files of a `geotiffy-flow-` scratch folder, removed with it. The window keeps one for the layer
  in use while its file is unchanged; Python keeps it in an object; the command line makes one for each run. From it:
  - `downhill(place)`: the cells from `place` along the directions to where water leaves the layer (its edge, or ground without data),
    read a tile at a time; the line through their centres, its length on the ground and its drop, and the stretches where it crosses ground
    that filling raised (water that gathers there runs on only once the hollow is full), with the first hollow deeper than "Pass over
    hollows less deep than:" (0.1 in the unit of the heights at first, as in "Fill with water"), worked out by `water.rs` from where the
    line enters it.
  - `drains_to(place, snap)`: first moved to the cell that drains most within `snap` pixels (0 for none), then every cell whose water
    passes through it, labelled over tiles as part 4's basins are with that cell as the only outlet, and only on tiles that drain into
    its tile; as a mask, an outline (`polygonize.rs`, corners joined) and its area.
- **Command line:** `geotiffy flow ground.tif --path-from X,Y --path path.gpkg` and `--drains-to X,Y [--snap PIXELS] --watershed
  watershed.gpkg` (with `--at-crs`, as `water` has), with the other files of `flow` or alone; JSON: length, drop, where it ends, the first
  hollow; the area, the place moved to, the area drained there. Python: `field = raster.flow_field(band)`, `field.downhill(at=...)`,
  `field.drains_to(at=..., snap=...)`, each result with `.write(path)`. Scripts give exact places, so `snap` is 0 there unless given.
- **Window:** "Water flow" starts with "Ask:": "Where does water from here go?", "What drains to here?" and "Make files" (what it does now).
  The first click on a layer works its flow out (with progress; seconds, or about a minute at 12000 x 12000 pixels); later clicks take a
  moment. The path is drawn as a line, the stretches through hollows dashed, with its length, drop and end in the panel "Analyse" (changed while building: beside the question, as the viewshed's numbers are); the
  watershed as an outline with its area, moved onto the strongest stream within about 10 points of the window. "Make a file" writes the
  line or the polygon (GeoPackage), which becomes a layer. In 3D, the click is taken on the surface and both are drawn over it.
- **Bounds:** the scratch files take about 9 bytes a pixel (some 1.3 GB at 12000 x 12000), only one layer's at a time; a path is at most
  the cells of the layer, without a loop since D8 has none.

### What can go wrong (each gets a test)

- A click on no data or outside the layer; a hollow open to the edge or to no data (it spills there at once); flat ground; a hollow larger than
  the bound; a level above the spill height, and one above the whole layer.
- Heights in feet, in degrees, with a mask, with holes; a heights layer that is a live layer; one changed by an edit while a result is shown.
- An eye outside the layer, or over no data; a distance of 0; a target height that no place reaches.
- Ground with no slope anywhere; a hollow or a flat that spans many tiles; a stream that runs along a tile's edge; tiles of one row or
  column; a stream threshold larger than the layer; basins that touch only at a corner; a full disk while tiles wait in files.
- Cancelling each tool; Python in a forked process while GDAL's pool works (the viewshed).

## Planning: 3D

Drafted 2026-12-20 from reading the code; the open decisions are the user's. Phase 1 of "Up next". It builds on the trial
([results](#done-the-3d-trial)) and on what [Later: 3D](#later-3d) found.

### What the code has today

- **The trial:** the engine's camera, tiles in sight, heights of a tile and picking (`crates/core/src/scene.rs`); the renderer and the view
  (`app/scene3d/`), offered only while `GEOTIFFY_3D` is set. The button "3D" on the map's toolbar shows the top layer as heights, with only that
  layer's own picture draped over them, skirts at every tile's sides (the dark teeth at the edges come from them), a grey sky, and "× heights".
- **What is draped can come free:** the reader's threads draw each layer's tiles, vector layers included (`features.draw` for each tile in
  `app/reader.rs`), so every layer but basemaps already has a picture for each tile of the 3D view. Basemaps are web tiles that the 2D map bends into
  place as meshes (`app/basemaps.rs`); for the 3D view they are drawn into the map's tiles, as `geotiffy picture --basemap` does
  (`Basemap::draw` in `map_picture.rs`).
- **Heights of features:** `Features` keeps a height for each corner, NaN without one. TINs and polyhedral surfaces are read as polygons, one for
  each triangle or face (`add_shape` in `features.rs`), and drawn flat. KML keeps heights only with `altitudeMode` "absolute"; "relativeToGround"
  loses them (`finish_shape` in `markup/kml.rs`).
- **Tools at a place** go through `View::to_map`: values at a click, "Measure length", "Measure area", the rectangle of "Export", the brush of
  "Edit" and the line of "Compare".

### Decided by the user, 2026-12-20

- Tools on the surface: values at a click, "Measure length" and "Measure area". The rectangle of "Export", the brush of "Edit" and the line of
  "Compare" switch the map back to 2D.
- Polygons can be raised from the ground by a column or a fixed height (walls and a roof), as a third choice of "In 3D:".
- Pictures of the 3D view outside the window come with print, in the phase "Maps for print"; in this phase, "Save picture" in the window.
- The Mac check (Metal) runs once, before the phase is called done: each part merges into `main` after Windows and Linux, and the user runs
  `view3d-macos.sh` and the hand checks once all three parts are in.

### The check on the Mac of all three parts

2026-12-21, Apple M4 Pro, macOS 26.7.3, `main` at 2e6a0f4:
- **The tests:** the 3D ones (`-E 'test(scene)'`) all pass, drawn on the Apple M4 Pro (Metal). The whole suite: 1104 of 1105 pass. The one that
  fails, `live::a_source_on_other_pixels_is_brought_onto_those_of_the_first_as_gdalwarp_does` (`crates/core/tests/live.rs:178`), is not
  3D and fails each time on the Mac (3 of 3, also alone): at pixel 0, 0, which `gdalwarp` leaves uncovered, the live layer gives 0 in place of
  none. It passes on Windows and Linux. For the Windows session: find why, on its own branch.
- **The real window** (`view3d-macos.sh`, now with the steps of parts 1 to 3, the lifted file opened through the system's dialog): no crash, an
  empty log, sharp text. Seen: "Heights from:", "× heights" and "Light" beside "3D", on a second row, and on a third in the small window; the
  compass at the bottom right, turned with the view, and north up after a click on it; the light off and on; the values of a click and its
  mark on the ground; a line of three corners measured over the hills, 8624.79 m; the features of `make_lifted.py` above the ground in orange
  with their labels (the hall, the ridge, the two tops), and flat on the 2D map. No teeth below the edges any more, and no stray pixel of sky
  seen.
- **Frame times** (`frame_times`, Task Manager TMOG at about 30% of a core and WindowServer at 25% running): the hills, a frame 2.0 and 2.4 ms,
  drawing 2.6 and 4.2 ms, 135 tiles kept; the large file made on the Mac as for the trial, 2.9 and 9.1 ms, 4.5 and 7.9 ms, 553 tiles kept.
  A little slower than the trial's (1.7 and 2.5 ms medians), with every layer draped and lit, and within a frame at 60 per second.
- **By hand, by the user (2026-12-21):** a drag, a right-drag, the wheel, two fingers and a pinch on the trackpad; the list "Heights from:";
  "Save picture" in 3D; a project saved in 3D opening in 3D: all as expected. The Mac check passes.

### Design, in three parts

**1. The 3D view in its place.**
- The button "3D" is always on the map's toolbar; `GEOTIFFY_3D` goes. Beside it, while the view is in 3D: "Heights from:" (any raster or live layer,
  hidden ones too, as "Shade with:" allows; at first the top layer of one band, else the top raster's first band), "× heights", and "Light".
- Every visible layer is draped in its order and with its opacity, as on the 2D map: rasters, live layers, vector layers on the ground and
  basemaps. On the card, each tile's surface is drawn once for each layer over the same depth, so a change of one layer's style draws only that
  layer again.
- "Light" (on at first) lights the surface with the light of a relief (`Light` in the engine), from the slope of the heights, so an orthophoto
  draped over it shows its shape.
- The edges: cells without a height are left out, and skirts stand only at seams between tiles where both sides have heights. That ends the teeth.
- A compass at a corner of the view shows north; a click on it turns north up.
- "Save picture" in the menu "File" saves the 3D view when it is shown. Projects (version 5) keep whether the view is in 3D, the camera, the
  heights layer, "× heights" and "Light".

**2. Tools on the surface.** A ray from the pointer onto the heights gives the place, in place of `View::to_map`, which becomes an answer that can
be "nothing there" (the sky). Values at a click, "Measure length" and "Measure area" take their places from it, and their lines and outlines are
drawn over the surface; the results are those of the 2D map for the same places. The rectangle of "Export", the brush of "Edit" and the line of
"Compare" switch the map back to 2D when chosen.

**3. Vectors at their heights.**
- In the panel "Style" of a vector layer, "In 3D:": "At their heights" (at first, when the layer has heights), "On the ground" (draped with the
  picture, as now), or, for polygons, "Raised by:" a column or a fixed height, with walls from the ground and a roof. Features without heights
  lie on the ground under the first choice. Style files and projects keep the choice.
- Points as their 2D symbol, facing the camera; lines widened on the card (wgpu draws lines one pixel wide); polygons filled, triangulated by
  ear clipping of our own (georust's earcut has `unsafe` code with open issues, and files are untrusted); TIN triangles and the faces of
  polyhedral surfaces as surfaces, lit as the ground is. All raised by "× heights" from the same base as the ground.
- KML: "relativeToGround" keeps its heights, above the ground in 3D; elsewhere they count as no height, as now.
- Labels of features at their heights are written at their place on the screen, hidden when the ground is in front. A click names the
  feature under the pointer, as in 2D.
- Bounds: the corners sent to the card are counted against a limit, and a layer over it says so instead of failing.

Each part is merged into `main` once tested on Windows and Linux and seen in the real window (`check-window`'s `view3d.ps1` and
`view3d-wsl.sh`, extended).

### For a 3D view later

This is the 3D view. What it leaves for later phases: a 2D and a 3D view side by side ("The map, arranged"); 3D in print layouts, and
pictures of the 3D view from the command line and Python, which need the renderer moved out of the app into a crate they share ("Maps for print"); point
clouds and meshes (after the release).

### What can go wrong (each gets a test)

- A heights layer with holes, in degrees, far from its origin, or removed or hidden while in 3D.
- A vector layer in another coordinate system; features with heights at some corners only; a polygon that crosses itself, has no area or
  repeats corners (ear clipping must end, and leave it out rather than fail).
- More corners than the card takes; a layer restyled while its tiles are on the card; the window resized; the graphics device lost.
- A project of version 4 opens as before; one of version 5 whose heights layer is missing opens in 2D and says why.

## Planning: what changed between two surveys

Drafted 2026-12-20 from reading the code; the open decisions below are the user's. Phase 1 of "Up next". Both pieces it needs are built: live
layers and vector layers on the map.

### What the code has today

- **Volume against another surface:** the tool "Volume" in the panel "Analyse", with "Base: Another layer", gives the volume above and below
  inside outlines (`Base::Raster` in `crates/core/src/volumes.rs`, `app/summing.rs`), and `geotiffy volume`. There are only totals for each outline,
  no areas of their own and no threshold.
- **Onto one grid:** `sheets.rs` brings files onto the grid of a result for "Calculate" and `calculate`. No command can take its grid from another
  file (`--like`).
- **Across rasters:** the calculator has `min` and `max` of any number of values (`formula.rs`), but no mean, median, standard deviation or count.
- **Areas:** `patches.rs` only counts and removes patches; nothing turns pixels into polygons. `lines.rs` writes lines as GeoJSON, Shapefile,
  GeoPackage and DXF.
- **Live layers** (`live.rs`) compute a formula over layers while they are drawn, follow unsaved edits, and become a file with "Make a file".
- **"Compare"** (in "Analyse", and `compare`) says whether two files hold the same; swipe shows two layers side by side.

### Design, in four parts

1. **Onto one grid, and statistics across layers.** `--like <file>` for the commands that write rasters (`calculate`, `convert`): the grid, place
   and coordinate system of that file. The calculator gets `mean`, `median`, `sum`, `stdev` (standard deviation), `range` and `count` (the values
   with data) of any number of values, so that "statistics across several rasters" is one formula, in the window, the command line and Python. Small.
   **Done** (merged from `surveys-1-grid-and-statistics`): the functions in `formula.rs` (at most 1000 values; those without data are left out);
   `Like` in `convert.rs`, through `sheets::arrange` (a fixed grid, `Grid::overlap_of`) and `task.rs` (`common_grid`, `plan_on`: a result with
   `like` covers all of that grid). Every command with `--pixel-size` takes `--like`, but `contours`, which refuses it. Window: "Grid:" in
   "Export" and "Analyse" (`app/making/form.rs`), the layer's file read in the job threads (`making.rs`, `like_of`). Python: `like=` a raster or a
   path (`_options.py`, `options.rs`). Tests in `formula.rs`, `crates/core/tests/{computing,exporting,joining}.rs`, `app/tests/exporting.rs`,
   `test_tools.py`, `command_line.rs`. Checked in the real window on Windows and in WSL; the suite passes on Windows and in the el9 container.
2. **Raster to polygons.** The tool "Polygons" in "Analyse", and `geotiffy polygons`: the pixels of one value that touch become a polygon with
   that value, written as GeoJSON, Shapefile or GeoPackage (as contours are), and shown as a layer. Read by rows, never the whole raster; a limit
   on the number of polygons, said before writing, since a noisy raster makes millions. With GDAL's polygonize if it reads by rows (to check in its
   source at 3.13.4), else our own. Small patches can be left out ("Leave out areas smaller than").
   **How (2026-12-20):** GDAL 3.13.4's `GDALPolygonize` reads one row at a time in both of its passes (`alg/polygonize.cpp`), so it is used.
   One pass over the planned values (`values_of`, as contours: area, outline, coordinate system and pixel size, new pixels by `nearest`
   unless chosen) refuses fractions ("only whole numbers form areas"), counts the polygons exactly (row by row, memory of one row), and writes
   them as 32-bit whole numbers to a scratch GeoTIFF in the unfinished folder. More than `most` polygons (1 million unless raised) is refused
   then, before anything is drawn. GDAL draws them into a scratch GeoPackage, from which they are copied into the result, with the value in
   `DN` (as `gdal_polygonize` names it), leaving out those smaller than a number of pixels, and converted to degrees for GeoJSON. Written:
   GeoJSON, Shapefile, GeoPackage (no DXF). **Done** (merged from `surveys-2-polygons`): `crates/core/src/polygonize.rs` (`write_polygons`,
   `preview_polygons`, `Polygonize`, `Polygonized`; the counter has its own tests), the writer in `lines.rs` (`write_areas`), `geotiffy polygons`
   (`compute.rs` of the program), the tool "Polygons" in "Analyse" (`app/computing.rs` `show_polygons`, `Recipe::Polygons`), `raster.polygons`
   in Python. Tests: `crates/core/tests/polygons.rs` (the count made before equals what GDAL draws, with and without corners),
   `command_line.rs`, `app/tests/analysing.rs`, `test_tools.py`. Checked in the real window on Windows and in WSL; the suite passes on Windows
   and in the el9 container.
3. **Line up.** For repeated flights. Our own matcher (GDAL's point matching is ruled out, see `docs/arcgis-features.md`): it finds the shift
   between two surfaces that makes their slopes agree best, in samples spread over the overlap, to a tenth of a pixel. "Line up" writes a copy
   whose origin is moved, so no pixel is resampled and the source is not touched. With "Unchanged ground:" (outlines), the median height
   difference there is taken off the copy's heights too. In the window (in "Analyse", "Line up with:"), `geotiffy
   lineup` and Python. The change map uses the same matcher to warn when the surveys look shifted. No new dependency.
   **How (2026-12-20):** `crates/core/src/lineup.rs`. The other surface is read onto the pixels of the one to move (`values_together`), in
   samples spread over their overlap (at most 8 by 8, a budget of pixels read). In each sample, the slopes of both (central differences) are
   compared at whole-pixel shifts, coarse to fine (blocks averaged, so that the search at each level is a few pixels: far shifts cost no more),
   then refined below a pixel by least squares on the slopes (Gauss-Newton, the other's slopes interpolated by cubic convolution). A sample
   without relief in two directions, or whose slopes still differ much (changed ground), is dropped; the shift is the mean of those within half
   a pixel of the median, and at least 3 must agree. "Farthest" is the largest shift looked for (unless given, a 32nd of the overlap's shorter
   side, at most 64 pixels; at most 256). The copy holds the band, with its pixels as they are and the origin moved (`Plan` moved by a part of
   a pixel). With unchanged ground, the moved copy is written aside first, the median of its heights minus the other's inside the outlines
   (`Within`) is taken off (formula `a - offset`), and the result is written from that. Tests: synthetic ground of mounds sampled on grids
   offset by parts of a pixel (`test-files`).
   **Done:** the engine (`lineup.rs`, `Raster::find_shift`, `line_up`; tests in `lineup.rs` and
   `crates/core/tests/lineup.rs`), `geotiffy lineup` (`crates/geotiffy/src/lineup.rs`; the storage options became `Storing` in `convert.rs`),
   and Python (`raster.find_shift`, `raster.line_up`). On the Aukerman DSM moved by parts of a pixel it finds the shift to 0.05 pixels.
   The tool "Line up" in "Analyse" (`analysing.rs`, `computing.rs::show_lineup`, `summing.rs::show_lining_up` for "Line up with:" and
   "Unchanged ground:", the recipe in `making.rs`): its preview finds the shift, so it shows before a file is chosen, and the message after
   writing says how far it moved and how much the heights changed (the sentences of the command line). Test in `app/tests/analysing.rs`.
   The docs, and a step in `check-window` (`lineup.png`; the smooth sample hills have too little relief against "roots", which it says).
   Checked in the real window on Windows and in WSL; the suites pass on Windows and in the el9 container, with Python. Merged 2026-12-20.
4. **The change map.** The tool "Cut and fill" in "Analyse": "Before:" and "After:" (two layers), "Ignore changes smaller than:" (0 at first).
   - On the map: a live layer "after minus before", in a diverging ramp: cut (lowered) red, fill (raised) blue, the ignored changes see-through.
     It follows edits of either surface, and "Make a file" keeps it.
   - "Number the areas": the cut and fill that touch become numbered areas (with part 2), a vector layer on top with the number at each, and a
     table in "Results": number, cut or fill, area, volume, deepest or highest change. A click on a row goes to that area. Saved as CSV, and the
     areas as a vector file.
   - Totals: cut, fill, net, and always the volume left out, by the threshold and by areas left out as too small.
   - A warning when the matcher finds a shift of more than a fifth of a pixel: "The surveys look shifted by 0.4 m east: slopes then show as false
     change. Line up first."
   - `geotiffy change before.tif after.tif --ignore-below 0.05 [--areas areas.gpkg] [--json]` and Python (`after.change(before, ...)`).
   - **3D:** the change map is a raster layer like any, so the 3D view drapes it over the "after" surface with no work of its own; the numbered
     areas are a vector layer, which the 3D phase draws on the surface.
   **How (2026-12-20):** `crates/core/src/change.rs`. `Raster::change` reads both on the pixels of "after" (`Within`, no outlines) and sums
   cut and fill beyond the threshold, the volume and area of the changes ignored, and the area without data. The amounts are positive, and
   whether it is cut or fill is said apart. `write_change_areas` does the same in one pass, and labels the pixels of cut and of fill that
   touch (4 neighbours, as GDAL draws them) with a union of groups row by row, which sums each area's pixels, ground, volume, largest change
   and bounds as it goes; it also writes the classes (-1, 1) to a file aside, which GDAL draws (`polygonize.rs`). Each drawn polygon is
   matched to its group by its first pixel (the top left corner of its outer ring), so no area is read twice. Areas are numbered by volume,
   largest first; those of fewer than `smallest` pixels are not numbered, and their volume is said apart. Columns of the file: `number`,
   `change` (`cut` or `fill`), `area`, `volume`, `largest`. Totals count all changes beyond the threshold, also in areas too small to number.
   Steps: engine, `geotiffy change`, Python, the window (live layer, table in "Results", areas layer, the warning when shifted).
   **Built so far (branch `surveys-4-change`):** the engine (`Raster::cut_and_fill`, `write_change_areas`; tests in
   `crates/core/tests/change.rs`), `geotiffy change` (`crates/geotiffy/src/change.rs`, which warns on stderr when `find_shift` finds more
   than 0.2 pixels; test in `command_line.rs`), and Python (`Raster.cut_and_fill`, `Raster.change_areas`; test in `test_tools.py`). Writing
   polygons now reports progress up to 1, which it never did. The window (2026-12-20): the tool "Cut and fill" in "Analyse"
   (`summing.rs::show_cut_and_fill`, `Surveys`; "Number the areas" in `computing.rs::show_change_areas`, `Recipe::ChangeAreas` and
   `Made::Areas` in `making.rs`). "Measure" looks for a shift first, then sums; "Results" shows the totals, the warning when shifted, and
   "Show the change on the map", a live layer of the later heights less the earlier ones in vik reversed (cut red, fill blue), its range
   plus or minus the largest change, the ignored changes see-through: the range is known only once measured, so the button is in "Results".
   "Write the areas" makes a file whose layer is coloured by `change` and labelled by `number` (`areas_look` in `mod.rs`, applied through
   `vector_looks_waiting`); "Results" lists the areas, and a click on a number shows it (`Action::ShowPlace`, which converts the bounds
   into the map's system). Files of areas name their layer `areas`. Test in `app/tests/analysing.rs`; a `check-window` step
   (`cut-and-fill.png`, `change.png`, `numbered.png`), checked on Windows. Docs: `## change` in `docs/command-line.md`, `docs/python.md`,
   the README and the CHANGELOG. "Make a file" in the "..." menu of the change layer keeps it, as for any live layer.

Each part ends with its tests, the README and `docs/command-line.md`, `check-window`, and a merge.

### Decided by the user, 2026-12-20

- **Lining up corrects heights too, from ground the user marks as unchanged.** The sideways shift is found automatically. The height offset comes
  only from outlines the user draws or chooses over ground that did not change (a road, a roof), since real cut or fill would skew an offset found
  over the whole overlap. The copy gets both.
- **"Ignore changes smaller than:" starts at 0:** nothing is ignored until the user raises it, and the volume left out is always shown.

## Done: the 3D trial

Planned with the user on 2026-12-20. Like the proof of the stack: it settles what the 3D phase rests on before that phase is designed, and builds only
what the phase keeps. Research behind it: [Later: 3D](#later-3d).

### What the code has today

- `values_at` in `crates/core/src/placed.rs` gives a band's values on a grid of any area, from the overview that suits it, between the four pixels
  around each point. The heights of a tile come from it, so they are not stepped.
- The 2D map divides itself into tiles by level (`Division` in `app/tiles.rs`), and threads in `app/reader.rs` draw each tile's picture with its
  style. The same pictures can lie over the surface.
- `View` in `app/view.rs` is a centre and a scale; `to_map` and `to_window` serve every tool at a place.
- The window draws with wgpu 30.0.2 (DirectX 12 on Windows). WARP, Windows' software renderer, is on this machine. The el9 image has no Mesa.

### Design

- **Core, no graphics card:** heights of a tile as a grid with a border of one sample (`values_at`, made public as `heights`); a camera that turns
  around a point on the ground (heading, tilt, distance) with its matrices in f64; which tiles at which level a view needs, coarser further away;
  and a ray from a point of the window onto the heights (picking). All of it tested without a window.
- **Window:** a 3D view in the place of the map. It draws into textures of its own (colour and depth) in the `prepare` step of a paint callback and
  shows the result as an image: one shared grid mesh, the heights of each tile in a texture, the tile's picture from the 2D map draped over it,
  skirts against cracks, heights exaggerated by a factor, and a sky in a gradient behind. Coordinates are relative to a centre near the camera.
- **Controls:** drag moves, as on the 2D map; the right button drags to turn and tilt; the wheel goes closer to the place under the pointer. A
  click gives the place and its height in the status bar.
- **Left out, for the 3D phase:** vectors at their heights, measuring and the brush in 3D, a 2D and a 3D view side by side, pictures of the 3D view,
  projects keeping the camera, Python, the trackpad.

### Decided by the user, 2026-12-20

- Merged into `main` when it passes. A "3D" button on the map shows only while the variable `GEOTIFFY_3D` is set, until the 3D phase gives the view
  its place.
- Mesa's software drivers go into the el9 image (`mesa-vulkan-drivers`, and EGL for OpenGL), so the Linux tests render as the Windows tests do on WARP.
  Only the test image changes, not the program. Which file is lavapipe's is checked there (`rpm -ql`).
- Our own matrices (about 200 lines), f64 for picking and f32 for the card, in place of glam.
- The Mac check (Metal) is done the next time the user is at the Mac: the trial finishes on Windows and Linux, and the Mac run must pass before the 3D
  phase is merged.

### What the trial must show (each a test or a check)

- The heights of a tile match GDAL's at the same points, within a tolerance written in the test; a ray finds a known height on a synthetic surface.
- A test renders the view on a software adapter (WARP on Windows, Mesa on Linux) and checks the picture: sky above, the surface below, a near hill
  hiding a far one, no sky between tiles.
- A UTM file far from its origin renders without jitter; a file in degrees gets its sides in metres.
- `check-window`: a new script turns the hills in the real window on DirectX 12 and WARP, with resizes, and in WSL; on the Mac by hand.
- The time of a frame at 1200 x 800 on the hills and on a large synthetic file with overviews, measured and written here.

### Results (merged 2026-12-20)

- **Built and tested:**
  - The engine (`crates/core/src/scene.rs`): matrices, the camera, the tiles in sight, heights of a tile (`PlacedRaster::heights`, against
    `GDALRasterInterpolateAtPoint`), picking.
  - The renderer (`app/scene3d/gpu.rs`, `scene.wgsl`, `show.wgsl`), tested on WARP: a near ridge hides a far tile, no sky between tiles of
    different heights, the frame follows its size.
  - The reader reads heights with a tile's picture when asked (`Wanted::heights`).
  - The view (`app/scene3d/mod.rs`): a "3D" button while `GEOTIFFY_3D` is set; coarser tiles stand in while finer ones load. Drags move, the right
    button turns and tilts, and the wheel goes towards the pointer. The keys do the same (arrows, + and -, Q and E to turn, Page Up and Page Down to
    tilt, Home). The status bar gives the height under the pointer, as it gives the place in 2D, on hover rather than on a click.
  - The app tests (`app/tests/scene3d.rs`) render the whole window through egui's renderer on WARP.
  - A surface 500 km from the origin of its map draws as the same surface near it; a map in degrees has its sides in metres.
  - `WGPU_ADAPTER_NAME` chooses the graphics adapter by a part of its name (WARP is "Microsoft Basic Render Driver"); a name that matches none
    ends the program with a message.
  - Each new test was seen to fail by breaking what it covers.
- **Seen in the real window** (`check-window/view3d.ps1`, DirectX 12 on the graphics card and on WARP): the hills, turned, tilted, nearer, moved by
  keys, smaller and larger windows, back to 2D. A synthetic drag does not reach the 3D view there, since Windows says at once that the mouse has
  left the window; the tests cover the drag.
- **Frame times** (2026-12-20, the ignored test `frame_times`, optimised build, 1200 x 800, 60 frames turning and coming nearer, AMD Radeon 880M,
  with VS Code, Docker Desktop, Discord, iCloud, Tailscale and Logitech's agent running, CPU at 4% before): median and 90th percentile.

  | File | A frame of the interface | Drawing it, with reading it back | Tiles kept |
  |---|---|---|---|
  | hills, 2200 x 1500, no overviews | 1.8 and 1.9 ms | 3.1 and 4.4 ms | 135 |
  | 16384 x 16384, float32, overviews 2 to 64 | 2.2 and 4.1 ms | 4.5 and 7.6 ms | 254 |

  Both are well within a frame at 60 per second. The reading back is the test's, not the window's.
- **Found on the way:** the tests start only DirectX 12 on Windows, as the window does. Starting the other graphics systems crashes inside a driver on
  this machine, as it did in the window before `choose_graphics`. A button pressed through the accessibility interface keeps the keys until a click
  on the map, in 2D as in 3D.
- **Linux:** the el9 image has Mesa's lavapipe (Vulkan) and llvmpipe (EGL); every test passes there, the 3D ones drawing on lavapipe. In WSL,
  `check-window/view3d-wsl.sh` turns the hills with real input through XTest: turned, tilted, dragged, nearer by the wheel towards the pointer, the
  height under it in the status bar, and back to 2D.
- **Found for the 3D phase:** small dark teeth hang below the surface where it ends inside a cell (the raster's edge, the hole) at a seam between
  tiles: the skirt under the seam shows there, since no skirt stands in front of it. The phase has to give the edges of the surface their own
  treatment.
- **Found on the way, fixed on `main`:** a test of GeoPackage rasters failed 8 times in 9 on Linux, where it clicked "Save" while the panel "Style"
  was still growing. It now waits for the panel.
- **The check on the Mac (Metal), 2026-12-20,** Apple M4 Pro, macOS 26.7.3, `main` at 7afd2e0:
  - The tests: `cargo nextest run --release --locked -p geotiffy -p geotiffy-core --no-capture -E 'test(scene)'`, 23 of 23 pass, each
    "drawn with" the Apple M4 Pro on Metal.
  - The real window, by the new `check-window/view3d-macos.sh` (Accessibility, a real click on the map, keys by System Events): no crash,
    an empty log, sharp text on the Retina screen. Seen: the hills tilted under a grey sky as on Windows; turned by Q, with "height" in the
    status bar; tilted by Page Up, the sky lighter towards the top; nearer by +; further north by the arrow up; back by Home; in a window of
    900 x 600 points and in a larger one (capped by the screen at 1356 x 862), the view filling it each time; the 2D map again after "3D".
    The small dark teeth below the edge of the surface (found on Windows, above) show here too.
  - Frame times (the ignored test `frame_times`, as on Windows; Task Manager TMOG at about 40% of a core and WindowServer at 24% were
    running): the hills, a frame 1.7 and 1.9 ms, drawing with reading back 1.9 and 3.0 ms, 135 tiles kept. A large file made on the Mac
    (16384 x 16384 float32, 1 m pixels, tiled 512, DEFLATE, overviews 2 to 64; not the same file as on Windows): 2.5 and 7.6 ms, 3.8 and
    7.5 ms, 553 tiles kept. Both within a frame at 60 per second.
  - **By hand, by the user:** a drag on the map (the surface follows the pointer), a right-drag (turns and tilts), the wheel (nearer, towards
    the pointer), and on the trackpad two fingers (nearer) and a pinch (zoom): all five as expected. The Mac check passes.

## Done: planning up to the release

Asked by the user on 2026-12-20: assess everything in the plan, given what must come before the next release. Done on `main`, as it changed only this
file and the feature list.

- **The raster features marked "Later"**: 39 rows, each given to the phase that first needs it, or to one of six new phases
  ([the list](docs/qgis-raster-features.md#where-the-features-marked-later-go)). Contour lines as a style is built; blending modes are covered by
  "Shade with" (the user, 2026-12-20).
- **3D**: how it is drawn, picked and tested, and what the trial must show ([below](#later-3d)).
- **Vector shapes**: GDAL here has no GEOS; georust's `geo` for the hard operations, our own for the small ones, GEOS kept out (the user, 2026-12-20)
  ([below](#later-vector-layers-editing-and-analysis)).
- **Decided by the user, 2026-12-20**: the order in "Up next"; the asynchronous SDK after the release, with an assessment of where the engine
  would gain from working asynchronously; performance improvements as phases throughout.

### The review before 0.2.0: what it found

Read in eight areas on 2026-12-28, at commit 7c8cb6f. All of it is corrected, tested and merged (branch `review-fixes`, a commit for each group).

**Window**, **Units and heights**, **Saving**, **Vector tools**, **Map, projects, printing, 3D**, **Raster tools**, **Commands, Python and documents** and **Reading files**:
what each correction does is in its commit, and what users notice is in the changelog.

- **Checked on 2026-12-28:** on Windows all 2033 Rust tests and 281 Python tests pass, in the el9 container 2029 and 293. `clip`, `dissolve` and `around` are as
  fast as before, within 5%. The real window works on Windows and in WSL (Wayland and X11).
- **Not tested:** that the previews of pages are not known by an address, and an MBTiles file whose view never ends was not run on the old code, where it hangs.
- **A second reading, of the corrections (2026-12-30):** three fresh reviewers found 21 faults, most of them reproduced, and nearly all are corrected, most with a test
  each, and merged. All 2047 Rust tests and 281 Python tests pass on Windows, 2043 and 293 in the el9 container. The worst: volumes were wrong after `calculate` or `around` onto another grid, GeoJSON lost the heights of shapes beyond the 180th
  meridian, and a hole could land on the wrong side of the world. **Left as they are, all from before or rare:**
  - A polygon around a pole, from a polar projection into GeoJSON, becomes a flat ring without a message. It needs an edge along the meridian to the pole.
  - Live layers that read each other in more than 1000 ways, or more than 16 deep, can be made in the window, and only saving the project refuses them.
  - A file of two bands of heights in feet that name no unit still counts in metres after `convert --crs` onto a grid in metres. One band is right.
  - Swapping the names of two columns of a GeoPackage in one edit is refused when saved. Whole numbers beyond 2^53 in a GeoJSON are read as numbers.
- **The scripts of `check-window`** fail with an exit code now when a step fails. `press-buttons.ps1` had stopped halfway without one: it typed 30, which is feet
  since the units of the United States, and less than a pixel.

- For the release itself: the README still says "the first release" and names files with 0.1.0.

### Next: on the user's Mac, and then the release

Everything is merged into `main` and pushed, and no other branch holds unfinished work. A fresh clone of 87e229c built and passed
all tests on Windows (2026-12-30). What came after it only changed files that were there already, and passed in the working folder.

**On the Mac: done on 2026-12-30** (Apple M4 Pro, macOS 26.7.3, branches `fix-zbus-advisories` and `mac-check`)

- **Tests:** all 2046 Rust tests and 293 Python tests pass there (2 Python tests are skipped), clippy, ruff and mypy are clean.
- **Found and corrected:**
  - Drawing in 3D in a forked Python process, which was untested on macOS: of several forks that drew at once, all but the last lost their graphics device,
    and one was ended by the system. They are refused now, with the way out ("spawn", which is what `multiprocessing` uses there by itself).
  - Hints in "Table", "Edit" and "Layouts" named Ctrl on macOS too. They name the keys of the system.
  - RUSTSEC-2026-0740 and RUSTSEC-2026-0741, published on 2026-12-29, in `zbus` and `zvariant`: only the program for Linux has them. In `Cargo.lock`.
- **The real window:** the map, a layer of features, a project and the start page; quitting and the menu's keys (12 of 12); the 3D view; "Settings", whose units fit
  the region; the light theme; "Make a page to print" and "Measure stockpiles" with their files. New script: `jobs-macos.sh`.
- **Not tried:** the download of a height model or map tiles from the real servers. The Mac's firewall (Little Snitch) asks the user first. Its tests, against
  a server of their own, pass. By hand, when the user chooses: the trackpad on the 2D map.

What it was to check:

1. `cargo xtask fetch`, `cargo nextest run --release --locked`, then the Python tests as `CLAUDE.md` says. The parts that only run there: the region of the system
   (`region.rs`), which chooses the paper and the units at first, and the folder that downloaded height models go to.
2. The real window with the skill `check-window`, its part for macOS. In "Settings" in the menu "File", "Units:" fits the region of the Mac.
3. What fails is corrected on a branch, and noted here.
4. The branch `release/0.2.0`: the version in `Cargo.toml` and the lock, the changelog's "Unreleased", and the README's status and file names. Follow the skill
   `package-release`.

**The branch `release/0.2.0`** (2026-12-30, pushed, not merged yet): the version, the lock, the changelog, the README, `THIRD-PARTY.txt` (which named the old `zbus`)
and macOS among the labels of the Python package. On the Mac, all tests pass on it and a trial disk image opens and works.

**Back on the Windows machine, before the tag**

- **The release workflow, first:** started by hand on `release/0.2.0` at bf56bdc, [run 52838012535](https://github.com/WinuxNomacs/geotiffy/actions/runs/52838012535).
  It is the only check of signing, notarizing and the 3D tests of Python on GitHub's Mac, and it had not passed when the work moved to Windows: no tag before it does.
  Two runs before it (52808882994 and 52819812522) stayed in the queue without a machine and were cancelled: GitHub had a backlog in assigning machines on 2026-12-30,
  see githubstatus.com. **It failed on 2026-12-30,** with Windows and Linux passed, and on macOS all Rust tests, the signing and the notarizing:
  - macOS, Python: of two forks that each loaded the package themselves and drew in 3D, one lost its graphics device. The refusal of the Mac session only knew forks made after
    loading. Corrected and merged into `release/0.2.0`: the system is asked whether the process is a bare fork (`is_bare_fork` in `crates/scene/src/lib.rs`). All tests pass on
    Windows and Linux, and on GitHub's Mac in run 52877417224.
  - The installer's test on Windows hung until its limit of 30 minutes, where it took 80 seconds in December. The machine no longer answered: no log and no picture was kept, so the
    cause is not known, and may be GitHub's trouble of that day or ours. The test now has a limit for each step and says where it hung (`installer/test-installer.ps1`).
  - **[Run 52877417224](https://github.com/WinuxNomacs/geotiffy/actions/runs/52877417224) on 2026-12-31, at 09eb016:** Windows, Linux and macOS passed, and the installer's test hung again. The
    whole machine freezes: neither the limits in the script nor GitHub's limit of 15 minutes for the step ended it, and no log or picture was kept. The image of the build machine is that of
    2026-12-19, when the test passed. Of the installer only texts changed since. The window of 0.2.0, on the software renderer here, takes about 400 MB, goes idle and closes.
  - Found with it: a job that runs out of time counts as cancelled, not failed, so the files were put together without the installer's test, and a tag would have made its draft. The
    workflow now names the jobs that must have passed.
  - **The cause, found on 2026-12-31:** GitHub's own agent on its Windows machines (`provjobd`) opens each program that was just started. Windows Installer closes who holds a file that it
    replaces or removes, so it closed that agent (concluded from the trials, not seen itself), and the machine was lost without a log. Not a fault of Geotiffy or its installer: the packages of 2026-12-19 lose machines too, a machine that
    only opens the window or does nothing does not, and the images windows-2025 and windows-2022 are no better. Others found the same in December (roomler/roomler-ai issue 5355).
  - **Corrected in `installer/test-installer.ps1`:** it waits until nobody but Geotiffy has the program open, and forbids Windows Installer to close programs. The window is closed by itself, in the
    same way of Windows, before the upgrade. The test as it was lost 14 of 43 machines, the corrected one none of 20, with three rounds on each (run 52914619984). No longer tried in one go: the
    upgrade over an open window, which passed with these packages before.
  - Tried on the way: a 0.1.0 built by the workflow on 2026-12-19 is upgraded to 0.2.0 by its installer, for one user and for everyone.
  - **[Run 52915468080](https://github.com/WinuxNomacs/geotiffy/actions/runs/52915468080) on 2026-12-31, at 72c4467, passed entirely:** 2048 Rust and 281 Python tests on Windows, 2044 and 294 on Linux,
    2046 and 293 on macOS, the disk image notarized, and the installer's test. The packages were looked at: all seven are there with the right checksums, and those for Windows and Linux start and say 0.2.0.
  After a correction to the code, start it again with `gh workflow run release.yml --ref release/0.2.0`.
- Work on `release/0.2.0`, and merge it into `main` when what follows has passed. The date in the changelog is to be that of the tag.
- **Done on 2026-12-30: the Mac's changes are read and tested.** One correction: the update of `zbus` had also moved ten libraries for Windows back to older versions of
  `windows-sys` in `Cargo.lock`. They are as before, so the workflow has to run again on the corrected branch. With that, 2048 Rust and 281 Python tests pass on Windows,
  2044 and 294 in the el9 container (forks still draw in 3D there), and the real window works on Windows and in WSL (Wayland and X11).
- **Done on 2026-12-30: the rehearsal of the upgrade from 0.1.0, on Windows, without its installer.** The published 0.1.0 wrote 18 projects, with every kind of style, and the
  picture of each. 0.2.0 opens them all and draws the same pixels, in Python and on the command line, also after saving them again. Settings and a project from the window of
  0.1.0 open in that of 0.2.0 with the places of the panels, the recent files, the folders and an added service of map tiles as they were.
- Installing 0.2.0 over 0.1.0 was tried on GitHub's machines on 2026-12-31, with the installer of 0.1.0 built on 2026-12-19, not the published file.
- **Published on 2026-12-31:** the user gave the yes for the tag and for publishing. [Run 52979428198](https://github.com/WinuxNomacs/geotiffy/actions/runs/52979428198) passed. GitHub had no free Mac at first and gave up on that job after 15 minutes
  ("not acquired by Runner"), so it was started again alone (`gh run rerun <run> --failed`), which keeps the files of the others. All seven files have the right checksums and a proof of origin from the tag, and the package installs from PyPI.

Not in the repository, and only on the Windows machine: `data/kmz` (the user's own DJI missions, at real sites: never commit them) and `ignored/` (large samples).
No test needs them.

## Done: see it while you change it

Planned 2026-12-20 with the user, from reading the code. Built in seven parts, all merged on 2026-12-20.

**What it is:** the map follows while a style, a limit or a formula changes. Handles on a histogram, light from several sides, values between two
limits, layers that are computed and have no file, indices, an orthophoto shaded by a height layer, and contour lines as a style.

### What the code does today

- **Ranges:** two text fields for each channel (`show_range` in `app/styling.rs`). `quick_histogram` in `counting.rs` makes a histogram from samples,
  shown only in the panel "Chart".
- **Hiding:** `Finish.hidden` hides up to 100 typed values or ranges, as no data.
- **Light:** `Light` in `relief.rs` comes from one direction, on Horn's slopes, and the tests compare it with `gdaldem`. The style "Relief" and the
  shading of a ramp already compute slopes from heights while they draw.
- **Layers:** `LayerData` in `map.rs` is a raster, a missing file, a basemap or a vector file. Each thread that draws (`app/reader.rs`) opens the file
  of a layer for itself. A change of style keeps it open, and the tiles drawn before stay shown until the new ones come (`app/tiles.rs`), so a
  handle can be dragged without the map flickering.
- **Unsaved edits:** the map and the tools open the file of a layer with its edits through `LayerFile` (`app/files.rs`).
- **Projects** are version 3 since vector layers (`crates/core/src/project.rs`).

### Decided by the user, 2026-12-20

- Shading an orthophoto with a height layer, and contour lines as a style, are part of this phase.
- A live layer follows the unsaved edits of its sources as they are made.

### Design

- **Histogram to drag.** In "Style", under "Range:", the histogram of the band with a handle at each end of the range. Dragging one sets the range
  (the rule becomes "Typed") and the map follows. Three bands in colour have one histogram each. The limits of classes are handles too. The text
  fields stay, for exact numbers.
- **Light from several sides.** "Light:" gets "From one side" and "From several sides", the latter as GDAL's multidirectional shading (several
  directions, each weighted by the way the slope faces; the exact formula is read from GDAL's source before building). In the styles "Relief" and
  a ramp with shading, in "Terrain", in `terrain`, in style files and in Python. Checked against `gdaldem hillshade -multidirectional`.
- **Values between two limits.** In "Style", "Show only from ... to ...", with a second pair of handles on the same histogram. What lies outside is
  see-through. Below it: the area of what is shown, and for heights the volume above the lower limit and the room below the upper one, worked out
  by the engine of `volume` against a level, as a job. Kept in style files, projects, `picture --style` and Python.
- **Live layers.** A new kind of layer, `LayerData::Live`: a formula over layers of the map (as "Calculate") or the terrain of one (slope, aspect,
  hillshade, ruggedness, roughness, position, as "Terrain"), with a style.
  - The engine draws it tile by tile: it reads what the tile needs of each source, from the overview that suits the zoom, and with a border of one
    pixel for terrain. It never reads a whole raster. Zoomed out, slopes come from overviews and look gentler: the panel says so.
  - A formula is worked out on the pixels of its first source, as `calculate` does, so that a live layer and its file agree.
  - "Calculate" and "Terrain" in the panel "Analyse" get "Result: a file / a layer on the map". "Make a file" in the layer's menu computes it in full,
    with the same engine as `calculate` and `terrain`.
  - Its sources are layers of the map. One that is removed or whose file is missing leaves the live layer "missing", saying which. A live layer
    can be the source of another, but never of itself.
  - It follows the unsaved edits of its sources: an edit changes its version, and the tiles it touches are drawn again.
  - A click gives its value. Projects keep it, as version 4, which earlier versions refuse with a clear message. `picture` of a project and Python
    draw it, and Python makes one.
- **Indices.** Presets in "Calculate": NDVI, NDRE, NDWI, SAVI and EVI for multispectral images, VARI, ExG and GLI for ordinary photos in colour.
  The bands are found by their role (GDAL's colour interpretation, which knows near infrared), their wavelength or their name. When they cannot be,
  Geotiffy asks once which band is which, and keeps the answer with the layer, in the project and in its style file. The result is a file or a live
  layer, with a ramp that suits it.
- **Shading with a height layer.** "Shade with:" in "Style" of any raster, naming a height layer of the map. The light is that of relief, and works
  where the two overlap. It reads two files for each tile, as live layers do, so it comes after them.
- **Contour lines as a style.** On a raster of heights, lines at an interval that follows the zoom, or a fixed one, with every fifth heavier. Traced
  on what a tile reads plus a border, so that lines meet at the edges of tiles. The tracing of `contours.rs` is reused.

### Parts

1. Histogram to drag, light from several sides (done, merged)
2. Values between two limits, with area and volume (done, merged)
3. Live layers in the engine and the window: formula and terrain, "Make a file", following unsaved edits (done, merged)
4. Live layers in projects, `picture` and Python (done, merged)
5. Indices (done, merged)
6. Shading with a height layer (done, merged)
7. Contour lines as a style (done, merged)

### Part 3: how live layers are built (2026-12-20, from GDAL 3.13.4's source)

- **A live layer is a GDAL virtual raster (VRT) in memory** whose band is computed by a pixel function written in Rust and
  registered with GDAL (`GDALAddDerivedBandPixelFuncWithArgs`). So it is a `Raster` like any other: drawing, styles, histograms,
  clicks, statistics and every tool read it without knowing, and "Make a file" is `convert` of it. Drawing it opens it on each
  thread, as a file is. Read in `frmts/vrt/vrtderivedrasterband.cpp`: a derived band reads each source at the size asked for, so a
  source's overviews serve a map zoomed out.
- **Formula:** one source band for each band the formula names, all on the pixels of the first source (warped as `sheets.rs` does for
  `calculate`). The pixel function runs the same `Program` as `calculate`. Correction to the decision above: `calculate` itself works
  on the finest pixels of its files; "Make a file" of a live layer keeps the pixels of its first source, so the two agree.
- **Terrain:** GDAL refuses `<BufferRadius>` for pixel functions not in Python, and we do not patch it. So the band has nine sources,
  the heights shifted by one pixel each way: the function gets each pixel with its neighbours, also across the edge of a request.
  Where a source has nothing, beyond the edge or outside the place of a file, it gives the band's no data, which is NaN. It learns where the request
  begins (`xoff`, `yoff`) and the geotransform, but not how much the request is reduced. So the VRT names an `<Overview>` for each power
  of two, each a VRT of its own over that level of the source (its overview, or the source read reduced), shifted by one pixel of that
  level. The map reads in powers of two aligned to them (`placed.rs`), so each read is 1:1 at some level. Reads at other sizes go
  through one level at 1:1 and are resampled in Rust. All of this is checked in `live.rs`'s first test, which an update of GDAL runs.
  The processed datasets of GDAL (`vrtprocesseddataset.cpp`) know the spacing but read no border, so they do not serve.
- **Levels for formulas too,** read from the sources reduced, so that a live layer says it has overviews and the map never draws it
  from samples.
- **Built and tested** (`crates/core/src/live.rs`, `crates/core/tests/live.rs`): `Live::new(&Recipe, &[Named])` for formulas and the six
  kinds of terrain. Each source is first written as a VRT that names it with its mask and open options (warped VRTs keep no open
  options, `vrtwarped.cpp`); sources on other pixels are warped per level as `calculate` would choose (bilinear, or nearest for
  classes), from their overviews. Checked against `calculate`, `terrain` (also in degrees, where the latitude of each row counts) and
  `gdalwarp`, zoomed out against the heights read at that size, and parts read alone against the whole. Every piece broken on purpose
  was noticed. Terrain read at a size between two levels is read one to one from the finer level, each pixel taken from the nearest
  (so a slope is never worked out on heights GDAL has thinned); a formula read so is the sources read at that size, as GDAL does it.
- **The window, built and tested** (`app/files.rs`, `app/jobs.rs`, `app/mod.rs`, tests in `app/tests/live.rs`): a live layer is a raster
  layer (`RasterLayer::live` in `map.rs`, not a kind of its own as planned, so that every tool reads it without a change) whose
  `LayerFile` opens the live raster. "Calculate" and "Terrain" have "Result: A file / A layer on the map". Each frame, after all that can
  change a file, a live layer whose sources' files have a new version (an edit, an undo, a save, a reload) is worked out again; one whose
  source is gone is not shown and says which. Saving a source first closes the live layers that read it (GDAL closes a VRT's sources
  with it: `~GDALProxyPoolDataset`), and a tool reading a live layer keeps its sources from being replaced. "Export" is "Make a file" in
  its menu; editing it and keeping its style beside a file are refused, with the reason. Projects leave live layers out until part 4. A
  live layer can never read itself: its sources are layers that exist before it, and nothing changes them later (part 4 checks
  projects). Every piece the tests cover was broken once and noticed.
- **Results of part 3** (2026-12-20): Windows 960 Rust tests and 180 Python tests pass, Linux (el9) 957 and 186; clippy, fmt, deny and
  notices clean. In the real window (`live.ps1`), the slope of the hills is added as a live layer, a raised triangle of the hills makes
  it level (black) inside, "Undo" brings it back, and "Make a file" opens "Export" for it; the window closes with exit code 0. Seen there:
  one raised pixel cannot be seen zoomed out, and Horn's slope at a pixel leaves out its own height, so the script raises an outline.

### Part 4: live layers in projects, `picture` and Python

- **Decided by the user, 2026-12-20:** Python makes live layers both ways: `geotiffy.Layer` takes a formula or a terrain over other
  layers of its project (`geotiffy.Layer(terrain="slope", of=ground)`, `geotiffy.Layer(formula='"new@1" - "old@1"', of={"new": new,
  "old": ground})`), so a script makes the same projects as the window; and `geotiffy.live_formula` and `geotiffy.live_terrain` give a
  `Raster` whose values are worked out as they are read, without a file.
- **Projects, version 4:** a live layer is an entry with its style and `"live"`: the formula, or the terrain with its band and settings
  (the light as style files write it), and its sources as places in the list of layers, counted from 1, each with the name the formula
  calls it. Written as version 4 only when a project has a live layer; earlier versions refuse it as made by a later version. Reading
  refuses a source that is not a raster or a live layer, a place outside the list, and a live layer that reads itself, directly or
  through others.
- **Drawing** (`Project::draw`, so `geotiffy picture` and Python): live layers are made from their sources' files as they are on the
  disk, in the order that their sources need.
- **The window** opens such a project with each live layer worked out once its sources are open, and saves them.
- **Built (2026-12-20):** as above. A live layer whose source cannot be shown keeps its place as a missing layer that says from what it
  is worked out, and comes back when "Find the file" brings that source back. A live raster in Python keeps its sources' files open, as
  `open` does; one over `edit.view()` closes with the view, since on Windows the edits could not be saved while it read them. A live
  hillshade keeps the fractions that a file of shades rounds. Every test was seen to fail with the code it covers broken.

### Part 5: indices (design, 2026-12-20)

- **An index is a formula over the bands that play its parts** (blue, green, red, red edge, near infrared), made by the engine
  (`crates/core/src/indices.rs`), so a file and a live layer come from `calculate` and live formulas as they are:
  - NDVI (NIR - red) / (NIR + red); NDRE (NIR - red edge) / (NIR + red edge); NDWI (green - NIR) / (green + NIR), McFeeters' index of
    open water, since drone cameras have no SWIR for Gao's; SAVI 1.5 (NIR - red) / (NIR + red + 0.5); EVI 2.5 (NIR - red) /
    (NIR + 6 red - 7.5 blue + 1); VARI (green - red) / (green + red - blue); ExG (2 green - red - blue) / (red + green + blue), on
    chromatic coordinates as Woebbecke's, so that the brightness of a photo does not count; GLI (2 green - red - blue) / (2 green + red + blue).
  - SAVI and EVI need reflectance, from 0 to 1 (the others are ratios, the same for any scale). The scale and offset that a file gives are
    applied when it is read. "Reflectance is the value times" (1 unless typed, `--reflectance`, `reflectance=`) turns other values into it,
    and a band whose mean is above 1 with the factor 1 is refused by the command and Python, and warned of in the window.
- **Which band is which:** first what the user chose before (kept with the layer, below), then GDAL's colour interpretation (Red, Green,
  Blue, RedEdge, NIR, which GeoTIFF keeps in GDAL's metadata tag since GDAL 3.10), then the wavelength (`CENTRAL_WAVELENGTH_UM` in the
  domain `IMAGERY`, to the nearest of 0.49, 0.56, 0.665, 0.717 and 0.842 um, within the ranges of `gdal.h`), then the name of the band, or of a
  file of one band (words such as "red", "nir", "near infrared", "red edge", never band numbers, which differ between satellites).
- **The window:** "Calculate" gets "Index:" (a formula, or one of the eight). For an index, a row for each part it needs, with the band
  found or "Choose a band" among all bands of all layers, and the formula it makes in the field, which can still be changed by hand. A
  band chosen there is kept in the style of its layer, so it is not asked again, and style files and projects keep it (only then a later
  version for Geotiffy 0.1.0). The result, a file or a live layer, gets a ramp that suits it: bamako reversed (sand to green) for
  vegetation, broc (brown to blue) for NDWI.
- **The command:** `geotiffy index NAME INPUT... OUTPUT [--band PART=REF]... [--reflectance FACTOR]` with the options of `calculate`;
  REF as in a formula (`4`, `B@1`, `"red.tif"@1`). **Python:** `geotiffy.index(name, sources, path, bands=..., reflectance=...)`, and
  `geotiffy.index_formula(name, sources, ...)`, whose text `calculate`, `live_formula` and `Layer(formula=...)` take.
- **Tests:** each index against numpy on synthetic bands; bands found by each of the four ways, and refused when two bands claim a part
  or none does; the reflectance check; the window's rows, the kept choice in a style file and a project, and a live index following an
  edit; the command and Python against `calculate` with the same formula.

### Part 6: shading with a height layer (design, 2026-12-20)

- **What it does:** "Shade with:" in the panel "Style" of a raster layer names another layer of the map that holds heights (a raster, or a live
  layer, with one band). The colours of the raster, whatever its style (a photo, a ramp, classes), are darkened and lit by the light of
  those heights, as a hillshade laid over it in "multiply". Under it: the light as in "Relief" (from one side or several, its direction, height
  and exaggeration) and "Strength:", from 0 to 100 percent, 60 by default, so that shadows do not hide the photo. Where the heights have no
  data, or do not reach, the colours stay as they are.
- **The engine:** drawing takes the height raster beside the style. For each tile it draws the colours as now, then reads the heights over the same
  area, warped onto the same pixels with a border of one, from the overview that suits the zoom, and works out the light with the code of
  `relief.rs`, so it agrees with "Relief" and `terrain hillshade`. The heights are in their own coordinate system, and their pixel width in
  metres, as in "Terrain". Never a whole raster.
- **Where it is kept:** the link from a layer to its height layer belongs to the map, not to the style: a style file describes one file, and
  cannot name a layer. Projects keep it by the place of the height layer, as they keep the sources of live layers; style files do not
  (the user, 2026-12-20: "Projects only"). Python's projects take it as `Layer("photo.tif", shade=heights)`, and `picture` of a project
  draws it.
- **Following:** an edit of the height layer, or a new style or light, draws the tiles again, as for live layers. Removing the height layer
  leaves the colours unshaded, and the panel says why. A layer never shades itself through another.
- **For a 3D view later:** a photo and its height layer is the pair that a 3D view drapes, so the same link can say what to drape it over.

### Part 7: contour lines as a style (design, 2026-12-20)

- **Where:** "Contour lines" is a checkbox under any style of one band (grey, a ramp, classes, unique values, relief) in the panel "Style",
  and the lines are drawn over its colours (the user, 2026-12-20: "Checkbox on any style"). Lines alone: a checkbox "Lines alone" under
  it leaves the colours out (Finishing has nothing that makes colours see-through, so it is part of the lines).
- **Settings under it:** "Every:" an interval that follows the zoom (the first choice) or a typed one, in the units of the band; the colour
  and width of the lines; every fifth line twice as wide.
- **Labels:** the heavier lines carry their height as text, along the line, with the label drawing of vector layers: labels that would lie
  over others are left out (the user, 2026-12-20: "Yes, on the heavier lines").
- **How it is drawn:** each tile reads the heights of the band for its area plus a border, traces them with the marching squares of
  `contours.rs`, and draws the lines into the tile, so that they meet at the edges of tiles. An interval that follows the zoom is the same
  for all tiles of one level, worked out from the range of the band and the size of a pixel on the map, never from what one tile holds.
- **Kept:** in the style, so style files (a new version, which Geotiffy 0.1.0 cannot read), projects, saved pictures, `geotiffy picture
  --style` and Python's styles carry them.
- **For a 3D view later:** the lines are part of the layer's picture, so a 3D view drapes them over the surface with its colours.

### For a 3D view later

- A live layer gives values for any part of the map, not only colours, so a 3D view can use one as a surface (one survey minus another) or drape it.
- The light stays in the engine, so a 3D view lights its surface with the same `Light`, from one side or several.
- Limits, histograms and contour lines are styles of values, and a 3D view drapes what they draw without changes to them.

### What can go wrong (each gets a test)

- A handle dragged past the other: the lower end stays the lower one. A band with no data shows no handles: the notes say why. One with a single
  value still has them, so that a range can be widened.
- Multidirectional light differs from GDAL's beyond the tolerance written in the test.
- The area and volume between two limits differ from `zones` and `volume` against a level on the same file.
- A live layer and the file made from it differ at full detail.
- A source of a live layer is removed, its file goes missing, or it would be the live layer itself, directly or through another.
- A formula divides by zero, or reads no data: no data, as in `calculate`.
- An edit to a source, then its undo: the live layer shows the edit, then the values before it.
- A project with a live layer opened by 0.1.0, or one from a later version opened by this one.
- Bands of an index that cannot be found, and an answer kept for a file whose bands have changed since.
- A height layer for shading in another coordinate system, or covering only part of the raster.
- Contour lines that do not meet at the edge of a tile, or so many lines zoomed out that drawing slows: the interval grows with the zoom.

### Results of part 1

- **Light from several sides** (`Light.from_several_sides` in `crates/core/src/relief.rs`): GDAL 3.13.4's formula, read in its
  `gdaldem_lib.cpp` (`GDALHillshadeMultiDirectionalAlg`): light from 225, 270, 315 and 360 degrees, each weighted by the square of the sine
  of the angle between it and the way the slope faces, which GDAL works out as 0.5 (x² + y²) ± xy, x² and y². Within 1.5 levels of
  `gdaldem hillshade -multidirectional` (`crates/core/tests/relief.rs`, `terrain.rs`). In "Style" and "Terrain" as "Light: From one side /
  From several sides", which hides "Light from:"; `terrain hillshade --several-sides` (refused with `--direction`, as GDAL refuses
  `-az`); `several_sides=True` in Python.
- **Style files** are version 2 only when they hold light from several sides (`several_sides` in the light), so 0.1.0 says "made by a later
  version" for those alone; every other style is still written as version 1.
- **Histogram to drag** (`crates/geotiffy/src/app/handles.rs`): under each range in "Style", the histogram of the band from
  `quick_histogram`, counted on another thread, again when the file's version (an edit, a reload) or the hidden values change. A handle at
  each end, clamped by the other, rounded to what one point of the window tells apart; dragging makes the rule "Typed". Classes get one
  handle at each limit over bars in their colours. A handle that has been taken moves with the arrow keys, by ten steps with Shift, and
  locks them as egui's slider does: in the real window the first arrow moved the focus on to the other handle and the rest panned the map,
  which the tests had missed with a single press. A screen reader's Increment and Decrement move it too. 8-bit bands shown as stored get
  handles at 0 and 255.
- **Checked:** the whole suite on Windows and Linux (el9), Python, clippy, fmt, deny, notices. In the real window (check-window,
  `style-handles.ps1`): the relief lit from several sides, and the lower end of a range moved by the keys with the map following.

### Results of part 2

- **Limits of what is seen** (`Finish.only` in `crates/core/src/finish.rs`): outside them a pixel is see-through, in pictures, the window
  and `picture --style`; the colours stay as the range gives them, and ranges are worked out without the limits (otherwise each drag would
  read the file again and the colours jump). A Float32 band is compared as it stores its values. Kept in style files and projects, which are
  then version 2; others stay version 1.
- **What lies between them** (`Raster::between` in `crates/core/src/volumes.rs`): the area between the limits, the volume above the lower
  one and the room below the upper one, the same as `volume --level` for each; no volumes for a unit that is not a length. The limits are
  in stored values, as the style's range is, and the window converts them with the band's scale and offset, as `--level` takes what the
  values stand for. `volume --between LOW,HIGH`; `raster.between` in Python, and `"only"` in a style dictionary.
- **In the window** (`app/styling.rs`, `app/limits.rs`, `app/handles.rs`): "Show only values between two limits" under the range of a style
  of one band (one band, classes, unique values, relief), first set to the middle half of the histogram; two fields, and a pair of
  orange handles with their grips at the top, the histogram darker outside them. Below, the area shown and, for heights, the two volumes,
  measured on another thread once the pointer is let go, the old numbers shown faint meanwhile.
- **Tests:** each piece was broken on purpose and its test failed (13 places). Not covered by a test: the shading of the histogram (the
  tests draw no pixels; seen in the real window) and the pause while the pointer is down. The panel is now taller than the test window, so
  the tests' `click` scrolls a button into view first.
- **Checked:** in the real window (`style-handles.ps1`): the hilltops and the low ground see-through, the shading, and the area growing
  as the lower limit is lowered with the arrow keys.

## Done: vector layers, viewing

Planned 2026-12-17 with the user, from reading the code and GDAL's source.

**What it is:** points, lines and polygons as layers of the map: styled, labelled, clicked for what they hold, kept in projects, drawn in pictures. Files are only read.

### Design

- **Formats:** GeoJSON, Shapefile and DXF, which GDAL has already in our build. GeoPackage as decided on 2026-12-14, with the SQLite that PROJ brings; whether GDAL
  links with it has to be tried. CSV and TXT points with our own reader, since GDAL's knows no decimal commas.
- **One model in the core** (`Features`), filled from a file or from memory, so that the change map and the shore of a lake can use it later: geometry with its
  height, typed columns, coordinate system. It keeps the original coordinates beside those of the map.
- **Read whole, once,** in a job that can be stopped, with limits on corners, features, columns and text. A file beyond them is refused with the limit named, and never shown in
  part. The limits come from measuring: contours of 20,000 x 20,000 pixels make files of 242 to 372 MB, more than the 256 MB that polygons for cutting may have.
- **Drawn in the core into the same tiles as rasters,** on the threads that draw, so that window, pictures and Python show the same, and order, opacity and comparing work.
  Long lines are indexed in pieces. Vector tiles get a budget of their own, since the shared one would make rasters coarser.
- **Coordinate system of the map:** a vector layer sets it only until the first raster comes, unless the user chose it, since GeoJSON is nearly always in degrees. A file
  that names no system gets that of the map, which can be changed. The project keeps it.
- **Style:** colour, width, size and shape of points, fill with its own opacity, colour by a column or by height, labels from a column or the height.
- **CSV:** a dialog shows the first rows, and guesses separator, decimal mark and columns. Without a header, point-northing-easting and
  point-easting-northing look alike, so it picks the one whose points fall on an open raster, and the command line refuses to guess.
- **Projects** with a vector layer become version 3, which 0.1.0 refuses with a clear message. Others keep their version.
- **Command line and Python:** `info`, `view` and `picture` know vector files, and so do `open_vector` and layers of projects in Python.

### Parts

1. Measurements, reader, limits, `info` (done)
2. Drawing in one colour, coordinate system, window, projects, `picture`, `view`, Python (done, merged 2026-12-19)
3. Clicks, style, colour by column or height (done, merged 2026-12-19)
4. Points from CSV (done, merged 2026-12-19)
5. Labels, the same in window, pictures and Python (done, merged 2026-12-19)
6. GeoPackage, its layers and its rasters (done, merged 2026-12-19)
7. KML, KMZ and GPX: a reader of our own, the colours of KML files, and the pictures of a KMZ as rasters (done, merged 2026-12-20)
8. Polygon layers of the map in the tools (done, merged 2026-12-20)

### Results of part 1

2026-12-17. Code in `crates/core/src/features.rs` and `crates/geotiffy/src/info.rs`, tests in `crates/core/tests/features.rs` and
`crates/geotiffy/tests/command_line.rs`.

- **Limits:** 1 GB for a file with those that belong to it, and 1 GB of memory for its features. Measured on Windows with contours of a noisy surface:

  | File | Corners | Time | Most memory |
  |---|---|---|---|
  | Shapefile, 1.0 GB | 38.5 million | 5.8 s | 1.3 GB |
  | DXF, 535 MB | 14.0 million | 11.1 s | 389 MB |
  | GeoJSON, 480 MB | 14.0 million | 33.0 s | 454 MB |

- So the contours of 20,000 x 20,000 pixels of smooth ground (242 to 372 MB) can be opened. GeoJSON is slow because GDAL reads it twice, the first time before it
  gives any sign of progress: until then it cannot be stopped.
- **A fault in GDAL, repaired in our build** (`repair_readers` in `crates/gdal-src/build.rs`): the blocks of a drawing can hold each other many times over, so a DXF of a few
  kilobytes kept it busy without end, with more and more memory. Now more than a million copies are an error.
- **A trap in the `gdal` crate:** a number that a feature does not have is read as 0. Our reader asks first whether it is there.
- GeoJSON can name an address on the web as its coordinate system. GDAL is built without a way to ask there, and a test makes sure of it.

### What can draw them, checked 2026-12-17 from crates.io and GitHub

Our own was chosen at the start of part 2, and its speed holds: in lines with corners close together, the cover of a pixel is best taken from its distance to the
nearest piece, and fills need only a small pass over the rows (`ink.rs`).

### Results of part 2

Built on the Mac on the branch `vector-map`, merged 2026-12-19.

- **Built and tested (2026-12-19):** features placed on a map and drawn into a tile (`PlacedFeatures` and `VectorStyle` in `crates/core/src/placed_features.rs`, tests beside
  it). The corners are converted to the coordinate system of the map once. A tile finds its shapes in a tree of boxes, and of a ring with more than 256 corners it reads only
  the runs of 16 that lie in it. For a fill, a run outside the tile counts as one side from its first corner to its last, which adds the same to every row. Runs smaller than
  half a pixel are drawn as one piece. What lies far outside is cut off before the numbers are shortened, so that a field of a million kilometres is as exact as a small one.
- **Measured on the Mac (Apple silicon), a tile of 256 pixels, 100 rings of 10,000 corners each:**

  | What the tile shows | As lines | As filled polygons |
  |---|---|---|
  | All of them, a million corners | 10 ms | 27 ms |
  | A tenth of the width | 1.3 ms | 8.9 ms |
  | A hundredth of the width | 0.1 ms | 5.2 ms |

  Placing them takes 5 to 8 ms. The measurement is the ignored test `time_a_million_corners`.
- PROJ gives even the poles a place in Web Mercator. Only a point that no system holds, such as a latitude of 100 degrees, is counted as missing.
- **Built and tested (2026-12-19): a vector layer in the map, in projects and in their pictures.** `LayerData::Vector` in `map.rs`, `Drawn::Vector` in `map_picture.rs`,
  `LayerContent::Vector` in `project.rs`, tests beside them and in `crates/core/tests/projects.rs`.
  - What a vector layer set as the coordinate system of the map, the first raster that has one replaces, until `Map::keep_crs` is called (for when the user chooses it).
  - A layer can carry an assumed coordinate system for a file that names none. Without it, the numbers of the file are those of the map.
  - A project with a vector layer is version 3, with the colour as `#rrggbb`, the width of lines, the size of points and how much a fill hides. Others stay 1 or 2.
  - `Project::draw` reads the vector files whole first, draws all that rasters and features cover when there is no view, and gives a single point a size to be drawn in.
- **A review by several agents (2026-12-19) found five faults in this, each traced by a second one, and they are repaired with a test each:**
  - GDAL lets a GeoJSON polygon pass whose outline does not end where it begins, and its fill ran on to the east. Outlines are closed when read (`add_ring` in `features.rs`).
  - A project could name one large vector file in a thousand layers, and each was read whole. Each file is read and placed once, and all vector layers of a picture together
    may hold 1 GB.
  - A project with a width of 150 or an opacity that is no number was written, and then could not be read. It is refused before anything is written.
  - The window set the coordinate system of the map past the mark of "a vector layer set it", so a raster could replace what the user chose. The system is now private to the
    map, with `crs()` and `set_crs()`, and `set_crs` takes the mark away, also when the user chooses the system the map has.
  - Sorting tens of millions of shapes by their place copied all their boxes twice. Now only their numbers are sorted.
- **Built and tested (2026-12-19): vector layers in the window.** `crates/geotiffy/src/app/vectors.rs`, with tests in `app/tests/vectors.rs`, each seen to fail once with
  its code broken. A vector file opens from "File, Open", by dropping, from the list of files opened last, and with `geotiffy view`. Its features are read and placed by a job
  that can be stopped, and drawn by the threads that draw rasters (`What::Vector` in `reader.rs`), smoothed when a tile is shown larger.
  - Alone, vector layers give the map its view and its tiles (2048 units along their longer side). The first raster takes the tiles over, so its pixels show as they are.
  - A raster that replaces the system a vector layer had set has every vector layer placed again, and the view, the measurement and the drawings follow. A system that the
    user chose stays.
  - The row of a layer says what the file holds, in its colour, and offers "Zoom to layer", moving, "Reload", "Rename" and "Remove". A file that cannot be read again leaves
    what was shown, with the reason. "Style", "Export", "Edit", "Analyse" and "Compare" are not offered: the look is part 3.
  - Projects keep vector layers, also one whose file is missing (`MissingLook` in `map.rs`), which "Find the file" brings back as it looked. This ends the loss that the review
    had found. Saved pictures hold them, and neither a picture, nor a tool, nor "Save as" of edits writes over their files.
  - The lines that "Contours" writes become a layer.
- **The window, seen on macOS (2026-12-19).** With a GeoJSON alone: the polygon with its hole and its see-through fill, the line and the points, sharp on a Retina
  screen, the layer's line under "Layers", WGS 84 at the bottom right, an empty log. With a project of the hills and the shapes: the shapes lie on the hills in the
  raster's system (UTM 31N), in the colour and widths of the project, and under the raster they show through its hole. `check-macos.sh` looked for a window called
  exactly "Geotiffy", and now finds that of a project too ("both - Geotiffy"); both were captured again after the third review's repairs. Not seen: zooming and the trackpad, which need a person.
- **Linux (el9 container on the Mac, 2026-12-19):** after the third review's repairs, 797 of 798 tests pass, and Python's 166. The one that fails,
  `a_desktop_without_a_file_dialog_is_not_taken_for_a_user_who_chose_nothing`, fails the same way on `main` there (the dialog answers with no files and no error), so it
  is not of this branch: to look into on its own branch. Two checkouts must not share the container's cache without touching the sources: cargo took `main`'s newer
  build of the core for the branch's.
- **Built and tested (2026-12-19): `picture`, `view` and Python.** `geotiffy picture areas.geojson map.png` draws a vector file through the drawing of a project
  (`crates/geotiffy/src/picture.rs`), and `view` opens one. In Python, `geotiffy.open_vector` says what a file holds and draws it (`crates/python/geotiffy/_vector.py`),
  `geotiffy.Layer` takes a vector file with a `geotiffy.VectorStyle` and, for a file that names no coordinate system, a `crs`, and projects are read and written with
  them. Tests in `crates/python/tests/test_vectors.py` and `crates/geotiffy/tests/command_line.rs`, each seen to fail once. The guides, README and CHANGELOG say so.
  - A look that makes no sense is now refused when a picture is drawn too, not only when a project is written or read (`VectorStyle::is_possible`).
  - Seen on the way, and left: where a layer above draws nothing, a see-through pixel of the picture gets black as its hidden colour instead of white. Nothing shows.
- **A second review (2026-12-19, 8 agents: four read the window step, four tried to refute them) confirmed these faults. All are repaired, each with a test that
  was seen to fail without the repair** (`app/tests/vectors.rs`, `app/tests/analysing.rs`, and beside `map.rs` and `placed.rs` in the core):
  - A file that names a coordinate system only when read again left the map without one, and a raster that came later left the layer at its degrees. The map now
    follows such a layer (`Map::follow`).
  - Reading a file again and placing it lost each other: a change of the map's system ended a reload without a word, and a failed reload left a layer "being placed" for
    ever. Jobs now say which of the two they are (`VectorJob`).
  - Tiles drawn for the layout of vector layers alone were taken in after a raster changed the layout, and a raster that got its place late, or has no coordinate
    system, never took the layout over. The layout is now given up in the frame a raster first has a place (`lay_tiles_anew`), with new numbers for all tiles.
  - Contours written as DXF lay wrong on a map in another system than the lines. The layer now takes the system they were written in as its assumed one.
  - A project that names no coordinate system counted as changed right after opening when a raster replaced what a vector layer below it had set.
  - "Find the file" with a file of the wrong kind, and stopping it, replaced the name that a missing layer remembered. The layer now stays as it was, with a message.
  - A map of vector layers could be zoomed in only to a millionth of all of them. Now to 20 levels of tiles below the one that shows all, a few millimetres of a country.
  - Points that differ only in their last digits gave a view of no size. One rule in the core now gives such an extent a size (`Area::with_a_size`), for the window
    and for pictures.
  - Lines were between half as wide as asked and as wide, by the zoom, and half as wide again on a screen with two pixels to a point. Widths and sizes are points in
    the window now, and a tile is drawn so that a line is as wide as asked in the middle of the sizes it is shown at: between 0.7 and 1.4 times. Saved pictures follow
    the pixels of the screen too. If the rest shows in the real window, vector layers get levels in smaller steps.
  - "No layers yet." in the panels that work on rasters reads "No raster layers yet.".
  - Tests that could not fail were replaced (tiles are counted only when something was drawn in them; a tool is refused a vector layer's file by that reason), and
    tests were added for a file that cannot be read, a stopped reading in a project, a raster without a system, and a system changed while a file is read.

| | Upkeep | Comes with |
|---|---|---|
| Our own: fills, wide lines and dots with smooth edges | Ours, small | Nothing |
| `tiny-skia` 0.12.0 (2026-02-02), BSD-3-Clause | Linebender, last change 2026-12-13, about a release a year | Few libraries. Not in the window on Windows today |
| `vello_cpu` 0.5.0 (2026-12-07), Apache-2.0 or MIT | Linebender, changes daily, a release that breaks things about every month | Version 0.4.0 is in the window already, through egui, so two versions could end up in the program |

None has an advisory on GitHub.

- **A third review (2026-12-19), of `picture`, Python and the repairs of the second.** Four reviewers, three verifiers: the fourth verifier, of the window, stopped at
  the account's usage limit, so those findings were checked by hand. Repaired, each with a test seen to fail:
  - A picture of everything has a margin for the lines and points at the edge of the vector layers (half their width and a pixel), so they are no longer cut.
    A picture of a vector file is therefore not as its extent to the pixel: 300 x 203 where it was 300 x 200.
  - A vector file that holds nothing with a place is named in the error, as is one that the map's system can show nothing of.
  - `Area::with_a_size` took sides of metres for no size (a millionth of the coordinates): now only below a billionth.
  - Corners farther than 1e15 from the middle have no place: one such corner made the extent endless, which the window's tiles cannot sort.
  - A file is known as a vector file by its name everywhere: `open_vector` and a project's `vector` entry refuse another name, so what opens can be drawn.
  - `Vector.path`, and the path of every `Features`, is whole, as that of a raster: a script that changes folder draws the same file.
  - A `VectorStyle` comes back equal from a project: its colour is kept in small letters, and its numbers come back as the file writes them.
  - A project's memory limit counts each further placement of a file (another assumed system), and a file that names its system is placed once.
  - In the window: a system chosen while a project without one opens is a change; when the last raster goes and vector layers stay, the tiles follow them.
  - Left as it is: the window remembers for the whole session in which system it wrote a drawing of contours, also after the layer is removed, since opening that
    file again by hand then lands on its raster. Not tested: the memory of placements, which needs files of hundreds of megabytes.

### Part 3: clicks, style, colour by column or height

Planned with the user on 2026-12-20. Branch `vector-style`.

- **Clicks (map, then panel "Results"):** a click finds the features under the pointer, within a few pixels, in the core. "Results" shows for each the layer's name,
  the kind of shape, every column with its value, and the height; the features are outlined on the map. Raster values at that spot stay as they are.
- **Panel "Style" for a vector layer:** colour, line width, point size, shape of points (circle, square, triangle, diamond, cross), opacity of the fill.
- **Colour by:** one colour, a column, or the height. Numbers and heights by a ramp between two limits or by classes; text, and whole numbers with few values, by
  one colour for each value, with one colour for all beyond a limit, which the panel says. A legend under the layer in "Layers".
- **Projects:** the `vector` entry gains the shape and the rule for colours, and stays version 3, which no release has written yet.
- **Python:** `VectorStyle` gains the same, and a `Vector` says what lies at a place.

Decided by the user, 2026-12-20:

- **A click shows all features under the pointer,** the top one first, up to about ten, with a line that says how many more there are.
- **Numbers are coloured by a ramp or by classes** (limits typed, in equal steps or with equal counts), as rasters have both.
- **A look is kept as a raster's style is:** beside the file, where it opens with it from then on, saved elsewhere, loaded, and copied to other vector layers; and
  `picture --style` takes it for a vector file.

Steps: 1. finding features and clicks; 2. shapes and the rule for colours, in the core, projects and the panel "Style", with the legend; 3. look files, `picture --style`
and Python.

- **Step 1, built and tested (2026-12-20):** `PlacedFeatures::find` gives the features at a place (points and lines within a reach, polygons around it, without
  their holes), the one drawn on top first, with `rings` for drawing around them and `Features::heights` (`crates/core/src/placed_features.rs`). In the window a
  click asks the vector layers that are shown too (`app/identify.rs`): "Results" lists up to ten features with their columns and heights and counts the others,
  and they are outlined in white on the map. Seen in the real window on macOS. A ring of more than 20,000 corners is outlined by every nth of them.
- **Step 2, in the core, built and tested (2026-12-20):** a `VectorStyle` has a `shape` for its points (`PointShape`) and `colours` (`ColourBy` in
  `crates/core/src/feature_colours.rs`): one colour, a ramp between two numbers, classes of a ramp, or a colour for each value of a column, by a column or by
  the height (`Quantity`). `ColourBy::ramp`, `classes` and `values` make a rule from what a file holds, and `legend` says what it shows. Shapes that follow each
  other in one colour are laid over the picture together. Projects keep both (`shape` and `colour_by` in the `vector` entry, written by `look_file.rs`).
  `VectorStyle` is no longer `Copy`. A feature without a value has the colour of the layer.
- **Step 2, in the window, built and tested (2026-12-19):** the panel "Style" lists vector layers too (`app/vector_styling.rs`): colour, line width, point size,
  shape, fill, and "Colour by" (one colour, the height, or a column) as a ramp with its two limits, as classes (equal steps, equal numbers of features, or typed
  limits) or with a colour for each value, and says how many values share the colour of the others. The legend is under the layer in "Layers"
  (`legend::show_vector`). Tests in `app/tests/vectors.rs`.
- **A review of steps 1 and 2 (2026-12-19) found, and these are repaired with a test each:** many features at one place were counted in quadratic time; a
  polygon hit on its outline now ranks as a line does, as it is drawn; points and lines have a reach of their own (`Reach`); the reach stays that of the click
  when a layer is refreshed; the count of features that are not told is kept for each layer; the outline of a clicked feature is bounded in parts and corners
  and left out when off the window; names of columns and texts are cut and cleaned; a shape that the map cannot show whole is not drawn around; with a colour
  rule each feature is laid over the picture on its own, so that tiles agree where they meet; rules that `ColourBy::values`, `ramp` and `classes` make can
  always be kept (long texts share the colour of the others, a column with a name of more than 1000 characters gives one colour); a frequent lowest number gets
  a class of its own; a ramp between the largest numbers; legend texts with the digits that matter; a value listed twice, or values with a ramp, are refused.
- **Step 3, built and tested (2026-12-19), on the branch `vector-style`:** a vector style is a file as a raster's is (`VectorStyle::save`, `load`, `kept_beside`
  and `of_file` in `crates/core/src/look_file.rs`; `{"geotiffy_vector_style": 1, "vector": {...}}`, the same `vector` entry as in a project). Each kind of style
  file names the other when it is given in its place. In the window the panel "Style" has "Save", "Save as", "Load", "First look" and "Copy to" for a vector
  layer (`app/vectors.rs`, `app/vector_styling.rs`), a file opens with the style beside it, and a damaged one is named under the layer, which then has its first
  look. `picture --style` takes such a file for a vector file (`crates/geotiffy/src/picture.rs`). In Python (`crates/python/src/vectors.rs`, `_looks.py`,
  `_vector.py`) a `VectorStyle` has `shape` and `colour_by`, `load` and `save`, a layer without a style takes the one beside its file, projects keep all of
  it, and `Vector.at(x, y, reach)` tells the features at a place and `Vector.kept_style()` the style beside the file. Tests in `look_file.rs`,
  `crates/geotiffy/tests/command_line.rs`, `app/tests/vectors.rs` and `crates/python/tests/test_vectors.py`.
- **A second review (2026-12-19) found, and these are repaired with a test each:** with a colour rule, the ink is laid over the picture in the order of the
  passes, and only over the rows and spans that were drawn (`ink.rs`); a ramp between the smallest numbers; legend digits from the smallest gap; typed limits
  stay between their neighbours; a rule for a column that is missing or holds text is kept and explained; what a click told is asked again when a layer goes or
  its sizes change; a small part beside a very long one keeps its shape when drawn around. 52 changes that break the code on purpose (two batches of 26) each
  made a test fail.
- **Seen in the real window on macOS (2026-12-19):** a project with a layer coloured by a column shows its legend under the layer and the features in their
  colours, with the point as a diamond; the panel "Style" shows every field of the layer; "Save" writes `fields.geojson.style.json` and says so; the file
  opened alone then has that style.
- **Where it stood when the work came back from the Mac (2026-12-19; all of it is done since, see "On Windows" below).** The user moved development from the Mac back to Windows and asked for
  the rest to be done there. On the Mac: the whole suite, clippy, the format check, the Python tests with ruff and mypy all pass, and 59 deliberate breaks each
  made a test fail. **Owed on Windows before the merge into `main`:** the whole suite and the Python tests on Windows; the tests in the Linux container (el9);
  the repairs of the third review below, and a look at whether they hold; the real window on Windows
  with the skill `check-window` (a vector layer's "Style" panel, legend and saved style); then part 3 moves to "Done" and the branch is merged with `--no-ff`.
  After that, part 4 (points from CSV) is planned with the user first.
- **A third review (2026-12-19), of everything after e856425.** Five reviewers, each with a verifier; nothing found in the drawing of the core. Repaired on the
  Mac, in Python: the guide's two new examples were inside lists, where its test did not run them (now 16 examples run); the sizes of a `VectorStyle` are kept
  as a file holds them, so that a look read back equals the one given; a `Feature` can be hashed; two assertions that could not fail. **Confirmed and still to
  repair, each with a test seen to fail:**
  1. `app/vector_styling.rs`, `show_classes`: the cache `asked` (layer, features, split, count) does not notice limits replaced from elsewhere. Classes with equal
     counts, then "A ramp of colours", then "Classes" again and "Equal numbers of features": the split changes and the limits stay those of equal steps. Let
     the cache hold the limits it found too.
  2. `app/vectors.rs`, `write_look` ("Save as"): only the layer's own file is protected, and a name ending in `.json` is written over, so the GeoJSON file of
     another open layer named `.json` can be replaced by a style. Give the files of all open layers as sources, for raster styles too.
  3. `app/vectors.rs`: `style_problem` ("Shown in its first look: ...") stays after the layer got another look by "Load", "Copy to" or by hand. Clear it in
     `change_vector_style` once the look is no longer the first one.
  4. `app/vector_styling.rs`, `count_others`: the cached count is taken when layer, column, features and the number of listed values match, so a loaded rule
     with as many other values keeps the old count. Compare the listed values.
  5. `crates/geotiffy/tests/command_line.rs`, under "The style is never written over": the result is refused for its name, not for being the style. Name the
     style `look.png`, draw into it with `--overwrite`, and expect it unchanged.
  6. To decide: `VectorStyle.save(path, overwrite=True)` in Python replaces whatever file is named, a vector file too, since a style there knows no file. The
     text of `save` says so now. Refusing a name that does not end in `.style.json` would be stricter.
  Refuted: that the features told at a click are stale after a layer with unsaved edits is removed.
- **On Windows (2026-12-19), done:**
  - [x] Whole suite on Windows, with the repairs below: 845 of 845 pass, clippy and the format check are clean.
  - [x] Faults 1 to 5 are repaired, each with a test that fails when its repair is broken on purpose (`app/tests/vectors.rs`,
    `crates/geotiffy/tests/command_line.rs`). "Save as" of a style protects the files of all layers, for raster styles too (`write_style` in
    `app/vectors.rs`); the classes remember the limits they found; the count of other values remembers which values are listed; the message of a
    style that could not be used goes once the layer looks otherwise; the test of `picture --style` names the style `look.png`.
  - [x] Number 6, decided by the user on 2026-12-19: it stays. `VectorStyle.save` replaces a file only with `overwrite`, as the other `save`
    functions of the package do, and its text says so.
  - [x] Python on Windows: 163 passed, 7 skipped (those that fork a process), ruff and mypy clean.
  - [x] Linux container (el9) on the Windows machine: 842 of 842 pass, and Python's 169 (1 skipped). The test of the file dialog that failed on the
    Mac under emulation, `a_desktop_without_a_file_dialog_is_not_taken_for_a_user_who_chose_nothing`, passes here: it needs no branch of its own.
  - [x] The real window on Windows, with the new `vectors.ps1` of the skill `check-window`: three fields, a path and a well coloured by a column as a
    ramp, as five classes and one by one, the legend under the layer, the well as a diamond, a clicked field outlined with its columns under
    "Results", the style saved, and the file opening in it again. Exit code 0x0. Seen on the way, as with rasters: the map keeps its view when the
    panel "Style" opens, so what lay at its right edge is then under the panel.
  - [x] Part 3 is under "Done", and the branch is merged into `main`.

### Part 4: points from CSV

Planned with the user on 2026-12-19. Branch `vector-csv`.

**Progress (2026-12-19):**

- **Step 1, built:** the reader `crates/core/src/features/points.rs` (`PointTable`, `TableGuess`, `TableLayout`), tests in
  `crates/core/tests/point_tables.rs`; `geotiffy info points.csv` with `--columns`, `--separator` and `--decimal`
  (`crates/geotiffy/src/table.rs`, which `picture` and `view` will share), test `info_reads_a_table_of_points_and_says_how`, and its section in
  `docs/command-line.md`. `info --json` has three new fields for every vector file: `left_out`, `first_left_out` and `table`.
  Each test was seen failing: 24 of 25 breaks made on purpose were noticed, and the last one changed nothing (a case was added for it all the same).
- **Step 2, built:** a vector layer of a project keeps how its table is read (`table` in its `vector` entry, still version 3): separator, decimal
  mark, header, and the columns of the place by their names where the header has them, else by number (`TableReading` in the core, tests in
  `crates/core/tests/projects.rs` and `point_tables.rs`). `geotiffy picture points.csv map.png` with `--columns`, `--separator`, `--decimal` and
  `--crs` (which vector files without a coordinate system take too). Python: `geotiffy.open_points`, and `Layer(..., columns=, separator=, decimal=,
  header=)` (`crates/python/tests/test_points.py`, and an example in `docs/python.md` that a test runs). The window opens such a layer of a project,
  reloads it as it was read, and keeps it when its file is missing. Documented in `docs/command-line.md`, `docs/python.md`, the README and the
  changelog. On Windows: 860 of 860 tests, clippy clean, Python 167 passed and 7 skipped with ruff and mypy clean; 19 breaks made on purpose, 18
  noticed and one that does not compile.
- **Step 3, built:** the dialog "Points from a table" in the window (`crates/geotiffy/src/app/tables.rs`, tests in `app/tests/tables.rs`). A table
  that is opened, dropped or named to `geotiffy points.csv` is read, and the dialog shows its first five rows and the guesses: separator, decimal
  mark, header, and the columns of easting, northing and height, each of which can be changed. Where no names say which columns hold the place,
  it takes the columns (and the system: that of the map, or WGS 84) whose first 200 points fall on the layers of the map (`PointTable::sample`
  in the core). Columns named as longitude and latitude are taken as WGS 84. It asks what the numbers are in (the map's system, WGS 84, or an EPSG
  code), says how many rows are points, where they lie and whether that is on the map, and makes the layer only once it has places. Several tables
  are asked about one after the other. A project opens its tables without asking. Under the layer: how many rows are no points, and the first.
  On Windows: 18 breaks made on purpose, all noticed (three after a case was added for each). The real window, with the new `tables.ps1` and
  `make_points.py` of the skill `check-window`: a table without header found on the hills by itself (85 points), one with semicolons and decimal
  commas (40 of 41 rows), read wrongly with commas (nothing to add), and left with "Cancel". Exit code 0x0.
- **Before the merge (2026-12-19):** Windows: 866 of 866 tests, clippy, the format check, `cargo deny` and the notices clean; Python 167 passed and
  7 skipped, ruff and mypy clean. Linux container (el9): 863 of 863, and Python's 173 (1 skipped).
- **To tell the user, none of which blocks:**
  - `view` took no options: `geotiffy points.csv` opens the dialog, which asks instead of `--columns`, `--separator`, `--decimal` and `--crs`.
  - The command line cannot say whether the first row is a header (Python and the dialog can). It guesses, as planned.
  - `--crs` on `picture` serves vector files that name no coordinate system too.
  - A table whose points fall nowhere on the map can still be added: the dialog only warns, since the map may be what is wrong.
  - A layer made through the dialog reads the file a second time (the dialog's copy is not handed on). Fast enough for now; a table of 1 GB is the limit.
  - What the dialog chose is kept only in a project, as decided: the same table opened alone asks again.
- Added beyond the plan: Python can say whether the first row is a header (`header=`), which a project needs to come back as it was saved. The
  command line has no option for it; the dialog has.
- Changed from the plan: `view` (opening the window with a table) moves to step 3, since it needs the dialog.
- Found while building: a file that is not UTF-8 is read as Windows-1252 (UTF-16 by its mark), and a file with a NUL character is refused as no
  table of text. A table of one column of words takes its first row for a header, which only shows in the message that lists the columns.
- For the later 3D view: a point keeps its height from the height column in `Features`, as the points of other files do; nothing else is needed here.

- **A reader of our own in the core** (GDAL's knows no decimal commas), which fills the same `Features` as the other files, so that drawing, clicks, styles,
  colours by a column or the height, projects, pictures and Python need no new code. Files named `.csv` and `.txt`.
- **Guessed from the file:** the separator (comma, semicolon, tab or spaces), the decimal mark, whether the first row is a header, and from the names in a
  header which columns are easting, northing and height (`x`, `easting`, `lon`, `north`, `z`, `elev` and the like). How it is read is one value in the core
  (`Reading`: separator, decimal mark, header, the three columns), guessed or given.
- **Without a header,** point-northing-easting and point-easting-northing look alike. The window picks the one whose points fall on an open raster; the
  command line and Python refuse to guess, and name the options to give.
- **Every other column** becomes a column of the layer: text, whole numbers or numbers.
- **Coordinate system:** the file names none. The dialog offers that of the map, WGS 84 when the numbers look like degrees, or another. It is the assumed
  system that a vector layer of a project keeps already.
- **Window:** opening or dropping such a file shows the dialog "Points from a table": the first rows, the guesses to correct, and how many rows have a place.
  "Reload" reads the file again as the layer was read.
- **Projects** keep how the file is read, in the `vector` entry, still version 3, which no release has written.
- **Command line:** `info`, `picture` and `view` take such a file, with `--columns`, `--separator`, `--decimal` and `--crs` where it does not say enough.
- **Python:** `open_points`, and a `Layer` of a project, with the same.
- **Limits** as for other vector files (1 GB), named in the message.
- The tables that "Reclassify" reads are chosen in its own dialog, and stay tables.

Decided by the user, 2026-12-19:

- **How a file is read is kept only in projects.** Nothing is written beside the CSV, and the window keeps nothing for it. A CSV opened alone shows the
  dialog each time, with its guesses filled in, and the command line needs its options each time the header does not say enough.
- **Coordinates are plain numbers,** with a point or a comma as the decimal mark. No degrees, minutes and seconds.
- **Rows that cannot be read as a point are left out and counted.** The dialog and the layer say how many, and name the first.
- **Points only.** Joining points into lines waits for vector editing.

Steps: 1. the reader and its guesses in the core, with `info`; 2. projects, `picture`, `view` and Python; 3. the dialog in the window, and the real window.

What can go wrong (each gets a test):

| What | What happens |
|---|---|
| A semicolon file with decimal commas, and a comma file with quoted texts that hold commas | Both are read right |
| A byte order mark, Windows line ends, empty lines, spaces around numbers | Read as if they were not there |
| A file that is not UTF-8 (Windows-1252 from Excel) | The numbers are read, and the texts as Windows-1252 |
| No header, and no raster to tell the order of the columns | The window asks; the command line refuses and names `--columns` |
| Rows with too few fields, or text where a coordinate belongs | Left out and counted, the first one named |
| No row can be read | An error that says so, and no layer |
| A header only, or an empty file | An error that says so |
| Northing and easting given the wrong way round | The points lie elsewhere: the dialog shows where they fall, before the layer is made |
| A huge file, or one line of a gigabyte | Refused by the limit, no crash |
| A table that holds no points (a histogram saved by the window) | The dialog finds no coordinates and says so |
| A project whose CSV has changed its columns since | The layer says what it cannot find, and keeps its place and style |

### Part 5: labels

Planned with the user on 2026-12-19. Branch `vector-labels`.

**Progress (2026-12-19):**

- **Step 1, built:** `crates/core/src/text.rs` (the letters of Ubuntu Light through `skrifa`, filled by `ink.rs`) and `crates/core/src/labels.rs`
  (`Label` in `VectorStyle`, `PlacedFeatures::labels`, `Labels::print`). A point has its label to the right, a polygon inside, in the part of it
  that the picture shows; a label that would lie over an earlier one is left out and counted; at most 2000 in a picture; a text is cut at 40
  characters. Style files and projects keep it (`label` with `column`, `size`, `colour`; without a column it is the height), and
  `geotiffy picture` draws it from a style, with labels placed in the whole picture and not in each strip. Tests in both files, in
  `crates/core/tests/labels.rs`, `look_file.rs` and `crates/geotiffy/tests/command_line.rs`.
  - Checked against fontTools 4.55.3: the widths of letters, and the areas of the outlines of H and o, within half a percent.
  - 880 of 880 tests on Windows, clippy clean. 34 breaks made on purpose, all noticed (5 after a case was added for each). One of them showed code
    that could never run (closing an open outline: every reader closes them), which is removed.
  - Measured, optimised build: the labels of a million points in one picture are placed in 0.10 s; a thousand labels are drawn in 0.05 to 0.08 s,
    after `Ink::fill` was made to cost only the columns an outline touches (before: 0.25 to 0.39 s).
  - **Changed from the plan:** the font is a light one, too thin at the sizes of a map, so a line of one pixel along the outlines makes the
    letters heavier. The edge around them is white for dark letters and black for light ones. A label at the edge of a picture is cut there, as
    shapes are, and a point outside the picture has none.
  - The font comes from `epaint_default_fonts`, which is files only and in the program already. Still to measure in step 4: what the Python
    package grows by.
- **Step 2, built:** the label of a line is turned along it (`Run` and `Room` in `crates/core/src/labels.rs`). It lies on the longest part of
  the feature's lines that the picture shows without a break, with the line through the middle of its capitals, and reads from left to right
  (straight up, from below). It is tried in the middle of that part, then a quarter and three quarters along where another label is in the way.
  A line that is shorter than its text, or bends so that the text would leave it (the straight way between where the text begins and ends is
  under 0.9 of its width), has none until it is looked at nearer. Turned text takes only the squares it covers, not the box around it, so
  labels of lines that lie side by side all show.
  - Looked at in a sample picture: level, slanted, upright and gently waving lines, and one too short for its text.
  - 30 breaks made on purpose: 29 noticed (8 after a case was added for each), and one that changes nothing (a part of a line that lies
    outside ends a run, which leaving the picture has ended already; it stays as a guard). One condition that could never matter was removed.
  - **To tell the user:** text follows a line as a straight piece, it does not bend with it letter by letter. A feature of points and lines
    has its label at the point; one with a polygon, inside the polygon.
- **Step 3, built:** the window. The panel "Style" of a vector layer has a section "Labels": "Label by:" (None, the height where the file has
  heights, or a column), "Text size:" (6 to 100) and "Text colour:". Under them it says how many labels are left out in the view, how many have
  letters that the font lacks, or that the file has no such column (`show_labels` in `crates/geotiffy/src/app/vector_styling.rs`). The map shows
  one picture of labels for each labelled layer (`crates/geotiffy/src/app/labels.rs`): drawn in a job for the view at the pixels of the screen,
  shown over its layer and under the next, as see-through as the layer, and moved with the map until the picture of the new view is ready.
  A picture saved from the window has the labels at the size of its pixels. Tests in `app/tests/vectors.rs`.
  - 887 of 887 tests on Windows, clippy clean. 18 breaks made on purpose, all noticed.
  - The real window (`vectors.ps1` of the skill `check-window`, which now labels the fields): labels inside the fields, along the path and
    beside the well, sharp; the style saved beside the file brings them back when the file is opened again. Exit code 0x0.
  - **Changed in the core:** a label is drawn up to 800 pixels high, since a screen with several pixels to a point multiplies the 100 that a
    style may ask for.
  - **To tell the user:** the first colour of labels is black with a white edge, which on the dark ground of an empty map reads as white
    outlines; over a raster or a basemap it reads well, and the colour can be chosen. "Zoom to all" leaves no room for labels beside points at
    the edge, which are cut there. Not checked: a screen with two pixels to a point (the test harness cannot change it; the Mac has one).
- **Step 4, built:** Python's `VectorStyle` has `label`, a dictionary as a style file holds it (`{"column": "name"}`, `{}` for the heights, with
  `size` and `colour`), tested in `crates/python/tests/test_vectors.py` (three breaks made on purpose, all noticed) and shown in `docs/python.md`,
  whose example a test runs. `docs/command-line.md` describes `label` in a style, and the README and the changelog the feature.
  - **Measured:** the Python extension grows by 0.89 MB, from 57.19 to 58.09 MB unpacked (the font is 0.36 MB of it), built on `main` and on the
    branch on Windows.
- **Before the merge (2026-12-19):** Windows: 887 of 887 tests, clippy, the format check, `cargo deny` and the notices clean (they name the font
  and `skrifa` already); Python 168 passed and 7 skipped, ruff and mypy clean. Linux container (el9): 884 of 884, and Python's 174 (1 skipped).
- Kept in the code: three helpers that are no tests and do not run by themselves (`mod look` in `crates/core/src/labels.rs`): two write a sample
  picture of labels to the file that `LOOK` names, one times the labels of a million points.

**Decided by the user, 2026-12-19:**

- **Labels that would overlap:** some are left out. A label that would cover one already placed is not drawn, and appears on zooming in. No switch.
- **Labels of lines are turned along the line,** as on a printed contour map, and never upside down. This is a step of its own.
- **Only the built-in font.** A letter it lacks (Chinese, Japanese, Arabic, Hebrew and others) is drawn as a small box, and the panel "Style" says so.
  No larger font, and no fonts of the computer: a picture looks the same everywhere.

**Design:**

- **Where it is set:** a section "Labels" in the panel "Style" of a vector layer: the column, or the height, to label by ("None" by default), the
  size of the text, and its colour. Every label has a thin outline in a colour that stands out against its own, so that it reads on any ground.
- **Part of `VectorStyle`,** so that style files, projects, `picture --style` and Python's `VectorStyle` carry it, with no new option on the command
  line. A style file without it reads as before. Projects stay version 3, which nothing released has written yet.
- **Drawn by the core,** in two steps that are kept apart: where each label goes (text, place, direction, height), then printing it. Window,
  pictures and Python show the same.
- **In the window, labels are drawn for the view at its own scale, and not into the tiles.** Checked in `app/tiles.rs`: tiles are shown at 53 to
  100 % of their size between the steps of zooming, so text in them would shrink and jump. One picture for each labelled layer, drawn in a job
  when the view rests, and moved with the map until the next is ready. It keeps the layer's place in the order and its opacity. Pictures and
  Python draw at their own scale anyway.
- **Where a label goes:** beside a point; inside a polygon, at a place that is surely inside it; along a line, at the middle of its part in view.
  Which labels are left out must not depend on the order of drawing: lower feature numbers first, as shapes are drawn.
- **Text:** numbers as "Results" shows them. A label is cut at a fixed length, control characters are dropped, a text of several lines shows its
  first. Left to right only.
- **Limits (files are untrusted):** the number of labels in a view is bounded, and so is the length of each.
- **The letters:** `skrifa` reads their outlines from the font, and our own `ink.rs` fills them, so no rasteriser comes in. Vetted on 2026-12-19
  from crates.io and GitHub (googlefonts/fontations): MIT or Apache-2.0; 17 releases in 12 months, the newest 0.50.0 of 2026-11-10; last commit
  2026-12-18; no advisory on GitHub (rustsec has no page for it); its README names Chromium, Skia, Servo, Typst and egui as users. It is in the
  program already through egui, as 0.49.0, which the core pins too. It brings `read-fonts`, `bytemuck`, `once_cell`, `smallvec` and `yoke`, all
  in the lock file already. Not chosen: `ttf-parser` (its README: maintenance mode, and recommends `skrifa`), `ab_glyph` (a second reader beside
  the one we have). Our own reader of TrueType was weighed and is not small: outlines, composite glyphs, the tables of widths and of characters.
- **The font:** Ubuntu Light, which the window uses and whose licence `THIRD-PARTY.txt` carries. The core takes it from `epaint_default_fonts`
  (a crate of files only) or holds its own copy: to see in step 1 which keeps the Python package smaller. It grows by about 360 KB.
- **For the later 3D view:** the list of labels with their places and heights is what a 3D view would stand up over the surface. Printing is
  apart from it, so nothing is built twice.

**Steps:**

1. The core: letters from the font filled by `ink.rs`, checked against a reference (the widths of the font, and a picture of known text);
   labels of points and polygons, leaving out those that overlap; the label in `VectorStyle` and its style file; `picture`.
2. Labels along lines, turned and never upside down.
3. The window: the section "Labels" in the panel "Style", the picture of labels for the view, projects; the real window.
4. Python (`VectorStyle`), the documents, and the runs on Windows and in the Linux container.

**What can go wrong (each gets a test):**

| Case | Expected |
|---|---|
| A letter the font lacks | A box, and the panel says that some letters are missing |
| A text of megabytes, or with control characters | Cut and cleaned, no crash |
| A million points in view | The number of labels is bounded, and drawing stays fast (to measure) |
| The column of the label is gone from the file | No labels, and the layer says which column it misses, as colours do |
| A line that turns back on itself, or is shorter than its text | No label, or a level one: to decide in step 2 from how it looks |
| A polygon with a hole in its middle | The label lies in the polygon, not in the hole |
| A label at the edge of the picture | Cut there, as shapes are |
| A style file from before labels | Read as before, without labels |

### Part 6: GeoPackage

Planned 2026-12-19 with the user, from reading our code and the source of GDAL 3.13.4, which is the version we build.

**Decided by the user, 2026-12-19:**

- **A file with several layers asks with a list.** One layer opens at once. With more, a dialog lists them with their kind and how many features
  each has, all ticked, and the ticked ones become layers of the map. The command line and Python name a layer, and `info` lists them.
- **Rasters inside a GeoPackage are read in this part too** (I had recommended a later part). They are stored as tiles in the database.
- **"Contours" writes a GeoPackage:** a new file with one layer, through `new_file.rs`. Geotiffy never adds a layer to a GeoPackage that exists.
- **Styles are kept beside the file, one for each layer** (`site.gpkg.roads.style.json`). Nothing is written into the GeoPackage.

**What was checked:**

- GDAL's reader (`OGR_ENABLE_DRIVER_GPKG`) needs its SQLite reader and a SQLite with RTree, column metadata and mutexes. The SQLite that PROJ
  brings (`libsqlite3-sys` 0.40.0, bundled) is compiled with all three. No new dependency. GDAL is built again on every system.
- Opened to read, GDAL leaves the schema of the database untrusted (it trusts it only when it opens to write), and it loads extensions only
  when built with `OGR_SQLITE_ALLOW_LOAD_EXTENSIONS`, which we do not set. No Spatialite, no PCRE.
- A database in write-ahead mode gets two files beside it when it is opened, also to read. GDAL can open "immutable", which writes nothing and
  takes no lock. To find out in step 1: what a file shows whose latest changes are still in its `-wal` file, and what we say then.
- Our reader takes the first layer of a file (`dataset.layer(0)` in `features.rs`) and refuses a file over 1 GB. A GeoPackage has many layers
  and is often large while the layer wanted is small: a layer is named, and the limit is on what is read (the memory limit of 1 GB stays).
- Columns other than whole numbers and numbers are text already (dates, true and false). Curves have to be made lines: to check in step 1.
- Raster tiles are JPEG, PNG or WebP for pictures, and PNG of 16 bits or TIFF for heights. We build JPEG, PNG and GeoTIFF. **WebP is not built
  in, and would be a new library (libwebp):** such a raster is refused with a message that says so. Whether to add it is asked only if it is missed.

**Design:**

- **A layer of a file has a name.** `Features::open` takes the name of a layer, `VectorInfo` says it, and `Features::layers(path)` lists what a
  file holds: name, kind of shapes, count, coordinate system, and its rasters. Tables without shapes are left out. For other formats nothing changes.
- **Each layer of the map is one layer of the file,** with its own coordinate system, style and place in the order. Projects keep the name of
  the layer (`layer` in the entry of a vector layer, still version 3), and so does a reload.
- **Command line:** `info site.gpkg` lists the layers; with `--layer roads` it describes one. `picture site.gpkg map.png --layer roads`. A file
  with one layer needs no name; with several and no name, the message lists them. Python: `geotiffy.open_vector(path, layer="roads")`,
  `geotiffy.layers(path)`, `geotiffy.Layer(path, layer="roads")`.
- **Window:** the dialog "Layers of a GeoPackage", built as "Points from a table" is. A project opens its layers without asking.
- **Style beside the file:** `<file>.<layer>.style.json`, for a file with one layer too, so that a second layer added later changes nothing. A
  layer whose name cannot be part of a file name (a slash, a colon and the like, or too long) has no style beside the file, and "Save" says so.
- **Rasters:** a raster of a GeoPackage is a raster layer that is only read: drawn (its zoom levels are its overviews), styled, measured, used by
  the tools, exported. Editing is refused with the reason, and "Export" makes a GeoTIFF of it that can be edited. It is named as the vector
  layers are (`--layer`, `layer=`), and the dialog lists it with them.
- **Writing:** "Contours" with a name that ends in `.gpkg` writes a new GeoPackage, checked by reading it again before it is put in place.
- **Never damage the source:** every GeoPackage is opened immutable, and a test compares the folder and the checksum before and after.
- **Untrusted input:** a database that is no GeoPackage, a broken one, one with a view or a trigger in place of a table, endless columns, a
  layer name of any length, and geometry that is not what its table says, each end as a message.
- **For the later 3D view:** nothing new. Heights of features come through `Features` as for other files.

**Steps:**

1. Build GDAL with SQLite and the GeoPackage reader on Windows and in the Linux container, and measure what the program and the Python package
   grow by. The core reads a named layer and lists layers; the limits; the file untouched; broken files. `info`.
2. Projects, `picture --layer`, Python, and styles for each layer.
3. The window: the dialog, reload, a missing file, "Save" of a style. The real window.
4. "Contours" writes a GeoPackage.
5. Rasters of a GeoPackage in the core, on the command line and in Python.
6. Rasters in the window, the documents, the runs on Linux, and the merge. The Mac builds GDAL anew at its next session: noted for then.

**What can go wrong (each gets a test):**

| What | What should happen |
|---|---|
| A GeoPackage in write-ahead mode, with and without changes still in its `-wal` file | Nothing is written beside it; what is said about the changes is decided in step 1 |
| A file with 500 layers | The list shows them, and nothing is read until layers are chosen |
| A file of 5 GB with one small layer | The layer opens; only what is read counts |
| A layer named `../x`, or with a colon, or 10,000 letters long | It opens under its name; no style file is written outside the folder (path traversal) |
| A database with a trigger or a view that calls functions | Nothing runs: the schema is not trusted |
| A table that says points and holds polygons, or curves | Drawn as what it holds, curves as lines |
| A raster in WebP | A message that names WebP, and the other layers open |
| A project whose layer is no longer in the file | The layer keeps its place and style, and says that the file has no such layer |
| Another program writes the file while it is read | A message, or the file as it was: never a crash |
| "Contours" to a `.gpkg` that exists | The usual question; the old file is replaced whole, never added to |

**Done (2026-12-19):** steps 1 to 6 are built and merged into `main`. Code: `crates/core/src/features.rs` (layers), `package.rs` (rasters and
`Contents`), `lines.rs` (contours to a GeoPackage), `crates/geotiffy/src/app/file_layers.rs` (the dialog) and `files.rs`. Tests:
`crates/core/tests/geopackages.rs`, `crates/geotiffy/tests/command_line.rs`, `app/tests/file_layers.rs`, `crates/python/tests/test_geopackages.py`.
Last run before the merge: Windows 910 of 910, Python 171 passed and 7 skipped; Linux container 907 of 907, Python 177 passed and 1 skipped;
clippy, fmt, ruff, mypy, `cargo deny check` and `cargo xtask notices --check` clean. Not tested: a GeoPackage of 5 GB (too large to write in a test).

- **Step 1, done:** GDAL is built with SQLite and its GeoPackage reader (`crates/gdal-src/build.rs`); `geotiffy.exe` grew by 1.10 MB
  (77,991,936 to 79,087,616 bytes). `Features::open_layer`, `Features::layers`, `Features::can_hold_several`, `FileLayer` and
  `VectorInfo.layer` in `crates/core/src/features.rs`; tests in `crates/core/tests/geopackages.rs` (8) and one for `info` in
  `crates/geotiffy/tests/command_line.rs`. Windows: 896 of 896 tests, clippy and fmt clean. Breaks on purpose: 19, of which 16 noticed, 1 does
  not compile, and 2 change nothing (a database is opened by no other reader anyway; GDAL lists tables with shapes first).
- **Step 2, done:** a vector layer of a project names its layer (`layer` in `LayerContent::Vector` and `MissingLook::Vector`, `"layer"` in
  the project file); `VectorStyle::beside_layer`, `kept_beside_layer` and `of_layer` in `look_file.rs` keep a style as
  `<file>.<layer>.style.json`, and refuse a name with a slash, a colon and the like or of more than 100 letters; `Features::only_layer`;
  `picture --layer`; Python's `geotiffy.layers`, `open_vector(path, layer=)`, `Layer(path, layer=)`, `Vector.layer` and `FileLayer`. The window
  passes the name of a project's layer through on opening, reloading and "Save" of a style, and has no dialog yet. Tests: two more in
  `crates/core/tests/geopackages.rs`, one in `command_line.rs`, and `crates/python/tests/test_geopackages.py`, which writes its GeoPackage
  with Python's own `sqlite3`, so a file of another writer is read too. Windows: 899 of 899, clippy and fmt clean; Python 170 passed, 7
  skipped, ruff and mypy clean. Breaks on purpose: 13 in Rust and 3 in Python, all noticed. The Python extension grew by 1.13 MB
  (58,086,912 to 59,218,944 bytes).
- **Step 3, done:** the dialog "Layers of a GeoPackage" (`crates/geotiffy/src/app/file_layers.rs`): the layers of a file are listed in a
  job; one layer opens at once, several are asked about with all ticked ("Tick all", "Tick none", "Add 2 layers", "Cancel"), and the chosen
  ones are opened one after the other, each a layer of the map under its own name. A second file waits for the answer. A project opens its
  layers without asking; a reload reads the same layer; a layer that the file has lost says so and keeps its place in a project; "Save" of
  a style writes `<file>.<layer>.style.json`, or says that the name cannot be part of a file name. Tests: three in
  `crates/geotiffy/src/app/tests/file_layers.rs`. Windows: 902 of 902, clippy and fmt clean. Breaks on purpose: 16, of which 15 noticed
  (4 after cases were added) and one showed a line that was not needed, which is gone. Real window: the dialog on a file with three
  layers, and a file with one layer on the map, exit code 0x0 both times.
- **Step 4, done:** `LineFile::GeoPackage` in `crates/core/src/lines.rs`: "Contours" in the window ("File:" has "GeoPackage"),
  `geotiffy contours ground.tif lines.gpkg` and Python's `raster.contours("lines.gpkg", ...)` write a new GeoPackage through `new_file.rs`,
  with the lines as its only layer `contours`, the height in the column `ELEV` and in each point, in the coordinate system of the raster;
  it is read again before it takes its name. One that exists is replaced whole after the usual question (`--overwrite`), and refused while
  another program has changes to the old one that it has not written (`refuse_unwritten_changes`): SQLite would take what lies in its
  `-wal` or `-journal` file for changes to the new file. In the window the result is on the map at once, as the layer "contours". Tests:
  one more in `crates/core/tests/geopackages.rs`, and the tests of contours in the core, the command line, the window and Python take a
  `.gpkg` too. Windows: 903 of 903, clippy and fmt clean; Python 170 passed, 7 skipped, ruff and mypy clean. Breaks on purpose: 7, all
  noticed. Measured once, with our own crates not optimised: 680 MB of lines took 29 s as a GeoPackage and 15 s as a Shapefile. The real
  window is looked at again in step 6: here it gained one entry of a list.
- **Step 5, done:** the rasters of a GeoPackage in the core (`crates/core/src/package.rs`), on the command line and in Python.
  `Raster::open_layer(path, name)` and `Raster::layers(path)`; `RasterInfo.layer`; `Contents::of(path)` lists layers and rasters together and
  says whether a name is a raster. `info` lists `rasters` and describes one with `--layer`; `stats`, `convert` and `picture` take `--layer`; a
  GeoPackage with a single raster is a source for every command. A project names the raster in `layer` beside `file` and `style`, and its
  style is kept in `site.gpkg.<name>.style.json`. Python: `geotiffy.rasters`, `geotiffy.open(path, layer=)`, `raster.layer`,
  `Layer(path, layer=)` and `Layer(raster)`. Tests: five in `crates/core/tests/geopackages.rs`, one in `crates/geotiffy/tests/command_line.rs`,
  one in `crates/python/tests/test_geopackages.py` (its raster is written with Python's `sqlite3`, not by the engine), and the guide's example.
  Windows: 909 of 909, clippy and fmt clean; Python 171 passed, 7 skipped, ruff and mypy clean. Breaks on purpose: 17 in Rust, of which 3 went
  unnoticed at first and got tests (a GeoPackage that holds only a raster, and no question about overviews for a huge one), and 4 in Python, all noticed.
- **Step 6, done:** the rasters of a GeoPackage in the window. The dialog "Layers of a GeoPackage" lists them after the layers
  ("raster, 300 x 200 pixels, 1 band, WGS 84 / UTM zone 31N"), from `Contents::of`; the ticked rasters are added first, so that points, lines
  and polygons lie on top. A file that holds one raster and nothing else opens at once. The layer has the name of the raster, and
  `LayerFile` (`app/files.rs`) carries it, so the map, every tool, "Save" of a style (`site.gpkg.<name>.style.json`), pictures and projects
  read that raster; `MissingLook::Raster` keeps it for a layer whose raster is gone. "Edit" says "a raster of a GeoPackage is only read:
  convert it to a GeoTIFF file, and edit that", and no overviews are asked for. Tests: one in `app/tests/file_layers.rs`, more in two core
  tests. Windows: 910 of 910, clippy and fmt clean, `cargo deny check` and `cargo xtask notices --check` fine. Breaks on purpose: 15, of which
  one went unnoticed at first and got a test (the style of the only raster of a file). Real window: the skill `check-window` has
  `make_geopackage.py` (written by rasterio's GDAL, so by another program) and `geopackage.ps1`; dialog, layers and the panel "Edit" looked at.
  The first look showed the points under the rasters, which is why rasters are now added first.
- **Found in step 5:**
  - GDAL's GeoPackage reader reports a tile it cannot make out ("Cannot parse tile data"), gives an empty tile and says the read went well.
    `engine::read_outcome` now makes any failure that GDAL reported during a read an error, for every format.
  - Such a raster is only read: `Editing::start` and `build_overviews` refuse it with the way out (convert it to a GeoTIFF file), and
    `needs_overviews` is never true for one, since nothing is written beside a GeoPackage.
  - Tiles that are WebP pictures are refused with a message (the extension is named in the file, or a tile begins as one): reading them
    needs libwebp, a new library to build in, which is the user's decision if it is ever wanted.
  - A raster that claims 1e9 x 1e9 pixels opens, and a read takes the memory of what is read. A name is only ever between quotes in SQL.
  - A GeoPackage that holds both needs a name for `picture`, also when it has one layer and one raster: the message lists both kinds.
  - Only `info`, `stats`, `convert` and `picture` take `--layer` for a raster. The other commands read a GeoPackage with one raster.
- **Found in step 1:**
  - A database is opened with `IMMUTABLE=YES`: without it, SQLite makes `-wal` and `-shm` files beside a database in write-ahead mode, and
    GDAL opens the database to write when it closes it, to take them away again.
  - Opened so, the changes that another program has not put into the file yet are not seen. So a GeoPackage with a `-wal` file that is not
    empty, or a `-journal` file that begins as an unfinished one does, is refused: "another program has not finished writing its changes to
    it: close it there, or open it there and close it". This happens when the file is being edited in QGIS at the same time.
  - A view that calls one of GDAL's functions does run it (the schema is trusted that far): one that writes fails with "attempt to write a
    readonly database", and the file stays as it was. Such a layer is listed, and the others open.
  - Curves were lines already: `engine.rs` asks GDAL for that. Tables without shapes are left out. An empty GeoPackage says "it holds no
    points, lines or polygons". GDAL writes no layer name with signs such as a slash, and reads them.
  - `info` on a GeoPackage always lists its layers unless `--layer` is given, also when there is one, so that scripts get one form.
  - The limit of 1 GB on the file does not apply to a GeoPackage (the limit on memory does). A file of 5 GB has no test: too large to write in one.

### Part 7: KML, KMZ and GPX

Planned 2026-12-20 with the user, from reading our code and the source of GDAL 3.13.4.

**Checked 2026-12-20 (GDAL's source, GitHub, crates.io):**

- GDAL reads KML and GPX only with Expat (`ogr/ogrsf_frmts/kml/CMakeLists.txt`, `gpx/CMakeLists.txt`); without it our build reads neither.
  Expat is not part of GDAL: it would be one more C library to download and build. Its state: MIT, active (commits on 2026-12-18), last
  release 2.11.0 on 2026-11-23, 11 releases in the past year, two of them for a vulnerability (CVE-2026-72522 in 2.8.3, CVE-2026-93990 in 2.8.5).
- GDAL's KML reader gives each feature only `Name` and `Description` (`ogrkmllayer.cpp`): what a file keeps in `ExtendedData` is lost.
  It does not open a KMZ; LibKML does, which is a large library of its own.
- **quick-xml** (github.com/tafia/quick-xml): MIT, commits on 2026-12-19, last release 0.42.0 on 2026-08-22, one main maintainer
  (Mingun, 1,169 commits) and two others, 95 open issues that get answers. Needs only `memchr`. It expands no entities of a DTD, so a
  "billion laughs" file cannot grow. **0.41.0 is already in `Cargo.lock`** (egui's Wayland code on Linux), so `cargo deny` checks it: we pin
  `=0.41.0`, one copy. A panic in `Text::trimmed()` was fixed on 2026-12-13 and is in no release yet: our reader does not call it.
- KMZ is a zip. GDAL reads inside zips (`/vsizip/`) with the zlib it has for PNG, so nothing new is needed for it.
- Turned rasters are drawn already: `sheets.rs` warps a raster that is not upright.

**Decided by the user, 2026-12-20:**

- **Our own reader in Rust, with quick-xml** (I recommended it), and KMZ read through GDAL's zip reader. Not Expat.
- **Each folder of a KML is a layer** (I recommended it), listed in the dialog of part 6. A file without folders opens at once.
- **The colours of a KML are its starting look** (I had recommended leaving them for later): each feature is drawn in the colour and width
  its file gives, until another style is chosen in the panel "Style".
- **The pictures of a KMZ (GroundOverlay) are raster layers** (I had recommended leaving them for later), only read, as the rasters of a GeoPackage.

**Design:**

- **One reader of XML events** (`crates/core/src/features/xml.rs`, or as it turns out) under the readers of KML and GPX, which fill
  `Features` from memory as the reader of tables does. Limits as for other files: 1 GB of file (or of what is read from a KMZ), 1 GB of memory,
  4,096 columns; and a depth of 100 nested elements. A file beyond them is refused with the limit named.
- **KML:** points, lines, polygons with holes, `MultiGeometry`, and Google's `gx:Track` and `gx:MultiTrack` as lines. Columns: name,
  description, time (`TimeStamp`, `TimeSpan`) and each value of `ExtendedData` (`Data` and `SchemaData`), as numbers where every value is
  one. A folder that holds places is a layer, named by its folders from the top ("Survey - Control points", made unique with " (2)"); the
  places outside any folder are a layer named after the document. `NetworkLink` is never followed: it is counted, and `info` says so.
- **GPX:** the layers `waypoints`, `routes`, `tracks` (one line for each track, its segments as parts) and `track_points` (each with its time,
  so it can be coloured by it), each with what the file gives (name, description, time, and the values of `extensions` as columns).
  Empty ones are left out.
- **Heights:** GPX's `ele` is a height. In KML a height counts only with `altitudeMode` `absolute`; otherwise the file lays the feature on the
  ground, and the column `altitudeMode` keeps what it said. This is what the later 3D view needs as well.
- **KMZ:** its main KML (`doc.kml`, or else the first `.kml` at its top) is read through GDAL's zip reader, never unpacked to disk. Reading
  stops at the limit, whatever the zip says about sizes (a zip bomb).
- **Colours of a KML** (`ColourBy::File`, "As the file says" in the panel "Style"): each feature takes from its `Style` (in the place, or
  named by `styleUrl` in the same file, through a `StyleMap`'s normal style) the colour and width of its lines, the colour and opacity of
  its fill, whether it is filled and outlined, and the colour of its icon. Icons are not drawn: points take the shape from the panel. A
  feature without a style has the colour of the layer. A KML layer with styles starts so; style files, projects, pictures and Python keep it.
- **Pictures (GroundOverlay):** each is a raster layer named by the overlay, listed in the dialog after the layers, and by `info`. Its
  picture is inside the KMZ, or a file in the folder of a KML or below it; any other place, and web addresses, are refused with a message.
  It lies where its `LatLonBox` says, in WGS 84, turned by its `rotation`. It is only read: "Edit" and overviews refuse it as for a GeoPackage,
  and "Export" makes a GeoTIFF. A `gx:LatLonQuad` (four free corners) is refused with a message that names it.
- **Command line and Python** as for GeoPackage: `info` lists layers and pictures, `--layer` names one, `geotiffy.layers`, `geotiffy.rasters`,
  `open_vector(path, layer=)`, `open(path, layer=)`. Styles beside the file, one for each layer (`site.kml.roads.style.json`). Projects keep the name.
- **For the later 3D view:** the heights and `altitudeMode` as above; nothing else.

**What can go wrong (each gets a test):**

| What | What should happen |
|---|---|
| A DOCTYPE that declares entities, also "billion laughs" | Refused with a message; nothing grows |
| An entity that names a file or an address (XXE) | Nothing is read or fetched |
| A KMZ whose zip says little and unpacks to gigabytes | Reading stops at the limit, with a message |
| A picture or link at `../../x.jpg`, an absolute path or `http://...` | Refused with a message (path traversal, SSRF); the other layers open |
| Elements nested 100,000 deep, or a coordinate list of 2 GB in one element | A message, no crash and no stack overflow |
| Broken XML, text in another encoding, numbers that are no numbers | A message, or the feature counted as without a place |
| A place with no geometry, or a polygon that does not close | Counted as without a place; closed as other readers do |
| A style named in another file, or a `StyleMap` that names itself | The colour of the layer; nothing is fetched, no loop |
| Two folders of the same name | Two layers, the second with " (2)" |
| A project whose folder is gone from the file | The layer keeps its place and style, and says so |
| The file is not changed | Its checksum and folder are as before |

**Steps:**

1. The reader in the core: KML, KMZ and GPX, folders and GPX's layers, columns, heights, limits and the hostile files above; `info` and
   `Contents::of`. quick-xml added.
2. Projects, `picture --layer`, Python, styles beside the file for each layer, and the window (the dialog for KML and GPX; the real window).
3. The colours of a KML: reading styles, `ColourBy::File`, the panel "Style", style files, projects, pictures and Python.
4. The pictures of a KMZ as rasters: in the core, on the command line, in Python and in the window.
5. The documents, the runs on Linux, and the merge.

- **Step 1, done (2026-12-20):** the reader in the core: `crates/core/src/features/markup.rs` (the text of a file, inside a KMZ too, the
  events of XML, `Features` from what was read), `markup/kml.rs` and `markup/gpx.rs`. `Features::layers`, `open_layer`, `only_layer`,
  `can_hold_several` and `Contents::of` take KML, KMZ and GPX; `VectorInfo.links` counts the links that are never followed, and
  `Contents.format` names the kind of file. `info` lists them ("Kind KML"), and describes one layer with `--layer`, with "Links" and
  `"links"` in its JSON. quick-xml 0.41.0 is added, the copy that was in `Cargo.lock` already. Tests: 7 in `crates/core/tests/kml_and_gpx.rs`,
  one in `features/markup.rs` and one in `crates/geotiffy/tests/command_line.rs`; `test_files::write_zip` writes KMZ files. Windows: 919 of
  919, clippy and fmt clean. Breaks on purpose: 18, all noticed, after two cases were added (a `doc.kml` that is not the first file of the
  zip, and the holes of an outline that is too far away).
- **Found in step 1:**
  - GDAL does not trust the size that a zip says a file has: it unpacked 64 MB of a file that said 100 bytes. Our own limit (1 GB of KML)
    is what stops a zip bomb; GDAL refuses only files whose stated sizes differ more than 1,032 times.
  - GDAL reads a zip by `/vsizip/{file}/entry`, so a folder named `old.zip` is no trouble; a name with braces that do not pair is refused
    with a message.
- **Step 2, done (2026-12-20):** the command line names KML, KMZ and GPX (`--layer` of `info` and `picture`), and `picture --layer`
  draws a folder in the style kept beside the file for it (`site.kml.East.style.json`, also for a KMZ). The dialog of part 6 says
  "Layers of a KML file" (or KMZ, GPX), from `Contents.format`. Python: `Vector.link_count`, and the documents name KML, KMZ and GPX.
  Tests: one on the command line, one in the window (folders, GPX's kinds, a style saved under a folder's name, a project, a folder
  gone from the file, a KMZ with one folder), 4 in `crates/python/tests/test_kml.py`. Windows: 921 of 921, Python 175 passed, clippy,
  fmt, ruff and mypy clean. Breaks on purpose: 4, all noticed. The real window: the dialog for a KML and a GPX, and their layers on the
  map (`markup.ps1` and `make_markup.py` in the skill `check-window`).
- **Found in step 2,** both older than this part (on `main` too), fixed on the branch `fix-fill-and-first-view`, merged into `main` and
  into `vector-kml` (2026-12-20; a test each, both seen to fail, and the real window shows them right):
  - In the window, a tile of a vector layer that lies wholly inside a polygon, with none of its outline in it, is left unfilled: a
    hole in the fill. `Tile::side` drops what lies right of a tile, and `Ink::fill` then adds up only the columns that sides touched.
    The picture of the command line is right, since it is one tile.
  - Layers added by the dialog open one after the other, and the first one sets the view: a GPX whose waypoints are one point opens
    at 1:36 on it. Now, once all have opened, the map shows them whole; a map that already shows something keeps its view.
- **Step 3, done (2026-12-20):** the colours of a KML. The reader takes each place's `Style` (its own, or one named by `styleUrl` in the
  same file, through a `StyleMap`'s normal pair, up to 8 maps deep), and `Features::look` gives it as a `FileLook` (line colour and width,
  fill colour, filled, outlined, icon colour); `VectorInfo.styled` counts the places with one (`"styled"` in `info`'s JSON, "Styled" in
  its text). `ColourBy::File` draws each feature so, and the layer's own style where the file says nothing; a style file keeps it as
  `{"from_file": true}`. A KML or KMZ starts with it on the command line and in Python (`VectorStyle::nth_for`); in the window only when
  some place has a look. The panel "Style" offers "As the file says", and the legend names it. `VectorStyle.look_scale` makes the widths
  of the file grow with the window's scale, as the layer's do. Python: `Vector.styled_count`. Tests: one in `kml_and_gpx.rs`, one for
  drawing in `placed_features.rs`, two in `look_file.rs`, one on the command line, one in the window, one in `test_kml.py`, and the
  scale in `app/tests/vectors.rs`. Windows: 926 of 926, Python 176 passed, clippy and fmt clean. Breaks on purpose: 16, all noticed
  (two only after the test's line was made half covering and a tile's reach was checked). The real window: the field of `make_markup.py`
  filled half green with its yellow outline 4 pixels wide, "As the file says" under the layer.
- **Step 4, done (2026-12-20):** the pictures of a KML or KMZ (`GroundOverlay`) are read-only rasters. The reader keeps
  each overlay's name, `href`, `LatLonBox` and rotation, and whether it has a `gx:LatLonQuad` (`markup/kml.rs`); one pass lists layers and
  pictures together (`markup::listed`), each picture named by its overlay, or else its picture's file, told apart from the layers and
  from each other by " (2)". `crates/core/src/ground_pictures.rs` opens the picture (PNG, JPEG or TIFF only) inside the KMZ, or in the
  KML's folder or below it after following links, and lays it in WGS 84 by an in-memory VRT turned about its middle against the clock; a
  box across 180 degrees keeps its west side. `Contents::of`, `Contents::names_raster`, `Raster::layers` and `Raster::open_layer` take
  them, so `info`, `picture`, `convert`, `stats`, Python (`geotiffy.rasters`, `geotiffy.open(path, layer=)`), projects and the dialog of
  the window do too. Refused with a message: a web address (never fetched), a path outside the file (`..`, rooted, a drive, a link that
  leads out), `gx:LatLonQuad`, a box that is missing or no place on the earth, other kinds of picture. "Edit" and overviews refuse it
  ("a raster of a KMZ is only read"). Found on the way: a VRT copy keeps a pointer to its source, which GDAL closed under it (a crash):
  `Raster` now keeps the picture open beneath it (`_beneath`), closed after it.
  Tests: two in `kml_and_gpx.rs`, one on the command line, one in the window, one in `test_kml.py`; `test_files::png`. Windows: 930 of
  930, Python 177 passed, clippy, fmt, ruff and mypy clean. Breaks on purpose: 24, all noticed; the check for a link that leads out of the folder is tested
  only on Linux, where a test can make a link, and was seen there in step 5. The real window: the dialog lists the picture, and
  the map shows it turned the right way under the folders (`make_markup.py` writes `site.kmz`).
- **Step 5, done (2026-12-20):** the documents: README, CHANGELOG, `docs/command-line.md` (KML, KMZ and GPX, their pictures, `links`,
  `styled`, `--layer`, `{"from_file": true}`) and `docs/python.md`. Linux (el9 container): 927 of 927, Python 183 passed; the check for a
  link that leads out of the folder failed there when broken, so all 24 breaks of step 4 were seen. `cargo deny` and the notices clean.
  Merged into `main`.

### Part 8: polygon layers in the tools

Planned 2026-12-20 with the user, from reading our code.

**What there is today:** "Export" ("Keep:"), "Edit" ("Where:"), and "Zones" ("Zones:") and "Volume" ("Within:") in the panel "Analyse" each offer
"The polygons of a file". They, `--polygons` of `convert`, `edit`, `zones` and `volume`, and `polygons=` in Python all use one loader of their own
(`Outlines::load` and `Cut::load` in `crates/core/src/cut.rs`): GeoJSON and Shapefile only, at most 256 MB and 2 million corners, and a file with
any point or line is refused ("it holds points or lines, and only polygons have an inside").

**Decided by the user, 2026-12-20:**

- **Every format the map opens** (I recommended it): files of polygons are read through the map's reader (`Features`), so GeoPackage, KML,
  KMZ and DXF work too, not only GeoJSON and Shapefile. For a file with several layers, the window asks which one as when opening, the command
  line takes `--polygons-layer NAME`, and Python's `polygons=` also takes a vector from `open_vector(path, layer=)`.
- **Polygons are used, the rest is counted** (I recommended it): a layer or file that holds points or lines beside its polygons is used for its
  polygons, and the panel, the command line and Python say how many features without polygons were left out.

**Design:**

- **Core:** one conversion from `Features` to `Outlines` (each feature with polygons is one outline, named by a column or by its number among all
  features, as now), in the layer's coordinate system: the file's own, or the one assumed for it. `Outlines::load` and `Cut::load` read through
  `Features`, with a layer name. The limit of 2 million corners stays, counted over the polygons only, with a message that names it; the limit of
  the file becomes that of `Features` (1 GB). How long the tools take near the limit is measured in step 1. A file that names no coordinate
  system is still refused on the command line and in Python; a layer of the map has its assumed one.
- **Window:** each of the four lists gets "The polygons of a layer", beside "The polygons of a file", with a "Layer:" pick of the map's vector
  layers that hold polygons, hidden or not. It is listed before "The polygons of a file". Without one, it says so, as "Zones" does when there is
  no other layer. "Zones" and "Volume" offer the layer's columns under "Names:". The features already in memory are used, never read again. A
  layer that changes or is removed while a tool runs stops it, with the message rasters get.
- **Command line and Python:** `--polygons-layer NAME` for `convert`, `edit`, `zones` and `volume`; `polygons=` takes a path or a vector. The
  messages and JSON say how many features were left out.
- **For the later 3D view:** the conversion is in the core and uses the layer's own coordinates, so a 3D view can offer the same layers. Nothing else.

**Steps:**

1. Core: the conversion, the loader through `Features`, the count of what is left out, the measurement near the limit. Tests.
2. Window: "The polygons of a layer" in the four tools, and other formats under "The polygons of a file". Tests, and the skill `check-window`.
3. Command line and Python, the documents, the Linux run, the merge.

**Progress** (branch `vector-polygons`):

- **Step 1, done (2026-12-20):** `Outlines::of_features`, and `Outlines::load` and `Cut::load` through `Features` with a layer name
  (`crates/core/src/cut.rs`). A raster's name given as the layer says so. Tests in `crates/core/tests/polygon_layers.rs`; the tests of
  "Export", "Edit", "Zones" and "Volume" pass unchanged, but for the messages of `exporting.rs`, which now say what a file holds.
  Breaks on purpose: 11, all noticed. Measured on Windows, a raster of 8,000 x 8,000 pixels and a circle of polygons:

  | Corners | `zones` | `volume` | `convert` | `edit` |
  |---|---|---|---|---|
  | 1,000 | 0.59 s | 0.47 s | 1.00 s | 0.66 s |
  | 200,000 | 0.80 s | 0.71 s | 1.22 s | |
  | 1,999,000 | 2.87 s | 2.76 s | 3.30 s | 4.10 s |

  So the limit of 2 million corners stays as it is.
  Windows: 934 of 934, Python 177 passed, clippy and fmt clean. Next: step 2, the window.
- **Step 2, done (2026-12-20):** `app/polygon_choice.rs` holds
  the choice of the four tools: "The polygons of a layer" with "Layer:", read in a job from the features in memory and read again when the
  layer is, and "The polygons of a file", which now takes GeoJSON, Shapefile, GeoPackage, KML, KMZ and DXF. A file with several layers that
  can hold polygons asks which one (`PolygonLayersDialog` in `app/file_layers.rs`); with one such layer it is taken, with none it is refused.
  "Zones" and "Volume" stop when their layer of polygons is read again or removed, and the message names that layer. "Export" and "Edit"
  keep the polygons they had when they were read. Tests: `zones_are_the_polygons_of_a_layer_and_stop_when_it_is_read_again` and
  `a_volume_is_measured_inside_the_polygons_of_a_layer_as_inside_those_of_its_file` (`tests/analysing.rs`),
  `the_polygons_of_a_layer_are_exported_and_a_map_without_one_says_so` (`tests/exporting.rs`),
  `the_polygons_of_a_layer_lose_their_data_as_they_are_when_the_pixels_change` (`tests/editing.rs`) and
  `a_file_with_several_layers_of_polygons_asks_which_one_a_tool_takes` (`tests/file_layers.rs`). The skill `check-window` has
  `polygon-layers.ps1`, seen on Windows: the four tools with "Layer: fields", the note of 2 features left out, the zones and volumes of the
  three fields, exit code 0. Breaks on purpose: 10, all noticed. Windows 940 of 940, clippy and fmt clean. Next: step 3, the command line
  and Python.
- **Step 3, done (2026-12-20):** `--polygons-layer NAME` for `convert` (and the commands that share its
  options), `edit`, `zones` and `volume`, through `convert::polygons`, which writes the note of features left out; `left_out` in the JSON
  of `zones` and `volume`. Python's `polygons=` takes a path or a `Vector` (`to_polygons` in `_basics.py`); the bindings read polygons
  through `read_polygons` in `crates/python/src/lib.rs`, which has Python warn with `geotiffy.LeftOutFeatures` at the script's line.
  A DXF is refused as a file of polygons everywhere, since it names no coordinate system; the window no longer offers it. Tests:
  `polygons_come_from_a_named_layer_and_features_without_them_are_counted` (`crates/geotiffy/tests/command_line.rs`) and
  `test_polygons_come_from_a_layer_and_what_has_no_inside_is_left_out_with_a_warning` (`test_measuring.py`). Breaks: 7, all noticed.
  Windows 941 of 941, Python 178 passed; Linux (el9 container) 938 of 938, Python 184 passed. `cargo deny` and the notices clean.
  Documents: `docs/command-line.md`, `docs/python.md`, README, CHANGELOG. Merged into `main`.
- **Found on the way, older than this part, fixed (2026-12-20, branch `fix-vector-open-messages`, merged into `main`):** the `gdal` crate
  clears GDAL's message when a file cannot be opened, so every vector file that GDAL refused was said to be no GeoJSON, Shapefile, DXF or
  GeoPackage. Such as a feature of GeoJSON that GDAL reckons needs more than 200 MB (about 1.3 million corners in one feature). Vector files
  now open through `engine::open_read_only`, which keeps the first error GDAL reports (`At line 1, character 44: Unterminated object`,
  `GeoJSON object too complex/large`). Test in `crates/core/tests/features.rs`, seen to fail with the old code and with the last error
  instead of the first. Windows 931 of 931, Python 177.

**What can go wrong (each gets a test):**

| What | What should happen |
|---|---|
| A layer or file with points and lines beside polygons | Its polygons are used, and how many features were left out is said |
| A layer or file without polygons | The layer is not offered; the file is refused with "it holds no polygons" |
| More than 2 million corners of polygons | Refused with the limit named |
| A file with several layers and none named | The message names the layers |
| A layer without a coordinate system of its own | Its assumed one is used |
| A layer that changes or is removed while a tool runs | The tool stops with a message |
| Polygons that the raster's coordinate system cannot show | The message of today |
| GeoJSON and Shapefile, as today | The same results, pixel for pixel |
| A KMZ's picture, or a table of points, named as polygons | A message that says what it holds |

### Decided by the user, 2026-12-17

- **KML, KMZ and GPX** come in this phase.
- **A table of all features** comes with editing. Until then clicks and labels show what a feature holds.
- **The tools take polygon layers of the map** too, beside the polygons of a file: "Export", "Edit", and "Zones" and "Volume" in the panel "Analyse". The whole layer
  is used, since features can be selected only with editing.

### What can go wrong (each gets a test)

| What | What happens |
|---|---|
| A damaged or huge file, also a huge `.dbf` beside a small `.shp` | A message that names the limit, no crash |
| A small DXF that repeats a block millions of times | It ends. To be tried before DXF is allowed |
| A GeoJSON that names an address on the web as its coordinate system | Nothing is fetched |
| A single point, or an exactly level line | It is drawn, and "Zoom to" works |
| Points and lines across the edges of tiles | No seams |
| A feature that the map's coordinate system cannot show | The others are drawn, and the layer says how many are missing |
| A project whose vector file is gone | It keeps its place and style, as rasters do |
| Saving a project, or a picture, with a vector layer | The layer is in it. Three places in the window would leave it out without a warning from the compiler |
| Opening a GeoPackage | Its folder and checksum are as before |
| `zones` and `volume`, which read polygons today | They give the same results and accept the same files |

## Later: 3D

Asked by the user on 2026-12-19. Not planned, not sized by measurement: what follows is from reading our code and from general knowledge of the formats,
and each library and approach has to be researched and vetted from primary sources before any of it is planned.

**Today:** an elevation raster is 2.5D data already (one height for each pixel), and hillshade, contours, profiles and volumes work on it. Vector files keep
their heights. Only the view is flat.

| What | Guessed size | What it needs |
|---|---|---|
| A 3D view of a surface: an elevation raster tilted and turned, with an orthophoto or a style draped over it | One phase | A second way to draw the map, on the graphics card. Reading, tiles, overviews and styles are reused |
| Rasters with more dimensions (NetCDF, HDF5: steps in time, levels of depth) | A small to medium phase | More GDAL drivers, which bring C libraries into our build, and a way to choose the time or level |
| Point clouds (LAS, LAZ, COPC, E57) | Two to three phases | A reader, a data model with levels of detail, the 3D view, and tools (classes, a surface from points) |
| Meshes and 3D tiles (OBJ, PLY, glTF, 3D Tiles) | Two to three phases, viewing only | Readers, textures, the 3D view, and a place on the earth, which these files often lack |

The 3D view of a surface comes first: it is the smallest, it makes volumes, water and sight and the change between surveys clearer, and the others need it.

**To research and vet before planning:**

- Which renderer the window uses today (eframe 0.38: wgpu or glow), and how custom drawing on the graphics card goes into an egui panel with it.
- How the surface is drawn larger than memory: a mesh for each tile from the overviews, with levels of detail, and what the seams between tiles need.
- How 3D drawing is tested: the tests draw without a window, so what a real graphics card does shows only in the checks of the skill `check-window`,
  on Windows, Linux and macOS.
- Point clouds: libraries in Rust for LAS, LAZ and COPC, each vetted (upkeep, licence, what it brings). PDAL is large C++, against "one file to run".
  Plain LAS and LAZ need an index built at first opening, as rasters get overviews; COPC has one.
- Meshes: readers for glTF, OBJ and PLY, and what 3D Tiles needs beyond them.
- NetCDF and HDF5: what their libraries add to the build and to the size of the program, and their licences.

**Researched on 2026-12-20** (the planning pass; from the sources of the crates we build, in the cargo registry, and from crates.io and GitHub):

- **Drawing.** The window draws with wgpu 30.0.2 through egui-wgpu 0.38.0. Egui's own render pass has no depth buffer unless the whole window asks for
  one (`depth_stencil_format`, `None` by default, in egui-wgpu's `renderer.rs`), and MSAA is for the whole window. The test renderer of egui_kittest 0.38 has
  neither (`wgpu.rs`: one sample, no depth). So: draw the 3D view into textures of our own (colour, depth, MSAA if wanted, our own background) in
  the `prepare` step of a paint callback, and show the result as an image in the panel. That works in the tests as in the window, and leaves egui alone.
- **Terrain.** Chunked LOD on the tiles of the 2D map: each tile a grid of heights at the overview that suits it (a new `heights()` beside
  `PlacedRaster::draw`, which picks the overview already), with a border of one sample and skirts against cracks; the heights in a texture over one
  shared mesh, exaggeration as a number given to the shader; the tile's picture from `draw_map` draped over it, so styles and vectors on the ground come
  free. Coordinates relative to a centre near the view, f64 on the CPU and f32 on the card. CDLOD and geomipmapping were weighed: the first needs more,
  the second assumes terrain that fits in memory.
- **Picking.** On the CPU in f64: a ray, narrowed by each tile's lowest and highest height, then the triangles of the cells it crosses. `View::to_map`
  (`app/view.rs`, used in 8 files) becomes an answer that can be "nothing there".
- **Vectors at their heights.** Real geometry: lines widened in the shader (wgpu draws lines one pixel wide), TIN triangles as they are, the faces of
  polyhedral surfaces triangulated. Vectors on the ground come with the draped picture.
- **Sky and space.** A triangle over the whole view drawn first, at the far depth, coloured by the direction of view: the place for background themes.
- **Testing.** Today no test renders: the test renderer starts at the first `render` call, which nothing calls, and the el9 image has no Mesa. Software
  adapters exist: WARP for DirectX 12, llvmpipe and lavapipe on Linux, and kittest prefers them. Whether AlmaLinux 9 ships lavapipe, and whether WARP is
  on this machine, is not checked.
- **Crates** (2026-12-20, none in our build yet): glam 0.34.3 (2026-11-08, MIT or Apache-2.0, one owner and about 100 contributors, pre-1.0 and breaks
  between minor versions) or about 200 lines of our own matrices; georust's earcut 0.4.12 (2026-11-02, MIT or Apache-2.0, two owners) for
  polygons, but it has `unsafe` code with two open issues, which matters for untrusted files, so our own ear clipping is to be weighed; earcutr is
  deprecated and archived. Not vetted: nalgebra, spade, kittest's `snapshot` feature.

**The 3D trial must show:** the view in a panel on DirectX 12, on WARP, in WSL with Mesa and on the Mac, through resizes; a test that renders on a software
adapter and compares the picture with a written tolerance (Mesa in the el9 image needs the user's yes); one level of tiles with skirts and drape and no
cracks, with the time of a frame at 1200 x 800 measured; a UTM file without jitter, and a file in degrees with its sides in metres; a click whose
height matches the file's. Heights are read as the nearest pixel today, which may look stepped in 3D.

**What it means for phases designed before it** (to be said again in each plan):

- A layer keeps what a 3D view would need: heights with the features (as `Features` does), and for computed layers the surface they belong to.
- Drawing stays in the core and gives tiles that do not know how they are shown, so that a 3D view can drape the same tiles over a surface.
- Tools that work at a place (clicks, measuring, outlines, the brush) go through one conversion between the window and the map, which a 3D view replaces
  with a ray onto the surface.
- "Water and sight" and the change map give layers (a depth of water, what can be seen, cut and fill) that a 3D view shows without changes to them.

## Later: vector layers, editing and analysis

Researched on 2026-12-20 for the planning pass (GDAL's source at v3.13.4, the QGIS 3.44 manual, crates.io and GitHub, the LGPL-2.1). Being planned: see [the planning](#planning-vector-layers-editing-and-analysis).

**What QGIS offers** (its manual, 3.44): overlay (clip, intersection, union, difference, symmetrical difference, line intersections, split with
lines), geometry (buffer, dissolve, convex and concave hull, centroids, simplify, densify, polygons to lines and back, fix and check geometries,
polygonize, Voronoi, Delaunay), analysis (points in polygon, distance matrix, sum of line lengths, nearest neighbour), creation (random points, grid),
select and join by location, merge, reproject, split; and editing: digitizing, moving vertices, snapping, topological editing, undo, the attribute
table. A list of vector features, as the raster one, is drawn up when the phase is planned.

**What our GDAL does without GEOS** (`ogr/ogrgeometry.cpp`): buffer, the boolean operations, validity, simplify, convex hull, centroid, distance and the
spatial predicates fail with "GEOS support not enabled"; MakeValid only copies what is valid already. Area, length, segmentize, reprojection and
`GDALPolygonize` (raster to polygons, `alg/polygonize.cpp`) work.

| Option | Licence fit | Covers | Robustness | Upkeep (2026-12-20) |
|---|---|---|---|---|
| `geo` 0.34.0 (georust) | MIT or Apache-2.0, pure Rust | Boolean operations and union (through `i_overlay`), buffer, make valid, validity, simplify (one way keeps topology), hulls, centroid, densify, DE-9IM, Voronoi, Delaunay, an R-tree | 0.34 fixed panics in boolean operations; open: panics in `interior_point` (#1578) and the hull of a line (#531) | Released 2026-11-30, about three releases a year, several maintainers |
| `i_overlay` 9.4.0 (inside `geo`) | MIT or Apache-2.0 | Boolean operations, buffer and offset | Open: #110 (XOR of two equal regions), #47 (validity where shapes touch) | Released 2026-12-20, every few weeks; in effect one author (974 of about 1,000 commits) |
| GEOS 3.15.1 with the `geos` crate 11.3.1 | Poor: LGPL-2.1, static linking means GEOS's source or an offer of it with every package, and a program a user can relink | Everything QGIS has: QGIS is built on it | The reference of the field | GEOS released 2026-11-23; the crate 2026-09-30 |
| `clipper2-rust` 2.0.4 | BSL-1.0 | Boolean operations and offsets only | Not checked | Since 2026-02, one author |
| Our own | Ours | Small: centroid, convex hull, simplify, points in polygon (the engine has the test), nearest with an R-tree, grids, random points, lengths, merge and split. Hard: boolean operations, buffer, make valid, simplify that keeps topology, snapping | Ours to test | Ours |

**Proposed:** `geo` for the hard operations, our own for the small, GDAL for area, length, polygonize and reprojection, and GEOS kept out. `geo` 0.34
takes `geo-types` 0.7.21, which our `gdal` 0.19.0 already brings, together with conversions both ways. Pin `i_overlay` exactly, since one person
carries it, with `clipper2-rust` as the fallback for boolean operations. `geo` is 2D (`Coord` has `x` and `y`): the phase decides, operation by
operation, whether heights are carried through or a 3D shape is refused. Shapely, which uses GEOS, could check results in the Python tests only,
never shipped (not tried).

## Planned: Python SDK, concurrent and async

Planned 2026-12-18 with the user. Not begun. The aim: the Python package gets the full speed of the engine, with threads that never wait for each
other's work and an API for asyncio.

### What the code does today

- Long work already lets other Python threads run: `Open::with` in `crates/python/src/lib.rs` uses `py.detach`, and so do `join`, `calculate`,
  `finish` and drawing projects.
- **One raster is one GDAL handle behind a `Mutex`.** Threads that share a `Raster` take turns (`docs/python.md`, "Threads, processes and other
  libraries"). This is what makes them wait.
- **Reading copies twice and crosses into Rust once per block.** `Raster.read` in `_raster.py` calls `read_data` or `read_stored` for each band and
  block of rows. `raster.rs` copies the pixels into a new `bytearray`, and `np.frombuffer` copies them into the result.
- **Writing copies twice too:** `_writing.py` passes `step.tobytes()`, which `PyBackedBytes` receives.
- `job::run` (`crates/python/src/job.rs`) takes the GIL at every step of progress, even with no callback, to check for Ctrl+C.
- Work stops only when the callback raises, or on Ctrl+C. There is no asyncio API.

A GDAL handle is not safe to use from several threads at once, so there is no strict lock-free version. The goal is that **no thread waits for
another's work**: locks stay only for the moment a handle is taken or given back.

### Decided by the user, 2026-12-18

- **Async comes as a module `geotiffy.aio`**, with the same names, all awaitable. The API without async stays as it is.
- **Free-threaded Python:** the module is marked safe without the GIL and tested on a free-threaded Python now. The package for it waits until
  PyO3 and maturin can build abi3t. CPython 3.15 has it ([PEP 803](https://peps.python.org/pep-0803/)); PyO3's support was not confirmed on
  2026-12-18 (web search). No extra packages until then.
- **Our own pool of read handles** for each raster, not GDAL's thread-safe dataset, so that edited views and the rules for forked processes
  stay in one place.

### Parts

1. **Measure first.** A script `crates/python/bench/concurrency.py`, not a test, on a synthetic file of about 8000 x 8000 float32 in tiles:
   - reading it whole with 1, 2, 4 and 8 threads, on one shared `Raster` and on one `Raster` for each thread;
   - `stats` of 4 rasters at once;
   - writing the same size.

   It reports the time and the peak memory. The numbers go here, and every later part is judged against them.
2. **Handles for each thread.**
   - A raster keeps its main handle for work that changes state, and a pool of read handles behind a `Mutex<Vec<_>>` that is held only to
     take or give back one. A read takes an idle handle, or opens a new one with `Source::open`, and never waits. At most about one idle handle
     per CPU is kept.
   - It covers `read_data`, `read_stored`, `at`, `stats`, `histogram`, `count_values`, `profile` and the other measurements that only read.
     Editing and `NewRaster` keep one handle, since their order matters. What `Opened` remembers (`placed`) stays with the main handle.
   - Pooled handles carry the id of the process that opened them, and a forked process refuses them and forgets them, as `Open::drop` does.
   - A progress callback that reads its own raster now gets a pooled handle.
3. **No extra copies, fewer crossings.**
   - `read_data` and `read_stored` write into the numpy array that `_raster.py` makes: a writable buffer, checked for size and layout, with all
     bands and blocks in one call while other threads run. If the core cannot read into a given slice, it gets that ("One engine").
   - `NewRaster.write` takes the array's buffer instead of `tobytes()`.
   - `job::run` takes the GIL at most about every 50 ms.
   - The `limit` of `read` and the checks of sizes stay.
4. **Stopping work from outside.** A token `geotiffy._engine.Cancel`, checked in `job::run` without the GIL. Every function that takes
   `progress` takes `cancel` too. A stopped call raises `geotiffy.Cancelled`, a kind of `geotiffy.Error`, and leaves no file behind
   (`new_file.rs`).
5. **`geotiffy.aio`**, written in Python with no new dependency (pyo3-async-runtimes would bring tokio for work that waits in GDAL anyway).
   - Each call runs the engine in a thread of a `ThreadPoolExecutor` the size of the CPU count, which scripts can replace.
   - Progress reaches the script on the event loop through `call_soon_threadsafe`.
   - A cancelled task stops the engine through the token, and waits for it to stop before it raises `CancelledError`.
   - `async with geotiffy.aio.open(...)` closes the raster in a thread.
6. **Ready for free-threaded Python.**
   - `#[pymodule(gil_used = false)]`, after checking that every `#[pyclass]` is `Sync`.
   - A test run on a free-threaded CPython (`uv python install 3.14t`), here only, without abi3.
   - Check PyO3 for abi3t again. The package for it is a change of its own, and needs the user's yes for the release workflow.

### Files

- `crates/python/src`: `lib.rs`, `raster.rs`, `measuring.rs`, `writing.rs`, `job.rs`.
- `crates/python/geotiffy`: `_raster.py`, `_writing.py`, `__init__.py`, `_engine.pyi`, and a new `aio.py`.
- Perhaps `crates/core/src/raster.rs`, to read into a slice.
- `docs/python.md`, with a new section on asyncio and stopping, `CHANGELOG.md`, and `README.md` if it speaks of threads.

### Tests

- 8 threads reading one shared `Raster` get what one thread gets, at the same time (seen in timestamps, not in the total time).
- A progress callback that reads its own raster works.
- A stopped `calculate` leaves no file and raises `Cancelled`.
- A cancelled asyncio task stops `convert`.
- `aio` gives what the API without async gives.
- A buffer of the wrong size or layout is refused, without a crash.
- A forked process refuses pooled handles (`test_forked.py`).

Each new test is seen to fail once. Then: the whole suite, ruff, mypy, nextest, clippy, and the Python tests in the el9 container. Last, the
script of part 1 again, with the numbers before and after here. A part that brings no gain is dropped.

## Done: compare two layers

Planned 2026-12-17, and begun the same day with the user's go-ahead. Both parts are built.

### Part 1: swipe and flicker in the window

- **Start:** "Compare with" in the "..." menu of a layer in the panel "Layers", which lists the other rasters.
- **The map:** a line to drag, with the name of each layer on its side. The left side shows the map without the right layer, and the right side without the
  left one. All other layers and basemaps stay as they are.
- **A small bar above the map:** upright or level line, swap sides, "Same colours", close. Escape closes it too.
- **Flicker:** each press of the space bar shows one layer whole, and then the other. Nothing flashes by itself or while the key is held down, since fast
  flashing can harm people.
- **"Same colours":** both sides in the style of the left layer, with one range that covers both, so that a difference in colour is one in value. Only for
  layers that show one band, and only while comparing: the layers keep their styles.
- **A click** shows the values of both layers, as now, and their difference when both show one band.
- **"Save picture"** writes the map with its line, since it writes what the map shows.
- **Not kept in projects:** it would need a new version of the format, which 0.1.0 could not open.
- **Code:** `comparing.rs` in the app, a part of the window for each layer in `Tiles::draw` (`tiles.rs`), and `Drawn::Part` in `map_picture.rs` of the core.
  Tests in `crates/geotiffy/src/app/tests/comparing.rs`, beside the code and in `crates/core/tests/map_tools.rs`.

Results: every test was seen failing once. Seen in the real window on Windows with `compare.ps1` of the `check-window` skill, which found two flaws since mended: the
range had 12 digits, and a difference of 120 between heights stored in 32 bits read 119.999998.

### Part 2: `compare`

- **`geotiffy compare old.tif new.tif --tolerance 0.02`** says in a sentence whether the files are the same, and then: size, place, coordinate system, bands
  and value for no data, the share of pixels that differ, the mean and the largest difference with its place, the root mean square, and pixels that only
  one of them has.
- **Same** means the same grid, coordinate system and bands, and all values within the tolerance, which is 0 unless given. Metadata and compression do not count.
- **Files on other grids** are different, and still get their numbers where they overlap, brought onto one grid as `calculate` does.
- **Exit code 3** when they differ, so that a script can tell that from a failure (1).
- **Also** with `--json`, in Python (`old.compare(new)`), and in the window as "Compare" in the panel "Analyse".
- **Code:** one pass in blocks over `sheets.rs`, which already brings files onto one grid.

Code as built: `crates/core/src/comparing.rs`, `crates/geotiffy/src/compare.rs`, "Compare" in `analysing.rs` and `summing.rs` of the app, and `compare` in
`crates/python`. Tests in `crates/core/tests/comparing.rs`, `crates/geotiffy/tests/command_line.rs`, `crates/geotiffy/src/app/tests/comparing.rs` and
`crates/python/tests/test_measuring.py`.

### What the review of both parts found

Three reviewers, and three more that checked their findings. All repaired, each with a test unless it says otherwise:

- **Turned files** whose positions differed only by rounding were resampled, and files that differ were called the same. Now the same place means that no
  corner lies more than a hundredth of a pixel away.
- **Rounding** was forgiven far beyond the tolerance for large numbers. Now by at most a tenth of the tolerance.
- **Many bands with long rows** took any amount of memory. Now a few bands are compared at a time.
- **Text that read the same** for both files did not say what differs ("turned or mirrored", "with other parameters").
- **The line swallowed** clicks, the wheel and the coordinates beneath it. Now only its grip does, and while something is drawn on the map, only the grip moves the line.
- **Smaller ones in the window:** "New" left an empty bar, Escape did nothing while the brush was chosen, a level line could hide beneath the tools, the
  legends did not follow "Same colours", the line in a picture was thin on screens with a high resolution, and the panel did not say which file was subtracted.
- **A second review, of these repairs,** found three more: bands with an offset differed when their values lay exactly the tolerance apart, the map moved when the
  space bar took the line away in mid-drag, and a level line could still lie beneath the tools on a small map.
- **Only written down:** whole numbers of 2^53 or more cannot be told apart, so those right beside such a value for no data can count as no data. An infinity
  counts as no data.

### What can go wrong (each gets a test)

| What | What happens |
|---|---|
| One of the two layers is closed, hidden or replaced while comparing | Comparing ends, and the map is whole again |
| The line is dragged to the edge, or the window gets smaller | The line stays where it can be reached |
| Dragging the line near a tool that draws, or the brush | The line wins only on its grip |
| Layers in other coordinate systems, or half see-through | Both sides are clipped at the same place on the screen, and no tile is drawn twice |
| Space is pressed in a text field | It types a space |
| Files that do not overlap | `compare` says so, and gives no numbers |
| Missing values, also NaN, in one file or in both | Missing in both is the same. Missing in one is counted by itself |

## Stack: Rust or Go

**Decided by the user, 2026-12-12: Rust**, with GDAL and PROJ compiled into the program and egui for the app. The
proof of the stack passed on both systems the same day.

### Why

The deciding requirement is one file that reads real GeoTIFFs correctly. That needs either GDAL linked into the
program, or a native library good enough to replace it.

| What decides it | Rust | Go |
|---|---|---|
| GDAL inside the binary | Supported: the `gdal` crate's `bundled` feature compiles GDAL and PROJ statically, and its CI config builds and tests that on Windows, Linux and macOS | Not provided: `godal` needs GDAL and its headers installed. We would own the static build, through cgo |
| GeoTIFF without GDAL | Several readers and writers, all young or narrow | One small reader (`gden173/geotiff`, 19 stars). `google/tiff` is archived, `chai2010/tiff` was last changed in 2021, and `cogger` depends on GDAL |
| Coordinate systems without PROJ | `proj4rs`: active, 2D only, PROJ.4-era datum handling | `wroge/crs`: active, no dependencies, 6 stars; it replaces the archived `wroge/wgs84` |
| Desktop app | egui 0.38: draws through wgpu, has a test harness (`egui_kittest`) | Fyne 2.8 is healthy, but needs a C compiler, so Go's easy cross-compiling is lost |
| SDK for other languages | C ABI or Python (PyO3 0.30) from the same library | Possible, but the library carries the Go runtime (from general knowledge, not checked) |

Go's real advantages are faster builds and a simpler language. Both shrink once cgo is needed, which GDAL and Fyne
each require.

### Evidence

Checked 2026-12-12 on the GitHub API, crates.io, the Go module proxy and each project's source.

| Project | Version, date | Licence | Commits in 12 months | Notes |
|---|---|---|---|---|
| `georust/gdal` | 0.19.0, 2025-12-23 | MIT | 59 | Several maintainers. The release bundles GDAL 3.12.1 and PROJ 9.6.2; see the risks below |
| `georust/proj` | 0.32.0, 2026-11-12 | MIT or Apache-2.0 | 29 | `proj-sys` builds PROJ from source |
| GDAL | 3.13.4, 2026-12-11 | MIT-style, mixed | 3278 | |
| `egui` | 0.38.0, 2026-12-01 | MIT or Apache-2.0 | 610 | One dominant author; its README warns that new releases break the API |
| `geotiff-rust` | 0.11.1, 2026-11-11 | MIT or Apache-2.0 | 339 | Pure Rust, reads and writes COG. First release 2026-03, effectively one author, 20 stars |
| `tiff` (image-rs) | 0.11.3, 2026-02-10 | MIT | 232 | Low-level TIFF: no GeoTIFF layer, no ZSTD or JPEG encoding |
| `godal` | 0.0.19, 2026-11-24 | Apache-2.0 | 7 | Effectively one author |
| Fyne | 2.8.4, 2026-12-01 | BSD-3-Clause | 1581 | Several maintainers |
| Gio | 0.10.3, 2026-09-28 | Unlicense or MIT | 130 | Pre-1.0 |

GitHub's advisory database lists nothing for `egui`, `eframe`, `gdal`, `wgpu`, `tiff`, `proj4rs` or Fyne themselves. That
says nothing about what they bundle: the SQLite inside PROJ has one (see the risks below), and flaws in GDAL's own C++
code were not searched.

Data files: PROJ (since 9.6) and GDAL (since 3.11) document that a static build embeds their resource files, such as
`proj.db`, by default, and neither crate's build script turns that off. Read in the source, not yet run.

Other app toolkits looked at: iced 0.14.0 has had no release since 2025-12-07; Slint 1.19.1 is healthy, but its
licence is GPL, royalty-free with conditions, or commercial; Tauri and Wails draw in a web view, which is not a native
UI.

### Alternatives to bundling GDAL

- **Pure Rust (`geotiff-rust` and `proj4rs`):** smaller, faster to build, no C++. The codec is under a year old with
  one author, and `proj4rs` does not cover the full feature set of PROJ. This was the fallback if the proof had failed.
- **Our own codec:** full control and no outside debt, but the cost is in the long tail of real files (compressions,
  predictors, odd CRS keys), which GDAL already handles. Not recommended now. Keeping the engine behind the core
  library's own types leaves this open.

### Risks the proof had to settle

- **Following security fixes.** The `gdal` crate's own bundled build lags behind GDAL and is held to a SQLite with
  RUSTSEC-2026-0459. Settled by building GDAL ourselves (see the proof of the stack). Someone still has to watch GDAL's releases.
- Building needs more than Rust: a C++ compiler, CMake, and the `sqlite3` command, which upstream's CI installs to
  build PROJ.
- Build time and program size with GDAL inside are unknown: measure them.
- On Windows one program is either a console or a windowed one. Starting the app must not flash a console, and the CLI
  must still print and return exit codes.
- On Linux the app still needs the system's graphics libraries and a recent enough glibc, so "one file" has a minimum
  distribution version to choose.
- Upstream's CI config does not cover 64-bit ARM Linux, so treat it as untested.
- GEOS is LGPL, and linking it statically affects the program's licence. Leave it out unless a feature needs it.

## Done: packaging and first release

Planned with the user on 2026-12-16.

### What there is now

Everything planned before the first release is built, but there is nothing to download yet. The user asked (2026-12-16) that each release
comes with a portable tarball for Linux and macOS, a portable zip for Windows, and an MSI installer for Windows that sets up
shortcuts and file associations. The Python package goes to PyPI in the same phase, as decided earlier.

Found while planning:
- The program has no icon of its own, no "About", and no version details in its Windows file.
- A program built on this computer names the folder `C:\Users\<user>` 1,594 times. Releases must not.
- `NOTICES.md` covers only the correction grids. GDAL, PROJ, the Rust libraries and the fonts need theirs too.
- The names `geotiffy` on PyPI and crates.io are free today.

### Decided by the user, 2026-12-16

- **macOS comes after the first release** (changed by the user on 2026-12-16; at first it was to be in it). The user checks the repository out
  on a Mac then, for a session of its own. Until then nothing is developed for macOS alone.
- **Signing:** the first release is unsigned, and the README explains Windows' warning. Afterwards the user applies to the SignPath
  Foundation (free for open source, but only for projects that have been released).
- **MSI tool:** WiX Toolset 7. The user accepts its terms (EULA `wix7`). The fee applies only to users who earn money with WiX and have a
  yearly revenue of US$10,000 or more.
- **Portable settings:** in the user profile as now, or in a folder `geotiffy-settings` beside the program if there is one.

### What a release holds

| File | Holds |
|---|---|
| `geotiffy-0.1.0-windows-x64.msi` | The installer |
| `geotiffy-0.1.0-windows-x64.zip` | Program, licences, notices |
| `geotiffy-0.1.0-linux-x64.tar.gz` | The same, plus menu entry, icon and file type for Linux desktops |
| `SHA256SUMS` | Checksums of all of them |

PyPI gets one wheel each for Windows and Linux.

### Choices made in the plan

- **Version 0.1.0,** so that the commands' JSON and the Python interface may still change after the first outside use.
- **GitHub Actions builds releases,** free for public repositories. Its machines are empty before each build, so nobody's user name is in a
  file. The workflow starts only with a version tag or by hand, never on an ordinary push.
- **The user publishes.** The workflow makes a draft release. Pressing "Publish" there puts the files online and starts the upload to PyPI. A version
  on PyPI can never be replaced, so nothing goes there earlier.

### The installer

- **Only for me** (first choice, no administrator prompt) **or for everyone,** chosen in the installer.
- **Shortcuts:** Start menu always, desktop if ticked. `geotiffy` also works in a terminal (`PATH`), unless unticked.
- **File types:** `.geotiffy` projects get the icon and open with a double-click. For `.tif` and `.tiff`, Geotiffy appears under "Open
  with" and in Windows' "Default apps". Windows lets only the user make it the default, so the README shows how.
- **A new version replaces the old one.** Uninstalling removes the program, shortcuts and associations, and leaves settings and projects.

### Parts

**How it went (2026-12-16):** parts 1 to 3 are done and merged (results of [part 1](#results-of-packaging-part-1),
[part 2](#results-of-packaging-part-2) and [part 3](#results-of-packaging-part-3)). Of part 4, the [review](#results-of-the-release-part-41-the-review) is done and
merged. The documents and a trial run are done on the branch `release/0.1.0`
([results](#results-of-the-release-part-42-and-43)). The user tried the
installer, the zip and a file of 40,000 x 40,000 pixels, and all worked. With an image from NASA squares stayed on the map: corrected
([what it was](#squares-that-stayed-on-the-map)), and a new trial run is green. On the user's yes `release/0.1.0` was merged and the tag `v0.1.0` pushed. Its build
(run 49938219783) is green, and the draft release is complete: checksums and proofs of origin were checked. The user published it.

Checked after that, from the public pages: checksums and proofs of origin of all five files, and that PyPI has the same two packages. The
programs of the zip (Windows) and the tarball (clean Ubuntu 24.04) start, and `pip install geotiffy` reads a file on both. The installer was not installed
again: its file is the one that the build tested on a throwaway machine. `main` has had changes since the tag: they are under "Unreleased" in
[CHANGELOG.md](CHANGELOG.md) where users notice them.

Each part is a branch, merged when tested, with `README.md` and `upcoming-changes.md` kept current.

#### 1. What the program carries

- **Icon:** three proposals, **the user chooses one**. SVG in `assets/`, with `.ico` and `.png` made from it. Used by the window
  (`crates/geotiffy/src/app/mod.rs`), the Windows file, and the Linux desktop.
- **Version details and icon in the Windows file:** `crates/geotiffy/build.rs`, with `winresource` 0.1.34 (2026-10-12, MIT).
- **Notices:** `cargo-about` 0.9.3 (2026-10-26, MIT or Apache-2.0) collects those of the Rust libraries. Those of GDAL, PROJ and the C
  libraries inside them, the fonts, the colour ramps, the EPSG data and the Independent JPEG Group's sentence are listed by hand, checked
  against what `crates/gdal-src/build.rs` builds. A check fails when a library is missing.
- **"About Geotiffy"** in the menu "File" (version, GDAL and PROJ, licences), and a command `geotiffy licences`: the program
  file alone must carry its notices too. The wheel gets the same text.
- **Settings beside the program:** `settings.rs` in the app and `usual_cache` in `crates/core/src/web.rs` use one shared rule.
  `GEOTIFFY_SETTINGS` still wins.

#### 2. Packages for Windows and Linux

- **`cargo xtask package`** makes zip, tarball and checksums, so that the logic lives in the repo and not in the workflow. It refuses a
  program that holds a user's folder name, needs a library that Windows or Linux does not bring, or needs a glibc newer than 2.34.
- **Linux tarball:** one folder with `bin/` and `share/`, so it runs where it is unpacked, or is unpacked into `~/.local` to get the
  menu entry and file types.
- **MSI:** `installer/geotiffy.wxs`, with WiX's own pages (its source has a page for the scope and the scope `perUserOrMachine`).
- WiX needs the .NET SDK, which the development computer does not have. A portable copy goes into the ignored folder `ignored/`, with nothing installed.

#### 3. The workflow

- **`.github/workflows/release.yml`:** builds, tests and packages on Windows and on Linux in the container of `docker/build-el9`.
  Actions are pinned by commit, and each job gets only the permissions it needs. Downloads get GitHub's proof of origin
  (attestation).
- **Trial runs by hand** until all of it is green. Claude starts them, and they publish nothing.
- **The installer is tested there,** on a throwaway machine: install, check shortcuts and associations, upgrade, uninstall, both scopes.

#### 4. The release

1. Review of all code since the start for bugs, breakdowns in the interface and leaked secrets (skill `package-release`).
   Also of personal data in the files and in the whole history.
2. `CHANGELOG.md`, a section "Install" in the README (Windows' warning, checking a download), version and date.
3. A full trial run of the release. **The user** tries the MSI and the zip on Windows, with a short list.
4. PyPI: done by the user, 2026-12-16. Geotiffy is a "pending publisher" on PyPI and on TestPyPI. So the upload can be rehearsed on
   TestPyPI first, with a trial version. `pypi.yml` cannot do that yet.
5. After the user's yes the tag is pushed. **The user** looks at the draft and publishes it. Then every download is checked, and `pip install geotiffy`.
6. **The user** applies to SignPath. Signing becomes a small phase of its own once they accept.

### What can go wrong (each is tested)

| What | What happens |
|---|---|
| An upgrade while the window is open with unsaved edits | The installer asks to close it, and the window asks about the edits as always. Nothing is lost |
| Installed for me, and then for everyone | Two copies could remain, since Windows keeps the two apart. The installer says so or refuses |
| An install is cancelled or fails halfway | Windows puts everything back, also the old version |
| An older version is installed over a newer one | Refused with a message |
| Folders with spaces or other alphabets | Double-click and shortcuts work |
| The portable folder cannot be written | The window says that settings are not kept, and works |
| One of the two builds fails | No draft release, so never one with files missing |
| The tag does not match the version in `Cargo.toml` | The workflow stops before it builds |
| Upload to PyPI fails halfway | It can be started again, and skips what is there |

### Verification

- All tests on Windows and Linux, Python's too, and `clippy`, `fmt`, `cargo deny`. Each new test is seen failing once.
- Each package is unpacked or installed on a clean machine, and then `--version`, `info`, `convert` and `picture` run from it.
- The wheel in an empty Python environment on each system, beside rasterio.
- The real window with the `check-window` skill on Windows and in WSL: icon, "About", a double-click on a project.
- An upgrade from a trial version 0.0.9 to 0.1.0, with settings and a project written by the older one.

### Not in this phase

macOS, ARM versions of Windows and Linux, deb, rpm, Flatpak, winget, Homebrew, automatic updates, and crates.io (our GDAL build
replaces a published package, so the engine cannot go there as it is).

### Results of the release, part 4.1: the review

2026-12-16. Five reviewers, each with a part of the code, and Claude for the packaging and the workflows. Each finding is checked in the code
and gets a test that fails without its correction. Open ones are marked `[ ]`. All are corrected but D12, which comes with the release's
documents. Afterwards 700 tests pass on Windows, 696 on Linux, 149 and 154 of the Python package, and the real window was looked at on
Windows, with edits, every button and the installer's question to close.

**Secrets and personal data:** all 216 commits, 1,472 versions of files and all pictures looked through. No keys, tokens, logins, addresses of
people, names in folders or metadata. Coordinates are those of cities, and of the public Aukerman pieces.

**Edits and projects (window)**

- [x] E1. Painting while overviews are built makes edits that can never be saved, and the map then shows the file without them
  (`app/editing.rs`, `app/editing/window.rs`): refuse a change while `why_not_to_edit` says so, and put the brush away.
- [x] E2. "Save as" is refused when another program touched the file or only wrote `.aux.xml` beside it, though the message recommends it
  (`core/src/saving.rs`, `edit.rs`): compare only what pixels are read from, and don't recommend it when the raster itself changed.
- [x] E3. After "open project" is given up or its save fails, no file can be opened until a restart (`next_project` stays, `app/mod.rs`).
- [x] E4. Changing the map's system while a layer is built, opened, reloaded or edited puts that layer in the wrong place (`Opened.position` is
  in the old system, `app/mod.rs`). `new_map` has to clear `moving` too.
- [x] E5. Logging off or shutting down Windows loses unsaved edits without a question (`WM_QUERYENDSESSION`, `app/helper_window.rs`).
- [x] E6. The keyboard focus jumps to the next field when an edit ends, so that typing goes on in the wrong field (`making/form.rs`: ids of its own).
- [x] E7. "Save, then close" stays pending when something changed meanwhile, and closes the window much later (`app/editing/window.rs`).
- [x] E8. Changes made while the layers of a project are still opening are never asked about (`app/projects.rs`).
- [x] E9. Closing does not wait for a project that is being written (`close()` in `app/mod.rs`).
- [x] E10. A project whose saving ends after the map was replaced gives its name to the new map (`app/projects.rs`).
- [x] E11. Many messages cover the map and can only be closed one by one (`app/canvas.rs`): scroll, and "Close all".

**Map, styles and analysis (window)**

- [x] M1. Counts and zones take the names of classes from another band's style (`app/summing.rs`, `value_names`).
- [x] M2. When overviews are done or a layer is reloaded, running counts stop and clicked values vanish without a word (`refresh` in `app/mod.rs`).
- [x] M3. The legend and "Style" show stored numbers where everything else shows what they stand for (scale and offset; `app/legend.rs`, `styling.rs`).
- [x] M4. Escape and Enter in a text field also act on what is drawn on the map (`app/measuring.rs`, `canvas.rs`).
- [x] M5. After a change of system, "Results" shows the clicked place in the old coordinates (`app/identify.rs`).
- [x] M6. The window repaints without pause while a drawing tool waits (`app/canvas.rs`).
- [x] M7. Results of sums cannot be closed, and stay when their outline is replaced (`app/summing.rs`).
- [x] M8. Limits of classes are rounded by the whole spread: "0 to 0" in the legend, and typed limits are dropped (`app/legend.rs`, `styling.rs`).
- [x] M9. A wrongly typed range stays in its fields after another rule or band is chosen (`app/styling.rs`).
- [x] M10. The fourth panel at one side can lie below the window's edge (`app/panels.rs`). To be confirmed.
- [x] M11. Drawing an area for "Export" or "Analyse" leaves "Measure" switched on (`app/mod.rs`).

**Files and safety (engine)**

- [x] S1. A prepared raster could name any other file as its overviews: GDAL overwrote that file when the first was edited, and opening the first
  opened it, also on another computer. Taken out of our build of GDAL (`refuse_named_files` in `gdal-src/build.rs`), with two tests.
- [x] S2. Files beside a raster (`.ovr`, `.msk`) could be VRT files, which name others. Only GeoTIFF files count now (the same change).
- [x] S3. Saving a project connects to computers that the user has just refused (`new_file.rs` resolves the paths of left out layers).
- [x] S4. Saving through a link loses what lies beside the real file: mask, position, overviews (`saving.rs`, `new_file.rs`).
- [x] S5. A source that belongs to the result by its name (`a.tif.msk` to `a.tif`) is deleted on Linux (`new_file.rs`).
- [x] S6. A login in the address of a basemap (`https://user:password@`) gets into the project (`basemap.rs`).
- [x] S7. A file whose bands have different values for no data cannot be edited, and the message does not say why.
- [x] S8. A read-only `.ovr` gives a message that nobody understands.

**Calculations (engine)**

- [x] C1. `stats --values` merges whole numbers beyond 2^53 and names numbers that are not in the file (`statistics.rs`, `counting.rs`).
- [x] C2. A unit of heights that is not known counts as metres without a word (`relief.rs`, `metres`).
- [x] C3. `reclassify` puts a 32 bit value on a limit in the wrong row (`reclassify.rs`).
- [x] C4. `reclassify` misses single values in bands with a scale, such as 0.3 stored as 3.
- [x] C5. `volume --against` ignores different units when there is no coordinate system (`volumes.rs`).
- [x] C6. `profile` leaves out pixels that are not square (`profile.rs`: the step is the mean of both sides).
- [x] C7. `area_without_data` is wrong for self-crossing polygons, and for long sides in degrees, that reach beyond the raster (`within.rs`).
- [x] C8. A tiny file with one very wide row takes all memory and aborts the program (`compute.rs`, `contours.rs`, `patches.rs`).
- [x] C9. Slope is wrong in systems whose axes are not at right angles on the ground, such as sinusoidal far from its middle (`relief.rs`).
- [x] C10. `calculate --fit stretch` does not stretch when one result is infinite (`compute.rs`).
- [x] C11. `contours` to DXF without any line gives an error of GDAL (`lines.rs`).
- [x] C12. `contours` of a raster one pixel wide gives a misleading message (`contours.rs`).
- [x] C13. The text about `sieve` promises more than GDAL does (`docs/command-line.md`).
- [x] C14. With a negative scale, a value on the limit of a class falls in the next one when classes become a table (`reclassify.rs`, `rows_of`).

**Command line, Python and documents**

- [x] D1. `edit --only-gaps` without `--fill` is ignored, so `--everywhere --value 1 --only-gaps --in-place` overwrites every pixel (`edit.rs`).
- [x] D2. `merge` and `stack` change real values that equal the other file's value for no data: class 0 becomes 1, without a word (`convert.rs`).
- [x] D3. Python: `write(..., like=...)` makes results without data that equal the other file's value for no data, also in the README's own
  example (`_writing.py`).
- [x] D4. `contours --overwrite` can replace the file of its own `--polygons` (`contours.rs`).
- [x] D5. Other options are ignored without a word when what they belong to is missing: `--area-crs`, `--distance`, `--zones-band`, `--name`,
  `--against-band`, `--outline-crs`, `--replace-nodata` with `none`; in Python `zones_band` and `against_band`.
- [x] D6. Ctrl+C in `contours` can take minutes: progress is looked at only between large blocks, and not while lines are finished (`contours.rs`).
- [x] D7. `picture` and `Project.save` write into files with any ending, so a picture can replace a raster (`map_picture.rs`, `project.rs`).
- [x] D8. `edit` to a new file does not say that detail or the cloud-optimized layout is lost, as `--in-place` does. Nor does `save_as` in Python.
- [x] D9. When nobody reads stderr any more, the program ends with code 101 although the file is complete (`eprintln!`).
- [x] D10. `edit --value 255,0,0` says "set to 255, 0" (`edit.rs`; the window has the same, `editing/work.rs`).
- [x] D11. The formula with a quoted file name in the guide fails in Windows PowerShell 5.1 (`docs/command-line.md`).
- [x] D12. The documents have to say, with the release: where to get it, glibc 2.34 or newer on Linux, no macOS yet, no source package.
- [x] D13. Python: `crs=numpy.int64(4326)` raises `TypeError` (`_crs.py`).

**Packaging**

- [x] P1. `pypi.yml` reads the proof of origin without asking for the permission `attestations: read`.

### Results of the release, part 4.2 and 4.3

2026-12-16, on the branch `release/0.1.0`, which is merged right before the tag, since its README links to the release.

- **Documents:** `CHANGELOG.md`, whose section is also the text of the draft release, "Install" in the README, and a page for PyPI
  (`crates/python/README.md`). The workflow stops a tag that the changelog says nothing of.
- **Rehearsal of the upload:** `pypi.yml`, started by hand with the number of a trial run, uploads its packages to TestPyPI. Done on 2026-12-16 with the trial run's
  packages (run 49919860489). TestPyPI knows the environment `testpypi`, and PyPI knows `pypi` (the user's entry there was compared, and matches). It
  can be 0.1.0, since TestPyPI and PyPI count versions apart.
- **Trial run** 49909620296 is green, with the installer tested on GitHub's machine. Its files were then tried here: the tarball as the README
  says on clean Ubuntu 24.04 and Debian 12, the zip in a folder with a space and an accent, and both Python packages with Python 3.11. The
  files are in `ignored/trial` on the development computer.
- **The installer, tried by the user** on Windows, 2026-12-16: installed only for them without an administrator, "Open with" and a double-click on
  a `.tif`, the question about unsaved edits, uninstalled, and installed again. All of it worked.

### Shorter test runs

2026-12-16, on the branches `faster-tests` and `steadier-tests`, asked for by the user before the next changes. Measured on the development computer after a
change to the engine, with 706 tests:

| Step | Before | After |
|---|---|---|
| Build all tests, up to their start | 68 s | about 35 s |
| Run them | 31 s | 25 s |

- **One program for the engine's tests:** they were 24 programs of 52 MB, each with all of GDAL in it. Each was linked again, and Windows' virus scanner
  read each before its first start (6 s each, 38 s in all). Now it is `engine`: `crates/core/tests/main.rs` names the files, and a test fails
  when one is left out.
- **The virus scanner** leaves out the folder `target` of the development computer, set by the user: the first start takes 1 s instead of 5 s. The
  tests' files in the usual temporary folder are still scanned. Moving them would save 1.6 s, not worth a setting.
- **Few tests took most of the processor time:** small patches in rows that are too long were refused only after the whole file had been written (42 s of
  processor time, and a fault in the program too: corrected in `task.rs`), tests of damaged files ran in 20 threads that waited for each other (now 6), and one
  looked up each pixel in a list (14 s, now under 1 s). None checks less than before.
- **A test that crashed now and then** (`removing_or_reloading_a_layer_asks_before_edits_are_lost`, in 6% of its runs): it ended while a job that
  the window had given up still used GDAL. It could have stopped a release build. Tests now close the window and wait for such jobs: 1,500 runs without a
  crash. The program itself ends in another way (`_exit` in `app::run`): 40 times closed at different moments, always cleanly.
- **What is left** is spread over many tests. Starting 706 processes takes about 3 s of the 25.

### Squares that stayed on the map

2026-12-16, on the branch `fix-blotches`. The user opened NASA's Blue Marble (21,600 x 21,600 pixels, stored in single rows) and saw squares
of one colour at some zoom levels that never became sharp. These are the samples that stand in until a file has overviews. They were also used where
no overviews would ever replace them, in four cases:

- **Tiles drawn together:** those next to each other are drawn at once when a file is stored in rows. Without a conversion to another
  coordinate system, an area as high as it is wide was read for them, which seemed too much to read. Now only what is drawn is read.
- **Files wider than about 65,000 pixels, stored in rows,** at their actual size, where overviews are of no use.
- **Large drawings** from a file that has overviews.
- **Files of 33 to 50 million pixels** seen whole, which are too small to get overviews.

Samples are now used only where overviews will replace them, or where more than 268 million pixels would have to be decoded at once
(`is_worth_reading` in `crates/core/src/picture.rs`, `net` in `crates/core/src/placed.rs`, tests in `crates/core/tests/drawing.rs`, each seen failing).

Checked in the real window with NASA's file at eight zoom levels, and with one of 92,160 x 8,000 pixels, against the program of the trial run: it showed the
squares, the corrected one shows none. The second trial run (49933286336) is green on Windows and Linux, with Python and the installer. Its zip and
its tarball (on Ubuntu 24.04) draw NASA's file without samples. Its files are now those in `ignored/trial`.

### Results of packaging, part 1

2026-12-16, on the branch `phase-packaging-contents`.

- **Icon:** three stacked layers, the upper one with pixels, chosen by the user out of three. `assets/icon.svg`, and `.ico` and `.png` made from
  it by `assets/make_icons.py`. In the window, in the Windows file with its version details (`winresource`, in `crates/geotiffy/build.rs`),
  and in "About Geotiffy".
- **Notices:** `cargo xtask notices` writes `THIRD-PARTY.txt` (8,000 lines) with `cargo-about` 0.9.3 for the Rust libraries and a list of our own
  for the others (`crates/xtask/src/notices.rs`). It fails when the archives of GDAL, PROJ or libpng hold a licence that is on neither
  of its lists, and a test fails when a Rust library or its version is missing. The program carries the text: "About Geotiffy" in the menu
  "File", the command `licences`, and `geotiffy.licences()` in Python (`crates/core/src/licences.rs`).
- **Settings beside the program:** in a folder `geotiffy-settings`, if there is one, with the downloaded tiles (`crates/core/src/settings_place.rs`).
  When they cannot be written there, the window says so.
- **Found by a test:** the list of licences grew from frame to frame, so that the button "Close" moved away from the pointer. Corrected.
- **Checked:** 651 tests on Windows, 649 on Linux, 144 of the Python package on Windows. Each new test was seen failing. The real window on Windows
  with every button of `press-buttons.ps1`, and on Linux in WSL.
- **The terms of the EPSG Dataset,** whose data is in PROJ's database: the user says that they are fine for our use (2026-12-16). Its site refuses
  programs (https://epsg.org/terms-of-use.html), so Claude has not read them. The notices name the source and that page.
- **The splash image** at the top of the README showed commands that do not exist. Replaced on 2026-12-16 by one that the user had made from
  Claude's prompt: the icon as a landscape. `assets/splash.jpg` is 2:1, so it is GitHub's social preview as well, which the user uploads.

**Found out for part 2:** WiX 7.0.1 needs only the .NET runtime (tried with 10.0.16 as an unpacked zip), not the SDK: its package from NuGet is
unpacked, and `dotnet wix.dll build -acceptEula wix7` runs it. `WixUI_Advanced` has the pages for the licence, "only for me" or "for everyone", the
folder and the parts to install. Its own notes call it "still in active development", so each way through it is tested.

### Results of packaging, part 2

2026-12-16, on the branch `phase-packages`.

- **`cargo xtask package`** (`crates/xtask/src/package.rs`) makes zip and MSI on Windows, and the tarball on Linux, in `dist`.
  `cargo xtask checksums` writes `SHA256SUMS`. A program built on the development computer is refused unless `--trial` is given, and one
  built in the container is not.
- **Installer** (`installer/geotiffy.wxs`): made with WiX 7.0.1, which is downloaded with a fixed checksum, and checked with Windows Installer's own rules.
- **Found by looking at its pages:** an installation for everyone would have gone to the folder of one user, since Windows points "Program Files"
  there until everyone is chosen. Corrected.
- **Found with an upgrade in mind:** an installer asks every window of the program to close. Ours stayed open for unsaved edits, but no longer
  drew anything, since winit's invisible window beside it was gone. Corrected (`crates/geotiffy/src/app/helper_window.rs`).
- **Found by the check of the notices:** they also listed libraries that only the development commands use. Now only what the program and the
  Python package hold counts (`rust_licences` in `crates/xtask/src/notices.rs`).
- **Checked:** 658 tests on Windows, 656 on Linux, 144 of the Python package on Windows. The zip in a folder with spaces and other alphabets, the tarball on clean Ubuntu 24.04, Debian 12 and Fedora 43, its menu entry and
  file types on Ubuntu, the pages of the installer in a copy that cannot install, and closing for an installer with and without unsaved edits.
- **Open, for part 3:** nothing has been installed yet. Installing, upgrading and uninstalling are tried on GitHub's machines. The
  text on the installer's last page was missing in a picture that may be at fault, so it is looked at there.

### Results of packaging, part 3

2026-12-16, on the branch `phase-release-workflow`.

- **`release.yml`** builds, tests and packages on GitHub's machines in about 25 minutes, and puts all files with their checksums together. It starts with a
  version tag or by hand, and only a tag makes a draft release. **`pypi.yml`** uploads the Python packages once a release is published. It has
  never run, since it needs a real release.
- **The installer, really installed** (`installer/test-installer.ps1`): for one user and for everyone, without its pages and through them; a project opened
  with a double-click; an upgrade with the window open; one that fails halfway, after which the old version is back; an older version over a newer
  one, and a second copy beside the first, both refused; uninstalled without leftovers, with settings and projects kept.
- **Found on the way:** the Linux package for Python had a name that PyPI refuses, which would have shown only after publishing. The workflow now
  checks the names. A test of folders that cannot be written failed on an account that may make folders anywhere: the test was at fault.
- **macOS was taken out** by the user's decision, see [below](#macos-for-the-session-on-the-users-mac).
- **For part 4:** PyPI shows no description yet (`readme`, links and classifiers are missing in `crates/python/pyproject.toml`), and the draft
  release has no text (it is to come from `CHANGELOG.md`).

## Done: Python SDK

Planned with the user on 2026-12-15.

### What there is now

- The core library has everything the commands and the panels do, with no GDAL types in its public API. Long work reports through
  `OnProgress` and can be stopped, and errors are one kind with a message (`Error`, with `is_cancelled`).
- `Raster::read` gives values as `f64` only, at most 64 million pixels at once (`MAX_PIXELS_PER_READ`).
- Nothing in the public API makes a raster from pixels: every new file comes from other files. The engine has to learn it.
- The fault that made files written at the same time wait forever is repaired in our build of GDAL (`repair_threads`). Scripts are the
  most likely to run several jobs at once.

### Decided by the user, 2026-12-15

- **Style:** a script opens a file and uses its tools (`dsm = geotiffy.open("dsm.tif")`, `dsm.convert(...)`). Tools that take several files,
  such as `calculate` and `merge`, are functions of the module.
- **Own arrays:** scripts read pixels as numpy arrays, and can save their own as a GeoTIFF. numpy is installed along with Geotiffy.
- **Package:** `pip install geotiffy` brings only the library. The window and the commands stay in the one program file.

### Proposed design

```python
import geotiffy

dsm = geotiffy.open("dsm.tif")
dsm.crs, dsm.width, dsm.bands[0].unit
heights = dsm.read(band=1, window=(0, 0, 512, 512))

dsm.convert("small.tif", pixel_size=0.5, compression="zstd")
geotiffy.calculate("A - B", [dsm, "dtm.tif"], "height.tif")
for zone in dsm.zones("fields.geojson"):
    print(zone.name, zone.mean, zone.area)

with dsm.edit() as edit:
    edit.fill(inside="hole.geojson", smooth=10)
    edit.undo()
    edit.save_as("fixed.tif")
```

- **`crates/python`**, with PyO3 and maturin, only translates between Python and the core library. What it lacks is added to the core
  library, so that Rust and the commands can have it too.
- **It covers** every command and the panel "Edit", and draws any part of a map as a picture. No window is needed, so that a plugin for
  WebODM could use it on the server later.
- **Names and limits** are those of the commands (`docs/command-line.md`).
- **Pixels:** missing ones are `NaN` and the scale and offset are applied, as a click on the map shows. An option gives the file's own
  numbers in their own kind.
- **Safety:** files are only replaced with `overwrite=True`, or when an edit is saved in place. A read beyond the limit is an error that
  names it. The network is used only for a basemap that was asked for.
- **Long jobs** take a function for the progress, stop at Ctrl+C and leave no half file, and let other Python threads run meanwhile.
- **Errors** are `geotiffy.Error` with the engine's message. Wrong arguments are Python's own `TypeError` and `ValueError`.
- **Python 3.11 and later**, through the stable interface (abi3): one package for Windows and one for Linux (glibc 2.34, from the container).
- **Type hints** (`.pyi`) are written by hand and checked in a test, since PyO3 still calls making them "in active development".
- Publishing on PyPI belongs to the phase "Packaging and first release".

### Libraries, checked 2026-12-15 from crates.io, PyPI and the projects' own pages

| | Version | Licence | Notes |
|---|---|---|---|
| PyO3 | 0.30.1 (2026-10-14) | MIT or Apache-2.0 | Needs Rust 1.85. RUSTSEC-2026-0176, -0177 and -0013 and RUSTSEC-2025-0020 are fixed in it. Three older advisories were not read: `cargo deny` will tell |
| maturin | 1.16.0 (2026-10-29) | MIT or Apache-2.0 | Only builds the package |
| numpy (the crate) | 0.30.0 (2026-10-15) | BSD-2-Clause | Not chosen yet: the buffers of the stable interface may do, without one more library |

- Maintenance, from GitHub on 2026-12-15: PyO3 and maturin had commits this week, from several people each, and new issues get answers
  within days. rust-numpy is quieter (last change 2026-11-18, few people), and is left out for now.
- The name `geotiffy` is free on PyPI. A file there may have 100 MB, a project 10 GB.
- Python 3.10 reached its end of life on 2026-10-01. WebODM uses Python 3.14 on Ubuntu 24.04, with numpy 2.5.4 and rasterio 1.5.2.

### Parts

1. **Trial:** the package opens a file on Windows and on Linux, in one script with rasterio, which brings its own GDAL and PROJ. Both orders of
   `import`, both used in turn and in threads. The size of the package is measured. If they clash, the plan is looked at again with the user.
2. **Files and pixels:** `open`, the description, `read`, values at a place, pictures, and `write` for arrays, which the engine learns first.
3. **Tools:** convert, merge, stack, fill, calculate, reclassify, sieve, terrain, colours, contours, overviews, stats, profile, zones, volume, validate.
4. **Editing, projects and documentation.**

### Results of the Python SDK, part 1

- **No clash.** Geotiffy (GDAL 3.13.4, PROJ 9.9.0) and rasterio 1.5.2 (GDAL 3.12.2) read, write and convert in one process, in three orders of
  `import`, in turn and in 8 threads, on Windows and Linux, with Python 3.12 and 3.14. Settings given to rasterio do not reach Geotiffy. On
  Linux the library exports one name, `PyInit__engine`, and needs only libc, libm and libgcc_s.
- **The package** has 26 MB on Windows and 27 MB on Linux (PyPI allows 100), and is one for all versions of Python from 3.11. rasterio needs 3.12, so on
  3.11 the tests beside it are skipped: there, opening, reading and converting were tried by hand, on both systems. The tests of part 2
  must run there too.
- **Tests:** `crates/python/tests`, run with `uv run` (see `CLAUDE.md`), which builds the package first. Without the two repairs for forks,
  both tests for them fail.
- **Other programs' settings:** `PROJ_DATA`, `PROJ_LIB`, `GDAL_DATA`, `GDAL_DRIVER_PATH` and `PROJ_NETWORK` change nothing. `GDAL_SKIP=GTiff` in the
  environment does stop Geotiffy from opening GeoTIFFs, in the program too.
- **Forked processes hung, repaired.** Python's `multiprocessing` forks on Linux up to 3.13. GDAL's shared threads do not exist in the copy, and it
  waited for them forever: 24 of 24 copies, and rasterio with several threads hangs as well. In our build a copy makes its own threads
  (`repair_threads` in `crates/gdal-src/build.rs`): 0 of 32 hang. It only holds when no other thread is at work in the moment of the fork,
  which Python itself warns about. Not reported to GDAL.
- **A file opened before a fork is refused in the copy,** since both would move the same place in the file. Open it again there.
  Part 4 has to do the same for edits, whose temporary files belong to the first process.
- **For the release phase:** what is built on a developer's machine, the program as well as the package, holds names of its folders and with them
  the name of the user. Release builds have to leave them out.

### Results of the Python SDK, part 2

- **What a script can do:** `open`, and then the description, `read`, `at` (the pixel at a place), `picture`, `save_picture` and `convert` (so far with a
  coordinate system only); `write` for an array, and `create` for a file that is written in parts. The README has examples, which a test runs.
- **Where it is:** `crates/core/src/pixels.rs` (`read_stored`, `read_data`, `NewRaster`), `crates/python/src` and `crates/python/geotiffy`. Tests:
  `crates/core/tests/pixels.rs` and `crates/python/tests`.
- **Rules chosen** (to be changed if the user disagrees):
  - One band gives rows and columns; several, or all with `None`, give bands, rows and columns.
  - Numbers have 32 bits when that holds them exactly, otherwise 64. Whole numbers of 2^53 or more are refused unless they are read raw.
  - `like=` takes over the size, the position, the coordinate system and the value for no data. Names, units, scales and metadata are not, since the
    new pixels may mean something else.
  - The value for no data is NaN for fractions unless another is given, and none for whole numbers. Masked pixels without one are an error.
  - A read above 4 GiB is refused, unless `limit` is raised.
  - A coordinate system is an EPSG code, or anything with `to_json()` such as that of pyproj. A text never names a file or an address.
- **A new file is as safe as any other result:** its pixels go to an unfinished file, are stored again as asked for, compared one by one, and only then
  does the file get its name. On a full disk (tried on Linux, with two limits) the old file stays.
- **Checked against rasterio:** 4 kinds of compression and all 3 layouts with 10 kinds of number, the Aukerman files pixel by pixel, 300 places,
  colours, and coordinate systems from pyproj.
- **Type hints** are checked by tests: the stub against the compiled module (`stubtest`), and a right and a wrong script with mypy.
- **Found on the way and repaired:**
  - PROJ takes 50 ms to read a coordinate system from its definition, and each new file needed it three times. One that is word for word the one of its
    EPSG code is now looked up by the code (`registered` in `crs.rs`), for the program too. A small file takes 33 ms instead of 180.
  - A forked process that let go of a file its parent was still writing could hang. It now leaves alone what is not its own.
- **Measured on Windows** with 20,000 x 20,000 pixels of 32 bits (623 MB stored): written in parts and checked in 15.8 s, with 920 MB of
  memory at most; read in parts in 6.7 s, or 4.7 s raw; read whole in 6.9 s. rasterio reads the parts in 4.4 s, and in 1.3 s with all threads.
- **An idea for later:** reading with several threads, as rasterio can.
- **The tests run on** Python 3.11, 3.12 and 3.14 on Linux, and 3.14 on Windows.

### Results of the Python SDK, part 3

- **What a script can do now:** all that the commands do, with their options, apart from `edit` and pictures of projects or with a basemap. A raster has `convert`, `fill`, `reclassify`, `sieve`, `terrain`, `colours`,
  `contours`, `build_overviews`, `stats`, `histogram`, `count_values`, `profile`, `zones`, `volume`, `volumes` and `validate`. `merge`, `stack` and
  `calculate` take several files.
- **Where it is:** `crates/python/src` (`options.rs`, `making.rs`, `measuring.rs`) and `crates/python/geotiffy` (`_options.py`, `_tools.py`, `_results.py`,
  `_raster.py`). Tests: `test_tools.py` and `test_measuring.py`. The engine only got `Statistics::converted`.
- **Rules chosen** (to be changed if the user disagrees):
  - `calculate`, `merge` and `stack` take a list of files, then the result: `calculate("A - B", [dsm, "dtm.tif"], "height.tif")`. The first design had them
    one after the other, where a forgotten result would have been a source. `calculate` also takes a dictionary with names for the formula.
  - The kind of number is `dtype`, as in numpy and `create`, and not `numbers`, as in the commands.
  - `stats`, `histogram` and `count_values` give what the numbers stand for, as `read` does. The command `stats` gives the stored ones, which are here `raw=True`.
  - Where the commands print a note that places can be off, there is a warning, `InexactConversion`, which a script can turn into an error.
  - `volume` is for one outline or everything, and `volumes` for each polygon of a file.
  - `reclassify` also takes a dictionary from old values to new ones, and an array.
- **Threads:** tools that take a second file open it anew, so that two threads that compare the same two files can't wait for each other. A progress function
  that used the raster being worked on waited forever: now it gets an error.
- **Checked against** numpy (values, statistics, histograms, zones) and geometry (slopes, light, volumes, distances). 155 deliberate mistakes in the
  Python and Rust code made a test fail, after tests were added for the 17 that did not at first.
- **The tests run on** Python 3.11, 3.12 and 3.14 on Linux, and 3.14 on Windows, where they take 34 s.
- **An idea for later:** a change of coordinate system between two datums takes 0.8 s for a tiny file, half of it to say how far places can be off. It looks up
  the ways from one to the other twice, as the command does.

### Results of the Python SDK, part 4

- **What a script can do now:** everything that the commands and the window do with files. `raster.edit()` starts edits with undo, `raster.style()` gives a style to
  change and use, pictures take `basemap=`, and `Project`, `Layer` and `open_project` make, open, draw and save maps.
  [docs/python.md](docs/python.md) is the guide. A test runs all of its examples, and those of the README.
- **Where it is:** `crates/python/geotiffy` (`_editing.py`, `_looks.py`, `_projects.py`) and `crates/python/src` (`editing.rs`, `looks.rs`, `projects.rs`). Tests:
  `test_editing.py`, `test_maps.py`, `test_pictures.py`, `test_forked.py` and `test_readme.py`. The engine got styles as text, pictures of an exact size, a basemap under one
  raster, and downloads that can be stopped.
- **Rules chosen** (to be changed if the user disagrees):
  - Which pixels an edit changes has to be said: one of `polygons`, `outline`, `area`, `line` with a `brush`, `pixel`, or `everywhere=True`.
  - `edit.view()` gives a raster with the edits so far, for every tool. It is closed when the edits are saved or given up.
  - Edits that are not saved at the end of `with` are given up, with the warning `UnsavedEdits`.
  - Styles are dictionaries with what a style file holds.
  - A service that only a project names is left out, with a warning, until the script gives it itself.
  - A project with files on other computers is refused unless `other_computers=True`, since Windows offers such a computer the user's login.
- **Found on the way and repaired, for the program too:**
  - A server of map tiles that did not answer held a picture for up to 30 seconds for every two tiles, more than an hour at worst. After 8 requests in a row without an answer it is
    now left alone for a minute (`web.rs`), and in Python Ctrl+C works while tiles are downloaded.
  - Metadata with an empty text, or one that begins with a space, could be given but not saved: "the new file differs in its metadata". GDAL drops such texts. They are refused
    when they are given, with the reason (`description.rs`).
- **Decided by the user after it (2026-12-15):** the command `picture` refuses a project with files on other computers too, unless `--other-computers` is given. It opened them without
  asking. Code in `picture.rs`, test in `crates/geotiffy/tests/command_line.rs`.
- **A test that depended on speed:** the one of silent servers gave a healthy server 100 ms to answer, and failed once on a busy computer (38 of 250 copies run at once).
  The server now hangs up where it has to fail, and nothing has to answer within a short time: 250 of 250 pass.
- **Checked:** 644 tests of the engine, the commands and the window pass on Windows and 643 on Linux; those of the package on Python 3.11, 3.12 and 3.14 on Linux, and 3.14 on
  Windows (149 tests, 50 s). Of 160 deliberate mistakes in the Python and Rust code, 15 went unnoticed at first. Tests now notice all but two: one changes nothing, and one only lets
  `Basemap` ignore an argument that does not exist. A project made in Python opens in the window, and the command `picture` draws the same picture of it, byte for byte. Encrypted
  connections work inside Python (tried with a local server whose certificate is refused); no tiles of a real service were downloaded from Python.
- **An idea for later:** writing an array into a part of an existing file, as an edit that can be undone. Now a script writes a new file with `like=`.

### What can go wrong (each gets a test that makes it happen)

| What | What happens |
|---|---|
| rasterio or another GDAL in the same process | Both work, and neither sees the other's settings |
| An array of a wrong shape or kind, not contiguous, or empty | A `ValueError` that says what is expected. Nothing is written |
| A file larger than memory is read whole | An error that names the limit |
| Two threads use one open file | They take turns |
| The process is forked, as `multiprocessing` does on Linux | The copy works, with files it opens itself |
| The progress function raises an error, or Ctrl+C is pressed | The job stops, the error reaches the script, no half file stays |
| A file or an edit is used after it was closed | An error that says so |
| A script ends with unsaved edits | They are given up, the file is as it was, and the temporary files are gone |
| Something panics in Rust | An error in Python, and the process goes on |

References in the tests: rasterio for pixels and positions, numpy for computed values, and the commands for the tools.

## Done: basemap

In the first plan (2026-12-12): "One map tile layer, off until the user turns it on, since the tile service sees which area is
viewed. Needs a network library, and credit to the map's source on screen." Planned with the user from 2026-12-15.

### What there is now

- The program never uses the network: GDAL is built without curl (`ENABLE_CURL` off in `crates/gdal-src/build.rs`), no HTTP library
  is in the build, and coordinate systems are read with network access off.
- GDAL's PNG and JPEG drivers are in the build, so tiles can be decoded without a new library.
- `placed.rs` draws a raster in the map's coordinate system through a grid of converted points; `app/reader.rs` draws tiles of 512
  pixels on up to 6 threads; `map.rs` knows two kinds of layer, a raster and a missing file.
- The map's coordinate system is set by the first layer, or chosen in the window "Coordinate system".

### Proposed design

- **A basemap is a kind of layer** in the core library (`LayerData::Basemap`), so it has a row in "Layers" with shown, opacity,
  order, name and "Remove from the map", and the command line and the SDK can draw it. It is added from the menu "..." of the panel
  "Layers": "Add a basemap", with the services listed. Nothing connects before that.
- **Core, `basemap.rs`:** the services, tile numbers of Web Mercator, and drawing an area of the map in any coordinate system from
  tiles, through the grid of converted points that rasters use. The level of tiles is the one whose pixels are as large as those
  drawn, or a little smaller, and is not finer than the service has (larger pixels beyond it). Where the service has no tiles (past
  85 degrees, or outside the USA for USGS) the basemap is see-through.
- **Core, `web.rs`:** downloads with ureq (below). The User-Agent names the program, its version and the repository, as the
  OpenStreetMap policy asks. HTTPS only for the services in the list. A tile is at most 2 MB and 512 x 512 pixels, decoded by GDAL
  from memory; anything else is an error for that tile, never a crash. At most 2 connections to a server; a server that answers 429
  or 503 is left alone for as long as it says (`Retry-After`), or a minute.
- **Core, `tile_cache.rs`:** tiles are kept on disk in the system's cache folder (`%LOCALAPPDATA%\geotiffy\cache` on Windows,
  `~/.cache/geotiffy` on Linux, or beside the file `GEOTIFFY_SETTINGS` names), as long as the server's `Cache-Control` or `Expires`
  allow, 7 days when they say nothing, and asked again with `If-None-Match` or `If-Modified-Since`. At most 500 MB: the tiles used
  longest ago go first. Each tile is written whole under a temporary name, then renamed. No area is downloaded ahead of being
  viewed (the OpenStreetMap policy forbids it).
- **Credit on screen:** at the bottom right of the map, whenever a basemap is shown, never behind a button, with a link to the
  service's page. A saved picture (window and `geotiffy picture`) carries the credit in the PNG's text, and the program says to
  credit the service when the picture is shared.
- **When it fails:** without a network the cached tiles still show, and the basemap's row says "Cannot reach <service>: <reason>".
  A Linux system without certificates says so ("no CA certificates were found on this system").
- **The map's coordinate system** is not set by a basemap: on a map with only basemaps it is Web Mercator and the view is the world;
  the first raster added then sets it, as now. A map without a coordinate system (rasters with no position) cannot show a basemap,
  and its row says so.
- **Command line:** `geotiffy picture hills.tif map.png --basemap openstreetmap`, and `geotiffy picture` of a project with one.
- **Projects** save a basemap layer by its service (and the URL when it is the user's own). See the open decisions.

### Services, checked 2026-12-15 from each provider's own pages

| Service | Kind | Third-party apps | Credit | Rules |
|---|---|---|---|---|
| OpenStreetMap (`tile.openstreetmap.org`) | Map, world | Allowed: "We do not review websites or apps in advance." Best effort, no guarantee | "© OpenStreetMap contributors", on the map, bottom right | Own User-Agent; cache by the headers or 7 days; no bulk or offline download; HTTPS; avoid hard-coding the URL. QGIS ships it |
| Sentinel-2 cloudless by EOX | Imagery, 10 m, world | "Feel free to use the provided service endpoints ... directly in your application." 2018-2025: CC BY-NC-SA 4.0, non-commercial only | "Sentinel-2 cloudless by EOX IT Services GmbH (Contains modified Copernicus Sentinel data <year>)" | None stated |
| OpenTopoMap | Topographic map, world | Allowed unless the server is overloaded by mass downloads; commercial use allowed | "© OpenStreetMap contributors, SRTM; map style © OpenTopoMap (CC-BY-SA)" | Volunteers, no guarantee |
| USGS The National Map, imagery | Imagery, USA only | Public domain: "There are no restrictions." | "USGS The National Map" | Its "Imagery Topo" service was retired on 2026-11-16; "Imagery Only" remains |
| Esri World Imagery | Imagery | **Not allowed**: needs Esri software or a paid ArcGIS subscription | | Answers without a key, but its terms forbid it |
| CARTO | Map | **Not without a key** of one's own (free, 5 million requests a month non-commercial) | | Could be a user's own URL |
| Wikimedia Maps | Map | **Forbidden** outside Wikimedia projects | | |

### Network library, checked 2026-12-15

ureq 3.6.0 (2026-12-05, 11 releases in a year, two maintainers, issues answered within days) with rustls 0.23.49, aws-lc-rs 1.20.0
and rustls-platform-verifier 0.7.1: 37 crates on Windows, no OpenSSL (on AlmaLinux 9 the program still needs only libc and libgcc_s),
the system's certificates (so a company's own roots are trusted), proxies from `HTTPS_PROXY` and from the Windows settings. All
licences are on the allowed list, with no exception: ureq's own `rustls` feature is left out, since its bundled roots
(webpki-roots) are CDLA-Permissive-2.0 and would not trust a company's roots. Windows needs no NASM (prebuilt objects). No RustSec
advisory open for these versions. Not covered: proxies that need NTLM or Kerberos logins, and PAC files. reqwest was weighed: 91 to
95 crates with tokio and hyper, nothing more that is needed. Building our own HTTPS is not reasonable. The size it adds to the
program is to be measured. The same library can serve the remote files phase later, through a GDAL file system plugin.

### Parts

1. **Core and command line:** `basemap.rs`, `web.rs`, `tile_cache.rs`, `LayerData::Basemap`, `picture --basemap`, projects.
2. **Window:** the menu, the row in "Layers", the credit, tiles drawn by the reader threads as they arrive, the messages.

### Decided by the user, 2026-12-15

1. **Services listed:** OpenStreetMap, and Sentinel-2 cloudless (the latest year), marked "non-commercial use only" in the list.
   OpenTopoMap and USGS are not listed; a user can add them by their URL.
2. **A user's own service:** yes, in this phase. "Add a basemap", "Another service..." asks for a name, a URL with `{z}`, `{x}` and
   `{y}`, the largest level and the credit. HTTPS or HTTP, nothing else. Kept in the settings.
3. **Projects** save a basemap like a layer. Opening a project shows a listed service at once when this computer has shown it
   before, and otherwise asks once: "This project shows a basemap from <service>, which will see the area you view." (My reading
   for the user's own services: a project names one by its name and its URL without what follows `?`, so a key typed in a URL never
   goes into a project that is sent to others. A project whose service is not among this computer's shows the layer as not shown,
   with "Add this service", the URL filled in; nothing connects before the user adds it.)
4. **Network in checks:** tests may start an HTTP server on 127.0.0.1 only, for caching, 429 replies, timeouts and bad tiles. The
   real-window checks may download a few dozen real tiles from the listed services, for the synthetic sample's area.

### Results of basemap, part 1

- 29 new tests. Tiles drawn in UTM are pixel for pixel those of `gdalwarp -r near -et 0`, and the bounds of tiles those of mercantile
  1.2.1. 24 deliberate mistakes, all noticed once four tests were made stricter: three requests at once, a service matched by its name
  alone, tile rows beyond 85 degrees, and a credit note for a service without a credit.
- 611 tests pass on Windows (26 s), 610 in the Linux container (22 s). clippy, fmt and `cargo deny` are clean.
- Real services, over the synthetic sample at 800 pixels: OpenStreetMap in 1.5 s and Sentinel-2 cloudless in 2.7 s, 24 tiles and 475 KB
  together. Both show in the sample's round hole. The Linux program draws the same file, byte for byte.
- The Linux program without any certificates showed two faults, now fixed: the reason was jargon, and tiles that did not show were
  credited. It now says "no CA certificates were found on this system".
- The network library and the rest of this part make the program 3.1 MB larger on Windows (71.9 to 75.0 MB). It is
  79.0 MB on Linux, where it still needs only libc, libm and libgcc_s.
- `cargo deny` now looks only at the systems Geotiffy is built for, since a crate used only in browsers has a licence that is not on the
  list.
- Tiles are in `%LOCALAPPDATA%\geotiffy\tiles` and `~/.cache/geotiffy/tiles`, not in `cache` as planned. PNG tiles are decoded by the
  `png` crate, JPEG tiles by GDAL.
- A project with a basemap has version 2, which earlier builds refuse. One without stays version 1.
- `picture` leaves out a project's basemap from a service the user added, since it does not read the window's settings.

### Results of basemap, part 2

- 18 new tests, with a tile server on 127.0.0.1. 33 deliberate mistakes, all noticed once five tests were made stricter or added.
- The tests found a fault: a tile that had just arrived was downloaded once more, which nearly doubled the requests. Fixed before anything
  was merged; each tile in view is now asked for once.
- Tiles are drawn as triangles that the graphics card bends into the map's coordinate system, at the size closest to their own, so that
  writing can be read. Until a tile arrives, a coarser or finer one stands in. The pieces lie within half a pixel of where PROJ puts them.
- 629 tests pass on Windows (26 s), 628 in the Linux container (16 s). clippy, fmt and `cargo deny` are clean.
- The real window, on Windows and in WSL, with 28 real tiles in all: OpenStreetMap around the sample and through its hole, the world on Sentinel-2
  pictures, the saved picture, the project and its question. One fault seen and fixed: messages covered part of a long credit.
- The program is 75.4 MB on Windows and 79.2 MB on Linux.
- Decided on the way: a project's question is asked only for basemaps that it shows, and closing it means no. The command line does not read
  the services added in the window, since scripts should not depend on the window's settings; `--basemap` takes an address instead.
- A tile that failed is asked for again after 30 seconds, then less and less often up to 8 minutes, or at once with "Try again".

## Done: projects and settings

In the first plan (2026-12-12): "Layers, order, styles and view in one file; recent files and remembered settings." Planned with
the user from 2026-12-14.

### What there is now

- Nothing is remembered between runs: the window opens at 1200 x 800, the panels in their first places, and the file dialogs
  start wherever the system wants.
- A style can be kept beside its raster (`hills.tif.style.json`, `style_file.rs`) or saved anywhere. The map opens a raster with
  the style kept beside it, and finds its ranges again.
- For each layer, the map holds its file, its name ("Rename" in its "..." menu in "Layers"), whether it is shown, its opacity and
  its style. The map's coordinate system is set by the first layer, or chosen in the window "Coordinate system". The window holds
  the view (centre and scale) and the place of each of its 7 panels.
- The map's tools have "Open" (Ctrl+O) for rasters, and the window takes dropped files. Ctrl+S saves the edits of the layer in
  "Edit".

### Proposed design

The project file, in the core library (`project.rs`), so that the command line and the SDK read it too:

- JSON with a version number, as style files have. For each layer from the top: the file, the name, whether it is shown, the
  opacity and the style. Also the map's coordinate system and the area the view shows (not its scale: the window can have
  another size when it opens).
- Files inside the project's folder are named relative to it, so the folder can be moved or sent with its project. Any other
  file is named in full, so it is still found when the project's folder moves without it (changed while building: `../` names
  broke when only the project's folder moved).
- A layer opened from a project takes the project's style, not the one kept beside its file. Ranges are found again, as for
  style files.
- A file that is missing or cannot be read stays in "Layers", marked, with "Find the file" in its "..." menu, and the rest
  opens. Saving the project keeps it.
- Unsaved edits are not part of a project: it names files, and saving it says so when a layer has unsaved edits.
- A project is untrusted input: its size, the number of layers (1,000), the length of names and every number are bounded and
  checked, and a wrong one is an error message that names the project. A coordinate system is read with GDAL's limits for
  untrusted text (no file and no network), and Windows names of devices (`\\.\`, `\\?\GLOBALROOT\`) are refused.
- A project can name files on other computers (`\\server\share\a.tif`), and Windows offers such a computer the user's login when
  a file there is opened. The window asks before it opens files on a computer other than the project's own (found while building).
  Remote files over HTTP come in a later phase, with their limits.

In the window:

- Opening a project replaces the map's layers, and asks first when edits or project changes would be lost, as closing the
  window does now. A project dropped on the window opens too. The window's title shows the project's name.
- Closing the window, or opening another project, asks to save a project that has changed. A map that was never saved as a
  project never asks.

On the command line:

- `geotiffy hills.geotiffy` and `geotiffy view hills.geotiffy` open it in the window.
- `geotiffy picture hills.geotiffy map.png` draws its shown layers with their styles, over the area of its view.

Settings, kept by the window itself, with nothing to save:

- The window's size and place, the panels' places, the last folder of each file dialog, and the 10 files and projects opened
  last. Whether a panel is open is not kept (changed while building): "Layers" and "Results" are always open, and the others open
  from a layer's menu, for that layer.
- Through eframe's own `persistence` feature, in the folder it chooses: `%APPDATA%\geotiffy\data` on Windows,
  `~/.local/share/geotiffy` on Linux. It adds one crate, `ron` (checked 2026-12-14 on crates.io and GitHub: 0.12.3 of 2026-10-28,
  three releases in 2026, commits this week, several regular contributors, MIT or Apache-2.0, needs only `serde`, `bitflags`
  and `typeid`). Writing our own JSON file instead would also mean keeping the window's place ourselves, which eframe already
  does, also when a screen has gone (checked in egui-winit 0.38: `clamp_position_to_monitors`). The feature also brings `enumn`
  0.1.14 (dtolnay, a finished macro crate of 2024-07) for accesskit's serde support; `cargo deny` is clean.
- A damaged settings file means the first settings, never a failed start. The tests use settings in memory.

### Decided by the user, 2026-12-14

- Projects end in `.geotiffy` (JSON inside), so that the release can give them an icon and open them on a double-click.
- A menu "File" replaces "Open" at the start of the map's tools: Open (rasters or a project, Ctrl+O), Recent, Save project, Save
  project as, New (an empty map), Save picture (moved from the tools).
- Without a file, the window starts empty and lists the files and projects opened last on the empty map. Nothing opens by itself.
- A project keeps nothing more than the layers (file, name, shown, opacity, style), their order, the map's coordinate system and
  the view. Panels are settings of the window; drawn lines and the choices in "Export" and "Analyse" are work of the moment.

### Results of projects, part 1

- 7 tests in the core library and one for the command line. 14 deliberate mistakes (names, `..`, Windows device names, each bound,
  hidden layers, order, size of the picture, other computers, layers that a save could replace, `--style`), all noticed.
- 572 tests pass on Windows (26 s) and in the Linux container (13 s). clippy and fmt are clean. No new dependency.
- `geotiffy view` and a bare `geotiffy map.geotiffy` still take rasters only: the window learns projects in part 2.

### Results of projects, part 2

- 6 window tests. 15 deliberate mistakes, all noticed once two tests were added: ranges found again count as no change (and typed
  ones do), and a loop in the title's test that never ended now fails with a message.
- A test found a bug: closing the window when only the project had changed cancelled the close and asked nothing. Closing now asks
  about edits first, then about the project.
- A project's style that no longer suits its file shows the layer in its first look and says why, instead of quietly using the style
  kept beside the file. The same holds for a reload.
- The test of files on other computers uses `\\127.0.0.1\...`, which never leaves the machine. A first version used a `.invalid`
  name, which sent one name lookup to the network.
- 578 tests pass on Windows (25 s), 577 in the Linux container (13 s; the test of other computers is for Windows only). clippy and fmt
  are clean.
- Real window on Windows: the menu, "Save project", "New" and opening the project again, with the same layers, view and the title
  "hills - Geotiffy". In WSL the window stays open on Wayland and X11, with the menu "File".

### Results of projects, part 3

- 3 new tests (settings across runs and nonsense in them, recent files, the folders of dialogs). 18 deliberate mistakes, all
  noticed once two were fixed: one mistake did not build, and one was missed since the test put a project in "Recent" by hand. A
  saved project now goes first in "Recent" too, as in QGIS.
- Not testable automatically: that a dialog starts in the remembered folder (rfd cannot say where a dialog will start).
- eframe saves on its 30-second timer only while it draws, so an idle window saves when it closes. Checked in WSL with
  `restart-in-wsl.sh` (new in the check-window skill): closed as a window manager asks, the settings held the file, and the next
  start listed it under "Opened last:".
- On Windows eframe asks the system for `%APPDATA%`, so the first real-window check there wrote the user's own settings (deleted
  afterwards, as the user agreed). Hence `GEOTIFFY_SETTINGS`: every script of the check-window skill now keeps its settings in its
  scratch folder, and a second run there lists under "Opened last:" what the first opened, on Windows as in WSL. After the checks,
  neither `%APPDATA%\geotiffy` nor `~/.local/share/geotiffy` in WSL exists.
- A Linux-only test still called the save dialog the old way; only the container build found it.
- 582 tests pass on Windows, 581 on Linux. clippy, fmt and `cargo deny` are clean.

### Parts

1. **The project file and the command line:** `project.rs` in the core library (reading, checking, writing through `new_file.rs`,
   relative names), `geotiffy view` and `geotiffy picture` for projects, `docs/command-line.md`.
2. **Projects in the window:** the menu "File", opening and saving, layers whose file is missing, the title, the questions before
   changes are lost.
3. **Settings:** eframe's persistence, the window's size and place, the panels, the last folders, the recent files on the empty
   map and in "File".

## Done: editing with undo

**Goal:** change the pixels of a file and what it says about itself, see it at once, take it back, and save without risk to the
original.

**Decided by the user, 2026-12-14:**

- **Edits:** set pixels to a value or to no data, for one pixel, inside a drawn outline or inside the polygons of a file. Also fill
  from the surroundings, raise or lower (add or multiply), smooth, and paint with a brush.
- **"Save" replaces the original** and keeps no copy of it. A checkbox, off at first, keeps the old file beside the new one.
  "Save as" is always there.
- **Undo works until the layer or the program is closed,** also after saving. Unsaved edits are lost in a crash.
- **JPEG files stay JPEG.** Only blocks with edits change slightly, and the panel says so before saving.

**Proposed with the plan:**

- A panel "Edit", opened with "Edit" in a layer's "..." menu in the Layers panel. It docks on the right at first, like Analyse. It has
  the edits, the description of the file (coordinate system, nodata, scale, offset, unit, names of bands, metadata), undo, redo and
  saving. Ctrl+Z, Ctrl+Y (also Ctrl+Shift+Z) and Ctrl+S do the same.
- The map and every tool see unsaved edits. The Layers panel marks such a layer, and removing it, reloading it or closing the program asks
  first.
- Values are typed as a click on the map shows them, with the scale and offset of the band. What a kind of number cannot hold is
  refused, or rounded for whole numbers, and the panel says so.
- Another coordinate system only says where the pixels lie. Converting them is in Export, and the panel says so.
- Changing the nodata value can change the pixels that have the old one with it. A file without one gets a value that no pixel has when an
  edit needs it.
- PNG, JPEG, ERDAS Imagine and ASCII grid files can be edited, and saved as a new GeoTIFF.
- The command `edit` writes a new file, and replaces the old one only with `--in-place`.

**How it works:**

- The original is never written to. Each changed block is kept whole in a temporary file, once for each change, with smaller copies of it.
  Undo and redo choose which version of a block counts. A virtual raster lays these blocks over the original, as it does with temporary
  overviews today, so drawing, tools and export read it like any other file.
- Saving copies the file, writes the changed blocks and the description into the copy, renews the overviews there, checks the
  copy, and swaps it in with `new_file.rs`. A cloud-optimized file is written anew, since changing one breaks its layout.

**Build, in three parts, each merged when tested:**

1. The engine: edits, undo, saving and the description, for a value set inside an outline, and the command `edit`.
2. The window: the panel, outlines and polygons, undo and redo, saving, and the questions about unsaved changes.
3. More edits, also in the command: filling (with `gaps.rs`), raising and lowering, smoothing. The brush, in the window only.

**Part 3, decided by the user on 2026-12-14:**

- Fill changes all the chosen pixels, from the data outside them, so that an object drawn around is gone. "Only pixels without data"
  (`--only-gaps`) limits it to holes. With "Everything" only holes can be filled.
- Raising, lowering and multiplying cut off results at the lowest or highest value the file can hold, and say how many.
- The brush's size is in pixels of the file.

**Part 3, proposed with the plan:**

- **The panel "Edit", section "Pixels":** "They get" becomes "Change them", with: a value, no data, filled from around them,
  raised or lowered (a number added), multiplied, smoothed. "Change" (which pixels) gets "A brush".
- **Fill** uses `gaps.rs`, as the command `fill` does: the mean of the nearest data in each of four quarters, the nearer counting more;
  classes and palettes take the nearest value. The data comes from outside the chosen pixels (or from all pixels with data, with
  "Only pixels without data"), read with a margin, so the result does not depend on where pieces begin. The distance is found by itself (far enough to reach the middle of the chosen pixels, at most
  1,000), or typed. Pixels with no data near enough stay as they were, and the panel says how many.
- **Raise, lower, multiply** work on the values a click shows (scale and offset counted in). Pixels without data stay so. Whole numbers
  are rounded, and results the file cannot hold are cut off at its limits. A result that lands on the nodata value gets the nearest value beside it, as overviews do, and the panel says so.
- **Smooth:** a weighted mean over a circle of a given radius in pixels (1 to 50), the weights a bell curve, as a blur in an image
  editor. Pixels without data neither change nor count. Pixels outside the chosen ones count but stay. Classes and palettes are refused:
  their values cannot be mixed (sieve is for them).
- **The brush:** a circle on the map that follows the pointer. Dragging paints; on release the stroke is one edit and one step of undo,
  with whatever "Change them" says. While the brush is chosen, dragging no longer moves the map (the right or middle button does). In the
  engine the stroke is a new `Spot::Stroke` (a line in pixels of the file and a radius), so pixels are chosen exactly, without buffering
  polygons (GDAL here has no GEOS).
- **The command `edit`:** `--fill [--distance N] [--only-gaps]`, `--add X`, `--multiply K`, `--smooth RADIUS`, each with
  `--polygons`, `--area`, `--pixel`, `--everywhere` and `--bands`, and one of them with `--value` and `--no-data` at a time.
- **References in the tests:** `GDALFillNodata` without smoothing for fill (as for the command `fill`), numpy for raise, multiply and
  smooth, and the same pixels through the engine and through a saved file.

**What can go wrong (each gets a test that makes it happen):**

| What | What happens |
|---|---|
| Fill finds no data near enough, or smoothing meets only gaps | An error that says so, and nothing changes |
| A filled or smoothed area is very large (all of a 20,000 x 20,000 file) | Pieces with their margin, progress, stop; memory bounded. Time measured and recorded |
| A brush stroke leaves the file, or is a single click | Only pixels in the file change; a click paints one circle |
| Saving fails halfway, the disk is full, or it is stopped | The original is as it was, and the edits are still there |
| Another program has the file open, or the folder cannot be written | An error that says so. The edits stay, and "Save as" is offered |
| Another program changed the file since it was opened | "Save" is refused with the reason, and "Save as" is offered |
| The disk for temporary files is full | That edit is refused, and the ones before it stay |
| A very large area is edited | It runs with progress and can be stopped. Memory stays bounded |
| A value does not fit the kind of number, or an edit hits no pixel | An error that says so, and nothing changes |
| A block that is to be changed is damaged | An error that names it, and nothing changes |
| The file is in use by the program's own threads | They close it first, as when overviews are replaced |

### Tried before planning

On 2026-12-14, with rasterio 1.5.2 (GDAL 3.12.2) and a file of 20,000 x 20,000 pixels, 924 MB with Deflate and overviews:

- Copying it took 0.5 s, changing 100 x 100 pixels in the copy 0.14 s, and 4,000 x 4,000 pixels 1.8 s. The pixels compared outside the
  edit were the same. The copy grew by 0.4 and 28 MB, since the old blocks stay in it as unused space.
- Coordinate system, nodata, scale, offset and metadata changed in the copy in 0.01 s.
- GDAL does not renew the overviews in the file, so they would show the old values. It refuses to change a cloud-optimized file unless
  told that its layout may break.
- A virtual raster of the original and 1,600 changed blocks, which is the whole file, opens in 16 ms and reads a tile in 40 ms (18 ms
  without edits). Showing all of it took 3 s, and 0.13 s once the changed blocks had smaller copies.
- To settle in part 1: averages of the whole view with edits were off in that trial. The narrow blocks at the right and lower edge are
  suspected. Check: zoomed out, unsaved edits must look as they do after saving.

### Review of the tests

Asked by the user on 2026-12-14: "review the tests for usefulness and ensure they are meaningful with purpose; along with
performance improvements to reduce test runtimes and wait times." Done before part 3, on its own branch.

- Measure first: the time of each test, and of the whole run, on Windows and in the Linux container.
- Each test checks a behaviour or a failure mode that a user or a script would notice. Tests that repeat another, or whose
  assertions could not fail, are merged or removed; each removal is named in the results with its reason.
- Shorter waits: fixed numbers of frames and sleeps in the window tests become waits for a condition, and large synthetic files
  are made smaller where a smaller one checks the same, or are written once and shared.

### Results of the review of the tests

2026-12-14, branch `tests-review`:

- **Time:** the whole run on Windows took 28.8 s and takes 21.6 s now (20 tests side by side, as nextest chooses), with the same cases.
  Three tests that try many damaged or cut-short files, and the stops at every point of a computed result, took most of it: they now spread
  their cases over all processors (`test_files::in_parallel`). Showing a file in another coordinate system converted 45,000 points one by
  one (3.2 s); one call for all of them takes 0.28 s. The window tests wait for a condition everywhere; between frames they now sleep 15 ms
  instead of 5, which leaves processors to the tests beside them (30 ms was no faster). Fewer tests at once (`-j 8`, `-j 12`) was slower.
  In the Linux container all 551 pass in 12.3 s (not measured there before the review: a second checkout would build GDAL again).
- **A test that did not check its name:** "a damaged block is an error where it is needed and kept elsewhere" used a file of one piece,
  so nothing elsewhere could be kept. It uses a larger file now, edits a piece above the damage and saves it.
- **Merged** (554 tests before, 551 now): the two tests of a file without data, overviews made without asking into the test that
  replaces old ones, and a range and values that cannot be found. Removed: a calculation's check that a shown file is not replaced,
  which the export's test makes, the complex numbers in "whole numbers too large to compute with are refused", which another test checks
  with the place in the formula, and a line that moved a file nobody looked at afterwards.
- **Checks added where a test looked at less than its name says:** where a chart docks (left, right, below, floating), that `convert
  --bands 4,2` puts the bands in that order, and the width of what `--polygons` keeps.
- **Window tests split by panel:** the 2,600 lines in `app/tests.rs` are now `tests/map.rs`, `styling.rs`, `exporting.rs`,
  `analysing.rs` and `editing.rs`, with the helpers they share left in `tests.rs`.
- **Left as they are, on purpose:** the lists of invalid inputs that each expect an error (each is a different input), the tests of
  very large files in the window (overviews are made without asking only above 50 million pixels), and the test that stops a save
  at every moment (its 10 s are spread over all processors already).

### Results of editing, part 1

2026-12-14:

- Overviews with edits are those that GDAL builds from the edited pixels, to 1 for whole numbers and 0.001 for fractions, also with nodata
  values, masks and opacity. Classes stay classes.
- The averages that were off in the trial are right: zoomed out to 1:2, 1:4 and 1:8, unsaved edits look exactly as they do after saving. At
  sizes between, up to 3% of the pixels can be the one beside, since GDAL rounds positions at the borders of what has changed.
- Time and memory on Windows, 20 threads, with 20,000 x 20,000 heights (797 MB in Deflate tiles, and 263 MB of overviews beside them),
  opening and saving included. Other programs were running:

  | `edit` | Time | Most memory |
  |---|---|---|
  | `--pixel` | 2 s | 49 MB |
  | `--polygons`, 81 million pixels inside | 12 s | 593 MB |
  | `--everywhere`, to a new file | 37 s | 597 MB |
  | `--nodata` with `--replace-nodata` | 9 s | 544 MB |
  | `--unit` | 1 s | 33 MB |

- Saving writes only blocks that differ, so the others keep every bit, in JPEG files too. What the old blocks took stays in the file as
  unused space: it grew by 1.6 MB here, and does not shrink when edits make the pixels simpler. `convert` writes it compactly.
- A cloud-optimized file is written anew and stays one, with blocks of 512 pixels. With JPEG inside it is changed block by block and is
  not cloud-optimized any more, since writing it anew would cost detail everywhere. The command says so.
- A JPEG file without a way to mark missing data gets a mask, since JPEG would change a nodata value.
- A LERC file that allows small errors gets no new ones: changed blocks are stored exactly. GDAL has no public setting for that, so
  `raster.rs` calls a C++ function inside it by its compiled name. If a later GDAL changes it, the build fails.
- GDAL loses a new mask when the overviews get theirs in the same step. The file is closed in between.
- `info` shows names, units, scales and offsets of bands, and with `--json` the metadata.
- The program is 70.1 MB on Windows (0.8 MB more) and 72.9 MB on Linux, where all tests pass too.
- Put wrong on purpose in 49 places, the code passed the tests in 10 at first. The tests notice all of them now.

### Results of editing, part 3

2026-12-14:

- Fill, raise, multiply and smooth read each piece with a margin, so results do not depend on where pieces begin: fills are those of
  `GDALFillNodata` on the same pixels made gaps, also across pieces, and smoothing is that worked out pixel by pixel. A bug that this
  found before it was merged: the chosen pixels of a neighbouring piece counted as data for a fill. Put wrong on purpose in 21 places
  of the engine and the command, the tests noticed all of them in the end; at first 2 went unnoticed (the overviews of smoothed pixels,
  which the test that compares unsaved edits with saved ones cannot see, and `--only-gaps` alone).
- Time and memory on Windows, 20 threads, 20,000 x 20,000 heights in Float32 (1.1 GB in Deflate tiles, 300 round gaps, 261 MB of overviews
  beside them), to a new file, saving included. VS Code, Docker with its WSL stacks, Discord and Brave were running:

  | `edit` | Time | Most memory |
  |---|---|---|
  | `--pixel --smooth 5` | 1.8 s | 49 MB |
  | `--area` of 3,000 x 3,000 pixels `--fill` (1 million in the middle are farther than 1,000 pixels from data, and stay) | 7.3 s | 266 MB |
  | the same `--smooth 50` | 4.6 s | 211 MB |
  | `--everywhere --add 1` | 41 s | 628 MB |
  | `--everywhere --smooth 3` | 44 s | 629 MB |
  | `--everywhere --fill` (only gaps) | 28 s | 637 MB |
- The window: "They are:" in the panel "Edit" offers "Set to a value", "Set to no data", "Filled from around them", "Raised or lowered",
  "Multiplied" and "Smoothed", and "Change:" offers "A brush". While it is chosen the left button paints and the right or middle one
  moves the map; another tool, or closing the panel, puts it down. Strokes made while an edit runs wait for it. A brush of 1 paints the
  pixels its line passes through. Put wrong on purpose in 9 places of the window's code, the tests noticed all of them after one check
  that could never matter was removed.
- The real window on Windows: `check-window` paints a stroke with the brush (the map stays where it is) and fills a drawn square. A fill of
  a large area shows a cross of straight seams, as `GDALFillNodata` does without its smoothing passes: "Smoothed" afterwards softens it.
  On Linux the window opens and shows the file as on Windows; all 564 tests pass on Windows and in the Linux container.

### Results of editing, part 2

2026-12-14:

- The real window on Windows: `check-window` has a script, `edit.ps1`, that gives a pixel a value, takes the data out of a drawn
  outline, undoes and redoes it, saves with the old file kept and closes with an edit that is not saved, which asks. Only the edited
  pixels differ from the original afterwards (compared with rasterio), and the old file is the same to the byte. On Linux the window
  opens and shows the file as on Windows; the panel there is checked by the tests.
- Time and memory: the panel calls the engine measured in part 1, in a thread of its own, so the window stays responsive. The tests
  edit and save all 67 million pixels of a synthetic survey in the window.
- Saving waits until nothing else reads the file (an export, the map's own threads, which are told to let go), since Windows does not
  replace a file that is open. Closing the window waits for an edit or a save that is under way, but not for a file dialog.
- 554 tests pass on Windows, 549 of them also in the Linux container before the last 5 were added. The program is 70.3 MB on Windows and
  73.1 MB on Linux.
- Put wrong on purpose in 79 places, the code passed the tests in 42 at first; new tests and checks notice 27 of them now. Of the 15
  left, these change nothing that a test can see: the gate waking readers by a signal rather than by polling, forgetting the edits
  of another layer (only one layer of a file can have any), using a view after saving when the file alone would do, the text of a
  question that has no layers left. These need injected faults or exact timing to show: a failure while showing an edit after it
  was made, the file being opened by a reader in the moment between waiting and replacing it, a save that fails after the file was
  let go (the other layers are then read anew), a stop while the file dialog is open, a step that is stopped by the user, a step under
  way that counts as an edit for the other layers of its file, and stopping the step of a layer that is removed. Some small parts of the panel are not checked: the checkbox for pixels with the old
  nodata value staying as it was when the file changes, "Change what it says" while a step runs, and "Save the edits" in the
  question when only some of the layers can be saved.

### Results of smoothing what is filled

- Filling takes the nearest data in each quarter, as GDAL does, which leaves seams in large gaps. The bell curve of the edit "Smoothed" now
  can follow, on the filled pixels only: those with data count, and stay exactly as measured. The result does not depend on the pieces in which a
  file is worked on. Classes are refused.
- The radius begins at 10 pixels. On synthetic ground with a hole of 400 x 400 pixels, the largest step between neighbours was 7.92 m without
  smoothing, 0.89 m at radius 5, 0.46 m at 10, 0.23 m at 20 and 0.16 m at 50, where the ground itself has 0.68 m. Wider hardly helps, and
  from about 20 on it moves small fills (40 x 40) away from the true ground.
- GDAL's own smoothing (passes of 3 x 3 pixels) was not taken: it takes many passes to reach as far, and one radius is easier to choose.
- Of 17 deliberate mistakes the tests noticed 15 at first. A margin without the radius went unnoticed, in files and in edits: the gaps in the
  tests were filled from so near that it did not matter. Now both are noticed.
- Looked at in the real window on Windows (`edit.ps1`): the seams of a plain fill are sharp, and soft with a radius of 10.

## Done: analysis

**Goal:** compute something from rasters: numbers, charts, new rasters and lines. Each tool is in the window and is also a command.

**Decided by the user, 2026-12-14:**

- **Charts:** a new panel, "Chart", below the map and above the status bar. It can float or be closed. Panels learn to dock at the
  bottom.
- **Missing values in formulas:** any missing value makes the result missing, as in QGIS, also for `min`, `max`, `AND` and `OR`. The
  branch of `if()` that is not taken does not count. `ifmissing(B, 0)` replaces missing values on purpose.
- **Volumes:** against a typed level, a base found from the heights along the drawn outline (a tilted plane, the lowest or the
  mean), or a second raster.
- **Contours:** GeoJSON, Shapefile and DXF. GeoPackage waits for vector layers.

**Agreed with the plan:**

- One panel, "Analyse", opened with "Analyse" in a layer's "..." menu in the Layers panel. It docks on the right at first, like Export,
  and has the choice of the tool at its top. The rasters that it makes are files that become layers. Numbers show in "Results".
- Values are those that a click on the map shows, with the scale and offset of the band applied. Division by zero, and roots and
  logarithms of negative numbers, give no data.
- Areas, slopes and volumes are in metres on the ground, not in units of the map.
- The terrain tools are our own, from the code of the relief style. GDAL is the reference in the tests.
- Our own code draws the charts. A formula has no live preview on the map.

**Build, in four parts, each merged when tested:**

1. Charts and numbers: the panels "Chart" and "Analyse", histogram, profile, and unique values with counts and areas. Commands:
   `stats --histogram` and `--values`, `profile`.
2. Calculator, reclassify and removing small patches. Commands: `calculate`, `reclassify`, `sieve`. They share the path of `convert`
   (`compute.rs`), which gets one step between reading and storing.
3. Terrain and contours: slope, aspect, hillshade, ruggedness, roughness, topographic position, colour relief. Commands: `terrain`,
   `colours`, `contours`.
4. Zones and volumes. Commands: `zones`, `volume`.

**What can go wrong** (each row gets a test that makes it happen):

| What | What happens |
|---|---|
| A formula is wrong, huge, deeply nested, or names a band or layer that is not there | An error that shows the place. Nothing is written |
| The files of a formula do not overlap, or the result holds no data | An error that says so |
| A result does not fit the chosen kind of number | As in `convert`: refused and counted, unless cut off or stretched |
| A contour interval would give millions of lines | The number of levels is limited before starting. Stopping works, and no half file stays |
| Writing fails halfway, also between the files of a Shapefile | The old result stays, or an error names what is incomplete |
| Contours or patches need more memory than there is | Measured on a large noisy surface first. A limit with a clear message if needed |
| A line or an outline leaves the raster or crosses gaps | The chart has gaps, and a volume says how much of the area has no data |
| A base cannot be found: too few heights along the outline, or all in a line | An error, not a wrong plane |
| Zones are lines, have no coordinate system, or have too many values | An error that names the file and the reason |
| A block is damaged | An error that names the file, and no result |

### Results of analysis, part 1

2026-12-14:

- Histograms match numpy, distances along a line and the ground that pixels cover match pyproj (areas within 0.01%, from degrees,
  Web Mercator, around the pole and with pixels of 5 cm), and a profile has the values that a click shows.
- Time and memory on Windows, 20 threads, with 20,000 x 20,000 pixels in Deflate tiles. Other programs and a build were running:

  | Task | Time | Most memory |
  |---|---|---|
  | `stats` of heights (32-bit fractions), to compare | 9 s | 569 MB |
  | The same with a histogram of 256 steps | 15 s | 569 MB |
  | Count 12 values of 8 bits | 9 s | 449 MB |
  | Count all heights, rounded to centimetres | 17 s | 570 MB |
  | A profile from corner to corner, 20,000 places | 0.2 s | 91 MB |

- The chart of a large raster uses some of its pixels, and says so. The commands count all of them.
- The window shows what the values stand for, with the scale and the offset of the band. The commands `stats` and `validate` speak of
  what the file stores, as before.
- Layers in one profile share the axis. Their units show beside the pointer when they are not the same.

### Results of analysis, part 2

2026-12-14:

- 504 random formulas were worked out by the program and by numpy: 476 gave the same, 24 were refused because numpy has no value
  there either, or one too large, and 4 differ in one pixel each. All 4 use `atan2`, where the sign of a zero may decide (not looked
  into further). Files with other pixels match `gdalwarp` within 0.1, since GDAL rounds places to an eighth of a pixel. Removed
  patches match a slow and simple search in the tests.
- Time and memory on Windows, 20 threads, with 20,000 x 20,000 pixels in Deflate tiles. Other programs were running:

  | Task | Time | Most memory |
  |---|---|---|
  | `convert` to 64-bit fractions, to compare | 43 s | 768 MB |
  | `calculate "A-B"` | 43 s | 875 MB |
  | `calculate "if(A>B+1.1,sqrt(A)*sin(B),ifmissing(A,0)^2)"` | 45 s | 874 MB |
  | `reclassify` heights into 3 classes | 19 s | 821 MB |
  | `sieve` classes with 5% specks | 55 s | 1.1 GB |
  | `sieve` close to the limit of 80 million patches | 56 s | 3.0 GB |
  | `sieve` beyond the limit: refused | 7 s | 589 MB |

- GDAL's sieve takes memory for every patch and fails badly when there is none left, so the patches are counted first.
- In the window a formula calls layers by their names. Two with the same name become "dem" and "dem (2)". A layer that the formula
  does not use is not opened, so a damaged one spoils nothing.
- The panel "Chart" closes with tools that have none.

### Results of analysis, part 3

2026-12-14:

- Slope, aspect, hillshade, ruggedness, roughness and position match `gdaldem` inside the raster, within the tolerances in the tests. At
  the edges and beside gaps, where `gdaldem` gives nothing by default, the ground is taken to go on as on the other side.
- Contours cross the pixels where GDAL's do, and GDAL's where ours do. On pure noise every crossing is used exactly once. The lines are
  traced by our own code: GDAL's looks through every open line of a height for each piece it adds (read in its source; how much
  slower that is has not been measured).
- Time and memory on Windows, 20 threads, with 20,000 x 20,000 pixels in Deflate tiles. Other programs were running:

  | Task | Time | Most memory | Result |
  |---|---|---|---|
  | `terrain slope` | 27 s | 829 MB | 1.3 GB |
  | `terrain hillshade` | 16 s | 796 MB | 395 MB |
  | `terrain ruggedness` | 23 s | 826 MB | 1.3 GB |
  | `colours` | 40 s | 1.0 GB | 120 MB |
  | `contours`, smooth ground, Shapefile | 21 s | 644 MB | 242 MB |
  | The same as DXF | 19 s | 641 MB | 372 MB |
  | The same as GeoJSON | 84 s | 644 MB | 325 MB |
  | `contours`, rough surface, Shapefile | 124 s | 751 MB | 2.9 GB |
  | `contours`, pure noise, Shapefile: refused at 4 GB, its largest size | 167 s | 295 MB | none |

- GDAL hands each number of a DXF file to Windows on its own, which took 278 s instead of 19 s. So GDAL writes the frame of a drawing (header,
  layers, units), and our code the lines in it. Rings are closed ones in DXF. GDAL reads every file back and counts the lines.
- Most of the time for GeoJSON goes into GDAL's writing and reading. It is left to GDAL, which also splits lines at 180 degrees.
- The lines of a Shapefile get their names together, the `.shp` last. If one cannot be put in place, the old files come back.
- Writing DXF files makes the program half a megabyte larger: 69.3 MB on Windows.
- After a Shapefile, GeoJSON or DXF file is written, it is read back and its lines are counted. Nothing in the tests makes GDAL lose a
  line, so only that this check passes is tested, not that it fails.
- The window cannot show contours yet, so it says how many it wrote. That comes with vector layers.

### Results of analysis, part 4

2026-12-14:

- Pixels, mean, standard deviation, lowest, highest and sum in three wavy outlines are those of rasterio 1.5.2 and numpy. Areas and
  volumes are larger than theirs by as much as the ground is larger than its map: 0.08% there.
- Volumes of cones, pits and blocks are those of geometry to 0.1%, on level ground and on a slope, and from heights in feet.
- Time and memory on Windows, 20 threads, with 20,000 x 20,000 pixels in Deflate tiles. Other programs were running:

  | Task | Time | Most memory |
  |---|---|---|
  | `zones`, 10,000 polygons | 9 s | 621 MB |
  | `zones`, one outline with 50,000 corners | 8 s | 624 MB |
  | `zones`, the classes of another file | 13 s | 674 MB |
  | `volume --level` | 8 s | 610 MB |
  | `volume --against` another surface | 15 s | 668 MB |
  | `volume --base plane`, one outline that winds along 10 million pixels | 13 s | 1.2 GB |
  | `volume --base plane`, 10,000 outlines | 16 s | 1.2 GB |

- A base from an outline reads the file twice: first the heights along the outline, then those inside. All outlines together may be
  10 million pixels long.
- A pixel belongs to an outline when its middle lies inside, as everywhere in the program. Counting cut pixels by their share would
  need GEOS, or our own code for it.
- Put wrong on purpose in 41 places, the code passed the tests in 20 at first. The tests notice all of them now, except one that
  changes no result.

### Checked before planning

On 2026-12-14:

- QGIS 4.4.0 (its source): every function of two values gives no data when one is missing, `if()` looks only at the branch that is
  taken, and division by zero gives no data. Its volume tool knows only a fixed level and multiplies by the size of a pixel in units of
  the map.
- GDAL 3.13.4 (its source): GeoJSON and Shapefile are always built in, DXF has to be switched on and needs no library. It writes the
  height of a line and no coordinate system. `GDALSieveFilter` works on whole numbers of 64 bits.
- `GDALContourGenerateEx`, `GDALSieveFilter` and `GDALDEMProcessing` are in `gdal-sys` 0.12.0.

## Done: convert and process files

**Goal:** make a new file from one or several others: another area, coordinate system, pixel size, set of bands, kind of
number or way of storing. Each tool is in the window and is also a command.

**Decided by the user, 2026-12-13:**

- **Window:** one form, "Export", opened with "Export" in a layer's "..." menu in the Layers panel. It is a panel that docks
  on the right at first, like Style. Everything starts as "same as the file", and all changes happen in one go.
- **Datum grids:** the common ones are built into the program: USA, Canada, Britain, France, Spain, Germany, New Zealand and
  the older Australian datums. Elsewhere the program says how accurate a result is. This needs a trial first: ask the
  user again if it fails.
- **Compression that loses detail:** offered and clearly marked, JPEG with a quality for photos and rounding to a chosen step
  for heights (LERC). Deflate stays the default.

**Build, in three parts, each merged when tested:**

Part 1, export (done):

1. One job in the core library that clips, reprojects, resizes, picks and reorders bands, and changes the kind of number,
   so that pixels are resampled once. `convert` gets the same options, and works as today without them.
2. Area: the whole file, what the map shows, a rectangle or polygon drawn on the map, typed limits, or the polygons of a
   GeoJSON or Shapefile. Outside a polygon there is no data: the file's nodata value, or else a mask.
3. Resampling: nearest for palettes and for bands that hold classes, bilinear for others, and the average when pixels become
   larger. It can be changed.
4. Kind of number: values that do not fit are an error that says how many there are, unless the user asks for them to be
   cut off or for a range to be stretched over the new kind.
5. JPEG and LERC. JPEG cannot hold an opacity band, so transparency goes into a mask without loss.
6. The form shows the size of the result before it starts. Progress, a stop button, and the result added as a layer.

Part 2, coordinates (done):

1. Trial: PROJ can embed grids from a folder (`EMBED_RESOURCE_DIRECTORY`), but reads these files only with libtiff, which our
   build of it leaves out. Try that, and the older grid formats that need no libtiff.
2. The grids, with their licences checked and their notices among the third-party ones.
3. The form, the command and `info --json` say how accurate a conversion is, and when a grid that is missing would do better.

Part 3, more tools and formats (done):

1. Commands `merge` (several files into one, later ones on top), `stack` (files as bands), `fill` (gaps without data, up to a
   distance) and `overviews`, and the same in the window. In the window, merging follows the order of the layers.
2. Opening PNG, JPEG, ERDAS Imagine and ASCII grid files, each measured for the size it adds and tried with damaged files.
   Only these and GeoTIFF are ever opened.

**How a result is checked** before it takes its name: where nothing is resampled or rounded, every pixel is compared with the
source, as today. With LERC every pixel must lie within the chosen step. Otherwise every block is read back, and size,
position, coordinate system, kinds of numbers and nodata must be what was asked for. Tests compare with GDAL's own tools.

**What can go wrong:**

| What | What happens |
|---|---|
| The disk is full, the folder cannot be written, the program is stopped or killed | As for `convert` today: the old result stays, and no half file has its name |
| The area lies outside the file, or is empty | An error before anything is written |
| A tiny pixel size or a faraway coordinate system asks for a huge result | The form shows the size. More than fits on the disk, or than TIFF can hold, is an error before writing |
| A polygon file is damaged, huge, has no coordinate system, or holds lines or points | An error that names the file and what is wrong. Its size and number of corners are limited |
| A polygon crosses itself | What lies inside an odd number of times is kept, as in most drawing programs. GEOS is not needed for that |
| Part of the area cannot be shown in the new coordinate system | Those pixels hold no data. If none can, it is an error |
| A value equals the nodata value after changing the kind of number | It is moved to the nearest other value, so that the pixel does not vanish |
| Files to merge differ in bands, kind of number or coordinate system | Coordinate systems are converted. Other differences are an error that names the file |
| A source is damaged, found halfway | An error that names it, and no result |
| The result is a source, or a file that a layer shows | A source is always refused. For another layer's file the message says which |

Each row gets a test that makes it happen.

### Results of convert, part 1

2026-12-13:

- Where pixels keep their values (a copy, an area, other bands) GDAL copies them and every pixel is compared. Everything else is
  computed by our own loop over parts of the file, from a virtual raster in which GDAL resamples. It gives the same pixels as
  `gdalwarp` for polygons, Web Mercator, new pixel sizes and the kinds of resampling that were compared.
- Time and memory for 20,000 x 20,000 pixels of Float32 (933 MB with Deflate), 20 threads, reading the result back included. Other
  programs were running:

  | Conversion | Time | Most memory |
  |---|---|---|
  | Copy | 20 s | 616 MB |
  | Web Mercator | 24 s | 816 MB |
  | Web Mercator, cloud-optimized | 42 s | 797 MB |
  | Pixels 4 times as wide | 13 s | 762 MB |
  | Int16 | 14 s | 695 MB |
  | LERC, to 0.01 | 13 s | 714 MB |
  | Inside a polygon | 12 s | 726 MB |

  GDAL 3.12.2 from rasterio takes 13 s for Web Mercator, without reading the result back.
- GDAL's warping ignores a mask beside a nodata value, so the mask is given to it as a band of opacity. A file with both a mask and
  an opacity band is refused on a new grid.
- A file that is placed by control points can be copied, but not given a new grid.
- A compressed copy with the same pixels starts even when the disk may be too small, since its size is not known. If the disk
  fills up, the export fails and leaves nothing behind.

Not checked: the Export panel and its dialogs in a real window on Linux.

### Results of convert, part 2

2026-12-13:

- The grids are in the program, which grows from 52 to 67 MB on Windows. PROJ is built here now, as part of `gdal-src`, since
  `proj-sys` cannot embed grids. It reads them with the libtiff that is part of GDAL. The older grid formats, which need no
  libtiff, would take 29 MB instead of 15.
- In the trial, 23 conversions in all eight countries gave the positions of pyproj 3.8.0 with the same grids, to 0.1 mm.
- **PROJ uses the wrong country's grid near the borders of the USA.** It chooses by the rectangle around a method's area and its
  stated accuracy. For NAD27 to WGS 84 the Canadian grid is chosen down to 40 degrees north: New York is 7.9 m off, Boston 6.1 m,
  Chicago 6.0 m. For NAD83 the American one is chosen in southern Canada: Toronto is 1.5 m off. A Cuban method reaches
  up to Miami, 5.5 m off. Any program with these grids and PROJ's own choice does the same.
- Corrected in the build (`border.rs`, `border.sql`): the American grids have no values in Canada, except where a place in the USA
  needs them, and come first elsewhere. Checked at 28,104 places in both countries against each country's own grid:

  | NAD27 to | Places | More than 1 m off before | Now |
  |---|---|---|---|
  | WGS 84 | USA, 12,185 | 1,849 | 0 |
  | WGS 84 | Canada, 15,919 | 0 | 70 |
  | NAD83 | USA, 12,185 | 0 | 0 |
  | NAD83 | Canada, 15,919 | 2,180 | 70 |

  The 70 are at most 56 km from the border, half of them within 12 km. 56 lie beside Alaska, where the two grids differ by up to
  28 m.
- Left out: the grid for AGD84 in Australia, 5.9 MB for 0.1 to 0.5 m. The program names it when such a file is converted to GDA94.
- The accuracy is what the EPSG register says about the method that PROJ uses in the middle of the result, 1.9 m instead of
  its 5.0 m for NAD27 to WGS 84 in the USA. A grid that is missing is named when it would make the result more than twice as
  accurate.
- Converting back from NAD83 or WGS 84 is up to 9 m off at a few places in Alaska: the American method itself jumps between
  neighbouring nodes there. PROJ without changes does the same.
- A test crashed at its end in half of its runs, because a thread was still reading while the global data of GDAL and PROJ was
  taken away. The window now ends the program without that step. The real window did not crash when it was closed 60 times at
  different moments, before that change, nor 32 times after it.

### Results of convert, part 3

2026-12-13:

- Merge, stack, fill and convert share one path: every source is put on the grid of the result and read in parts. A merge in another
  coordinate system matches `gdalwarp`, and filled gaps match `GDALFillNodata`.
- Time and memory on Windows, 20 threads, reading the result back included. The tiles have 15,000 x 15,000 pixels with 3 bands of 8
  bits. Other programs were running:

  | Task | Time | Most memory |
  |---|---|---|
  | Merge 4 tiles to 29,500 x 29,500 pixels | 60 s | 849 MB |
  | The same in Web Mercator | 116 s | 946 MB |
  | Merge 2 tiles with pixels 4 times as wide | 15 s | 895 MB |
  | Stack 2 tiles to 6 bands | 32 s | 806 MB |
  | Merge 2 tiles that leave half of the area empty | 48 s | 854 MB |
  | Fill gaps in that result up to 20 pixels | 56 s | 895 MB |
  | Fill gaps in that result up to 1000 pixels | 144 s | 1,196 MB |

- The program grows by 0.9 MB on Windows, the new tools included. The compiled code of the readers: JPEG 0.60 MB (in part there
  already, for GeoTIFF files with JPEG inside), Imagine 0.38, PNG 0.33, ASCII grid 0.06.
- GDAL 3.13.4 brings libpng 1.6.43, which has known security holes. The build puts libpng 1.6.59 (2026-09-29) in its place.
  GDAL's development branch had 1.6.58.
- **Faults found in GDAL's readers with damaged files,** repaired in our build (`repair_readers` in `crates/gdal-src/build.rs`). Both
  are also in GDAL's development branch, seen on 2026-12-13, and are not reported yet:
  - An ASCII grid that is cut short hangs the program: each line takes twice as long as the one before.
  - An Imagine file whose list of blocks is damaged is read from memory that was never filled, so each run gives something else. An
    uncompressed block beyond the end of the file is passed off as zeros.
- A file that the system refuses to open (no permission, kept by another program, too many open files) was called the wrong kind of
  file. Now the message says what the system says.
- On Linux and macOS the program raises its own limit of open files, since a merge keeps all sources open: 60 files merge where
  the limit was 40.

Open points:

- The pixels of a merge are not compared with the sources, also where nothing is resampled: only the blocks are read back. The
  checksum in each Deflate block finds what went wrong while writing.
- Reporting the two faults to GDAL: not now (the user, 2026-12-14). A third one, in its threads, was found on 2026-12-15 (see "Done").
- A file with gaps that names no nodata value cannot be filled, and no command gives it one. That comes with editing.
- ASCII grids: whole numbers of 2^31 or more are read as 32 bits, and text that is no number is read as 0.
- Large PNG and JPEG files show slowly until their overviews are built.

### Checked before planning

On 2026-12-13:

- Without a grid, old datums are off by metres, with it by about one. Moved by the grid, measured with PROJ 9.8.1: NAD27 5.1 m
  in Ohio and 0.5 m in Kansas, NZGD49 3.4 m, OSGB36 2.0 m, NTF 0.8 m, ED50 in Spain 0.4 m, DHDN 0.2 m, AGD66 0.2 m. WGS 84
  needs none.
- The grids at cdn.proj.org: 462 files with 910 MB. The chosen ones have about 14 MB: Canada 7.8, Britain 3.0, AGD66 2.4, and
  0.5 or less each for the others. Left out: GDA94 to GDA2020 with 27 MB.
- JPEG and LERC are compiled in. On the committed pieces of the Aukerman survey (512 x 512 pixels): the photo has 414 KB with
  Deflate, 67 KB as JPEG 90 (1.9 of 255 levels off on average), 39 KB as JPEG 75 and 26 KB as WebP 75. The surface has 386 KB
  with Deflate, 239 KB rounded to 1 mm and 130 KB rounded to 1 cm.
- GDAL's functions for warping, translating, building a virtual raster and filling gaps are in `gdal-sys` 0.12.0. The drivers
  for GeoJSON and Shapefile are in our build, those for PNG, JPEG, ERDAS Imagine and ASCII grid are switched off.
- Clipping to a polygon with GDAL uses GEOS only to check that the polygon is valid (read in `gdalwarp_lib.cpp`). The engine
  already knows whether a drawn polygon crosses itself (`ruler.rs`).

## Done: a new name

**Asked for by the user, 2026-12-13:** change the name "geotiffication" to "geotiffy", the repository included. It can be said
"geo-tiffy", as in friendly to GeoTIFF, or "geotiff-eye" (-fy), as in making GeoTIFF easy. Both are right.

**Decided by the user, 2026-12-14:** right after convert, before Analysis, and Claude renames the repository on GitHub.

**Is the name free?** Checked on 2026-12-14: nothing has it on crates.io, PyPI, npm, Homebrew, conda-forge, Docker Hub, Debian or
winget, no repository or user on GitHub, and the domains .com, .org, .io, .dev, .app and .net are not in DNS. A web search
found no program or trademark of that name. The nearest are small sample apps called "Geotify", and
[Geoapify](https://trademarks.justia.com/991/79/geoapify-99179760.html), a service for maps and addresses. The registers of
trademarks (USPTO, EUIPO) were not searched.

**What has the new name:** the program and its window, the packages `geotiffy` and `geotiffy-core`, the folder `crates/geotiffy`,
unfinished and temporary files, the docs, the skill `check-window`, the build container and its volume, and the repository.
GitHub redirects the old address until a new repository takes the old name.

**Style files** carry the mark `geotiffy_style`. The old one, `geotiffication_style`, is still read, and saving writes the new one.

The folder on the computer has the new name too (2026-12-14).

## Done: styling

**Goal:** choose how the values of a layer become colours, see the change at once, and keep it.

**Decided by the user, 2026-12-13:**

- **Where:** a third panel, "Style", opened with "Style" in a layer's menu in the Layers panel. It starts docked on the right,
  floats and docks like the others, and can be closed.
- **First look of a file with one band:** grey, from the value that 2% of the pixels lie below to the one that 98% do.
- **Keeping a style:** only when the user saves it. A button in the Style panel writes it beside the raster
  (`map.tif.style.json`), and the file opens with it from then on. A style can also be saved elsewhere and loaded for
  another layer.

**Build, in three parts, each merged when tested:**

Part 1, colours and ranges (done):

1. The style belongs to the layer in the core library and replaces `Look`. Every drawing follows it: the window, the saved
   picture and later the command.
2. Kinds: three bands as red, green and blue; one band in grey; one band with a colour ramp, also reversed; the file's own
   palette.
3. Ranges, for each band: lowest to highest, percentiles (2 and 98 at first), mean and standard deviations, or typed in, each
   from the whole file or from the current view. In a large file they come from overviews or samples, and the panel says
   that they are estimates.
4. First look: the palette when the file has one; colour when it has red, green and blue bands by their roles, or else three
   bands or more, with 8-bit values as they are and others from 2% to 98%; otherwise the first band in grey.
5. The Style panel, and a legend under each layer in the Layers panel.

Part 2, classes and relief (done):

1. Classes with equal steps or equal numbers of pixels, whose limits, colours and names can be changed.
2. Unique values, each with a colour and a name. The number of them is limited.
3. Hillshade, alone or over a colour ramp: direction and height of the light, and exaggeration. It is computed in the pixels
   of the raster, with a margin around each tile so that no seams show, and with the size of a pixel in metres.

Part 3, finishing (done):

1. Brightness, contrast, gamma and saturation. Smoothing (nearest, bilinear, cubic). Extra values shown as transparent.
2. Copy a style to another layer, save it, load it, and go back to the first look.
3. A command, `picture <file> <result.png>`, with `--style`.

**What can go wrong:**

| What | What happens |
|---|---|
| A style file is damaged, huge, or of a later version | The raster opens in its first look, and the layer says why. The size of the file and its lists are limited before they are read |
| A style names a band that the file does not have | It is not applied, and a message says which band |
| The style cannot be written beside the raster | A message. The style stays on the layer, and can be saved elsewhere |
| A style file exists already | It is replaced through `new_file.rs`, so a failed write leaves the old one |
| A band holds no data, one single value, or complex numbers | The layer says so. Nothing is divided by zero |
| A typed range has its ends swapped, or is not a number | The field says so, and the last good range stays |
| A block is damaged while a range or classes are computed | They come from what can be read, as today |
| A style changes while tiles are being drawn | Old tiles show until the new ones are ready, and never replace them |

Each row gets a test that makes it happen.

### Results of styling, part 1

Passed on Windows and Linux, 2026-12-13.

- Ranges by percentiles, extremes and standard deviations match numpy, on generated files and on the drone survey's heights.
- A changed style is drawn without opening the file again: 3 to 5 ms for each tile on one thread. While a slider is dragged,
  tiles in the styles between are shown too.
- A file of 10,000 x 10,000 pixels with four 16-bit bands and no overviews gets its first style in 0.2 s. Rasters up to 4
  million pixels are read whole for a range, larger ones are estimated, and the panel says so.
- Grey is the first of 16 ramps and not a kind of its own. For differences and for heights around the sea a button puts 0 in
  the middle.
- When nearly all pixels have the same value, percentiles would hide the others. Then the lowest and highest values are used.
- A range from the current view stays while the map moves, until the user asks for it again. Otherwise every move would change
  the colours and draw everything anew.
- Of complex numbers only the real part is shown, and the panel says so.
- Found on the way: a panel that moved to the other side was drawn twice in one frame. Fixed.

Not checked: the Style panel in a real window on Linux.

### Results of styling, part 2

Passed on Windows and Linux, 2026-12-13.

- The outermost classes are open, so every pixel with data belongs to one. To leave some out, a class gets a see-through
  colour. There are at most 64 classes.
- Limits match numpy (`linspace`, `percentile`) on the drone survey's heights. Classes of equal size have fewer limits than
  asked for when many pixels share one value, and the panel says so.
- Unique values are looked for in the pixels themselves, never in overviews. At most 1000 are listed, the most common ones,
  and every other value shares one colour. In a file of more than 4 million pixels they come from samples, so rare values can
  be missing: the panel says so, and a value can be added by hand.
- Overviews that the program makes no longer average a single band of whole numbers with at most 40 different values, since
  the mean of two classes is a third one. Overviews made elsewhere by averaging still show such values at the edges of areas.
- The relief matches GDAL's own hillshade to 1.5 of 255 levels, also in degrees with GDAL told the scale. The size of a pixel
  is measured on the ellipsoid for each row, so maps in degrees and in Mercator's projection need no scale from the user.
  Heights in feet are known by the unit that the band names.
- Shading takes 3 ms for each tile of 256 x 256 pixels on one thread, classes 0.6 ms and unique values 1.3 ms. Finding the
  values of a file of 10,000 x 10,000 pixels takes 0.2 s.
- Over a ramp, slopes in full light or shadow keep a third of their colour or more, since black and white ones cannot be read.

Not checked: the Style panel in a real window on Linux, and dragging the fields with a real mouse.

### Results of styling, part 3

Passed on Windows and Linux, 2026-12-13.

- A hidden value counts as no data: it is not drawn, and ranges, classes and relief leave it out. In colour, a pixel is
  hidden when every band that is shown holds a hidden value. A style hides at most 100 values or ranges of them.
- Smoothing works on the colours, not on the values, and without seams between tiles. A tile of 256 x 256 pixels takes 4 to
  7 ms with it on one thread, against 1.5 to 5 ms without.
- A style file is JSON with a version, at most 4 MB. What the program does not know in it is refused rather than ignored, since
  the layer would look different without a word. A damaged one beside a file never keeps the file from opening.
- The command `picture` fails on such a style instead, since a script would not notice a picture in another one.
- `serde` 1.0.230 is now a direct dependency. It came with `serde_json` before. Checked 2026-12-13: released 2026-12-08,
  MIT or Apache-2.0, maintained.
- The real window on Windows saved a style beside the file and elsewhere, and loaded it again, through the system's dialogs.
  When a name is typed without an ending, Windows makes it `name.json`, elsewhere the program makes it `name.style.json`.

Not checked: the Style panel and its dialogs in a real window on Linux, and dragging the sliders with a real mouse.

### Checked before planning

On 2026-12-13:

- Today a palette and 16-bit colour both show as grey, and colour always takes the first three bands, whatever their roles
  (`picture.rs`).
- Drawing a tile again takes 5 to 6 ms with one Float32 band and 7 to 8 ms with three 8-bit bands, on one thread (Deflate,
  files of 3072 x 3072 pixels). So a changed style can be drawn from the file again, and values need no memory of their own.
- viridis, magma, inferno and plasma are under CC0 (the licence file in `BIDS/colormap`). Crameri's Scientific colour maps
  9.0.0 (2026-11-18) are under MIT (Zenodo's record) and have ramps for heights, for differences around a middle, and for
  directions. Their values go into the program as tables, with their notice among the third-party ones. ColorBrewer is not
  needed.
- QGIS 4.4.0 opens one band in grey from lowest to highest, 8-bit colour as it is, and other colour from 2% to 98% (read in
  its source).
- `serde_json`, used by the command line already, reads and writes the style file.

## Done: proof of the stack

**Goal:** show that the recommended stack delivers the one-file promise, or find out cheaply that it does not.

**Build:** a Cargo workspace with a core library and one program. `geotiffy info <file>` prints size, bands,
type, CRS and bounds. `geotiffy view <file>` opens a window that shows it. With no arguments (as when
double-clicked) the window opens empty and accepts a dropped file.

**Passes when, on both Windows and Linux:**

- It runs on a clean machine or container with no GDAL, no PROJ and no data files beside it.
- It reprojects a known point from EPSG:4326 to a UTM zone and matches PROJ, which proves `proj.db` is embedded.
- It reads a generated tiled GeoTIFF for each of Deflate, LZW and ZSTD.
- It shows that raster in a window, and the same program works as a CLI in PowerShell and bash, exit codes included.
- A truncated file and one with absurd dimensions give an error message, not a crash.
- Size, clean build time and incremental build time are measured and recorded here.

**If it fails:** try the pure Rust alternative against the same list before reconsidering Go.

**Order of work** (each step can stop the phase early):

1. Build GDAL on Windows with only the GeoTIFF driver and its codecs. Print the GDAL version and reproject one point.
   This is the riskiest step, so it comes first.
2. The same in the Linux container, then run the result in a bare container.
3. `info`, with the codec and malformed-file tests.
4. The window, then console behaviour on Windows. Candidates to try: a console program that detaches its console, a
   windowed program that attaches to its parent's, and the manifest setting for console allocation.
5. Measure, record, decide go or no-go with the user.

**Layout:** `crates/core` (the engine; no GDAL types in its public API, so the engine can be replaced) and
`crates/geotiffy` (the program: CLI and app).

**Decided 2026-12-12:**

- Oldest Linux: glibc 2.34 (RHEL and AlmaLinux 9, Ubuntu 22.04, Debian 12 and newer).
- Linux builds run in an AlmaLinux 9 container (security updates until May 2032, against about June 2027 for Ubuntu
  22.04). The finished program is opened in WSL to check the window; WSL already has the graphics libraries.
- The editor recommends `rust-analyzer` and CodeLLDB (debugging).

**Tools, vetted 2026-12-12:**

| Tool | Version, date | Use |
|---|---|---|
| `cargo-deny` | 0.22.3, 2026-12-03 | Fails on a dependency with a security advisory or an unwanted licence |
| `cargo-nextest` | 0.9.152, 2026-11-13 | Runs each test in its own process with a timeout, so a crash in GDAL's C++ fails one test, not the run |
| `rasterio` | 1.5.2, 2026-09-30 | An independent GDAL to check results against. Run through `uv`, never shipped |

Left out: `sccache` (until build times are measured), `cargo-audit` (`cargo-deny` covers it) and the Even Better TOML
extension (last published 2024-12).

**Step 1 results (Windows, 2026-12-12): passed.**

- One 33 MB program with GDAL 3.13.1 and PROJ inside. It needs only DLLs that come with Windows.
- EPSG:4326 to EPSG:32631 matches PROJ 9.8.1 (pyproj) within a millimetre, also with every `proj.db` on the disk hidden.
- Clean release build: 4 min 11 s on 20 threads. After a change to our code: under 3 s.
- The C++ runtime has to be static on both sides: `.cargo/config.toml` for Rust, `cmake/toolchain.cmake` for the C
  and C++ libraries.

**Where GDAL comes from (decided 2026-12-12):** the released `gdal` 0.19.0, with a `gdal-src` of our own patched in
(`crates/gdal-src`). It builds GDAL's official release archive, which `cargo xtask fetch` downloads and checks. The first
try, a pinned commit of `gdal`, could not be fetched on Windows without Git's `core.longpaths`, had no ZSTD, and lacked
the fixes for corrupted GeoTIFFs in GDAL 3.13.2 to 3.13.4.

**Step 2 results (Windows and Linux, 2026-12-12): passed.**

| | Windows | Linux |
|---|---|---|
| Program size | 33 MB | 20 MB |
| Clean release build, 20 threads | 4 min 26 s | 2 min 46 s |
| Needs from the system | Windows' own DLLs | glibc 2.34, `libgcc_s` |

- The Linux program is built on AlmaLinux 9 and runs in bare AlmaLinux 9 and Ubuntu 24.04 containers with no network.
- GDAL reports LZW, Deflate, PackBits, JPEG, ZSTD and LERC. Reading files in them is tested in step 3.
- PROJ and GDAL use only their embedded data. A broken `proj.db` named by `PROJ_DATA`, or lying in the current folder, is
  ignored (tested).

**Step 3 results (Windows and Linux, 2026-12-12): passed.**

- `geotiffy info <file>` describes a file. Exit codes: 0 for success, 1 for a failure, 2 for a wrong command line.
- Every pixel reads back exactly in all eight lossless compressions, and files written by rasterio (GDAL 3.12.2) are
  described correctly.
- Damaged and truncated files give one error line: no crash and no hang in about 9,000 damaged variants, the slowest
  0.6 s. A file claiming 2,000,000,000 pixels a side is refused before memory is reserved.
- Not supported by this build: WebP, LZMA and JPEG XL compression, each of which needs one more library. Such a file
  gives an error that names the codec (seen with WebP). Decide with the user when planning the convert phase.

**Step 4 results (Windows 11 and WSL, 2026-12-12): passed.**

- `view <file>` and the empty window work, and closing them gives exit code 0. Files are read on their own thread.
- Windows: no console appears when the program is started from the desktop, and commands still print and return exit codes
  in a terminal. `windows.manifest` does this on Windows 11 24H2 and later. Earlier versions use a fallback in
  `console.rs`, which has not been tried on such a system.
- **The first version crashed on start, inside AMD's OpenGL driver**, with every automated test passing. egui starts all
  graphics systems by default; each works alone on that laptop, together they crash. On Windows only DirectX 12 is used
  now. The skill `.claude/skills/check-window` repeats the check of the real window.
- Linux: without a display, `view` gives one error line and exit code 1.

**Final measurements, with the app (20 threads):**

| | Windows | Linux |
|---|---|---|
| Program size | 49 MB | 53 MB |
| Clean release build | 6 min 15 s | 3 min 46 s |
| Build after a change to our code | under 4 s | not measured |
| Window open | 0.7 s | not measured |

Not checked: a Windows machine without developer tools (only the list of system DLLs was), Linux desktops other than
WSL, and dropping a file with a real mouse (the test does it inside the program).

Still open:

- The program carries egui's fonts and other libraries whose notices must ship with it (packaging).
- PROJ can no longer read datum grids from disk, so conversions that need one (such as NAD27) can be less
  accurate. Decided 2026-12-13: the common ones are built in ([plan](#done-convert-and-process-files)).
- Error messages inside the program hold source paths from the build machine. Release builds must not run in a folder
  with a personal name (packaging).

**Windows tools checked 2026-12-12:** Rust 1.100.1, Visual Studio Build Tools 18.13 (MSVC 19.52), CMake 4.4.4 and
SQLite 3.55.0.

## Done: core library and CLI

**Goal:** the command line describes and measures a file completely, and one long job proves how every later tool will
run: with progress, cancel, clear errors and no half-written result.

**Build:**

1. Two flaws in `info`: no space in "South, north3750120", and errors that name the file twice in GDAL's words.
2. `geotiffy <file>` opens the window, as a double-click or "Open with" does: the system passes only the path.
3. `info --json`, with documented field names.
4. `stats <file>`: lowest, highest, mean, standard deviation and the share of pixels with data, for each band. Read
   block by block, so file size does not matter. Pixels that are missing or fully transparent do not count.
5. `validate <file>`: reads every block and says which are damaged.
6. `convert <source> <result>`, the first long job: a copy with another compression, in tiles, or as a cloud-optimized
   GeoTIFF. It uses GDAL's own tools, which are compiled in but not used yet. Its pixels are compared with the source's.

**How a long job runs** (the app, the CLI and the SDK share it):

- It writes to a temporary file in the folder of the result, reads that back, then renames it. The source is never
  opened for writing.
- Progress goes to stderr, so it never mixes with the output. Ctrl+C stops the job.
- An existing result is an error, unless `--overwrite` is given. A result that is the source itself is always an error.

| What can go wrong | What happens |
|---|---|
| Disk full, or the folder cannot be written | One error line, temporary file removed, exit code 1 |
| Damaged source, found halfway | The same, naming the source |
| Ctrl+C | Temporary file removed, exit code 130 |
| The program is killed or loses power | The result does not exist or is still the old one. A temporary file may stay, with a name that says what it is |
| The result is open in another program (Windows) | One error line, and the old result stays |

Each row gets a test that makes it happen.

**Checked 2026-12-12:**

- `gdal-sys` 0.12.0 offers GDAL's translate, warp and terrain functions. The `gdal` crate does not wrap them all, so a
  thin wrapper of our own is needed.
- `GDALRegister_COG` is in the GDAL build's list of formats. Writing one has not been tried.
- `serde_json` 1.0.157 (2026-12-07, MIT or Apache-2.0, active, 526 million recent
  downloads on crates.io) for JSON output.
- The `gdal` crate panics on colour roles it does not know, such as near infrared. The engine reads them from GDAL
  itself.

**Results (Windows and Linux, 2026-12-12): passed.**

- All commands ran on the 367 GeoTIFFs of GDAL's own test suite, many of them damaged on purpose: no crash, and no copy
  that differs from its source. `convert` refuses what it could not copy exactly: several images in one file, some
  contradictory coordinate systems, and a mask in a separate file when writing a cloud-optimized GeoTIFF.
- Statistics match numpy on the drone survey.
- **GDAL can report success after the disk refused a write** (seen on Linux with a limit on file size). Comparing the copy
  with the source caught it. The engine now also listens to the part of GDAL that knew. Every tool that writes needs
  both.
- **GDAL does not check the checksums in Deflate files:** with one bit changed, 122 of 300 files gave wrong pixels and no
  error. `validate` checks them itself.
- The `gdal` crate does not know complex numbers or newer colour roles, so the engine asks GDAL directly.
- Lossless LERC made files up to 2.6 times as large as Deflate, so `convert` does not offer it. It is meant for rounded
  values, which belongs in the convert phase.
- Ctrl+C is handled in 60 lines of our own (`interrupt.rs`) rather than by the `ctrlc` crate (3.5.4, active).

Not checked: a full disk on Windows (the message comes from the same code), and a power cut.

Still open:

- A file that claims millions of blocks in a few bytes keeps `validate` busy for minutes. Ctrl+C stops it.
- `convert` does not check the source's Deflate checksums, so it copies damage that still decodes.

## Done: map view

**Goal:** look at several large rasters together, smoothly, and read positions, values and distances off the map.

**Decided by the user, 2026-12-12 to 2026-12-13:**

- **Overviews:** a large file without them gets them automatically, beside the file (`map.tif.ovr`), where QGIS and other
  GDAL programs use them too.
- **Opening:** dropping a file on the window, or the "Open" button, adds a layer. Double-clicking a file on the desktop
  opens a separate window.
- **Places without data** show an empty 3D grid behind the map. Other backgrounds (deep space, sky) come in a later phase.
- **Layout:** the map fills the window. "Layers" and "Results" are panels that float, or dock on the left or right side.
  Both start docked on the left, Results beneath Layers.

**Build, in two parts, each merged when tested:**

Part 1, layers and drawing (done):

1. A map in the core library: layers with order, visibility, opacity and name, a coordinate system, and the visible area.
   A layer is any kind of data, so that vector layers fit in later.
2. Drawing in tiles, read by a few background threads, each with its own open copy of the file. Tiles that are no longer
   in view are skipped, and the memory for tiles is limited. What is coarse but ready shows until the sharp tile arrives.
3. One grey range for each layer, so that brightness does not change while panning. Without overviews it starts from a
   sample of the file and is corrected once they exist.
4. Layers in other coordinate systems are reprojected while drawing. The first layer sets the map's system, which can be
   changed. A layer without one is placed by its plain coordinates and marked.
5. Overviews built in the background, with progress and a stop button. They average the pixels, except for palettes,
   where an average is a wrong colour.
6. Pan by dragging, zoom with the wheel at the pointer, zoom to layer, actual size, previous and next view. "Open" button.
7. The panels and the grid. The grid is drawn in perspective and stays still behind the map. That is our reading of the
   user's answer, so show a capture before going on.

Part 2, tools (done):

1. Status bar: map coordinates, longitude and latitude, scale, coordinate system.
2. Identify: the value of every band of every visible layer at a click, from the full-resolution pixels.
3. Measure length and area, on the ellipsoid.
4. Save the view as a PNG.

**What can go wrong:**

| What | What happens |
|---|---|
| The folder is read-only, or the disk fills up | Overviews go to a temporary file for as long as the window is open. If that fails too, the layer is drawn without them. The layer says so |
| The program is closed or killed while building overviews | No `.ovr` appears: it gets its name only when complete, through `new_file.rs` |
| Two windows build overviews for one file | The first to finish gives its file the name, the other uses that one |
| A file claims a huge size to fill the disk | Building stops when the overviews grow larger than the file itself (or 64 MB, for small files). A file that claims over 10,000 times its size is refused at once |
| The file has changed since its `.ovr` was made | The layer is marked, and building them again is offered. Nothing is replaced unasked |
| A layer's file disappears, or a block is damaged | Those tiles are marked, the layer shows the reason, the other layers go on |
| A reading thread stops | The layer shows an error and can be loaded again. The window stays usable |
| The map's system cannot show a layer's area | The layer says so, instead of an empty map |
| Linux has no file dialog service | The "Open" button says so and points to dropping a file |

Each row gets a test that makes it happen.

### Results of part 1

Passed on Windows and Linux, 2026-12-13. Measured through the program on files of 40,000 x 40,000 pixels (2.9 GB, Deflate),
6 reading threads, a window of 2200 x 1080:

| | In tiles, overviews still being built | In rows, with overviews |
|---|---|---|
| Opened and shown whole | 0.4 s | 0.3 s |
| Actual size | 0.11 s | 0.12 s (1.4 s before rows of tiles were drawn together) |
| Moving on by most of a screen | 0.06 s | 0.06 to 0.11 s |

- Building the overviews takes 34 to 36 s, and took 56 s while other programs were busy. The map stays quick meanwhile.
- **GDAL decoded Deflate with plain zlib,** which made building take 57 s. With `libdeflate-sys` 1.26.1 (2026-09-17, Apache-2.0,
  libdeflate itself MIT, 100 or more commits in 12 months, no advisory found) it is 34 to 36 s. GDAL's cache is held at
  512 MB: with 4 GB the same work took 69 s.
- Changed bits in a Deflate file still go unnoticed while drawing (139 of 281 tried). `validate` finds them.
- One damaged block no longer keeps a file from opening: its grey range comes from what can be read.
- `log` 0.4.35, which `rfd` uses already, tells us on Linux that no file dialog could be opened.
- Real windows were opened on Windows 11 and in WSL. On Windows the buttons, a floating panel and the file dialog were tried
  as well.

Not checked: the file dialog on a Linux desktop (only its absence is tested), dragging files and panels with a real mouse
(the tests do it inside the program), and Linux desktops other than WSL.

### Results of part 2

Passed on Windows and Linux, 2026-12-13.

- Lengths, areas, longitude and latitude match pyproj 3.7.2 in four coordinate systems, one of them on another ellipsoid than
  that of WGS 84. GDAL's own functions do it, so nothing new was needed.
- A click asks every visible layer, unless a measuring tool is chosen. The values are those in the file: 64-bit integers in
  full, 32-bit numbers without digits that no one wrote, and converted when the file gives a scale and an offset. Checked
  with rasterio.
- The scale is that on the ground in the middle of the map, for a screen with 96 pixels to an inch. In Mercator's projection
  that differs from what a program shows that divides the units of the map.
- A picture has the pixels of the screen, is see-through where there is no data, and shows the layers only: no grid, panels
  or measured lines. `png` 0.18.1 (2026-02-14, MIT or Apache-2.0, 54 commits in 12 months, no advisory found) was in the build
  already.
- The grid was shown to the user and stays as it is (2026-12-13).

| What can go wrong | What happens |
|---|---|
| A layer's file is gone or damaged at the click | That layer says why, the others show their values |
| A corner lies nowhere on the earth | "not known here" instead of a number |
| The outline of an area crosses itself | The result says that its parts count against each other |
| The disk fills up while saving, or the folder cannot be written | A message, and no file with that name |
| The name exists already | The dialog asks. A name that only came about by adding `.png` replaces nothing |
| The window is closed while a picture is written | It waits for the picture, 5 seconds at most |

Each has a test that makes it happen. In a real window on Windows, the click, an area and the dialog for saving were tried as
well.

Not checked: the dialog for saving on a Linux desktop.

Still open:

- The window shows only a layer's size, bands and coordinate system. The rest of what `info` says belongs there too.
- The command line cannot ask for the values at a place yet.

### Checked before building

On 2026-12-13, with rasterio 1.5.2 on 20 threads, on a generated 40,000 x 40,000 pixel colour file (2.9 GB, Deflate,
256-pixel tiles):

| View | Without overviews | With |
|---|---|---|
| Whole file | 53 s | 0.02 s |
| A quarter of it | 14 s | 0.02 s |
| A full screen at actual size | 0.03 s | 0.03 s |
| The same, reprojected | 0.05 s | 0.05 s |

- Building them took 23 s and 0.7 GB, a quarter of the file. A 4,000 x 4,000 pixel file shows whole in 0.2 s without
  them, so small files need none. Start with a limit of 50 million pixels, then measure in the program.
- Stored in rows instead of tiles, a full screen at actual size takes 0.5 s with or without overviews, since each row is
  decoded over its whole width. Such tiles must be read row by row together, not one by one.
- Overviews can be built under a temporary name, through a small VRT file that points at the source, then renamed. They
  matched those GDAL writes itself, with nodata, a mask and an opacity band, and the source was unchanged.
- GDAL's warping functions are in `gdal-sys` 0.12.0. PROJ's ellipsoid functions (`geodesic.h`) are in the library we
  already build, so measuring needs nothing new.
- `rfd` 0.18.0 (2026-11-07, MIT, 71 commits in 12 months, mostly one author, no published advisory) for the system's
  file dialogs. On Linux it needs a desktop portal and `libdbus`, or `zenity`, at run time, and returns the same answer
  for "cancelled" and "no dialog available", so we must tell these apart ourselves. Our own version would mean calling
  three systems' dialogs: not worth it.
- `png` 0.18.1 is already in the build. Docking two panels left or right needs no library beyond egui.

## macOS: for the session on the user's Mac

Full support for macOS, with testing and a search for faults, in a session on the user's Mac (the user's decisions of 2026-12-16 and 2026-12-17), before the next
release. Geotiffy has never been built or run on macOS. As in every phase: plan it with the user first, and work on a branch.

**To begin**

1. Ask whether the Mac has Apple silicon or an Intel processor (`uname -m`), and which macOS. Everything so far is meant for Apple silicon. An Intel one needs its own build.
2. Check the tools, and ask the user before installing any: Xcode's command line tools (`xcode-select --install`), Rust 1.100.1 as in the release, CMake 3.22.1 or later,
   `cargo-nextest` 0.9.152, `uv`, and for later `cargo-deny`. macOS brings `sqlite3`.
3. `cargo xtask fetch`, then `cargo nextest run --release --locked --workspace`. The first build compiles GDAL and PROJ and takes minutes: run it without a time limit. On
   Windows 753 tests pass and on Linux 749, since a few are for one system only. Then the Python tests.
4. Then the window, with pictures of it (`screencapture`). The skill `check-window` knows only Windows and WSL: it needs a part for macOS.

Nothing else has to come along: the tests make their own data. Not in the repository are the large samples of the user's Windows computer (`ignored/`, `data/`), requests in
`new.md`, and Claude's memory, whose rules for this repository are now in `CLAUDE.md`.

**First results on the Mac** (2026-12-17, Apple silicon, macOS 26.7.3, Rust 1.100.1, CMake 4.5.1, cargo-nextest 0.9.152)

- The tools are in. GDAL and PROJ build with CMake 4. `cargo fmt --check` and `cargo deny check` pass.
- **`geotiffy-python` does not link** in `cargo build --workspace`: Python's symbols are left unresolved, which macOS refuses unless an extension
  module is linked with `-undefined dynamic_lookup`. All the other crates build.
- **Tests, without `geotiffy-python`: 734 of 746 pass.** Nine crash with SIGSEGV, and two tests of the command line fail because the program dies
  without an exit code, probably of the same crash. All of them convert to another coordinate system or other pixels (warping):
  `comparing`, `computing` (2), `contours`, `exporting::new_grids_are_those_of_gdal`, `joining` (2), `terrain`, `volumes`, and in
  `command_line.rs` `compared_files_that_differ_have_an_exit_code_of_their_own` and `terrain_colours_and_contours_make_what_they_say`.
- `exporting::jpeg_changes_colours_a_little_and_rounding_no_more_than_allowed` fails with 2.4 where 258.4 was expected: 256 apart, as if a value
  out of the range of a byte were clamped on ARM and wrapped on Intel.
- Not run yet: the Python tests, clippy, the window.

**Progress on the branch `macos`** (2026-12-17)

1. Done: `crates/python/build.rs` links the Python package with `-undefined dynamic_lookup`, through PyO3's own helper.
2. Done: the crash. `Warping::natural` in `crates/core/src/sheets.rs` bound the warped VRT and its source as `let (natural, _chosen)`, which Rust drops in
   reverse: the source was closed first, and closing the VRT released it again (`VRTWarpedDataset::CloseDependentDatasets`, seen in a crash report).
   `run` now returns `Warped`, whose fields drop in a fixed order. Windows and Linux had the same fault, without a crash.
3. Done: LERC. Its `TypeCode` cast a block's lowest value to smaller types and back to see whether it fits, undefined in C++ when it does not; Apple's clang
   took 258 for a byte. `repair_lerc` in `crates/gdal-src/build.rs`. rasterio's GDAL, with LERC of its own, wrote the same data right.
4. Done: all 746 Rust tests pass, `cargo clippy --all-targets -D warnings`, `fmt` and `deny` pass.
5. Done: **the check after writing missed a wrong block.** When values are worked out (here because the nodata value changes), `Computed::check`
   only read the blocks back. Rounded results now go the way of cloud-optimized ones: written beside the result without loss, then copied with
   LERC, which compares every value (`Plan::write` in `convert.rs`). Shown with the build before `repair_lerc`: it wrote the bad file with exit 0,
   and with this change refuses it.
6. Done: **forked processes** (Python's `multiprocessing`, `test_forked.py`). Three faults, each seen as a crash on the Mac:
   - Waiting for tiles with a channel, and the end of `thread::scope`, park the thread on a libdispatch semaphore that it makes once. A child
     forked after the parent waited is stopped with SIGTRAP when it waits on its copy. Now a `Condvar` in `web.rs`, and `join_all` in
     `compute.rs` and `gaps.rs`. Linux parks on futexes, so only macOS.
   - GDAL asks only the first thread that uses PROJ after a fork to close its database (`ogr_proj_p.cpp`), so the thread that forked keeps its
     own, and PROJ opens it again by itself. For the database inside the program it did so by a name that points at memory closed just before,
     and read through a null pointer (SIGSEGV): `reopen_after_fork` in `crates/gdal-src/build.rs`. Probably on Linux too, being checked in the
     container. Test: `test_a_fork_calculates_after_its_parent_did`, which failed before.
   Rust tests: 746 pass. Python: 157 pass, 1 skipped (Windows only). Lints pass.
   On Linux (the container, amd64 under emulation) the new fork test passes also without `reopen_after_fork`: the crash is not seen there, and why
   is not known. The repair stays, since macOS needs it.
7. Done: **the window** opens on macOS, stays open and draws as on Windows, sharp on Retina (`check-macos.sh` in the skill `check-window`, with
   `window-macos.swift`). It needs the permission to record the screen.
8. Done: **hints** name Cmd on macOS (`shortcut` in `crates/geotiffy/src/app/canvas.rs`), Redo there is Cmd+Shift+Z.
9. Left as it is: **small and capital letters** in `relative` of `project.rs`. On macOS a file typed in other letters than its project's folder is
   kept by its full name, and still found; ignoring the difference would be wrong on volumes that tell letters apart.
10. Done: **quitting lost edits.** macOS sends Cmd+Q, Quit in the Dock and logging out to the program, as `terminate:`, and winit lets AppKit end
    it at once: no question, settings not written, GDAL's and PROJ's global data taken away by `exit()`. `shutdown/macos.rs` adds
    `applicationShouldTerminate:` to winit's delegate: with work at risk it refuses and asks as when closing the window; otherwise it refuses
    and closes the window, so the program ends in its own way; only when the system ends the session (the event's `kAEQuitReason`) with
    nothing at risk does it let AppKit end it, since a refusal stops the logging out. Answering "later" was tried: AppKit then waits in a loop
    of its own and the program never ends. `shutdown/mod.rs` now holds what Windows and macOS share; the Windows part is unchanged in what it
    does, and **not yet compiled on Windows**. Checked with `keys-macos.sh` in the skill `check-window` (through Accessibility).
    The CHANGELOG's entry for macOS should say that quitting asks before edits are lost.
11. Seen on Linux in the container under emulation (amd64 on this Mac), on `main` too: `a_desktop_without_a_file_dialog_is_not_taken_for_a_user_who_chose_nothing`
    in `open_dialog.rs` gets "nothing chosen" with no error logged by `rfd`. Not on the branch's account; check on a native Linux machine.
12. Done: **the file dialogs** open over the window, open and save as they should, and start in the folder used last.
13. Done: **the menu bar** (`mac_menu.rs`). winit's named the program "geotiffy" in its items and had no Window menu: Cmd+M, Cmd+W and
    Ctrl+Cmd+F did nothing. Ours has Hide, Quit, Minimize, Zoom, Full Screen and Close; `keys-macos.sh` checks the keys. Full screen draws right.
    The name in bold, first in the bar, stays "geotiffy": macOS takes it from the file, or from the bundle (`CFBundleName`), when the program
    starts, and setting the process name later shows nothing. An application bundle would fix it.
14. Not tried: light mode (the system is in dark mode, and switching it is the user's setting; egui follows it), the trackpad (pinch and
    two-finger scrolling need a person).
15. Done: **files from the Finder** (`app/macos/files.rs`): `application:openURLs:` taken like files dropped on the window. A file that starts
    the program comes before eframe hands over, so the delegate learns its answers at `NSApplicationWillFinishLaunchingNotification`
    (`macos::prepare`, before `run_native`). Paths are read back from the disk: an NSURL decomposes accented letters. Tried with a bundle:
    at launch, and while running.
16. Done: **packaging** (`cargo xtask package` on macOS): `geotiffy-VERSION-macos-arm64.dmg` with `Geotiffy.app` (`installer/macos/Info.plist`,
    `assets/icon.icns` from `make_icons.py`, with macOS's margin), a link to Applications and `installer/macos/README.txt`. A release is signed
    with the hardened runtime and notarized (`GEOTIFFY_SIGN_IDENTITY`, and `GEOTIFFY_NOTARY_PROFILE` or a key of App Store Connect), and the
    answer of the notary service is read, not only its exit; a trial is signed ad hoc. Tried: the trial image mounts, its signature is
    valid, and the application opens a file and shows "Geotiffy" in the menu bar. Signed and notarized for real in item 19.
17. Done, **never run**: the job `macos` in `release.yml` again (taken out in `b0fa2f7`), with `.github/get-tools.sh` as it was, signing from
    secrets (named in `CLAUDE.md`), `spctl` and `stapler validate` on the result, and the counts in `release.yml` and `pypi.yml`. The variable
    `RELEASE_WITHOUT_MACOS`, or the input `macos`, leaves it out; then the skill `macos-release-by-hand` makes the image on a Mac. A build
    there names no user folder with `--remap-path-prefix`, `-ffile-prefix-map` and a target folder outside the home folder (GDAL keeps the
    folder of its build). Linted with actionlint 1.7.12 and shellcheck 0.12.0.
18. Run by hand on this branch without macOS (run 50372037360, 2026-12-18): Windows, Linux, the installer and the checksums pass, so the
    quit code compiles and passes on Windows, and a release without macOS goes through. The first run had failed on the test of the
    application's contents, which cannot run on Windows (now only on Unix).
19. Done: the secrets are in GitHub (the Developer ID Application certificate had to be made on developer.apple.com: Xcode refused it as
    "only the Account Holder", though the user is the only member; the notary key is a Team key). Run by hand with macOS (run 50465299953,
    2026-12-19): every job passes. The image is notarized and stapled, and on this Mac `spctl` accepts the downloaded image as
    "Notarized Developer ID". Merged into `main`.

**Written for macOS, and never tried**

- GDAL's C++ runtime is linked in `crates/gdal-src/build.rs`. `.cargo/config.toml` builds for macOS 11 and later, which GDAL may not allow.
- `GTIFFSetMaxZError` is called by its name in C++ (`crates/core/src/raster.rs`), in the form for Linux. macOS should have the same.
- `cargo xtask package` makes a tarball for Apple silicon, and refuses libraries that are not part of macOS (`crates/xtask/src/package.rs`).
- A job for GitHub's Macs: `macos` in `.github/workflows/release.yml` and the tools in `.github/get-tools.sh`, both as of commit `d7f3099`. It never ran:
  on 2026-12-16 GitHub had no free machine within 15 minutes, twice. `release.yml` and `pypi.yml` count the files of a release, so they change with it.

**Likely faults,** from reading our code and that of the libraries on 2026-12-17

- Fixed (item 10 above): **Cmd+Q lost edits.**
- **A double-click on a file in the Finder** comes as an event (`application:openURLs:`) that winit leaves to the program. It needs an app bundle, and code of ours.
- Fixed (item 8 above): **hints said Ctrl** where the keys are Cmd.
- **File dialogs** are opened from a thread of their own. `rfd` 0.18.0 hands them to the main thread, so the window stands still while one is open.
  Tried (item 12): the dialog covers the window as one that waits for an answer, so this shows nothing wrong.
- Left as it is (item 9 above): **small and capital letters** in file names.

**To look at:** the trackpad (two fingers, pinching), light mode, where settings and tiles go, files on iCloud and on other drives, memory with
large files. Done: sharp text and lines on Retina, the tests that need a graphics card (they pass), dark mode, full screen.

**Decided with the user (2026-12-18):**

- **An application bundle,** `Geotiffy.app`, with the command line inside it. It shows Geotiffy in the menu bar and the Dock, and opens .tif
  files from the Finder (`application:openURLs:`, code of ours).
- **Signed and notarized:** the user has an Apple Developer account. The release workflow will need its Developer ID certificate and a key
  for the notary service as secrets, which the user puts in GitHub.
- **The Mac App Store,** asked about by the user: possible, but not with the program as it is. Apple's review guidelines (updated 2026-10-16):
  2.4.5(i) store apps "must be appropriately sandboxed", 2.5.2 no reading or writing "outside the designated container area". A sandboxed app
  gets the file that the user chose, not its folder, so these would need work: saving (a new file beside the original, then swapped in:
  `NSItemReplacementDirectory` instead), the files GDAL reads and writes beside a raster (`.ovr`, `.aux.xml`, world files, a Shapefile's
  other files: related items in `Info.plist`, or overviews kept elsewhere), and projects and "Opened last" (security-scoped bookmarks). The
  command line inside would be sandboxed too, so the store's version is the window only (2.4.5(ii): one self-contained bundle). 5.2.2: the
  basemaps need their services' permission, shown on request. Updates only through the store (2.4.5(vii)). No rule names open-source
  licences; ours have no copyleft beyond the GCC runtime's exception. **The user decided against the store:** a DMG with the release's files,
  whose `Geotiffy.app` registers the file types, is enough.

**When it works:** `README.md`, `docs/python.md`, `crates/python/README.md` and `docs/command-line.md` say that there is no version for macOS yet, or where its files go.

## Open phases: proposed content

Each is planned in detail with the user before it is built.

1. **Python SDK.** The core library is the Rust SDK already, with an API kept easy to wrap. This phase adds the
   Python package. Planned: see [above](#done-python-sdk).
2. **Packaging and first release.** Done: see [above](#done-packaging-and-first-release).
3. **macOS.** See [below](#macos-for-the-session-on-the-users-mac).
4. **The phases with features of ArcGIS** (1 and 3 to 7 in the list at the top): contents, sources and what is left to decide are in
   [docs/arcgis-features.md](docs/arcgis-features.md).
5. **Vector layers: viewing.** Done: see [above](#done-vector-layers-viewing).
6. **Vector layers: editing and analysis.** With georust's `geo` in place of GEOS, which stays out (the user, 2026-12-20).
7. **Remote files.** Reading by HTTP range. Needs limits on where it may connect, since a file or project could name
    an internal address.
8. **The raster features marked "Later"** in the [feature list](docs/qgis-raster-features.md).
9. **Background themes.** Other backgrounds behind the map than the grid, such as deep space or sky, chosen by the user
    (asked for on 2026-12-13).

QGIS is GPL-2.0 and this program is MIT or Apache-2.0: follow its behaviour, but copy none of its code, icons or text.

## Open decisions

- Geotiffy in a web browser, such as a plugin for WebODM (asked by the user on 2026-12-15, not important now). Looked into, nothing built:
  - **The whole window in a browser: very large, and unproven.** egui runs in browsers, but GDAL and PROJ are C++ and need the target
    `wasm32-unknown-emscripten`, for which wasm-bindgen's support is experimental (its guide, 2026-12-15). A way around that, not tried: two
    programs, the window and the engine, that send each other messages. 29 source files of the window use the engine directly. gdal3.js shows
    that GDAL itself can run there; its last release, 2.8.1 with GDAL 3.8.4, is of February 2024.
  - **What else would have to change:** files (a browser reads a large local file in parts, but cannot write to it so), threads (7 of our source
    files start some, and they need special headers from the web server), file dialogs, the download of tiles, and the size: the program is 75 MB.
    WebODM serves GeoTIFFs only whole, not in parts (`app/api/tasks.py`), so a browser would first download a file that can be several GB, and
    send it back after an edit.
  - **If it is ever wanted,** begin with a trial: the engine opens one GeoTIFF in a browser and draws a piece of it.
  - **Viewing alone** would bring WebODM little: it draws maps on its server already, with colours, hillshade and formulas (`app/api/tiler.py`).
  - **For WebODM the better way** is a plugin that runs Geotiffy on the server, beside the files, through the Python SDK: WebODM's plugins can bring Python
    packages, pages and background jobs. The browser then only shows pictures and sends what was drawn. So the SDK should need no window, draw any part
    of a map to a picture, and make every edit that the window makes.
- WebP, LZMA and JPEG XL compression, each of which needs one more library (after the first release: JPEG XL and WebP files
  are marked "Later" in the feature list).

## Decisions

- 2026-12-12: Rust with GDAL built in, over Rust without GDAL and Go with GDAL.
- 2026-12-12: the SDK serves Rust first, then Python.
- 2026-12-12: licensed under MIT or Apache-2.0, at the user's choice.
- 2026-12-12: go ahead with this stack; the proof passed its checks on Windows and Linux.
- 2026-12-12: the goal is 90% of QGIS, rasters first with a release, then vector layers.
- 2026-12-12: our own formula reader for the raster calculator, with muparser as the fallback.
- 2026-12-12: one full release, after everything marked "First" in the feature list, with no preview before it.
- 2026-12-12: `convert` is the first long job. Formats other than GeoTIFF come with the convert phase.
- 2026-12-13: the map view: overviews beside the file, dropped files as layers, a 3D grid where there is no data, and panels
  that float or dock ([details](#done-map-view)).
- 2026-12-13: styling: a Style panel on the right, one band opens in grey from 2% to 98%, and a style is kept beside the file
  only when the user saves it ([details](#done-styling)).
- 2026-12-13: converting: one Export form on the right, the common datum grids built in, and JPEG and rounded heights offered
  beside exact compression ([details](#done-convert-and-process-files)).
- 2026-12-14: the program is called Geotiffy, formerly geotiffication ([details](#done-a-new-name)).
- 2026-12-14: analysis: charts in a panel below the map, missing values stay missing in formulas, volumes against a level, an outline or
  a second raster, and contours as GeoJSON, Shapefile and DXF ([details](#done-analysis)).
- 2026-12-14: editing: undo until closing, "Save" replaces the checked file without keeping the old one, JPEG stays JPEG, and filling,
  raising, smoothing and a brush beside setting values ([details](#done-editing-with-undo)).
- 2026-12-14: projects: `.geotiffy` files holding layers, order, styles, the map's system and the view; a menu "File"; an empty start with
  recent files; settings kept by eframe ([details](#done-projects-and-settings)).
- 2026-12-15: basemaps: OpenStreetMap and Sentinel-2 cloudless are listed, and a user can add others by their address; projects keep
  a basemap, and the window asks once before it connects to a service for one ([details](#done-basemap)).
- 2026-12-15: the Python SDK: a script opens a file and uses its tools, reads and writes numpy arrays, and the package holds only the library
  ([details](#done-python-sdk)).
- 2026-12-16: the first release: zip and MSI for Windows, a tarball for Linux, the package on PyPI; unsigned, then signed by the
  SignPath Foundation; the MSI made with WiX Toolset 7 ([details](#done-packaging-and-first-release)).
- 2026-12-16: five themes from ArcGIS become phases; a web page file for sharing does not ([details](docs/arcgis-features.md)).
- 2026-12-17: comparing surveys, seeing while changing, water and sight, and vector viewing come first, in the order that the design asks for;
  macOS is tested before the next release.
- 2026-12-20: up to the next release, in this order: a 3D trial, the change map, the 3D view with GeoPackage's 3D shapes, water and sight, background
  themes, then the other phases and all raster features marked "Later"; vector shapes with `geo`, not GEOS; the asynchronous SDK after the release; models
  and point clouds perhaps after it ([details](#done-planning-up-to-the-release)).
- 2026-12-31: water, findings and properties come next, maps from photos as an optional download, and point clouds last ([order](#the-order)).
