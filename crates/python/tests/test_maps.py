"""Styles, basemaps and projects. Tiles come from a server on this computer."""

import json
import os
import pickle
import shutil
import signal
import sys
import threading
import time

import numpy as np
import pytest
from conftest import names, tile_colour

import geotiffy

HALF = np.pi * 6_378_137.0


def tile_area(level, x, y):
    side = 2 * HALF / 2**level
    return (x * side - HALF, HALF - (y + 1) * side, (x + 1) * side - HALF, HALF - y * side)


@pytest.fixture
def island(tmp_path):
    """The south west quarter of tile 10/520/368, in black and white, in its coordinate system."""
    west, south, east, north = tile_area(10, 520, 368)
    values = np.zeros((128, 128, 3), "uint8")
    values[::2] = 255
    path = tmp_path / "island.tif"
    bounds = (west, south, (west + east) / 2, (south + north) / 2)
    geotiffy.write(path, np.moveaxis(values, -1, 0), crs=3857, bounds=bounds)
    return path


def service(tiles, name="Mine", **options):
    return geotiffy.Basemap(name, tiles.url, **options)


def test_a_style_can_be_changed_and_given_back(hills, tmp_path):
    raster = geotiffy.open(hills)
    style = raster.style()
    ramp = style["show"]["ramp"]
    assert style["geotiffy_style"] == 1 and ramp["band"]["low"] < ramp["band"]["high"]
    assert np.array_equal(raster.picture(90, style=style), raster.picture(90))

    ramp["colours"] = "viridis"
    ramp["band"] |= {"range": "typed", "low": np.float64(0), "high": np.int64(100)}
    green = raster.picture(90, style=style)
    assert not np.array_equal(green, raster.picture(90))
    # Everything above 100 has the last colour.
    assert (green[-1, -1] == green[20, -1]).all()
    for path in [tmp_path / "green.json", tmp_path / "hills.tif.style.json"]:
        path.write_text(json.dumps(style, default=float))
    assert np.array_equal(raster.picture(90, style=tmp_path / "green.json"), green)
    # Beside the file, it is the usual one.
    assert raster.style() == raster.style(tmp_path / "green.json") == raster.style(style)
    assert np.array_equal(raster.picture(90), green)

    raster.save_picture(tmp_path / "green.png", 90, style=style)
    raster.colours(tmp_path / "green.tif", style)
    assert np.array_equal(geotiffy.open(tmp_path / "green.png").picture(), green)
    first = geotiffy.open(tmp_path / "green.tif").read(None, raw=True)[:3, -1, -1]
    assert np.array_equal(first, green[-1, -1, :3])


def test_limits_in_a_style_leave_only_what_lies_between_them_to_be_seen(hills, heights):
    raster = geotiffy.open(hills)
    style = raster.style()
    plain = raster.picture(300, style=style)
    style["finish"]["only"] = [100, 200]
    limited = raster.picture(300, style=style)
    between = (heights >= 100) & (heights <= 200)
    assert (limited[..., 3] > 0).mean() == pytest.approx(between.mean(), abs=0.02)
    # What is seen keeps its colour, and the style is one that 0.1.0 cannot read.
    seen = limited[..., 3] > 0
    assert np.array_equal(limited[seen], plain[seen])
    assert raster.style(style)["geotiffy_style"] == 2 and raster.style(style)["finish"]["only"] == [100, 200]


def test_contour_lines_in_a_style_are_drawn_over_its_colours_where_the_heights_cross_them(hills, heights):
    raster = geotiffy.open(hills)
    style = raster.style()
    plain = raster.picture(300, style=style)
    style["contours"] = {"every": 50, "colour": "#000000", "width": 1, "labels": False, "alone": True}
    lines = raster.picture(300, style=style)
    inked = lines[..., 3] > 0
    assert 0.05 < inked.mean() < 0.4
    # Near the pixels between which the heights cross a multiple of 50, and black. Each pixel of the picture is two rows high,
    # with the middle between them.
    shown = (heights[0::2] + heights[1::2]) / 2
    levels = np.floor(np.nan_to_num(shown, nan=-1e9) / 50)
    crossed = np.zeros(shown.shape, bool)
    across, down = levels[:, 1:] != levels[:, :-1], levels[1:] != levels[:-1]
    crossed[:, 1:] |= across
    crossed[:, :-1] |= across
    crossed[1:] |= down
    crossed[:-1] |= down
    near = crossed.copy()
    for shift in [(0, 1), (0, -1), (1, 0), (-1, 0)]:
        near |= np.roll(crossed, shift, (0, 1))
    assert not (inked & ~near).any()
    assert (lines[inked][:, :3] == 0).all()
    # Over the colours, which stay as they were between the lines.
    style["contours"]["alone"] = False
    over = raster.picture(300, style=style)
    assert np.array_equal(over[~inked], plain[~inked]) and not np.array_equal(over, plain)
    given = raster.style(style)
    assert given["geotiffy_style"] == 2 and given["contours"]["every"] == 50
    # Following the zoom, with the values of every fifth line.
    style["contours"] = {"colour": "#000000", "width": 1, "labels": True}
    labelled = raster.picture(900, style=style)
    style["contours"]["labels"] = False
    assert not np.array_equal(labelled, raster.picture(900, style=style))
    # Of one band only.
    style["show"] = {"bands": {colour: style["show"]["ramp"]["band"] for colour in ["red", "green", "blue"]}}
    with pytest.raises(geotiffy.Error, match="contour lines follow one band"):
        raster.picture(100, style=style)


def test_the_ranges_of_a_style_are_found_for_each_raster(hills):
    style = {
        "geotiffy_style": 1,
        "show": {
            "ramp": {"band": {"number": 1, "range": "extremes", "within": "file"}, "colours": "batlow"},
        },
    }
    raster = geotiffy.open(hills)
    band = raster.style(style)["show"]["ramp"]["band"]
    assert (band["low"], band["high"]) == (raster.stats().lowest, raster.stats().highest)


def test_a_style_that_cannot_be_used_is_refused(hills, tmp_path):
    raster = geotiffy.open(hills)
    style = raster.style()
    style["show"]["ramp"]["band"]["number"] = 4
    for wrong, error, message in [
        (style, geotiffy.Error, r"cannot use the style for .*hills\.tif: "),
        ({}, geotiffy.Error, "cannot use the style: it is not a style made by Geotiffy"),
        ({"geotiffy_style": 1, "show": "nothing"}, geotiffy.Error, "cannot use the style: it is damaged"),
        ({"geotiffy_style": float("nan")}, ValueError, "JSON"),
        ({"geotiffy_style": raster}, TypeError, "a style has no Raster"),
        (5, TypeError, "a file or a dictionary, and not int"),
    ]:
        for use in [
            lambda wrong=wrong: raster.picture(style=wrong),
            lambda wrong=wrong: raster.colours(tmp_path / "no.tif", wrong),
            lambda wrong=wrong: raster.style(wrong),
        ]:
            with pytest.raises(error, match=message):
                use()
    assert names(tmp_path) == ["hills.tif"]


