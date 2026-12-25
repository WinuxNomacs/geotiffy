"""What lies over a map to read it by: a scale bar, a north arrow, a grid, a title and a note."""

from __future__ import annotations

import json
import math
import operator
from dataclasses import dataclass
from typing import Any, Literal, TypeAlias, get_args

DecorationPlace: TypeAlias = Literal["top-left", "top", "top-right", "bottom-left", "bottom", "bottom-right"]
"""Where a decoration goes: a corner of the map, or the middle of its top or bottom edge."""

Units: TypeAlias = Literal["metric", "imperial", "nautical"]
North: TypeAlias = Literal["true", "grid"]
DegreesWritten: TypeAlias = Literal["decimal", "minutes"]

LONGEST_CAPTION = 500


def one_of(value: object, allowed: Any, what: str) -> str:
    words = get_args(allowed)
    if value not in words:
        listed = ", ".join(words[:-1]) + f" or {words[-1]}"
        raise ValueError(f"{what} {listed}, and not {value!r}")
    return str(value)


@dataclass(frozen=True)
class ScaleBar:
    """A bar of a round length on the ground, in the middle of the view."""

    units: Units = "metric"
    """Metres and kilometres, feet and miles, or nautical miles."""
    place: DecorationPlace = "bottom-left"

    def __post_init__(self) -> None:
        one_of(self.units, Units, "the units of a scale bar are")
        one_of(self.place, DecorationPlace, "a place is")


@dataclass(frozen=True)
class NorthArrow:
    """An arrow that points north."""

    north: North = "true"
    """True north, where the meridians meet, or grid north, up along the lines of the map's own grid."""
    place: DecorationPlace = "top-right"

    def __post_init__(self) -> None:
        one_of(self.north, North, "the north of an arrow is")
        one_of(self.place, DecorationPlace, "a place is")


@dataclass(frozen=True)
class MapGrid:
    """Lines of equal coordinates over the map, with the coordinates along its left and bottom edges."""

    epsg: int | None = None
    """The EPSG code of their coordinate system: 4326 for degrees. Without it, that of the map."""
    spacing: float | None = None
    """How far apart they are, in the units of their system. Without it, as suits the view."""
    crosses: bool = False
    """Small crosses where the lines meet, in the place of the lines."""
    degrees: DegreesWritten = "decimal"
    """How degrees are written: as decimal ones, or with minutes and seconds."""
    coordinates: bool = True
    """The coordinates along the left and bottom edges."""

    def __post_init__(self) -> None:
        if self.epsg is not None:
            object.__setattr__(self, "epsg", operator.index(self.epsg))
        if self.spacing is not None:
            spacing = float(self.spacing)
            if not (math.isfinite(spacing) and spacing > 0):
                raise ValueError(f"the spacing of a grid is a number above 0, and not {self.spacing!r}")
            object.__setattr__(self, "spacing", spacing)
        one_of(self.degrees, DegreesWritten, "a grid writes degrees as")


@dataclass(frozen=True)
class Caption:
    """A line of text: a title, or a note of who made the map, when and from what."""

    text: str
    place: DecorationPlace | None = None
    """Without it, the top for a title and the bottom left for a note."""

    def __post_init__(self) -> None:
        if not isinstance(self.text, str):
            raise TypeError(f"the text of a title or a note is a str, and not {type(self.text).__name__}")
        if len(self.text) > LONGEST_CAPTION:
            raise ValueError(f"a title or a note is at most {LONGEST_CAPTION} characters, and not {len(self.text)}")
        if self.place is not None:
            one_of(self.place, DecorationPlace, "a place is")


@dataclass
class Decorations:
    """What is drawn over a map, as the panel "Decorations" of the window draws it: each that is not `None`. Those in the same
    place are stacked from the edge: the title, the north arrow, the scale bar and the note. Sizes are in pixels of the picture.

    project.decorations = geotiffy.Decorations(scale_bar=geotiffy.ScaleBar(), grid=geotiffy.MapGrid(epsg=4326), title="Hills")
    """

    scale_bar: ScaleBar | None = None
    north_arrow: NorthArrow | None = None
    grid: MapGrid | None = None
    title: Caption | str | None = None
    """A `Caption`, or its text at the top."""
    note: Caption | str | None = None
    """A `Caption`, or its text at the bottom left."""

    def _given(self) -> str | None:
        """As a project file keeps them, or `None` for none."""
        kept: dict[str, Any] = {}
        for name, kind in [("scale_bar", ScaleBar), ("north_arrow", NorthArrow), ("grid", MapGrid)]:
            item = getattr(self, name)
            if item is None:
                continue
            if not isinstance(item, kind):
                raise TypeError(f"{name} is a geotiffy.{kind.__name__}, and not {type(item).__name__}")
            kept[name] = {key: value for key, value in vars(item).items() if value is not None}
        for name, usual in [("title", "top"), ("note", "bottom-left")]:
            caption = getattr(self, name)
            if caption is None:
                continue
            if isinstance(caption, str):
                caption = Caption(caption)
            if not isinstance(caption, Caption):
                raise TypeError(f"the {name} is a geotiffy.Caption or a str, and not {type(caption).__name__}")
            kept[name] = {"text": caption.text, "place": caption.place or usual}
        return json.dumps(kept) if kept else None

    @classmethod
    def _of(cls, text: str | None) -> Decorations:
        """Those that a project file keeps."""
        kept = json.loads(text) if text is not None else {}

        def caption(name: str) -> Caption | None:
            about = kept.get(name)
            return None if about is None else Caption(about["text"], about["place"])

        def item(name: str, kind: Any) -> Any:
            about = kept.get(name)
            return None if about is None else kind(**about)

        return Decorations(
            scale_bar=item("scale_bar", ScaleBar),
            north_arrow=item("north_arrow", NorthArrow),
            grid=item("grid", MapGrid),
            title=caption("title"),
            note=caption("note"),
        )
