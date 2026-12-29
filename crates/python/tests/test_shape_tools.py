"""Shapes made from shapes: buffers, dissolving, hulls, centroids, simplifying, densifying, fixing, and merging layers."""

import json
import os
import warnings

import numpy as np
import pytest

import geotiffy


def layer(path, *features, epsg=32632):
    """A GeoJSON file of features, each a shape and its values, in a coordinate system by its EPSG code."""
    features = [{"type": "Feature", "properties": properties, "geometry": shape} for shape, properties in features]
    crs = {"type": "name", "properties": {"name": f"urn:ogc:def:crs:EPSG::{epsg}"}}
    path.write_text(json.dumps({"type": "FeatureCollection", "crs": crs, "features": features}))
    return geotiffy.open_vector(path)


def square(west, south, side=10):
    east, north = west + side, south + side
    return {
        "type": "Polygon",
        "coordinates": [[[west, south], [east, south], [east, north], [west, north], [west, south]]],
    }


@pytest.fixture
def squares(tmp_path):
    """Two squares side by side of kind "a", and one of kind "b" apart from them, in metres."""
    return layer(
        tmp_path / "squares.geojson",
        (square(0, 0), {"kind": "a", "height": 1}),
        (square(10, 0), {"kind": "a", "height": 2}),
        (square(30, 0), {"kind": "b", "height": 3}),
    )


def rounded(bounds):
    return tuple(round(side, 6) for side in bounds)


def test_the_tools_make_new_files_of_features_and_say_what_they_made(squares, tmp_path):
    buffered = squares.buffer(tmp_path / "buffered.gpkg", 1)
    assert (buffered.made, buffered.left_out, buffered.problems) == (3, 0, ())
    assert buffered.vector.feature_count == 3
    assert rounded(buffered.vector.bounds) == (-1, -1, 41, 11)
    assert buffered.vector.crs.epsg == 32632
    assert buffered.vector.features()[1].values == {"kind": "a", "height": 2}
    shrunk = squares.buffer(tmp_path / "shrunk.gpkg", -2, corners="mitred", where="kind = 'b'")
    assert (shrunk.made, rounded(shrunk.vector.bounds)) == (1, (32, 2, 38, 8))
    gone = squares.buffer(tmp_path / "gone.gpkg", -6)
    assert (gone.made, gone.left_out) == (0, 3)
    assert squares.buffer(tmp_path / "one.gpkg", 1, ends="square", dissolve=True).made == 1

    assert squares.dissolve(tmp_path / "kinds.gpkg", by=["kind"]).made == 2
    assert squares.dissolve(tmp_path / "all.gpkg").made == 1
    assert squares.hull(tmp_path / "hull.gpkg").made == 1
    assert squares.hull(tmp_path / "hulls.gpkg", each=True).made == 3
    assert squares.hull(tmp_path / "hull-kinds.gpkg", by="kind").made == 2
    assert squares.hull(tmp_path / "concave.gpkg", concave=2).vector.with_polygons == 1
    # The convex hull of a C is a square, which a concave one cuts into.
    c = [[0, 0], [30, 0], [30, 10], [10, 10], [10, 20], [30, 20], [30, 30], [0, 30], [0, 0]]
    shaped = layer(tmp_path / "c.geojson", ({"type": "Polygon", "coordinates": [c]}, {}))
    assert shaped.hull(tmp_path / "c-convex.gpkg").vector.corner_count == 5
    assert shaped.hull(tmp_path / "c-concave.gpkg", concave=2).vector.corner_count > 5

    middles = squares.centroids(tmp_path / "middles.gpkg").vector
    assert (middles.with_points, rounded(middles.bounds)) == (3, (5, 5, 35, 5))
    assert squares.centroids(tmp_path / "inside.gpkg", inside=True).vector.with_points == 3
    assert squares.simplify(tmp_path / "simple.gpkg", 0.5).vector.corner_count == 15
    # Each edge of 10 m in five pieces of 2 m: 20 corners and the closing one, for each square.
    assert squares.densify(tmp_path / "dense.gpkg", 2).vector.corner_count == 63
    outlines = squares.outlines(tmp_path / "outlines.gpkg", rows=[0, 2]).vector
    assert (outlines.with_lines, outlines.with_polygons) == (2, 0)
    closed = outlines.lines_to_polygons(tmp_path / "closed.gpkg").vector
    assert (closed.with_lines, closed.with_polygons) == (0, 2)
    assert squares.parts(tmp_path / "parts.gpkg").made == 3
    degrees = squares.reproject(tmp_path / "degrees.gpkg", 4326).vector
    assert degrees.crs.epsg == 4326
    assert 4 < degrees.bounds[0] < 9 and abs(degrees.bounds[1]) < 1e-6

    with pytest.warns(geotiffy.NotKept, match="GeoJSON holds longitudes and latitudes"):
        squares.parts(tmp_path / "parts.geojson")
    with pytest.raises(ValueError, match="where or of rows, not both"):
        squares.parts(tmp_path / "x.gpkg", where="kind = 'a'", rows=[0])
    with pytest.raises(geotiffy.Error, match="the distance must be a number other than 0"):
        squares.buffer(tmp_path / "x.gpkg", 0)
    with pytest.raises(ValueError, match='there is no column "colour"'):
        squares.dissolve(tmp_path / "x.gpkg", by=["colour"])
    with pytest.raises(ValueError, match="ends are round, square or flat"):
        squares.buffer(tmp_path / "x.gpkg", 1, ends="pointy")
    with pytest.raises(ValueError, match="around each feature or around those of the same values"):
        squares.hull(tmp_path / "x.gpkg", each=True, by=["kind"])
    with pytest.raises(geotiffy.Error, match="exists"):
        squares.parts(tmp_path / "parts.gpkg")
    assert squares.parts(tmp_path / "parts.gpkg", overwrite=True).made == 3


