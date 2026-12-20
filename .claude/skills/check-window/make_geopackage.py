"""Writes a GeoPackage with two rasters and a layer of points: the hills of make_sample.py as "ground" (numbers with
fractions, in TIFF tiles), how steep they are from west to east as "shade" (bytes, in PNG tiles), and "wells"."""
import sqlite3, struct, sys, numpy as np, rasterio
from rasterio.transform import from_origin
y, x = np.mgrid[0:1500, 0:2200].astype("float32")
z = 400*np.exp(-((x-700)**2+(y-600)**2)/90000) + 650*np.exp(-((x-1500)**2+(y-900)**2)/160000) + 25*np.sin(x/60)*np.cos(y/45) + 0.05*x
shade = np.clip(128 + 40*np.gradient(z, axis=1), 0, 255).astype("uint8")
place = dict(width=2200, height=1500, count=1, crs="EPSG:32631", transform=from_origin(500000, 4983000, 10, 10))
with rasterio.open(sys.argv[1], "w", driver="GPKG", dtype="float32", RASTER_TABLE="ground", TILE_FORMAT="TIFF", **place) as d: d.write(z, 1)
with rasterio.open(sys.argv[1], "w", driver="GPKG", dtype="uint8", RASTER_TABLE="shade", TILE_FORMAT="PNG", APPEND_SUBDATASET="YES", **place) as d: d.write(shade, 1)
database = sqlite3.connect(sys.argv[1])
database.executescript("""
    CREATE TABLE IF NOT EXISTS gpkg_geometry_columns (table_name TEXT NOT NULL, column_name TEXT NOT NULL,
        geometry_type_name TEXT NOT NULL, srs_id INTEGER NOT NULL, z TINYINT NOT NULL, m TINYINT NOT NULL,
        CONSTRAINT pk_geom_cols PRIMARY KEY (table_name, column_name));
    CREATE TABLE wells (fid INTEGER PRIMARY KEY AUTOINCREMENT, geom POINT, name TEXT);
    INSERT INTO gpkg_contents (table_name, data_type, identifier, srs_id) VALUES ('wells', 'features', 'wells', 32631);
    INSERT INTO gpkg_geometry_columns VALUES ('wells', 'geom', 'POINT', 32631, 0, 0);
""")
for east, north, name in [(507000, 4977000, "west"), (515000, 4974000, "east"), (511000, 4970000, "south")]:
    # The header of the standard, for little-endian numbers and without an envelope, and then the point as WKB.
    shape = b"GP\x00\x01" + struct.pack("<i", 32631) + struct.pack("<BIdd", 1, 1, east, north)
    database.execute("INSERT INTO wells (geom, name) VALUES (?, ?)", (shape, name))
database.commit()
database.close()
