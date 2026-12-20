# A photo of fields in colour and the hills under it, as two files of the same place, and a project with both: the photo on top, the
# heights below it. Needs the Python package, so run it with the Python of crates/python/.venv.
import sys, numpy as np, geotiffy, rasterio
from rasterio.transform import from_origin
o=sys.argv[1]
y, x = np.mgrid[0:1000, 0:1400].astype("float32")
z = 300*np.exp(-((x-450)**2+(y-400)**2)/40000) + 500*np.exp(-((x-1000)**2+(y-600)**2)/70000) + 15*np.sin(x/40)*np.cos(y/30)
fields = ((x//200 + y//160) % 3).astype("uint8")
photo = np.stack([np.choose(fields, colour).astype("uint8") for colour in ([90,200,170],[170,190,120],[60,150,90])])
place = dict(crs="EPSG:32631", transform=from_origin(500000,4983000,2,2), tiled=True, compress="zstd")
with rasterio.open(f"{o}/heights.tif","w",driver="GTiff",width=1400,height=1000,count=1,dtype="float32",nodata=-9999,**place) as d: d.write(z,1)
with rasterio.open(f"{o}/photo.tif","w",driver="GTiff",width=1400,height=1000,count=3,dtype="uint8",photometric="RGB",**place) as d: d.write(photo)
geotiffy.Project([geotiffy.Layer(f"{o}/photo.tif"),geotiffy.Layer(f"{o}/heights.tif")]).save(f"{o}/shaded.geotiffy")
