# What the compiled part offers to the Python code beside it. Scripts use `geotiffy` itself.
import os
import pathlib
from collections.abc import Callable
from typing import Any, TypeAlias, final

__all__ = [
    "Editing",
    "Error",
    "FlowField",
    "NewRaster",
    "Placed",
    "Raster",
    "SavedCopy",
    "VectorEdits",
    "around",
    "bare_ground",
    "basemap",
    "basemaps",
    "between",
    "build_overviews",
    "calculate",
    "change_areas",
    "check_shapes",
    "clearance",
    "colours",
    "compare",
    "contours",
    "convert",
    "convert_raster_heights",
    "convert_vector_heights",
    "count_values",
    "crs_from_epsg",
    "crs_from_json",
    "cut_and_fill",
    "density",
    "describe_vector",
    "distance_to_cells",
    "distance_to_features",
    "downhill",
    "drains_to",
    "draw_project",
    "engine_version",
    "find_shift",
    "finding_passes",
    "flow",
    "flow_field",
    "from_raster",
    "given_twice",
    "height_models",
    "histogram",
    "index_formula",
    "interpolate",
    "join",
    "keep_marks",
    "keep_photo",
    "kept_vector_style",
    "licences",
    "line_of_sight",
    "line_up",
    "list_pack",
    "live",
    "load_project",
    "load_vector_style",
    "make_shapes",
    "merge_vectors",
    "nearest_finding",
    "not_ground",
    "pack_project",
    "pair_shapes",
    "photo_facts",
    "photo_folder",
    "photo_marks",
    "place_vector",
    "polygons",
    "ponds",
    "print_project",
    "profile",
    "raster_layers",
    "rasterize",
    "read_findings",
    "reclassify",
    "sample",
    "save_marked",
    "save_project",
    "save_project_picture",
    "save_project_tiles",
    "save_vector_style",
    "sections",
    "select_by_location",
    "sieve",
    "soft_ground",
    "stats",
    "suggested_radius",
    "terrain",
    "validate",
    "vector_layers",
    "vector_style",
    "viewshed",
    "volumes",
    "water",
    "write_findings",
    "write_findings_csv",
    "write_findings_report",
    "zones",
]

_Window = tuple[int, int, int, int]
_Area = tuple[float, float, float, float]
_Position = tuple[float, float, float, float, float, float]
_Size = int | tuple[int, int]
_Progress = Callable[[float], object]
_Converted: TypeAlias = tuple[str, str, tuple[float, float, float], str | None, int, list[str]]
_Options = dict[str, Any]
_Place = dict[str, Any]
# A view of edits as it is, and every other raster by its path.
_Source: TypeAlias = "str | Raster"
# The name of a file with a style, or the text of one.
_Look = tuple[str | None, str | None]
_Service = dict[str, Any]
_Project = dict[str, Any]
# The width, the height, the pixels, whether they are rough, and what is missing.
_Shown = tuple[int, int, bytes, bool, list[str]]
_Row = tuple[float | None, float | None, float | None]

class Error(Exception):
    """What went wrong, in words meant for people."""

@final
class Raster:
    def __new__(cls, path: str, layer: str | None = None) -> Raster: ...
    def close(self) -> None: ...
    def info(self) -> dict[str, Any]: ...
    def read_stored(self, band: int, window: _Window, size: tuple[int, int]) -> bytearray: ...
    def read_data(self, band: int, window: _Window, size: tuple[int, int], is_double: bool) -> bytearray: ...
    def position_of(self, window: _Window) -> _Position | None: ...
    def at(
        self, place: tuple[float, float], crs: str | None
    ) -> tuple[int, int, list[int | float | complex], list[float | None]] | None: ...
    def style(self, look: _Look) -> str: ...
    def draw(
        self, size: _Size, area: _Area | None, crs: str | None, look: _Look, basemap: _Service | None
    ) -> _Shown: ...
    def save_picture(
        self,
        result: str,
        size: _Size,
        area: _Area | None,
        crs: str | None,
        look: _Look,
        basemap: _Service | None,
        overwrite: bool,
    ) -> tuple[bool, list[str]]: ...

