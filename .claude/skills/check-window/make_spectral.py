# Four 16-bit bands of a multispectral camera, named Blue, Green, Red and NIR, holding reflectance times 10 000: a round field of
# plants (bright in near infrared, dark in red) on bare soil, and a pond (dark in near infrared) at the top left.
import sys, numpy as np, rasterio
from rasterio.transform import from_origin
y, x = np.mgrid[0:800, 0:1200].astype("float32")
plants = np.exp(-((x-750)**2+(y-450)**2)/40000)
pond = (x-250)**2+(y-200)**2 < 120**2
soil = 0.25 + 0.03*np.sin(x/40)*np.cos(y/30)
bands = {"Blue": soil*0.6 - 0.05*plants, "Green": soil*0.8 + 0.02*plants, "Red": soil - 0.18*plants, "NIR": soil*1.2 + 0.35*plants}
bands["NIR"][pond], bands["Red"][pond], bands["Green"][pond], bands["Blue"][pond] = 0.02, 0.04, 0.08, 0.1
with rasterio.open(sys.argv[1],"w",driver="GTiff",width=1200,height=800,count=4,dtype="uint16",crs="EPSG:32631",transform=from_origin(500000,4983000,0.1,0.1)) as d:
    for number, (name, values) in enumerate(bands.items(), 1):
        d.write((values*10000).astype("uint16"), number); d.set_band_description(number, name)