def test_a_basemap_is_drawn_under_a_raster(tiles, island, tmp_path):
    raster = geotiffy.open(island)
    alone = raster.picture((256, 256), area=tile_area(10, 520, 368))
    assert not alone[:128].any() and not alone[:, 128:].any() and (alone[128:, :128, 3] == 255).all()
    assert tiles.asked == []
    expected = np.where(alone[..., 3:] == 255, alone, np.array(tile_colour(10, 520, 368), "uint8"))
    basemap = service(tiles, credit="© me")
    shown = raster.picture((256, 256), area=tile_area(10, 520, 368), basemap=basemap)
    assert np.array_equal(shown, expected)
    # With those that touch its edges.
    asked = sorted(tiles.asked)
    assert asked == ["/10/520/368.png", "/10/520/369.png", "/10/521/368.png", "/10/521/369.png"]
    raster.save_picture(tmp_path / "map.png", (256, 256), tile_area(10, 520, 368), basemap=basemap)
    saved = geotiffy.open(tmp_path / "map.png")
    assert np.array_equal(np.moveaxis(saved.read(None, raw=True), 0, -1), expected)
    assert "© me".encode() in (tmp_path / "map.png").read_bytes()
    # It was kept on the disk.
    assert sorted(tiles.asked) == asked

    # The size is that without a basemap, and the address alone is enough.
    assert raster.picture(100, basemap=tiles.url).shape == raster.picture(100).shape
    for size, area in [(5000, None), (90, (0, 0, 20, 10))]:
        assert raster.picture(size, area, basemap=basemap).shape == raster.picture(size, area).shape
    # Also under edits, and on another map.
    with raster.edit() as edit:
        edit.set(None, everywhere=True)
        view = edit.view().picture((256, 256), area=tile_area(10, 520, 368), basemap=basemap)
        assert (view == tile_colour(10, 520, 368)).all()
        edit.close()
    turned = raster.picture((50, 50), area=(2.82, 45.0, 2.83, 45.01), crs=4326, basemap=basemap)
    assert (turned[..., 3] == 255).all()
    level = int(turned[25, 25, 0]) // 10
    assert level > 10 and turned[25, 25, 1] == int((2.82505 + 180) / 360 * 2**level) % 256


def test_a_picture_without_all_its_tiles_is_told(tiles, island, hills, tmp_path):
    raster = geotiffy.open(island)
    tiles.status = 500
    basemap = service(tiles)
    with pytest.warns(geotiffy.IncompletePicture, match="4 of the 4 tiles of Mine are missing") as told:
        raster.picture((256, 256), area=tile_area(10, 520, 368), basemap=basemap)
        raster.save_picture(tmp_path / "map.png", (256, 256), tile_area(10, 520, 368), basemap=basemap)
        project = geotiffy.Project([geotiffy.Layer(basemap=basemap)], crs=3857, view=tile_area(10, 520, 368))
        project.picture((256, 256))
        project.save_picture(tmp_path / "project.png", (256, 256))
    assert len(told) == 4 and all(it.filename == __file__ for it in told)
    geotiffy.write(tmp_path / "nowhere.tif", np.zeros((5, 5)))
    with pytest.raises(geotiffy.Error, match="it has no coordinate system"):
        geotiffy.open(tmp_path / "nowhere.tif").picture(basemap=basemap)


def test_waiting_for_tiles_ends_with_an_interruption(tiles, island):
    """As Ctrl+C does. A server that does not answer must not hold a script."""
    tiles.delay = 3
    raster = geotiffy.open(island)
    layers, area = [geotiffy.Layer(basemap=service(tiles))], tile_area(12, 2000, 1300)
    for draw in [
        lambda: raster.picture((256, 256), area=area, basemap=service(tiles)),
        geotiffy.Project(layers, crs=3857, view=area).picture,
    ]:
        timer = threading.Timer(0.5, signal.raise_signal, [signal.SIGINT])
        start = time.monotonic()
        with pytest.raises(KeyboardInterrupt):
            timer.start()
            draw()
        assert time.monotonic() - start < 2
    assert raster.read().shape == (128, 128)


def test_a_basemap_says_what_it_is(tiles):
    known = {basemap.key: basemap for basemap in geotiffy.basemaps()}
    assert known.keys() == {"openstreetmap", "sentinel-2-cloudless"}
    assert "OpenStreetMap" in known["openstreetmap"].credit and known["openstreetmap"].link.startswith("https://")
    assert "non-commercial" in known["sentinel-2-cloudless"].terms
    basemap = geotiffy.Basemap(" Mine ", tiles.url + "?key=secret", 12, " me ")
    assert (basemap.name, basemap.finest_level, basemap.credit, basemap.key) == ("Mine", 12, "me", None)
    assert "secret" not in repr(basemap) and basemap.url.endswith("?key=secret")
    assert pickle.loads(pickle.dumps(basemap)) == basemap
    for arguments, error, message in [
        (("", tiles.url), geotiffy.Error, "needs a name"),
        (("a", "https://example.com/tiles"), geotiffy.Error, "needs {z}, {x} and {y}"),
        (("a", "file:///{z}/{x}/{y}.png"), geotiffy.Error, "starts with https://"),
        (("a", tiles.url, 23), ValueError, "from 0 to 22"),
        (("a", tiles.url, -1), ValueError, "from 0 to 22"),
    ]:
        with pytest.raises(error, match=message):
            geotiffy.Basemap(*arguments)


def test_a_word_that_names_no_basemap_is_refused(hills):
    with pytest.raises(ValueError, match="choose openstreetmap or sentinel-2-cloudless"):
        geotiffy.open(hills).picture(basemap="openstreetmaps")
    with pytest.raises(TypeError, match="and not int"):
        geotiffy.Layer(basemap=5)


def test_a_project_shows_its_layers_over_each_other(tiles, island, tmp_path):
    area = tile_area(10, 520, 368)
    below = np.full((1, 4, 4), 100, "uint8")
    geotiffy.write(tmp_path / "grey.tif", below, crs=3857, bounds=area)
    grey = geotiffy.Layer(tmp_path / "grey.tif", style={"geotiffy_style": 1, "show": as_stored()})
    project = geotiffy.Project([geotiffy.Layer(geotiffy.open(island)), grey])
    assert [layer.name for layer in project.layers] == ["island", "grey"]
    picture = project.picture((256, 256))
    alone = geotiffy.open(island).picture((256, 256), area=area)
    assert np.array_equal(picture, np.where(alone[..., 3:] == 255, alone, np.uint8([100, 100, 100, 255])))

    project.layers[0].opacity = 0.5
    assert set(np.unique(project.picture((256, 256))[128:, :128, 0])) <= {50, 177, 178}
    project.layers[0].visible = False
    assert (project.picture((256, 256)) == [100, 100, 100, 255]).all()
    project.layers.reverse()
    project.layers[1].visible, project.layers[1].opacity = True, 1
    assert (project.picture((256, 256)) == [100, 100, 100, 255]).all()
    project.layers.pop(0)
    project.layers.append(geotiffy.Layer(basemap=service(tiles)))
    project.view = area
    expected = np.where(alone[..., 3:] == 255, alone, np.uint8(tile_colour(10, 520, 368)))
    assert np.array_equal(project.picture((256, 256)), expected)
    project.save_picture(tmp_path / "map.png", (256, 256))
    assert np.array_equal(geotiffy.open(tmp_path / "map.png").picture((256, 256)), expected)
    with pytest.raises(geotiffy.Error, match="exists already"):
        project.save_picture(tmp_path / "map.png")
    project.save_picture(tmp_path / "map.png", 60, overwrite=True)
    assert geotiffy.open(tmp_path / "map.png").width == 60
    # The longer side, and no finer than the finest layer: the view is twice as wide as the island, with its 128 pixels.
    assert project.picture(100).shape == (100, 100, 4) and project.picture(9000).shape == (256, 256, 4)

    project.crs, project.view = "EPSG:4326", None
    assert project.crs.epsg == 4326 and project.view is None
    assert project.picture(200).shape != geotiffy.open(island).picture(200).shape


