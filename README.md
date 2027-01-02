![Geotiffy: GeoTIFFs made simple. Three map layers float above each other, and the pixels of the uppermost rise into a mountain](assets/splash.jpg)

# Geotiffy

GeoTIFFs made simple: open, fix, analyse and map them on Windows, Linux and macOS, from one self-contained program.

It views, edits and analyses GeoTIFF files, reads and writes PNG, JPEG, WebP, ERDAS Imagine, ASCII grid, GeoPackage and XYZ text files, reads JPEG 2000, JPEG XL, SRTM (`.hgt`) and MBTiles files, and makes map tiles, as a native desktop app, a command line for
automation, and an SDK for Rust and Python, all on the same engine.

**Status: an early version, 0.2.** Commands, their JSON and the Python interface can still change before 1.0, and the [changelog](CHANGELOG.md)
then says so. What comes next is in [upcoming-changes.md](upcoming-changes.md).

## Install

The files are on the page of the [latest release](https://github.com/WinuxNomacs/geotiffy/releases/latest). All of them hold the same
single program, with nothing else to install. Those for Windows and Linux are for 64-bit Intel and AMD processors, that for macOS
for Apple silicon.

| File | For |
|---|---|
| `geotiffy-...-windows-x64.msi` | Windows, with an installer: shortcuts, the file types, and the command `geotiffy` in every terminal |
| `geotiffy-...-windows-x64.zip` | Windows, without installing: unpack it anywhere and start `geotiffy.exe` |
| `geotiffy-...-linux-x64.tar.gz` | Linux with glibc 2.34 or newer, as in Ubuntu 22.04, Debian 12, Fedora 35 and RHEL 9 |
| `geotiffy-...-macos-arm64.dmg` | macOS 11 or newer on a Mac with Apple silicon: the application, signed and notarized by Apple |
| `pip install geotiffy` | Python 3.11 and later, on the same systems. It brings the library, not the program |

**Windows warns at the first start** ("Windows protected your PC"), since the files are not signed yet. Check the download as below if you
like, and then choose "More info" and "Run anyway".

**The installer** asks whether to install for you alone, which needs no administrator, or for everyone. A newer version replaces the one
that is there. Uninstalling leaves your settings and projects.

**To open files with Geotiffy by a double-click,** right-click one, choose "Open with" and "Choose another app", and then Geotiffy and "Always",
once for each kind. The installer offers Geotiffy there for every kind it opens, except `.json`, `.txt` and `.img`, which mostly belong to other
programs. Where Windows has a program for a kind already, it lets no installer change that for you.

**On Linux,** unpack the archive anywhere and start `bin/geotiffy` in it. Unpacked into `~/.local`, it also gets an entry in the menu of
programs and opens projects with a double-click, once these have run:

```
tar -xzf geotiffy-0.2.0-linux-x64.tar.gz -C ~/.local --strip-components=1
update-mime-database ~/.local/share/mime
update-desktop-database ~/.local/share/applications
```

To remove it there, delete the files that `tar -tzf geotiffy-0.2.0-linux-x64.tar.gz` lists.

**On macOS,** open the disk image and drag Geotiffy to Applications. Projects then open with it from the Finder; for a `.tif`, choose
"Open With" and Geotiffy, or "Get Info", Geotiffy under "Open with" and "Change All". The commands are inside the application; to have
`geotiffy` in Terminal, link it onto your PATH:

```
sudo mkdir -p /usr/local/bin
sudo ln -s /Applications/Geotiffy.app/Contents/MacOS/geotiffy /usr/local/bin/geotiffy
```

**To check a download,** compare it with the file `SHA256SUMS` of the release (`sha256sum --check --ignore-missing SHA256SUMS`, or
`Get-FileHash` in PowerShell). With [GitHub's command line](https://cli.github.com), this proves that it was built from the code here:

```
gh attestation verify geotiffy-0.2.0-windows-x64.msi --repo WinuxNomacs/geotiffy
```

## The jobs

"Jobs" on the toolbar, and on the empty map, leads through a surveyor's work step by step, in a panel beside the map, and ends
in a report or a file to hand over. What the map leaves no doubt about is not asked, and each step can be gone back to.

| Job | From | To hand over | The same as a command |
|---|---|---|---|
| Check accuracy | a surface, surveyed points | a report with the RMSE, and whether it is within what is allowed | `geotiffy sample dsm.tif survey.csv --allowed 0.05 --report check.html` |
| Measure stockpiles | a surface, outlines | cubic metres and tonnes of each pile, in a report | `geotiffy volume dsm.tif --polygons piles.shp --base plane --density 1.6 --report piles.html` |
| Find standing water | a surface, and a picture of the site where there is one | the ponds as a layer of polygons | `geotiffy ponds dsm.tif ponds.gpkg --rain 25` |
| Compare two surveys | two surfaces | cut and fill, in a report | `geotiffy change may.tif june.tif --report change.html` |
| Clean to bare ground | a surface | the ground without buildings and trees, as a GeoTIFF | `geotiffy ground dsm.tif ground.tif` |
| Contours and sections for CAD | the ground | DXF drawings | `geotiffy contours ground.tif contours.dxf --interval 1` |
| Make a page to print | what the map shows | a PDF | `geotiffy print survey.geotiffy page.pdf --layout Site` |

- "Check accuracy": the surface, the surveyed points, and the largest RMSE that is allowed, when the job asks for one. The report then says
  whether it is met.
- "Measure stockpiles": the surface, outlines of the piles (a layer of polygons, or as many as there are drawn one after another on the
  map, each with a name), and a density where tonnes are wanted.
- "Find standing water": every low spot of the surface where rain would stand, in blue on the map and in 3D, and in a list: on the ground,
  against a building or on a roof, with its depth, area and volume. A click on a pond says what holds the water there, an edge such as a kerb
  or ground that rises, and where it runs over. "Rain:" lets an amount fall in place of filling every low spot, and "Soaks into soft ground:"
  keeps a part of it where the picture of the site is green. Hatched water lies where nobody has seen the ground, under trees or at the edge.
  "Water can leave here" sets a drain with a click, and "Correct trees and buildings" shows what was taken for one, to correct with a brush.
  After a visit, "On site" says for each pond whether it was "Confirmed" or "Not there", how deep the water was, whether it is on a path, where ice
  would be a danger, and a note. "Save the ponds as a layer" keeps that with the ponds, and "Take what was seen on site" takes it back from the layer.
  The step "The report" writes one page to print or send, with a map, a table for each group and the places for ice.
  It is a look at the shape of the ground, and no study of its drainage.
- "Compare two surveys": the later and the earlier one, a copy moved onto the other where they do not line up, and what is too small to
  count. Areas, such as the parts of a site, get numbers of their own.
- "Clean to bare ground": the surface without the buildings, trees and machines on it. What is found is red on the map, to correct with a
  brush, and the ground there is filled from around or left without data.
- "Contours and sections for CAD": contour lines every so many metres, as a DXF drawing or another file, and then, when wanted, sections
  square to a line drawn on the map, such as the middle of a road, as a DXF drawing or a table.
- "Make a page to print": the map as it is seen, or the whole of a layer, with a title, a line for the client and the site, a legend, a scale bar, a
  north arrow, the scale and the coordinate system. The paper and a round scale are chosen for it and can be changed. It is saved as a PDF,
  or opened in "Layouts" to move things or add a logo. Paper and units go by the region of the system: Letter and feet in the United States.

## The window

Drop files on the window, or choose "Open" in the menu "File" (Ctrl+O). Each becomes a layer, which can be moved, hidden,
renamed and made see-through. Layers in other coordinate systems are placed where they belong.
A folder of tiles, as large orthophotos and surfaces are often delivered, becomes one layer: drop the folder, or choose "Open a folder of tiles" in the
menu "File". When files that you open together lie side by side, Geotiffy asks whether they become one layer or one each. Files that do not fit the others
are left out, and "About this file" in the "..." menu says why. A folder of tiles is only read: to edit it, make one file of it with "Export" first.
"Export" also writes such a folder: choose "A folder of tiles" at "Make:".
A click on the name of a layer chooses it, and the buttons for its style, its analysis, its edits and its export show under the name; the
rest is in its "..." menu. The list "Tool:" in the panel "Analyse" has a search, which also knows other words: "stockpile" finds "Volume".

### Files it opens

- GeoJSON, Shapefile and DXF files open as layers of points, lines and polygons, each in a colour of its own, over and under rasters
  and basemaps. They are placed in the coordinate system of the map, which the first raster sets. A file that names no coordinate
  system is taken to be in that of the map. Projects and saved pictures keep them. The lines that "Contours" writes become such a layer.
  A click on the map lists, under "Results", what each feature there holds in its columns, the top one first, and draws around them.
  Their style is saved beside the file, where it opens with it from then on, or elsewhere, loaded, and copied to other such layers.
- A GeoPackage (`.gpkg`) holds several layers and rasters. One that holds a single thing opens at once; with more, the dialog "Layers of a GeoPackage"
  lists them with what they hold, all ticked, and each ticked one becomes a layer of the map under its own name, the rasters below the
  points, lines and polygons. A raster of a GeoPackage is a layer as any raster, for every tool but "Edit": to change one, export it to a
  GeoTIFF file first. Each keeps its own style beside the file (`site.gpkg.roads.style.json`). Only "Edit" of a vector layer, below, writes into a GeoPackage, and nothing is written beside it but
  styles: "Contours" writes a new one. While another program has not finished writing its changes to it, it is refused: close it there first.
  Its rasters are read by their names on the command line too (`--layer NAME` of `info`, `stats`, `convert` and `picture`)
  and in Python (`geotiffy.rasters`, `geotiffy.open(path, layer=...)`), as sources that are never changed: `convert` makes a GeoTIFF file of one.
- KML, KMZ and GPX files are read as a GeoPackage is: each folder of places of a KML is a layer ("Survey - Wells"), and so are the
  waypoints, routes, tracks and track points of a GPX. A KML's places start in the colours and widths of its own styles ("As the file
  says" in the panel "Style"), and the pictures it lays on the ground are read-only rasters, placed and turned as it says. Nothing is
  ever fetched: links and web addresses are counted or refused, and a picture is read only from inside the KMZ or beside the KML.
- Missions of DJI's drones, the KMZ files of DJI Pilot 2 and FlightHub 2, open with their routes, waypoints, survey area and planned takeoff
  point as layers. Each route says what its heights count from: the ellipsoid, the takeoff point or the ground. Missions are only read, never
  changed. In 3D the routes stand at their true height over your surface, each in a colour of its own. The reader is a Rust package of its own, [`crates/dji-mission`](crates/dji-mission).
- A CSV or TXT file with coordinates becomes a layer of points, one for each row, with its other columns as theirs. The dialog "Points
  from a table" shows its first rows and what was guessed: what stands between the fields, the decimal mark, whether the first row names
  the columns, and the columns of easting, northing and height. Without names to go by, it takes the columns whose points fall on the
  layers of the map. It asks what the numbers are in (the coordinate system of the map, longitudes and latitudes, or an EPSG code), and
  says how many rows are points and whether they lie on the map before the layer is made. Rows that are no points are left out and
  counted under the layer. A project keeps how each table was read, and opens it without asking.
- A file of 50 million pixels or more gets smaller copies of itself (overviews) the first time it is opened, so that it
  shows quickly at every size. They are kept beside it, as `map.tif.ovr`, where QGIS and other programs that use GDAL find them
  too. Making them does not change the file itself. If the folder cannot be written, they last until the window closes.
- Old coordinate systems, such as NAD27, OSGB36 or ED50, are converted with the official correction grids of the USA, Canada,
  Britain, France, Spain, Germany, New Zealand and Australia (AGD66), which are part of the program. When a conversion is not
  exact, "Export", `convert` and `info` say how far off places can be, and whether another grid would do better.

### Look at it

- Drag to move, turn the wheel to zoom. The arrow keys, `+`, `-` and Home (show everything) work too.
- Click to see the values of every layer at that place. "Measure" on the toolbar measures a length or an area on the curved earth, not on
  the flat map; a line also gives the bearing of its last part from true north, and the angle at its last corner. "Save picture" in the menu "File" writes what the map shows to a PNG file.
- The map has one ground: the raster whose heights count for the 3D view and for the tools that need heights, whatever lies on top of it, such as
  an orthophoto. Geotiffy finds it, also when it is hidden, and never takes a picture for it. "Use as the ground" in the menu "..." of a layer says another
  one, which the project keeps. A click on the map tells its height too.
- "3D" on the toolbar shows the map in 3D, over the heights of a raster or a live layer ("Heights from:", also a hidden one). Every
  layer shown lies over the ground in its order and opacity, basemaps too. Drag to move, drag with the right button to turn and tilt, and
  turn the wheel to go nearer to the place under the pointer; the arrow keys, `+`, `-`, Q and E (turn), Page Up and Page Down (tilt) and
  Home work too. The bar over the map has its settings: "× heights" raises the heights, "Light" lights the ground from the north-west as a relief, and a click on the compass at
  the bottom right turns north up. "Save picture" writes the 3D view as the window shows it, labels included, and projects keep it;
  `geotiffy picture --view` draws it without the window. A click on the ground
  tells the values there, and "Measure" takes its corners from the ground, with the results of the flat map for
  the same places. Drawing a shape for a panel, the brush and "Compare with" work on the flat map, which they return to.
- In 3D, a vector layer's features with a height at every corner stand at their heights, and "In 3D:" in its panel "Style" lays them
  on the ground or raises its polygons by a height or a column, with walls and a roof. Points show their symbol, lines their width,
  labels stand at their features where the ground does not hide them, and a click names what is under the pointer. KML heights
  relative to the ground stand on it. Heights that count from something else than those of the ground, such as the ellipsoid and the sea, are
  brought to them, with a download of the model where one is needed and you agree. When the surface under a mission does not say what its
  heights count from, the bar over the map asks, and the project keeps the answer. A route that counts from its takeoff point stands on the
  planned one, and the view says that it assumes so; one that follows the ground does so between its waypoints too. A layer with more than 4 million corners to draw lies on the ground and says why.
- "Split" on the toolbar shows a second view of the map, beside or below, each in 2D or in 3D and with a map theme of its own. The views
  can follow each other, so that a flat map beside a 3D view shows where its camera is. Projects keep them.
- "Compare with" in the "..." menu of a layer puts it beside another one, with a line between them that is dragged across the map. The space bar
  shows one after the other, "Same colours" gives both one range of values, and a click tells their difference. "Save picture" keeps the line.
- "Scales" in the "..." menu of a layer draws it only between a closest and a farthest scale, typed or taken from the map as it is shown;
  projects keep them.
- "New group" in the "..." menu of the panel "Layers" makes a group, which layers and other groups are dragged into or moved into with
  "Move up" and "Move down". A group is shown or hidden with all that is inside it, folded, renamed, ungrouped or removed with its
  layers. "Themes" in the same menu keeps the map as it looks under a name, a map theme: which layers and groups are shown, with their
  opacity and style, to be brought back with a click. Projects keep both, and `geotiffy picture --theme NAME` draws a theme.
- "Bookmarks" in the menu "View" on the toolbar keeps the place of the view in use under a name, its camera too in 3D, to go back to with a click; projects
  keep them, and `geotiffy picture --bookmark NAME` draws one. "Whole map" in the same menu shows every layer small, with the place of each view on it,
  and a click or a drag there moves the view in use.
- "Background" in the menu "View" on the toolbar chooses what shows where the layers have nothing to show: the grid, a sky, deep space,
  a plain colour that follows the window's light or dark mode, or a colour of one's own. In 3D the grid is a floor under the ground, and
  the stars lie all round. Geotiffy remembers the choice on each computer.
- "Add a basemap" in the "..." menu of the panel "Layers" puts a map or satellite pictures under the layers ([more](#basemaps)).
- The bar at the bottom shows where the pointer is, the scale, and the coordinate system, which can be changed there.
- The panels can float over the map or dock at its left, right or lower side: drag them by their title, or use their "..." menu.

### Give it colours and names

- "Style" under a layer opens a panel to choose how it looks: three bands in colour, one band in grey or in
  one of 15 colour ramps, or the palette of the file. The values at which the first and the last colour begin come from the
  whole file or from what the map shows, with or without outliers, or are typed in, or dragged on the histogram of the band
  while the map follows. Below each layer a legend shows what its colours stand for.
- A band can also be shown in classes, of equal steps or equal numbers of pixels, or with a colour for each of its values.
  Their limits, colours and names can be changed, and the limits dragged on a histogram. Heights can be shown as a relief, lit
  from any side or from several at once, alone or with colours.
- "Shade with:" in the same panel lights and darkens the colours of a layer, such as a photo, by the heights of another, as a hillshade
  laid over them would, and "Strength:" says how much. Projects keep it.
- "Contour lines" under a style of one band draws lines of equal value over its colours, or alone: one every so many units, typed
  or following the zoom, with every fifth line wider and labelled with its value. Style files, projects and saved pictures keep them.
- "Show only values between two limits" leaves the rest of a band see-through, and says how large the area that remains is and
  what lies above and below its limits.
- "Finishing" in the same panel changes brightness, contrast, saturation and gamma, smooths the pixels, and hides values
  that stand for no data.
- "Style" under a layer of points, lines and polygons chooses its colour, the width of its lines, the size and shape of its points (circles, squares,
  triangles, diamonds or crosses) and how much its fills hide. "Colour by" colours each feature by a column or by its height: numbers
  along a ramp between two limits or in classes, texts and whole numbers with a colour for each value. The legend is under the layer.
- "Label by:" in the panel "Style" writes at each feature what it holds in a column, or its height: beside a point, inside a polygon
  and along a line, in the size and colour chosen. Labels that would lie over others are left out until the map is zoomed in, and
  the panel says how many. The font is built in, with Latin, Greek and Cyrillic letters; any other letter is drawn as a small box.
- "Save" keeps the style beside the file, as `map.tif.style.json`, and the file opens in it from then on. A style can also
  be saved elsewhere, loaded for another file, or copied to another layer. "First look" goes back to the start.

### Measure and analyse

- "Analyse" under a layer shows how often its values occur (a histogram), the values along a line drawn on the
  map, for several layers at once, or how many pixels and how much ground each value covers. Charts are in a panel below
  the map. The numbers can be saved as CSV, for spreadsheets.
- "Zones" sums up the values inside each polygon of a layer or a file, or for each class of another layer, and for classes and other
  whole numbers the area of each value in each zone, and its share. "Volume" measures how much lies above
  and below a base, as for stockpiles and pits: a typed height, the ground as it is along each outline, drawn or from a layer, or another layer. With a
  density it gives the tonnes, and "Save report" writes a report of the piles in one HTML file, every base side by side, with a picture
  and a section of each pile.
  "Compare" says whether two layers hold the same, and by how much their values differ. "Line up" finds how far a survey lies from
  another of the same ground, from the slopes both show, and writes a copy moved onto it, with its heights brought onto those of ground
  that did not change, such as roads, when they are marked. "Cut and fill" says how much was taken away and added since an earlier
  survey, warns when the two look shifted, shows the change on the map in red and blue, and numbers each patch of it as an area, which
  becomes a layer and a table that goes to each area. Polygons or drawn outlines get their own cut and fill, and "Save report" writes it
  all in one HTML file with a picture of the change.
- "Check against points" reads the surface at each point of a layer, such as a survey with heights, and says how far it lies from them:
  the mean difference, the standard deviation, the RMSE and the largest, and what may be wrong, such as a shift by the height of the
  geoid, feet against metres or a tilt. Each point is drawn in the colour of its difference, over the map and the ground in 3D, and the
  table of them, from the largest difference down, goes to each and saves as CSV. "Save the report" writes it in one HTML file, which says whether the largest RMSE allowed is met.
- "Clearance of routes" says how close each route of a drone mission comes to a surface, and where: measured along the whole route, since the
  ground can rise between two waypoints. The place is marked on the map, and what could not be checked is told. It checks the plan, not the flight.
- "Convert heights" counts the heights of a surface, or of points in their shapes or in a column, from something else: from the ellipsoid, as
  satellite receivers give them, to the sea, by EGM2008, EGM96 or the model of a country, or back. The new file names what they count
  from. "Check accuracy", "Compare two surveys", "Check against points" and "Cut and fill" warn when two files name different heights,
  and "Convert the heights" brings them together; the reports say what was converted.
- "Sections across a line" takes the line of the profile and its layers: sections square to it on the ground, every so many metres and so
  wide, drawn on the map. The chart shows one at a time, with "Previous" and "Next". With two surfaces it gives the cut and fill of each
  section and between them by average end areas, beside that of every pixel in the strip as a check, and saves them as CSV, and the
  sections as a DXF drawing for CAD.
- "Fill with water" fills the hollow under a click on the map or on the ground in 3D, up to the height at which it would run out, and
  says where that is, how much ground the water covers and how much it holds, with a chart of both for each height. A line marks the shore, and
  beside the click stand the height of the water and its depth there. "Zoom to the water" shows it whole, and water too small to see at the scale
  of the map has a ring around it. The water can be set higher, as in a bathtub, and its depth written as a layer. It is the water a hollow holds,
  not a flood. It needs heights: a surface or terrain model, also under an orthophoto.
- "Water flow" works out where water runs over the whole layer, of any size, and writes one of six layers: the area that drains
  through each pixel, the direction in which water leaves each pixel, the heights with every hollow filled up to where it would spill
  over, the streams that drain at least a given area as lines with their order (Strahler), drawn darker as it rises, or the basins they
  drain, as a raster or as outlines. It also asks "Where does it flow?": the way follows the pointer, with a ring that turns there while it is worked out, to where the water leaves
  the layer, dashed through the hollows it passes, with how far it runs and where it first gathers, and a click keeps it. "What drains to
  here?" outlines the land that drains to a click, moved first onto a stream nearby. Both show over the ground in 3D too, and "Make a
  file" writes either as a layer.
- "Viewshed" shows what an eye above the ground sees: it follows the pointer over the map, and a click keeps the eye there and works it
  out at full detail. Over the map and over the ground in 3D, the ground is light where it is seen and dark where it is not, or shaded by how
  high a thing must stand there to be seen. The eye's and the target's heights and how far it looks are set in the panel, and "Make a
  file" writes either as a layer. The curvature of the earth counts. The profile of a line has "Line of sight": from an eye over its first
  corner to the top of what stands over its last, with where the ground hides it.
- "Terrain" finds the slope of the ground, the direction in which it falls, light and shadow, how rough it is, and how it bends (profile,
  plan and mean curvature), from the eight pixels around each or over a distance, so that small bumps count for little. "Around each
  pixel" finds the mean, median, lowest, highest, range, spread or most common value of the pixels within a distance on the ground.
  "What is not ground" suggests what stands on a surface, such as buildings and trees, as a mask in one colour (after Pingel's SMRF), to
  correct with "Edit" and then to fill in the surface for the bare ground. The job "Clean to bare ground" does all of it step by step.
  "Contours" draws lines of equal height into a GeoJSON file, a Shapefile, a GeoPackage, or a DXF drawing for CAD, can mark every fifth
  as an index line, and can leave out the tiny rings that noise makes. "Polygons" draws a
  polygon around each patch of pixels of one value, such as the classes of a land cover map, with its value, and can leave out the small
  ones. "Colours of the style" writes a layer as it looks on the map, in full resolution.
- The same panel makes new files: "Calculate" works out a formula over any bands of any layers, such as `"surface@1" - "ground@1"`,
  "Reclassify" gives ranges of values new ones by a table, and "Remove small patches" cleans specks out of classes. Layers do not have
  to match: they are brought onto the same pixels first. Formulas have statistics across values, such as `mean(A, B, C)` of three surveys,
  which leave out those without data. A formula, and the terrain and statistics below, can also be a live layer on the map instead
  of a file: worked out while it is drawn, and again as the layers it reads are edited. "Make a file" under it writes it.
  Projects keep live layers, and Python makes them too.
  "Index:" in "Calculate" writes the formula of an index of plants or water: NDVI, NDRE, NDWI, SAVI and EVI for multispectral cameras and
  satellites, VARI, ExG and GLI for photos. It finds the bands that play its parts by what the file says about them, or asks, and keeps the
  answer in the style of the layer. The result gets colours that suit it.

### Findings

[From a survey to what you hand over](docs/findings.md) goes through all of this once, step by step.

- "Findings" in the menu "View" is the list of what was found on a site, whatever found it: each finding with its place, how serious it is, what
  to do about it and who does it. "New file of findings" asks where to keep them, a GeoPackage of points that every program for maps opens and that
  `geotiffy findings` and Python read and change as well. It is written with every change, so nothing has to be saved. A project keeps which
  file it is, and opens the panel with it again.
- "Add a finding", then a click on the map, puts one there as a numbered mark: orange to red by how serious it is, grey once it is "Fixed" and green
  once it was "Checked again". A click on a mark or on its row shows the finding below the list, "Move it" gives it another place, and "Delete" asks twice.
- "Measured:" takes a number and its unit, "On the survey" or "On site" says where it was measured, and "Limit:" what it may be at most or has to
  be at least, with "Limit from:" for the rule or the document that says so. The panel then says whether it passes. Geotiffy knows no rules: which one holds
  at a place is yours to say.
- "Levels" holds the words for how serious, which are your own: a new file starts with "Watch", "Repair", "Urgent" and "Safety hazard". "The survey"
  keeps its date, the equipment and the conditions with the findings.
- "Report" in the panel makes what you hand over. "Save the report" writes one page for a browser, which prints it or saves it as PDF: how many findings there
  are and how serious, the survey, a map with their numbers over the topmost picture of the map, a list, and then each finding with what was measured, what to
  do and its photos. "On each page:" says what a printed page holds, as many findings as fit, one or two, and "Starts a new page in the report" of a finding
  begins one there. No finding is cut across two pages. The photos in the report are pictures alone, without the place and the camera that the files name.
  "Save as CSV" writes the findings as a table for a spreadsheet.
- "Add photos" under a finding takes JPEG or PNG pictures of it. Each is copied into a folder beside the file of findings (`site-photos` for `site.gpkg`), and
  the original stays as it is. The finding shows them small, a click shows one large, and "Take away" takes one from the finding. Where a photo was taken is
  on the map while its finding is chosen, with where the camera looked, when the photo says so. A phone that saves HEIC has to be set to JPEG ("Most Compatible" on an iPhone).
- The large photo has tools to draw on it: "Arrow", "Circle" and "Text" in red, yellow, white or black, and "Blur", which hides what nobody else is to see,
  such as a face, a number plate or a sign, as large squares that cannot be undone from the result. Drag on the photo to draw; "Undo" takes the last change back,
  and a mark chosen in the list goes with "Take away". The photo itself is never changed: the marks are kept in a file beside it, and the report shows the photo with
  them. "Save a copy" writes the marked photo as a picture of its own, which holds pixels and nothing else. `geotiffy marks` and `write_photo_marks` in Python
  do the same in scripts.
- "Add photos by their place" takes the photos of a visit: each is offered to the finding nearest to where it was taken, when that is within 15 m, and makes a new
  finding at its place otherwise. A photo that says no place is offered to the chosen finding. Nothing is added before you have seen the list, where each photo
  can go elsewhere or be left out. `geotiffy findings --photo` and `--at-photo`, and `read_photo` in Python, do the same in scripts.
- In the job "Find standing water", "Add to findings" under "On site" puts the chosen pond into the list, with its depth, its note, and that it is
  a place for ice when it is on a path.
- "Pack to share" in the menu "File" puts all of it into one place to hand over: the project, the files of all its layers with what belongs to them, the
  pictures of its layouts, and the findings with their photos. It makes a folder, or one zip file with "As one zip file", and the project in it opens wherever
  the pack lies. The panel lists what goes in and how large it is, and says what does not: a basemap is drawn from the internet where the pack is opened too.
  "With the report" puts the report of the findings and their table beside the project, for who has no Geotiffy. Nothing is changed where it lies, and a folder
  that holds anything is never written into. **Photos go as they are, with what they say of their place, their time and the camera:** take out of a finding
  what should not leave. A photo with a blur is written anew for the pack, with the blur in its pixels, and says only its place, its direction and its time. `geotiffy pack` and `project.pack` in Python do the same in scripts.

### Correct it, and make new files

- "Edit" under a layer changes the file itself: one pixel, all inside a drawn outline or the polygons of a layer or a file, or what
  a brush paints, or that another layer marks, get a new value or no data, are filled from the data around them (which removes a car or a tree drawn around from a
  surface; "Smooth what is filled" evens out the seams in large areas), levelled to the ground around them (a plane through it, or its
  lowest, for a building on a slope), copied from another layer (a patch from another survey, which can meet the heights at its
  edge), rid of spikes (birds, a crane or noise, found by the median around each pixel and marked on the map first), raised or lowered,
  multiplied, or smoothed (plainly, or keeping the edges of roofs, walls and kerbs sharp). It also corrects what the file says about itself: its coordinate system, the value for no data, the names and
  units of its bands, and its metadata. The map and every tool show the edits at once, and the file changes only with "Save" (Ctrl+S).
  "Undo" (Ctrl+Z) takes back any edit until the layer is closed, also after saving. "Keep the old file" leaves the old one beside the new.
- "Export" under a layer makes a new file from it, a GeoTIFF or another kind ("Format:"): the whole, a part drawn on the map or typed in, or the
  inside of the polygons of a layer or a file, with another coordinate system, pixel size, order of bands, kind of number or compression,
  or on the pixels of another layer ("Grid:"), so that two surveys can be compared pixel by pixel.
  The panel shows how large the result will be before anything is written, and the new file becomes a layer.
- The same panel merges several layers into one file, as they cover each other on the map, or makes them the bands of one file.
  It can also fill small gaps without data from the pixels around them, with or without smoothing what it fills.
- For programs that cannot take one large file, it makes a folder of GeoTIFF tiles instead ("Make:"), of the size you choose and named by
  column and row. The folder opens again as one layer.

### Points, lines and polygons

- "Table" under a vector layer opens the panel "Table" below the map, with a row for each feature. A click on the title of a
  column sorts by it, and a second click from the end; the line below sums the column up: how many features have an entry, how many
  different ones, the lowest, highest, mean, median and sum of numbers, the most common texts. An expression such as
  `field = 'south' and $area > 1000` ([the language](docs/command-line.md#expressions)) selects features, or with "Filter" leaves only
  their rows. A click on a row selects it, Ctrl+click adds it or takes it out. "Pick on the map:" selects with a click, in a rectangle or
  in a polygon; the features picked replace the selection, are added to it or are taken out of it, and Ctrl adds and Shift takes out
  for one pick. The selected features are drawn around in yellow, on the map and in 3D. "Zoom to them" shows them whole, "Invert" and
  "Clear" change them, "Only the selected" leaves only their rows, and "Save them as" writes them to a GeoPackage, GeoJSON or Shapefile
  that becomes a layer, as "Save as" in the menu of the layer does with all its features. What the format does not keep is said first:
  a GeoJSON holds longitudes and latitudes, a Shapefile one kind of shape, names of columns of 10 letters and texts of 254 bytes.
- "Edit" under a vector layer edits its features: their shapes in the panel "Edit", their values in the panel "Table", which
  share one undo. In the table, a double-click on a cell changes it, "..." beside
  the title of a column (or a right click on it) renames or removes it, "Add column" adds one of texts, whole numbers or numbers, and "Calculate" puts in a column
  what an expression gives, for all features or the selected ones; a number into a column of whole numbers is rounded, and said so. "Undo",
  "Redo" (Ctrl+Z, Ctrl+Y) and "Save" (Ctrl+S) work as for rasters, and so do the questions before edits are lost. Saving writes into the
  file itself, in its own format: a GeoPackage, GeoJSON or Shapefile through GDAL, and a KML, KMZ, GPX, CSV or TXT file with all of its
  text that the edits do not touch, and every other file of a KMZ, kept. The new version is written beside it, read back and compared, then
  takes its place; a file that changed outside since it was read is refused. A DXF file is only read: "Save as" writes the edits to a new file.
- The tools of the panel "Edit" for features work on the flat map and over the ground of the 3D view. "Add" draws a point with a click, or
  a line or polygon corner by corner (a double-click or Enter ends it); "Corners" drags a corner of a selected feature, adds one with a
  click on an edge, and Delete removes the one under the pointer; "Move" drags the selected features. "Delete" and "Merge" act on the
  selected ones; a merged feature keeps the values of the one selected first. Corners snap to the corners and edges of the layers seen,
  within 10 points. In a layer with heights, a corner added on an edge gets the height between its ends, and other new corners, and
  corners moved in 3D, that of the raster of the 3D view, or of "Heights from:". Ctrl+C copies the selected features, and Ctrl+V puts them
  into the layer being edited, this one or another, with the values of the columns of the same name. "New layer" in the "..." menu of the
  panel "Layers" makes an empty GeoPackage, GeoJSON (in degrees) or Shapefile (which starts with the column "id") for one kind of shape or
  any, in the coordinate system of the map, and opens it to be edited.
- "Analyse" under a vector layer opens the shape tools ("Tool: Shape tools"). "Buffer", "Dissolve" (by the values of
  columns, or all into one), "Hull" (convex or concave, around each feature, all, or those of the same values), "Centroids" (or a point
  inside each shape), "Simplify" (borders that polygons share stay shared), "Densify", "Polygons to lines", "Lines to polygons", "Parts"
  and "Fix shapes" write a new file, from all the features or only the selected ones, that becomes a layer. Distances are in metres for a
  layer in longitudes and latitudes, otherwise in the units of its coordinate system. "Check shapes" lists the features whose shapes
  break the rules, and a click on one selects it and shows it.
- The shape tools for two layers take "With:" another layer, or only its selected features: "Clip", "Difference", "Intersection",
  "Symmetrical difference", "Union", "Points where lines cross" (also of a layer's own lines), "Split with lines", "Join by location",
  "Join by a column" (the other may be a table from a CSV or GeoPackage file: "Choose a table"), "Count points in polygons", "Lengths
  of lines in polygons" and "Nearest". The other layer is the lowest one other than the first, until one is chosen. In the panel
  "Table", "Those that" selects the features that intersect, touch, lie within, contain, cross, overlap, equal or lie apart from those of
  another layer, combined with the selection as features picked on the map are.
- "Delaunay triangles" join the corners of the features, keeping the edges of lines and polygons, with the heights of the corners, and
  "Voronoi polygons" are the areas nearest each corner. "Interpolate" in "Tool:" makes a raster of the values between the points of a
  layer and the corners of its lines, from their heights or a column of numbers: on the triangles, with contours and breaklines as
  their edges, or by the inverse distance to the nearest points. The pixels are chosen as for an export, or are those of a raster layer.
  "Heatmap" (points per km², over a radius it suggests), "Line density" (kilometres of lines per km²), "Rasterize" (the features on
  pixels: 1, their heights or a column) and "Distance" (to the nearest feature, or to cells of a raster with given values) make rasters
  in the same way.
- The shape tools "Values at points", "Statistics in polygons" and "Heights from a raster" give features the values of a raster layer:
  the value at each point, numbers about the pixels in each polygon (mean, median, most common value, the share of each class and
  others), or the height of the ground on each corner, with corners along the edges so that a line follows it.

### Pages and pictures

- "Layouts" on the toolbar makes pages of paper to print, in the place of the map: maps of a view, a bookmark or an area of their own, with
  their legends, scale bars, north arrows, texts and pictures. Each is drawn on the page as it will print. "Add:" and a drag on the page
  puts one there; it is moved and sized with the mouse, snapping to the margins and to the others (not with Alt held), or with the arrow
  keys, and its settings are beside the page. "Move the map" pans what a map shows by a drag in it. Ctrl+Z undoes. "Export" prints the page
  as a PDF file, with lines and text sharp at any size and maps placed on the earth, and JPEG pictures if asked, or as a PNG file, the
  same as `geotiffy print` gives; projects keep the layouts. "One page for each feature of:", in the settings of the page, makes it an
  atlas of the features of a layer that "Only where:" chooses; a map that "Follows the feature" shows that of each page, "Previous" and
  "Next" above the page turn them, and "Export" writes them all in one PDF, each in a file of its own named by its fields, or only the
  page shown. Pages show the files as they are saved, and the layers with edits that are not saved are named.
- "Decorations" in the menu "View" puts a scale bar, a north arrow, a grid with its coordinates, a title and a note over the map, each in a
  corner or the middle of an edge. Saved pictures show them, projects keep them, and `geotiffy picture` draws them.
- "Save map tiles" in the menu "File" cuts what the map shows into the small pictures that web maps and apps on phones load: rasters in
  their styles, shapes and labels, at every level of zoom that suits the map. It makes one MBTiles file, or a folder of pictures for a web
  site, and says before how many tiles there will be and about how large they are. `geotiffy tiles` does the same.

### Projects

"Save project" in the menu "File" (Ctrl+S, when nothing is being edited) keeps the layers, their order, names and styles, how live layers are worked out, the map's coordinate
system and the view, also in 3D, in one file (`map.geotiffy`), which opens in place of the map again, by "Open", a drop or a double-click (`geotiffy map.geotiffy`). Files in
the project's folder are named relative to it, so the folder can be moved or sent. A folder of tiles is kept with the names of its tiles, so files that
come later do not change the map until you choose "Reload" and save. A layer whose file is missing keeps its place and
style, and "Find the file" brings it back. The window asks before it opens files on other computers (`picture` needs
`--other-computers`), and before changes to a project are lost. "New" empties the map.

### Settings

"Settings" in the menu "File" holds what each user chooses for themselves. "Units:" there chooses what Geotiffy shows sizes in and takes
them in: metric units, or those of the United States (feet, acres, cubic yards and tons of 2000 pounds), as the region of your system has
it at first. It is for what Geotiffy works out: lengths, areas, volumes, weights, and differences of heights such as the depth of a cut
or an RMSE, on the map, in panels and in reports. A number already typed is converted. The heights that a file holds stay in the unit of
the file, and CSV tables and new files keep metres. A foot is the international one, 0.3048 m. "Theme:" there is light, dark or that of the system, and "Size:" makes all text and buttons larger or smaller, from 80% to 200%
(Ctrl and `+`, `-` or 0 do the same). "Background:" is the same as in the menu
"View". "Record how files are made" there has every file that the
window writes say how it was made: the tool, its settings, the date and the names of the files read, without their folders. It is off
unless turned on, since those names go wherever the file goes. "About this file" in the "..." menu of a layer shows what the file says
about itself, and how it was made when it says.

The window remembers its size and place, where its panels are, the folder each file dialog was last in, and the 10 files and
projects opened last ("Recent" in the menu "File", and a list on the empty map). They are kept in `%APPDATA%\geotiffy\data` on
Windows, `~/.local/share/geotiffy` on Linux and `~/Library/Application Support/geotiffy` on macOS; deleting that folder starts afresh. To carry them
along with the program, for example on a USB stick, make a folder `geotiffy-settings` beside it: everything that Geotiffy keeps
then goes there. The variable `GEOTIFFY_SETTINGS` can name any other file for them.

If the window draws badly with a graphics card, the variable `WGPU_ADAPTER_NAME` chooses another by a part of its name, such as
`Microsoft Basic Render Driver`, which draws on the processor in Windows; `WGPU_BACKEND` chooses the graphics system (`dx12`, `vulkan`, `gl`).

### The keyboard, and small screens

Menus, panels, tools and jobs work without a mouse. Pointing at a place on the map, drawing there and changing a single cell of a table need one.
Tab goes from one thing to the next, with a ring around the one that the keys go to, and Enter or the space bar presses it. A panel that is
opened by a key gets the focus, and gives it back when it is closed; Esc closes menus and pages. The menus show their keys: Ctrl+O opens
files, Ctrl+S saves the edits of a layer, or else the project, and Ctrl+Shift+S saves the project under another name.

Where the map would get too narrow, "Layers" and "Results" fold to a strip at the left edge, and a click on it opens them again.

## The command line

```
geotiffy elevation.tif                 # shows it in a window
geotiffy fields.geojson                # also the points, lines and polygons of a GeoJSON, Shapefile or DXF file
geotiffy survey.csv                    # a table (.csv, .txt) as points, after asking which columns hold the places
geotiffy site.gpkg                     # a GeoPackage, after asking which of its layers to add
geotiffy info site.gpkg                # the layers and rasters of a GeoPackage; --layer NAME describes one
geotiffy site.kmz                      # the folders of a KML or KMZ, its pictures, or the tracks of a GPX, after asking which to add
geotiffy info elevation.tif            # size, bands, coordinate system and position
geotiffy info points.geojson           # points, lines, polygons and their columns, also of a Shapefile or DXF
geotiffy info survey.csv               # a table as points: how it is read, and how many rows are no points
geotiffy select buildings.gpkg roofs.gpkg --where "kind = 'roof' and height > 6"   # the features for which it is true, counted or saved
geotiffy edit buildings.gpkg --in-place --set "height=height * 0.3048" --where "height > 0"   # values and columns of features; --add-column, --rename
geotiffy edit wells.shp --in-place --move 12.5,-3 --remove-where "depth < 2"   # move features, and remove those for which it is true
geotiffy convert tiles/ whole.tif       # a folder of tiles is one raster, for every command; info says which files do not fit
geotiffy convert ortho.tif delivery --split 5000   # and a new folder of tiles with sides of 5000 pixels
geotiffy stats elevation.tif           # lowest, highest and mean value of each band
geotiffy profile elevation.tif --line 500000,4980000,501000,4981000   # heights along a line
geotiffy sections before.tif after.tif --line 500000,4980000,501000,4981000 --every 20 --width 60 --drawing sections.dxf   # sections across a line, their cut and fill
geotiffy sample surface.tif survey.csv     # the surface at surveyed points: how far it lies from them, and what may be wrong
geotiffy heights surface.tif above-sea.tif --from ellipsoid --to EGM2008   # heights above the sea, or by the model of a country
geotiffy clearance surface.tif flight.kmz   # how close the routes of a drone mission come to the ground, and where
geotiffy sample surface.tif survey.csv --allowed 0.05 --report check.html   # and a report to send, which says whether the RMSE is within that
geotiffy compare old.tif new.tif --tolerance 0.02     # whether two files hold the same, and how far they lie apart
geotiffy validate elevation.tif        # finds damaged parts
geotiffy convert elevation.tif cloud.tif --layout cog
geotiffy convert photo.tif photo.jpg --quality 80   # or .png, .webp, .img, .asc, .gpkg, .xyz: the ending says the kind of file
geotiffy terrain slope ground.tif slope.tif --record   # the file says how it was made, and from which files; info shows it
geotiffy convert elevation.tif part.tif --polygons area.geojson --crs 3857
geotiffy edit elevation.tif new.tif --polygons lake.geojson --value 312.5   # or --no-data, --fill, --add, --smooth, --in-place, --nodata
geotiffy merge west.tif east.tif both.tif   # later files lie over earlier ones
geotiffy stack red.tif green.tif blue.tif colour.tif
geotiffy fill elevation.tif whole.tif --distance 20   # --smooth 10 evens out the seams in large gaps
geotiffy zones harvest.tif --polygons fields.geojson --name field   # mean, sum and more for each field
geotiffy zones landcover.tif --polygons parcels.gpkg --values       # the area of each class in each parcel
geotiffy volume surface.tif --polygons piles.shp --base plane       # cubic metres above the ground around each pile
geotiffy volume surface.tif --polygons piles.shp --base plane --density 1.6 --report piles.html   # and tonnes, and a report to send
geotiffy volume surface.tif --polygons piles.shp --base plane --report piles.html --units us   # the report in cubic yards and feet
geotiffy water ground.tif --at 500200,4980300   # how high water in a hollow rises before it spills over, its area and volume
geotiffy viewshed ground.tif --at 500200,4980300 --seen seen.tif   # what an eye 1.6 m above the ground there sees
geotiffy flow ground.tif --drained drained.tif --directions directions.tif   # where water runs, and how much ground drains through each pixel
geotiffy flow ground.tif --streams streams.gpkg --basins basins.tif   # the streams, with their order, and the basins they drain
geotiffy flow ground.tif --path-from 500200,4980300 --drains-to 500900,4979600 --snap 10   # where water from a place goes, and what drains to another
geotiffy calculate "A - B" surface.tif ground.tif height.tif
geotiffy index ndvi drone.tif greenness.tif           # or ndre, ndwi, savi, evi, vari, exg, gli
geotiffy reclassify height.tif classes.tif --row 0,2,1 --row 2,10,2 --others nodata
geotiffy sieve classes.tif clean.tif --smallest 10   # removes small patches
geotiffy terrain slope ground.tif slope.tif           # or aspect, hillshade, ruggedness, roughness, position, *-curvature
geotiffy around median ground.tif smooth.tif --within 5   # or mean, lowest, highest, range, spread, most-common
geotiffy ground dsm.tif ground.tif                      # the bare ground: the surface without buildings and trees
geotiffy not-ground dsm.tif mask.tif                   # marks them with 1, to correct first; then: ground dsm.tif ground.tif --not-ground mask.tif
geotiffy ground dsm.tif water.tif --keep-buildings     # takes off trees and cars only, for following water around buildings
geotiffy ponds dsm.tif ponds.gpkg       # every place where water stands after rain: how deep, how large, and what holds it there
geotiffy ponds dsm.tif water.gpkg --rain 25 --soaks 50 --picture ortho.tif   # the same after 25 mm of rain, half of which soaks into what is green
geotiffy ponds dsm.tif --report ponds.html --checked seen.gpkg --picture ortho.tif   # a report with a map, and what was seen on site at each pond
geotiffy findings site.gpkg --add --at 391500,5817500 --title "A step at the joint" --level Urgent   # what was found on a site, kept in one file
geotiffy pack site.geotiffy "To share" --report   # the project with all its files, its findings and their report in one folder; site.zip for one file
geotiffy contours ground.tif contours.dxf --interval 1   # or .geojson, .shp, .gpkg
geotiffy polygons classes.tif areas.gpkg --smallest 10   # a polygon around each patch of one value
geotiffy buffer roads.gpkg verges.gpkg --distance 5 --where "kind = 'main'"   # also dissolve, hull, centroids, simplify, densify, fix, outlines, parts
geotiffy validate fields.geojson                         # outlines that cross themselves, holes outside their polygon and the like
geotiffy merge roads.shp paths.geojson all.gpkg          # files of features into one, with a column naming where each came from
geotiffy clip roads.gpkg roads-in-town.gpkg --with town.gpkg   # also difference, intersection, symmetrical-difference, union, crossings, split
geotiffy join fields.gpkg named.gpkg --with owners.csv --on parcel --with-column id   # also join-location, count-in, nearest
geotiffy interpolate survey.gpkg surface.tif --pixel-size 0.5   # on the triangles between points and contours, or --by distance
geotiffy delaunay survey.gpkg triangles.gpkg                    # and voronoi: a polygon around each point
geotiffy heatmap wells.gpkg heat.tif --radius 500 --pixel-size 10   # points per km² around each pixel; also line-density
geotiffy rasterize fields.gpkg fields.tif --values class --like ground.tif   # features on pixels: 1, their heights or a column
geotiffy distance roads.gpkg to-roads.tif --pixel-size 5 --within 200        # or from the cells of a raster, --to-values 3
geotiffy stats-in fields.gpkg fields-with-heights.gpkg --raster ground.tif --stats mean,highest   # also values-at points, drape
geotiffy lineup june.tif may.tif june-moved.tif --unchanged roads.geojson   # moves a survey onto another of the same ground
geotiffy change may.tif june.tif --ignore-below 0.05 --areas changes.gpkg     # cut and fill since an earlier survey, and where
geotiffy change may.tif june.tif --polygons parts.geojson --name part --report change.html     # also in each part of the site, and a report to send
geotiffy colours ground.tif picture.tif               # as it looks on the map
geotiffy picture elevation.tif elevation.png
geotiffy picture survey.geotiffy survey.png           # a project: its layers in their styles
geotiffy picture survey.geotiffy ground.png --theme Ground   # as one of its map themes shows it
geotiffy picture survey.geotiffy site.png --bookmark Site     # the place of one of its bookmarks, or its camera if kept in 3D
geotiffy picture survey.geotiffy view.png --view 1   # a view as the window kept it, from above or in 3D
geotiffy picture elevation.tif print.png --scale-bar --north-arrow --grid=degrees --title "Hills"   # decorations over the map
geotiffy picture fields.geojson fields.png            # points, lines and polygons, in the style kept beside the file or --style
geotiffy picture survey.csv points.png --columns x,y  # the points of a table (.csv, .txt)
geotiffy picture elevation.tif town.png --basemap openstreetmap   # over map tiles downloaded for its area
geotiffy tiles survey.geotiffy survey.mbtiles         # map tiles of a project for a phone, in one file
geotiffy tiles ortho.tif tiles --format jpeg          # a folder of them for a web map
geotiffy print survey.geotiffy page.pdf --layout Site --dpi 300    # a layout of a project: its page of paper, as PDF or PNG
geotiffy print survey.geotiffy "{feature.name}.pdf" --layout Fields   # an atlas: a file of each feature, named after it
```

[docs/command-line.md](docs/command-line.md) describes the commands, their JSON output and the exit codes.

## Basemaps

A basemap is a layer of map tiles downloaded from a service, under the rasters, in any coordinate system. Geotiffy lists two:
OpenStreetMap, and Sentinel-2 cloudless by EOX, satellite pictures of 2025 that are free for non-commercial use only. The address
of any other service that serves tiles by level, column and row (`https://tiles.example.com/{z}/{x}/{y}.png`) can be given too.

In the window, "Add a basemap" in the "..." menu of the panel "Layers" offers them, and "Another service..." adds one by its
address. Added services are kept in the settings, with the credit and the finest level typed in. A map that holds nothing but a
basemap shows the world. On the command line, `picture --basemap` takes the word of a listed service or an address; it does not
read the services added in the window.

- A service sees which area is looked at. Nothing is downloaded unless a basemap is asked for, or a country's model for heights: the server of
  the PROJ project then learns which model. A project with a basemap connects to
  a listed service only after a yes, asked once on each computer, and to any other only after "Add this service".
- Each service asks for its credit (for OpenStreetMap, "© OpenStreetMap contributors") to be shown with its tiles. A picture carries
  it in its `Copyright` text, and `picture` and "Save picture" remind of it. The window shows it at the bottom right of the map.
- Tiles are kept on the disk while their service says they are fresh, up to 500 MB, in `%LOCALAPPDATA%\geotiffy\tiles` on Windows,
  `~/.cache/geotiffy/tiles` on Linux and `~/Library/Caches/geotiffy/tiles` on macOS, or in `cache/tiles` beside the
  settings if those are kept elsewhere. Without a network, kept tiles are still used. Deleting the folder is safe.
- A service is asked for at most two tiles at once, and left alone as long as it asks to be, as
  OpenStreetMap's tile usage policy asks.
- A key after the `?` in the address of a service is never written into a project. One that is part of the path is, so look at
  such a project before you pass it on. Error messages hold neither, and the settings hold both, as they were typed. An address cannot
  hold a user name or a password.
- When tiles are missing, the basemap's row in "Layers" says why, and "Try again" asks for them at once.

## From Python

The package `geotiffy` brings the same engine to scripts, for Python 3.11 and later: it describes, reads, writes, edits and draws files, and
has the tools of the command line. `pip install geotiffy` brings it, along with numpy. [The guide](docs/python.md) goes through all of it.

```python
import geotiffy
import numpy as np

with geotiffy.open("surface.tif") as surface, geotiffy.open("ground.tif") as ground:
    print(surface.crs, surface.bounds, surface.bands[0].unit)
    print(surface.at(13.4, 52.5, crs=4326).values)       # the values at a longitude and latitude

    heights = surface.read() - ground.read()             # numpy arrays, with NaN where there is no data
    geotiffy.write("height.tif", heights, like=surface)  # in the same place as the surface

    part = surface.read(window=(0, 0, 512, 512))         # column, row, width, height
    small = surface.read(size=(800, 600))                # samples of everything
    surface.save_picture("surface.png", 2000)            # as it looks on the map
```

Each tool makes a new file or returns numbers, with the options that the command of the same name has:

```python
with geotiffy.open("surface.tif") as surface:
    surface.convert("small.tif", crs=4326, compression="zstd")
    surface.terrain("slope", "slope.tif")
    surface.contours("lines.geojson", 5)

    print(surface.stats().mean)
    heap = [(391100, 5818900), (391200, 5818900), (391200, 5818800), (391100, 5818800)]
    print(surface.volume(base="plane", outline=heap).above)                # cubic metres
    for field in surface.zones("fields.geojson", name="field"):
        print(field.name, field.mean, field.area)
    print(surface.compare("surface-2025.tif", 0.02).same)                  # whether all heights lie within 2 cm

geotiffy.calculate("A - B", ["surface.tif", "ground.tif"], "difference.tif")
geotiffy.merge(["west.tif", "east.tif"], "both.tif")
```

Vector files open with `geotiffy.open_vector`: their features come with their shapes, which Shapely reads (`__geo_interface__`), are
selected by an expression or by location and saved as a GeoPackage, GeoJSON or Shapefile. `Vector.edit()` changes their values and
columns, with undo, and saves them into the file itself, as the window does. The shape tools are methods of `Vector` that write a new
file: `buffer`, `clip`, `join`, `nearest` and the others, and `values_at`, `stats_in` and `drape`, which take the values of a raster;
`interpolate`, `heatmap`, `line_density`, `rasterize` and `distance` make rasters, and `Raster.distance` measures to the cells of a
raster.

Edits can be undone, and the file stays as it is until they are saved. Projects are those of the window:

```python
with geotiffy.open("surface.tif") as surface, surface.edit() as edit:
    edit.set(98.5, polygons="lake.geojson")              # a level lake
    edit.fill(outline=heap, smooth=10)                   # the heap is gone, and the ground goes on
    print(edit.view().stats().mean)                      # before anything is saved
    edit.save(keep_old=True)

layers = [geotiffy.Layer("slope.tif", opacity=0.5), geotiffy.Layer("surface.tif")]
project = geotiffy.Project(layers)
project.save_picture("site.png", 2000)
project.save("site.geotiffy")
```

## Build it

You need [Rust](https://rustup.rs) 1.95 or later, a C++ compiler, CMake 3.22.1 or later, and the `sqlite3` command. On
Windows the compiler comes with the Visual Studio Build Tools (C++ workload).

```
cargo xtask fetch
cargo build --release
```

The first command downloads the source code of GDAL and PROJ, and the correction grids. The first build compiles them, which
takes several minutes. The program is then in `target/release`. `pip install ./crates/python` builds and installs the Python package.

`cargo xtask package --trial` puts it into a zip and an installer on Windows (which needs the .NET runtime 8 or later), into a
tarball on Linux, and into a disk image with `Geotiffy.app` on macOS, all in `dist`. Without `--trial` it makes the files of a release,
and refuses a program that names the folders of whoever built it; on macOS a release is also signed with a Developer ID and notarized,
as `GEOTIFFY_SIGN_IDENTITY` and `GEOTIFFY_NOTARY_PROFILE` say (or `GEOTIFFY_NOTARY_KEY`, `GEOTIFFY_NOTARY_KEY_ID` and
`GEOTIFFY_NOTARY_ISSUER` for a key of App Store Connect).

## Goals

- **One file to run.** No GDAL, Python or runtime to install first.
- **Three ways in, one engine.** Anything the app can do to a raster is also available to scripts.
- **Platforms, in order of priority:** Windows and Linux, then macOS on Apple silicon.

## Licence

Licensed under either the [Apache License 2.0](LICENSE-APACHE) or the [MIT licence](LICENSE-MIT), at your option.

The program contains the work of many others, such as GDAL and PROJ, the correction grids of the survey agencies
([NOTICES.md](NOTICES.md)), the colour ramps of Fabio Crameri, Nathaniel Smith and Stefan van der Walt, and egui. Their notices are in
[THIRD-PARTY.txt](THIRD-PARTY.txt), and inside the program: "About Geotiffy" in the menu "File", or `geotiffy licences`.
