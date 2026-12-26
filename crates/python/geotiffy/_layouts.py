"""Pages to print: maps, their legends, scale bars and north arrows, texts and pictures, each in a rectangle of a sheet of
paper. Places and sizes on the page are in millimetres from its top left; texts and lines in points, 72 to the inch."""

from __future__ import annotations

import json
import math
import os
from collections.abc import Iterable, Sequence
from dataclasses import dataclass, field
from typing import TYPE_CHECKING, Any, Literal, TypeAlias, get_args

from ._basics import Path
from ._decorations import MapGrid, North, Units, one_of

if TYPE_CHECKING:
    from ._projects import Layer

PaperName: TypeAlias = Literal["A5", "A4", "A3", "A2", "A1", "A0", "Letter", "Legal", "Tabloid"]
Align: TypeAlias = Literal["left", "centre", "right"]
Others: TypeAlias = Literal["faded", "styled", "hidden"]

INK = "#212121"
MARKS = "#d7191c"
PAGE_SIDES = (10.0, 5000.0)
MOST_COLUMNS = 10


def to_number(value: object, what: str) -> float:
    if isinstance(value, bool) or not isinstance(value, int | float):
        raise TypeError(f"{what} is a number, and not {type(value).__name__}")
    number = float(value)
    if not math.isfinite(number):
        raise ValueError(f"{what} is a finite number, and not {value!r}")
    return number


def to_colour(colour: object) -> list[int]:
    """Red, green, blue and opacity, from #rrggbb or #rrggbbaa."""
    digits = colour[1:] if isinstance(colour, str) and colour.startswith("#") else ""
    if len(digits) not in (6, 8) or any(digit not in "0123456789abcdefABCDEF" for digit in digits):
        raise ValueError(f"a colour is written as #rrggbb, or #rrggbbaa with its opacity, and not {colour!r}")
    channels = [int(digits[at : at + 2], 16) for at in range(0, len(digits), 2)]
    return channels if len(channels) == 4 else [*channels, 255]


def colour_text(channels: Sequence[int]) -> str:
    red, green, blue, opacity = channels
    text = f"#{red:02x}{green:02x}{blue:02x}"
    return text if opacity == 255 else f"{text}{opacity:02x}"


@dataclass(frozen=True)
class Page:
    """A sheet of paper.

    paper: a size by its name, such as "A4" (ISO 216) or "Letter", or the width and height of one's own in millimetres, each
        from 10 to 5000.
    landscape: with its longer side across. A size of one's own is as given, unless this turns it.
    margin: in millimetres on every side, which the window's designer keeps items to.
    """

    paper: PaperName | tuple[float, float] = "A4"
    landscape: bool = False
    margin: float = 10.0

    def __post_init__(self) -> None:
        if isinstance(self.paper, str):
            names = get_args(PaperName)
            named = next((name for name in names if name.lower() == self.paper.lower()), None)
            if named is None:
                raise ValueError(
                    f"a paper is {', '.join(names[:-1])} or {names[-1]}, or a width and height, and not {self.paper!r}"
                )
            object.__setattr__(self, "paper", named)
        else:
            if not isinstance(self.paper, tuple | list) or len(self.paper) != 2:
                raise TypeError(f"a paper is a name, or a width and height in millimetres, and not {self.paper!r}")
            sides = tuple(to_number(side, "a side of a page") for side in self.paper)
            if not all(PAGE_SIDES[0] <= side <= PAGE_SIDES[1] for side in sides):
                raise ValueError(
                    f"the sides of a page are from {PAGE_SIDES[0]:g} to {PAGE_SIDES[1]:g} mm, and not {self.paper!r}"
                )
            object.__setattr__(self, "paper", sides)
        object.__setattr__(self, "landscape", bool(self.landscape))
        object.__setattr__(self, "margin", to_number(self.margin, "a margin"))

    def _given(self) -> dict[str, Any]:
        paper: Any = (
            self.paper.lower()
            if isinstance(self.paper, str)
            else {"own": {"width": self.paper[0], "height": self.paper[1]}}
        )
        return {"paper": paper, "landscape": self.landscape, "margin": self.margin}

    @classmethod
    def _of(cls, kept: dict[str, Any]) -> Page:
        paper = kept["paper"]
        names = {name.lower(): name for name in get_args(PaperName)}
        size = names[paper] if isinstance(paper, str) else (paper["own"]["width"], paper["own"]["height"])
        return Page(size, kept["landscape"], kept["margin"])


@dataclass(frozen=True)
class Frame:
    """A line around an item: its width in points, from 0 to 20, and its colour."""

    width: float = 0.5
    colour: str = INK

    def __post_init__(self) -> None:
        object.__setattr__(self, "width", to_number(self.width, "the width of a frame"))
        to_colour(self.colour)


