# Command line

```
geotiffy                                 opens an empty window
geotiffy map.tif                         opens a file in the window, also a GeoJSON, Shapefile or DXF file
geotiffy points.csv                      opens a table of points in the window, which asks how to read it
geotiffy map.geotiffy                    opens a project in the window
geotiffy info map.tif [--json]
geotiffy info tiles/ [--json]            a folder of tiles is one raster, here and in every command that reads one
geotiffy info points.csv [--columns EAST,NORTH[,HEIGHT]] [--separator ...] [--decimal ...] [--json]
geotiffy stats map.tif [--histogram STEPS] [--values] [--json]
geotiffy profile map.tif --line X,Y,X,Y... [--line-crs EPSG] [--band N] [--line-of-sight [--eye-height HEIGHT] [--target-height HEIGHT]] [--json | --csv]
geotiffy sections before.tif [after.tif ...] --line X,Y,X,Y... --every DISTANCE --width DISTANCE [--line-crs EPSG] [--band N] [--drawing sections.dxf [--overwrite]] [--json | --csv]
geotiffy sample ground.tif points.csv [--crs EPSG] [--columns ...] [--separator ...] [--decimal ...] [--points-layer NAME] [--report check.html [--allowed RMSE] [--units metric|us] [--overwrite]] [--band N] [--json | --csv]
geotiffy clearance surface.tif flight.kmz [--surface-heights HEIGHTS] [--download] [--layer NAME] [--crs EPSG] [--band N] [--json | --csv]
geotiffy compare old.tif new.tif [--tolerance DIFFERENCE] [--json]
geotiffy validate map.tif [--json]
geotiffy validate buildings.gpkg [--where EXPRESSION] [--layer NAME] [--json]
geotiffy convert map.tif new.tif [--area ...] [--crs ...] [--numbers ...] [--compression ...] [--overwrite] [--record]
geotiffy convert buildings.shp new.gpkg [--crs EPSG] [the options of the shape tools]
geotiffy edit map.tif new.tif | --in-place [--keep-old] [--record] [--value ... | --no-data | --fill | --add ... | --multiply ... | --smooth ... | --smooth-keeping-edges DEGREES [...] | --level plane|lowest | --copy-from FILE [--copy-bands ...] [--meet-edge] | --spikes HEIGHT --spikes-within METRES] [--polygons ... | --marked-by FILE | ...] [--nodata ...] ...
geotiffy edit buildings.gpkg new.gpkg | --in-place [--rename OLD=NEW] [--remove-column NAME] [--add-column NAME:KIND] [--set COLUMN=EXPRESSION] [--where EXPRESSION] [--move DX,DY] [--remove-where EXPRESSION] [--layer NAME]
geotiffy merge below.tif above.tif ... new.tif [the options of convert]
geotiffy merge roads.shp paths.geojson ... all.gpkg [--as-layer NAME] [--overwrite] [--json]
geotiffy stack red.tif green.tif ... new.tif [the options of convert]
geotiffy fill map.tif new.tif [--distance ...] [--smooth ...] [the options of convert]
geotiffy calculate "A - B" surface.tif ground.tif new.tif [the options of convert]
geotiffy index ndvi|ndre|ndwi|savi|evi|vari|exg|gli bands.tif ... new.tif [--band PART=BAND ...] [--reflectance FACTOR] [the options of convert]
geotiffy reclassify map.tif new.tif --row FROM,TO,NEW ... | --table FILE [--others ...] [--band N] [the options of convert]
geotiffy sieve map.tif new.tif --smallest PIXELS [--corners] [--band N] [the options of convert]
geotiffy terrain slope|aspect|hillshade|ruggedness|roughness|position|profile-curvature|plan-curvature|mean-curvature ground.tif new.tif [--over METRES] [the options of convert]
geotiffy around mean|median|lowest|highest|range|spread|most-common map.tif new.tif --within METRES [--band N] [the options of convert]
geotiffy not-ground surface.tif mask.tif [--window METRES] [--slope PERCENT] [--threshold METRES] [--scalar TIMES] [--cell METRES] [--kinds] [--band N] [--area ...] [--compression ...] [--overwrite] [--record]
geotiffy ground surface.tif ground.tif [--not-ground mask.tif | --window METRES --slope PERCENT --threshold METRES --scalar TIMES --cell METRES] [--keep-buildings] [--no-data | --smooth PIXELS] [--band N] [--overwrite] [--record]
geotiffy soft-ground picture.tif soft.tif [--green INDEX] [--overwrite]
geotiffy colours map.tif new.tif [--style ...] [the options of convert]
geotiffy contours ground.tif lines.dxf --interval HEIGHT | --at HEIGHT,... [--base ...] [--index-every N] [--shortest-ring METRES] [--band N] [--overwrite]
geotiffy polygons classes.tif areas.gpkg [--corners] [--smallest PIXELS] [--most COUNT] [--band N] [--overwrite]
geotiffy polygons fences.shp areas.gpkg [--enclosed] [the options of the shape tools]
geotiffy select buildings.gpkg [roofs.gpkg] [--where EXPRESSION] [--location TEST,... --with FILE [--with-layer NAME] [--with-where EXPRESSION] [--crs EPSG] [--with-crs EPSG]] [--layer NAME] [--as-layer NAME] [--columns ...] [--overwrite] [--json]
geotiffy buffer roads.gpkg verges.gpkg --distance DISTANCE [--ends round|square|flat] [--corners round|mitred|bevelled] [--dissolve] [the options of the shape tools]
geotiffy dissolve fields.gpkg farms.gpkg [--by COLUMN ...] [the options of the shape tools]
geotiffy hull trees.gpkg stands.gpkg [--concave [CONCAVITY]] [--each | --by COLUMN ...] [the options of the shape tools]
geotiffy centroids fields.gpkg middles.gpkg [--inside] [the options of the shape tools]
geotiffy simplify fields.gpkg simple.gpkg --tolerance DISTANCE [the options of the shape tools]
geotiffy densify fields.gpkg dense.gpkg --longest DISTANCE [the options of the shape tools]
geotiffy fix|outlines|parts fields.gpkg new.gpkg [the options of the shape tools]
geotiffy delaunay contours.gpkg triangles.gpkg [the options of the shape tools]
geotiffy voronoi wells.gpkg cells.gpkg [--margin PERCENT] [the options of the shape tools]
geotiffy interpolate points.gpkg surface.tif --pixel-size SIZE | --like FILE [--by triangles|distance] [--values COLUMN] [--power POWER] [--points COUNT] [--within DISTANCE] [--crs EPSG] [--area ... | --polygons FILE] [--where EXPRESSION] [--layer NAME] [--compression ...] [--layout ...] [--overwrite] [--record] [--json]
geotiffy heatmap points.gpkg heat.tif --radius DISTANCE --pixel-size SIZE | --like FILE [--weight COLUMN] [the pixels and options of interpolate]
geotiffy line-density roads.gpkg density.tif --radius DISTANCE --pixel-size SIZE | --like FILE [--weight COLUMN] [the pixels and options of interpolate]
geotiffy rasterize fields.gpkg fields.tif --pixel-size SIZE | --like FILE [--values COLUMN | --heights] [--overlap last|sum|lowest|highest] [--all-touched] [--elsewhere VALUE] [the pixels and options of interpolate]
geotiffy distance classes.tif distance.tif [--band N] [--to-values LIST] [--within DISTANCE] [--layer NAME] [--compression ...] [--layout ...] [--overwrite] [--record] [--json]
geotiffy distance roads.gpkg distance.tif --pixel-size SIZE | --like FILE [--within DISTANCE] [the pixels and options of interpolate]
geotiffy clip|difference|intersection|symmetrical-difference|union|split fields.gpkg new.gpkg --with FILE [the options of two files]
geotiffy crossings roads.gpkg points.gpkg [--with FILE] [the options of two files]
geotiffy join fields.gpkg new.gpkg --with FILE --on COLUMN [--with-column COLUMN] [--matches each|first|summaries] [--only-matched] [the options of two files]
geotiffy join-location fields.gpkg new.gpkg --with FILE [--test intersects|touches|within|contains|crosses|overlaps|equals,...] [--matches each|most|summaries] [--only-matched] [the options of two files]
geotiffy count-in fields.gpkg counts.gpkg --with FILE [--weight COLUMN | --lengths] [the options of two files]
geotiffy nearest wells.gpkg new.gpkg --with FILE [--count N] [--within DISTANCE] [--only-matched] [the options of two files]
geotiffy values-at wells.gpkg new.gpkg --raster FILE [--band N | --all-bands] [--nearest] [--name NAME] [--crs EPSG] [the options of the shape tools]
geotiffy stats-in fields.gpkg new.gpkg --raster FILE [--stats pixels,sum,mean,median,lowest,highest,range,spread,most-common,shares] [--prefix NAME] [--band N] [--crs EPSG] [the options of the shape tools]
geotiffy drape roads.gpkg new.gpkg --raster FILE [--above HEIGHT] [--along-edges] [--nearest] [--band N] [--crs EPSG] [the options of the shape tools]
geotiffy water ground.tif --at X,Y [--at-crs EPSG] [--level HEIGHT] [--least-depth DEPTH] [--depths depths.tif [--overwrite] [--record]] [--band N] [--json | --csv]
geotiffy ponds dsm.tif [ponds.gpkg] [--kinds FILE | --as-is] [--drain X,Y ... [--drain-crs EPSG]] [--least-depth METRES] [--least-area M2] [--rain MM [--soaks PERCENT] [--picture FILE] [--soft FILE]] [--checked FILE [--checked-layer NAME]] [--report FILE.html [--units metric|us]] [--band N] [--overwrite] [--json]
geotiffy findings site.gpkg [--new [--crs EPSG] [--overwrite]] [--add --at X,Y --title TEXT | --change NUMBER | --remove NUMBER] [--level ...] [--state ...] [--measured ...] [--limit ...] [--levels A,B,...] [--rename-level OLD=NEW] [--surveyed DAY] ... [--report FILE.html [--per-page 1|2|fit] [--under RASTER]] [--csv FILE.csv] [--json]
geotiffy viewshed ground.tif --at X,Y [--at-crs EPSG] [--eye-height HEIGHT] [--target-height HEIGHT] [--as-far-as METRES] [--seen seen.tif] [--heights-needed needed.tif] [--overwrite] [--record] [--band N] [--json]
geotiffy flow ground.tif [--filled filled.tif] [--directions directions.tif] [--drained drained.tif] [--streams streams.gpkg] [--stream-area HECTARES] [--most-streams N] [--basins basins.tif] [--basin-outlines basins.gpkg] [--path-from X,Y [--path path.gpkg] [--least-depth DEPTH]] [--drains-to X,Y [--snap PIXELS] [--watershed watershed.gpkg]] [--at-crs EPSG] [--overwrite] [--record] [--band N] [--json]
geotiffy lineup june.tif may.tif [moved.tif] [--farthest DISTANCE] [--unchanged FILE] [--band N] [--other-band N] [--json] [--compression ...] [--overwrite] [--record]
geotiffy change may.tif june.tif [--ignore-below HEIGHT] [--areas areas.gpkg [--smallest PIXELS] [--most COUNT]] [--polygons FILE [--polygons-layer NAME] [--name COLUMN]] [--report change.html [--units metric|us]] [--overwrite] [--band N] [--before-band N] [--json]
geotiffy overviews map.tif [--overwrite]
geotiffy picture map.tif map.png [--style ...] [--size ...] [--basemap ...] [--scale-bar[=UNITS]] [--north-arrow[=NORTH]] [--grid[=SYSTEM] [--grid-spacing NUMBER]] [--title TEXT] [--note TEXT] [--overwrite]
geotiffy picture map.geotiffy map.png [--view N] [--theme NAME] [--bookmark NAME] [--size ...] [--basemap ...] [the decorations, as above] [--other-computers] [--overwrite]
geotiffy picture areas.geojson map.png [--size ...] [--basemap ...] [--overwrite]
geotiffy picture points.csv map.png [--columns ...] [--separator ...] [--decimal ...] [--crs EPSG] [--size ...]
geotiffy tiles map.tif tiles.mbtiles|FOLDER [--levels 14-21] [--format png|jpeg|webp] [--quality 1-100] [--tile-size 256|512] [--style ...] [--theme NAME] [--layer NAME] [--crs EPSG] [--other-computers] [--overwrite] [--json]
geotiffy print map.geotiffy page.pdf [--layout NAME] [--dpi DOTS] [--jpeg QUALITY] [--page NUMBER] [--other-computers] [--overwrite]
geotiffy pack map.geotiffy FOLDER|pack.zip [--report [--report-title TEXT] [--per-page 1|2|fit] [--under RASTER]] [--list] [--other-computers] [--overwrite] [--json]
geotiffy marks PHOTO [--arrow A,D,A,D] [--circle A,D,A,D] [--text A,D,WORDS] [--blur A,D,A,D] [--colour red|yellow|white|black] [--remove NUMBER] [--clear] [--save FILE [--longest PIXELS] [--overwrite]] [--json]
geotiffy licences                        prints the licences of geotiffy and of everything built into it
geotiffy help convert                    describes a command and its options
```

Results go to stdout. Errors and progress go to stderr, and progress only appears in a terminal.

| Exit code | Meaning |
|---|---|
| 0 | Done |
| 1 | It failed, or `validate` found damage or shapes that break the rules. One line on stderr says why |
| 2 | The command line is wrong |
| 3 | `compare` found that the files differ |
| 130 | Stopped with Ctrl+C |

In JSON, the values `NaN`, `Infinity` and `-Infinity` are written as text, since JSON has no such numbers. What is not
known is `null`.