@final
class NewRaster:
    def __new__(cls, path: str, wanted: dict[str, Any]) -> NewRaster: ...
    def write(self, band: int, window: _Window, pixels: bytes) -> None: ...
    def finish(self, progress: _Progress | None) -> None: ...
    def give_up(self) -> None: ...

@final
class Editing:
    def __new__(cls, raster: Raster) -> Editing: ...
    def set(self, place: _Place, values: list[float] | None, progress: _Progress | None) -> dict[str, Any]: ...
    def fill(
        self,
        place: _Place,
        distance: int | None,
        only_gaps: bool,
        smoothing: int | None,
        progress: _Progress | None,
    ) -> dict[str, Any]: ...
    def add(self, place: _Place, values: list[float], progress: _Progress | None) -> dict[str, Any]: ...
    def multiply(self, place: _Place, factors: list[float], progress: _Progress | None) -> dict[str, Any]: ...
    def smooth(self, place: _Place, radius: int, progress: _Progress | None) -> dict[str, Any]: ...
    def smooth_keeping_edges(
        self,
        place: _Place,
        edges: float,
        within: int,
        rounds: int,
        at_most: float | None,
        progress: _Progress | None,
    ) -> dict[str, Any]: ...
    def level(self, place: _Place, to: str, progress: _Progress | None) -> dict[str, Any]: ...
    def copy_from(
        self, place: _Place, file: str, bands: list[int], meets_edge: bool, progress: _Progress | None
    ) -> dict[str, Any]: ...
    def fill_spikes(self, place: _Place, within: float, by: float, progress: _Progress | None) -> dict[str, Any]: ...
    def find_spikes(
        self, place: _Place, within: float, by: float, progress: _Progress | None
    ) -> list[tuple[int, int]]: ...
    def describe(self, said: dict[str, Any], replaces_nodata: bool, progress: _Progress | None) -> bool: ...
    def undo(self) -> bool: ...
    def redo(self) -> bool: ...
    def state(self) -> tuple[bool, bool, bool]: ...
    def view(self) -> Raster: ...
    def losses(self) -> tuple[bool, bool]: ...
    def prepare_save(self, record: bool, progress: _Progress | None) -> SavedCopy: ...
    def finish_save(self, copy: SavedCopy, raster: Raster, keeps_old: bool) -> os.PathLike[str] | None: ...
    def save_as(self, result: str, overwrite: bool, record: bool, progress: _Progress | None) -> None: ...
    def close(self) -> None: ...

@final
class SavedCopy: ...

@final
class FlowField: ...

_Told: TypeAlias = "tuple[int, list[str], dict[str, Any], tuple[float, float] | None, dict[str, Any] | None]"

@final
class Placed:
    def at(self, x: float, y: float, reach: float) -> list[_Told]: ...
    def features(self, rows: list[int] | None = None) -> list[_Told]: ...
    def select(self, expression: str) -> list[int]: ...
    def not_kept(self, file: str | os.PathLike[str], rows: list[int] | None = None) -> list[str]: ...
    def save(
        self,
        file: str | os.PathLike[str],
        layer: str | None = None,
        rows: list[int] | None = None,
        overwrite: bool = False,
        progress: Callable[[float], None] | None = None,
    ) -> int: ...

