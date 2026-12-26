"""Edits with undo, against numpy. How well the engine edits is tested there; here it counts that every option reaches it, and
that files and edits end as they should.
"""

import gc
import os
import pickle
import subprocess
import sys
import warnings

import numpy as np
import pytest
from conftest import names, write_polygons

import geotiffy

WEST, NORTH = 500000, 4983000
ROWS, COLUMNS = np.mgrid[0:200, 0:300]


def corners(left, top, right, bottom):
    """Those of a rectangle of pixels in `hills`."""
    west, east = WEST + 10 * left, WEST + 10 * right
    north, south = NORTH - 5 * top, NORTH - 5 * bottom
    return [(west, north), (east, north), (east, south), (west, south)]


def same(one, other):
    return np.array_equal(one, other, equal_nan=True)


@pytest.fixture
def photo(tmp_path):
    """Three bands of whole numbers, without a value for no data."""
    path = tmp_path / "photo.tif"
    pixels = np.random.default_rng(1).integers(10, 200, (3, 60, 80), "uint8")
    geotiffy.write(path, pixels, names=["red", "green", "blue"], metadata={"pilot": "Kim", "flight": "7"})
    return path


def test_each_way_to_say_which_pixels(hills, heights, tmp_path):
    write_polygons(tmp_path / "field.geojson", {"name": "field", "corners": corners(10, 20, 30, 50)})
    rectangle = np.zeros((200, 300), bool)
    rectangle[20:50, 10:30] = True
    one = (ROWS == 5) & (COLUMNS == 7)
    in_degrees = [(3.002, 44.998), (3.01, 44.998), (3.01, 44.992), (3.002, 44.992)]
    near = np.hypot(COLUMNS + 0.5 - 100, ROWS + 0.5 - 60) <= 4
    along = (np.abs(ROWS + 0.5 - 60) <= 4) & (COLUMNS >= 100) & (COLUMNS < 120)
    along |= near | (np.hypot(COLUMNS + 0.5 - 120, ROWS + 0.5 - 60) <= 4)
    spot = (WEST + 1000, NORTH - 300)
    with geotiffy.open(hills).edit() as edit:
        for where, expected in [
            ({"polygons": tmp_path / "field.geojson"}, rectangle),
            ({"outline": corners(10, 20, 30, 50)}, rectangle),
            ({"area": (WEST + 100, NORTH - 250, WEST + 300, NORTH - 100)}, rectangle),
            ({"pixel": (7, 5)}, one),
            ({"line": [spot], "brush": 4}, near),
            ({"line": [spot, (WEST + 1200, NORTH - 300)], "brush": 4}, along),
            ({"everywhere": True}, rectangle | True),
        ]:
            edited = edit.set(1000, **where)
            assert same(edit.view().read(), np.where(expected, 1000, heights)), where
            assert (edited.pixels, edited.values) == (expected.sum(), [1000])
            assert edit.undo() and same(edit.view().read(), heights)
        # The same place in other coordinates, along whose edges a pixel can lie on either side.
        for where in [
            {"outline": in_degrees},
            {"area": (3.002, 44.992, 3.01, 44.998)},
            {"line": [(3.006, 44.995)], "brush": 20},
        ]:
            edited = edit.set(1000, crs=4326, **where)
            place = edit.view().at(3.006, 44.995, crs=4326)
            assert place.values == [1000] and 500 < edited.pixels < 10_000, where
            edit.undo()


def test_pixels_get_a_value_or_lose_their_data(photo):
    pixels = geotiffy.open(photo).read(None)
    with geotiffy.open(photo).edit() as edit:
        edit.set(np.array(4), pixel=(5, 6))
        assert edit.view().read(None)[:, 6, 5].tolist() == [4, 4, 4]
        edit.set(np.array([1, 2, 3]), pixel=np.array([5, 6]))
        assert edit.view().read(None)[:, 6, 5].tolist() == [1, 2, 3]
        edited = edit.set(9, pixel=(5, 6), bands=2)
        assert edited.values == [9] and edit.view().read(None)[:, 6, 5].tolist() == [1, 9, 3]
        edit.set((7, 8), pixel=(5, 6), bands=[3, 1])
        assert edit.view().read(None)[:, 6, 5].tolist() == [8, 9, 7]
        # The file had no way to say that there is no data. 255 is free.
        edited = edit.set(None, pixel=(0, 0))
        assert (edited.new_nodata, edited.has_new_mask, edited.values) == (255, False, [])
        view = edit.view()
        assert view.bands[0].nodata == 255 and np.isnan(view.read(None)[:, 0, 0]).all()
        assert edit.set(np.nan, pixel=(1, 0)).new_nodata is None
        assert np.isnan(edit.view().read(None)[:, 0, 1]).all()
        assert not edit.set(np.nan, pixel=(1, 0)).is_different
        edit.save()
    expected = pixels.copy()
    expected[:, 6, 5] = [8, 9, 7]
    expected[:, 0, :2] = np.nan
    assert same(geotiffy.open(photo).read(None), expected)


