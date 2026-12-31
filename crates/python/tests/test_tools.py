"""The tools that make files, against numpy and geometry. How well each does its work is tested in the engine; here it counts that
every option reaches it.
"""

import json
import math
import pickle
import warnings

import numpy as np
import pytest
from conftest import names, write_polygons

import geotiffy

WEST, NORTH = 500000, 4983000


def same(path, expected):
    return np.array_equal(geotiffy.open(path).read(), expected, equal_nan=True)


@pytest.fixture
def classes(tmp_path):
    """Two classes, with a speck of three pixels, two of which lie in line and the third at their corner."""
    path = tmp_path / "classes.tif"
    values = np.full((40, 60), 1, "uint8")
    values[:, 30:] = 2
    values[10, 10:12] = 7
    values[11, 12] = 7
    geotiffy.write(path, values)
    return path


def test_a_part_is_kept_by_an_area(hills, heights, tmp_path):
    raster = geotiffy.open(hills)
    raster.convert(tmp_path / "part.tif", area=(WEST + 400, NORTH - 300, WEST + 1400, NORTH - 50))
    assert same(tmp_path / "part.tif", heights[10:60, 40:140])
    # The same place in degrees. Whole pixels are kept, so a little more than was asked for.
    raster.convert(tmp_path / "degrees.tif", area=(3.005, 44.997, 3.02, 44.999), area_crs=4326)
    part = geotiffy.open(tmp_path / "degrees.tif")
    middle = raster.at(3.0125, 44.998, crs=4326)
    found = part.at(3.0125, 44.998, crs=4326)
    assert found.values == middle.values and part.width < 130
    assert part.at(3.0045, 44.998, crs=4326) is None


def test_a_part_is_kept_by_polygons(hills, heights, tmp_path):
    corners = [(WEST + 1000, NORTH - 100), (WEST + 1500, NORTH - 100), (WEST + 1000, NORTH - 600)]
    write_polygons(tmp_path / "corner.geojson", {"name": "one", "corners": corners})
    geotiffy.open(hills).convert(tmp_path / "part.tif", polygons=tmp_path / "corner.geojson")
    rows, columns = np.mgrid[0:200, 0:300] + 0.5
    inside = (columns > 100) & (rows > 20) & ((columns - 100) * 10 + (rows - 20) * 5 < 500)
    expected = np.where(inside, heights, np.nan)[20:120, 100:150]
    part = geotiffy.open(tmp_path / "part.tif")
    assert part.bounds == (WEST + 1000, NORTH - 600, WEST + 1500, NORTH - 100)
    # On the long side of the triangle lie middles of pixels, which can count or not.
    difference = part.read() != expected
    difference &= ~(np.isnan(part.read()) & np.isnan(expected))
    on_the_side = ((columns - 100) * 10 + (rows - 20) * 5 == 500)[20:120, 100:150]
    assert not (difference & ~on_the_side).any()


def test_pixels_change_their_size_by_the_chosen_rule(hills, heights, tmp_path):
    raster = geotiffy.open(hills)
    blocks = heights[40:200, :].reshape(40, 4, 150, 2)
    for resampling, expected in [
        (None, blocks.mean(axis=(1, 3))),
        ("average", blocks.mean(axis=(1, 3))),
        ("nearest", None),
    ]:
        path = tmp_path / f"{resampling}.tif"
        area = (WEST, NORTH - 1000, WEST + 3000, NORTH - 200)
        raster.convert(path, area=area, pixel_size=20, resampling=resampling)
        large = geotiffy.open(path)
        assert large.pixel_size == (20, 20)
        if expected is not None:
            assert np.allclose(large.read(), expected, atol=1e-4)
        else:
            chosen = large.read()[:, :, None, None]
            assert (chosen == blocks.transpose(0, 2, 1, 3)).any(axis=(2, 3)).all()


def test_each_rule_for_new_pixels_is_the_one_that_was_named(tmp_path):
    """Seen at an edge between two values, and on larger pixels of which three quarters have one value."""
    edge = np.zeros((20, 20), "float32")
    edge[:, 10:] = 100
    place = {"crs": 32631, "bounds": (WEST, NORTH - 20, WEST + 20, NORTH)}
    geotiffy.write(tmp_path / "edge.tif", edge, **place)
    most = np.tile(np.array([[1, 5], [1, 1]], "uint8"), (10, 10))
    geotiffy.write(tmp_path / "most.tif", most, **place)

    def result(name, size, resampling):
        geotiffy.open(tmp_path / name).convert(
            tmp_path / "result.tif", pixel_size=size, resampling=resampling, overwrite=True
        )
        return geotiffy.open(tmp_path / "result.tif").read()

    assert set(np.unique(result("edge.tif", 0.4, "nearest"))) == {0, 100}
    smooth = result("edge.tif", 0.4, "bilinear")
    assert len(np.unique(smooth)) > 2 and (smooth.min(), smooth.max()) == (0, 100)
    assert result("edge.tif", 0.4, "cubic").max() > 101
    assert (result("most.tif", 2, "most-common") == 1).all()
    assert (result("most.tif", 2, "average") == 2).all()


def test_a_result_can_have_the_pixels_of_another_file(hills, tmp_path):
    # Larger pixels, half a pixel off, and lying partly beyond the hills on the east.
    bounds = (WEST + 2505, NORTH - 905, WEST + 3255, NORTH - 305)
    geotiffy.write(tmp_path / "grid.tif", np.zeros((40, 50), "uint8"), crs=32631, bounds=bounds)
    grid = geotiffy.open(tmp_path / "grid.tif")
    for name, like in [("by_path.tif", tmp_path / "grid.tif"), ("by_raster.tif", grid)]:
        geotiffy.open(hills).convert(tmp_path / name, like=like)
        result = geotiffy.open(tmp_path / name)
        assert (result.crs, result.geotransform) == (grid.crs, grid.geotransform)
        assert (result.width, result.height) == (50, 40)
        missing = np.isnan(result.read())
        # The hills end at 3000 m: 33 columns of 15 m lie on them, and the last of them in part.
        assert not missing[:, :32].any() and missing[:, 34:].all()
    with pytest.raises(ValueError, match="pixels of another raster has its coordinate system"):
        geotiffy.open(hills).convert(tmp_path / "no.tif", like=grid, pixel_size=5)


def test_polygons_are_drawn_around_values(classes, tmp_path):
    raster = geotiffy.open(classes)
    made = raster.polygons(tmp_path / "areas.gpkg")
    # The two halves, and the speck of three pixels, which is two pieces unless corners count.
    assert made == geotiffy.Polygonized(count=4, left_out=0)
    layer = geotiffy.open_vector(tmp_path / "areas.gpkg")
    assert layer.feature_count == 4
    # Without a position, x and y count pixels, y downwards from 0.
    assert [layer.at(x, y)[0].values["DN"] for x, y in [(5, -5), (45, -5), (10.5, -10.5)]] == [1, 2, 7]
    assert raster.polygons(tmp_path / "corners.shp", corners=True) == geotiffy.Polygonized(count=3, left_out=0)
    assert raster.polygons(tmp_path / "large.shp", smallest=3) == geotiffy.Polygonized(count=2, left_out=2)
    with pytest.raises(geotiffy.Error, match="it would make 4 polygons, and at most 3"):
        raster.polygons(tmp_path / "no.gpkg", most=3)
    with pytest.raises(TypeError, match="unexpected keyword argument 'like'"):
        raster.polygons(tmp_path / "no.gpkg", like=classes)  # type: ignore[call-arg]
    with pytest.raises(ValueError, match="from 1 on"):
        raster.polygons(tmp_path / "no.gpkg", smallest=0)


