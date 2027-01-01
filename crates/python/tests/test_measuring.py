"""The tools that find numbers, against numpy and geometry."""

import json
import math
import warnings

import numpy as np
import pytest
from conftest import write_mission, write_polygons

import geotiffy

WEST, NORTH = 500000, 4983000

GROUND = 1 / 0.9996**2
"""Square metres on the ground for each one on the map, in the middle of a UTM zone."""


@pytest.fixture
def scaled(tmp_path):
    """Whole numbers that stand for themselves times -0.5 plus 100, with a pixel that holds no data."""
    path = tmp_path / "scaled.tif"
    stored = np.random.default_rng(1).integers(0, 50, (80, 90), "int16")
    stored[5, 5] = -1
    geotiffy.write(path, stored, nodata=-1, scale=-0.5, offset=100)
    return path


def box(left, top, right, bottom):
    """The corners of a rectangle of pixels in `hills`."""
    west, east = WEST + 10 * left, WEST + 10 * right
    north, south = NORTH - 5 * top, NORTH - 5 * bottom
    return [(west, north), (east, north), (east, south), (west, south)]


def test_the_clearance_of_a_mission_is_its_lowest_height_above_the_surface(tmp_path):
    # Flat at 100, with a wall of 130 one pixel wide in the middle. Pixels are a ten-thousandth of a degree.
    ground = np.full((20, 21), 100, "float32")
    ground[:, 10] = 130
    ground[:, 18:] = np.nan
    path = tmp_path / "ground.tif"
    geotiffy.write(path, ground, crs=4326, bounds=(3, 45, 3.0021, 45.002))
    mission = tmp_path / "flight.kmz"
    write_mission(mission, (3.00025, 45.00105, 150), (3.00205, 45.00105, 150))
    with geotiffy.open(path) as surface:
        with pytest.raises(geotiffy.Error, match="Say it with heights_from"):
            surface.clearance(mission)
        found = surface.clearance(mission, heights_from="ellipsoid")
        same = surface.clearance(geotiffy.open_vector(mission, layer="Routes"), heights_from="ellipsoid")
        with pytest.raises(geotiffy.Error, match="it has no lines"):
            surface.clearance(mission, layer="Waypoints", heights_from="ellipsoid")
    assert found == same
    (route,) = found.routes
    assert (route.name, route.clearance, route.height, route.ground) == ("Route 1", 20, 150, 130)
    assert 3.001 <= route.place[0] < 3.0011 and route.place[1] == pytest.approx(45.00105)
    # The last of the 18 ten-thousandths have no ground from 3.0018 on.
    assert route.without_ground / route.length == pytest.approx(2.5 / 18, abs=0.03)
    assert (route.without_height, route.follows_ground, found.in_metres, found.notes) == (0, False, True, [])


def test_statistics_are_those_of_numpy(hills, heights, scaled):
    found = geotiffy.open(hills).stats()
    assert (found.pixels, found.pixels_with_data) == (60000, 60000 - 800)
    assert (found.lowest, found.highest) == (np.nanmin(heights), np.nanmax(heights))
    assert found.mean == pytest.approx(np.nanmean(heights.astype("f8")), rel=1e-12)
    assert found.standard_deviation == pytest.approx(np.nanstd(heights.astype("f8")), rel=1e-12)
    raster = geotiffy.open(scaled)
    for raw, values in [(False, raster.read()), (True, raster.read(raw=True).astype("f8"))]:
        values = np.where(raster.read(raw=True) == -1, np.nan, values)
        found = raster.stats(raw=raw)
        assert (found.lowest, found.highest) == (np.nanmin(values), np.nanmax(values))
        assert found.mean == pytest.approx(np.nanmean(values), rel=1e-12)
        assert found.standard_deviation == pytest.approx(np.nanstd(values), rel=1e-12)


def test_bands_without_data_have_no_statistics(tmp_path):
    geotiffy.write(tmp_path / "empty.tif", np.full((5, 5), np.nan, "float32"))
    raster = geotiffy.open(tmp_path / "empty.tif")
    assert raster.stats() == geotiffy.Stats(25, 0, None, None, None, None)
    assert raster.histogram() is None
    assert len(raster.count_values().values) == 0


def test_histograms_are_those_of_numpy(hills, heights, scaled):
    raster = geotiffy.open(hills)
    values = heights[~np.isnan(heights)].astype("f8")
    assert len(raster.histogram().pixels) == 256
    for steps, limits in [(256, None), (7, None), (10, (100, 200))]:
        pixels, edges = np.histogram(values, steps, limits)
        found = raster.histogram(steps, range=limits)
        assert np.array_equal(found.pixels, pixels), steps
        assert np.allclose(found.edges, edges, rtol=1e-12)
    # The scale turns the order round. No value lies on an edge, where that would make a difference.
    raster = geotiffy.open(scaled)
    meant = raster.read()[~np.isnan(raster.read())]
    for raw, limits, values in [(False, (80.1, 95.1), meant), (True, (9.5, 39.5), (meant - 100) / -0.5)]:
        pixels, edges = np.histogram(values, 10, limits)
        found = raster.histogram(10, range=limits, raw=raw)
        assert np.array_equal(found.pixels, pixels) and np.allclose(found.edges, edges)
    with pytest.raises(ValueError, match="lower one"):
        raster.histogram(range=(2, 1))
    with pytest.raises(ValueError, match="two numbers, and not 3"):
        raster.histogram(range=(1, 2, 3))
    with pytest.raises(geotiffy.Error, match="65536"):
        raster.histogram(70_000)


def test_every_value_is_counted_with_its_ground(hills, heights, scaled):
    raster = geotiffy.open(hills)
    values, pixels = np.unique(heights[~np.isnan(heights)], return_counts=True)
    found = raster.count_values()
    assert np.array_equal(found.values, values) and np.array_equal(found.pixels, pixels)
    assert found.in_metres
    assert np.allclose(found.areas, pixels * 50 * GROUND, rtol=1e-5)
    raster = geotiffy.open(scaled)
    for raw in [False, True]:
        values = raster.read(raw=raw)[raster.read(raw=True) != -1]
        found = raster.count_values(raw=raw)
        assert np.array_equal(found.values, np.unique(values)) and not found.in_metres
        assert np.array_equal(found.pixels, np.unique(values, return_counts=True)[1])


