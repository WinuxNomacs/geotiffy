"""The examples that people copy."""

import re
from pathlib import Path

import numpy as np
import pytest
from conftest import add_raster_to_geopackage, names, write_geopackage, write_mission, write_photo, write_polygons

import geotiffy

ROOT = Path(__file__).parents[3]
PLACE = {"crs": 25833, "bounds": (391000, 5817000, 394000, 5819000)}


@pytest.fixture
def surface():
    """1200 x 1500 pixels, 2.5 m wide and 1.33 m high, with a heap."""
    surface = np.full((1500, 1200), 100, "float32")
    surface[:200, :300] += np.linspace(0, 120, 300, dtype="float32")
    surface[400:420, 50:90] = np.nan
    surface[100:120, 50:70] += 50
    return surface


@pytest.fixture
def folder(tmp_path, monkeypatch, surface):
    """What the examples need."""
    geotiffy.write(tmp_path / "surface.tif", surface, units="m", **PLACE)
    geotiffy.write(tmp_path / "surface-2025.tif", surface - 1, **PLACE)
    geotiffy.write(tmp_path / "ground.tif", np.full_like(surface, 60), **PLACE)
    for name, value in [("nir.tif", 3), ("red.tif", 1)]:
        geotiffy.write(tmp_path / name, np.full((50, 60), value, "uint8"), **PLACE)
    for name, west in [("west.tif", 391000), ("east.tif", 392000)]:
        bounds = (west, 5817000, west + 1000, 5818000)
        geotiffy.write(tmp_path / name, np.full((100, 100), west, "float32"), crs=25833, bounds=bounds)
    corners = [(393000, 5817000), (393500, 5817000), (393500, 5817500), (393000, 5817500)]
    field = {"name": "south", "corners": corners}
    # Where the finding of the guide is, 391500 m east and 5817500 m north in EPSG:25833, as PROJ converts it.
    write_photo(tmp_path / "IMG_0042.jpg", place=(13.401724828367808, 52.49682931035624), direction=90)
    write_polygons(tmp_path / "fields.geojson", field, epsg=25833, column="field")
    write_polygons(tmp_path / "lake.geojson", {"name": "lake", "corners": corners}, epsg=25833)
    rows = ["nr;x;y;z", "1;391500,5;5817500;61,5", "2;392500;5818000;60", "3;;5818500;59", "4;393500;5818500;62"]
    (tmp_path / "survey.csv").write_text("\n".join(rows) + "\n")
    write_geopackage(tmp_path / "site.gpkg", {"roads": [(13.4, 52.5, "A1")], "fields": [(13.5, 52.5, "south")]})
    write_mission(tmp_path / "flight.kmz", (13.405, 52.5, 300), (13.41, 52.5, 310))
    # A raster of it, with a picture of the ground as its one tile.
    tile = geotiffy.open(tmp_path / "ground.tif")
    tile.save_picture(tmp_path / "tile.png", (256, 256))
    tile.close()
    add_raster_to_geopackage(tmp_path / "site.gpkg", "photo", (tmp_path / "tile.png").read_bytes(), (13, 52, 14, 53))
    (tmp_path / "tile.png").unlink()
    monkeypatch.chdir(tmp_path)
    return tmp_path


def run_examples(file, count, **replaced):
    """Runs them one after the other, as one script."""
    examples = re.findall(r"^```python\n(.*?)^```", (ROOT / file).read_text(encoding="utf8"), re.DOTALL | re.MULTILINE)
    assert len(examples) == count
    script = {}
    for example in examples:
        for old, new in replaced.items():
            example = example.replace(old, new)
        exec(compile(example, file, "exec"), script)
    return script


