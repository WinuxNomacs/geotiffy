"""A folder of tiles that opens as one raster."""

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