@dataclass(kw_only=True)
class Item:
    """What every item has: its rectangle on the page, the left, top, width and height in millimetres from the top left, and
    optionally a frame around it and a background under it, as #rrggbb or #rrggbbaa."""

    rectangle: tuple[float, float, float, float]
    frame: Frame | None = None
    background: str | None = None

    def _given(self, kind: str, content: dict[str, Any]) -> dict[str, Any]:
        if not isinstance(self.rectangle, tuple | list) or len(self.rectangle) != 4:
            raise TypeError(f"the rectangle of an item is its left, top, width and height, and not {self.rectangle!r}")
        x, y, width, height = (to_number(side, "a side of an item") for side in self.rectangle)
        given: dict[str, Any] = {"x": x, "y": y, "width": width, "height": height}
        if self.frame is not None:
            if not isinstance(self.frame, Frame):
                raise TypeError(f"a frame is a geotiffy.Frame, and not {type(self.frame).__name__}")
            given["frame"] = {"width": self.frame.width, "colour": to_colour(self.frame.colour)}
        if self.background is not None:
            given["background"] = to_colour(self.background)
        given[kind] = content
        return given


@dataclass(frozen=True)
class Marks:
    """Where another map item lies, drawn on a map item as the rectangle that map shows: a map that locates it.

    map: the other map item, by its name.
    colour: of the line, as #rrggbb or #rrggbbaa.
    width: of the line, in points, from 0 to 20.
    """

    map: str
    colour: str = MARKS
    width: float = 1.5

    def __post_init__(self) -> None:
        if not isinstance(self.map, str):
            raise TypeError(f"marks name a map item by its name, a str, and not {type(self.map).__name__}")
        to_colour(self.colour)
        object.__setattr__(self, "width", to_number(self.width, "the width of marks"))


@dataclass(kw_only=True)
class MapItem(Item):
    """A part of the map, of one of three places: `view`, 1 or 2, as the window keeps that view, from above or in 3D, with its
    map theme; a `bookmark` by its name, seen from above or with its camera when it was kept in 3D; or an `area`, the west,
    south, east and north of a rectangle in the coordinates of the map, seen from above.

    name: what the other items name it by.
    theme: a map theme of the project to draw it as, in the place of that of the view.
    scale: 25000 to draw it at 1:25,000 at the middle of its place. Without it, the place fills the item.
    grid: lines of equal coordinates over it, as the decorations draw them.
    follows: in a layout with an atlas, the room in percent, from 0 to 500, that it leaves around the feature of each page,
        which it shows in the place of its own: at its scale, only centred on it. One map item of a layout at most.
    marks: where another map item lies, as a rectangle over this one.
    """

    name: str = "Map 1"
    view: int | None = None
    bookmark: str | None = None
    area: tuple[float, float, float, float] | None = None
    theme: str | None = None
    scale: float | None = None
    grid: MapGrid | None = None
    follows: float | None = None
    marks: Marks | None = None

    def _content(self) -> dict[str, Any]:
        places = [place for place in (self.view, self.bookmark, self.area) if place is not None]
        if len(places) != 1:
            raise ValueError("a map item shows one place: a view, a bookmark or an area")
        place: dict[str, Any]
        if self.view is not None:
            place = {"view": int(self.view)}
        elif self.bookmark is not None:
            place = {"bookmark": str(self.bookmark)}
        else:
            if not isinstance(self.area, tuple | list) or len(self.area) != 4:
                raise TypeError(f"an area is its west, south, east and north, and not {self.area!r}")
            west, south, east, north = (to_number(side, "a side of an area") for side in self.area)
            place = {"area": {"west": west, "south": south, "east": east, "north": north}}
        content: dict[str, Any] = {"name": str(self.name), "place": place}
        if self.theme is not None:
            content["theme"] = str(self.theme)
        if self.scale is not None:
            content["scale"] = to_number(self.scale, "a scale")
        if self.grid is not None:
            if not isinstance(self.grid, MapGrid):
                raise TypeError(f"a grid is a geotiffy.MapGrid, and not {type(self.grid).__name__}")
            content["grid"] = {key: value for key, value in vars(self.grid).items() if value is not None}
        if self.follows is not None:
            content["follows"] = to_number(self.follows, "the room around the feature a map follows")
        if self.marks is not None:
            if not isinstance(self.marks, Marks):
                raise TypeError(f"marks are a geotiffy.Marks, and not {type(self.marks).__name__}")
            content["marks"] = {
                "map": self.marks.map,
                "colour": to_colour(self.marks.colour),
                "width": self.marks.width,
            }
        return content