def as_stored():
    band = {"number": 1, "range": "as_stored", "within": "file"}
    return {"bands": {"red": band, "green": band, "blue": band}}


def test_a_project_is_saved_and_opened_again(tiles, hills, island, tmp_path, monkeypatch):
    style = geotiffy.open(hills).style()
    style["show"]["ramp"]["colours"] = "viridis"
    monkeypatch.chdir(tmp_path)
    layers = [
        geotiffy.Layer("hills.tif", name="Hügel", visible=False, opacity=0.25, style=style),
        geotiffy.Layer("island.tif"),
        geotiffy.Layer(basemap="openstreetmap"),
        geotiffy.Layer(basemap=geotiffy.Basemap("Mine", tiles.url + "?key=secret", 12, "me"), visible=False),
    ]
    project = geotiffy.Project(layers, crs=3857, view=tile_area(10, 520, 368))
    project.save("site.geotiffy")
    with pytest.raises(geotiffy.Error, match="exists already"):
        project.save("site.geotiffy")
    project.save("site.geotiffy", overwrite=True)
    text = (tmp_path / "site.geotiffy").read_text("utf-8")
    assert "secret" not in text
    assert [layer.get("file") for layer in json.loads(text)["layers"]] == ["hills.tif", "island.tif", None, None]

    # From another folder too.
    expected = geotiffy.Project([layers[1]]).picture(50)
    monkeypatch.chdir(tmp_path.parent)
    assert np.array_equal(geotiffy.Project([layers[1]]).picture(50), expected)
    opened = geotiffy.open_project(tmp_path / "site.geotiffy")
    assert opened.crs.epsg == 3857 and opened.view == pytest.approx(project.view)
    found = [(layer.name, layer.visible, layer.opacity, layer.file) for layer in opened.layers]
    assert found == [
        ("Hügel", False, 0.25, str(hills)),
        ("island", True, 1, str(island)),
        ("OpenStreetMap", True, 1, None),
        ("Mine", False, 1, None),
    ]
    assert opened.layers[0].style == style and opened.layers[1].style == geotiffy.open(island).style()
    assert opened.layers[2].basemap == geotiffy.basemaps()[0]
    mine = opened.layers[3].basemap
    assert (mine.url, mine.finest_level, mine.credit, mine.is_from_project) == (tiles.url, 12, "me", True)
    opened.layers.pop(2)
    again = tmp_path / "again.geotiffy"
    opened.save(again)
    assert geotiffy.open_project(again).layers[2].basemap == mine
    # Files that are gone are missed when they are drawn.
    os.remove(island)
    with pytest.raises(geotiffy.Error, match=r"cannot draw .*island\.tif"):
        geotiffy.open_project(again).picture()


def test_a_project_keeps_what_the_heights_of_a_layer_count_from(hills, tmp_path):
    layer = geotiffy.Layer(hills, heights_from="EGM2008")
    assert repr(layer).endswith("heights_from='EGM2008')")
    path = tmp_path / "site.geotiffy"
    geotiffy.Project([layer]).save(path)
    opened = geotiffy.open_project(path)
    assert opened.layers[0].heights_from == "EGM2008"
    # Saved again, it still says so.
    opened.save(path, overwrite=True)
    assert json.loads(path.read_text("utf-8"))["layers"][0]["heights_from"] == "EGM2008"
    layer.heights_from = "the moon"
    with pytest.raises(ValueError, match='or the file of a model, and not from "the moon"'):
        geotiffy.Project([layer]).save(path, overwrite=True)


def test_a_layer_is_drawn_only_at_its_scales_which_the_project_keeps(hills, tmp_path):
    # The hills are 3000 m wide: on 300 pixels, of a window's points, the map is at about 1:37800; on 150, at 1:75600.
    layer = geotiffy.Layer(hills, scales=(None, 50000))
    assert layer.scales == (None, 50000) and repr(layer).endswith("scales=(None, 50000))")
    project = geotiffy.Project([layer])
    assert project.picture(300)[..., 3].any() and not project.picture(150)[..., 3].any()
    layer.scales = [50000, None]
    assert not project.picture(300)[..., 3].any() and project.picture(150)[..., 3].any()
    path = tmp_path / "site.geotiffy"
    project.save(path)
    assert json.loads(path.read_text("utf-8"))["geotiffy_project"] == 7
    assert geotiffy.open_project(path).layers[0].scales == (50000, None)
    # Only a project with scales needs a program that knows them.
    layer.scales = (None, None)
    project.save(path, overwrite=True)
    assert json.loads(path.read_text("utf-8"))["geotiffy_project"] < 7
    assert "scales" not in repr(geotiffy.open_project(path).layers[0])

    for scales, error, message in [
        ((0, None), geotiffy.Error, "not a number above 0"),
        ((None, float("nan")), geotiffy.Error, "not a number above 0"),
        ((5000, 1000), geotiffy.Error, "closest scale that is farther than its farthest"),
        ("1:1000", TypeError, "the closest and the farthest"),
        ((1000,), TypeError, "the closest and the farthest"),
    ]:
        layer.scales = scales
        with pytest.raises(error, match=message):
            project.picture()


