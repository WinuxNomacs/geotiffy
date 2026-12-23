"""Files of points, lines and polygons: what they hold, their pictures, and as layers of projects."""

import json
import os

import numpy as np
import pytest

import geotiffy

RED = (230, 25, 75)


def seen(picture):
    """What shows of a picture: the colour of a pixel that is see-through does not."""
    return picture[..., :3] * (picture[..., 3:] > 0), picture[..., 3]


def same(one, other):
    return all(np.array_equal(a, b) for a, b in zip(seen(one), seen(other), strict=True))


def collection(*features):
    features = [{"type": "Feature", "properties": properties, "geometry": shape} for shape, properties in features]
    return json.dumps({"type": "FeatureCollection", "features": features})


def square(west, south, east, north):
    corners = [[west, south], [east, south], [east, north], [west, north], [west, south]]
    return {"type": "Polygon", "coordinates": [corners]}


@pytest.fixture
def field(tmp_path):
    """A square in degrees, in the middle of the hills, and a point in it."""
    path = tmp_path / "field.geojson"
    spot = {"type": "Point", "coordinates": [3.019, 44.9955, 12.5]}
    inside = square(3.012, 44.993, 3.026, 44.998)
    path.write_text(collection((inside, {"name": "North", "trees": 12, "yield": 3.5}), (spot, {"name": "Well"})))
    return path


def test_a_vector_file_says_what_it_holds(field, hills):
    fields = geotiffy.open_vector(field)
    assert (fields.path, fields.format) == (str(field), "GeoJSON")
    assert fields.crs.epsg == 4326
    assert tuple(fields.bounds) == (3.012, 44.993, 3.026, 44.998)
    assert (fields.feature_count, fields.with_points, fields.with_lines, fields.with_polygons) == (2, 1, 0, 1)
    assert (fields.without_place, fields.corner_count, fields.heights) == (0, 6, (12.5, 12.5))
    columns = [(column.name, column.kind) for column in fields.columns]
    assert columns == [("name", "text"), ("trees", "whole number"), ("yield", "number")]
    assert "2 features" in repr(fields)

    with pytest.raises(geotiffy.Error, match=r"gone\.geojson"):
        geotiffy.open_vector(field.with_name("gone.geojson"))
    field.write_text("{")
    with pytest.raises(geotiffy.Error, match=r"field\.geojson"):
        geotiffy.open_vector(field)
    with pytest.raises(geotiffy.Error, match=r"hills\.tif"):
        geotiffy.open_vector(hills)


def test_a_vector_file_is_drawn_whole_in_the_look_it_is_given(field, tmp_path):
    fields = geotiffy.open_vector(field)
    picture = fields.picture(280)
    # Fourteen to five, in a margin of 4 pixels that holds the outer half of the outline.
    assert picture.shape == (105, 280, 4)
    # The fill lets what is below through, the point in it and the outline hide more.
    red, green, blue, opacity = picture[20, 60]
    assert (red, green, blue) == RED and 40 < opacity < 90
    assert picture[52, 140, 3] > 200 and picture[52, 2:7, 3].max() > opacity
    # Nothing is cut: the edge of the picture is empty.
    assert not picture[0, :, 3].any() and not picture[:, 0, 3].any() and not picture[-1, :, 3].any()

    blue = geotiffy.VectorStyle("#0082C8", line_width=0, point_size=0, fill=1)
    picture = fields.picture((50, 20), blue)
    assert picture.shape == (20, 50, 4)
    assert (picture == (0, 130, 200, 255)).all()

    fields.save_picture(tmp_path / "field.png", 280)
    assert np.array_equal(geotiffy.open(tmp_path / "field.png").picture(280), fields.picture(280))
    with pytest.raises(geotiffy.Error, match="exists already"):
        fields.save_picture(tmp_path / "field.png")
    with pytest.raises(geotiffy.Error):
        fields.save_picture(field, overwrite=True)
    assert field.read_text().startswith('{"type"')
    with pytest.raises(TypeError, match="VectorStyle"):
        fields.picture(style={"geotiffy_style": 1})