def test_a_survey_placed_wrongly_is_lined_up_with_another(survey, tmp_path):
    dsm = geotiffy.open(survey / "dsm.tif")
    west, across, _, north, _, down = dsm.geotransform
    # The same heights, said to lie 3 pixels east and 2 north of where they were taken, and half a metre too high.
    wrong = (west + 3 * across, across, 0.0, north - 2 * down, 0.0, down)
    moved = tmp_path / "moved.tif"
    geotiffy.write(moved, dsm.read(1) + 0.5, crs=dsm.crs, geotransform=wrong)
    surface = geotiffy.open(moved)

    shift = surface.find_shift(dsm)
    assert shift.unit == "metre"
    assert shift.across == pytest.approx(-3, abs=0.1) and shift.down == pytest.approx(2, abs=0.1)
    assert shift.east == pytest.approx(shift.across * across) and shift.north == pytest.approx(shift.down * down)
    assert 3 <= shift.agreeing <= shift.samples

    middle = (west + 256 * across, north + 256 * down)
    corners = [(middle[0] + x * across, middle[1] + y * down) for x, y in [(-60, -60), (60, -60), (60, 60), (-60, 60)]]
    road = tmp_path / "road.geojson"
    write_polygons(road, {"name": "road", "corners": corners}, epsg=dsm.crs.epsg)
    lined_up = surface.line_up(survey / "dsm.tif", tmp_path / "lined up.tif", unchanged=road, compression="zstd")
    assert lined_up.higher_by == pytest.approx(0.5, abs=1e-3)
    assert 10000 < lined_up.unchanged_pixels < 20000
    copy = geotiffy.open(tmp_path / "lined up.tif")
    assert copy.compression == "ZSTD"
    assert copy.geotransform == pytest.approx(dsm.geotransform, abs=0.1 * across)
    assert np.allclose(copy.read(1), dsm.read(1), atol=1e-3, equal_nan=True)
    plain = surface.line_up(dsm, tmp_path / "plain.tif", farthest=5 * across)
    assert plain.higher_by is None and plain.unchanged_pixels is None
    with pytest.raises(geotiffy.Error, match="at most 256 pixels far"):
        surface.find_shift(dsm, farthest=1000 * across)
    with pytest.raises(ValueError, match="belongs to the compression"):
        surface.line_up(dsm, tmp_path / "no.tif", quality=50)


def test_cut_and_fill_between_two_surveys_is_summed_and_each_patch_numbered(survey, tmp_path):
    dsm = geotiffy.open(survey / "dsm.tif")
    heights = dsm.read(1)
    # A heap of 2 metres and a pit of 1, where the first survey has data.
    later = heights.copy()
    later[100:140, 100:140] += 2.0
    later[300:320, 200:210] -= 1.0
    after = tmp_path / "after.tif"
    geotiffy.write(after, later, crs=dsm.crs, geotransform=dsm.geotransform, nodata=np.nan)
    surface = geotiffy.open(after)

    found = surface.cut_and_fill(dsm, ignore_below=0.01)
    assert found.in_metres
    _, across, _, _, _, down = dsm.geotransform
    pixel = abs(across * down)
    heap = np.isfinite(heights[100:140, 100:140]).sum()
    pit = np.isfinite(heights[300:320, 200:210]).sum()
    assert heap > 1000 and pit > 100
    # On the ground, which a map in UTM stretches a little.
    assert found.fill == pytest.approx(2.0 * heap * pixel, rel=0.002)
    assert found.cut == pytest.approx(1.0 * pit * pixel, rel=0.002)
    assert found.net == pytest.approx(found.fill - found.cut)
    assert found.largest_cut == pytest.approx(1.0, abs=1e-3) and found.largest_fill == pytest.approx(2.0, abs=1e-3)
    assert found.ignored_cut == 0 and found.ignored_fill == 0
    assert found.within == ()

    def part(name, column, row, columns, rows):
        x, y = dsm.geotransform[0] + column * across, dsm.geotransform[3] + row * down
        right, bottom = x + columns * across, y + rows * down
        ring = [[x, y], [right, y], [right, bottom], [x, bottom], [x, y]]
        geometry = {"type": "Polygon", "coordinates": [ring]}
        return {"type": "Feature", "properties": {"part": name}, "geometry": geometry}

    parts = tmp_path / "parts.geojson"
    named = {"type": "name", "properties": {"name": f"urn:ogc:def:crs:EPSG::{dsm.crs.epsg}"}}
    features = [part("heap", 90, 90, 60, 60), part("pit", 190, 290, 30, 40)]
    parts.write_text(json.dumps({"type": "FeatureCollection", "crs": named, "features": features}))
    report = tmp_path / "change.html"
    inside = surface.cut_and_fill(dsm, ignore_below=0.01, polygons=parts, name="part", report=report)
    assert inside.cut == found.cut and [change.name for change in inside.within] == ["heap", "pit"]
    assert inside.within[0].fill == pytest.approx(found.fill, rel=1e-6) and inside.within[0].cut == 0
    assert inside.within[1].cut == pytest.approx(found.cut, rel=1e-6)
    assert "In each area" in report.read_text(encoding="utf-8")
    with pytest.raises(geotiffy.Error, match="exists"):
        surface.cut_and_fill(dsm, report=report)
    assert surface.cut_and_fill(dsm, ignore_below=0.01, report=report, units="us", overwrite=True) == found
    html = report.read_text(encoding="utf-8")
    assert "yd³" in html and "m³" not in html
    with pytest.raises(ValueError, match="there are none"):
        surface.cut_and_fill(dsm, name="part")

    made = surface.change_areas(survey / "dsm.tif", tmp_path / "changes.gpkg", ignore_below=0.01, smallest=10)
    assert made.totals == found
    assert [(area.number, area.change) for area in made.areas[:2]] == [(1, "fill"), (2, "cut")]
    assert made.areas[0].volume == pytest.approx(found.fill, rel=1e-6)
    west, south, east, north = made.areas[0].bounds
    assert west == pytest.approx(dsm.geotransform[0] + 100 * across, abs=1.5 * across)
    assert east - west <= 40 * across + 1e-6
    assert north == pytest.approx(dsm.geotransform[3] + 100 * down, abs=1.5 * abs(down))
    assert north - south <= 40 * abs(down) + 1e-6
    changes = geotiffy.open_vector(tmp_path / "changes.gpkg")
    assert [column.name for column in changes.columns] == ["number", "change", "area", "volume", "largest"]
    with pytest.raises(geotiffy.Error, match="at most 1 are allowed"):
        surface.change_areas(dsm, tmp_path / "no.gpkg", ignore_below=0.01, most=1)
    with pytest.raises(ValueError, match="from 1 on"):
        surface.change_areas(dsm, tmp_path / "no.gpkg", smallest=0)


def test_another_coordinate_system_comes_with_a_warning_when_places_can_be_off(hills, tmp_path):
    raster = geotiffy.open(hills)
    with pytest.warns(geotiffy.InexactConversion, match="off by") as told:
        raster.convert(tmp_path / "etrs.tif", crs=25831)
    # It names the line of the script, and not one of the package.
    assert told[0].filename == __file__
    assert geotiffy.open(tmp_path / "etrs.tif").crs.epsg == 25831
    with warnings.catch_warnings():
        warnings.simplefilter("error")
        raster.convert(tmp_path / "degrees.tif", crs="EPSG:4326")
        raster.convert(tmp_path / "same.tif")
        geotiffy.calculate("A", [hills], tmp_path / "also.tif")
    for tool in [
        lambda: raster.terrain("slope", tmp_path / "slope.tif", crs=25831),
        lambda: geotiffy.merge([hills, hills], tmp_path / "merged.tif", crs=25831),
        lambda: geotiffy.calculate("A", [hills], tmp_path / "more.tif", crs=25831),
    ]:
        with pytest.warns(geotiffy.InexactConversion, match="off by") as told:
            tool()
        assert told[0].filename == __file__
    place = (3.01, 44.995)
    near = geotiffy.open(tmp_path / "degrees.tif").at(*place).values[0]
    # Within a pixel, which is 0.75 m to the east and 1.75 m to the south.
    assert near == pytest.approx(raster.at(*place, crs=4326).values[0], abs=2.5)


def test_bands_are_chosen_and_put_in_order(tmp_path):
    pixels = np.arange(3 * 4 * 5, dtype="uint8").reshape(3, 4, 5)
    geotiffy.write(tmp_path / "three.tif", pixels)
    geotiffy.open(tmp_path / "three.tif").convert(tmp_path / "two.tif", bands=[3, 1])
    assert np.array_equal(geotiffy.open(tmp_path / "two.tif").read(None), pixels[[2, 0]])
    for bands, message in [([4], "no band 4"), ([], "no band is asked for")]:
        with pytest.raises(ValueError, match=message):
            geotiffy.open(tmp_path / "three.tif").convert(tmp_path / "no.tif", bands=bands)
    geotiffy.write(tmp_path / "placed.tif", pixels, crs=32631, bounds=(500000, 4999960, 500050, 5000000))
    sources = [tmp_path / "placed.tif"] * 2
    geotiffy.merge(sources, tmp_path / "merged.tif", bands=[2])
    assert np.array_equal(geotiffy.open(tmp_path / "merged.tif").read(None), pixels[[1]])
    with pytest.raises(ValueError, match="no band is asked for"):
        geotiffy.merge(sources, tmp_path / "no.tif", bands=[])


