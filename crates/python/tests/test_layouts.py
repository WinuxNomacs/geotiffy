import datetime
import json
import warnings

import pypdf
import pytest

import geotiffy


def png_size(path):
    header = path.read_bytes()[16:24]
    return int.from_bytes(header[:4], "big"), int.from_bytes(header[4:], "big")


def site(hills, tmp_path):
    """A project of the hills, with a layout of every kind of item."""
    logo = tmp_path / "logo.png"
    geotiffy.open(hills).save_picture(logo, 30)
    layer, copy = geotiffy.Layer(hills), geotiffy.Layer(hills, name="Copy", opacity=0.5)
    layout = geotiffy.Layout(
        geotiffy.Page("A5"),
        [
            geotiffy.MapItem(
                rectangle=(10, 10, 128, 100),
                area=(500_500, 4_982_200, 502_500, 4_982_800),
                scale=None,
                grid=geotiffy.MapGrid(epsg=4326),
                frame=geotiffy.Frame(),
            ),
            geotiffy.LegendItem(rectangle=(10, 115, 60, 40), columns=2, left_out=[copy], background="#ffffff80"),
            geotiffy.ScaleBarItem(rectangle=(75, 115, 63, 10), units="imperial"),
            geotiffy.NorthArrowItem(rectangle=(75, 130, 20, 20), north="grid"),
            geotiffy.TextItem(rectangle=(10, 160, 128, 20), text="{project}\n{scale}", size=14, align="centre"),
            geotiffy.PictureItem(rectangle=(100, 130, 38, 20), file=str(logo)),
        ],
    )
    return geotiffy.Project([layer, copy], layouts={"Site": layout}), layout


def test_a_project_keeps_its_layouts_with_every_kind_of_item(hills, tmp_path):
    project, layout = site(hills, tmp_path)
    file = tmp_path / "site.geotiffy"
    project.save(file)
    document = json.loads(file.read_text("utf-8"))
    assert document["geotiffy_project"] == 9
    kept = document["layouts"][0]
    assert kept["name"] == "Site"
    assert kept["page"] == {"paper": "a5", "landscape": False, "margin": 10.0}
    assert kept["items"][1]["legend"]["left_out"] == [2], "layers count from 1 in the file"
    assert kept["items"][2]["scale_bar"] == {"map": "Map 1", "units": "imperial"}
    assert kept["items"][1]["background"] == [255, 255, 255, 128]
    assert kept["items"][5]["picture"]["file"] == "logo.png", "from the project's folder"
    opened = geotiffy.open_project(file)
    read = opened.layouts["Site"]
    legend = read.items[1]
    assert isinstance(legend, geotiffy.LegendItem)
    assert list(legend.left_out) == [opened.layers[1]]
    legend.left_out = layout.items[1].left_out
    assert read == layout


def test_a_layout_is_printed_as_a_png_picture_of_its_page(hills, tmp_path):
    project, _ = site(hills, tmp_path)
    page = tmp_path / "page.png"
    with warnings.catch_warnings():
        warnings.simplefilter("error")
        project.print(page, dpi=72)
    assert png_size(page) == (420, 595), "A5 at 72 dots per inch"
    project.print(tmp_path / "usual.png")
    assert png_size(tmp_path / "usual.png") == (1748, 2480), "at 300 when not asked"
    # {project} is the name of the file the project was read from or written to.
    project.save(tmp_path / "site.geotiffy")
    project.print(tmp_path / "named.png", "Site", dpi=72)
    geotiffy.open_project(tmp_path / "site.geotiffy").print(tmp_path / "opened.png", dpi=72)
    assert (tmp_path / "named.png").read_bytes() != page.read_bytes()
    assert (tmp_path / "opened.png").read_bytes() == (tmp_path / "named.png").read_bytes()
    # {date} is the computer's date.
    dated = [geotiffy.TextItem(rectangle=(10, 10, 128, 20), text="{date}")]
    written = [geotiffy.TextItem(rectangle=(10, 10, 128, 20), text=datetime.date.today().isoformat())]
    for name, items in [("dated", dated), ("written", written)]:
        geotiffy.Project(layouts={name: geotiffy.Layout(geotiffy.Page("A5"), items)}).print(
            tmp_path / f"{name}.png", dpi=72
        )
    assert (tmp_path / "dated.png").read_bytes() == (tmp_path / "written.png").read_bytes()

    with pytest.raises(geotiffy.Error, match="exists"):
        project.print(page, dpi=72)
    project.print(page, dpi=72, overwrite=True)
    with pytest.raises(geotiffy.Error, match="it can be printed at 72 to 600 dots per inch, not at 601"):
        project.print(tmp_path / "no.png", dpi=601)
    with pytest.raises(geotiffy.Error, match="the project has no layout Sky: it has Site"):
        project.print(tmp_path / "no.png", "Sky")
    project.layouts["Other"] = geotiffy.Layout()
    with pytest.raises(ValueError, match="the project has several layouts: name the one to print: Site, Other"):
        project.print(tmp_path / "no.png")
    project.layouts = {}
    with pytest.raises(ValueError, match="the project has no layouts"):
        project.print(tmp_path / "no.png")
    assert not (tmp_path / "no.png").exists()


