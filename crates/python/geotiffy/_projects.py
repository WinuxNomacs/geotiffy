"""Maps of several layers, and the files that keep them."""

from __future__ import annotations

import datetime
import json
import operator
import os
import pathlib
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import PurePath
from typing import Any, Literal

import numpy as np
import numpy.typing as npt

from . import _engine
from ._basics import Bounds, Path, Progress, to_bounds, to_path
from ._crs import AnyCrs, Crs, definition, to_crs
from ._decorations import Decorations
from ._layouts import Layout, to_layouts
from ._looks import Basemap, Style, VectorStyle, to_basemap, to_look, to_service, warn_of
from ._raster import Raster, Statistic, Terrain, to_over, to_pixels, to_sides, to_within
from ._results import MapTiles, Pack, PackedFile


class Layer:
    """A raster, a file of points, lines and polygons, or a basemap on a map, or a live layer, which is worked out from other
    layers of its project while it is drawn.

    geotiffy.Layer("dsm.tif", opacity=0.5)
    geotiffy.Layer("fields.geojson", style=geotiffy.VectorStyle("#0082c8"))
    geotiffy.Layer("points.csv", columns=("x", "y"), crs=32631)
    geotiffy.Layer(basemap="openstreetmap")
    geotiffy.Layer(terrain="slope", of=ground)
    geotiffy.Layer(formula="new - old", of={"new": survey, "old": ground})
    geotiffy.Layer("photo.tif", shade=ground, strength=0.4)
    """

    def __init__(
        self,
        file: Path | Raster | None = None,
        *,
        name: str | None = None,
        visible: bool = True,
        opacity: float = 1.0,
        style: Style | VectorStyle | None = None,
        basemap: Basemap | str | None = None,
        crs: AnyCrs | None = None,
        columns: Sequence[str | int] | None = None,
        separator: str | None = None,
        decimal: str | None = None,
        header: bool | None = None,
        layer: str | None = None,
        formula: str | None = None,
        terrain: Terrain | None = None,
        of: Layer | Sequence[Layer] | Mapping[str, Layer] | None = None,
        band: int = 1,
        percent: bool = False,
        direction: float | None = None,
        several_sides: bool = False,
        height: float | None = None,
        exaggeration: float | None = None,
        over: float | None = None,
        around: Statistic | None = None,
        within: float | None = None,
        shade: Layer | None = None,
        strength: float | None = None,
        scales: tuple[float | None, float | None] = (None, None),
        heights_from: str | None = None,
        tiles: Sequence[Path] | None = None,
    ) -> None:
        """
        file: the file that it shows, as it is on the disk when a picture is drawn: a raster, or a GeoJSON, Shapefile or DXF
            file or a table of points (`.csv`, `.txt`), which are known by their names.
        name: without it, that of the file or the basemap.
        opacity: from 0, which is see-through, to 1.
        style: of a raster, without it the one kept beside the file, or else the first look. Points, lines and polygons take
            a `VectorStyle`; without it they have the look kept beside the file, or else each such layer of a project has
            another colour.
        basemap: as for `Raster.picture`, in place of a file.
        crs: what the numbers of a GeoJSON, Shapefile or DXF file are in when the file names no coordinate system, and
            those of a table, which never names one. Without it, they are taken to be in that of the map.
        columns, separator, decimal, header: how a table is read as points, as for `geotiffy.open_points`. What is not
            given is guessed from the table when a picture is drawn or the project is saved.
        layer: the name of the layer or of the raster of a file that holds several, as a GeoPackage, KML or GPX file does.
            One that holds a single thing needs none, and neither does a `Raster` that was opened by its name.
        formula: in place of a file, a formula as for `geotiffy.calculate`, worked out on the pixels of the first layer that it
            reads. Where one of the values is missing, the result is missing too.
        terrain: in place of a file, what the heights in a `band` of a layer say about the shape of the ground, as for
            `Raster.terrain`, with its `percent`, `direction`, `several_sides`, `height`, `exaggeration` and `over`. Zoomed
            out, it is worked out on larger pixels: from the eight around them, slopes look gentler; `over` a distance, they
            look the same until the pixels are larger than the distance.
        around: in place of a file, a statistic of the values in a `band` of a layer `within` so many metres of each pixel, as
            for `Raster.around`. Zoomed out, it is worked out on larger pixels, within the same distance.
        of: the layers of the same project that a formula, a terrain or a statistic is worked out from, rasters or live layers
            themselves, as their files are on the disk when the picture is drawn. A terrain and a statistic take one; a
            formula a list, where A is the first, or a dictionary that gives each a name, and it uses all of them.
        shade: another raster or live layer of the same project, also a hidden one, whose heights in its `band` light and
            darken the colours of this raster, as a hillshade laid over them would, in the light of its `direction`,
            `several_sides`, `height` and `exaggeration`. Where the heights have no data or do not reach, the colours stay as
            they are. A hillshade that is shaded has the same light.
        strength: how much a shade lights and darkens the colours, from 0 to 1, where 1 is as much as a hillshade.
            Without it, 0.6, so that shadows do not hide what is shaded.
        scales: the closest and the farthest scale the layer is drawn at, by how many times smaller than the earth the map
            is: `(1000, 50000)` draws it from 1:1000 out to 1:50000, and either may be `None`. The scale of a picture is
            that in its middle, with a pixel as long as a point of the window, 1/96 of an inch.
        heights_from: what the heights of a raster or a live layer count from, for one that does not say it: `"ellipsoid"`,
            `"EGM2008"`, `"EGM96"`, or the file of another model, such as `"us_noaa_g2018u0.tif"`. The 3D view shows the
            mission of a drone at its height over it.
        tiles: of a folder of tiles, the files in it that make the raster, by their names from there. Without them, all that
            fit when a picture is drawn. A project saved by the window names them.
        """
        ways = [way for way in (formula, terrain, around) if way is not None]
        live = bool(ways)
        if len(ways) > 1:
            raise ValueError(
                "a live layer is worked out either by a formula or as a terrain, or as a statistic around each pixel"
            )
        if live and (file is not None or basemap is not None):
            raise ValueError("a live layer has no file of its own, and is not a basemap")
        if live and (crs, columns, separator, decimal, header, layer) != (None, None, None, None, None, None):
            raise ValueError("a live layer is a raster, which has no coordinate system, columns or layers to choose")
        if live and isinstance(style, VectorStyle):
            raise ValueError("a live layer is a raster, which has a Style and not a VectorStyle")
        if live != (of is not None):
            raise ValueError("of is what a formula, a terrain or a statistic is worked out from, and both need it")
        if (
            around is not None
            and shade is None
            and (percent, direction, several_sides, height, exaggeration)
            != (
                False,
                None,
                False,
                None,
                None,
            )
        ):
            raise ValueError(
                "percent, direction, several_sides, height and exaggeration belong to a terrain or a shade"
            )
        if (within is None) != (around is None):
            raise ValueError("within is the distance of a statistic around each pixel, and both need the other")
        if (
            terrain is None
            and around is None
            and shade is None
            and (percent, direction, several_sides, height, exaggeration, band)
            != (
                False,
                None,
                False,
                None,
                None,
                1,
            )
        ):
            raise ValueError(
                "band, percent, direction, several_sides, height and exaggeration belong to a terrain or a shade"
            )
        if shade is not None and not isinstance(shade, Layer):
            raise TypeError(f"a layer is shaded by the heights of another layer of its project, and not by {shade!r}")
        if strength is not None and shade is None:
            raise ValueError("strength is how much a shade lights and darkens the colours, and there is no shade")
        if percent and terrain != "slope":
            raise ValueError('percent belongs to "slope"')
        if over is not None and terrain is None:
            raise ValueError("over belongs to a terrain")
        self.over = None if terrain is None else to_over(terrain, over)
        self._sources: list[tuple[str, Layer]] = [] if of is None else to_sources(of, formula is not None)
        self.formula = formula
        self.terrain = terrain
        self.around = around
        self.within = None if within is None else to_within(within)
        self._settings = (band, percent, direction, several_sides, height, exaggeration)
        self.shade = shade
        self.strength = 0.6 if strength is None else strength
        if terrain is not None:
            self._terrain_light()
        if shade is not None:
            to_light("hillshade", False, direction, several_sides, height, exaggeration)
        # The band and the light of a shade, which a project that was opened may give apart from those of its terrain.
        self._shade_band = band
        self._shade_light: tuple[float, float, float, bool] | None = None
        if not live and (file is None) == (basemap is None):
            raise ValueError("a layer is a file, a basemap or a live layer")
        if basemap is not None and style is not None:
            raise ValueError("a style is for a file, and a basemap has none")
        if basemap is not None and crs is not None:
            raise ValueError(
                "a coordinate system is for a file of points, lines and polygons, and a basemap has its own"
            )
        if basemap is not None and (columns, separator, decimal, header) != (None, None, None, None):
            raise ValueError("columns, a separator, a decimal mark and a header are for a table, and not for a basemap")
        if basemap is not None and layer is not None:
            raise ValueError("a layer is named for a file that holds several, and not for a basemap")
        if layer is not None and not isinstance(layer, str):
            raise TypeError(f"a layer is named by a text, and not by {layer!r}")
        self.layer = layer if layer is not None or not isinstance(file, Raster) else file.layer
        self._file = None if file is None else to_file(file)
        self._basemap = None if basemap is None else to_basemap(basemap)
        self.tiles = tiles
        self.name = name if name is not None else self._usual_name()
        self.visible = visible
        self.opacity = opacity
        self.scales = scales
        self.heights_from = heights_from
        self.style = style
        self.crs = None if crs is None else to_crs(crs)
        self.columns = None if columns is None else tuple(columns)
        self.separator = separator
        self.decimal = decimal
        self.header = header

    @property
    def file(self) -> str | None:
        """Whole. `None` for a basemap and a live layer."""
        return self._file

    @property
    def basemap(self) -> Basemap | None:
        return self._basemap

    @property
    def tiles(self) -> tuple[str, ...] | None:
        """Of a folder of tiles: the files that make the raster, whole. `None` for all that fit, and for other layers."""
        return self._tiles

    @tiles.setter
    def tiles(self, tiles: Sequence[Path] | None) -> None:
        if tiles is None:
            self._tiles: tuple[str, ...] | None = None
            return
        if self._file is None:
            raise ValueError("tiles are those of a folder, and the layer has none")
        if isinstance(tiles, (str, os.PathLike)):
            raise TypeError(f"tiles are a list of files, and not {tiles!r}")
        self._tiles = tuple(os.path.abspath(os.path.join(self._file, to_path(tile))) for tile in tiles)

    def __repr__(self) -> str:
        if self.formula is not None:
            shows = f"formula={self.formula!r}"
        elif self.terrain is not None:
            shows = f"terrain={self.terrain!r}"
        elif self.around is not None:
            shows = f"around={self.around!r}"
        else:
            shows = repr(self.file) if self.basemap is None else f"basemap={self.basemap.name!r}"
        hidden = "" if self.visible else ", visible=False"
        shaded = "" if self.shade is None else f", shade={self.shade.name!r}"
        scales = "" if tuple(self.scales) == (None, None) else f", scales={tuple(self.scales)!r}"
        said = "" if self.heights_from is None else f", heights_from={self.heights_from!r}"
        return f"geotiffy.Layer({shows}, name={self.name!r}, opacity={self.opacity}{hidden}{shaded}{scales}{said})"

    @property
    def of(self) -> list[tuple[str, Layer]]:
        """What a live layer is worked out from, each by the name that a formula calls it. Empty for other layers."""
        return list(self._sources)

    def _named(self, names: list[str]) -> Layer:
        """With the names that a formula calls its layers by, as a project keeps them."""
        self._sources = [(name, layer) for name, (_, layer) in zip(names, self._sources, strict=True)]
        return self

    def _terrain_light(self) -> tuple[float, float, float, bool]:
        """A light given for a shade does not belong to a terrain that is not a hillshade."""
        percent, direction, several_sides, height, exaggeration = self._settings[1:]
        if self.shade is not None and self.terrain != "hillshade":
            direction, several_sides, height, exaggeration = None, False, None, None
        return to_light(self.terrain or "", percent, direction, several_sides, height, exaggeration)

    def _usual_name(self) -> str:
        if self.terrain is not None:
            return f"{self.terrain.replace('-', ' ').capitalize()} of {self._sources[0][1].name}"
        if self.around is not None:
            what = "most common value" if self.around == "most-common" else self.around
            return f"{what.capitalize()} of {self._sources[0][1].name}"
        if self.formula is not None:
            return self.formula if len(self.formula) <= 40 else "Calculated"
        return self._basemap.name if self._basemap is not None else PurePath(self._file or "").stem

    def _given(self, layers: list[Layer]) -> dict[str, Any]:
        opacity = float(self.opacity)
        if not 0 <= opacity <= 1:
            raise ValueError(f"an opacity goes from 0 to 1, and is not {opacity}")
        style = self.style
        vector = style._given() if isinstance(style, VectorStyle) else None
        live = None

        def place_of(wanted: Layer) -> int | None:
            return next((place for place, layer in enumerate(layers) if layer is wanted), None)

        if self.formula is not None or self.terrain is not None or self.around is not None:
            band, percent = self._settings[:2]
            places = []
            for name, source in self._sources:
                place = place_of(source)
                if place is None:
                    raise ValueError(
                        f"{self.name} is worked out from layers of its project, and {source.name} is not one of them"
                    )
                places.append((name, place))
            live = {
                "formula": self.formula,
                "terrain": self.terrain,
                "band": operator.index(band),
                "percent": bool(percent),
                "light": None if self.terrain is None else self._terrain_light(),
                "over": self.over,
                "around": self.around,
                "within": self.within,
                "sources": places,
            }
        shade = None
        if self.shade is not None:
            heights = place_of(self.shade)
            if heights is None:
                raise ValueError(
                    f"{self.name} is shaded by the heights of a layer of its project, and {self.shade.name} is not one"
                )
            strength = float(self.strength)
            if not 0 <= strength <= 1:
                raise ValueError(f"a strength goes from 0 to 1, and is not {strength}")
            light = self._shade_light or to_light("hillshade", False, *self._settings[2:])
            shade = {"layer": heights, "band": operator.index(self._shade_band), "strength": strength, "light": light}
        return {
            "name": str(self.name),
            "visible": bool(self.visible),
            "opacity": opacity,
            "scales": to_scales(self.scales),
            "heights_from": None if self.heights_from is None else str(self.heights_from),
            "file": self._file,
            "style": to_look(None if isinstance(style, VectorStyle) else style),
            "basemap": to_service(self._basemap),
            "vector": vector,
            "assumed": None if self.crs is None else definition(to_crs(self.crs)),
            "table": to_table(self.columns, self.separator, self.decimal, self.header),
            "layer": self.layer,
            "tiles": None if self._tiles is None else list(self._tiles),
            "live": live,
            "shade": shade,
        }


