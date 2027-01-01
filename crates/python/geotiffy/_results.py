"""What the tools that find numbers return."""

from __future__ import annotations

import pathlib
from dataclasses import dataclass
from typing import Any, Literal

import numpy as np
import numpy.typing as npt

from ._basics import Bounds, Window


@dataclass(frozen=True)
class FileRead:
    """A file that a tool read to make another: its name, without its folders, and how it was made, if it says."""

    name: str
    made_by: MadeBy | None


@dataclass(frozen=True)
class MadeBy:
    """How a file was made, as the tool that made it recorded it when asked to (`record=True`)."""

    program: str
    version: str
    tool: str
    """By the name of its command, such as "calculate"."""
    date: str
    """In UTC, as 2026-12-22T10:31:05Z."""
    settings: dict[str, str]
    """The settings of the tool, in words, in the order it gives them."""
    read: list[FileRead]
    more_read: int
    """How many more files it read than are named, past the first 100."""
    cut: bool
    """Whether older steps were left out here, to keep the record short."""

    @staticmethod
    def of(record: dict[str, Any]) -> MadeBy:
        read = [
            FileRead(file["name"], None if file.get("made_by") is None else MadeBy.of(file["made_by"]))
            for file in record.get("read", [])
        ]
        settings = {setting["name"]: setting["value"] for setting in record.get("settings", [])}
        return MadeBy(
            record["program"],
            record["version"],
            record["tool"],
            record["date"],
            settings,
            read,
            int(record.get("more_read", 0)),
            bool(record.get("cut", False)),
        )


@dataclass(frozen=True)
class MapTiles:
    """The map tiles that `save_tiles` made."""

    levels: dict[int, int]
    """How many tiles each level has. Those without any are left out."""
    bounds: Bounds
    """Where they lie, in degrees of WGS 84."""
    size: int
    """The bytes of all of them together."""

    @property
    def count(self) -> int:
        return sum(self.levels.values())


@dataclass(frozen=True)
class PackedFile:
    """A file of a pack."""

    name: str
    """Its name in the pack, with forward slashes: "files/hills.tif"."""
    source: pathlib.Path
    """Where it was read."""
    size: int
    """Its bytes."""


@dataclass(frozen=True)
class Pack:
    """What `Project.pack` wrote, or what `Project.pack_list` says it would."""

    files: list[PackedFile]
    """The files of the layers, of the layouts and of the findings, as they are in the pack."""
    notes: list[str]
    """What is not in the pack, such as basemaps, and what the photos of findings say of themselves."""
    size: int
    """The bytes of all that the pack holds."""
    project: str | None = None
    """The name of the project in the pack. `None` when nothing was written."""
    report: str | None = None
    """The name of the report of the findings in the pack, when one was asked for."""
    csv: str | None = None
    """The name of the table of the findings in the pack, when the report was asked for."""


@dataclass(frozen=True)
class Stats:
    """What the values of a band amount to. The last four are `None` without any data."""

    pixels: int
    pixels_with_data: int
    lowest: float | None
    highest: float | None
    mean: float | None
    standard_deviation: float | None
    """Of the values as they are: divided by their number, as numpy does it."""


@dataclass(frozen=True, eq=False)
class Histogram:
    """How many pixels have values in each of some equal steps."""

    edges: npt.NDArray[np.float64]
    """One more than there are steps. A value on an edge counts for the step that begins there, and the last one for the last."""
    pixels: npt.NDArray[np.uint64]


@dataclass(frozen=True, eq=False)
class ValueCounts:
    """Every value that occurs, in rising order."""

    values: npt.NDArray[np.float64]
    pixels: npt.NDArray[np.uint64]
    areas: npt.NDArray[np.float64]
    """What these pixels cover."""
    in_metres: bool
    """Whether areas are in square metres on the ground. If not, they are in square units of the file."""


@dataclass(frozen=True, eq=False)
class Profile:
    """Places along a line, one for each pixel that it passes and for each of its corners."""

    distances: npt.NDArray[np.float64]
    """From the start, along the line."""
    xs: npt.NDArray[np.float64]
    ys: npt.NDArray[np.float64]
    values: npt.NDArray[np.float64]
    """Of the nearest pixel. NaN where there is no data, and beside the raster."""
    unit: str | None
    in_metres: bool
    """Whether distances are in metres on the ground. If not, they are in units of the file."""


