"""Maps of several layers, and the files that keep them."""

from __future__ import annotations

import json
import operator
import os
from collections.abc import Iterable, Mapping, Sequence
from pathlib import PurePath
from typing import Any

import numpy as np
import numpy.typing as npt

from . import _engine
from ._basics import Bounds, Path, to_bounds, to_path
from ._crs import AnyCrs, Crs, definition, to_crs
from ._looks import Basemap, Style, VectorStyle, to_basemap, to_look, to_service, warn_of
from ._raster import Raster, Statistic, Terrain, to_over, to_pixels, to_sides, to_within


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
        self.name = name if name is not None else self._usual_name()
        self.visible = visible
        self.opacity = opacity
        self.scales = scales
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
        return f"geotiffy.Layer({shows}, name={self.name!r}, opacity={self.opacity}{hidden}{shaded}{scales})"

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
            "file": self._file,
            "style": to_look(None if isinstance(style, VectorStyle) else style),
            "basemap": to_service(self._basemap),
            "vector": vector,
            "assumed": None if self.crs is None else definition(to_crs(self.crs)),
            "table": to_table(self.columns, self.separator, self.decimal, self.header),
            "layer": self.layer,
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


class Project:
    """A map: layers over each other. The window opens what `save` writes, and saves what `geotiffy.open_project` reads.

    project = geotiffy.Project([geotiffy.Layer("trees.tif", opacity=0.5), geotiffy.Layer("dsm.tif")])
    project.save_picture("site.png", 2000)
    project.save("site.geotiffy")
    """

    def __init__(
        self,
        layers: Iterable[Layer] = (),
        *,
        crs: AnyCrs | None = None,
        view: tuple[float, float, float, float] | None = None,
    ) -> None:
        """
        layers: from the top down.
        crs: the coordinate system of the map. Without it, that of the lowest raster that has one, or else of the lowest file
            of points, lines and polygons.
        view: the west, south, east and north of the part that it shows, in the coordinates of the map. Without it, all that the
            rasters and the points, lines and polygons cover.
        """
        self.layers = list(layers)
        self._crs = None if crs is None else to_crs(crs)
        self._view = None if view is None else to_bounds(view)
        # The 3D view that the window saved, kept as it is: the layer of its heights, its camera, exaggeration and light.
        self._scene: tuple[Layer, tuple[float, float, float, float, float, float], float, bool] | None = None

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

    def picture(self, size: int | tuple[int, int] = 1024) -> npt.NDArray[np.uint8]:
        """Draws the shown layers over each other. The result has rows, columns, and red, green, blue and opacity.

        size: the longer side in pixels, or the width and height. The longer side is never finer than the finest layer.
        """
        width, height, pixels, is_rough, notes = _engine.draw_project(self._given(), to_sides(size))
        warn_of(is_rough, notes)
        return to_pixels(width, height, pixels)

    def save_picture(self, path: Path, size: int | tuple[int, int] = 1024, *, overwrite: bool = False) -> None:
        """Writes what `picture` draws to a PNG file, with the credits of its basemaps as its copyright."""
        warn_of(*_engine.save_project_picture(self._given(), to_path(path), to_sides(size), overwrite))

    def save(self, path: Path, *, overwrite: bool = False) -> None:
        """Writes the project to a file, whose name ends in `.geotiffy`. It holds the styles, and the names of the files."""
        _engine.save_project(self._given(), to_path(path), overwrite)

    def __repr__(self) -> str:
        return f"<geotiffy.Project: {len(self.layers)} layers, {self.crs}>"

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
        return {
            "crs": definition(self.crs),
            "view": self.view,
            "layers": [layer._given(layers) for layer in layers],
            "scene": scene,
        }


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
    if loaded["scene"] is not None:
        heights, camera, exaggeration, light = loaded["scene"]
        project._scene = (project.layers[heights], camera, exaggeration, light)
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
    )
    layer.crs = None if about["assumed"] is None else Crs(*about["assumed"])
    layer.layer = about["layer"]
    if about["table"] is not None:
        layer.separator, layer.decimal, layer.header, columns = about["table"]
        layer.columns = tuple(number if name is None else name for name, number in columns)
    return layer


def to_file(file: Path | Raster) -> str:
    """Whole, for a script that goes to another folder."""
    if isinstance(file, Raster):
        file._check_is_file("shown in a project")
        return file.path
    return os.path.abspath(to_path(file))