def test_every_tool_takes_the_band_that_was_named(hills, heights, tmp_path):
    """It gives the same as for a file that holds nothing else."""
    other = np.where(np.isnan(heights), 7, np.round(heights[::-1] / 60))
    other[100, 100:102] = 50
    other[150, 200] = np.nan
    raster = geotiffy.open(hills)
    geotiffy.write(tmp_path / "both.tif", np.stack([heights, other]).astype("float32"), like=raster)
    geotiffy.write(tmp_path / "alone.tif", other.astype("float32"), like=raster)
    both, alone = geotiffy.open(tmp_path / "both.tif"), geotiffy.open(tmp_path / "alone.tif")
    for name, tool in {
        "reclassify": lambda it, path, band: it.reclassify(path, [(None, 4, 1)], band=band),
        "sieve": lambda it, path, band: it.sieve(path, 3, band=band, dtype="uint8", fit="cut-off"),
        "terrain": lambda it, path, band: it.terrain("roughness", path, band=band),
        "fill": lambda it, path, band: it.fill(path, bands=[band]),
    }.items():
        if name == "sieve":
            # It takes whole numbers alone.
            whole = np.nan_to_num(np.stack([heights, other])).astype("int16")
            geotiffy.write(tmp_path / "whole.tif", whole)
            geotiffy.write(tmp_path / "one.tif", whole[1])
            two, one = geotiffy.open(tmp_path / "whole.tif"), geotiffy.open(tmp_path / "one.tif")
        else:
            two, one = both, alone
        tool(two, tmp_path / f"{name}2.tif", 2)
        tool(one, tmp_path / f"{name}1.tif", 1)
        found, expected = (geotiffy.open(tmp_path / f"{name}{number}.tif").read(None) for number in (2, 1))
        assert np.array_equal(found, expected, equal_nan=True) and found.std() != 0, name
    assert both.contours(tmp_path / "a.shp", 2, band=2) == alone.contours(tmp_path / "b.shp", 2)
    assert both.stats(2) == alone.stats() != both.stats()
    assert np.array_equal(both.histogram(9, 2).pixels, alone.histogram(9).pixels)
    assert np.array_equal(both.count_values(2).values, alone.count_values().values)
    line = [(WEST, NORTH), (WEST + 3000, NORTH - 1000)]
    assert np.array_equal(both.profile(line, band=2).values, alone.profile(line).values, equal_nan=True)
    assert both.volume(3, band=2) == alone.volume(3) != both.volume(3)
    corners = [(WEST + 100, NORTH - 100), (WEST + 500, NORTH - 100), (WEST + 500, NORTH - 600)]
    write_polygons(tmp_path / "corner.geojson", {"name": "one", "corners": corners})
    places = tmp_path / "corner.geojson"
    assert both.volumes(places, 3, band=2) == alone.volumes(places, 3) != both.volumes(places, 3)


def test_numbers_become_another_kind_as_was_said(hills, heights, tmp_path):
    raster = geotiffy.open(hills)
    assert np.nanmax(heights) > 255
    with pytest.raises(geotiffy.Error, match="35293 values do not fit"):
        raster.convert(tmp_path / "no.tif", dtype="uint8")
    raster.convert(tmp_path / "cut.tif", dtype=np.uint8, fit="cut-off")
    cut = geotiffy.open(tmp_path / "cut.tif")
    assert cut.bands[0].dtype == np.uint8
    data = ~np.isnan(heights)
    assert np.abs(cut.read()[data] - np.clip(heights, 0, 255)[data]).max() <= 1
    raster.convert(tmp_path / "stretched.tif", dtype="uint16", fit="stretch", range=(100, 400))
    stretched = geotiffy.open(tmp_path / "stretched.tif").read()
    assert np.abs(stretched[data] - np.clip(heights, 100, 400)[data]).max() < 0.01
    assert np.isnan(stretched[~data]).all()
    raster.convert(tmp_path / "all.tif", dtype="uint16", fit="stretch")
    assert np.abs(geotiffy.open(tmp_path / "all.tif").read() - heights)[data].max() < 0.01


def test_every_way_to_store_reaches_the_file(hills, heights, tmp_path):
    raster = geotiffy.open(hills)
    for compression, name in [("none", None), ("deflate", "DEFLATE"), ("zstd", "ZSTD")]:
        raster.convert(tmp_path / f"{compression}.tif", compression=compression)
        assert geotiffy.open(tmp_path / f"{compression}.tif").compression == name
    raster.convert(tmp_path / "strips.tif", compression="lzw", layout="strips")
    strips = geotiffy.open(tmp_path / "strips.tif")
    assert (strips.compression, strips.bands[0].block_size[0]) == ("LZW", 300)
    raster.convert(tmp_path / "rounded.tif", compression="lerc", tolerance=0.2)
    difference = np.nanmax(np.abs(geotiffy.open(tmp_path / "rounded.tif").read() - heights))
    assert 0 < difference <= 0.2001
    photo = np.random.default_rng(1).integers(0, 255, (3, 200, 200), "uint8")
    geotiffy.write(tmp_path / "photo.tif", photo)
    for quality in [20, 95]:
        options = {"compression": "jpeg", "quality": quality}
        geotiffy.open(tmp_path / "photo.tif").convert(tmp_path / f"{quality}.tif", **options)
    assert (tmp_path / "20.tif").stat().st_size * 2 < (tmp_path / "95.tif").stat().st_size
    geotiffy.open(tmp_path / "photo.tif").convert(tmp_path / "usual.tif", compression="jpeg")
    geotiffy.open(tmp_path / "photo.tif").convert(tmp_path / "90.tif", compression="jpeg", quality=90)
    assert same(tmp_path / "usual.tif", geotiffy.open(tmp_path / "90.tif").read())
    geotiffy.open(tmp_path / "photo.tif").convert(tmp_path / "webp.tif", compression="webp", quality=20)
    geotiffy.open(tmp_path / "photo.tif").convert(tmp_path / "exact.tif", compression="webp-lossless")
    assert geotiffy.open(tmp_path / "webp.tif").compression == "WEBP"
    assert not np.array_equal(geotiffy.open(tmp_path / "webp.tif").read(None, raw=True), photo)
    assert np.array_equal(geotiffy.open(tmp_path / "exact.tif").read(None, raw=True), photo)
    raster.convert(tmp_path / "cog.tif", layout="cog")
    # What such a file says about itself at its start.
    assert b"LAYOUT=IFDS_BEFORE_DATA" in (tmp_path / "cog.tif").read_bytes()[:200]
    with pytest.raises(geotiffy.Error, match="exists already"):
        raster.convert(tmp_path / "cog.tif")
    raster.convert(tmp_path / "cog.tif", overwrite=True)


def test_gaps_are_filled_as_far_as_was_said(hills, heights, tmp_path):
    raster = geotiffy.open(hills)
    gaps = np.isnan(heights)
    raster.fill(tmp_path / "all.tif")
    raster.fill(tmp_path / "near.tif", distance=3)
    raster.fill(tmp_path / "smooth.tif", smooth=10)
    filled, near, smooth = (geotiffy.open(tmp_path / f"{name}.tif").read() for name in ("all", "near", "smooth"))
    for result in (filled, near, smooth):
        assert np.array_equal(result[~gaps], heights[~gaps])
    assert not np.isnan(filled).any() and not np.isnan(smooth).any()
    assert np.isnan(near[30, 70]) and not np.isnan(near[20, 50])
    assert not np.array_equal(filled, smooth)
    # The ground rises evenly there.
    rows, columns = np.mgrid[0:200, 0:300]
    assert np.abs(filled - (3 * columns + 7 * rows) * 0.25)[gaps].max() < 25


