"""Writes two made-up photos for the site of make_ponds.py into a folder, as a phone does: crack.jpg, taken 3 metres east of the middle of
the site and looking south-east, and gate.jpg, taken near its north-east corner and looking north."""
import sys, os, numpy as np, rasterio, rasterio.shutil
from rasterio.warp import transform

def degrees(value):
    minutes = (abs(value) % 1) * 60
    return f"({int(abs(value))}) ({int(minutes)}) ({(minutes % 1) * 60:.4f})"

def write(path, east, north, direction, shade):
    (longitude,), (latitude,) = transform("EPSG:32631", "EPSG:4326", [east], [north])
    y, x = np.mgrid[0:480, 0:640]
    picture = np.stack([shade + x // 8, shade + y // 6, np.full_like(x, shade)]).astype("uint8")
    with rasterio.MemoryFile() as memory:
        with memory.open(driver="GTiff", width=640, height=480, count=3, dtype="uint8") as d:
            d.write(picture)
            d.update_tags(EXIF_GPSLatitude=degrees(latitude), EXIF_GPSLatitudeRef="N", EXIF_GPSLongitude=degrees(longitude),
                          EXIF_GPSLongitudeRef="E", EXIF_GPSImgDirection=f"({direction})", EXIF_GPSImgDirectionRef="T",
                          EXIF_DateTimeOriginal="2026:08:26 10:11:12")
        with memory.open() as d:
            rasterio.shutil.copy(d, path, driver="JPEG")

os.makedirs(sys.argv[1], exist_ok=True)
write(os.path.join(sys.argv[1], "crack.jpg"), 500033.0, 4982980.0, 135, 60)
write(os.path.join(sys.argv[1], "gate.jpg"), 500057.0, 4982997.0, 0, 120)