def to_sources(of: Layer | Sequence[Layer] | Mapping[str, Layer], is_formula: bool) -> list[tuple[str, Layer]]:
    """Each with the name that a formula calls it by."""
    if isinstance(of, Layer):
        sources = [(of.name, of)]
    elif isinstance(of, Mapping):
        sources = list(of.items())
        for index, (name, _) in enumerate(sources):
            if not isinstance(name, str):
                raise TypeError(f"a layer is named by a text, and not by {name!r}")
            if len(name) == 1 and name.isascii() and name.isalpha() and ord(name.upper()) - ord("A") != index:
                raise ValueError(
                    f'a single letter is a layer by its order, so "{name}" cannot be the name of another one'
                )
    elif isinstance(of, (str, bytes)):
        raise TypeError("of is a layer of the project, or a list or dictionary of them")
    else:
        sources = [(layer.name if isinstance(layer, Layer) else "", layer) for layer in of]
    for _, layer in sources:
        if not isinstance(layer, Layer):
            raise TypeError(f"a live layer is worked out from layers of its project, and not from {layer!r}")
    if not sources:
        raise ValueError("a live layer is worked out from at least one layer")
    if not is_formula and len(sources) != 1:
        raise ValueError(f"a terrain is worked out from one layer, and not from {len(sources)}")
    return sources


