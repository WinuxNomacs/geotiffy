"""GeoPackages: one file with several layers, each with a name."""

import numpy as np
import pytest
from conftest import write_geopackage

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