def test_groups_hide_what_is_inside_them_and_the_project_keeps_them_inside_each_other(hills, island, tmp_path):
    lower, upper = geotiffy.Layer(hills, name="lower"), geotiffy.Layer(island, name="upper")
    inner = geotiffy.Group("Inner", [upper], folded=True)
    empty = geotiffy.Group("Empty")
    outer = geotiffy.Group("Outer", [inner, empty])
    project = geotiffy.Project([outer, lower])
    assert project.layers == [upper, lower] and project.groups == [outer]
    shown = project.picture(200)
    alone = geotiffy.Project([geotiffy.Layer(hills)]).picture(200)
    assert not np.array_equal(shown, alone)
    inner.visible = False
    assert np.array_equal(project.picture(200), alone)
    path = tmp_path / "site.geotiffy"
    project.save(path)
    document = json.loads(path.read_text("utf-8"))
    assert document["geotiffy_project"] == 7
    saved = document["layers"][0]["group"]
    assert (saved["name"], saved["layers"][0]["group"]["name"], saved["layers"][1]["group"]["name"]) == (
        "Outer",
        "Inner",
        "Empty",
    )
    assert saved["layers"][0]["group"]["open"] is False
    opened = geotiffy.open_project(path)
    assert [layer.name for layer in opened.layers] == ["upper", "lower"]
    (outer_again,) = opened.groups
    inner_again, empty_again = outer_again.layers
    assert (inner_again.name, inner_again.visible, inner_again.folded, empty_again.layers) == ("Inner", False, True, [])
    assert inner_again.layers == [opened.layers[0]]
    assert np.array_equal(opened.picture(200), alone)

    for groups, error, message in [
        ([geotiffy.Group("Twice", [upper]), geotiffy.Group("Again", [upper])], ValueError, "is in two groups"),
        ([geotiffy.Group("Gone", [geotiffy.Layer(hills)])], ValueError, "not in the layers of the project"),
        ([geotiffy.Group("Wrong", ["upper"])], TypeError, "groups hold layers and other groups"),
    ]:
        project.groups = groups
        with pytest.raises(error, match=message):
            project.picture()
    project.groups = [outer]
    outer.layers.append(outer)
    with pytest.raises(ValueError, match="twice, or inside itself"):
        project.save(path, overwrite=True)
    outer.layers.pop()
    # Apart in the list of layers.
    third = geotiffy.Layer(hills, name="third")
    project.layers = [upper, lower, third]
    project.groups = [geotiffy.Group("Apart", [upper, third])]
    with pytest.raises(ValueError, match="do not follow each other"):
        project.picture()


def test_a_map_theme_shows_layers_and_groups_as_it_keeps_them_and_the_project_keeps_it(hills, island, tmp_path):
    lower, upper = geotiffy.Layer(hills, name="lower"), geotiffy.Layer(island, name="upper")
    group = geotiffy.Group("Island", [upper])
    project = geotiffy.Project([group, lower])
    project.themes["All"] = project.theme()
    alone = geotiffy.Project([geotiffy.Layer(hills)]).picture(200)
    both = project.picture(200)
    group.visible = False
    project.themes["Hills"] = project.theme()
    assert repr(project.themes["Hills"]) == "<geotiffy.Theme: 2 of 2 layers shown>"
    group.visible = True
    assert np.array_equal(project.picture(200, theme="Hills"), alone)
    assert group.visible, "drawing a theme changes nothing"
    lower.opacity = 0.5
    assert np.array_equal(project.picture(200, theme="All"), both)
    # A layer that the theme does not name is hidden by it; one that is gone is left out.
    added = geotiffy.Layer(island, name="added")
    project.layers.insert(0, added)
    assert np.array_equal(project.picture(200, theme="All"), both)
    project.layers.remove(added)
    with pytest.raises(geotiffy.Error, match="no map theme called Sky: it has All, Hills"):
        project.picture(theme="Sky")
    ramp = {
        "geotiffy_style": 1,
        "show": {"ramp": {"band": {"number": 1, "range": "extremes", "within": "file"}, "colours": "viridis"}},
    }
    project.themes["Ramp"] = geotiffy.Theme({lower: geotiffy.ThemeLayer(style=ramp)})
    styled = geotiffy.Project([geotiffy.Layer(hills, style=ramp)]).picture(200)
    assert np.array_equal(project.picture(200, theme="Ramp"), styled)

    path = tmp_path / "site.geotiffy"
    project.save(path)
    document = json.loads(path.read_text("utf-8"))
    assert [theme["name"] for theme in document["themes"]] == ["All", "Hills", "Ramp"]
    assert document["themes"][1]["groups"] == [{"group": 1, "shown": False}]
    opened = geotiffy.open_project(path)
    assert list(opened.themes) == ["All", "Hills", "Ramp"]
    hills_theme = opened.themes["Hills"]
    assert hills_theme.groups == {opened.groups[0]: False}
    assert hills_theme.layers[opened.layers[1]] == geotiffy.ThemeLayer(True, 1.0, None)
    assert np.array_equal(opened.picture(200, theme="Hills"), alone)
    assert np.array_equal(opened.picture(200, theme="Ramp"), styled)
    opened.save_picture(tmp_path / "ramp.png", 200, theme="Ramp")
    assert (tmp_path / "ramp.png").exists()

    for theme, error, message in [
        ("Ground", TypeError, "a project keeps map themes"),
        (geotiffy.Theme({lower: 0.5}), TypeError, "as a ThemeLayer"),
        (geotiffy.Theme({lower: geotiffy.ThemeLayer(opacity=2)}), ValueError, "an opacity goes from 0 to 1"),
        (
            geotiffy.Theme({lower: geotiffy.ThemeLayer(style=geotiffy.VectorStyle("#ff0000"))}),
            geotiffy.Error,
            "does not suit it",
        ),
    ]:
        project.themes["Wrong"] = theme
        with pytest.raises(error, match=message):
            project.save(path, overwrite=True)


def test_a_project_keeps_the_3d_view_of_the_window_with_the_layer_of_its_heights(hills, island, tmp_path):
    file = tmp_path / "site.geotiffy"
    geotiffy.Project([geotiffy.Layer(island), geotiffy.Layer(hills)]).save(file)
    # As the window saves it: the heights of hills.tif, below.
    document = json.loads(file.read_text("utf-8"))
    document["geotiffy_project"] = 5
    scene = {
        "layer": 2,
        "target": [500.0, 600.0],
        "height": 12.5,
        "heading": 45.0,
        "tilt": 30.0,
        "distance": 800.0,
        "exaggeration": 2.5,
        "light": False,
    }
    document["scene"] = scene
    file.write_text(json.dumps(document), "utf-8")

    opened = geotiffy.open_project(file)
    opened.layers.insert(0, geotiffy.Layer(basemap="openstreetmap"))
    opened.layers.reverse()
    again = tmp_path / "again.geotiffy"
    opened.save(again)
    kept = json.loads(again.read_text("utf-8"))
    assert kept["geotiffy_project"] == 5
    assert [layer.get("file") for layer in kept["layers"]] == ["hills.tif", "island.tif", None]
    # Its angles become radians and degrees again on the way.
    assert kept["scene"].pop("target") == scene.pop("target")
    assert kept["scene"] == pytest.approx({**scene, "layer": 1})
    # Without the layer of its heights, it is left out.
    opened.layers.pop(0)
    opened.save(again, overwrite=True)
    kept = json.loads(again.read_text("utf-8"))
    assert "scene" not in kept and kept["geotiffy_project"] == 2


def test_a_project_keeps_its_file_of_findings(hills, tmp_path):
    file = tmp_path / "site.geotiffy"
    geotiffy.Project([geotiffy.Layer(hills)]).save(file)
    assert "findings" not in json.loads(file.read_text("utf-8"))
    assert geotiffy.open_project(file).findings is None
    findings = tmp_path / "found" / "site.gpkg"
    project = geotiffy.Project([geotiffy.Layer(hills)], findings=findings)
    project.save(file, overwrite=True)
    document = json.loads(file.read_text("utf-8"))
    # Named from the folder of the project, so that both move together. Programs before it read 12 at most.
    assert (document["findings"], document["geotiffy_project"]) == ("found/site.gpkg", 13)
    assert os.path.normpath(geotiffy.open_project(file).findings) == str(findings)