def test_a_look_that_makes_no_sense_is_refused():
    for wrong in [{"colour": "red"}, {"colour": "#12345"}, {"colour": 5}, {"line_width": 101}, {"point_size": -1}]:
        with pytest.raises(ValueError):
            geotiffy.VectorStyle(**wrong)
    with pytest.raises(ValueError, match="fill"):
        geotiffy.VectorStyle(fill=float("nan"))


def test_a_project_shows_vector_layers_on_its_rasters_and_keeps_them(field, hills, tmp_path):
    alone = geotiffy.Project([geotiffy.Layer(hills)]).picture(300)
    look = geotiffy.VectorStyle("#0082c8", line_width=2, point_size=0, fill=1)
    project = geotiffy.Project([geotiffy.Layer(field, style=look, opacity=0.5), geotiffy.Layer(hills)])
    both = project.picture(300)
    assert both.shape == alone.shape == (100, 300, 4)
    # The square lies in the middle of the hills, which are in metres, and nowhere else.
    changed = (seen(both)[0] != seen(alone)[0]).any(axis=2)
    columns = np.nonzero(changed)[1]
    assert changed[50, 150] and not changed[5, 5] and not changed[95, 295]
    assert 80 < columns.min() < 110 and 190 < columns.max() < 220
    assert both[50, 150, 2] > alone[50, 150, 2]

    project.save(tmp_path / "site.geotiffy")
    kept = json.loads((tmp_path / "site.geotiffy").read_text())
    assert kept["geotiffy_project"] == 3
    assert kept["layers"][0]["vector"] == {"colour": "#0082c8", "line_width": 2.0, "point_size": 0.0, "fill": 1.0}
    again = geotiffy.open_project(tmp_path / "site.geotiffy")
    layer = again.layers[0]
    assert (layer.file, layer.style, layer.opacity, layer.crs) == (str(field), look, 0.5, None)
    assert np.array_equal(again.picture(300), both)

    # Without a look, each such layer has another colour.
    usual = geotiffy.Project([geotiffy.Layer(field), geotiffy.Layer(field), geotiffy.Layer(hills)])
    usual.save(tmp_path / "usual.geotiffy")
    colours = [layer.style.colour for layer in geotiffy.open_project(tmp_path / "usual.geotiffy").layers[:2]]
    assert colours == ["#e6194b", "#0082c8"]


def test_a_file_without_a_coordinate_system_lies_where_its_layer_says(hills, tmp_path):
    lines = tmp_path / "lines.dxf"
    geotiffy.open(hills).contours(lines, 100)
    assert geotiffy.open_vector(lines).crs is None
    degrees = {"crs": 4326, "view": (3.0, 44.98, 3.04, 45.0)}
    alone = geotiffy.Project([geotiffy.Layer(hills)], **degrees).picture(200)
    placed = geotiffy.Project([geotiffy.Layer(lines, crs=32631), geotiffy.Layer(hills)], **degrees)
    assert not same(placed.picture(200), alone)
    # Taken to be in degrees, as the map is, its metres are nowhere near.
    lost = geotiffy.Project([geotiffy.Layer(lines), geotiffy.Layer(hills)], **degrees)
    assert same(lost.picture(200), alone)

    placed.save(tmp_path / "placed.geotiffy")
    again = geotiffy.open_project(tmp_path / "placed.geotiffy")
    assert again.layers[0].crs.epsg == 32631
    assert np.array_equal(again.picture(200), placed.picture(200))