@dataclass(frozen=True)
class SampleSummary:
    """What the differences of the points that could be compared amount to, in the unit of the surface. A difference is the
    height of the surface less that of the point."""

    count: int
    mean: float
    """The offset of the surface from the points."""
    standard_deviation: float
    """From the mean, divided by one less than the count."""
    rmse: float
    mean_absolute: float
    largest: int
    """The point furthest from the surface, counted from 0, the first of several as far."""


@dataclass(frozen=True)
class Hint:
    """What may explain the differences between a surface and the points, as `docs/command-line.md` lists them under
    `sample`."""

    kind: Literal["shift", "geoid", "feet", "outside", "tilt"]
    text: str
    """In plain words, with its numbers."""
    numbers: dict[str, float]
    """Such as the `offset` of a shift, the `geoid` height, the `ratio` of the heights, or the `change` and `bearing` of a
    tilt."""


@dataclass(frozen=True, eq=False)
class Sample:
    """The values at points, and with heights in the points, how far the surface lies from them. NaN where there is none."""

    names: list[str | None]
    """From a column such as "name" or "id", or else the first that holds text."""
    xs: npt.NDArray[np.float64]
    ys: npt.NDArray[np.float64]
    """In the coordinates of the raster."""
    heights: npt.NDArray[np.float64]
    """As surveyed."""
    values: npt.NDArray[np.float64]
    """Of the raster, between the middles of the four pixels around each point, or of the nearest for whole numbers."""
    differences: npt.NDArray[np.float64]
    """The surface less the point: above 0 where the surface lies higher."""
    unit: str | None
    outside: int
    """How many points lie beside the raster, on pixels without data, and have no height."""
    on_no_data: int
    without_height: int
    summary: SampleSummary | None
    """`None` when no point could be compared."""
    hints: list[Hint]


@dataclass(frozen=True)
class RouteClearance:
    """How far a line is above a surface at its lowest. What is about that place is `None` when nothing of the line could be
    checked."""

    name: str
    clearance: float | None
    """In metres. Below 0 where the line is below the ground."""
    place: tuple[float, float] | None
    """Where that is, in the coordinates of the raster."""
    along: float | None
    """How far that is from the start of the line."""
    height: float | None
    ground: float | None
    """The heights of the line and of the ground there, in metres, counted from what the surface counts from."""
    length: float
    """On the ground, without climbs."""
    without_ground: float
    """How much of the length was not checked, since the surface has no height there."""
    without_height: float
    """How much of it was not checked, since the line has no height there."""
    follows_ground: bool
    """Whether it follows the ground, so that it is as far above it as it was planned."""


@dataclass(frozen=True)
class Clearance:
    """How far lines are above a surface."""

    routes: list[RouteClearance]
    """One for each feature with lines, in the order of the file."""
    in_metres: bool
    """Whether lengths along the lines are in metres, or else in the units of the raster. Heights always are."""
    every: float
    """How far apart the places are at which the ground was looked at, at the most, in the units of the raster."""
    notes: list[str]
    """What the result takes for granted, such as where the drone takes off."""


@dataclass(frozen=True, eq=False)
class LineOfSight:
    """The line from an eye above the first corner of a line to the top of what stands above its last, and where the ground
    hides one from the other."""

    profile: Profile
    """The heights along the line."""
    line: npt.NDArray[np.float64]
    """The height of the line at each place of the profile. When the file has a coordinate system, it lies lower towards its
    middle by as much as the earth curves between its ends, with light bent a little by the air, as `viewshed` has it."""
    eye: float
    target: float
    """The heights of the eye and of the top of what it looks at."""
    hidden: list[tuple[float, float]]
    """From where to where along the profile the ground rises above the line."""

    @property
    def seen(self) -> bool:
        """Whether the eye sees the top of what it looks at: the ground nowhere rises above the line."""
        return not self.hidden


@dataclass(frozen=True)
class Viewshed:
    """What can be seen from an eye. Its place is in the coordinates of the place given."""

    eye: tuple[float, float]
    ground: float
    """The height of the ground under the eye."""
    eye_height: float
    """How high the eye is above the ground, in the unit of the heights."""
    target_height: float
    """How high what is looked at stands above the ground. Ground counts as seen where a thing that high is seen."""
    as_far_as: float | None
    """How far the eye looks, in metres on the ground, or in units of the file without a coordinate system. None for the whole
    file."""
    seen_area: float
    unseen_area: float
    """Of the ground that the eye looks over: what is seen and what is not."""
    unit: str | None
    """That of the heights."""
    in_metres: bool
    """Whether areas are in square metres on the ground. If not, they are in square units of the file."""
    reduction: int
    """How many pixels each cell that it was worked out on spans across and down: 1 at full detail, more when the eye looks
    over too much ground for that."""


