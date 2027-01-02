from __future__ import annotations

from dataclasses import dataclass, field
from typing import Literal

from . import _engine
from ._basics import Path, to_path
from ._crs import AnyCrs, Crs, to_crs
from ._raster import Raster

USUAL_LEVELS = ("Watch", "Repair", "Urgent", "Safety hazard")


@dataclass
class Finding:
    """One thing that was found on a site."""

    x: float
    """Where it is: the easting or longitude, in the coordinates of its file."""
    y: float
    title: str
    kind: str = ""
    """What kind of thing it is, such as "water" or "thermal", in your own words."""
    level: str | None = None
    """How serious it is: one of the levels of its file. Capitals do not count."""
    state: Literal["open", "fixed", "checked again"] = "open"
    to_do: str = ""
    """What is to be done about it."""
    who: str = ""
    """Who does it."""
    measured: float | None = None
    unit: str = ""
    """The unit of the measurement and of the limit, such as "in" or "%"."""
    measured_by: Literal["survey", "site"] = "survey"
    """Where the measurement is from: the survey, or the site, with a tape."""
    limit: float | None = None
    limit_is: Literal["at most", "at least"] = "at most"
    """On which side of the limit the measurement passes."""
    limit_from: str = ""
    """The rule or the document that the limit is from. Which rule holds at a place is yours to say."""
    found: str = ""
    """The day it was found, as "2027-01-31"."""
    note: str = ""
    new_page: bool = False
    """It begins a page of its own in a report."""
    photos: list[str] = field(default_factory=list)
    """The names of its photos, in the folder of photos beside the file."""

    @property
    def passes(self) -> bool | None:
        """Whether the measurement keeps the limit. None without one of the two."""
        if self.measured is None or self.limit is None:
            return None
        return _engine.finding_passes(self.measured, self.limit, self.limit_is)


@dataclass(frozen=True)
class Photo:
    """What a photo says about itself, as `geotiffy.read_photo` reads it."""

    place: tuple[float, float] | None
    """Where it was taken, as longitude and latitude in degrees of WGS 84. None when it does not say."""
    height: float | None
    """How high, in metres, as the camera counts it."""
    direction: float | None
    """Where the camera looked, in degrees from north over east."""
    taken: str
    """When, as "2027-01-31 12:00:00" in the time of the camera, or ""."""
    camera: str
    size: tuple[int, int]
    """Its width and height in pixels, as stored."""
    orientation: int
    """How the stored picture is turned to be seen upright: the orientation of EXIF, 1 for as it is."""


@dataclass(frozen=True)
class PhotoMark:
    """Something drawn on a photo of a finding. Places are fractions of the picture as it is seen upright: across from
    the left and down from the top, each from 0 to 1."""

    kind: Literal["arrow", "circle", "text", "blur"]
    """An arrow from `start`, its tail, to `end`, its tip; the circle or oval that fills the box between two corners;
    text with its top left corner at `start`; or a blur, which hides the box between two corners for good wherever the
    photo is shown."""
    start: tuple[float, float]
    end: tuple[float, float] | None = None
    """The other end or corner. Text has none."""
    words: str = ""
    """What a text says, at most 200 characters."""
    colour: Literal["red", "yellow", "white", "black"] = "red"
    """A blur has none, and is read as "red"."""


def read_photo_marks(photo: Path) -> list[PhotoMark]:
    """The marks on a photo, in the order they were drawn. They are kept in a file beside it, whose name is that of the
    photo with ".marks" behind it: a photo without that file has none."""
    return [PhotoMark(*mark) for mark in _engine.photo_marks(to_path(photo))]  # type: ignore[arg-type]


def write_photo_marks(photo: Path, marks: list[PhotoMark]) -> list[PhotoMark]:
    """Keeps these marks for a photo, in place of those it had, and returns them as they are kept: inside the picture,
    and text on one line. The photo itself is never changed. Without marks, the file beside it goes.

    The report of findings shows the photo with them, and a pack to share writes a photo with a blur anew, with the blur
    in its pixels.
    """
    told: list[tuple[str, tuple[float, float], tuple[float, float] | None, str, str]] = [
        (mark.kind, mark.start, mark.end, mark.words, mark.colour) for mark in marks
    ]
    _engine.keep_marks(to_path(photo), told)
    return read_photo_marks(photo)


def save_marked_photo(photo: Path, path: Path, *, longest: int = 4096, overwrite: bool = False) -> None:
    """Saves a photo with its marks on it as a picture of its own: a JPEG or, when the name ends in ".png", a PNG, no
    longer than `longest` pixels, of which 4096 is the most. It holds pixels and nothing else: not where the photo was
    taken, nor when or with what."""
    _engine.save_marked(to_path(photo), to_path(path), longest, overwrite)


def read_photo(photo: Path) -> Photo:
    """Reads what a photo says about itself. It is a JPEG or PNG picture: HEIC is not read."""
    return Photo(*_engine.photo_facts(to_path(photo)))


def _told(finding: Finding) -> _engine._ToldFinding:
    return (
        (float(finding.x), float(finding.y)),
        (finding.title, finding.kind, finding.level, finding.state),
        (finding.to_do, finding.who),
        (finding.measured, finding.unit, finding.measured_by),
        (finding.limit, finding.limit_is, finding.limit_from),
        (finding.found, finding.note, bool(finding.new_page)),
        list(finding.photos),
    )


def _finding(told: _engine._ToldFinding) -> Finding:
    (x, y), (title, kind, level, state), (to_do, who), measured, limit, (found, note, new_page), photos = told
    return Finding(
        x,
        y,
        title,
        kind,
        level,
        state,  # type: ignore[arg-type]
        to_do,
        who,
        measured[0],
        measured[1],
        measured[2],  # type: ignore[arg-type]
        limit[0],
        limit[1],  # type: ignore[arg-type]
        limit[2],
        found,
        note,
        new_page,
        photos,
    )


