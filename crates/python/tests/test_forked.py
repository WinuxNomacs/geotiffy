"""On Linux, Python's `multiprocessing` and many background workers copy ("fork") a process that is already running."""

import gc
import json
import os
import signal
import subprocess
import sys
import time
import warnings
from functools import partial
from pathlib import Path

import numpy as np
import pytest
from conftest import names

import geotiffy

pytestmark = pytest.mark.skipif(not hasattr(os, "fork"), reason="this system cannot fork")


@pytest.fixture
def source(tmp_path):
    path = tmp_path / "source.tif"
    values = np.random.default_rng(1).random((1500, 1500), dtype="float32")
    geotiffy.write(path, values, crs=32631, bounds=(500000, 4981500, 501500, 4983000))
    return path


def in_forks(work, count=4, seconds=30):
    """Runs work in forked processes, and returns what each ended with: 0 when it went well, `None` when it hung."""
    processes = []
    for number in range(count):
        with warnings.catch_warnings():
            # Python warns that threads are running, which is what this is about.
            warnings.simplefilter("ignore", DeprecationWarning)
            process = os.fork()
        if process == 0:
            try:
                work(number)
                os._exit(0)
            except BaseException as error:
                print(repr(error), file=sys.stderr, flush=True)
                os._exit(1)
        processes.append(process)
    codes = dict.fromkeys(processes)
    end = time.monotonic() + seconds
    while None in codes.values() and time.monotonic() < end:
        for process in [process for process, code in codes.items() if code is None]:
            ended, status = os.waitpid(process, os.WNOHANG)
            if ended:
                codes[process] = os.waitstatus_to_exitcode(status)
        time.sleep(0.02)
    for process in [process for process, code in codes.items() if code is None]:
        os.kill(process, signal.SIGKILL)
        os.waitpid(process, 0)
    return list(codes.values())


def test_a_fork_converts_after_its_parent_did(tmp_path, source):
    geotiffy.open(source).convert(tmp_path / "parent.tif", crs=4326)
    expected = geotiffy.open(tmp_path / "parent.tif").read()

    def work(number):
        result = tmp_path / f"{number}.tif"
        geotiffy.open(source).convert(result, crs=4326)
        assert np.array_equal(geotiffy.open(result).read(), expected, equal_nan=True)

    assert in_forks(work) == [0, 0, 0, 0]
    # The parent still has its own threads.
    geotiffy.open(source).convert(tmp_path / "after.tif", crs=4326)


def test_a_fork_calculates_after_its_parent_did(tmp_path, source):
    # Threads of its own read the coordinate system first in the fork, then the thread that forked reads it again.
    geotiffy.calculate("A * 2", [source], tmp_path / "parent.tif")

    def work(number):
        result = tmp_path / f"{number}.tif"
        geotiffy.calculate("A * 2", [source], result)
        assert geotiffy.open(result).stats().highest == pytest.approx(2 * geotiffy.open(source).stats().highest)

    assert in_forks(work) == [0, 0, 0, 0]


def test_a_fork_works_out_a_viewshed_after_its_parent_did(source):
    # GDAL works it out on threads of a pool of its own, and the engine waits for them.
    eye = (500750.5, 4982250.5)
    expected = geotiffy.open(source).viewshed(eye, as_far_as=300).seen_area

    def work(_):
        assert geotiffy.open(source).viewshed(eye, as_far_as=300).seen_area == expected

    assert in_forks(work) == [0, 0, 0, 0]
    assert geotiffy.open(source).viewshed(eye, as_far_as=300).seen_area == expected


def test_a_fork_decodes_jpeg_2000_after_its_parent_did():
    # Several tiles are decoded at once, on threads of the engine.
    path = Path(__file__).parents[2] / "core" / "tests" / "data" / "decoded" / "colours.jp2"
    expected = geotiffy.open(path).read(None, raw=True)

    def work(_):
        assert np.array_equal(geotiffy.open(path).read(None, raw=True), expected)

    assert in_forks(work) == [0, 0, 0, 0]


