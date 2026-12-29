"""Prints files into a check's log as base64 (pictures as small PNGs), for where its artifacts can't be fetched.

usage: files-to-log.py <file or folder>...
"""
import base64
import pathlib
import struct
import sys
import zlib


def png(ppm: bytes) -> bytes:
    kind, width, height = ppm.split(maxsplit=3)[:3]
    head = b" ".join([kind, width, height]) + b" 255\n"
    pixels = ppm[len(head):]
    w, h = int(width), int(height)
    rows = b"".join(b"\0" + pixels[3 * w * y : 3 * w * (y + 1)] for y in range(h))

    def chunk(name: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))

    size = struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", size) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b"")


for asked in map(pathlib.Path, sys.argv[1:]):
    for file in sorted(asked.iterdir()) if asked.is_dir() else [asked]:
        data, name = file.read_bytes(), file.name
        if file.suffix == ".ppm":
            data, name = png(data), file.stem + ".png"
        print(f"FILE {name} {len(data)}")
        text = base64.b64encode(data).decode()
        for i in range(0, len(text), 4000):
            print("DATA", text[i : i + 4000])
