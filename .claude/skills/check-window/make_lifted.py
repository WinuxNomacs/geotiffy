"""Writes features above the hills of make_sample.py, synthetic, for the 3D view: a hall raised from the ground between the two hills, a
line high over the first hill and a point over each, all labelled, with a style beside them that raises the hall by 150.

    python -I make_lifted.py <folder>
"""

import json
import sys
from pathlib import Path

out = Path(sys.argv[1])
hall = [(510_500, 4_976_500), (511_500, 4_976_500), (511_500, 4_975_500), (510_500, 4_975_500), (510_500, 4_976_500)]


def feature(name, kind, coordinates):
    return {"type": "Feature", "properties": {"name": name}, "geometry": {"type": kind, "coordinates": coordinates}}


features = [
    feature("hall", "Polygon", [[[x, y, 0] for x, y in hall]]),
    feature("ridge", "LineString", [[x, 4_977_000, 700] for x in range(503_000, 509_001, 500)]),
    feature("first top", "Point", [507_000, 4_977_000, 600]),
    feature("second top", "Point", [515_000, 4_974_000, 900]),
]
crs = {"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::32631"}}
(out / "lifted.geojson").write_text(json.dumps({"type": "FeatureCollection", "crs": crs, "features": features}))
style = {
    "geotiffy_vector_style": 1,
    "vector": {
        "colour": "#f58231",
        "line_width": 4,
        "point_size": 12,
        "fill": 1,
        "label": {"column": "name", "size": 16, "colour": "#ffffff"},
        "in_3d": {"raised_by": 150},
    },
}
(out / "lifted.geojson.style.json").write_text(json.dumps(style))