def test_check_shapes_names_what_breaks_the_rules_and_fix_mends_it(tmp_path):
    bowtie = {"type": "Polygon", "coordinates": [[[0, 0], [10, 10], [10, 0], [0, 10], [0, 0]]]}
    shapes = layer(tmp_path / "bowtie.geojson", (square(20, 0), {"n": 1}), (bowtie, {"n": 2}))
    assert shapes.check_shapes() == [geotiffy.ShapeProblem(1, "polygon 1: the outline crosses itself")]
    assert shapes.check_shapes(where="n = 1") == []
    assert shapes.check_shapes(rows=[1])[0].feature == 1

    fixed = shapes.fix(tmp_path / "fixed.gpkg")
    assert (fixed.made, fixed.problems) == (2, ())
    assert fixed.vector.check_shapes() == []
    assert fixed.vector.features()[1].values == {"n": 2}


def test_layers_merge_into_one_with_a_column_naming_where_each_came_from(squares, tmp_path):
    fences = layer(
        tmp_path / "fences.geojson",
        ({"type": "LineString", "coordinates": [[0, 20], [10, 20]]}, {"kind": "fence", "length": 10.5}),
        ({"type": "LineString", "coordinates": [[0, 40], [10, 40]]}, {"kind": "wall", "length": 10}),
    )
    merged = squares.merge([fences], tmp_path / "merged.gpkg")
    assert (merged.feature_count, merged.with_lines, merged.with_polygons) == (5, 2, 3)
    assert [column.name for column in merged.columns] == ["kind", "height", "length", "layer"]
    told = merged.features()
    assert (told[0].values["layer"], told[4].values["layer"]) == ("squares", "fences")
    with pytest.raises(TypeError, match="merge takes layers"):
        squares.merge(["fences.geojson"], tmp_path / "x.gpkg")


def test_a_table_of_points_is_worked_on_in_the_coordinate_system_it_was_given(tmp_path):
    table = tmp_path / "wells.csv"
    table.write_text("x,y,name\n500000,5000000,north\n500100,5000000,south\n")
    wells = geotiffy.open_points(table, crs=32632)
    with warnings.catch_warnings():
        warnings.simplefilter("error")
        rings = wells.buffer(tmp_path / "rings.gpkg", 10)
    assert rings.vector.crs.epsg == 32632
    assert rounded(rings.vector.bounds) == (499990, 4999990, 500110, 5000010)
    merged = wells.merge([wells], tmp_path / "twice.gpkg")
    assert (merged.feature_count, merged.crs.epsg) == (4, 32632)


