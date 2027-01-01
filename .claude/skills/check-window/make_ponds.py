"""Writes the surface model of a made-up site, 60 by 40 metres with pixels of 5 cm: ground that falls to the west, a hollow 25 cm deep
in its middle and one of 10 cm to the south-west, and a building 4 metres high whose roof has a rim of 30 cm."""
import sys, numpy as np, rasterio
from rasterio.transform import from_origin
y, x = np.mgrid[0:800, 0:1200].astype("float32")
dish = lambda column, row, wide, deep: deep * np.clip(1 - np.hypot(x - column, y - row) * 0.05 / wide, 0, None)
inside = lambda rim: (x >= 800 + rim) & (x < 1050 - rim) & (y >= 100 + rim) & (y < 300 - rim)
z = 20 + 0.0005 * x - dish(600, 400, 5, 0.25) - dish(250, 600, 2, 0.1) + np.where(inside(0), np.where(inside(8), 4.0, 4.3), 0)
with rasterio.open(sys.argv[1],"w",driver="GTiff",width=1200,height=800,count=1,dtype="float32",crs="EPSG:32631",transform=from_origin(500000,4983000,0.05,0.05),tiled=True,compress="zstd") as d: d.write(z.astype("float32"),1)