def test_a_profile_has_the_values_along_its_line(hills, heights):
    raster = geotiffy.open(hills)
    # Along the middle of row 30, through the hole, and out of the raster.
    y = NORTH - 5 * 30.5
    along = raster.profile([(WEST + 5, y), (WEST + 3200, y)])
    columns = np.floor((along.xs - WEST) / 10).astype(int)
    inside = columns < 300
    assert not inside.all() and np.isnan(along.values[~inside]).all()
    assert np.array_equal(along.values[inside], heights[30, columns[inside]], equal_nan=True)
    assert set(columns[inside]) == set(range(300))
    assert along.in_metres and along.distances[0] == 0
    assert along.distances[-1] == pytest.approx(3195 * math.sqrt(GROUND), rel=1e-5)
    assert np.allclose(along.ys, y)
    degrees = raster.profile([(3.001, 44.995), (3.02, 44.995)], crs=4326)
    place = len(degrees.xs) // 2
    expected = raster.at(degrees.xs[place], degrees.ys[place], crs=4326)
    assert degrees.values[place] == expected.values[0] and degrees.ys[place] == 44.995
    # Along a parallel of the ellipsoid, which is hardly longer than the shortest way.
    latitude = math.radians(44.995)
    radius = 6378137 * math.cos(latitude) / math.sqrt(1 - 0.00669438 * math.sin(latitude) ** 2)
    assert degrees.distances[-1] == pytest.approx(math.radians(0.019) * radius, rel=1e-6)
    for line in [[], [(1, 2)], [(1, 2), (3, math.nan)], [(1, 2, 3), (1, 2, 3)]]:
        with pytest.raises(ValueError):
            raster.profile(line)


def test_a_surface_is_sampled_and_checked_at_points(hills, tmp_path):
    raster = geotiffy.open(hills)
    # The heights are (3 column + 7 row) / 4 at the middles of the pixels, so between them they are exact.
    found = raster.sample([(500055, 4982977.5, 10.0), (500105, 4982952.5), (499000, 4982900, 1.0)])
    assert found.names == [None, None, None]
    assert found.values[:2].tolist() == [10.75, 23.25]
    assert np.isnan(found.values[2])
    assert found.differences[0] == 0.75
    assert np.isnan(found.differences[1:]).all()
    assert (found.outside, found.on_no_data, found.without_height) == (1, 0, 1)
    assert found.summary == geotiffy.SampleSummary(1, 0.75, 0.0, 0.75, 0.75, 0)
    assert found.hints == []

    table = tmp_path / "survey.csv"
    # Point i lies in the middle of column 5 + 2i and row 4 + 2i, 2 below the surface.
    rows = [f"P{i},{500055 + 20 * i},{4982977.5 - 10 * i},{(43 + 20 * i) / 4 - 2}" for i in range(10)]
    table.write_text("id,x,y,z\n" + "\n".join(rows) + "\n")
    for points in [table, str(table), geotiffy.open_points(table)]:
        found = raster.sample(points)
        assert found.names[3] == "P3"
        assert found.differences == pytest.approx(np.full(10, 2.0))
        [hint] = found.hints
        assert (hint.kind, hint.numbers) == ("shift", {"offset": pytest.approx(2.0)})
        assert hint.text.startswith("The surface lies 2 above the points"), hint.text

    report = tmp_path / "check.html"
    raster.sample(table, report=report, allowed=1.5)
    html = report.read_text(encoding="utf-8")
    assert "The RMSE is 2, more than the 1.5 allowed." in html and "survey.csv" in html
    with pytest.raises(geotiffy.Error, match="exists"):
        raster.sample(table, report=report)
    raster.sample(table, report=report, allowed=1.5, units="us", overwrite=True)
    assert "The RMSE is 6.562 ft, more than the 4.921 ft allowed." in report.read_text(encoding="utf-8")
    with pytest.raises(ValueError, match="units are those of the report"):
        raster.sample(table, units="us")
    with pytest.raises(ValueError, match="metric or us"):
        raster.sample(table, report=report, units="feet", overwrite=True)
    raster.sample([(500055, 4982977.5, 10.0)], report=report, overwrite=True)
    assert "points given by a script" in report.read_text(encoding="utf-8")
    with pytest.raises(ValueError, match="allowed is for the report"):
        raster.sample(table, allowed=1.5)
    with pytest.raises(geotiffy.Error, match="no point could be compared"):
        raster.sample([(500055, 4982977.5)], report=tmp_path / "none.html")

    # In degrees, inside the raster only when they are said to be.
    assert raster.sample([(3.01, 44.995)]).outside == 1
    found = raster.sample([(3.01, 44.995)], crs=4326)
    assert found.outside == 0 and found.values[0] > 0
    again = raster.sample([(found.xs[0], found.ys[0])])
    assert again.values[0] == found.values[0]

    with pytest.raises(ValueError, match=r"a point is \(x, y\) or \(x, y, height\)"):
        raster.sample([(1.0,)])
    with pytest.raises(ValueError, match="there is no band 2"):
        raster.sample([(500055, 4982977.5)], band=2)


def test_zones_sum_up_what_lies_in_polygons(hills, heights, tmp_path):
    write_polygons(
        tmp_path / "fields.geojson",
        {"name": "low", "corners": box(10, 10, 60, 40)},
        {"name": "hole", "corners": box(60, 22, 80, 38)},
        {"name": "edge", "corners": box(290, 100, 310, 110)},
    )
    raster = geotiffy.open(hills)
    low, hole, edge = raster.zones(tmp_path / "fields.geojson", name="name")
    values = heights[10:40, 10:60].astype("f8")
    data = values[~np.isnan(values)]
    assert (low.name, low.pixels, low.sum) == ("low", data.size, data.sum())
    assert (low.lowest, low.highest) == (data.min(), data.max())
    assert (low.mean, low.standard_deviation) == (pytest.approx(data.mean()), pytest.approx(data.std()))
    assert low.in_metres and low.area == pytest.approx(data.size * 50 * GROUND, rel=1e-5)
    assert low.area_without_data == pytest.approx((values.size - data.size) * 50 * GROUND, rel=1e-5)
    assert (hole.pixels, hole.sum, hole.mean, hole.lowest) == (0, 0, None, None)
    assert edge.pixels == 100 and edge.area_without_data == pytest.approx(edge.area, rel=1e-4)
    assert [zone.name for zone in raster.zones(str(tmp_path / "fields.geojson"))] == ["1", "2", "3"]
    with pytest.raises(geotiffy.Error, match="owner"):
        raster.zones(tmp_path / "fields.geojson", name="owner")


FIELDS_KML = """<?xml version="1.0" encoding="UTF-8"?>
<kml xmlns="http://www.opengis.net/kml/2.2">
  <Document>
    <Folder>
      <name>Fields</name>
      <Placemark>
        <name>north</name>
        <Polygon><outerBoundaryIs><LinearRing>
          <coordinates>3.005,44.993 3.015,44.993 3.015,44.997 3.005,44.997 3.005,44.993</coordinates>
        </LinearRing></outerBoundaryIs></Polygon>
      </Placemark>
    </Folder>
    <Folder>
      <name>Wells</name>
      <Placemark><name>old</name><Point><coordinates>3.01,44.995</coordinates></Point></Placemark>
    </Folder>
  </Document>
</kml>
"""