Every command reads GeoTIFF, PNG, JPEG, WebP (`.webp`), JPEG 2000 (`.jp2`, `.j2k`), JPEG XL (`.jxl`), ERDAS Imagine (`.img`) and ASCII grid (`.asc`) files, whatever their names are, XYZ text whose points lie on a grid (`.xyz`), SRTM heights (`.hgt`), map tiles in an MBTiles file (`.mbtiles`), a raster of a GeoPackage (`.gpkg`), and a picture of a KML or KMZ. `info`,
`picture` and the window also read GeoJSON, Shapefile and DXF files, GeoPackages (`.gpkg`) and KML, KMZ and GPX files, which they know by their names, and tables of points (`.csv`, `.txt`): the window asks how a table is read, and `info` and `picture` take options for it. A new raster is a GeoTIFF file, or by its ending one of the [other kinds](#convert) that `convert` writes. Lines, polygons and points become a GeoPackage, GeoJSON or a Shapefile, `picture` writes a PNG, `print` a PDF or PNG, `tiles` map tiles, `sections` a DXF drawing, and `--report` an HTML page.

### A folder of tiles

Large orthophotos and surfaces are often delivered as a folder of files that lie side by side. Wherever a command reads a raster, it takes
such a folder too, and works as if the files were one: `geotiffy volume tiles/ ...`, `geotiffy convert tiles/ whole.tif`.

- The files need the same pixel size on the same grid, the same bands and kind of numbers, and the same coordinate system. The largest
  number of files that fit each other becomes the raster. The others are left out: a note on stderr names each with the reason, and
  [`info`](#info) lists them.
- Files directly in the folder count, up to 20,000, and not those of folders inside it. A gap between tiles has no data.
- Where two overlap, the later one by name is seen, and the other where that has no data, as [`merge`](#merge) does it.
- [`overviews`](#overviews) writes one file for all, `geotiffy-tiles.ovr`, into the folder. When tiles are added or changed it no longer counts,
  and `overviews` replaces it. A layer of a project that shows only some files of a folder has overviews of its own there,
  `geotiffy-tiles-` and a number, which the window makes.
- The tiles are never changed: [`edit`](#edit) refuses a folder, so make one file of it with `convert` first. A result cannot take the place of a
  file in the folder that is read.
- [`convert --split`](#tiles-instead-of-one-file) writes such a folder from one file.

## info

What the file says about itself. Its pixels are not read.

| Field | Meaning |
|---|---|
| `file`, `file_size` | Full path, and size in bytes. Of a folder of tiles, the folder, and the size of all tiles |
| `format` | `tiles` for a [folder of them](#a-folder-of-tiles), or `GeoTIFF`, `PNG`, `JPEG`, `WebP`, `JPEG 2000`, `JPEG XL`, `GeoTIFF with JPEG XL`, `ERDAS Imagine`, `ASCII grid`, `XYZ text`, `SRTM heights`, `MBTiles`, `GeoPackage`, `KML` or `KMZ` |
| `layer` | The name of the raster of a GeoPackage or the picture of a KML or KMZ, and `null` for other files |
| `width`, `height` | In pixels |
| `compression` | Such as `DEFLATE`, or `null` for none |
| `crs` | `name` and `epsg` (`null` when the file gives no code). `null` without a coordinate system |
| `placement` | `west`, `south`, `east`, `north`, `pixel_width` and `pixel_height`, in the units of the coordinate system, and `centre` (see below). `null` without a position |
| `bands` | For each band: `type`, `name`, `role` (what GDAL says it shows, such as `Red`, `NIR` or `Alpha`, or `null`), `wavelength` (the middle of the light that it measures, in micrometres, or `null`), `unit`, `scale` and `offset` (a stored value stands for itself times the scale, plus the offset), `nodata`, `block_width`, `block_height`, the number of `overviews`, and `opacity`: whether the band says how opaque the pixels are |
| `mask` | Whether a mask that is not a band marks pixels without data |
| `metadata` | What else the file says, by name |
| `made_by` | How the file was made, when the tool that made it was asked to record it ([below](#how-a-file-was-made)), or `null` |
| `tiles` | Of a folder of tiles: `files`, their names, and `left_out`, the `file` and `reason` of each that does not fit. `null` for other files |

`centre` holds the `longitude` and `latitude` in WGS 84, and the `accuracy` of their conversion: about how many metres they can
be off, 0 when it is exact and `null` when it is not known. `missing_grid` is a correction grid that is not part of the
program and would make it more than twice as accurate: its `name` (the first one, if it takes several), and the `accuracy`
with it. It is `null` when there is none.

A GeoJSON file, a Shapefile or a DXF drawing (`.geojson`, `.json`, `.geojsonl`, `.geojsons`, `.ndjson`, `.shp`, `.dxf`) holds points, lines and polygons
instead of pixels, and has other fields. It is read whole:

| Field | Meaning |
|---|---|
| `file`, `file_size` | Full path, and size in bytes, with the files that belong to a Shapefile |
| `format` | `GeoJSON`, `GeoJSON lines`, `Shapefile`, `DXF`, `GeoPackage`, `KML`, `KMZ`, `DJI mission`, `GPX` or `CSV` |
| `layer` | The name of the layer of a GeoPackage, KML, KMZ or GPX file, and `null` for other files |
| `crs` | As above. DXF never names one |
| `extent` | `west`, `south`, `east` and `north` of all that it holds, or `null` |
| `features` | How many there are |
| `points`, `lines`, `polygons` | How many of them have points, how many lines, and how many polygons. One can have several of these |
| `without_place` | How many have no shape, or corners that are not numbers or lie farther away than any map reaches |
| `left_out`, `first_left_out` | Of a table: how many rows are no points, and the line of the first, or `null`. 0 and `null` for other files |
| `table` | How a table was read (below), or `null` for other files |
| `corners` | Points, and corners of lines and polygons, all together |
| `heights` | The `lowest` and the `highest`, or `null` without heights |
| `columns` | What the file knows about each: `name`, and `type`, which is `text`, `whole number` or `number` |
| `links` | Of a KML or KMZ: how many links to other files or addresses it has (`NetworkLink`), which are never followed. 0 for other files |
| `styled` | Of a KML or KMZ: how many features have a look of their own in the file. 0 for other files |

A GeoPackage (`.gpkg`) holds several layers and rasters, each with a name. Without `--layer`, `info` lists them and reads none:

| Field | Meaning |
|---|---|
| `file`, `file_size`, `format` | As above |
| `layers` | Of each layer: `name`, `shapes` (`points`, `lines`, `polygons`, or `shapes` when it can hold any of them), `features` (how many, or `null` when the file does not tell without reading them all) and `crs` |
| `rasters` | Of each raster: `name`, `width` and `height` in pixels, `bands` (how many) and `crs`. The sizes are `null` for one that cannot be opened: `--layer` says why |

- `--layer NAME`: describes that layer with the fields of the table before, or that raster with those of the first table. A name
  that is not there ends with exit code 1 and lists those that are.

Tables of a GeoPackage that have no shapes are not listed. Only `edit` of its features ([Features](#features)) writes into a GeoPackage, and nothing is written beside it.
Its rasters have tiles that are PNG, JPEG, WebP or TIFF pictures.

`info`, [`stats`](#stats), [`convert`](#convert) and [`picture`](#picture) take `--layer NAME` for a raster of a GeoPackage. The other
commands read a GeoPackage that holds a single raster, which needs no name: for one of several, `convert` makes a GeoTIFF file
first. [`edit`](#edit) and [`overviews`](#overviews) change a file, so they refuse a GeoPackage and say so.
While another program has not finished writing its changes to it, it is refused: close it there first.

KML, KMZ and GPX files are listed and read in the same way, and `format` names them. Each folder of a KML or KMZ that holds places
(`Placemark`) is a layer, named after its folders from the top, as in `Survey - Wells`; the places outside of any folder are a layer
named after the document, or else the file. A GPX has the layers `waypoints`, `routes`, `tracks` and `track_points`, those that it
has. Two layers of the same name are told apart by a number, as in `Wells (2)`. A KMZ is read from its `doc.kml`, or else the first
`.kml` at its top, without unpacking it. The columns are the `name`, `description`, `time`, `begin` and `end` of a place, and the
values of its `ExtendedData`. Heights count only where the file says `absolute`, and `altitudeMode` keeps what it says; those it says
are `relativeToGround` stand on the ground in the 3D view of the window. Nothing is
ever fetched: links are only counted. Coordinates are in WGS 84. A place takes the colours, the width of lines and whether it is
filled and outlined from its style in the same file (its own, or one that it names with `styleUrl`), which `picture` draws unless
another style is given. More than 1 GB of KML, also inside a KMZ, is an error.

A mission of a DJI drone (a KMZ with `wpmz/waylines.wpml` and no KML at its top, as DJI Pilot 2 and FlightHub 2 write) is read in the same way,
and `format` is `DJI mission`. Its layers, those that it has:

| Layer | What it holds, and its columns |
|---|---|
| `Routes` | A line for each route: `name`, `waypoints` (how many), `length` in metres on the ground (worked out from the waypoints), `lowest height`, `highest height`, `height from`, `assumes`, `speed` in m/s, `photos` (how often), `drone` |
| `Waypoints` | A point for each: `route`, `number`, `height`, `height from`, `assumes`, `speed` |
| `Survey area` | The outline, or the line that a strip follows: `name`, `kind` (as DJI calls it, such as `mapping2d`), `overlap along` and `overlap across` in percent |
| `Takeoff point` | The planned one: `name`, and `height` and `height from` when the file has a height that can be trusted |

Heights are in metres, and `height from` says what they count from: `the ellipsoid`, `the takeoff point`, `the ground`, or `unknown:` and DJI's name.
Those from the ellipsoid are the heights of the layer, whose coordinate system then says so (EPSG:4979); [`heights`](#heights) makes heights
above the sea of them. Those from the takeoff point are added to the height of the planned one, and `assumes` then says `takeoff at the planned
point`, since the drone counts from where it really takes off. When the file has no height for that point that can be trusted, they are only in the
columns. In a mission of several routes, each route and its waypoints have a colour of their own. A mission is only read: Geotiffy never changes one.

The pictures that a KML or KMZ lays on the ground (`GroundOverlay`) are its rasters, named after the overlay or else its picture, and
read as those of a GeoPackage: only read, in WGS 84, placed by their `LatLonBox` and turned by its `rotation`. A picture is a PNG, JPEG
or TIFF file inside the KMZ, or in the folder of the KML or below it. One elsewhere, at a web address, or placed by `gx:LatLonQuad`, is
listed, and opening it is an error that says why.

A table of text (`.csv`, `.txt`) is read as points, one for each row: `format` is `CSV`, and it never names a coordinate system. What stands
between its fields (commas, semicolons, tabs or spaces), whether its numbers have decimal points or decimal commas, and whether its first row
is a header are guessed from its rows. The columns of the place are known from the names in the header: `x`, `e`, `east`, `easting`, `lon`,
`long`, `lng` or `longitude`, then `y`, `n`, `north`, `northing`, `lat` or `latitude`, and for the height `z`, `h`, `height`, `elev`,
`elevation`, `ele`, `alt`, `altitude` or `level`, in small or capital letters. The other columns are the columns of the points.

- `--columns EAST,NORTH` or `--columns EAST,NORTH,HEIGHT`: the columns of the place, by their names in the header or counted from 1. Needed
  when there is no header, or when it does not name them or names two alike: the command then ends with exit code 1 and lists the columns.
- `--separator comma`, `semicolon`, `tab` or `spaces`, and `--decimal point` or `comma`: for when the guess is wrong.

Coordinates are plain numbers, as in `500010.5` or `-3,25`. A row with anything else there, or with too few fields, is no point: it is
left out and counted. A table without any point is an error. Text that is not UTF-8 is read as Windows-1252, as spreadsheets write it.

`table` holds `separator` and `decimal` in the words of the options, `header` (whether the first row is one), and the columns `east`,
`north` and `height`, counted from 1, with `null` for no height. These options are refused for other files.

More than 1 GB, as a file or in memory, is an error, as is a drawing that asks for more than a million copies of its blocks.

### How a file was made

With `--record`, every command that writes a GeoTIFF writes into it how it was made, and `info` shows it under "Made by". It is off
unless asked, since the names of the files read go wherever the file goes. In the window, it is "Record how files are made" in
File > Settings, and "About this file" in the "..." menu of a layer shows it; in Python, `record=True` and `raster.made_by`.

`made_by` holds:

| Field | Meaning |
|---|---|
| `program`, `version` | `Geotiffy` and its version |
| `tool` | The command, such as `convert`, `calculate`, `terrain`, `water` or `edit` |
| `date` | When, in UTC, as `2026-12-22T10:31:05Z` |
| `settings` | The settings of the tool in words, in its order: each with a `name` and a `value`, both text, such as `Compression` and `LZW`. They are for people to read, and their words can change between versions |
| `read` | The files read, each with its `name`, without its folders, and its own `made_by`, or `null` when it does not say |
| `more_read` | How many more files were read than are named: the first 100 are |
| `cut` | Whether the steps before this one were left out to keep the record short |

A record holds at most 20 steps, one inside the other, and 32,000 bytes: older steps are left out first. A file made without
`--record` does not carry the record of the file it was made from, and an edit saved without it takes the file's record out, since it
no longer says how the file was made. Overviews that `overviews` adds leave the record as it was.

## stats

Reads the whole file, part by part, so its size does not matter. Pixels that hold no data (the nodata value, NaN or an
infinity) or are fully transparent do not count.

`bands` holds, for each band: `pixels`, `pixels_with_data`, `lowest`, `highest`, `mean` and `standard_deviation`. The
last four are `null` when no pixel counts. The standard deviation is that of the pixels themselves (divided by their
number, as GDAL does). Values are those that the file stores, without a scale or an offset that it names.

- `--layer NAME`: the raster to read of a GeoPackage, KML or KMZ that holds several.
- `--histogram STEPS` adds `histogram` to each band: `pixels`, the number of them in each of so many equal steps from the lowest
  value to the highest, and `edges`, one more than there are steps. A value on an edge counts for the step that begins there,
  and the highest for the last one, as numpy does it. `null` when no pixel counts. 65,536 steps at most.
- `--values` adds `values` to each band: every `value` that occurs, in rising order, with its number of `pixels` and the
  `area` that they cover. `area_in_square_metres` is `true` when the file has a coordinate system. The area is then that on the
  ground, which a map in degrees or in Web Mercator shows larger or smaller. Otherwise it is in square units of the file.
  More than 100,000 different values are an error: those are better counted in steps.

## profile

The values of a band along a line: one place for each pixel that the line passes, and one for each of its corners.

- `--line X,Y,X,Y...`: its corners, as easting and northing, or longitude and latitude. Coordinates are those of the file, or of
  the system with the EPSG code in `--line-crs`. The sides are straight on a map in that system.
- `--band`: counted from 1, which is the default.
- `--csv`: a table with the columns `distance`, `x`, `y` and `value`, with commas between them.

Each place has the value of the nearest pixel, as a click on the map shows it: with the scale and the offset that the file names.
Where there is no data, and beside the raster, it is `null`, and empty in a table. A line has 100,000 places at most, so on a
longer one they lie further apart than the pixels.

In JSON, `points` holds the `distance` from the start, `x`, `y` and `value` of each place. `distance_in_metres` is `true` when the
file has a coordinate system. The distance is then that on the ground, along the line. `unit` is that of the values, or `null`.

`--line-of-sight` adds the line from an eye `--eye-height` above the ground at the first corner (1.6 when not given) to the top of
something `--target-height` above it at the last (0 when not given), both in the [unit](#units) of the heights, as in
[viewshed](#viewshed). The line lies lower towards its middle by as much as the earth curves between its ends, as the air bends light,
when the file has a coordinate system. Each place then has `sight`, the height of the line there, also as a column of the table, and
`line_of_sight` holds the `eye` and the `target` heights, `seen` (`true` when the ground nowhere rises above the line), and `hidden`,
the `from` and `to` distances of each stretch where it does. It needs heights under the first and the last corner.

## sections

Sections across a line, as for a road, a channel or a bank: one every `--every` along it from its start, and one at its end, each
`--width` wide, half on each side, and square to the line on the ground. A section on a corner of the line is square to both of its
sides. Distances are in metres on the ground when the first file has a coordinate system, and in its units otherwise.

- `--line X,Y,X,Y...`: the corners of the line, as in [profile](#profile). Coordinates are those of the first file, or of the system
  with the EPSG code in `--line-crs`.
- `--band`: the band of each file, counted from 1, which is the default.
- `--drawing sections.dxf`: a drawing of the sections, each flat and at true scale, one under the other from the first: the distance
  across to the right and the height up, in metres when the distances are. Each file is a layer named after it; the layer `SECTIONS`
  holds, for each section, its name with how far along the line it lies, a line at a round height under it with that height (the
  datum), and a line up from where it crosses the line. Not over a file that exists, unless with `--overwrite`.
- `--csv`: each place of each section with its values: `section` (counted from 1), `along`, `offset`, `x`, `y`, and a column for
  each file, named after it.

Each section has places as far apart as the smallest pixels of the files, and each place the value of the nearest pixel, as in
[profile](#profile). `offset` is how far to the right of the line a place lies, looking along it, and negative to its left. Beside a
file and where it has no data, the value is `null`, and empty in a table. A line can have at most 10,000 sections. Sections that cross
each other, where the line bends sharply for their width, give a note on stderr.

With two files, the second is compared with the first, as in [change](#change): in each section, the area where it lies lower (cut)
and where higher (fill), as drawn, in square metres; between sections, their mean times the distance between them (the method of
average end areas); and as a check, the cut and fill of every pixel in the strip that the sections cover, from the first to the last.
The two differ where the ground changes sharply between sections, which the sections do not see.

In JSON:

- `files`, `band`, `units` (of the values of each file, or `null`), `in_metres`, `length` (of the line), `every`, `width`.
- `crossing`: the pairs of sections, by their numbers, that cross each other.
- `sections`: for each, its `number`, `along`, the `x` and `y` where it crosses the line, its `left` and `right` ends as `[x, y]`, and
  `points`, each with its `offset`, `x`, `y` and the `values` of the files in their order. With two files, also `cut_area`,
  `fill_area` and `without_data`, the width where one of the files has no data.
- `volumes`, with two files: `cut`, `fill` and `net` from the sections, and `grid_cut` and `grid_fill` from the pixels.

## sample

The values of a band at points, and with heights in the points, how far a surface lies from them: to check a surface against points
that were surveyed on the ground.

- The points: a table of text (`.csv`, `.txt`), read as [info](#info) reads it, with `--columns`, `--separator` and `--decimal` when
  the guess is wrong, or a file of points: GeoJSON, a Shapefile, a GeoPackage, KML, KMZ or GPX (`--points-layer NAME` names the layer
  of a file that holds several). Every corner of a feature of points is a point; lines and polygons are left out. A column called
  `name`, `id`, `point`, `label`, `pt`, `station`, `number` or `no`, or else the first that holds text, names each point.
- `--crs EPSG`: the coordinate system of points whose file names none, as a table's. Without it they are taken to be in that of
  the raster. A file that names one keeps it, and a note on stderr says so.
- `--band`: counted from 1, which is the default.
- `--csv`: a table with the columns `name`, `x`, `y`, `height`, `surface` and `difference`, or without heights in the points only
  `name`, `x`, `y` and `value`.
- `--report FILE.html`: a report of the check, in one HTML file that loads nothing from elsewhere and can be sent as it is. It gives
  the numbers of the summary, the hints, the coordinate system and the height system that each file names, or that it names none,
  a picture of the surface with the points in the colours of their differences, and a table of the points, the furthest first (at most
  1000). It needs points with heights. `--allowed RMSE` is the largest RMSE allowed, in the unit of the surface, and the report then
  says whether it is met; without it the report gives no verdict. `--overwrite` replaces the file if it exists.
- `--units metric|us`: what the report shows sizes in, heights too: metres, hectares, cubic metres and tonnes, or feet, acres, cubic yards
  and tons of 2000 pounds. Without it, metric, with heights in the unit of the surface. What the command prints stays the same.

Each point takes the value between the middles of the four pixels around it, weighed by how near they are, as GDAL's bilinear
interpolation does, with the scale and the offset that the file names. A band of whole numbers, which may be classes, gives the value
of the nearest pixel instead. A point on a pixel without data has none; a pixel around it without data, or beside the raster, does not
count. `x` and `y` are in the coordinate system of the raster.

The difference is the height of the surface less that of the point: above 0 where the surface lies higher. The heights of the points
are taken to be in the [unit](#units) of the surface. When the files name different systems for their heights, such as one above the
ellipsoid and one above the sea, a note on stderr says so: [heights](#heights) converts them. The report says it too.

In JSON, `file` is the surface and `points_file` the file of the points. `points` holds the `name`, `x`, `y`, `height`, `surface` and `difference` of each point, `null` where there is none. `outside`,
`on_no_data` and `without_height` count the points beside the raster, on pixels without data and without a height. `summary`, `null`
when no point could be compared, holds `count`, `mean` (the offset of the surface), `standard_deviation` (from the mean, divided by
one less than the count), `rmse`, `mean_absolute` and `largest`, the point furthest from the surface, counted from 0 in `points`, the
first of several as far.

`hints` says what may explain the differences, each with its `kind`, its numbers and a `text` to show:

| `kind` | When | Numbers |
|---|---|---|
| `shift` | The surface lies above or below the points by nearly the same everywhere: the mean is more than three times the standard deviation, over 3 points or more | `offset`, the mean |
| `geoid` | Such a shift that comes within 2 m of the height of the world's geoid, EGM2008, above the ellipsoid at the middle of the points, where it is 3 m or more: one has heights above the ellipsoid, the other above the sea. It takes the place of `shift`. The program carries the geoid | `offset`, and `geoid` in the unit of the surface |
| `feet` | The heights of the surface are about 0.3048 times those of the points, or the other way round (within 2%, as a median over 3 points or more whose heights are 1 or more from 0). It takes the place of the others but `outside` | `surface_in_feet`, `ratio` |
| `outside` | More than half of the points lie beside the raster: they may be in another coordinate system | `outside`, `of` |
| `tilt` | The differences grow from one side of 6 points or more to the other, by more than three times what is left after a plane is fitted to them, which is less than half the standard deviation | `change` across the points, and `bearing` in degrees from north, clockwise, towards where they grow |

## clearance

How far the routes of a drone mission are above a surface at their lowest, and where. Other lines with heights work too, such as wires in a
KML or a GeoPackage.

```
geotiffy clearance surface.tif flight.kmz
```

- The lines: a mission of a DJI drone, whose layer `Routes` is taken, or a file of lines. `--layer NAME` names the layer of a file that holds
  several, and `--crs EPSG` the coordinate system of a file that names none.
- `--surface-heights HEIGHTS`: what the heights of the surface count from, when its file does not say it: `ellipsoid`, a model such as
  `EGM2008` or `GEOID18`, or the EPSG code of heights such as `5703`, as for [heights](#heights). A mission above the ellipsoid or the takeoff
  point needs it. What the file says counts more, and a note on stderr says so.
- `--download`: gets a model that is needed and not on this computer, as [heights](#heights) does.
- `--band`: counted from 1, which is the default.
- `--csv`: a table with the columns `name`, `lowest clearance`, `x`, `y`, `along`, `height`, `ground`, `length`, `without ground` and
  `without height`.

Each line goes straight from corner to corner, and the ground is looked at every half pixel below it, in the nearest pixel, since it can rise
between two waypoints. (Below more than 50 million places in all they lie further apart, and `every` says how far.) A mission whose heights are
above the ground (`realTimeFollowSurface`) is as far above the surface as it was planned. Heights above the takeoff point are counted from the
planned one, and a note says so: the route moves up or down with the real one. When a file of lines does not say what its heights count from, as
KML does not, they are taken to count from the same as those of the surface, with a note.

This checks the plan, not the flight: a drone may cut its turns, and drifts, and the ground may have changed since the survey.

In JSON, `file` is the surface and `lines_file` the file of the lines. `routes` holds for each feature with lines its `name`, its `length` on the ground, `without_ground` and `without_height` (how much of the
length was not checked, since the surface or the line has no height there), `follows_ground`, and `lowest`, `null` when nothing could be checked:
`clearance` in metres (below 0 where the line is below the ground), `x` and `y` in the coordinate system of the surface, `along` from the start
of the line, and `height` and `ground` in metres, both counted from what the surface counts from. Lengths are in metres where `in_metres` is
true, or else in the units of the surface. `notes` says what is taken for granted.

## zones

Numbers about the values in each of several zones. Either one is needed:

- `--polygons FILE`: each polygon of a file is a zone: GeoJSON, a Shapefile, a GeoPackage, KML or KMZ. A DXF drawing is refused,
  since it never says which coordinate system it has. `--polygons-layer NAME` names the layer of a file that holds several, as
  [info](#info) lists them. Points and lines beside the polygons are left out, and a note on stderr says how many. A pixel belongs
  to a zone when its middle lies inside. Where polygons lie over each other, a pixel counts for each of them. `--name COLUMN` says
  which column of the file names them. Without it they are called by the number of their feature in the file, 1, 2 and so on,
  which counts the features left out too.
- `--zones FILE`: the pixels with the same value in another raster are one zone, such as a class. It may have other pixels or
  another coordinate system: it is brought onto the pixels of the first file, each of which gets the nearest value. `--zones-band`
  is its band. 100,000 zones at most. A rotated first file is brought onto an upright grid, so its values are then interpolated.

- `--band`: the band to sum up, counted from 1, which is the default.
- `--values`: also the area of each value in each zone, for a band of whole numbers such as classes. The text gives it below the zones, in
  square metres, or in square units of the file. A band of fractions, or zones with more than 5 million different values together, is
  refused.
- `--csv`: a table with commas, with the same names as in JSON. With `--values`, a row for each value in each zone instead: `zone`,
  `value`, `pixels`, `area` and `percent`.

In JSON, `zones` holds for each: `zone` (its name, or the value), `pixels`, `area`, `area_without_data`, `sum`, `mean`, `lowest`,
`highest`, `standard_deviation`, and for whole numbers `most_common`, the lowest one when there are several. Pixels without data
only count in `area_without_data`, as does the part of a polygon beside the raster, which is measured as one area however often its
outline crosses itself. Values are those that a click on the map
shows: with the scale and the offset that the file names. `area_in_square_metres` is as in [stats](#stats). `most_common` is `null`
for all when the zones hold more than 5 million different values together. `left_out` is how many features without polygons were
left out, or `null` without `--polygons`. With `--values`, each zone also holds `values`: for each value in it, from the lowest up, its
`value`, `pixels`, `area`, and `percent` of the zone's `area`, which is that with data.

## volume

How much lies above a base and how much is missing below it, as for stockpiles, pits and earthworks. The base is one of:

- `--level HEIGHT`: the same height everywhere, in the unit of the surface.
- `--base plane|lowest|mean`: from the heights along the outline. `plane` is the tilted plane that comes closest to them, for a pile
  on a slope.
- `--against FILE`: another surface, such as the ground or an earlier survey, with `--against-band`. It is brought onto the pixels
  of the first file, or onto an upright grid if that one is rotated. The two may have other units.
- `--between LOW,HIGH`: two heights, for the whole file. It gives the area where the heights lie from the one to the other (as the
  window's "Show only values between two limits" shows them), what lies above the lower one and what is missing below the upper one, which is
  what `--level` gives for each. Without `--outline` and `--polygons`.

Where to measure:

- `--outline X,Y,X,Y...`: its corners, as in [profile](#profile), with `--outline-crs`.
- `--polygons FILE`: each polygon on its own, with a base of its own, and `--polygons-layer` and `--name` as in [zones](#zones).
- Without either, the whole file. `--base` needs one of them.

`--band` and `--csv` are as in [zones](#zones).

- `--density T/M3`: also the tonnes, from this density in tonnes for each cubic metre. The surface must be in metres (`in_metres`).
- `--report FILE.html`: a report of the piles, in one HTML file that loads nothing from elsewhere and can be sent as it is. It needs
  `--outline` or `--polygons`. It gives the volume of each pile above every base side by side (the plane, lowest and mean of its rim,
  and the `--level` or `--against` asked for), with the tonnes when `--density` is given. For each of the first 50 piles, it shows a
  table, a picture of the pile with its outline, and a section along its longest axis. `--overwrite` replaces the file if it exists.
- `--units metric|us`: what the report shows sizes in, heights too: metres, hectares, cubic metres and tonnes, or feet, acres, cubic yards
  and tons of 2000 pounds. Without it, metric, with heights in the unit of the surface. What the command prints stays the same.

In JSON, `volumes` holds for each outline: `outline` (its name), `above`, `below` (not negative), `net` (the first without the
second), `area`, `area_without_data`, `base_lowest` and `base_highest` in the unit of the surface, and `outline_with_data`: how much of
the outline, from 0 to 1, has the heights that the base follows from. With `--density`, also `above_tonnes`, `below_tonnes` and
`net_tonnes`, which are otherwise `null`, and the top level holds `density`. `in_metres` is `true` when the file has a coordinate system.
`left_out` is as in [zones](#zones).
Volumes are then in cubic metres and areas in square metres on the ground, also for a map in degrees. Otherwise a height counts as it
is, and areas are in square units of the file.

With `--between`, the JSON holds `lower`, `upper`, `area`, `above_lower` and `below_upper`, besides `file`, `band`, `unit` and
`in_metres`. The volumes are `null` when the file has a coordinate system and the band names a unit that is not one of length, such as `%`: the
area is then all there is.
A table has the same names.

<a id="units"></a>
**Units of heights.** Heights count in the unit that the band names. If it names none, they count in feet where the coordinate system is in
feet, as those of US state planes are, which a note on the error output and `unit` in JSON say, and as metres everywhere else. Known are metres, decimetres,
centimetres, millimetres and kilometres, and inches, feet, yards, fathoms and miles, also those of the US survey, in short or in
full. Any other unit is an error, here and in `terrain`, since a guess could be wrong without anyone noticing: `edit --unit`
changes what the file names.

## water

How much water a hollow holds: water from a place runs down the steepest way to the bottom of the hollow it reaches, and rises there,
over the lowest ground at its shore first, until it would run out. That is the height at which the hollow spills over: over a pass into
lower ground, off the edge of the file, or into ground without heights. It is the water a hollow holds, not a flood: no rain, no flow and
no time.

- `--at X,Y`: the place, as easting and northing, or longitude and latitude, in the coordinates of the file or of the system with the
  EPSG code in `--at-crs`. In the hollow, or above it on the slope.
- `--level HEIGHT`: the height of the water, in the unit of the heights. Without it, the height at which the hollow spills over. A level
  above that spreads over the spill to all the ground below it that the water reaches, as in a bathtub, and a note on stderr says that
  real water would run out at the spill height.
- `--least-depth DEPTH`: a hollow less deep than this, in the unit of the heights, is passed over: the water fills it and runs on over
  its pass, down to the next one, as on the ground of a survey with many small ones. 0.1 when not given, and 0 keeps every hollow.
- `--depths FILE`: writes the depth of the water as a GeoTIFF file of 32-bit floats, with no data where it is dry, in the unit of the
  heights. `--overwrite` replaces that file if it exists, and `--record` writes into it how it was made, as in [convert](#convert).
- `--band`: the band of the heights, counted from 1, which is the default.
- `--csv`: the area and the volume under each level, evenly spaced from the bottom up to the water (or to the spill height when that is
  higher), with the columns `level`, `area` and `volume`.

The water is worked out at full detail while it reaches at most about 40 million pixels, and somewhat fewer when it spreads thinly over
a large area. Past that it is worked out on cells of 2 x 2 pixels or more, and a note on stderr says so.

In JSON, `ground` is the height at the place given. `bottom` holds `x`, `y` and `height` of the lowest point of the hollow, and `spill`
holds `x`, `y` and `height` of where it spills over, with `outlet`: `pass`, `edge` or `no data`. Places are in the coordinates of
`--at`. `holds_water` is `true` when the hollow holds the water up to the place given, at least as deep as `--least-depth`; when
`false`, water from the place runs out at the spill, and the water is what it fills on its way. `level` is the height of the water,
`area` the area under it, `volume` its volume, `deepest` and `mean_depth` the greatest and the mean depth (`null` without water) in
the unit of the heights, and `reduction` how many pixels each cell spans across and down, 1 at full detail. `curve` holds the `level`,
`area` and `volume` of each of 200 levels, as in the table, and is empty when the water has no depth. `in_metres` is as in [volume](#volume): areas are then in square metres and
volumes in cubic metres on the ground, also for a map in degrees, and heights count in their [units](#units). Otherwise areas are in
square units of the file, and volumes are areas times heights.

## ponds

Every place where water stands after rain on the surface of a drone survey, as if each hollow were full: how deep it is, how large, how much it
holds, and what holds it there. Trees and all else that stands on the ground are taken off first, and buildings stay, since water runs around them
([ground](#ground) with `--keep-buildings`). It is a look at the shape of the ground, and no study of its drainage: no drains
but those given, and no time. With `--rain`, so much rain falls in place of filling each hollow.

- The second file, if given, gets a polygon around each pond, with the columns `number`, `place`, `depth`, `level`, `area`, `volume`, `drains`, `unseen`,
  `held_by` and `rise`, which mean what they do in JSON below: GeoJSON, a Shapefile or a GeoPackage, by the ending. After them come `state`, `measured`, `on_path` and
  `note`, which say what was seen on site and are empty without `--checked`. It is not written when there is no
  pond, which a note on stderr says. `--overwrite` replaces it, and the file of `--report`, if they exist: it is refused when neither is given.
- `--kinds FILE`: what stands on the ground, such as a corrected file of [not-ground](#not-ground) with `--kinds`: 2 for buildings, and 1 for trees and all else.
  Without it, that is worked out, with `--window`, `--slope`, `--threshold`, `--scalar` and `--cell` as there.
- `--as-is`: the heights are those of the ground already, and nothing is taken off.
- `--drain X,Y`: a place where water leaves, such as a drain or a gap in a kerb. It counts for the lowest place within 30 cm. It can be given more
  than once, in the coordinates of the file or of the system with the EPSG code in `--drain-crs`.
- `--least-depth METRES` and `--least-area M2`: smaller ones are only counted. 0.02 and 0.25 when not given, since the surface of a survey has many small hollows
  that are only its noise.
- `--rain MM`: lets so many millimetres of rain fall (25.4 are an inch). Each hollow gets that of the land that drains to it. A full one runs over into the
  next, and two full ones side by side become one. All of it falls at once, and nothing is said about how long it takes to get there.
- `--soaks PERCENT`: how much of the rain on soft ground, such as a lawn, soaks in. It is your own estimate: it depends on the soil and on how wet it is. Rain that
  fell elsewhere and runs over soft ground does not soak in, and neither does water that stands. Where the ground is soft is said by one of:
  - `--picture FILE`: a picture in colour, such as the orthophoto of the survey. What is green is soft, as [soft-ground](#soft-ground) finds it.
  - `--soft FILE`: a raster with data other than 0 where the ground is soft, such as a corrected file of soft-ground.

  A roof is never soft.
- `--checked FILE`: a layer of ponds that says what was seen on site, such as the one that the job "Find standing water" saves, or a result of this command filled in
  by hand. Its columns are `state` (`confirmed`, `not there`, or empty; capitals do not count, and another word is an error), `measured` (how deep the water was, in the unit
  of the heights), `on_path` (1 where people walk, so that ice is a danger) and `note`. Each pond gets what the layer says at its place, not by its number: numbers change
  with a drain or another survey. A place that lies in no pond is counted, which a note on stderr says. `--checked-layer NAME` names the layer of a file with several.
- `--report FILE`: writes a report into one HTML file that loads nothing from elsewhere: a map of the ponds with their numbers, what was set, a table for each group with
  what was seen on site, the places for ice (the ponds on a path), what nobody has seen from above, and what was looked for on site and is not there, which is left out
  of the sums. The map lies over `--picture`, which may then come without `--soaks`, and else over the surface in grey. `--units us` has it show inches, feet and gallons.
  It names no folder.
- `--band`: the band of the heights, counted from 1, which is the default.

With `--rain`, the file gets a polygon around each body of water that stands then, and one column more: `share`, how full its pond is, from 0 to 1. `depth`, `level`, `area` and
`volume` are those of that body, and `number` is that of its pond, which can hold more than one until it is full. Those smaller than a pond has to be are left out.

Without `--json`, it lists the 20 that hold the most.

In JSON, `ponds` holds for each, the one that holds the most first:

- `number`, from 1.
- `place`: `ground`, `building` when it is within half a metre of a building, or `roof`.
- `deepest`, with `x` and `y`, `depth` there and `level`, the height of the water, in the unit of the heights.
- `area` under the water and its `volume`, and `drains`, the area that drains into it and through it. `in_metres` is as in [volume](#volume).
- `spill`: the `x` and `y` where it runs over.
- `unseen`: how much of its area the survey has not seen, from 0 to 1. That is what lies under trees, where the ground is filled in from around, and within 2 m of
  the edge of the survey, where heights are weak. Such a pond may not be there, and there may be others.
- `held_by`: what holds the water where it runs over, or `null` where that was not seen. `kind` is `step` for an edge, such as a kerb, the lawn beside a path
  or the next slab, and `rise` for ground that rises gently. `height` is how much, in metres: the edge at once, or the ground over the last half metre. A
  step of less than 1.5 cm counts as a rise, and so does every step when pixels are wider than 10 cm.

- `after_rain`: with `--rain`, what stands in it then, and `null` without: `volume`, `share`, how much of what it holds that is, from 0 to 1, `depth` at its deepest and `area`
  under water. All else says what the pond is when it is full.

- `seen`: with `--checked`, what the layer says at this pond, and `null` where it says nothing: `state` (`confirmed`, `not there` or `null`), `measured`, `on_path` and `note`.

`not_found`, which is there with `--checked` only, counts the places of the layer that lie in no pond. `smaller` counts those left out, and `unit` is that of the heights. `rain` is `null` without `--rain`, and otherwise holds `millimetres`, `soaks_percent` and what became of the
rain, as volumes: `fell`, on all of the survey that has heights, is the sum of `soaked`, `left` (over the edge of the survey, into a drain, or into ground without heights), `stands`
(in the ponds) and `elsewhere` (in the smaller hollows).

## findings

What was found on a site, whatever found it, kept in one file: each finding with its place, how serious it is, what is to be done about it and who does it. The file
is a GeoPackage with a layer `findings` of points, so every program for maps opens it, and so does Geotiffy as a layer like any other. Without an option, the
command lists its findings.

- `--new`: makes the file, with no finding yet. `--crs EPSG` says which coordinate system the places are in. A file that is there is only replaced with `--overwrite`.
- `--add`: adds a finding at `--at X,Y` with `--title TEXT`. The place is in the coordinates of the file, or of the system with the EPSG code in `--at-crs`.
  `--at-photo PHOTO` in place of `--at` takes the place from a photo that says where it was taken, as those of phones and drones do. The finding gets that photo, and
  the day of the photo unless `--found` says another.
- `--change NUMBER`: changes the finding with that number in the list. What is given takes the place of what it has, and all else stays.
- `--remove NUMBER`: takes it away. Those after it move up, so their numbers change.
- What a finding has, for `--add` and `--change`:
  - `--kind WORD`: what kind of thing it is, such as water or thermal, in your own words.
  - `--level LEVEL`: how serious it is, one of the levels of the file. Capitals do not count. `none` takes it away.
  - `--state open|fixed|"checked again"`: what has become of it. A new one is open.
  - `--to-do TEXT` and `--who TEXT`: what is to be done, and who does it.
  - `--measured NUMBER` and `--limit NUMBER`, both in `--unit UNIT`, such as `in`, `mm` or `%`: what was measured, and the limit for it. `none` takes one away.
    `--measured-by survey|site` says where the measurement is from: the survey, or the site, with a tape, which reads a low step more exactly. `--limit-is "at most"|"at least"`
    says on which side the measurement passes, and `--limit-from TEXT` names the rule or the document that the limit is from. Geotiffy knows no rules: which one holds at a
    place is yours to say.
  - `--found DAY`, as `2027-01-31`, and `--note TEXT`.
  - `--new-page yes|no`: whether it begins a page of its own in a report.
  - `--photo PHOTO`, as often as there are photos: a JPEG or PNG picture of the finding. It is copied into a folder beside the file, `site-photos` for `site.gpkg`,
    and the original stays as it is. A photo that the folder has already is not copied again, and one with the name of another picture there gets a number behind
    its name. `--remove-photo NAME`, with `--change`, takes one from the finding by its name in the list; its copy stays in the folder. HEIC pictures are not read:
    save them as JPEG first.
- `--levels A,B,...`: the levels of the file in your own words, from the least serious to the most. A new file has `Watch`, `Repair`, `Urgent` and `Safety hazard`. There are
  at most 12. A level that findings have must stay: `--rename-level OLD=NEW` gives it another word, in the list and in every finding that has it.
- `--surveyed DAY`, `--equipment TEXT` and `--conditions TEXT`: what is known about the survey that the findings are from, which goes with them as evidence.
- `--report FILE.html`: writes the report of the findings for whoever has to act on them, as one page for a browser that holds everything and runs no script: how many findings
  each level has, a map with their numbers, a list, and then each finding with its photos. `--report-title TEXT` stands at its top in place of "Findings", and `--under RASTER`
  is what the map shows under the numbers, such as the orthophoto. Printed, or saved as a PDF from the browser, the report sets its own pages: the summary comes first, and
  `--per-page 1`, `2` or `fit` says how many findings a page holds, which is as many as fit unless said. A finding with `--new-page yes` begins a page, and none is cut in two
  unless it is longer than a page. With `2`, the photos stand beside what is known of the finding; one with much text or more than two photos can still need more than half a page.
  A photo goes into the report as its pixels alone, no larger than paper needs: where it was taken, the camera and all else that the file of the photo holds stay behind.
- `--csv FILE.csv`: writes the findings as a table for a spreadsheet, a row for each, with the columns below (`passes` as `yes` or `no`), `number`, `x`, `y` and, where the file says what its coordinates
  are, `longitude` and `latitude` in degrees of WGS 84. A text that a spreadsheet would take for a formula begins with an apostrophe.
- `--overwrite` lets `--report` and `--csv` replace a file that is there. Neither ever replaces the file of findings or the raster.
- `--drop-others`: a file that another program has given columns of its own, or other layers, tables or styles, is listed as it is, but a change writes the file anew with the findings alone, and is refused without this.

A change is written to a new file, which is read back and only then takes the place of the old one. The columns of the layer are `title`, `kind`, `level`, `state`, `to_do`,
`who`, `measured`, `unit`, `measured_by`, `limit`, `limit_is`, `limit_from`, `passes` (1 or 0, worked out from the measurement and its limit, and empty without one of them),
`found`, `note`, `new_page` and `photos`, the names of its photos, one on each line. A file that is typed by hand needs `title` and a point for each finding, and no more.
A state or a number that cannot be read is an error that names the finding and the column.

In JSON, which also follows a change:

- `file`, `crs` (`name` and `epsg`, or `null`) and `levels`.
- `report` and `csv`: the files that were written, or `null`.
- `survey`: `surveyed`, `equipment` and `conditions`, each empty when not known.
- `not_kept`: what the file holds that is not of findings: columns by their names, and other tables and layers as `table` and the name.
- `findings`, each with `number`, from 1, `x` and `y`, and what the columns hold, under their names: texts are empty when there is none, and `level`, `measured`, `limit`,
  `measured_by`, `limit_is` and `passes` are `null`. `new_page` is `true` or `false`, and `photos` a list of names in `photo_folder`. `photos_gone` lists those of them
  whose copy is not there any more.
- `photo_folder`: the folder of the photos, beside the file.

## viewshed

What can be seen from a place: for the ground around an eye above it, how high a thing standing there must be for the eye to see
its top. It follows the curvature of the earth, and the air that bends light a little around it, when the file has a coordinate
system, as GDAL's viewshed does. Ground without heights hides nothing, and is neither seen nor unseen.

- `--at X,Y`: the place of the eye, as in [water](#water), with `--at-crs`.
- `--eye-height HEIGHT`: how high the eye is above the ground there, in the [unit](#units) of the heights. 1.6 when not given, as for
  a person standing.
- `--target-height HEIGHT`: how high what is looked at stands above the ground, in the unit of the heights. Ground counts as seen where
  a thing that high is seen. 0 when not given, for the ground itself.
- `--as-far-as METRES`: how far the eye looks, on the ground, or in units of the file without a coordinate system. Without it, over
  the whole file.
- `--seen FILE`: writes what is seen as a GeoTIFF file of bytes: 1 where it is, 0 where it is not, and no data (255) beyond the distance
  and where there are no heights.
- `--heights-needed FILE`: writes how high a thing must be to be seen, as a GeoTIFF file of 32-bit floats in the unit of the heights:
  0 where the ground itself is seen, no data beyond the distance and where there are no heights. `--overwrite` replaces those files if
  they exist, and `--record` writes into them how they were made, as in [convert](#convert).
- `--band`: the band of the heights, counted from 1, which is the default.

Both files cover the ground that the eye looks over, on the pixels of the heights. Past about 25 million pixels it is worked out on
cells of 2 x 2 pixels or more, and the files have those cells; a note on stderr says so.

In JSON, `eye` holds the `x` and `y` of the eye, in the coordinates of `--at`, the height of the `ground` there and the `height` of the
eye above it. `target_height` and `as_far_as` (`null` for the whole file) are as given, `seen_area` and `unseen_area` are the areas of
the ground looked over that is seen and that is not, and `reduction` is as in [water](#water). `in_metres` is as in [volume](#volume):
areas are then in square metres on the ground. Otherwise they are in square units of the file.

## flow

Where water runs over the whole file, at its own pixels: the heights with every hollow filled, the direction in which water leaves each
pixel, how much ground drains through it, the streams, and the basins they drain. And from one place, the way water takes from there, and
for another, the land that drains to it. Give at least one of the files, or a place.

```
geotiffy flow ground.tif --drained drained.tif --directions directions.tif
geotiffy flow ground.tif --streams streams.gpkg --stream-area 5 --basins basins.tif --basin-outlines basins.gpkg
geotiffy flow ground.tif --path-from 512300,4103650 --path path.gpkg --drains-to 513120,4102980 --snap 10 --watershed watershed.gpkg
```

Hollows are filled first, up to where each would spill over, so that all water runs off somewhere. Water then goes from each pixel to
the one of its eight neighbours down which it falls most steeply, which counts the distance to a corner as longer. Over level ground,
filled hollows included, it takes the shortest way to lower ground and turns away from higher ground, so that it does not run in a
circle. It leaves the file at its edge and where there are no heights. Files of any size are worked on in tiles; the parts that wait are
kept in a folder beside the first file to be written while they do not fit in memory, and removed at the end. For a place, the flow is
kept while the places are answered, in the folder for temporary files of the system for what does not fit, which takes about 9 bytes a
pixel there.

- `--filled FILE`: writes the heights with their hollows filled, as a GeoTIFF file in the unit of the heights: of 64-bit floats when the
  heights have more digits than 32-bit floats hold, otherwise of 32-bit floats.
- `--directions FILE`: writes the direction of flow from each pixel as a GeoTIFF file of bytes, with the codes of ESRI's D8: 1 to the
  east, 2 to the south-east, 4 to the south, 8 to the south-west, 16 to the west, 32 to the north-west, 64 to the north and 128 to the
  north-east. 0 is where water leaves the file, and no data (255) where there are no heights.
- `--drained FILE`: writes the area that drains through each pixel, its own included, as a GeoTIFF file of 32-bit floats: in square
  metres on the ground when `in_metres` is `true`, below, otherwise in square units of the file. No data where there are no heights.
- `--streams FILE`: writes the streams, the pixels that drain at least `--stream-area`, as lines to GeoJSON, a Shapefile or a GeoPackage,
  by the ending of the name. Each line runs from where a stream begins, or where two meet, to where it meets another or leaves the file,
  from the centre of one pixel to the next; a line that meets others ends at the first pixel of the line that leaves the join. Each has
  `strahler`, its order (Strahler, 1957: 1 where nothing joins it, and one more where two of the same order meet), `drains`, the area that
  drains through its last pixel, in the unit of `--drained`, and `length`, on the ground in metres when `in_metres` is `true`. A stream of
  one pixel that leaves the file at once has no line.
- `--stream-area HECTARES`: the least area that streams drain, and the outlet of a basin. At first that of about 1000 pixels, rounded to
  1, 2 or 5 times a power of ten hectares. Where `in_metres` is `false`, a hectare is 10 000 square units of the file. When no pixel drains
  that much, it is an error that says the most that one does.
- `--most-streams COUNT`: more lines are refused, 1 000 000 unless given, as `polygons` refuses more polygons.
- `--basins FILE`: writes a GeoTIFF file of 32-bit whole numbers: for each pixel, the number of its basin, the land that drains to one
  outlet where water leaves the file and that drains at least `--stream-area`. Basins are numbered from 1 in the order of their outlets,
  row by row. Land that drains elsewhere, such as the narrow strips along the edge that drain straight out of it, has 0, which is no data.
- `--basin-outlines FILE`: writes a polygon around each basin, with its number as `DN`, as `polygons` writes them: to GeoJSON, a
  Shapefile or a GeoPackage, where the layer is called `basins` (and that of `--streams` is called `streams`). Pixels of a basin that
  touch only at a corner lie in one polygon.
- `--path-from X,Y`: the place where the water starts, as easting and northing, or longitude and latitude, in the coordinates of the file
  or of the system with the EPSG code in `--at-crs`. The water is followed from pixel to pixel, as the directions above go, to where it
  leaves the file. On the way it fills the hollows that the filling raised, and runs on over each once it is full.
- `--path FILE`: writes that way as a line, from the middle of one pixel to the next, to GeoJSON, a Shapefile or a GeoPackage, where the
  layer is called `downhill`, with its `length` and its `drop`, as in JSON below.
- `--least-depth DEPTH`: the hollows on the way that are at least this deep, in the unit of the heights, are named: 0.1 unless given, as in
  [water](#water). The first of them is where water first gathers.
- `--drains-to X,Y`: the place whose watershed is found, the land that drains to it, given as `--path-from` is.
- `--snap PIXELS`: moves that place first onto the pixel within so many pixels of it that most drains to, so that a place beside a stream
  finds the stream's watershed; the nearest of those that drain as much. 0 unless given, and at most 1000.
- `--watershed FILE`: writes a polygon around the watershed, with its `area`, to GeoJSON, a Shapefile or a GeoPackage, where the layer is
  called `watershed`. Pixels that touch only at a corner lie in one polygon.
- `--at-crs EPSG`: the coordinate system of the places, when it is another than that of the file.
- `--overwrite` replaces those files if they exist. The same file cannot be given twice, and none can be the file of the heights.
- `--record` writes into the GeoTIFF files how they were made, as in [convert](#convert).
- `--band`: the band of the heights, counted from 1, which is the default.

In JSON, `file`, `band` and `unit` are as in [water](#water), and `filled`, `directions` and `drained` are the files written, or `null`.
`raised` is how many pixels the filling raised, and `deepest` by how much at most, in the unit of the heights. `largest_drained` is the
most ground that drains through one pixel, `null` when none of `--drained`, `--streams` and the basins is asked for. `in_metres` is as in
[volume](#volume). `tiles` is how many tiles the file was worked on in. `streams`, `basins` and `basin_outlines` are those files, or `null`;
`stream_area` is the least area that streams drain, in the unit of `largest_drained`, `stream_lines`, `basin_count` and
`outline_count` are how many lines, basins and polygons there are, and `highest_order` is the highest order of a stream; each is `null`
when it was not asked for.

`downhill` is `null` without `--path-from`. Otherwise `file` is the file of `--path`, or `null`; `start` and `end` have the `x` and `y` of
the middle of the first and of the last pixel, in the coordinates of the places, and their `height`; `end` also has `outlet`, `"edge"`
where water leaves the file at its edge and `"no data"` where it runs into ground without heights. `length` is how far it runs, on the
ground in metres when `in_metres` is `true`, `drop` how much lower it ends, and `points` how many points the line has. `hollows` lists the
hollows named, in the order the water reaches them: `x` and `y` of their deepest pixel, their `depth` there and `level`, the height of
the water when it is full, in the unit of the heights, their `area` under water, in the unit of `largest_drained`, `along`, how far along
the way the water reaches it, and `whole`, `false` for a hollow too large to measure whole, which is then at least that deep and that large.

`watershed` is `null` without `--drains-to`. Otherwise `file` is the file of `--watershed`, or `null`; `x` and `y` are the middle of the
pixel it drains to, `moved` how many pixels the place was moved onto it, `area` its area, in the unit of `largest_drained`, and `pixels`
how many pixels it covers.

## compare

Whether two files hold the same, and by how much their values differ. The exit code is 0 when they are the same, 3 when they differ, and
1 when they could not be compared, as for a damaged file.

```
geotiffy compare old.tif new.tif --tolerance 0.02
```

**The same** are files with the same size, place, coordinate system and number of bands, when every pixel has data in both or in neither, and
no two values lie further apart than `--tolerance`, which is 0 unless given. Compression, metadata, names, units, the kind of number and the
value for no data do not count. The last three are printed where they differ.

- Values are those that the bands stand for, with their scale and offset. Differences are the second file less the first.
- The same place means that no corner lies more than a hundredth of a pixel away.
- An infinity counts as no data, as in `stats`.
- With a tolerance, the rounding of the files is forgiven too, by at most a tenth of the tolerance: 100.02 less 100 is a little more than 0.02
  in a file with 32 bits.
- Whole numbers of 2^53 or more cannot be told apart, and are an error. Where such a number stands for no data, those right beside it can
  count as no data too.
- Files on other grids always differ. Their values are still compared where both lie, on the finer pixels of the two, as `calculate`
  does it. `resampled` is then `true`, unless the pixels lie on each other.
- Files that do not overlap, or of which only one says where it lies, give no values. `obstacle` says why.

In JSON, `first` and `second` are the files and `tolerance` is the one given, `same` is the answer, and `same_size`, `same_place`, `same_crs` and `same_number_of_bands` are parts of it. `bands` holds for each band that
both files have:

| Field | Meaning |
|---|---|
| `same` | Whether this band is the same |
| `pixels` | Those with data in both files |
| `different` | Those of them whose values lie further apart than the tolerance |
| `only_first`, `only_second` | Those with data in one of the files alone |
| `mean`, `root_mean_square` | Of all differences, also of those within the tolerance. `null` when no pixel has data in both |
| `largest` | The difference furthest from zero: `difference`, the `column` and `row` in the first file, counted from 0, and `x` and `y`, the middle of the pixel that was compared, in the coordinates of the first file. It is a smaller pixel when the second file is finer. `null` when there is no difference at all |

## validate

Reads every block (a tile or strip) of the bands, overviews and mask, and lists the damaged ones.

- With Deflate compression and in PNG files, nearly any change is found, through checksums.
- Other kinds of compression have no checksum, so damage shows only when a block no longer decodes. A changed pixel can
  go unnoticed.

`blocks` and `damaged` are counts. `damage` describes the first 100: `band` (`null` when the block holds all bands),
`overview` (0 for the band itself), `mask`, the pixels it holds (`x`, `y`, `width`, `height`), and a `message`. `--layer` picks the
raster of a GeoPackage, KML or KMZ that holds several.

**A file of points, lines or polygons** is checked for shapes that break the rules of simple features (OGC): rings that cross
themselves or each other, holes outside their outline, polygons of a feature that overlap or touch along an edge, and rings and lines
with too few corners. Each problem is a line, such as `Feature 3: polygon 1: the outline crosses itself`, features counted from 0, and
any problem gives exit code 1. [fix](#fix) mends what it can. `--where` checks only the features it picks, `--layer` picks the layer, and
`--columns`, `--separator` and `--decimal` say how a table of points is read, as in [info](#info). `--json` prints `file`, `features`
(how many it has), `checked`, `wrong` (how many features have a problem) and `problems`, each with its `feature` and `problem`.

## convert

Makes a new raster from another: a GeoTIFF, or [another kind of file](#other-kinds-of-file). Without options it is a copy with Deflate compression. All changes happen in one go, so
pixels are resampled once at most.

A file of points, lines or polygons becomes a new GeoPackage, GeoJSON or Shapefile, by its ending, as the [shape tools](#shape-tools)
write one: in the coordinate system of `--crs`, every corner converted by PROJ with its height kept, or in its own without it. Of the
options below, only `--crs` and `--overwrite` work for it, and the others are refused.

What to keep:

- `--layer NAME`: the raster to read of a GeoPackage, KML or KMZ that holds several. The result is a file as from any other source.
- `--area W,S,E,N`: west, south, east and north. Whole pixels are kept, so the result can be up to a pixel larger on each
  side. Coordinates are those of the file, or of the system with the EPSG code in `--area-crs`. In a file without a
  position, pixels have a side of 1 and the top left corner is at 0, 0, so y counts down from 0: `0,-100,200,0` is the top
  left part of 200 by 100 pixels.
- `--polygons FILE`: the inside of the polygons of a file, with `--polygons-layer`, as in [zones](#zones). Pixels with their middle
  outside hold no data.
- `--bands 3,2,1`: these bands, counted from 1, in this order.

What to change:

- `--crs EPSG`: the coordinate system. When places can be off by the conversion, a note on stderr says by how much in the
  middle of the result, and whether a correction grid that is not part of the program would do better. Only places are converted: heights
  stay as they are. A band that names no unit gets the one that its heights counted in, when the new system would have them count in
  another. To count heights from something else, use [heights](#heights).
- `--pixel-size`: the side of a pixel, in units of the result's system.
- `--like FILE`: the pixels of another file: its coordinate system, the size of its pixels and where they lie, so that the result
  can be compared pixel by pixel with that file. Where the source does not reach, the result has no data. Not together with
  `--crs` or `--pixel-size`. The other file must say where it lies, and its pixels must not be turned.
- `--resampling`: how new pixels are found: `nearest`, `bilinear`, `cubic`, `average` or `most-common`. By default `nearest`
  for classes and palettes, `average` when pixels become much larger, and `bilinear` otherwise.
- `--numbers`: the kind of number: `uint8`, `uint16`, `int16`, `uint32`, `int32`, `float32` or `float64`. Fractions are
  rounded for whole numbers.
- `--fit`: what to do with values that do not fit that kind: `refuse` (the default: it fails and says how many there are),
  `cut-off` (stores the nearest value that fits) or `stretch` (spreads a range over all values, and writes into the file how
  to get the old values back). The range is `--range LOW,HIGH`, or from the lowest to the highest value.

How to store it:

- `--compression`: `deflate` (the default), `zstd` (quicker, but older programs cannot read it), `lzw` or `none`. Three more lose
  detail: `jpeg` and `webp` for photographs of 8 bits, with a `--quality` from 1 to 100 (90 by default), and `lerc` for heights, where no
  value changes by more than `--tolerance`. `webp` takes three bands, and keeps one that says how opaque they are, which `jpeg` turns
  into a mask. `webp-lossless` does the same without losing anything. Older programs cannot read either.
- `--layout`: `tiles` (the default), `strips`, or `cog` for a cloud-optimized GeoTIFF with overviews.
- `--split PIXELS`: makes a new folder of GeoTIFF tiles instead of one file: see [below](#tiles-instead-of-one-file).
- `--overwrite`: replaces an existing result. Without it, that is an error.
- `--record`: writes into the result how it was made: the tool, its settings, the date and the names of the files read, without their
  folders. See [how a file was made](#how-a-file-was-made).

Before the result gets its name it is read back. Where pixels keep their values, every one is compared with the source.
With `lerc`, every one must lie within the tolerance. Otherwise every block must be readable, and the size, position,
coordinate system, bands and nodata value must be what was asked for.

The source is only read. The result is written in a folder named `geotiffy-unfinished-...` beside the result, and
moved into place when it is complete, so a failure or Ctrl+C leaves an existing result as it was. Only when the program
is killed or the computer loses power does that folder stay behind. It can be deleted.

A file that holds several images is refused, since only the first would be copied.

### Tiles instead of one file

```
geotiffy convert ortho.tif delivery --split 5000 [--tile-name site] [the other options]
geotiffy merge north.tif south.tif delivery --split 5000
```

With `--split`, `convert`, `merge` and `stack` write a [folder of tiles](#a-folder-of-tiles), for programs that cannot take one large file. The
tiles together hold the same pixels as the one file would, and every command opens the folder as one raster.

- The number is the side of a tile in pixels of the result, 16 or more. The tiles at the right and at the bottom can be smaller.
- They are named by their column and row, counted from 1 from the top left: `ortho_c02_r11.tif`. The names begin with that of the first
  file, or with `--tile-name`.
- Tiles without any data are not written. A note on stderr says how many tiles there are, and how many were left out.
- The result is a new folder, or an empty one: one that holds anything is never replaced, so `--overwrite` is refused. It gets its name when all
  tiles are written and checked, so a failure or Ctrl+C leaves no half of it.
- At most 20,000 tiles are made, as many as can be opened as one. The source has to say where it lies, and must not be turned.
- When pixels change, and not only how they are stored, the whole result is written beside the folder first, and deleted at the end. The disk
  needs room for both.

### Other kinds of file

The ending of the result says its kind, here and in every other command that makes a raster from rasters or features, but for `water`,
`viewshed` and `flow`, which only write GeoTIFF files.

| Ending | Kind | Holds | No data |
|---|---|---|---|
| `.tif`, `.tiff` | GeoTIFF | everything | as in the source |
| `.png` | PNG | 1 or 3 bands of `uint8` or `uint16`, a palette | the nodata value, or a band of opacity in place of a mask |
| `.jpg`, `.jpeg` | JPEG, loses detail | 1 or 3 bands of `uint8`, at most 65,500 pixels a side | a mask inside the file |
| `.webp` | WebP, lossless | 3 bands of `uint8`, at most 16,383 pixels a side | a band of opacity |
| `.img` | ERDAS Imagine | everything but whole numbers of 64 bits | as in the source |
| `.asc` | ASCII grid | 1 band | a value that no pixel has, -9999 where it can be |
| `.gpkg` | GeoPackage | 1 or 3 bands of `uint8`, or 1 of `int16`, `uint16` or `float32` | a band of opacity for `uint8`, otherwise a value |
| `.xyz` | XYZ text | 1 band | no line, or the value of `--xyz-missing` |

- What a kind cannot hold is an error before the work begins: choose the bands with `--bands`, or the numbers with `--numbers` and `--fit`.
- A GeoTIFF alone has a `--layout` and all kinds of `--compression`. A `.jpg` takes `--quality` (90 by default), and so does a `.webp`, which
  then loses detail. A `.gpkg` takes `--compression jpeg` or `webp`, and an `.img` takes `none`.
- PNG, JPEG and WebP get a world file beside them (`.pgw`, `.jgw`, `.wpw`) and a file `.aux.xml` with the coordinate system. ASCII grid and XYZ
  text get a `.prj`. They are refused where a Shapefile of the same name has its own.
- ASCII grid, XYZ text and GeoPackage hold no turned pixels, and a GeoPackage only pixels that say where they lie.
- XYZ text has a line for each pixel, from the northwest on, row by row: the middle of the pixel and its value. `--xyz-separator` is `space` (the
  default), `tab`, `comma` or `semicolon`, and `--xyz-header` begins with `X Y Z`. Since pixels without data are left out, the raster that
  such a file opens as ends with the outermost points.
- ASCII grid and XYZ text cannot say how they were made, so `--record` is an error for them.

Every file is read back and compared with the pixels it was made from, as a GeoTIFF is.

## edit

Changes pixels, or what the file says about itself. The result is a new GeoTIFF file, or [another kind](#other-kinds-of-file) by its ending. A
GeoTIFF keeps the compression and the
layout of the old one, its overviews and everything that is not changed. For a file of points, lines or polygons it changes the values
and columns of its features: see [Features](#features) below.

```
geotiffy edit ground.tif new.tif --polygons lake.geojson --value 312.5
geotiffy edit photo.tif new.tif --polygons border.shp --no-data
geotiffy edit ground.tif --in-place --nodata -9999 --unit m --assign-crs 25832
geotiffy edit ground.tif new.tif --polygons cars.geojson --fill
geotiffy edit ground.tif --in-place --everywhere --add=-0.35
```

**Which file.** The new one, or with `--in-place` the file itself: the new version is written beside it, checked, and then takes its
place in one step. Until then the old one is as it was. `--keep-old` keeps that beside it, as `ground.old.tif`. PNG, JPEG, ERDAS
Imagine and ASCII grid files can only be edited into a new file. `--record` writes into the file how it was made: the edits in words, as
[info](#how-a-file-was-made) shows them. Without it, a record that the file had is taken out.

**Pixels.** `--value` gives them a value, or one for each band (`--value 255,0,0`), with the scale and offset of the band counted
in. Whole numbers are rounded, and what the file cannot hold is refused. `--no-data` takes their data away. Or the new values are
worked out from the old ones:

| Option | The pixels get |
|---|---|
| `--fill` | Values from the data around them, as `fill` gives them: the mean of the nearest in each of four quarters, the nearer counting more, or the nearest value for classes and palettes. All the chosen pixels change, so that an object drawn around is gone; `--only-gaps` fills only those without data, and with `--everywhere` that is always so. `--distance` is how far the data may lie, from 1 to 1000 pixels: by default far enough to reach the middle of the chosen pixels, or 100 for gaps. Pixels with no data near enough stay as they were, and the command says how many. With `--smooth PIXELS` beside it, what was filled is then smoothed, and nothing else |
| `--add VALUE` | What they mean plus this, one value for all bands or one for each (`--add=-0.35`, `--add 10,0,0`) |
| `--multiply FACTOR` | What they mean times this, in the same way |
| `--level plane\|lowest` | Heights from the ground around them: from the pixels with data beside them, at a side or a corner, that are not chosen. `plane` takes the plane closest to those, by least squares, and `lowest` the lowest of them, level. For a building on a slope, where `--fill` falls short. Classes are refused, and so is `--everywhere`, which leaves nothing around; pixels around that lie on one line, as along the edge of the file, give no plane |
| `--copy-from FILE` | What the pixels of another raster file mean where these lie: mixed bilinearly onto them, or from its nearest pixel for classes, and converted to the unit of the band when both files say theirs (m and ft, say). Band by band by their numbers, or as `--copy-bands 2` (one for all) or `--copy-bands 3,2,1` (one for each) says. Pixels that it has no data for stay as they were, and the command says how many. `--meet-edge` adds the median of how much higher the pixels around the chosen ones are than the other file there, so that a patch from another survey meets the heights at its edge, and says how much that was; classes and `--everywhere` are refused with it |
| `--spikes HEIGHT --spikes-within METRES` | Fills, as `--fill` does with a distance of 100 pixels, the chosen pixels that stand out from those around them, such as birds, a crane or noise in a surface: those more than `HEIGHT` above or below the median of the pixels with data whose middles lie within `METRES` on the ground. That distance has to be wider than the spikes and narrower than what is to stay, since a building narrower than it stands out too, and at its corners a building wider than it can. In one band (`--bands` says which when the file has several), and not in classes. More than 1000000 pixels standing out are refused: that is more than spikes. The command says how many it filled |
| `--smooth PIXELS` | The mean of the pixels with data at most this many pixels away, from 1 to 50, the nearer counting more (a bell curve whose standard deviation is half that). Pixels around those chosen count but stay. Classes and palettes are refused: sieve is for them |
| `--smooth-keeping-edges DEGREES` | Smoothed so that the edges where the surface turns by more than this angle, from more than 0 to 90 degrees, stay sharp, such as those of roofs, walls and kerbs, as Sun and others (2007) smooth a mesh: the way that each square between four pixels faces is mixed with those of the squares at most `--keeping-edges-within` pixels away (from 1 to 10, by default 5) that face ways less than that angle apart, and the heights then follow those ways in `--keeping-edges-rounds` rounds (from 1 to 100, by default 5; the more, the smoother). `--keeping-edges-at-most HEIGHT`, in the unit of the band, is the most that a height may change. A plane stays as it is. Pixels around those chosen count but stay. The unit of the band has to be one of length, or none, which counts as metres. Classes are refused |

Pixels without data stay so, except with `--fill` and `--copy-from`. Values that the file cannot hold are cut off at its lowest or highest, and a value
that would be the nodata value gets the one beside it; the command says how many were cut off. Which pixels:

| Option | Changes |
|---|---|
| `--polygons FILE` | Pixels whose middle lies inside the polygons of a file, with `--polygons-layer`, as in [zones](#zones) |
| `--area W,S,E,N` | Pixels that touch this area. `--area-crs EPSG` when it is in another system than the file |
| `--pixel COLUMN,ROW` | One pixel, counted from 0 from the top left corner |
| `--marked-by FILE` | Pixels where the first band of another raster file has data other than 0, brought onto these pixels from its nearest pixel, such as a mask that [not-ground](#not-ground) made |
| `--everywhere` | All of them |

`--bands 1,3` leaves the other bands as they are. Overviews in the file or beside it follow the pixels.

A file that cannot say which pixels have no data learns to: it gets a nodata value that no pixel has, or a mask when there is none
or when the file holds JPEG. The command says which.

**Description.** It is changed before the pixels are.

| Option | Changes |
|---|---|
| `--assign-crs EPSG` | The system that the coordinates are in, when the file names a wrong one or none. The pixels stay: `convert --crs` converts them |
| `--nodata VALUE` or `none` | The value that marks pixels without data. With `--replace-nodata`, those that have the old one get the new one, otherwise they count as data |
| `--scale`, `--offset`, `--unit` | For all bands, or for one: `--scale 2=0.1` |
| `--name 1=red` | The name of a band |
| `--metadata NAME=TEXT` | An entry of the metadata. Without a text, it is taken away |

The last four can be given several times.

**JPEG.** In a GeoTIFF file that holds JPEG, the blocks with changed pixels are compressed again, and lose a little detail. The others
stay as they are. If it was cloud-optimized it is not any more, since that would take compressing all of it again. This is the same
for a new file, and a note on stderr says so.

**Size.** What the changed blocks took before stays in the file as unused space, so it never gets smaller. `convert` writes a compact
one.

### Features

For a file of points, lines or polygons, `edit` changes the values and the columns of its features, moves features and removes them:
in the file itself with `--in-place`, or into a new GeoPackage, GeoJSON or Shapefile, by its ending. These options cannot be given with
those for rasters.

```
geotiffy edit buildings.gpkg --in-place --set "height=height * 0.3048"
geotiffy edit buildings.gpkg --in-place --add-column note:text --set "note='tall'" --where "height > 30"
geotiffy edit sites.kml --in-place --rename height=hgt --remove-column note
geotiffy edit points.csv roofs.gpkg --set "kind=upper(kind)"
geotiffy edit wells.shp --in-place --move 12.5,-3 --where "survey = 2019"
geotiffy edit buildings.gpkg --in-place --remove-where "height < 2"
```

| Option | Changes |
|---|---|
| `--rename OLD=NEW` | The name of a column |
| `--remove-column NAME` | Takes a column away |
| `--add-column NAME:KIND` | Adds an empty column of `text`, `whole` numbers or `number`s |
| `--set COLUMN=EXPRESSION` | Puts in a column what an [expression](#expressions) gives for each feature. A column that is not there is added, of the kind the expression gives. Whole numbers are rounded, and the command says how many |
| `--where EXPRESSION` | Which features `--set` and `--move` change. Without it, all of them |
| `--move DX,DY` | Moves features by so much east and north, in the units of the file's coordinate system: metres, say, or degrees in a GeoJSON |
| `--remove-where EXPRESSION` | Removes the features for which an expression is true |

The first four can be given several times. They are made in this order: names, columns that go, columns that come, values, features
moved, then features removed, so that `--set` and `--where` can name a column just added or renamed, and `--remove-where` a value just
set. `--where` picks the features before their values change. `--layer` picks the layer of a file that holds several, and
`--columns`, `--separator` and `--decimal` say how a table of points (.csv, .txt) is read, as in [info](#info). The command says what
it did, one line each, and how many features each `--set` changed, how many moved and how many were removed.

**In the file itself.** A GeoPackage, GeoJSON or Shapefile is changed through GDAL; a KML, KMZ, GPX or a table of points is written
again by Geotiffy, which keeps all of the text that the edits do not touch, and in a KMZ every other file in it. A DXF file is only read.
Either way the new version is written beside the file, read back and compared, and then takes its place in one step; a file that
something else changed since it was read is refused. What the file will not keep is said on stderr first, one note each: a Shapefile
names columns with at most 10 letters and holds texts of at most 254 bytes; a KML or GPX file keeps no column without values; a table
without a header keeps no names of columns; a file written in another encoding is saved in UTF-8. When nothing changes, the file stays
as it is, and the command says so.

**Into a new file.** It is written as [select](#select) writes one, with the same notes. The file read stays as it is.

## merge

Makes one file from several. The last name is that of the result. A file lies over those before it, and where it holds no data
they show through. Whole pixels are taken: when any of its bands holds data, all of them count.

- The result has the coordinate system of the first file, and the pixels of the file with the smallest ones. `--crs` and
  `--pixel-size` choose others, and `--like` the pixels of another file. Files with other pixels or another coordinate system are converted.
- The files must have the same number of bands, the same kind of number (unless `--numbers` names one for the result), and the
  same palette, scale and unit. Otherwise it is an error that names the file.
- Places that no file covers get the nodata value of the first file that has one. Without one, a fraction becomes NaN there and
  a whole number is hidden by a mask. When that value is a real one in another file, such as a class 0, it stays: NaN, a mask or
  another number that no pixel holds then says where data is missing.
- All files are open at the same time, so the number of files that the system allows is the limit.

All options of `convert` work here too. Before the result gets its name every block is read back, and its size, position,
coordinate system, bands and nodata value are checked. Its pixels are not compared with the sources.

**Files of points, lines or polygons** become one layer of a GeoPackage, GeoJSON or Shapefile, by the ending of the result. Their
features are converted into the coordinate system of the first file, and columns of the same name become one: whole numbers and
numbers make a column of numbers, and other kinds together one of texts. A new column `layer` names the file, or the layer of a file
that holds several, that each feature came from (`source_layer` when a file has a column `layer` already). A file that holds several
layers is refused: take one first with [select](#select). Rasters and files of features cannot be merged together. `--as-layer`,
`--overwrite`, `--columns`, `--separator`, `--decimal` and `--json` work as for the [shape tools](#shape-tools); `--json` prints
`files`, `features` (how many there are in all), `result` and `not_kept`.

## stack

Makes the bands of several files the bands of one, in the order of the files. The rules of `merge` apply, but the files may have
any number of bands, names and units of their own. An opacity band does not become a band: it hides the pixels of the others of
its file.

A pixel can hold data in some bands only, which a mask cannot say. So without a nodata value, whole numbers get one when
something can be missing: the highest that their kind holds, or the lowest for a kind with negative numbers. A pixel with data that
holds this value gets the one beside it. When the nodata value of one file is a real value in another, the result gets another
nodata value that no pixel holds, and it is an error when neither the highest nor the lowest is free: `--numbers` then names a
larger kind.

Files without a position can be stacked when they have the same size.

## fill

Makes a new file in which pixels without data get a value from those around them: the mean of the nearest in each of four
quarters, the nearer ones counting more. `--distance` is how far away they may lie, in pixels: 100 by default and at most 1000.
Gaps that are farther from any data stay. Classes and palettes get the nearest value instead.

In a large gap that leaves seams, where one nearest pixel gives way to the next. `--smooth PIXELS`, from 1 to 50, evens them out: each
filled pixel gets the mean of those at most that many pixels away, the nearer counting more (a bell curve whose standard deviation is half
that). Pixels that had data count, but stay exactly as they were. 10 is a good start. Classes and palettes cannot be smoothed.

All options of `convert` work here too, but for `--split`. The gaps are filled last, in the pixels of the result.

## heights

Counts heights from something else, in a new file: from the sea rather than from the ellipsoid of GPS receivers, or from another country's
zero. Without a file to write, it shows what the heights count from and which models there are for their place.

```
geotiffy heights dsm.tif                                                   # what they count from, and the models
geotiffy heights dsm.tif above-sea.tif --from ellipsoid --to EGM2008
geotiffy heights dsm.tif navd88.tif --from ellipsoid --to GEOID18 --download
geotiffy heights points.csv points.gpkg --crs 25832 --from ellipsoid --to EGM2008 --column height
```

| Option | Meaning |
|---|---|
| `--to HEIGHTS` | `ellipsoid`; a model of the sea, such as `EGM2008`; or the EPSG code of a height system, such as 5703 for NAVD88, for the best model that leads to it there |
| `--from HEIGHTS` | What they count from now, named the same way. Without it, what the file says, and an error when it says nothing |
| `--download` | Gets a model that is not on this computer yet, and keeps it. Without it, the command only says how large it is |
| `--band N` | The band with the heights, counted from 1, which is the default |
| `--column NAME` | For points: the column with the heights, when they are not in the points themselves |
| `--unit UNIT` | For points, lines and polygons: what the heights are in, such as `m`, `ft` or `"US survey foot"`. Without it, feet where the coordinate system is in feet, or else metres |
| `--crs EPSG` | The coordinate system of points whose file names none, such as a table |
| `--layer NAME` | The layer of a file that holds several |
| `--where`, `--as-layer`, `--columns`, `--separator`, `--decimal` | As for the [shape tools](#shape-tools) |
| `--json` | Prints JSON |

- **Models:** EGM2008 and EGM96, for the whole world, are in the program. That of a country, which its surveyors use, is downloaded once from
  the server of the PROJ project, `cdn.proj.org`, which then knows which one was asked for. Only the file that was published is accepted. The
  models are kept in the folder `height-models` beside the settings, or in the system's folder for the data of programs.
- The pixels and points stay where they are, and the heights in their unit. A raster gets one band, and says what its heights count from. A
  GeoPackage says it too; GeoJSON and Shapefiles have no place for it, nor has a column of any file, and the command says so.
- What lies outside the model has no height in the result, and the command says how much that is.
- A model counts from the ellipsoid of its own system. The command says so when the file is in another one, since heights above the
  ellipsoid of two systems can lie more than a metre apart. For a system from before satellites, such as OSGB36, `ellipsoid` is that of the model.
- The options of [`convert`](#convert) for storing a raster, such as `--compression` and `--record`, are taken for a raster, and `--overwrite` for features too.

The JSON of a conversion has `file`, `from`, `to`, `added` (`least`, `mean` and `most`), `unit`, `outside` (how many pixels, corners or
features have no height now), `notes` and `result`, and for features `not_kept`. Without a file to write it has `file`, `heights` (what the file
names), `from` (the same as `--from` takes it) and `models`, each with `name`, `heights`, `epsg`, `area`, `accuracy` in metres, `here` (whether it
is on this computer), `bytes`, `owner` and `licence`.

## calculate

Works out a formula for every pixel and writes the results to a new file with one band. The formula comes first, in quotes, then
the files, then the result.

```
geotiffy calculate "A - B" surface.tif ground.tif height.tif
geotiffy calculate "(A@4 - A@1) / (A@4 + A@1)" photo.tif ndvi.tif
geotiffy calculate "if(surface - ground > 2, 1, 0)" surface.tif ground.tif high.tif
geotiffy calculate "\"first survey@1\" + 0.5" "first survey.tif" raised.tif
```

**Files.** `A` is the first file, `B` the second, and so on. A file also goes by its name without the ending, in quotes when it
is not only letters, digits and `_`. Windows PowerShell 5.1 takes such inner quotes away: use the letters there. `A@2` is the second band of the first file; without `@` it is the first one.

**Values** are those that a click on the map shows, with the scale and the offset that the file names. Where one of the values
is missing, the result is missing too, except in `mean`, `median`, `sum`, `stdev`, `range` and `count`, which leave it out. Only the part of `if()` that is taken has to be there, and `ifmissing(B, 0)` gives
missing values another one. Division by zero, and roots and logarithms of negative numbers, give no data. The result keeps the unit that
all files name when it is still measured in it, as after `A - B`, `A + 0.5` or `max(A, B)`, and names none after `A * 2`.

| In a formula | Meaning |
|---|---|
| `+` `-` `*` `/` `^` | `^` is "to the power of" and comes first: `-2^2` is -4 |
| `<` `<=` `>` `>=` `=` `<>` | 1 when it is true, otherwise 0. `==` and `!=` work too |
| `AND` `OR` `NOT` | Everything but 0 is true |
| `if(test, then, else)` | One of two values |
| `ifmissing(a, other)` | The other value where there is no data |
| `min(a, b, ...)` `max(a, b, ...)` | The lowest, the highest |
| `mean(a, b, ...)` `median(a, b, ...)` `sum(a, b, ...)` | Of the values that are there: those without data are left out, and only where none has data is there none. The median of an even number of values is the mean of the middle two |
| `stdev(a, b, ...)` `range(a, b, ...)` `count(a, b, ...)` | How far the values that are there lie from their mean (divided by their number, not one less), the highest minus the lowest, and how many have data (0 where none has) |
| `abs(a)` `sqrt(a)` `exp(a)` `ln(a)` `log10(a)` | Without its sign, the root, e to the power of it, the logarithms |
| `sin(a)` `cos(a)` `tan(a)` `asin(a)` `acos(a)` `atan(a)` `atan2(y, x)` | Angles in radians |
| `round(a)` `round(a, step)` | To whole numbers, or to multiples of the step |
| `rescale(a, low, high, newlow, newhigh)` | Moves the range from low to high onto the new one |
| `pi` `nodata` | 3.14159..., and no value |

**The result** lies where the formula can have values: for `A - B` that is where the files overlap. It has the coordinate system
of the first file that the formula uses, and the pixels of the one with the smallest. `--crs` and `--pixel-size` choose others.
With `--like`, it has the pixels of another file, all of them, whether or not the formula has values there: so the change between
two surveys can be put on the pixels of the first.
It holds 32-bit fractions, 64-bit ones when a file has whole numbers of 32 bits or 64-bit numbers, and 8-bit whole numbers when
the formula ends in a comparison. `--numbers` chooses another kind. A result without a single value is an error.

A mistake in the formula is an error that says at which character it is. A formula has 10,000 characters at most.

## index

Works out an index of plants or water from the bands that play its parts, as `calculate` would with its formula, and with the same
options. Stderr says which band it took for each part.

```
geotiffy index ndvi drone.tif ndvi.tif
geotiffy index ndre red-edge.tif nir.tif ndre.tif
geotiffy index savi scene.tif savi.tif --band nir=8 --band red=4 --reflectance 0.0001
geotiffy index vari photo.jpg vari.tif
```

| Index | Formula | For |
|---|---|---|
| `ndvi` | (NIR - red) / (NIR + red) | How green and dense plants are |
| `ndre` | (NIR - red edge) / (NIR + red edge) | The same where plants are dense |
| `ndwi` | (green - NIR) / (green + NIR) | Open water (McFeeters' index; drone cameras have no SWIR for Gao's) |
| `savi` | 1.5 (NIR - red) / (NIR + red + 0.5) | Plants where soil shows between them |
| `evi` | 2.5 (NIR - red) / (NIR + 6 red - 7.5 blue + 1) | Dense plants, less dimmed by haze |
| `vari` | (green - red) / (green + red - blue) | Plants in an ordinary photo in colour |
| `exg` | (2 green - red - blue) / (red + green + blue) | The same, on shares of the colours (Woebbecke's), so that brightness does not count |
| `gli` | (2 green - red - blue) / (2 green + red + blue) | Leaves in an ordinary photo in colour |

**Which band is which.** A band given with `--band` comes first: a part (`blue`, `green`, `red`, `red_edge` or `nir`), `=`, and the
band as in a formula: `nir=4` is the fourth band of the first file, `nir=B@1` the first of the second. For the others, in this
order: the band that the style beside a file says plays the part (the window keeps it there when you choose it), what the file says
the band shows (GDAL's colour interpretation, such as `NIR`, which `info --json` gives as `role`), the wavelength it measures (to the
nearest part, among bands of several wavelengths the nearest to the middle of the part), and the words of its name, or of the name
of a file of one band, such as `red.tif` or `B08_nir.tif`. Numbers in names say nothing, since they mean other bands on each
satellite. When as sure a sign names several bands for a part, or none, it is an error that asks for `--band`.

**Reflectance.** `savi` and `evi` suppose reflectance, from 0 to 1; the other indices are ratios and the same for any scale. The
scale and offset that a file gives are applied first. `--reflectance` gives the factor that turns other values into reflectance,
such as 0.0001 for many satellites, and when half the values of a band lie above 1 without it, that is an error.

## reclassify

Gives the values of a band new ones, by a table.

- `--row FROM,TO,NEW`: values from the first number up to the second one become the third. A value on a limit belongs to the row
  that begins there. A limit that is left empty is none, so `--row ,100,1` is about all values below 100. Where both limits are
  the same, the row is about that value alone. A limit means the number that the file stores for it: 0.3 finds the 0.3 of a file
  with 32-bit fractions, or a 3 in a band with the scale 0.1. `nodata` as the new value removes values. Can be given many times, up to 1,000.
- `--table FILE`: a CSV file with such rows instead, or with two columns, an old value and a new one. The first line may hold
  titles. With semicolons or tabs between the cells, numbers may have a decimal comma.
- `--others`: what happens to values that no row is about: `keep` (the default) or `nodata`.
- `--band`: counted from 1, which is the default.

The result has the smallest kind of number that holds all new values, unless `--numbers` names one. Rows that are about the same
values are an error.

## sieve

Removes small patches of equal values, such as specks in classes. Each gets the value of the largest patch beside it, if that one is
large enough to stay. A patch that has only other small ones or pixels without data beside it stays as it is, so an area that
consists of specks keeps them.

- `--smallest PIXELS`: patches with fewer pixels than this go. 2 or more.
- `--corners`: pixels that share only a corner belong to one patch too.
- `--band`: counted from 1, which is the default.

It takes whole numbers. For fractions, name a kind of whole number with `--numbers`, or reclassify the file first. Pixels
without data stay as they are. A file with more than 80 million patches is refused, since they would need several gigabytes of
memory.

`calculate`, `index`, `reclassify` and `sieve` take the options of `convert`, but for `--bands`. Before the result gets its name every block is read back,
as with `merge`.

## terrain

Works out the shape of the ground from the heights in a band: each pixel from its own height and those of the eight around it, or
`--over` a distance.

| | Result |
|---|---|
| `slope` | How steep the ground is, in degrees, or with `--percent` in percent, where 100 is as steep as 45 degrees |
| `aspect` | The direction in which the ground falls, in degrees clockwise from the top of the map. Level ground has none |
| `hillshade` | Light and shadow, from 1 to 255, and 0 for no data |
| `ruggedness` | How much the heights around a pixel differ from its own: the root of the sum of the squares (Riley, 1999) |
| `roughness` | The highest of the nine heights, less the lowest |
| `position` | How much higher a pixel lies than the mean of those around it. Negative in hollows |
| `profile-curvature` | How the ground bends along the way it falls, in 1/m: above 0 where it is convex, as over the brow of a hill, and below 0 where it is concave, as at the foot of a slope. 0 on level ground |
| `plan-curvature` | How the contour lines bend, in 1/m: above 0 on a ridge, where they bend round the hill, and below 0 in a valley. 0 on level ground |
| `mean-curvature` | How the ground bends in every direction on the mean, in 1/m: above 0 on a hill and below 0 in a hollow |

- `--direction`, `--height` and `--exaggeration` are for `hillshade`: where the light comes from (315, the top left), how high it
  stands above the horizon (45 degrees), and how many times higher the ground is made (1).
- `--several-sides`, for `hillshade` in place of `--direction`: light from 225, 270, 315 and 360 degrees at once, each as strong as a
  slope faces it, as GDAL's `-multidirectional` (Mark, 1992).
- `--over METRES`, for all but `ruggedness`, `roughness` and `position`: a surface is fitted by least squares to the heights of a
  square that reaches this far on each side of a pixel, as in Esri's Surface Parameters, so that bumps smaller than that count for
  little. The distance is rounded up to whole pixels, at least one, and at most 100: a longer one is an error that says how far it may
  go, and so is one shorter than a pixel. Pixels without data, and those beyond the edge, are left out of the fit, and a pixel with
  less than a quarter of its square is left without data.
- Without `--over`, the curvatures come from a surface fitted to the pixel and the eight around it (Evans, 1979), and slope, aspect
  and hillshade from Horn's formula, as GDAL works them out.
- `--band`: counted from 1, which is the default.

Distances are metres on the ground, also for files in degrees or in Web Mercator. Heights count in the [unit](#units) that the band
names. The outermost pixels, and those beside gaps, get values too: the ground is taken to go on there
as it does on the other side.

## around

Works out a statistic of the pixels around each one, in a band, into a new file: those whose middles lie `--within` a distance of
its own, on the ground. Pixels without data, and those beyond the edge, are left out, and a pixel without data stays without.

| | Result |
|---|---|
| `mean` | The mean of the values |
| `median` | The middle one, or the mean of the two in the middle: single wrong values count for nothing |
| `lowest` | The lowest value |
| `highest` | The highest value |
| `range` | The highest less the lowest |
| `spread` | The standard deviation, over the count of the values |
| `most-common` | The value that most pixels have, the lowest of those that tie. Only for whole numbers, such as classes |

- `--within METRES`: at least the side of a pixel, and at most as far as 100 pixels on each side; a distance beyond either is an error
  that says how far it may go. Where pixels are longer than they are wide, or the grid is turned, the pixels that count lie in an
  ellipse of the grid, which is a circle on the ground.
- A band of classes, which has a palette or few whole numbers, takes only `most-common`: the others mix its values.
- `most-common` keeps the numbers of the band, and the others write fractions, 32 bits, or 64 where the band has more digits than those
  hold. The unit stays that of the band.
- `--band`: counted from 1, which is the default.

Distances are metres on the ground, also for files in degrees or in Web Mercator.

## not-ground

Marks what stands on the ground, such as buildings and trees, and what lies below it, such as a wrong low point, in a new file of
whole numbers of 8 bits: 1 there, and no data where the surface is ground. It follows Pingel's simple morphological filter (SMRF), as
Pingel's own code and PDAL's `filters.smrf` do it:

1. The lowest pixel in each cell of `--cell` metres (1 by default) gives a coarse surface, with its empty cells filled.
2. That surface is opened (the lowest within a disk, then the highest of those) with disks whose radius grows by one cell up to
   `--window` metres. A cell is marked when an opening lowers it by more than the ground could fall over the radius at `--slope`
   percent. Low points are found the same way, on the surface turned over.
3. The cells that are left, filled again, are the ground, with its slope.
4. A pixel of the file is not ground when it lies more than `--threshold` metres above or below that ground (mixed bilinearly between
   the middles of the cells), and `--scalar` times the slope of the ground more, since a small shift makes a large difference on a
   slope.

| Option | Default | Meaning |
|---|---|---|
| `--window METRES` | 18 | Half the width of the widest building or tree. What is wider, such as a large hall, is taken for ground |
| `--slope PERCENT` | 15 | The steepest that the ground rises. Steeper ground, such as a bank, can be marked |
| `--threshold METRES` | 0.5 | How far a pixel may lie above or below level ground and still be ground |
| `--scalar TIMES` | 1.25 | How many times the slope of the ground is added to that |
| `--cell METRES` | 1 | The cells of the coarse surface: the nearest whole number of pixels, at least one. Larger cells are needed for large files: the command says which |
| `--kinds` | | Tells buildings from trees: 1 for trees and all else that stands on the ground, and 2 for buildings |

- The heights are converted to metres when the band says they are in feet. Distances are metres on the ground, also for files in
  degrees. A file that does not say where it lies is refused.
- The mask has the pixels of the file: `--crs`, `--pixel-size` and `--like` are refused, and so are numbers other than 8 bits.
  `--area` and `--polygons` keep a part, as in `convert`.
- `--kinds` takes for a building what has a smooth roof, on cells of about 10 cm (the pixels, when they are larger): the heights within 40 cm
  to each side lie within 5 cm of a plane, over at least 1.5 square metres. From there it goes on to the edge of the roof, and takes in
  chimneys and what else the roof surrounds. Trees, bushes and cars are 1. What lies below the ground, such as a pit, is not marked. A roof
  hidden by a tree, one of straw or glass, or one on pixels larger than about half a metre can come out as 1, and a wide flat hedge as 2.
- When nothing stands out, the command says so and writes nothing.
- It is a suggestion. Something wider than twice the window is ground; a roof on ground near the slope allowed can keep a corner; the
  low edge of a tree's crown can stay ground. Correct the mask with `edit` (or the brush of the window), then take off what it marks
  with [`ground`](#ground).

`--band`: counted from 1, which is the default.

## soft-ground

Marks soft ground, such as lawns, in a picture in colour, such as the orthophoto of a survey: 1 where it is green, 0 where it is not, and no data (255) where the picture shows nothing. The
new GeoTIFF file has cells of about 25 cm. [ponds](#ponds) takes it with `--soft`, to let a part of the rain soak in there.

- `--green INDEX`: how green soft ground is at least, from the index ExG of [index](#index): 0.05 when not given. Paving lies near 0, and grass from about 0.1 on.
- `--overwrite` replaces the result if it exists.

It is a suggestion. The crown of a tree is green, whatever lies under it. Dry grass, bare soil and gravel are not. Correct the file with `edit`, or in the window.

## ground

Writes a surface to a new file without what stands on it, such as buildings and trees: the bare ground.

```
geotiffy ground dsm.tif ground.tif                          # takes off what not-ground marks

geotiffy not-ground dsm.tif mask.tif                        # or with a mask that is corrected first
geotiffy ground dsm.tif ground.tif --not-ground mask.tif

geotiffy ground dsm.tif for-water.tif --keep-buildings      # without trees, but with buildings
```

| Option | Meaning |
|---|---|
| `--not-ground FILE` | What stands on the ground: the pixels where the first band of this file has data other than 0, brought onto those of the surface |
| `--window`, `--slope`, `--threshold`, `--scalar`, `--cell` | Without such a file, how it is found, as for [`not-ground`](#not-ground) |
| `--keep-buildings` | Takes off trees and all else, and leaves buildings: a surface for [`flow`](#flow) and [`water`](#water), since water runs around buildings. With `--not-ground`, buildings are where that file holds 2, as `not-ground --kinds` writes it. Without, what lies below the ground, such as a pit, stays too |
| `--no-data` | Leaves no data where something stood |
| `--smooth PIXELS` | Smooths what is filled within so many pixels, and nothing else |
| `--band N` | The band with the heights, counted from 1, which is the default |
| `--record` | As for [`convert`](#convert) |

- What is taken off gets the heights of the ground around, the nearer counting more, as `edit --fill` gives them. That is a guess at ground
  that nobody saw, and no measurement.
- Where the ground is more than 1000 pixels away, as in the middle of a large wood, there is no data, and the command says on how many
  pixels.
- The other pixels, the other bands, and how the file is stored stay as they are. The surface is only read.

## colours

Writes a file as it looks on the map, in red, green and blue, with every pixel it has. `--style` names a style that the window has
saved. Without it, the style beside the file is used, or else the look that a file has when it is first opened. Where pixels can
be without data or hidden by the style, a fourth band holds the opacity. The contour lines of a style are left out: [`picture`](#picture)
draws them.

`terrain` and `colours` take the options of `convert`, but for `--bands`.

## contours

Draws lines along which a band has the same height. The ending of the result says what it becomes:

| Ending | Result |
|---|---|
| `.geojson` `.json` | GeoJSON, in longitudes and latitudes of WGS 84, as its standard asks |
| `.shp` | A Shapefile, in the coordinate system of the file. It is several files that belong together |
| `.gpkg` | A GeoPackage, in the coordinate system of the file: one file, with the lines as its layer `contours`. It is a new file: one that is there already is replaced whole with `--overwrite`, and never added to |
| `.dxf` | A drawing for CAD programs, with the unit of the coordinate system. DXF has no place for the system itself |

- `--interval`: the height from one line to the next. `--base` is a height that has a line, from which the others are counted (0).
- `--at`: lines at these heights alone, with commas between them.
- `--index-every`: every so many lines is an index line, counted from `--base` or from the lowest of `--at`: `--index-every 5` marks
  every fifth, as maps draw them heavier. In DXF they are in the layer `INDEX` and the others in `CONTOURS`; the other files have a
  column `index`, which is 1 for an index line and 0 for another.
- `--shortest-ring`: lines that end where they begin and are shorter than this, in metres on the ground, are left out: the specks
  that noise and small bumps make. Lines that run to the edge of the data stay, however short. The program notes how many were left
  out, and it is an error when that leaves no line.
- `--band`: counted from 1, which is the default.
- `--area`, `--area-crs`, `--polygons`, `--crs`, `--pixel-size` and `--resampling` work as in `convert`. A larger pixel size gives
  smoother and fewer lines.
- `--overwrite` replaces a result that exists, with all files of a Shapefile.

Each line has its height in the field `ELEV` (not in DXF, where the lines are in the layer `CONTOURS`, or `INDEX`), and as the third coordinate
of its points. Heights are those at the middle of each pixel, so lines end half a pixel before the edge of the data. More than
10,000 heights are an error, and so is a result without a line. The program notes it when a drawing is in degrees.

## polygons

Draws a polygon around each group of pixels that have the same value and touch each other, such as the classes of a land cover map
or a map of classes of change. For cut and fill between two surveys, [change](#change) draws and numbers them itself. A polygon has holes where pixels of other values lie inside it, and its value is in the field `DN`, as
`gdal_polygonize` names it. Only whole numbers form polygons, from -2147483647 to 2147483647: a fraction is an error, so round or
reclassify such a file first. Pixels without data form none. The result is GeoJSON, a Shapefile or a GeoPackage, by its ending, as
in [contours](#contours); the layer of a GeoPackage is `polygons`.

- `--corners`: pixels that share only a corner belong to one polygon too.
- `--smallest PIXELS`: polygons of fewer pixels are left out, and a note on stderr says how many.
- `--most COUNT`: more polygons than this, 1,000,000 by default, are an error, which says how many there would be. They are counted
  before any is drawn, so a noisy file is refused at once.
- `--band`: counted from 1, which is the default.
- `--area`, `--area-crs`, `--polygons`, `--crs`, `--pixel-size` and `--resampling` work as in `convert`, but new pixels take the
  value of the nearest old one unless `--resampling` says otherwise. Larger pixels give fewer and coarser polygons.
- `--overwrite` replaces a result that exists, with all files of a Shapefile.

GDAL draws the polygons, which takes memory for each of the pieces they are put together from: more than 80 million is an error.

**A file of lines** becomes polygons: each line is closed by joining its ends, as QGIS does, with the values of its feature and the
heights of its corners. A line of fewer than three corners makes none, and is counted in `left_out`. Lines that only enclose an area
together are not joined, unless `--enclosed` is given: then the lines are cut where they cross or meet, and each area that they
enclose together becomes a polygon, as QGIS's "Polygonize" does, without values or heights. Lines that lead nowhere, or only join two
areas, enclose none and are left out. The options above, but `--overwrite`, are for rasters; those of the
[shape tools](#shape-tools) work instead.

## select

Picks the features of a file of points, lines or polygons by an [expression](#expressions) over their columns, and counts them, or
saves them into a new file: a GeoPackage, GeoJSON or a Shapefile, by its ending. Without `--where`, it takes all of them, which saves a
file in another format.

```
geotiffy select buildings.gpkg --where "kind = 'roof' and height > 6"
geotiffy select buildings.gpkg roofs.shp --where "kind = 'roof'"
geotiffy select tracks.gpx tracks.gpkg
```

- `--where EXPRESSION`: which features to take. Only those for which it is true are taken: where a column it names is empty, it is
  neither true nor false, and the feature is left out.
- `--layer NAME`: the layer to read, of a GeoPackage, KML, KMZ or GPX file that holds several.
- `--as-layer NAME`: the name of the layer written, when it is not to be that of the layer read (or of the file, for one without
  layers).
- `--columns`, `--separator` and `--decimal`: how a table of points (.csv, .txt) is read, as in [info](#info).
- `--location TEST`: takes the features that lie so against at least one of the features of the file of `--with`: `intersects` (a
  point in common), `touches` (they meet only on their outlines or the ends of lines), `within` (inside it: a point on the outline is
  not), `contains` (the other inside it), `crosses` (a line across another, or from inside a polygon to outside), `overlaps` (of the
  same kind, sharing part of their inside, each with a part the other has not), `equals` (the same place, whatever the corners) or
  `apart` (no point in common with any of them). Several, given with commas or one `--location` each, take those that pass one. With
  `--where`, a feature must pass both. `--with-layer`, `--with-where`, `--crs` and `--with-crs` work as in
  [the tools that take two files](#tools-that-take-two-files).
- `--overwrite` replaces a result that exists, with all files of a Shapefile. The file read is never replaced.

```
geotiffy select buildings.gpkg --location within --with parcels.gpkg --with-where "owner = 'town'"
```

Every kind of shape, every column and the heights are written, and the new file is read back and compared before it takes its name.
What the new file does not keep is said on stderr before it is written, one note each: a Shapefile names columns with at most 10
letters and holds texts of at most 254 bytes; GeoJSON holds longitudes and latitudes of WGS 84 (RFC 7946), so other corners are
turned into them; corners without a height among others that have one are written at 0; the colours and widths of a KML, and its
heights above the ground, are not kept. A Shapefile holds one kind of shape, so features of several kinds are refused, as is GeoJSON
for features without a coordinate system.

`--json` prints:

| Name | What it holds |
|---|---|
| `file` | The file read |
| `features` | How many features it has |
| `selected` | How many were taken |
| `result` | The file written, or `null` |
| `not_kept` | The notes on what the new file does not keep, as texts |

### Expressions

`--where` takes an expression such as `height > 10 and kind = 'roof'`. The panel "Table" in the window takes the same.

| Part | Meaning |
|---|---|
| `height`, `"roof height"` | A column, bare or in double quotes. The case of its letters need not match, unless two columns differ only by it |
| `'roof'`, `'it''s'` | A text, in single quotes; two of them stand for one inside it |
| `12`, `-0.5`, `1e3` | A number |
| `true`, `false`, `null` | Values; `null` is an empty entry |
| `=` `<>` `<` `<=` `>` `>=` | Comparisons, also `==` and `!=`. Texts compare by their letters |
| `and` `or` `not` | Join comparisons |
| `+` `-` `*` `/` `%` | Arithmetic; `%` is the remainder |
| <code>&#124;&#124;</code> | Joins texts and numbers into a text |
| `kind like 'R%'`, `ilike` | `%` stands for any letters, `_` for one; `ilike` in any case |
| `kind in ('roof', 'shed')` | One of a list; `not in` none of it |
| `height is null`, `is not null` | Whether a feature has an entry |
| `$area`, `$perimeter`, `$length` | Of polygons and lines, in square metres and metres on the ellipsoid of the earth, or in the units of the file when it says no coordinate system |
| `$x`, `$y` | Of a feature that is a single point |
| `abs` `floor` `ceil` `sqrt` `round(x)` `round(x, places)` `min` `max` | Functions of numbers |
| `lower` `upper` `trim` `length` | Functions of a text; `length` counts its letters |
| `coalesce(a, b, ...)` | The first that is not empty |
| `if(condition, then, else)` | The second when the first is true, else the third |

An empty entry makes empty whatever it has part in, as in SQL: `height > 10` is neither true nor false for a feature without a
height. `and` is false when one side is false and `or` true when one side is true, whatever the other is. Division by zero is empty
too. Parts that cannot work together are an error before any feature is looked at, such as a text compared with a number, which names
the character where it is.

## Shape tools

These commands make new features from the points, lines and polygons of a file, and save them into a new GeoPackage, GeoJSON or
Shapefile, by its ending. The new features keep the columns and values of those they come from, unless the command says otherwise.

```
geotiffy buffer roads.gpkg verges.gpkg --distance 5 --ends flat
geotiffy dissolve fields.gpkg farms.gpkg --by farm
geotiffy hull trees.gpkg stands.gpkg --concave --by stand
geotiffy simplify fields.gpkg simple.gpkg --tolerance 0.5 --where "crop = 'wheat'"
```

They all take:

- `--where EXPRESSION`: the features to work on, by an [expression](#expressions). Without it, all of them.
- `--layer NAME`: the layer to read, of a GeoPackage, KML, KMZ or GPX file that holds several.
- `--as-layer NAME`: the name of the layer written, as in [select](#select).
- `--columns`, `--separator` and `--decimal`: how a table of points (.csv, .txt) is read, as in [info](#info).
- `--overwrite` replaces a result that exists, with all files of a Shapefile. The file read is never replaced.

A distance is in metres for a layer in longitudes and latitudes: each feature is worked on in a projection centred on it (azimuthal
equidistant), which is off by less than 0.1% within 500 km of its middle. In any other layer it is in the units of its coordinate
system. The new file is written, read back and checked as [select](#select) writes one, with the same notes on what it does not keep.
A feature that gives no shape, such as a polygon that a negative buffer makes vanish, is left out, and a note says how many. Ctrl+C
stops a long one, and leaves no file.

The command prints how many features it made from how many, and where they are saved. `--json` prints:

| Name | What it holds |
|---|---|
| `file` | The file read |
| `features` | How many features it has |
| `used` | How many were worked on: those `--where` picks, or all |
| `made` | How many features were saved |
| `left_out` | How many gave no shape |
| `result` | The file written |
| `not_kept` | The notes on what the new file does not keep, as texts |
| `problems` | For `fix`: what it could not mend, each with its `feature`, counted from 0, and `problem` |
| `merged` | For `delaunay` and `voronoi`: how many corners lay at the place of a corner of another feature, and became one with it |

### buffer

Draws polygons around features, at `--distance` from them. A negative distance shrinks polygons, and makes nothing of lines and
points.

- `--ends round|square|flat`: the shape of the ends of lines, and of the polygons around points, `round` by default. Points have no
  flat ends.
- `--corners round|mitred|bevelled`: the shape of the corners, `round` by default. A mitred corner is cut off where its edges meet at
  less than 60 degrees, as QGIS's mitre limit of 2 does.
- `--dissolve`: one feature of all the polygons, with the values of the first feature.

A round end or corner is drawn with 32 pieces to a circle. The new polygons have no heights.

### dissolve

Makes one feature of all the features, or with `--by COLUMN` one of those with the same value in that column (given several times, of
the same values in all of them). Features without a value are a group of their own. A new feature keeps the values of the first of its
features, as "Merge" in the panel "Edit" of the window does. Polygons are joined into one, without the borders between them; lines and
points are gathered into the feature as they are, with their heights.

### hull

Draws the convex hull around all the features, or with `--each` around each one, or with `--by COLUMN` around those with each value of
the column. `--concave` draws a concave hull, which follows the shapes inward: with a concavity of 2 when no number is given, a smaller
one makes a tighter hull and a larger one a hull nearer the convex one. A group whose corners lie on one line, or a single point, has no
hull and is left out. A hull keeps the values of the first feature of its group.

### centroids

Makes a point at the centroid of each feature, its centre of mass, which can lie outside a polygon shaped like a C. With `--inside`, a
point on its surface instead, which always lies inside a polygon or on a line.

### simplify

Takes corners out of lines and polygons, by the method of Douglas and Peucker: a line moves by no more than `--tolerance`. Borders
stay shared: a border that two polygons share is simplified once, so the polygons on both sides keep the same corners and no gap or
overlap opens between them. A corner is kept where taking it out would make a ring cross itself or another, or make a feature that was
right wrong (such as a hole left outside its outline), and each ring of a polygon keeps at least three corners. Corners that stay keep
their heights.

### densify

Puts corners into the edges of lines and polygons, evenly, so that no edge is longer than `--longest`. In a layer in longitudes and
latitudes, lengths are on the ellipsoid. A new corner gets a height between those of the ends of its edge.

### fix

Mends the polygons that [validate](#validate) finds wrong, by joining each feature's polygons with themselves: a ring that crosses
itself becomes polygons that do not, polygons that overlap become one, and a hole outside its outline becomes a polygon of its own.
Corners that stay where they were keep their heights. A feature that was right is kept as it is, and so is one that cannot be mended:
a note says what is still wrong with it, and `--json` lists it in `problems`.

### outlines

Makes a line of each ring of the polygons: the outline and each hole. Lines and points make nothing.

### parts

Makes each part of a feature a feature of its own, with the values of the feature: each polygon of a multipolygon, each line of a
multiline, and each point of a set of points.

### delaunay

Makes the Delaunay triangles over every point of the file and every corner of its lines and polygons, each triangle a polygon whose
corners have the heights of the points, so that the 3D view shows them as a surface. The edges of lines and of polygons are kept as
edges of the triangles (breaklines), so that no triangle crosses one: contour lines make a surface that follows them. Where two lines
cross, the place where they cross becomes a corner, with the height between the ends of the edge of the first feature there. Corners
at one place are one point, with the mean of their heights; `merged` counts those of different features, and a note says how many.
The triangles have no values. Fewer than three points in different places, or points that all lie on one line, are refused. The
triangles are worked out in the coordinates of the file, as QGIS does, also when they are longitudes and latitudes.

### voronoi

Makes a polygon around every point of the file and every corner of its lines and polygons: the area nearer to it than to any other,
with the values of its feature (of the first, for corners of several features at one place). Lines are no breaklines here. The
polygons around the outside end at the bounds of the points, widened on each side by `--margin` percent of their width and height, 10
by default. As for `delaunay`, the polygons are worked out in the coordinates of the file.

### Tools that take two files

These shape tools work on the features of a file with those of another, given with `--with`, which may be the same file. They take
the options of the shape tools, and for the other file:

- `--with FILE`: the other file of points, lines or polygons. It is only read.
- `--with-layer NAME`: its layer, when it holds several.
- `--with-where EXPRESSION`: which of its features to take, by an [expression](#expressions). Without it, all of them.
- `--crs EPSG` and `--with-crs EPSG`: the coordinate system of the file, and of the other, when it names none, as a table of points
  does. A file that names one keeps it, and a note says so. `join` takes neither, since places do not count in it.

A table of points as the other file is read as [info](#info) guesses it, from the names of its columns.

```
geotiffy clip roads.gpkg roads-in-town.gpkg --with town.gpkg
geotiffy intersection fields.gpkg soils-of-fields.gpkg --with soils.gpkg --where "crop = 'wheat'"
geotiffy join fields.gpkg named.gpkg --with owners.csv --on parcel --with-column id
geotiffy count-in parcels.gpkg trees-per-parcel.gpkg --with trees.gpkg --weight height
geotiffy nearest wells.gpkg nearest-road.gpkg --with roads.gpkg --within 500
```

The other file is taken into the coordinate system of the first. A file without a coordinate system and one with are refused
together, unless `--crs` or `--with-crs` gives it one. Shapes are cut in the coordinates of the first file, as QGIS does,
since the edges of a file are straight in them. A result with the values of both files has the columns of the first, then those of
the other: a name the first has already gets `_2`, or the next number that is free, as QGIS does. A piece left with no shape, such
as where polygons only touch, or a feature left out for having no match, is counted in `left_out`.

`--json` prints what the shape tools print, and:

| Name | What it holds |
|---|---|
| `with` | The other file |
| `with_features` | How many features it has |
| `with_used` | How many of them were used: those `--with-where` picks, or all |

#### clip, difference, intersection

`clip` keeps the parts of the features inside the polygons of the other file, and `difference` the parts outside them, with their
own values. `intersection` makes a feature of each part where a feature and a polygon of the other overlap, with the values of both.
The first file may hold points, lines or polygons, and the other's points and lines are not used. Points on an outline are inside.
Kept corners of lines and points keep their heights; a corner where a line is cut gets the height between the ends of its edge. The
polygons made have no heights.

#### symmetrical-difference, union

Both take two files of polygons. `symmetrical-difference` keeps what only one of them covers, each piece with the values of the
file it came from and none of the other's. `union` covers both together, each place once: the parts where they overlap with the
values of both, and the rest with the values of one.

#### crossings

Makes a point where the lines of the file cross those of the other, with the values of both, or without `--with`, where its lines
cross each other, between two features, once for each pair. A point takes the height between the ends of the first file's edge
there.

#### split

Cuts the lines and polygons of the file where the lines of the other cross them, each piece a feature with the values of its own.
A feature that no line crosses is kept as it is.

#### join

Gives each feature the values of the rows of the other file that hold the same in a column: `--on COLUMN` of this file, and
`--with-column COLUMN` of the other when it is not named the same. Numbers match by their value, a whole number and a number alike;
a text against a number is compared with the number as the table shows it; an empty value matches nothing. The other may be a plain
table: a CSV or TXT file, whose columns are all values, even those of coordinates, or a table of a GeoPackage without shapes. A
feature of the first file without a shape is joined too.

- `--matches each|first|summaries`: what a feature gets that matches several rows: a feature for each, with its values (the
  default, as QGIS does: nothing is lost); the first of them; or their count, in `count`, and the sum, mean, lowest and highest of
  each column of numbers, in `<column>_sum`, `_mean`, `_min` and `_max`.
- `--only-matched`: leaves out the features without a match, rather than keeping them with empty values.

#### join-location

Gives each feature the values of the other's features that pass `--test` against it: the tests of `select --location`, but `apart`,
`intersects` by default. `--only-matched` is as in `join`, and `--matches` also: `each`, `most` (the one it overlaps most, by area
where both are polygons, else by the length of its lines inside a polygon, else the first) or `summaries`.

#### count-in

Gives each polygon of the file the number of the other's points inside it, in `count`, or with `--weight COLUMN`, also the sum of
that column of them, in `<column>_sum`. A point on the outline of two polygons counts for both. With `--lengths`, the length of the
other's lines inside each polygon instead, in `length`, measured as `$length` does, and how many lines lie in it, in `count`.

#### nearest

Gives each feature the values of the nearest of the other's features, and in `distance` how far it is, between the closest points of
the two shapes: in metres for a file in longitudes and latitudes, worked out in a projection centred on the feature as for buffers,
otherwise in the units of its coordinate system. A feature inside a polygon is at 0.

- `--count N`: the nearest N, each a feature of its own, the nearest first.
- `--within DISTANCE`: only those within this distance.
- `--only-matched`: leaves out the features with none within the distance.

### Tools that take a raster

These shape tools give the features of a file the values of a raster, given with `--raster FILE`, which is only read. They take
the options of the shape tools, and:

- `--band N`: the band of the raster, counted from 1, which is the default.
- `--crs EPSG`: the coordinate system of the file, when it names none, as a table of points does. A file that names one keeps it, and
  a note says so.

```
geotiffy values-at wells.gpkg wells-with-heights.gpkg --raster ground.tif --name ground
geotiffy stats-in fields.gpkg fields-with-crops.gpkg --raster crops.tif --stats most-common,shares --prefix crop
geotiffy drape route.gpkg route-over-ground.gpkg --raster ground.tif --above 50 --along-edges
```

The places of the features are found on the raster in its own coordinate system. A file without a coordinate system is refused
against a raster with one, unless `--crs` gives it one. Values are those that a click on the map shows: with the scale and the offset
that the raster names. The features are saved with all their columns and the new ones, as the other shape tools save them; a name that
a column has already gets `_2`, or the next number that is free.

`--json` prints what the shape tools print, `raster`, the raster read, and what each tool says below.

#### values-at

Gives each point the value of the raster there, in a column named by `--name`, or by the raster's file. A point takes the value
between the middles of the four pixels around it, as [sample](#sample) does; with `--nearest`, or for a band of whole numbers, which
may be classes, that of the pixel it lies on. With `--all-bands`, a column for each band, the name followed by `_1`, `_2` and so on.
A point beside the raster or on a pixel without data gets no value, nor does a feature of several points ([parts](#parts) makes a
feature of each). Lines and polygons are refused: [centroids](#centroids) makes points of them, and [stats-in](#stats-in) sums up
the pixels inside polygons.

| Name | What it holds |
|---|---|
| `without_value` | How many points lie beside the raster or on a pixel without data, or have no place |
| `several` | How many features have several points, and got no value |

#### stats-in

Gives each polygon numbers about the pixels whose middle lies inside it, as [zones](#zones) counts them, a column each. `--stats LIST`
says which, separated by commas; `pixels,mean,lowest,highest` by default:

| Statistic | What it holds |
|---|---|
| `pixels` | How many pixels with data lie inside |
| `sum`, `mean`, `median` | Of their values. The median is the middle one, or halfway between the two middle ones |
| `lowest`, `highest`, `range` | The lowest and the highest value, and how far apart they are |
| `spread` | The standard deviation from the mean, divided by the count |
| `most-common` | The value of the most pixels, the lowest of several as many |
| `shares` | For each value, the percent of the polygon's area with data that it covers, by the ground: a column each, named by the value |

The columns are named by `--prefix`, or the raster's file, then `_` and the statistic, with `_` for `-`: `ground_mean`,
`ground_most_common`, `crop_3`. A band of fractions is refused for `most-common` and `shares`, and `shares` for polygons that hold
more than 100 different values together. `lowest`, `highest`, `range` and `most-common` are whole numbers for a band of whole
numbers. Pixels without data do not count. A polygon too small to hold the middle of a pixel takes the pixel under a place inside it;
one beside the raster, or over pixels without data only, gets 0 pixels and no other values. The median needs all the values of the
polygons in memory, at most 50 million pixels. Points and lines are refused: [buffer](#buffer) makes polygons of them, and
[values-at](#values-at) reads the values at points.

| Name | What it holds |
|---|---|
| `without_value` | How many polygons hold no pixel with data |
| `too_small` | How many were too small to hold the middle of a pixel, and took the pixel under them |

#### drape

Gives each corner of the points, lines and polygons the height of the raster under it, plus `--above HEIGHT`, in the unit of the band,
such as for a flight over the ground. A corner takes the value between the four pixels around it; with `--nearest`, that of the pixel
it lies on. With `--along-edges`, corners are put along each edge first, a pixel of the raster apart, so that a line follows the
ground. A corner where the raster has no value takes the height between the nearest corners of its line or ring that have one, by
the distance along it, and one at the end of a line that of the nearest; a point, or a line or ring with no value anywhere, keeps its
own heights. In KML, heights above the ground are replaced by these.

| Name | What it holds |
|---|---|
| `kept` | How many features kept heights of their own, where the raster has no value |
| `between` | How many corners where the raster has no value took their height from the nearest corners that have one |

## interpolate

Makes a GeoTIFF of one band of 32-bit fractions with the values of the points of a file of points, lines or polygons, and of the
corners of its lines and polygons, in between them. Pixels without a value hold no data. Each pixel takes the value at its middle.

```
geotiffy interpolate contours.gpkg ground.tif --pixel-size 0.5
geotiffy interpolate wells.gpkg depth.tif --like ground.tif --by distance --values depth --within 200
```

- `--by triangles` (the default): on the plane through the three points of the Delaunay triangle the pixel lies in, with the edges of
  lines and polygons kept as edges of the triangles, as in [delaunay](#delaunay). Pixels outside the triangles have no value.
- `--by distance`: the mean of the values of the nearest `--points` points (12 by default), each counting by 1 over its distance to
  `--power` (2 by default). With `--within DISTANCE`, only points this near count, and a pixel without any has no value. A pixel on a
  point has its value. Lines are no walls here.
- `--values COLUMN`: a column of numbers that holds the values. Without it, the heights of the points and corners. Corners at one
  place are one point with the mean of their values, and corners without a value are left out; notes say how many of each.
- `--where EXPRESSION` and `--layer NAME`, and for a table of points `--columns`, `--separator` and `--decimal`, as for the
  [shape tools](#shape-tools).

The pixels, as for [convert](#convert):

- `--pixel-size SIZE`: the side of a pixel, in the units of the result's coordinate system. The pixels cover the points, or the area,
  rounded out to whole pixels.
- `--crs EPSG`: the coordinate system of the result, when it is not to be that of the file. The points are converted into it first.
- `--like FILE`: the pixels of another file, instead of `--pixel-size` and `--crs`.
- `--area W,S,E,N` (with `--area-crs EPSG`) or `--polygons FILE` (with `--polygons-layer NAME`): the part to cover. Pixels with their
  middle outside the polygons, or outside the area on the pixels of another file, have no value.
- `--compression`, `--layout`, `--overwrite` and `--record` as for [convert](#convert).

Distances are in the units of the result's coordinate system, and in metres where those are longitudes and latitudes: across, they are
shortened by the cosine of the latitude in the middle of the pixels. The command prints how many pixels it made from how many points.
`--json` prints:

| Name | What it holds |
|---|---|
| `file` | The file read |
| `features` | How many features it has |
| `used` | How many were worked on: those `--where` picks, or all |
| `points` | How many places with a value the pixels have their values from |
| `merged` | How many corners lay at the place of another and became one with it |
| `without_value` | How many places had no value, and were left out |
| `outside` | How many corners the result's coordinate system cannot hold, which were left out |
| `width`, `height` | The size of the result, in pixels |
| `result` | The file written |

## heatmap

Makes a GeoTIFF of one band of 32-bit fractions: how many points of a file lie around each pixel, per square kilometre, each counting
less the farther it lies from the pixel's middle, down to nothing at `--radius`. The kernel is the quartic one (biweight) that QGIS
and ArcGIS use by default, 3/(pi r²) (1 - d²/r²)², so that over its area the heatmap adds up to the number of points, or the sum of
their weights. Each corner of a multipoint is a point. A file of lines or polygons is refused: [line-density](#line-density) takes
lines, and [centroids](#centroids) makes points of polygons.

```
geotiffy heatmap trees.gpkg trees.tif --radius 50 --pixel-size 5
geotiffy heatmap shops.gpkg shops.tif --radius 500 --like town.tif --weight staff
```

- `--radius DISTANCE`: how far a point counts, in the units of the result's coordinate system, and in metres where those are
  longitudes and latitudes.
- `--weight COLUMN`: a column of numbers that each point counts by. Points without a value are left out, and a note says how many.
- The pixels and the other options as for [interpolate](#interpolate). Without `--like`, the pixels cover the points widened by the
  radius.

Values are per square kilometre whatever the unit of the grid: on a grid in feet or in degrees as on one in metres. The command
prints how many pixels it made from how many points. `--json` prints:

| Name | What it holds |
|---|---|
| `file` | The file read |
| `features` | How many features it has |
| `used` | How many were worked on: those `--where` picks, or all |
| `points` | How many points count |
| `without_value` | How many features had no weight, and were left out |
| `outside` | How many features the result's coordinate system cannot hold, which were left out |
| `width`, `height` | The size of the result, in pixels |
| `result` | The file written |

## line-density

Makes a GeoTIFF of one band of 32-bit fractions: the length of the lines of a file within `--radius` of each pixel's middle, over
the area of that circle, in kilometres per square kilometre, as ArcGIS's line density. Points and polygons are refused:
[outlines](#outlines) makes lines of polygons.

```
geotiffy line-density roads.gpkg roads.tif --radius 1000 --pixel-size 50
```

`--radius`, `--weight COLUMN` (which the length of each line counts by), the pixels and the options as for [heatmap](#heatmap). In
JSON, `lines` holds how many lines count, in place of `points`.

## rasterize

Makes a GeoTIFF in which the pixels that the features of a file cover have their value. A polygon covers the pixels whose middle lies
inside it, and not those of its holes; a line covers one pixel at each step along it; a point covers the pixel it lies in: the same
pixels as GDAL's `gdal_rasterize`.

```
geotiffy rasterize fields.gpkg fields.tif --like ground.tif --values crop
geotiffy rasterize trees.gpkg count.tif --pixel-size 10 --overlap sum --elsewhere 0
geotiffy rasterize breaklines.gpkg heights.tif --pixel-size 0.5 --heights
```

- `--values COLUMN`: a column of numbers whose value a feature gives its pixels. Without it, 1. Features without a value are left
  out, and a note says how many.
- `--heights`: the heights of points, and along lines those between their corners. Polygons have none to give, and are refused.
- `--overlap last|sum|lowest|highest`: what a pixel that several features cover takes. `last` (the default) is the value of the last
  of them in the file. A feature counts once in a pixel, so with 1 for each, `sum` counts the features that cover it.
- `--all-touched`: every pixel a feature touches, also those its outline or a line only passes through.
- `--elsewhere VALUE`: the value of the pixels no feature covers. Without it, they hold no data.
- The pixels and the other options as for [interpolate](#interpolate).

The result holds the smallest kind of numbers that holds the values, and one value more for no data where it needs one: bytes for 1,
whole numbers of 16 or 32 bits for whole values, and 32-bit fractions otherwise (or for heights along lines), 64-bit beyond what
those hold. The value for no data is
0 when no feature has it, otherwise the highest or the lowest the kind holds. `--json` prints `file`, `features`, `used`, `width`,
`height` and `result` as [heatmap](#heatmap) does, and:

| Name | What it holds |
|---|---|
| `rasterized` | How many features gave pixels a value |
| `without_value` | How many features had no value, and were left out |
| `outside` | How many features the result's coordinate system cannot hold, which were left out |
| `numbers` | The kind of numbers of the result, as `info` names it: `Byte`, `Int16`, `UInt16`, `Int32`, `UInt32`, `Float32` or `Float64` |

## distance

Makes a GeoTIFF of one band of 32-bit fractions: how far the middle of each pixel lies from the nearest cell of a raster that has a
value, or from the nearest feature of a file of points, lines or polygons. Both are exact. Distances are in the units of the
coordinate system, and in metres where those are longitudes and latitudes: across, each row by the cosine of its own latitude.

```
geotiffy distance classes.tif to-water.tif --to-values 5,6
geotiffy distance roads.gpkg to-roads.tif --like ground.tif --within 500
```

- From a raster, the result has its pixels. `--band N` is the band whose cells to measure to, 1 by default; `--to-values LIST`
  measures only to cells of these values, such as `5,6`, after the scale and offset the file names. Cells without data, or hidden by
  a mask, are never measured to. A raster too large for memory is worked on in parts, through a scratch file of 4 bytes for each
  pixel beside the result, which is removed afterwards.
- From features, the distance is to their edges and points, and 0 inside polygons (but not in their holes). The pixels and the other
  options as for [interpolate](#interpolate). Without `--like`, the pixels cover the features widened by `--within`.
- `--within DISTANCE`: pixels farther than this from all have no data.

The command prints how many pixels it made and how many cells or features it measured to. `--json` prints, from a raster:

| Name | What it holds |
|---|---|
| `file` | The file read |
| `band` | The band measured to |
| `cells` | How many cells were measured to |
| `width`, `height` | The size of the result, in pixels |
| `result` | The file written |

and from features `file`, `features`, `used`, `width`, `height` and `result` as [heatmap](#heatmap) does, with `measured`: how many
features were measured to.

## lineup

Finds how far a surface lies from another of the same ground, such as two drone flights over a site that their GPS placed apart, and
with a result, writes a copy moved onto it. The pixels of the copy are those of the surface, unchanged: only the place it says it lies
at is moved, so nothing is resampled.

```
geotiffy lineup june.tif may.tif
geotiffy lineup june.tif may.tif june-lined-up.tif --unchanged roads.geojson
```

The shift is found from the slopes of the ground that both show, which heights that differ everywhere by the same do not change. The
other surface is read onto the pixels of the first in up to 64 samples spread over the overlap. Each sample is compared at whole pixels,
from coarse to fine, and then to a small part of a pixel. Samples with too little relief in two directions, such as a flat field or one
long straight bank, say nothing, and neither do those that match poorly. The shift is the mean of the samples that lie within half a
pixel of their median: at least 3 must, and a third of those that found one. Otherwise it is an error that says how many agree, since
the surfaces may show other ground, or too much has changed. On the synthetic surfaces of the tests, and on a drone survey moved by
parts of a pixel, it is found to a tenth of a pixel.

- `--farthest DISTANCE`: the largest shift to look for, in the unit of the coordinate system. By default a 32nd of the shorter side of
  the overlap, from 2 to 64 pixels. More than 256 pixels is an error.
- `--unchanged FILE`: polygons of ground that did not change between the surveys, such as roads and roofs: GeoJSON, a Shapefile, a
  GeoPackage, KML or KMZ, with `--unchanged-layer NAME` as `--polygons-layer` in [zones](#zones). The heights of the copy are then
  lowered by how much higher it lies there than the other, the median, or raised by how much lower. It needs a result.
- `--band`, `--other-band`: counted from 1, which is the default. The copy holds that band alone.
- `--compression`, `--quality`, `--tolerance`, `--layout`, `--overwrite` and `--record` work as in `convert`. An area, a coordinate system, a pixel
  size or a kind of number are refused, since the copy keeps the pixels of its surface: `convert --like` brings it onto those of the
  other afterwards.

In JSON:

| Field | Meaning |
|---|---|
| `file`, `other`, `result` | The files as they were given. `result` is `null` without one |
| `moved` | `east` and `north`: how far the copy is moved, in `unit`, that of the coordinate system (`metre`, `degree`, or `null` when it names none). `across` and `down`: the same in pixels, to the right and down |
| `samples` | The samples with enough relief to find a shift |
| `agreeing` | Those of them that agree on it |
| `spread` | How far those that agree lie from the shift, on average, in pixels |
| `higher_by` | How much higher the surface lay than the other on the unchanged ground, which the copy is lowered by. `null` without `--unchanged` |
| `unchanged_pixels` | The pixels of unchanged ground where both have data, which were compared. `null` without `--unchanged` |

## change

Says how two surveys of the same ground differ, such as two drone flights over a quarry or a building site: how much was taken away
(cut) and how much was added (fill), on how much ground, and with `--areas`, where. The earlier survey comes first, and it is read onto
the pixels of the later one, as in [zones](#zones).

```
geotiffy change may.tif june.tif --ignore-below 0.05
geotiffy change may.tif june.tif --ignore-below 0.05 --areas changes.gpkg --smallest 25
```

The change of each pixel is the later height less the earlier one. Where it is lower by at least `--ignore-below`, it is cut, and where
it is higher by at least that much, fill; smaller changes are left out, and the text and JSON always say how much they hold, since a
threshold that is too high hides real change. Volumes and areas are measured on the ground, as in [volume](#volume), in cubic and square
metres when the coordinate system and the unit of the heights say enough, and they are never negative: what is cut or fill is said apart.
Heights in another unit than those of the later survey, such as feet, are brought into its unit. Pixels where one of the surveys has no
data count for neither.

Before it sums, it looks for a shift between the surveys, as [lineup](#lineup) does. When they look shifted by more than a fifth of a
pixel, a note on stderr says by how much: every slope would then show as cut on one side and fill on the other, which is not there.
Line them up first.

When the surveys name different systems for their heights, a note says that too: [heights](#heights) converts one of them. The report
says it, and which one was converted when the file says how it was made (`--record`).

- `--ignore-below HEIGHT`: in the unit of the heights of the later survey, 0 or more. By default 0, which ignores nothing.
- `--areas FILE`: each patch of cut and each patch of fill whose pixels touch at a side becomes a polygon, numbered by its volume,
  the largest first, with the fields `number`, `change` (`cut` or `fill`), `area`, `volume` and `largest` (the most it was lowered or
  raised). GeoJSON, a Shapefile or a GeoPackage, by its ending, as in [contours](#contours); the layer of a GeoPackage is `areas`.
- `--smallest PIXELS`: areas of fewer pixels are not numbered, and the text says how many there are and how much they hold. The totals
  count them.
- `--most COUNT`: more areas than this, 1,000,000 by default, are an error before any is drawn.
- `--band`, `--before-band`: counted from 1, which is the default.
- `--polygons FILE`: also the change inside each polygon, such as the parts of a site, with `--polygons-layer` and `--name` as in
  [zones](#zones). A pixel in several polygons counts in each.
- `--report FILE.html`: a report of the change, in one HTML file that loads nothing from elsewhere and can be sent as it is. It gives
  cut, fill and net with their areas and what was ignored, the same for each polygon of `--polygons`, whether the surveys look shifted,
  a picture of the change with cut in red and fill in blue, and the coordinate system and the height system that each file names, or
  that it names none.
- `--units metric|us`: what the report shows sizes in, heights too: metres, hectares, cubic metres and tonnes, or feet, acres, cubic yards
  and tons of 2000 pounds. Without it, metric, with heights in the unit of the surface. What the command prints stays the same.
- `--overwrite` replaces a file of areas, with all files of a Shapefile, and a report that exist.

In JSON:

| Field | Meaning |
|---|---|
| `before`, `after` | The files as they were given |
| `ignore_below`, `unit` | The threshold, and the unit of the heights of the later survey (`null` when it names none) |
| `in_metres` | Whether volumes are in cubic metres and areas in square metres. If not, in cubic and square units of the raster |
| `cut`, `fill`, `net` | The volumes taken away and added, and fill less cut |
| `cut_area`, `fill_area` | The ground they lie on |
| `largest_cut`, `largest_fill` | The most that the ground was lowered and raised, in `unit`. `null` without any cut or fill |
| `ignored_cut`, `ignored_fill`, `ignored_area` | What changed by less than `ignore_below`, and the ground it lies on, with the ground that did not change at all |
| `area_without_data` | Where one of the surveys has no data |
| `shift` | When they look shifted: `east`, `north` and `unit` as in [lineup](#lineup), and `across`, `down` in pixels. Otherwise `null` |
| `areas` | With `--areas`: `file`, `list` (each area with `number`, `change`, `pixels`, `area`, `volume`, `largest`, and `west`, `south`, `east`, `north` in the coordinates of the later survey), `left_out` (the areas not numbered) and `left_out_cut`, `left_out_fill` (what they hold). Otherwise `null` |
| `within` | With `--polygons`, for each: its `name` and the fields from `cut` to `area_without_data` above, for the pixels inside it. Otherwise `null` |
| `left_out` | With `--polygons`, how many features have no polygons and are left out. Otherwise `null` |

## overviews

Builds smaller copies of a file beside it (`map.tif.ovr`), so that programs show it quickly at every size. The file itself is
not changed. `--overwrite` replaces those that are beside it already. Without it, that is an error. The window does this by itself
for a file of 50 million pixels or more.

For a [folder of tiles](#a-folder-of-tiles) it is one file in that folder, `geotiffy-tiles.ovr`, and a second one, `geotiffy-tiles.ovr.msk`, where
a mask hides pixels.

## picture

Draws the whole file as a PNG picture, in the file's own coordinate system. Places without data are see-through. The name of the
picture ends in `.png`.

Given a [project](#projects) (a name ending in `.geotiffy`), it draws the project's shown layers over each other, each with its style
and opacity, over the part of the map the project shows, in the map's coordinate system. `--style` is then an error. A layer whose file
is missing or cannot be read is an error too, which names the file.

Given a GeoJSON, Shapefile or DXF file, it draws all its points, lines and polygons, in the file's own coordinate
system, or by its bare numbers when it names none. `--size` is then the longer side itself, with a margin of a few pixels in it, so
that points and outlines at the edge are whole. `--style` is then a style that the window saved for such a file: that of a raster is
an error, and the other way round. The file is read whole, so one that would take more than
1 GB of memory is an error, and so is one that holds nothing with a place. A project without a view is drawn with the same margin
around its vector layers.

A layer of a GeoPackage (`.gpkg`) is drawn in the same way, and a raster of one as any raster. `--layer NAME` says which one; a
GeoPackage that holds a single layer or raster needs no name, and with several and no name the error lists them, as [`info`](#info)
does. The style of a layer or raster is kept beside the file under its name (`site.gpkg.roads.style.json`), also when the file
holds only that one. A KML, KMZ or GPX file is drawn in the same way: a layer of a KML in the looks that its file gives its places,
unless a style is kept for it or given.

A table of points (`.csv`, `.txt`) is drawn in the same way, read as [`info`](#info) reads it, with the same `--columns`, `--separator`
and `--decimal`. A table whose header does not say where its places are is an error that names `--columns`.

On Windows, a project can name files on other computers (`\\server\maps\a.tif`), and opening one offers that computer your login. Such a
project is an error that names the computers, also when the layer is not shown, unless `--other-computers` is given. The computer that
the project itself lies on does not count.

- `--style`: a style saved in the window. Without it, the style kept beside the file (`map.tif.style.json`, `fields.geojson.style.json`)
  is used, and without that one the look in which the window first opens the file. The contour lines of a raster's style are drawn over
  its colours, with their difference worked out for the size of the picture when it follows the zoom.
- `--size`: the longer side of the picture in pixels, 2000 by default and at most 10000. The picture never has more pixels
  than the file, or than the finest layer of a project.
- `--basemap`: map tiles downloaded from a service and drawn under everything, in the coordinate system of the file or the map:
  `openstreetmap`, `sentinel-2-cloudless` (satellite pictures of 2025, for non-commercial use only), or the address of another
  service, with `{z}`, `{x}` and `{y}` where the level, column and row of a tile go
  (`https://tiles.example.com/{z}/{x}/{y}.png`). A file without a coordinate system is then an error.
- `--crs`: the EPSG code of the coordinate system that the numbers of a table are in, or those of a GeoJSON, Shapefile or DXF file
  that names none. A basemap needs it. For a raster or a project it is an error.
- `--layer`: the name of the layer or raster to draw of a GeoPackage, KML, KMZ or GPX file. For other files and for a project it is an error.
- `--other-computers`: opens the files of a project that lie on other computers. Give it only for a project you trust.
- `--theme NAME`: draws a project as one of its map themes shows it (see [Projects](#projects)), without changing the file. A name that
  the project has no theme of is an error that lists those it has. For a file it is an error.
- `--view N`: draws view 1 or 2 of a project as the window kept it, without changing the file: its place, its map theme (unless `--theme`
  names another) and, when it was seen in 3D, its 3D view. A project with one view has no view 2, which is an error. For a file it is an
  error. Without `--view`, a project is drawn from above at its `view`, as before.
- `--bookmark NAME`: draws the place of one of a project's bookmarks, seen from above, in place of its `view`, without changing the file;
  with `--theme`, as that theme shows it. A bookmark that the window kept in 3D is drawn in 3D with its camera, over the heights of the 3D
  view of `--view`, or else of the ground of the project or its top raster layer. A name that the project has no bookmark of is an error that lists those it has. For
  a file it is an error.
- **In 3D**, heights of features that say what they count from are brought to what those of the ground count from, when both are known and the model
  is on this computer; else the layer lies on the ground, with a note. A mission needs the ground to say it, in its file or by `heights_from` in
  the project. The picture is `--size` pixels wide and two thirds of that high. Every tile in sight is read before it is drawn, and the
  labels of features above the ground are written over it, the nearest first, where the ground does not hide them. Around the ground it
  is see-through. Decorations are left out, with a note. It is drawn on a graphics card where there is one, and else on a software
  adapter; without either, it is an error that says so (on Linux without a graphics card, install Mesa, whose software drivers draw
  without one). `WGPU_ADAPTER_NAME` chooses the adapter by a part of its name, as for the window.
- `--scale-bar[=UNITS]`: a scale bar at the bottom left, of a round length on the ground in the middle of the picture: `metric` (metres
  and kilometres, also without a word), `imperial` (feet and miles) or `nautical` (nautical miles). On a map without a coordinate system
  it is in the map's units, and a note says so.
- `--north-arrow[=NORTH]`: an arrow at the top right that points to `true` north (also without a word), or to `grid` north, up along
  the map's own grid.
- `--grid[=SYSTEM]`: lines of equal coordinates, with the coordinates along the left and bottom edges: in the map's coordinate system
  (`map`, also without a word), in `degrees`, or in another system by its EPSG code (`--grid=32631`). Each way has its lines 1, 2 or 5
  times a power of ten apart (or a number of minutes or seconds, when they are written with them), the least that keeps them 100
  pixels apart or more. A grid in
  another system is drawn only where that system is meant to be used, and a note says when that leaves none.
- `--grid-spacing NUMBER`: how far apart the lines of the grid are, in the units of its system. It needs `--grid`. Lines that would be
  closer than 6 pixels are drawn farther apart, and a note says how far.
- `--title TEXT`: a title at the top. `--note TEXT`: a line of small text at the bottom left. Each is at most 500 characters.
- `--overwrite`: replaces an existing result. Without it, that is an error.

The scale bar, north arrow, grid, title and note are the decorations of the map. A project keeps its own (see `decorations` in
[Projects](#projects)), which the picture shows; each option replaces the one of its kind, without changing the file. Their sizes count a
pixel as a point of a window. A decoration that cannot be drawn as asked is drawn as it can be or left out, with a note on stderr, and the
exit code is still 0.

Tiles of a basemap are kept on the disk and used again while their service says they are fresh, so a tile is downloaded once:
in `%LOCALAPPDATA%\geotiffy\tiles` on Windows, `~/Library/Caches/geotiffy/tiles` on macOS and `$XDG_CACHE_HOME/geotiffy/tiles`
(or `~/.cache/geotiffy/tiles`) on Linux, or in `cache/tiles` beside the settings if those are kept elsewhere: in a folder
`geotiffy-settings` beside the program, or in the file that `GEOTIFFY_SETTINGS` names. The oldest are deleted past 500 MB. Without a network, kept tiles are used however old they are. A tile that cannot be had leaves its place
see-through, with a coarser tile enlarged when there is one, and a note on stderr says how many are missing; the exit code is still 0.
The picture carries the credit its services ask for in its `Copyright` text, and a note on stderr asks to show it wherever the
picture is shown. A service is asked for at most two tiles at once, and left alone as long as it asks to be, or for a minute
when it did not answer 8 times in a row.

A style that is damaged, made by a later version, or names a band that the file does not have is an error, also when it is
the one beside the file. The window opens such a file in its first look instead, and says why.

Of a large file without overviews only samples are read, so the picture is rough. A note on stderr says so, and the exit code
is still 0. [`geotiffy overviews`](#overviews) builds them, and so does opening the file in the window.

## tiles

Makes map tiles: the map cut into small square pictures at several levels of zoom, as web maps and apps on phones load them. It takes what
[`picture`](#picture) takes and draws it in the same way: a raster, a file of points, lines and polygons, or a project with its shown layers and
their labels. The tiles are in Web Mercator (EPSG:3857) and cover all that the layers cover, wherever the project was looking. A map without a
coordinate system is an error.

- **A name ending in `.mbtiles`** makes one file, which apps on phones and QGIS open.
- **Any other name** makes a folder with a picture for each tile, `14/8190/5449.png`: its level, its column from the west and its row from the
  north. A web map takes them as `{z}/{x}/{y}.png`. `tiles.json` beside them (TileJSON) has the area and the levels. A folder that holds
  anything already is an error, also with `--overwrite`.

A tile where the map shows nothing is not written. Colours that follow the values in sight are worked out once for the whole map, and
labels are placed once for each level, so that neighbouring tiles fit together. Basemaps are left out, since their tiles belong to the service, and
so are decorations; a note on stderr says so. Every tile is read back before the result gets its name, and one that is stopped or fails leaves
nothing behind.

- `--levels 14-21`: the coarsest and the finest level, or a single one, from 0 to 22. Each level is twice as fine as the one before and takes
  up to four times as many tiles. Without it, from the level at which the map fits in a tile to the one whose pixels are closest to those of
  the finest raster; for shapes alone, to 18. More than a million tiles are an error.
- `--format`: `png` (the default) loses no detail and is see-through where the map is empty, `jpeg` is smaller and white there, `webp` is
  smaller and see-through there.
- `--quality`: of `jpeg` and `webp`, from 1 to 100, and 85 without it. For `png` it is an error.
- `--tile-size 512`: tiles of 512 pixels for the same ground, with lines and letters twice as large, for screens with small pixels. 256 is the
  usual.
- `--style`, `--theme`, `--layer`, `--crs`, `--other-computers`: as for `picture`.
- `--overwrite`: replaces an existing `.mbtiles` file.
- `--json`: prints `file`, `is_folder`, `levels` (each with its `level` and `tiles`), `tiles` and `bytes` together, and `bounds`, the area of
  the map with `west`, `south`, `east` and `north` in degrees.

## print

Prints a layout of a [project](#projects) as a PDF file when the result's name ends in `.pdf`, or as a PNG picture of its page, white
where nothing is drawn, when it ends in `.png`. A layout is a page of paper with
maps, their legends, scale bars and north arrows, texts and pictures, each in a rectangle, drawn in their order, the first at the bottom
(see `layouts` in [Projects](#projects)).

- `--layout NAME`: the layout to print. A project with one layout needs none. With several and no name, or a name that the project has no
  layout of, it is an error that lists those it has.
- `--dpi DOTS`: how many pixels an inch of paper is, from 72 to 600, 300 by default. A PNG page of more than 100 million pixels is an
  error that says the most that fits: an A0 page fits at 254. In a PDF, it is the resolution of the pictures of rasters, basemaps and
  3D views, and has no such bound.
- `--jpeg QUALITY`: for a PDF, makes those pictures JPEG of this quality, from 1 to 100, for a smaller file. They are lossless without
  it; what they leave see-through stays lossless, and picture items keep their own pixels. With a PNG it is an error.
- `--page NUMBER`: only this page of the layout's atlas, counted from 1.
- `--other-computers` and `--overwrite` as for [`picture`](#picture).

A layout with an atlas is a page for each feature of a vector layer (see `atlas` in [Projects](#projects)), and prints as one PDF of all
its pages. With `{page}` or `{feature.COLUMN}` in the result's name, not in its folder, it prints a file of each page instead, a PDF or a
PNG picture, and the command prints the name of each file it wrote, one a line, in the order of the pages: `pages/{feature.name}.pdf`.
The name may also hold `{pages}`, `{layout}`, `{project}` and `{date}`. What no system's names can hold (`/ \ : * ? " < > |` and
control characters) becomes `_`, so that no value of a column writes outside the folder; a name Windows keeps for a device, such as
`CON`, gets a `_` before it; an empty name takes the page's number; a long one is cut at 200 bytes; and names that differ only in case
get ` (2)`, ` (3)` and on. Every file is checked, against what exists and against the files the project reads, before the first is
written. A PNG picture holds one page: for an atlas of more pages without such a field, it is an error that says to add `{page}`.

A map item shows its place as `picture` draws it, filling the item, or at its scale around the middle of its place. What a style
gives in pixels, the widths of lines, the sizes of points and labels and the spacing of contour lines, is that many points on paper (1/72
inch), and a layer kept to some scales is drawn by the scale on paper. Tiles of a basemap are drawn a pixel to a point. A map seen in 3D
is drawn as `picture` draws it in 3D, which needs a graphics card or a software adapter; its scale and grid are left out, with a note, and
its north arrow turns with the camera.

A legend lists, under its title, the layers its map shows, from the top down, under the names of their groups, each with what its colours
stand for, as the window's legend does: a ramp with the texts of both ends, a colour for each class or value, or a note. A layer of one
colour has it beside its name. The rows flow into the columns, and those that do not fit are left out, with a note that says how many.
A scale bar and a north arrow fill their rectangles. A text is written in lines, with its fields filled in: `{date}` the computer's date,
as 2026-12-25, `{project}` the name of the project's file without `.geotiffy`, and `{scale}` (as 1:25,000) and `{crs}` of its map; in an
atlas, `{feature.COLUMN}` what the page's feature holds in that column, `{page}` and `{pages}`. A picture is fitted into its rectangle,
in the middle.

On each page of an atlas, the map item that follows the feature shows it, with room around it; at a scale of its own, it is only centred
on it, and a point is centred in the item's own place. Every map draws the atlas layer's other features as the atlas says: faded, at 30%
of the layer's opacity, as styled, or hidden. A map that marks another draws the rectangle that map shows on the page, cut at its own
edges. Notes of some pages say which: `pages 1 and 3: ...`.

What a layout names that the project lacks, a view, a bookmark, a map theme, a map item or a file, is an error that names the item, so
that no page is printed with a hole in it. What cannot be drawn as asked is said in a note on stderr, and the exit code is still 0; tiles
of a basemap are credited as for `picture`.

In a PDF, lines, shapes, labels and text are written as such, sharp at any size, and the text copies as it is written. Each map item seen
from above in a coordinate system is placed on the earth (a geospatial viewport, as ISO 32000-2 describes: its rectangle, its corners in
degrees and its coordinate system), so that readers which know of it give the place under the pointer; of a map partly off the page, the
part on it. A map with no coordinate system, or seen in 3D, is not placed, and a note says so. The document's title is the layout's
name, the credits of basemaps are in its information, and it has no date, so the same layout gives the same file.

## pack

Packs a [project](#projects) with everything it is made of into one folder, or into one zip file when the result's name ends in `.zip`, to hand to somebody else. Nothing is
changed where it lies, and every file goes as it is, but a photo with something hidden (below). The project in the pack has the name of the pack (`site.geotiffy` in the folder `site`, or in `site.zip`, which holds one
folder `site`), and names its files from its own folder, so it opens wherever the pack lies.

The pack holds:

- `files/`: the file of every layer, hidden ones too, with the files that belong to it: those that its kind consists of (the parts of a Shapefile, a world file, overviews),
  and its style, overviews and mask, which are named after it whole (`dem.tif.style.json`, `dem.tif.ovr`). Other files that only begin with its name stay. A second file of the same name goes to `files/2/`, a third to `files/3/`. A folder of tiles is a folder there, with the
  tiles that are one raster.
- `pictures/`: the pictures of its layouts.
- `findings/`: the file of findings of the project, and in the folder beside it the photos that its findings name. **Photos go as they are, with what they say of their
  place, their time and the camera**; the report below holds their pixels alone. What is drawn on a photo ([`marks`](#marks)) goes along in the file beside it.
  **A photo with something hidden is written anew** with that in its pixels, at most 4096 pixels long, and says only its place, its direction and its time: what was
  hidden never leaves the computer. Marks that cannot be read are an error, since they may hide something.

Not in the pack, and said in a note: basemaps, which are drawn from the internet where the pack is opened too (a service that was added on this computer only once it is
added there), and files that a layer names in other folders, as a virtual raster does. A layer whose file is gone is an error, and nothing is written.

- `--report`: puts the report of the findings and their table beside the project, for who has no Geotiffy: `NAME-report.html` and `NAME-findings.csv`, as `--report` and
  `--csv` of [`findings`](#findings) write them. `--report-title`, `--per-page` and `--under` are those of `findings`. A project without findings is an error.
- `--list`: only says what the pack would hold, each file with its size and where it lies, and writes nothing. The result may be left out. A photo with something hidden
  is listed as it lies, since what it becomes is known only when it is written, and the marks that stay with it are not listed: the pack then holds a file more for each such photo.
- `--overwrite` replaces a zip file that is there. A folder that holds anything is never replaced, and neither is a file of the project.
- `--other-computers` as for [`picture`](#picture).

The zip is not compressed, since rasters and photos are packed already, and may be larger than 4 GB, which every current program for zip files reads. The disk must have room
for all of it, or nothing is written. Stopped with Ctrl+C, it leaves nothing behind.

In JSON: `result`, `zip` (`true` or `false`), `project`, `report` and `csv` (the names in the pack, or `null`), `count` (the files in the pack, with the project), `bytes`,
`notes`, and `files`, each with its `name` in the pack, `from` where it was read, and its `bytes`. With `--list`, only `files`, `bytes` and `notes`.

## marks

Lists, draws and takes away the marks on a photo of a [finding](#findings): arrows, circles, text, and boxes that hide what nobody else is to see.

```
geotiffy marks site-photos/crack.jpg
geotiffy marks site-photos/crack.jpg --arrow 0.2,0.8,0.45,0.6 --text "0.1,0.1,Crack, 3 mm wide" --colour yellow
geotiffy marks site-photos/crack.jpg --blur 0.6,0.3,0.9,0.5
geotiffy marks site-photos/crack.jpg --save crack-marked.jpg --longest 2000
```

The photo is never changed: its marks are kept in a file beside it, whose name is that of the photo with `.marks` behind it, and are put onto its pixels wherever it is
shown, as in the report of the findings. Places are fractions of the picture as it is seen upright: across from the left and down from the top, each from 0 to 1. What
reaches beyond the picture ends at its edge. A photo has at most 200 marks.

- `--arrow ACROSS,DOWN,ACROSS,DOWN`: from its tail to its tip.
- `--circle ACROSS,DOWN,ACROSS,DOWN`: the circle or oval that fills the box between two corners.
- `--text ACROSS,DOWN,WORDS`: text with its top left corner at the place, at most 200 characters. Long text goes on in lines below.
- `--blur ACROSS,DOWN,ACROSS,DOWN`: hides the box between two corners as large squares, each of the mean colour of what it covers, so that what was there cannot be
  worked out from what is left. At most three squares lie across the shorter side of the box. It is drawn under the other marks.
- `--colour red|yellow|white|black` for the arrows, circles and text that this adds. Without it, red.
- `--remove NUMBER` takes a mark away, by its number in the list, and `--clear` all of them, before any that this adds. Each can be given several times, as the marks can.
- `--save FILE` writes the photo with its marks as a picture of its own: a JPEG or, when the name ends in `.png`, a PNG, no longer than `--longest` pixels (4096 without
  it, which is the most). It holds pixels and nothing else: not where the photo was taken, nor when or with what. `--overwrite` replaces a file that is there, never
  the photo itself.

It prints the marks as they are kept, numbered. A photo that is not there is an error. In JSON: `photo`, `saved` (the file, or `null`), and `marks`, each with its `kind` (`arrow`, `circle`, `text` or `blur`),
`from` and `to` (two numbers each; `to` is `null` for text), `words` (for text, else `null`) and `colour` (`null` for a blur).

## Projects

The window saves a map as a project: a JSON file ending in `.geotiffy`. It opens one given on the command line too
(`geotiffy map.geotiffy` or `geotiffy view map.geotiffy`). Other programs may write one:

```json
{
  "geotiffy_project": 3,
  "crs": { "name": "WGS 84 / UTM zone 17N", "epsg": 32617, "definition": { "type": "ProjectedCRS", "...": "PROJJSON" } },
  "view": { "west": 500050, "south": 4499500, "east": 500450, "north": 4499900 },
  "layers": [
    { "file": "data/fields.geojson", "name": "Fields", "shown": true, "opacity": 1, "vector": { "colour": "#e6194b", "line_width": 1.5, "point_size": 6, "fill": 0.25 } },
    { "file": "data/hills.tif", "name": "Hills", "shown": true, "opacity": 0.5, "style": { "geotiffy_style": 1, "...": "as in a style file" } },
    { "name": "Town map", "shown": true, "opacity": 1, "basemap": { "name": "Town map", "address": "https://tiles.example.com/{z}/{x}/{y}.png", "finest_level": 19, "credit": "Example town" } },
    { "name": "OpenStreetMap", "shown": true, "opacity": 1, "basemap": { "service": "openstreetmap" } }
  ]
}
```

- `layers` go from the top down, at most 1000, and groups of them: `{ "group": { "name": "Survey", "shown": true, "open": true,
  "layers": [...] } }` holds layers and other groups, at most 32 inside each other. A hidden group hides all that is inside it, and `open`
  says whether the window lists what is inside it. A group may be empty. Everywhere else, `layer` counts the layers from the top, from 1,
  also those inside groups, and groups are counted from the top, from 1, also those inside other groups.
- `file` is relative to the project's folder, with forward slashes, for a file inside that folder, and the full name for any other.
- `crs` is the map's coordinate system, as PROJJSON in `definition`, or else by its `epsg` code alone. `null` lets the first layer set it.
- `view` is the part of the map in view, in its coordinate system, or `null`.
- `style` is what a style file holds.
- A layer has either `file` and `style` (a raster), or `file` and `vector` (a GeoJSON, Shapefile or DXF file, a layer of a
  GeoPackage or a table of points, known by the ending of its name), or `basemap`, or `style` and `live` (a live layer).
- `layer` beside `file` and `style` names the raster of a GeoPackage or the picture of a KML or KMZ, as in `"layer": "ground"`. A
  file with a single raster needs none. For a layer without the style of a raster it is an error.
- `layer` in `vector` names the layer of a GeoPackage, KML, KMZ or GPX file, as in `"layer": "roads"`. A file with a single layer needs none. A
  layer that the file no longer has cannot be drawn, and the message lists those it has. For a table it is an error.
- `table` in `vector` says how a table of points (`.csv`, `.txt`) is read, as in
  `"table": { "separator": "semicolon", "decimal": "comma", "header": true, "east": "x", "north": "y", "height": "z" }`:
  `separator` and `decimal` in the words of the options of [`info`](#info), whether the first row is a `header`, and the columns
  `east`, `north` and, if there is one, `height`: each by its name in the header, or by its number, counted from 1. Names hold
  when the table gets more columns or another order of them. A layer whose table no longer has a named column cannot be drawn,
  and the message says which. Without `table`, the table is read as it seems to be. For another file it is an error.
- `vector` is how points, lines and polygons look: `colour` as `#rrggbb`, `line_width` (0 to 100 pixels) for lines and outlines,
  `point_size` (0 to 100 pixels) across a point, and `fill`, how much of what lies below a polygon hides, from 0 to 1. For a file
  that names no coordinate system, `crs` (as that of the map) says what its numbers are in; without it they are taken to be in the
  system of the map. `shape` is what points are drawn as: `circle` (also without it), `square`, `triangle`, `diamond` or `cross`.
- `colour_by` in `vector` gives each feature a colour by what it holds; without it all have `colour`, as do features that have no
  value. It names a `column`, or none for the heights, and one of three ways:
  `"ramp": "viridis", "range": [0, 10]` (from the first colour of a ramp to its last, `"reversed": true` to turn it round),
  `"ramp": "viridis", "classes": { "split": "equal_steps", "limits": [2.5, 5] }` (one colour of the ramp below the first limit, from
  each limit to the next, and from the last one on, at most 32; `split` says how the limits were found: `equal_steps`, `equal_counts`
  or `typed`), or `"values": [{ "value": "oak", "colour": "#e6194b" }], "others": "#808080"` (a colour for each text or whole
  number of the column, at most 100, and one for all others). `"colour_by": { "from_file": true }` draws each feature of a KML or KMZ
  in the colours and widths of its own style in the file, and what that leaves out as the rest of `vector` says; it takes nothing else.
- `label` in `vector` writes at each feature what it holds in a `column`, or without one its height: `"label": { "column": "name",
  "size": 13, "colour": "#000000" }`, with the height of the text in pixels (6 to 100) and its colour. Without `label`, nothing is
  written. The text is beside a point, inside a polygon and along a line, and has a thin edge that it is read against. A label that
  would lie over another is left out. The font is built in, with Latin, Greek and Cyrillic letters; another letter is a small box.
- `in_3d` in `vector` says where the 3D view of the window draws the features: `{ "on_ground": true }` all on the ground,
  `{ "raised_by": 25 }` polygons raised by a height (in the units of the heights of the ground, at most 100,000), or
  `{ "raised_by_column": "floors" }` by what a column holds, from the lowest ground under their corners, with walls and a roof.
  Without it, features with a height at every corner are drawn at them, and the others lie on the ground. Pictures are flat, and draw
  all features.
- A basemap names a service Geotiffy lists by its word in `service`
  (`openstreetmap` or `sentinel-2-cloudless`), or another by `name`, `address`, `finest_level` (at most 22, 19 when left out)
  and `credit`. The address is kept without what follows its `?`, so a key there never goes into the project. A key before the `?`, as in a path, does.
- `live` says how a live layer is worked out while the map is drawn, and from which other layers of the project. A formula, as in
  [`calculate`](#calculate), reads them by the names in `sources`, or A for the first:
  `"live": { "formula": "Hills - \"Hillshade of Hills\"", "sources": [{ "layer": 3, "name": "Hills" }, { "layer": 2, "name": "Hillshade of Hills" }] }`.
  A terrain, as in [`terrain`](#terrain), reads the heights in a `band` (from 1) of one layer, with `"percent": true` for a slope in
  percent, and the `light` of a hillshade:
  `"live": { "terrain": "hillshade", "band": 1, "light": { "direction": 315, "height": 30, "exaggeration": 1, "several_sides": true }, "sources": [{ "layer": 3, "name": "Hills" }] }`.
  `"over": 30` fits it over that many metres, as `--over` does; zoomed out, it keeps the distance until the pixels are larger.
  A statistic, as in [`around`](#around), reads a `band` of one layer, and `within` is its distance:
  `"live": { "around": "median", "band": 1, "within": 25, "sources": [{ "layer": 2, "name": "Hills" }] }`.
  `layer` counts the project's layers from the top, from 1. Each source is a raster or another live layer, used by the formula, and
  none is the layer itself, also through others; at most 16 live layers lie between a layer and a file. The pixels are those of the
  first source that the formula uses. A project that breaks one of these is an error that names the layer.
- `shade` beside the `style` of a raster or a live layer has the heights of another layer of the project light and darken its colours, as a
  hillshade laid over them would: `"shade": { "layer": 3, "band": 1, "strength": 0.6, "light": { "direction": 315, "height": 45, "exaggeration": 1 } }`.
  `layer` counts from the top, from 1, and is another raster or live layer, also a hidden one; `band` is that of its heights; `strength`
  goes from 0 to 1, where 1 lights and darkens as much as a hillshade; `light` is as for a live hillshade. Where the heights have no data
  or do not reach, the colours stay as they are.
- `scales` keeps a layer to some scales of the map: `"scales": { "closest": 1000, "farthest": 50000 }` draws it from 1:1000 to
  1:50000, both included. Either may be left out, which leaves that end open. A scale is how many times smaller than the ground the map
  is, in the middle of what is drawn, above 0 and at most a million million; the closest is not the larger number. The map of a picture
  counts a pixel as a point of a window, 1/96 inch. A layer not drawn at a scale still counts for the part of the map a picture shows.
  On a map whose scale is not known, as one without a coordinate system, a layer is drawn at every scale.
- `heights_from` beside the `style` of a raster or a live layer says what its heights count from, for one that does not say it: `ellipsoid`, `EGM2008`,
  `EGM96`, or the file of another model, such as `us_noaa_g2018u0.tif` (followed by `:` and the EPSG code of the heights where a file leads to
  several). The 3D view brings the heights of a mission to it. What the file itself says counts more.
- `tiles` beside the `style` of a raster whose `file` is a folder names the files in it that are the layer: `"file": "tiles", "tiles": ["east.tif", "west.tif"]`.
  They lie in that folder, and those that are gone or do not fit are left out with a note. Without it, all files of the folder that fit are the layer.
- `findings` is there when the map has a file of findings: `"findings": "site.gpkg"`, a GeoPackage as [findings](#findings) keeps it, named as the layers are,
  from the folder of the project. The window shows them in its panel "Findings", and [pack](#pack) takes the file and its photos along. Versions before 0.3.0 cannot open such a project.
- `ground` is there when the user of the window has said which layer is the ground of the map: `"ground": 2`, a raster or a live layer, counted
  from the top, from 1. The 3D view and the tools of the window take their heights from it.
- `scene` is there when the map is seen in 3D: `"scene": { "layer": 2, "target": [500250, 4499700], "height": 85.5, "heading": 30,
  "tilt": 55, "distance": 900, "exaggeration": 1.5, "light": true }`. `layer` gives the heights and counts from the top, from 1, a raster or
  a live layer, also a hidden one. The camera looks at `target`, in the coordinate system of the map, at `height` in the units of the
  heights, from `distance` metres away, `heading` degrees clockwise from north, and `tilt` degrees from straight down (at most about 83).
  `exaggeration` (0.1 to 20) raises the heights, and `light` lights the ground as a relief. The window opens such a project in 3D;
  `picture` draws its map from above.
- `themes` are map themes, each under its own name: `"themes": [{ "name": "Ground", "layers": [{ "layer": 1, "shown": true, "opacity": 0.5,
  "style": {...} }, { "layer": 2, "shown": false, "opacity": 1, "look": {...} }], "groups": [{ "group": 1, "shown": false }] }]`, at most
  1000. A theme says which layers are shown, with their opacity and the `style` of a raster or the `look` of points, lines and polygons
  (as `vector` has it, without `crs`, `table` and `layer`); without either, a layer keeps its own. A layer that a theme does not name is
  hidden by it, and a group that it does not name stays as it is. Each layer and group is named once, and the style suits the layer.
- `views` is there when the window shows two views of the map: `"views": { "split": "below", "share": 0.3, "follows": true, "other": {
  "view": {...}, "scene": {...}, "theme": "Ground" } }`. `split` is `beside` (the first view on the left) or `below` (the first on top),
  `share` what the first view takes of the window, from 0.15 to 0.85, and `follows` whether the views keep to the same place. `other`
  is the second view, with a `view`, a `scene` and a `theme` of its own, each as the ones of the project; `theme` beside `views` is that
  of the first view, which `view` and `scene` show. A theme of a view is one of the project's. `picture` draws the map as it is, without
  them, unless `--theme` says otherwise.
- `bookmarks` are places kept under names, as the panel "Bookmarks" of the window keeps them: `"bookmarks": [{ "name": "Site", "view":
  {...}, "crs": {...}, "camera": { "target": [500150, 4982850], "height": 120, "heading": 30, "tilt": 45, "distance": 900 } }]`, at most
  1000, each name once. `view` is the place, in `crs`, the coordinate system of the map when it was kept (without it, the numbers are
  those of the map); a map in another system shows the place where it lies there. `camera` is there for one kept in 3D, as `scene`
  has it, its target in `crs`.
- `decorations` are drawn over the map, as the panel "Decorations" of the window places them, and `picture` too:
  `"decorations": { "title": { "text": "Hills", "place": "top" }, "north_arrow": { "north": "true", "place": "top-right" },
  "scale_bar": { "units": "metric", "place": "bottom-left" }, "grid": { "epsg": 4326, "spacing": 0.25, "crosses": false, "degrees":
  "minutes", "coordinates": true }, "note": { "text": "Survey of 2026", "place": "bottom-left" } }`, each of them only when it is drawn.
  A `place` is `top-left`, `top`, `top-right`, `bottom-left`, `bottom` or `bottom-right`; those in the same place are stacked from the
  edge in the order title, north arrow, scale bar, note. `units` are `metric`, `imperial` or `nautical`, and `north` is `true` or
  `grid`, as for `picture`. In `grid`, `epsg` is the code of its coordinate system (without it, that of the map), `spacing` how far
  apart its lines are in its units (without it, as suits the view, and above 0), `crosses` draws small crosses where the lines meet in
  the place of the lines, `degrees` writes degrees as `decimal` ones or with `minutes` (and seconds), and `coordinates` (true when left
  out) writes them along the left and bottom edges. A title or a note is at most 500 characters.
- `layouts` are pages to print with [`print`](#print), at most 100, each under its own name:
  `"layouts": [{ "name": "Site", "page": { "paper": "a4", "landscape": true, "margin": 10 }, "items": [{ "x": 10, "y": 10, "width": 190,
  "height": 150, "frame": { "width": 0.5, "colour": [33, 33, 33, 255] }, "map": { "name": "Map 1", "place": { "view": 1 }, "scale": 25000
  } }, { "x": 210, "y": 10, "width": 77, "height": 100, "legend": { "map": "Map 1", "columns": 1, "left_out": [3] } }] }]`.
  `paper` is `a5`, `a4`, `a3`, `a2`, `a1`, `a0`, `letter`, `legal`, `tabloid`, or a size of its own, `{ "own": { "width": 500, "height":
  300 } }`, each side from 10 to 5000 mm. `landscape` puts the longer side of a named size across; a size of its own is as given, unless
  `landscape` turns it. `margin` (10 mm when left out) is what the window's designer keeps items to. Items are drawn in their order, the
  first at the bottom, at most 1000: `x` and `y` from the top left of the page, `width` and `height`, all in millimetres; a `frame` around
  it, its `width` in points from 0 to 20 (0.5 when left out) and its `colour`; a `background` under it; and one of these. Colours are
  red, green, blue and opacity, each from 0 to 255.
  - `map`: a `name`, which the other items name it by, each once, and its `place`: `{ "view": 1 }` (or 2) as the window keeps that view,
    from above or in 3D, with its map theme; `{ "bookmark": "Site" }`; or `{ "area": { "west": 500000, "south": 4982000, "east": 501000,
    "north": 4983000 } }` in the map's coordinate system. `theme` draws it as a map theme shows it; `scale` (1 or more) draws it at 1:N at
    the middle of its place, where without it the place fills the item; `grid` is as in `decorations`. `follows` (0 to 500), in a layout
    with an atlas, makes it show the feature of each page with that many percent of its width and height around it, in the place of its
    own; one map item of a layout at most. `marks` draws where another map item lies, a rectangle: `{ "map": "Map 1", "colour": [215,
    25, 28, 255], "width": 1.5 }`, the colour and the width in points (0 to 20) as here when left out; renaming that map renames it, and
    removing it takes the marks away.
  - `legend` of the map item `map`: its `title` ("Legend" when left out, none when empty), `columns` (1 to 10, 1 when left out), and the
    layers it does not list in `left_out`, counted from the top, from 1.
  - `scale_bar` of the map item `map`, in `units` (`metric` when left out), and `north_arrow`, to `north` (`true` when left out).
  - `text`: its `text`, at most 5000 characters, with `{date}`, `{project}`, `{scale}` and `{crs}` filled in when it is printed, and in an
    atlas `{feature.COLUMN}`, `{page}` and `{pages}` (left as typed, with a note, in a layout without one); `size` in
    points (1 to 500, 12 when left out), `align` (`left`, `centre` or `right`) and `colour`; `map` names the map item of `{scale}` and
    `{crs}`, the first when left out.
  - `picture`: a PNG or JPEG `file`, named as the files of layers are.

  A layout's `atlas` makes it a page for each feature of a vector layer: `"atlas": { "layer": 2, "only": "height > 10", "order":
  "height", "descending": true, "others": "faded" }`. `layer` is counted from the top, from 1; `only` is an expression that chooses the
  features, as `--where` takes it, all of them when left out; `order` is the column the pages are in the order of, that of the file when
  left out, and `descending` puts the highest first; `others` is how the maps draw the layer's other features, `faded` (when left out),
  `styled` or `hidden`. A feature without a place has no page, and an atlas has at most 10000 pages. Removing the layer takes the atlas
  away; the layout stays.
- A project with a [folder of tiles](#a-folder-of-tiles) is version 11, one with `heights_from` version 10, one with layouts version 9, one with decorations version 8, one with a layer kept to some scales, groups, map themes, two views or bookmarks version 7, one with a live terrain over a distance, a live curvature or a live statistic around each pixel version 6, one with a 3D view version 5, one with a live layer or a shaded one version 4, one with a vector layer version 3 and one with
  a basemap version 2; any other is still written as version 1, so that earlier versions of Geotiffy open what they can show.

`picture` works out live layers as the window does, from the files of the layers that they read, also when those are hidden, and
shades layers with the heights of others in the same way.

`picture` draws the basemaps of listed services. A basemap of a service that a user added is left out, and a note on stderr
says so: the command line does not know the services added in the window, and the project holds no key.

A project that is damaged, made by a later version, or has a number out of its range is an error that names the project.
