"""The models that lead from heights above the ellipsoid to heights above the sea."""

from __future__ import annotations

from dataclasses import dataclass

from . import _engine


@dataclass(frozen=True)
class HeightModel:
    """A model of how far the sea lies above the ellipsoid, as `height_models` lists them."""

    name: str
    """What `convert_heights` takes, such as "GEOID18"."""
    heights: str
    """The heights that it leads to, such as "NAVD88 height"."""
    epsg: int
    """The EPSG code of those heights, which `convert_heights` takes too."""
    area: str
    """Where it is meant for."""
    accuracy: float | None
    """How far off its publisher says it is, in metres."""
    here: bool
    """Whether it is on this computer: in the package itself, or downloaded before."""
    bytes: int
    """The size of the download, and 0 for a model in the package itself."""
    owner: str
    licence: str


def height_models(longitude: float, latitude: float) -> list[HeightModel]:
    """The models for a place in degrees: those of its country first, then EGM2008 and EGM96, which are in the package.

    [model.name for model in geotiffy.height_models(2.3, 48.8)]         # ["RAF20", "EGM2008", "EGM96"]
    """
    return [HeightModel(*model) for model in _engine.height_models(float(longitude), float(latitude))]


def to_heights(heights: object) -> str:
    """The name of a model, "ellipsoid" or an EPSG code, as the engine takes them."""
    if isinstance(heights, HeightModel):
        return heights.name
    if isinstance(heights, int) and not isinstance(heights, bool):
        return str(heights)
    if isinstance(heights, str):
        return heights
    raise TypeError(f'heights are named by "ellipsoid", a model or an EPSG code, and not by {heights!r}')