def test_the_last_file_lies_on_top(hills, heights, tmp_path):
    over = np.full((200, 100), 1000, "float32")
    over[:, 50:] = np.nan
    geotiffy.write(tmp_path / "over.tif", over, crs=32631, bounds=(502000, 4982000, 503000, 4983000))
    expected = heights.copy()
    expected[:, 200:250] = 1000
    geotiffy.merge([geotiffy.open(hills), tmp_path / "over.tif"], tmp_path / "both.tif")
    assert same(tmp_path / "both.tif", expected)
    geotiffy.merge([str(tmp_path / "over.tif"), hills], tmp_path / "other.tif")
    assert same(tmp_path / "other.tif", np.where(np.isnan(heights), expected, heights))


def test_files_become_the_bands_of_one(hills, heights, tmp_path):
    geotiffy.write(tmp_path / "twice.tif", heights * 2, like=geotiffy.open(hills))
    geotiffy.stack([hills, tmp_path / "twice.tif"], tmp_path / "both.tif")
    both = geotiffy.open(tmp_path / "both.tif")
    assert np.array_equal(both.read(None), [heights, heights * 2], equal_nan=True)
    geotiffy.stack([hills, tmp_path / "twice.tif"], tmp_path / "turned.tif", bands=[2, 1])
    assert np.array_equal(geotiffy.open(tmp_path / "turned.tif").read(2), heights, equal_nan=True)


def test_a_formula_knows_files_by_order_and_by_name(hills, heights, tmp_path):
    raster = geotiffy.open(hills)
    ground = tmp_path / "the ground.tif"
    geotiffy.write(ground, np.stack([heights - 5, heights * 0 + 2]), like=raster)
    result = tmp_path / "result.tif"
    expected = heights - (heights - 5) * 2
    for formula, sources in [
        ("A - B * B@2", [raster, ground]),
        ('hills - "the ground" * "the ground@2"', [hills, str(ground)]),
        ("surface - low * low@2", {"low": ground, "surface": raster}),
        ("b - A * A@2", {"a": ground, "b": raster}),
    ]:
        geotiffy.calculate(formula, sources, result, overwrite=True)
        assert same(result, expected), formula
    geotiffy.calculate("A > 100", [raster], tmp_path / "high.tif")
    high = geotiffy.open(tmp_path / "high.tif")
    assert high.bands[0].dtype == np.uint8
    assert np.array_equal(high.read() == 1, heights > 100)
    geotiffy.calculate("A / 3", [raster], tmp_path / "third.tif", dtype="float64", crs=4326)
    third = geotiffy.open(tmp_path / "third.tif")
    assert (third.bands[0].dtype, third.crs.epsg) == (np.float64, 4326)


def test_a_wrong_formula_says_where_and_writes_nothing(hills, tmp_path):
    result = tmp_path / "no.tif"
    with pytest.raises(geotiffy.Error, match="character 5"):
        geotiffy.calculate("A - * 2", [hills], result)
    with pytest.raises(geotiffy.Error, match="no file is called C"):
        geotiffy.calculate("A - C", [hills, hills], result)
    # B would be the second file, whatever the dictionary calls it.
    with pytest.raises(ValueError, match="by its order"):
        geotiffy.calculate("A - B", {"B": hills, "A": hills}, result)
    for tool in [geotiffy.merge, geotiffy.stack]:
        with pytest.raises(TypeError, match="a list of files"):
            tool(str(hills), result)
        with pytest.raises(geotiffy.Error, match="two files or more"):
            tool([hills], result)
    assert names(tmp_path) == ["hills.tif"]


def test_values_become_others_by_a_table(hills, heights, tmp_path):
    raster = geotiffy.open(hills)
    expected = np.select([heights < 100, heights < 300, heights >= 300], [1, 2, np.nan], np.nan)
    rows = [(None, 100, 1), (100, 300, 2), (300, None, None)]
    raster.reclassify(tmp_path / "rows.tif", rows)
    assert same(tmp_path / "rows.tif", expected)
    # Values that no row is about could stay, and need their kind of number.
    assert geotiffy.open(tmp_path / "rows.tif").bands[0].dtype == np.float32
    raster.reclassify(tmp_path / "small.tif", rows, others="nodata")
    assert same(tmp_path / "small.tif", expected)
    table = np.array([(-np.inf, 100, 1), (100, 300, 2), (300, np.inf, np.nan)])
    raster.reclassify(tmp_path / "array.tif", table, others="nodata")
    assert same(tmp_path / "array.tif", expected)
    assert geotiffy.open(tmp_path / "small.tif").bands[0].dtype == np.uint8
    (tmp_path / "table.csv").write_text("from,to,new\n,100,1\n100,300,2\n300,,nodata\n")
    raster.reclassify(tmp_path / "table.tif", tmp_path / "table.csv")
    assert same(tmp_path / "table.tif", expected)


def test_single_values_become_others_by_a_dictionary(classes, tmp_path):
    raster = geotiffy.open(classes)
    old = raster.read()
    raster.reclassify(tmp_path / "kept.tif", {1: 5, 7: None})
    assert same(tmp_path / "kept.tif", np.select([old == 1, old == 2], [5, 2], np.nan))
    raster.reclassify(tmp_path / "gone.tif", {1: 5}, others="nodata")
    assert same(tmp_path / "gone.tif", np.where(old == 1, 5, np.nan))
    for rows, message in [
        ({None: 1}, "an old value is a number"),
        ([(1, 2)], "a row has"),
        ([5], "a row has"),
    ]:
        with pytest.raises(ValueError, match=message):
            raster.reclassify(tmp_path / "no.tif", rows)
    with pytest.raises(ValueError, match="keep"):
        raster.reclassify(tmp_path / "no.tif", {1: 5}, others="forget")
    with pytest.raises(geotiffy.Error):
        raster.reclassify(tmp_path / "no.tif", [(1, 5, 1), (4, 6, 2)])


def test_small_patches_take_the_value_around_them(classes, tmp_path):
    raster = geotiffy.open(classes)
    clean = np.where(raster.read() == 7, 1, raster.read())
    raster.sieve(tmp_path / "clean.tif", 3)
    assert same(tmp_path / "clean.tif", clean)
    # Three pixels, when a corner counts.
    raster.sieve(tmp_path / "same.tif", 3, corners=True)
    assert same(tmp_path / "same.tif", raster.read())
    raster.sieve(tmp_path / "corners.tif", 4, corners=True)
    assert same(tmp_path / "corners.tif", clean)


def test_the_shape_of_an_even_slope(hills, tmp_path):
    """It rises by 0.75 m every 10 m to the east, and by 1.75 m every 5 m to the south."""
    raster = geotiffy.open(hills)
    steepness = math.hypot(0.075, 0.35)
    for what, options, expected in [
        ("slope", {}, math.degrees(math.atan(steepness))),
        ("slope", {"percent": True}, steepness * 100),
        ("aspect", {}, 360 - math.degrees(math.atan(0.075 / 0.35))),
        ("ruggedness", {}, math.sqrt(6 * (0.75**2 + 1.75**2))),
        ("roughness", {}, 5),
        ("position", {}, 0),
    ]:
        path = tmp_path / f"{what}{len(options)}.tif"
        raster.terrain(what, path, **options)
        # A metre of the map is up to 0.04% longer or shorter than one on the ground.
        assert geotiffy.open(path).at(501505, 4982502.5).values == [pytest.approx(expected, rel=1e-3, abs=1e-4)]


def test_light_falls_from_where_it_was_told_to(hills, tmp_path):
    raster = geotiffy.open(hills)

    def brightness(**options):
        raster.terrain("hillshade", tmp_path / "light.tif", overwrite=True, **options)
        return geotiffy.open(tmp_path / "light.tif").at(501505, 4982502.5).stored[0]

    usual = brightness()
    assert usual == brightness(direction=315, height=45, exaggeration=1)
    assert brightness(direction=348) > usual > brightness(direction=168)
    assert brightness(direction=168, height=80) > brightness(direction=168)
    assert brightness(direction=168, exaggeration=2) < brightness(direction=168)
    several = brightness(several_sides=True)
    assert several != usual
    assert brightness(several_sides=True, height=80) != several
    with pytest.raises(ValueError, match="no direction"):
        brightness(several_sides=True, direction=10)
    with pytest.raises(ValueError, match="belong to"):
        raster.terrain("slope", tmp_path / "slope.tif", several_sides=True)