def test_polygons_come_from_a_layer_and_what_has_no_inside_is_left_out_with_a_warning(hills, tmp_path):
    raster = geotiffy.open(hills)
    kml = tmp_path / "fields.kml"
    kml.write_text(FIELDS_KML, encoding="utf-8")
    corners = [(3.005, 44.993), (3.015, 44.993), (3.015, 44.997), (3.005, 44.997)]
    write_polygons(tmp_path / "north.geojson", {"name": "north", "corners": corners}, epsg=4326)
    [expected] = raster.zones(tmp_path / "north.geojson")
    [zone] = raster.zones(geotiffy.open_vector(kml, layer="Fields"))
    assert (zone.name, zone.pixels, zone.sum) == ("1", expected.pixels, expected.sum)
    assert expected.pixels > 100
    with pytest.raises(geotiffy.Error, match="only points"):
        raster.zones(geotiffy.open_vector(kml, layer="Wells"))
    with pytest.raises(geotiffy.Error, match="Fields"):
        raster.zones(kml)

    mixed = tmp_path / "mixed.geojson"
    shapes = [
        {"type": "Polygon", "coordinates": [[*corners, corners[0]]]},
        {"type": "Point", "coordinates": [3.01, 44.995]},
        {"type": "LineString", "coordinates": corners},
    ]
    features = [{"type": "Feature", "properties": {}, "geometry": shape} for shape in shapes]
    mixed.write_text(json.dumps({"type": "FeatureCollection", "features": features}))
    left_out = "mixed.geojson: 2 features without polygons are left out"
    for use in [
        lambda: raster.zones(mixed),
        lambda: raster.volumes(mixed, 0),
        lambda: raster.convert(tmp_path / "cut.tif", polygons=mixed),
    ]:
        with pytest.warns(geotiffy.LeftOutFeatures, match=left_out) as told:
            use()
        # At the line of the script.
        assert [warning.filename for warning in told] == [__file__]
    with warnings.catch_warnings():
        warnings.simplefilter("error")
        [zone] = raster.zones(tmp_path / "north.geojson")


def test_zones_can_be_the_values_of_another_raster(hills, heights, tmp_path):
    raster = geotiffy.open(hills)
    classes = np.zeros((2, 200, 300), "uint8")
    classes[1, :, 100:] = 4
    geotiffy.write(tmp_path / "classes.tif", classes, like=raster)
    both = geotiffy.open(tmp_path / "classes.tif")
    left, right = raster.zones(zones=both, zones_band=2)
    assert (left.name, right.name) == (0, 4)
    assert left.pixels == 200 * 100 - 800 and right.sum == heights[:, 100:].astype("f8").sum()
    assert left.most_common is None
    [only] = both.zones(zones=tmp_path / "classes.tif")
    assert (only.name, only.most_common) == (0, 0)
    [_, second] = both.zones(zones=both, zones_band=2, band=2)
    assert (second.mean, second.most_common) == (4, 4)
    for options in [
        {},
        {"polygons": "a.geojson", "zones": hills},
        {"zones": hills, "name": "x"},
        {"polygons": "a.geojson", "zones_band": 1},
    ]:
        with pytest.raises(ValueError):
            raster.zones(**options)


def test_zones_give_the_area_of_each_value_in_them_when_asked(hills, tmp_path):
    raster = geotiffy.open(hills)
    classes = np.zeros((200, 300), "uint8")
    classes[:, 100:] = 4
    classes[:50, 250:] = 9
    geotiffy.write(tmp_path / "classes.tif", classes, like=raster)
    write_polygons(tmp_path / "fields.geojson", {"name": "across", "corners": box(90, 40, 260, 60)})
    found = geotiffy.open(tmp_path / "classes.tif")
    [plain] = found.zones(tmp_path / "fields.geojson")
    assert plain.values is None
    [across] = found.zones(tmp_path / "fields.geojson", values=True)
    pixels = {0: 10 * 20, 4: 150 * 20 + 10 * 10, 9: 10 * 10}
    assert [(it.value, it.pixels) for it in across.values] == list(pixels.items())
    assert sum(it.percent for it in across.values) == pytest.approx(100)
    assert across.values[1].area == pytest.approx(across.area * pixels[4] / across.pixels)
    assert across.values[1].percent == pytest.approx(pixels[4] / across.pixels * 100)
    with pytest.raises(ValueError, match="whole numbers"):
        raster.zones(tmp_path / "fields.geojson", values=True)


def test_volumes_are_those_of_a_box(tmp_path):
    """A box of 10 x 20 pixels, 3 m high, on level ground at 50 m, with a pit of 2 x 2 pixels, 1 m deep."""
    surface = np.full((60, 80), 50, "float32")
    surface[20:40, 30:40] = 53
    surface[5:7, 5:7] = 49
    place = {"crs": 32631, "bounds": (WEST, NORTH - 60, WEST + 80, NORTH)}
    geotiffy.write(tmp_path / "surface.tif", surface, units="m", **place)
    geotiffy.write(tmp_path / "ground.tif", np.stack([surface * 0, surface * 0 + 50]), **place)
    raster = geotiffy.open(tmp_path / "surface.tif")
    box, pit = pytest.approx(600 * GROUND, rel=1e-5), pytest.approx(4 * GROUND, rel=1e-5)

    everything = raster.volume(50)
    assert (everything.above, everything.below, everything.name) == (box, pit, None)
    assert everything.net == everything.above - everything.below and everything.in_metres
    assert everything.area == pytest.approx(4800 * GROUND, rel=1e-5)
    assert everything.base == (50, 50) and everything.outline_with_data is None
    assert raster.volume(51).below > 4000
    assert raster.volume(against=tmp_path / "ground.tif", against_band=2).above == box
    assert raster.volume(against=geotiffy.open(tmp_path / "ground.tif")).below == 0
    with pytest.raises(ValueError, match="against_band"):
        raster.volume(50, against_band=1)

    outline = [(WEST + 25, NORTH - 15), (WEST + 45, NORTH - 15), (WEST + 45, NORTH - 45), (WEST + 25, NORTH - 45)]
    for base in ["plane", "lowest", "mean"]:
        found = raster.volume(base=base, outline=outline)
        assert (found.above, found.below) == (box, pytest.approx(0, abs=1e-6)), base
        assert found.outline_with_data == 1 and found.area == box and found.name is None
    degrees = [(2.9999, 45.0005), (3.0002, 45.0005), (3.0002, 44.9), (2.9999, 44.9)]
    assert raster.volume(50, outline=degrees, outline_crs=4326).area_without_data > 0

    pit_outline = [(WEST + 3, NORTH - 3), (WEST + 9, NORTH - 3), (WEST + 9, NORTH - 9), (WEST + 3, NORTH - 9)]
    features = {"name": "heap", "corners": outline}, {"name": "pit", "corners": pit_outline}
    write_polygons(tmp_path / "places.geojson", *features)
    heap, hole = raster.volumes(tmp_path / "places.geojson", base="mean", name="name")
    assert (heap.name, heap.above, hole.name, hole.below) == ("heap", box, "pit", pit)
    assert [it.name for it in raster.volumes(tmp_path / "places.geojson", 50)] == ["1", "2"]


