"""Files of points, lines and polygons."""

from __future__ import annotations

import os
import warnings
from collections.abc import Callable, Sequence
from dataclasses import dataclass, field
from typing import Any

import numpy as np
import numpy.typing as npt

from . import _engine
from ._basics import Bounds, Path, to_path
from ._crs import AnyCrs, Crs, to_crs
from ._looks import Basemap, VectorStyle
from ._projects import Layer, Project, to_table
from ._vector_editing import VectorEditing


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
