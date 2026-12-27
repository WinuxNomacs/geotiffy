"""Writes into the folder given what the six jobs of a surveyor need, all made up, with a project for each: accuracy, stockpiles, change,
ground, cad and page. Needs the Python package, so run it with the Python of crates/python/.venv."""
import json
import pathlib
import sys

import numpy as np

import geotiffy

out = pathlib.Path(sys.argv[1])
WEST, NORTH, SIDE, SIZE = 500000.0, 4983000.0, 0.5, 400
row, column = np.mgrid[0:SIZE, 0:SIZE].astype("float64")


def ground(x, y):
    """Slopes, with bumps that never repeat, so that two surveys can be lined up."""
    bumps = sum(np.sin(x / a + c) * np.cos(y / b - c) * h for a, b, c, h in [(37, 53, 0, 3), (17, 23, 1, 1.2), (71, 29, 2, 2), (11, 13, 3, 0.4)])
    return 100 + 0.04 * x + 0.02 * y + bumps


def write(name, heights):
    bounds = (WEST, NORTH - SIZE * SIDE, WEST + SIZE * SIDE, NORTH)
    geotiffy.write(str(out / name), heights.astype("float32"), units="m", crs=32631, bounds=bounds)


def features(name, shapes):
    listed = [{"type": "Feature", "properties": {"name": label}, "geometry": shape} for label, shape in shapes]
    system = {"type": "name", "properties": {"name": "EPSG:32631"}}
    (out / name).write_text(json.dumps({"type": "FeatureCollection", "crs": system, "features": listed}))


def place(x, y, *height):
    return [WEST + x * SIDE, NORTH - y * SIDE, *height]


def cone(x, y, radius, height):
    return np.clip(height * (1 - np.hypot(column - x, row - y) / radius), 0, None)


def project(name, *layers):
    geotiffy.Project([geotiffy.Layer(str(out / layer)) for layer in layers]).save(str(out / f"{name}.geotiffy"))


write("june.tif", ground(column, row) + cone(280, 120, 45, 8))
# Placed 1.5 m east and 1 m south of where it was taken.
write("may.tif", ground(column + 3 * -1, row - 2))
write("site.tif", 100 + 0.02 * column + 0.01 * row + cone(100, 100, 60, 12) + cone(280, 120, 45, 8))
houses = sum(9.0 * ((abs(column - x) < 20) & (abs(row - y) < 14)) for x, y in [(90, 90), (200, 160), (310, 260), (120, 310)])
write("surface.tif", 100 + 0.02 * column + 0.01 * row + houses)
points = [(f"P{i}", 25 + (i * 97) % 350, 25 + (i * 61) % 350) for i in range(1, 21)]
features("points.geojson", [(n, {"type": "Point", "coordinates": place(x + 0.5, y + 0.5, float(ground(x, y)) + 0.03)}) for n, x, y in points])
box = lambda left, top, right, bottom: [place(left, top), place(right, top), place(right, bottom), place(left, bottom), place(left, top)]
piles = [("North pile", box(35, 35, 165, 165)), ("East pile", box(230, 70, 330, 170))]
features("piles.geojson", [(n, {"type": "Polygon", "coordinates": [ring]}) for n, ring in piles])
project("accuracy", "points.geojson", "may.tif")
project("stockpiles", "piles.geojson", "site.tif")
project("change", "june.tif", "may.tif")
project("ground", "surface.tif")
project("cad", "june.tif")
project("page", "june.tif")