@final
class VectorEdits:
    def __new__(cls, placed: Placed) -> VectorEdits: ...
    def calculate(self, column: str, expression: str, among: list[int] | None = None) -> tuple[int, int, bool]: ...
    def set(self, feature: int, column: str, value: str) -> tuple[int, int, bool]: ...
    def add_column(self, name: str, kind: str) -> tuple[int, int, bool]: ...
    def remove_column(self, name: str) -> tuple[int, int, bool]: ...
    def rename_column(self, name: str, new: str) -> tuple[int, int, bool]: ...
    def add(
        self, shapes: list[tuple[str, list[list[tuple[float, float, float]]]]], values: list[tuple[str, str]]
    ) -> tuple[int, int, bool]: ...
    def reshape(
        self, feature: int, shapes: list[tuple[str, list[list[tuple[float, float, float]]]]]
    ) -> tuple[int, int, bool]: ...
    def move_by(self, features: list[int] | None, east: float, north: float) -> tuple[int, int, bool]: ...
    def remove(self, features: list[int]) -> tuple[int, int, bool]: ...
    def merge(self, features: list[int]) -> tuple[int, int, bool]: ...
    def undo(self) -> bool: ...
    def redo(self) -> bool: ...
    def state(self) -> tuple[bool, bool, bool]: ...
    def columns(self) -> list[tuple[str, str]]: ...
    def features(self, rows: list[int] | None = None) -> list[_Told]: ...
    def select(self, expression: str) -> list[int]: ...
    def not_kept(self) -> list[str]: ...
    def not_kept_in(self, file: str | os.PathLike[str]) -> list[str]: ...
    def save(self, progress: _Progress | None = None) -> tuple[str, str, bool, list[tuple[Any, Any]]] | None: ...
    def save_as(
        self,
        file: str | os.PathLike[str],
        layer: str | None = None,
        overwrite: bool = False,
        progress: _Progress | None = None,
    ) -> int: ...
    def close(self) -> None: ...