@pytest.mark.filterwarnings("ignore::geotiffy.InexactConversion")
def test_the_examples_in_the_readme_do_what_they_say(folder, capsys, surface):
    before = names(folder)
    run_examples("README.md", 3)
    printed = capsys.readouterr().out.splitlines()
    assert printed[0] == (
        "ETRS89 / UTM zone 33N (EPSG:25833) Bounds(west=391000.0, south=5817000.0, east=394000.0, north=5819000.0) m"
    )
    assert float(printed[2]) == pytest.approx(np.nanmean(surface.astype("f8")))
    assert printed[4].startswith("south 100.0 ") and printed[5] == "False"
    results = ["both.tif", "difference.tif", "height.tif", "lines.geojson", "site.geotiffy", "site.png", "slope.tif"]
    results += ["small.tif", "surface.old.tif", "surface.png"]
    assert names(folder) == sorted([*before, *results])
    for name in ["difference.tif", "height.tif"]:
        assert np.array_equal(geotiffy.open(name).read(), surface - 60, equal_nan=True)
    assert geotiffy.open("both.tif").bounds == (391000, 5817000, 393000, 5818000)
    check_edits(surface)


@pytest.mark.filterwarnings("ignore::geotiffy.InexactConversion")
def test_the_example_on_pypi_does_what_it_says(folder, surface):
    before = names(folder)
    run_examples("crates/python/README.md", 1)
    results = ["height.tif", "lines.geojson", "small.tif", "surface.old.tif", "surface.png"]
    assert names(folder) == sorted([*before, *results])
    assert np.array_equal(geotiffy.open("height.tif").read(), surface - 60, equal_nan=True)
    assert geotiffy.open("surface.tif").at(393250, 5817250).values == [98.5]


def check_edits(surface):
    """A level lake, and no heap."""
    assert np.array_equal(geotiffy.open("surface.old.tif").read(), surface, equal_nan=True)
    edited = geotiffy.open("surface.tif")
    assert edited.at(393250, 5817250).values == [98.5]
    assert np.abs(edited.read()[100:120, 50:70] - (surface[100:120, 50:70] - 50)).max() < 5


