"""Files of points, lines and polygons."""

from __future__ import annotations

import os
import warnings
from collections.abc import Callable, Sequence
from dataclasses import dataclass, field, replace
from typing import Any, Literal, TypeAlias, Unpack

import numpy as np
import numpy.typing as npt

from . import _engine
from ._basics import Bounds, Path, Progress, to_path
from ._crs import AnyCrs, Crs, to_crs
from ._crs import definition as _definition
from ._heights import HeightModel, to_heights
from ._looks import Basemap, VectorStyle
from ._options import Grid, wanted
from ._projects import Layer, Project, to_table
from ._raster import Distances, Raster
from ._raster import open as _open_raster
from ._results import MapTiles
from ._vector_editing import VectorEditing

Tool: TypeAlias = tuple[str, float | None, list[str], bool]
"""A tool of the engine and its options: its name, a number, words and a flag."""

FromRaster: TypeAlias = tuple[list[int], bool, float, list[str], str | None, bool]
"""What a tool of the engine that takes a raster asks for: the bands, whether from the nearest pixel, the height above, the
statistics, the name of the column or its start, and whether to put corners along the edges."""


@dataclass(frozen=True)
class Column:
    """What a file knows about each of its features, beside its shape."""

    name: str
    kind: str
    """What it holds: "text", "whole number" or "number"."""


class NotKept(UserWarning):
    """`Vector.save` wrote a file that does not keep all of the features: a Shapefile cuts long names short, GeoJSON turns
    corners into longitudes and latitudes, and no file but a KML keeps a KML's colours. The message says what."""


@dataclass(frozen=True)
class ShapeProblem:
    """What breaks the rules of simple features in the shapes of a feature, as `Vector.check_shapes` finds it."""

    feature: int
    """Which feature it is, counted from 0."""
    problem: str
    """What is wrong, such as "polygon 1: the outline crosses itself"."""


@dataclass(frozen=True)
class MadeShapes:
    """What a tool of `Vector` made, such as `Vector.buffer`."""

    vector: Vector
    """The new file, opened."""
    made: int
    """How many features it holds."""
    left_out: int
    """How many of the features worked on gave no shape, such as polygons that a negative buffer made vanish."""
    problems: tuple[ShapeProblem, ...] = ()
    """For `Vector.fix`: what it could not mend. Those features are kept as they were."""
    merged: int = 0
    """For `Vector.delaunay` and `Vector.voronoi`: how many corners lay at the place of a corner of another feature, and
    became one with it."""


@dataclass(frozen=True)
class Interpolated:
    """What `Vector.interpolate` made."""

    raster: Raster
    """The new file, opened."""
    points: int
    """How many places with a value the pixels have their values from."""
    merged: int
    """How many corners lay at the place of another, and became one with it, with the mean of their values."""
    without_value: int
    """How many places had no value, and were left out."""
    outside: int
    """How many corners the coordinate system of the result cannot hold, which were left out."""


@dataclass(frozen=True)
class Density:
    """What `Vector.heatmap` or `Vector.line_density` made."""

    raster: Raster
    """The new file, opened."""
    used: int
    """How many points, or lines, count."""
    without_value: int
    """How many features had no weight, and were left out."""
    outside: int
    """How many features the coordinate system of the result cannot hold, which were left out."""


@dataclass(frozen=True)
class Rasterized:
    """What `Vector.rasterize` made."""

    raster: Raster
    """The new file, opened. Its band holds the smallest kind of numbers that holds the values."""
    rasterized: int
    """How many features gave pixels a value."""
    without_value: int
    """How many features had no value, and were left out."""
    outside: int
    """How many features the coordinate system of the result cannot hold, which were left out."""


@dataclass(frozen=True)
class PointsValued:
    """What `Vector.values_at` made."""

    vector: Vector
    """The new file, opened."""
    made: int
    """How many features it holds."""
    without_value: int
    """How many points lie beside the raster or on a pixel without data, or have no place, and got no value."""
    several: int
    """How many features have several points, and got no value: `Vector.parts` makes a feature of each."""


@dataclass(frozen=True)
class PolygonsSummed:
    """What `Vector.stats_in` made."""

    vector: Vector
    """The new file, opened."""
    made: int
    """How many features it holds."""
    without_value: int
    """How many polygons hold no pixel with data, and got 0 pixels and no other values."""
    too_small: int
    """How many polygons were too small to hold the middle of a pixel, and took the pixel under a place inside them."""


@dataclass(frozen=True)
class Draped:
    """What `Vector.drape` made."""

    vector: Vector
    """The new file, opened."""
    made: int
    """How many features it holds."""
    kept: int
    """How many features kept heights of their own, where the raster has no value."""
    between: int
    """How many corners where the raster has no value took their height from the nearest corners of their line or ring
    that have one."""


@dataclass(frozen=True)
class VectorHeights:
    """What `Vector.convert_heights` made."""

    vector: Vector
    """The new file, opened."""
    counted_from: str
    """What the heights counted from."""
    count_from: str
    """What they count from now."""
    added: tuple[float, float, float]
    """The least, the mean and the most that was added to a height."""
    unit: str | None
    """What the heights are in, or `None` when the file does not say it, which counts as metres."""
    outside: int
    """How many corners, or features with a height have none now, since they lie outside the model."""
    notes: list[str]
    """What to know about the result, such as that the model counts from another system's ellipsoid."""


@dataclass(frozen=True)
class Feature:
    """One of the features of a file, as `Vector.features` and `Vector.at` tell it. It has `__geo_interface__`, so Shapely's
    `shape(feature)` and GeoPandas take it."""

    index: int
    """Which one it is in the file, counted from 0."""
    shapes: tuple[str, ...]
    """What it has, of "points", "lines" and "polygons"."""
    values: dict[str, Any] = field(hash=False)
    """What each column holds for it: a text or a number, or `None` when the file does not say."""
    heights: tuple[float, float] | None
    """Its lowest and highest corner, when the file gives it heights."""
    geometry: dict[str, Any] | None = field(default=None, hash=False, compare=False)
    """Its shapes as GeoJSON has them, in the coordinates of the file: `{"type": "Polygon", "coordinates": [...]}`, each
    corner `(x, y)` or `(x, y, height)`. `None` for a feature without a place."""

    @property
    def __geo_interface__(self) -> dict[str, Any]:
        return {"type": "Feature", "id": self.index, "geometry": self.geometry, "properties": self.values}