def test_colours_are_those_of_the_map(hills, tmp_path):
    raster = geotiffy.open(hills)
    raster.colours(tmp_path / "colours.tif")
    colours = geotiffy.open(tmp_path / "colours.tif")
    assert colours.opacity_band == 4 and colours.bounds == raster.bounds
    shown = np.moveaxis(colours.read(None, raw=True), 0, -1)
    picture = raster.picture((300, 200), area=raster.bounds)
    assert np.array_equal(shown[..., 3], picture[..., 3])
    seen = picture[..., 3] > 0
    assert np.array_equal(shown[seen], picture[seen])
    with pytest.raises(geotiffy.Error, match="cannot use the style"):
        raster.colours(tmp_path / "no.tif", style=tmp_path / "missing.json")


def test_contours_lie_at_the_heights_that_were_asked_for(hills, tmp_path):
    raster = geotiffy.open(hills)
    drawn = raster.contours(tmp_path / "every.geojson", 100, base=50)
    lines = json.loads((tmp_path / "every.geojson").read_text(encoding="utf8"))["features"]
    heights = {line["properties"]["ELEV"] for line in lines}
    assert heights == {50, 150, 250, 350, 450, 550}
    assert drawn == geotiffy.Contours(len(lines), 50, 550)
    assert raster.contours(tmp_path / "two.geojson", at=[100, 333.5]).highest == 333.5
    part = raster.contours(tmp_path / "part.shp", 100, area=(WEST, NORTH - 300, WEST + 600, NORTH))
    assert (part.lowest, part.highest) == (100, 100)
    packed = raster.contours(tmp_path / "every.gpkg", 100, base=50)
    assert packed == drawn
    (layer,) = geotiffy.layers(tmp_path / "every.gpkg")
    assert (layer.name, layer.shapes, layer.feature_count) == ("contours", "lines", len(lines))
    with pytest.raises(geotiffy.Error, match="exists already"):
        raster.contours(tmp_path / "every.gpkg", 100)
    with warnings.catch_warnings():
        warnings.simplefilter("error")
        raster.contours(tmp_path / "metres.dxf", 100)
    with pytest.warns(UserWarning, match="in degrees"):
        raster.contours(tmp_path / "degrees.dxf", 100, crs=4326)
    with pytest.warns(geotiffy.InexactConversion, match="off by"):
        raster.contours(tmp_path / "etrs.geojson", 100, crs=25831)
    for options in [{}, {"interval": 5, "at": [5]}]:
        with pytest.raises(ValueError, match="either an interval"):
            raster.contours(tmp_path / "no.dxf", **options)
    with pytest.raises(TypeError, match=r"contours\(\) got an unexpected keyword argument 'compression'"):
        raster.contours(tmp_path / "no.dxf", 100, compression="zstd")


def test_contours_can_mark_index_lines_and_leave_out_small_rings(tmp_path):
    # A slope from 0 to 39 metres, with a spike of a single pixel of a metre, which rings of at most 5.1 metres go round.
    pixels = np.tile(np.arange(40, dtype="float32"), (20, 1))
    pixels[10, 5] = 100
    path = tmp_path / "spike.tif"
    geotiffy.write(path, pixels, crs=32631, bounds=(500000, 5400000, 500040, 5400020))
    raster = geotiffy.open(path)

    def read(name):
        return json.loads((tmp_path / name).read_text(encoding="utf8"))["features"]

    every = raster.contours(tmp_path / "every.geojson", 10)
    assert every.left_out == 0 and all("index" not in line["properties"] for line in read("every.geojson"))
    marked = raster.contours(tmp_path / "marked.geojson", 10, index_every=2, shortest_ring=6)
    assert marked == geotiffy.Contours(3, 10, 30, every.lines - 3)
    marks = sorted((line["properties"]["ELEV"], line["properties"]["index"]) for line in read("marked.geojson"))
    assert marks == [(10, 0), (20, 1), (30, 0)]
    with pytest.raises(ValueError, match="from 1"):
        raster.contours(tmp_path / "no.geojson", 10, index_every=0)
    with pytest.raises(TypeError, match="shortest_ring is a number"):
        raster.contours(tmp_path / "no.geojson", 10, shortest_ring="far")
    with pytest.raises(geotiffy.Error, match="has to be a number above 0"):
        raster.contours(tmp_path / "no.geojson", 10, shortest_ring=0)
    assert not (tmp_path / "no.geojson").exists()


def test_overviews_are_used_at_once_and_replaced_only_when_told(tmp_path):
    path = tmp_path / "large.tif"
    geotiffy.write(path, np.tile(np.arange(1500, dtype="uint16"), (1100, 1)))
    before = path.read_bytes()
    raster = geotiffy.open(path)
    assert raster.bands[0].overviews == 0
    raster.build_overviews()
    count = raster.bands[0].overviews
    assert count > 0 and names(tmp_path) == ["large.tif", "large.tif.ovr"]
    with pytest.raises(geotiffy.Error, match="overviews"):
        raster.build_overviews()
    raster.build_overviews(overwrite=True)
    assert raster.bands[0].overviews == count and raster.read(raw=True)[0, 1499] == 1499
    assert path.read_bytes() == before
    raster.close()
    with pytest.raises(geotiffy.Error, match="closed"):
        raster.build_overviews(overwrite=True)


def test_options_that_make_no_sense_are_refused(hills, tmp_path):
    raster = geotiffy.open(hills)
    for options, error, message in [
        ({"compresion": "zstd"}, TypeError, r"convert\(\) got an unexpected keyword argument 'compresion'"),
        ({"area": (0, 0, 1, 1), "polygons": "a.geojson"}, ValueError, "give one"),
        ({"area": (1, 0, 0, 1)}, ValueError, "in this order"),
        ({"area_crs": 4326}, ValueError, "there is none"),
        ({"range": (0, 1)}, ValueError, "stretch"),
        ({"fit": "stretch", "dtype": "uint8", "range": (1, 0)}, ValueError, "lower one"),
        ({"fit": "stretch", "dtype": "uint8", "range": (1, 2, 3)}, ValueError, "two numbers, and not 3"),
        ({"fit": "squeeze"}, ValueError, "choose refuse, cut-off or stretch"),
        ({"resampling": "magic"}, ValueError, "choose nearest"),
        ({"quality": 50}, ValueError, "jpeg"),
        ({"compression": "jpeg", "quality": 0}, ValueError, "from 1 to 100"),
        ({"compression": "lerc"}, ValueError, "tolerance"),
        ({"dtype": "complex64"}, ValueError, "no file holds"),
        ({"pixel_size": 0}, geotiffy.Error, "pixel"),
        ({"polygons": tmp_path / "missing.geojson"}, geotiffy.Error, "cannot use the polygons"),
        ({"crs": 999999}, geotiffy.Error, "EPSG:999999"),
    ]:
        with pytest.raises(error, match=message):
            raster.convert(tmp_path / "no.tif", **options)
    for options, message in [
        ({"what": "slope", "direction": 5}, "hillshade"),
        ({"what": "aspect", "percent": True}, "slope"),
        ({"what": "depth"}, "choose slope"),
    ]:
        with pytest.raises(ValueError, match=message):
            raster.terrain(path=tmp_path / "no.tif", **options)
    for call in [
        lambda: raster.fill(tmp_path / "no.tif", distance=0),
        lambda: raster.sieve(tmp_path / "no.tif", 0),
        lambda: raster.terrain("slope", tmp_path / "no.tif", band=2),
    ]:
        with pytest.raises(ValueError):
            call()
    with pytest.raises(geotiffy.Error, match="1000"):
        raster.fill(tmp_path / "no.tif", distance=1001)
    assert names(tmp_path) == ["hills.tif"]