@dataclass(frozen=True)
class Flow:
    """What filling the hollows of a layer and following its water found."""

    raised: int
    """How many pixels filling raised."""
    deepest: float
    """The most that a pixel was raised, in the unit of the heights."""
    largest_drained: float | None
    """The largest area that drains through one pixel, when the drained area was asked for."""
    unit: str | None
    """That of the heights."""
    in_metres: bool
    """Whether areas are in square metres on the ground. If not, they are in square units of the file."""
    tiles: int
    """How many tiles the layer was worked out in."""
    stream_area: float | None
    """The least area that streams drain, in hectares, when streams or basins were asked for."""
    stream_lines: int | None
    """How many lines of streams were written."""
    highest_order: int | None
    """The highest order of a stream (Strahler)."""
    basin_count: int | None
    """How many basins there are."""
    outline_count: int | None
    """How many polygons were drawn around them."""


@dataclass(frozen=True)
class HollowOnTheWay:
    """A hollow on the way of water. Water gathers in it, and runs on over it once it is full. Its place is in the coordinates
    of the place given."""

    deepest: tuple[float, float]
    """Its deepest place."""
    depth: float
    """How deep it is there, in the unit of the heights."""
    level: float
    """The height of its water when it is full."""
    area: float
    """Under its water when it is full."""
    along: float
    """How far along the way the water reaches it."""
    whole: bool
    """Whether all of it was measured. If not, it is at least as deep and as large."""


@dataclass(frozen=True)
class Downhill:
    """The way that water takes from a place to where it leaves the file, from the middle of one pixel to that of the next.
    Places are in the coordinates of the place given, and lengths on the ground."""

    line: list[tuple[float, float]]
    along: list[float]
    """How far along the way each point of the line lies."""
    length: float
    start_height: float
    end_height: float
    drop: float
    """How much lower it ends than it starts, in the unit of the heights."""
    outlet: Literal["edge", "no data"]
    """Off the edge of the file, or into ground without heights."""
    hollows: list[HollowOnTheWay]
    """Those at least as deep as asked, in the order that water reaches them: it gathers in the first."""
    unit: str | None
    """That of the heights."""
    in_metres: bool
    """Whether lengths are in metres and areas in square metres on the ground. If not, they are in units of the file."""


@dataclass(frozen=True)
class Watershed:
    """The land that drains to a place."""

    outlet: tuple[float, float]
    """The middle of the pixel it drains to, in the coordinates of the place given, which may have been moved onto a stream."""
    moved: float
    """How far the place given was moved, in pixels."""
    area: float
    pixels: int
    in_metres: bool
    """Whether the area is in square metres on the ground. If not, it is in square units of the file."""


@dataclass(frozen=True)
class Zone:
    """What the values inside a zone amount to. Those from `mean` on are `None` without any data."""

    name: str | float
    """What the file with polygons calls it, or the value that its pixels have in the other raster."""
    pixels: int
    """Those with data."""
    area: float
    area_without_data: float
    """Also where a polygon lies beside the raster."""
    sum: float
    mean: float | None
    lowest: float | None
    highest: float | None
    standard_deviation: float | None
    most_common: float | None
    """Of whole numbers, and the lowest one when there are several."""
    in_metres: bool
    """Whether areas are in square metres on the ground. If not, they are in square units of the file."""
    values: list[ZoneValue] | None = None
    """How much of the zone each value covers, from the lowest value up, when `zones(values=True)` asked for it."""


@dataclass(frozen=True)
class ZoneValue:
    """How much of a zone one value covers."""

    value: float
    pixels: int
    area: float
    percent: float
    """Of the zone's area with data."""


@dataclass(frozen=True)
class Between:
    """What lies between two heights of a surface, everywhere in it."""

    lower: float
    upper: float
    area: float
    """Where the heights lie from the lower one to the upper one."""
    above_lower: float | None
    """What lies above the lower height, as `volume(lower)` finds it. None when the values are in a unit that is not one of
    length."""
    below_upper: float | None
    """What is missing below the upper height, as `volume(upper)` finds it."""
    in_metres: bool
    """Whether volumes are in cubic metres and areas in square metres on the ground. If not, they are in units of the file."""