def test_a_mask_hides_pixels_when_no_value_is_free(tmp_path):
    values = np.arange(256, dtype="uint8").reshape(16, 16)
    geotiffy.write(tmp_path / "full.tif", values)
    with geotiffy.open(tmp_path / "full.tif") as raster, raster.edit() as edit:
        edited = edit.set(None, pixel=(3, 0))
        assert (edited.new_nodata, edited.has_new_mask) == (None, True)
        edit.save()
        assert raster.has_mask and np.argwhere(np.isnan(raster.read())).tolist() == [[0, 3]]


def test_pixels_are_filled_from_around(hills, heights):
    gaps = np.isnan(heights)
    even = (3 * COLUMNS + 7 * ROWS) * 0.25
    with geotiffy.open(hills).edit() as edit:
        edited = edit.fill(everywhere=True)
        whole = edit.view().read()
        assert edited.pixels == gaps.sum() and not np.isnan(whole).any() and same(whole[~gaps], heights[~gaps])
        edit.undo()
        edit.fill(everywhere=True, smooth=10)
        smooth = edit.view().read()
        assert not same(smooth, whole) and same(smooth[~gaps], heights[~gaps])
        edit.undo()
        edited = edit.fill(everywhere=True, distance=2)
        near = edit.view().read()
        assert edited.out_of_reach == np.isnan(near).sum() > 0 and np.abs(near - whole)[20, 50] < 2
        edit.undo()
        # A mistake is gone with the pixels around it, while only its gaps can be filled too.
        edit.set(9000, outline=corners(100, 100, 110, 110))
        edit.set(None, pixel=(105, 105))
        edit.fill(outline=corners(98, 98, 112, 112), only_gaps=True)
        assert edit.view().read()[105, 105] == 9000
        edit.fill(outline=corners(98, 98, 112, 112))
        repaired = edit.view().read()[95:115, 95:115]
        assert np.abs(repaired - even[95:115, 95:115]).max() < 10
        edit.close()


def test_pixels_are_worked_out_from_what_they_were(photo, hills, heights):
    part = corners(100, 100, 140, 130)
    with geotiffy.open(hills).edit() as edit:
        edit.add(-0.5, outline=part)
        edit.multiply(2, outline=part)
        expected = heights.copy()
        expected[100:130, 100:140] = (heights[100:130, 100:140] - 0.5) * 2
        assert same(edit.view().read(), expected)
        edit.undo()
        edit.undo()
        edit.set(1000, pixel=(120, 120))
        edit.smooth(3, outline=part)
        smooth = edit.view().read()
        assert heights[120, 120] < smooth[120, 120] < 500 and smooth[120, 122] > heights[120, 122] + 1
        assert same(smooth[:100], heights[:100]) and smooth[120, 130] == pytest.approx(heights[120, 130])
        edit.undo()
        edit.undo()
        # A building, levelled to the ground beside it: a plane through those pixels, or the lowest of them.
        building = corners(110, 110, 120, 120)
        edit.set(1000, outline=building)
        rows, columns = np.mgrid[109:121, 109:121]
        ring = np.ones((12, 12), bool)
        ring[1:11, 1:11] = False
        around = heights[109:121, 109:121][ring]
        a, b, c = np.linalg.lstsq(
            np.stack([np.ones(around.size), columns[ring] + 0.5, rows[ring] + 0.5], axis=1), around, rcond=None
        )[0]
        edited = edit.level(outline=building)
        assert edited.pixels == 100
        plane = a + b * (columns[1:11, 1:11] + 0.5) + c * (rows[1:11, 1:11] + 0.5)
        assert np.allclose(edit.view().read()[110:120, 110:120], plane, atol=1e-3)
        edit.undo()
        edit.level("lowest", outline=building)
        assert (edit.view().read()[110:120, 110:120] == around.min()).all()
        with pytest.raises(ValueError, match='not "flat"'):
            edit.level("flat", outline=building)  # type: ignore[arg-type]
        edit.close()
    with geotiffy.open(photo).edit() as edit:
        pixels = edit.view().read(None)
        edited = edit.add((100, 0, -100), everywhere=True)
        assert edited.cut_off == (pixels[0] > 155).sum() + (pixels[2] < 100).sum()
        expected = np.clip(pixels + np.array([100, 0, -100])[:, None, None], 0, 255)
        assert same(edit.view().read(None), expected)
        edit.undo()
        edit.multiply((1, 0.5), everywhere=True, bands=(1, 2))
        assert np.abs(edit.view().read(2) - pixels[1] / 2).max() <= 0.5
        edit.close()


