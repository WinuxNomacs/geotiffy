"""Findings: what was found on a site, kept in a GeoPackage as a layer of points."""

import dataclasses
import json
from pathlib import Path

import numpy as np
import pytest

import geotiffy


def step():
    return geotiffy.Finding(
        500010.5,
        4000020.25,
        " A step at the joint ",
        kind="trip hazard",
        level="urgent",
        state="fixed",
        to_do="Grind the edge of the slab",
        who="The contractor",
        measured=1.25,
        unit="in",
        measured_by="site",
        limit=0.5,
        limit_from="The client's own rule for paths",
        found="2027-01-01",
        note="by the <b>door</b>",
        new_page=True,
        photos=["step 1.jpg"],
    )


def test_findings_are_saved_and_read_back_and_open_as_a_layer_like_any_other(tmp_path):
    findings = geotiffy.Findings(crs=32633, levels=["Note", "Urgent"])
    findings.surveyed, findings.equipment = "2026-12-31", "A drone with RTK"
    findings.findings += [step(), geotiffy.Finding(500000, 4000000, "A pond")]
    assert (len(findings), findings.not_kept) == (2, ())
    path = tmp_path / "site.gpkg"
    findings.save(path)
    # Afterwards they are as the file keeps them.
    kept = findings.findings[0]
    assert (kept.title, kept.level) == ("A step at the joint", "Urgent")

    back = geotiffy.Findings.open(path)
    assert back.crs is not None and back.crs.epsg == 32633
    assert back.levels == ["Note", "Urgent"]
    assert (back.surveyed, back.equipment, back.conditions) == ("2026-12-31", "A drone with RTK", "")
    assert back.findings == findings.findings
    first, second = back.findings
    assert first == dataclasses.replace(step(), title="A step at the joint", level="Urgent")
    assert (first.x, first.y, first.state, first.measured_by) == (500010.5, 4000020.25, "fixed", "site")
    assert (first.note, first.new_page, first.photos) == ("by the <b>door</b>", True, ["step 1.jpg"])
    assert (second.state, second.level, second.measured, second.photos) == ("open", None, None, [])

    layer = geotiffy.open_vector(path)
    assert (layer.layer, layer.feature_count, layer.with_points) == ("findings", 2, 2)
    assert [column.name for column in layer.columns][:4] == ["title", "kind", "level", "state"]

    # Nothing is replaced unasked.
    back.findings.pop(0)
    with pytest.raises(geotiffy.Error, match="exists"):
        back.save(path)
    assert len(geotiffy.Findings.open(path)) == 2
    back.save(path, overwrite=True)
    assert [finding.title for finding in geotiffy.Findings.open(path).findings] == ["A pond"]


def test_a_finding_that_is_held_is_the_same_one_after_a_save(tmp_path):
    findings = geotiffy.Findings(crs=25833)
    step = geotiffy.Finding(391500, 5817500, "  A step  ", level="urgent")
    findings.findings.append(step)
    findings.save(tmp_path / "site.gpkg")
    # As the file keeps it, and still the one in the list: a change to it is saved.
    assert (step.title, step.level) == ("A step", "Urgent") and findings.findings[0] is step
    step.note = "Seen again"
    findings.save(tmp_path / "site.gpkg", overwrite=True)
    assert geotiffy.Findings.open(tmp_path / "site.gpkg").findings[0].note == "Seen again"


def test_a_measurement_passes_on_the_side_of_its_limit():
    finding = step()
    assert finding.passes is False
    finding.measured = 0.5
    assert finding.passes is True
    finding.limit_is = "at least"
    finding.measured = 0.4
    assert finding.passes is False
    finding.limit = None
    assert finding.passes is None