def crs_from_epsg(code: int) -> tuple[str, int | None, str | None]: ...
def crs_from_json(definition: str) -> tuple[str, int | None, str | None]: ...
def engine_version() -> str: ...
def licences() -> str: ...
def given_twice(files: list[str]) -> bool: ...
def basemap(name: str, url: str, finest_level: int, credit: str) -> _Service: ...
def basemaps() -> list[_Service]: ...
def describe_vector(file: str, table: dict[str, Any] | None = None, layer: str | None = None) -> dict[str, Any]: ...
def vector_layers(file: str) -> list[tuple[str, str, int | None, tuple[str, int | None, str | None] | None]]: ...
def raster_layers(
    file: str,
) -> list[tuple[str, tuple[int, int] | None, int, tuple[str, int | None, str | None] | None]]: ...
def vector_style(text: str) -> str: ...
def load_vector_style(file: str) -> str: ...
def save_vector_style(text: str, file: str, overwrite: bool) -> None: ...
def kept_vector_style(file: str, layer: str | None = None) -> str | None: ...
def place_vector(file: str, table: dict[str, Any] | None = None, layer: str | None = None) -> Placed: ...
def make_shapes(
    placed: Placed,
    tool: tuple[str, float | None, list[str], bool],
    file: str,
    rows: list[int] | None = None,
    layer: str | None = None,
    overwrite: bool = False,
    progress: Callable[[float], None] | None = None,
    assumed: str | None = None,
) -> tuple[int, int, list[tuple[int, str]], list[str]]: ...
def from_raster(
    placed: Placed,
    raster: Raster,
    tool: str,
    how: tuple[list[int], bool, float, list[str], str | None, bool],
    file: str,
    rows: list[int] | None = None,
    layer: str | None = None,
    overwrite: bool = False,
    progress: Callable[[float], None] | None = None,
    assumed: str | None = None,
) -> tuple[int, tuple[int, int], list[str]]: ...
def interpolate(
    placed: Placed,
    file: str,
    by: tuple[str, float, int, float | None],
    values: str | None,
    options: _Options,
    rows: list[int] | None = None,
    progress: _Progress | None = None,
    assumed: str | None = None,
) -> tuple[int, int, int, int]: ...
def density(
    placed: Placed,
    file: str,
    of_points: bool,
    radius: float,
    weight: str | None,
    options: _Options,
    rows: list[int] | None = None,
    progress: _Progress | None = None,
    assumed: str | None = None,
) -> tuple[int, int, int]: ...
def suggested_radius(placed: Placed, weight: str | None, rows: list[int] | None = None) -> float | None: ...
def rasterize(
    placed: Placed,
    file: str,
    values: str | None,
    heights: bool,
    overlap: str,
    all_touched: bool,
    elsewhere: float | None,
    options: _Options,
    rows: list[int] | None = None,
    progress: _Progress | None = None,
    assumed: str | None = None,
) -> tuple[int, int, int, str]: ...
def distance_to_features(
    placed: Placed,
    file: str,
    within: float | None,
    options: _Options,
    rows: list[int] | None = None,
    progress: _Progress | None = None,
    assumed: str | None = None,
) -> int: ...
def distance_to_cells(
    raster: Raster,
    result: str,
    band: int,
    values: list[float],
    within: float | None,
    stored: _Options,
    progress: _Progress | None,
) -> int: ...
def height_models(
    longitude: float, latitude: float
) -> list[tuple[str, str, int, str, float | None, bool, int, str, str]]: ...
def convert_raster_heights(
    raster: Raster,
    result: str,
    to: str,
    before: str | None,
    band: int,
    download: bool,
    stored: _Options,
    progress: _Progress | None,
) -> _Converted: ...
def convert_vector_heights(
    placed: Placed,
    file: str,
    to: str,
    before: str | None,
    column: str | None,
    unit: str | None,
    download: bool,
    rows: list[int] | None,
    layer: str | None,
    overwrite: bool,
    progress: _Progress | None,
    assumed: str | None,
) -> tuple[_Converted, list[str]]: ...
def check_shapes(placed: Placed, rows: list[int] | None = None) -> list[tuple[int, str]]: ...
def pair_shapes(
    placed: Placed,
    other: Placed | tuple[str, str | None] | None,
    tool: tuple[str, float | None, list[str], bool],
    file: str,
    rows: list[int] | None = None,
    other_rows: list[int] | None = None,
    other_where: str | None = None,
    layer: str | None = None,
    overwrite: bool = False,
    progress: Callable[[float], None] | None = None,
    assumed: str | None = None,
    other_assumed: str | None = None,
) -> tuple[int, int, list[tuple[int, str]], list[str]]: ...
def select_by_location(
    placed: Placed,
    other: Placed,
    tests: list[str],
    rows: list[int] | None = None,
    other_rows: list[int] | None = None,
    other_where: str | None = None,
    progress: Callable[[float], None] | None = None,
    assumed: str | None = None,
    other_assumed: str | None = None,
) -> list[int]: ...
def merge_vectors(
    layers: list[tuple[str, Placed, str | None]],
    file: str,
    layer: str | None = None,
    overwrite: bool = False,
    progress: Callable[[float], None] | None = None,
) -> tuple[int, list[str]]: ...
def load_project(file: str) -> tuple[_Project, list[str]]: ...
def save_project(project: _Project, file: str, overwrite: bool) -> None: ...
def draw_project(
    project: _Project, size: _Size, theme: str | None = None, bookmark: str | None = None, view: int | None = None
) -> _Shown: ...
def save_project_picture(
    project: _Project,
    file: str,
    size: _Size,
    overwrite: bool,
    theme: str | None = None,
    bookmark: str | None = None,
    view: int | None = None,
) -> tuple[bool, list[str]]: ...
def save_project_tiles(
    project: _Project,
    result: str,
    levels: tuple[int, int] | None,
    format: str,
    quality: int | None,
    is_double: bool,
    theme: str | None,
    overwrite: bool,
    progress: _Progress | None,
) -> tuple[list[tuple[int, int]], int, tuple[float, float, float, float], bool, list[str]]: ...
def list_pack(project: _Project) -> tuple[list[tuple[str, pathlib.Path, int]], list[str]]: ...
def pack_project(
    project: _Project,
    result: str,
    report: tuple[str, str, str | None] | None,
    overwrite: bool,
    progress: _Progress | None,
) -> tuple[str, tuple[str, str] | None, int, tuple[list[tuple[str, pathlib.Path, int]], list[str]]]: ...
def print_project(
    project: _Project,
    layout: str,
    file: str,
    dots_per_inch: int,
    jpeg: int | None,
    overwrite: bool,
    date: str,
    name: str,
    page: int | None,
) -> tuple[bool, list[str], list[pathlib.Path]]: ...

