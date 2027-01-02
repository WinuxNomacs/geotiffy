"""Writes a made-up photo over its surface model, and a project of both, for ground.ps1 and ground-wsl.sh: surface.tif is the site of
make_ponds.py, photo.tif three bands of a checked pattern on the same grid, and site.geotiffy the photo on top. Needs the Python
package, so run it with the Python of crates/python/.venv.

    python -I make_ground.py <folder>
"""
import subprocess, sys, numpy as np, geotiffy, rasterio
from pathlib import Path
from rasterio.transform import from_origin

out = Path(sys.argv[1])
subprocess.run([sys.executable, "-I", str(Path(__file__).with_name("make_ponds.py")), str(out / "surface.tif")], check=True)
y, x = np.mgrid[0:800, 0:1200]
checks = ((x // 100 + y // 100) % 2).astype("uint8")
bands = np.stack([90 + 60 * checks, 140 + 40 * checks, 70 + 30 * checks]).astype("uint8")
with rasterio.open(out / "photo.tif", "w", driver="GTiff", width=1200, height=800, count=3, dtype="uint8", crs="EPSG:32631",
                   transform=from_origin(500000, 4983000, 0.05, 0.05), tiled=True, compress="deflate", photometric="RGB") as d:
    d.write(bands)
geotiffy.Project([geotiffy.Layer(str(out / "photo.tif"), name="photo"), geotiffy.Layer(str(out / "surface.tif"), name="surface")]).save(str(out / "site.geotiffy"))