def test_volumes_give_tonnes_from_a_density_and_write_a_report_of_the_piles(tmp_path):
    """The box of the test above, weighed at 1.6 t/m3 and reported with the pit."""
    surface = np.full((60, 80), 50, "float32")
    surface[20:40, 30:40] = 53
    surface[5:7, 5:7] = 49
    place = {"crs": 32631, "bounds": (WEST, NORTH - 60, WEST + 80, NORTH)}
    geotiffy.write(tmp_path / "surface.tif", surface, units="m", **place)
    raster = geotiffy.open(tmp_path / "surface.tif")
    outline = [(WEST + 25, NORTH - 15), (WEST + 45, NORTH - 15), (WEST + 45, NORTH - 45), (WEST + 25, NORTH - 45)]
    pit_outline = [(WEST + 3, NORTH - 3), (WEST + 9, NORTH - 3), (WEST + 9, NORTH - 9), (WEST + 3, NORTH - 9)]
    features = {"name": "heap", "corners": outline}, {"name": "<b>pit</b>", "corners": pit_outline}
    write_polygons(tmp_path / "places.geojson", *features)

    plain = raster.volume(50, outline=outline)
    assert plain.above_tonnes is None and plain.net_tonnes is None
    weighed = raster.volume(50, outline=outline, density=1.6)
    assert weighed.above_tonnes == pytest.approx(plain.above * 1.6)
    assert weighed.below_tonnes == pytest.approx(plain.below * 1.6)
    assert weighed.net_tonnes == pytest.approx(plain.net * 1.6)

    report = tmp_path / "piles.html"
    heap, pit = raster.volumes(tmp_path / "places.geojson", 50, name="name", density=1.6, report=report)
    assert heap.above_tonnes == pytest.approx(heap.above * 1.6) and pit.below_tonnes == pytest.approx(pit.below * 1.6)
    html = report.read_text(encoding="utf-8")
    assert html.startswith("<!DOCTYPE html>")
    assert "Plane of the rim" in html and "Level 50 m" in html and "Tonnes at 1.6 t/m³" in html
    assert "&lt;b&gt;pit&lt;/b&gt;" in html and "<b>pit</b>" not in html
    assert html.count("data:image/png;base64,") == 2
    with pytest.raises(geotiffy.Error, match="exists"):
        raster.volumes(tmp_path / "places.geojson", base="plane", report=report)
    raster.volumes(tmp_path / "places.geojson", base="plane", report=report, overwrite=True)
    assert "Level 50" not in report.read_text(encoding="utf-8")
    piles = tmp_path / "places.geojson"
    again = raster.volumes(piles, 50, name="name", density=1.6, report=report, units="us", overwrite=True)
    assert again == [heap, pit]
    html = report.read_text(encoding="utf-8")
    assert "yd³" in html and "Tons at 1.348" in html and "m³" not in html
    one = tmp_path / "one.htm"
    raster.volume(base="mean", outline=outline, report=one)
    assert one.read_text(encoding="utf-8").count("data:image/png;base64,") == 1

    with pytest.raises(ValueError, match="more than 0"):
        raster.volume(50, density=0)
    with pytest.raises(ValueError, match="an outline or polygons"):
        raster.volume(50, report=tmp_path / "none.html")
    with pytest.raises(ValueError, match="overwrite"):
        raster.volume(50, outline=outline, overwrite=True)
    geotiffy.write(tmp_path / "nowhere.tif", surface)
    nowhere = geotiffy.open(tmp_path / "nowhere.tif")
    with pytest.raises(ValueError, match="in metres"):
        nowhere.volume(50, density=2)
    with pytest.raises(ValueError, match="in metres"):
        nowhere.volume(
            50, outline=[(10, -10), (30, -10), (30, -30), (10, -30)], density=2, report=tmp_path / "none.html"
        )
    assert not (tmp_path / "none.html").exists()


def test_water_fills_a_pool_up_to_its_notch_and_spreads_over_it_as_a_bathtub(tmp_path):
    """A pool of 20 x 20 pixels of 1 m, 0 deep, in a wall 5 high with a notch 3 high on the right, in ground 1 high."""
    ground = np.full((40, 40), 1, "float32")
    ground[9:31, 9:31] = 5
    ground[10:30, 10:30] = 0
    ground[20, 30] = 3
    place = {"crs": 32631, "bounds": (WEST, NORTH - 40, WEST + 40, NORTH)}
    geotiffy.write(tmp_path / "pool.tif", ground, units="m", **place)
    raster = geotiffy.open(tmp_path / "pool.tif")
    middle = (WEST + 20.5, NORTH - 20.5)

    pond = raster.water(middle)
    assert (pond.outlet, pond.spill, pond.spill_height) == ("pass", (WEST + 30.5, NORTH - 20.5), 3)
    assert (pond.ground, pond.bottom_height, pond.level, pond.deepest) == (0, 0, 3, 3)
    assert pond.mean_depth == pytest.approx(3)
    assert (pond.holds_water, pond.unit, pond.in_metres, pond.reduction) == (True, "m", True, 1)
    assert pond.area == pytest.approx(400 * GROUND, rel=1e-5)
    assert pond.volume == pytest.approx(1200 * GROUND, rel=1e-5)
    curve = pond.curve
    assert isinstance(curve.levels, np.ndarray) and len(curve.levels) == len(curve.volumes) == 200
    assert (curve.levels[0], curve.levels[-1]) == (pytest.approx(3 / 200), 3)
    assert curve.volumes[-1] == pytest.approx(pond.volume, rel=1e-12)
    assert np.all(np.diff(curve.volumes) >= 0)

    bathtub = raster.water(middle, level=4)
    assert (bathtub.level, bathtub.spill_height) == (4, 3)
    assert bathtub.area == pytest.approx((1600 - 83) * GROUND, rel=1e-5)
    assert raster.water(middle, least_depth=3.5).holds_water is False

    # In degrees: the notch lies 10 m east of the middle.
    degrees = (3 + 20.5 / 78_715, 45.000257)
    found = raster.water(degrees, 4326)
    assert (found.level, found.outlet) == (3, "pass")
    assert found.spill[0] - degrees[0] == pytest.approx(10 / 78_715, abs=1e-6)

    depths = tmp_path / "depths.tif"
    raster.water(middle, depths=depths)
    written = geotiffy.open(depths).read()
    assert np.nanmin(written) == np.nanmax(written) == 3
    assert np.count_nonzero(~np.isnan(written)) == 400
    with pytest.raises(geotiffy.Error, match="exists"):
        raster.water(middle, depths=depths)
    raster.water(middle, depths=depths, overwrite=True)
    with pytest.raises(ValueError, match="overwrite"):
        raster.water(middle, overwrite=True)
    with pytest.raises(geotiffy.Error, match="outside the layer"):
        raster.water((WEST - 5, NORTH))
    geotiffy.write(tmp_path / "nowhere.tif", ground)
    with pytest.raises(geotiffy.Error, match="no coordinate system"):
        geotiffy.open(tmp_path / "nowhere.tif").water((20, 20), 4326)


