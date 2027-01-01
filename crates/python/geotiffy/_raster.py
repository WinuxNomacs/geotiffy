from __future__ import annotations

import contextlib
import json
import math
import operator
import os
import warnings
import weakref
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass
from types import TracebackType
from typing import TYPE_CHECKING, Any, Literal, TypeAlias, Unpack

import numpy as np
import numpy.typing as npt

from . import _engine
from ._basics import (
    DTYPES,
    MOST_BYTES,
    PIXELS_AT_ONCE,
    Bounds,
    LeftOutTiles,
    Path,
    Polygons,
    Progress,
    Window,
    tell,
    to_bounds,
    to_corners,
    to_count,
    to_path,
    to_point,
    to_polygons,
    to_range,
    to_size,
    to_window,
)
from ._crs import AnyCrs, Crs, definition
from ._editing import Editing, to_amount
from ._flow import FlowField
from ._heights import HeightModel, to_heights
from ._looks import Basemap, Style, to_look, to_service, warn_of
from ._options import Changes, Compression, Layout, Place, XyzText, storing, to_split, wanted

if TYPE_CHECKING:
    from ._vector import Vector
from ._results import (
    BandComparison,
    Between,
    ChangedArea,
    ChangedAreas,
    Check,
    Clearance,
    Comparison,
    Contours,
    CutAndFill,
    Damage,
    Flow,
    Hint,
    Histogram,
    LargestDifference,
    LinedUp,
    LineOfSight,
    MadeBy,
    MapTiles,
    Polygonized,
    Pond,
    PondAfterRain,
    Ponds,
    PondSeen,
    Profile,
    Rain,
    RouteClearance,
    Sample,
    SampleSummary,
    Shift,
    Stats,
    TakenOff,
    ValueCounts,
    Viewshed,
    Volume,
    Water,
    WaterCurve,
    Zone,
    ZoneValue,
    arrays,
)

ReportUnits: TypeAlias = Literal["metric", "us"]
Terrain: TypeAlias = Literal[
    "slope",
    "aspect",
    "hillshade",
    "ruggedness",
    "roughness",
    "position",
    "profile-curvature",
    "plan-curvature",
    "mean-curvature",
]
Statistic: TypeAlias = Literal["mean", "median", "lowest", "highest", "range", "spread", "most-common"]
Base: TypeAlias = Literal["plane", "lowest", "mean"]
Rows: TypeAlias = (
    Mapping[float, float | None]
    | Mapping[int, float | None]
    | Iterable[tuple[float | None, float | None, float | None]]
    | npt.NDArray[Any]
)
"""Old values and their new ones: as in {1: 10, 2: None}, or as rows of a lower limit, an upper limit and a new value."""


@dataclass(frozen=True)
class Distances:
    """What `Raster.distance` or `Vector.distance` made."""

    raster: Raster
    """The new file, opened."""
    measured: int
    """How many cells, or features, were measured to."""


@dataclass(frozen=True)
class RasterHeights:
    """What `Raster.convert_heights` made."""

    raster: Raster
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
    """How many pixels with a height have none now, since they lie outside the model."""
    notes: list[str]
    """What to know about the result, such as that the model counts from another system's ellipsoid."""


@dataclass(frozen=True)
class Band:
    """What a file says about one of its bands."""

    kind: str
    """The kind of number, such as "Float32" or "Byte"."""
    name: str | None
    role: str | None
    """Such as "Red", "NIR" or "Alpha"."""
    wavelength: float | None
    """The middle of the light that it measures, in micrometres, when the file says it."""
    unit: str | None
    nodata: float | None
    """The value that marks pixels without data."""
    scale: float
    """A stored value stands for itself times this, plus the offset. `Raster.read` has done that already."""
    offset: float
    block_size: tuple[int, int]
    overviews: int
    palette: list[tuple[int, int, int, int]] | None
    """Red, green, blue and opacity for each value from 0 on."""

    @property
    def dtype(self) -> np.dtype[Any] | None:
        """The kind of number as numpy knows it. `None` for numbers with an imaginary part, which cannot be read."""
        return DTYPES.get(self.kind)


@dataclass(frozen=True)
class Pixel:
    """One pixel."""

    column: int
    row: int
    values: list[float | None]
    """What it means in each band, with the scale and offset applied. `None` without data."""
    stored: list[int | float | complex]
    """What the file holds."""


@dataclass(frozen=True)
class LeftOutTile:
    """A file in a folder of tiles that does not fit the others."""

    path: str
    reason: str