def to_light(
    terrain: str,
    percent: bool,
    direction: float | None,
    several_sides: bool,
    height: float | None,
    exaggeration: float | None,
) -> tuple[float, float, float, bool]:
    """Where the light of a hillshade comes from, as `Raster.terrain` takes it."""
    if percent and terrain != "slope":
        raise ValueError('percent belongs to "slope"')
    if terrain != "hillshade" and ((direction, height, exaggeration) != (None, None, None) or several_sides):
        raise ValueError('direction, several_sides, height and exaggeration belong to "hillshade"')
    if several_sides and direction is not None:
        raise ValueError("light from several_sides has no direction")
    return (
        315.0 if direction is None else float(direction),
        45.0 if height is None else float(height),
        1.0 if exaggeration is None else float(exaggeration),
        bool(several_sides),
    )


def to_table(
    columns: Sequence[str | int] | None, separator: str | None, decimal: str | None, header: bool | None
) -> dict[str, Any] | None:
    """What is known of how a table is read, for the engine. `None` when nothing is."""
    if (columns, separator, decimal, header) == (None, None, None, None):
        return None
    if isinstance(columns, (str, int)):
        raise TypeError(
            "columns are those of easting and northing, and of the height if there is one: give two or three"
        )
    columns = [] if columns is None else list(columns)
    for column in columns:
        if isinstance(column, bool) or not isinstance(column, (str, int)):
            raise TypeError(f"a column is a name of the header or a number counted from 1, and not {column!r}")
        if isinstance(column, int) and column < 1:
            raise ValueError(f"columns are counted from 1, and {column} is none")
    if columns and len(columns) not in (2, 3):
        raise ValueError(
            f"columns are those of easting and northing, and of the height if there is one: two or three, not {len(columns)}"
        )
    for what, word in (("separator", separator), ("decimal mark", decimal)):
        if word is not None and not isinstance(word, str):
            raise TypeError(f"a {what} is a word, and not {word!r}")
    return {
        "columns": columns,
        "separator": separator,
        "decimal": decimal,
        "header": None if header is None else bool(header),
    }


