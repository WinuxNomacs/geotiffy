from __future__ import annotations

from dataclasses import dataclass, field
from typing import Literal

from . import _engine
from ._basics import Path, to_path
from ._crs import AnyCrs, Crs, to_crs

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
    """The columns of the file it was read from that are not of findings: saving does not keep them."""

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
        """
        definition = None if self.crs is None else self.crs.to_json()
        survey = (self.surveyed, self.equipment, self.conditions)
        told = [_told(finding) for finding in self.findings]
        self._take(_engine.write_findings(to_path(path), definition, list(self.levels), survey, told, overwrite))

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
