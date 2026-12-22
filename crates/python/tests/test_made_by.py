"""The record of how a file was made. What it holds is tested in the engine; here, that `record` reaches each tool and that the
record comes back as `MadeBy`."""

import numpy as np
import pytest

import geotiffy


def test_a_tool_asked_to_records_how_it_made_the_file_and_the_step_before(hills, tmp_path):
    smaller = tmp_path / "smaller.tif"
    geotiffy.open(hills).convert(smaller, compression="lzw", record=True)
    slope = tmp_path / "slope.tif"
    geotiffy.open(smaller).terrain("slope", slope, record=True)

    made = geotiffy.open(slope).made_by
    assert made is not None and (made.program, made.tool, made.cut) == ("Geotiffy", "terrain", False)
    assert made.version and made.date.endswith("Z")
    assert made.settings["Measure"] == "slope in degrees"
    [read] = made.read
    assert read.name == "smaller.tif" and read.made_by is not None
    assert read.made_by.tool == "convert" and read.made_by.settings["Compression"] == "LZW"
    assert [file.name for file in read.made_by.read] == ["hills.tif"]
    assert read.made_by.read[0].made_by is None


def test_nothing_is_recorded_unless_asked(hills, tmp_path):
    geotiffy.calculate("A * 2", [hills], tmp_path / "twice.tif")
    assert geotiffy.open(tmp_path / "twice.tif").made_by is None
    assert geotiffy.open(hills).made_by is None


def test_saved_edits_are_recorded_when_asked(hills, tmp_path):
    with geotiffy.open(hills).edit() as edit:
        edit.set(7, pixel=(0, 0))
        edit.save_as(tmp_path / "new.tif", record=True)
        edit.save(record=True)
    for file in (tmp_path / "new.tif", hills):
        made = geotiffy.open(file).made_by
        assert made is not None and made.tool == "edit", file
        assert list(made.settings) == ["Edit 1"]


def test_record_without_a_file_to_write_is_refused(hills):
    with pytest.raises(ValueError, match="record is for the file of depths"):
        geotiffy.open(hills).water((501000, 4982500), record=True)


def test_the_files_of_what_is_seen_and_of_flow_are_recorded_when_asked(hills, tmp_path):
    raster = geotiffy.open(hills)
    raster.viewshed((501000, 4982500), seen=tmp_path / "seen.tif", record=True)
    raster.flow(drained=tmp_path / "drained.tif", streams=tmp_path / "streams.geojson", record=True)
    rows, columns = np.mgrid[0:50, 0:50]
    bowl = tmp_path / "bowl.tif"
    geotiffy.write(
        bowl, ((rows - 25.0) ** 2 + (columns - 25.0) ** 2).astype("float32"), crs=32631, bounds=(0, 0, 50, 50)
    )
    geotiffy.open(bowl).water((25.5, 24.5), depths=tmp_path / "depths.tif", record=True)
    for name, tool, source in [
        ("seen.tif", "viewshed", "hills.tif"),
        ("drained.tif", "flow", "hills.tif"),
        ("depths.tif", "water", "bowl.tif"),
    ]:
        made = geotiffy.open(tmp_path / name).made_by
        assert made is not None and made.tool == tool, name
        assert [file.name for file in made.read] == [source], name
