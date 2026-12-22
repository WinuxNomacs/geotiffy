# Three stockpiles on a slope, a layer of their outlines named by "name" (one named "Gravel <fine>", which the report must show as text),
# and a project with both, outlines on top. Needs the Python package, so run it with the Python of crates/python/.venv.
import json, sys
import numpy as np
import geotiffy
o = sys.argv[1]
west, north, side, size = 500000.0, 4983000.0, 0.5, 400
y, x = np.mgrid[0:size, 0:size].astype("float32")
cone = lambda cx, cy, r, h: np.clip(h * (1 - np.hypot(x - cx, y - cy) / r), 0, None)
ridge = np.clip(6 * (1 - np.abs(y - 300) / 25), 0, None) * ((x > 60) & (x < 260))
surface = 100 + 0.02 * x + 0.01 * y + cone(100, 100, 60, 12) + cone(280, 120, 45, 8) + ridge
bounds = (west, north - size * side, west + size * side, north)
geotiffy.write(f"{o}/site.tif", surface.astype("float32"), units="m", crs=32631, bounds=bounds)
place = lambda column, row: [west + column * side, north - row * side]
box = lambda left, top, right, bottom: [place(left, top), place(right, top), place(right, bottom), place(left, bottom), place(left, top)]
piles = [("North pile", box(35, 35, 165, 165)), ("Gravel <fine>", box(230, 70, 330, 170)), ("Long heap", box(55, 270, 265, 330))]
features = [{"type": "Feature", "properties": {"name": name}, "geometry": {"type": "Polygon", "coordinates": [ring]}} for name, ring in piles]
crs = {"type": "name", "properties": {"name": "EPSG:32631"}}
with open(f"{o}/piles.geojson", "w") as file:
    json.dump({"type": "FeatureCollection", "crs": crs, "features": features}, file)
geotiffy.Project([geotiffy.Layer(f"{o}/piles.geojson"), geotiffy.Layer(f"{o}/site.tif")]).save(f"{o}/piles.geotiffy")
