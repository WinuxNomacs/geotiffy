"""Writes a KML with two folders of places, the field with a style of its own, a KMZ that holds the same and a picture laid on
the ground, turned a little, and a GPX with a waypoint and a track, synthetic, for the dialog "Layers of a ... file".

    python -I make_markup.py <folder>
"""

import math
import struct
import sys
import zipfile
import zlib
from pathlib import Path


def png(width, height, colour):
    """A PNG of red, green and blue, each pixel as `colour(x, y)` says."""

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    rows = b"".join(b"\0" + b"".join(bytes(colour(x, y)) for x in range(width)) for y in range(height))
    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")


out = Path(sys.argv[1])
ring = " ".join(f"{3 + 0.4 * math.cos(a / 10):.5f},{45 + 0.3 * math.sin(a / 10):.5f}" for a in range(63))
wells = "".join(
    f"<Placemark><name>well {i}</name><Point><coordinates>{3 + 0.1 * i:.2f},{45 + 0.05 * i:.2f}</coordinates></Point></Placemark>"
    for i in range(-3, 4)
)
places = (
    "<Style id='field'><LineStyle><color>ff00ffff</color><width>4</width></LineStyle>"
    "<PolyStyle><color>8000ff00</color></PolyStyle></Style>"
    f"<Folder><name>Fields</name><Placemark><name>field</name><styleUrl>#field</styleUrl><Polygon><outerBoundaryIs><LinearRing><coordinates>{ring}"
    "</coordinates></LinearRing></outerBoundaryIs></Polygon></Placemark></Folder>"
    f"<Folder><name>Survey</name><Folder><name>Wells</name>{wells}</Folder></Folder>"
)
start = '<?xml version="1.0" encoding="UTF-8"?>\n<kml xmlns="http://www.opengis.net/kml/2.2"><Document><name>Site</name>'
(out / "site.kml").write_text(f"{start}{places}</Document></kml>\n", encoding="utf-8")
# A picture of 64 by 32 pixels in bands of colour, with a white corner at its top left, turned 20 degrees against the clock.
photo = png(64, 32, lambda x, y: (255, 255, 255) if x < 8 and y < 8 else (36 * (x // 8), 120, 255 - 60 * (y // 8)))
overlay = (
    "<GroundOverlay><name>Photo</name><Icon><href>files/photo.png</href></Icon><LatLonBox><north>45.25</north>"
    "<south>44.75</south><east>3.5</east><west>2.5</west><rotation>20</rotation></LatLonBox></GroundOverlay>"
)
with zipfile.ZipFile(out / "site.kmz", "w", zipfile.ZIP_DEFLATED) as archive:
    archive.writestr("doc.kml", f"{start}{places}{overlay}</Document></kml>\n")
    archive.writestr("files/photo.png", photo)
track = "".join(f'<trkpt lat="{45 + 0.2 * math.sin(i / 3):.4f}" lon="{2.6 + 0.08 * i:.3f}"><ele>{100 + i}</ele></trkpt>' for i in range(11))
(out / "walk.gpx").write_text(
    '<?xml version="1.0" encoding="UTF-8"?>\n<gpx version="1.1" creator="test" xmlns="http://www.topografix.com/GPX/1/1">'
    f'<wpt lat="45" lon="2.6"><name>start</name></wpt><trk><name>walk</name><trkseg>{track}</trkseg></trk></gpx>\n',
    encoding="utf-8",
)
