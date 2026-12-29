"""The tools that take several files."""

from __future__ import annotations

import operator
import os
from collections.abc import Iterable, Mapping
from typing import Literal, TypeAlias, Unpack

from . import _engine
from ._basics import Path, Progress, tell, to_corners, to_count, to_path, to_whole
from ._crs import AnyCrs, definition
from ._options import Changes, to_split, wanted
from ._raster import Raster, Statistic, Terrain, to_over, to_source, to_within
from ._results import Section, Sections, SectionVolumes, arrays

Index: TypeAlias = Literal["ndvi", "ndre", "ndwi", "savi", "evi", "vari", "exg", "gli"]
Part: TypeAlias = Literal["blue", "green", "red", "red_edge", "nir"]


def merge(
    sources: Iterable[Raster | Path],
    path: Path,
    *,
    bands: Iterable[int] | None = None,
    split: int | None = None,
    tile_name: str | None = None,
    **options: Unpack[Changes],
) -> None:
    """Makes one file of several. Each lies over those before it, which show through where it holds no data.

        geotiffy.merge(["west.tif", "east.tif"], "both.tif")

    The result has the coordinate system of the first file and the pixels of the one with the smallest, unless the options say
    otherwise. The files need the same number of bands and the same kind of number.

    bands: those to keep, counted from 1, in their new order.
    split, tile_name: make a folder of tiles instead of one file, as for `Raster.convert`.
    options: see `Changes`.
    """
    request, progress = wanted("merge", options, to_bands(bands))
    tell(_engine.join(to_sources(sources), False, to_path(path), request, to_split(split, tile_name), progress))


def stack(
    sources: Iterable[Raster | Path],
    path: Path,
    *,
    bands: Iterable[int] | None = None,
    split: int | None = None,
    tile_name: str | None = None,
    **options: Unpack[Changes],
) -> None:
    """Makes the bands of several files the bands of one, in the order of the files.

    bands: those to keep, counted from 1 through all files, in their new order.
    split, tile_name: make a folder of tiles instead of one file, as for `Raster.convert`.
    options: see `Changes`.
    """
    request, progress = wanted("stack", options, to_bands(bands))
    tell(_engine.join(to_sources(sources), True, to_path(path), request, to_split(split, tile_name), progress))


def sections(
    sources: Iterable[Raster | Path],
    line: Iterable[tuple[float, float]],
    every: float,
    width: float,
    crs: AnyCrs | None = None,
    *,
    band: int = 1,
    drawing: Path | None = None,
    overwrite: bool = False,
    progress: Progress | None = None,
) -> Sections:
    """Sections across a line, as for a road, a channel or a bank: one every `every` along it from its start, and one at its
    end, each `width` wide, half on each side, and square to the line on the ground. With two surfaces, the cut and fill of the
    second against the first.

        found = geotiffy.sections(["may.tif", "june.tif"], [(500050, 3999850), (500250, 3999850)], every=20, width=60)
        print(found.volumes.cut, found.volumes.grid_cut)

    line: its corners, each with its x and y, in the coordinates of the first surface or in those of `crs`.
    every, width: in metres on the ground, or in units of the first surface where it has no coordinate system.
    drawing: a DXF file to draw the sections in, each flat and at true scale, one under the other, with a layer for each
        surface, named after its file.
    """
    listed = to_list(sources)
    if not listed:
        raise ValueError("sections take one surface or more")
    names = [to_name(source) for source in listed]
    names = [name if names.count(name) == 1 else f"{name}_{index + 1}" for index, name in enumerate(names)]
    found = _engine.sections(
        [to_source(source) for source in listed],
        names,
        to_corners(line, 2),
        float(every),
        float(width),
        definition(crs),
        to_count(band),
        None if drawing is None else to_path(drawing),
        overwrite,
        progress,
    )
    volumes = found.pop("volumes")
    found["sections"] = [Section(**arrays(section)) for section in found["sections"]]
    return Sections(**found, volumes=None if volumes is None else SectionVolumes(**volumes))


def calculate(
    formula: str,
    sources: Iterable[Raster | Path] | Mapping[str, Raster | Path],
    path: Path,
    **options: Unpack[Changes],
) -> None:
    """Works out a formula for every pixel, and writes the results to a new file with one band.

        geotiffy.calculate("A - B", ["surface.tif", "ground.tif"], "height.tif")
        geotiffy.calculate("surface - ground", {"surface": dsm, "ground": dtm}, "height.tif")
        geotiffy.calculate("(A@4 - A@1) / (A@4 + A@1)", [photo], "ndvi.tif")

    Where one of the values is missing, the result is missing too. All signs and functions are described in
    https://github.com/WinuxNomacs/geotiffy/blob/main/docs/command-line.md#calculate.

    sources: A is the first file, B the second, and A@2 the second band of the first. A file also goes by its name without the
        ending, or by the name that a dictionary gives it. Names that are not only letters, digits and _ are put in quotes.
    options: see `Changes`. Without `dtype`, fractions, or whole numbers of 8 bits for a formula that ends in a comparison.
    """
    files = to_named(sources)
    request, progress = wanted("calculate", options)
    tell(_engine.calculate(formula, files, to_path(path), request, progress))