def test_what_a_file_of_findings_cannot_hold_is_said_when_it_is_saved(tmp_path):
    path = tmp_path / "site.gpkg"

    def refused(**changed):
        findings = geotiffy.Findings()
        finding = step()
        finding.level = None
        for name, value in changed.items():
            setattr(finding, name, value)
        findings.findings.append(finding)
        with pytest.raises(geotiffy.Error) as error:
            findings.save(path)
        assert not path.exists()
        return str(error.value)

    assert refused(title=" ") == "finding 1: a finding needs a title"
    assert refused(state="done") == 'finding 1: the state "done" is none of "open", "fixed" and "checked again"'
    assert refused(level="Bad").startswith('finding 1: there is no level "Bad": the levels are "Watch", "Repair"')
    assert (
        refused(found="yesterday") == 'finding 1: the day it was found is "yesterday": a day is written as 2027-01-31'
    )
    assert refused(photos=["../secret.jpg"]) == 'finding 1: the photo "../secret.jpg" is not the plain name of a file'
    assert refused(x=float("nan")) == "finding 1: a finding needs a place"

    findings = geotiffy.Findings(levels=["One", "one"])
    with pytest.raises(geotiffy.Error, match='the level "one" is there twice'):
        findings.save(path)
    with pytest.raises(geotiffy.Error, match=r"give it a name that ends in \.gpkg"):
        geotiffy.Findings().save(tmp_path / "site.geojson")


def test_a_file_typed_elsewhere_names_the_columns_and_tables_that_are_not_kept(tmp_path):
    import sqlite3

    typed = tmp_path / "typed.geojson"
    feature = {
        "type": "Feature",
        "geometry": {"type": "Point", "coordinates": [10.5, 20.25]},
        "properties": {"title": "A crack", "crew": "north", "state": "Fixed"},
    }
    typed.write_text(json.dumps({"type": "FeatureCollection", "features": [feature]}))
    path = tmp_path / "typed.gpkg"
    geotiffy.open_vector(typed).save(path, layer="findings")
    # Another program keeps more in the file: a table of its own, which saving the findings would take away.
    database = sqlite3.connect(path)
    database.execute("CREATE TABLE notes (id INTEGER PRIMARY KEY, words TEXT)")
    database.execute(
        "INSERT INTO gpkg_contents (table_name, data_type, identifier) VALUES ('notes', 'attributes', 'notes')"
    )
    # And the day in a column of dates, as a program for maps makes it.
    database.execute("ALTER TABLE findings ADD COLUMN found DATE DEFAULT '2026-11-30'")
    database.commit()
    database.close()
    findings = geotiffy.Findings.open(path)
    assert findings.not_kept == ("crew", "table notes")
    assert [(it.title, it.state, it.x, it.y) for it in findings.findings] == [("A crack", "fixed", 10.5, 20.25)]
    # A date is read with strokes between its numbers, and is the same day.
    assert findings.findings[0].found == "2026-11-30"
    assert findings.levels == ["Watch", "Repair", "Urgent", "Safety hazard"]
    findings.save(path, overwrite=True)
    assert findings.not_kept == ()
    with pytest.raises(geotiffy.Error, match="it has no layer findings"):
        geotiffy.Findings.open(tmp_path / "typed.geojson")


def test_a_photo_says_where_it_was_taken_and_is_copied_beside_the_findings(tmp_path):
    from conftest import write_photo

    (tmp_path / "phone").mkdir()
    photo = tmp_path / "phone" / "IMG_1.jpg"
    # On the equator at the middle of UTM zone 31, looking south-east.
    write_photo(photo, place=(3.0, 0.0), direction=135, taken="2026:08:26 10:11:12")
    said = geotiffy.read_photo(photo)
    assert said.place == pytest.approx((3.0, 0.0), abs=1e-7)
    assert (said.direction, said.taken, said.size, said.orientation) == (135.0, "2026-08-26 10:11:12", (32, 24), 1)
    assert (said.height, said.camera) == (None, "")
    bare = tmp_path / "bare.jpg"
    write_photo(bare)
    assert (geotiffy.read_photo(bare).place, geotiffy.read_photo(bare).direction) == (None, None)

    file = tmp_path / "site.gpkg"
    findings = geotiffy.Findings(crs=32631)
    assert findings.nearest(*said.place) is None
    findings.findings += [geotiffy.Finding(500000, 40, "Far"), geotiffy.Finding(500000, 10, "Near")]
    near, metres = findings.nearest(*said.place)
    # A metre of the map is 0.9996 of one on the ground there.
    assert (near.title, metres) == ("Near", pytest.approx(10, abs=0.1))
    original = photo.read_bytes()
    near.photos.append(geotiffy.Findings.keep_photo(file, photo))
    # Twice is one copy.
    assert geotiffy.Findings.keep_photo(file, photo) == "IMG_1.jpg"
    findings.save(file)
    # A name as text, as every other name of a file that the package gives.
    assert isinstance(geotiffy.Findings.photo_folder(file), str)
    folder = Path(geotiffy.Findings.photo_folder(file))
    assert folder == tmp_path / "site-photos"
    assert [it.name for it in folder.iterdir()] == ["IMG_1.jpg"]
    assert (folder / "IMG_1.jpg").read_bytes() == original == photo.read_bytes()
    assert geotiffy.Findings.open(file).findings[1].photos == ["IMG_1.jpg"]

    geotiffy.write(tmp_path / "map.tif", np.zeros((4, 4), "float32"), crs=32631, bounds=(0, 0, 4, 4))
    with pytest.raises(geotiffy.Error, match="photos are JPEG or PNG pictures"):
        geotiffy.Findings.keep_photo(file, tmp_path / "map.tif")
    assert [it.name for it in folder.iterdir()] == ["IMG_1.jpg"]
    (tmp_path / "phone.heic").write_bytes(b"ftypheic")
    with pytest.raises(geotiffy.Error, match="is a HEIC picture, which Geotiffy does not read"):
        geotiffy.read_photo(tmp_path / "phone.heic")


