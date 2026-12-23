# QGIS vector features: what Geotiffy will cover

**Drafted 2026-12-23; the user left the list and the order of the parts to Claude, for the best outcome (2026-12-23).** Viewing vector layers is built (see "Done: vector layers, viewing" in
[upcoming-changes.md](../upcoming-changes.md)); this list is for editing and analysis.

- **Now:** in the phase "Vector layers: editing and analysis", so in the next release.
- **Later:** after it, in a phase named in the note, or not placed yet.
- **Out:** not planned.

"Work" says who does it:

- **geo:** georust's `geo` (MIT or Apache-2.0, pure Rust), for the hard geometry. GEOS stays out (the user, 2026-12-20).
- **GDAL:** GDAL's vector drivers or algorithms, already in our build.
- **Ours:** we write it.

Sources: the QGIS 3.44 manual as read for the research of 2026-12-20, and its list of processing tools from training knowledge,
not checked again row by row. Small variants share a row. Plugins are not counted.

## 1. Table and selection

| Feature | Release | Work | Note |
|---|---|---|---|
| Table of all features: sort, filter, zoom to a row | Now | Ours | A panel "Table" below the map, as "Chart" is |
| Statistics of a column, unique values with counts | Now | Ours | |
| Select by click, rectangle or drawn polygon; add, remove, invert, clear | Now | Ours | The selection is drawn on the map and in 3D |
| Select by expression (`height > 10 and kind = 'roof'`) | Now | Ours | A small reader for columns, beside the formula reader of rasters |
| Select by location (inside, touching, within a distance of another layer) | Now | geo | |
| Zoom to and save the selected features | Now | Ours | |
| Form view of one feature | Later | Ours | The table and the click cover it |

## 2. Editing

| Feature | Release | Work | Note |
|---|---|---|---|
| New layer, with its columns and kind of shape | Now | Ours | A GeoPackage |
| Edit values, add, remove and rename columns | Now | Ours | |
| Calculate a column from an expression | Now | Ours | The same reader as selecting |
| Add points, lines and polygons, and holes in polygons | Now | Ours | Drawn as shapes are drawn now, for Export and Edit |
| Move, add and remove corners; move, copy and delete features | Now | Ours | |
| Snapping to corners and edges of the layers shown | Now | Ours | Within a distance in pixels of the screen |
| Undo and redo until the layer is closed | Now | Ours | As for rasters |
| Edit in 3D, at the heights of the ground or of a chosen layer | Now | Ours | The feature list gave this to the phase |
| Merge the selected features into one | Now | geo | A union |
| Split features with a line | Later | geo | Not placed |
| Topological editing (shared corners move together), reshape | Later | Ours | Not placed |
| CAD tools: angles, distances, parallels while drawing | Out | | |

## 3. Shapes from shapes

| Feature | Release | Work | Note |
|---|---|---|---|
| Buffer, with round, flat or square ends | Now | geo | On metres: a layer in degrees is buffered on a local projection |
| Dissolve, all or by a column | Now | geo | |
| Convex hull, concave hull | Now | geo | |
| Centroids, a point on each surface | Now | Ours, geo | `geo`'s point on a surface has an open crash (#1578) on -0.0: inputs are cleaned first |
| Simplify, also keeping polygons from crossing; densify | Now | geo | |
| Check validity, fix shapes | Now | geo | `geo`'s `MakeValid` needs `spade`: without it, shapes are fixed by `i_overlay`'s union of a shape with itself (to be tried) |
| Polygons to lines, lines to polygons, parts to features | Now | Ours | |
| Delaunay triangles, Voronoi polygons | Now | GDAL, Ours | GDAL's `GDALTriangulationCreateDelaunay` (qhull, in our build: tried 2026-12-23); Voronoi as its dual. See the decision on `spade` |
| Smooth and offset lines | Later | geo | Not placed |

## 4. Overlay

| Feature | Release | Work | Note |
|---|---|---|---|
| Clip, intersection, union, difference, symmetrical difference | Now | geo | Columns of both layers kept, as QGIS does |
| Points where lines cross | Now | geo | |
| Split lines with lines | Later | geo | Not placed |

## 5. Analysis

| Feature | Release | Work | Note |
|---|---|---|---|
| Count points in polygons, sum of line lengths in polygons | Now | geo | |
| Distance to the nearest feature of another layer | Now | geo | With an R-tree (`rstar`, which `geo` brings) |
| Join columns by location, and by a column's value | Now | Ours, geo | |
| Nearest neighbour statistics, distance matrix | Later | Ours | Not placed |
| Shortest paths over a network of lines | Out | | |

## 6. Layers

| Feature | Release | Work | Note |
|---|---|---|---|
| Save as GeoPackage, GeoJSON or Shapefile | Now | GDAL | A general writer of a layer, which today's writer of contours becomes |
| Reproject, merge layers | Now | Ours | |
| Regular grid, random points in polygons, points along lines | Later | Ours | Not placed |
| Split a layer by a column | Later | Ours | Not placed |
| Write KML, KMZ, GPX and CSV | Now | Ours | An edited layer is saved back in its own format (the user, 2026-12-23). DXF stays read only |
| Web feature services (WFS) | Later | GDAL | "Remote files" |

## 7. Rasters from vectors, and back

| Feature | Release | Work | Note |
|---|---|---|---|
| Interpolate points to a raster: inverse distance | Now | Ours | Tiled, any size of raster; from a column or the heights |
| Interpolate points to a raster: triangles (TIN) | Now | Ours | On GDAL's Delaunay triangles |
| Interpolate points to a raster: splines, natural neighbours | Later | Ours | Not placed |
| Heatmap (kernel density), with a weight column | Now | Ours | |
| Line density | Now | Ours | |
| Distance to cells (proximity), and distance to features | Now | GDAL, Ours | GDAL's `GDALComputeProximity` takes a raster; features are first rasterized |
| Rasterize: features to a raster, by a column or a value | Now | Ours | Our scanline fill (`cut::Fill`) does polygons already; GDAL's `GDALRasterizeGeometries` is the other way |
| Values of a raster into a column: at points, statistics in polygons | Now | Ours | `sample` and `zones` do this today, into other files |
| Heights of a raster onto the corners of features | Now | Ours | |