@pytest.fixture
def wall(tmp_path):
    """Flat ground at 100 m with a wall 10 m high across it, on pixels of 1 m, and an eye 30 m west of it."""
    ground = np.full((80, 120), 100, "float32")
    ground[:, 50] = 110
    place = {"crs": 32631, "bounds": (WEST, NORTH - 80, WEST + 120, NORTH)}
    geotiffy.write(tmp_path / "wall.tif", ground, units="m", **place)
    return geotiffy.open(tmp_path / "wall.tif"), (WEST + 20.5, NORTH - 40.5)


def test_a_viewshed_sees_up_to_a_wall_and_over_it_only_what_stands_high(wall, tmp_path):
    raster, eye = wall
    view = raster.viewshed(eye)
    assert (view.eye, view.ground, view.eye_height, view.target_height) == (eye, 100, 1.6, 0)
    assert (view.as_far_as, view.unit, view.in_metres, view.reduction) == (None, "m", True, 1)
    assert view.seen_area == pytest.approx(51 * 80 * GROUND, rel=1e-3)
    assert view.unseen_area == pytest.approx(69 * 80 * GROUND, rel=1e-3)
    assert raster.viewshed(eye, target_height=30).unseen_area == 0
    close = raster.viewshed(eye, as_far_as=10)
    assert (close.as_far_as, close.unseen_area) == (10, 0)
    assert close.seen_area == pytest.approx(math.pi * 100, rel=0.1)
    # In degrees, with the place of the eye in them.
    degrees = (3 + 20.5 / 78_715, 45.000257)
    assert raster.viewshed(degrees, 4326).eye == pytest.approx(degrees, abs=1e-9)

    seen, needed = tmp_path / "seen.tif", tmp_path / "needed.tif"
    raster.viewshed(eye, seen=seen, heights_needed=needed)
    seen_values = geotiffy.open(seen).read()
    assert seen_values.shape == (80, 120)
    assert np.array_equal(seen_values[40], (np.arange(120) <= 50).astype("float32"))
    needed_values = geotiffy.open(needed).read()
    assert (needed_values[40, :51] == 0).all()
    # Behind the wall, more the further: the line over its top.
    assert needed_values[40, 80] == pytest.approx(18.4, abs=0.05)
    assert np.all(np.diff(needed_values[40, 51:]) > 0)
    with pytest.raises(geotiffy.Error, match="exists"):
        raster.viewshed(eye, seen=seen)
    raster.viewshed(eye, seen=seen, overwrite=True)
    with pytest.raises(ValueError, match="overwrite"):
        raster.viewshed(eye, overwrite=True)
    with pytest.raises(ValueError, match="the same file"):
        raster.viewshed(eye, seen=seen, heights_needed=seen, overwrite=True)
    for wrong, message in [
        ({"at": (WEST - 5, NORTH)}, "outside the layer"),
        ({"as_far_as": 0}, "more than 0"),
        ({"eye_height": -1}, "height of the eye"),
        ({"target_height": math.nan}, "height of what is looked at"),
    ]:
        with pytest.raises(geotiffy.Error, match=message):
            raster.viewshed(**{"at": eye, **wrong})


def test_ponds_are_found_with_what_holds_them_and_a_drain_empties_one(tmp_path):
    """Ground that falls 1 % to the west, on pixels of 10 cm, with a basin 30 cm deep and 4 m wide, and a building."""
    ground = np.tile(np.arange(300, dtype="float32") * 0.001, (160, 1))
    ground[60:100, 40:80] = 0.04 - 0.3
    ground[50:110, 130:190] = 4
    # A dent in its roof.
    ground[70:90, 150:170] = 3.9
    place = {"crs": 32631, "bounds": (WEST, NORTH - 16, WEST + 30, NORTH)}
    geotiffy.write(tmp_path / "site.tif", ground, units="m", **place)
    raster = geotiffy.open(tmp_path / "site.tif")
    found = raster.ponds(tmp_path / "ponds.gpkg")
    assert (found.smaller, found.unit, found.in_metres) == (0, "m", True)
    basin, roof = found.ponds
    assert (basin.number, basin.place, basin.held_by, basin.unseen) == (1, "ground", "step", 0)
    assert (basin.depth, basin.level) == (pytest.approx(0.299, abs=1e-4), pytest.approx(0.039, abs=1e-4))
    assert basin.rise == pytest.approx(0.299, abs=1e-4)
    assert basin.area == pytest.approx(16 * GROUND, rel=1e-4)
    assert basin.volume == pytest.approx(16 * 0.299 * GROUND, rel=1e-3)
    assert basin.drains > basin.area
    assert basin.spill[0] == pytest.approx(WEST + 3.95)
    assert (roof.place, roof.depth) == ("roof", pytest.approx(0.1, abs=1e-4))
    assert "2 features" in repr(geotiffy.open_vector(tmp_path / "ponds.gpkg"))

    drain = (WEST + 6, NORTH - 8)
    left = raster.ponds(drains=[drain])
    assert [pond.place for pond in left.ponds] == ["roof"]
    # The same place in degrees.
    assert raster.ponds(drains=[(3 + 6 / 78_715, 45.000257 + 12.5 / 111_130)], crs=4326).ponds == left.ponds

    # Who says that the building is something else has it taken off.
    raster.not_ground(tmp_path / "kinds.tif", kinds=True)
    kinds = geotiffy.open(tmp_path / "kinds.tif")
    assert raster.ponds(kinds=kinds) == found
    marks = np.nan_to_num(kinds.read())
    geotiffy.write(tmp_path / "trees.tif", (marks > 0).astype("uint8"), **place)
    assert [pond.place for pond in raster.ponds(kinds=tmp_path / "trees.tif").ponds] == ["ground"]
    assert [pond.place for pond in raster.ponds(as_is=True).ponds] == ["ground", "ground"]
    assert raster.ponds(least_depth=0.2).smaller == 1

    with pytest.raises(geotiffy.Error, match="exists"):
        raster.ponds(tmp_path / "ponds.gpkg")
    with pytest.raises(geotiffy.Error, match="outside the layer"):
        raster.ponds(drains=[(0, 0)])
    with pytest.raises(ValueError, match="as_is"):
        raster.ponds(kinds=kinds, as_is=True)
    with pytest.raises(ValueError, match="overwrite"):
        raster.ponds(overwrite=True)


