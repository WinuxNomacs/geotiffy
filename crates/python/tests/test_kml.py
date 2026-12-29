"""KML, KMZ and GPX: files with several layers, read by a reader of Geotiffy's own and never written."""

import pickle
import re
import zipfile

import numpy as np
import pytest
from conftest import png

import geotiffy

SITE_KML = """<?xml version="1.0" encoding="UTF-8"?>
<kml xmlns="http://www.opengis.net/kml/2.2">
  <Document>
    <name>Site</name>
    <NetworkLink><Link><href>http://example.com/more.kml</href></Link></NetworkLink>
    <Folder>
      <name>West</name>
      <Placemark>
        <name>old well</name>
        <ExtendedData><Data name="depth"><value>12</value></Data></ExtendedData>
        <Point><altitudeMode>absolute</altitudeMode><coordinates>3,45,120</coordinates></Point>
      </Placemark>
    </Folder>
    <Folder>
      <name>East</name>
      <Placemark>
        <name>field</name>
        <Polygon><outerBoundaryIs><LinearRing>
          <coordinates>3.5,45 4,45 4,46 3.5,46 3.5,45</coordinates>
        </LinearRing></outerBoundaryIs></Polygon>
      </Placemark>
    </Folder>
  </Document>
</kml>
"""

WALK_GPX = """<?xml version="1.0" encoding="UTF-8"?>
<gpx version="1.1" creator="test" xmlns="http://www.topografix.com/GPX/1/1">
  <wpt lat="45" lon="3"><ele>100</ele><name>start</name></wpt>
  <trk>
    <name>walk</name>
    <trkseg>
      <trkpt lat="45" lon="3"><ele>100</ele></trkpt>
      <trkpt lat="46" lon="4"><ele>150</ele></trkpt>
    </trkseg>
  </trk>
</gpx>
"""


@pytest.fixture
def site(tmp_path):
    path = tmp_path / "site.kml"
    path.write_text(SITE_KML, encoding="utf-8")
    return path


def test_each_folder_of_a_kml_with_places_is_a_layer_and_nothing_is_written(site, tmp_path):
    before = site.read_bytes()
    listed = geotiffy.layers(site)
    assert [(layer.name, layer.shapes, layer.feature_count) for layer in listed] == [
        ("West", "points", 1),
        ("East", "polygons", 1),
    ]
    assert listed[0].crs is not None and listed[0].crs.epsg == 4326

    west = geotiffy.open_vector(site, layer="West")
    assert (west.format, west.layer, west.feature_count, west.link_count) == ("KML", "West", 1, 1)
    assert west.heights == (120.0, 120.0)
    assert [feature.values["depth"] for feature in west.at(3.0, 45.0)] == [12]
    assert [feature.values["name"] for feature in west.at(3.0, 45.0)] == ["old well"]
    east = geotiffy.open_vector(site, "East")
    assert (east.with_polygons, east.bounds) == (1, geotiffy.Bounds(3.5, 45.0, 4.0, 46.0))
    assert east.heights is None

    with pytest.raises(geotiffy.Error, match="it has 2 layers, of which one has to be named: West, East"):
        geotiffy.open_vector(site)
    with pytest.raises(geotiffy.Error, match="it has no layer North: it has West, East"):
        geotiffy.open_vector(site, layer="North")

    assert site.read_bytes() == before
    assert [file.name for file in tmp_path.iterdir()] == ["site.kml"]


def test_a_kmz_is_read_from_the_kml_inside_it(tmp_path):
    kmz = tmp_path / "site.kmz"
    with zipfile.ZipFile(kmz, "w", zipfile.ZIP_DEFLATED) as archive:
        archive.writestr("doc.kml", SITE_KML)
    before = kmz.read_bytes()

    assert [layer.name for layer in geotiffy.layers(kmz)] == ["West", "East"]
    east = geotiffy.open_vector(kmz, layer="East")
    assert (east.format, east.layer, east.with_polygons) == ("KMZ", "East", 1)

    empty = tmp_path / "empty.kmz"
    with zipfile.ZipFile(empty, "w") as archive:
        archive.writestr("notes.txt", "nothing here")
    with pytest.raises(geotiffy.Error, match="it holds no KML at its top, as a KMZ does"):
        geotiffy.layers(empty)
    assert kmz.read_bytes() == before


def test_a_gpx_gives_its_waypoints_tracks_and_track_points_as_layers(tmp_path):
    walk = tmp_path / "walk.gpx"
    walk.write_text(WALK_GPX, encoding="utf-8")
    assert [(layer.name, layer.shapes, layer.feature_count) for layer in geotiffy.layers(walk)] == [
        ("waypoints", "points", 1),
        ("tracks", "lines", 1),
        ("track_points", "points", 2),
    ]
    tracks = geotiffy.open_vector(walk, layer="tracks")
    assert (tracks.format, tracks.with_lines, tracks.heights) == ("GPX", 1, (100.0, 150.0))
    points = geotiffy.open_vector(walk, layer="track_points")
    assert [(feature.values["track"], feature.values["segment"]) for feature in points.at(4.0, 46.0)] == [(1, 1)]


