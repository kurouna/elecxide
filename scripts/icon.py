"""`assets/icons/elecxide.ico` を、2 つの SVG から作る。描くのは Edge に任せる。

    python scripts/icon.py
"""

import struct
import subprocess
import tempfile
import zlib
from pathlib import Path

ICONS = Path(__file__).resolve().parent.parent / "assets/icons"
EDGE = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]
SMALL = 24


def drawn(svg, size, work):
    """透ける地に描いた PNG。"""
    page, png = work / "page.html", work / f"{size}.png"
    image = f'<img src="{svg.as_uri()}" width="{size}" height="{size}" style="display:block">'
    page.write_text(f'<body style="margin:0">{image}', "utf-8")
    subprocess.run([
        EDGE, "--headless=new", "--disable-gpu", f"--user-data-dir={work / 'profile'}", "--hide-scrollbars",
        "--default-background-color=00000000", "--force-device-scale-factor=1", "--window-size=400,400",
        f"--screenshot={png}", page.as_uri(),
    ], check=True, capture_output=True, timeout=60)
    return png.read_bytes()


def pixels(png, size):
    """左上の `size` 四方の RGBA。上の行から。"""
    at, data = 8, b""
    while at < len(png):
        length, kind = struct.unpack_from(">I4s", png, at)
        body = png[at + 8 : at + 8 + length]
        if kind == b"IHDR":
            width, _, depth, color = struct.unpack_from(">IIBB", body)
            assert (depth, color) == (8, 6), "透ける絵ではない"
        data += body if kind == b"IDAT" else b""
        at += length + 12
    data, stride, above, rows = zlib.decompress(data), 4 * width, bytes(4 * width), []
    for y in range(size):
        start = y * (stride + 1)
        method, line = data[start], bytearray(data[start + 1 : start + 1 + stride])
        for x in range(stride):
            left, up, corner = (line[x - 4], above[x], above[x - 4]) if x > 3 else (0, above[x], 0)
            guess = left + up - corner
            paeth = min((left, up, corner), key=lambda v: abs(guess - v))
            line[x] = line[x] + [0, left, up, (left + up) // 2, paeth][method] & 255
        rows.append(bytes(line[: 4 * size]))
        above = bytes(line)
    return rows


def bitmap(rows, size):
    """ico に入れる、下の行から並べた BGRA と、使われない抜き型。"""
    head = struct.pack("<IiiHHIIiiII", 40, size, 2 * size, 1, 32, 0, 0, 0, 0, 0, 0)
    swapped = bytearray(b"".join(reversed(rows)))
    swapped[0::4], swapped[2::4] = swapped[2::4], swapped[0::4]
    return head + bytes(swapped) + bytes((size + 31) // 32 * 4 * size)


def packed(rows, size):
    """大きいものは PNG で入れる。"""
    chunk = lambda kind, body: struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))
    head = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    body = zlib.compress(b"".join(b"\0" + row for row in rows), 9)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", body) + chunk(b"IEND", b"")


with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as work:
    images = []
    for size in SIZES:
        name = "elecxide-small.svg" if size <= SMALL else "elecxide.svg"
        rows = pixels(drawn(ICONS / name, size, Path(work)), size)
        assert any(rows[size // 2]), f"{size}: 何も描かれていない"
        images.append(packed(rows, size) if size == 256 else bitmap(rows, size))
head, at = struct.pack("<HHH", 0, 1, len(SIZES)), 6 + 16 * len(SIZES)
for size, image in zip(SIZES, images):
    head += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(image), at)
    at += len(image)
(ICONS / "elecxide.ico").write_bytes(head + b"".join(images))
print(f"{at} bytes")