def test_looks_and_files_of_the_wrong_kind_are_refused(field, hills):
    raster_style = geotiffy.open(hills).style()
    for layer in [
        geotiffy.Layer(field, style=raster_style),
        geotiffy.Layer(hills, style=geotiffy.VectorStyle()),
        geotiffy.Layer(hills, crs=4326),
    ]:
        with pytest.raises(geotiffy.Error, match="points, lines and polygons"):
            geotiffy.Project([layer]).picture(50)
    with pytest.raises(ValueError, match="basemap"):
        geotiffy.Layer(basemap="openstreetmap", crs=4326)
    with pytest.raises(geotiffy.Error, match=r"gone\.geojson"):
        geotiffy.Project([geotiffy.Layer(field.with_name("gone.geojson"))]).picture(50)


def test_a_vector_file_is_known_by_its_name_and_found_again_from_another_folder(field, tmp_path, monkeypatch):
    other = field.with_suffix(".txt")
    other.write_text(field.read_text())
    with pytest.raises(geotiffy.Error, match=r"field\.txt: .* is known by its name"):
        geotiffy.open_vector(other)

    monkeypatch.chdir(tmp_path)
    fields = geotiffy.open_vector("field.geojson")
    assert os.path.isabs(fields.path) and os.path.samefile(fields.path, field)
    before = fields.picture(100)
    (tmp_path / "elsewhere").mkdir()
    monkeypatch.chdir(tmp_path / "elsewhere")
    assert np.array_equal(fields.picture(100), before)


def test_a_look_comes_back_from_a_project_as_it_was_given(field, tmp_path):
    look = geotiffy.VectorStyle(colour="#0082C8", line_width=1.1, point_size=7.3, fill=0.3)
    assert look.colour == "#0082c8"
    geotiffy.Project([geotiffy.Layer(field, style=look)]).save(tmp_path / "site.geotiffy")
    assert geotiffy.open_project(tmp_path / "site.geotiffy").layers[0].style == look

    # A project is no way around the name either.
    renamed = (tmp_path / "site.geotiffy").read_text().replace("field.geojson", "field.tif")
    (tmp_path / "renamed.geotiffy").write_text(renamed)
    with pytest.raises(geotiffy.Error, match="its file is not named as one"):
        geotiffy.open_project(tmp_path / "renamed.geotiffy")


