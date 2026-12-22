"""Where water runs from a place, and what drains to one, from the flow of a whole raster that is worked out once."""

from __future__ import annotations

from typing import TYPE_CHECKING

from . import _engine
from ._basics import Path, Progress, to_path
from ._crs import AnyCrs, definition
from ._results import Downhill, Flow, HollowOnTheWay, Watershed

if TYPE_CHECKING:
    from ._raster import Raster


class FlowField:
    """Where water runs over the whole of a raster, worked out once by `Raster.flow_field` and kept to ask about places. It
    keeps what it found in the folder for temporary files, about 9 bytes for each pixel beyond what fits in memory, until it is
    no longer used.

        field = ground.flow_field()
        way = field.downhill((500200, 4980300), path="way.gpkg")
        print(way.length, way.drop, way.hollows[:1])
        print(field.drains_to((500400, 4980100), snap=5).area)
    """

    def __init__(self, raster: Raster, band: int, engine: _engine.FlowField, flow: Flow) -> None:
        self._raster = raster
        self._band = band
        self._engine = engine
        self._flow = flow

    @property
    def flow(self) -> Flow:
        """What filling the hollows and following the water found, as `Raster.flow` finds it."""
        return self._flow

    def downhill(
        self,
        at: tuple[float, float],
        crs: AnyCrs | None = None,
        *,
        least_depth: float = 0.1,
        path: Path | None = None,
        overwrite: bool = False,
        progress: Progress | None = None,
    ) -> Downhill:
        """The way that water takes from a place, along the direction of flow from pixel to pixel, to where it leaves the
        raster: at its edge, or into ground without heights. It runs over hollows as if they were full, and names those it
        crosses: it gathers in the first of them, and runs on once that is full.

        at: the place, with its x and y, in the coordinates of the file or in those of `crs`. The places of the answer are in
            them too.
        least_depth: hollows less deep than this, in the unit of the heights, are passed over without being named. 0 names
            them all.
        path: a GeoJSON, Shapefile or GeoPackage file to write the way into, as a line with its `length` and its `drop`.
            `overwrite` replaces it if it exists.
        """
        if path is None and overwrite:
            raise ValueError("overwrite is for the file of the way, and there is none")
        x, y = at
        written = None if path is None else (to_path(path), overwrite)
        found = _engine.downhill(
            self._raster._engine,
            self._engine,
            (float(x), float(y)),
            definition(crs),
            self._band,
            float(least_depth),
            written,
            progress,
        )
        hollows = [HollowOnTheWay(**hollow) for hollow in found.pop("hollows")]
        return Downhill(**found, hollows=hollows, unit=self._flow.unit)

    def drains_to(
        self,
        at: tuple[float, float],
        crs: AnyCrs | None = None,
        *,
        snap: int = 0,
        watershed: Path | None = None,
        overwrite: bool = False,
        progress: Progress | None = None,
    ) -> Watershed:
        """The land that drains to a place: all the pixels whose water passes through it.

        at: the place, with its x and y, in the coordinates of the file or in those of `crs`. The outlet of the answer is in
            them too.
        snap: first move the place onto the pixel within so many pixels that most drains to, as a click beside a stream
            means the stream. At most 1000.
        watershed: a GeoJSON, Shapefile or GeoPackage file to write a polygon around the land into, with its `area`.
            `overwrite` replaces it if it exists.
        """
        if watershed is None and overwrite:
            raise ValueError("overwrite is for the file of the watershed, and there is none")
        x, y = at
        written = None if watershed is None else (to_path(watershed), overwrite)
        found = _engine.drains_to(
            self._raster._engine,
            self._engine,
            (float(x), float(y)),
            definition(crs),
            int(snap),
            written,
            progress,
        )
        return Watershed(**found)