def test_a_file_opened_before_a_fork_is_refused_in_it(source):
    raster = geotiffy.open(source)

    def work(_):
        with pytest.raises(geotiffy.Error, match="open it again"):
            raster.read()

    assert in_forks(work, count=1) == [0]
    assert raster.read().shape == (1500, 1500)


def test_an_unfinished_file_is_left_to_the_process_that_began_it(tmp_path):
    path = tmp_path / "new.tif"
    ones = np.ones((600, 600), "uint8")
    held = [geotiffy.create(path, dtype="uint8", width=600, height=600)]
    held[0].write(ones)

    def work(_):
        with pytest.raises(geotiffy.Error, match="before this process was forked"):
            held[0].write(ones)
        held[0].give_up()
        # Nothing else holds it: the copy ends here.
        held.clear()

    assert in_forks(work, count=2) == [0, 0]
    held[0].finish()
    assert np.array_equal(geotiffy.open(path).read(), ones)
    assert names(tmp_path) == ["new.tif"]


def test_edits_are_left_to_the_process_that_made_them(tmp_path, source, monkeypatch):
    folder = tmp_path / "temporary"
    folder.mkdir()
    monkeypatch.setenv("TMPDIR", str(folder))
    raster = geotiffy.open(source)
    held = [raster.edit()]
    held[0].set(5, everywhere=True)
    held.append(held[0].view())
    temporary = names(folder)
    assert temporary

    def work(_):
        edit, view = held
        for use in [edit.undo, edit.save, view.read, partial(edit.set, 6, pixel=(0, 0))]:
            with pytest.raises(geotiffy.Error, match="before this process was forked"):
                use()
        edit.close()
        # Nothing else holds them: the copies end here.
        held.clear()
        del edit, view
        gc.collect()
        # It can make its own.
        with geotiffy.open(source).edit() as own:
            own.set(7, everywhere=True)
            assert own.view().stats().highest == 7
            own.undo()

    assert in_forks(work, count=2) == [0, 0]
    assert names(folder) == temporary
    edit, view = held
    assert view.stats().lowest == 5
    edit.save()
    assert raster.stats().lowest == 5
    edit.close()
    assert names(folder) == []


def test_the_flow_of_a_layer_is_left_to_the_process_that_worked_it_out(source):
    held = [geotiffy.open(source).flow_field()]
    at = (500750.5, 4982250.5)
    expected = held[0].drains_to(at, snap=20).pixels

    def work(_):
        with pytest.raises(geotiffy.Error, match="before this process was forked"):
            held[0].drains_to(at)
        # Nothing else holds it: the copy ends here.
        held.clear()
        gc.collect()
        # It can work out its own.
        assert geotiffy.open(source).flow_field().drains_to(at, snap=20).pixels == expected

    assert in_forks(work, count=2) == [0, 0]
    assert held[0].drains_to(at, snap=20).pixels == expected


def test_a_fork_downloads_tiles_after_its_parent_did(tmp_path, tiles):
    basemap = geotiffy.Basemap("Mine", tiles.url)

    def draw(west):
        view = (west, 5000000, west + 100000, 5100000)
        return geotiffy.Project([geotiffy.Layer(basemap=basemap)], crs=3857, view=view).picture(200)

    def work(number):
        assert (draw(1000000 * number)[..., 3] == 255).all()

    work(5)
    assert in_forks(work) == [0, 0, 0, 0]
    work(6)


def kept_in_3d(tmp_path, source):
    file = tmp_path / "in-3d.geotiffy"
    geotiffy.Project([geotiffy.Layer(source)]).save(file)
    document = json.loads(file.read_text("utf-8"))
    document["geotiffy_project"] = 7
    camera = {"target": [500750.0, 4982250.0], "height": 0.0, "heading": 0.0, "tilt": 60.0, "distance": 2000.0}
    document["scene"] = {**camera, "layer": 1, "exaggeration": 1.0, "light": True}
    file.write_text(json.dumps(document), "utf-8")
    return file


