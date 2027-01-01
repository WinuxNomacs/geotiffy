"""A project packed to share: a folder or a zip that opens anywhere. Python's own `zipfile` reads the zip."""

import datetime
import os
import shutil
import zipfile
from pathlib import Path

import pytest
from conftest import write_photo

import geotiffy


@pytest.fixture
def site(hills, tmp_path):
    """A project of the hills with one finding, which has a photo of a made-up place."""
    job = tmp_path / "job"
    job.mkdir()
    hills = Path(shutil.move(hills, job / "hills.tif"))
    photo = tmp_path / "IMG_1.jpg"
    write_photo(photo, place=(3.0, 0.0), direction=135, taken="2026:08:26 10:11:12")
    file = job / "site.gpkg"
    findings = geotiffy.Findings(crs=32631)
    step = geotiffy.Finding(500100, 4982900, "A step")
    step.photos.append(geotiffy.Findings.keep_photo(file, photo))
    findings.findings.append(step)
    findings.save(file)
    return geotiffy.Project([geotiffy.Layer(hills, name="Hills")], findings=file), job


def test_a_project_is_packed_into_a_folder_that_opens_elsewhere(site, tmp_path):
    project, job = site
    listed = project.pack_list()
    assert [file.name for file in listed.files] == [
        "files/hills.tif",
        "findings/site.gpkg",
        "findings/site-photos/IMG_1.jpg",
    ]
    assert listed.files[0].source == job / "hills.tif"
    assert (
        listed.size
        == sum(file.size for file in listed.files)
        == sum(file.source.stat().st_size for file in listed.files)
    )
    assert (listed.project, listed.report, listed.csv) == (None, None, None)
    assert listed.notes == ["1 photo goes as it is, with what it says of its place, its time and the camera"]
    assert [path.name for path in tmp_path.iterdir() if path.name != "job"] == ["IMG_1.jpg"]

    heard = []
    packed = project.pack(
        tmp_path / "To share", report=True, report_title="The site", per_page=1, progress=heard.append
    )
    assert (packed.project, packed.report, packed.csv) == (
        "To share.geotiffy",
        "To share-report.html",
        "To share-findings.csv",
    )
    assert packed.files == listed.files
    assert packed.notes == listed.notes
    assert heard == sorted(heard) and heard[-1] == 1.0
    picture = project.picture(64).tobytes()

    moved = tmp_path / "moved"
    (tmp_path / "To share").rename(moved)
    shutil.rmtree(job)
    names = sorted(path.relative_to(moved).as_posix() for path in moved.rglob("*") if path.is_file())
    assert names == sorted([file.name for file in listed.files] + [packed.project, packed.report, packed.csv])
    assert packed.size == sum((moved / name).stat().st_size for name in names if name != packed.project)
    there = geotiffy.open_project(moved / packed.project)
    assert os.path.normpath(there.findings) == str(moved / "findings" / "site.gpkg")
    assert there.picture(64).tobytes() == picture
    found = geotiffy.Findings.open(there.findings)
    assert (found.findings[0].title, found.findings[0].photos) == ("A step", ["IMG_1.jpg"])
    # The photo went as it is, and still says where it was taken. The report holds its pixels alone.
    assert geotiffy.read_photo(moved / "findings" / "site-photos" / "IMG_1.jpg").direction == 135.0
    html = (moved / packed.report).read_text("utf-8")
    assert "<h1>The site</h1>" in html and "A step" in html
    assert len((moved / packed.csv).read_text("utf-8").splitlines()) == 2


def test_a_zip_of_a_project_is_one_that_other_programs_read(site, tmp_path):
    project, job = site
    path = tmp_path / "site.zip"
    packed = project.pack(path)
    assert (packed.project, packed.report, packed.csv) == ("site.geotiffy", None, None)
    with zipfile.ZipFile(path) as archive:
        assert archive.testzip() is None
        names = archive.namelist()
        assert names == ["site/site.geotiffy"] + [f"site/{file.name}" for file in packed.files]
        for file in packed.files:
            assert archive.read(f"site/{file.name}") == file.source.read_bytes()
            about = archive.getinfo(f"site/{file.name}")
            assert about.compress_type == zipfile.ZIP_STORED
        # The time the file was changed where this computer is, as other programs read it, to the two seconds that a zip keeps.
        changed = archive.getinfo("site/files/hills.tif").date_time
        archive.extractall(tmp_path / "out")
    written = datetime.datetime.fromtimestamp((job / "hills.tif").stat().st_mtime)
    assert abs(datetime.datetime(*changed) - written) <= datetime.timedelta(seconds=2)
    there = geotiffy.open_project(tmp_path / "out" / "site" / "site.geotiffy")
    assert there.picture(64).tobytes() == project.picture(64).tobytes()

    with pytest.raises(geotiffy.Error, match=r"site\.zip: it exists already$"):
        project.pack(path)
    project.pack(path, overwrite=True)


def test_what_cannot_be_packed_is_refused_with_the_reason(site, hills, tmp_path):
    project, job = site
    filled = tmp_path / "filled"
    filled.mkdir()
    (filled / "mine.txt").write_text("mine")
    with pytest.raises(geotiffy.Error, match="this folder holds files already, and a folder is never replaced"):
        project.pack(filled)
    assert [path.name for path in filled.iterdir()] == ["mine.txt"]
    with pytest.raises(geotiffy.Error, match='how many findings a page holds, "3" is none of 1, 2 and "fit"'):
        project.pack(tmp_path / "pack", report=True, per_page=3)
    bare = geotiffy.Project([geotiffy.Layer(job / "hills.tif")])
    with pytest.raises(geotiffy.Error, match=r"the map has no findings to report$"):
        bare.pack(tmp_path / "pack", report=True)
    (job / "hills.tif").unlink()
    with pytest.raises(geotiffy.Error, match=r"^cannot open .*hills\.tif: "):
        project.pack_list()
    assert not (tmp_path / "pack").exists()