def test_findings_are_written_as_a_report_to_print_and_as_a_table_for_a_spreadsheet(tmp_path):
    from conftest import write_photo

    file = tmp_path / "site.gpkg"
    (tmp_path / "phone").mkdir()
    write_photo(tmp_path / "phone" / "IMG_1.jpg")
    findings = geotiffy.Findings(crs=32631)
    findings.findings += [
        geotiffy.Finding(
            500010,
            20,
            "A crack",
            level="Urgent",
            photos=[geotiffy.Findings.keep_photo(file, tmp_path / "phone" / "IMG_1.jpg")],
        ),
        geotiffy.Finding(500020, 30, "=SUM(A1)", note="a, b"),
        geotiffy.Finding(500030, 40, "A loose tile"),
    ]
    findings.save(file)
    geotiffy.write(tmp_path / "hills.tif", np.ones((8, 8), "float32"), crs=32631, bounds=(500000, 0, 500040, 40))

    def report(name, **how):
        findings.save_report(tmp_path / name, **how)
        return (tmp_path / name).read_text("utf-8")

    fit = report("fit.html", file=file, title="The yard")
    assert "<title>The yard</title>" in fit and "3 findings: 3 open" in fit
    # The photo is in the page itself, and a page break only before the first finding.
    assert fit.count("data:image/jpeg;base64,") == 1 and fit.count("new-page") - fit.count(".new-page") == 1
    one = report("one.html", file=file, per_page=1)
    assert one.count("new-page") - one.count(".new-page") == 3
    two = report("two.html", file=file, per_page=2)
    assert two.count("new-page") - two.count(".new-page") == 2
    # Without the file of findings a photo is only named, and a raster lies under the map.
    bare = report("bare.html")
    assert "Photo: IMG_1.jpg" in bare and "data:image/jpeg" not in bare
    under = report("under.html", under=geotiffy.open(tmp_path / "hills.tif"))
    assert under != bare and report("path.html", under=tmp_path / "hills.tif") == under

    findings.save_csv(tmp_path / "list.csv")
    rows = (tmp_path / "list.csv").read_bytes().decode("utf-8-sig").split("\r\n")
    assert rows[0].startswith("number,title,kind,level,state,") and len(rows) == 5
    assert rows[1].startswith("1,A crack,,Urgent,open,") and rows[1].endswith(",IMG_1.jpg")
    assert rows[2].startswith("2,'=SUM(A1),") and ',"a, b",' in rows[2]

    with pytest.raises(geotiffy.Error, match='page holds, "3" is none of 1, 2 and "fit"'):
        findings.save_report(tmp_path / "three.html", per_page=3)
    with pytest.raises(geotiffy.Error, match=r"its name must end in \.html"):
        findings.save_report(tmp_path / "report.pdf")
    with pytest.raises(geotiffy.Error, match=r"its name must end in \.csv"):
        findings.save_csv(tmp_path / "list.txt")
    with pytest.raises(geotiffy.Error, match="exists"):
        findings.save_csv(tmp_path / "list.csv")
    findings.save_csv(tmp_path / "list.csv", overwrite=True)


