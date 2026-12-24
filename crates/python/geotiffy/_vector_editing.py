"""Edits to the values, columns and shapes of features, with undo."""

from __future__ import annotations

import math
import os
import warnings
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from types import TracebackType
from typing import TYPE_CHECKING, Any, Literal

import numpy as np

from . import _engine
from . import _vector as vectors
from ._basics import Path, Progress, to_path
from ._editing import UnsavedEdits

if TYPE_CHECKING:
    from ._vector import Column, Feature, Vector


@dataclass(frozen=True)
class VectorEdited:
    """What an edit of features did."""

    changed: int
    """The features whose values or shapes changed, or that were added or removed."""
    rounded: int
    """Numbers with a fraction put in a column of whole numbers, which were rounded."""
    is_different: bool
    """Whether anything is different now. If not, there is nothing new to undo."""


Shapes = list[tuple[str, list[list[tuple[float, float, float]]]]]
"""Shapes as the engine takes them: "points", "line" or "polygon", and rings of corners, with NaN for no height."""


class VectorEditing:
    """Edits to the values, columns and shapes of the features of a file, which can be undone. `Vector.edit` starts them. The
    file is as it was until `save`.

    Shapes are given as GeoJSON has them, in the coordinates of the file, as `Feature.geometry` tells them: a dict such as
    `{"type": "Polygon", "coordinates": [[(x, y), ...]]}`, each corner `(x, y)` or `(x, y, height)`, or anything with
    `__geo_interface__`, such as a `Feature` or a Shapely shape."""

    def __init__(self, vector: Vector) -> None:
        self._vector = vector
        # Read again, so that the edits start from the file as it is now, and saving can tell when something else changes it.
        placed = _engine.place_vector(vector.path, vector._table(), vector.layer)
        self._engine = _engine.VectorEdits(placed)
        # Whether `save_as` has written what was changed last.
        self._is_kept = False

    def calculate(
        self, column: str, expression: str, *, where: str | None = None, rows: Sequence[int] | None = None
    ) -> VectorEdited:
        """Puts in a column what an expression gives for each feature, as `Vector.features` takes expressions. A column that
        is not there is added, of the kind the expression gives. A number put in a column of whole numbers is rounded, and the
        result says how many were.

            edit.calculate("height", "height * 0.3048")
            edit.calculate("label", "name || ' ' || id", where="kind = 'roof'")

        where: only the features for which this expression is true, as the features are now.
        rows: only these features, by their numbers, counted from 0. Not with `where`.
        """
        among = self._among("calculate", where, rows)
        return self._edited(self._engine.calculate(to_name(column), to_text(expression, "an expression"), among))

    def set(self, feature: int, column: str, value: str | float | None) -> VectorEdited:
        """Puts a value in a column of one feature, counted from 0. `None` or an empty text leaves it empty. A text goes into a
        column of numbers only when it is one."""
        return self._edited(self._engine.set(int(feature), to_name(column), to_entry(value)))

    def add_column(self, name: str, kind: Literal["text", "whole number", "number"] = "text") -> VectorEdited:
        """Adds an empty column, of the kinds that `Column.kind` names."""
        return self._edited(self._engine.add_column(to_name(name), to_text(kind, "a kind")))

    def remove_column(self, name: str) -> VectorEdited:
        """Takes a column away."""
        return self._edited(self._engine.remove_column(to_name(name)))

    def rename_column(self, name: str, new: str) -> VectorEdited:
        """Gives a column another name."""
        return self._edited(self._engine.rename_column(to_name(name), to_name(new)))

    def add(self, geometry: object, values: Mapping[str, str | float | None] | None = None) -> VectorEdited:
        """Adds a feature after the others, with its shapes, or `None` for one without a place, and its values by the names of
        their columns, as `set` takes them. The other columns are left empty.

            edit.add({"type": "Point", "coordinates": (500_010.0, 4_983_020.0)}, {"name": "well"})
            edit.add(other.features()[0], other.features()[0].values)
        """
        given = {} if values is None else values
        if not isinstance(given, Mapping):
            raise TypeError(f"values are given by the names of their columns, and not as {values!r}")
        typed = [(to_name(name), to_entry(value)) for name, value in given.items()]
        return self._edited(self._engine.add(to_shapes(geometry), typed))

    def reshape(self, feature: int, geometry: object) -> VectorEdited:
        """Gives a feature, counted from 0, other shapes, which take the place of all of its own."""
        return self._edited(self._engine.reshape(int(feature), to_shapes(geometry)))

    def move(
        self, east: float, north: float, *, where: str | None = None, rows: Sequence[int] | None = None
    ) -> VectorEdited:
        """Moves features by so much east and north, in the units of the file's coordinate system: metres, say, or degrees in a
        GeoJSON. All of them, or those of `where` or of `rows`, as `calculate` takes them."""
        by = [to_number(east, "east"), to_number(north, "north")]
        return self._edited(self._engine.move_by(self._among("move", where, rows), *by))

    def remove(self, rows: int | Sequence[int] | None = None, *, where: str | None = None) -> VectorEdited:
        """Removes features: those of `rows`, by their numbers counted from 0, or those for which `where` is true."""
        if (rows is None) == (where is None):
            raise ValueError("remove takes the features of where or of rows, one of them")
        among = self._among("remove", where, [rows] if isinstance(rows, int) else rows)
        return self._edited(self._engine.remove(among or []))

    def merge(self, rows: Sequence[int]) -> VectorEdited:
        """Makes features one, with the shapes of all and the values of the first of `rows`, which keeps its place."""
        return self._edited(self._engine.merge([int(row) for row in rows]))

    def undo(self) -> bool:
        """Takes the last edit back. Returns whether there was one."""
        return self._moved(self._engine.undo())

    def redo(self) -> bool:
        """Makes the edit again that was taken back last. Returns whether there was one."""
        return self._moved(self._engine.redo())

    @property
    def can_undo(self) -> bool:
        return self._engine.state()[0]

    @property
    def can_redo(self) -> bool:
        return self._engine.state()[1]

    @property
    def has_unsaved(self) -> bool:
        """Whether `save` would change the file."""
        return self._engine.state()[2]

    @property
    def columns(self) -> tuple[Column, ...]:
        """As they are with the edits so far."""
        return tuple(vectors.Column(name, kind) for name, kind in self._engine.columns())

    def features(self, where: str | None = None) -> list[Feature]:
        """The features with the edits so far, as `Vector.features` tells them."""
        rows = None if where is None else self.select(where)
        return [vectors.to_feature(told) for told in self._engine.features(rows)]

    def select(self, where: str) -> list[int]:
        """The numbers of the features for which an expression is true, as they are with the edits so far."""
        return self._engine.select(to_text(where, "an expression"))

    def save(self, *, progress: Progress | None = None) -> None:
        """Writes the edits into the file, in its own format. They can still be undone, and saved again.

        A GeoPackage, GeoJSON or Shapefile is changed through GDAL; a KML, KMZ, GPX or table of points is written again, with
        all of its text that the edits do not touch, and in a KMZ every other file in it. The new version is written beside
        the file, read back and compared, and then takes its place in one step. A file that something else changed since the
        edits began is refused, and so is a DXF file, which is only read: `save_as` writes another. What the file will not keep
        is a `NotKept` warning first, one for each thing. The vector that the edits were started from shows the new file
        afterwards.
        """
        if not self.has_unsaved:
            return
        for note in self._engine.not_kept():
            warnings.warn(f"{self._vector.path}: {note}", vectors.NotKept, stacklevel=2)
        table = self._engine.save(progress)
        self._vector._refresh(table)

    def save_as(
        self,
        path: Path,
        *,
        layer: str | None = None,
        overwrite: bool = False,
        progress: Progress | None = None,
    ) -> Vector:
        """Writes the features with their edits into a new GeoPackage, GeoJSON or Shapefile, as `Vector.save` does, and returns
        it opened. The file the edits were started from stays as it is, and keeps its unsaved edits."""
        if layer is not None and not isinstance(layer, str):
            raise TypeError(f"a layer is named by a text, and not by {layer!r}")
        file = to_path(path)
        for note in self._engine.not_kept_in(file):
            warnings.warn(f"{os.fspath(file)}: {note}", vectors.NotKept, stacklevel=2)
        self._engine.save_as(file, layer, bool(overwrite), progress)
        self._is_kept = True
        written = layer if layer is not None else self._vector.layer
        return vectors.Vector(file, layer=written if os.fspath(file).lower().endswith(".gpkg") else None)

    def close(self) -> None:
        """Gives up the edits that are not saved. `with` does this at its end."""
        self._engine.close()

    def __enter__(self) -> VectorEditing:
        return self

    def __exit__(
        self, kind: type[BaseException] | None, error: BaseException | None, trace: TracebackType | None
    ) -> None:
        is_lost = kind is None and not self._is_kept and self._is_open() and self.has_unsaved
        self.close()
        if is_lost:
            message = f"the edits to {self._vector.path} are given up: save() or save_as() keeps them"
            warnings.warn(message, UnsavedEdits, stacklevel=2)

    def _among(self, method: str, where: str | None, rows: Sequence[int] | None) -> list[int] | None:
        """The features of `where` or of `rows`, or `None` for all."""
        if where is not None and rows is not None:
            raise ValueError(f"{method} takes the features of where or of rows, not both")
        if where is not None:
            return self.select(where)
        return None if rows is None else [int(row) for row in rows]

    def _edited(self, told: tuple[int, int, bool]) -> VectorEdited:
        edited = VectorEdited(*told)
        self._is_kept &= not edited.is_different
        return edited

    def _moved(self, has_moved: bool) -> bool:
        self._is_kept &= not has_moved
        return has_moved

    def _is_open(self) -> bool:
        try:
            self._engine.state()
        except _engine.Error:
            return False
        return True