# Those that make a raster return a sentence when places in it can be off.
def convert(
    raster: Raster,
    result: str,
    options: _Options,
    fill: tuple[int, int | None] | None,
    split: tuple[int, str | None] | None,
    progress: _Progress | None,
) -> str | None: ...
def join(
    sources: list[_Source],
    as_bands: bool,
    result: str,
    options: _Options,
    split: tuple[int, str | None] | None,
    progress: _Progress | None,
) -> str | None: ...
def calculate(
    formula: str, files: list[tuple[str, _Source]], result: str, options: _Options, progress: _Progress | None
) -> str | None: ...
def index_formula(
    index: str, files: list[tuple[str, _Source]], bands: list[tuple[str, str]], reflectance: float
) -> tuple[str, list[tuple[str, int, int]]]: ...
def live(
    formula: str | None,
    terrain: str | None,
    band: int,
    in_percent: bool,
    light: tuple[float, float, float, bool],
    over: float | None,
    around: tuple[str, float] | None,
    sources: list[tuple[str, _Source]],
) -> Raster: ...
def reclassify(
    raster: Raster,
    result: str,
    rows: str | list[_Row],
    keeps_others: bool,
    band: int,
    options: _Options,
    progress: _Progress | None,
) -> str | None: ...
def sieve(
    raster: Raster,
    result: str,
    smallest: int,
    with_corners: bool,
    band: int,
    options: _Options,
    progress: _Progress | None,
) -> str | None: ...
def terrain(
    raster: Raster,
    what: str,
    result: str,
    in_percent: bool,
    light: tuple[float, float, float, bool],
    over: float | None,
    band: int,
    options: _Options,
    progress: _Progress | None,
) -> str | None: ...
def around(
    raster: Raster,
    what: str,
    result: str,
    within: float,
    band: int,
    options: _Options,
    progress: _Progress | None,
) -> str | None: ...
def not_ground(
    raster: Raster,
    result: str,
    window: float,
    slope: float,
    threshold: float,
    scalar: float,
    cell: float,
    kinds: bool,
    band: int,
    options: _Options,
    progress: _Progress | None,
) -> str | None: ...
def soft_ground(raster: Raster, result: str, green: float, overwrite: bool, progress: _Progress | None) -> None: ...
def bare_ground(
    raster: Raster,
    result: str,
    marks: _Source | None,
    filter: tuple[float, float, float, float, float],
    fills: bool,
    smoothing: int | None,
    keeps_buildings: bool,
    band: int,
    overwrite: bool,
    record: bool,
    progress: _Progress | None,
) -> tuple[int, int, int]: ...
def colours(raster: Raster, result: str, look: _Look, options: _Options, progress: _Progress | None) -> str | None: ...
def contours(
    raster: Raster,
    result: str,
    band: int,
    interval: float | None,
    base: float,
    at: list[float],
    index_every: int | None,
    shortest_ring: float | None,
    options: _Options,
    progress: _Progress | None,
) -> dict[str, Any]: ...
def polygons(
    raster: Raster,
    result: str,
    band: int,
    corners: bool,
    smallest: int,
    most: int,
    options: _Options,
    progress: _Progress | None,
) -> dict[str, Any]: ...
def line_up(
    raster: Raster,
    other: _Source,
    result: str,
    band: int,
    other_band: int,
    farthest: float | None,
    unchanged: tuple[str, str | None] | None,
    stored: _Options,
    progress: _Progress | None,
) -> dict[str, Any]: ...
def change_areas(
    raster: Raster,
    before: _Source,
    result: str,
    band: int,
    before_band: int,
    ignore_below: float,
    smallest: int,
    most: int,
    overwrite: bool,
    progress: _Progress | None,
) -> dict[str, Any]: ...
def build_overviews(raster: Raster, overwrite: bool, progress: _Progress | None) -> None: ...
def stats(raster: Raster, band: int, raw: bool, progress: _Progress | None) -> dict[str, Any]: ...
def histogram(
    raster: Raster,
    band: int,
    steps: int,
    range: tuple[float, float] | None,
    raw: bool,
    progress: _Progress | None,
) -> tuple[list[float], list[int]] | None: ...
def count_values(raster: Raster, band: int, raw: bool, progress: _Progress | None) -> dict[str, Any]: ...
def profile(raster: Raster, line: list[tuple[float, float]], crs: str | None, band: int) -> dict[str, Any]: ...
def sections(
    sources: list[_Source],
    names: list[str],
    line: list[tuple[float, float]],
    every: float,
    width: float,
    crs: str | None,
    band: int,
    drawing: str | None,
    overwrite: bool,
    progress: _Progress | None,
) -> dict[str, Any]: ...
def clearance(
    raster: Raster,
    band: int,
    file: str,
    layer: str | None,
    crs: str | None,
    heights_from: str | None,
    download: bool,
    progress: _Progress | None,
) -> dict[str, Any]: ...
def sample(
    raster: Raster,
    band: int,
    file: str | None = None,
    table: dict[str, Any] | None = None,
    layer: str | None = None,
    places: list[tuple[float, float, float | None]] | None = None,
    crs: str | None = None,
    report: tuple[str, bool, str | None] | None = None,
    allowed: float | None = None,
    progress: _Progress | None = None,
) -> dict[str, Any]: ...
def line_of_sight(
    raster: Raster,
    line: list[tuple[float, float]],
    crs: str | None,
    band: int,
    eye_height: float,
    target_height: float,
) -> dict[str, Any]: ...
def zones(
    raster: Raster,
    band: int,
    polygons: tuple[str, str | None] | None,
    column: str | None,
    values: _Source | None,
    values_band: int,
    with_values: bool,
    progress: _Progress | None,
) -> list[dict[str, Any]]: ...
def between(raster: Raster, band: int, lower: float, upper: float, progress: _Progress | None) -> dict[str, Any]: ...
def volumes(
    raster: Raster,
    band: int,
    against: float | str | tuple[_Source, int],
    polygons: tuple[str, str | None, str | None] | None,
    outline: tuple[list[tuple[float, float]], str | None] | None,
    density: float | None,
    report: tuple[str, bool, str | None] | None,
    progress: _Progress | None,
) -> list[dict[str, Any]]: ...
def water(
    raster: Raster,
    at: tuple[float, float],
    crs: str | None,
    band: int,
    level: float | None,
    least_depth: float,
    depths: tuple[str, bool, bool] | None,
    progress: _Progress | None,
) -> dict[str, Any]: ...
def ponds(
    raster: Raster,
    band: int,
    kinds: _Source | None,
    filter: tuple[float, float, float, float, float] | None,
    drains: list[tuple[float, float]],
    crs: str | None,
    small: tuple[float, float],
    rain: tuple[float, float] | None,
    soft: tuple[_Source, bool] | None,
    result: tuple[str, bool] | None,
    checked: tuple[str, str | None] | None,
    report: tuple[str, bool, str | None] | None,
    progress: _Progress | None,
) -> dict[str, Any]: ...
def viewshed(
    raster: Raster,
    at: tuple[float, float],
    crs: str | None,
    band: int,
    eye_height: float,
    target_height: float,
    as_far_as: float | None,
    seen: str | None,
    heights_needed: str | None,
    overwrite: bool,
    record: bool,
    progress: _Progress | None,
) -> dict[str, Any]: ...
def flow(
    raster: Raster,
    band: int,
    to: tuple[str | None, str | None, str | None, str | None, str | None, str | None],
    stream_area: float | None,
    most_streams: int | None,
    overwrite: bool,
    record: bool,
    progress: _Progress | None,
) -> dict[str, Any]: ...
def flow_field(raster: Raster, band: int, progress: _Progress | None) -> tuple[FlowField, dict[str, Any]]: ...
def downhill(
    raster: Raster,
    field: FlowField,
    at: tuple[float, float],
    crs: str | None,
    band: int,
    least_depth: float,
    path: tuple[str, bool] | None,
    progress: _Progress | None,
) -> dict[str, Any]: ...
def drains_to(
    raster: Raster,
    field: FlowField,
    at: tuple[float, float],
    crs: str | None,
    snap: int,
    watershed: tuple[str, bool] | None,
    progress: _Progress | None,
) -> dict[str, Any]: ...
def compare(raster: Raster, other: _Source, tolerance: float, progress: _Progress | None) -> dict[str, Any]: ...
def find_shift(
    raster: Raster, other: _Source, band: int, other_band: int, farthest: float | None, progress: _Progress | None
) -> dict[str, Any]: ...
def cut_and_fill(
    raster: Raster,
    before: _Source,
    band: int,
    before_band: int,
    ignore_below: float,
    polygons: tuple[str, str | None, str | None] | None,
    report: tuple[str, bool, str | None] | None,
    progress: _Progress | None,
) -> tuple[dict[str, Any], list[tuple[str, dict[str, Any]]]]: ...
def validate(raster: Raster, progress: _Progress | None) -> tuple[int, int, list[dict[str, Any]]]: ...