def test_marks_are_drawn_on_a_photo_beside_it_and_a_blurred_photo_leaves_in_a_pack_with_the_blur_in_it(tmp_path):
    import zipfile

    from conftest import write_photo

    photo = tmp_path / "IMG_1.jpg"
    write_photo(photo, place=(3.0, 0.0), direction=135, taken="2026:08:26 10:11:12")
    before = photo.read_bytes()
    assert geotiffy.read_photo_marks(photo) == []
    arrow = geotiffy.PhotoMark("arrow", (0.2, 0.8), (0.45, 0.6))
    note = geotiffy.PhotoMark("text", (0.0, 0.55), words=" A step ", colour="yellow")
    blur = geotiffy.PhotoMark("blur", (0.5, -1.0), (2.0, 0.5), colour="black")
    kept = geotiffy.write_photo_marks(photo, [arrow, note, blur])
    # As they are kept: inside the picture, text without spaces around it, and a blur without a colour of its own.
    assert kept == [
        arrow,
        dataclasses.replace(note, words="A step"),
        geotiffy.PhotoMark("blur", (0.5, 0.0), (1.0, 0.5)),
    ]
    assert geotiffy.read_photo_marks(photo) == kept
    assert (tmp_path / "IMG_1.jpg.marks").is_file()
    assert photo.read_bytes() == before

    for marks, reason in [
        ([geotiffy.PhotoMark("text", (0.5, 0.5))], "a text on a photo needs words$"),
        ([geotiffy.PhotoMark("circle", (0.5, 0.5))], "a circle on a photo needs two places$"),
        ([geotiffy.PhotoMark("star", (0.5, 0.5))], "unknown kind of mark: star$"),
        ([dataclasses.replace(arrow, colour="green")], "unknown colour of a mark: green$"),
    ]:
        with pytest.raises(geotiffy.Error, match=reason):
            geotiffy.write_photo_marks(photo, marks)
    assert geotiffy.read_photo_marks(photo) == kept

    marked = tmp_path / "marked.png"
    geotiffy.save_marked_photo(photo, marked)
    assert geotiffy.read_photo(marked).place is None
    with geotiffy.open(marked) as picture:
        pixels = picture.read(None)
    # The top right quarter is one square of one colour, and the yellow words are below it.
    assert (pixels[:3, :12, 16:] == pixels[:3, :1, 16:17]).all()
    assert (pixels[1, 12:] - pixels[2, 12:] > 100).any()
    assert not (pixels[1, :12] - pixels[2, :12] > 100).any()
    with pytest.raises(geotiffy.Error, match=r"it exists already$"):
        geotiffy.save_marked_photo(photo, marked)
    geotiffy.save_marked_photo(photo, marked, longest=16, overwrite=True)
    assert geotiffy.read_photo(marked).size == (16, 12)

    # In a pack, the photo with the blur is another file than the one here, which says where it was taken and no more.
    file = tmp_path / "site.gpkg"
    findings = geotiffy.Findings(crs=32631)
    finding = geotiffy.Finding(500000, 0, "A step")
    finding.photos.append(geotiffy.Findings.keep_photo(file, photo))
    findings.findings.append(finding)
    findings.save(file)
    copy = tmp_path / "site-photos" / "IMG_1.jpg"
    assert geotiffy.read_photo_marks(copy) == [], "marks are those of one copy of a photo"
    geotiffy.write_photo_marks(copy, kept)
    project = geotiffy.Project([], findings=file)
    assert project.pack_list().notes == [
        "1 photo goes with what is hidden in its pixels, and says only its place, its direction and its time"
    ]
    project.pack(tmp_path / "out.zip")
    with zipfile.ZipFile(tmp_path / "out.zip") as archive:
        assert archive.testzip() is None
        sent = archive.read("out/findings/site-photos/IMG_1.jpg")
        beside = json.loads(archive.read("out/findings/site-photos/IMG_1.jpg.marks"))
    assert sent != copy.read_bytes()
    assert [mark["kind"] for mark in beside["marks"]] == ["arrow", "text"]
    (tmp_path / "sent.jpg").write_bytes(sent)
    said = geotiffy.read_photo(tmp_path / "sent.jpg")
    assert said.place == pytest.approx((3.0, 0.0), abs=1e-6)
    assert (said.direction, said.taken) == (135.0, "2026-08-26 10:11:12")
    with geotiffy.open(tmp_path / "sent.jpg") as picture:
        assert np.ptp(picture.read(None)[:, :12, 16:], axis=(1, 2)).max() <= 2
