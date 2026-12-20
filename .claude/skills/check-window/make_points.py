"""Writes two tables of points on the hills of make_sample.py, into the folder given: one without a header, with the northing before
the easting, and one as a spreadsheet in Europe writes it, with a row that is no point."""
import pathlib
import sys

folder = pathlib.Path(sys.argv[1])
places = [(500000 + 1100 * column, 4983000 - 1500 * row) for row in range(1, 10) for column in range(1 + row % 2, 20, 2)]
bare = [f"{number} {north} {east} {100 + number % 7}" for number, (east, north) in enumerate(places, 1)]
(folder / "points.txt").write_text("\n".join(bare) + "\n")
rows = ["nr;x;y;z;what"]
rows += [f"{number};{east},5;{north},25;{100 + number % 7},5;tree" for number, (east, north) in enumerate(places[:40], 1)]
rows.insert(5, "5b;;4980000;1;lost")
(folder / "survey.csv").write_text("\n".join(rows) + "\n")
