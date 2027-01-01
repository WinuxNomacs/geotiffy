import json
import sqlite3
import struct
import threading
import time
import zipfile
import zlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import numpy as np
import pytest

import geotiffy

SURVEY = Path(__file__).parents[2] / "core" / "tests" / "data" / "aukerman"


@pytest.fixture
def survey():
    """Pieces of a real drone survey: `dsm.tif`, `dtm.tif` and `orthophoto.tif`."""
    return SURVEY


@pytest.fixture
def heights():
    """Heights on 300 x 200 pixels, with a hole. Each is exact in 32 bits."""
    rows, columns = np.mgrid[0:200, 0:300]
    heights = ((3 * columns + 7 * rows) * 0.25).astype("float32")
    heights[20:40, 50:90] = np.nan
    return heights


@pytest.fixture
def hills(tmp_path, heights):
    """Those heights as a file, whose pixels are 10 m wide and 5 m high."""
    path = tmp_path / "hills.tif"
    geotiffy.write(path, heights, crs=32631, bounds=(500000, 4982000, 503000, 4983000), nodata=-9999)
    return path


@pytest.fixture(autouse=True, scope="session")
def own_tiles(tmp_path_factory):
    """Tests leave the tiles that the user has kept alone."""
    with pytest.MonkeyPatch.context() as patch:
        patch.setenv("GEOTIFFY_SETTINGS", str(tmp_path_factory.mktemp("settings") / "settings.json"))
        yield


class TileServer:
    """A service of map tiles on this computer only. Each tile has one colour."""

    def __init__(self):
        self.asked = []
        self.status = 200
        self.delay = 0.0
        ours = self

        class Handler(BaseHTTPRequestHandler):
            def do_GET(self):
                ours.asked.append(self.path)
                time.sleep(ours.delay)
                level, x, y = self.path.split("?")[0].strip("/").removesuffix(".png").split("/")
                body = png(tile_colour(int(level), int(x), int(y))) if ours.status == 200 else b""
                self.send_response(ours.status)
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, *_):
                pass

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.server.handle_error = lambda *_: None  # Whoever asked may be gone.
        self.url = f"http://127.0.0.1:{self.server.server_port}/{{z}}/{{x}}/{{y}}.png"
        threading.Thread(target=self.server.serve_forever, daemon=True).start()


@pytest.fixture
def tiles():
    server = TileServer()
    yield server
    server.server.shutdown()
    server.server.server_close()


def tile_colour(level, x, y):
    return (level * 10, x % 256, y % 256, 255)


def png(colour, side=256):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    header = struct.pack(">IIBBBBB", side, side, 8, 6, 0, 0, 0)
    rows = zlib.compress((b"\0" + bytes(colour) * side) * side)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", rows) + chunk(b"IEND", b"")


def write_mission(path, *waypoints, mode="WGS84"):
    """A mission of a drone with one route. Each waypoint is a longitude, a latitude and a height."""
    places = "".join(
        f"<Placemark><Point><coordinates>{x},{y}</coordinates></Point>"
        f"<wpml:executeHeight>{height}</wpml:executeHeight></Placemark>"
        for x, y, height in waypoints
    )
    whole = (
        '<kml xmlns="http://www.opengis.net/kml/2.2" xmlns:wpml="http://www.dji.com/wpmz/1.0.6"><Document><Folder>'
        f"<wpml:executeHeightMode>{mode}</wpml:executeHeightMode>{places}</Folder></Document></kml>"
    )
    with zipfile.ZipFile(path, "w") as archive:
        archive.writestr("wpmz/waylines.wpml", whole)


def write_polygons(path, *features, epsg=32631, column="name"):
    """A GeoJSON file. Each feature has its corners, and a name in this column."""
    system = {"type": "name", "properties": {"name": f"urn:ogc:def:crs:EPSG::{epsg}"}}
    written = [
        {
            "type": "Feature",
            "properties": {column: feature["name"]},
            "geometry": {"type": "Polygon", "coordinates": [[*feature["corners"], feature["corners"][0]]]},
        }
        for feature in features
    ]
    path.write_text(json.dumps({"type": "FeatureCollection", "crs": system, "features": written}))