def line(*corners):
    return {"type": "LineString", "coordinates": [list(corner) for corner in corners]}


def point(x, y):
    return {"type": "Point", "coordinates": [x, y]}


@pytest.fixture
def cutter(tmp_path):
    """A polygon from 5 to 35 east, over all three squares."""
    polygon = {"type": "Polygon", "coordinates": [[[5, 0], [35, 0], [35, 10], [5, 10], [5, 0]]]}
    return layer(tmp_path / "cutter.geojson", (polygon, {"zone": "z"}))


def picked(made, where):
    return len(made.vector.select(where))


def test_features_are_cut_and_overlaid_with_those_of_another_layer(squares, cutter, tmp_path):
    clipped = squares.clip(tmp_path / "clipped.gpkg", cutter)
    assert (clipped.made, clipped.left_out) == (3, 0)
    assert [column.name for column in clipped.vector.columns] == ["kind", "height"]
    assert rounded(clipped.vector.bounds) == (5, 0, 35, 10)
    outside = squares.difference(tmp_path / "outside.gpkg", cutter)
    assert (outside.made, outside.left_out) == (2, 1)
    both = squares.intersection(tmp_path / "both.gpkg", cutter)
    assert [column.name for column in both.vector.columns] == ["kind", "height", "zone"]
    assert picked(both, "zone = 'z' and kind = 'a'") == 2
    assert squares.symmetrical_difference(tmp_path / "one.gpkg", cutter).made == 3
    assert squares.union(tmp_path / "union.gpkg", cutter).made == 6
    some = squares.clip(tmp_path / "some.gpkg", cutter, where="kind = 'b'", other_where="zone = 'z'")
    assert some.made == 1
    assert squares.clip(tmp_path / "none.gpkg", cutter, other_rows=[]).made == 0
    # The same name in both gets a number.
    itself = squares.intersection(tmp_path / "itself.gpkg", squares, rows=[0], other_rows=[0])
    assert [column.name for column in itself.vector.columns] == ["kind", "height", "kind_2", "height_2"]

    with pytest.raises(geotiffy.Error, match="the other layer has no polygons to cut with"):
        cutter.clip(tmp_path / "x.gpkg", layer(tmp_path / "dots.geojson", (point(1, 1), {})))
    with pytest.raises(TypeError, match=r"the other is a layer that geotiffy\.open_vector read"):
        squares.clip(tmp_path / "x.gpkg", "cutter.geojson")
    with pytest.raises(ValueError, match="other_where or of other_rows, not both"):
        squares.clip(tmp_path / "x.gpkg", cutter, other_where="zone = 'z'", other_rows=[0])
    with pytest.raises(ValueError, match="there is no feature 5: there are 1"):
        squares.clip(tmp_path / "x.gpkg", cutter, other_rows=[5])


def test_lines_cross_split_and_enclose(squares, tmp_path):
    lines = layer(
        tmp_path / "lines.geojson",
        (line((0, 5), (40, 5)), {"name": "h"}),
        (line((15, 0), (15, 10)), {"name": "v"}),
        (line((25, -5), (25, 15)), {"name": "w"}),
    )
    crossings = lines.crossings(tmp_path / "crossings.gpkg")
    assert (crossings.made, crossings.vector.with_points) == (2, 2)
    across = lines.crossings(tmp_path / "across.gpkg", lines, where="name <> 'h'", other_where="name = 'h'")
    assert across.made == 2
    assert {feature.values["name_2"] for feature in across.vector.features()} == {"h"}
    assert squares.split(tmp_path / "split.gpkg", lines).made == 8
    ring = layer(
        tmp_path / "ring.geojson",
        (line((0, 0), (10, 0), (10, 10)), {}),
        (line((10, 10), (0, 10), (0, 0)), {}),
        (line((3, -1), (3, 11)), {}),
    )
    enclosed = ring.lines_to_polygons(tmp_path / "enclosed.gpkg", enclosed=True)
    assert (enclosed.made, enclosed.vector.with_polygons) == (2, 2)
    assert picked(enclosed, "$area > 69 and $area < 71") == 1
    with pytest.raises(ValueError, match="other_where and other_rows are for another layer"):
        lines.crossings(tmp_path / "x.gpkg", other_where="name = 'h'")