class Group:
    """Layers of a project, and groups of them, that are shown or hidden together, as in the panel "Layers" of the window.

    geotiffy.Group("Survey", [geotiffy.Layer("dsm.tif"), geotiffy.Layer("dtm.tif")], visible=False)
    """

    def __init__(
        self, name: str, layers: Iterable[Layer | Group] = (), *, visible: bool = True, folded: bool = False
    ) -> None:
        """
        layers: what is inside it, from the top down: layers and other groups. A hidden group hides all of them.
        folded: whether the window lists it without what is inside it.
        """
        self.name = name
        self.layers = list(layers)
        self.visible = visible
        self.folded = folded

    def __repr__(self) -> str:
        hidden = "" if self.visible else ", visible=False"
        return f"geotiffy.Group({self.name!r}, {len(self.layers)} inside{hidden})"

    def _all_layers(self) -> list[Layer]:
        """Those inside it, also inside its groups, from the top down."""
        layers: list[Layer] = []
        for inside in self.layers:
            layers.extend(inside._all_layers() if isinstance(inside, Group) else [inside])
        return layers


@dataclass(frozen=True)
class ThemeLayer:
    """How a map theme shows a layer.

    style: a `Style` of a raster, or a `VectorStyle`. Without it, the layer keeps its own.
    """

    visible: bool = True
    opacity: float = 1.0
    style: Style | VectorStyle | None = None


class Theme:
    """A map theme: which layers and groups of a project are shown, with their opacities and styles, as the window keeps them
    under a name. A layer that it does not name, added after it, is hidden by it. Make one with `Project.theme`.

    project.themes["Ground"] = project.theme()
    project.save_picture("ground.png", theme="Ground")
    """

    def __init__(
        self, layers: Mapping[Layer, ThemeLayer] | None = None, groups: Mapping[Group, bool] | None = None
    ) -> None:
        """
        layers: how it shows each layer of the project that it names.
        groups: whether it shows each group that it names. Those that it does not name stay as they are.
        """
        self.layers: dict[Layer, ThemeLayer] = dict(layers or {})
        self.groups: dict[Group, bool] = dict(groups or {})

    def __repr__(self) -> str:
        shown = sum(look.visible for look in self.layers.values())
        return f"<geotiffy.Theme: {shown} of {len(self.layers)} layers shown>"


class Bookmark:
    """A place on the map kept under a name, as the panel "Bookmarks" of the window keeps it. One that the window kept in 3D
    keeps its camera too, until its place or coordinate system is changed.

    project.bookmarks["Site"] = geotiffy.Bookmark((500100, 4982800, 500200, 4982900))
    project.save_picture("site.png", bookmark="Site")
    """

    def __init__(self, view: tuple[float, float, float, float], *, crs: AnyCrs | None = None) -> None:
        """
        view: the west, south, east and north of the place.
        crs: the coordinate system of those numbers. Without it, that of the map; a map in another one shows the place where
            it lies there.
        """
        self._view = to_bounds(view)
        self._crs = None if crs is None else to_crs(crs)
        # The camera of the 3D view that the window kept, as it is: its target's easting and northing, its height, heading,
        # tilt and distance.
        self._camera: tuple[float, float, float, float, float, float] | None = None

    @property
    def view(self) -> Bounds:
        return self._view

    @view.setter
    def view(self, view: tuple[float, float, float, float]) -> None:
        self._view = to_bounds(view)
        self._camera = None

    @property
    def crs(self) -> Crs | None:
        return self._crs

    @crs.setter
    def crs(self, crs: AnyCrs | None) -> None:
        self._crs = None if crs is None else to_crs(crs)
        self._camera = None

    def __repr__(self) -> str:
        crs = "" if self.crs is None else f", crs={self.crs}"
        return f"geotiffy.Bookmark({tuple(self.view)}{crs})"


