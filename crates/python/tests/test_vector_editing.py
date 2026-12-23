"""Edits to the values and columns of features, with undo, saved into their own file or into a new one."""

import json
import os
import warnings

import pytest

import geotiffy


def write_buildings(path):
    def feature(x, kind, height):
        point = {"type": "Point", "coordinates": [x, 45.0]}
        return {"type": "Feature", "geometry": point, "properties": {"kind": kind, "height": height}}

    features = [feature(1.0, "roof", 12), feature(2.0, "tree", 8), feature(3.0, "roof", 5)]
    path.write_text(json.dumps({"type": "FeatureCollection", "features": features}))


def properties(path):
    return [feature["properties"] for feature in json.loads(path.read_text())["features"]]


def test_edits_change_values_and_columns_and_are_saved_into_the_file(tmp_path):
    path = tmp_path / "buildings.geojson"
    write_buildings(path)
    buildings = geotiffy.open_vector(path)

    with buildings.edit() as edit:
        assert edit.rename_column("height", "hgt") == geotiffy.VectorEdited(0, 0, True)
        assert edit.calculate("hgt", "hgt * 2", where="kind = 'roof'") == geotiffy.VectorEdited(2, 0, True)
        assert edit.add_column("count", "whole number").is_different
        assert edit.calculate("count", "hgt / 5") == geotiffy.VectorEdited(3, 2, True)
        assert edit.set(1, "kind", None).changed == 1
        assert edit.set(2, "count", 7.0).changed == 1
        assert [(column.name, column.kind) for column in edit.columns] == [
            ("kind", "text"),
            ("hgt", "whole number"),
            ("count", "whole number"),
        ]
        assert [feature.values["hgt"] for feature in edit.features()] == [24, 8, 10]
        assert edit.select("count > 3") == [0, 2]
        assert edit.remove_column("kind").is_different
        assert edit.undo() and edit.can_redo
        assert edit.redo() and not edit.can_redo
        assert path.read_text().count('"height"') == 3
        edit.save()
        assert not edit.has_unsaved and edit.can_undo

    assert properties(path) == [{"hgt": 24, "count": 5}, {"hgt": 8, "count": 2}, {"hgt": 10, "count": 7}]
    assert [column.name for column in buildings.columns] == ["hgt", "count"]
    assert [feature.values["count"] for feature in buildings.features()] == [5, 2, 7]


def test_edits_saved_as_a_new_file_leave_the_file_as_it_was(tmp_path):
    path = tmp_path / "buildings.geojson"
    write_buildings(path)
    before = path.read_bytes()
    edit = geotiffy.open_vector(path).edit()
    edit.calculate("height", "1")

    copy = edit.save_as(tmp_path / "copy.gpkg")

    assert (copy.format, copy.feature_count) == ("GeoPackage", 3)
    assert [feature.values["height"] for feature in copy.features()] == [1, 1, 1]
    assert path.read_bytes() == before
    assert edit.has_unsaved
    with warnings.catch_warnings():
        warnings.simplefilter("error")
        with edit:
            pass

    with pytest.warns(geotiffy.UnsavedEdits, match=r"buildings\.geojson are given up"):
        with geotiffy.open_vector(path).edit() as edit:
            edit.calculate("height", "2")
    assert path.read_bytes() == before


def test_a_table_without_a_header_is_read_anew_when_its_place_moves(tmp_path):
    path = tmp_path / "points.csv"
    path.write_text("a;1;10;20\nb;2;11;21\n")
    points = geotiffy.open_points(path, columns=(3, 4), separator="semicolon", header=False)
    assert points.place_columns == (3, 4)

    with points.edit() as edit:
        edit.remove_column("column 1")
        edit.add_column("note")
        edit.set(0, "note", "seen")
        with pytest.warns(geotiffy.NotKept, match='keeps no names of columns: "note" is not kept'):
            edit.save()

    assert path.read_text() == "1;10;20;seen\n2;11;21\n"
    assert points.place_columns == (2, 3)
    assert [feature.values for feature in points.features()] == [
        {"column 1": 1, "column 4": "seen"},
        {"column 1": 2, "column 4": None},
    ]


def test_edits_that_cannot_be_made_say_why_and_change_nothing(tmp_path):
    path = tmp_path / "buildings.geojson"
    write_buildings(path)
    before = path.read_bytes()
    edit = geotiffy.open_vector(path).edit()

    with pytest.raises(ValueError, match='there is no column "nothing"'):
        edit.remove_column("nothing")
    with pytest.raises(geotiffy.Error, match='"tall" is not a whole number, which the column "height" holds'):
        edit.set(0, "height", "tall")
    with pytest.raises(geotiffy.Error, match="the expression gives a text"):
        edit.calculate("height", "'x'")
    with pytest.raises(TypeError, match="not True or False"):
        edit.set(0, "height", True)
    with pytest.raises(ValueError, match='a column holds "text", "whole number" or "number", and not "date"'):
        edit.add_column("when", "date")
    with pytest.raises(ValueError, match="where or of rows, not both"):
        edit.calculate("height", "1", where="height > 1", rows=[0])
    assert not edit.can_undo

    edit.calculate("height", "height + 1")
    os.utime(path, (1, 1))
    with pytest.raises(geotiffy.Error, match="something else changed it since it was read"):
        edit.save()
    assert path.read_bytes() == before
    edit.close()
    with pytest.raises(geotiffy.Error, match="the file is closed"):
        edit.undo()
