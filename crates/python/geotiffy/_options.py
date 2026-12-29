from __future__ import annotations

from typing import TYPE_CHECKING, Any, Literal, TypeAlias, TypedDict

import numpy.typing as npt

from ._basics import Path, Polygons, Progress, to_bounds, to_count, to_kind, to_polygons, to_range
from ._crs import AnyCrs, definition

if TYPE_CHECKING:
    from ._raster import Raster

Compression: TypeAlias = Literal["none", "lzw", "deflate", "zstd", "jpeg", "webp", "webp-lossless", "lerc"]
Layout: TypeAlias = Literal["tiles", "strips", "cog"]
Resampling: TypeAlias = Literal["nearest", "bilinear", "cubic", "average", "most-common"]
Fit: TypeAlias = Literal["refuse", "cut-off", "stretch"]


class Place(TypedDict, total=False):
    """Where the pixels of a result lie.

    area: the west, south, east and north of the part to keep, in the coordinates of the file or of `area_crs`. Whole pixels
        are kept. In a file without a position, pixels have a side of 1 and y counts down from 0 at the top.
    polygons: a file with polygons, or a vector that `geotiffy.open_vector` read from one: GeoJSON, a Shapefile, a GeoPackage,
        KML or KMZ. Pixels whose middle lies outside its polygons hold no data. Points and lines beside them are left out,
        with a warning, `geotiffy.LeftOutFeatures`.
    crs: the coordinate system to convert to.
    pixel_size: the side of a pixel, in the units of the coordinate system of the result.
    resampling: how new pixels are found. Without it, "nearest" for classes and palettes, "average" when pixels become much
        larger, and "bilinear" otherwise.
    overwrite: whether an existing result may be replaced.
    progress: called with the part that is done, from 0 to 1. An error that it raises stops the work.
    """

    area: tuple[float, float, float, float] | None
    area_crs: AnyCrs | None
    polygons: Polygons | None
    crs: AnyCrs | None
    pixel_size: float | None
    resampling: Resampling | None
    overwrite: bool
    progress: Progress | None


class XyzText(TypedDict, total=False):
    """How XYZ text is written, which has a line for each pixel.

    separator: what stands between the numbers: a space unless told otherwise, a tab, "," or ";".
    header: whether the first line names the columns.
    missing: written for pixels without data. Without it, they have no line.
    """

    separator: Literal[" ", "\t", ",", ";"]
    header: bool
    missing: float | None


class Changes(Place, total=False):
    """What every tool that makes a raster takes, apart from the options of its own. See `Place` for the first ones.

    The ending of the result says the kind of file: a GeoTIFF (.tif), PNG, JPEG (.jpg), WebP, ERDAS Imagine (.img), ASCII grid
    (.asc), GeoPackage (.gpkg) or XYZ text (.xyz). What a kind cannot hold, such as fractions in a PNG, is an error.

    dtype: the kind of number to store. Fractions are rounded for whole numbers.
    fit: what happens to values that this kind cannot hold: "refuse" fails and says how many there are, "cut-off" stores the
        nearest one that fits, and "stretch" spreads `range`, or all values, over what it holds. The file then says how to get
        the old values back, and `Raster.read` does it.
    range: the lowest and the highest value to stretch.
    compression: "deflate" unless told otherwise. `quality`, from 1 to 100 and usually 90, is for "jpeg" and "webp", and
        `tolerance`, the most that a value may change, for "lerc". A .jpg file needs no compression to be named, and a .webp
        file loses nothing unless it is "webp".
    layout: "tiles", "strips", or "cog" for a cloud-optimized file.
    xyz: how XYZ text is written: see `XyzText`.
    like: a raster, or the path of one, whose pixels the result is to have: its coordinate system, the size of its pixels and
        where they lie. Where the sources do not reach, the result has no data. Not with `crs` or `pixel_size`.
    record: whether the file says how it was made: the tool, its settings in words, the date and the names of the files read,
        without their folders, each with its own record. `Raster.made_by` reads it.
    """

    like: Raster | Path | None
    dtype: npt.DTypeLike | None
    fit: Fit
    range: tuple[float, float] | None
    compression: Compression
    quality: int | None
    tolerance: float | None
    layout: Layout
    xyz: XyzText | None
    record: bool


