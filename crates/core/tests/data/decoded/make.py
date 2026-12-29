"""Makes the files of this folder. Nothing in them is real: every pixel follows from `level` below, which the tests know too.

uv run --no-project --with rasterio==1.5.2 --with imagecodecs==2026.11.11 --with tifffile==2026.12.12 python -I make.py <folder>
"""

import sys
from pathlib import Path

import imagecodecs
import numpy as np
import rasterio
import tifffile
from rasterio.transform import Affine

folder = Path(sys.argv[1])
WIDTH, HEIGHT = 300, 200


def level(bands, factor=1, dtype="uint8"):
    y, x = np.mgrid[0:HEIGHT, 0:WIDTH]
    return np.stack([(x // 2 + y // 3 + band * 10) * factor for band in range(bands)]).astype(dtype)


def jpeg2000(name, pixels, **options):
    about = {
        "driver": "JP2OpenJPEG",
        "width": WIDTH,
        "height": HEIGHT,
        "count": len(pixels),
        "dtype": pixels.dtype,
        "crs": "EPSG:32631",
        "transform": Affine(10, 0, 500_000, 0, -10, 4_983_000),
        "QUALITY": 100,
        "REVERSIBLE": "YES",
        "BLOCKXSIZE": 128,
        "BLOCKYSIZE": 96,
        "RESOLUTIONS": 3,
    }
    with rasterio.open(folder / name, "w", **(about | options)) as file:
        file.write(pixels)
    # What GDAL knows of a bare codestream it keeps beside it.
    (folder / f"{name}.aux.xml").unlink(missing_ok=True)
    with rasterio.open(folder / name, overview_level=0) as file:
        print(name, "half the size, sums of the bands:", file.shape, [int(band.sum()) for band in file.read().astype("int64")])


jpeg2000("colours.jp2", level(3), photometric="RGB")
jpeg2000("opacity.jp2", level(4), photometric="RGB", ALPHA="YES")
# Its place is only in GML, in a system whose coordinates start with the north.
jpeg2000("heights.jp2", level(1, 7, "int16") - 900, GeoJP2="NO", crs="EPSG:31467")
jpeg2000("bare.j2k", level(1), CODEC="J2K")
jpeg2000("untiled.jp2", level(1, 11, "uint16"), BLOCKXSIZE=512, BLOCKYSIZE=512)

together = np.moveaxis
(folder / "opacity.jxl").write_bytes(imagecodecs.jpegxl_encode(together(level(4), 0, -1), lossless=True))
(folder / "heights.jxl").write_bytes(imagecodecs.jpegxl_encode(level(1, 0.25, "float32")[0], lossless=True))

# The tags of a GeoTIFF: the size of a pixel, a corner, and the coordinate system.
place = [
    (33550, "d", 3, (10.0, 10.0, 0.0)),
    (33922, "d", 6, (0.0, 0.0, 0.0, 500_000.0, 4_983_000.0, 0.0)),
    (34735, "H", 16, (1, 1, 0, 3, 1024, 0, 1, 1, 1025, 0, 1, 1, 3072, 0, 1, 32631)),
]
exact = {"compression": "jpegxl", "compressionargs": {"lossless": True}}
# Numbers with the highest byte first, a smaller version, and a mask that is stored in another way.
with tifffile.TiffWriter(folder / "inside.tif", byteorder=">") as file:
    pixels = level(1, 11, "uint16")[0]
    mask = np.ones((HEIGHT, WIDTH), bool)
    mask[:50, :60] = False
    options = {"tile": (128, 128), "metadata": None}
    file.write(pixels, extratags=[(*tag, True) for tag in place], **options, **exact)
    file.write(mask, subfiletype=4, photometric="mask", compression="deflate", **options)
    file.write(pixels[::2, ::2], subfiletype=1, **options, **exact)
tifffile.imwrite(
    folder / "strips.tif", together(level(3), 0, -1), rowsperstrip=64, photometric="rgb", metadata=None, **exact
)
tifffile.imwrite(
    folder / "apart.tif", level(3), tile=(128, 128), planarconfig="separate", photometric="rgb", metadata=None, **exact
)
# The last strip of each band is shorter than the others.
tifffile.imwrite(
    folder / "apart-strips.tif",
    level(3),
    rowsperstrip=64,
    planarconfig="separate",
    photometric="rgb",
    metadata=None,
    **exact,
)