def test_pixels_are_copied_from_another_file_and_meet_the_heights_at_the_edge(hills, heights, tmp_path):
    lower = tmp_path / "lower.tif"
    with geotiffy.open(hills).edit() as edit:
        edit.add(-2, everywhere=True)
        edit.save_as(lower)
    building = corners(110, 110, 120, 120)
    with geotiffy.open(hills).edit() as edit:
        edited = edit.copy_from(lower, outline=building)
        assert (edited.pixels, edited.out_of_reach, edited.shifted) == (100, 0, [])
        expected = heights.copy()
        expected[110:120, 110:120] -= 2
        assert np.allclose(edit.view().read(), expected, atol=1e-4, equal_nan=True)
        edit.undo()
        edited = edit.copy_from(str(lower), copy_bands=1, meet_edge=True, outline=building)
        assert edited.shifted == [pytest.approx(2, abs=1e-4)]
        assert np.allclose(edit.view().read(), heights, atol=1e-4, equal_nan=True)
        with pytest.raises(geotiffy.Error, match="no band 2"):
            edit.copy_from(lower, copy_bands=2, outline=building)
        edit.undo()
        # Its own offset counts: the copy meets heights 100 higher.
        edit.describe(offset=100)
        assert edit.copy_from(lower, meet_edge=True, outline=building).shifted == [pytest.approx(102, abs=1e-4)]
        edit.close()