def test_points_have_a_shape_and_features_the_colours_of_a_rule_which_a_project_keeps(tmp_path):
    path = tmp_path / "crops.geojson"
    left, right = square(0, 0, 4, 10), square(6, 0, 10, 10)
    path.write_text(collection((left, {"crop": "wheat", "yield": 2.0}), (right, {"crop": "rye", "yield": 8.0})))
    crops = geotiffy.open_vector(path)
    plain = {"line_width": 0, "point_size": 0, "fill": 1}

    # Each value has its colour, and what is not listed that of the others.
    rule = {"column": "crop", "values": [{"value": "wheat", "colour": "#FFE119"}], "others": "#808080"}
    by_crop = geotiffy.VectorStyle(colour_by=rule, **plain)
    picture = crops.picture((100, 100), by_crop)
    assert tuple(picture[50, 20]) == (255, 225, 25, 255) and tuple(picture[50, 80]) == (128, 128, 128, 255)
    # A ramp between two numbers, from its first colour to its last, and classes with a limit between them.
    ramp = geotiffy.VectorStyle(colour_by={"column": "yield", "ramp": "grey", "range": [2, 8]}, **plain)
    picture = crops.picture((100, 100), ramp)
    assert tuple(picture[50, 20, :3]) == (0, 0, 0) and tuple(picture[50, 80, :3]) == (255, 255, 255)
    classes = {"column": "yield", "ramp": "grey", "reversed": True, "classes": {"split": "typed", "limits": [5]}}
    picture = crops.picture((100, 100), geotiffy.VectorStyle(colour_by=classes, **plain))
    assert picture[50, 20, 0] > picture[50, 80, 0]

    # A look says its rule as a file holds it, and a project gives it back with the shape.
    look = geotiffy.VectorStyle("#0082c8", shape="cross", colour_by=rule)
    assert look.colour_by == {**rule, "values": [{"value": "wheat", "colour": "#ffe119"}]}
    assert look == geotiffy.VectorStyle("#0082c8", shape="cross", colour_by=look.colour_by)
    assert look != geotiffy.VectorStyle("#0082c8", shape="cross") and hash(look) == hash(
        geotiffy.VectorStyle("#0082c8", shape="cross", colour_by=look.colour_by)
    )
    geotiffy.Project([geotiffy.Layer(path, style=look)]).save(tmp_path / "crops.geotiffy")
    kept = json.loads((tmp_path / "crops.geotiffy").read_text())["layers"][0]["vector"]
    assert kept["shape"] == "cross" and kept["colour_by"] == look.colour_by
    again = geotiffy.open_project(tmp_path / "crops.geotiffy")
    assert again.layers[0].style == look
    assert np.array_equal(again.picture(100), geotiffy.Project([geotiffy.Layer(path, style=look)]).picture(100))

    # Points are drawn as the shape says: a cross leaves the corners of its square free, and its middle not.
    spot = tmp_path / "spot.geojson"
    spot.write_text(collection(({"type": "Point", "coordinates": [5, 5]}, {})))
    crosses = geotiffy.open_vector(spot).picture((60, 60), geotiffy.VectorStyle(point_size=40, shape="cross"))
    circles = geotiffy.open_vector(spot).picture((60, 60), geotiffy.VectorStyle(point_size=40))
    assert crosses[30, 30, 3] == circles[30, 30, 3] == 255
    assert crosses[30, 14, 3] == 255 and crosses[20, 20, 3] == 0 and circles[20, 20, 3] == 255

    for wrong in [
        {"shape": "star"},
        {"shape": 5},
        {"colour_by": {"column": "yield", "ramp": "no such ramp", "range": [0, 1]}},
        {"colour_by": {"column": "yield", "ramp": "grey", "classes": {"split": "typed", "limits": [5, 2]}}},
        {"colour_by": {"column": "yield", "ramp": "grey", "range": [0, float("nan")]}},
        {"colour_by": {"column": "crop", "values": [{"value": 1.5, "colour": "#000000"}], "others": "#808080"}},
        {"colour_by": {"colum": "crop"}},
    ]:
        with pytest.raises(ValueError):
            geotiffy.VectorStyle(**wrong)
    with pytest.raises(TypeError, match="dictionary"):
        geotiffy.VectorStyle(colour_by="yield")


def test_features_have_labels_by_a_column_or_their_height_which_files_and_projects_keep(field, tmp_path):
    fields = geotiffy.open_vector(field)
    bare = geotiffy.VectorStyle(line_width=0, point_size=0, fill=0)
    assert bare.label is None and not fields.picture(200, bare).any()

    # Black letters with a white edge, and nothing else in the picture.
    named = geotiffy.VectorStyle(line_width=0, point_size=0, fill=0, label={"column": "name"})
    assert named.label == {"column": "name", "size": 13.0, "colour": "#000000"}
    picture = fields.picture(200, named)
    inked = picture[picture[..., 3] == 255][:, :3].astype(int).sum(axis=1)
    dark = (inked < 150).sum()
    light = (picture[..., :3].astype(int).sum(axis=2) > 600) & (picture[..., 3] > 100)
    assert dark > 50 and light.sum() > 50
    # Larger text takes more of it, and the colour is that of the letters.
    large = fields.picture(200, geotiffy.VectorStyle(fill=0, label={"column": "name", "size": 26, "colour": "#C80000"}))
    red = (large[..., 0] > 150) & (large[..., 1] < 60) & (large[..., 2] < 60) & (large[..., 3] == 255)
    assert red.sum() > 2 * dark
    # The height of the point is written where it has one, and a column that is not there writes nothing.
    assert fields.picture(200, geotiffy.VectorStyle(line_width=0, point_size=0, fill=0, label={})).any()
    lost = geotiffy.VectorStyle(line_width=0, point_size=0, fill=0, label={"column": "owner"})
    assert not fields.picture(200, lost).any()

    # A style file and a project give it back.
    named.save(tmp_path / "named.style.json")
    assert geotiffy.VectorStyle.load(tmp_path / "named.style.json") == named != bare
    assert json.loads((tmp_path / "named.style.json").read_text())["vector"]["label"] == named.label
    geotiffy.Project([geotiffy.Layer(field, style=named)]).save(tmp_path / "named.geotiffy")
    again = geotiffy.open_project(tmp_path / "named.geotiffy")
    assert again.layers[0].style == named
    assert again.picture(200).any()

    for wrong in [{"size": 5}, {"size": 101}, {"colour": "black"}, {"colum": "name"}, {"column": "x" * 100_000}]:
        with pytest.raises(ValueError):
            geotiffy.VectorStyle(label=wrong)
    with pytest.raises(TypeError, match="dictionary"):
        geotiffy.VectorStyle(label="name")


