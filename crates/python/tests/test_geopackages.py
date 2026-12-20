"""GeoPackages: one file with several layers, each with a name."""

import numpy as np
import pytest
from conftest import add_raster_to_geopackage, write_geopackage

import geotiffy


@pytest.fixture
def site(tmp_path):
    """Two layers: wells in the south-west and the north-east of a square of a degree, and one post in its south-east."""
    path = tmp_path / "site.gpkg"
    write_geopackage(path, {"wells": [(3.0, 45.0, "old"), (4.0, 46.0, "new")], "posts": [(4.0, 45.0, "gate")]})
    return path


def test_a_geopackage_lists_its_layers_and_opens_the_one_that_is_named(site, tmp_path):
    before = site.read_bytes()
    listed = geotiffy.layers(site)
    assert [(layer.name, layer.shapes, layer.feature_count) for layer in listed] == [
        ("wells", "points", 2),
        ("posts", "points", 1),
    ]
    assert listed[0].crs is not None and listed[0].crs.epsg == 4326

    wells = geotiffy.open_vector(site, layer="wells")
    assert (wells.format, wells.layer, wells.feature_count, wells.with_points) == ("GeoPackage", "wells", 2, 2)
    assert wells.bounds == geotiffy.Bounds(3.0, 45.0, 4.0, 46.0)
    assert [column.name for column in wells.columns] == ["name"]
    assert [feature.values["name"] for feature in wells.at(4.0, 46.0)] == ["new"]
    posts = geotiffy.open_vector(site, "posts")
    assert (posts.layer, posts.feature_count) == ("posts", 1)
    assert [feature.values["name"] for feature in posts.at(4.0, 45.0)] == ["gate"]

    with pytest.raises(geotiffy.Error, match="it has 2 layers, of which one has to be named: wells, posts"):
        geotiffy.open_vector(site)
    with pytest.raises(geotiffy.Error, match="it has no layer roads: it has wells, posts"):
        geotiffy.open_vector(site, layer="roads")
    with pytest.raises(TypeError, match="named by a text"):
        geotiffy.open_vector(site, layer=1)

    # A file with one layer needs no name, and other files have one layer without a name.
    alone = tmp_path / "alone.gpkg"
    write_geopackage(alone, {"posts": [(4.0, 45.0, "gate")]})
    assert geotiffy.open_vector(alone).layer == "posts"
    other = tmp_path / "spot.geojson"
    other.write_text('{"type": "Feature", "properties": {}, "geometry": {"type": "Point", "coordinates": [3, 45]}}')
    assert geotiffy.open_vector(other).layer is None
    assert [layer.shapes for layer in geotiffy.layers(other)] == ["points"]

    # It is only ever read.
    assert site.read_bytes() == before
    assert sorted(file.name for file in tmp_path.iterdir()) == ["alone.gpkg", "site.gpkg", "spot.geojson"]


def test_each_layer_of_a_geopackage_is_drawn_and_keeps_its_own_style(site, tmp_path):
    wells = geotiffy.open_vector(site, layer="wells")
    posts = geotiffy.open_vector(site, layer="posts")
    blue = geotiffy.VectorStyle("#0000ff", point_size=20)
    red = geotiffy.VectorStyle("#ff0000", point_size=20)

    def colours(picture):
        """Which of blue and red show in a picture."""
        shown = picture[picture[..., 3] == 255][:, :3]
        return (shown == (0, 0, 255)).all(axis=1).any(), (shown == (255, 0, 0)).all(axis=1).any()

    assert colours(wells.picture(100, blue)) == (True, False)
    # The style of a layer is kept beside the file under the name of the layer, and is that of no other.
    assert wells.kept_style() is None
    blue.save(f"{site}.wells.style.json")
    assert (wells.kept_style(), posts.kept_style()) == (blue, None)
    assert colours(wells.picture(100)) == (True, False)
    assert colours(posts.picture(100)) == (False, False)
    wells.save_picture(tmp_path / "wells.png", 100)

    project = geotiffy.Project([geotiffy.Layer(site, layer="posts", style=red), geotiffy.Layer(site, layer="wells")])
    assert colours(project.picture(100)) == (True, True)
    project.save(tmp_path / "site.geotiffy")
    opened = geotiffy.open_project(tmp_path / "site.geotiffy")
    assert [(layer.layer, layer.style) for layer in opened.layers] == [("posts", red), ("wells", blue)]
    assert np.array_equal(opened.picture(100), project.picture(100))

    # A file with one layer takes the style under the name of that layer, also when none is named.
    alone = tmp_path / "alone.gpkg"
    write_geopackage(alone, {"posts": [(4.0, 45.0, "gate"), (5.0, 46.0, "door")]})
    red.save(f"{alone}.posts.style.json")
    assert colours(geotiffy.Project([geotiffy.Layer(alone)]).picture(100)) == (False, True)
    assert geotiffy.open_vector(alone).kept_style() == red

    with pytest.raises(geotiffy.Error, match="of which one has to be named"):
        geotiffy.Project([geotiffy.Layer(site)]).picture(100)
    with pytest.raises(geotiffy.Error, match="it has no layer roads"):
        geotiffy.Project([geotiffy.Layer(site, layer="roads")]).picture(100)
    with pytest.raises(ValueError, match="not for a basemap"):
        geotiffy.Layer(basemap="openstreetmap", layer="wells")
    table = tmp_path / "points.csv"
    table.write_text("x,y\n3,45\n4,46\n")
    with pytest.raises(geotiffy.Error, match="is a table of points"):
        geotiffy.Project([geotiffy.Layer(table, layer="wells")]).picture(100)