@dataclass(kw_only=True)
class LegendItem(Item):
    """What the colours of the layers of a map item stand for, under the names of their groups, in columns.

    title: above the layers; none when empty.
    left_out: layers of the project that it does not list, though the map shows them.
    """

    map: str = "Map 1"
    title: str = "Legend"
    columns: int = 1
    left_out: Iterable[Layer] = field(default_factory=list)


@dataclass(kw_only=True)
class ScaleBarItem(Item):
    """A bar of a round length on the ground, in the middle of a map item: metres and kilometres, feet and miles, or nautical
    miles."""

    map: str = "Map 1"
    units: Units = "metric"

    def __post_init__(self) -> None:
        one_of(self.units, Units, "the units of a scale bar are")


@dataclass(kw_only=True)
class NorthArrowItem(Item):
    """An arrow that points to the north of a map item: true north, or grid north, up along the lines of the map's own grid."""

    map: str = "Map 1"
    north: North = "true"

    def __post_init__(self) -> None:
        one_of(self.north, North, "the north of an arrow is")


@dataclass(kw_only=True)
class TextItem(Item):
    """Lines of text, with fields filled in when the page is printed: {date} (the computer's date, as 2026-12-25),
    {project} (the name of the project's file), and {scale} (as 1:25,000) and {crs} of a map item.

    size: in points, from 1 to 500.
    map: the map item of {scale} and {crs}, by its name. Without it, the first.
    """

    text: str
    size: float = 12.0
    align: Align = "left"
    colour: str = INK
    map: str | None = None

    def __post_init__(self) -> None:
        if not isinstance(self.text, str):
            raise TypeError(f"a text is a str, and not {type(self.text).__name__}")
        one_of(self.align, Align, "a text is aligned")
        to_colour(self.colour)


@dataclass(kw_only=True)
class PictureItem(Item):
    """A PNG or JPEG file, fitted into the item, in its middle."""

    file: Path | str


AnyItem: TypeAlias = MapItem | LegendItem | ScaleBarItem | NorthArrowItem | TextItem | PictureItem


@dataclass(frozen=True)
class Atlas:
    """A page for each feature of a vector layer of the project: a map item that `follows` shows the feature, the others are
    drawn as `others` says, and texts fill in {feature.COLUMN}, {page} and {pages}.

    layer: a vector layer of the project.
    where: an expression that chooses the features, as `Vector.select` takes it. Without it, all of them. A feature without
        a place has no page.
    order: the column the pages are in the order of. Without it, that of the file.
    descending: the highest first.
    others: the other features of the layer, "faded", drawn as "styled", or "hidden".
    """

    layer: Layer
    where: str | None = None
    order: str | None = None
    descending: bool = False
    others: Others = "faded"

    def __post_init__(self) -> None:
        for value, what in ((self.where, "the expression of an atlas"), (self.order, "the column of its order")):
            if value is not None and not isinstance(value, str):
                raise TypeError(f"{what} is a str, and not {type(value).__name__}")
        object.__setattr__(self, "descending", bool(self.descending))
        one_of(self.others, Others, "the other features of an atlas are")