def test_features_take_the_values_of_those_that_match_by_a_column_or_by_location(squares, cutter, tmp_path):
    kinds = tmp_path / "kinds.csv"
    kinds.write_text("kind,label\na,Alpha\nb,Beta\na,Again\n")
    joined = squares.join(tmp_path / "joined.gpkg", kinds, "kind")
    assert joined.made == 5
    assert [column.name for column in joined.vector.columns] == ["kind", "height", "kind_2", "label"]
    first = squares.join(tmp_path / "first.gpkg", kinds, "kind", matches="first", other_where="label <> 'Alpha'")
    assert [feature.values["label"] for feature in first.vector.features()] == ["Again", "Again", "Beta"]
    summaries = squares.join(tmp_path / "summaries.gpkg", squares, "kind", matches="summaries")
    assert [feature.values["count"] for feature in summaries.vector.features()] == [2, 2, 1]
    assert [feature.values["height_sum"] for feature in summaries.vector.features()] == [3, 3, 3]
    owners = tmp_path / "owners.csv"
    owners.write_text("code,owner\n3,town\n")
    matched = squares.join(tmp_path / "owned.gpkg", owners, "height", other_column="code", only_matched=True)
    assert (matched.made, matched.left_out) == (1, 2)

    within = squares.join_location(tmp_path / "within.gpkg", cutter, ["within"], only_matched=True)
    assert (within.made, within.left_out) == (1, 2)
    points = layer(
        tmp_path / "points.geojson",
        (point(2, 2), {"n": 1}),
        (point(12, 2), {"n": 2}),
        (point(15, 5), {"n": 3}),
        (point(24, 5), {"n": 4}),
    )
    summed = squares.join_location(tmp_path / "summed.gpkg", points, matches="summaries")
    assert [feature.values["n_sum"] for feature in summed.vector.features()] == [1, 5, None]
    most = points.join_location(tmp_path / "most.gpkg", squares, matches="most", only_matched=True)
    assert most.made == 3

    counts = squares.count_in(tmp_path / "counts.gpkg", points, weight="n")
    assert [(feature.values["count"], feature.values["n_sum"]) for feature in counts.vector.features()] == [
        (1, 1),
        (2, 5),
        (0, 0),
    ]
    lines = layer(tmp_path / "lines.geojson", (line((0, 5), (40, 5)), {}), (line((15, 0), (15, 10)), {}))
    lengths = [
        feature.values["length"]
        for feature in squares.count_in(tmp_path / "l.gpkg", lines, lengths=True).vector.features()
    ]
    # On the ellipsoid, which UTM stretches by a quarter of a percent here, far from the middle of its zone.
    assert [round(length) for length in lengths] == [10, 20, 10]

    nearest = points.nearest(tmp_path / "nearest.gpkg", squares)
    told = [(feature.values["height"], feature.values["distance"]) for feature in nearest.vector.features()]
    assert told == [(1, 0), (2, 0), (2, 0), (2, 4)]
    two = points.nearest(tmp_path / "two.gpkg", squares, count=2, rows=[3])
    assert [feature.values["distance"] for feature in two.vector.features()] == [4, 6]
    near = points.nearest(tmp_path / "near.gpkg", squares, within=1, only_matched=True)
    assert (near.made, near.left_out) == (3, 1)

    assert squares.select_by_location(cutter) == [0, 1, 2]
    assert squares.select_by_location(cutter, ["within"]) == [1]
    assert squares.select_by_location(points, ["within", "apart"], other_where="n = 1") == [1, 2]
    assert squares.select_by_location(cutter, ["within"], where="kind = 'b'") == []

    with pytest.raises(ValueError, match="matches are each, first or summaries"):
        squares.join(tmp_path / "x.gpkg", kinds, "kind", matches="most")
    with pytest.raises(ValueError, match="a test is intersects, touches"):
        squares.select_by_location(cutter, ["inside"])
    with pytest.raises(ValueError, match='there is no column "colour"'):
        squares.join(tmp_path / "x.gpkg", kinds, "colour")
    with pytest.raises(ValueError, match="other_layer is for the path of a table"):
        squares.join(tmp_path / "x.gpkg", cutter, "kind", other_layer="owners")
    with pytest.raises(geotiffy.Error, match="say how many of the nearest to take"):
        points.nearest(tmp_path / "x.gpkg", squares, count=0)