def test_a_project_keeps_the_ground_that_was_said_in_the_window(hills, island, tmp_path):
    file = tmp_path / "site.geotiffy"
    geotiffy.Project([geotiffy.Layer(island), geotiffy.Layer(hills)]).save(file)
    document = json.loads(file.read_text("utf-8"))
    # As the window saves it: hills.tif, below, is the ground.
    document.update(geotiffy_project=12, ground=2)
    file.write_text(json.dumps(document), "utf-8")
    opened = geotiffy.open_project(file)
    opened.layers.reverse()
    again = tmp_path / "again.geotiffy"
    opened.save(again)
    assert json.loads(again.read_text("utf-8"))["ground"] == 1
    # Without that layer, there is none.
    opened.layers.pop(0)
    opened.save(again, overwrite=True)
    kept = json.loads(again.read_text("utf-8"))
    assert "ground" not in kept and kept["geotiffy_project"] == 1


def test_a_project_keeps_the_two_views_of_the_window_with_what_they_still_can_show(hills, island, tmp_path):
    file = tmp_path / "site.geotiffy"
    project = geotiffy.Project([geotiffy.Layer(island), geotiffy.Layer(hills)])
    project.themes["All"] = project.theme()
    project.themes["Hills"] = project.theme()
    project.save(file)
    # As the window saves them: a second view below, in 3D over hills.tif with its own theme.
    document = json.loads(file.read_text("utf-8"))
    other = {
        "view": {"west": 400.0, "south": 500.0, "east": 700.0, "north": 800.0},
        "scene": {
            "layer": 2,
            "target": [500.0, 600.0],
            "height": 12.5,
            "heading": 45.0,
            "tilt": 30.0,
            "distance": 800.0,
            "exaggeration": 2.5,
            "light": False,
        },
        "theme": "Hills",
    }
    document["theme"] = "All"
    document["views"] = {"split": "below", "share": 0.25, "follows": True, "other": other}
    file.write_text(json.dumps(document), "utf-8")

    opened = geotiffy.open_project(file)
    opened.layers.reverse()
    again = tmp_path / "again.geotiffy"
    opened.save(again)
    kept = json.loads(again.read_text("utf-8"))
    assert kept["geotiffy_project"] == 7
    assert kept["theme"] == "All"
    kept_other = kept["views"].pop("other")
    assert kept["views"] == {"split": "below", "share": 0.25, "follows": True}
    assert kept_other["view"] == other["view"]
    assert (kept_other["scene"]["layer"], kept_other["theme"]) == (1, "Hills")
    # Without its theme, the view shows the map as it is; without the layer of its heights, it is flat.
    del opened.themes["Hills"]
    opened.layers.pop(0)
    opened.save(again, overwrite=True)
    kept = json.loads(again.read_text("utf-8"))
    assert kept["theme"] == "All"
    assert kept["views"]["other"] == {"view": other["view"]}


def test_a_project_keeps_its_bookmarks_and_draws_the_place_of_one_seen_from_above(hills, tmp_path):
    file = tmp_path / "site.geotiffy"
    place = (500500, 4982200, 501500, 4982700)
    project = geotiffy.Project([geotiffy.Layer(hills)])
    project.bookmarks["Site"] = geotiffy.Bookmark(place)
    project.bookmarks["Degrees"] = geotiffy.Bookmark((3.0, 44.99, 3.01, 45.0), crs=4326)
    seen = geotiffy.Project([geotiffy.Layer(hills)], view=place).picture(200)
    assert np.array_equal(project.picture(200, bookmark="Site"), seen)
    project.save_picture(tmp_path / "site.png", 200, bookmark="Site")
    assert (tmp_path / "site.png").exists()
    with pytest.raises(geotiffy.Error, match="the project has no bookmark called Nowhere: it has Site, Degrees"):
        project.picture(bookmark="Nowhere")
    project.save(file)

    # As the window keeps one in 3D: with its camera, which Python keeps as it is.
    document = json.loads(file.read_text("utf-8"))
    assert document["geotiffy_project"] == 7
    camera = {"target": [501000.0, 4982500.0], "height": 12.5, "heading": 45.0, "tilt": 30.0, "distance": 800.0}
    document["bookmarks"][0]["camera"] = camera
    file.write_text(json.dumps(document), "utf-8")
    opened = geotiffy.open_project(file)
    assert list(opened.bookmarks) == ["Site", "Degrees"]
    assert opened.bookmarks["Site"].view == place
    assert opened.bookmarks["Site"].crs is None
    assert opened.bookmarks["Degrees"].crs.epsg == 4326
    again = tmp_path / "again.geotiffy"
    opened.save(again)
    kept = json.loads(again.read_text("utf-8"))
    # Turned into radians and back.
    kept_camera = kept["bookmarks"][0]["camera"]
    assert kept_camera["target"] == camera["target"]
    assert {key: kept_camera[key] for key in camera if key != "target"} == pytest.approx(
        {key: value for key, value in camera.items() if key != "target"}, rel=1e-12
    )
    # A new place leaves the camera out.
    opened.bookmarks["Site"].view = (500600, 4982200, 501500, 4982700)
    opened.save(again, overwrite=True)
    assert "camera" not in json.loads(again.read_text("utf-8"))["bookmarks"][0]
    opened.bookmarks["Bad"] = place  # type: ignore[assignment]
    with pytest.raises(TypeError, match="a project keeps bookmarks, and not tuple"):
        opened.save(again, overwrite=True)


def test_a_view_kept_in_3d_and_a_bookmark_kept_in_3d_are_drawn_with_their_cameras(hills, tmp_path):
    file = tmp_path / "in-3d.geotiffy"
    geotiffy.Project([geotiffy.Layer(hills)]).save(file)
    # As the window keeps them.
    document = json.loads(file.read_text("utf-8"))

    def camera(heading):
        # Standing on the ground, as the window keeps it: (3 x 150 + 7 x 100) / 4 high there.
        return {"target": [501500.0, 4982500.0], "height": 287.5, "heading": heading, "tilt": 60.0, "distance": 4000.0}

    document["geotiffy_project"] = 7
    document["scene"] = {**camera(0.0), "layer": 1, "exaggeration": 1.0, "light": True}
    place = {"west": 501000.0, "south": 4982200.0, "east": 502000.0, "north": 4982800.0}
    document["bookmarks"] = [{"name": "East", "view": place, "camera": camera(90.0)}]
    file.write_text(json.dumps(document), "utf-8")
    project = geotiffy.open_project(file)
    # Three wide for two high, around the ground see-through.
    seen = project.picture(300, view=1)
    assert seen.shape == (200, 300, 4)
    assert seen[100, 150, 3] == 255
    assert list(seen[2, 2]) == [0, 0, 0, 0]
    assert project.picture(300).shape == (100, 300, 4), "from above without the view"
    east = project.picture(300, bookmark="East")
    assert east.shape == (200, 300, 4) and list(east[2, 2]) == [0, 0, 0, 0]
    assert not np.array_equal(east, seen)
    project.save_picture(tmp_path / "east.png", (240, 120), bookmark="East")
    header = (tmp_path / "east.png").read_bytes()[16:24]
    assert (int.from_bytes(header[:4], "big"), int.from_bytes(header[4:], "big")) == (240, 120), (
        "as wide and high as asked"
    )
    with pytest.raises(geotiffy.Error, match="the project has one view, and no view 2"):
        project.picture(view=2)
    project.decorations = geotiffy.Decorations(title="Hills")
    with pytest.warns(geotiffy.IncompletePicture, match="decorations are drawn on maps seen from above, and not in 3D"):
        project.picture(300, view=1)