class Project:
    """A map: layers over each other. The window opens what `save` writes, and saves what `geotiffy.open_project` reads.

    project = geotiffy.Project([geotiffy.Layer("trees.tif", opacity=0.5), geotiffy.Layer("dsm.tif")])
    project.save_picture("site.png", 2000)
    project.save("site.geotiffy")
    """

    def __init__(
        self,
        layers: Iterable[Layer | Group] = (),
        *,
        crs: AnyCrs | None = None,
        view: tuple[float, float, float, float] | None = None,
        themes: Mapping[str, Theme] | None = None,
        bookmarks: Mapping[str, Bookmark] | None = None,
        decorations: Decorations | None = None,
        layouts: Mapping[str, Layout] | None = None,
        findings: str | os.PathLike[str] | None = None,
    ) -> None:
        """
        layers: from the top down, and groups of them. `layers` is then the list of all layers, also those in groups, and
            `groups` the groups that are in no other one. The order of `layers` is that of the map, and a group says which of
            them are inside it: those inside one follow each other. An empty group goes below the layers of the group it is in.
        crs: the coordinate system of the map. Without it, that of the lowest raster that has one, or else of the lowest file
            of points, lines and polygons.
        view: the west, south, east and north of the part that it shows, in the coordinates of the map. Without it, all that the
            rasters and the points, lines and polygons cover.
        themes: map themes by their names, as `themes` keeps them.
        bookmarks: places by their names, as `bookmarks` keeps them.
        decorations: what is drawn over the map, as `decorations` keeps it.
        layouts: pages to print by their names, as `layouts` keeps them.
        findings: the file of the findings of the site, as `findings` keeps it: the one that the panel "Findings" of the
            window shows with the project, and that `geotiffy.Findings.open` reads.
        """
        self.layers: list[Layer] = []
        self.groups: list[Group] = []
        for item in layers:
            if isinstance(item, Group):
                self.groups.append(item)
                self.layers.extend(item._all_layers())
            else:
                self.layers.append(item)
        self.themes: dict[str, Theme] = dict(themes or {})
        self.bookmarks: dict[str, Bookmark] = dict(bookmarks or {})
        self.decorations: Decorations = Decorations() if decorations is None else decorations
        self.layouts: dict[str, Layout] = dict(layouts or {})
        self.findings: str | os.PathLike[str] | None = findings
        # The file it was read from or last written to, whose name a text of a layout can show.
        self._file: str | None = None
        self._crs = None if crs is None else to_crs(crs)
        self._view = None if view is None else to_bounds(view)
        # The 3D view that the window saved, kept as it is: the layer of its heights, its camera, exaggeration and light.
        self._scene: tuple[Layer, tuple[float, float, float, float, float, float], float, bool] | None = None
        # The layer that the user of the window said is the ground: the 3D view and the tools of the window use its heights.
        self._ground: Layer | None = None
        # The views that the window saved, kept as they are: the map theme of the first, and the second view, if any: how the
        # two share the window, whether they follow each other, and its place, 3D view and map theme.
        self._views: tuple[str | None, tuple[str, float, bool, Any, Any, str | None] | None] = (None, None)

    @property
    def crs(self) -> Crs | None:
        return self._crs

    @crs.setter
    def crs(self, crs: AnyCrs | None) -> None:
        self._crs = None if crs is None else to_crs(crs)

    @property
    def view(self) -> Bounds | None:
        return self._view

    @view.setter
    def view(self, view: tuple[float, float, float, float] | None) -> None:
        self._view = None if view is None else to_bounds(view)

    def theme(self) -> Theme:
        """A map theme of the layers and groups as they are now."""
        layers = {layer: ThemeLayer(bool(layer.visible), float(layer.opacity), layer.style) for layer in self.layers}
        return Theme(layers, {group: bool(group.visible) for group in all_groups(self.groups)})

    def picture(
        self,
        size: int | tuple[int, int] = 1024,
        *,
        theme: str | None = None,
        bookmark: str | None = None,
        view: int | None = None,
    ) -> npt.NDArray[np.uint8]:
        """Draws the shown layers over each other. The result has rows, columns, and red, green, blue and opacity.

        size: the longer side in pixels, or the width and height. From above, the longer side is never finer than the finest
            layer; in 3D, a longer side is the width, and the height is two thirds of it.
        theme: the name of a map theme in `themes` to draw the map as, without changing the project. It takes the place of
            that of a view.
        bookmark: the name of a place in `bookmarks` to draw, seen from above in place of `view`, or with its camera when it
            was kept in 3D.
        view: 1 or 2, to draw a view of the window as it was kept, from above or in 3D, with its map theme. In 3D, the sky
            around the ground is see-through.
        """
        given = self._given()
        width, height, pixels, is_rough, notes = _engine.draw_project(given, to_sides(size), theme, bookmark, view)
        warn_of(is_rough, notes)
        return to_pixels(width, height, pixels)

    def save_picture(
        self,
        path: Path,
        size: int | tuple[int, int] = 1024,
        *,
        overwrite: bool = False,
        theme: str | None = None,
        bookmark: str | None = None,
        view: int | None = None,
    ) -> None:
        """Writes what `picture` draws to a PNG file, with the credits of its basemaps as its copyright."""
        given = self._given()
        warn_of(*_engine.save_project_picture(given, to_path(path), to_sides(size), overwrite, theme, bookmark, view))

    def save_tiles(
        self,
        path: Path,
        *,
        levels: int | tuple[int, int] | None = None,
        format: Literal["png", "jpeg", "webp"] = "png",
        quality: int | None = None,
        tile_size: Literal[256, 512] = 256,
        theme: str | None = None,
        overwrite: bool = False,
        progress: Progress | None = None,
    ) -> MapTiles:
        """Makes map tiles of the shown layers, for web maps and phones, over all that they cover.

        path: one MBTiles file when it ends in `.mbtiles`. Any other is a new folder with a picture for each tile, named by its
            level, its column and its row from the north ("14/8190/5449.png"), and with `tiles.json`, which describes them.
        levels: the coarsest and the finest, or a single one. Without it, from the level at which the map fits in a tile to the
            one that shows its finest raster as it is.
        format: "png" loses no detail. "jpeg" and "webp" are smaller; "jpeg" is white where the map shows nothing.
        quality: of "jpeg" and "webp", from 1 to 100. Without it, 85.
        tile_size: the side of a tile in pixels. 512 is for screens with small ones, with lines and letters twice as large.
        theme: the name of a map theme in `themes` to draw the map as, without changing the project.
        overwrite: replaces an MBTiles file. A folder that holds anything is never replaced.

        Basemaps, whose tiles belong to their services, and `decorations` are left out, with a warning.
        """
        given = self._given()
        between = None if levels is None else to_levels(levels)
        if tile_size not in (256, 512):
            raise ValueError(f"a tile is 256 or 512 pixels wide, and not {tile_size}")
        made, size, bounds, is_rough, notes = _engine.save_project_tiles(
            given, to_path(path), between, format, quality, tile_size == 512, theme, overwrite, progress
        )
        warn_of(is_rough, notes)
        return MapTiles(dict(made), Bounds(*bounds), size)

    def save(self, path: Path, *, overwrite: bool = False) -> None:
        """Writes the project to a file, whose name ends in `.geotiffy`. It holds the styles, and the names of the files."""
        _engine.save_project(self._given(), to_path(path), overwrite)
        self._file = to_path(path)

    def pack_list(self) -> Pack:
        """What `pack` would put into a pack, without writing anything: each file with its name there, where it lies and
        its size, and the notes. A layer whose file is gone is an error."""
        files, notes = _engine.list_pack(self._given())
        packed = [PackedFile(name, source, size) for name, source, size in files]
        return Pack(packed, notes, sum(file.size for file in packed))

    def pack(
        self,
        path: Path,
        *,
        report: bool = False,
        report_title: str = "",
        per_page: Literal[1, 2, "fit"] = "fit",
        under: Raster | Path | None = None,
        overwrite: bool = False,
        progress: Progress | None = None,
    ) -> Pack:
        """Packs the project with everything it is made of into one folder, or one zip file when the path ends in `.zip`,
        to hand to somebody else. Nothing is changed where it lies, and every file goes as it is, but a photo with
        something hidden.

        The pack holds the project under the name of the pack ("site.geotiffy" in the folder "site"), the file of every
        layer with those that belong to it in `files`, the pictures of the layouts in `pictures`, and the file of
        `findings` with the photos that its findings name in `findings`. The project in it names them from its own
        folder, so it opens wherever the pack lies. Photos go as they are, with what they say of their place, their time
        and the camera. One with a blur on it is written anew with the blur in its pixels, at most 4096 pixels long, and
        says only its place, its direction and its time.

        report: puts the report of the findings (.html) and their table (.csv) beside the project, for who has no
            Geotiffy. `report_title`, `per_page` and `under` are those of `Findings.save_report`.
        overwrite: replaces a zip file. A folder that holds anything is never replaced.

        The `notes` of the `Pack` that comes back say what is not in it: basemaps, which are drawn from the internet,
        and files that a layer names in other folders.
        """
        asked = None
        if report:
            raster = under.path if isinstance(under, Raster) else None if under is None else to_path(under)
            asked = (str(report_title), str(per_page), raster)
        name, reported, size, (files, notes) = _engine.pack_project(
            self._given(), to_path(path), asked, overwrite, progress
        )
        packed = [PackedFile(name, source, size) for name, source, size in files]
        html, csv = reported if reported is not None else (None, None)
        return Pack(packed, notes, size, name, html, csv)

    def print(
        self,
        path: Path,
        layout: str | None = None,
        *,
        dpi: int = 300,
        jpeg: int | None = None,
        page: int | None = None,
        overwrite: bool = False,
    ) -> list[pathlib.Path]:
        """Prints a layout of `layouts` to a file: its page, white where nothing is drawn. A path ending in `.pdf` makes a PDF,
        whose lines, shapes and text stay sharp at any size and whose maps seen from above are placed on the earth; one
        ending in `.png` a PNG picture. Returns the files written.

        An atlas is a PDF of all its pages. With {page} or {feature.COLUMN} in the name of the file, not its folder, it is a
        file of each page, a PDF or a PNG, named after it; {pages}, {layout}, {project} and {date} may be there too. What no
        system's name can hold becomes _. Every file is checked before the first is written.

        layout: its name. A project with one layout needs none.
        dpi: how many pixels an inch of paper is, from 72 to 600: in a PDF, that of the pictures of rasters, basemaps and
            3D views.
        jpeg: for a PDF, a quality from 1 to 100 that makes those pictures JPEG, for a smaller file. They are lossless
            without it, and a PNG always is.
        page: only this page of its atlas, counted from 1.

        {date} in a text is the computer's date, and {project} the name of the file the project was read from or last written
        to, without its ending, or nothing before it has one.
        """
        if layout is None:
            if not self.layouts:
                raise ValueError("the project has no layouts")
            if len(self.layouts) > 1:
                raise ValueError(f"the project has several layouts: name the one to print: {', '.join(self.layouts)}")
            layout = next(iter(self.layouts))
        if isinstance(dpi, bool) or not isinstance(dpi, int):
            raise TypeError(f"dpi is a whole number, and not {type(dpi).__name__}")
        if jpeg is not None:
            if isinstance(jpeg, bool) or not isinstance(jpeg, int):
                raise TypeError(f"jpeg is a whole number, and not {type(jpeg).__name__}")
            if not 1 <= jpeg <= 100:
                raise ValueError(f"the quality of JPEG pictures is from 1 to 100, not {jpeg}")
        if page is not None:
            if isinstance(page, bool) or not isinstance(page, int):
                raise TypeError(f"a page is a whole number, and not {type(page).__name__}")
            if page < 1:
                raise ValueError(f"the pages of an atlas are counted from 1, and not {page}")
        name = "" if self._file is None else PurePath(self._file).stem
        today = datetime.date.today().isoformat()
        given = self._given()
        chosen = None if page is None else page - 1
        is_rough, notes, files = _engine.print_project(
            given, str(layout), to_path(path), dpi, jpeg, overwrite, today, name, chosen
        )
        warn_of(is_rough, notes)
        return files

    def __repr__(self) -> str:
        groups = f", {len(self.groups)} groups" if self.groups else ""
        return f"<geotiffy.Project: {len(self.layers)} layers{groups}, {self.crs}>"

    def _given(self) -> dict[str, Any]:
        layers = list(self.layers)
        for layer in layers:
            if not isinstance(layer, Layer):
                raise TypeError(f"a project has layers, and not {type(layer).__name__}: make one with geotiffy.Layer")
        scene = None
        if self._scene is not None:
            heights, camera, exaggeration, light = self._scene
            place = next((place for place, layer in enumerate(layers) if layer is heights), None)
            # Without the layer of its heights, it is left out.
            scene = None if place is None else (place, camera, exaggeration, light)
        ground = next((place for place, layer in enumerate(layers) if layer is self._ground), None)
        first_theme, second = self._views
        if second is not None:
            split, share, follows, place_of_view, second_scene, theme = second
            if second_scene is not None:
                heights, camera, exaggeration, light = second_scene
                place = next((place for place, layer in enumerate(layers) if layer is heights), None)
                second_scene = None if place is None else (place, camera, exaggeration, light)
            second = (split, share, follows, place_of_view, second_scene, theme)
        groups, rows = to_rows(layers, list(self.groups))
        return {
            "crs": definition(self.crs),
            "view": self.view,
            "layers": [layer._given(layers) for layer in layers],
            "scene": scene,
            "ground": ground,
            "findings": None if self.findings is None else os.path.abspath(os.fspath(self.findings)),
            "groups": [(str(group.name), bool(group.visible), not group.folded) for group in groups],
            "rows": rows,
            "themes": [to_theme(name, theme, layers, groups) for name, theme in self.themes.items()],
            "views": (first_theme, second),
            "bookmarks": [to_bookmark(name, bookmark) for name, bookmark in self.bookmarks.items()],
            "decorations": to_decorations(self.decorations),
            "layouts": to_layouts(self.layouts, layers),
        }


