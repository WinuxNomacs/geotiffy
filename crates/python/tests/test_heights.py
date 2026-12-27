"""Heights counted from the sea or from the ellipsoid. References: PROJ 9.5.1 with the published models, through pyproj 3.7.2."""

import numpy as np
import pytest

import geotiffy

SEA = 45.9428
"""How far the sea lies above the ellipsoid by EGM2008 at 3 degrees east and 48 north, in metres."""


@pytest.fixture
def points(tmp_path):
    path = tmp_path / "points.csv"
    path.write_text("x,y,z,top\n3.0,48.0,150,200\n")
    return geotiffy.open_points(path, crs=4326)


def test_heights_of_a_surface_are_counted_from_the_sea_and_back(tmp_path):
    path = tmp_path / "surface.tif"
    # The middle of the pixels is at 3 degrees east and 48 north.
    around = (2.9995, 47.9995, 3.0005, 48.0005)
    geotiffy.write(path, np.full((5, 5), 150, "float32"), crs=4326, bounds=around)
    with geotiffy.open(path) as surface:
        with pytest.raises(geotiffy.Error, match="does not say what its heights count from"):
            surface.convert_heights(tmp_path / "sea.tif", "EGM2008")
        made = surface.convert_heights(tmp_path / "sea.tif", "EGM2008", from_="ellipsoid")
    assert made.raster.read()[2, 2] == pytest.approx(150 - SEA, abs=0.003)
    assert made.added[1] == pytest.approx(-SEA, abs=0.01)
    assert (made.count_from, made.outside, made.notes) == ("EGM2008 height (EGM2008)", 0, [])
    assert made.raster.crs.name == "WGS 84 + EGM2008 height"
    # By its code, since the file says what it counts from.
    back = made.raster.convert_heights(tmp_path / "back.tif", "ellipsoid")
    assert back.counted_from == "EGM2008 height (EGM2008)"
    np.testing.assert_allclose(back.raster.read(), 150, atol=1e-4)
    made.raster.close()
    back.raster.close()


def test_heights_of_points_are_counted_from_the_sea_in_the_points_or_a_column(points, tmp_path):
    made = points.convert_heights(tmp_path / "sea.gpkg", 3855, from_="ellipsoid")
    assert (made.unit, made.count_from) == ("m", "EGM2008 height (EGM2008)")
    assert made.added[0] == pytest.approx(-SEA, abs=0.003)
    made = points.convert_heights(tmp_path / "top.gpkg", "EGM2008", from_="ellipsoid", column="top", unit="ft")
    assert made.vector.features()[0].values["top"] == pytest.approx(200 - SEA / 0.3048, abs=0.01)
    assert "column" in made.notes[0]
    with pytest.warns(geotiffy.NotKept, match="no place for what heights count from"):
        points.convert_heights(tmp_path / "sea.shp", "EGM2008", from_="ellipsoid")


def test_a_model_is_only_downloaded_when_the_script_says_so(points, tmp_path):
    with pytest.raises(
        geotiffy.Error, match=r"RAF20 is not on this computer yet. download=True gets it from cdn.proj.org"
    ):
        points.convert_heights(tmp_path / "sea.gpkg", "RAF20", from_="ellipsoid")
    assert not (tmp_path / "sea.gpkg").exists()


def test_the_models_for_a_place_say_what_they_are():
    first, *_, last = geotiffy.height_models(2.3, 48.8)
    assert (first.name, first.heights, first.epsg, first.here) == ("RAF20", "NGF-IGN69 height", 5720, False)
    assert first.bytes > 100_000
    assert (last.name, last.here, last.bytes) == ("EGM96", True, 0)
