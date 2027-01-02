# Changelog

What changed in each version of Geotiffy. The numbers follow [Semantic Versioning](https://semver.org): before 1.0, a new minor version
(0.2.0) can change commands, their JSON, the Python interface and files that Geotiffy writes. This list then says so.

## Unreleased

- **Installers offer Geotiffy for every kind of file it opens,** and not for GeoTIFFs only: GeoPackages, Shapefiles, KML and KMZ, overviews (`.ovr`), pictures,
  tables and the others. Left out are `.json`, `.txt` and `.img`, which mostly belong to other programs. A program that you chose for a kind stays.
- **"Fill with water" shows where the water is:** a line marks its shore, the blues are stronger, and beside the click stand the height of the water and
  its depth there. Water too small to see at the scale of the map has a ring around it, and "Zoom to the water" shows it whole. Heights have as many decimals as
  the water is shallow, and the slider reaches as high above the spill as the hollow is deep.
- **"Water flow" keeps up with the pointer.** On large layers it measured the same hollows again for every place. A ring turns at the pointer while something is
  still worked out, and says how far the first working out of a layer has come.
- **The map has one ground,** whose heights count for the 3D view and the tools, whatever lies on top of it. An orthophoto over its surface model shows each
  tree and building in 3D, and "Fill with water", "Volume", "Cut and fill", "Contours" and the other tools for heights start with the surface model, also a
  hidden one. Geotiffy finds the ground by the bands, the type, the unit and the name of a layer, and never takes a picture for it. "Use as the ground" in the menu "..." of a
  layer, or "Heights from:" in the 3D view, says another one, which projects keep (0.2.0 and before cannot open such a project). A click on the
  map tells the height of a hidden ground too.
- **"3D" says so when no layer has heights,** in place of a flat view of a picture.
- **The water tools warn on a layer with three or more bands,** such as an orthophoto or a multispectral image, whose values are probably no heights.
- **Buildings are told from trees:** `geotiffy not-ground --kinds` marks trees and all else with 1 and buildings with 2, and `geotiffy ground --keep-buildings`
  takes off everything but buildings, for following water, which runs around them. In Python, `kinds=True` and `keep_buildings=True`.
- **Every place where water stands:** `geotiffy ponds dsm.tif ponds.gpkg` finds each hollow of a drone survey that holds water after rain, with its depth, area and volume,
  on the ground, against a building or on a roof. It says what holds the water, an edge or ground that rises, and how much of it the survey has not seen, under
  trees or at its edge. `--drain X,Y` lets water leave there. In Python, `raster.ponds`.
- **The job "Find standing water"** shows those ponds on the map and in 3D, darker where they are deeper, and lists them by where they are: on the ground, against a
  building, or on a roof. A click on one says what holds the water and where it runs over. Sliders set how much it rains and how much of it soaks into soft ground, and the
  water follows at once. A click sets a drain, a brush corrects what was taken for a tree or a building and where the ground is soft, and the ponds are saved as a layer.
- **What an amount of rain does:** with `--rain 25`, `geotiffy ponds` lets 25 mm fall in place of filling every hollow. It says which ponds fill, how full the others are, and how much
  leaves the survey. `--soaks 50` lets half of the rain on soft ground soak in, which is where a `--picture` is green. `geotiffy soft-ground` writes where that is, to correct it. In Python, `rain=`, `soaks=`
  and `picture=` of `raster.ponds`, and `raster.soft_ground`.
- **What was seen on site, and a report of the ponds:** in "Find standing water", each pond can be marked "Confirmed" or "Not there", with the depth measured, a tick "On a path" where
  ice would be a danger, and a note. A pond that is not there fades and leaves the sums. "Save the ponds as a layer" keeps all of it in the columns `state`, `measured`, `on_path` and `note`, and
  "Take what was seen on site" takes it back from that layer, by the place of each pond, also for another survey of the site. The new step "The report" writes one page to print or
  send: a map with the numbers of the ponds, a table for each group, the places for ice, and what nobody has seen from above. On the command line, `--report FILE.html` and
  `--checked FILE` of `geotiffy ponds`; in Python, `report=` and `checked=` of `raster.ponds`.
- **A file of findings:** `geotiffy findings site.gpkg` keeps what was found on a site in one GeoPackage, a layer of points that every program for maps opens: each
  finding with its place, how serious it is, what is to be done about it, who does it, and a measurement against a limit that you name. The levels are your own words
  (`--levels`), and a new file starts with "Watch", "Repair", "Urgent" and "Safety hazard". `--add`, `--change` and `--remove` change it, and `--json` lists it for scripts.
  A GeoPackage that holds more than findings, such as columns or layers of another program, names them before a change would leave them out.
  In Python, `geotiffy.Findings` and `geotiffy.Finding` do the same.
- **The panel "Findings"** (menu "View") keeps such a file in the window, and writes it with every change. "Add a finding" and a click on the map put one there,
  as a numbered mark whose colour says how serious it is: grey once it is fixed, green once it was checked again. A click on a mark or on its row shows the finding,
  to say what to do about it and who does it, and to type a measurement and its limit, which then says whether it passes. "Levels" takes your own words for how serious,
  and "The survey" its date, equipment and conditions. In the job "Find standing water", "Add to findings" puts the chosen pond into the list, with its depth, measured
  on site where it was, its note, and that it is a place for ice when it is on a path. A project keeps its file of findings (`project.findings` in Python),
  and comes back with it. Earlier versions of Geotiffy refuse a project that has one.
- **Photos of findings:** "Add photos" under a finding copies JPEG or PNG pictures into a folder beside the file of findings, and leaves the originals as they are. The finding
  shows them small, and one large on a click. "Add photos by their place" takes the photos of a visit and offers each to the finding nearest to where it was taken, or
  makes a new finding there, after you have seen where each goes. Where the photos of the chosen finding were taken is on the map, with where the camera looked.
  On the command line, `geotiffy findings --photo`, `--remove-photo` and `--at-photo`, which puts a finding where a photo was taken. In Python, `geotiffy.read_photo`,
  `Findings.keep_photo` and `findings.nearest`. HEIC pictures are not read: save them as JPEG first.
- **The report of findings:** "Save the report" in the section "Report" of the panel writes one page for a browser, which prints it or saves it as PDF: the counts by
  how serious, the survey, a map with the numbers of the findings, a list, and each finding with its measurement, what to do and its photos. You say what a printed page
  holds: "On each page:" takes as many findings as fit, one or two, a finding can start a page of its own, and none is cut across two pages. The photos go in as pictures
  alone, without the place and the camera that their files name. "Save as CSV" writes a table for a spreadsheet, in which a text that looks like a formula stays text.
  On the command line, `--report`, `--report-title`, `--per-page`, `--under` and `--csv` of `geotiffy findings`; in Python, `findings.save_report` and `findings.save_csv`.
- **"Pack to share":** in the menu "File", it copies the project, the files of all its layers, the pictures of its layouts and the findings with their photos into one
  folder, or into one zip file with "As one zip file", to hand to somebody else. The project in the pack opens wherever the pack lies. The panel lists what goes in
  and says what does not, such as basemaps, which are drawn from the internet. "With the report" puts the report of the findings and their table beside the project,
  for who has no Geotiffy. Nothing is changed where it lies. Beside the file of a layer go its style, its overviews and its mask, and nothing else that lies there;
  the command says which files come from outside the folder of the project. **Photos go as they are, with what they say of their place, their time and the camera.** On the command
  line, `geotiffy pack`; in Python, `project.pack` and `project.pack_list`.
- **Drawing on photos, and hiding parts of them:** the large photo of a finding has the tools "Arrow", "Circle", "Text" and "Blur". A blur hides a face, a number
  plate or a sign as large squares that cannot be undone from the result. The photo itself is never changed: the marks are kept in a file beside it
  (`crack.jpg.marks`), the report shows the photo with them, and "Save a copy" writes it as a picture that holds pixels alone. In a pack to share, a photo with a
  blur is written anew with the blur in its pixels, and says only its place, its direction and its time. On the command line, `geotiffy marks`; in Python,
  `read_photo_marks`, `write_photo_marks` and `save_marked_photo`.
- **A guide to findings:** [From a survey to what you hand over](docs/findings.md) goes through the list, the photos, the report and the pack once, in the
  window and in a script.

## 0.2.0 - 2026-12-31

- **Fixed: volumes and slopes of files in feet that do not name the unit of their heights.** Their heights counted as metres, so a volume on a grid
  of a US state plane came out 3.28 times too large. They count in feet now, the unit of the coordinate system, and the window, reports and
  commands say so. If the heights are in metres after all, name it: "Unit:" in the panel "Edit", or `geotiffy edit --unit m`.
- **Fixed: saving points, lines and polygons.** `--overwrite` never replaces a file that the result is made from, such as that of `--with` or `--like`.
  A Shapefile keeps letters of every alphabet, and numbers of any size that it has room for. Columns whose names would clash in the new file get
  others, and the notes name them, as they name dates and true or false that become texts and numbers. Two layers of one GeoPackage can be edited
  and saved one after the other. A removed column that comes back with "Undo" can be saved again. A file that cannot be saved says which value is why.
- **Fixed: tools for points, lines and polygons.** Polygons that overlap or cross themselves keep all that they cover in `fix`, `dissolve`, `clip`,
  `difference`, `intersection` and `buffer`. Shapes across the 180th meridian stay whole when they change their coordinate system, are found by
  `select --location`, and are cut there in a GeoJSON file, as its standard asks, with their heights. Identifiers of more than 12 digits join, compare and copy with
  all of their digits. `polygons --enclosed` is no longer slow on many areas, and can be stopped.
- **Jobs, step by step:** "Jobs" on the toolbar opens a panel that leads through a job, from the layers to a report. "Check accuracy" compares a surface
  with surveyed points, and says whether a largest RMSE that was asked for is met. "Measure stockpiles" gives cubic metres and tonnes. "Compare
  two surveys" lines them up first where they are shifted, and gives cut and fill, for areas of their own too. They measure as the tools
  "Check against points", "Volume" and "Cut and fill" do, which save the same reports. "Clean to bare ground" finds what stands on a surface,
  shows it in red to correct with a brush, and writes the ground without it. "Contours and sections for CAD" writes contour lines and then
  sections across a drawn line, as DXF drawings. "Make a page to print" puts the map on a page with its title, legend, scale bar and
  north arrow, at a round scale, and saves it as a PDF or opens it in "Layouts".
- **Units of the United States:** "Units:" on the page "Settings" in the menu "File" chooses between metric units and feet, acres, cubic yards
  and tons of 2000 pounds. At first it follows the region of the system. The window shows what it works out in them, differences of heights
  such as the depth of a cut and an RMSE too, takes distances and densities in them, and writes its reports in them. The heights that a
  file holds stay in the unit of the file, and files, tables and JSON keep metres. `--units us` does the same for the reports of `sample`,
  `volume` and `change`, and `units="us"` in Python.
- **Heights above the ellipsoid become heights above the sea,** and back, or go from one country's zero to another's. `geotiffy heights` and
  `convert_heights` in Python write a surface, or points with their heights in the points or in a column, counted from something else,
  and name it in the file. EGM2008 and EGM96 are in the program; those of national survey agencies, such as GEOID18, are
  downloaded once from the server of the PROJ project, only when you say so. In the window it is the tool "Convert heights" of the panel
  "Analyse". "Check accuracy", "Compare two surveys", "Check against points" and "Cut and fill" warn when two files name different heights,
  and convert one side when you press "Convert the heights"; the reports say so. `geotiffy info` and the list of layers name heights above
  the ellipsoid.
- **Missions of DJI's drones** (KMZ files of DJI Pilot 2 and FlightHub 2) open as layers: routes, waypoints, the survey area and the planned takeoff
  point. Each route says what its heights count from. They are only read. Before, such a file was refused. In 3D the routes stand at their height
  over the surface, also when one counts from the ellipsoid and the other from the sea; when the surface does not say, you are asked once.
- **How close a route comes to the ground:** "Clearance of routes" in the panel "Analyse", `geotiffy clearance` and `surface.clearance` in Python give
  the lowest clearance of each route above a surface, measured along the whole route and not only at its waypoints, with its place on the map
  and how much of it could not be checked. They take other lines with heights too. This checks the plan, not the flight.
- **A folder of tiles opens as one layer:** drop it on the window, or choose "Open a folder of tiles" in the menu "File". When files opened together lie side
  by side, Geotiffy asks whether they become one layer or one each. A project keeps the names of the tiles, and is then refused by earlier versions.
- **A folder of tiles is one raster** for every command and in Python: `geotiffy volume tiles/ ...`, `geotiffy.open("tiles/")`. Files that do not fit the others
  are left out and named, with the reason. `geotiffy overviews` makes one file of overviews for all tiles. The tiles are only read. `geotiffy info --json`
  has a new field, `tiles`.
- **A raster can be written as a folder of tiles** for programs that cannot take one large file: "A folder of tiles" at "Make:" in the panel "Export", `--split 5000`
  for `convert`, `merge` and `stack`, and `split=5000` in Python. The tiles are GeoTIFF files named by column and row, and open again as one layer.
- The 3D view brings the heights of any layer that says what they count from to those of the ground, when that says so too. Projects can hold
  what the heights of a raster count from (`heights_from`, also in Python), and are then refused by earlier versions.
- **Fixed:** the same coordinate system could count as a different one, such as the `crs` of two rasters that a Python script opened on different threads.
- **Fixed:** the scroll bar below a table in a panel no longer lies over its last row, which could not be clicked.
- **Fixed:** "Back" on the toolbar works as soon as the map stands still, where it stayed grey until the mouse moved.
- **Fixed:** `calculate` and `around` with `--crs` or `--like` keep the unit of heights in feet that no file names, and do not say that heights count from
  what only the new coordinate system names.
- **Fixed: heights in feet through a new coordinate system.** `convert --crs` turned a file whose system names heights in feet into metres
  and kept the name of the feet, so its heights were 3.28 times too low. Heights in feet that name no unit now name it when they come onto a
  grid in metres. `calculate` and `lineup --unchanged` keep the unit of the heights where the result is measured in it.
- **Fixed:** in the 3D view, KML heights relative to the ground stood too low over a surface in feet.
- **Several outlines drawn one after another,** each with a name, for "Measure stockpiles" and for the tools "Volume", "Zones" and "Line up".
  "Save as a layer" writes them and their names into a GeoPackage, GeoJSON or Shapefile, where their corners can be changed too.
- **A simpler window:** a click on the name of a layer chooses it, and "Style", "Analyse", "Edit" and "Export" (or "Table") are buttons under
  its name instead of entries of its "..." menu. The panel "Style" follows the chosen layer. The toolbar is shorter: "Measure" is a menu with
  length and area, and "View" one with "Actual size", bookmarks, the small map of everything, decorations and the background. The list
  "Tool:" has headings and a search that knows other words for the tools ("stockpile", "flood", "bare earth"), and finds the shape tools too.
- **Room for the map, and a window that works by keyboard:** the toolbar is one bar across the top, and "Layers" and "Results" fold to a strip at
  the left edge when the map would get too narrow. Tab reaches everything in menus, panels and jobs, scrolls to it and draws a ring around it; a
  panel that a key opens gets the focus and gives it back. Ctrl+S saves the project when nothing is being edited, and the menus show their keys.
  "Settings" has the theme (light, dark or as the system) and the size of text and buttons, from 80% to 200%. Faint text, warnings and links
  have more contrast, and explanations are larger.
- **Geotiffy for macOS,** on Macs with Apple silicon and macOS 11 or newer: a disk image with the application, signed and notarized by Apple,
  and the package for Python. Projects open from the Finder, and so do GeoTIFFs with "Open With". Quitting (Cmd+Q, the Dock, logging out)
  asks before edits are lost, as closing the window does. The commands are inside the application.
- The variable `WGPU_ADAPTER_NAME` chooses the graphics adapter the window draws with, by a part of its name.
- Two layers can be compared on the map: "Compare with" in the "..." menu of a layer puts a line between them that can be dragged. The space bar
  shows one after the other, both can be given the same colours, and a click tells how much their values differ.
- `geotiffy compare old.tif new.tif` says whether two files hold the same within a tolerance, and by how much their values differ. Its exit code
  is 3 when they differ. The same is "Compare" in the panel "Analyse", and `raster.compare` in Python.
- **Points, lines and polygons on the map:** GeoJSON, Shapefile and DXF files open as layers in the window, in one colour each, with rasters
  and basemaps. Projects keep them, which makes such a project one that Geotiffy 0.1.0 cannot open, and saved pictures show them.
  `geotiffy picture areas.geojson map.png` draws such a file, and the lines that "Contours" writes become a layer.
  A click on the map tells what each feature there holds in its columns, and its height, and draws around it.
  The panel "Style" gives such a layer its colour, the width of its lines, the size and the shape of its points and how much its fills hide, and
  colours the features by a column or by their height: along a ramp, in classes, or with a colour for each value. The legend is under the layer.
  Such a style is kept beside its file (`areas.geojson.style.json`), where the file opens with it from then on, saved elsewhere, loaded, and
  copied to other such layers, and `geotiffy picture areas.geojson map.png --style blue.style.json` draws with it.
  In Python, `geotiffy.open_vector` says what such a file holds, draws it and tells what lies at a place (`fields.at(x, y)`), and
  `geotiffy.Layer("areas.geojson")` puts it on the map of a project, with a `geotiffy.VectorStyle` for its look: colour, sizes, the shape of
  points and the rule for colours, which `VectorStyle.load` and `save` read and write as the window's style files.
- **The table of a vector layer, and selecting features:** "Table" under a vector layer opens the panel "Table" below the map, a
  row for each feature, sorted by a click on a column and summed up below. An expression over the columns (`field = 'south' and $area >
  1000`, with `like`, `in`, `is null`, arithmetic and functions) selects features or filters the rows; a click on a row, a click on the map,
  a rectangle or a polygon selects them too, replacing, adding or taking out. The selected features are drawn around on the map and in 3D,
  zoomed to, and saved as a GeoPackage, GeoJSON or Shapefile that becomes a layer, and "Save as" saves a whole layer. What the format does
  not keep is said before. `geotiffy select fields.geojson south.gpkg --where "..."` counts or saves the features for which an expression is
  true. In Python, `Vector.features()` gives the features with their shapes as GeoJSON (`__geo_interface__`, which Shapely reads),
  `Vector.select(where)` the rows for an expression, and `Vector.save("south.gpkg", where=...)` writes them, warning with `NotKept` of what
  the format loses.
- **Editing features:** "Edit" under a vector layer changes the values and columns of its features in the panel "Table": a cell by
  a double-click, a column calculated from an expression for all features or the selected ones, columns added, renamed and removed, with
  undo and redo. Saving writes into the file itself, in its own format: GeoPackage, GeoJSON and Shapefile through GDAL, and KML, KMZ, GPX,
  CSV and TXT by Geotiffy, which keeps all of the text that the edits do not touch. The new version is checked before it takes the file's
  place, and a file changed outside since it was read is refused. A DXF file is only read. `geotiffy edit buildings.gpkg --in-place --set
  "height=height * 0.3048"` does the same on the command line (`--where`, `--add-column`, `--remove-column`, `--rename`), and
  `Vector.edit()` in Python.
- **Editing shapes:** the panel "Edit" of a vector layer has the tools "Add", "Corners" and "Move", on the flat map and over the ground of
  the 3D view. "Add" draws points, lines and polygons; "Corners" drags a corner of a selected feature, adds one with a click on an edge and
  removes the one under the pointer with Delete; "Move" drags the selected features. "Delete" and "Merge" act on the selected ones (a merged
  feature keeps the values of the one selected first). Corners snap to the corners and edges of the layers seen. In a layer with heights,
  a corner added on an edge gets the height between its ends, and other new corners, and corners moved in 3D, take that of the raster
  under them. Ctrl+C copies the selected features and Ctrl+V puts them into the layer being edited, also another one, with the values of
  the columns of the same name. "New layer" in the menu of the panel "Layers" makes an empty GeoPackage, GeoJSON or Shapefile for points,
  lines, polygons or any kind (a new Shapefile starts with the column "id"), which opens to be edited. All of it saves into the file as
  values do. `geotiffy edit wells.shp --in-place --move 12.5,-3 --where "..."` and `--remove-where "..."` move and remove features on the
  command line, and `VectorEditing.add`, `reshape`, `move`, `remove` and `merge` do it in Python, with shapes as GeoJSON or anything with
  `__geo_interface__`.
- **Shapes from shapes:** "Analyse" under a vector layer opens the shape tools: "Buffer" (round, square or flat ends, round,
  sharp or cut-off corners, a negative distance to shrink), "Dissolve" (by the values of columns, or all into one), "Hull" (convex or
  concave, around each feature, all, or those of the same values), "Centroids" (or a point inside each shape), "Simplify", "Densify",
  "Polygons to lines", "Lines to polygons", "Parts" and "Fix shapes" write a new file, of all the features or the selected ones, which
  becomes a layer. Simplifying keeps the borders that polygons share shared. "Check shapes" lists the features whose outlines cross
  themselves, whose holes lie outside them and the like, and a click on one selects it and shows it. A layer in longitudes and latitudes
  is worked on in metres. On the command line: `geotiffy buffer`, `dissolve`, `hull`, `centroids`, `simplify`, `densify`, `fix`,
  `outlines` and `parts`, each with `--where`; `geotiffy validate` checks the shapes of a file of features (exit code 1 on a problem),
  `geotiffy polygons` takes a file of lines, `geotiffy convert --crs` converts one, and `geotiffy merge` joins several into one, with a
  column naming where each feature came from. In Python, a method of `geotiffy.Vector` for each (`fields.buffer("verges.gpkg", 5)`), with
  `check_shapes` and `merge`.
- **Tools for two layers:** the shape tools also work on a layer with another, or with only the other's selected features: "Clip",
  "Difference", "Intersection", "Symmetrical difference" and "Union"; "Points where lines cross"; "Split with lines"; "Join by location"
  (the tests intersects, touches, within, contains, crosses, overlaps and equals, and for several matches a feature for each, the one
  overlapped most, or their count, sums, means, lowest and highest); "Join by a column", whose other may be a plain table, a CSV without
  coordinates or a table of a GeoPackage without shapes; "Count points in polygons", with a weight; "Lengths of lines in polygons"; and
  "Nearest", the nearest features within a distance and how far they are. A result with the columns of both names a taken one with `_2`,
  as QGIS does. "Lines to polygons" can make every area that lines enclose together. In the panel "Table", features are selected by how
  they lie against those of another layer. On the command line: `geotiffy clip`, `difference`, `intersection`, `symmetrical-difference`,
  `union`, `crossings`, `split`, `join`, `join-location`, `count-in` and `nearest`, each with `--with`, `select --location TEST --with`
  and `polygons --enclosed`; `--crs` and `--with-crs` give a system to a file that names none, as a table of points. In Python, a method
  of `geotiffy.Vector` for each (`fields.clip("fields-by-the-lake.gpkg", lake)`), and `select_by_location`.
- **Triangles and interpolation:** "Delaunay triangles" join every corner of the features, with their heights, and keep the edges of
  lines and polygons as edges of the triangles; "Voronoi polygons" are the areas nearest each corner, with the values of its feature,
  cut by a rectangle around them ("Margin:"). "Interpolate", a new entry of "Tool:" in the panel "Analyse", makes a raster of the values
  between the points of a layer and the corners of its lines and polygons, from their heights or from a column of numbers: on the
  triangles (contours become a surface that keeps the height of each), or by the inverse distance to the nearest points ("Power:",
  "Points:", "Within:"). Its pixels are chosen as for an export, or are those of a raster layer, and a layer in degrees is worked out in
  metres. Corners at one place become one point with the mean of their values. On the command line: `geotiffy delaunay`, `voronoi
  --margin` and `interpolate --by triangles|distance` with `--pixel-size` or `--like`; in Python, `Vector.delaunay`, `Vector.voronoi`
  and `Vector.interpolate`, which returns a `geotiffy.Interpolated` with the raster opened.
- **Densities and distance:** "Heatmap", "Line density", "Rasterize" and "Distance" are new entries of "Tool:" in the panel "Analyse",
  each making a raster that becomes a layer. A heatmap holds how many points lie around each pixel per km², each counting less the
  farther it is (the quartic kernel), weighed by a column if chosen, over a radius that is suggested from how the points spread; line
  density holds the kilometres of lines within the radius per km². "Rasterize" gives the pixels a feature covers 1, its height or the
  value of a column, with the last, the sum, the lowest or the highest where features overlap, every pixel they touch if chosen, and a
  value elsewhere, in the smallest kind of numbers that holds them. "Distance" measures exactly how far each pixel lies from the nearest
  feature (0 inside polygons), or from the nearest cell of a raster with a value or with one of the values listed, on the raster's own
  pixels, within a distance if one is typed. On grids in degrees, distances and radii are in metres. On the command line: `geotiffy
  heatmap`, `line-density`, `rasterize` and `distance`, whose pixels are chosen as for `interpolate`; in Python, `Vector.heatmap`,
  `line_density`, `suggested_radius`, `rasterize` and `distance`, and `Raster.distance`.
- **Rasters into features:** "Values at points", "Statistics in polygons" and "Heights from a raster" are new shape tools of the panel
  "Analyse", each taking a raster layer and its band and saving the features with its values in a new file that becomes a layer. Points
  get the value between the four nearest pixels, or of the nearest, in a column, or a column for each band. Polygons get, of the pixels
  whose middle lies inside them as "Zones" counts them, a column for each statistic chosen: pixels, sum, mean, median, lowest, highest,
  range, spread, and for classes the most common value and the share of each value by area. Each corner of points, lines and polygons
  gets the height of the raster under it, plus a height above it if typed, with corners a pixel apart along the edges if chosen, so that
  a line follows the ground. On the command line: `geotiffy values-at`, `stats-in` and `drape`; in Python, `Vector.values_at`,
  `stats_in` and `drape`.
- Measuring a length also gives the bearing of the last part of the line, clockwise from true north on the ellipsoid, and the angle at
  the corner before it, in the panel "Results", and the bearing beside the line on the map, in 2D and in 3D.
- **Layers shown by scale:** "Scales" in the "..." menu of a layer keeps it to the scales between a closest and a farthest, typed or taken
  from the map as it is; outside them the layer is not drawn, and its row says so. The 3D view goes by the scale at the point it looks at.
  Projects and their pictures keep them (`"scales"`, version 7), and so does `geotiffy.Layer(..., scales=(None, 50000))` in Python.
- **Groups:** "New group" in the "..." menu of the panel "Layers" makes a group, and groups hold layers and other groups. Layers are
  dragged into an open group, or stepped in and out of groups with "Move up" and "Move down". A group's box shows or hides all inside it,
  its triangle folds it, and its "..." menu renames it, ungroups it or removes it with its layers, after asking about unsaved edits.
  Projects keep groups inside each other (version 7), and Python has `geotiffy.Group`.
- **Map themes:** "Themes" in the same menu keeps the map as it looks under a name: which layers and groups are shown, with their
  opacity and style. A click brings a theme back, and the theme in use is marked; "Update", "Rename" and "Delete" are in its "..." menu.
  A layer added after a theme is hidden by it. Projects keep themes, `geotiffy picture --theme NAME` draws one, and Python has
  `project.themes`, `project.theme()` and `picture(theme=...)`.
- **Two views:** "Split" on the toolbar shows a second view of the map beside or below the first, as a copy of the one in use, and
  either can be in 2D or in 3D. A press or a scroll in a view puts it in use, and it alone takes the keys and the toolbar. Each view's
  bar has "Theme:", which draws it as a map theme shows the map while the map itself stays as it is, "Follow the other view", which
  keeps both on the same place (a flat view beside a 3D one marks its camera), and "Close this view". The line between them is dragged
  to share the window. Projects keep both views (version 7), and Python keeps them in the projects it saves.
- **Bookmarks:** "Bookmarks" in the menu "View" opens a panel that keeps the place the view in use shows under a name, and its camera in 3D.
  A click goes back there: a flat view shows the whole place, a 3D view takes the camera, or looks at the middle of a place kept flat
  from the same direction, and "Back" undoes it. "Update", "Rename" and "Delete" are in each bookmark's "..." menu. A map in another
  coordinate system shows the place where it lies there. Projects keep bookmarks (version 7), `geotiffy picture --bookmark NAME` draws
  the place of one, and Python has `geotiffy.Bookmark`, `project.bookmarks` and `picture(bookmark=...)`.
- **Whole map:** "Whole map" in the menu "View" opens a panel with every layer shown, small, and the place of each view on it, the view in
  use in the colour of selection and a 3D view's camera as a dot with a line to where it looks. A click or a drag there moves the view in
  use, keeping its scale. It is drawn again when the map changes.
- **Decorations:** "Decorations" in the menu "View" opens a panel that puts a scale bar (metric, imperial or nautical), a north arrow (to true
  or grid north), a grid with its coordinates (in the map's coordinate system, in degrees, or in another by its EPSG code, as lines or
  crosses), a title and a note over each flat view, each in a corner or the middle of an edge of its choice. Saved pictures show them, and
  projects keep them (version 8). `geotiffy picture` draws those of a project, and `--scale-bar`, `--north-arrow`, `--grid`,
  `--grid-spacing`, `--title` and `--note` add or replace them. In Python, `project.decorations` holds a `geotiffy.Decorations` of a
  `ScaleBar`, a `NorthArrow`, a `MapGrid` and a `Caption` for each of the title and the note.
- **Pictures in 3D without the window:** `geotiffy picture map.geotiffy view.png --view 1` draws a view of a project as the window kept it,
  from above or in 3D, with its map theme, and `--bookmark` draws a bookmark kept in 3D with its camera. Every tile in sight is read before
  the picture is drawn, labels included, and the sky around the ground is see-through. A picture in 3D is `--size` wide and two thirds
  of that high, drawn on a graphics card or, where there is none, a software adapter (on Linux without a graphics card, Mesa's).
  In Python, `project.picture(view=1)` and `save_picture(view=1)` do the same, in forked processes too where Vulkan draws (on Linux).
  The window's "Save picture" in 3D has the labels too.
- **Layouts to print:** projects keep pages of paper (A5 to A0, Letter, Legal, Tabloid or a size of their own, upright or across) with
  maps of a view, a bookmark or an area, at a scale or filling their rectangle, with a grid, and their legends, scale bars and north arrows,
  texts with fields (`{date}`, `{project}`, `{scale}`, `{crs}`) and pictures (version 9). `geotiffy print map.geotiffy page.png --dpi 300`
  prints one as a PNG picture, its lines and labels as many points wide on paper as a style says. Maps seen in 3D print too.
  In Python, `project.layouts` holds `geotiffy.Layout`s of a `Page` and items (`MapItem`, `LegendItem`, `ScaleBarItem`, `NorthArrowItem`,
  `TextItem`, `PictureItem`), and `project.print("page.png", dpi=300)` prints one. The window keeps the layouts of a project it opens and
  saves them with it, following layers that are removed or moved, and bookmarks and map themes that are renamed.
  "Layouts" on its toolbar makes them, in the place of the map: each item drawn by the engine as it prints, added by a drag, moved and sized
  with snapping (Alt held does not snap) or by the arrow keys, its settings beside the page, "Move the map" to pan what a map shows, undo
  and redo, and "Export" to a PNG file. `Project::print_item` in Rust prints one item alone, from 10 dots per inch.
- **Layouts as PDF:** `geotiffy print map.geotiffy page.pdf`, `project.print("page.pdf")` in Python and "Export" in the window write a
  page as a PDF: lines, shapes, labels and text as such, sharp at any size, the text copying as it is written, and rasters, basemaps and
  3D views as pictures at the resolution asked, in pieces when they are large. They are lossless, or JPEG with `--jpeg 85`, `jpeg=85` or
  the tick in "Export". Each map item seen from above in a coordinate system is placed on the earth, for readers that know of it. The
  same layout gives the same file.
- **Atlases:** a layout with an atlas is a page for each feature of a vector layer that an expression chooses, in the order of a column.
  A map item that follows shows the feature of each page with room around it, every map fades the layer's other features (or draws them
  as styled, or hides them), a map can mark where another one lies, and texts fill in `{feature.COLUMN}`, `{page}` and `{pages}`.
  `geotiffy print map.geotiffy atlas.pdf` writes one PDF of all the pages; with `{page}` or `{feature.name}` in the name of the file,
  a file of each page, PDF or PNG, named after it and made a name every system holds, and `--page 3` prints one. In Python,
  `geotiffy.Layout(..., atlas=geotiffy.Atlas(layer, where="height > 10", order="name"))`, `MapItem(follows=20, marks=Marks("Map 1"))`,
  and `project.print("{feature.name}.pdf", page=None)`, which returns the files it wrote. In the window, the settings of the page give
  a layout its atlas, "Previous" and "Next" above the page turn its pages, and "Export" writes them all, a file of each, or the page
  shown, with a bar of its progress and "Stop".
- **Labels:** "Label by:" in the panel "Style" of such a layer writes at each feature what it holds in a column, or its height, in a size
  and a colour: beside a point, inside a polygon, and along a line. Labels that would lie over others are left out until the map is zoomed
  in. Style files, projects, saved pictures and `geotiffy picture --style` carry them, and so does `geotiffy.VectorStyle(label={"column":
  "name"})` in Python. The font is built in, with Latin, Greek and Cyrillic letters; any other letter is drawn as a small box.
- **Points from tables:** a CSV or TXT file with coordinates is read as points, one for each row, with its other columns as theirs.
  Commas, semicolons, tabs or spaces between the fields, decimal points or decimal commas, a header and the columns of easting, northing
  and height are guessed from the table. In the window, the dialog "Points from a table" shows the first rows and the guesses, which can
  be corrected, asks what coordinate system the numbers are in, and says whether the points fall on the map. `geotiffy info points.csv` says what was found and how many rows are no points,
  `geotiffy picture points.csv map.png` draws them, and `--columns`, `--separator`, `--decimal` and `--crs` say what the table does not.
  In Python it is `geotiffy.open_points` and a `Layer` of a project, and a project keeps how its tables are read.
- **GeoPackage:** the layers of points, lines and polygons of a GeoPackage (`.gpkg`) open in the window: a file with one layer at once,
  and one with several after the dialog "Layers of a GeoPackage" has asked which. `geotiffy info site.gpkg` lists the layers, and with `--layer NAME` describes one.
  `geotiffy picture site.gpkg map.png --layer NAME` draws one, and a project names the layer of each of its layers. In Python it is
  `geotiffy.layers`, `geotiffy.open_vector(path, layer=...)` and `geotiffy.Layer(path, layer=...)`. The style of a layer is kept
  beside the file under the name of the layer (`site.gpkg.roads.style.json`). Its layers change
  only when you edit them. "Contours", `geotiffy contours` and `raster.contours` write a new one (`lines.gpkg`), with the lines as its only layer.
- **Rasters of a GeoPackage:** the dialog "Layers of a GeoPackage" lists them with the layers, and each is a layer of the map as any
  raster, for every tool but "Edit". `geotiffy info site.gpkg` lists them too, and `--layer NAME` of `info`, `stats`, `convert` and `picture`
  reads one; a GeoPackage with a single raster is a source for every command. In Python it is `geotiffy.rasters`,
  `geotiffy.open(path, layer=...)` and `geotiffy.Layer(path, layer=...)`. They are only read: to edit one or to build overviews,
  convert it to a GeoTIFF file first.
- **WebP:** `.webp` pictures open as rasters, and so do GeoTIFFs and GeoPackages with WebP inside. "Export" has "WebP, loses detail" and
  "WebP, lossless" under "Compress:", for photographs with three bands of 8 bits: smaller than JPEG, and a band that says how opaque
  pixels are stays one. `--compression webp` (with `--quality`) and `--compression webp-lossless` do the same, as in Python.
- **JPEG 2000 and JPEG XL:** `.jp2`, `.j2k` and `.jxl` files open as rasters, and so do GeoTIFFs with JPEG XL inside. They are
  decoded a tile at a time, use the smaller versions a file holds, and lie where GeoJP2, GMLJP2 or a world file says.
  They are only read: edits and exports go to a new GeoTIFF. A file without tiles opens up to about 9,400 x 9,400 pixels in three colours.
- **XYZ text and SRTM heights:** an `.xyz` file whose points lie on a grid opens as a raster: its lines in any order, with commas,
  semicolons, tabs or spaces, a decimal point or comma, with or without a header, and with the coordinate system of a `.prj` beside it.
  Points it leaves out have no data. `.hgt` files of SRTM open too, and lie where their names say. Both are only read.
- **Map tiles:** "Save map tiles" in the menu "File", `geotiffy tiles` and `save_tiles` in Python cut a map into tiles for web maps and phones,
  as one MBTiles file or a folder of pictures with a `tiles.json`. They show rasters in their styles, shapes and labels as the map does, as PNG,
  JPEG or WebP, with 256 pixels or 512 for sharp screens. Colours are the same in every tile, and no label is cut where two meet. Basemaps and
  decorations are left out.
- **MBTiles:** `.mbtiles` files of pictures open as rasters, and use their levels when zoomed out. They are only read. Those of vector tiles are
  refused with a message.
- **Rasters are saved as other kinds of file:** PNG, JPEG, WebP, ERDAS Imagine, ASCII grid, GeoPackage and XYZ text. "Format:" in the
  panel "Export" and in the tools that make a raster chooses it; "Save as" of edits, the commands and Python take it from the ending of
  the name (`geotiffy convert ground.tif ground.asc`). What a kind cannot hold, such as fractions in a PNG, is refused before the work. Pictures
  get a world file, what is hidden stays hidden, and each file is read back and compared. XYZ text has a choice of separator, a first line
  with the names, and a value for pixels without data. A `flow` file whose name does not end in `.tif` or `.tiff` is now refused.
- **KML, KMZ and GPX:** each folder of a KML or KMZ that holds places is a layer, named after its folders ("Survey - Wells"), and so are
  the waypoints, routes, tracks and track points of a GPX. They open as a GeoPackage does, through the dialog "Layers of a KML file" when
  there are several, and `geotiffy info`, `--layer NAME`, projects, styles beside the file (`site.kml.Wells.style.json`) and Python
  (`geotiffy.layers`, `geotiffy.open_vector(path, layer=...)`) take them. Names, descriptions, times and the values of `ExtendedData`
  are columns; heights count where the file says `absolute`. A place is drawn in the colours, widths and fills that its file's styles
  give it, "As the file says" in the panel "Style", until another look is chosen; style files keep it as `{"from_file": true}`, and
  `info` says how many places have one. The pictures that a KML or KMZ lays on the ground are read-only rasters, listed with the layers
  and read by their names as those of a GeoPackage: a PNG, JPEG or TIFF picture inside the KMZ or beside the KML, turned as the file
  says. Nothing is ever fetched: links, web addresses and pictures outside the file are counted or refused with a message. The file is
  only read.
- **Polygons of a layer in the tools:** "Export", "Edit", "Zones" and "Volume" take the polygons of a layer of the map ("The polygons of
  a layer"), hidden or not, and "Zones" and "Volume" name them by one of its columns. "The polygons of a file", `--polygons` and
  `polygons=` take a GeoPackage, KML or KMZ too, not only GeoJSON and Shapefile: the window asks which layer of a file that holds
  several, the commands take `--polygons-layer NAME`, and Python a vector from `geotiffy.open_vector(path, layer=...)`. Points and lines
  beside the polygons are left out and counted, where before such a file was refused: the panel says how many, the commands write a
  note and `left_out` in the JSON of `zones` and `volume`, and Python warns with `geotiffy.LeftOutFeatures`. The limit of 256 MB for a
  file of polygons is now that of any vector file, 1 GB; that of 2 million corners stays.
- **Ranges and classes to drag:** the panel "Style" shows the histogram of a band under its range, with a handle at each end, and the
  map follows while one is dragged. Classes have one at each limit, over bars in their colours. A handle that has been taken moves
  with the arrow keys too.
- **Light from several sides:** a relief, and a ramp with "Shade the relief", can be lit from the southwest round to the north at once,
  each direction as strong as a slope faces it, as GDAL's multidirectional shading: ridges show whichever way they run. So can
  "Terrain", `geotiffy terrain hillshade --several-sides` and `raster.terrain("hillshade", ..., several_sides=True)` in Python.
  A style with it is saved as one that Geotiffy 0.1.0 says is from a later version; other styles stay as they were.
- **Only the values between two limits:** "Show only values between two limits" in the panel "Style" of a band leaves the rest of it
  see-through, while the colours stay as the range gives them. The limits are typed or dragged on the histogram, which is darker outside
  them, and the panel says how large the area shown is and, for heights, what lies above the lower limit and what is missing below the
  upper one. A style with limits is saved as one that Geotiffy 0.1.0 says is from a later version. The same numbers come from
  `geotiffy volume --between LOW,HIGH` and `raster.between(low, high)` in Python, and `geotiffy picture --style` draws such a style.
- **Live layers:** "Calculate" and "Terrain" in the panel "Analyse" give, with "Result: A layer on the map", a layer that is worked out while
  the map is drawn, and has no file. It follows the edits of the layers it reads as they are made, also when they are taken back, and a
  live layer can read another one. Zoomed out, terrain is worked out on larger pixels, where slopes look gentler. "Make a file"
  under it writes what it shows, as "Write to a file" would. A layer whose source is removed says so and is not shown.
- **Live layers in projects:** a project keeps how each live layer is worked out and from which layers, and opening it works them out
  again. While a layer that one reads is missing, the live layer keeps its place, and comes back with "Find the file". A project with
  live layers is saved as one that Geotiffy 0.1.0 says is from a later version; other projects stay as they were. `geotiffy picture`
  draws them.
- **Live layers in Python:** `geotiffy.Layer(terrain="slope", of=ground)` and `geotiffy.Layer(formula="surface - 100", of={"surface": ground})`
  are live layers of a project, worked out from other layers in it. `geotiffy.live_formula` and `geotiffy.live_terrain` give a raster
  that is worked out as it is read, without a file, which every tool takes.
- **Indices of plants and water:** NDVI, NDRE, NDWI, SAVI, EVI, VARI, ExG and GLI. "Index:" in "Calculate" (panel "Analyse") writes the
  formula of one, from the bands that play its parts: found by what the file says about each band (its role, its wavelength, its name, or
  the name of a file of one band), or chosen there. A band chosen so is kept in the style of its layer, which style files and projects keep,
  and the result, a file or a live layer, is drawn in colours that suit the index. SAVI and EVI suppose reflectance from 0 to 1 and take a
  factor for files that hold it otherwise, such as 0.0001. `geotiffy index ndvi drone.tif ndvi.tif` does the same on the command line, with
  `--band nir=4` where the file does not say, and `geotiffy.index` and `geotiffy.index_formula` in Python.
- **Shading with heights:** "Shade with:" in the panel "Style" of a raster has the heights of another layer, also a hidden or live one,
  light and darken its colours, as a hillshade laid over them would: a photo over a surface model, say. The light is chosen as for a
  relief, and "Strength:" says how much, 60% at first. The layer follows edits of the heights, and is no longer shaded when they are
  removed. Saved pictures and projects keep it (a style file does not), which makes such a project one that Geotiffy 0.1.0 cannot open.
  `geotiffy picture` of a project draws it, and in Python it is `geotiffy.Layer("photo.tif", shade=heights, strength=0.5)`.
- **Contour lines on the map:** "Contour lines" under any style of one band in the panel "Style" draws lines of equal value over its
  colours, or alone ("Lines alone"), in a colour and a width. The difference between two lines follows the zoom (1, 2 or 5 times a
  power of ten, so that lines lie about 32 pixels apart where the band rises evenly) or is typed; every fifth line is twice as wide and
  carries its value where there is room. Style files, projects, saved pictures, `geotiffy picture --style` and styles in Python
  (`style["contours"] = {"every": 10, "colour": "#5a3c28", "width": 1, "labels": True}`) keep them, which makes such a style one that
  Geotiffy 0.1.0 cannot read. `geotiffy colours` leaves them out.
- The bands in the JSON of `geotiffy info` have `role`, such as `"Red"` or `"NIR"`, and `wavelength`, in micrometres, when the file says it.
  In Python it is `Band.wavelength`. A style file that keeps the parts of the light of its bands is one that Geotiffy 0.1.0 cannot read.
- A live formula that names layers by their letters reads the layers that they name. Before, "B" alone was refused and "B - A" read the
  two the other way round.
- The JSON of `geotiffy info` has `layer` for a raster too, which is `null` but for a raster of a GeoPackage or a picture of a KML or KMZ.
  For points, lines and polygons it has `links` and `styled`.
- A part of a raster that cannot be read is now an error in every format. Before, a tile that GDAL could not make out was read as empty in some.
- `geotiffy info` describes GeoJSON, Shapefile and DXF files too: how many points, lines and polygons they hold, where they lie, and their columns.
- Removing small patches from a raster with rows that are too long for it is refused at once, and no longer after the work has begun.
- With `--compression lerc`, every value of the result is now compared with the one it comes from also when the values are worked out, such as
  when a file gets another nodata value. Before, only its blocks were read back, so a wrong value could have gone unnoticed.
- **The pixels of another file:** `--like FILE` gives a result the coordinate system, the pixel size and the place of the pixels of another
  file, so that two surveys can be compared pixel by pixel. Where the sources do not reach, the result has no data. It works for every
  command that takes `--pixel-size` but `contours` and `polygons`. In the window it is "Grid:" in the panels "Export" and "Analyse", and in Python `like=`
  with a raster or a path.
- Formulas have `mean`, `median`, `sum`, `stdev`, `range` and `count` of up to 1000 values. They leave out the values without data, so
  `mean(A, B, C)` of three surveys has a value wherever one of them has.
- **Polygons from a raster:** `geotiffy polygons classes.tif areas.gpkg` draws a polygon around each group of pixels of one value that touch,
  with holes where others lie inside and the value in the field `DN`, into GeoJSON, a Shapefile or a GeoPackage. `--smallest` leaves out those
  of fewer pixels, `--corners` joins pixels that share a corner, and more than a million (`--most`) are refused before any is drawn. In the
  window it is the tool "Polygons" in the panel "Analyse", and the result becomes a layer; in Python, `raster.polygons`.
- **Lining up surveys:** `geotiffy lineup june.tif may.tif` finds how far a surface lies from another of the same ground, from the slopes
  that both show, to a tenth of a pixel, and with a third file writes a copy moved onto it, its pixels unchanged. `--unchanged roads.geojson`
  also brings its heights onto the other's, by the median difference on ground that did not change. In the window it is the tool
  "Line up" in the panel "Analyse", which shows the shift before the copy is written, and takes the unchanged ground from polygons or a
  drawn outline; in Python, `raster.find_shift` and `raster.line_up`.
- **Cut and fill:** `geotiffy change may.tif june.tif` says how much was taken away and added between two surveys of the same ground, on how
  much ground, and always how much changed by less than `--ignore-below`. With `--areas changes.gpkg` it numbers each patch of cut and of fill
  by volume, into GeoJSON, a Shapefile or a GeoPackage, and it warns when the surveys look shifted, which shows slopes as false change. In the
  window it is the tool "Cut and fill" in the panel "Analyse": the numbers are in "Results", "Show the change on the map" adds a live layer of
  the change, cut red and fill blue, and "Write the areas" adds them as a layer labelled by number, listed in "Results", where a click on a
  number goes to the area. In Python, `raster.cut_and_fill` and `raster.change_areas`.
- The list "Layer:" of one panel no longer shares its state with that of another panel docked in the same column, such as "Analyse" and
  "Export".
- Writing polygons now reports its progress to the end.
- **The map in 3D:** "3D" on the bar above the map shows it over the heights of a raster or a live layer, chosen in "Heights from:", also a
  hidden one. Every layer shown lies over the ground in its order and opacity, basemaps too. Drag to move, drag with the right button to turn
  and tilt, and turn the wheel to go nearer. "× heights" raises the heights, "Light" lights the ground as a relief, and a click on the compass
  turns north up. "Save picture" writes the 3D view as the window shows it. A click on the ground tells the values there, and "Measure"
  measures between places clicked on it. Projects keep the 3D view, which makes such a project one that
  earlier versions of Geotiffy cannot open, and Python keeps it in a project that it opens and saves again.
- **Vectors in 3D:** features with a height at every corner stand at their heights in the 3D view, and the others lie on the ground.
  "In 3D:" in the panel "Style" of a vector layer lays them all on the ground, or raises its polygons by a height or by what a column holds,
  from the lowest ground under them, with walls and a roof. Points show their symbol, lines their width, labels stand at their features
  where the ground does not hide them, and a click names what is under the pointer. Style files and projects keep the choice (`in_3d`),
  and so does Python's `VectorStyle`. KML heights relative to the ground stand on it in 3D, and count as no height elsewhere. A layer
  with more than the 3D view takes lies on the ground and says why.
- **Fill with water:** `geotiffy water ground.tif --at X,Y` fills the hollow that water from a place runs down to, until it would run out:
  the height at which it spills over and where (over a pass, off the edge or into ground without heights), the area, the volume, and the
  greatest and the mean depth, with the area and the volume under each level (`--csv`). `--level` sets the water higher, as in a bathtub,
  shallow hollows are passed over (`--least-depth`), and `--depths` writes the depth as a file. It is the water a hollow holds, not a flood.
  In the window, the tool "Fill with water" in the panel "Analyse" takes a click on the map or on the ground of the 3D view, shows the
  water over it, the numbers in "Results" and the area and the volume under each level in the panel "Chart"; "Water at:" sets another
  height, and "Make a file" writes the depth as a layer. Python has it as `raster.water`.
- **What can be seen:** `geotiffy viewshed ground.tif --at X,Y` works out what an eye 1.6 m above the ground there sees (`--eye-height`),
  of things standing on the ground or as high as `--target-height`, over the whole layer or `--as-far-as` a distance, with the curvature
  of the earth. It says how much ground is seen and how much is not, and writes 1 and 0 (`--seen`) or how high a thing must be to be seen
  (`--heights-needed`) as files. `geotiffy profile --line-of-sight` adds the line from an eye over the first corner of the line to the top
  of what stands over the last, and says where the ground hides it. In the window, the tool "Viewshed" in the panel "Analyse" follows the
  pointer over the map, worked out as finely as the map shows it, and a click keeps the eye there at full detail; it is drawn over the map
  and over the ground in 3D, and "Make a file" writes it as a layer. The profile has the box "Line of sight", drawn on its chart and kept
  in its CSV. Python has `raster.viewshed` and `raster.line_of_sight`.
- **Where water runs:** `geotiffy flow ground.tif` works out, for a file of any size, the heights with every hollow filled (`--filled`),
  the direction in which water leaves each pixel, with the codes of ESRI's D8 (`--directions`), and the area that drains through each
  pixel (`--drained`), in square metres on the ground. Over level ground water takes the shortest way to lower ground. In the window,
  the tool "Water flow" in the panel "Analyse" writes one of them as a layer, with streams standing out on the drained area. Python
  has `raster.flow`.
- **Streams and basins:** `geotiffy flow --streams` writes the streams, the pixels that drain at least `--stream-area` hectares, as lines
  from one join to the next with their order (Strahler), the area they drain and their length, followed across the tiles of a file of any
  size. `--basins` writes the basin of each pixel, the land that drains to one outlet with a stream, and `--basin-outlines` a polygon
  around each. In the window, "Water flow" makes them as layers too, the streams darker as their order rises. Python has them in
  `raster.flow`.
- **The way of water, and what drains to a place:** `geotiffy flow --path-from X,Y` follows the water from a place to where it leaves the
  file, says how far it runs and how much lower it ends, and names the hollows on the way where it gathers first; `--path` writes the way
  as a line. `--drains-to X,Y` finds the land that drains to a place, moved first onto a stream nearby with `--snap`, and `--watershed`
  writes a polygon around it. In the window, "Water flow" asks "Where does it flow?": once the flow of the layer is worked
  out, the way follows the pointer, dashed where it runs through a hollow, and a click keeps it. "What drains to here?" outlines the land
  that drains to a click. Both are drawn over the map and over the ground in 3D, with their numbers in the panel, and "Make a file" writes
  either as a layer. Python has `raster.flow_field()`, with `downhill` and `drains_to`, which keeps the flow for many places.
- **Backgrounds:** "Background" in the menu "View" chooses what shows behind the layers where they have nothing to show: the grid,
  a sky, deep space with stars, a plain colour that follows the window's light or dark mode, or a colour of one's own. In 3D the grid is a
  floor under the ground up to the horizon, below the sky, and the stars lie all round and turn with the view. Geotiffy remembers the
  choice on each computer; projects and pictures of the flat map leave it out, and pictures of the 3D view show it.
- **Checking a surface against surveyed points:** `geotiffy sample surface.tif survey.csv` reads the surface at each point, between the
  four nearest pixels, and with heights in the points says how far the surface lies from them: the mean difference, the standard
  deviation, the RMSE and the largest. It also names what may be wrong: a shift, perhaps by the height of the geoid (EGM2008 is built in),
  feet against metres, a tilt, or points in another coordinate system. `--json` and `--csv` give every point. The same is
  `raster.sample(points)` in Python, and "Check against points" in the panel "Analyse", which takes a layer of points, draws each in the
  colour of its difference over the map and the ground in 3D, and lists them from the largest difference down, each a click from the map.
- **The area of each class in each zone:** `geotiffy zones landcover.tif --polygons parcels.gpkg --values` gives, for a band of whole
  numbers, how much of each zone each value covers, in area and percent, also in `--json` and `--csv`. "Zones" in the window shows it
  below the zones and saves it as CSV, and `raster.zones(..., values=True)` gives it in Python.
- **Sections across a line:** `geotiffy sections before.tif after.tif --line ... --every 20 --width 60` reads the surfaces across a
  line at even distances along it, square to it on the ground. With two surfaces it gives the cut and fill in each section and between
  them by average end areas, beside the cut and fill of every pixel in the strip as a check. `--drawing sections.dxf` draws them flat
  and at true scale, one under the other, for CAD; `--json` and `--csv` give every place. The same is `geotiffy.sections(...)` in Python,
  and "Sections across a line" in the panel "Analyse", which draws them on the map, shows one at a time in the chart and saves the CSV and
  the drawing.
- **Stockpile report:** `geotiffy volume ... --density 1.6` adds the tonnes, and `--report piles.html` writes a report of the piles inside
  `--outline` or `--polygons` into one HTML file that loads nothing from elsewhere: the volume of each pile above every base side by side
  (the plane, lowest and mean of its rim, and the level or surface asked for), the tonnes, and for each of the first 50 piles a picture
  with its outline and a section along its longest axis. The JSON of `volume` has `density`, and `above_tonnes`, `below_tonnes` and
  `net_tonnes` for each outline. In Python, `volume` and `volumes` take `density=` and `report=`; in the window, "Volume" has "Density:"
  and the panel "Results" "Save report".
- **Accuracy report:** `geotiffy sample surface.tif points.csv --report check.html` writes the check of a surface against surveyed points
  into one HTML file: the mean, standard deviation, RMSE and largest difference, what may explain them, a picture with the points in the
  colours of their differences, and the points, the furthest first. `--allowed 0.05` says whether the RMSE is within that. In Python,
  `raster.sample` takes `report=` and `allowed=`.
- **Change report, and cut and fill in areas:** `geotiffy change may.tif june.tif --report change.html` writes cut, fill and net, whether the
  surveys look shifted, and a picture of the change into one HTML file. `--polygons parts.geojson` also gives the change inside each polygon,
  in the report, the text and the JSON (`within`). In Python, `raster.cut_and_fill` takes `polygons=`, `name=` and `report=`. Both reports say
  which coordinate and height systems the files name.
- **How a file was made:** with `--record`, every command that writes a GeoTIFF writes into it the tool, its settings in words, the date
  and the names of the files read, without their folders, each with its own record, up to 20 steps back. `geotiffy info` shows it under
  "Made by", and its JSON has `made_by`. It is off unless asked. In Python it is `record=True` and `raster.made_by`; in the window,
  "Record how files are made" on the new page "Settings" in the menu "File", and "About this file" in the "..." menu of a layer shows it.
  A file made without it does not carry the record of the file it was made from, and an edit saved without it takes the record out.
- **Terrain over a distance, and curvature:** `geotiffy terrain slope ground.tif slope.tif --over 30` fits a surface to the heights
  30 metres around each pixel, so that the bumps of a drone survey count for little, for slope, aspect, hillshade and the curvatures.
  `profile-curvature`, `plan-curvature` and `mean-curvature` say in 1/m how the ground bends along the way it falls, across it and on
  the mean: above 0 where it is convex. In the window they are in "Find:" of "Terrain", with "Over a distance of:", also for a live
  layer, which keeps the distance when zoomed out. In Python it is `over=` of `raster.terrain`, `geotiffy.live_terrain` and
  `geotiffy.Layer`. A project with such a live layer is version 6, which earlier versions of Geotiffy cannot open.
- **Statistics around each pixel:** `geotiffy around median ground.tif smooth.tif --within 5` gives each pixel the median of those
  within 5 metres of it on the ground, and `mean`, `lowest`, `highest`, `range`, `spread` and `most-common` the others, also for large
  files and distances of up to 100 pixels. A file of classes takes the most common value, which cleans specks out of it. In the window
  it is the tool "Around each pixel" in "Analyse", also as a live layer; in Python `raster.around`, `geotiffy.live_around` and
  `geotiffy.Layer(around=...)`. A project with such a live layer is version 6.
- **Levelled to the ground around:** in the panel "Edit", "They are:" "Levelled to the ground around" gives the chosen pixels the plane
  through the pixels beside them, or their lowest, which removes a building from a surface on a slope where filling from around falls
  short. `geotiffy edit ... --level plane|lowest`, and `edit.level()` in Python.
- **Copied from another layer:** in the panel "Edit", "Copied from another layer" gives the chosen pixels what another layer holds
  there, in their unit, such as a patch from another survey; "Meet the heights at the edge" raises or lowers it by the median
  difference around the patch. Pixels that the other layer has no data for stay as they were. `geotiffy edit ... --copy-from FILE
  [--copy-bands ...] [--meet-edge]`, and `edit.copy_from()` in Python.
- **Spikes filled from around:** in the panel "Edit", "Spikes filled from around" fills the pixels that lie more than a height above or
  below the median of those within a distance, such as birds, a crane or noise in a surface; "Find them" marks them on the map first.
  `geotiffy edit ... --spikes HEIGHT --spikes-within METRES`, and `edit.fill_spikes()` and `edit.find_spikes()` in Python.
- **Smoothed, keeping edges:** in the panel "Edit", "Smoothed, keeping edges" takes noise out of a surface and leaves the edges of
  roofs, walls and kerbs sharp, with "Edges sharper than", "Over", "Rounds" and "Change heights by at most". `geotiffy edit ...
  --smooth-keeping-edges DEGREES`, and `edit.smooth_keeping_edges()` in Python.
- **Index contours, without tiny rings:** "Contours" in "Analyse" can mark every fifth line as an index line, on the layer `INDEX` of a
  drawing and with 1 in the column `index` of the other files, and leave out the rings shorter than a length on the ground, which noise
  and small bumps make. `geotiffy contours ... --index-every 5 --shortest-ring 20`, and `index_every=` and `shortest_ring=` of
  `raster.contours` in Python, whose result counts the rings left out in `left_out`.
- **What is not ground:** a tool in "Analyse" suggests what stands on a surface, such as buildings and trees, and what lies below it, after
  Pingel's simple morphological filter (SMRF) with PDAL's defaults. It writes a mask with 1 there, drawn in one colour, to correct with "Edit".
  "Edit" then changes "The pixels another layer marks": "Filled from around them" gives the bare ground. Something wider than the widest
  building allowed counts as ground. `geotiffy not-ground dsm.tif mask.tif` and `geotiffy edit dsm.tif ground.tif --marked-by mask.tif
  --fill`, and `raster.not_ground` and `marked_by=` of the edits in Python. `geotiffy ground dsm.tif ground.tif` and `raster.bare_ground` do it in
  one step, with a corrected mask or without, and leave no data where the ground is too far away to fill from.

## 0.1.0 - 2026-12-16

The first release: one program to view, edit and analyse GeoTIFF files, for Windows and Linux, and a package for Python.

**In the window**

- Rasters as layers on a map, also from different coordinate systems, with styles, relief and legends. Projects keep them.
- Basemaps from OpenStreetMap, Sentinel-2 cloudless, or a service that you add.
- Editing with undo: values, gaps, smoothing, and what a file says about itself. The file changes only when you save.
- Lengths, areas, volumes, histograms, profiles and zones, and export to other coordinate systems, areas, kinds of number and
  compressions.

**On the command line**

- The same tools as commands, with JSON for scripts: `info`, `stats`, `profile`, `zones`, `volume`, `validate`, `convert`, `edit`, `merge`,
  `stack`, `fill`, `calculate`, `reclassify`, `sieve`, `terrain`, `contours`, `colours`, `overviews` and `picture`.

**For Python**

- `pip install geotiffy`, for Python 3.11 and later: the same tools on files, and pixels as numpy arrays.

**Good to know**

- The files for Windows are not signed yet, so Windows warns at the first start. The README says what to do.
- Linux needs glibc 2.34 or newer, as in Ubuntu 22.04, Debian 12, Fedora 35 and RHEL 9. Both systems need a 64-bit Intel or AMD
  processor.
- There is no version for macOS yet. It is next.