@dataclass(frozen=True, eq=False)
class WaterCurve:
    """The area and the volume under the water at evenly spaced levels, from the bottom of a hollow up to the water, or to the
    height at which it spills over when that is higher. Empty when the water has no depth."""

    levels: npt.NDArray[np.float64]
    areas: npt.NDArray[np.float64]
    volumes: npt.NDArray[np.float64]


@dataclass(frozen=True)
class Water:
    """The water of a hollow: what it holds up to a level. It is not a flood: no rain, no flow and no time. Places are in the
    coordinates of the place given."""

    ground: float
    """The height of the ground at the place given."""
    bottom: tuple[float, float]
    """Where the water from the place gathers: the lowest point of the hollow."""
    bottom_height: float
    spill: tuple[float, float]
    """Where the hollow spills over."""
    spill_height: float
    """The height at which it spills over."""
    outlet: Literal["pass", "edge", "no data"]
    """Over a pass into lower ground, off the edge of the file, or into ground without heights."""
    holds_water: bool
    """Whether the hollow holds the water up to the place given, at least as deep as asked. If not, water from the place runs out
    at the spill, and the water is what it fills on its way."""
    level: float
    """The height of the water."""
    area: float
    volume: float
    deepest: float
    """The greatest depth, in the unit of the heights. 0 without water."""
    mean_depth: float | None
    """In the unit of the heights. None without water."""
    unit: str | None
    """That of the heights."""
    in_metres: bool
    """Whether volumes are in cubic metres and areas in square metres on the ground. If not, they are in units of the file."""
    reduction: int
    """How many pixels each cell that the water was worked out on spans across and down: 1 at full detail, more when the water
    reaches too much ground for that."""
    curve: WaterCurve


@dataclass(frozen=True)
class Pond:
    """A place where water stands once enough rain has run there. Places are in the coordinates of the raster."""

    number: int
    """From 1, the one that holds the most first."""
    place: Literal["ground", "building", "roof"]
    """On the ground, against a building, which is within half a metre of one, or on a roof."""
    deepest: tuple[float, float]
    depth: float
    """At its deepest, in the unit of the heights."""
    level: float
    """The height of the water once it is full."""
    area: float
    volume: float
    drains: float
    """The area that drains into it and through it, its own included."""
    spill: tuple[float, float]
    """Where it runs over."""
    unseen: float
    """How much of its area the survey has not seen, from 0 to 1: under trees, or within 2 m of the edge of the survey."""
    held_by: Literal["step", "rise"] | None
    """What holds the water where it runs over: an edge, such as a kerb or the next slab, or ground that rises gently. None where
    that was not seen."""
    rise: float | None
    """How much that rises, in metres: the edge at once, or the ground over the last half metre."""
    after_rain: PondAfterRain | None = None
    """What stands in it after the rain, when `ponds` was asked for some. All else here is as when it is full."""
    seen: PondSeen | None = None
    """What was seen there on site, when `ponds` was given a layer that says so for the place of this pond."""


@dataclass(frozen=True)
class PondSeen:
    """What somebody saw on site at a pond."""

    state: Literal["confirmed", "not there"] | None
    """Whether water was found there. None when nobody said."""
    measured: float | None
    """How deep the water was, in the unit of the heights."""
    on_path: bool
    """People walk there, so that ice is a danger."""
    note: str


@dataclass(frozen=True)
class PondAfterRain:
    """What stands in a pond after some rain."""

    volume: float
    share: float
    """How much of what the pond holds that is, from 0 to 1."""
    depth: float
    """At its deepest, in the unit of the heights. That can be another place than when the pond is full."""
    area: float
    """Under water, in one place or in several, until these become one."""


@dataclass(frozen=True)
class Rain:
    """What became of some rain. What `fell` is the sum of `soaked`, `left`, `stands` and `elsewhere`, all of them volumes."""

    millimetres: float
    soaks: float
    """How much of the rain on soft ground soaks in, in percent, as it was asked for."""
    fell: float
    """On all of the surface that has heights."""
    soaked: float
    left: float
    """Over the edge, into a drain, or into ground without heights."""
    stands: float
    """In the ponds."""
    elsewhere: float
    """In the hollows that are smaller than asked."""