def test_what_was_seen_on_site_goes_from_a_layer_to_the_ponds_and_their_report(tmp_path):
    """Two basins in ground that falls to the west, and a layer that somebody drew with what was seen there."""
    ground = np.tile(np.arange(300, dtype="float32") * 0.001, (160, 1))
    ground[60:100, 40:80] = 0.04 - 0.3
    ground[70:90, 230:250] = 0.23 - 0.1
    geotiffy.write(tmp_path / "site.tif", ground, units="m", crs=32631, bounds=(WEST, NORTH - 16, WEST + 30, NORTH))
    raster = geotiffy.open(tmp_path / "site.tif")

    def square(column, row, seen):
        x, y = WEST + column * 0.1, NORTH - row * 0.1
        ring = [[x, y], [x + 0.5, y], [x + 0.5, y - 0.5], [x, y - 0.5], [x, y]]
        return {"type": "Feature", "properties": seen, "geometry": {"type": "Polygon", "coordinates": [ring]}}

    drawn = {
        "type": "FeatureCollection",
        "crs": {"type": "name", "properties": {"name": "EPSG:32631"}},
        "features": [
            square(235, 75, {"state": "Confirmed", "measured": 0.04, "on_path": 1, "note": "by the door"}),
            square(150, 20, {"state": "not there"}),
        ],
    }
    (tmp_path / "seen.geojson").write_text(json.dumps(drawn))
    found = raster.ponds(
        tmp_path / "ponds.gpkg", as_is=True, checked=tmp_path / "seen.geojson", report=tmp_path / "ponds.html"
    )
    large, small = found.ponds
    assert (large.seen, found.not_found) == (None, 1)
    assert small.seen == geotiffy.PondSeen(state="confirmed", measured=0.04, on_path=True, note="by the door")
    page = (tmp_path / "ponds.html").read_text(encoding="utf-8")
    assert "<h2>Places for ice</h2>" in page and "4.0 cm, measured on site" in page
    assert str(tmp_path) not in page
    # The file of the ponds gives it back.
    again = raster.ponds(as_is=True, checked=tmp_path / "ponds.gpkg", checked_layer="ponds")
    assert (again.ponds[1].seen, again.not_found) == (small.seen, 0)
    assert raster.ponds(as_is=True).ponds[1].seen is None

    with pytest.raises(geotiffy.Error, match="exists"):
        raster.ponds(as_is=True, report=tmp_path / "ponds.html")
    raster.ponds(as_is=True, report=tmp_path / "ponds.html", units="us", overwrite=True)
    assert " gal of water" in (tmp_path / "ponds.html").read_text(encoding="utf-8")
    with pytest.raises(geotiffy.Error, match="cannot write"):
        raster.ponds(as_is=True, report=tmp_path / "site.tif", overwrite=True)
    assert geotiffy.open(tmp_path / "site.tif").read().shape == (160, 300)
    drawn["features"][0]["properties"]["state"] = "maybe"
    (tmp_path / "seen.geojson").write_text(json.dumps(drawn))
    with pytest.raises(geotiffy.Error, match='the state "maybe" of feature 1'):
        raster.ponds(as_is=True, checked=tmp_path / "seen.geojson")
    for wrong, message in [
        ({"units": "us"}, "units"),
        ({"checked_layer": "ponds"}, "checked_layer"),
        ({"report": tmp_path / "other.html", "units": "imperial"}, "units"),
    ]:
        with pytest.raises(ValueError, match=message):
            raster.ponds(as_is=True, **wrong)


def test_rain_fills_ponds_in_part_and_soaks_into_what_is_green(tmp_path):
    """Ground that falls 1 % to the west, on pixels of 10 cm, with a basin 30 cm deep and 4 m wide, half of it lawn."""
    ground = np.tile(np.arange(300, dtype="float32") * 0.001, (160, 1))
    ground[60:100, 40:80] = 0.04 - 0.3
    place = {"crs": 32631, "bounds": (WEST, NORTH - 16, WEST + 30, NORTH)}
    geotiffy.write(tmp_path / "site.tif", ground, units="m", **place)
    colours = np.full((3, 160, 300), 120, "uint8")
    colours[1, 80:] = 200
    geotiffy.write(tmp_path / "picture.tif", colours, **place)
    raster = geotiffy.open(tmp_path / "site.tif")
    assert raster.ponds(as_is=True).rain is None

    found = raster.ponds(tmp_path / "water.gpkg", as_is=True, rain=10)
    [basin] = found.ponds
    rain, after = found.rain, basin.after_rain
    # On the basin itself and the ground east of it, with a pixel more on each side, which falls into it too.
    wanted = 26.1 * 4.2 * 0.01 * GROUND
    assert after.volume == pytest.approx(wanted, rel=1e-3)
    assert (after.area, after.depth) == (pytest.approx(basin.area), pytest.approx(wanted / basin.area, rel=1e-3))
    assert after.share == pytest.approx(after.volume / basin.volume, rel=1e-4)
    assert (rain.millimetres, rain.soaks, rain.soaked) == (10, 0, 0)
    assert rain.fell == pytest.approx(30 * 16 * 0.01 * GROUND, rel=1e-4)
    assert rain.stands + rain.left + rain.elsewhere == pytest.approx(rain.fell)
    assert "1 feature" in repr(geotiffy.open_vector(tmp_path / "water.gpkg"))

    half = raster.ponds(as_is=True, rain=10, soaks=50, picture=tmp_path / "picture.tif")
    assert half.rain.soaked == pytest.approx(rain.fell / 4)
    assert half.ponds[0].after_rain.volume == pytest.approx(wanted * 0.75, rel=1e-3)
    geotiffy.open(tmp_path / "picture.tif").soft_ground(tmp_path / "soft.tif")
    assert raster.ponds(as_is=True, rain=10, soaks=50, soft=tmp_path / "soft.tif") == half
    with pytest.raises(geotiffy.Error, match="exists"):
        geotiffy.open(tmp_path / "picture.tif").soft_ground(tmp_path / "soft.tif")
    with pytest.raises(geotiffy.Error, match="colour"):
        raster.soft_ground(tmp_path / "other.tif")

    for wrong, why in [
        ({"rain": -1}, "0 or more"),
        ({"rain": 1, "soaks": 101, "soft": tmp_path / "soft.tif"}, "0 to 100 %"),
    ]:
        with pytest.raises(geotiffy.Error, match=why):
            raster.ponds(**wrong)
    for wrong, why in [
        ({"soaks": 50}, "for rain"),
        ({"rain": 1, "soaks": 50}, "where the ground is soft"),
        ({"rain": 1, "picture": "a.tif", "soft": "b.tif"}, "both"),
    ]:
        with pytest.raises(ValueError, match=why):
            raster.ponds(**wrong)


def test_ponds_of_a_raster_in_degrees_are_measured_on_the_ground(tmp_path):
    # Pixels of about 10 cm at 45 degrees north, where a degree is 78 847 m to the east and 111 132 m to the north.
    across, down = 0.1 / 78_847, 0.1 / 111_132
    ground = np.tile(np.arange(200, dtype="float32") * 0.001, (120, 1))
    ground[40:80, 60:100] = 0.06 - 0.3
    place = {"crs": 4326, "bounds": (3, 45, 3 + 200 * across, 45 + 120 * down)}
    geotiffy.write(tmp_path / "degrees.tif", ground, units="m", **place)
    raster = geotiffy.open(tmp_path / "degrees.tif")
    [basin] = raster.ponds().ponds
    assert (basin.area, basin.volume) == (pytest.approx(16, rel=2e-3), pytest.approx(16 * 0.299, rel=2e-3))
    assert (basin.held_by, basin.unseen) == ("step", 0)
    assert raster.ponds(drains=[(3 + 80 * across, 45 + 60 * down)]).ponds == []