def to_name(name: str) -> str:
    return to_text(name, "the name of a column")


def to_text(text: str, what: str) -> str:
    if not isinstance(text, str):
        raise TypeError(f"{what} is a text, and not {text!r}")
    return text


def to_number(number: float, what: str) -> float:
    if isinstance(number, (bool, np.bool_)) or not isinstance(number, (int, float, np.integer, np.floating)):
        raise TypeError(f"{what} is a number, and not {number!r}")
    return float(number)


def to_shapes(geometry: object) -> Shapes:
    """The shapes of a geometry as GeoJSON has it, or of anything with `__geo_interface__`. None for a feature without a
    place."""
    if geometry is None:
        return []
    told = getattr(geometry, "__geo_interface__", geometry)
    if not isinstance(told, Mapping):
        raise TypeError(f"a shape is a dict as GeoJSON has it, or has __geo_interface__, and is not {geometry!r}")
    kind = told.get("type")
    if kind == "Feature":
        return to_shapes(told.get("geometry"))
    if kind == "GeometryCollection":
        return [shape for part in told.get("geometries", ()) for shape in to_shapes(part)]
    coordinates: Any = told.get("coordinates")
    if coordinates is None:
        raise ValueError(f"a shape of the type {kind!r} needs its coordinates")
    match kind:
        case "Point":
            return [("points", [[to_corner(coordinates)]])]
        case "MultiPoint":
            return [("points", [to_ring(coordinates)])]
        case "LineString":
            return [("line", [to_ring(coordinates)])]
        case "MultiLineString":
            return [("line", [to_ring(line)]) for line in coordinates]
        case "Polygon":
            return [("polygon", [to_ring(ring) for ring in coordinates])]
        case "MultiPolygon":
            return [("polygon", [to_ring(ring) for ring in polygon]) for polygon in coordinates]
    raise ValueError(
        f"{kind!r} is no type of shape: Point, LineString, Polygon, their Multi..., GeometryCollection and Feature are"
    )