def test_bands_are_copied_by_their_numbers_or_as_asked_and_classes_from_the_nearest_pixel(tmp_path):
    place = {"crs": 32631, "bounds": (500000, 4982400, 500800, 4983000)}
    pixels = np.random.default_rng(2).integers(10, 200, (3, 60, 80), "uint8")
    own, other = tmp_path / "own.tif", tmp_path / "other.tif"
    geotiffy.write(own, pixels, **place)
    geotiffy.write(other, pixels[::-1].copy(), **place)
    with geotiffy.open(own).edit() as edit:
        edit.copy_from(other, everywhere=True)
        assert same(edit.view().read(None), pixels[::-1])
        edit.copy_from(other, copy_bands=(3, 2, 1), everywhere=True)
        assert same(edit.view().read(None), pixels)
        edit.close()
    # A ramp on pixels of 7 m copied into classes: each takes the pixel of the ramp under its middle, as it is, rounded.
    classes = np.where((ROWS[:60, :80] // 4 + COLUMNS[:60, :80] // 4) % 2 == 0, 10, 200).astype("uint8")
    own, other = tmp_path / "classes.tif", tmp_path / "ramp.tif"
    geotiffy.write(own, classes, **place)
    west, _, _, north = place["bounds"]
    ramp = (0.5 * COLUMNS[:60, :80] + 3.3 * ROWS[:60, :80]).astype("float32")
    geotiffy.write(other, ramp, crs=32631, bounds=(west, north - 60 * 7, west + 80 * 7, north))
    with geotiffy.open(own).edit() as edit:
        edit.copy_from(other, everywhere=True)
        copied = edit.view().read()
        edit.close()
    rows, columns = (ROWS[:60, :80] * 10 + 5) // 7, (COLUMNS[:60, :80] * 10 + 5) // 7
    covered = (rows < 60) & (columns < 80)
    nearest = ramp[np.minimum(rows, 59), np.minimum(columns, 79)]
    assert same(copied[covered], np.floor(nearest[covered] + 0.5))
    assert same(copied[~covered], classes[~covered])


def test_spikes_are_found_and_filled_from_around_in_one_band(hills, heights, photo, tmp_path):
    spiky = tmp_path / "spiky.tif"
    with geotiffy.open(hills).edit() as edit:
        edit.add(20, pixel=(150, 100))
        edit.add(-30, pixel=(250, 150))
        edit.save_as(spiky)
    # Within 12 m lie the pixels up to one column and two rows away.
    with geotiffy.open(spiky).edit() as edit:
        assert edit.find_spikes(within=12, by=5, everywhere=True) == [(150, 100), (250, 150)]
        assert edit.find_spikes(within=12, by=5, outline=corners(200, 100, 300, 200)) == [(250, 150)]
        assert edit.find_spikes(within=12.0, by=25, everywhere=True) == [(250, 150)]
        assert not edit.can_undo
        edited = edit.fill_spikes(within=12, by=5, everywhere=True)
        assert (edited.pixels, edited.out_of_reach) == (2, 0)
        filled = edit.view().read()
        # As far as filling reaches by itself.
        edit.undo()
        for pixel in [(150, 100), (250, 150)]:
            edit.fill(distance=100, pixel=pixel)
        assert same(edit.view().read(), filled)
        assert np.allclose(filled, heights, atol=1, equal_nan=True)
        with pytest.raises(TypeError, match="by is a number"):
            edit.find_spikes(within=12, by="5", everywhere=True)
        with pytest.raises(geotiffy.Error, match="above 0"):
            edit.fill_spikes(within=12, by=0, everywhere=True)
        # The height is in what the band means.
        edit.undo()
        edit.undo()
        edit.describe(scale=2)
        assert edit.find_spikes(within=12, by=30, everywhere=True) == [(150, 100), (250, 150)]
        edit.close()
    with geotiffy.open(photo).edit() as edit:
        with pytest.raises(geotiffy.Error, match="one band at a time"):
            edit.find_spikes(within=12, by=50, everywhere=True)
        assert isinstance(edit.find_spikes(within=12, by=50, bands=2, everywhere=True), list)
        edit.close()


def test_smoothing_keeps_edges_alike_on_pixels_of_any_shape_and_within_a_limit(tmp_path):
    rows, columns = np.mgrid[0:120, 0:160]
    noise = ((columns * 7919 + rows * 104729) % 1000) / 1000 - 0.5
    roof = np.where((columns >= 60) & (columns < 100) & (rows >= 40) & (rows < 80), 3.0, 0.0)
    ground = (0.02 * columns + 0.01 * rows + 0.2 * noise + roof).astype("float32")
    # Pixels 10 m wide and 5 m high, and the same ground turned, with pixels 5 m wide and 10 m high.
    wide, tall = tmp_path / "wide.tif", tmp_path / "tall.tif"
    geotiffy.write(wide, ground, crs=32631, bounds=(500000, 4982000, 501600, 4982600))
    geotiffy.write(tall, np.ascontiguousarray(ground.T), crs=32631, bounds=(500000, 4982000, 500600, 4983600))

    def smoothed(path, **options):
        with geotiffy.open(path).edit() as edit:
            edit.smooth_keeping_edges(20, everywhere=True, **options)
            result = edit.view().read()
            edit.close()
        return result

    kept = smoothed(wide, within=3, rounds=4)
    assert np.allclose(kept, smoothed(tall, within=3, rounds=4).T, atol=1e-4)
    assert not np.allclose(kept, ground, atol=1e-2)
    assert not np.allclose(kept, smoothed(wide, within=1, rounds=4), atol=1e-3)
    assert not np.allclose(kept, smoothed(wide, within=3, rounds=1), atol=1e-3)
    # The limit is in what the band means.
    with geotiffy.open(wide).edit() as edit:
        edit.describe(scale=2)
        before = edit.view().read()
        edit.smooth_keeping_edges(20.0, at_most=0.05, everywhere=True)
        moved = np.abs(edit.view().read() - before)
        assert 0.04 < moved.max() <= 0.05 + 1e-5
        with pytest.raises(TypeError, match="edges is a number"):
            edit.smooth_keeping_edges("20", everywhere=True)
        with pytest.raises(ValueError, match="from 1 on"):
            edit.smooth_keeping_edges(20, within=0, everywhere=True)
        with pytest.raises(geotiffy.Error, match="90 degrees"):
            edit.smooth_keeping_edges(95, everywhere=True)
        edit.close()


def test_steps_are_undone_and_redone(hills, heights, tmp_path):
    with geotiffy.open(hills) as raster, raster.edit() as edit:
        assert not edit.undo() and not edit.redo()
        assert (edit.can_undo, edit.can_redo, edit.has_unsaved) == (False, False, False)
        edit.set(1, pixel=(0, 0))
        edit.set(2, pixel=(0, 0))
        assert (edit.can_undo, edit.can_redo, edit.has_unsaved) == (True, False, True)
        assert edit.undo() and edit.view().read()[0, 0] == 1
        assert edit.can_redo and edit.redo() and edit.view().read()[0, 0] == 2
        # Also after saving.
        edit.save()
        assert raster.read()[0, 0] == 2 and edit.can_undo and not edit.has_unsaved
        assert edit.save(keep_old=True) is None and names(tmp_path) == ["hills.tif"]
        assert edit.undo() and edit.undo() and edit.has_unsaved
        edit.save()
        assert same(raster.read(), heights)


def test_a_view_shows_the_edits_to_every_tool(hills, heights, tmp_path):
    raster = geotiffy.open(hills)
    with raster.edit() as edit:
        edit.set(1000, outline=corners(0, 0, 10, 10))
        view = edit.view()
        edited = np.where((ROWS < 10) & (COLUMNS < 10), 1000, heights)
        # It stays as it is.
        edit.set(5000, everywhere=True)
        assert view.path == raster.path and "with edits" in repr(view)
        for _ in range(2):
            assert view.at(WEST + 5, NORTH - 2, crs=32631).values == [1000]
            assert view.at(3.0001, 45.0003, crs=4326).values == [1000]
        assert view.stats().highest == 1000 and raster.stats().highest == np.nanmax(heights)
        assert view.profile([(WEST, NORTH - 2), (WEST + 90, NORTH - 2)]).values.min() == 1000
        assert not np.array_equal(view.picture(100), raster.picture(100))
        # Also where it is one of several files.
        assert raster.volume(against=view).below > 0 == raster.volume(against=raster).below
        assert len(raster.zones(zones=view)) == len(np.unique(edited[~np.isnan(edited)]))
        result = tmp_path / "result.tif"
        geotiffy.calculate("hills * 2", [view], result)
        assert same(geotiffy.open(result).read(), edited * 2)
        geotiffy.calculate("now - before", {"now": view, "before": raster}, result, overwrite=True)
        assert geotiffy.open(result).stats().highest == 1000
        for tool in [geotiffy.merge, geotiffy.stack]:
            tool([raster, view], result, overwrite=True)
            assert same(geotiffy.open(result).read(None)[-1], edited)
        view.convert(result, overwrite=True)
        assert same(geotiffy.open(result).read(), edited)
        with pytest.raises(geotiffy.Error, match="the file being read"):
            view.convert(hills, overwrite=True)
        for refused in [view.edit, view.validate, view.build_overviews, lambda: pickle.dumps(view)]:
            with pytest.raises(geotiffy.Error, match="save them first"):
                refused()
        edit.close()
        for use in [view.read, lambda: geotiffy.calculate("A", [view], tmp_path / "no.tif")]:
            with pytest.raises(geotiffy.Error, match="closed"):
                use()
    assert same(raster.read(), heights)


def test_saving_replaces_the_file_in_one_step(hills, heights, tmp_path):
    before = hills.read_bytes()
    raster = geotiffy.open(hills)
    edit = raster.edit()
    edit.set(7, pixel=(0, 0))
    view = edit.view()
    other = edit.view()
    assert hills.read_bytes() == before
    told = []
    assert edit.save(keep_old=True, progress=told.append) == str(tmp_path / "hills.old.tif")
    assert told == sorted(told) and told[-1] == 1
    assert (tmp_path / "hills.old.tif").read_bytes() == before
    assert raster.read()[0, 0] == 7 and raster.file_size == hills.stat().st_size
    for closed in (view, other):
        with pytest.raises(geotiffy.Error, match="closed"):
            closed.read()
    # The raster it began with can have been closed.
    raster.close()
    edit.set(8, pixel=(0, 0))
    assert edit.save() is None
    assert geotiffy.open(hills).read()[0, 0] == 8
    with pytest.raises(geotiffy.Error, match="closed"):
        raster.read()
    edit.set(9, pixel=(0, 0))
    edit.save_as(tmp_path / "new.tif")
    with pytest.raises(geotiffy.Error, match="exists already"):
        edit.save_as(tmp_path / "new.tif")
    edit.save_as(tmp_path / "new.tif", overwrite=True)
    assert geotiffy.open(tmp_path / "new.tif").read()[0, 0] == 9
    assert geotiffy.open(hills).read()[0, 0] == 8 and edit.has_unsaved
    edit.close()
    assert names(tmp_path) == ["hills.old.tif", "hills.tif", "new.tif"]


def test_a_file_that_changed_meanwhile_is_not_overwritten(hills, heights):
    with geotiffy.open(hills) as raster, raster.edit() as one, raster.edit() as other:
        one.set(1, pixel=(0, 0))
        one.save()
        with pytest.raises(geotiffy.Error, match="has changed the file"):
            other.set(2, pixel=(0, 0))
        assert raster.read()[0, 0] == 1


def test_what_a_file_says_about_itself_is_changed(photo):
    raster = geotiffy.open(photo)
    with raster.edit() as edit:
        assert edit.describe(
            crs=32631,
            nodata=0,
            names=["R", None, "B"],
            units=["m", "ft", None],
            scale=0.5,
            offset=[None, 10, -1],
            metadata={"pilot": "Ada", "flight": None, "camera": "X5"},
        )
        assert not edit.describe(names=["R", None, None]) and not edit.describe()
        edit.save()
    assert raster.crs.epsg == 32631 and raster.metadata == {"pilot": "Ada", "camera": "X5"}
    found = [(band.name, band.unit, band.scale, band.offset, band.nodata) for band in raster.bands]
    assert found == [("R", "m", 0.5, 0, 0), ("green", "ft", 0.5, 10, 0), ("B", None, 0.5, -1, 0)]
    with raster.edit() as edit:
        edit.describe(units="m", nodata=None)
        view = edit.view()
        assert [band.unit for band in view.bands] == ["m", "m", "m"] and view.bands[0].nodata is None
        edit.undo()
        assert edit.view().bands[0].nodata == 0
        with pytest.raises(geotiffy.Error, match="no entry flight"):
            edit.describe(metadata={"flight": None})


def test_a_new_value_for_no_data_can_go_into_the_pixels(hills, heights):
    with geotiffy.open(hills).edit() as edit:
        edit.describe(nodata=-1)
        assert (edit.view().read()[20:40, 50:90] == -9999).all()
        edit.undo()
        edit.describe(nodata=-1, replace_nodata=True)
        view = edit.view()
        assert same(view.read(), heights) and (view.read(raw=True)[20:40, 50:90] == -1).all()
        edit.close()


def test_mistakes_are_refused_and_change_nothing(hills, photo, tmp_path):
    here = {"pixel": (0, 0)}
    with geotiffy.open(hills).edit() as edit:
        for call, error, message in [
            (lambda: edit.set(1), ValueError, "say which pixels"),
            (lambda: edit.set(1, everywhere=False), ValueError, "say which pixels"),
            (lambda: edit.set(1, pixel=(0, 0), everywhere=True), ValueError, "say which pixels"),
            (lambda: edit.set(1, pixl=(0, 0)), TypeError, r"set\(\) got an unexpected keyword argument 'pixl'"),
            (lambda: edit.set(1, pixel=(300, 0)), geotiffy.Error, "outside the file"),
            (lambda: edit.set(1, pixel=(-1, 0)), ValueError, "negative"),
            (lambda: edit.set(1, line=[(WEST, NORTH)]), ValueError, "brush"),
            (lambda: edit.set(1, brush=5, **here), ValueError, "brush"),
            (lambda: edit.set(1, line=[(WEST, NORTH)], brush=0), geotiffy.Error, "radius above 0"),
            (lambda: edit.set(1, outline=corners(0, 0, 5, 5)[:2]), ValueError, "3 corners or more"),
            (lambda: edit.set(1, crs=4326, **here), ValueError, "there is none"),
            (lambda: edit.set(1, polygons="missing.geojson"), geotiffy.Error, "cannot use the polygons"),
            (lambda: edit.set(1, bands=2, **here), geotiffy.Error, "no band 2"),
            (lambda: edit.set(1, bands=0, **here), ValueError, "counted from 1"),
            (lambda: edit.set(1, bands=[], **here), ValueError, "no band is asked for"),
            (lambda: edit.set([], **here), ValueError, "no value"),
            (lambda: edit.set("15", **here), TypeError, "not a text"),
            (lambda: edit.describe(metadata={"pilot": ""}), geotiffy.Error, "cannot keep the text of pilot"),
            (lambda: edit.set((1, 2), **here), geotiffy.Error, "2 values are given for 1 bands"),
            (lambda: edit.set(-9999, **here), geotiffy.Error, "stands for no data"),
            (lambda: edit.add(np.nan, **here), geotiffy.Error, "not a number"),
            (lambda: edit.fill(distance=0, **here), ValueError, "from 1 on"),
            (lambda: edit.fill(distance=1001, **here), geotiffy.Error, "1 to 1000"),
            (lambda: edit.smooth(51, **here), geotiffy.Error, "1 to 50"),
            (lambda: edit.describe(replace_nodata=True), ValueError, "replace_nodata needs"),
            (lambda: edit.describe(nodata=None, replace_nodata=True), ValueError, "replace_nodata needs"),
            (lambda: edit.describe(names="height"), TypeError, "a list"),
            (lambda: edit.describe(scale=0), geotiffy.Error, "other than 0"),
            (lambda: edit.describe(offset=(1, 2)), ValueError, "2 entries, and the file has 1 bands"),
        ]:
            with pytest.raises(error, match=message):
                call()
        assert not edit.can_undo and not edit.has_unsaved
    with geotiffy.open(photo).edit() as edit:
        with pytest.raises(geotiffy.Error, match="cannot hold 300"):
            edit.set(300, **here)
        with pytest.raises(ValueError, match="all values are missing or none"):
            edit.set((1, np.nan, 3), **here)


def test_leaving_unsaved_edits_is_told(hills, heights, tmp_path):
    raster = geotiffy.open(hills)

    def leaves(*work):
        with warnings.catch_warnings(record=True) as told:
            warnings.simplefilter("always")
            with raster.edit() as edit:
                for step in work:
                    step(edit)
            with pytest.raises(geotiffy.Error, match="closed"):
                edit.undo()
            # It can be closed again.
            edit.close()
        assert all(it.category is geotiffy.UnsavedEdits and it.filename == __file__ for it in told)
        return len(told)

    def change(edit):
        edit.set(5, pixel=(0, 0))

    def same_again(edit):
        edit.describe(nodata=-9999)

    def save_as(edit):
        edit.save_as(tmp_path / "new.tif", overwrite=True)

    assert leaves(change) == 1
    assert leaves() == leaves(change, geotiffy.Editing.undo) == leaves(change, geotiffy.Editing.close) == 0
    assert leaves(change, save_as) == leaves(change, save_as, same_again) == 0
    assert leaves(change, save_as, lambda edit: edit.set(6, pixel=(0, 0))) == 1
    assert leaves(change, save_as, lambda edit: edit.describe(units="m")) == 1
    assert leaves(change, lambda edit: edit.set(6, pixel=(0, 0)), save_as, geotiffy.Editing.undo) == 1
    with warnings.catch_warnings():
        # An error is enough to know.
        warnings.simplefilter("error")
        with pytest.raises(KeyError), raster.edit() as edit:
            change(edit)
            raise KeyError
    assert same(raster.read(), heights)
    assert leaves(change, geotiffy.Editing.save) == 0


@pytest.mark.parametrize(
    "compression, layout, lost",
    [
        ("jpeg", "tiles", ["the file is stored as JPEG or WebP"]),
        # It is written anew, and stays so.
        ("deflate", "cog", []),
        ("webp-lossless", "tiles", []),
        ("webp", "tiles", ["the file is stored as JPEG or WebP"]),
        ("jpeg", "cog", ["the file is stored as JPEG or WebP", "the file is not cloud-optimized"]),
    ],
)
@pytest.mark.parametrize("is_new", [False, True])
def test_saving_tells_what_a_file_loses(tmp_path, recwarn, compression, layout, lost, is_new):
    photo = np.random.default_rng(1).integers(0, 255, (3, 600, 600), "uint8")
    path = tmp_path / "photo.tif"
    geotiffy.write(path, photo, compression=compression, layout=layout)
    with geotiffy.open(path).edit() as edit:
        edit.set((255, 0, 0), area=(10, -40, 30, -20))
        if is_new:
            edit.save_as(tmp_path / "new.tif")
        else:
            edit.save()
    starts = [what.replace("the file", "the new file") if is_new else what for what in lost]
    assert all(str(it.message).startswith(what) for it, what in zip(recwarn, starts, strict=True))
    assert all((it.category, it.filename) == (geotiffy.LossySave, __file__) for it in recwarn)


def test_other_kinds_of_file_are_saved_as_new_ones(tmp_path):
    path = tmp_path / "map.asc"
    path.write_text("ncols 2\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 1\n1 2\n3 4\n")
    with geotiffy.open(path).edit() as edit:
        edit.set(9, pixel=(1, 0))
        with pytest.raises(geotiffy.Error, match="save it as a new file"):
            edit.save()
        edit.save_as(tmp_path / "new.tif")
    assert geotiffy.open(tmp_path / "new.tif").read().tolist() == [[1, 9], [3, 4]]


def test_work_that_is_stopped_changes_nothing(hills, heights, tmp_path):
    raster = geotiffy.open(hills)
    before = hills.read_bytes()

    class Enough(Exception):
        pass

    def stop(_):
        raise Enough

    with raster.edit() as edit:
        for work in [
            lambda: edit.set(1, everywhere=True, progress=stop),
            lambda: edit.fill(everywhere=True, progress=stop),
            lambda: edit.add(1, everywhere=True, progress=stop),
            lambda: edit.multiply(2, everywhere=True, progress=stop),
            lambda: edit.smooth(2, everywhere=True, progress=stop),
            lambda: edit.describe(nodata=-1, replace_nodata=True, progress=stop),
        ]:
            with pytest.raises(Enough):
                work()
            assert not edit.can_undo
        edit.set(1, pixel=(0, 0))
        for work in [lambda: edit.save(progress=stop), lambda: edit.save_as(tmp_path / "no.tif", progress=stop)]:
            with pytest.raises(Enough):
                work()
            assert edit.has_unsaved and raster.read()[0, 0] == 0
        # The edits that are being made cannot be used by the function that is told how far they are.
        with pytest.raises(geotiffy.Error, match="is being worked on"):
            edit.set(2, everywhere=True, progress=lambda _: edit.undo())
        edit.undo()
    assert hills.read_bytes() == before and names(tmp_path) == ["hills.tif"]


def test_temporary_files_go_with_the_edits(hills, tmp_path):
    """Also when a script ends without closing them, or fails."""
    folder = tmp_path / "temporary"
    folder.mkdir()
    script = """
import os, sys, geotiffy
raster = geotiffy.open(sys.argv[1])
edit = raster.edit()
edit.set(5, everywhere=True)
view = edit.view()
assert view.read()[0, 0] == 5
assert len(os.listdir(sys.argv[2])) == 1
"""
    endings = ["", "raise SystemExit(0)", "edit.itself = edit", "edit.close()\nassert os.listdir(sys.argv[2]) == []"]
    # The view is in use when everything goes.
    endings.append("del edit\nimport gc\ngc.collect()\nview.close()\ndel view\nassert os.listdir(sys.argv[2]) == []")
    for ending in endings:
        environment = {**os.environ, "TMP": str(folder), "TEMP": str(folder), "TMPDIR": str(folder)}
        command = [sys.executable, "-c", script + ending, str(hills), str(folder)]
        done = subprocess.run(command, cwd=tmp_path, env=environment, capture_output=True, text=True, timeout=60)
        assert done.returncode == 0, ending + done.stderr
        assert names(folder) == [], ending


def test_a_view_outlives_the_edits_that_are_forgotten(hills):
    edit = geotiffy.open(hills).edit()
    edit.set(5, everywhere=True)
    view = edit.view()
    del edit
    gc.collect()
    with pytest.raises(geotiffy.Error, match="closed"):
        view.read()
