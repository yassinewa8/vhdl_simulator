"""Draws the app's icon: a clock and a data signal on a dark tile.

    python scripts/installer/make-icon.py

Writes crates/app/icon.png (used by the window) and
scripts/installer/nvc-studio.ico (used by the installer and shortcuts).
Only needed again if the drawing changes. Uses nothing outside Python.
"""

import struct
import zlib
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
SIZES = [16, 24, 32, 48, 64, 256]
SAMPLES = 4  # each pixel is averaged from 4 x 4 points, for smooth edges

TILE = (24, 32, 44)
CLOCK = (74, 201, 126)
DATA = (92, 168, 255)

# Lines on a 16 x 16 grid: x, y corner points.
CLOCK_LINE = [(2, 7), (4, 7), (4, 3.5), (6.7, 3.5), (6.7, 7), (9.4, 7), (9.4, 3.5), (12, 3.5), (12, 7), (14, 7)]
DATA_LINE = [(2, 12.5), (6.7, 12.5), (6.7, 9.5), (12, 9.5), (12, 12.5), (14, 12.5)]
HALF_WIDTH = 0.6
CORNER = 3


def on_line(x, y, line):
    """True if (x, y) is on one of the line's horizontal or vertical parts."""
    for (x1, y1), (x2, y2) in zip(line, line[1:]):
        if (min(x1, x2) - HALF_WIDTH <= x <= max(x1, x2) + HALF_WIDTH
                and min(y1, y2) - HALF_WIDTH <= y <= max(y1, y2) + HALF_WIDTH):
            return True
    return False


def in_tile(x, y):
    dx = max(CORNER - x, x - (16 - CORNER), 0)
    dy = max(CORNER - y, y - (16 - CORNER), 0)
    return dx * dx + dy * dy <= CORNER * CORNER


def colour_at(x, y):
    if not in_tile(x, y):
        return None
    if on_line(x, y, CLOCK_LINE):
        return CLOCK
    if on_line(x, y, DATA_LINE):
        return DATA
    return TILE


def pixel(column, row, size):
    points = [colour_at((column + (i + 0.5) / SAMPLES) * 16 / size, (row + (j + 0.5) / SAMPLES) * 16 / size)
              for i in range(SAMPLES) for j in range(SAMPLES)]
    solid = [p for p in points if p]
    if not solid:
        return bytes(4)
    average = [round(sum(p[c] for p in solid) / len(solid)) for c in range(3)]
    return bytes(average + [round(255 * len(solid) / len(points))])


def png(size):
    rows = b"".join(b"\0" + b"".join(pixel(x, y, size) for x in range(size)) for y in range(size))

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    header = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b"")


def ico(images):
    offset = 6 + 16 * len(images)
    directory = struct.pack("<HHH", 0, 1, len(images))
    for size, data in images:
        directory += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
    return directory + b"".join(data for _, data in images)


images = [(size, png(size)) for size in SIZES]
(REPO / "crates/app/icon.png").write_bytes(dict(images)[256])
(REPO / "scripts/installer/nvc-studio.ico").write_bytes(ico(images))
