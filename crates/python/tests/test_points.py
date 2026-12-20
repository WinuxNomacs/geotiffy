"""Points from tables of text: what they hold, how they were read, their pictures, and as layers of projects."""

import json

import numpy as np
import pytest

import geotiffy


@pytest.fixture
def survey(tmp_path):
    """Three points on the hills, written as a spreadsheet in Europe does, and a row that is none."""
    path = tmp_path / "survey.csv"
    rows = [
        "nr;x;y;z;what",
        "1;500500,5;4982250;120,5;oak",
        "2;501500;4982500;;ash",
        "3;;4982700;1;gone",
        "4;502500;4982750;98;ash",
    ]
    path.write_text("\n".join(rows) + "\n")
    return path


@pytest.fixture
def bare(tmp_path):
    """The same places without a header, the northing first."""
    path = tmp_path / "bare.txt"
    path.write_text("4982250 500500.5 oak\n4982500 501500 ash\n4982750 502500 ash\n")
    return path


def test_a_table_is_read_as_points_and_says_how_it_was_read(survey):
    points = geotiffy.open_points(survey)
    assert (points.format, points.feature_count, points.with_points, points.corner_count) == ("CSV", 3, 3, 3)
    assert (points.left_out, points.first_left_out) == (1, 4)
    assert points.crs is None
    assert points.bounds == geotiffy.Bounds(500500.5, 4982250.0, 502500.0, 4982750.0)
    assert points.heights == (98.0, 120.5)
    assert points.columns == (geotiffy.Column("nr", "whole number"), geotiffy.Column("what", "text"))
    assert (points.separator, points.decimal, points.header) == ("semicolon", "comma", True)
    assert points.place_columns == ("x", "y", "z")

    found = points.at(501500, 4982500)
    assert [(feature.index, feature.shapes, feature.values) for feature in found] == [
        (1, ("points",), {"nr": 2, "what": "ash"})
    ]
    assert points.at(501500, 4982400) == []
    # Another file says nothing of this.
    other = survey.with_name("point.geojson")
    other.write_text('{"type": "Point", "coordinates": [3.5, 45.25]}')
    plain = geotiffy.open_vector(other)
    assert (plain.left_out, plain.first_left_out, plain.separator, plain.decimal, plain.header) == (
        0,
        None,
        None,
        None,
        None,
    )
    assert plain.place_columns is None


def test_what_a_table_does_not_say_can_be_given(bare, survey):
    with pytest.raises(
        geotiffy.Error, match=r"bare\.txt.*no header.*columns=\(east, north\).*column 1, column 2, column 3"
    ):
        geotiffy.open_points(bare)
    points = geotiffy.open_points(bare, columns=(2, 1), crs=32631)
    assert points.bounds == geotiffy.Bounds(500500.5, 4982250.0, 502500.0, 4982750.0)
    assert (points.separator, points.decimal, points.header, points.place_columns) == ("spaces", "point", False, (2, 1))
    assert points.crs.epsg == 32631
    assert [column.name for column in points.columns] == ["column 3"]
    assert points.at(501500, 4982500)[0].values == {"column 3": "ash"}
    # The other way round, the places are others.
    assert geotiffy.open_points(bare, [1, 2]).bounds.west == 4982250.0

    # By the names of the header, whatever the case of their letters, and without the height.
    flat = geotiffy.open_points(survey, columns=("X", "y"))
    assert (flat.heights, flat.place_columns) == (None, ("x", "y"))
    assert [column.name for column in flat.columns] == ["nr", "z", "what"]
    # Read with points for the decimals, the first row is not a place any more.
    assert geotiffy.open_points(survey, decimal="point").left_out == 2
    # With a first row that is no header, the names are none.
    with pytest.raises(geotiffy.Error, match="it has no column x"):
        geotiffy.open_points(survey, columns=("x", "y"), header=False)
    assert geotiffy.open_points(survey, columns=(2, 3), header=False).left_out == 2


