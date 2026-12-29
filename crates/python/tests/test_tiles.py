"""A folder of tiles that opens as one raster."""

import json
import warnings

import numpy as np
import pytest

import geotiffy


@pytest.fixture
def tiles(tmp_path, hills):
    """The two halves of the hills."""
    folder = tmp_path / "tiles"
    folder.mkdir()
    with geotiffy.open(hills) as whole:
        whole.convert(folder / "west.tif", area=(500000, 4982000, 501500, 4983000))
        whole.convert(folder / "east.tif", area=(501500, 4982000, 503000, 4983000))
    return folder


def test_a_folder_of_tiles_opens_as_one_raster_that_every_tool_reads(tiles, hills, heights, tmp_path):
    with warnings.catch_warnings():
        warnings.simplefilter("error")
        surface = geotiffy.open(tiles)
    assert (surface.path, surface.format, surface.layer) == (str(tiles), "tiles", None)
    assert surface.tiles == (str(tiles / "east.tif"), str(tiles / "west.tif"))
    assert surface.left_out == ()
    np.testing.assert_array_equal(surface.read(), heights)

    surface.terrain("slope", tmp_path / "of-tiles.tif")
    with geotiffy.open(hills) as whole:
        assert (whole.tiles, whole.left_out) == ((), ())
        assert (surface.bounds, surface.crs) == (whole.bounds, whole.crs)
        whole.terrain("slope", tmp_path / "of-one.tif")
    slopes = [geotiffy.open(tmp_path / name).read() for name in ("of-tiles.tif", "of-one.tif")]
    np.testing.assert_array_equal(*slopes)

    with pytest.raises(geotiffy.Error, match="a folder of tiles is only read: convert it to a GeoTIFF file"):
        surface.edit()


def test_files_that_do_not_fit_are_left_out_with_a_warning_that_names_them(tiles, hills, heights):
    with geotiffy.open(hills) as whole:
        whole.convert(tiles / "coarse.tif", pixel_size=20)
    with pytest.warns(geotiffy.LeftOutTiles, match=r"^coarse\.tif is left out: ") as told:
        surface = geotiffy.open(str(tiles))
    assert told[0].filename == __file__
    assert [file.path for file in surface.left_out] == [str(tiles / "coarse.tif")]
    assert surface.left_out[0].reason in str(told[0].message)
    assert len(surface.tiles) == 2
    np.testing.assert_array_equal(surface.read(), heights)


def test_a_folder_without_rasters_is_an_error(tmp_path):
    with pytest.raises(geotiffy.Error, match="cannot open the folder"):
        geotiffy.open(tmp_path)


def test_a_project_keeps_the_tiles_of_a_layer(tiles, tmp_path):
    layers = [geotiffy.Layer(tiles, tiles=["west.tif"]), geotiffy.Layer(tiles, name="All", visible=False)]
    kept = geotiffy.Project(layers, view=(500000, 4982000, 503000, 4983000))
    kept.save(tmp_path / "some.geotiffy")
    read = geotiffy.open_project(tmp_path / "some.geotiffy")
    assert [layer.tiles for layer in read.layers] == [(str(tiles / "west.tif"),), None]
    read.save(tmp_path / "again.geotiffy")
    layers = json.loads((tmp_path / "again.geotiffy").read_text("utf-8"))["layers"]
    assert [layer.get("tiles") for layer in layers] == [["west.tif"], None]

    # What is drawn is the half that is named.
    half = read.picture((300, 100))
    assert half[50, 75, 3] == 255
    assert half[50, 225, 3] == 0


def test_tiles_of_a_layer_lie_in_its_folder(tiles, hills, tmp_path):
    elsewhere = geotiffy.Project([geotiffy.Layer(tiles, tiles=[hills])])
    with pytest.raises(geotiffy.Error, match=r"does not lie in the folder"):
        elsewhere.save(tmp_path / "elsewhere.geotiffy")
    with pytest.raises(TypeError, match="tiles are a list of files"):
        geotiffy.Layer(tiles, tiles="west.tif")
    with pytest.raises(ValueError, match="tiles are those of a folder"):
        geotiffy.Layer(basemap="openstreetmap", tiles=["west.tif"])


def test_a_raster_is_written_as_a_folder_of_tiles_that_opens_with_the_same_values(hills, heights, tmp_path):
    with geotiffy.open(hills) as whole:
        whole.convert(tmp_path / "tiles", split=128, tile_name="north")
        bounds = whole.bounds
    tiles = geotiffy.open(tmp_path / "tiles")
    assert (tiles.bounds, tiles.left_out) == (bounds, ())
    rows, columns = (-(-size // 128) for size in heights.shape)
    assert len(tiles.tiles) == rows * columns
    assert (tmp_path / "tiles" / "north_c1_r1.tif").is_file()
    np.testing.assert_array_equal(tiles.read(), heights)

    # And two files at once, which are the same again.
    names = [tmp_path / "west.tif", tmp_path / "east.tif"]
    tiles.convert(names[0], area=(500000, 4982000, 501500, 4983000))
    tiles.convert(names[1], area=(501500, 4982000, 503000, 4983000))
    geotiffy.merge(names, tmp_path / "merged", split=200)
    np.testing.assert_array_equal(geotiffy.open(tmp_path / "merged").read(), heights)

    with (
        geotiffy.open(hills) as whole,
        pytest.raises(geotiffy.Error, match="holds files already, and a folder is never replaced"),
    ):
        whole.convert(tmp_path / "tiles", split=128, overwrite=True)


def test_a_name_for_tiles_needs_tiles(hills, tmp_path):
    with geotiffy.open(hills) as whole, pytest.raises(ValueError, match="split makes them"):
        whole.convert(tmp_path / "one.tif", tile_name="north")