class Grid(TypedDict, total=False):
    """Where the pixels of a raster made from points lie, and how it is stored, as for `Changes`.

    area: the west, south, east and north of the part to cover, in the coordinates of the result or of `area_crs`.
    polygons: as for `Place`. Pixels whose middle lies outside them have no value.
    crs: the coordinate system of the result, when it is not to be that of the layer.
    pixel_size: the side of a pixel, in the units of the coordinate system of the result.
    like: a raster, or the path of one, whose pixels the result is to have. Not with `crs` or `pixel_size`. With an area or
        polygons, pixels outside them have no value.
    compression, quality, tolerance, layout, xyz and record: as for `Changes`.
    overwrite and progress: as for `Place`.
    """

    area: tuple[float, float, float, float] | None
    area_crs: AnyCrs | None
    polygons: Polygons | None
    crs: AnyCrs | None
    pixel_size: float | None
    like: Raster | Path | None
    compression: Compression
    quality: int | None
    tolerance: float | None
    layout: Layout
    xyz: XyzText | None
    overwrite: bool
    record: bool
    progress: Progress | None


def storing(
    compression: str,
    quality: int | None,
    tolerance: float | None,
    layout: str,
    overwrite: bool,
    record: bool = False,
    xyz: XyzText | None = None,
) -> dict[str, Any]:
    """How to store pixels, as the engine takes it."""
    if quality is not None and compression not in ("jpeg", "webp"):
        raise ValueError('a quality belongs to the compression "jpeg" or "webp"')
    if (tolerance is None) == (compression == "lerc"):
        raise ValueError('a tolerance, the most that a value may change, belongs to the compression "lerc"')
    if quality is not None and not 1 <= quality <= 100:
        raise ValueError("the quality goes from 1 to 100")
    text = XyzText() if xyz is None else xyz
    for name in text:
        if name not in XyzText.__annotations__:
            raise ValueError(f'XYZ text has a separator, a header and a value for what is missing, and no "{name}"')
    missing = text.get("missing")
    return {
        "compression": compression,
        "quality": 90 if quality is None else int(quality),
        "tolerance": 0.0 if tolerance is None else float(tolerance),
        "layout": layout,
        "overwrite": bool(overwrite),
        "record": bool(record),
        "xyz": (
            text.get("separator", " "),
            bool(text.get("header", False)),
            None if missing is None else float(missing),
        ),
    }


def to_split(side: int | None, name: str | None) -> tuple[int, str | None] | None:
    """The side of the tiles that a result is cut into, and what their names begin with, as the engine takes them."""
    if side is None:
        if name is not None:
            raise ValueError("tile_name is what the names of tiles begin with, and split makes them")
        return None
    return to_count(side), None if name is None else str(name)


def wanted(
    tool: str, options: Changes | Place | Grid, bands: list[int] | None = None
) -> tuple[dict[str, Any], Progress | None]:
    """What the engine is to make, and the function that is told about the progress."""
    given: dict[str, Any] = dict(options)
    known = (
        Place
        if tool in ("contours", "polygons")
        else Grid
        if tool in ("interpolate", "heatmap", "line_density", "rasterize", "distance")
        else Changes
    ).__annotations__
    for name in given:
        if name not in known:
            raise TypeError(f"{tool}() got an unexpected keyword argument '{name}'")
    area, polygons, area_crs = given.get("area"), given.get("polygons"), given.get("area_crs")
    if area is not None and polygons is not None:
        raise ValueError("an area and polygons both say what to keep: give one of them")
    if area_crs is not None and area is None:
        raise ValueError("area_crs is the coordinate system of an area, and there is none")
    fit, values, size, dtype = (
        given.get("fit", "refuse"),
        given.get("range"),
        given.get("pixel_size"),
        given.get("dtype"),
    )
    if values is not None and fit != "stretch":
        raise ValueError('a range belongs to the fit "stretch"')
    like = given.get("like")
    if like is not None and (given.get("crs") is not None or size is not None):
        raise ValueError(
            "a result with the pixels of another raster has its coordinate system and pixel size, and no others"
        )
    request = {
        "area": None if area is None else to_bounds(area),
        "area_crs": definition(area_crs),
        "polygons": None if polygons is None else to_polygons(polygons),
        "crs": definition(given.get("crs")),
        "pixel_size": None if size is None else float(size),
        "like": None if like is None else grid_of(like),
        "resampling": given.get("resampling"),
        "bands": bands or [],
        "kind": None if dtype is None else to_kind(dtype),
        "fit": fit,
        "range": None if values is None else to_range(values),
        **storing(
            given.get("compression", "deflate"),
            given.get("quality"),
            given.get("tolerance"),
            given.get("layout", "tiles"),
            given.get("overwrite", False),
            given.get("record", False),
            given.get("xyz"),
        ),
    }
    return request, given.get("progress")


def grid_of(raster: Raster | Path) -> tuple[str | None, tuple[float, ...] | None, tuple[int, int], str]:
    """The coordinate system, geotransform, columns and rows, and file of a raster or of the file at a path."""
    from ._raster import Raster, open

    if not isinstance(raster, Raster):
        with open(raster) as opened:
            return grid_of(opened)
    return definition(raster.crs), raster.geotransform, (raster.width, raster.height), raster.path