def test_a_raster_of_a_geopackage_opens_by_its_name_and_is_only_read(hills, tmp_path):
    # A picture of the hills, and one of them upside down, as the tiles of two rasters that another program wrote.
    ground = geotiffy.open(hills)
    shown = ground.picture((256, 256))
    tiles = []
    for name, pixels in [("up", shown), ("down", shown[::-1])]:
        geotiffy.write(tmp_path / f"{name}.tif", pixels.transpose(2, 0, 1), crs=4326, bounds=(3, 45, 4, 46))
        geotiffy.open(tmp_path / f"{name}.tif").save_picture(tmp_path / f"{name}.png", (256, 256))
        tiles.append((tmp_path / f"{name}.png").read_bytes())
    site = tmp_path / "site.gpkg"
    write_geopackage(site, {"wells": [(3.0, 45.0, "old")]})
    add_raster_to_geopackage(site, "photo", tiles[0], (3, 45, 4, 46))
    add_raster_to_geopackage(site, "mirror", tiles[1], (3, 45, 4, 46))
    before = site.read_bytes()

    listed = geotiffy.rasters(site)
    assert [(it.name, it.width, it.height, it.band_count) for it in listed] == [
        ("photo", 256, 256, 4),
        ("mirror", 256, 256, 4),
    ]
    assert listed[0].crs is not None and listed[0].crs.epsg == 4326
    assert [layer.name for layer in geotiffy.layers(site)] == ["wells"]
    assert geotiffy.rasters(hills) == []

    photo = geotiffy.open(site, layer="photo")
    assert (photo.format, photo.layer, photo.width, photo.height) == ("GeoPackage", "photo", 256, 256)
    assert photo.bounds == geotiffy.Bounds(3.0, 45.0, 4.0, 46.0)
    drawn = geotiffy.open(tmp_path / "up.png")
    for band in (1, 2, 3):
        np.testing.assert_array_equal(photo.read(band), drawn.read(band))
    mirror = geotiffy.open(site, "mirror")
    np.testing.assert_array_equal(mirror.read(1), photo.read(1)[::-1])
    assert ground.layer is None
    with pytest.raises(geotiffy.Error, match="it has 2 rasters, of which one has to be named: photo, mirror"):
        geotiffy.open(site)
    with pytest.raises(geotiffy.Error, match="it has no raster wells: it has photo, mirror"):
        geotiffy.open(site, layer="wells")
    with pytest.raises(geotiffy.Error, match="only the rasters of a GeoPackage, KML or KMZ have names"):
        geotiffy.open(hills, layer="photo")

    # It is a source as any other, also as the second one of a tool, which opens it again.
    photo.convert(tmp_path / "copy.tif")
    np.testing.assert_array_equal(geotiffy.open(tmp_path / "copy.tif").read(1), photo.read(1))
    assert photo.stats(1) == geotiffy.open(tmp_path / "copy.tif").stats(1)
    assert photo.compare(mirror).same is False
    assert photo.compare(geotiffy.open(site, "photo")).same is True
    geotiffy.calculate("A - B", {"A": photo, "B": mirror}, tmp_path / "difference.tif", dtype="float32")
    difference = geotiffy.open(tmp_path / "difference.tif").read(1)
    np.testing.assert_array_equal(difference, photo.read(1).astype(float) - mirror.read(1).astype(float))
    with pytest.raises(geotiffy.Error, match="a raster of a GeoPackage is only read"):
        photo.edit()
    with pytest.raises(geotiffy.Error, match="a GeoPackage is only read"):
        photo.build_overviews()

    # A project names it, and draws it as it looks alone.
    alone = photo.picture(64)
    for layer in [geotiffy.Layer(site, layer="photo"), geotiffy.Layer(photo)]:
        assert layer.layer == "photo"
        project = geotiffy.Project([layer])
        np.testing.assert_array_equal(project.picture(64), alone)
    project.save(tmp_path / "site.geotiffy")
    loaded = geotiffy.open_project(tmp_path / "site.geotiffy")
    assert loaded.layers[0].layer == "photo"
    np.testing.assert_array_equal(loaded.picture(64), alone)
    with pytest.raises(geotiffy.Error, match="it has 3 layers, of which one has to be named"):
        geotiffy.Project([geotiffy.Layer(site)]).picture(64)
    wells = geotiffy.Project([geotiffy.Layer(site, layer="wells")])
    assert wells.picture(64).shape == (64, 64, 4)

    for raster in (photo, mirror):
        raster.close()
    assert site.read_bytes() == before
    assert not (tmp_path / "site.gpkg-wal").exists()