def all_groups(groups: Iterable[Group]) -> list[Group]:
    """These, and those inside them, from the top down."""
    found: list[Group] = []
    for group in groups:
        found.append(group)
        found.extend(all_groups(inside for inside in group.layers if isinstance(inside, Group)))
    return found


def to_rows(layers: list[Layer], groups: list[Group]) -> tuple[list[Group], list[tuple[bool, int, int]]]:
    """The groups in the order of their rows, and the rows of the list of layers: whether each is a group, its place among the
    groups or the layers, and how many groups it is in."""
    chains: dict[int, list[Group]] = {}
    seen: set[int] = set()

    def walk(group: Group, chain: list[Group]) -> None:
        if not isinstance(group, Group):
            raise TypeError(f"groups hold layers and other groups, and not {type(group).__name__}")
        if id(group) in seen:
            raise ValueError(f"the group {group.name} is in the project twice, or inside itself")
        seen.add(id(group))
        for inside in group.layers:
            if isinstance(inside, Group):
                walk(inside, [*chain, inside])
            elif not isinstance(inside, Layer):
                raise TypeError(f"groups hold layers and other groups, and not {type(inside).__name__}")
            elif id(inside) in chains:
                raise ValueError(f"the layer {inside.name} is in two groups")
            else:
                chains[id(inside)] = chain

    for group in groups:
        walk(group, [group])
    places = {id(layer) for layer in layers}
    for group in all_groups(groups):
        for inside in group.layers:
            if isinstance(inside, Layer) and id(inside) not in places:
                raise ValueError(
                    f"the group {group.name} holds {inside.name}, which is not in the layers of the project"
                )
    if not groups:
        return [], []
    ordered: list[Group] = []
    rows: list[tuple[bool, int, int]] = []

    def is_empty(group: Group) -> bool:
        return not group._all_layers()

    def add_group(group: Group, depth: int) -> None:
        if any(other is group for other in ordered):
            raise ValueError(
                f"the layers of the group {group.name} do not follow each other in the layers of the project"
            )
        rows.append((True, len(ordered), depth))
        ordered.append(group)

    def add_empty(group: Group, depth: int) -> None:
        add_group(group, depth)
        for inside in group.layers:
            if isinstance(inside, Group):
                add_empty(inside, depth + 1)

    def close(group: Group, depth: int) -> None:
        """The empty groups inside it go below its layers."""
        for inside in group.layers:
            if isinstance(inside, Group) and is_empty(inside):
                add_empty(inside, depth + 1)

    open_chain: list[Group] = []
    for place, layer in enumerate(layers):
        chain = chains.get(id(layer), [])
        common = 0
        while common < min(len(chain), len(open_chain)) and chain[common] is open_chain[common]:
            common += 1
        for depth in range(len(open_chain) - 1, common - 1, -1):
            close(open_chain[depth], depth)
        for depth in range(common, len(chain)):
            add_group(chain[depth], depth)
        open_chain = chain
        rows.append((False, place, len(chain)))
    for depth in range(len(open_chain) - 1, -1, -1):
        close(open_chain[depth], depth)
    for group in groups:
        if is_empty(group):
            add_empty(group, 0)
    return ordered, rows