def test_what_makes_no_sense_for_a_table_is_refused(survey, bare, hills):
    for wrong, error, message in [
        ({"columns": ("x", "up")}, geotiffy.Error, "it has no column up. It has: nr, x, y, z, what"),
        ({"columns": (1, 9)}, geotiffy.Error, "it has no column 9"),
        ({"columns": ("x",)}, ValueError, "two or three, not 1"),
        ({"columns": "xy"}, TypeError, "give two or three"),
        ({"columns": (0, 1)}, ValueError, "counted from 1"),
        ({"columns": (1.5, 2)}, TypeError, "a name of the header or a number"),
        ({"columns": (True, 2)}, TypeError, "a name of the header or a number"),
        ({"separator": "dots"}, geotiffy.Error, "a separator is one of comma, semicolon, tab, spaces"),
        ({"decimal": "."}, geotiffy.Error, "a decimal mark is one of point, comma"),
        ({"separator": 1}, TypeError, "a separator is a word"),
    ]:
        with pytest.raises(error, match=message):
            geotiffy.open_points(survey, **wrong)
    with pytest.raises(geotiffy.Error, match=r"a table of points is known by its name, which ends in \.csv, \.txt"):
        geotiffy.open_points(hills)
    with pytest.raises(geotiffy.Error, match="A table of points is opened with open_points"):
        geotiffy.open_vector(survey)
    with pytest.raises(geotiffy.Error, match=r"gone\.csv"):
        geotiffy.open_points(survey.with_name("gone.csv"))
    empty = survey.with_name("empty.csv")
    empty.write_text("x,y\n")
    with pytest.raises(geotiffy.Error, match="a header and no rows"):
        geotiffy.open_points(empty)
    with pytest.raises(geotiffy.Error, match="for a table of points"):
        geotiffy.Project([geotiffy.Layer(hills, columns=(1, 2))]).picture(50)
    other = survey.with_name("point.geojson")
    other.write_text('{"type": "Point", "coordinates": [3.5, 45.25]}')
    with pytest.raises(geotiffy.Error, match=r"for a table of points.*point\.geojson"):
        geotiffy.Project([geotiffy.Layer(other, decimal="comma")]).picture(50)
    with pytest.raises(ValueError, match="not for a basemap"):
        geotiffy.Layer(basemap="openstreetmap", separator="tab")
    # A project names what a table does not say, as the opening of the table does.
    with pytest.raises(geotiffy.Error, match=r"bare\.txt.*columns=\(east, north\)"):
        geotiffy.Project([geotiffy.Layer(bare)]).picture(50)


def test_a_project_shows_a_table_on_its_rasters_and_keeps_how_it_is_read(survey, bare, hills, tmp_path):
    alone = geotiffy.Project([geotiffy.Layer(hills)]).picture(300)
    look = geotiffy.VectorStyle("#ff00ff", point_size=9)
    project = geotiffy.Project([geotiffy.Layer(bare, style=look, columns=(2, 1)), geotiffy.Layer(hills)])
    both = project.picture(300)
    assert both.shape == alone.shape == (100, 300, 4)
    # The hills are 3000 m wide and 1000 m high: the points lie at a sixth, a half and five sixths of the width.
    for column, row in [(50, 75), (150, 50), (250, 25)]:
        assert tuple(both[row, column, :3]) == (255, 0, 255), (column, row)
    changed = (both != alone).any(axis=2)
    assert 0 < changed.sum() < 3 * 20 * 20 and not changed[50, 100]
    # Guessed from its header, the other table gives the same picture.
    named = geotiffy.Project([geotiffy.Layer(survey, style=look), geotiffy.Layer(hills)])
    assert np.array_equal(named.picture(300), both)
    # The table of a Vector is drawn as it was read.
    points = geotiffy.open_points(bare, columns=(2, 1))
    assert points.picture(100, style=look).any()
    with pytest.raises(geotiffy.Error, match=r"columns=\(east, north\)"):
        geotiffy.Project([geotiffy.Layer(bare)]).picture(100)

    project.save(tmp_path / "site.geotiffy")
    named.save(tmp_path / "named.geotiffy")
    kept = json.loads((tmp_path / "site.geotiffy").read_text())
    assert kept["geotiffy_project"] == 3
    assert kept["layers"][0]["vector"]["table"] == {
        "separator": "spaces",
        "decimal": "point",
        "header": False,
        "east": 2,
        "north": 1,
    }
    kept = json.loads((tmp_path / "named.geotiffy").read_text())
    table = {"separator": "semicolon", "decimal": "comma", "header": True, "east": "x", "north": "y", "height": "z"}
    assert kept["layers"][0]["vector"]["table"] == table

    again = geotiffy.open_project(tmp_path / "site.geotiffy").layers[0]
    assert (again.columns, again.separator, again.decimal, again.header) == ((2, 1), "spaces", "point", False)
    again = geotiffy.open_project(tmp_path / "named.geotiffy")
    layer = again.layers[0]
    assert (layer.columns, layer.separator, layer.decimal, layer.header) == (
        ("x", "y", "z"),
        "semicolon",
        "comma",
        True,
    )
    assert np.array_equal(again.picture(300), both)
    # The table gets another order of its columns: the names still find the places.
    survey.write_text("what;y;x\noak;4982250;500500,5\nash;4982500;501500\nash;4982750;502500\n")
    with pytest.raises(geotiffy.Error, match="it has no column z"):
        again.picture(300)
    layer.columns = ("x", "y")
    assert np.array_equal(again.picture(300), both)