def test_every_tool_tells_its_progress_and_can_be_stopped(hills, classes, survey, tmp_path):
    raster = geotiffy.open(hills)
    dsm = survey / "dsm.tif"
    result = tmp_path / "result.tif"
    raised = tmp_path / "raised.tif"
    geotiffy.write(raised, raster.read(1) + 1.0, crs=raster.crs, geotransform=raster.geotransform)

    def overviews(**options):
        # A raster holds its overviews open, and they are deleted below.
        with geotiffy.open(hills) as own:
            own.build_overviews(**options)

    tools = {
        "convert": lambda **it: raster.convert(result, **it),
        "fill": lambda **it: raster.fill(result, **it),
        "reclassify": lambda **it: raster.reclassify(result, {0: 1}, **it),
        "sieve": lambda **it: geotiffy.open(classes).sieve(result, 2, **it),
        "terrain": lambda **it: raster.terrain("slope", result, **it),
        "colours": lambda **it: raster.colours(result, **it),
        "contours": lambda **it: raster.contours(result.with_suffix(".shp"), 100, **it),
        "polygons": lambda **it: geotiffy.open(classes).polygons(result.with_suffix(".gpkg"), **it),
        "overviews": overviews,
        "merge": lambda **it: geotiffy.merge([hills, hills], result, **it),
        "stack": lambda **it: geotiffy.stack([hills, hills], result, **it),
        "calculate": lambda **it: geotiffy.calculate("A", [hills], result, **it),
        "find_shift": lambda **it: geotiffy.open(dsm).find_shift(dsm, **it),
        "line_up": lambda **it: geotiffy.open(dsm).line_up(dsm, result, **it),
        "cut_and_fill": lambda **it: geotiffy.open(dsm).cut_and_fill(dsm, **it),
        "change_areas": lambda **it: geotiffy.open(raised).change_areas(hills, tmp_path / "areas.gpkg", **it),
        "stats": raster.stats,
        "histogram": raster.histogram,
        "count_values": raster.count_values,
        "zones": lambda **it: raster.zones(zones=hills, **it),
        "volume": lambda **it: raster.volume(5, **it),
        "water": lambda **it: raster.water((501505, 4982502), **it),
        "viewshed": lambda **it: raster.viewshed((501505, 4982502), seen=tmp_path / "seen.tif", **it),
        "validate": raster.validate,
    }
    before = names(tmp_path)

    class Enough(Exception):
        pass

    def stop(_):
        raise Enough

    for name, tool in tools.items():
        with pytest.raises(Enough):
            tool(progress=stop)
        assert names(tmp_path) == before, name
        told = []
        tool(progress=told.append)
        assert told and told == sorted(told) and told[-1] == 1, (name, told)
        for file in names(tmp_path):
            if file not in before:
                (tmp_path / file).unlink()


def test_a_function_for_the_progress_cannot_use_the_raster_itself(hills):
    """It would wait for the work that waits for it."""
    raster, other = geotiffy.open(hills), geotiffy.open(hills)
    for use in [raster.stats, raster.close]:
        with pytest.raises(geotiffy.Error, match="is being worked on"):
            raster.stats(progress=lambda _, use=use: use())
    assert raster.stats(progress=lambda _: other.stats()) == raster.stats()


def test_a_result_never_replaces_its_source(hills, tmp_path):
    before = hills.read_bytes()
    raster = geotiffy.open(hills)
    for tool in [
        lambda: raster.convert(hills, overwrite=True),
        lambda: raster.terrain("slope", hills, overwrite=True),
        lambda: geotiffy.merge([hills, hills], hills, overwrite=True),
        lambda: geotiffy.calculate("A", [hills], hills, overwrite=True),
    ]:
        with pytest.raises(geotiffy.Error, match="the file being read"):
            tool()
    assert hills.read_bytes() == before


def test_a_short_name_still_works_from_another_folder(hills, heights, tmp_path, monkeypatch):
    monkeypatch.chdir(tmp_path)
    raster = geotiffy.open("hills.tif")
    (tmp_path / "other").mkdir()
    monkeypatch.chdir(tmp_path / "other")
    assert raster.path == str(hills)
    geotiffy.calculate("A * 2", [raster], "twice.tif")
    assert same(tmp_path / "other" / "twice.tif", heights * 2)
    assert raster.at(WEST + 5, NORTH - 2, crs=32631).values == [0]


def test_live_rasters_are_worked_out_as_they_are_read(hills, heights, tmp_path):
    raster = geotiffy.open(hills)
    raster.terrain("slope", tmp_path / "slope.tif")
    slope = geotiffy.live_terrain("slope", raster)
    assert slope.is_live and not raster.is_live
    assert np.array_equal(slope.read(), geotiffy.open(tmp_path / "slope.tif").read(), equal_nan=True)
    # A live raster reads another, as a tool does.
    steep = geotiffy.live_formula("A * 2 - B", [slope, hills])
    expected = slope.read() * 2 - heights
    assert np.allclose(steep.read(), expected, atol=1e-4, equal_nan=True)
    shade = geotiffy.live_terrain("hillshade", hills, several_sides=True, height=30)
    raster.terrain("hillshade", tmp_path / "shade.tif", several_sides=True, height=30)
    # A file of shades holds whole numbers, and a live one keeps their fractions.
    assert np.allclose(shade.read(), geotiffy.open(tmp_path / "shade.tif").read(), atol=0.5, equal_nan=True)
    assert shade.read().dtype == np.float32

    for it in (slope, steep, shade):
        it.close()

    # Edits that are not saved are read as they are now, and the raster closes with them, so that they can be saved.
    with raster.edit() as edit:
        edit.set(1000, pixel=(7, 5))
        doubled = geotiffy.live_formula("twice * 2", {"twice": edit.view()})
        over = geotiffy.live_terrain("slope", doubled)
        assert doubled.read()[5, 7] == 2000
        edit.save()
    assert raster.read()[5, 7] == 1000
    for closed in (doubled, over):
        with pytest.raises(geotiffy.Error, match="closed"):
            closed.read()

    # It has no file of its own.
    for use in [
        lambda: geotiffy.Layer(slope),
        slope.edit,
        slope.build_overviews,
        lambda: pickle.dumps(slope),
    ]:
        with pytest.raises(geotiffy.Error, match="a live raster has no file of its own"):
            use()
    for wrong, message in [
        (lambda: geotiffy.live_terrain("aspect", hills, percent=True), 'percent belongs to "slope"'),
        (lambda: geotiffy.live_terrain("curvature", hills), "terrain"),
        (lambda: geotiffy.live_formula("A +", [hills]), "at character"),
        (lambda: geotiffy.live_formula("B", {"B": hills}), "single letter"),
    ]:
        with pytest.raises((ValueError, geotiffy.Error), match=message):
            wrong()