# Each runs in a new process, since this one may have drawn in 3D in another test.
IN_FORKS = """
import os, sys
import numpy as np
import geotiffy

file, folder, parent_first = sys.argv[1], sys.argv[2], sys.argv[3] == "yes"
def draw():
    return geotiffy.open_project(file).picture(120, view=1)
if parent_first:
    draw()
children = []
for number in range(2):
    child = os.fork()
    if child == 0:
        try:
            np.save(os.path.join(folder, f"{number}.npy"), draw())
        except geotiffy.Error as error:
            why = "graphics drivers that cannot start again in a fork" in str(error) and '"spawn"' in str(error)
            print("refused" if why else error, flush=True)
        os._exit(0)
    children.append(child)
codes = [os.waitstatus_to_exitcode(os.waitpid(child, 0)[1]) for child in children]
expected = draw()
paths = [os.path.join(folder, f"{number}.npy") for number in range(2)]
print(codes, [os.path.exists(path) and np.array_equal(np.load(path), expected) for path in paths], expected[40, 60, 3])
"""


def forked_after(file, folder, parent_first, **variables):
    """What forks of a new process that draws in 3D, after it or not, print, and then what it prints."""
    arguments = [sys.executable, "-c", IN_FORKS, str(file), str(folder), "yes" if parent_first else "no"]
    environment = {**os.environ, **variables}
    done = subprocess.run(arguments, capture_output=True, text=True, timeout=120, env=environment, check=False)
    return done.stdout.splitlines() or [done.stderr]


def test_a_fork_draws_in_3d_after_its_parent_drew_with_vulkan_and_is_refused_after_metal(tmp_path, source):
    # Mesa's Vulkan starts again in a fork; Metal is not known to.
    lines = forked_after(kept_in_3d(tmp_path, source), tmp_path, parent_first=True)
    if sys.platform == "darwin":
        assert lines == ["refused", "refused", "[0, 0] [False, False] 255"]
    else:
        assert lines == ["[0, 0] [True, True] 255"]


@pytest.mark.skipif(sys.platform == "darwin", reason="Metal draws there, and the test above has its refusal")
def test_a_fork_of_a_process_that_drew_with_opengl_is_refused_with_why_and_its_parent_draws_on(tmp_path, source):
    # Starting Mesa's OpenGL again in such a fork damaged its memory, which ended it.
    nowhere = str(tmp_path / "no-drivers")
    lines = forked_after(
        kept_in_3d(tmp_path, source), tmp_path, True, VK_ICD_FILENAMES=nowhere, VK_DRIVER_FILES=nowhere
    )
    assert lines == ["refused", "refused", "[0, 0] [False, False] 255"]


def test_forks_of_a_process_that_had_not_drawn_in_3d_draw_in_3d_and_are_refused_on_macos(tmp_path, source):
    lines = forked_after(kept_in_3d(tmp_path, source), tmp_path, parent_first=False)
    if sys.platform == "darwin":
        # Metal lost the device of all but one of the forks that drew at once.
        assert lines == ["refused", "refused", "[0, 0] [False, False] 255"]
    else:
        assert lines == ["[0, 0] [True, True] 255"]


def test_forks_that_load_the_package_themselves_draw_in_3d_and_are_refused_on_macos(tmp_path, source):
    script = """
import os, sys
children = []
for _ in range(2):
    child = os.fork()
    if child == 0:
        import geotiffy
        try:
            print(geotiffy.open_project(sys.argv[1]).picture(120, view=1)[40, 60, 3], flush=True)
        except geotiffy.Error as error:
            print("refused" if "this process was forked, and macOS" in str(error) else error, flush=True)
        os._exit(0)
    children.append(child)
print([os.waitstatus_to_exitcode(os.waitpid(child, 0)[1]) for child in children])
"""
    arguments = [sys.executable, "-c", script, str(kept_in_3d(tmp_path, source))]
    done = subprocess.run(arguments, capture_output=True, text=True, timeout=120, check=False)
    # Metal lost the device of one of them on GitHub's Mac.
    each = "refused" if sys.platform == "darwin" else "255"
    assert done.stdout.splitlines() == [each, each, "[0, 0]"], done.stderr