@dataclass(frozen=True)
class Ponds:
    """Every place where water stands on a surface, full: a look at the shape of the ground, and no study of its drainage."""

    ponds: list[Pond]
    smaller: int
    """How many were left out since they are smaller than asked."""
    unit: str | None
    """That of the heights."""
    in_metres: bool
    """Whether volumes are in cubic metres and areas in square metres on the ground. If not, they are in units of the file."""
    rain: Rain | None = None
    """What became of the rain, when there was some."""
    not_found: int = 0
    """How many places of the layer that says what was seen on site lie in no pond."""


@dataclass(frozen=True)
class Volume:
    """What lies between a surface and its base."""

    name: str | None
    """What the file with polygons calls the outline."""
    above: float
    below: float
    """What is missing where the surface lies below the base. Not negative."""
    net: float
    """The first without the second."""
    area: float
    area_without_data: float
    base: tuple[float, float] | None
    """The lowest and the highest place of the base, in the unit of the surface."""
    outline_with_data: float | None
    """How much of the outline, from 0 to 1, has the heights that the base follows from."""
    in_metres: bool
    """Whether volumes are in cubic metres and areas in square metres on the ground. If not, they are in units of the file."""
    above_tonnes: float | None = None
    """With a density: what lies above the base, in tonnes. So too `below_tonnes` and `net_tonnes`."""
    below_tonnes: float | None = None
    net_tonnes: float | None = None


@dataclass(frozen=True)
class LargestDifference:
    """The difference furthest from zero, and the pixel of the first file where it is."""

    difference: float
    column: int
    row: int
    x: float | None
    """The middle of the pixel that was compared, in the coordinates of the first file. It is smaller if the other is finer."""
    y: float | None


@dataclass(frozen=True)
class BandComparison:
    """One band of two files, where both lie. Differences are the second file less the first."""

    same: bool
    pixels: int
    """Those with data in both."""
    different: int
    """Those of them whose values lie further apart than the tolerance."""
    only_first: int
    """Those with data in the first file alone."""
    only_second: int
    mean: float | None
    """Of the differences. `None` when no pixel has data in both."""
    root_mean_square: float | None
    largest: LargestDifference | None
    """`None` when there is no difference at all."""


@dataclass(frozen=True)
class Comparison:
    """Whether two files hold the same."""

    same: bool
    """The same grid, coordinate system and number of bands, with all values within the tolerance."""
    same_size: bool
    same_place: bool
    same_crs: bool
    same_number_of_bands: bool
    obstacle: str | None
    """Why there are no values to compare, such as files that do not overlap."""
    resampled: bool
    """Whether the pixels of one file had to be brought onto those of the other."""
    bands: list[BandComparison]

    def __bool__(self) -> bool:
        raise TypeError("a comparison is neither true nor false: ask for `same`")


@dataclass(frozen=True)
class Contours:
    """The lines that were drawn."""

    lines: int
    lowest: float
    highest: float
    left_out: int = 0
    """The rings shorter than the shortest to keep."""


@dataclass(frozen=True)
class Polygonized:
    """The polygons that were drawn."""

    count: int
    left_out: int
    """Those smaller than the smallest to keep."""


@dataclass(frozen=True)
class Shift:
    """What a surface is moved by to lie on another of the same ground."""

    east: float
    north: float
    """Towards the east and the north, in `unit`."""
    unit: str | None
    """That of the coordinate system, such as "metre"."""
    across: float
    down: float
    """The same in pixels of the surface: across, and down its rows."""
    samples: int
    """The parts compared that have relief enough to tell."""
    agreeing: int
    """Those of them that agree on the shift."""
    spread: float
    """How far those lie from the shift, on average, in pixels."""


@dataclass(frozen=True)
class CutAndFill:
    """How much was taken away and added between two surveys of the same ground. Volumes and areas are not negative: in cubic
    and square metres when `in_metres`, otherwise a height counts as it is, and areas are in square units of the raster."""

    cut: float
    fill: float
    """Where the ground was lowered and raised by as much as is not ignored, or more."""
    cut_area: float
    fill_area: float
    largest_cut: float | None
    largest_fill: float | None
    """The most that it was lowered and raised anywhere, in the unit of the heights of the later survey."""
    ignored_cut: float
    ignored_fill: float
    ignored_area: float
    """What changed by less, and is left out. Ground that did not change at all is in that area too."""
    area_without_data: float
    """Where one of them has no data."""
    in_metres: bool

    @property
    def net(self) -> float:
        """What was added less what was taken away."""
        return self.fill - self.cut

    name: str | None = None
    """Of the polygon that it is the change inside of."""
    within: tuple[CutAndFill, ...] = ()
    """The change inside each polygon, when `cut_and_fill` was given some."""