def test_terrain_over_a_distance_and_curvatures_are_the_same_in_a_file_live_and_in_a_project(tmp_path):
    # A dome of radius 1000 m on pixels of 5 m, whose mean curvature is 1/1000 everywhere.
    radius, side = 1000.0, 121
    rows, columns = np.mgrid[0:side, 0:side]
    away = np.hypot(columns - side // 2, rows - side // 2) * 5.0
    dome = tmp_path / "dome.tif"
    heights = (np.sqrt(radius**2 - away**2) - 900).astype("float32")
    geotiffy.write(dome, heights, crs=32631, bounds=(500000, 4982000, 500000 + 5 * side, 4982000 + 5 * side))
    raster = geotiffy.open(dome)
    raster.terrain("mean-curvature", tmp_path / "mean.tif", over=25)
    mean = geotiffy.open(tmp_path / "mean.tif")
    assert mean.bands[0].unit == "1/m"
    ring = (away > 50) & (away < 200)
    assert np.allclose(mean.read()[ring], 1 / radius, rtol=0.02)
    for what in ("profile-curvature", "plan-curvature"):
        raster.terrain(what, tmp_path / f"{what}.tif")
    plan = geotiffy.open(tmp_path / "plan-curvature.tif").read()
    assert np.allclose(plan[ring], 1 / away[ring], rtol=0.02)

    # Live, and in a project, it is fitted over the same distance.
    live = geotiffy.live_terrain("mean-curvature", raster, over=25)
    assert np.allclose(live.read(), mean.read(), rtol=1e-5, equal_nan=True)
    near = geotiffy.live_terrain("mean-curvature", raster)
    assert not np.allclose(near.read(), live.read(), rtol=1e-5, equal_nan=True)
    for it in (live, near):
        it.close()
    ground = geotiffy.Layer(dome, visible=False)
    layer = geotiffy.Layer(terrain="mean-curvature", of=ground, over=25)
    assert (layer.name, layer.over) == ("Mean curvature of dome", 25.0)
    path = tmp_path / "bends.geotiffy"
    geotiffy.Project([layer, ground]).save(path)
    [opened, _] = geotiffy.open_project(path).layers
    assert (opened.terrain, opened.over) == ("mean-curvature", 25.0)

    for wrong, error, message in [
        (lambda: raster.terrain("roughness", tmp_path / "no.tif", over=25), ValueError, "over is for all terrains"),
        (lambda: raster.terrain("slope", tmp_path / "no.tif", over=True), TypeError, "a distance in metres"),
        (lambda: raster.terrain("slope", tmp_path / "no.tif", over=1), geotiffy.Error, "less than the side of a pixel"),
        (lambda: geotiffy.Layer(formula="A", of=ground, over=25), ValueError, "over belongs to a terrain"),
    ]:
        with pytest.raises(error, match=message):
            wrong()
    assert not (tmp_path / "no.tif").exists()


def test_what_is_not_ground_is_marked_and_filled_to_bare_ground(tmp_path):
    # Ground that rises 2 m in 100, and on it a building 20 m square and 8 m high.
    columns = np.mgrid[0:80, 0:100][1]
    ground = (0.02 * columns).astype("float32")
    site = ground.copy()
    site[30:50, 40:60] += 8
    place = {"crs": 32631, "bounds": (WEST, NORTH - 80, WEST + 100, NORTH)}
    geotiffy.write(tmp_path / "site.tif", site, **place)
    raster = geotiffy.open(tmp_path / "site.tif")
    raster.not_ground(tmp_path / "mask.tif")
    mask = geotiffy.open(tmp_path / "mask.tif").read()
    assert 380 <= np.count_nonzero(mask == 1) <= 400
    assert np.count_nonzero(mask[30:50, 40:60] == 1) >= 380
    with raster.edit() as edit:
        edited = edit.fill(marked_by=tmp_path / "mask.tif")
        assert 380 <= edited.pixels <= 400
        # Filled from around, the nearer counting more, which is near the plane but not on it.
        assert np.abs(edit.view().read() - ground).max() < 0.2
        edit.save_as(tmp_path / "edited.tif")
        edit.close()

    # The same in one step.
    taken_off = raster.bare_ground(tmp_path / "ground.tif", not_ground=tmp_path / "mask.tif")
    assert taken_off == geotiffy.TakenOff(pixels=edited.pixels, empty=0)
    bare = geotiffy.open(tmp_path / "ground.tif").read()
    assert np.array_equal(bare, geotiffy.open(tmp_path / "edited.tif").read())
    assert raster.bare_ground(tmp_path / "found.tif", record=True) == taken_off
    assert np.array_equal(bare, geotiffy.open(tmp_path / "found.tif").read())
    left = raster.bare_ground(tmp_path / "empty.tif", not_ground=geotiffy.open(tmp_path / "mask.tif"), fill=False)
    assert left.pixels == left.empty == edited.pixels

    # A block with a smooth roof is a building, and one with heights that jump about is not.
    site[5:15, 10:25] += 4 + 2 * np.random.default_rng(1).random((10, 15), dtype="float32")
    geotiffy.write(tmp_path / "both.tif", site, **place)
    both = geotiffy.open(tmp_path / "both.tif")
    both.not_ground(tmp_path / "kinds.tif", kinds=True)
    kinds = geotiffy.open(tmp_path / "kinds.tif").read()
    assert (kinds[33:47, 43:57] == 2).all()
    assert (kinds[6:14, 11:24] == 1).all()
    found = both.bare_ground(tmp_path / "kept.tif", keep_buildings=True)
    assert found == geotiffy.TakenOff(np.count_nonzero(kinds == 1), 0, np.count_nonzero(kinds == 2))
    kept = geotiffy.open(tmp_path / "kept.tif").read()
    assert np.array_equal(kept[33:47, 43:57], site[33:47, 43:57])
    assert np.abs(kept - ground)[:20].max() < 0.3
    marked = both.bare_ground(tmp_path / "marked.tif", not_ground=tmp_path / "kinds.tif", keep_buildings=True)
    assert marked == found

    with pytest.raises(ValueError, match="smoothing is for what is filled"):
        raster.bare_ground(tmp_path / "no.tif", fill=False, smoothing=3)
    with pytest.raises(geotiffy.Error, match="nothing stands out"):
        raster.bare_ground(tmp_path / "no.tif", threshold=10)

    # Every setting reaches the engine.
    raster.not_ground(tmp_path / "other.tif", window=30, slope=30, threshold=3, scalar=0.5, cell=2, record=True)
    made = geotiffy.open(tmp_path / "other.tif").made_by
    assert made is not None and made.tool == "not-ground"
    said = "wider than 60 m is ground, which slopes up to 30 %, 3 m above it and 0.5 times its slope, on cells of 2 m"
    assert made.settings["Not ground"] == said
    for wrong, error, message in [
        (lambda: raster.not_ground(tmp_path / "no.tif", threshold=10), geotiffy.Error, "nothing stands out"),
        (lambda: raster.not_ground(tmp_path / "no.tif", slope=0), geotiffy.Error, "slope of the ground"),
        (lambda: raster.not_ground(tmp_path / "no.tif", window=0), geotiffy.Error, "widest thing on the ground"),
        (
            lambda: raster.not_ground(tmp_path / "no.tif", scalar=-1),
            geotiffy.Error,
            "what the slope of the ground adds",
        ),
        (
            lambda: raster.not_ground(tmp_path / "no.tif", cell=0),
            geotiffy.Error,
            "the size of the cells has to be a number above 0",
        ),
        (lambda: raster.not_ground(tmp_path / "no.tif", window=True), TypeError, "window is a number"),
        (lambda: raster.not_ground(tmp_path / "no.tif", band=2), ValueError, "no band 2"),
        (lambda: raster.not_ground(tmp_path / "no.tif", crs=4326), geotiffy.Error, "on the pixels of the file"),
        (lambda: raster.edit().fill(marked_by=tmp_path / "site.tif", everywhere=True), ValueError, "marked_by"),
    ]:
        with pytest.raises(error, match=message):
            wrong()
    assert not (tmp_path / "no.tif").exists()


def test_distances_are_numbers_of_numpy_too(hills, tmp_path):
    raster = geotiffy.open(hills)
    raster.around("mean", tmp_path / "plain.tif", within=30)
    raster.terrain("slope", tmp_path / "over.tif", over=30)
    for number in (np.float32(30), np.int64(30)):
        raster.around("mean", tmp_path / "mean.tif", within=number, overwrite=True)
        raster.terrain("slope", tmp_path / "slope.tif", over=number, overwrite=True)
        assert same(tmp_path / "mean.tif", geotiffy.open(tmp_path / "plain.tif").read())
        assert same(tmp_path / "slope.tif", geotiffy.open(tmp_path / "over.tif").read())
    for wrong in (True, "30"):
        with pytest.raises(TypeError, match="within is a distance in metres, and not"):
            raster.around("mean", tmp_path / "no.tif", within=wrong)  # type: ignore[arg-type]


def test_what_is_seen_and_the_heights_needed_are_two_files(hills, tmp_path):
    (tmp_path / "sub").mkdir()
    with pytest.raises(ValueError, match="seen and heights_needed name the same file"):
        geotiffy.open(hills).viewshed(
            (501000, 4982500), seen=tmp_path / "x.tif", heights_needed=tmp_path / "sub" / ".." / "x.tif"
        )


def test_a_statistic_around_each_pixel_is_the_same_in_a_file_live_and_in_a_project(hills, heights, tmp_path):
    raster = geotiffy.open(hills)
    # On pixels 10 m wide and 5 m high, 12 m take one column on each side and two rows above and below, but not both.
    offsets = [
        (down, across) for down in range(-2, 3) for across in range(-1, 2) if math.hypot(across * 10, down * 5) <= 12
    ]
    padded = np.pad(heights.astype("float64"), 2, constant_values=np.nan)
    around = np.stack([padded[2 + down : 202 + down, 2 + across : 302 + across] for down, across in offsets])
    with warnings.catch_warnings():
        warnings.simplefilter("ignore", RuntimeWarning)
        expected = {"median": np.nanmedian(around, axis=0), "spread": np.nanstd(around, axis=0)}
    for what, values in expected.items():
        raster.around(what, tmp_path / f"{what}.tif", within=12)
        made = geotiffy.open(tmp_path / f"{what}.tif").read()
        assert np.allclose(made, np.where(np.isnan(heights), np.nan, values), atol=1e-4, equal_nan=True)
        live = geotiffy.live_around(what, raster, within=12)
        assert np.allclose(live.read(), made, rtol=1e-6, equal_nan=True)
        live.close()

    ground = geotiffy.Layer(hills, visible=False)
    layer = geotiffy.Layer(around="median", of=ground, within=12)
    assert (layer.name, layer.around, layer.within) == ("Median of hills", "median", 12.0)
    path = tmp_path / "around.geotiffy"
    geotiffy.Project([layer, ground]).save(path)
    [opened, _] = geotiffy.open_project(path).layers
    assert (opened.around, opened.within, opened.name) == ("median", 12.0, "Median of hills")

    for wrong, error, message in [
        (lambda: raster.around("median", tmp_path / "no.tif", within=True), TypeError, "a distance in metres"),
        (
            lambda: raster.around("median", tmp_path / "no.tif", within=1),
            geotiffy.Error,
            "less than the side of a pixel",
        ),
        (lambda: raster.around("most-common", tmp_path / "no.tif", within=12), geotiffy.Error, "whole numbers"),
        (lambda: raster.around("mode", tmp_path / "no.tif", within=12), ValueError, 'no statistic "mode"'),
        (lambda: geotiffy.Layer(around="mean", of=ground), ValueError, "both need the other"),
        (lambda: geotiffy.Layer(formula="A", of=ground, within=5), ValueError, "both need the other"),
        (lambda: geotiffy.Layer(around="mean", of=ground, within=5, percent=True), ValueError, "belong to a terrain"),
    ]:
        with pytest.raises(error, match=message):
            wrong()
    assert not (tmp_path / "no.tif").exists()


def test_an_index_is_the_formula_of_the_bands_that_play_its_parts(tmp_path):
    rows, columns = np.mgrid[0:50, 0:60]
    bands = np.stack([0.02 + 0.01 * ((37 * band + 3 * columns + 7 * rows) % 89) for band in range(1, 5)]).astype(
        "float32"
    )
    place = {"crs": 32631, "bounds": (500000, 4982000, 500600, 4982500)}
    drone = tmp_path / "drone.tif"
    geotiffy.write(drone, bands, names=["Blue", "Green", "Red", "Near infrared"], **place)
    blue, green, red, nir = bands.astype("float64")
    assert geotiffy.open(drone).bands[3].wavelength is None

    assert geotiffy.index_formula("ndvi", [drone]) == "(A@4 - A@3) / (A@4 + A@3)"
    geotiffy.index("NDVI", [drone], tmp_path / "ndvi.tif")
    assert np.allclose(geotiffy.open(tmp_path / "ndvi.tif").read(), (nir - red) / (nir + red), atol=1e-6)
    geotiffy.index("evi", {"drone": drone}, tmp_path / "evi.tif")
    evi = 2.5 * (nir - red) / (nir + 6 * red - 7.5 * blue + 1)
    assert np.allclose(geotiffy.open(tmp_path / "evi.tif").read(), evi, atol=1e-5)
    # Given bands come first, and a live raster works it out as it is read.
    assert geotiffy.index_formula("ndvi", [drone], bands={"nir": 2}) == "(A@2 - A@3) / (A@2 + A@3)"
    with geotiffy.open(drone) as raster:
        vari = geotiffy.live_formula(geotiffy.index_formula("vari", [raster]), [raster])
        assert np.allclose(vari.read(), (green - red) / (green + red - blue), atol=1e-5, equal_nan=True)
        vari.close()

    # Whole numbers are no reflectance, until a factor makes them so.
    whole = tmp_path / "whole.tif"
    stored = (bands * 10000).astype("uint16")
    geotiffy.write(whole, stored, names=["Blue", "Green", "Red", "NIR"], **place)
    with pytest.raises(geotiffy.Error, match="SAVI supposes reflectance"):
        geotiffy.index("savi", [whole], tmp_path / "savi.tif")
    geotiffy.index("savi", [whole], tmp_path / "savi.tif", reflectance=0.0001)
    _, _, red, nir = stored * 0.0001
    savi = 1.5 * (nir - red) / (nir + red + 0.5)
    assert np.allclose(geotiffy.open(tmp_path / "savi.tif").read(), savi, atol=1e-4)

    for wrong, kind, message in [
        (lambda: geotiffy.index_formula("ndxi", [drone]), ValueError, "an index is one of ndvi"),
        (lambda: geotiffy.index_formula("ndvi", [drone], bands={"infrared": 4}), ValueError, "infrared"),
        (lambda: geotiffy.index_formula("ndvi", [drone], bands={"nir": 9}), geotiffy.Error, '"9" names no band'),
        (lambda: geotiffy.index_formula("ndre", [drone]), geotiffy.Error, "no band says that it is red edge"),
        (lambda: geotiffy.index_formula("ndvi", drone), TypeError, "a list of files"),
    ]:
        with pytest.raises(kind, match=message):
            wrong()


def test_sections_across_a_line_give_the_cut_and_fill_between_two_surfaces_and_draw_them(tmp_path):
    """Ground at 50 m, later lower by 1.6 m in the west and higher by 2.4 m in the east, changing evenly, on pixels of 1 m."""
    middles = np.arange(300) + 0.5
    before = np.full((300, 300), 50, "float32")
    after = (before + (middles - 130) / 50).astype("float32")
    place = {"crs": 32631, "bounds": (WEST, NORTH - 300, WEST + 300, NORTH)}
    geotiffy.write(tmp_path / "before.tif", before, units="m", **place)
    geotiffy.write(tmp_path / "after.tif", after, units="m", **place)
    line = [(WEST + 50, NORTH - 150), (WEST + 250, NORTH - 150)]
    drawing = tmp_path / "sections.dxf"
    surfaces = [tmp_path / "before.tif", geotiffy.open(tmp_path / "after.tif")]

    found = geotiffy.sections(surfaces, line, 20, 60, drawing=drawing)
    # On the ground the line is a little longer than on the map, so the last section lies just beyond 200 m.
    assert len(found.sections) == 12 and found.length == pytest.approx(200 / 0.9996, rel=1e-5)
    assert found.in_metres and found.units == ["m", "m"] and found.crossing == []
    first = found.sections[0]
    assert (first.along, first.x, first.y) == (0, WEST + 50, NORTH - 150)
    # Looking east, the left lies to the north.
    assert first.left == pytest.approx((WEST + 50, NORTH - 120), abs=0.05)
    assert first.offsets[0] == pytest.approx(-30) and first.offsets[-1] == pytest.approx(30)
    assert first.values.shape == (2, len(first.offsets)) == (2, len(first.xs))
    assert first.cut_area == pytest.approx(60 * 1.6, abs=1) and first.fill_area == 0 and first.without_data == 0
    assert first.cut_to_next > 0 and found.sections[-1].cut_to_next is None
    volumes = found.volumes
    assert volumes.cut == pytest.approx(3840 / 0.9996, rel=0.015) and volumes.fill == pytest.approx(
        8640 / 0.9996, rel=0.015
    )
    assert volumes.grid_cut == pytest.approx(volumes.cut, rel=0.015)
    assert volumes.grid_fill == pytest.approx(volumes.fill, rel=0.015)
    assert volumes.net == volumes.fill - volumes.cut
    assert "\n  1\nSection 1 at 0\n" in drawing.read_text()
    with pytest.raises(geotiffy.Error, match="exists"):
        geotiffy.sections(surfaces, line, 20, 60, drawing=drawing)
    geotiffy.sections(surfaces, line, 20, 60, drawing=drawing, overwrite=True)

    # One surface: its heights alone, and none beyond its northern edge.
    near_edge = [(WEST + 50, NORTH - 10), (WEST + 150, NORTH - 10)]
    one = geotiffy.sections([tmp_path / "before.tif"], near_edge, 50, 60)
    assert one.volumes is None and one.sections[0].cut_area is None
    values = one.sections[0].values[0]
    assert math.isnan(values[0]) and values[-1] == 50

    with pytest.raises(geotiffy.Error, match="distance between sections"):
        geotiffy.sections(surfaces, line, 0, 60)
    with pytest.raises(TypeError, match="a list of files"):
        geotiffy.sections(tmp_path / "before.tif", line, 20, 60)