class Raster:
    """An open raster file. Threads can share it, and take turns."""

    # The views of edits that close it when they are saved or given up, since it reads them.
    _closes_with: tuple[weakref.WeakSet[Raster], ...] = ()

    def __init__(self, path: Path, layer: str | None = None) -> None:
        self._engine = _engine.Raster(to_path(path), layer)
        self._shows_edits = False
        self._look()

    @classmethod
    def _of_edits(cls, engine: _engine.Raster) -> Raster:
        raster = cls.__new__(cls)
        raster._engine = engine
        raster._shows_edits = True
        raster._look()
        return raster

    @classmethod
    def _of_live(cls, engine: _engine.Raster, sources: Iterable[Raster | Path]) -> Raster:
        raster = cls.__new__(cls)
        raster._engine = engine
        raster._shows_edits = False
        raster._look()
        views = {id(it): it for source in sources if isinstance(source, Raster) for it in source._closes_with}
        raster._closes_with = tuple(views.values())
        for it in raster._closes_with:
            it.add(raster)
        return raster

    def _look(self) -> None:
        about = self._engine.info()
        self._about = about
        self._bands = tuple(Band(**band) for band in about["bands"])
        self._crs = None if about["crs"] is None else Crs(*about["crs"])
        self._bounds = None if about["bounds"] is None else Bounds(*about["bounds"])

    @property
    def path(self) -> str:
        """Whole, also when it was opened by a shorter one. That of a live raster lies in a temporary folder and lasts as long as
        it does."""
        return str(self._about["path"])

    @property
    def is_live(self) -> bool:
        """Whether its values are worked out as they are read, as by `geotiffy.live_formula`, without a file of its own."""
        return bool(self._about["live"])

    @property
    def layer(self) -> str | None:
        """The name of the raster in a file that holds several, as a GeoPackage, KML or KMZ does. `None` for other files."""
        layer = self._about["layer"]
        return None if layer is None else str(layer)

    @property
    def tiles(self) -> tuple[str, ...]:
        """The files that a folder of tiles is made of, by name. Empty for a raster in one file."""
        return tuple(str(path) for path in self._about["tiles"])

    @property
    def left_out(self) -> tuple[LeftOutTile, ...]:
        """The files in the folder that are not part of it, since they do not fit the others. Empty for a raster in one file."""
        return tuple(LeftOutTile(str(path), reason) for path, reason in self._about["left_out"])

    @property
    def format(self) -> str:
        """Such as "GeoTIFF"."""
        return str(self._about["format"])

    @property
    def file_size(self) -> int:
        return int(self._about["file_size"])

    @property
    def width(self) -> int:
        return int(self._about["width"])

    @property
    def height(self) -> int:
        return int(self._about["height"])

    @property
    def window(self) -> Window:
        """All of its pixels."""
        return Window(0, 0, self.width, self.height)

    @property
    def bands(self) -> tuple[Band, ...]:
        """The first one is `bands[0]`, although it is called band 1 everywhere else."""
        return self._bands

    @property
    def crs(self) -> Crs | None:
        return self._crs

    @property
    def bounds(self) -> Bounds | None:
        """Where it lies, in its own coordinate system. `None` when the file does not say."""
        return self._bounds

    @property
    def pixel_size(self) -> tuple[float, float] | None:
        """The width and height of a pixel, in the units of the coordinate system."""
        size: tuple[float, float] | None = self._about["pixel_size"]
        return size

    @property
    def geotransform(self) -> tuple[float, float, float, float, float, float] | None:
        """Six numbers in GDAL's order. The top left corner of the pixel at a column and row lies at
        `g[0] + column * g[1] + row * g[2]` and `g[3] + column * g[4] + row * g[5]`.
        """
        numbers: tuple[float, float, float, float, float, float] | None = self._about["geotransform"]
        return numbers

    @property
    def compression(self) -> str | None:
        name: str | None = self._about["compression"]
        return name

    @property
    def opacity_band(self) -> int | None:
        """The band that says how opaque pixels are, counted from 1."""
        band: int | None = self._about["opacity_band"]
        return band

    @property
    def has_mask(self) -> bool:
        """Whether the file says for each pixel if it counts, apart from its bands."""
        return bool(self._about["has_mask"])

    @property
    def metadata(self) -> dict[str, str]:
        return dict(self._about["metadata"])

    @property
    def made_by(self) -> MadeBy | None:
        """How the file was made, when the tool that made it recorded it: Geotiffy's tools do so with `record=True`."""
        record = self._about["made_by"]
        return None if record is None else MadeBy.of(json.loads(record))

    def read(
        self,
        band: int | Iterable[int] | None = 1,
        window: tuple[int, int, int, int] | None = None,
        size: tuple[int, int] | None = None,
        *,
        raw: bool = False,
        limit: int = MOST_BYTES,
    ) -> npt.NDArray[Any]:
        """Reads pixels.

        They are what the file means: the scale and offset of the band are applied, and pixels without data, or hidden by
        the file's mask or opacity band, are NaN. The numbers have 32 bits when that holds them exactly, and 64 otherwise.
        With `raw`, they are the numbers that the file holds, and nothing is marked.

        band: counted from 1. One gives an array of rows and columns. Several, or `None` for all, give one of bands, rows
            and columns.
        window: the column, row, width and height of the part to read. Without it, everything.
        size: the width and height of the result. When it differs from the window, each pixel is the nearest one, which is
            quick for large files that have overviews.
        limit: a larger result, in bytes, is refused.
        """
        bands = self._numbers(band)
        part = self.window if window is None else to_window(window)
        width, height = (part.width, part.height) if size is None else to_size(size)
        dtypes = [self._dtype(number, raw) for number in bands]
        dtype = dtypes[0]
        if any(other != dtype for other in dtypes):
            if raw:
                raise ValueError("the bands hold different kinds of number: read them one at a time")
            dtype = np.dtype(np.float64)
        needed = len(bands) * width * height * dtype.itemsize
        if needed > limit:
            raise _engine.Error(
                f"{len(bands)} x {height} x {width} pixels take {needed:,} bytes, and the limit is {limit:,}: "
                "read a window, ask for a smaller size, or give a higher limit"
            )
        pixels = np.empty((len(bands), height, width), dtype)
        is_resized = (width, height) != (part.width, part.height)
        for index, number in enumerate(bands):
            # Samples are spread over the whole window, so they are read at once.
            steps = [(0, height)] if is_resized else self._steps(number, part)
            for first, rows in steps:
                step = part if is_resized else Window(part.column, part.row + first, part.width, rows)
                if raw:
                    data = self._engine.read_stored(number, step, (width, rows))
                else:
                    data = self._engine.read_data(number, step, (width, rows), dtype == np.float64)
                pixels[index, first : first + rows] = np.frombuffer(data, dtype).reshape(rows, width)
        return pixels[0] if isinstance(band, (int, np.integer)) else pixels

    def at(self, x: float, y: float, crs: AnyCrs | None = None) -> Pixel | None:
        """The pixel at a place, given in the coordinates of the file, or in those of `crs`. `None` beside the raster."""
        found = self._engine.at((x, y), definition(crs))
        if found is None:
            return None
        column, row, stored, values = found
        return Pixel(column, row, values, stored)

    def picture(
        self,
        size: int | tuple[int, int] = 1024,
        area: tuple[float, float, float, float] | None = None,
        crs: AnyCrs | None = None,
        style: Style | None = None,
        basemap: Basemap | str | None = None,
    ) -> npt.NDArray[np.uint8]:
        """Draws it as the window shows it. The result has rows, columns, and red, green, blue and opacity.

        size: the longer side in pixels, or the width and height. The longer side of the whole raster is never finer than
            the file.
        area: the west, south, east and north of the part to draw, in the coordinates of `crs`. Without it, everything.
        crs: the coordinate system of the map. Without it, that of the file.
        style: a file saved by the window, or a dictionary as `style` gives it. Without it, the one kept beside the raster, or
            else the first look.
        basemap: map tiles to draw under it, which are downloaded: "openstreetmap", "sentinel-2-cloudless", the address of
            another service, or a `Basemap`. Show the credit of the service wherever you show the picture.
        """
        width, height, pixels, is_rough, notes = self._engine.draw(*drawing(size, area, crs, style, basemap))
        warn_of(is_rough, notes)
        return to_pixels(width, height, pixels)

    def style(self, style: Style | None = None) -> dict[str, Any]:
        """How it is drawn, as a style file says it: to change it, and to give it to `picture`, `colours` or a `Layer`.

            style = dsm.style()
            style["show"]["ramp"]["colours"] = "viridis"
            dsm.save_picture("dsm.png", style=style)

        style: another one, whose ranges are then found for this raster. Without it, the one kept beside the raster, or else
            the first look.
        """
        found: dict[str, Any] = json.loads(self._engine.style(to_look(style)))
        return found

    def save_picture(
        self,
        path: Path,
        size: int | tuple[int, int] = 1024,
        area: tuple[float, float, float, float] | None = None,
        crs: AnyCrs | None = None,
        style: Style | None = None,
        basemap: Basemap | str | None = None,
        *,
        overwrite: bool = False,
    ) -> None:
        """Writes what `picture` draws to a PNG file, with the credit of its basemap as its copyright."""
        warn_of(*self._engine.save_picture(to_path(path), *drawing(size, area, crs, style, basemap), overwrite))

    def save_tiles(
        self,
        path: Path,
        *,
        levels: int | tuple[int, int] | None = None,
        format: Literal["png", "jpeg", "webp"] = "png",
        quality: int | None = None,
        tile_size: Literal[256, 512] = 256,
        style: Style | None = None,
        overwrite: bool = False,
        progress: Progress | None = None,
    ) -> MapTiles:
        """Makes map tiles of it, for web maps and phones: a folder of them, or one MBTiles file. `Project.save_tiles`
        describes the options, and makes tiles of several layers."""
        from ._projects import Layer, Project

        return Project([Layer(self, style=style)]).save_tiles(
            path,
            levels=levels,
            format=format,
            quality=quality,
            tile_size=tile_size,
            overwrite=overwrite,
            progress=progress,
        )

    def convert(
        self,
        path: Path,
        *,
        bands: Iterable[int] | None = None,
        split: int | None = None,
        tile_name: str | None = None,
        **options: Unpack[Changes],
    ) -> None:
        """Makes a new file of it, of the kind that the ending of its name says: see `Changes`. Without options, a copy with
        Deflate compression.

            dsm.convert("small.tif", pixel_size=0.5, compression="zstd")
            dsm.convert("field.tif", polygons="field.geojson", crs=25832)
            dsm.convert("points.xyz", xyz={"separator": ",", "header": True})
            dsm.convert("tiles", split=5000)

        All changes happen in one go, so that pixels are resampled once at most. The file gets its name after it was checked.

        bands: those to keep, counted from 1, in their new order.
        split: makes a folder of GeoTIFF tiles instead of one file, each with sides of this many pixels. They are named by
            their column and row from the top left, as `site_c02_r11.tif`, and `geotiffy.open` opens the folder as one raster.
            Tiles without any data are left out. A folder that holds anything is never replaced.
        tile_name: what the names of the tiles begin with, when it is not to be the name of the file.
        options: see `Changes`.
        """
        request, progress = wanted("convert", options, self._some(bands))
        tiles = to_split(split, tile_name)
        tell(_engine.convert(self._engine, to_path(path), request, None, tiles, progress))

    def fill(
        self,
        path: Path,
        *,
        distance: int = 100,
        smooth: int | None = None,
        bands: Iterable[int] | None = None,
        **options: Unpack[Changes],
    ) -> None:
        """Makes a new file in which pixels without data get a value from those around them.

        distance: how far away those may lie, in pixels of the result, from 1 to 1000. Gaps that are farther from data stay.
        smooth: each filled pixel gets the mean of those at most this many pixels away, from 1 to 50. It evens out the seams
            in large gaps.
        options: see `Changes`.
        """
        request, progress = wanted("fill", options, self._some(bands))
        filling = (to_count(distance), None if smooth is None else to_count(smooth))
        tell(_engine.convert(self._engine, to_path(path), request, filling, None, progress))

    def reclassify(
        self,
        path: Path,
        rows: Path | Rows,
        *,
        others: Literal["keep", "nodata"] = "keep",
        band: int = 1,
        **options: Unpack[Changes],
    ) -> None:
        """Makes a new file in which the values of a band become others.

            heights.reclassify("classes.tif", [(None, 100, 1), (100, 200, 2), (200, None, 3)])
            classes.reclassify("fewer.tif", {4: 3, 5: 3, 9: None})

        rows: for each the lowest value, the value that they end before, and the new one. `None` is no limit, or no data for the
            new value. Where both limits are the same, the row is about that value alone. Or a dictionary from old values to
            new ones, or a CSV file with such rows.
        others: what happens to values that no row is about.
        options: see `Changes`. Without `dtype`, the smallest kind of number that holds the new values, and the old ones too
            where others are kept.
        """
        if others not in ("keep", "nodata"):
            raise ValueError(f'others are "keep" or "nodata", and not "{others}"')
        table = to_path(rows) if isinstance(rows, (str, os.PathLike)) else to_rows(rows)
        request, progress = wanted("reclassify", options)
        keeps = others == "keep"
        tell(_engine.reclassify(self._engine, to_path(path), table, keeps, self._one(band), request, progress))

    def distance(
        self,
        path: Path,
        *,
        to_values: Sequence[float] | None = None,
        within: float | None = None,
        band: int = 1,
        compression: Compression = "deflate",
        quality: int | None = None,
        tolerance: float | None = None,
        layout: Layout = "tiles",
        xyz: XyzText | None = None,
        overwrite: bool = False,
        record: bool = False,
        progress: Progress | None = None,
    ) -> Distances:
        """Makes a GeoTIFF file of one band of 32-bit fractions on the pixels of this raster: how far the middle of each lies
        from that of the nearest cell of a band that has a value, exactly. Returns it opened. Distances are in the units of
        the coordinate system, and in metres where those are degrees, each row by its own latitude. A raster too large for
        memory is worked on through a scratch file beside the result, of 4 bytes for each pixel, which is removed afterwards.

            to_water = geotiffy.open("classes.tif").distance("to-water.tif", to_values=[5, 6]).raster

        to_values: measure only to cells of these values, after the scale and offset the file names. Cells without data, or
            hidden by a mask, are never measured to.
        within: pixels farther than this from all such cells hold NaN.
        compression, quality, tolerance, layout, xyz, overwrite, record: see `Changes`.
        """
        values = [] if to_values is None else [float(value) for value in to_values]
        reach = None if within is None else float(within)
        stored = storing(compression, quality, tolerance, layout, overwrite, record, xyz)
        file = to_path(path)
        measured = _engine.distance_to_cells(self._engine, file, self._one(band), values, reach, stored, progress)
        return Distances(open(file), measured)

    def convert_heights(
        self,
        path: Path,
        to: str | int | HeightModel,
        *,
        from_: str | int | HeightModel | None = None,
        band: int = 1,
        download: bool = False,
        compression: Compression = "deflate",
        quality: int | None = None,
        tolerance: float | None = None,
        layout: Layout = "tiles",
        xyz: XyzText | None = None,
        overwrite: bool = False,
        record: bool = False,
        progress: Progress | None = None,
    ) -> RasterHeights:
        """Makes a file of one band whose heights count from something else, such as from the sea rather than from the
        ellipsoid. The pixels stay where they are, and the heights in their unit. The file says what its heights count from.

            made = surface.convert_heights("above-the-sea.tif", "EGM2008", from_="ellipsoid")

        to, from_: "ellipsoid", a model such as "EGM2008" or "GEOID18", or the EPSG code of heights such as 5703. Without
            `from_`, what the file says that its heights count from. `geotiffy.height_models` lists the models for a place.
        download: get a model that is not on this computer yet from the server of the PROJ project, and keep it. EGM2008 and
            EGM96 are in the package.
        compression, quality, tolerance, layout, xyz, overwrite, record: see `Changes`.
        """
        stored = storing(compression, quality, tolerance, layout, overwrite, record, xyz)
        file = to_path(path)
        before = None if from_ is None else to_heights(from_)
        made = _engine.convert_raster_heights(
            self._engine, file, to_heights(to), before, self._one(band), bool(download), stored, progress
        )
        return RasterHeights(open(file), *made)

    def sieve(
        self, path: Path, smallest: int, *, corners: bool = False, band: int = 1, **options: Unpack[Changes]
    ) -> None:
        """Makes a new file without small patches of equal values. Each gets the value of the largest patch beside it.

        smallest: patches with fewer pixels than this go.
        corners: pixels that share only a corner belong to one patch too.
        options: see `Changes`.
        """
        request, progress = wanted("sieve", options)
        size = to_count(smallest)
        tell(_engine.sieve(self._engine, to_path(path), size, bool(corners), self._one(band), request, progress))

    def terrain(
        self,
        what: Terrain,
        path: Path,
        *,
        percent: bool = False,
        direction: float | None = None,
        several_sides: bool = False,
        height: float | None = None,
        exaggeration: float | None = None,
        over: float | None = None,
        band: int = 1,
        **options: Unpack[Changes],
    ) -> None:
        """Makes a new file with the shape of the ground, from the heights in a band.

        what: "slope", how steep it is in degrees, or in `percent`; "aspect", the direction in which it falls, in degrees
            clockwise from the top of the map; "hillshade", light and shadow from 1 to 255; "ruggedness", how much the heights
            around a pixel differ from its own (Riley, 1999); "roughness", the highest of the nine heights less the lowest; or
            "position", how much higher a pixel lies than the mean of those around it; "profile-curvature", how the ground
            bends along the way it falls; "plan-curvature", how the contour lines bend; or "mean-curvature", how it bends in
            every direction on the mean. Curvatures are in 1/m, above 0 where the ground is convex and below 0 where it is
            concave.
        over: in metres, for all but "ruggedness", "roughness" and "position". A surface is fitted to the heights this far on
            each side of a pixel, at most 100 pixels, so that bumps smaller than that count for little. Without it, a pixel
            and the eight around it count.
        direction, height, exaggeration: for "hillshade". Where the light comes from (315 degrees, the top left), how high it
            stands above the horizon (45 degrees), and how many times higher the ground is made (1).
        several_sides: for "hillshade", in place of `direction`. Light from the southwest round to the north at once, each
            direction as strong as a slope faces it, as GDAL's multidirectional shading.
        options: see `Changes`.
        """
        if percent and what != "slope":
            raise ValueError('percent belongs to "slope"')
        if what != "hillshade" and ((direction, height, exaggeration) != (None, None, None) or several_sides):
            raise ValueError('direction, several_sides, height and exaggeration belong to "hillshade"')
        if several_sides and direction is not None:
            raise ValueError("light from several_sides has no direction")
        light = (
            315.0 if direction is None else float(direction),
            45.0 if height is None else float(height),
            1.0 if exaggeration is None else float(exaggeration),
            bool(several_sides),
        )
        request, progress = wanted("terrain", options)
        result = to_path(path)
        distance = to_over(what, over)
        tell(_engine.terrain(self._engine, what, result, percent, light, distance, self._one(band), request, progress))

    def around(self, what: Statistic, path: Path, *, within: float, band: int = 1, **options: Unpack[Changes]) -> None:
        """Makes a new file with a statistic of the values in a band within a distance of each pixel.

        what: "mean"; "median"; "lowest"; "highest"; "range", the highest less the lowest; "spread", the standard deviation;
            or "most-common", the value that most pixels have, the lowest of those that tie. Classes take only
            "most-common", which is for whole numbers.
        within: in metres on the ground. The pixels whose middles lie as far from that of a pixel count, up to 100 pixels on
            each side; those without data, and beyond the edge, do not. A pixel without data stays without.
        options: see `Changes`.
        """
        request, progress = wanted("around", options)
        distance = to_within(within)
        tell(_engine.around(self._engine, what, to_path(path), distance, self._one(band), request, progress))

    def not_ground(
        self,
        path: Path,
        *,
        window: float = 18.0,
        slope: float = 15.0,
        threshold: float = 0.5,
        scalar: float = 1.25,
        cell: float = 1.0,
        kinds: bool = False,
        band: int = 1,
        **options: Unpack[Changes],
    ) -> None:
        """Makes a new file that marks with 1 what stands above the ground, such as buildings and trees, and what lies below it,
        on the pixels of the band, after Pingel's simple morphological filter (SMRF). Other pixels have no data. Correct the mask
        where it is wrong, then `bare_ground` takes off what it marks.

        window: half the width of the widest building or tree, in metres, as PDAL's `filters.smrf` takes it. What is wider, such
            as a large hall, is taken for ground.
        slope: the steepest that the ground rises, in percent.
        threshold: how far a pixel may lie above or below the ground and still be ground, in metres, on level ground.
        scalar: so many times the slope of the ground is added to that.
        cell: the ground is worked out on cells of this many metres, from the lowest pixel in each.
        kinds: tells buildings, whose roofs are smooth, from trees: 1 for trees and all else that stands, and 2 for buildings.
            What lies below the ground is not marked then.
        options: see `Changes`. The coordinate system and the pixels are those of the file, and the numbers whole of 8 bits.
        """
        request, progress = wanted("not_ground", options)
        settings = (
            to_amount(window, "window"),
            to_amount(slope, "slope"),
            to_amount(threshold, "threshold"),
            to_amount(scalar, "scalar"),
            to_amount(cell, "cell"),
        )
        tell(
            _engine.not_ground(self._engine, to_path(path), *settings, bool(kinds), self._one(band), request, progress)
        )

    def soft_ground(
        self,
        path: Path,
        *,
        green: float = 0.05,
        overwrite: bool = False,
        progress: Progress | None = None,
    ) -> None:
        """Makes a new GeoTIFF file that marks soft ground, such as lawns, in a picture in colour: 1 where it is green, 0 where it
        is not, and no data where the picture shows nothing, on cells of about 25 cm. The crown of a tree is green too, and dry
        grass and bare soil are not: correct the file where it is wrong, then give it to `Raster.ponds` as `soft`.

        green: how green soft ground is at least, from the index ExG: paving lies near 0, and grass from about 0.1 on.
        """
        _engine.soft_ground(self._engine, to_path(path), float(green), bool(overwrite), progress)

    def bare_ground(
        self,
        path: Path,
        *,
        not_ground: Raster | Path | None = None,
        window: float = 18.0,
        slope: float = 15.0,
        threshold: float = 0.5,
        scalar: float = 1.25,
        cell: float = 1.0,
        fill: bool = True,
        smoothing: int | None = None,
        keep_buildings: bool = False,
        band: int = 1,
        overwrite: bool = False,
        record: bool = False,
        progress: Progress | None = None,
    ) -> TakenOff:
        """Writes the surface to a new file without what stands on it, such as buildings and trees.

            surface = geotiffy.open("dsm.tif")
            surface.bare_ground("ground.tif")

        not_ground: a raster that marks what stands on the ground, such as a corrected one of `Raster.not_ground`: the pixels
            where its first band has data other than 0. Without it, that is found, and `window`, `slope`, `threshold`,
            `scalar` and `cell` are those of `Raster.not_ground`.
        fill: gives the pixels the heights of the ground around, `smoothing` them within so many pixels if it is given. What is
            farther than 1000 pixels from the ground has no data then. Without `fill`, all of them have none.
        keep_buildings: leaves buildings as they are, for following water, which runs around them. In the raster given as
            `not_ground`, they are where it holds 2, as `Raster.not_ground` writes with `kinds`. What lies below the ground
            stays too when they are found.
        """
        if smoothing is not None and not fill:
            raise ValueError("smoothing is for what is filled, and nothing is")
        settings = (
            to_amount(window, "window"),
            to_amount(slope, "slope"),
            to_amount(threshold, "threshold"),
            to_amount(scalar, "scalar"),
            to_amount(cell, "cell"),
        )
        pixels, empty, kept = _engine.bare_ground(
            self._engine,
            to_path(path),
            None if not_ground is None else to_source(not_ground),
            settings,
            bool(fill),
            None if smoothing is None else to_count(smoothing),
            bool(keep_buildings),
            self._one(band),
            bool(overwrite),
            bool(record),
            progress,
        )
        return TakenOff(pixels, empty, kept)

    def colours(self, path: Path, style: Style | None = None, **options: Unpack[Changes]) -> None:
        """Makes a new file that holds it as it looks on the map, in red, green and blue, with every pixel that it has.

        style: as for `picture`.
        options: see `Changes`.
        """
        request, progress = wanted("colours", options)
        tell(_engine.colours(self._engine, to_path(path), to_look(style), request, progress))

    def contours(
        self,
        path: Path,
        interval: float | None = None,
        *,
        base: float = 0.0,
        at: Iterable[float] | None = None,
        band: int = 1,
        index_every: int | None = None,
        shortest_ring: float | None = None,
        **options: Unpack[Place],
    ) -> Contours:
        """Draws lines of equal height into a new file: GeoJSON (.geojson), a Shapefile (.shp), a GeoPackage
        (.gpkg) or a drawing (.dxf).

        interval: the height from one line to the next.
        base: a height that has a line, from which the others are counted.
        at: lines at these heights alone, in place of an interval.
        index_every: every so many lines is an index line, counted from `base` or from the lowest of `at`: on the layer INDEX
            of a drawing, and with 1 in the column "index" of the other files, which the others have 0 in.
        shortest_ring: lines that end where they begin and are shorter than this, in metres on the ground, are left out.
        options: see `Place`. A larger `pixel_size` gives smoother and fewer lines.
        """
        if (interval is None) == (at is None):
            raise ValueError("give either an interval or the heights of the lines")
        request, progress = wanted("contours", options)
        step = None if interval is None else float(interval)
        heights = [float(it) for it in at or ()]
        number = self._one(band)
        every = None if index_every is None else to_count(index_every)
        shortest = None if shortest_ring is None else to_amount(shortest_ring, "shortest_ring")
        arguments = (step, float(base), heights, every, shortest, request, progress)
        drawn = _engine.contours(self._engine, to_path(path), number, *arguments)
        if drawn["has_lost_degrees"]:
            message = (
                "the drawing is in degrees, which nothing in a DXF file says: crs= chooses another coordinate system"
            )
            warnings.warn(message, UserWarning, stacklevel=2)
        tell(drawn["note"])
        return Contours(drawn["lines"], drawn["lowest"], drawn["highest"], drawn["left_out"])

    def polygons(
        self,
        path: Path,
        *,
        corners: bool = False,
        smallest: int = 1,
        most: int = 1_000_000,
        band: int = 1,
        **options: Unpack[Place],
    ) -> Polygonized:
        """Draws a polygon around each group of pixels of one value that touch, with that value in the column `DN`, into a new
        file: GeoJSON (.geojson), a Shapefile (.shp) or a GeoPackage (.gpkg). Only whole numbers form polygons, and pixels
        without data form none.

        corners: pixels that share only a corner belong to one polygon too.
        smallest: polygons of fewer pixels are left out.
        most: more polygons than this are refused before any is drawn, since a noisy raster makes millions.
        options: see `Place`. New pixels take the value of the nearest old one unless `resampling` says otherwise.
        """
        request, progress = wanted("polygons", options)
        made = _engine.polygons(
            self._engine,
            to_path(path),
            self._one(band),
            bool(corners),
            to_count(smallest),
            to_count(most),
            request,
            progress,
        )
        tell(made["note"])
        return Polygonized(made["polygons"], made["left_out"])

    def find_shift(
        self,
        other: Raster | Path,
        *,
        farthest: float | None = None,
        band: int = 1,
        other_band: int = 1,
        progress: Progress | None = None,
    ) -> Shift:
        """What this surface is to be moved by to lie on another of the same ground, such as an earlier survey, found from
        their slopes. The other is brought onto the pixels of this one.

            shift = geotiffy.open("june.tif").find_shift("may.tif")
            print(shift.east, shift.north, shift.unit)

        farthest: the largest shift to look for, in the unit of the coordinate system. Without it, a 32nd of the shorter side
            of the overlap, and at most 64 pixels.
        """
        reach = None if farthest is None else float(farthest)
        number, its_band = self._one(band), to_count(other_band)
        found = _engine.find_shift(self._engine, to_source(other), number, its_band, reach, progress)
        return Shift(**found)

    def line_up(
        self,
        other: Raster | Path,
        path: Path,
        *,
        unchanged: Polygons | None = None,
        farthest: float | None = None,
        band: int = 1,
        other_band: int = 1,
        compression: Compression = "deflate",
        quality: int | None = None,
        tolerance: float | None = None,
        layout: Layout = "tiles",
        xyz: XyzText | None = None,
        overwrite: bool = False,
        record: bool = False,
        progress: Progress | None = None,
    ) -> LinedUp:
        """Writes a copy of a band of this surface that lies on another of the same ground, such as an earlier survey: its
        pixels as they are, moved by what `find_shift` finds.

            june = geotiffy.open("june.tif")
            lined_up = june.line_up("may.tif", "june-lined-up.tif", unchanged="roads.geojson")

        unchanged: polygons of ground that did not change, such as roads and roofs: a file, or a vector that
            `geotiffy.open_vector` read from one. The heights of the copy are moved by how much higher or lower they lie there,
            the median.
        compression, quality, tolerance, layout, xyz, overwrite, record: see `Changes`.
        """
        reach = None if farthest is None else float(farthest)
        polygons = None if unchanged is None else to_polygons(unchanged)
        stored = storing(compression, quality, tolerance, layout, overwrite, record, xyz)
        number, its_band = self._one(band), to_count(other_band)
        made = _engine.line_up(
            self._engine, to_source(other), to_path(path), number, its_band, reach, polygons, stored, progress
        )
        return LinedUp(Shift(**made["shift"]), made["higher_by"], made["unchanged_pixels"])

    def cut_and_fill(
        self,
        before: Raster | Path,
        *,
        ignore_below: float = 0.0,
        band: int = 1,
        before_band: int = 1,
        polygons: Polygons | None = None,
        name: str | None = None,
        report: Path | None = None,
        units: ReportUnits | None = None,
        overwrite: bool = False,
        progress: Progress | None = None,
    ) -> CutAndFill:
        """How much this surface, a later survey, lost and gained against an earlier one of the same ground, which is brought
        onto its pixels.

            june = geotiffy.open("june.tif")
            found = june.cut_and_fill("may.tif", ignore_below=0.05)
            print(found.cut, found.fill, found.net)

        ignore_below: changes of the height by less than this are left out, in the unit of the heights of this surface.
        polygons: a file of them, such as the parts of a site: `within` then holds the change inside each. `name` is the
            column that names them. Without it they are called by the number of their feature.
        report: an HTML file to write a report into, one file that loads nothing from elsewhere: cut, fill and net, also
            inside each polygon, whether the surveys look shifted, and a picture of the change. `overwrite` replaces it if
            it exists.
        units: what the report shows sizes in: "metric", or "us" for feet, acres, cubic yards and tons of 2000 pounds. Without it,
            metric, with heights in the unit of the file. What is returned stays the same.

        Surveys that are shifted show slopes as cut and fill that is not there: `find_shift` says whether they are.
        """
        if name is not None and polygons is None:
            raise ValueError("name is for a column of the polygons, and there are none")
        place = None if polygons is None else (*to_polygons(polygons), name)
        found, within = _engine.cut_and_fill(
            self._engine,
            to_source(before),
            self._one(band),
            to_count(before_band),
            float(ignore_below),
            place,
            _report(report, overwrite, units),
            progress,
        )
        return CutAndFill(**found, within=tuple(CutAndFill(**change, name=its) for its, change in within))

    def change_areas(
        self,
        before: Raster | Path,
        path: Path,
        *,
        ignore_below: float = 0.0,
        smallest: int = 1,
        most: int = 1_000_000,
        band: int = 1,
        before_band: int = 1,
        overwrite: bool = False,
        progress: Progress | None = None,
    ) -> ChangedAreas:
        """Writes a polygon around each patch of cut and each patch of fill, numbered by volume, into GeoJSON, a Shapefile or a
        GeoPackage, with the columns `number`, `change` ("cut" or "fill"), `area`, `volume` and `largest`. Also sums up the change
        as `cut_and_fill` does.

            areas = june.change_areas("may.tif", "changes.gpkg", ignore_below=0.05, smallest=10)
            for area in areas.areas[:3]:
                print(area.number, area.change, area.volume)

        smallest: areas of fewer pixels are not numbered, and `left_out` says how many there are.
        most: more areas than this are an error, before any is drawn.
        """
        number, its_band = self._one(band), to_count(before_band)
        made = _engine.change_areas(
            self._engine,
            to_source(before),
            to_path(path),
            number,
            its_band,
            float(ignore_below),
            to_count(smallest),
            to_count(most),
            overwrite,
            progress,
        )
        areas = [ChangedArea(**{**area, "bounds": Bounds(*area["bounds"])}) for area in made["areas"]]
        return ChangedAreas(
            CutAndFill(**made["totals"]), areas, made["left_out"], made["left_out_cut"], made["left_out_fill"]
        )

    def edit(self) -> Editing:
        """Starts to change its pixels, or what it says about itself. Nothing is written into the file until the edits are saved.

            with dsm.edit() as edit:
                edit.set(312.5, polygons="lake.geojson")
                edit.fill(polygons="cars.geojson", smooth=5)
                edit.save()

        This raster shows the file, and so none of the edits before they are saved. `Editing.view` gives one that does.
        """
        self._check_is_file("edited")
        return Editing(self)

    def build_overviews(self, *, overwrite: bool = False, progress: Progress | None = None) -> None:
        """Keeps smaller copies beside the file, with `.ovr` added to its name, so that programs show it quickly at every size.
        The file itself is not changed.

        overwrite: whether those that are beside it already may be replaced.
        """
        self._check_is_file("given overviews")
        _engine.build_overviews(self._engine, overwrite, progress)
        self._look()

    def stats(self, band: int = 1, *, raw: bool = False, progress: Progress | None = None) -> Stats:
        """Reads a whole band, part by part, and sums up its values. Pixels without data do not count.

        raw: the numbers as the file holds them, without the scale and offset of the band.
        """
        return Stats(**_engine.stats(self._engine, self._one(band), raw, progress))

    def histogram(
        self,
        steps: int = 256,
        band: int = 1,
        *,
        range: tuple[float, float] | None = None,
        raw: bool = False,
        progress: Progress | None = None,
    ) -> Histogram | None:
        """Counts the pixels in equal steps. `None` when there is no data.

        steps: at most 65,536.
        range: the lowest and the highest value to count. Without it, those of the band, which takes reading it twice.
        raw: as for `stats`.
        """
        ends = None if range is None else to_range(range)
        found = _engine.histogram(self._engine, self._one(band), to_count(steps), ends, raw, progress)
        if found is None:
            return None
        edges, pixels = found
        return Histogram(np.array(edges, np.float64), np.array(pixels, np.uint64))

    def count_values(self, band: int = 1, *, raw: bool = False, progress: Progress | None = None) -> ValueCounts:
        """Counts the pixels of each value, and the ground that they cover. At most 100,000 different values.

        raw: as for `stats`.
        """
        return ValueCounts(**arrays(_engine.count_values(self._engine, self._one(band), raw, progress)))

    def profile(self, line: Iterable[tuple[float, float]], crs: AnyCrs | None = None, *, band: int = 1) -> Profile:
        """The values along a line.

            along = dsm.profile([(500000, 4980000), (501000, 4981000)])
            plt.plot(along.distances, along.values)

        line: its corners, each with its x and y, in the coordinates of the file or in those of `crs`.
        """
        corners = to_corners(line, 2)
        return Profile(**arrays(_engine.profile(self._engine, corners, definition(crs), self._one(band))))

    def sample(
        self,
        points: Vector | Path | Iterable[Sequence[float]],
        crs: AnyCrs | None = None,
        *,
        band: int = 1,
        report: Path | None = None,
        units: ReportUnits | None = None,
        allowed: float | None = None,
        overwrite: bool = False,
        progress: Progress | None = None,
    ) -> Sample:
        """The values at points, and with heights in the points, how far the surface lies from them: to check a surface
        against points that were surveyed on the ground.

            survey = geotiffy.open_points("survey.csv", crs=32631)
            check = dsm.sample(survey)
            print(check.summary.rmse, [hint.text for hint in check.hints])

        points: a file of points or a table, as `open_points` or `open_vector` opens it, the path of one, or places, each
            as (x, y) or (x, y, height).
        crs: that of the points, when their file names none, or of the places. Without it they are taken to be in that of
            the raster.
        report: an HTML file to write a report of the check into, one file that loads nothing from elsewhere: the numbers,
            the hints, a picture of the surface with the points in the colours of their differences, and a table of the
            points, the furthest first. `overwrite` replaces it if it exists.
        units: what the report shows sizes in: "metric", or "us" for feet, acres, cubic yards and tons of 2000 pounds. Without it,
            metric, with heights in the unit of the file. What is returned stays the same.
        allowed: the largest RMSE allowed, in the unit of the raster. The report says whether it is met.

        Hints say what may explain the differences: a shift, a shift by the height of the geoid, feet against metres,
        points that mostly lie beside the raster, or a tilt."""
        from ._vector import Vector

        found: dict[str, Any]
        one = self._one(band)
        written = _report(report, overwrite, units)
        if allowed is not None and written is None:
            raise ValueError("allowed is for the report, and there is none")
        most = None if allowed is None else float(allowed)
        if isinstance(points, Vector):
            assumed = crs if crs is not None else points._assumed
            found = _engine.sample(
                self._engine,
                one,
                file=points.path,
                table=points._table(),
                layer=points.layer,
                crs=definition(assumed),
                report=written,
                allowed=most,
                progress=progress,
            )
        elif isinstance(points, (str, os.PathLike)):
            found = _engine.sample(
                self._engine,
                one,
                file=to_path(points),
                crs=definition(crs),
                report=written,
                allowed=most,
                progress=progress,
            )
        else:
            places = [to_point(point) for point in points]
            found = _engine.sample(
                self._engine,
                one,
                places=places,
                crs=definition(crs),
                report=written,
                allowed=most,
                progress=progress,
            )
        names = found.pop("names")
        summary = found.pop("summary")
        hints = [Hint(**hint) for hint in found.pop("hints")]
        return Sample(
            names=names,
            summary=None if summary is None else SampleSummary(**summary),
            hints=hints,
            **arrays(found),
        )

    def clearance(
        self,
        lines: Vector | Path,
        layer: str | None = None,
        *,
        heights_from: str | None = None,
        download: bool = False,
        crs: AnyCrs | None = None,
        band: int = 1,
        progress: Progress | None = None,
    ) -> Clearance:
        """How far the routes of a drone mission, or other lines with heights, are above this surface at their lowest, measured
        along all of each line, since the ground can rise between two waypoints.

            for route in dsm.clearance("flight.kmz").routes:
                print(route.name, route.clearance, route.place)

        lines: the path of a mission (.kmz) or of a file of lines, or what `open_vector` opened.
        layer: that of a file that holds several. Without it, the routes of a mission.
        heights_from: what the heights of this surface count from, when its file does not say it: "ellipsoid", a model such as
            "EGM2008", or the EPSG code of heights such as "5703".
        download: gets a model that is needed and not on this computer, and keeps it.
        crs: that of the lines, when their file names none.

        It checks the plan, not the flight: a drone may cut its turns, and drifts."""
        from ._vector import Vector

        if isinstance(lines, Vector):
            path, layer = lines.path, layer if layer is not None else lines.layer
            crs = crs if crs is not None else lines._assumed
        else:
            path = to_path(lines)
        found = _engine.clearance(
            self._engine, self._one(band), path, layer, definition(crs), heights_from, download, progress
        )
        routes = [RouteClearance(**route) for route in found.pop("routes")]
        return Clearance(routes=routes, **found)

    def line_of_sight(
        self,
        line: Iterable[tuple[float, float]],
        crs: AnyCrs | None = None,
        *,
        eye_height: float = 1.6,
        target_height: float = 0.0,
        band: int = 1,
    ) -> LineOfSight:
        """The line from an eye above the first corner of a line to the top of what stands above its last, and where the
        ground hides one from the other, as `viewshed` sees it.

            sight = ground.line_of_sight([(500000, 4980000), (501000, 4981000)], eye_height=2)
            print(sight.seen, sight.hidden)
            plt.plot(sight.profile.distances, sight.profile.values, sight.profile.distances, sight.line)

        line: its corners, each with its x and y, in the coordinates of the file or in those of `crs`.
        eye_height: how high the eye is above the ground at the first corner, and `target_height` how high what it looks at
            stands above the ground at the last, both in the unit of the heights.
        """
        corners = to_corners(line, 2)
        found = _engine.line_of_sight(
            self._engine, corners, definition(crs), self._one(band), float(eye_height), float(target_height)
        )
        profile = Profile(**arrays(found.pop("profile")))
        line_heights = np.array(found.pop("line"), np.float64)
        return LineOfSight(**found, profile=profile, line=line_heights)

    def zones(
        self,
        polygons: Polygons | None = None,
        *,
        name: str | None = None,
        zones: Raster | Path | None = None,
        zones_band: int | None = None,
        band: int = 1,
        values: bool = False,
        progress: Progress | None = None,
    ) -> list[Zone]:
        """Sums up the values inside each of several zones.

            for zone in dsm.zones("fields.geojson", name="field"):
                print(zone.name, zone.mean, zone.area)

        polygons: a file with polygons, or a vector that `geotiffy.open_vector` read from one: GeoJSON, a Shapefile, a
            GeoPackage, KML or KMZ. Each of its polygons is a zone, and a pixel belongs to it when its middle lies inside.
            `name` is the column that names them. Without it they are called by the number of their feature: "1", "2" and so
            on. Points and lines beside them are left out, with a warning, `geotiffy.LeftOutFeatures`.
        zones: or a raster in which the pixels of a zone have the same value, in `zones_band`, which is the first without it.
        values: also how much of each zone each value covers, in its `values`, for a band of whole numbers such as classes.
        """
        if (polygons is None) == (zones is None):
            raise ValueError("give either a file with polygons or a raster whose values are the zones")
        if name is not None and polygons is None:
            raise ValueError("a name is a column of the file with polygons")
        if zones_band is not None and zones is None:
            raise ValueError("zones_band is a band of the raster whose values are the zones, and there is none")
        outlines = None if polygons is None else to_polygons(polygons)
        other = None if zones is None else to_source(zones)
        number = self._one(band)
        its_band = 1 if zones_band is None else to_count(zones_band)
        found = _engine.zones(self._engine, number, outlines, name, other, its_band, values, progress)
        return [Zone(**{**zone, "values": _value_areas(zone["values"])}) for zone in found]

    def volume(
        self,
        level: float | None = None,
        *,
        base: Base | None = None,
        against: Raster | Path | None = None,
        against_band: int | None = None,
        outline: Iterable[tuple[float, float]] | None = None,
        outline_crs: AnyCrs | None = None,
        band: int = 1,
        density: float | None = None,
        report: Path | None = None,
        units: ReportUnits | None = None,
        overwrite: bool = False,
        progress: Progress | None = None,
    ) -> Volume:
        """How much lies above a base and how much is missing below it, in cubic metres. The base is one of:

        level: the same height everywhere, in the unit of the surface.
        base: from the heights along the outline. "plane" is the tilted plane that comes closest to them, "lowest" the lowest of
            them, and "mean" their mean.
        against: another surface, such as the ground or an earlier survey. `against_band` is its band, the first without it.

        outline: the corners of the part to measure, each with its x and y, in the coordinates of the file or in those of
            `outline_crs`. Without it, everything.
        density: in tonnes for each cubic metre, to give the tonnes too. The surface must be in metres.
        report: an HTML file to write a report of the pile into, as `volumes` does. `overwrite` replaces it if it exists.
        units: what the report shows sizes in: "metric", or "us" for feet, acres, cubic yards and tons of 2000 pounds. Without it,
            metric, with heights in the unit of the file. What is returned stays the same.
        """
        if outline is None and base is not None:
            raise ValueError("this base follows from the heights along an outline, and there is none")
        if outline is None and outline_crs is not None:
            raise ValueError("outline_crs is the coordinate system of an outline, and there is none")
        place = None if outline is None else (to_corners(outline, 3), definition(outline_crs))
        compared = to_base(level, base, against, against_band)
        written = _report(report, overwrite, units)
        [found] = _engine.volumes(
            self._engine, self._one(band), compared, None, place, _density(density), written, progress
        )
        return Volume(**{**found, "name": None})

    def between(self, lower: float, upper: float, *, band: int = 1, progress: Progress | None = None) -> Between:
        """The area where the heights lie from `lower` to `upper`, as the window shows it with "Show only from ... to ...", with
        what lies above the lower height and what is missing below the upper one, in the whole file.

            ring = dsm.between(105, 110)
            print(ring.area, ring.above_lower, ring.below_upper)
        """
        found = _engine.between(self._engine, self._one(band), lower, upper, progress)
        return Between(**found)

    def water(
        self,
        at: tuple[float, float],
        crs: AnyCrs | None = None,
        *,
        level: float | None = None,
        least_depth: float = 0.1,
        band: int = 1,
        depths: Path | None = None,
        overwrite: bool = False,
        record: bool = False,
        progress: Progress | None = None,
    ) -> Water:
        """Fills the hollow that water from a place runs down to, until it would run out: how high it rises, where it spills
        over, and the area, the volume and the depth under it. It is the water a hollow holds, not a flood: no rain, no flow and
        no time.

            pond = ground.water((500200, 4980300))
            print(pond.spill_height, pond.outlet, pond.area, pond.volume)
            plt.plot(pond.curve.levels, pond.curve.volumes)

        at: the place, with its x and y, in the coordinates of the file or in those of `crs`. The places of the answer are in
            them too.
        level: the height of the water, in the unit of the heights. Without it, the height at which the hollow spills over. A
            level above that spreads over the spill to all the ground below it that the water reaches, as in a bathtub, where
            real water would run out at the spill.
        least_depth: hollows less deep than this, in the unit of the heights, are passed over: the water fills them and runs on.
            0 keeps every hollow.
        depths: a GeoTIFF file to write the depth of the water into, with no data where it is dry. `overwrite` replaces it if
            it exists, and `record` has it say how it was made, as for `Changes`.
        """
        x, y = at
        written = None if depths is None else (to_path(depths), bool(overwrite), bool(record))
        if depths is None and overwrite:
            raise ValueError("overwrite is for the file of depths, and there is none")
        if depths is None and record:
            raise ValueError("record is for the file of depths, and there is none")
        found = _engine.water(
            self._engine,
            (float(x), float(y)),
            definition(crs),
            self._one(band),
            None if level is None else float(level),
            float(least_depth),
            written,
            progress,
        )
        curve = WaterCurve(**arrays({name: found.pop(name) for name in ("levels", "areas", "volumes")}))
        return Water(**found, curve=curve)

    def ponds(
        self,
        path: Path | None = None,
        *,
        kinds: Raster | Path | None = None,
        as_is: bool = False,
        drains: Iterable[tuple[float, float]] = (),
        crs: AnyCrs | None = None,
        least_depth: float = 0.02,
        least_area: float = 0.25,
        rain: float | None = None,
        soaks: float = 0.0,
        picture: Raster | Path | None = None,
        soft: Raster | Path | None = None,
        window: float = 18.0,
        slope: float = 15.0,
        threshold: float = 0.5,
        scalar: float = 1.25,
        cell: float = 1.0,
        band: int = 1,
        checked: Path | None = None,
        checked_layer: str | None = None,
        report: Path | None = None,
        units: ReportUnits | None = None,
        overwrite: bool = False,
        progress: Progress | None = None,
    ) -> Ponds:
        """Finds every place where water stands after rain on the surface of a drone survey, as if every hollow were full. Trees
        are taken off first, and buildings stay, since water runs around them. It is a look at the shape of the ground: no
        drains but those given, and no time. With `rain`, that much falls in place of filling every hollow.

            surface = geotiffy.open("dsm.tif")
            found = surface.ponds("ponds.gpkg", drains=[(500200, 4980300)])
            for pond in found.ponds:
                print(pond.number, pond.place, pond.depth, pond.area, pond.held_by)

        path: a file to draw a polygon around each into: GeoJSON (.geojson), a Shapefile (.shp) or a GeoPackage (.gpkg). None is
            written when there is no pond.
        kinds: a raster that says what stands on the ground, such as a corrected one of `Raster.not_ground` with `kinds`: 2 for
            buildings, and 1 for trees and all else. Without it, that is found, and `window`, `slope`, `threshold`, `scalar` and
            `cell` are those of `Raster.not_ground`.
        as_is: the heights are those of the ground already, so nothing is taken off.
        drains: places where water leaves, in the coordinates of the file or in those of `crs`. Each counts for the lowest place
            within 30 cm.
        least_depth, least_area: smaller ones are only counted, in metres and square metres.
        rain: how much falls, in millimetres, all of it at once. Each pond says what stands in it then, and the file gets a
            polygon around each body of water in place of the full ponds.
        soaks: how much of the rain on soft ground soaks in, in percent. It is your own estimate, which depends on the soil and on
            how wet it is. Where the ground is soft is said by one of the next two.
        picture: a picture in colour, such as the orthophoto of the survey: soft ground is where it is green, as
            `Raster.soft_ground` finds it. Roofs are never soft.
        soft: a raster that has data other than 0 where the ground is soft, such as a corrected one of `Raster.soft_ground`.
        checked: a file of ponds that says what was seen on site, in its columns `state` ("confirmed" or "not there"),
            `measured` (a depth in the unit of the heights), `on_path` and `note`: each pond gets what the polygon at its place
            says, as `seen`, and the file of ponds and the report say it too. `checked_layer` is its layer, when it holds several.
        report: an HTML file to write the report into: a map of the ponds, a table for each group, the places for ice and what
            nobody has seen from above. Its map shows `picture` under the water, which needs no `rain` for that.
        units: what the report shows sizes in: "metric", or "us" for inches, square feet and gallons. Without it, metric.
        overwrite: replaces the file of ponds and the report if they exist.
        """
        if path is None and report is None and overwrite:
            raise ValueError("overwrite is for the file of ponds and the report, and there is neither")
        if report is None and units is not None:
            raise ValueError("units are those of the report, and there is none")
        if checked is None and checked_layer is not None:
            raise ValueError("checked_layer is the layer of checked, and there is none")
        if as_is and kinds is not None:
            raise ValueError("kinds says what stands on the ground, and as_is that nothing does")
        if picture is not None and soft is not None:
            raise ValueError("picture and soft both say where the ground is soft")
        if rain is None and (soaks or soft is not None or (picture is not None and report is None)):
            raise ValueError("soaks, picture and soft are for rain, and there is none")
        if soaks and picture is None and soft is None:
            raise ValueError("soaks needs to know where the ground is soft: give a picture, or soft")
        told = None
        if picture is not None:
            told = (to_source(picture), True)
        elif soft is not None:
            told = (to_source(soft), False)
        settings = (
            to_amount(window, "window"),
            to_amount(slope, "slope"),
            to_amount(threshold, "threshold"),
            to_amount(scalar, "scalar"),
            to_amount(cell, "cell"),
        )
        found = _engine.ponds(
            self._engine,
            self._one(band),
            None if kinds is None else to_source(kinds),
            None if as_is else settings,
            [(float(x), float(y)) for x, y in drains],
            definition(crs),
            (float(least_depth), float(least_area)),
            None if rain is None else (float(rain), float(soaks)),
            told,
            None if path is None else (to_path(path), bool(overwrite)),
            None if checked is None else (to_path(checked), checked_layer),
            None if report is None else (to_path(report), bool(overwrite), units),
            progress,
        )
        ponds = []
        for pond in found.pop("ponds"):
            after = pond.pop("after_rain")
            seen = pond.pop("seen")
            ponds.append(
                Pond(
                    **pond,
                    after_rain=None if after is None else PondAfterRain(**after),
                    seen=None if seen is None else PondSeen(**seen),
                )
            )
        fallen = found.pop("rain")
        return Ponds(ponds, **found, rain=None if fallen is None else Rain(**fallen))

    def viewshed(
        self,
        at: tuple[float, float],
        crs: AnyCrs | None = None,
        *,
        eye_height: float = 1.6,
        target_height: float = 0.0,
        as_far_as: float | None = None,
        band: int = 1,
        seen: Path | None = None,
        heights_needed: Path | None = None,
        overwrite: bool = False,
        record: bool = False,
        progress: Progress | None = None,
    ) -> Viewshed:
        """What can be seen from an eye above a place: for the ground around it, how high a thing standing there must be for
        the eye to see its top. It follows the curvature of the earth, and the air that bends light a little around it, when
        the file has a coordinate system. Ground without heights hides nothing.

            view = ground.viewshed((500200, 4980300), eye_height=10, as_far_as=2000, seen="seen.tif")
            print(view.seen_area, view.unseen_area)

        at: the place of the eye, with its x and y, in the coordinates of the file or in those of `crs`.
        eye_height: how high the eye is above the ground there, and `target_height` how high what it looks at stands above
            the ground, both in the unit of the heights. Ground counts as seen where a thing that high is seen.
        as_far_as: how far the eye looks, in metres on the ground, or in units of the file without a coordinate system. Without
            it, over the whole file.
        seen: a GeoTIFF file to write what is seen into: 1 where it is, 0 where it is not, and no data (255) beyond the
            distance and without heights.
        heights_needed: a GeoTIFF file to write how high a thing must be to be seen into, in the unit of the heights. Both
            cover the ground that the eye looks over. `overwrite` replaces them if they exist, and `record` has them say how
            they were made, as for `Changes`.
        """
        x, y = at
        if seen is None and heights_needed is None and overwrite:
            raise ValueError("overwrite is for the files of what is seen, and there are none")
        if seen is None and heights_needed is None and record:
            raise ValueError("record is for the files of what is seen, and there are none")
        files = [None if file is None else to_path(file) for file in (seen, heights_needed)]
        if None not in files and _engine.given_twice([file for file in files if file is not None]):
            raise ValueError("seen and heights_needed name the same file")
        found = _engine.viewshed(
            self._engine,
            (float(x), float(y)),
            definition(crs),
            self._one(band),
            float(eye_height),
            float(target_height),
            None if as_far_as is None else float(as_far_as),
            files[0],
            files[1],
            overwrite,
            bool(record),
            progress,
        )
        return Viewshed(**found)

    def flow(
        self,
        *,
        filled: Path | None = None,
        directions: Path | None = None,
        drained: Path | None = None,
        streams: Path | None = None,
        basins: Path | None = None,
        basin_outlines: Path | None = None,
        stream_area: float | None = None,
        most_streams: int | None = None,
        band: int = 1,
        overwrite: bool = False,
        record: bool = False,
        progress: Progress | None = None,
    ) -> Flow:
        """Where water runs over the whole layer, worked out at full detail tile by tile, so for a file of any size. The
        hollows are filled first, up to where each would spill over, and water then runs from each pixel to the neighbour the
        ground falls to most steeply, and over level ground towards lower ground and away from higher. It leaves the layer at
        its edge and where there are no heights.

            ground.flow(drained="drained.tif", directions="directions.tif")

        filled: a GeoTIFF file to write the heights with their hollows filled into.
        directions: a GeoTIFF file of bytes to write the direction of flow from each pixel into: 1 to the east, 2 to the
            south-east, 4 to the south, and so on clockwise to 128 to the north-east; 0 where water leaves the layer, and 255
            without data.
        drained: a GeoTIFF file to write the area that drains through each pixel into, its own included, in square metres on
            the ground, or in square units of the file without a coordinate system.
        streams: a GeoJSON, Shapefile or GeoPackage file to write the streams into, the pixels that drain at least
            `stream_area`: lines from one join to the next, from the centre of one pixel to the next, with `strahler`, their
            order (Strahler, 1957), `drains`, the area that drains through their last pixel, and `length`.
        basins: a GeoTIFF file of whole numbers to write the basin of each pixel into: the land that drains to one outlet
            that drains at least `stream_area`, numbered from 1; 0, which is no data, elsewhere.
        basin_outlines: a GeoJSON, Shapefile or GeoPackage file to write a polygon around each basin into, with its number
            as `DN`. At least one of the six files is needed, and `overwrite` replaces them if they exist. `record` has the
            rasters say how they were made, as for `Changes`.
        stream_area: the least area that streams drain, in hectares; at first that of about 1000 pixels.
        most_streams: more lines of streams are refused, 1 000 000 unless given.
        """
        given = (filled, directions, drained, streams, basins, basin_outlines)
        filled_to, directions_to, drained_to, streams_to, basins_to, outlines_to = (
            None if file is None else to_path(file) for file in given
        )
        files = (filled_to, directions_to, drained_to, streams_to, basins_to, outlines_to)
        named = [file for file in files if file is not None]
        if not named:
            raise ValueError("give at least one of filled, directions, drained, streams, basins and basin_outlines")
        if len(set(named)) < len(named):
            raise ValueError("the same file is given for two of the files")
        found = _engine.flow(
            self._engine, self._one(band), files, stream_area, most_streams, overwrite, bool(record), progress
        )
        return Flow(**found)

    def flow_field(self, *, band: int = 1, progress: Progress | None = None) -> FlowField:
        """Works out where water runs over the whole layer, as `flow` does, and keeps it to ask where water from a place runs,
        and what drains to one, as often as needed.

            field = ground.flow_field()
            way = field.downhill((500200, 4980300))
        """
        engine, found = _engine.flow_field(self._engine, self._one(band), progress)
        return FlowField(self, self._one(band), engine, Flow(**found))

    def volumes(
        self,
        polygons: Polygons,
        level: float | None = None,
        *,
        name: str | None = None,
        base: Base | None = None,
        against: Raster | Path | None = None,
        against_band: int | None = None,
        band: int = 1,
        density: float | None = None,
        report: Path | None = None,
        units: ReportUnits | None = None,
        overwrite: bool = False,
        progress: Progress | None = None,
    ) -> list[Volume]:
        """The same as `volume`, for each polygon of a file on its own, as `zones` takes them.

            piles = dsm.volumes("piles.geojson", base="plane", density=1.6, report="piles.html")
            print(sum(pile.above_tonnes for pile in piles))

        name: the column that names the polygons. Without it they are called by the number of their feature: "1", "2" and so
            on.
        density: in tonnes for each cubic metre, to give the tonnes too. The surface must be in metres.
        report: an HTML file to write a report of the piles into, one file that loads nothing from elsewhere: the volume of
            each pile above every base side by side (the plane, lowest and mean of its rim, and the base asked for), the tonnes
            with a density, and for each of the first 50 piles a picture and a section along its longest axis. `overwrite`
            replaces it if it exists.
        units: what the report shows sizes in: "metric", or "us" for feet, acres, cubic yards and tons of 2000 pounds. Without it,
            metric, with heights in the unit of the file. What is returned stays the same.
        """
        compared = to_base(level, base, against, against_band)
        place = (*to_polygons(polygons), name)
        written = _report(report, overwrite, units)
        found = _engine.volumes(
            self._engine, self._one(band), compared, place, None, _density(density), written, progress
        )
        return [Volume(**volume) for volume in found]

    def compare(self, other: Raster | Path, tolerance: float = 0.0, *, progress: Progress | None = None) -> Comparison:
        """Whether another file holds the same, and by how much its values differ from those of this one.

            found = geotiffy.open("old.tif").compare("new.tif", 0.02)
            if not found.same:
                print(found.bands[0].largest)

        Files on other grids are compared where they overlap. How the files store their values does not count.

        tolerance: how far values may lie apart and still be the same.
        """
        found = _engine.compare(self._engine, to_source(other), float(tolerance), progress)
        bands = [
            BandComparison(**{**band, "largest": band["largest"] and LargestDifference(**band["largest"])})
            for band in found["bands"]
        ]
        return Comparison(**{**found, "bands": bands})

    def validate(self, *, progress: Progress | None = None) -> Check:
        """Reads every block of the file, its overviews and its mask, and lists the damaged ones.

        With Deflate compression and in PNG files nearly any change is found, through checksums. Other kinds have none, so
        that a changed pixel can go unnoticed.
        """
        self._check_is_file("checked")
        blocks, damaged, damage = _engine.validate(self._engine, progress)
        return Check(blocks, damaged, [Damage(**{**it, "window": Window(*it["window"])}) for it in damage])

    def close(self) -> None:
        """Lets go of the file. What it says about itself can still be asked for."""
        self._engine.close()

    def __enter__(self) -> Raster:
        return self

    def __exit__(
        self, kind: type[BaseException] | None, error: BaseException | None, trace: TracebackType | None
    ) -> None:
        self.close()

    def __reduce__(self) -> tuple[Any, ...]:
        self._check_is_file("sent to another process")
        # Which opens the file itself.
        return (open, (self.path, self.layer))

    def __repr__(self) -> str:
        kinds = ", ".join(dict.fromkeys(band.kind for band in self.bands))
        edits = " with edits" if self._shows_edits else ""
        return f"<geotiffy.Raster {self.path!r}{edits}: {self.width} x {self.height}, {len(self.bands)} x {kinds}>"

    def _refresh(self) -> None:
        """After another file has taken the place of the old one. Nothing is to be done when it is closed."""
        with contextlib.suppress(_engine.Error):
            self._look()

    def _check_is_file(self, done: str) -> None:
        if self._shows_edits:
            raise _engine.Error(f"unsaved edits cannot be {done}: save them first, and use the file")
        if self.is_live:
            raise _engine.Error(
                f"a live raster has no file of its own to be {done}: write one with convert, and use it"
            )

    def _numbers(self, band: int | Iterable[int] | None) -> list[int]:
        if band is None:
            return list(range(1, len(self.bands) + 1))
        numbers = [operator.index(it) for it in ([band] if isinstance(band, (int, np.integer)) else band)]
        if not numbers:
            raise ValueError("no band is asked for")
        for number in numbers:
            if not 1 <= number <= len(self.bands):
                raise ValueError(f"there is no band {number}: the file has {len(self.bands)}, counted from 1")
        return numbers

    def _one(self, band: int) -> int:
        [number] = self._numbers(operator.index(band))
        return number

    def _some(self, bands: Iterable[int] | None) -> list[int]:
        return [] if bands is None else self._numbers(bands)

    def _dtype(self, number: int, raw: bool) -> np.dtype[Any]:
        band = self.bands[number - 1]
        if band.dtype is None:
            raise _engine.Error(f"its numbers, {band.kind}, cannot be read")
        if raw:
            return band.dtype
        is_exact = np.can_cast(band.dtype, np.float32) and (band.scale, band.offset) == (1.0, 0.0)
        return np.dtype(np.float32 if is_exact else np.float64)

    def _steps(self, number: int, part: Window) -> list[tuple[int, int]]:
        """The first row and the number of rows to read at a time. They end where blocks do, so that few are decoded twice."""
        block = self.bands[number - 1].block_size[1]
        rows = max(PIXELS_AT_ONCE // max(part.width, 1), 1)
        first = rows
        if rows >= block:
            rows -= rows % block
            first = rows - part.row % block
        starts = [0, *range(first, part.height, rows)]
        return [(start, end - start) for start, end in zip(starts, [*starts[1:], part.height], strict=True)]


def open(path: Path, layer: str | None = None) -> Raster:
    """Opens a GeoTIFF, PNG, JPEG, WebP, JPEG 2000, JPEG XL, ERDAS Imagine or ASCII grid file, whatever its name is,
    SRTM heights (.hgt), XYZ text whose points lie on a grid (.xyz), map tiles in an MBTiles file (.mbtiles), a raster of a
    GeoPackage, or a picture that a KML or KMZ lays on the ground. Reads its description, not its pixels.

    A folder of tiles that lie side by side, with the same pixels, bands and coordinate system, opens as one raster. Files in
    it that do not fit are left out, with a warning, `geotiffy.LeftOutTiles`: `raster.left_out` says why. It is only read:
    `raster.convert` makes one file of it to edit.

    layer: the name of the raster in a file that holds several, as `geotiffy.rasters` lists them. One that holds a single
        raster needs none. Such files are only read: `raster.convert` makes a GeoTIFF file of one to edit.
    """
    raster = Raster(path, layer)
    if raster.left_out:
        count = len(raster.left_out)
        first = raster.left_out[0]
        more = "" if count == 1 else f" (and {count - 1} more)"
        message = f"{os.path.basename(first.path)} is left out: {first.reason}{more}"
        warnings.warn(message, LeftOutTiles, stacklevel=2)
    return raster


@dataclass(frozen=True)
class FileRaster:
    """One of the rasters of a file, as `geotiffy.rasters` lists it."""

    name: str
    width: int | None
    """In pixels. `None`, as the height, when it cannot be opened: `geotiffy.open` says why."""
    height: int | None
    band_count: int
    crs: Crs | None


def rasters(path: Path) -> list[FileRaster]:
    """The rasters of a GeoPackage, or the pictures that a KML or KMZ lays on the ground, without reading their pixels,
    each with a name for `geotiffy.open` and `geotiffy.Layer`. Other files are one raster, and have none to name.

    for raster in geotiffy.rasters("site.gpkg"):
        print(raster.name, raster.width, raster.height)
    """
    told = _engine.raster_layers(to_path(path))
    return [
        FileRaster(
            name,
            None if size is None else size[0],
            None if size is None else size[1],
            bands,
            None if crs is None else Crs(*crs),
        )
        for name, size, bands, crs in told
    ]


def drawing(
    size: int | tuple[int, int],
    area: tuple[float, float, float, float] | None,
    crs: AnyCrs | None,
    style: Style | None,
    basemap: Basemap | str | None,
) -> tuple[int | tuple[int, int], Bounds | None, str | None, tuple[str | None, str | None], dict[str, Any] | None]:
    """What the engine needs to draw."""
    corners = None if area is None else to_bounds(area)
    return to_sides(size), corners, definition(crs), to_look(style), to_service(basemap)


def to_sides(size: int | tuple[int, int]) -> int | tuple[int, int]:
    sides = operator.index(size) if isinstance(size, (int, np.integer)) else to_size(size)
    if min(sides if isinstance(sides, tuple) else (sides,)) < 1:
        raise ValueError("a picture has at least one pixel")
    return sides


def to_over(terrain: str, over: float | None) -> float | None:
    """The distance over which a terrain is fitted, which some have not."""
    if over is None:
        return None
    if terrain in ("ruggedness", "roughness", "position"):
        raise ValueError('over is for all terrains but "ruggedness", "roughness" and "position"')
    return to_amount(over, "over", "a distance in metres")


def to_within(within: float) -> float:
    """The distance within which the pixels around one count."""
    return to_amount(within, "within", "a distance in metres")


def to_pixels(width: int, height: int, pixels: bytes) -> npt.NDArray[np.uint8]:
    """A copy, since bytes cannot be changed."""
    return np.frombuffer(pixels, np.uint8).reshape(height, width, 4).copy()


def to_source(source: Raster | Path) -> str | _engine.Raster:
    """The engine opens it again, so that no thread waits for another that has it."""
    if not isinstance(source, Raster):
        return to_path(source)
    return source._engine if source._shows_edits or source.is_live or source.layer is not None else source.path


def to_rows(rows: Rows) -> list[tuple[float | None, float | None, float | None]]:
    def number(value: float | None, none: float = math.nan) -> float | None:
        return None if value is None or value != value or value == none else float(value)

    if isinstance(rows, Mapping):
        if any(old is None or old != old for old in rows):
            raise ValueError("an old value is a number")
        return [(number(old), number(old), number(new)) for old, new in rows.items()]
    triples = [*rows]
    if any(not isinstance(row, (Sequence, np.ndarray)) or len(row) != 3 for row in triples):
        raise ValueError("a row has a lower limit, an upper limit and a new value")
    return [(number(low, -math.inf), number(high, math.inf), number(new)) for low, high, new in triples]


def to_base(
    level: float | None, base: Base | None, against: Raster | Path | None, against_band: int | None
) -> float | str | tuple[str | _engine.Raster, int]:
    if [level, base, against].count(None) != 2:
        raise ValueError("give one of level, base and against")
    if against is not None:
        return to_source(against), 1 if against_band is None else to_count(against_band)
    if against_band is not None:
        raise ValueError("against_band is a band of the surface to compare with, and there is none")
    return float(level) if level is not None else str(base)


def _report(report: Path | None, overwrite: bool, units: ReportUnits | None) -> tuple[str, bool, str | None] | None:
    if report is None and overwrite:
        raise ValueError("overwrite is for the file of the report, and there is none")
    if report is None and units is not None:
        raise ValueError("units are those of the report, and there is none")
    return None if report is None else (to_path(report), bool(overwrite), units)


def _density(density: float | None) -> float | None:
    return None if density is None else float(density)


def _value_areas(found: list[dict[str, Any]] | None) -> list[ZoneValue] | None:
    return None if found is None else [ZoneValue(**it) for it in found]