def test_a_project_draws_its_decorations_over_the_map_and_keeps_them(hills, tmp_path):
    file = tmp_path / "decorated.geotiffy"
    plain = geotiffy.Project([geotiffy.Layer(hills)]).picture(400)
    decorations = geotiffy.Decorations(
        scale_bar=geotiffy.ScaleBar("imperial"),
        north_arrow=geotiffy.NorthArrow("grid", place="top-left"),
        grid=geotiffy.MapGrid(epsg=4326, degrees="minutes"),
        title="Hills",
        note=geotiffy.Caption("Survey of 2026", place="bottom-right"),
    )
    project = geotiffy.Project([geotiffy.Layer(hills)], decorations=decorations)
    drawn = project.picture(400)
    assert drawn.shape == plain.shape
    assert not np.array_equal(drawn, plain)
    project.save(file)
    document = json.loads(file.read_text("utf-8"))
    assert document["geotiffy_project"] == 8
    assert document["decorations"] == {
        "scale_bar": {"units": "imperial", "place": "bottom-left"},
        "north_arrow": {"north": "grid", "place": "top-left"},
        "grid": {"epsg": 4326, "crosses": False, "degrees": "minutes", "coordinates": True},
        "title": {"text": "Hills", "place": "top"},
        "note": {"text": "Survey of 2026", "place": "bottom-right"},
    }
    opened = geotiffy.open_project(file)
    decorations.title = geotiffy.Caption("Hills", "top")
    assert opened.decorations == decorations
    assert np.array_equal(opened.picture(400), drawn)

    opened.decorations.grid = geotiffy.MapGrid(spacing=0.001)
    with pytest.warns(geotiffy.IncompletePicture, match="the grid is drawn every"):
        opened.picture(400)
    opened.decorations = geotiffy.Decorations()
    assert np.array_equal(opened.picture(400), plain)
    opened.save(file, overwrite=True)
    assert "decorations" not in json.loads(file.read_text("utf-8"))

    with pytest.raises(
        ValueError, match="the units of a scale bar are metric, imperial or nautical, and not 'furlongs'"
    ):
        geotiffy.ScaleBar("furlongs")  # type: ignore[arg-type]
    with pytest.raises(ValueError, match="a place is top-left, top, top-right, bottom-left, bottom or bottom-right"):
        geotiffy.Caption("Hills", place="middle")  # type: ignore[arg-type]
    with pytest.raises(ValueError, match="the spacing of a grid is a number above 0, and not 0"):
        geotiffy.MapGrid(spacing=0)
    with pytest.raises(ValueError, match="a title or a note is at most 500 characters, and not 501"):
        geotiffy.Caption("x" * 501)
    opened.decorations.title = 3  # type: ignore[assignment]
    with pytest.raises(TypeError, match=r"the title is a geotiffy\.Caption or a str, and not int"):
        opened.save(file, overwrite=True)
    opened.decorations = None  # type: ignore[assignment]
    with pytest.raises(
        TypeError, match=r"a project keeps its decorations in a geotiffy\.Decorations, and not in NoneType"
    ):
        opened.picture()
    # A grid in a system that is none.
    opened.decorations = geotiffy.Decorations(grid=geotiffy.MapGrid(epsg=1))
    with pytest.warns(geotiffy.IncompletePicture, match="there is no grid: there is no coordinate system EPSG:1"):
        opened.picture(400)


def test_a_project_alone_never_connects_to_the_addresses_it_names(tiles, island, tmp_path):
    path = tmp_path / "site.geotiffy"
    mine = geotiffy.Basemap("Mine", tiles.url + "?key=secret")
    layers = [geotiffy.Layer(island), geotiffy.Layer(basemap=mine)]
    geotiffy.Project(layers, view=tile_area(10, 520, 368)).save(path)
    opened = geotiffy.open_project(path)
    named = opened.layers[1].basemap
    for draw in [opened.picture, lambda: opened.save_picture(tmp_path / "map.png")]:
        with pytest.warns(geotiffy.IncompletePicture, match="the basemap Mine is left out"):
            draw()
    with pytest.raises(geotiffy.Error, match="only a project names the basemap Mine"):
        geotiffy.open(island).picture(basemap=named)
    assert tiles.asked == []
    # The script can allow it.
    opened.layers[1] = geotiffy.Layer(basemap=mine)
    opened.picture((256, 256))
    assert "/10/520/368.png?key=secret" in tiles.asked


@pytest.mark.skipif(sys.platform != "win32", reason="only Windows reaches other computers by the name of a file")
def test_files_on_other_computers_have_to_be_allowed(hills, tmp_path):
    path = tmp_path / "site.geotiffy"
    geotiffy.Project([geotiffy.Layer(r"\\127.0.0.1\none\hills.tif", style=geotiffy.open(hills).style())]).save(path)
    with pytest.raises(geotiffy.Error, match=r"other computers: 127\.0\.0\.1\. If you trust it"):
        geotiffy.open_project(path)
    [layer] = geotiffy.open_project(path, other_computers=True).layers
    assert layer.file == r"\\127.0.0.1\none\hills.tif"


