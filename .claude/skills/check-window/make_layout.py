"""Makes site.geotiffy in a folder that holds hills.tif: the hills, and a layout of an A5 page with a map of the first view, its
legend, scale bar and north arrow, and a text. Run with the Python of crates/python/.venv: make_layout.py <folder>."""

import sys

import geotiffy

o = sys.argv[1]
project = geotiffy.Project([geotiffy.Layer(f"{o}/hills.tif")])
project.layouts["Site"] = geotiffy.Layout(
    geotiffy.Page("A5"),
    [
        geotiffy.MapItem(rectangle=(10, 10, 128, 120), view=1, frame=geotiffy.Frame()),
        geotiffy.LegendItem(rectangle=(10, 135, 60, 60)),
        geotiffy.ScaleBarItem(rectangle=(75, 140, 63, 12)),
        geotiffy.NorthArrowItem(rectangle=(100, 160, 15, 15)),
        geotiffy.TextItem(rectangle=(10, 196, 128, 8), text="{project}, {date}", align="centre"),
    ],
)
project.save(f"{o}/site.geotiffy")
