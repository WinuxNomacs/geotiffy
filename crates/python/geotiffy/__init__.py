"""View, edit and analyse GeoTIFF files.

    import geotiffy

    with geotiffy.open("dsm.tif") as dsm:
        print(dsm.crs, dsm.bounds)
        heights = dsm.read()                       # a numpy array, with NaN where there is no data
        geotiffy.write("doubled.tif", heights * 2, like=dsm)
        dsm.contours("lines.shp", 5)               # its tools make files, or return numbers
        with dsm.edit() as edit:                   # edits with undo
            edit.fill(polygons="cars.geojson")
            edit.save()

    geotiffy.calculate("A - B", ["dsm.tif", "dtm.tif"], "height.tif")

Coordinates are the easting and then the northing, or the longitude and then the latitude. Columns and rows are counted from 0,
from the top left corner. Bands are counted from 1.
"""

from ._basics import Bounds, InexactConversion, LeftOutFeatures, Window
from ._crs import Crs
from ._editing import Edited, Editing, LossySave, UnsavedEdits, Where
from ._engine import Error, engine_version, licences
from ._flow import FlowField
from ._looks import Basemap, IncompletePicture, RoughPicture, VectorStyle, basemaps
from ._options import Changes, Grid, Place
from ._projects import Layer, Project, open_project
from ._raster import Band, Distances, FileRaster, Pixel, Raster, open, rasters
from ._results import (
    BandComparison,
    Between,
    ChangedArea,
    ChangedAreas,
    Check,
    Comparison,
    Contours,
    CutAndFill,
    Damage,
    Downhill,
    FileRead,
    Flow,
    Hint,
    Histogram,
    HollowOnTheWay,
    LargestDifference,
    LinedUp,
    LineOfSight,
    MadeBy,
    Polygonized,
    Profile,
    Sample,
    SampleSummary,
    Section,
    Sections,
    SectionVolumes,
    Shift,
    Stats,
    ValueCounts,
    Viewshed,
    Volume,
    Water,
    WaterCurve,
    Watershed,
    Zone,
    ZoneValue,
)
from ._tools import (
    calculate,
    index,
    index_formula,
    live_around,
    live_formula,
    live_terrain,
    merge,
    sections,
    stack,
)
from ._vector import (
    Column,
    Density,
    Feature,
    FileLayer,
    Interpolated,
    MadeShapes,
    NotKept,
    Rasterized,
    ShapeProblem,
    Vector,
    layers,
    open_points,
    open_vector,
)
from ._vector_editing import VectorEdited, VectorEditing
from ._writing import NewRaster, create, write

__all__ = [
    "Band",
    "BandComparison",
    "Basemap",
    "Between",
    "Bounds",
    "ChangedArea",
    "ChangedAreas",
    "Changes",
    "Check",
    "Column",
    "Comparison",
    "Contours",
    "Crs",
    "CutAndFill",
    "Damage",
    "Density",
    "Distances",
    "Downhill",
    "Edited",
    "Editing",
    "Error",
    "Feature",
    "FileLayer",
    "FileRaster",
    "FileRead",
    "Flow",
    "FlowField",
    "Grid",
    "Hint",
    "Histogram",
    "HollowOnTheWay",
    "IncompletePicture",
    "InexactConversion",
    "Interpolated",
    "LargestDifference",
    "Layer",
    "LeftOutFeatures",
    "LineOfSight",
    "LinedUp",
    "LossySave",
    "MadeBy",
    "MadeShapes",
    "NewRaster",
    "NotKept",
    "Pixel",
    "Place",
    "Polygonized",
    "Profile",
    "Project",
    "Raster",
    "Rasterized",
    "RoughPicture",
    "Sample",
    "SampleSummary",
    "Section",
    "SectionVolumes",
    "Sections",
    "ShapeProblem",
    "Shift",
    "Stats",
    "UnsavedEdits",
    "ValueCounts",
    "Vector",
    "VectorEdited",
    "VectorEditing",
    "VectorStyle",
    "Viewshed",
    "Volume",
    "Water",
    "WaterCurve",
    "Watershed",
    "Where",
    "Window",
    "Zone",
    "ZoneValue",
    "basemaps",
    "calculate",
    "create",
    "engine_version",
    "index",
    "index_formula",
    "layers",
    "licences",
    "live_around",
    "live_formula",
    "live_terrain",
    "merge",
    "open",
    "open_points",
    "open_project",
    "open_vector",
    "rasters",
    "sections",
    "stack",
    "write",
]