@pytest.mark.filterwarnings("ignore::geotiffy.InexactConversion")
def test_the_examples_in_the_guide_do_what_they_say(folder, capsys, surface, tiles):
    before = names(folder)
    with pytest.warns(geotiffy.IncompletePicture) as told:
        addresses = {"https://tiles.example.com/{z}/{x}/{y}.png": tiles.url, '"openstreetmap"': repr(tiles.url)}
        script = run_examples("docs/python.md", 39, **addresses)
    # The service in the project stands in for one that Geotiffy knows.
    notes = [str(it.message)[:40] for it in told if it.category is geotiffy.IncompletePicture]
    assert notes == ["the basemap the service given is left ou"]
    assert tiles.asked
    results = [
        "basins.tif",
        "both.tif",
        "classes.tif",
        "contours.png",
        "counted.tif",
        "delivery",
        "detail.png",
        "directions.tif",
        "doubled.tif",
    ]
    results += ["drained.tif", "everything.png", "farms.gpkg", "feet.tif", "field south.pdf", "fields.tif", "flags.tif"]
    results += ["findings-photos", "findings.gpkg", "greenness.tif"]
    results += ["near.tif"]
    results += ["heat.tif", "to-class-3.tif", "to-points.tif"]
    results += ["fields-with-heights.gpkg", "points-over-surface.gpkg", "points-with-surface.gpkg"]
    results += [
        "fields.png",
        "fields-by-the-lake.gpkg",
        "height.tif",
        "large.gpkg",
        "lines.dbf",
        "lines.prj",
        "lines.shp",
        "lines.shx",
        "map.png",
        "ndvi.tif",
        "part.tif",
        "page.pdf",
        "page.png",
        "path.gpkg",
        "photo.tif",
        "points.png",
        "printed.png",
        "seen.tif",
    ]
    results += [
        "lit.png",
        "shaded.png",
        "site.geotiffy",
        "site.png",
        "slope.tif",
        "small.tif",
        "steep.tif",
        "streams.gpkg",
        "surface.old.tif",
    ]
    results += [
        "surface.mbtiles",
        "surface.png",
        "survey.geotiffy",
        "survey.tif",
        "tiles",
        "town.png",
        "verges.gpkg",
        "viridis.png",
        "watershed.gpkg",
        "web.tif",
        "well.gpkg",
    ]
    assert names(folder) == sorted([*before, *results])
    # The photo was taken where the finding of the guide is, and so is its.
    assert script["findings"].findings[0].photos == ["IMG_0042.jpg"]
    assert (folder / "findings-photos/IMG_0042.jpg").is_file()
    assert (folder / "tiles/15/17604/10750.jpg").is_file(), list((folder / "tiles/15").rglob("*.jpg"))
    assert np.allclose(geotiffy.open("feet.tif").read(), surface / 0.3048, rtol=1e-6, equal_nan=True)
    assert np.array_equal(geotiffy.open("doubled.tif").read(), surface * 2, equal_nan=True)
    assert (geotiffy.open("ndvi.tif").read() == 0.5).all()
    assert (geotiffy.open("greenness.tif").read() == 0.5).all()
    # Steep only on the side of the heap.
    steep = geotiffy.open("steep.tif").read()
    assert steep[150, 700] == 0 and steep[110, 50] == 1
    assert [layer.name for layer in script["shaded"].layers] == ["surface - 100", "Hillshade of surface", "surface"]
    assert script["lit"].layers[0].shade is script["heights"]
    assert script["picture"].shape == (1000, 1000, 4)
    assert list(geotiffy.open_project("survey.geotiffy").themes) == ["Everything", "Fields"]
    # Flat ground, all seen.
    assert script["visible"].seen_area > 0 and script["visible"].unseen_area == 0 and script["sight"].seen
    # Over 1200 x 1500 pixels, in tiles of 1024.
    assert script["flowed"].tiles == 4 and script["flowed"].largest_drained > 0
    assert script["streams"].stream_lines > 0 and script["streams"].basin_count > 0
    check_edits(surface)
    edited = script["surface"]
    assert np.isnan(edited.at(391050, 5817050).values[0] or np.nan)
    assert edited.metadata == {"survey": "spring"} and edited.bands[0].name == "height"
    printed = capsys.readouterr().out
    assert "openstreetmap © OpenStreetMap contributors None" in printed and "100%" in printed
    assert "0 ('polygons',) {'field': 'south'} None" in printed
    assert "3 3 3 True" in printed
    # The field lies where the lake was levelled at 98.5.
    assert "98.5 0 0" in printed
    assert "{'field': 'well'} 2" in printed and script["with_well"].feature_count == 2
    assert "3 1 semicolon comma ('x', 'y', 'z')" in printed
    # The three points with heights, from 391500 to 393500 east and 5817500 to 5818500 north, in pixels of 10.
    assert "3 200 100" in printed
    assert geotiffy.open("near.tif").width == 200
    assert "1 0 1\n[]\n" in printed
    assert "1 0\n[0]\n" in printed
    assert "['nr', 'checked', 'label'] True" in printed and "Column(name='label', kind='text')" in printed
    survey = (folder / "survey.csv").read_text().splitlines()
    assert survey[:2] == ["nr;x;y;z;checked;label", "1;391500,5;5817500;61,5;yes;point 1"]
    assert "photo 256 256 4" in printed
    assert "field south.pdf')]" in printed
    # The survey lies about as far below the surface as the geoid lies above the ellipsoid in Berlin.
    assert "['1', '2', '4']" in printed and "above the ellipsoid here (EGM2008)" in printed
    assert geotiffy.open("photo.tif").format == "GeoTIFF"


def test_the_example_in_the_guide_to_findings_does_what_it_says(folder, capsys):
    # The guide begins without a file of findings.
    (folder / "site.gpkg").unlink()
    before = names(folder)
    run_examples("docs/findings.md", 1)
    results = ["delivery.zip", "findings.csv", "report.html", "site-photos", "site.geotiffy", "site.gpkg"]
    assert names(folder) == sorted([*before, *results])
    # The surface, the findings and the photo, and the blur is said.
    printed = capsys.readouterr().out
    assert printed.startswith("3 ") and "what is hidden in its pixels" in printed
    kept = geotiffy.Findings.open("site.gpkg").findings[0]
    assert kept.photos == ["IMG_0042.jpg"] and kept.passes is False
    marks = geotiffy.read_photo_marks(folder / "site-photos" / "IMG_0042.jpg")
    assert [mark.kind for mark in marks] == ["arrow", "blur"]
    assert "A step at the joint" in (folder / "report.html").read_text(encoding="utf8")