def test_a_table_of_points_is_paired_in_the_coordinate_system_it_was_given(squares, tmp_path):
    table = tmp_path / "wells.csv"
    table.write_text("x,y,weight\n2,2,1\n12,2,2\n15,5,3\n")
    with pytest.raises(geotiffy.Error, match="the other layer has no coordinate system and the first has one"):
        squares.count_in(tmp_path / "x.gpkg", geotiffy.open_points(table))
    counts = squares.count_in(tmp_path / "counts.gpkg", geotiffy.open_points(table, crs=32632), weight="weight")
    assert [feature.values["weight_sum"] for feature in counts.vector.features()] == [1, 5, 0]
    wells = geotiffy.open_points(table, crs=32632)
    assert wells.select_by_location(squares, ["within"], where="weight > 1") == [1, 2]


def high(x, y, z):
    return {"type": "Point", "coordinates": [x, y, z]}


@pytest.fixture
def heights(tmp_path):
    """The corners of a square and its middle, twice, with heights and levels."""
    return layer(
        tmp_path / "heights.geojson",
        (high(0, 0, 1), {"level": 1}),
        (high(10, 0, 2), {"level": 2}),
        (high(10, 10, 3), {"level": 3}),
        (high(0, 10, 4), {"level": 4}),
        (high(5, 5, 15), {"level": 5}),
        (high(5, 5, 15), {"level": 6}),
    )


def test_triangles_and_polygons_are_made_over_the_corners_and_count_those_made_one(heights, tmp_path):
    triangles = heights.delaunay(tmp_path / "triangles.gpkg")
    assert (triangles.made, triangles.merged, triangles.left_out) == (4, 1, 0)
    assert triangles.vector.with_polygons == 4
    cells = heights.voronoi(tmp_path / "cells.gpkg", margin=0)
    assert (cells.made, cells.merged) == (5, 1)
    assert rounded(cells.vector.bounds) == (0, 0, 10, 10)
    # Each keeps the values of the first feature at its place.
    assert sorted(feature.values["level"] for feature in cells.vector.features()) == [1, 2, 3, 4, 5]


def test_a_raster_is_made_of_the_values_between_the_points(heights, tmp_path):
    made = heights.interpolate(tmp_path / "surface.tif", pixel_size=1)
    assert (made.points, made.merged, made.without_value, made.outside) == (5, 1, 0, 0)
    surface = made.raster
    assert (surface.width, surface.height, surface.crs.epsg) == (10, 10, 32632)
    values = surface.read()
    # On the plane 1 + 0.1 x + 2.7 y through (0, 0), (10, 0) and (5, 5), at the middle of the pixel at (4.5, 0.5).
    assert values[9, 4] == pytest.approx(1 + 0.1 * 4.5 + 2.7 * 0.5, abs=1e-5)

    near = heights.interpolate(
        tmp_path / "near.tif", by="distance", values="level", points=1, like=surface, area=(0, 0, 5, 10)
    ).raster
    levels = near.read()
    assert (levels[9, 0], levels[4, 4]) == (1, 5.5)
    assert np.isnan(levels[0, 9])

    with pytest.raises(ValueError, match='power, points and within are for by="distance"'):
        heights.interpolate(tmp_path / "wrong.tif", pixel_size=1, points=3)
    with pytest.raises(TypeError, match="unexpected keyword argument 'resampling'"):
        heights.interpolate(tmp_path / "wrong.tif", pixel_size=1, resampling="cubic")
    with pytest.raises(geotiffy.Error, match="the pixels need a size, or to be those of another file"):
        heights.interpolate(tmp_path / "wrong.tif")
    with pytest.raises(ValueError, match='there is no column "depth"'):
        heights.interpolate(tmp_path / "wrong.tif", pixel_size=1, values="depth")
    assert not (tmp_path / "wrong.tif").exists()


