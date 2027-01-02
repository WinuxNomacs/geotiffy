# Geotiffy in Python

The package `geotiffy` reads, writes, edits, analyses and draws GeoTIFF files. It gives and takes numpy arrays. GDAL and PROJ are inside
it, so nothing else has to be installed. It needs Python 3.11 or later.

This guide goes through what it does, with examples. `help(geotiffy)`, `help(geotiffy.Raster.convert)` and your editor describe every
option.

- [Install](#install)
- [Open and read](#open-and-read)
- [Write](#write)
- [Tools that make files](#tools-that-make-files)
- [Tools that return numbers](#tools-that-return-numbers)
- [Edit](#edit)
- [Pictures, styles and basemaps](#pictures-styles-and-basemaps)
- [Points, lines and polygons](#points-lines-and-polygons)
- [Projects](#projects)
- [Long work](#long-work)
- [Errors and warnings](#errors-and-warnings)
- [Threads, processes and other libraries](#threads-processes-and-other-libraries)

## Install

```
pip install geotiffy
```

There are packages for Windows, and for Linux with glibc 2.34 or newer (such as Ubuntu 22.04, Debian 12, Fedora 35 and RHEL 9), both for
64-bit Intel and AMD processors, and for macOS 11 or newer on Apple silicon. There is no source package:
elsewhere, [prepare the build](../README.md#build-it) and run `pip install ./crates/python` in the folder of the repository.

This brings numpy along, and only the library: the program with its window and commands is a separate file. `geotiffy.licences()` gives
the licences of Geotiffy and of everything inside the package.

## Open and read

```python
import geotiffy
import numpy as np

surface = geotiffy.open("surface.tif")
print(surface.width, surface.height, surface.crs, surface.bounds)
print(surface.bands[0].kind, surface.bands[0].unit, surface.bands[0].nodata)

heights = surface.read()                             # band 1, as rows and columns
part = surface.read(window=(0, 0, 512, 512))         # column, row, width, height
small = surface.read(size=(800, 600))                # samples of everything: quick when the file has overviews
everything = surface.read(None)                      # all bands: bands, rows, columns

pixel = surface.at(13.4, 52.5, crs=4326)             # a longitude and latitude
print(pixel.column, pixel.row, pixel.values)
```

- **Values are what the file means.** The scale and offset of a band are applied, and pixels without data are NaN, so whole numbers
  arrive as fractions. `raw=True` gives the numbers as they are stored.
- **Coordinates** are the easting and then the northing, or the longitude and then the latitude.
- **Counting:** columns and rows begin at 0, in the top left corner. Bands begin at 1, although the first one is `surface.bands[0]`.
- **Coordinate systems** are given as an EPSG code (`25833` or `"EPSG:25833"`), the `crs` of another raster or a `pyproj.CRS`.
- **Size:** more than 4 GiB at once is refused unless `limit` allows it.

A raster is closed with `surface.close()`, or at the end of `with geotiffy.open("surface.tif") as surface:`.

**A folder of tiles** that lie side by side, as large surfaces are often delivered, opens as one raster: `geotiffy.open("tiles/")`. The tiles need
the same pixels, bands and coordinate system. `surface.tiles` names them. Files that do not fit are left out, with the warning
`geotiffy.LeftOutTiles`, and `surface.left_out` gives the `path` and `reason` of each. Every tool reads such a raster, and `build_overviews` writes one
file for all tiles into their folder. It is only read: `surface.convert("whole.tif")` makes one file of it to edit.
[The guide to the command line](command-line.md#a-folder-of-tiles) says more on what fits, and on tiles that overlap.
`surface.convert("tiles", split=5000)` writes such a folder, as `merge` and `stack` with `split` do.

## Write

`write` saves an array. With `like`, the new file lies where another one does:

```python
geotiffy.write("feet.tif", heights / 0.3048, like=surface, units="ft")
geotiffy.write("part.tif", part, like=surface, window=(0, 0, 512, 512))
geotiffy.write(
    "flags.tif",
    np.zeros((100, 200), "uint8"),
    crs=25833,
    bounds=(391000, 5817000, 391200, 5817100),       # west, south, east, north
    nodata=255,
)
```

The nodata value is that of `like` when both hold the same kind of number. Otherwise it is NaN for fractions, and whole numbers have
none, so that no class or count goes missing. When fractions equal a value that was taken over, a warning says so. `nodata=` always
decides.

A file that is larger than the memory is written in parts with `create`:

```python
with geotiffy.create("doubled.tif", dtype="float32", like=surface) as new:
    for row in range(0, surface.height, 1024):
        window = (0, row, surface.width, min(1024, surface.height - row))
        new.write(surface.read(window=window) * 2, window=window)
```

A new file gets its name once all of its pixels are stored and checked. After an error or Ctrl+C nothing is left behind.

## Tools that make files

```python
surface.convert("small.tif", crs=4326, pixel_size=0.0001, compression="zstd")
surface.convert("fields.tif", polygons="fields.geojson")           # without data outside the fields
surface.convert("delivery", split=5000)                            # a folder of tiles with sides of 5000 pixels
surface.terrain("slope", "slope.tif", percent=True)
surface.contours("lines.shp", 5)
surface.reclassify("classes.tif", [(None, 100, 1), (100, 200, 2), (200, None, 3)])

geotiffy.calculate("A - B", ["surface.tif", "ground.tif"], "height.tif")
geotiffy.calculate("(nir - red) / (nir + red)", {"nir": "nir.tif", "red": "red.tif"}, "ndvi.tif")
geotiffy.index("ndvi", ["nir.tif", "red.tif"], "greenness.tif")      # the same, from the bands that say what they are
geotiffy.merge(["west.tif", "east.tif"], "both.tif")
```

| Tool | What it makes |
|---|---|
| `raster.convert` | Another coordinate system, area, pixel size, kind of number, compression or layout, in one go |
| `raster.fill` | Values where there is no data, from those around |
| `raster.terrain` | Slope, aspect, hillshade (lit from one side, or with `several_sides=True` from several), ruggedness, roughness, position, or the profile, plan or mean curvature. `over=30` fits a surface over 30 metres around each pixel, so that small bumps count for little |
| `raster.convert_heights` | The heights counted from something else, such as from the sea by the model `"EGM2008"` rather than from the `"ellipsoid"`. `from_=` says what they count from when the file does not. `geotiffy.height_models(longitude, latitude)` lists the models for a place; that of a country is downloaded once, from PROJ's server, with `download=True`. `vector.convert_heights` does it for points, lines and polygons, or for a `column` of points |
| `raster.around` | The mean, median, lowest, highest, range, spread (standard deviation) or most common value of the pixels `within` a distance in metres of each one, on the ground |
| `raster.not_ground` | A mask of what stands on the ground, such as buildings and trees, with 1 there and no data elsewhere, after Pingel's SMRF: `window` is half the width of the widest building (18 m), `slope` the steepest ground in percent (15), `threshold` how far above it is still ground in metres (0.5), `scalar` how many times its slope is added to that (1.25), and `cell` the cells it is worked out on (1 m), as in PDAL's `filters.smrf`. Something wider than twice the window counts as ground: correct the mask, then `raster.bare_ground` takes off what it marks. `kinds=True` tells buildings (2) from trees and all else (1), and marks nothing that lies below the ground |
| `raster.soft_ground` | A mask of soft ground, such as lawns, in a picture in colour: 1 where it is green, 0 where it is not. `green` is how green at least, as the index ExG (0.05). Trees are green too, and dry grass is not: correct it, then give it to `raster.ponds` as `soft` |
| `raster.bare_ground` | The surface without what stands on it: what `raster.not_ground` marks with the same settings, or what `not_ground="mask.tif"` marks. It gets the heights of the ground around, smoothed with `smoothing=`, or no data with `fill=False`. The result counts the `pixels` taken off, and those of them that are `empty` since the ground is more than 1000 pixels away. `keep_buildings=True` takes off trees and all else but buildings, for following water, and counts those as `kept` |
| `raster.contours` | Lines of equal height, as GeoJSON, a Shapefile, a GeoPackage or DXF. `index_every=5` marks every fifth as an index line, and `shortest_ring=20` leaves out the rings shorter than 20 metres, which `left_out` of the result counts |
| `raster.polygons` | A polygon around each group of pixels of one value, as GeoJSON, a Shapefile or a GeoPackage |
| `raster.line_up` | A copy moved onto another survey of the same ground, with its heights brought onto those of ground that did not change |
| `raster.change_areas` | A polygon around each patch of cut and each of fill since an earlier survey, numbered by volume, with the totals of `cut_and_fill` and the list of areas |
| `raster.reclassify` | New values in place of old ones |
| `raster.sieve` | Classes without small patches |
| `raster.colours` | The raster as it looks on the map, in red, green and blue |
| `raster.build_overviews` | Smaller copies beside the file, so that it is drawn quickly |
| `geotiffy.calculate` | A formula, worked out for every pixel of one or several files |
| `geotiffy.index` | NDVI, NDRE, NDWI, SAVI, EVI, VARI, ExG or GLI, from the bands that play their parts |
| `geotiffy.merge` | One raster of several that lie beside each other |
| `geotiffy.stack` | The bands of several files in one |

`geotiffy.index` finds each band by what its file says it shows (as `Band.role`, `Band.wavelength` or its name), or by the
name of a file of one band, as here; `bands={"nir": 4}` says it where they do not, and `reflectance=0.0001` turns values into
reflectance for SAVI and EVI. `geotiffy.index_formula` gives the formula instead, for `live_formula` and `Layer(formula=...)`.
[The command `index`](command-line.md#index) describes the indices, and how the bands are found.

Most of them take the options of `convert` too, so `surface.terrain("slope", "slope.tif", pixel_size=2)` needs one step, and
`like=` gives a result the pixels of another raster, or of the file at a path: its coordinate system, pixel size and place.
`geotiffy.Changes` lists them. An existing file is replaced only with `overwrite=True`. [The commands](command-line.md) have the same
tools, and describe them, and [the formulas](command-line.md#calculate), in more detail.

`record=True` has the new file say how it was made: the tool, its settings in words, the date and the names of the files read, without
their folders, each with its own record. `raster.made_by` reads it as a `geotiffy.MadeBy`, or `None` when the file does not say: its
`tool`, `date`, `settings` (a dictionary of texts, for people to read) and `read`, the files with their own `made_by`. Every tool that writes
a raster takes it, and so do the files of `water`, `viewshed` and `flow`, and `save` and `save_as` of an edit. A file written without it
does not carry the record of the file it was made from. [The command `info`](command-line.md#how-a-file-was-made) shows it.

## Live rasters

A live raster is worked out as it is read, and has no file. It reads its sources as they are on the disk, or with the edits that a
view of them shows:

```python
slope = geotiffy.live_terrain("slope", surface)
steep = geotiffy.live_formula("A > 30", [slope])                    # 1 where the ground is steeper than 30 degrees
print(steep.read(size=(300, 375)).mean())                           # on larger pixels, where slopes look gentler
steep.convert("steep.tif")                                          # what it shows, as a file
steep.close()
slope.close()
```

- `live_formula` takes a formula and its sources as `calculate` does, `live_terrain` what `raster.terrain` does, and `live_around` what
  `raster.around` does, without the file. A live raster can read another one, and every tool that reads a raster takes one.
- Its pixels are those of the first raster that it uses. Read at a smaller size, terrain is worked out on larger pixels: `over` a distance, it
  looks the same until the pixels are larger than the distance, and so does a statistic around each pixel. Shades keep their fractions, which a file of them rounds.
- It keeps the files of its sources open until it is closed, as `geotiffy.open` does, and on Windows a file that is open cannot be
  replaced by saving edits to it. One that reads `edit.view()` is closed with the view, when the edits are saved or given up.
- It has no file to edit, to give overviews or to send to another process: `convert` writes one.

## Tools that return numbers

```python
stats = surface.stats()
print(stats.lowest, stats.mean, stats.highest, stats.standard_deviation)

heap = [(391100, 5818900), (391200, 5818900), (391200, 5818800), (391100, 5818800)]
print(surface.volume(base="plane", outline=heap).above)             # cubic metres above a plane through its edge
print(surface.volume(base="plane", outline=heap, density=1.6).above_tonnes)   # at 1.6 tonnes for each cubic metre
print(surface.volume(against="ground.tif").net)

for field in surface.zones("fields.geojson", name="field"):
    print(field.name, field.mean, field.area)

found = surface.compare("surface-2025.tif", 0.02)                   # heights within 2 cm are the same
if not found.same and found.bands:
    print(found.bands[0].different, found.bands[0].largest)

along = surface.profile([(391000, 5818000), (394000, 5818500)])     # along.distances and along.values
check = surface.sample("survey.csv")                                 # the surface at surveyed points, and how far off it lies
print(check.names, check.differences, check.summary.rmse)
for hint in check.hints:
    print(hint.text)                                                 # here: the surface has heights above the ellipsoid
flight = surface.clearance("flight.kmz", heights_from="ellipsoid")  # a drone mission over it; the surface counts from the ellipsoid
print(flight.routes[0].clearance, flight.routes[0].place)           # how close a route comes to the ground, and where
pond = surface.water((392500, 5818000))                              # the hollow that water from there runs down to, filled
print(pond.spill_height, pond.outlet, pond.area, pond.volume)       # up to where it spills over
visible = surface.viewshed((392500, 5818000), eye_height=10, as_far_as=500, seen="seen.tif")
print(visible.seen_area, visible.unseen_area)                       # what an eye 10 m up sees within 500 m
sight = surface.line_of_sight([(391000, 5818000), (392500, 5818000)], target_height=5)
print(sight.seen, sight.hidden)                                     # where the ground hides the top of a thing 5 m high
flowed = surface.flow(drained="drained.tif", directions="directions.tif")
print(flowed.largest_drained, flowed.raised)                        # the most ground that drains through one pixel
streams = surface.flow(streams="streams.gpkg", basins="basins.tif")
print(streams.stream_lines, streams.basin_count)                    # streams that drain about 1000 pixels, and their basins
field = surface.flow_field()                                         # the flow, kept to ask about places
way = field.downhill((392500, 5818000), path="path.gpkg")
print(way.length, way.drop, way.outlet, way.hollows[:1])             # how far water runs from there, and where it first gathers
shed = field.drains_to((392600, 5818100), snap=10, watershed="watershed.gpkg")
print(shed.area, shed.moved)                                         # the land that drains to the stream nearby
```

| Tool | What it returns |
|---|---|
| `raster.stats` | The lowest, highest and mean value, and their spread |
| `raster.histogram` | How many pixels have values in each of some steps |
| `raster.count_values` | Every value, with its pixels and their area |
| `raster.profile` | The values along a line |
| `raster.sample` | The values at points, from a file of points, a table or `(x, y)` pairs, each taken between the four nearest pixels (from the nearest one for whole numbers). With heights in the points, `(x, y, height)` or a column of them, how far the surface lies from them: the `differences` (the surface less the point), a `summary` with the mean, the standard deviation, the RMSE and the largest, and `hints` at what may be wrong: a shift, perhaps by the height of the geoid, feet against metres, a tilt, or points in another coordinate system. Points whose file names no coordinate system are taken to be in the raster's, or in `crs`. `report=` writes a report of the check into an HTML file, and with `allowed=`, the largest RMSE allowed, whether it is met. `units="us"` has the report show feet instead of metres |
| `raster.zones` | The same as `stats`, and more, for each polygon or each class of another raster. With `values=True`, for a band of whole numbers such as classes, each zone's `values`: how many pixels each value has in it, their `area`, and the `percent` of the zone they cover |
| `raster.volume`, `raster.volumes` | What lies above and below a base, for one outline or for each polygon of a file. `density=` adds `above_tonnes`, `below_tonnes` and `net_tonnes`. `report=` writes a report of the piles into one HTML file that loads nothing from elsewhere: every base side by side (the plane, lowest and mean of the rim, and the one asked for), the tonnes, and for each of the first 50 piles a picture and a section along its longest axis. `units="us"` has the report show feet, cubic yards and tons of 2000 pounds |
| `raster.between` | The area between two heights, what lies above the lower one and what is missing below the upper one |
| `raster.water` | The water that a hollow holds: where and at what height it spills over (`outlet` says over a pass, off the edge or into no data), the area, the volume and the depth under the water, as high as `level` asks, and the area and the volume under each level in `curve`. `depths=` writes the depth as a file. It is not a flood: no rain, no flow, no time |
| `raster.viewshed` | What an eye `eye_height` above a place sees, as far as `as_far_as` asks: the area seen and that not seen, of the ground itself or of what stands `target_height` high. `seen=` writes 1 where it is seen and 0 where not, and `heights_needed=` how high a thing must be to be seen. It follows the curvature of the earth |
| `raster.line_of_sight` | The line from an eye above the first corner of a line to the top of what stands above the last: the `profile`, the height of the `line` along it, whether it is `seen`, and where the ground hides it |
| `raster.ponds` | Every place where water stands after rain on the surface of a drone survey, as if each hollow were full, with trees taken off and buildings kept: each has its `depth`, `area`, `volume`, what `drains` into it, whether it is on the `ground`, against a `building` or on a `roof` (`place`), how much of it the survey has not seen (`unseen`), and whether a `step` or a `rise` holds it (`held_by`). `kinds=` takes a corrected file of `not_ground(kinds=True)`, `as_is=True` takes nothing off, and `drains=` are places where water leaves. A path as the first argument writes a polygon around each. `rain=25` lets 25 mm of rain fall in place of filling each hollow: `after_rain` of each pond says what stands in it then, and `rain` of the result what soaked in and what left. `soaks=50` is how much of it soaks into soft ground, in percent, which is where a `picture=` is green or `soft=` has marks. `checked=` takes a layer of ponds that says what was seen on site, in its columns `state`, `measured`, `on_path` and `note` (`checked_layer=` names the layer of a file with several): `seen` of each pond is what it says at that place, and `not_found` of the result counts the places that lie in no pond. `report=` writes a report into one HTML file, with a map over the `picture=`, a table for each group and the places for ice, and `units="us"` has it show inches and feet. It is a look at the shape of the ground, and no study of its drainage |
| `raster.flow` | Where water runs over the whole raster, of any size: `filled=` writes the heights with their hollows filled, `directions=` the direction of flow from each pixel (1 to the east, 2 to the south-east, and so on clockwise to 128 to the north-east, 0 where water leaves the raster), `drained=` the area that drains through each pixel, its own included, `streams=` the streams that drain at least `stream_area` hectares, as lines with their order (Strahler), `basins=` the basin of each pixel, numbered from 1, and `basin_outlines=` a polygon around each. It says how many pixels the filling `raised`, by how much at most (`deepest`), the `largest_drained`, how many `stream_lines`, basins (`basin_count`) and polygons (`outline_count`) there are, and the `highest_order` of a stream |
| `raster.flow_field` | The flow of the whole raster, kept to ask about places, in memory up to 128 MB and the rest in temporary files. `field.downhill(place)` follows the water from there to where it leaves the raster: the `line` from pixel to pixel, its `length` and `drop`, the `outlet` and the `hollows` at least `least_depth` deep on the way, where water gathers first; `path=` writes the line. `field.drains_to(place)` finds the land that drains there, its `area` and `pixels`, after moving the place by up to `snap` pixels onto the one that most drains to; `watershed=` writes a polygon around it |
| `raster.compare` | Whether another file holds the same, and by how much the values differ. Ask for its `same` |
| `raster.find_shift` | How far it lies from another survey of the same ground: `east`, `north` and `unit`, and `across` and `down` in pixels |
| `geotiffy.sections` | Sections across a line, as for a road, a channel or a bank: `geotiffy.sections(["may.tif", "june.tif"], line, every=20, width=60)`, each square to the line on the ground, with the `offsets` of its places to the right of the line and a row of `values` for each surface. With two surfaces, the `cut_area` and `fill_area` of each section, the volumes `cut_to_next` and `fill_to_next` by average end areas, and in `volumes` their totals beside `grid_cut` and `grid_fill`, from every pixel in the strip, as a check. `drawing=` writes the sections into a DXF file, flat and at true scale, one under the other; `crossing` names the sections that cross where the line bends sharply |
| `raster.cut_and_fill` | How much was taken away and added since an earlier survey, on how much ground, and how much changed by less than `ignore_below`. With `polygons=`, `within` holds the change inside each polygon of a file. `report=` writes a report into an HTML file, with a picture of the change, and with `units="us"` in feet, acres and cubic yards. Check `find_shift` first: shifted surveys show slopes as cut and fill |
| `raster.validate` | The damaged blocks of a file |

Areas and volumes are in square and cubic metres on the ground, also when the file is in degrees. `in_metres` is `False` in a
result when the file does not say enough for that.

Polygons, for `zones`, `volumes`, `convert` and `edit`, come from a GeoJSON file, a Shapefile, a GeoPackage, KML or KMZ, or from a
layer of one that `geotiffy.open_vector` read, such as `surface.zones(geotiffy.open_vector("site.gpkg", layer="fields"))`. A file with
several layers needs `open_vector` with the name of one. Points and lines beside the polygons are left out, with the warning
`geotiffy.LeftOutFeatures`. Without `name=`, polygons are called by the number of their feature in the file, which counts the ones left
out too.

## Edit

`raster.edit()` starts edits that can be undone. The file stays as it is until `save`:

```python
with surface.edit() as edit:
    edit.set(98.5, polygons="lake.geojson")                          # a level lake
    edit.set(None, area=(391000, 5817000, 391100, 5817100))          # no data here
    edit.fill(outline=heap, smooth=10)                               # the heap is gone, and the ground goes on
    edit.add(0.25, everywhere=True)
    edit.undo()

    view = edit.view()                                               # a raster with the edits so far
    print(view.stats().mean, view.at(391150, 5818850).values)
    edit.save(keep_old=True)                                         # the old file is surface.old.tif
```

**Which pixels** is said in one of these ways:

| | |
|---|---|
| `polygons="lake.geojson"` | Those inside the polygons of a file, or of a layer that `open_vector` read |
| `outline=[(x, y), ...]` | Those inside these corners |
| `area=(west, south, east, north)` | Those that touch a rectangle |
| `line=[(x, y), ...], brush=5` | Those at most 5 pixels from a line, or from one point |
| `pixel=(column, row)` | One |
| `marked_by="mask.tif"` | Those where the first band of another raster file has data other than 0, such as the mask of `raster.not_ground` |
| `everywhere=True` | All |

`crs` is the coordinate system of the corners, when it is not that of the file. `bands` limits an edit to some bands.

**What they get** is said by `set`, `add`, `multiply`, `fill` (values from the data around, so that an object is gone), `smooth`,
`smooth_keeping_edges` (noise goes and the edges of roofs, walls and kerbs stay sharp: `smooth_keeping_edges(15, rounds=10,
everywhere=True)` keeps those where the surface turns by more than 15 degrees, and `at_most` limits how much a height may change) and
`level` (heights from the ground beside the pixels, for a building on a slope: `level(outline=house)` takes the plane closest to it,
and `level("lowest", outline=house)` its lowest pixel) and `copy_from` (what another file holds where the pixels lie, in their unit:
`copy_from("survey.tif", outline=patch, meet_edge=True)` raises or lowers it to meet the heights around the patch, and `shifted` says by
how much) and `fill_spikes` (pixels that stand out from those around them, such as birds or a crane: `fill_spikes(within=5, by=2,
everywhere=True)` fills those more than 2 above or below the median within 5 m, and `find_spikes` with the same arguments says which
they are, as columns and rows, without changing them). Each returns how many pixels it changed, and what it could not do.

`edit.describe` changes what the file says about itself:

```python
with surface.edit() as edit:
    edit.describe(units="m", names=["height"], metadata={"survey": "spring"})
    edit.save()
```

- `save` writes the new file beside the old one, checks it, and replaces the old one in one step. Edits can be undone after it, and saved
  again. `save_as("fixed.tif")` writes another file instead. With `record=True` the file says which edits were made since it was last
  saved; without it, a record that the file had is taken out.
- Edits that are not saved at the end of `with` are given up, with the warning `geotiffy.UnsavedEdits`.
- A view stays as it is when more edits follow. Every tool takes it, such as `geotiffy.calculate("A - B", [view, "ground.tif"], ...)`. It is closed
  when the edits are saved or given up.
- On Windows a file cannot be replaced while another program, or another `geotiffy.open`, has it open.

## Pictures, styles and basemaps

`picture` draws a raster as the window shows it, into an array with red, green, blue and opacity. `save_picture` writes a PNG file:

```python
picture = surface.picture(1000)                                      # the longer side, in pixels
surface.save_picture("surface.png", 2000)
surface.save_picture("detail.png", (800, 800), area=(391000, 5818000, 392000, 5819000))
```

**Styles.** A raster has the style that the window saved beside it, or else a first look that suits its data. `style` returns it as a
dictionary, to be changed and used:

```python
style = surface.style()
style["show"]["ramp"]["colours"] = "viridis"
style["show"]["ramp"]["band"] |= {"range": "typed", "low": 90, "high": 250}
surface.save_picture("viridis.png", 2000, style=style)
```

A style can also be the name of a file that the window saved. Written as JSON to `surface.tif.style.json`, a style becomes the one that
the raster opens with, in the window too.

A style of one band can have contour lines over its colours:

```python
style = surface.style()
style["contours"] = {"every": 5, "colour": "#5a3c28", "width": 1, "labels": True}
surface.save_picture("contours.png", 2000, style=style)
```

- `every` is the difference between two lines, in the units of the band. Without it, the lines follow the zoom: 1, 2 or 5 times a power of
  ten, about 32 pixels apart where the band rises evenly. Lines that would lie closer together than 2 pixels are not drawn.
- `colour` is that of the lines and their labels, and `width` theirs in pixels, from 0.25 to 10. Every fifth line, at a multiple of five
  differences, is twice as wide, and with `labels` it carries its value where there is room.
- `"alone": True` draws the lines without the colours under them. `colours` leaves the lines out.

**Map tiles**, for web maps and phones, are made of a raster, a file of shapes or a [project](#projects), with their styles and labels:

```python
made = surface.save_tiles("surface.mbtiles")                         # one file, for a phone or QGIS
print(made.count, "tiles at the levels", list(made.levels))
surface.save_tiles("tiles", levels=(12, 15), format="jpeg", quality=80)   # a folder, with tiles/15/17604/10750.jpg
```

- `levels` are the coarsest and the finest, or a single one. Without it they suit the raster: from the level at which it fits in a tile to the
  one that shows its pixels as they are.
- `format` is `"png"`, `"jpeg"` or `"webp"`, and `tile_size=512` makes tiles for screens with small pixels.
- The `MapTiles` that comes back has the tiles of each level (`levels`), their `bounds` in degrees and the `size` in bytes.
- `overwrite=True` replaces a file. A folder that holds anything is never replaced.

**Basemaps** are map tiles under the raster. They are downloaded when you ask for them, and only then:

```python
surface.save_picture("map.png", 2000, basemap="openstreetmap")

town = geotiffy.Basemap("Town map", "https://tiles.example.com/{z}/{x}/{y}.png", credit="Example town")
surface.save_picture("town.png", 2000, basemap=town)

for basemap in geotiffy.basemaps():
    print(basemap.key, basemap.credit, basemap.terms)
```

Show the credit of a service wherever you show a picture with its tiles, and keep to its terms. Downloaded tiles are kept on the disk for
as long as the service allows, in the same place as those of the window.

## Points, lines and polygons

`open_vector` reads a GeoJSON, Shapefile, DXF, KML, KMZ or GPX file whole and says what it holds. It knows the file by the ending of its name.
`picture` and `save_picture` draw all of it, with a margin of a few pixels for the points and outlines at its edge:

```python
fields = geotiffy.open_vector("fields.geojson")
print(fields.format, fields.feature_count, fields.crs, fields.bounds)
print([(column.name, column.kind) for column in fields.columns])
fields.save_picture("fields.png", 1000, style=geotiffy.VectorStyle("#0082c8", line_width=3, fill=0.5))
```

- A `VectorStyle` is one colour, as `#rrggbb`, the width of lines and outlines and the size of points in pixels, how much of what
  lies below a polygon its fill hides, from 0 to 1, and the `shape` of points: "circle", "square", "triangle", "diamond" or "cross".
- The file is read again for each picture, as it is on the disk then. One that would take more than 1 GB of memory is an error.
- On a map with rasters, such a file is a layer of a project, as below.

A GeoPackage (`.gpkg`) holds several layers, each with a name. `layers` lists them without reading them, and `open_vector` and
`Layer` take the name of one:

```python
for layer in geotiffy.layers("site.gpkg"):
    print(layer.name, layer.shapes, layer.feature_count, layer.crs)
roads = geotiffy.open_vector("site.gpkg", layer="roads")
both = geotiffy.Project([geotiffy.Layer("site.gpkg", layer="roads"), geotiffy.Layer("site.gpkg", layer="fields")])
```

- A GeoPackage with a single layer needs no name. With several and no name, the error lists them.
- Tables of a GeoPackage that have no shapes are not listed.
- The style of a layer is kept beside the file under the name of the layer (`site.gpkg.roads.style.json`), also when the file has
  only that one.
- Only `edit`, below, writes into a GeoPackage, and nothing is written beside it. While another program has not finished writing its
  changes to it, it is refused.

A GeoPackage holds rasters too, each with a name. `rasters` lists them without reading their pixels, and `open` and `Layer` take
the name of one:

```python
for raster in geotiffy.rasters("site.gpkg"):
    print(raster.name, raster.width, raster.height, raster.band_count)
photo = geotiffy.open("site.gpkg", layer="photo")
photo.convert("photo.tif")
```

- A GeoPackage with a single raster needs no name. With several and no name, the error lists them. `photo.layer` is the name,
  and `None` for a raster of any other file.
- Such a raster is a source as any other, for every tool and for a `Layer` of a project. It is only read: `edit` and
  `build_overviews` refuse it, so convert it to a GeoTIFF file first.
- Its style is kept beside the file under its name (`site.gpkg.photo.style.json`).
- Its tiles are PNG, JPEG, WebP or TIFF pictures.

KML, KMZ and GPX files have layers too, and `layers`, `open_vector`, `rasters`, `open` and `Layer` take them as they take a
GeoPackage: `geotiffy.open_vector("site.kmz", layer="Survey - Wells")`, `geotiffy.open("site.kmz", layer="Photo")`.

- Each folder of a KML or KMZ that holds places is a layer, named after its folders from the top (`Survey - Wells`); a GPX has the
  layers `waypoints`, `routes`, `tracks` and `track_points`. The columns are the name, description and times of a place and its
  `ExtendedData`, and its heights count where the file says `absolute` (those `relativeToGround` stand on the ground in the 3D view
  of the window).
- A layer of a KML draws each place in the colours and widths that the file's styles give it, unless another style is given:
  `colour_by={"from_file": True}` asks for that look, and `styled_count` says how many places have one.
- A mission of a DJI drone (a KMZ of DJI Pilot 2 or FlightHub 2) has the layers `Routes`, `Waypoints`, `Survey area` and `Takeoff point`. The
  column `height from` says what its heights count from, and `assumes` whether they take the planned takeoff point for the real one; [the guide to the command line](command-line.md#info) has all columns. It is
  only read.
- Nothing is ever fetched: `link_count` counts the links to other files and addresses, which are not followed.
- The pictures that a KML or KMZ lays on the ground are its rasters: PNG, JPEG or TIFF files inside the KMZ or beside the KML,
  placed and turned as the file says, in WGS 84. They are only read, as the rasters of a GeoPackage are. One at a web address, or
  outside the file, is listed, and opening it is an error that says why.

`colour_by` gives each feature a colour of its own, by a column or by its height, as the panel "Style" of the window does:

```python
ramp = geotiffy.VectorStyle(colour_by={"column": "yield", "ramp": "viridis", "range": [0, 10]})
classes = geotiffy.VectorStyle(colour_by={"ramp": "batlow", "classes": {"split": "typed", "limits": [100, 200]}})   # by height
crops = geotiffy.VectorStyle(colour_by={
    "column": "crop",
    "values": [{"value": "wheat", "colour": "#ffe119"}, {"value": "rye", "colour": "#f58231"}],
    "others": "#808080",
})
```

A feature without a value has the colour of the style, and `"reversed": True` turns a ramp around. `colour_by={"from_file": True}`
gives each feature of a KML the look that its file gives it.

`label` writes at each feature what a column holds for it, or its height:

```python
named = geotiffy.VectorStyle(label={"column": "name"})
heights = geotiffy.VectorStyle(label={"size": 18, "colour": "#0000c8"})   # without a column, the heights
```

The text is beside a point, inside a polygon and along a line, 13 pixels high and black unless `size` (6 to 100) and `colour` say
otherwise, with a thin edge that it is read against. A label that would lie over another is left out, so a larger picture shows
more of them. The font is built in and has Latin, Greek and Cyrillic letters; any other letter is drawn as a small box.

`in_3d` says where the 3D view of the window draws the features. Without it, those with a height at every corner are drawn at them, and
the others lie on the ground:

```python
flat = geotiffy.VectorStyle(in_3d={"on_ground": True})
houses = geotiffy.VectorStyle(in_3d={"raised_by_column": "height"})   # or {"raised_by": 25}, the same for all
```

Raised polygons stand on the lowest ground under their corners, with walls and a roof, as high as the number says in the units of the
heights. Pictures drawn here are flat, and draw all features.

The window keeps the style of such a
file beside it, as `fields.geojson.style.json`. A picture or a layer without a style takes that one, and `fields.kept_style()` gives it,
or `None`. `VectorStyle.load("blue.style.json")` reads such a file, and `style.save("fields.geojson.style.json")` writes one.

`at` tells which features lie at a place in the coordinates of the file, the one drawn on top first: those with a polygon around it, and
those with a point or a line within `reach`, in the same units. The first call reads the file again and keeps its features in memory for
the later ones.

```python
for feature in fields.at(393250.0, 5817250.0, reach=2):
    print(feature.index, feature.shapes, feature.values, feature.heights)
```

`features` gives all of them, or those for which an expression over the columns is true, each with its shapes as GeoJSON has
them (`feature.geometry`). `select` gives only their numbers, and `save` writes them into a new GeoPackage, GeoJSON or Shapefile and
opens it:

```python
south = fields.features("field = 'south' and $area > 1000")
print(south[0].geometry["type"], south[0].values)
large = fields.save("large.gpkg", where="$area > 1000")
```

- An expression is what the command `select` takes ([the command line](command-line.md#expressions) lists all it can hold):
  columns by their names, texts in single quotes, `and`, `or`, `like`, `in`, `is null`, and `$area`, `$length`, `$x` and `$y` for the
  shapes. A mistake in it is a `ValueError` that names the character where it is.
- `save(path, where=..., rows=[...], layer=..., overwrite=True)` writes every kind of shape, every column and the heights, reads the new
  file back and compares it before it takes its name. What the new file does not keep is a `geotiffy.NotKept` warning, such as the
  names that a Shapefile cuts short; what it cannot hold at all, as a Shapefile with points and polygons together, is a
  `geotiffy.Error`.
- A feature and a vector have `__geo_interface__`, so `shapely.geometry.shape(feature)` takes a feature (tried with Shapely 2.2.0),
  and GeoPandas' `GeoDataFrame.from_features(vector)` should take a vector (not tried).

The shape tools make new features from these, into a new GeoPackage, GeoJSON or Shapefile as `save` writes one, and return a
`geotiffy.MadeShapes`: the new file opened (`vector`), how many features it holds (`made`), and how many gave no shape (`left_out`):

```python
verges = fields.buffer("verges.gpkg", 5, ends="flat")
print(verges.made, verges.left_out, verges.vector.with_polygons)
farms = fields.dissolve("farms.gpkg", by=["field"])
print(fields.check_shapes())
```

- `buffer(path, distance, ends=..., corners=..., dissolve=...)`, `dissolve(path, by=[...])`, `hull(path, concave=..., each=...,
  by=[...])`, `centroids(path, inside=...)`, `simplify(path, tolerance)`, `densify(path, longest)`, `fix(path)`, `outlines(path)`,
  `lines_to_polygons(path)`, `parts(path)` and `reproject(path, crs)` do what the [commands of the same names](command-line.md#shape-tools)
  do, and each takes `where`, `rows`, `layer`, `overwrite` and `progress` as `save` does. A distance is in metres for a layer in
  longitudes and latitudes, and otherwise in the units of its coordinate system: that of `crs` for a table of points.
- `simplify` keeps the borders that polygons share, so no gap or overlap opens between them.
- `check_shapes(where=..., rows=[...])` lists what breaks the rules of simple features, each a `geotiffy.ShapeProblem` with its
  `feature`, counted from 0, and `problem`, such as "polygon 1: the outline crosses itself". `fix` mends what it can, and its
  `problems` say what it could not.
- `merge(others, path)` makes one layer of this one and others, in the coordinate system of this one, with a column "layer" that names
  where each feature came from, and returns it opened.

Other tools work on these features with those of another layer, given as a `Vector`, which may be this one. Each takes `other_where`
and `other_rows` for the other's features, as `where` and `rows` are for these:

```python
lake = geotiffy.open_vector("lake.geojson")
by_the_lake = fields.clip("fields-by-the-lake.gpkg", lake)
print(by_the_lake.made, by_the_lake.left_out)
print(fields.select_by_location(lake, ["within"]))
```

- `clip(path, other)`, `difference`, `intersection`, `symmetrical_difference`, `union`, `split(path, other)`,
  `crossings(path, other=None)`, `join(path, other, on, other_column=..., matches="each"|"first"|"summaries", only_matched=...)`,
  `join_location(path, other, tests=[...], matches="each"|"most"|"summaries", only_matched=...)`,
  `count_in(path, other, weight=..., lengths=...)` and `nearest(path, other, count=..., within=..., only_matched=...)` do what the
  [commands of the same names](command-line.md#tools-that-take-two-files) do, and `lines_to_polygons(path, enclosed=True)` what
  `polygons --enclosed` does. A result with the values of both layers has the columns of this one, then those of the other, a name this
  one has already getting `_2`.
- `join` also takes the path of a plain table as `other`: a CSV or TXT file, whose columns are all values, or a table of a GeoPackage
  without shapes, named by `other_layer`.
- `select_by_location(other, tests=[...], where=..., rows=[...])` gives the numbers of the features that pass one of the tests, as
  `select` does: "intersects" (the default), "touches", "within", "contains", "crosses", "overlaps", "equals" or "apart".
- The other layer is taken into the coordinate system of this one. One without a coordinate system beside one with is a
  `geotiffy.Error`: give a table of points one with `open_points(..., crs=...)`.

`open_points` reads a table of text (`.csv`, `.txt`) as points, one for each row, with the other columns as the columns of the points.
The result is the same kind of object, so it is drawn and asked in the same way:

```python
points = geotiffy.open_points("survey.csv", columns=("x", "y", "z"), crs=25833)
print(points.feature_count, points.left_out, points.separator, points.decimal, points.place_columns)
points.save_picture("points.png", 500, style=geotiffy.VectorStyle("#e6194b", point_size=8))
```

- What stands between the fields (`separator`: "comma", "semicolon", "tab" or "spaces"), what stands before the decimals (`decimal`:
  "point" or "comma") and whether the first row is a `header` are guessed from the table, unless you give them. The result says how
  the table was read.
- `columns` are those of easting and northing, and of the height if there is one, each by its name in the header or by its number,
  counted from 1. Without them the header has to name them (`x`, `easting`, `lon`, `y`, `northing`, `lat`, `z`, `elevation` and the
  like). A table that does not say is an error that lists its columns.
- Coordinates are plain numbers. A row without them is no point: `left_out` counts such rows, and `first_left_out` is the line of the
  first. A table without any point is an error.
- A table never names a coordinate system: `crs` says what its numbers are in, which a picture with a basemap needs.
- In a project it is a layer with the same options: `geotiffy.Layer("survey.csv", columns=("x", "y"), crs=25833)`. The project file
  keeps how the table is read, with the names of the header, so that the layer still finds its columns when the table gets more.

Points, and the corners of lines and polygons, make triangles, polygons and rasters. `delaunay(path)` and `voronoi(path, margin=10)`
make what the [commands of the same names](command-line.md#delaunay) make, as the shape tools do, and count in `merged` the corners
at the place of another feature's, which became one with it. `interpolate(path, ...)` makes a GeoTIFF of the values between them, as
the command [interpolate](command-line.md#interpolate) does, and returns a `geotiffy.Interpolated`: the raster opened, how many
`points` it was made from, and how many corners were `merged`, had no value (`without_value`) or lay `outside` the coordinate system
of the result:

```python
between = points.interpolate("survey.tif", pixel_size=10)
print(between.points, between.raster.width, between.raster.height)
near = points.interpolate("near.tif", by="distance", within=500, like=between.raster)
```

- `by="triangles"` (the default), on the triangles that `delaunay` makes, or `by="distance"`, from the nearest `points` (12 unless
  told), each counting by 1 over its distance to `power` (2 unless told), only those `within` a distance if it is given. Distances are
  in metres for pixels in longitudes and latitudes.
- `values` names a column of numbers that holds the values, instead of the heights.
- The pixels and how they are stored are a `geotiffy.Grid`: `pixel_size` or `like`, and `crs`, `area` or `polygons`, `compression`,
  `layout`, `overwrite`, `record` and `progress` as for `convert`. The pixels cover the points, or the area, rounded out to whole
  pixels.

`heatmap`, `line_density`, `rasterize` and `distance` make the rasters of the [commands of the same names](command-line.md#heatmap),
on the pixels of a `geotiffy.Grid` as `interpolate` does, and return the raster opened with what counted: `geotiffy.Density` (`used`,
`without_value`, `outside`), `geotiffy.Rasterized` (`rasterized`, `without_value`, `outside`) and `geotiffy.Distances` (`measured`).
`Raster.distance` measures to the cells of a band instead, on its own pixels:

```python
heat = points.heatmap("heat.tif", radius=1000, pixel_size=50)
to_points = points.distance("to-points.tif", within=1500, like=heat.raster)
counted = points.rasterize("counted.tif", overlap="sum", like=heat.raster)
to_class = geotiffy.open("classes.tif").distance("to-class-3.tif", to_values=[3])
print(heat.used, to_points.measured, counted.rasterized, to_class.measured > 0)
```

- `heatmap(path, radius=..., weight=None)`: points per square kilometre, the quartic kernel within `radius`, each point counting by
  the column `weight` if it is named. `suggested_radius()` gives a radius from how the points spread. `line_density` takes lines,
  in kilometres per square kilometre.
- `rasterize(path, values=None, heights=False, overlap="last", all_touched=False, elsewhere=None)`: 1, the column `values`, or the
  heights, on the pixels each feature covers; where several do, the `"last"`, `"sum"`, `"lowest"` or `"highest"`.
- `distance(path, within=None)`: to the edges and points of the features, 0 inside polygons. `Raster.distance(path,
  to_values=None, within=None, band=1)` takes the options of storing of `line_up`. Distances are in metres for pixels in longitudes and
  latitudes.

`values_at`, `stats_in` and `drape` give the features the values of a raster, a `geotiffy.Raster` or its path, as the
[commands of the same names](command-line.md#tools-that-take-a-raster) do, into a new file as the shape tools write one, and
return it opened with what counted: `geotiffy.PointsValued` (`without_value`, `several`), `geotiffy.PolygonsSummed`
(`without_value`, `too_small`) and `geotiffy.Draped` (`kept`, `between`), each with `vector` and `made`:

```python
summed = fields.stats_in("fields-with-heights.gpkg", "surface.tif", stats=["mean", "highest"], prefix="height")
valued = points.values_at("points-with-surface.gpkg", "surface.tif", name="surface")
draped = points.drape("points-over-surface.gpkg", "surface.tif", above=2)
print(summed.vector.features()[0].values["height_mean"], valued.without_value, draped.kept)
```

- `values_at(path, raster, band=1, nearest=False, name=None)`: the value at each point, between the four nearest pixels, or with
  `nearest` of the one it lies on, in a column `name`, or named by the raster's file. Several bands give a column each, the name
  followed by `_1`, `_2` and so on.
- `stats_in(path, raster, stats=("pixels", "mean", "lowest", "highest"), prefix=None, band=1)`: of the pixels whose middle lies in
  each polygon, a column each: `"pixels"`, `"sum"`, `"mean"`, `"median"`, `"lowest"`, `"highest"`, `"range"`, `"spread"`, and for
  classes `"most-common"` and `"shares"`, a column for each value with the percent of the area it covers.
- `drape(path, raster, above=0, along_edges=False, nearest=False, band=1)`: the height of the raster on each corner, plus `above`;
  `along_edges` puts corners a pixel apart along the edges first, so that lines follow the ground.

`edit` changes the values, the columns and the shapes of the features, step by step, with undo, and `save` writes them into the file,
in its own format:

```python
with points.edit() as edit:
    edit.add_column("checked")
    edit.set(0, "checked", "yes")
    edit.calculate("label", "'point ' || nr", where="nr <> 3")
    print([column.name for column in edit.columns], edit.can_undo)
    edit.save()
print(points.columns[-1])
```

- `calculate(column, expression, where=..., rows=[...])` puts in a column what an expression gives, for all features or some; a
  column that is not there is added, of the kind the expression gives. `set(feature, column, value)` puts one value, `None` for
  none. `add_column(name, kind)` takes "text", "whole number" or "number"; `remove_column` and `rename_column` take the name.
  Each returns a `VectorEdited`: how many features `changed`, how many numbers were `rounded` into a column of whole numbers, and
  whether anything `is_different`.
- Shapes are given as GeoJSON has them, in the coordinates of the file, as `Feature.geometry` tells them: a dict such as
  `{"type": "Point", "coordinates": (x, y)}`, each corner `(x, y)` or `(x, y, height)`, or anything with `__geo_interface__`, such as a
  `Feature` or a Shapely shape. `add(shape, values)` adds a feature after the others, with values by the names of their columns (`None`
  for a feature without a place); `reshape(feature, shape)` gives one other shapes; `move(east, north, where=..., rows=[...])` moves
  all or some, in the units of the file (degrees in a GeoJSON); `remove(rows)` or `remove(where=...)` takes them away; and
  `merge(rows)` makes them one, with the shapes of all and the values of the first, in its place. A polygon needs 3 corners in
  different places and a line 2, and the rings of polygons are closed for you.

```python
with geotiffy.open_vector("fields.geojson").edit() as edit:
    edit.move(10.0, -5.0, where="field = 'south'")
    edit.add({"type": "Point", "coordinates": (391_500.0, 5_817_500.0)}, {"field": "well"})
    print(edit.features()[-1].values, len(edit.features()))
    with_well = edit.save_as("well.gpkg")
```

- `undo`, `redo`, `can_undo`, `can_redo` and `has_unsaved` work as for rasters, and `columns`, `features` and `select` tell the
  features as they are with the edits so far.
- `save` writes into the file itself: a GeoPackage, GeoJSON or Shapefile through GDAL, and a KML, KMZ, GPX or table of points anew,
  with all of its text that the edits do not touch, and in a KMZ every other file in it. The new version is read back and compared,
  and then takes the place of the file in one step. What the file will not keep is a `geotiffy.NotKept` warning first, such as the
  names that a Shapefile cuts short, or a file not in UTF-8 that is saved in UTF-8. A file that something else changed since `edit`
  read it is refused, and so is DXF, which is only read. The vector that the edits started from tells of the new file afterwards.
- `save_as("checked.gpkg")` writes them into a new GeoPackage, GeoJSON or Shapefile instead, and returns it opened.
- At the end of `with`, edits that were not saved are given up, with a `geotiffy.UnsavedEdits` warning.

## Projects

A project is a map of several layers, from the top down. The window saves and opens the same files:

```python
project = geotiffy.Project([
    geotiffy.Layer("fields.geojson", style=geotiffy.VectorStyle("#0082c8", fill=0)),
    geotiffy.Layer("classes.tif", opacity=0.5),
    geotiffy.Layer("surface.tif", style=style),
    geotiffy.Layer(basemap="openstreetmap"),
])
project.save_picture("site.png", 2000)
project.save("site.geotiffy")

again = geotiffy.open_project("site.geotiffy")
again.layers[1].visible = False
again.view = (391000, 5818000, 392000, 5819000)                      # in the coordinates of the map
picture = again.picture((1000, 1000))
```

A live layer is worked out from other layers of its project while the map is drawn, as a live raster is, and the project keeps how:

```python
ground = geotiffy.Layer("surface.tif", visible=False)
shaded = geotiffy.Project([
    geotiffy.Layer(formula="surface - 100", of={"surface": ground}, opacity=0.5),
    geotiffy.Layer(terrain="hillshade", of=ground, several_sides=True),
    ground,
])
shaded.save_picture("shaded.png", 1000)
```

- A live layer takes `formula`, `terrain` or `around`, and `of`: a layer, or a list or dictionary of them, which must be in the same
  project, also when they are hidden. A formula calls them as `calculate` calls files: A is the first, or by the name of a layer or of the
  dictionary. A terrain takes `band`, `percent`, `direction`, `several_sides`, `height`, `exaggeration` and `over` as `raster.terrain`
  does, and a statistic around each pixel `band` and `within`, as `raster.around` does: `Layer(around="median", of=ground, within=5)`.
- It can be worked out from another live layer, down to 16 of them, but never from itself. Its name is that of its terrain or statistic
  and source, as in "Hillshade of surface" or "Median of surface", or its formula. The window shows such a project with the same live layers, which follow edits there.
- Geotiffy 0.1.0 refuses a project with live layers as one from a later version; other projects are saved as before.

The heights of one layer can light and darken the colours of another, such as a photo, as a hillshade laid over it would:

```python
heights = geotiffy.Layer("surface.tif", visible=False)
lit = geotiffy.Project([geotiffy.Layer("ground.tif", shade=heights, strength=0.5), heights])
lit.save_picture("lit.png", 1000)
```

- `shade` is another raster or live layer of the same project, also a hidden one, and `strength` how much its heights light and darken,
  from 0 to 1 (0.6 without it). Its light is given by `band`, `direction`, `several_sides`, `height` and `exaggeration`, as for a hillshade.
  Where the heights have no data or do not reach, the colours stay as they are.
- The window shows the same: "Shade with:" in the panel "Style". Only a project keeps which layer shades another; a style file does not.
- `crs` is the coordinate system of the map. Without it, the map has that of the lowest raster, or else of the lowest file of points,
  lines and polygons.

Layers can be put in groups, which can hold groups too, and a map theme keeps which layers and groups are shown, with their opacities
and styles, as "Themes" in the panel "Layers" of the window does:

```python
fields = geotiffy.Layer("fields.geojson")
survey = geotiffy.Group("Survey", [geotiffy.Layer("surface.tif"), geotiffy.Layer("ground.tif")])
grouped = geotiffy.Project([fields, survey])
grouped.themes["Everything"] = grouped.theme()
survey.visible = False
grouped.themes["Fields"] = grouped.theme()
grouped.save_picture("everything.png", 1000, theme="Everything")
grouped.bookmarks["North"] = geotiffy.Bookmark((392000, 5818000, 393000, 5818800))
grouped.save("survey.geotiffy")
```

- `project.layers` is the list of all layers from the top down, also those in groups, and its order is that of the map; `project.groups`
  the groups that are in no other one, each saying which layers are inside it, in `group.layers`. The layers inside a group follow each
  other in `project.layers`. A hidden group hides all that is inside it, and `folded=True` lists it folded in the window.
- `project.themes` holds the themes by their names. `project.theme()` makes one of the map as it is; `geotiffy.Theme({layer:
  geotiffy.ThemeLayer(visible=True, opacity=0.5, style=style)}, {group: False})` gives each layer and group that it names how it shows
  them. A layer that a theme does not name, added after it, is hidden by it; a group that it does not name stays as it is.
- `save_tiles(path)` makes [map tiles](#pictures-styles-and-basemaps) of all that the shown layers cover, and with `theme=` as a theme shows them.
  Basemaps and decorations are left out, with an `IncompletePicture` warning.
- `picture(theme=...)` and `save_picture(theme=...)` draw the map as a theme shows it, and change nothing in the project. A name that it
  has no theme of is a `geotiffy.Error` that lists those it has. Earlier versions of Geotiffy refuse a project with groups or themes.
- `project.bookmarks` holds places by their names, as the panel "Bookmarks" of the window keeps them: `geotiffy.Bookmark((west, south,
  east, north), crs=None)`, in the coordinates of `crs`, or of the map without it. `picture(bookmark=...)` and
  `save_picture(bookmark=...)` draw the place of one, seen from above, in place of `view`; with `theme=` too, as that theme shows it. A
  bookmark that the window kept in 3D keeps its camera when Python saves the project again, until its `view` or `crs` is changed, and is
  drawn in 3D with it, over the heights of the 3D view of `view=`, or else of the ground that the user of the window said, or the top raster layer.
- `picture(view=1)` and `save_picture(view=1)` (or 2) draw a view as the window kept it: its place, its theme (unless `theme=` names
  another) and, when it was seen in 3D, its 3D view. In 3D, a longer side given as `size` is the width and the height two thirds of it,
  and the sky around the ground is see-through. Decorations are left out of a picture in 3D, with an `IncompletePicture` warning. It is
  drawn on a graphics card or else a software adapter; without either, it is a `geotiffy.Error` that says so.
- `project.findings` is the file of the findings of the site, which the panel "Findings" of the window shows with the project: `None`, or a path that
  `geotiffy.Findings.open` reads. Earlier versions of Geotiffy refuse a project that has one.
- `project.pack("site")` packs the project with everything it is made of into the folder `site`, and `project.pack("site.zip")` into one zip file, to hand
  to somebody else: the file of every layer with those that belong to it, the pictures of the layouts, and the findings with their photos. The project in
  the pack names them from its own folder, so it opens wherever the pack lies. Nothing is changed where it lies, and photos go as they are, with what
  they say of their place, their time and the camera. A photo with a blur is written anew, with the blur in its pixels, and says only its place, its direction and
  its time. `report=True` puts the report of the findings and their table beside the project, for who has no
  Geotiffy, with `report_title`, `per_page` and `under` as for `findings.save_report`. The `Pack` that comes back has the `files`, each with its `name` in
  the pack, its `source` and its `size`, and `notes` of what is not in it, such as basemaps. `project.pack_list()` gives the same without writing
  anything. `overwrite=True` replaces a zip file; a folder that holds anything is never replaced.
- `project.decorations` is what is drawn over the map, as the panel "Decorations" of the window draws it, and the project keeps it. See
  below.
- A project that the window saved with two views keeps them when Python saves it again: a view whose theme is no longer in
  `project.themes` shows the map as it is, and a 3D view whose layer of heights is gone is flat.
- A GeoJSON, Shapefile or DXF file, and a table of points, is known by its name. Without a `VectorStyle`, it has the style kept beside the file, or else each
  such layer has another colour. For a file that
  names no coordinate system, `Layer("plan.dxf", crs=25833)` says what its numbers are in; without it they are taken to be in the system
  of the map.
- `Layer("roads.geojson", scales=(None, 50000))` draws a layer only at the scales from the closest to the farthest, here up to 1:50000,
  both included; `None` leaves an end open. The scale is that in the middle of the picture, where a pixel counts as a point of a window
  (1/96 inch). The window does the same with "Scales" in the "..." menu of a layer. Earlier versions of Geotiffy refuse a project with them.
- `Layer("dsm.tif", heights_from="EGM2008")` says what the heights of a raster or a live layer count from when its file does not: `"ellipsoid"`,
  `"EGM2008"`, `"EGM96"` or the file of another model. In 3D, a mission is shown at its height over it, and without it lies on the ground
  with an `IncompletePicture` warning. Earlier versions of Geotiffy refuse a project with it.
- `Layer("tiles/")` shows a folder of tiles as one layer, with all files that fit when it is drawn. `Layer("tiles/", tiles=["east.tif", "west.tif"])`
  shows only these, and a project saved by the window names them: `layer.tiles`, or `None` for all. Files left out are named by an `IncompletePicture`
  warning. Earlier versions of Geotiffy refuse a project with a folder.
- A project file names its files and holds their styles, not their pixels or shapes.
- A project that someone gives you can name any address and any computer. A basemap that Geotiffy does not know is left out, with a
  warning, until your script puts its own `Basemap` into the layers. Files on other computers are refused unless you open the project with
  `other_computers=True`.

A scale bar, a north arrow, a grid with its coordinates, a title and a note are drawn over the map when the project has them:

```python
printed = geotiffy.Project([geotiffy.Layer("surface.tif")])
printed.decorations = geotiffy.Decorations(
    scale_bar=geotiffy.ScaleBar("metric"),
    north_arrow=geotiffy.NorthArrow(),
    grid=geotiffy.MapGrid(epsg=4326, degrees="minutes"),           # in degrees; without epsg, in the map's system
    title="Surface",
    note=geotiffy.Caption("Survey of 2026", place="bottom-right"),
)
printed.save_picture("printed.png", 2000)
```

- Each is drawn when it is not `None`, in a `place`: `"top-left"`, `"top"`, `"top-right"`, `"bottom-left"`, `"bottom"` or
  `"bottom-right"`. Those in the same place are stacked from the edge: the title, the north arrow, the scale bar and the note. Their sizes
  are in pixels of the picture.
- `ScaleBar(units="metric", place="bottom-left")` has a round length on the ground in the middle of the picture, in `"metric"`,
  `"imperial"` or `"nautical"` units, or in the map's own units when it has no coordinate system. `NorthArrow(north="true",
  place="top-right")` points to `"true"` north, or to `"grid"` north, up along the map's own grid.
- `MapGrid(epsg=None, spacing=None, crosses=False, degrees="decimal", coordinates=True)` draws lines of equal coordinates in the
  system of an EPSG code, or the map's, `spacing` apart in its units (without it, as suits the picture), as small crosses where they meet
  with `crosses=True`, with the coordinates along the left and bottom edges, and degrees written as `"decimal"` ones or with `"minutes"`.
- `title` and `note` are a `Caption(text, place=None)` or its text, at most 500 characters, at the top and the bottom left unless placed.
- What cannot be drawn as asked, as a grid in a system that does not reach the map, is drawn as it can be or left out, with a warning,
  `geotiffy.IncompletePicture`. Earlier versions of Geotiffy refuse a project with decorations.

A layout is a page to print: maps, their legends, scale bars and north arrows, texts and pictures, each in a rectangle of the page. The
project keeps its layouts by their names, and `print` writes the page of one as a PDF or a PNG picture:

```python
fields = geotiffy.Layer("fields.geojson")
paged = geotiffy.Project([fields, geotiffy.Layer("surface.tif")])
paged.layouts["Site"] = geotiffy.Layout(geotiffy.Page("A4", landscape=True), [
    geotiffy.MapItem(rectangle=(10, 10, 200, 190), area=(391000, 5817000, 394000, 5819000), grid=geotiffy.MapGrid()),
    geotiffy.LegendItem(rectangle=(220, 10, 67, 120)),
    geotiffy.ScaleBarItem(rectangle=(220, 140, 67, 15)),
    geotiffy.NorthArrowItem(rectangle=(243, 160, 20, 20)),
    geotiffy.TextItem(rectangle=(220, 185, 67, 15), text="Surveyed {date}\n{scale}", frame=geotiffy.Frame()),
])
paged.print("page.pdf", "Site")             # lines and text sharp at any size, the map placed on the earth
paged.print("page.png", "Site", dpi=150)

paged.layouts["Fields"] = geotiffy.Layout(geotiffy.Page("A4"), [
    geotiffy.MapItem(rectangle=(10, 10, 190, 190), area=(391000, 5817000, 394000, 5819000), follows=20),
    geotiffy.MapItem(rectangle=(150, 210, 50, 50), name="Where", area=(391000, 5817000, 394000, 5819000),
                     marks=geotiffy.Marks("Map 1")),
    geotiffy.TextItem(rectangle=(10, 210, 130, 15), text="Field {feature.field}, page {page} of {pages}"),
], atlas=geotiffy.Atlas(fields, order="field"))
print(paged.print("field {feature.field}.pdf", "Fields"))   # a file of each field: [...Path('field south.pdf')]
```

- `Page(paper="A4", landscape=False, margin=10)`: a size by its name, `"A5"` to `"A0"`, `"Letter"`, `"Legal"` or `"Tabloid"`, or the
  width and height of one's own in millimetres, from 10 to 5000. `landscape=True` puts the longer side across.
- Every item takes `rectangle`, its left, top, width and height in millimetres from the top left of the page, and optionally a
  `frame=Frame(width=0.5, colour="#212121")` in points, and a `background`. Colours are `"#rrggbb"`, or `"#rrggbbaa"` with an opacity.
  Items are drawn in their order, the first at the bottom.
- `MapItem(name="Map 1", view=None, bookmark=None, area=None, theme=None, scale=None, grid=None)` shows one place: `view=1` (or 2) as the
  window keeps that view, from above or in 3D, a `bookmark` by its name, or an `area`, its west, south, east and north in the map's
  coordinates. `scale=25000` draws it at 1:25,000 at the middle of its place; without it, the place fills the item. `theme` draws it as a
  map theme shows it, and `grid` is a `MapGrid`.
- `LegendItem(map="Map 1", title="Legend", columns=1, left_out=[])` lists the layers of its map item with what their colours stand for,
  under the names of their groups, but for those in `left_out`. `ScaleBarItem(map="Map 1", units="metric")` and `NorthArrowItem(map="Map
  1", north="true")` fill their rectangles. `PictureItem(file=...)` fits a PNG or JPEG file into its rectangle.
- `TextItem(text, size=12, align="left", colour="#212121", map=None)`, in points, fills in `{date}` (the computer's date),
  `{project}` (the name of the file the project was read from or last written to), and `{scale}` and `{crs}` of its map item, the
  first when `map` names none; in an atlas, also `{feature.COLUMN}`, `{page}` and `{pages}`.
- `Layout(page, items, atlas=None)`: with `Atlas(layer, where=None, order=None, descending=False, others="faded")`, a page for each
  feature of a vector layer of the project that the expression `where` chooses (all without it), in the order of the column `order`
  (the highest first with `descending=True`). A feature without a place has no page, and an atlas has at most 10,000. On each page, the
  map item with `follows=20` shows the feature with 20 % of its width and height around it (at its `scale`, only centred on it), and
  every map draws the layer's other features `"faded"`, as `"styled"`, or `"hidden"`. `MapItem(marks=Marks(map, colour="#d7191c",
  width=1.5))` draws where another map item lies, as a rectangle: a map that locates it.
- `print(path, layout=None, dpi=300, jpeg=None, page=None, overwrite=False)` prints the layout of that name, and returns the files it
  wrote; a project with one layout needs none. A path ending in `.pdf` makes a PDF, one ending in `.png` a PNG. An atlas is one PDF of
  all its pages, or `page`, counted from 1; with `{page}` or `{feature.COLUMN}` in the file's name, not its folder, it is a file of each
  page, named after it, with `{pages}`, `{layout}`, `{project}` and `{date}` filled in too. What no system's names hold becomes `_`, and
  every file is checked before the first is written. `dpi` goes from 72 to 600: in a PDF it is the resolution of the pictures of
  rasters, basemaps and 3D views, while lines, shapes and text are written as such and copy as written. `jpeg=85`, for a PDF, makes those
  pictures JPEG of that quality (1 to 100), for a smaller file. Each map item seen from above in a coordinate system is placed on the
  earth, as ISO 32000-2 describes, for readers that know of it. What it names that the project lacks, a view, a bookmark, a theme, a map item or a file, is a `geotiffy.Error` that
  names the item. Lines, points and labels are as many points wide on paper as their style gives pixels, and what cannot be drawn as asked
  is said in an `IncompletePicture` warning. Earlier versions of Geotiffy refuse a project with layouts.

## Findings

What was found on a site, whatever found it, is kept in one file: a GeoPackage with a layer `findings` of points, which every program for maps opens,
and Geotiffy as a layer like any other. Each finding has its place, how serious it is, what is to be done about it and who does it:

```python
findings = geotiffy.Findings(crs=25833)
findings.surveyed = "2027-01-31"
step = geotiffy.Finding(391500, 5817500, "A step at the joint", level="Urgent", to_do="Grind the edge", who="The contractor")
step.measured, step.unit, step.measured_by = 1.25, "in", "site"      # with a tape, which reads a low step more exactly than a survey
step.limit, step.limit_from = 0.5, "The client's rule for paths"     # which rule holds at a place is yours to say
print(step.passes)                                                   # False: 1.25 is more than "at most" 0.5
findings.findings.append(step)
findings.save("findings.gpkg")

findings = geotiffy.Findings.open("findings.gpkg")
findings.findings[0].state = "fixed"
findings.save("findings.gpkg", overwrite=True)
```

Photos of a finding are copies in a folder beside the file, `findings-photos` for `findings.gpkg`, so that the two can be handed over together:

```python
findings = geotiffy.Findings.open("findings.gpkg")
photo = geotiffy.read_photo("IMG_0042.jpg")                          # what it says about itself
print(photo.place, photo.direction, photo.taken)                     # longitude and latitude, degrees from north, "2027-01-31 12:00:00"
near = findings.nearest(*photo.place)                                # the finding nearest to where it was taken, and how many metres away
if near is not None and near[1] < 15:
    near[0].photos.append(geotiffy.Findings.keep_photo("findings.gpkg", "IMG_0042.jpg"))
    findings.save("findings.gpkg", overwrite=True)
```

- `geotiffy.read_photo` reads a JPEG or PNG picture: its `place` as longitude and latitude in degrees of WGS 84, or `None` when it does not say, its `height` in metres, the
  `direction` the camera looked in (for a drone, that of its gimbal), when it was `taken`, the `camera`, its `size` in pixels and its `orientation` as EXIF counts it.
  HEIC pictures are not read: save them as JPEG first.
- `Findings.keep_photo(file, photo)` copies a photo into the folder of the file of findings and returns the name of the copy, to put into the `photos` of a finding. The
  original stays as it is. A photo that the folder has already is not copied again, and one with the name of another picture there gets a number behind its name.
  `Findings.photo_folder(file)` names the folder.
- `geotiffy.read_photo_marks(photo)` gives what is drawn on a photo, and `geotiffy.write_photo_marks(photo, marks)` keeps a list of `geotiffy.PhotoMark` in place
  of what it had: `PhotoMark("arrow", (0.2, 0.8), (0.45, 0.6))` from its tail to its tip, `"circle"` for the circle or oval that fills the box between two corners,
  `PhotoMark("text", (0.1, 0.1), words="Crack, 3 mm wide", colour="yellow")`, and `PhotoMark("blur", (0.6, 0.3), (0.9, 0.5))`, which hides that box as large squares
  of one colour each, for good wherever the photo is shown. Places are fractions of the picture as it is seen upright, across from the left and down from the top.
  The colours are "red", "yellow", "white" and "black". The photo is never changed: the marks are in a file beside it (`IMG_0042.jpg.marks`), and the report shows
  the photo with them. `geotiffy.save_marked_photo(photo, "marked.jpg")` writes the photo with its marks as a picture of its own, which holds pixels and nothing else.
- `findings.nearest(longitude, latitude)` gives the nearest finding and how far it is in metres, or `None` without findings or without a coordinate system.
- `findings.save_report("report.html", file="findings.gpkg")` writes a report as one page for a browser, which prints to PDF from there: the counts, the survey,
  a map of where the findings are, a list, and then each finding with its photos. `file` is the file of findings, whose photos it shows (without it, it only names
  them), `under` a raster or its path to lie under the map, and `title` the heading. `per_page` says what a printed page holds: `1` finding, `2`, or as many as
  `"fit"`, which is usual. A finding whose `new_page` is set starts a page whatever it says, and no finding is cut across two pages.
- `findings.save_csv("findings.csv")` writes a table of text for a spreadsheet, a row for each finding, with its place in degrees as well.

- `findings.findings` is a list of `geotiffy.Finding`, to change as you like. A finding has `x` and `y` in the coordinates of the file, a `title`, and then `kind` (in your own
  words), `level`, `state` ("open", "fixed" or "checked again"), `to_do`, `who`, `measured`, `unit`, `measured_by` ("survey" or "site"), `limit`, `limit_is` ("at most" or
  "at least"), `limit_from`, `found` (the day, as "2027-01-31"), `note`, `new_page` (it begins a page of its own in a report) and `photos`, the names of its photos.
- `findings.levels` says how serious a finding can be, in your own words, from the least serious to the most: "Watch", "Repair", "Urgent" and "Safety hazard" unless you give
  others, at most 12. The level of a finding is one of them; capitals do not count.
- `surveyed`, `equipment` and `conditions` say what is known about the survey that the findings are from, which goes with them as evidence.
- `save` writes a new file, reads it back, and only then lets it take the place of one that is there, which needs `overwrite=True`. What a file cannot hold is a
  `geotiffy.Error` that names the finding: one without a title, a level that is not in the list, a day that is none. Afterwards the findings are as the file keeps them, and one that you hold is still the one in the list.
- A file that was typed elsewhere needs a column `title` and a point for each finding. What it holds beside the findings is in `not_kept`, since saving does not
  keep it: columns by their names, and other tables and layers as `table` and the name.

## Long work

Everything that can take long has the option `progress`: a function that is told how much is done, from 0 to 1. Ctrl+C stops
the work, and so does an error in that function. No unfinished file stays.

```python
def show(done):
    print(f"{done:.0%}", end="\r")

surface.convert("web.tif", crs=3857, layout="cog", progress=show)
```

## Errors and warnings

What goes wrong in a file is a `geotiffy.Error`, whose text says why. A wrong argument is a `ValueError` or a `TypeError`, as usual in
Python. Some things work, but should not go unnoticed:

| Warning | What it says |
|---|---|
| `InexactConversion` | Places can be off after a change of coordinate system, and how far |
| `RoughPicture` | A picture comes from samples, since a large file has no overviews: `build_overviews` makes them |
| `IncompletePicture` | Tiles of a basemap are missing |
| `UnsavedEdits` | Edits were given up |
| `LossySave` | Saving an edited file took more from it than the edits did |
| `LeftOutFeatures` | Features of a file with polygons were left out, since they have only points or lines |
| `LeftOutTiles` | Files of a folder of tiles do not fit the others, and are not part of the raster |

They are Python's usual warnings, so a script can make one an error or leave it out:

```python
import warnings

warnings.simplefilter("error", geotiffy.UnsavedEdits)
warnings.simplefilter("ignore", geotiffy.InexactConversion)
```

## Threads, processes and other libraries

- Threads can share a raster. They take turns with it, so open the file once for each thread to read at the same time.
- A process that was forked (as `multiprocessing` does on some systems) opens its files itself. A raster that is sent to another process is
  opened again there.
- On Linux, a forked process draws in 3D with Vulkan. A process forked from one that had drawn in 3D with other graphics drivers (OpenGL,
  where Vulkan has none) cannot, and says so, since those do not start again in a fork: start the processes that draw in 3D with
  `multiprocessing`'s "spawn" or "forkserver", or draw in 3D only after forking.
- On macOS, no forked process draws in 3D, and it says so. `multiprocessing` starts processes with "spawn" there
  unless told otherwise, and those draw.
- It works beside rasterio and GDAL in one script: each has its own copy of GDAL, and neither changes the settings of the other.