def names(folder):
    return sorted(file.name for file in folder.iterdir())


WGS84 = (
    'GEOGCS["WGS 84",DATUM["WGS_1984",SPHEROID["WGS 84",6378137,298.257223563]],PRIMEM["Greenwich",0],'
    'UNIT["degree",0.0174532925199433],AUTHORITY["EPSG","4326"]]'
)


def write_geopackage(path, layers):
    """Writes a GeoPackage of points as its standard describes it, without the engine: each layer is a table whose rows have
    a place in degrees and a name."""
    database = sqlite3.connect(path)
    database.executescript(
        """
        PRAGMA application_id = 1196444487;
        PRAGMA user_version = 10200;
        CREATE TABLE gpkg_spatial_ref_sys (srs_name TEXT NOT NULL, srs_id INTEGER NOT NULL PRIMARY KEY,
            organization TEXT NOT NULL, organization_coordsys_id INTEGER NOT NULL, definition TEXT NOT NULL,
            description TEXT);
        CREATE TABLE gpkg_contents (table_name TEXT NOT NULL PRIMARY KEY, data_type TEXT NOT NULL,
            identifier TEXT UNIQUE, description TEXT DEFAULT '',
            last_change DATETIME NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
            min_x DOUBLE, min_y DOUBLE, max_x DOUBLE, max_y DOUBLE, srs_id INTEGER);
        CREATE TABLE gpkg_geometry_columns (table_name TEXT NOT NULL, column_name TEXT NOT NULL,
            geometry_type_name TEXT NOT NULL, srs_id INTEGER NOT NULL, z TINYINT NOT NULL, m TINYINT NOT NULL,
            CONSTRAINT pk_geom_cols PRIMARY KEY (table_name, column_name));
        INSERT INTO gpkg_spatial_ref_sys VALUES ('Undefined Cartesian', -1, 'NONE', -1, 'undefined', NULL);
        INSERT INTO gpkg_spatial_ref_sys VALUES ('Undefined geographic', 0, 'NONE', 0, 'undefined', NULL);
        """
    )
    database.execute("INSERT INTO gpkg_spatial_ref_sys VALUES ('WGS 84', 4326, 'EPSG', 4326, ?, NULL)", (WGS84,))
    for name, points in layers.items():
        database.execute(f'CREATE TABLE "{name}" (fid INTEGER PRIMARY KEY AUTOINCREMENT, geom POINT, name TEXT)')
        database.execute(
            "INSERT INTO gpkg_contents (table_name, data_type, identifier, srs_id) VALUES (?, 'features', ?, 4326)",
            (name, name),
        )
        database.execute("INSERT INTO gpkg_geometry_columns VALUES (?, 'geom', 'POINT', 4326, 0, 0)", (name,))
        for x, y, called in points:
            # The header of the standard, for little-endian numbers and without an envelope, and then the point as WKB.
            shape = b"GP\x00\x01" + struct.pack("<i", 4326) + struct.pack("<BIdd", 1, 1, x, y)
            database.execute(f'INSERT INTO "{name}" (geom, name) VALUES (?, ?)', (shape, called))
    database.commit()
    database.close()


