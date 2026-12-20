"""Writes a KML with two folders of places, the field with a style of its own, and a GPX with a waypoint and a track, synthetic,
for the dialog "Layers of a ... file".

    python -I make_markup.py <folder>
"""

import math
import sys
from pathlib import Path

out = Path(sys.argv[1])
ring = " ".join(f"{3 + 0.4 * math.cos(a / 10):.5f},{45 + 0.3 * math.sin(a / 10):.5f}" for a in range(63))
wells = "".join(
    f"<Placemark><name>well {i}</name><Point><coordinates>{3 + 0.1 * i:.2f},{45 + 0.05 * i:.2f}</coordinates></Point></Placemark>"
    for i in range(-3, 4)
)
(out / "site.kml").write_text(
    '<?xml version="1.0" encoding="UTF-8"?>\n<kml xmlns="http://www.opengis.net/kml/2.2"><Document><name>Site</name>'
    "<Style id='field'><LineStyle><color>ff00ffff</color><width>4</width></LineStyle>"
    "<PolyStyle><color>8000ff00</color></PolyStyle></Style>"
    f"<Folder><name>Fields</name><Placemark><name>field</name><styleUrl>#field</styleUrl><Polygon><outerBoundaryIs><LinearRing><coordinates>{ring}"
    "</coordinates></LinearRing></outerBoundaryIs></Polygon></Placemark></Folder>"
    f"<Folder><name>Survey</name><Folder><name>Wells</name>{wells}</Folder></Folder></Document></kml>\n",
    encoding="utf-8",
)
track = "".join(f'<trkpt lat="{45 + 0.2 * math.sin(i / 3):.4f}" lon="{2.6 + 0.08 * i:.3f}"><ele>{100 + i}</ele></trkpt>' for i in range(11))
(out / "walk.gpx").write_text(
    '<?xml version="1.0" encoding="UTF-8"?>\n<gpx version="1.1" creator="test" xmlns="http://www.topografix.com/GPX/1/1">'
    f'<wpt lat="45" lon="2.6"><name>start</name></wpt><trk><name>walk</name><trkseg>{track}</trkseg></trk></gpx>\n',
    encoding="utf-8",
)