class Vector:
    """What a GeoJSON, Shapefile, DXF, GeoPackage, KML, KMZ or GPX file holds, as it was when `geotiffy.open_vector` read it,
    or the points of a table that `geotiffy.open_points` read.

    fields = geotiffy.open_vector("fields.geojson")
    print(fields.feature_count, fields.crs, fields.bounds)
    fields.save_picture("fields.png", 2000)
    """

    def __init__(
        self,
        path: Path,
        table: dict[str, Any] | None = None,
        crs: AnyCrs | None = None,
        layer: str | None = None,
    ) -> None:
        about = _engine.describe_vector(to_path(path), table, layer)
        self.path: str = os.fspath(about["path"])
        self.format: str = about["format"]
        """The kind of file, such as "GeoJSON", "Shapefile", "GeoPackage", "KML", "KMZ", "GPX" or "CSV"."""
        self.layer: str | None = about["layer"]
        """The name of the layer that this is, of a file that holds several, as a GeoPackage, KML, KMZ or GPX file does. `None`
        for other files."""
        self.file_size: int = about["file_size"]
        """In bytes, with the files that belong to it."""
        self.crs: Crs | None = None if about["crs"] is None else Crs(*about["crs"])
        """What the file says, or what `geotiffy.open_points` was given for a table, which says nothing."""
        self._assumed: Crs | None = None
        if crs is not None and self.crs is None:
            self.crs = self._assumed = to_crs(crs)
        self.left_out: int = about["left_out"]
        """How many rows of a table are no points: those without numbers where the easting and the northing belong."""
        self.first_left_out: int | None = about["first_left_out"]
        """The line of the first of them in the file, counted from 1."""
        self.link_count: int = about["links"]
        """How many links to other files or to addresses it has, such as the `NetworkLink` of a KML. None is ever followed."""
        self.styled_count: int = about["styled"]
        """How many features have a look of their own in the file, as the styles of a KML give them. A style whose
        `colour_by` is `{"from_file": True}` draws them so."""
        self.separator: str | None = None
        """Of a table, what stands between its fields: "comma", "semicolon", "tab" or "spaces"."""
        self.decimal: str | None = None
        """Of a table, what stands before the decimals of its numbers: "point" or "comma"."""
        self.header: bool | None = None
        """Of a table, whether its first row names the columns."""
        self.place_columns: tuple[str | int, ...] | None = None
        """Of a table, the columns of easting and northing, and of the height if it has one: by their names in the header,
        or else by their numbers, counted from 1."""
        if about["table"] is not None:
            self.separator, self.decimal, self.header, columns = about["table"]
            self.place_columns = tuple(number if name is None else name for name, number in columns)
        self.bounds: Bounds | None = None if about["bounds"] is None else Bounds(*about["bounds"])
        """Where its features lie, in its own coordinates. `None` when it has none."""
        self.feature_count: int = about["features"]
        self.with_points: int = about["points"]
        """How many features have points. One can have points, lines and polygons at once."""
        self.with_lines: int = about["lines"]
        self.with_polygons: int = about["polygons"]
        self.without_place: int = about["without_place"]
        """How many features have no place on a map."""
        self.corner_count: int = about["corners"]
        """All points, and all corners of lines and polygons."""
        self.heights: tuple[float, float] | None = about["heights"]
        """The lowest and the highest, when its points and corners have heights."""
        self.columns: tuple[Column, ...] = tuple(Column(*column) for column in about["columns"])
        self._placed: _engine.Placed | None = None

    def picture(
        self,
        size: int | tuple[int, int] = 1024,
        style: VectorStyle | None = None,
        basemap: Basemap | str | None = None,
    ) -> npt.NDArray[np.uint8]:
        """Draws all of it, in its own coordinate system. The result has rows, columns, and red, green, blue and opacity.

        The file is read again, as it is on the disk now.

        size: the longer side in pixels, or the width and height.
        style: without it, the one kept beside the file, or else the first of the usual colours.
        basemap: map tiles to draw under it, as for `Raster.picture`.
        """
        return self._alone(style, basemap).picture(size)

    def save_picture(
        self,
        path: Path,
        size: int | tuple[int, int] = 1024,
        style: VectorStyle | None = None,
        basemap: Basemap | str | None = None,
        *,
        overwrite: bool = False,
    ) -> None:
        """Writes what `picture` draws to a PNG file."""
        self._alone(style, basemap).save_picture(path, size, overwrite=overwrite)

    def save_tiles(
        self,
        path: Path,
        *,
        levels: int | tuple[int, int] | None = None,
        format: Literal["png", "jpeg", "webp"] = "png",
        quality: int | None = None,
        tile_size: Literal[256, 512] = 256,
        style: VectorStyle | None = None,
        overwrite: bool = False,
        progress: Progress | None = None,
    ) -> MapTiles:
        """Makes map tiles of it, for web maps and phones: a folder of them, or one MBTiles file. `Project.save_tiles`
        describes the options, and makes tiles of several layers."""
        return self._alone(style, None).save_tiles(
            path,
            levels=levels,
            format=format,
            quality=quality,
            tile_size=tile_size,
            overwrite=overwrite,
            progress=progress,
        )

    def kept_style(self) -> VectorStyle | None:
        """The look kept beside the file, as the window saves it there. `None` when there is none."""
        kept = _engine.kept_vector_style(self.path, self.layer)
        return None if kept is None else VectorStyle._of(kept)

    def at(self, x: float, y: float, reach: float = 0.0) -> list[Feature]:
        """The features at a place, the one that is drawn on top first: those with a polygon around it, and those with a point
        or a line no farther from it than `reach`.

        The first call reads the file again and keeps its features, so that later calls are quick and tell of the file as it was
        then.

        x, y: in the coordinates of the file.
        reach: in the same units. With 0, a point or a line has to lie exactly there.
        """
        reach = float(reach)
        if not 0 <= reach < float("inf"):
            raise ValueError(f"a reach is 0 or more, and not {reach}")
        return [to_feature(told) for told in self._read().at(float(x), float(y), reach)]

    def features(self, where: str | None = None) -> list[Feature]:
        """The features, with their shapes and what their columns hold, in their order, or those for which an expression
        is true.

        for road in geotiffy.open_vector("roads.gpkg").features("kind = 'track'"):
            print(road.values["name"], road.geometry["type"])

        where: an expression over the columns, such as `"height > 10 and kind = 'roof'"`, as the command `select` takes it:
            columns by their names, texts in single quotes, and `$area`, `$length`, `$x` and `$y` for the shapes.
            docs/command-line.md lists all it can hold. A feature for which it is neither true nor false, since a column it
            names is empty there, is left out. A mistake in it is a `ValueError` that names the character where it is.

        The first call reads the file again and keeps its features, as `at` does."""
        rows = None if where is None else self.select(where)
        return [to_feature(told) for told in self._read().features(rows)]

    def select(self, where: str) -> list[int]:
        """The numbers of the features, counted from 0, for which an expression is true, as `features` takes it."""
        if not isinstance(where, str):
            raise TypeError(f"an expression is a text, and not {where!r}")
        return self._read().select(where)

    def save(
        self,
        path: Path,
        *,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> Vector:
        """Writes the features into a new GeoPackage, GeoJSON or Shapefile, by the ending of its name, with every kind of
        shape, every column and the heights, and returns it opened. The new file is read back and compared before it takes
        its name; this file is never replaced. What the new file does not keep is a `NotKept` warning, one for each thing.

        roofs = buildings.save("roofs.gpkg", where="kind = 'roof'")

        where: only the features for which this expression is true, as `features` takes it.
        rows: only these features, by their numbers, in this order. Not with `where`.
        layer: the name of the layer written, when it is not to be that of this one, or that of the file.
        overwrite: replace a file that is there, with all files of a Shapefile.
        progress: a function that is told how much is done, from 0 to 1.

        A Shapefile holds one kind of shape, and GeoJSON only features whose coordinate system is known: what cannot be
        written is a `geotiffy.Error`. The features are those the first call of `features`, `select`, `at` or `save` read."""
        if where is not None and rows is not None:
            raise ValueError("save takes the features of where or of rows, not both")
        if layer is not None and not isinstance(layer, str):
            raise TypeError(f"a layer is named by a text, and not by {layer!r}")
        chosen = self.select(where) if where is not None else None if rows is None else [int(row) for row in rows]
        placed = self._read()
        file = to_path(path)
        for note in placed.not_kept(file, chosen):
            warnings.warn(f"{os.fspath(file)}: {note}", NotKept, stacklevel=2)
        placed.save(file, layer, chosen, overwrite, progress)
        written = layer if layer is not None else self.layer if self.layer is not None else None
        return Vector(file, layer=written if os.fspath(file).lower().endswith(".gpkg") else None)

    def buffer(
        self,
        path: Path,
        distance: float,
        *,
        ends: str = "round",
        corners: str = "round",
        dissolve: bool = False,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Draws polygons around the features, at a distance from them, into a new GeoPackage, GeoJSON or Shapefile, by
        the ending of its name. They keep the values of their features.

        verges = roads.buffer("verges.gpkg", 5, ends="flat")

        distance: in metres for a layer in longitudes and latitudes, each feature worked on in a projection centred on it,
            otherwise in the units of its coordinate system. A negative one shrinks polygons, and makes nothing of lines and
            points: a feature that gives no shape is left out, and counted in `left_out`.
        ends: "round", "square" or "flat", for the ends of lines and the polygons around points, which have no flat ends.
        corners: "round", "mitred" (cut off where the edges meet at less than 60 degrees) or "bevelled".
        dissolve: one feature of all the polygons, with the values of the first feature.

        where, rows, layer, overwrite and progress are as for `save`, and so are the notes of what the new file does not
        keep. The other tools take them too."""
        if not isinstance(ends, str) or not isinstance(corners, str):
            raise TypeError('ends and corners are named by texts, such as "round"')
        tool: Tool = ("buffer", float(distance), [ends, corners], bool(dissolve))
        return self._make(tool, path, where, rows, layer, overwrite, progress)

    def dissolve(
        self,
        path: Path,
        by: Sequence[str] = (),
        *,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Makes one feature of all the features, or of those with the same values in the columns of `by`, into a new file
        as `buffer` writes one. Features without a value are a group of their own. A new feature keeps the values of the
        first of its features. Polygons are joined into one, without the borders between them; lines and points are
        gathered into the feature as they are, with their heights.

        farms = fields.dissolve("farms.gpkg", by=["farm"])"""
        tool: Tool = ("dissolve", None, _names(by), False)
        return self._make(tool, path, where, rows, layer, overwrite, progress)

    def hull(
        self,
        path: Path,
        *,
        concave: float | None = None,
        each: bool = False,
        by: Sequence[str] = (),
        where: str | None = None,
        rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Draws the convex hull around all the features, around each one with `each`, or around those with the same values
        in the columns of `by`, into a new file as `buffer` writes one. A hull keeps the values of the first feature of its
        group. A group whose corners lie on one line has none, and is counted in `left_out`.

        concave: a concave hull with this concavity rather than a convex one: 2 is tight, a smaller one tighter, and a larger
            one nearer to the convex hull."""
        if each and by:
            raise ValueError("a hull goes around each feature or around those of the same values, not both")
        number = None if concave is None else float(concave)
        tool: Tool = ("hull", number, _names(by), bool(each))
        return self._make(tool, path, where, rows, layer, overwrite, progress)

    def centroids(
        self,
        path: Path,
        *,
        inside: bool = False,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Makes a point at the centroid of each feature, which can lie outside a polygon shaped like a C, into a new file as
        `buffer` writes one; with `inside`, a point on its surface instead, which always lies inside a polygon."""
        tool: Tool = ("centroids", None, [], bool(inside))
        return self._make(tool, path, where, rows, layer, overwrite, progress)

    def simplify(
        self,
        path: Path,
        tolerance: float,
        *,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Takes corners out of lines and polygons, so that no line moves by more than `tolerance`, into a new file as
        `buffer` writes one. A border that polygons share is simplified once, so that it stays shared and no gap or overlap
        opens; a corner is kept where taking it out would make a ring cross itself or another, and each ring keeps at
        least three corners. The tolerance is a distance as for `buffer`."""
        tool: Tool = ("simplify", float(tolerance), [], False)
        return self._make(tool, path, where, rows, layer, overwrite, progress)

    def densify(
        self,
        path: Path,
        longest: float,
        *,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Puts corners into the edges of lines and polygons, evenly, so that no edge is longer than `longest`, into a new
        file as `buffer` writes one. A new corner gets a height between those of the ends of its edge. The length is a
        distance as for `buffer`, on the ellipsoid for a layer in longitudes and latitudes."""
        tool: Tool = ("densify", float(longest), [], False)
        return self._make(tool, path, where, rows, layer, overwrite, progress)

    def fix(
        self,
        path: Path,
        *,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Mends the polygons that `check_shapes` finds wrong, into a new file as `buffer` writes one: a ring that crosses
        itself becomes polygons that do not, polygons that overlap become one, and a hole outside its outline a polygon of
        its own. A feature that cannot be mended is kept as it was, and listed in `problems`."""
        return self._make(("fix", None, [], False), path, where, rows, layer, overwrite, progress)

    def outlines(
        self,
        path: Path,
        *,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Makes a line of each ring of the polygons, the outline and each hole, into a new file as `buffer` writes one."""
        return self._make(("outlines", None, [], False), path, where, rows, layer, overwrite, progress)

    def delaunay(
        self,
        path: Path,
        *,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Makes the Delaunay triangles over every point and every corner of lines and polygons, into a new file as `buffer`
        writes one: a polygon without values for each, whose corners have the heights of the points.

        triangles = contours.delaunay("triangles.gpkg")

        The edges of lines and polygons are kept as edges of the triangles, so that contours make a surface that follows
        them. Where two lines cross, the corner there gets the height between the ends of the edge of the first feature.
        Corners at one place are one, with the mean of their heights, and those of different features are counted in
        `merged`. The triangles are worked out in the coordinates of the layer. Fewer than three points in different places,
        or points that all lie on one line, are a `geotiffy.Error`."""
        made = self._make(("delaunay", None, [], False), path, where, rows, layer, overwrite, progress)
        return replace(made, left_out=0, merged=made.left_out)

    def voronoi(
        self,
        path: Path,
        *,
        margin: float = 10.0,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Makes a polygon around every point and every corner of lines and polygons, into a new file as `buffer` writes one:
        the area nearer to it than to any other, with the values of its feature, of the first for corners of several at one
        place, which are counted in `merged`. Lines are no breaklines here.

        margin: the polygons around the outside end at the bounds of the points, widened on each side by this percent of their
            width and height."""
        made = self._make(("voronoi", float(margin), [], False), path, where, rows, layer, overwrite, progress)
        return replace(made, left_out=0, merged=made.left_out)

    def interpolate(
        self,
        path: Path,
        *,
        by: Literal["triangles", "distance"] = "triangles",
        values: str | None = None,
        power: float | None = None,
        points: int | None = None,
        within: float | None = None,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        **options: Unpack[Grid],
    ) -> Interpolated:
        """Makes a GeoTIFF file of one band of 32-bit fractions with the values of the points, and of the corners of lines and
        polygons, in between them, and returns it opened. Pixels without a value hold NaN. Each pixel takes the value at its
        middle.

        surface = contours.interpolate("ground.tif", pixel_size=0.5).raster
        depths = wells.interpolate("depths.tif", by="distance", values="depth", within=200, like="ground.tif")

        by: "triangles", on the plane through the three points of the Delaunay triangle the pixel lies in, with the edges of
            lines and polygons kept as edges of the triangles as `delaunay` makes them; pixels outside the triangles have no
            value. Or "distance": the mean of the values of the nearest `points` (12 unless told), each counting by 1 over its
            distance to `power` (2 unless told), only those `within` this distance if it is given. A pixel on a point has its
            value. Distances are in the units of the coordinate system of the result, and in metres where those are degrees.
        values: the column of numbers that holds the values. Without it, the heights. Corners at one place are one, with the
            mean of their values, and those without a value are left out.
        where, rows: the features to take, as for `buffer`.
        options: see `Grid`: `pixel_size` or `like` is needed. The pixels cover the points, or the area or the polygons,
            rounded out to whole pixels."""
        if by not in ("triangles", "distance"):
            raise ValueError(f'by is "triangles" or "distance", and not {by!r}')
        if by == "triangles" and (power, points, within) != (None, None, None):
            raise ValueError('power, points and within are for by="distance"')
        if points is not None and (isinstance(points, bool) or not isinstance(points, int)):
            raise TypeError(f"points is a whole number, and not {points!r}")
        if values is not None and not isinstance(values, str):
            raise TypeError(f"a column is named by a text, and not by {values!r}")
        request, progress = wanted("interpolate", options)
        chosen = self._chosen(where, rows)
        file = to_path(path)
        how = (
            by,
            2.0 if power is None else float(power),
            12 if points is None else points,
            None if within is None else float(within),
        )
        made = _engine.interpolate(
            self._read(), file, how, values, request, chosen, progress, _definition(self._assumed)
        )
        return Interpolated(_open_raster(file), *made)

    def heatmap(
        self,
        path: Path,
        *,
        radius: float,
        weight: str | None = None,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        **options: Unpack[Grid],
    ) -> Density:
        """Makes a GeoTIFF file of one band of 32-bit fractions: how many of the points lie around each pixel, per square
        kilometre, each counting less the farther it lies from the pixel's middle, down to nothing at `radius` (the quartic
        kernel, as QGIS and ArcGIS by default). Over its area, it adds up to the number of points, or the sum of their weights.
        Each corner of a multipoint is a point; lines and polygons are refused. Returns it opened.

            heat = trees.heatmap("trees.tif", radius=50, pixel_size=5).raster

        radius: in the units of the coordinate system of the result, and in metres where those are degrees.
            `suggested_radius` gives one.
        weight: a column of numbers that each point counts by. Points without a value are left out.
        where, rows: the features to take, as for `buffer`.
        options: see `Grid`: `pixel_size` or `like` is needed. The pixels cover the points widened by the radius."""
        return self._density(True, path, radius, weight, where, rows, options)

    def line_density(
        self,
        path: Path,
        *,
        radius: float,
        weight: str | None = None,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        **options: Unpack[Grid],
    ) -> Density:
        """Makes a GeoTIFF file of one band of 32-bit fractions: the length of the lines within `radius` of each pixel's
        middle, over the area of that circle, in kilometres per square kilometre, as ArcGIS's line density. Points and
        polygons are refused. The rest as for `heatmap`, `weight` being what the length of each line counts by.

            roads = streets.line_density("roads.tif", radius=1000, pixel_size=50).raster"""
        return self._density(False, path, radius, weight, where, rows, options)

    def suggested_radius(
        self, *, weight: str | None = None, where: str | None = None, rows: Sequence[int] | None = None
    ) -> float | None:
        """A radius for `heatmap` from how the points spread: Silverman's rule of thumb as ArcGIS adapts it to two
        dimensions. In the units of the layer, and in metres where those are degrees. `None` without two points apart."""
        if weight is not None and not isinstance(weight, str):
            raise TypeError(f"a column is named by a text, and not by {weight!r}")
        return _engine.suggested_radius(self._read(), weight, self._chosen(where, rows))

    def rasterize(
        self,
        path: Path,
        *,
        values: str | None = None,
        heights: bool = False,
        overlap: Literal["last", "sum", "lowest", "highest"] = "last",
        all_touched: bool = False,
        elsewhere: float | None = None,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        **options: Unpack[Grid],
    ) -> Rasterized:
        """Makes a GeoTIFF file in which the pixels that the features cover have their value, and returns it opened: those
        whose middle a polygon covers, but not its holes, one at each step along a line, and the one a point lies in, as
        GDAL's `gdal_rasterize` takes them.

            fields = parcels.rasterize("fields.tif", values="crop", like="ground.tif").raster
            count = trees.rasterize("count.tif", overlap="sum", elsewhere=0, pixel_size=10).raster

        values: a column of numbers whose value a feature gives its pixels. Without it, 1. Features without one are left out.
        heights: rather the heights of points, and along lines those between their corners. Polygons are refused.
        overlap: what a pixel that several features cover takes: that of the "last" of them, their "sum" (with 1 for each, how
            many cover it), the "lowest" or the "highest".
        all_touched: every pixel a feature touches, also those that its outline or a line only passes through.
        elsewhere: the value of the pixels that no feature covers. Without it, they hold none.
        where, rows: the features to take, as for `buffer`.
        options: see `Grid`: `pixel_size` or `like` is needed.

        The file holds the smallest kind of numbers that holds the values, and one more for none where it needs one."""
        if values is not None and not isinstance(values, str):
            raise TypeError(f"a column is named by a text, and not by {values!r}")
        if values is not None and heights:
            raise ValueError("the values are those of a column or the heights, not both")
        if overlap not in ("last", "sum", "lowest", "highest"):
            raise ValueError(f'overlap is "last", "sum", "lowest" or "highest", and not {overlap!r}')
        request, progress = wanted("rasterize", options)
        chosen = self._chosen(where, rows)
        file = to_path(path)
        made = _engine.rasterize(
            self._read(),
            file,
            values,
            bool(heights),
            overlap,
            bool(all_touched),
            None if elsewhere is None else float(elsewhere),
            request,
            chosen,
            progress,
            _definition(self._assumed),
        )
        return Rasterized(_open_raster(file), *made[:3])

    def distance(
        self,
        path: Path,
        *,
        within: float | None = None,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        **options: Unpack[Grid],
    ) -> Distances:
        """Makes a GeoTIFF file of one band of 32-bit fractions: how far the middle of each pixel lies from the nearest of the
        features, exactly, to their edges and points, and 0 inside polygons. Returns it opened. Distances are in the units of
        the coordinate system of the result, and in metres where those are degrees, each row by its own latitude.

            to_roads = roads.distance("to-roads.tif", like="ground.tif", within=500).raster

        within: pixels farther than this from all hold NaN. Without pixels of another raster, the pixels cover the features
            widened by it.
        where, rows: the features to take, as for `buffer`.
        options: see `Grid`: `pixel_size` or `like` is needed."""
        request, progress = wanted("distance", options)
        chosen = self._chosen(where, rows)
        file = to_path(path)
        reach = None if within is None else float(within)
        measured = _engine.distance_to_features(
            self._read(), file, reach, request, chosen, progress, _definition(self._assumed)
        )
        return Distances(_open_raster(file), measured)

    def values_at(
        self,
        path: Path,
        raster: Raster | Path,
        *,
        band: int | Sequence[int] = 1,
        nearest: bool = False,
        name: str | None = None,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> PointsValued:
        """Gives each point the value of a raster there, in a new column, into a new file as `buffer` writes one. A point
        takes the value between the middles of the four pixels around it, as `Raster.sample` does, with the scale and the
        offset that the raster names. One beside the raster or on a pixel without data gets none, nor does a feature of
        several points. Lines and polygons are refused: `centroids` makes points of them, and `stats_in` sums up the pixels
        in polygons.

            wells = geotiffy.open_vector("wells.gpkg").values_at("wells-with-ground.gpkg", "ground.tif").vector

        raster: a `Raster`, or the path of one. The places are found on it in its own coordinate system.
        band: counted from 1, or several, each a column of its own, named with "_" and the band after the name.
        nearest: from the pixel a point lies on. A band of whole numbers, which may be classes, always is.
        name: of the column. Without it, that of the raster's file. A name that a column has already gets "_2"."""
        opened = _a_raster(raster)
        bands = opened._numbers(band)
        how: FromRaster = (bands, bool(nearest), 0.0, [], _a_name(name), False)
        return PointsValued(*self._from_raster("values_at", opened, how, path, where, rows, layer, overwrite, progress))

    def stats_in(
        self,
        path: Path,
        raster: Raster | Path,
        *,
        stats: Sequence[str] = ("pixels", "mean", "lowest", "highest"),
        prefix: str | None = None,
        band: int = 1,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> PolygonsSummed:
        """Gives each polygon numbers about the pixels of a raster whose middle lies inside it, as `Raster.zones` counts
        them, a column each, into a new file as `buffer` writes one. Pixels without data do not count. A polygon too small to
        hold the middle of a pixel takes the pixel under a place inside it; one beside the raster gets 0 pixels and no other
        values. Points and lines are refused: `buffer` makes polygons of them, and `values_at` reads values at points.

            fields = geotiffy.open_vector("fields.gpkg").stats_in("crops.gpkg", "crops.tif", stats=["most-common", "shares"])

        stats: "pixels" (with data), "sum", "mean", "median", "lowest", "highest", "range", "spread" (the standard deviation,
            divided by the count), "most-common" (the lowest of several as common) and "shares" (for each value, the percent
            of the area with data that it covers, by the ground, a column each named by the value). The last two are for a
            band of whole numbers, such as classes, and "shares" for at most 100 values. The median, for at most 50 million
            pixels.
        prefix: the start of the name of each column, which "_" and the statistic follow, with "_" for "-": "ground_mean".
            Without it, the name of the raster's file.
        raster, band: as for `values_at`, but one band."""
        opened = _a_raster(raster)
        how: FromRaster = ([opened._one(band)], False, 0.0, _names(stats), _a_name(prefix), False)
        return PolygonsSummed(
            *self._from_raster("stats_in", opened, how, path, where, rows, layer, overwrite, progress)
        )

    def drape(
        self,
        path: Path,
        raster: Raster | Path,
        *,
        above: float = 0.0,
        along_edges: bool = False,
        nearest: bool = False,
        band: int = 1,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> Draped:
        """Gives each corner of the points, lines and polygons the height of a raster under it, into a new file as `buffer`
        writes one. A corner where the raster has no value takes the height between the nearest corners of its line or ring
        that have one, by the distance along it, and one at the end of a line that of the nearest; a point, or a line or ring
        with no value anywhere, keeps its own heights. KML's heights above the ground are replaced by these.

            route = geotiffy.open_vector("route.kml").drape("over-ground.gpkg", "ground.tif", above=50, along_edges=True)

        above: added to each height, in the unit of the band, such as for a flight over the ground.
        along_edges: put corners along each edge first, a pixel of the raster apart, so that a line follows the ground.
        nearest: from the pixel a corner lies on, rather than between the four around it.
        raster, band: as for `values_at`, but one band."""
        opened = _a_raster(raster)
        how: FromRaster = ([opened._one(band)], bool(nearest), float(above), [], None, bool(along_edges))
        return Draped(*self._from_raster("drape", opened, how, path, where, rows, layer, overwrite, progress))

    def convert_heights(
        self,
        path: Path,
        to: str | int | HeightModel,
        *,
        from_: str | int | HeightModel | None = None,
        column: str | None = None,
        unit: str | None = None,
        download: bool = False,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> VectorHeights:
        """Counts the heights of the corners from something else, such as from the sea rather than from the ellipsoid, into a
        new file as `buffer` writes one. The places stay as they are.

            points = geotiffy.open_points("points.csv", crs=25832)
            made = points.convert_heights("above-the-sea.gpkg", "EGM2008", from_="ellipsoid", column="height")

        to, from_: "ellipsoid", a model such as "EGM2008" or "GEOID18", or the EPSG code of heights such as 5703. Without
            `from_`, what the file says that its heights count from. `geotiffy.height_models` lists the models for a place.
        download: get a model that is not on this computer yet from the server of the PROJ project, and keep it. EGM2008 and
            EGM96 are in the package.
        column: the column with the heights, for points that do not have them themselves.
        unit: what the heights are in, such as "m", "ft" or "US survey foot". Without it, feet where the coordinate system is
            in feet, or else metres.
        where, rows, layer, overwrite: as for `buffer`."""
        for given, what in ((column, "a column"), (layer, "a layer"), (unit, "a unit")):
            if given is not None and not isinstance(given, str):
                raise TypeError(f"{what} is named by a text, and not by {given!r}")
        chosen = self._chosen(where, rows)
        file = to_path(path)
        made, not_kept = _engine.convert_vector_heights(
            self._read(),
            file,
            to_heights(to),
            None if from_ is None else to_heights(from_),
            column,
            unit,
            bool(download),
            chosen,
            layer,
            overwrite,
            progress,
            _definition(self._assumed),
        )
        for note in not_kept:
            warnings.warn(f"{file}: {note}", NotKept, stacklevel=2)
        return VectorHeights(self._opened(file, layer), *made)

    def _from_raster(
        self,
        tool: str,
        raster: Raster,
        how: FromRaster,
        path: Path,
        where: str | None,
        rows: Sequence[int] | None,
        layer: str | None,
        overwrite: bool,
        progress: Callable[[float], None] | None,
    ) -> tuple[Vector, int, int, int]:
        """Runs a tool of the engine that gives the features the values of a raster, and opens what it wrote."""
        if layer is not None and not isinstance(layer, str):
            raise TypeError(f"a layer is named by a text, and not by {layer!r}")
        chosen = self._chosen(where, rows)
        file = to_path(path)
        made, (first, second), notes = _engine.from_raster(
            self._read(),
            raster._engine,
            tool,
            how,
            file,
            chosen,
            layer,
            overwrite,
            progress,
            _definition(self._assumed),
        )
        for note in notes:
            warnings.warn(f"{file}: {note}", NotKept, stacklevel=3)
        return self._opened(file, layer), made, first, second

    def _density(
        self,
        of_points: bool,
        path: Path,
        radius: float,
        weight: str | None,
        where: str | None,
        rows: Sequence[int] | None,
        options: Grid,
    ) -> Density:
        if weight is not None and not isinstance(weight, str):
            raise TypeError(f"a column is named by a text, and not by {weight!r}")
        request, progress = wanted("heatmap" if of_points else "line_density", options)
        chosen = self._chosen(where, rows)
        file = to_path(path)
        made = _engine.density(
            self._read(), file, of_points, float(radius), weight, request, chosen, progress, _definition(self._assumed)
        )
        return Density(_open_raster(file), *made)

    def lines_to_polygons(
        self,
        path: Path,
        *,
        enclosed: bool = False,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Closes each line into a polygon by joining its ends, into a new file as `buffer` writes one. A line of fewer than
        three corners makes none, and is counted in `left_out`.

        enclosed: rather a polygon of each area that the lines enclose together, cut where they cross or meet, as QGIS's
            "Polygonize" makes them, without values or heights. Lines that lead nowhere enclose none."""
        return self._make(("polygons", None, [], bool(enclosed)), path, where, rows, layer, overwrite, progress)

    def parts(
        self,
        path: Path,
        *,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Makes each part of a feature a feature of its own, with the values of the feature, into a new file as `buffer`
        writes one: each polygon, each line and each point."""
        return self._make(("parts", None, [], False), path, where, rows, layer, overwrite, progress)

    def reproject(
        self,
        path: Path,
        crs: AnyCrs,
        *,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Converts every corner into another coordinate system, keeping its height, into a new file as `buffer` writes
        one.

        crs: an EPSG code, a `Crs` or a `pyproj.CRS`."""
        tool: Tool = ("reproject", None, [to_crs(crs).to_json()], False)
        return self._make(tool, path, where, rows, layer, overwrite, progress)

    def clip(
        self,
        path: Path,
        other: Vector,
        *,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        other_where: str | None = None,
        other_rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Keeps the parts of the features inside the polygons of another layer, with their own values, into a new file as
        `buffer` writes one. Points on an outline are inside; kept corners keep their heights, and a corner where a line is
        cut gets the height between the ends of its edge.

        roads_in_town = roads.clip("roads-in-town.gpkg", town)

        other: a layer that `geotiffy.open_vector` or `geotiffy.open_points` read, which may be this one. It is taken into the
            coordinate system of this one; one without a coordinate system beside one with is a `geotiffy.Error`, so give a
            table of points its own with `open_points(..., crs=)`.
        other_where, other_rows: only those of its features, as `where` and `rows` are for this layer's.

        A piece left with no shape is counted in `left_out`. The other tools that take a layer take these too."""
        return self._pair(
            ("clip", None, [], False), path, other, where, rows, other_where, other_rows, layer, overwrite, progress
        )

    def difference(
        self,
        path: Path,
        other: Vector,
        *,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        other_where: str | None = None,
        other_rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Keeps the parts of the features outside the polygons of another layer, with their own values, as `clip` does."""
        tool: Tool = ("difference", None, [], False)
        return self._pair(tool, path, other, where, rows, other_where, other_rows, layer, overwrite, progress)

    def intersection(
        self,
        path: Path,
        other: Vector,
        *,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        other_where: str | None = None,
        other_rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Makes a feature of each part where a feature overlaps a polygon of another layer, with the values of both, as
        `clip` cuts them. The columns are those of this layer, then those of the other: a name this one has already gets
        `_2`, or the next number that is free."""
        tool: Tool = ("intersection", None, [], False)
        return self._pair(tool, path, other, where, rows, other_where, other_rows, layer, overwrite, progress)

    def symmetrical_difference(
        self,
        path: Path,
        other: Vector,
        *,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        other_where: str | None = None,
        other_rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Keeps what only one of two layers of polygons covers, each piece with the values of the layer it came from, and
        the columns of both, as `intersection` names them."""
        tool: Tool = ("symmetrical_difference", None, [], False)
        return self._pair(tool, path, other, where, rows, other_where, other_rows, layer, overwrite, progress)

    def union(
        self,
        path: Path,
        other: Vector,
        *,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        other_where: str | None = None,
        other_rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Covers two layers of polygons together, each place once: where they overlap with the values of both, and
        elsewhere with those of one."""
        tool: Tool = ("union", None, [], False)
        return self._pair(tool, path, other, where, rows, other_where, other_rows, layer, overwrite, progress)

    def split(
        self,
        path: Path,
        other: Vector,
        *,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        other_where: str | None = None,
        other_rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Cuts the lines and polygons where the lines of another layer cross them, each piece a feature with the values of
        its own, into a new file as `clip` writes one. A feature that no line crosses is kept as it is."""
        tool: Tool = ("split", None, [], False)
        return self._pair(tool, path, other, where, rows, other_where, other_rows, layer, overwrite, progress)

    def crossings(
        self,
        path: Path,
        other: Vector | None = None,
        *,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        other_where: str | None = None,
        other_rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Makes a point where the lines cross those of another layer, with the values of both, or without `other`, where
        they cross each other, between two features, once for each pair. A point takes the height between the ends of this
        layer's edge there."""
        tool: Tool = ("crossings", None, [], False)
        return self._pair(tool, path, other, where, rows, other_where, other_rows, layer, overwrite, progress)

    def join(
        self,
        path: Path,
        other: Vector | Path,
        on: str,
        *,
        other_column: str | None = None,
        matches: str = "each",
        only_matched: bool = False,
        other_layer: str | None = None,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        other_where: str | None = None,
        other_rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Gives each feature the values of the rows of another layer or table that hold the same in a column, into a new
        file as `clip` writes one. Numbers match by their value, a whole number and a number alike; a text against a number
        is compared with the number as the table shows it; an empty value matches nothing.

        named = fields.join("named.gpkg", "owners.csv", "parcel", other_column="id")

        other: a layer, or the path of a plain table: a CSV or TXT file, whose columns are all values, or a table of a
            GeoPackage without shapes, named by `other_layer`.
        on: the column of this layer, and of the other unless `other_column` names its own.
        matches: what a feature gets that matches several rows: "each" (a feature for each, with its values), "first", or
            "summaries" (their count, in "count", and the sum, mean, lowest and highest of each column of numbers, in
            "<column>_sum", "_mean", "_min" and "_max").
        only_matched: leave out the features without a match, rather than keep them with empty values, and count them in
            `left_out`."""
        if not isinstance(on, str) or not isinstance(other_column, str | None) or not isinstance(matches, str):
            raise TypeError("on, other_column and matches are texts")
        if other_layer is not None and not isinstance(other_layer, str):
            raise TypeError(f"a layer is named by a text, and not by {other_layer!r}")
        tool: Tool = ("join", None, [on, on if other_column is None else other_column, matches], not only_matched)
        table: tuple[str, str | None] | None = None
        if isinstance(other, Vector):
            if other_layer is not None:
                raise ValueError("other_layer is for the path of a table: a layer read already has its own")
        elif isinstance(other, str | os.PathLike):
            table = (to_path(other), other_layer)
        else:
            raise TypeError(f"join takes a layer or the path of a table, and not {type(other).__name__}")
        return self._pair(tool, path, other, where, rows, other_where, other_rows, layer, overwrite, progress, table)

    def join_location(
        self,
        path: Path,
        other: Vector,
        tests: Sequence[str] = ("intersects",),
        *,
        matches: str = "each",
        only_matched: bool = False,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        other_where: str | None = None,
        other_rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Gives each feature the values of the features of another layer that pass one of the tests against it, as
        `select_by_location` takes them but "apart", into a new file as `clip` writes one.

        matches: "each", "most" (the one it overlaps most: by area where both are polygons, else by the length of its lines
            inside a polygon, else the first) or "summaries", as for `join`.
        only_matched: as for `join`."""
        if not isinstance(matches, str):
            raise TypeError("matches is a text")
        tool: Tool = ("join_location", None, [matches, *_names(tests)], not only_matched)
        return self._pair(tool, path, other, where, rows, other_where, other_rows, layer, overwrite, progress)

    def count_in(
        self,
        path: Path,
        other: Vector,
        *,
        weight: str | None = None,
        lengths: bool = False,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        other_where: str | None = None,
        other_rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Gives each polygon the number of the other layer's points inside it, in "count", into a new file as `clip` writes
        one. A point on the outline of two polygons counts for both.

        weight: also the sum of this column of the points, in "<column>_sum".
        lengths: rather the length of the other's lines inside each polygon, in "length", measured as `$length` does, and
            how many lines lie in it, in "count"."""
        if weight is not None and lengths:
            raise ValueError("count_in sums a column of points or the lengths of lines, not both")
        tool: Tool = ("count_in", None, [] if weight is None else _names(weight), bool(lengths))
        return self._pair(tool, path, other, where, rows, other_where, other_rows, layer, overwrite, progress)

    def nearest(
        self,
        path: Path,
        other: Vector,
        *,
        count: int = 1,
        within: float | None = None,
        only_matched: bool = False,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        other_where: str | None = None,
        other_rows: Sequence[int] | None = None,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> MadeShapes:
        """Gives each feature the values of the nearest of the other layer's features, and in "distance" how far it is,
        between the closest points of the two shapes, into a new file as `clip` writes one. A feature inside a polygon is at
        0.

        count: the nearest few, each a feature of its own, the nearest first.
        within: only those within this distance, which is a distance as for `buffer`, as "distance" is.
        only_matched: leave out the features with none within it, and count them in `left_out`."""
        if isinstance(count, bool) or not isinstance(count, int):
            raise TypeError(f"a count is a whole number, and not {count!r}")
        number = None if within is None else float(within)
        tool: Tool = ("nearest", number, [str(count)], not only_matched)
        return self._pair(tool, path, other, where, rows, other_where, other_rows, layer, overwrite, progress)

    def select_by_location(
        self,
        other: Vector,
        tests: Sequence[str] = ("intersects",),
        *,
        where: str | None = None,
        rows: Sequence[int] | None = None,
        other_where: str | None = None,
        other_rows: Sequence[int] | None = None,
        progress: Callable[[float], None] | None = None,
    ) -> list[int]:
        """The numbers of the features, counted from 0, that lie against at least one of the features of another layer as
        one of the tests says, as `select` gives them.

        inside = buildings.select_by_location(parcels, ["within"], other_where="owner = 'town'")

        tests: "intersects" (a point in common), "touches" (they meet only on their outlines or the ends of lines),
            "within" (inside it: a point on the outline is not), "contains" (the other inside it), "crosses" (a line across
            another, or from inside a polygon to outside), "overlaps" (of the same kind, sharing part of their inside, each
            with a part the other has not), "equals" (the same place, whatever the corners) or "apart" (no point in common
            with any of them).
        where, rows: only among these features, as for `save`.
        other, other_where, other_rows: as for `clip`."""
        other_chosen = self._others(other, other_where, other_rows)
        return _engine.select_by_location(
            self._read(),
            other._read(),
            _names(tests),
            self._chosen(where, rows),
            other_chosen,
            other_where,
            progress,
            _definition(self._assumed),
            _definition(other._assumed),
        )

    def check_shapes(self, *, where: str | None = None, rows: Sequence[int] | None = None) -> list[ShapeProblem]:
        """What breaks the rules of simple features (OGC) in the shapes of the features, or of those of `where` or `rows`:
        rings that cross themselves or each other, holes outside their outline, polygons of a feature that overlap or touch
        along an edge, and rings and lines with too few corners. One for each problem, in the order of the features."""
        chosen = self._chosen(where, rows)
        return [ShapeProblem(feature, problem) for feature, problem in _engine.check_shapes(self._read(), chosen)]

    def merge(
        self,
        others: Sequence[Vector],
        path: Path,
        *,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> Vector:
        """Merges this layer and others into one, in a new GeoPackage, GeoJSON or Shapefile, and returns it opened. The
        features of the others are converted into the coordinate system of this one; columns of the same name become one
        (whole numbers and numbers a column of numbers, other kinds together one of texts), and a new column "layer" names
        the layer, or the file, that each feature came from."""
        layers = [self, *others]
        for other in layers:
            if not isinstance(other, Vector):
                raise TypeError(f"merge takes layers that geotiffy.open_vector read, and not {type(other).__name__}")
        named = [(other._name(), other._read(), _definition(other._assumed)) for other in layers]
        file = to_path(path)
        _, notes = _engine.merge_vectors(named, file, layer, overwrite, progress)
        for note in notes:
            warnings.warn(f"{file}: {note}", NotKept, stacklevel=2)
        return self._opened(file, layer)

    def _chosen(self, where: str | None, rows: Sequence[int] | None) -> list[int] | None:
        """The rows of `where` or of `rows`, or `None` for all."""
        if where is not None and rows is not None:
            raise ValueError("a tool takes the features of where or of rows, not both")
        return self.select(where) if where is not None else None if rows is None else [int(row) for row in rows]

    def _make(
        self,
        tool: Tool,
        path: Path,
        where: str | None,
        rows: Sequence[int] | None,
        layer: str | None,
        overwrite: bool,
        progress: Callable[[float], None] | None,
    ) -> MadeShapes:
        """Runs a tool of the engine and opens what it wrote."""
        if layer is not None and not isinstance(layer, str):
            raise TypeError(f"a layer is named by a text, and not by {layer!r}")
        chosen = self._chosen(where, rows)
        file = to_path(path)
        made, left_out, problems, notes = _engine.make_shapes(
            self._read(), tool, file, chosen, layer, overwrite, progress, _definition(self._assumed)
        )
        for note in notes:
            warnings.warn(f"{file}: {note}", NotKept, stacklevel=3)
        problems_told = tuple(ShapeProblem(feature, problem) for feature, problem in problems)
        return MadeShapes(self._opened(file, layer), made, left_out, problems_told)

    def _others(self, other: Vector, where: str | None, rows: Sequence[int] | None) -> list[int] | None:
        """The rows of the other layer: those of `rows`, or `None`, since the engine picks those of `where` itself."""
        if not isinstance(other, Vector):
            raise TypeError(f"the other is a layer that geotiffy.open_vector read, and not {type(other).__name__}")
        if where is not None and rows is not None:
            raise ValueError("a tool takes the other's features of other_where or of other_rows, not both")
        if where is not None and not isinstance(where, str):
            raise TypeError(f"an expression is a text, and not {where!r}")
        return None if rows is None else [int(row) for row in rows]

    def _pair(
        self,
        tool: Tool,
        path: Path,
        other: Vector | Path | None,
        where: str | None,
        rows: Sequence[int] | None,
        other_where: str | None,
        other_rows: Sequence[int] | None,
        layer: str | None,
        overwrite: bool,
        progress: Callable[[float], None] | None,
        table: tuple[str, str | None] | None = None,
    ) -> MadeShapes:
        """Runs a tool of the engine that takes another layer, or a table, and opens what it wrote."""
        if layer is not None and not isinstance(layer, str):
            raise TypeError(f"a layer is named by a text, and not by {layer!r}")
        chosen = self._chosen(where, rows)
        if table is not None:
            if other_where is not None and other_rows is not None:
                raise ValueError("a tool takes the other's features of other_where or of other_rows, not both")
            given: _engine.Placed | tuple[str, str | None] | None = table
            other_chosen = None if other_rows is None else [int(row) for row in other_rows]
            other_assumed = None
        elif other is None:
            if other_where is not None or other_rows is not None:
                raise ValueError("other_where and other_rows are for another layer")
            given, other_chosen, other_assumed = None, None, None
        elif isinstance(other, Vector):
            other_chosen = self._others(other, other_where, other_rows)
            given, other_assumed = other._read(), _definition(other._assumed)
        else:
            raise TypeError(f"the other is a layer that geotiffy.open_vector read, and not {type(other).__name__}")
        file = to_path(path)
        made, left_out, _, notes = _engine.pair_shapes(
            self._read(),
            given,
            tool,
            file,
            chosen,
            other_chosen,
            other_where,
            layer,
            overwrite,
            progress,
            _definition(self._assumed),
            other_assumed,
        )
        for note in notes:
            warnings.warn(f"{file}: {note}", NotKept, stacklevel=3)
        return MadeShapes(self._opened(file, layer), made, left_out)

    def _name(self) -> str:
        """What the column "layer" of a merge calls it: the name of its layer, or of its file."""
        if self.layer is not None:
            return self.layer
        return os.path.splitext(os.path.basename(self.path))[0]

    def _opened(self, file: str, layer: str | None) -> Vector:
        """A file that a tool wrote, opened."""
        written = layer if layer is not None else self.layer
        return Vector(file, layer=written if file.lower().endswith(".gpkg") else None)

    def edit(self) -> VectorEditing:
        """Starts edits to the values and columns of the features, which can be undone, and are written into the file by
        `save`, in its own format. The file is read again for them, as it is now.

            with geotiffy.open_vector("buildings.gpkg").edit() as edit:
                edit.calculate("height", "height * 0.3048")
                edit.add_column("note")
                edit.set(0, "note", "checked")
                edit.save()
        """
        return VectorEditing(self)

    @property
    def __geo_interface__(self) -> dict[str, Any]:
        """All the features as a GeoJSON FeatureCollection, for Shapely and GeoPandas
        (`geopandas.GeoDataFrame.from_features(vector)`)."""
        return {"type": "FeatureCollection", "features": [feature.__geo_interface__ for feature in self.features()]}

    def __repr__(self) -> str:
        return f"<geotiffy.Vector {self.path!r}: {self.format}, {self.feature_count} features, {self.crs}>"

    def _read(self) -> _engine.Placed:
        """The features, read once."""
        if self._placed is None:
            self._placed = _engine.place_vector(self.path, self._table(), self.layer)
        return self._placed

    def _refresh(self, table: tuple[str, str, bool, list[tuple[Any, Any]]] | None) -> None:
        """Says what the file holds after it was saved, read as `table` says when it is a table."""
        if table is not None:
            self.separator, self.decimal, self.header, columns = table
            self.place_columns = tuple(number if name is None else name for name, number in columns)
        fresh = Vector(self.path, self._table(), self._assumed, self.layer)
        self.__dict__.update(fresh.__dict__)

    def _alone(self, style: VectorStyle | None, basemap: Basemap | str | None) -> Project:
        """A map of this file, and of what lies under it."""
        if style is not None and not isinstance(style, VectorStyle):
            raise TypeError(f"points, lines and polygons take a VectorStyle, and not {type(style).__name__}")
        below = [] if basemap is None else [Layer(basemap=basemap)]
        table = self._table() or {}
        table.pop("columns", None)
        layer = Layer(self.path, style=style, crs=self._assumed, columns=self.place_columns, layer=self.layer, **table)
        return Project([layer, *below])

    def _table(self) -> dict[str, Any] | None:
        """How its table was read, for the engine to read it so again."""
        return to_table(self.place_columns, self.separator, self.decimal, self.header)


def _names(columns: Sequence[str]) -> list[str]:
    """The names of columns, which are texts."""
    if isinstance(columns, str):
        return [columns]
    names = list(columns)
    for name in names:
        if not isinstance(name, str):
            raise TypeError(f"a column is named by a text, and not by {name!r}")
    return names


def _a_raster(raster: Raster | Path) -> Raster:
    """A raster, opened from its path if it is one."""
    if isinstance(raster, Raster):
        return raster
    if isinstance(raster, (str, os.PathLike)):
        return _open_raster(to_path(raster))
    raise TypeError(f"a raster is one that geotiffy.open read, or its path, and not {type(raster).__name__}")


def _a_name(name: str | None) -> str | None:
    """The name of a column, which is a text."""
    if name is not None and not isinstance(name, str):
        raise TypeError(f"a column is named by a text, and not by {name!r}")
    return name


def to_feature(
    told: tuple[int, list[str], dict[str, Any], tuple[float, float] | None, dict[str, Any] | None],
) -> Feature:
    index, shapes, values, heights, geometry = told
    return Feature(index, tuple(shapes), values, heights, geometry)


def open_vector(path: Path, layer: str | None = None) -> Vector:
    """Reads a GeoJSON, Shapefile or DXF file whole, or one layer of a GeoPackage, KML, KMZ or GPX file, and says what it
    holds. The file is known by the ending of its name. One that would take more than 1 GB of memory is an error.

    layer: the name of the layer, for a file that holds several: `geotiffy.layers` lists them. Each folder of a KML with
        places is a layer, named by its folders from the top ("Survey - Control points"); a GPX file has "waypoints",
        "routes", "tracks" and "track_points". One with a single layer needs no name. Nothing is written into the file
        or beside it, but by `Vector.edit`."""
    if layer is not None and not isinstance(layer, str):
        raise TypeError(f"a layer is named by a text, and not by {layer!r}")
    return Vector(path, layer=layer)


@dataclass(frozen=True)
class FileLayer:
    """One of the layers of points, lines and polygons of a file, as `geotiffy.layers` lists it."""

    name: str
    shapes: str
    """What its features are said to be: "points", "lines", "polygons", or "shapes" when they can be any of them."""
    feature_count: int | None
    """`None` when the file does not tell without reading them all."""
    crs: Crs | None


def layers(path: Path) -> list[FileLayer]:
    """The layers of points, lines and polygons of a file, without reading their shapes. A GeoPackage, KML, KMZ or GPX file
    can hold several, each with a name for `geotiffy.open_vector` and `geotiffy.Layer`; tables of a GeoPackage that have no
    shapes are not listed, and its rasters are those of `geotiffy.rasters`. A GeoJSON, Shapefile or DXF file has one.

    for layer in geotiffy.layers("site.gpkg"):
        print(layer.name, layer.shapes, layer.feature_count)
    """
    told = _engine.vector_layers(to_path(path))
    return [FileLayer(name, shapes, count, None if crs is None else Crs(*crs)) for name, shapes, count, crs in told]


def open_points(
    path: Path,
    columns: Sequence[str | int] | None = None,
    *,
    separator: str | None = None,
    decimal: str | None = None,
    header: bool | None = None,
    crs: AnyCrs | None = None,
) -> Vector:
    """Reads a table of text (`.csv`, `.txt`) as points, one for each row, and says what it holds. The other columns are the
    columns of the points. What is not given is guessed from the table, and the result says how it was read.

    points = geotiffy.open_points("survey.csv", columns=("x", "y", "z"), crs=32631)
    print(points.feature_count, points.left_out, points.bounds)

    columns: those of easting and northing, and of the height if there is one, each by its name in the header or by its
        number, counted from 1. Without them the header has to name them, as with `x`, `easting`, `lon`, `y`, `north`,
        `lat`, `z` or `elevation`: a table that does not is an error that lists its columns.
    separator: what stands between the fields: "comma", "semicolon", "tab" or "spaces".
    decimal: what stands before the decimals of the numbers: "point" or "comma".
    header: whether the first row names the columns.
    crs: what the numbers are in, since a table never says. Pictures with a basemap need it.

    Coordinates are plain numbers. A row without them is no point: it is left out and counted in `left_out`. A table
    without any point is an error."""
    # An empty table of options still says that this is a table, and that all of it is to be guessed.
    table = to_table(columns, separator, decimal, header) or {
        "columns": [],
        "separator": None,
        "decimal": None,
        "header": None,
    }
    return Vector(path, table, crs)