def test_mistakes_in_a_project_are_refused(tiles, hills, tmp_path):
    with pytest.raises(ValueError, match="a file, a basemap or a live layer"):
        geotiffy.Layer()
    with pytest.raises(ValueError, match="a file, a basemap or a live layer"):
        geotiffy.Layer(hills, basemap="openstreetmap")
    with pytest.raises(ValueError, match="a basemap has none"):
        geotiffy.Layer(basemap="openstreetmap", style={})
    with geotiffy.open(hills).edit() as edit, pytest.raises(geotiffy.Error, match="save them first"):
        geotiffy.Layer(edit.view())
    layer = geotiffy.Layer(hills)
    for project, error, message in [
        (geotiffy.Project(), geotiffy.Error, "shows nothing to draw"),
        (geotiffy.Project([geotiffy.Layer(hills, visible=False)]), geotiffy.Error, "shows nothing to draw"),
        (geotiffy.Project([geotiffy.Layer(hills, opacity=1.5)]), ValueError, "from 0 to 1"),
        (geotiffy.Project([geotiffy.Layer(hills, opacity=float("nan"))]), ValueError, "from 0 to 1"),
        (geotiffy.Project([str(hills)]), TypeError, "make one with geotiffy.Layer"),
        (geotiffy.Project([geotiffy.Layer(basemap=service(tiles))]), geotiffy.Error, "no coordinate system"),
    ]:
        with pytest.raises(error, match=message):
            project.picture()
    path = tmp_path / "site.geotiffy"
    with pytest.raises(geotiffy.Error, match="more than 1000 layers"):
        geotiffy.Project([geotiffy.Layer(hills, style=geotiffy.open(hills).style())] * 1001).save(path)
    with pytest.raises(geotiffy.Error, match="layer 2 has too long a name"):
        geotiffy.Project([layer, geotiffy.Layer(hills, name="x" * 1001)]).save(path)
    with pytest.raises(geotiffy.Error, match="its view has no end"):
        geotiffy.Project([layer], view=(0, 0, float("inf"), 1)).save(path)
    with pytest.raises(geotiffy.Error, match="cannot open the project"):
        geotiffy.open_project(path)
    with pytest.raises(geotiffy.Error, match=r"cannot open the project .* damaged"):
        geotiffy.open_project(hills)
    # A picture never takes the place of a file that it shows.
    with pytest.raises(geotiffy.Error, match=r"must end in \.png"):
        geotiffy.open(hills).save_picture(hills, overwrite=True)
    style, hills = tmp_path / "style.png", shutil.copy(hills, tmp_path / "hills.png")
    style.write_text(json.dumps(geotiffy.open(hills).style()))
    project = geotiffy.Project([geotiffy.Layer(hills, style=style)])
    for source in [hills, style]:
        with pytest.raises(geotiffy.Error, match="the file being read"):
            project.save_picture(source, overwrite=True)
        with pytest.raises(geotiffy.Error, match="the file being read"):
            geotiffy.open(hills).save_picture(source, style=style, overwrite=True)
    assert names(tmp_path) == ["hills.png", "hills.tif", "style.png"]


def test_live_layers_of_a_project_are_drawn_saved_and_opened_again(hills, tmp_path):
    ground = geotiffy.Layer(hills, visible=False)
    slope = geotiffy.Layer(terrain="slope", of=ground, visible=False)
    difference = geotiffy.Layer(formula='"hills@1" - slope', of={"hills": ground, "slope": slope})
    shade = geotiffy.Layer(
        terrain="hillshade", of=ground, several_sides=True, height=30, visible=False, scales=(1000, 5000)
    )
    # Each lies above what it is worked out from, which a project allows.
    project = geotiffy.Project([difference, shade, slope, ground])
    assert (slope.name, difference.name) == ("Slope of hills", '"hills@1" - slope')
    assert difference.of == [("hills", ground), ("slope", slope)] and difference.file is None

    # As the files that the tools make, at full size.
    raster = geotiffy.open(hills)
    raster.terrain("slope", tmp_path / "slope.tif")
    made = tmp_path / "difference.tif"
    geotiffy.calculate('"hills@1" - slope', {"hills": hills, "slope": tmp_path / "slope.tif"}, made)
    style = geotiffy.open(made).style()
    style["show"]["ramp"]["band"] |= {"range": "typed", "low": 0, "high": 300}
    difference.style = style
    expected = geotiffy.Project([geotiffy.Layer(made, style=style)]).picture(300)
    picture = project.picture(300)
    assert np.array_equal(picture, expected)
    assert len(np.unique(picture.reshape(-1, 4), axis=0)) > 10

    path = tmp_path / "live.geotiffy"
    project.save(path)
    opened = geotiffy.open_project(path)
    [difference, shade, slope, ground] = opened.layers
    assert difference.of == [("hills", ground), ("slope", slope)] and slope.of == [("hills", ground)]
    assert (shade.terrain, shade.name, shade.visible) == ("hillshade", "Hillshade of hills", False)
    assert shade.scales == (1000, 5000) and slope.scales == (None, None)
    assert np.array_equal(opened.picture(300), expected)
    again = tmp_path / "again.geotiffy"
    opened.save(again)
    assert again.read_text("utf-8") == path.read_text("utf-8")


def test_mistakes_in_live_layers_are_refused(hills, tmp_path):
    ground = geotiffy.Layer(hills)
    for wrong, message in [
        (lambda: geotiffy.Layer(hills, formula="A", of=ground), "no file of its own"),
        (lambda: geotiffy.Layer(terrain="slope"), "both need it"),
        (lambda: geotiffy.Layer(hills, of=ground), "both need it"),
        (lambda: geotiffy.Layer(formula="A", terrain="slope", of=ground), "either by a formula or as a terrain"),
        (lambda: geotiffy.Layer(terrain="slope", of=[ground, ground]), "from one layer, and not from 2"),
        (lambda: geotiffy.Layer(terrain="aspect", of=ground, percent=True), 'percent belongs to "slope"'),
        (lambda: geotiffy.Layer(formula="A", of=ground, band=2), "belong to a terrain"),
        (lambda: geotiffy.Layer(formula="B", of={"B": ground}), "single letter"),
        (lambda: geotiffy.Layer(formula="A", of=[]), "at least one layer"),
        (lambda: geotiffy.Layer(formula="A", of=[hills]), "worked out from layers of its project"),
        (lambda: geotiffy.Layer(terrain="slope", of=ground, style=geotiffy.VectorStyle()), "not a VectorStyle"),
    ]:
        with pytest.raises((ValueError, TypeError), match=message):
            wrong()
    path = tmp_path / "live.geotiffy"
    slope = geotiffy.Layer(terrain="slope", of=ground)
    # Another layer of the same file and name is not the one that it is worked out from.
    for layers in ([slope], [slope, geotiffy.Layer(hills)]):
        with pytest.raises(ValueError, match="hills is not one of them"):
            geotiffy.Project(layers).save(path)
    unused = geotiffy.Layer(formula="A * 2", of=[ground, slope])
    with pytest.raises(geotiffy.Error, match="layer 1 is worked out from a layer that its formula does not use"):
        geotiffy.Project([unused, slope, ground]).picture()
    with pytest.raises(geotiffy.Error, match="no file is called nothing"):
        geotiffy.Project([geotiffy.Layer(formula="nothing", of=ground), ground]).save(path)


