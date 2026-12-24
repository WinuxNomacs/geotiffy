"""Shapes made from shapes: buffers, dissolving, hulls, centroids, simplifying, densifying, fixing, and merging layers."""

import json
import warnings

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