def to_theme(name: str, theme: Theme, layers: list[Layer], groups: list[Group]) -> dict[str, Any]:
    """A map theme, with its layers and groups by their places. Those that are not in the project are left out."""
    if not isinstance(theme, Theme):
        raise TypeError(f"a project keeps map themes, and not {type(theme).__name__}: make one with Project.theme")
    kept = []
    for place, layer in enumerate(layers):
        look = theme.layers.get(layer)
        if look is None:
            continue
        if not isinstance(look, ThemeLayer):
            raise TypeError(f"a theme shows a layer as a ThemeLayer, and not as {type(look).__name__}")
        opacity = float(look.opacity)
        if not 0 <= opacity <= 1:
            raise ValueError(f"an opacity goes from 0 to 1, and is not {opacity}")
        style = look.style
        kept.append(
            {
                "layer": place,
                "visible": bool(look.visible),
                "opacity": opacity,
                "style": to_look(None if isinstance(style, VectorStyle) else style),
                "vector": style._given() if isinstance(style, VectorStyle) else None,
            }
        )
    shown = [(place, bool(theme.groups[group])) for place, group in enumerate(groups) if group in theme.groups]
    return {"name": str(name), "layers": kept, "groups": shown}


def to_bookmark(name: str, bookmark: Bookmark) -> dict[str, Any]:
    if not isinstance(bookmark, Bookmark):
        raise TypeError(
            f"a project keeps bookmarks, and not {type(bookmark).__name__}: make one with geotiffy.Bookmark"
        )
    return {
        "name": str(name),
        "view": tuple(bookmark.view),
        "crs": definition(bookmark.crs),
        "camera": bookmark._camera,
    }


def to_decorations(decorations: Decorations) -> str | None:
    if not isinstance(decorations, Decorations):
        raise TypeError(
            f"a project keeps its decorations in a geotiffy.Decorations, and not in {type(decorations).__name__}"
        )
    return decorations._given()


