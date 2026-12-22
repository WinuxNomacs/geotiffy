"""Writes survey.csv into the folder given: 60 points named S1 to S60 on the hills of make_sample.py, in the middles of pixels, each
0.3 below the surface but for S7, 4 above it, and S13, 3 below it."""
import math
import pathlib
import sys


def hills(x, y):
    """As make_sample.py makes them, at a column and row."""
    z = 400 * math.exp(-((x - 700) ** 2 + (y - 600) ** 2) / 90000) + 650 * math.exp(-((x - 1500) ** 2 + (y - 900) ** 2) / 160000)
    return z + 25 * math.sin(x / 60) * math.cos(y / 45) + 0.05 * x


rows = ["name,x,y,z"]
for number in range(1, 61):
    column, row = 150 + (number * 337) % 1500, 150 + (number * 211) % 1200
    off = {7: -4.0, 13: 3.0}.get(number, 0.3)
    rows.append(f"S{number},{500005 + 10 * column},{4982995 - 10 * row},{hills(column, row) - off:.3f}")
(pathlib.Path(sys.argv[1]) / "survey.csv").write_text("\n".join(rows) + "\n")