_ToldFinding: TypeAlias = tuple[
    tuple[float, float],
    tuple[str, str, str | None, str],
    tuple[str, str],
    tuple[float | None, str, str],
    tuple[float | None, str, str],
    tuple[str, str, bool],
    list[str],
]
_ToldFindings: TypeAlias = tuple[
    tuple[str, int | None, str | None] | None,
    list[str],
    tuple[str, str, str],
    list[_ToldFinding],
    list[str],
]

def read_findings(file: str) -> _ToldFindings: ...
def write_findings(
    file: str,
    crs: str | None,
    levels: list[str],
    survey: tuple[str, str, str],
    all: list[_ToldFinding],
    overwrite: bool,
) -> _ToldFindings: ...
def write_findings_report(
    whole: tuple[str | None, list[str], tuple[str, str, str], list[_ToldFinding]],
    result: str,
    file: str | None,
    under: str | None,
    per_page: str,
    title: str,
    overwrite: bool,
) -> None: ...
def write_findings_csv(
    whole: tuple[str | None, list[str], tuple[str, str, str], list[_ToldFinding]],
    result: str,
    overwrite: bool,
) -> None: ...
def finding_passes(measured: float, limit: float, side: str) -> bool: ...
def photo_facts(
    photo: str,
) -> tuple[tuple[float, float] | None, float | None, float | None, str, str, tuple[int, int], int]: ...
def keep_photo(findings: str, photo: str) -> str: ...
def photo_folder(findings: str) -> os.PathLike[str]: ...
def photo_marks(
    photo: str,
) -> list[tuple[str, tuple[float, float], tuple[float, float] | None, str, str]]: ...
def keep_marks(
    photo: str, marks: list[tuple[str, tuple[float, float], tuple[float, float] | None, str, str]]
) -> None: ...
def save_marked(photo: str, result: str, longest: int, overwrite: bool) -> None: ...
def nearest_finding(
    crs: str | None, places: list[tuple[float, float]], to: tuple[float, float]
) -> tuple[int, float] | None: ...
