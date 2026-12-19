"""Writes a GeoJSON file of three fields, a path and a well, with columns to colour them by. Needs no library."""

import json
import sys
from pathlib import Path


def field(west: float, kind: str, trees: int) -> dict:
    east = west + 0.004
    ring = [[west, 44.985], [east, 44.985], [east, 44.995], [west, 44.995], [west, 44.985]]
    return {
        "type": "Feature",
        "properties": {"kind": kind, "trees": trees},
        "geometry": {"type": "Polygon", "coordinates": [ring]},
    }


features = [
    field(3.005, "wood", 10),
    field(3.010, "field", 20),
    field(3.015, "wood", 40),
    {
        "type": "Feature",
        "properties": {"kind": "path", "trees": 0},
        "geometry": {"type": "LineString", "coordinates": [[3.004, 44.983], [3.012, 44.997], [3.020, 44.983]]},
    },
    {
        "type": "Feature",
        "properties": {"kind": "well", "trees": 30},
        "geometry": {"type": "Point", "coordinates": [3.0225, 44.99]},
    },
]
Path(sys.argv[1]).write_text(json.dumps({"type": "FeatureCollection", "features": features}), encoding="utf-8")