def test_heatmaps_and_line_density_add_up_to_what_they_count(heights, tmp_path):
    made = heights.heatmap(tmp_path / "heat.tif", radius=5, pixel_size=1)
    assert (made.used, made.without_value, made.outside) == (6, 0, 0)
    # The points widened by the radius.
    assert (made.raster.width, made.raster.height) == (20, 20)
    # Per square kilometre, on pixels of a millionth of one.
    assert np.nansum(made.raster.read()) / 1e6 == pytest.approx(6, rel=0.02)
    weighed = heights.heatmap(tmp_path / "weighed.tif", radius=5, weight="level", pixel_size=1)
    assert np.nansum(weighed.raster.read()) / 1e6 == pytest.approx(21, rel=0.02)
    assert heights.suggested_radius(weight="level") > 0

    line = layer(tmp_path / "line.geojson", ({"type": "LineString", "coordinates": [[0, 0], [100, 0]]}, {}))
    density = line.line_density(tmp_path / "density.tif", radius=10, pixel_size=1)
    assert density.used == 1
    # Kilometres per square kilometre over square kilometres: the 0.1 km of the line.
    assert np.nansum(density.raster.read()) / 1e6 == pytest.approx(0.1, rel=0.02)

    with pytest.raises(geotiffy.Error, match="feature 0 is a line: a heatmap is made of points"):
        line.heatmap(tmp_path / "wrong.tif", radius=5, pixel_size=1)
    with pytest.raises(ValueError, match='there is no column "depth"'):
        heights.heatmap(tmp_path / "wrong.tif", radius=5, weight="depth", pixel_size=1)
    with pytest.raises(TypeError, match="unexpected keyword argument 'resampling'"):
        line.line_density(tmp_path / "wrong.tif", radius=5, pixel_size=1, resampling="cubic")
    assert not (tmp_path / "wrong.tif").exists()


def test_features_are_rasterized_and_distances_measured_to_them_and_to_cells(squares, heights, tmp_path):
    made = squares.rasterize(tmp_path / "heights.tif", values="height", pixel_size=1)
    assert (made.rasterized, made.without_value, made.outside) == (3, 0, 0)
    burned = made.raster
    assert (burned.width, burned.height, burned.bands[0].kind) == (40, 10, "Byte")
    values = burned.read()
    assert [np.count_nonzero(values == height) for height in (1, 2, 3)] == [100, 100, 100]
    counted = squares.rasterize(tmp_path / "count.tif", overlap="sum", elsewhere=0, pixel_size=1).raster.read()
    assert (counted[0, 5], counted[0, 25]) == (1, 0)
    # The two points at (5, 5), of the levels 5 and 6, in one pixel.
    for overlap, level in (("sum", 11), ("highest", 6), ("lowest", 5)):
        levels = heights.rasterize(tmp_path / f"{overlap}.tif", values="level", overlap=overlap, pixel_size=1)
        assert levels.raster.read()[5, 5] == level, overlap

    near = squares.distance(tmp_path / "near.tif", within=5, pixel_size=1)
    assert near.measured == 3
    distances = near.raster.read()
    assert (near.raster.width, near.raster.height) == (50, 20)
    assert distances[10, 10] == 0
    assert np.nanmax(distances) <= 5

    # From the middle of column 25 to that of column 30, the first of the square of height 3.
    cells = burned.distance(tmp_path / "cells.tif", to_values=[3])
    assert cells.measured == 100
    assert cells.raster.read()[4, 25] == pytest.approx(5)
    within = burned.distance(tmp_path / "within.tif", to_values=[3], within=3).raster.read()
    assert np.isnan(within[4, 25])

    with pytest.raises(ValueError, match='overlap is "last", "sum", "lowest" or "highest"'):
        squares.rasterize(tmp_path / "wrong.tif", overlap="most", pixel_size=1)
    with pytest.raises(ValueError, match="the values are those of a column or the heights, not both"):
        squares.rasterize(tmp_path / "wrong.tif", values="height", heights=True, pixel_size=1)
    with pytest.raises(geotiffy.Error, match="no cell of band 1 has one of the values"):
        burned.distance(tmp_path / "wrong.tif", to_values=[99])
    with pytest.raises(geotiffy.Error, match="the pixels need a size, or to be those of another file"):
        squares.distance(tmp_path / "wrong.tif")
    assert not (tmp_path / "wrong.tif").exists()