def test_water_runs_down_a_valley_to_where_it_leaves_and_fills_a_hollow_on_the_way(tmp_path):
    # A valley along the eleventh row that falls to the east, with a hollow 3 m deep in its side, on pixels of 1 m.
    rows, columns = np.mgrid[0:20, 0:30]
    ground = (100 - 0.1 * columns + 0.5 * abs(rows - 10)).astype("float32")
    ground[5, 5] -= 3
    place = {"crs": 32631, "bounds": (WEST, NORTH - 20, WEST + 30, NORTH)}
    geotiffy.write(tmp_path / "valley.tif", ground, units="m", **place)
    raster = geotiffy.open(tmp_path / "valley.tif")
    filled, directions, drained = (tmp_path / name for name in ("filled.tif", "directions.tif", "drained.tif"))
    found = raster.flow(filled=filled, directions=directions, drained=drained)
    # The hollow fills up to its lowest neighbour, 0.6 m to the east and 1 m down the side.
    assert (found.raised, found.unit, found.in_metres, found.tiles) == (1, "m", True, 1)
    assert found.deepest == pytest.approx(2.4, abs=1e-4)
    # All the water leaves at the end of the valley.
    assert found.largest_drained == pytest.approx(600 * GROUND, rel=1e-6)
    heights = geotiffy.open(filled).read()
    assert heights[5, 5] == pytest.approx(101.4, abs=1e-4)
    assert heights[0, 0] == ground[0, 0]
    ways = geotiffy.open(directions).read()
    assert (ways[10, 29], ways[10, 0], ways[0, 15], ways[19, 15]) == (0, 1, 4, 64)
    areas = geotiffy.open(drained).read()
    assert areas[10, 29] == pytest.approx(600 * GROUND, rel=1e-6)
    assert areas[0, 0] == pytest.approx(GROUND, rel=1e-6)

    only = raster.flow(filled=tmp_path / "only.tif")
    assert only.largest_drained is None
    with pytest.raises(geotiffy.Error, match="exists"):
        raster.flow(drained=drained)
    raster.flow(drained=drained, overwrite=True)
    with pytest.raises(ValueError, match="at least one"):
        raster.flow()
    with pytest.raises(ValueError, match="the same file"):
        raster.flow(filled=filled, drained=filled)
    with pytest.raises(ValueError, match="no band 2"):
        raster.flow(drained=tmp_path / "other.tif", band=2)


def test_streams_of_two_valleys_join_and_their_land_is_one_basin(tmp_path):
    # Two valleys that fall to the east and meet halfway, on pixels of 1 m.
    rows, columns = np.mgrid[0:40, 0:60]
    valleys = np.minimum(abs(rows - 10), abs(rows - 30))
    side = np.where(columns < 30, valleys, abs(rows - 20))
    ground = (100 - 0.2 * columns + 0.5 * side).astype("float32")
    geotiffy.write(tmp_path / "ground.tif", ground, crs=32631, bounds=(WEST, NORTH - 40, WEST + 60, NORTH))
    raster = geotiffy.open(tmp_path / "ground.tif")
    streams, basins, outlines = (tmp_path / name for name in ("streams.gpkg", "basins.tif", "basins.gpkg"))
    found = raster.flow(streams=streams, basins=basins, basin_outlines=outlines, stream_area=0.02)
    assert found.stream_area == pytest.approx(0.02)
    assert found.stream_lines is not None and found.stream_lines >= 3
    # The streams of the two valleys are of order 1, and the one they join into is of order 2.
    assert found.highest_order == 2
    assert found.basin_count == found.outline_count
    numbers = geotiffy.open(basins).read()
    assert numbers.max() == found.basin_count
    # Where the valleys have joined, the land on both sides drains to the same outlet.
    assert numbers[15, 45] == numbers[25, 45] != 0
    assert streams.exists() and outlines.exists()
    with pytest.raises(geotiffy.Error, match="no place drains that much"):
        raster.flow(streams=tmp_path / "more.gpkg", stream_area=1000)
    with pytest.raises(geotiffy.Error, match="more than 0"):
        raster.flow(basins=tmp_path / "none.tif", stream_area=0)
    nothing = raster.flow(drained=tmp_path / "drained.tif")
    assert (nothing.stream_area, nothing.stream_lines, nothing.basin_count) == (None, None, None)


def test_a_line_of_sight_is_hidden_where_the_wall_rises_above_it(wall):
    raster, eye = wall
    end = (WEST + 80.5, NORTH - 40.5)
    sight = raster.line_of_sight([eye, end])
    assert not sight.seen
    assert (sight.eye, sight.target) == (pytest.approx(101.6), 100)
    [(start, stop)] = sight.hidden
    assert 29 < start < 30 < stop < 31
    assert isinstance(sight.line, np.ndarray) and len(sight.line) == len(sight.profile.distances)
    assert sight.line[0] == pytest.approx(101.6)
    assert sight.profile.values[0] == 100
    assert raster.line_of_sight([eye, end], target_height=30).seen
    # 130 m high, the eye sees over the wall: the line passes it at 115 m.
    assert raster.line_of_sight([eye, end], eye_height=30).seen
    with pytest.raises(geotiffy.Error, match="height of the eye"):
        raster.line_of_sight([eye, end], eye_height=-1)
    with pytest.raises(geotiffy.Error, match="heights under the first and the last"):
        raster.line_of_sight([(WEST - 5, NORTH - 40.5), end])


def test_between_two_heights_lie_the_top_of_the_box_and_the_volumes_against_each(tmp_path):
    surface = np.full((60, 80), 50, "float32")
    surface[20:40, 30:40] = 53
    place = {"crs": 32631, "bounds": (WEST, NORTH - 60, WEST + 80, NORTH)}
    geotiffy.write(tmp_path / "surface.tif", surface, units="m", **place)
    raster = geotiffy.open(tmp_path / "surface.tif")

    top = raster.between(52, 54)
    assert (top.lower, top.upper, top.in_metres) == (52, 54, True)
    assert top.area == pytest.approx(200 * GROUND, rel=1e-5)
    assert top.above_lower == raster.volume(52).above == pytest.approx(200 * GROUND, rel=1e-5)
    assert top.below_upper == raster.volume(54).below
    with pytest.raises(ValueError, match="not higher"):
        raster.between(54, 52)

    geotiffy.write(tmp_path / "shares.tif", surface, units="%", **place)
    shares = geotiffy.open(tmp_path / "shares.tif").between(52, 54)
    assert (shares.area, shares.above_lower, shares.below_upper) == (top.area, None, None)