def add_raster_to_geopackage(path, name, tile, bounds):
    """Adds a raster to a GeoPackage as its standard describes it, without the engine: one picture of 256 pixels a side,
    which lies at these bounds in degrees."""
    west, south, east, north = bounds
    database = sqlite3.connect(path)
    database.executescript(
        """
        CREATE TABLE IF NOT EXISTS gpkg_tile_matrix_set (table_name TEXT NOT NULL PRIMARY KEY, srs_id INTEGER NOT NULL,
            min_x DOUBLE NOT NULL, min_y DOUBLE NOT NULL, max_x DOUBLE NOT NULL, max_y DOUBLE NOT NULL);
        CREATE TABLE IF NOT EXISTS gpkg_tile_matrix (table_name TEXT NOT NULL, zoom_level INTEGER NOT NULL,
            matrix_width INTEGER NOT NULL, matrix_height INTEGER NOT NULL, tile_width INTEGER NOT NULL,
            tile_height INTEGER NOT NULL, pixel_x_size DOUBLE NOT NULL, pixel_y_size DOUBLE NOT NULL,
            CONSTRAINT pk_ttm PRIMARY KEY (table_name, zoom_level));
        """
    )
    database.execute(
        f'CREATE TABLE "{name}" (id INTEGER PRIMARY KEY AUTOINCREMENT, zoom_level INTEGER NOT NULL, '
        "tile_column INTEGER NOT NULL, tile_row INTEGER NOT NULL, tile_data BLOB NOT NULL, "
        "UNIQUE (zoom_level, tile_column, tile_row))"
    )
    database.execute(
        "INSERT INTO gpkg_contents (table_name, data_type, identifier, min_x, min_y, max_x, max_y, srs_id) "
        "VALUES (?, 'tiles', ?, ?, ?, ?, ?, 4326)",
        (name, name, west, south, east, north),
    )
    database.execute("INSERT INTO gpkg_tile_matrix_set VALUES (?, 4326, ?, ?, ?, ?)", (name, west, south, east, north))
    pixel = ((east - west) / 256, (north - south) / 256)
    database.execute("INSERT INTO gpkg_tile_matrix VALUES (?, 0, 1, 1, 256, 256, ?, ?)", (name, *pixel))
    database.execute(
        f'INSERT INTO "{name}" (zoom_level, tile_column, tile_row, tile_data) VALUES (0, 0, 0, ?)', (tile,)
    )
    database.commit()
    database.close()


def write_photo(path, place=None, direction=None, taken=None):
    """Writes a small JPEG as a camera does: with its `place` as longitude and latitude, the `direction` it looked in,
    and when it was `taken`, as "2027:01:31 12:00:00", each only when given."""
    geotiffy.write(path, np.full((3, 24, 32), 120, "uint8"), compression="jpeg")

    def directory(entries, start):
        """An image file directory of TIFF that begins at `start`: its entries, and then what does not fit into them."""
        head, data = struct.pack("<H", len(entries)), b""
        after = start + 2 + 12 * len(entries) + 4
        for tag, kind, count, value in sorted(entries):
            if len(value) > 4:
                head += struct.pack("<HHII", tag, kind, count, after + len(data))
                data += value + b"\0" * (len(value) % 2)
            else:
                head += struct.pack("<HHI", tag, kind, count) + value.ljust(4, b"\0")
        return head + struct.pack("<I", 0) + data

    def fractions(*numbers):
        return b"".join(struct.pack("<II", round(number * 100000), 100000) for number in numbers)

    def parts(degrees):
        degrees = abs(degrees)
        minutes = (degrees - int(degrees)) * 60
        return fractions(int(degrees), int(minutes), (minutes - int(minutes)) * 60)

    ascii_, long_, fraction = 2, 4, 5
    where = []
    if place is not None:
        longitude, latitude = place
        where += [(1, ascii_, 2, b"N\0" if latitude >= 0 else b"S\0"), (2, fraction, 3, parts(latitude))]
        where += [(3, ascii_, 2, b"E\0" if longitude >= 0 else b"W\0"), (4, fraction, 3, parts(longitude))]
    if direction is not None:
        where += [(16, ascii_, 2, b"T\0"), (17, fraction, 1, fractions(direction))]
    first = []
    if taken is not None:
        first.append((0x0132, ascii_, 20, taken.encode("ascii") + b"\0"))
    if where:
        # Where the second directory begins: after the first, which holds this entry too.
        size = len(directory([*first, (0x8825, long_, 1, b"")], 8))
        first.append((0x8825, long_, 1, struct.pack("<I", 8 + size)))
    said = b"II*\0" + struct.pack("<I", 8) + directory(first, 8)
    if where:
        said += directory(where, len(said))
    said = b"Exif\0\0" + said
    picture = Path(path).read_bytes()
    assert picture[:2] == b"\xff\xd8"
    Path(path).write_bytes(picture[:2] + b"\xff\xe1" + struct.pack(">H", len(said) + 2) + said + picture[2:])