@pytest.fixture
def plane(tmp_path):
    """A raster over the squares, of pixels of a metre, each holding the number of its column, and twice that in band 2."""
    columns = np.tile(np.arange(40, dtype=np.float32), (10, 1))
    path = tmp_path / "plane.tif"
    geotiffy.write(path, np.stack([columns, 2 * columns]), crs=32632, bounds=(0, 0, 40, 10))
    return geotiffy.open(path)


def values_of(made, column):
    return [feature.values[column] for feature in made.vector.features()]


def test_points_take_the_values_of_a_raster_between_the_four_nearest_pixels_or_of_the_nearest(plane, tmp_path):
    multipoint = {"type": "MultiPoint", "coordinates": [[1, 1], [2, 2]]}
    points = layer(
        tmp_path / "points.geojson",
        (point(5.2, 5), {"id": 1}),
        (point(20.5, 3), {"id": 2}),
        (point(100, 5), {"id": 3}),
        (multipoint, {"id": 4}),
        (point(-50, 5), {"id": 5}),
    )
    made = points.values_at(tmp_path / "valued.gpkg", plane)
    assert (made.made, made.without_value, made.several) == (5, 2, 1)
    # From the middles of columns 4 and 5, at 4.5 and 5.5.
    assert values_of(made, "plane") == [pytest.approx(4.7), 20, None, None, None]
    nearest = points.values_at(tmp_path / "nearest.gpkg", plane, nearest=True, name="column", where="id = 1")
    assert values_of(nearest, "column") == [5]
    both = points.values_at(tmp_path / "both.gpkg", os.fspath(plane.path), band=[1, 2], rows=[1])
    assert (values_of(both, "plane_1"), values_of(both, "plane_2")) == ([20], [40])

    with pytest.raises(ValueError, match="there is no band 3: the file has 2"):
        points.values_at(tmp_path / "wrong.gpkg", plane, band=3)
    with pytest.raises(TypeError, match=r"a raster is one that geotiffy\.open read, or its path, and not int"):
        points.values_at(tmp_path / "wrong.gpkg", 5)
    with pytest.raises(geotiffy.Error, match="feature 0 is a polygon: values are read at points"):
        layer(tmp_path / "square.geojson", (square(0, 0), {})).values_at(tmp_path / "wrong.gpkg", plane)
    assert not (tmp_path / "wrong.gpkg").exists()


def test_polygons_take_statistics_of_the_pixels_whose_middle_lies_inside(squares, plane, tmp_path):
    made = squares.stats_in(tmp_path / "summed.gpkg", plane, stats=["pixels", "mean", "median", "range"], prefix="p")
    assert (made.made, made.without_value, made.too_small) == (3, 0, 0)
    assert values_of(made, "p_pixels") == [100, 100, 100]
    assert values_of(made, "p_mean") == [pytest.approx(4.5), pytest.approx(14.5), pytest.approx(34.5)]
    assert values_of(made, "p_median") == [pytest.approx(4.5), pytest.approx(14.5), pytest.approx(34.5)]
    assert values_of(made, "p_range") == [pytest.approx(9)] * 3
    assert values_of(made, "kind") == ["a", "a", "b"]
    default = squares.stats_in(tmp_path / "default.gpkg", plane, band=2, rows=[2])
    assert values_of(default, "plane_highest") == [pytest.approx(78)]

    path = tmp_path / "classes.tif"
    geotiffy.write(
        path,
        np.where(np.arange(40) < 15, 1, 2).astype(np.uint8)[None, :].repeat(10, 0),
        crs=32632,
        bounds=(0, 0, 40, 10),
    )
    classes = squares.stats_in(tmp_path / "classes.gpkg", path, stats=["most-common", "shares"], prefix="c")
    # The middle square is half of each, and the lowest of two as common is the most common.
    assert values_of(classes, "c_most_common") == [1, 1, 2]
    assert values_of(classes, "c_1") == [pytest.approx(100), pytest.approx(50), pytest.approx(0)]
    assert values_of(classes, "c_2") == [pytest.approx(0), pytest.approx(50), pytest.approx(100)]
    tiny = {"type": "Polygon", "coordinates": [[[5.1, 5.1], [5.3, 5.1], [5.3, 5.3], [5.1, 5.1]]]}
    odd = layer(tmp_path / "odd.geojson", (tiny, {}), (square(100, 0), {}), (square(-50, 0), {}))
    told = odd.stats_in(tmp_path / "odd.gpkg", plane)
    assert (told.without_value, told.too_small) == (2, 1)
    assert values_of(told, "plane_pixels") == [1, 0, 0]

    with pytest.raises(ValueError, match='"mode" is none of pixels, sum, mean'):
        squares.stats_in(tmp_path / "wrong.gpkg", plane, stats=["mode"])
    with pytest.raises(geotiffy.Error, match="band 1 holds fractions: the most common value"):
        squares.stats_in(tmp_path / "wrong.gpkg", plane, stats=["most-common"])
    with pytest.raises(geotiffy.Error, match="feature 0 is a point: statistics are taken in polygons"):
        layer(tmp_path / "point.geojson", (point(1, 1), {})).stats_in(tmp_path / "wrong.gpkg", plane)
    assert not (tmp_path / "wrong.gpkg").exists()