def test_each_layer_of_a_kml_keeps_its_own_style_and_a_project_names_it(site, tmp_path):
    blue = geotiffy.VectorStyle("#0000ff", fill=1)

    def has_blue(picture):
        shown = picture[picture[..., 3] == 255][:, :3]
        return bool((shown == (0, 0, 255)).all(axis=1).any())

    east = geotiffy.open_vector(site, layer="East")
    blue.save(f"{site}.East.style.json")
    assert (east.kept_style(), geotiffy.open_vector(site, layer="West").kept_style()) == (blue, None)
    assert has_blue(east.picture(100))

    project = geotiffy.Project([geotiffy.Layer(site, layer="West"), geotiffy.Layer(site, layer="East")])
    project.save(tmp_path / "site.geotiffy")
    opened = geotiffy.open_project(tmp_path / "site.geotiffy")
    assert [layer.layer for layer in opened.layers] == ["West", "East"]
    assert np.array_equal(opened.picture(100), project.picture(100))
    assert has_blue(opened.picture(100))
    with pytest.raises(geotiffy.Error, match="of which one has to be named"):
        geotiffy.Project([geotiffy.Layer(site)]).picture(100)


def test_the_places_of_a_kml_are_drawn_as_its_styles_say_until_another_style_is_given(tmp_path):
    path = tmp_path / "styled.kml"
    path.write_text(
        """<kml><Document>
        <Style id="green"><PolyStyle><color>ff00ff00</color><outline>0</outline></PolyStyle></Style>
        <Placemark><styleUrl>#green</styleUrl><Polygon><outerBoundaryIs><LinearRing>
          <coordinates>3,45 4,45 4,46 3,46 3,45</coordinates>
        </LinearRing></outerBoundaryIs></Polygon></Placemark>
        </Document></kml>""",
        encoding="utf-8",
    )
    field = geotiffy.open_vector(path)
    assert (field.styled_count, field.link_count) == (1, 0)
    middle = field.picture(50)[25, 25]
    assert list(middle) == [0, 255, 0, 255]

    red = geotiffy.VectorStyle("#ff0000", fill=1)
    assert list(field.picture(50, red)[25, 25]) == [255, 0, 0, 255]
    from_file = geotiffy.VectorStyle("#ff0000", colour_by={"from_file": True})
    assert list(field.picture(50, from_file)[25, 25]) == [0, 255, 0, 255]
    from_file.save(tmp_path / "kept.style.json")
    assert geotiffy.VectorStyle.load(tmp_path / "kept.style.json") == from_file
    with pytest.raises(ValueError, match="more than one way at once"):
        geotiffy.VectorStyle(colour_by={"from_file": True, "column": "name"})


def test_the_pictures_of_a_kmz_are_rasters_that_are_only_read(tmp_path):
    kmz = tmp_path / "site.kmz"
    box = "<LatLonBox><north>46</north><south>45</south><east>5</east><west>3</west></LatLonBox>"
    overlays = [
        f"<GroundOverlay><name>Photo</name><Icon><href>files/photo.png</href></Icon>{box}</GroundOverlay>",
        f"<GroundOverlay><name>Web</name><Icon><href>http://example.com/a.png</href></Icon>{box}</GroundOverlay>",
    ]
    with zipfile.ZipFile(kmz, "w", zipfile.ZIP_DEFLATED) as archive:
        archive.writestr("doc.kml", SITE_KML.replace("</Document>", "".join(overlays) + "</Document>"))
        archive.writestr("files/photo.png", png((200, 0, 0, 255), side=4))
    before = kmz.read_bytes()

    assert [(raster.name, raster.width, raster.band_count) for raster in geotiffy.rasters(kmz)] == [
        ("Photo", 4, 4),
        ("Web", None, 0),
    ]
    photo = geotiffy.open(kmz, layer="Photo")
    assert (photo.format, photo.layer, photo.crs.epsg) == ("KMZ", "Photo", 4326)
    assert photo.bounds == (3.0, 45.0, 5.0, 46.0)
    # Another process opens the same one of the two.
    assert pickle.loads(pickle.dumps(photo)).layer == "Photo"
    assert list(photo.read(None, raw=True)[:, 0, 0]) == [200, 0, 0, 255]
    with pytest.raises(
        geotiffy.Error, match=re.escape("it is at an address, http://example.com/a.png, and nothing is fetched")
    ):
        geotiffy.open(kmz, layer="Web")
    with pytest.raises(geotiffy.Error, match="a raster of a KMZ is only read"):
        photo.edit()
    assert kmz.read_bytes() == before


def test_a_mission_of_a_drone_has_its_routes_and_waypoints_as_layers(tmp_path):
    flight = tmp_path / "flight.kmz"
    place = "<Placemark><Point><coordinates>11.5,47.25</coordinates></Point><w:executeHeight>{}</w:executeHeight></Placemark>"
    routes = (
        '<kml xmlns:w="http://www.dji.com/wpmz/1.0.6"><Document><Folder>'
        "<w:executeHeightMode>relativeToStartPoint</w:executeHeightMode>"
        f"{place.format(30)}{place.format(35.5)}</Folder></Document></kml>"
    )
    with zipfile.ZipFile(flight, "w", zipfile.ZIP_DEFLATED) as archive:
        archive.writestr("wpmz/waylines.wpml", routes)

    assert [layer.name for layer in geotiffy.layers(flight)] == ["Routes", "Waypoints"]
    waypoints = geotiffy.open_vector(flight, layer="Waypoints")
    assert (waypoints.format, waypoints.feature_count) == ("DJI mission", 2)
    assert waypoints.columns == (
        geotiffy.Column("route", "text"),
        geotiffy.Column("number", "whole number"),
        geotiffy.Column("height", "number"),
        geotiffy.Column("height from", "text"),
    )