def test_a_layer_of_a_project_is_shaded_by_the_heights_of_another_also_a_hidden_one(hills, heights, tmp_path):
    ground = geotiffy.Layer(hills, name="ground", visible=False)
    plain = geotiffy.Project([geotiffy.Layer(hills)]).picture(300)
    shaded = geotiffy.Layer(hills, shade=ground)
    assert (shaded.shade, shaded.strength) == (ground, 0.6)
    picture = geotiffy.Project([shaded, ground]).picture(300)
    # Lit and darkened where the heights are, and as they were in the hole, which has none.
    seen = picture[..., 3] == 255
    assert not np.array_equal(picture[seen], plain[seen])
    assert np.array_equal(picture[..., 3], plain[..., 3])
    rows, columns = picture.shape[:2]
    hole = (slice(rows * 25 // 200, rows * 35 // 200), slice(columns * 55 // 300, columns * 85 // 300))
    assert np.array_equal(picture[hole], plain[hole])
    softer = geotiffy.Project([geotiffy.Layer(hills, shade=ground, strength=0.3), ground]).picture(300)
    between = np.abs(softer[seen].astype(int) - plain[seen]).sum()
    assert 0 < between < np.abs(picture[seen].astype(int) - plain[seen]).sum()
    unlit = geotiffy.Project([geotiffy.Layer(hills, shade=ground, strength=0), ground]).picture(300)
    assert np.array_equal(unlit, plain)
    other = geotiffy.Project([geotiffy.Layer(hills, shade=ground, direction=135, height=20), ground]).picture(300)
    assert not np.array_equal(other, picture)

    # A live layer is shaded too, and the light of a shade does not belong to a terrain that has none.
    slope = geotiffy.Layer(terrain="slope", of=ground, shade=ground, several_sides=True, strength=1)
    project = geotiffy.Project([shaded, slope, ground])
    path = tmp_path / "shaded.geotiffy"
    project.save(path)
    kept = json.loads(path.read_text("utf-8"))["layers"]
    assert kept[0]["shade"] == {
        "layer": 3,
        "band": 1,
        "strength": 0.6,
        "light": {"direction": 315.0, "height": 45.0, "exaggeration": 1.0},
    }
    assert kept[1]["shade"]["light"] == {"direction": 315.0, "height": 45.0, "exaggeration": 1.0, "several_sides": True}
    assert "light" not in kept[1]["live"]
    opened = geotiffy.open_project(path)
    [again, sloped, under] = opened.layers
    assert (again.shade, sloped.shade, under.shade, sloped.strength) == (under, under, None, 1.0)
    assert repr(again).endswith("shade='ground')")
    assert np.array_equal(opened.picture(300), project.picture(300))
    resaved = tmp_path / "again.geotiffy"
    opened.save(resaved)
    assert resaved.read_text("utf-8") == path.read_text("utf-8")


def test_mistakes_in_shading_are_refused(hills, tmp_path):
    ground = geotiffy.Layer(hills, name="ground")
    for wrong, error, message in [
        (lambda: geotiffy.Layer(hills, shade=str(hills)), TypeError, "not by"),
        (lambda: geotiffy.Layer(hills, strength=0.5), ValueError, "there is no shade"),
        (lambda: geotiffy.Layer(hills, direction=90), ValueError, "belong to a terrain or a shade"),
        (lambda: geotiffy.Layer(hills, shade=ground, percent=True), ValueError, 'percent belongs to "slope"'),
        (lambda: geotiffy.Layer(hills, shade=ground, several_sides=True, direction=10), ValueError, "no direction"),
    ]:
        with pytest.raises(error, match=message):
            wrong()
    path = tmp_path / "shaded.geotiffy"
    alone = geotiffy.Layer(hills, shade=ground)
    with pytest.raises(ValueError, match="ground is not one"):
        geotiffy.Project([alone]).save(path)
    with pytest.raises(ValueError, match="a strength goes from 0 to 1"):
        geotiffy.Project([geotiffy.Layer(hills, shade=ground, strength=1.5), ground]).picture()
    itself = geotiffy.Layer(hills)
    itself.shade = itself
    basemap = geotiffy.Layer(basemap="openstreetmap")
    points = tmp_path / "points.csv"
    points.write_text("x,y\n500100,4982500\n")
    for project, message in [
        ([itself], "layer 1 is shaded by its own heights"),
        ([geotiffy.Layer(hills, shade=basemap), basemap], "layer 1 is shaded by a layer that is not a raster"),
        ([geotiffy.Layer(points, shade=ground, crs=32631), ground], "layer 1 is shaded, but only a raster can be"),
        ([geotiffy.Layer(hills, shade=ground, band=0), ground], "layer 1 is shaded with a band"),
    ]:
        with pytest.raises(geotiffy.Error, match=message):
            geotiffy.Project(project).save(path)
    assert not path.exists()


def test_map_tiles_are_a_folder_or_one_file_that_lies_where_the_map_is(tiles, hills, tmp_path):
    raster = geotiffy.open(hills)
    told = []
    made = raster.save_tiles(tmp_path / "web", levels=(12, 14), progress=told.append)
    assert set(made.levels) <= {12, 13, 14} and 14 in made.levels
    files = list((tmp_path / "web").glob("*/*/*.png"))
    assert made.count == len(files) == sum(made.levels.values())
    assert made.size == sum(file.stat().st_size for file in files)
    assert told == sorted(told) and told[-1] > 0.9
    about = json.loads((tmp_path / "web" / "tiles.json").read_text())
    assert about["bounds"] == list(made.bounds)
    with geotiffy.open(files[0]) as tile:
        assert (tile.width, tile.height) == (256, 256)

    # The same place in one file, of which the basemap is left out.
    project = geotiffy.Project([geotiffy.Layer(hills), geotiffy.Layer(basemap=service(tiles))])
    path = tmp_path / "web.mbtiles"
    with pytest.warns(geotiffy.IncompletePicture, match="the basemap Mine is left out"):
        made = project.save_tiles(path, levels=14, format="webp", quality=70, tile_size=512)
    assert not tiles.asked
    with geotiffy.open(path) as one:
        assert (one.format, one.bands[0].block_size) == ("MBTiles", (512, 512))
        place = [one.bounds.west, one.bounds.south, one.bounds.east, one.bounds.north]
        area = raster.crs and geotiffy.open(hills).picture(200, area=tuple(place), crs=3857)
        same = one.picture(200, area=tuple(place), crs=3857)
        assert np.mean(np.abs(area.astype(int) - same.astype(int))) < 6

    with pytest.raises(geotiffy.Error, match="holds files already"):
        raster.save_tiles(tmp_path / "web", levels=12, overwrite=True)
    with pytest.raises(geotiffy.Error, match="exists"):
        raster.save_tiles(path)
    with pytest.raises(geotiffy.Error, match="png, jpeg or webp"):
        raster.save_tiles(tmp_path / "no", format="gif")
    with pytest.raises(ValueError, match="256 or 512"):
        raster.save_tiles(tmp_path / "no", tile_size=300)
    with pytest.raises(ValueError, match="levels go from 0 to 22"):
        raster.save_tiles(tmp_path / "no", levels=300)

    def stop(done):
        raise KeyError("enough")

    with pytest.raises(KeyError):
        raster.save_tiles(tmp_path / "no", progress=stop)
    assert not (tmp_path / "no").exists()
    assert names(tmp_path) == sorted([hills.name, "web", "web.mbtiles"])


def test_the_tiles_of_points_and_of_a_theme_show_what_those_do(hills, tmp_path):
    (tmp_path / "points.csv").write_text("x,y\n9.0,52.0\n9.001,52.001\n")
    points = geotiffy.open_points(tmp_path / "points.csv", crs=4326)
    made = points.save_tiles(tmp_path / "points", levels=15, style=geotiffy.VectorStyle("#ff0000"))
    assert made.count >= 1 and 8.99 < made.bounds.west < 9 and 52.001 < made.bounds.north < 52.01

    layer = geotiffy.Layer(hills, visible=False)
    shown = geotiffy.Theme({layer: geotiffy.ThemeLayer()})
    project = geotiffy.Project([layer], themes={"Shown": shown})
    with pytest.raises(geotiffy.Error, match="no layer that tiles can be made of"):
        project.save_tiles(tmp_path / "no", levels=12)
    assert project.save_tiles(tmp_path / "yes", levels=12, theme="Shown").count >= 1
