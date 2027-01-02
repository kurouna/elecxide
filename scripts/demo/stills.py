"""`cargo run -p app --example demo` が書き出したものから、`still` の付いた時の画面を PNG に取り出す。

使い方: python scripts/demo/stills.py <書き出したフォルダ> <PNG を置くフォルダ>
"""

import json
import struct
import sys
import zlib
from pathlib import Path


def chunk(kind, body):
    return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))


def png(width, height, pixels):
    """`pixels` は 1 画素 4 バイトの B、G、R、空き。"""
    rgb = bytearray(width * height * 3)
    rgb[0::3], rgb[1::3], rgb[2::3] = pixels[2::4], pixels[1::4], pixels[0::4]
    rows = b"".join(b"\0" + rgb[y * width * 3 : (y + 1) * width * 3] for y in range(height))
    head = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    body = chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b"")
    return b"\x89PNG\r\n\x1a\n" + body


def main(source, out):
    timeline = json.loads((source / "timeline.json").read_text(encoding="utf-8"))
    stills = [(event["at"], *event["texts"]) for event in timeline if event["kind"] == "still"]
    frames = (source / "frames.bin").read_bytes()
    width, height = struct.unpack_from("<2I", frames)
    screen, at = bytearray(width * height * 4), 8
    out.mkdir(parents=True, exist_ok=True)
    for when, name, tall in stills:
        while at < len(frames):
            time, left, top, w, h = struct.unpack_from("<5I", frames, at)
            if time > when:
                break
            at += 20
            for y in range(top, top + h):
                begin = (y * width + left) * 4
                screen[begin : begin + w * 4] = frames[at : at + w * 4]
                at += w * 4
        tall = min(int(tall), height)
        (out / f"{name}.png").write_bytes(png(width, tall, screen[: width * tall * 4]))
        print(out / f"{name}.png")


main(Path(sys.argv[1]), Path(sys.argv[2]))