@dataclass(frozen=True)
class ChangedArea:
    """A patch of cut or of fill whose pixels touch each other."""

    number: int
    """From 1 on, the largest volume first."""
    change: Literal["cut", "fill"]
    pixels: int
    area: float
    volume: float
    largest: float
    """The most that it was lowered or raised, in the unit of the heights of the later survey."""
    bounds: Bounds
    """Where it lies, in the coordinates of the later survey."""


@dataclass(frozen=True, eq=False)
class Section:
    """A section across a line, square to it on the ground, with places from its left end to its right one, looking along the
    line."""

    along: float
    """How far along the line it lies."""
    x: float
    y: float
    """Where it crosses the line."""
    left: tuple[float, float]
    right: tuple[float, float]
    """Its ends."""
    offsets: npt.NDArray[np.float64]
    """How far to the right of the line each place lies, negative to its left."""
    xs: npt.NDArray[np.float64]
    ys: npt.NDArray[np.float64]
    values: npt.NDArray[np.float64]
    """One row for each surface, in their order, with the value of the nearest pixel at each place. NaN where there is no data,
    and beside a surface."""
    cut_area: float | None
    fill_area: float | None
    """With two surfaces, the area of the section where the second lies below the first and where above it, as drawn."""
    without_data: float | None
    """With two surfaces, how much of its width one of them has no data on."""
    cut_to_next: float | None
    fill_to_next: float | None
    """With two surfaces, the volumes between it and the next, the mean of their areas times the distance between them.
    `None` for the last."""


@dataclass(frozen=True)
class SectionVolumes:
    """The cut and fill of the second surface against the first along all sections, from the sections and, as a check, from
    every pixel in the strip that they cover. The two differ where the ground changes sharply between sections."""

    cut: float
    fill: float
    grid_cut: float
    grid_fill: float

    @property
    def net(self) -> float:
        """What was added less what was taken away, from the sections."""
        return self.fill - self.cut


@dataclass(frozen=True, eq=False)
class Sections:
    """Sections across a line, at even distances along it and one at its end."""

    sections: list[Section]
    length: float
    """Of the line."""
    in_metres: bool
    """Whether distances, areas and volumes are in metres on the ground. If not, they are in units of the first file."""
    units: list[str | None]
    """Of the values of each surface."""
    crossing: list[tuple[int, int]]
    """Pairs of sections, counted from 0, that cross each other where the line bends sharply for their width."""
    volumes: SectionVolumes | None
    """With two surfaces."""


@dataclass(frozen=True)
class ChangedAreas:
    """The areas of cut and fill that were written, with the totals."""

    totals: CutAndFill
    areas: list[ChangedArea]
    left_out: int
    """The areas of fewer pixels than the smallest, which were not numbered. The totals count them."""
    left_out_cut: float
    left_out_fill: float
    """Their volumes."""


@dataclass(frozen=True)
class LinedUp:
    """The lined up copy that was written."""

    shift: Shift
    higher_by: float | None
    """How much higher the surface lay than the other on the unchanged ground, which was taken off the heights of the copy."""
    unchanged_pixels: int | None
    """The pixels of unchanged ground that the heights were compared on."""


@dataclass(frozen=True)
class TakenOff:
    """What was taken off a surface to get the bare ground."""

    pixels: int
    empty: int
    """Those of them that have no data now."""
    kept: int = 0
    """The pixels of buildings, which stayed as they were. 0 unless `keep_buildings` was asked for."""


@dataclass(frozen=True)
class Damage:
    """A block that cannot be read, or whose checksum is wrong."""

    band: int | None
    """Counted from 1. `None` when the block holds all bands."""
    overview: int
    """0 for the band itself, 1 for its first overview, and so on."""
    in_mask: bool
    window: Window
    """Its pixels, in the band or the overview."""
    message: str


@dataclass(frozen=True)
class Check:
    """What reading every block of a file showed."""

    blocks: int
    damaged: int
    damage: list[Damage]
    """The first 100 damaged blocks."""


def arrays(found: dict[str, Any]) -> dict[str, Any]:
    """With lists as arrays."""
    kinds = {"pixels": np.uint64}
    return {
        name: np.array(value, kinds.get(name, np.float64)) if isinstance(value, list) else value
        for name, value in found.items()
    }