def to_ring(corners: Any) -> list[tuple[float, float, float]]:
    return [to_corner(corner) for corner in corners]


def to_corner(corner: Any) -> tuple[float, float, float]:
    """A corner as the engine takes it: east, north and its height, NaN when it has none."""
    if isinstance(corner, (str, bytes)) or not hasattr(corner, "__len__") or len(corner) not in (2, 3):
        raise ValueError(f"a corner is 2 or 3 numbers, east, north and its height, and not {corner!r}")
    numbers = [to_number(number, "a coordinate") for number in corner]
    return (numbers[0], numbers[1], numbers[2] if len(numbers) == 3 else math.nan)


def to_entry(value: str | float | None) -> str:
    """A value as the engine takes it: written as a table shows it, and empty for none."""
    if value is None:
        return ""
    if isinstance(value, str):
        return value
    if isinstance(value, (bool, np.bool_)):
        raise TypeError("a column holds texts and numbers, and not True or False")
    if isinstance(value, (int, np.integer)):
        return str(int(value))
    if isinstance(value, (float, np.floating)):
        number = float(value)
        if not math.isfinite(number):
            raise ValueError(f"a column holds numbers that are finite, and not {number}")
        # So that 3.0 goes into a column of whole numbers.
        return str(int(number)) if number.is_integer() and abs(number) < 2**53 else repr(number)
    raise TypeError(f"a column holds texts and numbers, and not {value!r}")