def test_where_the_3d_view_draws_features_is_kept_by_style_files_and_projects(field, tmp_path):
    assert geotiffy.VectorStyle().in_3d is None
    for in_3d in [{"on_ground": True}, {"raised_by": 25}, {"raised_by_column": "floors"}]:
        style = geotiffy.VectorStyle(in_3d=in_3d)
        assert style.in_3d == in_3d
        style.save(tmp_path / "kept.style.json", overwrite=True)
        assert geotiffy.VectorStyle.load(tmp_path / "kept.style.json") == style != geotiffy.VectorStyle()
        geotiffy.Project([geotiffy.Layer(field, style=style)]).save(tmp_path / "kept.geotiffy", overwrite=True)
        assert geotiffy.open_project(tmp_path / "kept.geotiffy").layers[0].style == style

    wrong_ones = [
        {},
        {"on_ground": True, "raised_by": 2},
        {"raised_by": -1},
        {"raised_by_column": ""},
        {"lifted": True},
    ]
    for wrong in wrong_ones:
        with pytest.raises(ValueError):
            geotiffy.VectorStyle(in_3d=wrong)
    with pytest.raises(TypeError, match="dictionary"):
        geotiffy.VectorStyle(in_3d="on_ground")


def test_a_look_is_saved_as_a_file_and_a_layer_without_one_takes_the_look_kept_beside_its_file(field, hills, tmp_path):
    fields = geotiffy.open_vector(field)
    assert fields.kept_style() is None
    usual = fields.picture(100)
    look = geotiffy.VectorStyle(
        "#0082c8", line_width=1.1, shape="diamond", colour_by={"ramp": "viridis", "range": [0, 20]}
    )
    look.save(tmp_path / "blue.style.json")
    assert geotiffy.VectorStyle.load(tmp_path / "blue.style.json") == look
    # Sizes are kept as a file holds them, so that a look that is read equals the one given.
    odd = geotiffy.VectorStyle(line_width=0.1 + 0.2, fill=1 / 3)
    odd.save(tmp_path / "odd.style.json")
    assert odd.line_width == 0.3 and geotiffy.VectorStyle.load(tmp_path / "odd.style.json") == odd
    assert same(fields.picture(100), usual)
    with pytest.raises(geotiffy.Error, match="exists already"):
        look.save(tmp_path / "blue.style.json")
    geotiffy.VectorStyle().save(tmp_path / "blue.style.json", overwrite=True)
    assert geotiffy.VectorStyle.load(tmp_path / "blue.style.json") == geotiffy.VectorStyle()

    # Beside the file, it is the look of the file wherever no other is given.
    blue = geotiffy.VectorStyle("#0082c8", line_width=0, point_size=0, fill=1)
    blue.save(f"{field}.style.json")
    assert fields.kept_style() == blue
    assert (fields.picture((50, 20)) == (0, 130, 200, 255)).all()
    assert not same(fields.picture(100, geotiffy.VectorStyle()), fields.picture(100))
    project = geotiffy.Project([geotiffy.Layer(field), geotiffy.Layer(field, style=geotiffy.VectorStyle())])
    project.save(tmp_path / "site.geotiffy")
    looks = [layer.style for layer in geotiffy.open_project(tmp_path / "site.geotiffy").layers]
    assert looks == [blue, geotiffy.VectorStyle()]

    # One that cannot be used is named, and never passed over.
    (tmp_path / "field.geojson.style.json").write_text('{"geotiffy_vector_style": 1, "vector": {')
    for refused in [
        fields.kept_style,
        lambda: fields.picture(100),
        lambda: geotiffy.Project([geotiffy.Layer(field)]).picture(50),
    ]:
        with pytest.raises(geotiffy.Error, match=r"field\.geojson\.style\.json"):
            refused()
    assert fields.picture(100, geotiffy.VectorStyle()).any()
    (tmp_path / "hills.style.json").write_text(json.dumps(geotiffy.open(hills).style()))
    with pytest.raises(geotiffy.Error, match="style of a raster"):
        geotiffy.VectorStyle.load(tmp_path / "hills.style.json")