def open_project(path: Path, *, other_computers: bool = False) -> Project:
    """Reads a project that was saved by the window, or by `Project.save`. Its files can be missing until they are drawn.

    other_computers: whether its files may lie on other computers than the project. Opening such a file connects to that
        computer, and Windows offers it your login.
    """
    loaded, computers = _engine.load_project(to_path(path))
    if computers and not other_computers:
        raise _engine.Error(
            f"the project names files on other computers: {', '.join(computers)}. If you trust it, open it with "
            "other_computers=True"
        )
    project = Project(view=loaded["view"])
    project._crs = None if loaded["crs"] is None else Crs(*loaded["crs"])
    abouts = loaded["layers"]
    # A live layer after those that it is worked out from, which the engine has found to go round in no circle.
    made: dict[int, Layer] = {}
    while len(made) < len(abouts):
        for place, about in enumerate(abouts):
            live = about["live"]
            is_ready = live is None or all(source in made for _, source in live["sources"])
            if place not in made and is_ready:
                made[place] = to_layer(about, made)
    project.layers = [made[place] for place in range(len(abouts))]
    for layer, about in zip(project.layers, abouts, strict=True):
        if about["shade"] is not None:
            layer.shade = project.layers[about["shade"]["layer"]]
            layer.strength = about["shade"]["strength"]
            direction, height, exaggeration, several_sides = about["shade"]["light"]
            layer._shade_light = (direction, height, exaggeration, several_sides)
            layer._shade_band = about["shade"]["band"]
    if loaded["ground"] is not None:
        project._ground = project.layers[loaded["ground"]]
    project.findings = loaded["findings"]
    if loaded["scene"] is not None:
        heights, camera, exaggeration, light = loaded["scene"]
        project._scene = (project.layers[heights], camera, exaggeration, light)
    first_theme, second = loaded["views"]
    if second is not None:
        split, share, follows, place_of_view, second_scene, theme = second
        if second_scene is not None:
            heights, camera, exaggeration, light = second_scene
            second_scene = (project.layers[heights], camera, exaggeration, light)
        second = (split, share, follows, place_of_view, second_scene, theme)
    project._views = (first_theme, second)
    groups = [Group(name, visible=visible, folded=not is_open) for name, visible, is_open in loaded["groups"]]
    inside: list[Group] = []
    for is_group, place, depth in loaded["rows"]:
        del inside[depth:]
        item: Layer | Group = groups[place] if is_group else project.layers[place]
        if inside:
            inside[-1].layers.append(item)
        elif isinstance(item, Group):
            project.groups.append(item)
        if isinstance(item, Group):
            inside.append(item)
    for about in loaded["themes"]:
        layers = {}
        for kept in about["layers"]:
            style: Style | VectorStyle | None = None
            if kept["style"] is not None:
                style = json.loads(kept["style"])
            elif kept["vector"] is not None:
                style = VectorStyle._of(kept["vector"])
            layers[project.layers[kept["layer"]]] = ThemeLayer(kept["visible"], kept["opacity"], style)
        project.themes[about["name"]] = Theme(layers, {groups[place]: shown for place, shown in about["groups"]})
    for about in loaded["bookmarks"]:
        bookmark = Bookmark(about["view"])
        bookmark._crs = None if about["crs"] is None else Crs(*about["crs"])
        bookmark._camera = about["camera"]
        project.bookmarks[about["name"]] = bookmark
    project.decorations = Decorations._of(loaded["decorations"])
    for text in loaded["layouts"]:
        name, layout = Layout._of(text, project.layers)
        project.layouts[name] = layout
    project._file = to_path(path)
    return project


def to_scales(scales: tuple[float | None, float | None]) -> tuple[float | None, float | None]:
    """The closest and the farthest scale, each a number or `None`."""
    if not isinstance(scales, tuple | list) or len(scales) != 2:
        raise TypeError(f"scales are the closest and the farthest, such as (1000, 50000), and not {scales!r}")
    closest, farthest = (None if end is None else float(end) for end in scales)
    return closest, farthest


def to_layer(about: dict[str, Any], made: dict[int, Layer]) -> Layer:
    basemap = about["basemap"]
    style: Style | VectorStyle | None = None if about["style"] is None else json.loads(about["style"])
    live = about["live"]
    if live is not None:
        direction, height, exaggeration, several_sides = live["light"] or (None, None, None, False)
        is_hillshade = live["terrain"] == "hillshade"
        return Layer(
            name=about["name"],
            visible=about["visible"],
            opacity=about["opacity"],
            style=style,
            formula=live["formula"],
            terrain=live["terrain"],
            of=[made[source] for _, source in live["sources"]],
            band=live["band"],
            percent=live["percent"],
            direction=None if not is_hillshade or several_sides else direction,
            several_sides=several_sides,
            height=height if is_hillshade else None,
            exaggeration=exaggeration if is_hillshade else None,
            over=live["over"],
            around=live["around"],
            within=live["within"],
            scales=tuple(about["scales"]),
            heights_from=about["heights_from"],
        )._named([name for name, _ in live["sources"]])
    if about["vector"] is not None:
        style = VectorStyle._of(about["vector"])
    layer = Layer(
        about["file"],
        name=about["name"],
        visible=about["visible"],
        opacity=about["opacity"],
        style=style,
        basemap=None if basemap is None else Basemap._of(basemap),
        scales=tuple(about["scales"]),
        heights_from=about["heights_from"],
        tiles=about["tiles"],
    )
    layer.crs = None if about["assumed"] is None else Crs(*about["assumed"])
    layer.layer = about["layer"]
    if about["table"] is not None:
        layer.separator, layer.decimal, layer.header, columns = about["table"]
        layer.columns = tuple(number if name is None else name for name, number in columns)
    return layer


def to_levels(levels: int | tuple[int, int]) -> tuple[int, int]:
    if isinstance(levels, Sequence):
        coarsest, finest = levels
    else:
        coarsest = finest = levels
    between = operator.index(coarsest), operator.index(finest)
    if not all(0 <= level <= 255 for level in between):
        raise ValueError(f"levels go from 0 to 22, and not from {between[0]} to {between[1]}")
    return between


def to_file(file: Path | Raster) -> str:
    """Whole, for a script that goes to another folder."""
    if isinstance(file, Raster):
        file._check_is_file("shown in a project")
        return file.path
    return os.path.abspath(to_path(file))