def test_a_layout_is_printed_as_a_pdf_whose_text_copies_as_written_and_whose_map_is_placed_on_the_earth(
    hills, tmp_path
):
    project, layout = site(hills, tmp_path)
    # Words that PDF must escape, and a letter that the font lacks.
    written = "Hills (north) \\ Ödön 丘"
    layout.items[4] = geotiffy.TextItem(rectangle=(10, 160, 128, 20), text=written, size=14)
    with warnings.catch_warnings():
        warnings.simplefilter("error")
        project.print(tmp_path / "page.pdf", dpi=72)
    project.print(tmp_path / "small.pdf", dpi=72, jpeg=50)
    lossless, small = (pypdf.PdfReader(tmp_path / name) for name in ["page.pdf", "small.pdf"])
    page = lossless.pages[0]
    assert len(lossless.pages) == 1
    assert (float(page.mediabox.width), float(page.mediabox.height)) == pytest.approx((419.53, 595.28), abs=0.01), "A5"
    assert written in page.extract_text()
    assert lossless.metadata.title == "Site"
    viewport = page["/VP"][0]
    assert viewport["/Measure"]["/Subtype"] == "/GEO"
    assert viewport["/Measure"]["/GCS"]["/EPSG"] == 32631

    def filters(reader):
        images = reader.pages[0]["/Resources"]["/XObject"].values()
        return sorted(str(image.get_object().get("/Filter")) for image in images)

    assert "/DCTDecode" not in filters(lossless)
    assert "/DCTDecode" in filters(small)
    assert (tmp_path / "small.pdf").stat().st_size < (tmp_path / "page.pdf").stat().st_size

    with pytest.raises(geotiffy.Error, match="only a PDF can have JPEG pictures"):
        project.print(tmp_path / "no.png", dpi=72, jpeg=50)
    with pytest.raises(ValueError, match="the quality of JPEG pictures is from 1 to 100, not 0"):
        project.print(tmp_path / "no.pdf", dpi=72, jpeg=0)
    with pytest.raises(TypeError, match="jpeg is a whole number, and not float"):
        project.print(tmp_path / "no.pdf", dpi=72, jpeg=85.0)  # type: ignore[arg-type]
    assert not (tmp_path / "no.png").exists() and not (tmp_path / "no.pdf").exists()


def test_what_a_layout_names_that_the_project_lacks_is_an_error_that_names_the_item(hills, tmp_path):
    project, layout = site(hills, tmp_path)
    layout.items[2] = geotiffy.ScaleBarItem(rectangle=(75, 115, 63, 10), map="Gone")
    with pytest.raises(
        geotiffy.Error,
        match="cannot print the layout Site: cannot draw its item 3: it is the scale bar of the map Gone, which the page "
        "does not have",
    ):
        project.print(tmp_path / "no.png", dpi=72)
    layout.items[2] = geotiffy.MapItem(rectangle=(75, 115, 63, 10), name="Other", bookmark="Sky")
    with pytest.raises(
        geotiffy.Error, match="cannot draw its map Other \\(item 3\\): the project has no bookmark called Sky"
    ):
        project.print(tmp_path / "no.png", dpi=72)
    assert not (tmp_path / "no.png").exists()


def test_the_parts_of_a_layout_are_checked_when_they_are_made():
    with pytest.raises(ValueError, match="a paper is A5, A4, A3, A2, A1, A0, Letter, Legal or Tabloid"):
        geotiffy.Page("B4")  # type: ignore[arg-type]
    with pytest.raises(ValueError, match="the sides of a page are from 10 to 5000 mm"):
        geotiffy.Page((5, 100))
    assert geotiffy.Page("a4").paper == "A4"
    with pytest.raises(
        ValueError, match="a colour is written as #rrggbb, or #rrggbbaa with its opacity, and not 'red'"
    ):
        geotiffy.Frame(colour="red")
    with pytest.raises(ValueError, match="a text is aligned left, centre or right, and not 'middle'"):
        geotiffy.TextItem(rectangle=(0, 0, 10, 10), text="x", align="middle")  # type: ignore[arg-type]
    with pytest.raises(ValueError, match="the units of a scale bar are metric, imperial or nautical"):
        geotiffy.ScaleBarItem(rectangle=(0, 0, 10, 10), units="furlongs")  # type: ignore[arg-type]
    both = geotiffy.MapItem(rectangle=(0, 0, 10, 10), view=1, bookmark="Site")
    with pytest.raises(ValueError, match="a map item shows one place: a view, a bookmark or an area"):
        geotiffy.Project(layouts={"Site": geotiffy.Layout(items=[both])}).save("never.geotiffy")
    stranger = geotiffy.LegendItem(rectangle=(0, 0, 10, 10), left_out=[geotiffy.Layer("elsewhere.tif")])
    with pytest.raises(ValueError, match=r"a legend leaves out .*, which is not a layer of the project"):
        geotiffy.Project(layouts={"Site": geotiffy.Layout(items=[stranger])}).save("never.geotiffy")