class Findings:
    """What was found on a site, kept in one file: a GeoPackage with a layer "findings" of points.

        findings = geotiffy.Findings(crs=32633)
        findings.findings.append(geotiffy.Finding(500010, 4000020, "A step at the joint", level="Urgent"))
        findings.save("site.gpkg")

    `findings` is a list to change as you like, and so is `levels`. What a file cannot hold is said when it is saved.
    """

    crs: Crs | None
    """The coordinate system that the places are in."""
    levels: list[str]
    """How serious a finding can be, in your own words, from the least serious to the most."""
    findings: list[Finding]
    surveyed: str
    """The day of the survey that the findings are from, as "2027-01-31"."""
    equipment: str
    """The drone, the camera and what else was used."""
    conditions: str
    """The weather and the like on that day."""
    not_kept: tuple[str, ...]
    """What the file it was read from holds that is not of findings, which saving does not keep: columns by their names, and
    other tables and layers as "table" and the name."""

    def __init__(self, crs: AnyCrs | None = None, levels: list[str] | None = None) -> None:
        self.crs = None if crs is None else to_crs(crs)
        self.levels = list(USUAL_LEVELS) if levels is None else list(levels)
        self.findings = []
        self.surveyed = ""
        self.equipment = ""
        self.conditions = ""
        self.not_kept = ()

    @classmethod
    def open(cls, path: Path) -> Findings:
        """Reads a file of findings. One that was typed elsewhere needs a column `title` and a point for each finding."""
        findings = cls()
        findings._take(_engine.read_findings(to_path(path)))
        return findings

    def save(self, path: Path, overwrite: bool = False) -> None:
        """Writes them to a GeoPackage, which is read back before it takes the place of a file that is there.

        Afterwards they are as the file keeps them: texts without spaces around them, and levels as the list spells them.
        A finding that you hold is the same one afterwards, so that it can be changed and saved again.
        """
        definition, levels, survey, told = self._whole()
        held = self.findings
        self._take(_engine.write_findings(to_path(path), definition, levels, survey, told, overwrite))
        # The file keeps them in their order.
        for finding, kept in zip(held, self.findings, strict=True):
            vars(finding).update(vars(kept))
        self.findings = held

    def save_report(
        self,
        path: Path,
        file: Path | None = None,
        under: Raster | Path | None = None,
        per_page: Literal[1, 2, "fit"] = "fit",
        title: str = "",
        overwrite: bool = False,
    ) -> None:
        """Writes a report of them as one page for a browser (.html), which prints to PDF from there.

        It starts with their counts, the survey, a map of where they are and a list, and goes on with each finding. `file`
        is the file of findings, whose photos it shows: without it, it names them only. `under` is a raster for the map, or
        the path of one. `per_page` says what a printed page holds: one finding, two, or as many as "fit". A finding whose
        `new_page` is set starts a page whatever it says, and no finding is cut across two pages.
        """
        raster = under.path if isinstance(under, Raster) else None if under is None else to_path(under)
        findings = None if file is None else to_path(file)
        _engine.write_findings_report(self._whole(), to_path(path), findings, raster, str(per_page), title, overwrite)

    def save_csv(self, path: Path, overwrite: bool = False) -> None:
        """Writes them as a table of text for a spreadsheet (.csv), a row for each, with its place in degrees as well.

        A text that a spreadsheet would take for a formula gets an apostrophe in front.
        """
        _engine.write_findings_csv(self._whole(), to_path(path), overwrite)

    def _whole(self) -> tuple[str | None, list[str], tuple[str, str, str], list[_engine._ToldFinding]]:
        definition = None if self.crs is None else self.crs.to_json()
        survey = (self.surveyed, self.equipment, self.conditions)
        return definition, list(self.levels), survey, [_told(finding) for finding in self.findings]

    @staticmethod
    def photo_folder(path: Path) -> str:
        """The folder of the photos of a file of findings, beside it: "site-photos" for "site.gpkg"."""
        return str(_engine.photo_folder(to_path(path)))

    @staticmethod
    def keep_photo(path: Path, photo: Path) -> str:
        """Copies a photo into the folder of photos of the file of findings at `path`, and returns the name of the copy,
        to put into the `photos` of a finding.

        The original stays as it is. A photo that the folder has already is not copied again, and one with the name of
        another picture there gets a number behind its name.
        """
        return _engine.keep_photo(to_path(path), to_path(photo))

    def nearest(self, longitude: float, latitude: float) -> tuple[Finding, float] | None:
        """The finding nearest to a place in degrees of WGS 84, such as that of a photo, and how far it is in metres.

        None without findings, or when they have no coordinate system.
        """
        definition = None if self.crs is None else self.crs.to_json()
        places = [(float(finding.x), float(finding.y)) for finding in self.findings]
        found = _engine.nearest_finding(definition, places, (float(longitude), float(latitude)))
        return None if found is None else (self.findings[found[0]], found[1])

    def _take(self, told: _engine._ToldFindings) -> None:
        crs, levels, (surveyed, equipment, conditions), findings, not_kept = told
        self.crs = None if crs is None else Crs(*crs)
        self.levels = list(levels)
        self.surveyed, self.equipment, self.conditions = surveyed, equipment, conditions
        self.findings = [_finding(finding) for finding in findings]
        self.not_kept = tuple(not_kept)

    def __len__(self) -> int:
        return len(self.findings)

    def __repr__(self) -> str:
        return f"<geotiffy.Findings of {len(self.findings)}>"