@dataclass
class Layout:
    """A page to print, with its items, drawn in their order, the first at the bottom. A project keeps it under a name in
    `layouts`, and `Project.print` prints it.

    project.layouts["Site"] = geotiffy.Layout(geotiffy.Page("A4", landscape=True), [
        geotiffy.MapItem(rectangle=(10, 10, 200, 190), view=1, scale=25000),
        geotiffy.LegendItem(rectangle=(220, 10, 67, 100)),
        geotiffy.TextItem(rectangle=(220, 180, 67, 20), text="{project}, {date}"),
    ])

    atlas: a page for each feature of a layer, as `Atlas` says.
    """

    page: Page = field(default_factory=Page)
    items: list[AnyItem] = field(default_factory=list)
    atlas: Atlas | None = None

    def __post_init__(self) -> None:
        self.items = list(self.items)

    def __repr__(self) -> str:
        return f"<geotiffy.Layout: {len(self.items)} items on {self.page}>"

    def _given(self, name: str, layers: list[Layer]) -> str:
        """As the engine takes it: the layers by their places, and the files by their whole names."""
        if not isinstance(self.page, Page):
            raise TypeError(f"a page is a geotiffy.Page, and not {type(self.page).__name__}")
        items = []
        for item in self.items:
            if isinstance(item, MapItem):
                items.append(item._given("map", item._content()))
            elif isinstance(item, LegendItem):
                places = []
                for layer in item.left_out:
                    place = next((place for place, kept in enumerate(layers) if kept is layer), None)
                    if place is None:
                        raise ValueError(f"a legend leaves out {layer!r}, which is not a layer of the project")
                    places.append(place)
                content = {
                    "map": str(item.map),
                    "title": str(item.title),
                    "columns": int(item.columns),
                    "left_out": places,
                }
                items.append(item._given("legend", content))
            elif isinstance(item, ScaleBarItem):
                items.append(item._given("scale_bar", {"map": str(item.map), "units": item.units}))
            elif isinstance(item, NorthArrowItem):
                items.append(item._given("north_arrow", {"map": str(item.map), "north": item.north}))
            elif isinstance(item, TextItem):
                content = {"text": item.text, "size": to_number(item.size, "the size of a text"), "align": item.align}
                content["colour"] = to_colour(item.colour)
                if item.map is not None:
                    content["map"] = str(item.map)
                items.append(item._given("text", content))
            elif isinstance(item, PictureItem):
                items.append(item._given("picture", {"file": os.path.abspath(os.fspath(item.file))}))
            else:
                raise TypeError(f"a layout holds items such as a geotiffy.MapItem, and not {type(item).__name__}")
        given: dict[str, Any] = {"name": str(name), "page": self.page._given(), "items": items}
        if self.atlas is not None:
            if not isinstance(self.atlas, Atlas):
                raise TypeError(f"an atlas is a geotiffy.Atlas, and not {type(self.atlas).__name__}")
            place = next((place for place, kept in enumerate(layers) if kept is self.atlas.layer), None)
            if place is None:
                raise ValueError(f"an atlas is of {self.atlas.layer!r}, which is not a layer of the project")
            atlas: dict[str, Any] = {"layer": place, "others": self.atlas.others}
            if self.atlas.where is not None:
                atlas["only"] = self.atlas.where
            if self.atlas.order is not None:
                atlas["order"] = self.atlas.order
            if self.atlas.descending:
                atlas["descending"] = True
            given["atlas"] = atlas
        return json.dumps(given)

    @classmethod
    def _of(cls, text: str, layers: list[Layer]) -> tuple[str, Layout]:
        """Its name, and the layout, from what the engine gives."""
        kept = json.loads(text)
        items: list[AnyItem] = []
        for about in kept["items"]:
            frame = about.get("frame")
            background = about.get("background")
            common: dict[str, Any] = {
                "rectangle": (about["x"], about["y"], about["width"], about["height"]),
                "frame": None if frame is None else Frame(frame["width"], colour_text(frame["colour"])),
                "background": None if background is None else colour_text(background),
            }
            if "map" in about:
                content = about["map"]
                place = content["place"]
                area = place.get("area")
                grid = content.get("grid")
                marks = content.get("marks")
                items.append(
                    MapItem(
                        **common,
                        name=content["name"],
                        view=place.get("view"),
                        bookmark=place.get("bookmark"),
                        area=None if area is None else (area["west"], area["south"], area["east"], area["north"]),
                        theme=content.get("theme"),
                        scale=content.get("scale"),
                        grid=None if grid is None else MapGrid(**grid),
                        follows=content.get("follows"),
                        marks=None
                        if marks is None
                        else Marks(marks["map"], colour_text(marks["colour"]), marks["width"]),
                    )
                )
            elif "legend" in about:
                content = about["legend"]
                left_out = [layers[place] for place in content.get("left_out", [])]
                items.append(
                    LegendItem(
                        **common,
                        map=content["map"],
                        title=content["title"],
                        columns=content["columns"],
                        left_out=left_out,
                    )
                )
            elif "scale_bar" in about:
                content = about["scale_bar"]
                items.append(ScaleBarItem(**common, map=content["map"], units=content["units"]))
            elif "north_arrow" in about:
                content = about["north_arrow"]
                items.append(NorthArrowItem(**common, map=content["map"], north=content["north"]))
            elif "text" in about:
                content = about["text"]
                items.append(
                    TextItem(
                        **common,
                        text=content["text"],
                        size=content["size"],
                        align=content["align"],
                        colour=colour_text(content["colour"]),
                        map=content.get("map"),
                    )
                )
            else:
                items.append(PictureItem(**common, file=about["picture"]["file"]))
        about = kept.get("atlas")
        atlas = None
        if about is not None:
            atlas = Atlas(
                layers[about["layer"]],
                about.get("only"),
                about.get("order"),
                about.get("descending", False),
                about["others"],
            )
        return kept["name"], Layout(Page._of(kept["page"]), items, atlas)


def to_layouts(layouts: dict[str, Layout], layers: list[Layer]) -> list[str]:
    given = []
    for name, layout in layouts.items():
        if not isinstance(layout, Layout):
            raise TypeError(f"a project keeps layouts, and not {type(layout).__name__}: make one with geotiffy.Layout")
        given.append(layout._given(name, layers))
    return given