def test_a_vector_file_tells_what_lies_at_a_place(field, tmp_path):
    fields = geotiffy.open_vector(field)
    # In the square and on the point in it: the point is drawn on top, and comes first.
    well, north = fields.at(3.019, 44.9955)
    assert (well.index, well.shapes, well.heights) == (1, ("points",), (12.5, 12.5))
    assert well.values == {"name": "Well", "trees": None, "yield": None}
    assert (north.index, north.shapes, north.heights) == (0, ("polygons",), None)
    assert north.values == {"name": "North", "trees": 12, "yield": 3.5}
    assert type(north.values["trees"]) is int and type(north.values["yield"]) is float
    # Beside the point, only what is around; near enough, the point again.
    assert [feature.index for feature in fields.at(3.0195, 44.9955)] == [0]
    assert [feature.index for feature in fields.at(3.0195, 44.9955, reach=0.001)] == [1, 0]
    # Outside, nothing, and the outline within a reach.
    assert fields.at(3.0, 44.9955) == []
    assert [feature.index for feature in fields.at(3.011, 44.9955, reach=0.002)] == [0]
    for wrong in [-1, float("nan"), float("inf")]:
        with pytest.raises(ValueError, match="reach"):
            fields.at(3.019, 44.9955, reach=wrong)
    assert fields.at(float("nan"), 44.9955) == []

    # The file as it was at the first question, also once it has gone.
    os.remove(field)
    assert len(fields.at(3.019, 44.9955)) == 2
    with pytest.raises(geotiffy.Error, match=r"field\.geojson"):
        geotiffy.open_vector(field)
    assert len({well, north, fields.at(3.019, 44.9955)[0]}) == 2


def test_a_picture_of_a_file_names_it_when_it_holds_nothing_to_draw(tmp_path):
    empty = tmp_path / "empty.geojson"
    empty.write_text(collection((None, {"name": "nowhere"})))
    nothing = geotiffy.open_vector(empty)
    assert (nothing.feature_count, nothing.without_place, nothing.bounds) == (1, 1, None)
    with pytest.raises(geotiffy.Error, match=r"empty\.geojson: it holds no points, lines or polygons"):
        nothing.picture(100)