def test_corners_take_the_heights_of_a_raster_and_lines_follow_it_along_their_edges(plane, tmp_path):
    route = layer(tmp_path / "route.geojson", (line((0.5, 5), (10.5, 5)), {"name": "over"}))
    made = route.drape(tmp_path / "draped.gpkg", plane, above=50)
    assert (made.made, made.kept, made.between) == (1, 0, 0)
    [feature] = made.vector.features()
    assert [corner[2] for corner in feature.geometry["coordinates"]] == [pytest.approx(50), pytest.approx(60)]
    along = route.drape(tmp_path / "along.gpkg", plane, band=2, along_edges=True)
    [feature] = along.vector.features()
    corners = feature.geometry["coordinates"]
    # A corner a metre apart, each on the middle of a column, with twice its number.
    assert len(corners) == 11
    assert [corner[2] for corner in corners] == [pytest.approx(2 * corner[0] - 1) for corner in corners]
    beside = layer(
        tmp_path / "beside.geojson", (line((30.5, 5), (35.5, 5), (50, 5)), {}), (point(100, 5), {}), (point(-5, 5), {})
    )
    told = beside.drape(tmp_path / "beside.gpkg", plane)
    # The points beside the raster keep their own, and the end of the line beside it takes the height of the corner before.
    assert (told.kept, told.between) == (2, 1)
    [drawn, *_] = told.vector.features()
    line_corners = drawn.geometry["coordinates"]
    assert [corner[2] for corner in line_corners] == [pytest.approx(30), pytest.approx(35), pytest.approx(35)]
    with pytest.raises(TypeError, match="'list' object cannot be interpreted as an integer"):
        beside.drape(tmp_path / "wrong.gpkg", plane, band=[1, 2])
    assert not (tmp_path / "wrong.gpkg").exists()


def test_overwrite_never_replaces_a_file_that_the_result_is_made_from(squares, cutter, tmp_path):
    other = tmp_path / "cutter.geojson"
    like = tmp_path / "like.tif"
    hills = tmp_path / "surface.tif"
    geotiffy.write(hills, np.ones((4, 4), "float32"), crs=32631, bounds=(500000, 4000000, 500004, 4000004))
    raster = geotiffy.open(hills)
    raster.convert(like)
    with geotiffy.open(like) as same:
        tries = [
            (other, lambda: squares.clip(other, cutter, overwrite=True)),
            (other, lambda: squares.merge([cutter], other, overwrite=True)),
            (like, lambda: raster.convert(like, like=like, resampling="nearest", overwrite=True)),
            (like, lambda: raster.convert(like, like=same, resampling="nearest", overwrite=True)),
        ]
        for file, make in tries:
            before = file.read_bytes()
            with pytest.raises(geotiffy.Error, match=r"the file being read|is being read"):
                make()
            assert file.read_bytes() == before