def test_each_base_follows_from_the_outline_in_its_own_way(hills, heights):
    """On an even slope the tilted plane is the ground itself, and as much lies above the mean as is missing below it."""
    raster = geotiffy.open(hills)
    outline = box(100, 60, 200, 160)
    plane, lowest, mean = (raster.volume(base=base, outline=outline) for base in ("plane", "lowest", "mean"))
    inside = heights[60:160, 100:200]
    ground = 10_000 * 50 * GROUND
    assert plane.above + plane.below < ground * 0.01 and plane.base[1] > plane.base[0] + 200
    assert lowest.base[0] == lowest.base[1] == pytest.approx(inside.min(), abs=3)
    assert lowest.above == pytest.approx((inside.mean() - lowest.base[0]) * ground, rel=1e-3)
    assert mean.base[0] == pytest.approx(inside.mean(), abs=3)
    assert mean.above == pytest.approx(mean.below, rel=0.1) and mean.above > ground * 10


def test_bases_that_make_no_sense_are_refused(hills):
    raster = geotiffy.open(hills)
    corners = box(0, 0, 5, 5)
    for options in [
        {},
        {"level": 5, "base": "mean", "outline": corners},
        {"base": "mean"},
        {"level": 5, "outline_crs": 4326},
        {"level": 5, "outline": corners[:2]},
        {"base": "highest", "outline": corners},
    ]:
        with pytest.raises(ValueError):
            raster.volume(**options)
    with pytest.raises(ValueError, match="one of level"):
        raster.volumes("places.geojson")


def test_damage_is_listed_and_no_error(hills):
    raster = geotiffy.open(hills)
    check = raster.validate()
    assert (check.blocks, check.damaged, check.damage) == (2, 0, [])
    raster.close()
    content = bytearray(hills.read_bytes())
    place = len(content) * 3 // 4
    content[place : place + 8] = bytes(8)
    hills.write_bytes(content)
    check = geotiffy.open(hills).validate()
    assert (check.blocks, check.damaged) == (2, 1)
    [damage] = check.damage
    assert (damage.band, damage.overview, damage.in_mask) == (1, 0, False)
    assert damage.window.column == 256 and damage.message


def test_numbers_come_while_threads_share_the_raster(hills, heights):
    """Another raster that a tool needs is opened again, so that two tools never wait for each other's."""
    from concurrent.futures import ThreadPoolExecutor

    one, other = geotiffy.open(hills), geotiffy.open(hills)
    with ThreadPoolExecutor(8) as threads:
        pairs = [(one, other), (other, one)] * 10
        work = [threads.submit(lambda a, b: a.volume(against=b).net, *pair) for pair in pairs]
        assert [it.result(timeout=60) for it in work] == [0] * 20


def test_files_are_compared_by_their_values(tmp_path):
    old = np.full((4, 5), 10, "float32")
    old[0, 0] = np.nan
    new = old.copy()
    new[2, 3], new[1, 1], new[0, 1] = 12, 10.01, np.nan
    place = {"crs": 32631, "bounds": (WEST, NORTH - 4, WEST + 5, NORTH), "nodata": np.nan}
    geotiffy.write(tmp_path / "old.tif", old, **place)
    geotiffy.write(tmp_path / "new.tif", new, **place)
    raster = geotiffy.open(tmp_path / "old.tif")

    found = raster.compare(tmp_path / "new.tif", 0.02)
    assert (found.same, found.same_size, found.same_place, found.same_crs, found.same_number_of_bands) == (
        (False,) + (True,) * 4
    )
    assert found.obstacle is None and not found.resampled
    [band] = found.bands
    assert (band.pixels, band.different, band.only_first, band.only_second, band.same) == (18, 1, 1, 0, False)
    less = (new.astype("float64") - old)[~np.isnan(new)]
    assert band.mean == pytest.approx(less.mean()) and band.root_mean_square == pytest.approx(np.sqrt((less**2).mean()))
    assert band.largest == geotiffy.LargestDifference(2, 3, 2, WEST + 3.5, NORTH - 2.5)
    with pytest.raises(TypeError, match="same"):
        bool(found)

    itself = raster.compare(raster)
    assert itself.same and itself.bands[0].largest is None
    with raster.edit() as edit:
        edit.set(11, pixel=(0, 0))
        assert raster.compare(edit.view()).bands[0].only_second == 1
        edit.undo()
    geotiffy.write(tmp_path / "far.tif", old, **{**place, "bounds": (WEST + 100, NORTH, WEST + 105, NORTH + 4)})
    apart = raster.compare(tmp_path / "far.tif")
    assert not apart.same and apart.bands == [] and "overlap" in apart.obstacle
    with pytest.raises(geotiffy.Error, match="tolerance"):
        raster.compare(raster, -1)


def test_water_from_a_place_runs_down_the_valley_and_the_land_above_drains_to_it(tmp_path):
    # A valley that falls to the east, with a hollow 3 m deep in it, on pixels of 1 m.
    rows, columns = np.mgrid[0:40, 0:60]
    ground = (100 - 0.5 * columns + abs(rows - 20)).astype("float32")
    ground[18:23, 28:33] -= 3 + 0.5 * (columns[18:23, 28:33] - 28)
    geotiffy.write(tmp_path / "ground.tif", ground, crs=32631, bounds=(WEST, NORTH - 40, WEST + 60, NORTH))
    raster = geotiffy.open(tmp_path / "ground.tif")
    field = raster.flow_field()
    assert field.flow.raised > 0 and field.flow.largest_drained is not None
    start = (WEST + 10.5, NORTH - 20.5)
    way = field.downhill(start, path=tmp_path / "way.gpkg")
    assert way.line[0] == start and way.outlet == "edge"
    assert way.line[-1] == (WEST + 59.5, NORTH - 20.5)
    assert way.length == pytest.approx(49 / 0.9996)
    assert way.drop == pytest.approx(ground[20, 10] - ground[20, 59])
    assert len(way.along) == len(way.line)
    [hollow] = way.hollows
    assert hollow.depth > 3 and hollow.level > ground[20, 33] - 0.01
    assert 18 / 0.9996 < hollow.along < 28 / 0.9996
    assert (tmp_path / "way.gpkg").exists()
    # Deeper than the hollow, nothing is named.
    assert field.downhill(start, least_depth=10).hollows == []

    # Just beside the valley, the place is moved onto it; downstream of the hollow, all the valley above drains to it.
    land = field.drains_to((WEST + 50.5, NORTH - 23.5), snap=3, watershed=tmp_path / "watershed.shp")
    assert land.outlet == (WEST + 50.5, NORTH - 20.5)
    assert land.moved == 3
    assert land.pixels > 40 * 40
    assert land.area == pytest.approx(land.pixels * GROUND)
    assert (tmp_path / "watershed.shp").exists()
    with pytest.raises(geotiffy.Error, match="outside"):
        field.drains_to((WEST - 5, NORTH - 5))
    with pytest.raises(geotiffy.Error, match="at most 1000"):
        field.drains_to(start, snap=1001)
    with pytest.raises(ValueError, match="overwrite"):
        field.downhill(start, overwrite=True)
    with pytest.raises(geotiffy.Error, match="exists"):
        field.downhill(start, path=tmp_path / "way.gpkg")