def test_features_come_with_their_shapes_as_geojson_has_them(tmp_path):
    path = tmp_path / "all.geojson"
    line = {"type": "LineString", "coordinates": [[0, 1], [2, 3]]}
    holed = {"type": "Polygon", "coordinates": [[[0, 0], [4, 0], [4, 4], [0, 0]], [[1, 1], [2, 1], [2, 2], [1, 1]]]}
    several = {"type": "MultiPoint", "coordinates": [[5, 5, 1.5], [6, 6, 2.5]]}
    mixed = {
        "type": "GeometryCollection",
        "geometries": [
            {"type": "Point", "coordinates": [7, 7]},
            {"type": "LineString", "coordinates": [[7, 7], [8, 8]]},
        ],
    }
    path.write_text(
        collection(
            (line, {"name": "road"}), (holed, {"name": "field"}), (several, {}), (mixed, {}), (None, {"name": "x"})
        )
    )
    features = geotiffy.open_vector(path).features()

    assert [feature.index for feature in features] == [0, 1, 2, 3, 4]
    assert features[0].geometry == {"type": "LineString", "coordinates": [(0.0, 1.0), (2.0, 3.0)]}
    assert features[1].geometry["type"] == "Polygon"
    assert features[1].geometry["coordinates"][1] == [(1.0, 1.0), (2.0, 1.0), (2.0, 2.0), (1.0, 1.0)]
    assert features[2].geometry == {"type": "MultiPoint", "coordinates": [(5.0, 5.0, 1.5), (6.0, 6.0, 2.5)]}
    assert features[3].geometry["type"] == "GeometryCollection"
    assert [part["type"] for part in features[3].geometry["geometries"]] == ["Point", "LineString"]
    assert features[4].geometry is None
    assert features[0].__geo_interface__ == {
        "type": "Feature",
        "id": 0,
        "geometry": features[0].geometry,
        "properties": {"name": "road"},
    }
    whole = geotiffy.open_vector(path).__geo_interface__
    assert whole["type"] == "FeatureCollection"
    assert [feature["properties"].get("name") for feature in whole["features"]] == ["road", "field", None, None, "x"]


def test_features_are_picked_by_an_expression_and_saved(field, tmp_path):
    fields = geotiffy.open_vector(field)
    assert fields.select("trees > 10") == [0]
    assert [feature.values["name"] for feature in fields.features("name like 'W%'")] == ["Well"]
    assert fields.select("trees > 100 or name is null") == []
    with pytest.raises(ValueError, match=r"the expression is wrong at character 8: expected a value, not the end"):
        fields.select("trees >")
    with pytest.raises(ValueError, match=r"there is no column \"height\""):
        fields.select("height > 1")
    with pytest.raises(TypeError, match="a text"):
        fields.select(3)

    north = fields.save(tmp_path / "north.gpkg", where="trees = 12")
    assert (north.format, north.feature_count, north.with_polygons) == ("GeoPackage", 1, 1)
    assert north.features()[0].values == {"name": "North", "trees": 12, "yield": 3.5}
    both = fields.save(tmp_path / "both.gpkg", rows=[1, 0], layer="both")
    assert both.layer == "both"
    assert [feature.values["name"] for feature in both.features()] == ["Well", "North"]
    with pytest.raises(geotiffy.Error, match="exists"):
        fields.save(tmp_path / "both.gpkg")
    with pytest.raises(geotiffy.Error, match="a Shapefile holds one kind of shape"):
        fields.save(tmp_path / "mixed.shp")
    with pytest.raises(ValueError, match="there is no feature 2"):
        fields.save(tmp_path / "none.gpkg", rows=[2])
    with pytest.raises(ValueError, match="not both"):
        fields.save(tmp_path / "none.gpkg", rows=[0], where="trees > 1")


def test_what_a_file_does_not_keep_is_a_warning(tmp_path):
    path = tmp_path / "names.geojson"
    path.write_text(collection((square(0, 0, 1, 1), {"a_very_long_name": "x"})))
    names = geotiffy.open_vector(path)

    with pytest.warns(geotiffy.NotKept, match=r"names\.shp: a Shapefile names columns with at most 10 letters"):
        saved = names.save(tmp_path / "names.shp")

    assert [column.name for column in saved.columns] == ["a_very_lon"]