def index_formula(
    index: Index,
    sources: Iterable[Raster | Path] | Mapping[str, Raster | Path],
    *,
    bands: Mapping[Part, int | str] | None = None,
    reflectance: float = 1.0,
) -> str:
    """The formula of an index of plants or water, over the bands that play its parts, which `calculate`, `live_formula` and
    `Layer(formula=...)` take with the same sources. It names the files by their letters, A for the first.

        geotiffy.index_formula("ndvi", ["drone.tif"])                                  # '(A@5 - A@3) / (A@5 + A@3)'
        geotiffy.live_formula(geotiffy.index_formula("vari", [photo]), [photo])

    Which band is which, and the indices, are described in
    https://github.com/WinuxNomacs/geotiffy/blob/main/docs/command-line.md#index.

    bands: the band of a part, where the files do not say it: {"nir": 4} for the fourth band of the first file, or {"red": "B@1"}.
    reflectance: for "savi" and "evi", which suppose reflectance from 0 to 1, what turns the values into it, such as 0.0001.
    """
    given = [(to_part(part), str(band)) for part, band in (bands or {}).items()]
    text, _ = _engine.index_formula(str(index), to_named(sources), given, float(reflectance))
    return text


def index(
    index: Index,
    sources: Iterable[Raster | Path] | Mapping[str, Raster | Path],
    path: Path,
    *,
    bands: Mapping[Part, int | str] | None = None,
    reflectance: float = 1.0,
    **options: Unpack[Changes],
) -> None:
    """Works out an index of plants or water, such as NDVI, into a new file, as `calculate` does with its formula.

        geotiffy.index("ndvi", ["drone.tif"], "ndvi.tif")
        geotiffy.index("savi", ["scene.tif"], "savi.tif", bands={"nir": 8, "red": 4}, reflectance=0.0001)

    bands, reflectance: as for `index_formula`. options: see `Changes`.
    """
    if not isinstance(sources, Mapping):
        sources = to_list(sources)
    formula = index_formula(index, sources, bands=bands, reflectance=reflectance)
    calculate(formula, sources, path, **options)


def to_part(part: str) -> str:
    if not isinstance(part, str):
        raise TypeError(f"a part of the light is named by a text, and not by {part!r}")
    return part


def live_formula(formula: str, sources: Iterable[Raster | Path] | Mapping[str, Raster | Path]) -> Raster:
    """A raster whose values a formula works out as they are read, on the pixels of the first raster that it uses, without
    a file of its own. Its sources stay as they are, and are read as they are on the disk, or with the edits that they show.
    It keeps their files open, as `open` does, until it is closed; and it is closed with the view of edits that it reads.

        slope = geotiffy.live_terrain("slope", "ground.tif")
        steep = geotiffy.live_formula("A > 30", [slope])

    sources: as for `calculate`.
    """
    if not isinstance(sources, Mapping):
        sources = to_list(sources)
    files = to_named(sources)
    given = sources.values() if isinstance(sources, Mapping) else sources
    light = (315.0, 45.0, 1.0, False)
    return Raster._of_live(_engine.live(formula, None, 1, False, light, None, None, files), given)


def live_terrain(
    what: Terrain,
    source: Raster | Path,
    *,
    band: int = 1,
    percent: bool = False,
    direction: float | None = None,
    several_sides: bool = False,
    height: float | None = None,
    exaggeration: float | None = None,
    over: float | None = None,
) -> Raster:
    """A raster with the shape of the ground worked out as it is read, from the heights in a band of another, as by
    `Raster.terrain`, without a file of its own. Read at a smaller size, it is worked out on larger pixels: from the eight
    around them, slopes look gentler; `over` a distance, they look the same until the pixels are larger than the distance.
    Shades keep their fractions, which a file of them rounds. It keeps the file open as `live_formula` does.
    """
    from ._projects import to_light

    light = to_light(what, percent, direction, several_sides, height, exaggeration)
    distance = to_over(what, over)
    sources = [(to_name(source), to_source(source))]
    engine = _engine.live(None, what, operator.index(band), bool(percent), light, distance, None, sources)
    return Raster._of_live(engine, [source])


def live_around(what: Statistic, source: Raster | Path, *, within: float, band: int = 1) -> Raster:
    """A raster with a statistic of the values in a band of another within a distance of each pixel, worked out as it is
    read, as by `Raster.around`, without a file of its own. Read at a smaller size, it is worked out on larger pixels, within
    the same distance. It keeps the file open as `live_formula` does.
    """
    sources = [(to_name(source), to_source(source))]
    around = (str(what), to_within(within))
    engine = _engine.live(None, None, operator.index(band), False, (315.0, 45.0, 1.0, False), None, around, sources)
    return Raster._of_live(engine, [source])


def to_named(
    sources: Iterable[Raster | Path] | Mapping[str, Raster | Path],
) -> list[tuple[str, str | _engine.Raster]]:
    """Each with the name that a formula calls it by."""
    if isinstance(sources, Mapping):
        files = [(name, to_source(source)) for name, source in sources.items()]
        for index, (name, _) in enumerate(files):
            if len(name) == 1 and name.isascii() and name.isalpha() and ord(name.upper()) - ord("A") != index:
                raise ValueError(
                    f'a single letter is a file by its order, so "{name}" cannot be the name of another one'
                )
        return files
    return [(to_name(source), to_source(source)) for source in to_list(sources)]


def to_list(sources: Iterable[Raster | Path]) -> list[Raster | Path]:
    if isinstance(sources, (str, os.PathLike, Raster)):
        raise TypeError("the sources are a list of files, also when there is only one")
    return [*sources]


def to_sources(sources: Iterable[Raster | Path]) -> list[str | _engine.Raster]:
    return [to_source(source) for source in to_list(sources)]


def to_name(source: Raster | Path) -> str:
    path = source.path if isinstance(source, Raster) else to_path(source)
    return os.path.splitext(os.path.basename(path))[0]


def to_bands(bands: Iterable[int] | None) -> list[int]:
    if bands is None:
        return []
    numbers = [*bands]
    if not numbers:
        raise ValueError("no band is asked for")
    return to_whole(numbers, len(numbers), "a list of bands")
