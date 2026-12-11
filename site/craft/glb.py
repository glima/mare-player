# SPDX-License-Identifier: GPL-3.0-only
"""Binary glTF files, read and written by hand: what is in one is a JSON
document and one run of numbers the document points into."""

from __future__ import annotations

import json
import struct
from pathlib import Path

import numpy as np

KINDS = {5120: np.int8, 5121: np.uint8, 5122: np.int16, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}
WIDTHS = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}
# What a run of numbers is for, where a reader wants to be told.
VERTICES, CORNERS = 34962, 34963


def read(data: bytes) -> tuple[dict, bytes]:
    """The document of a file, and its numbers."""
    magic, _, length = struct.unpack_from("<4sII", data, 0)
    if magic != b"glTF":
        raise ValueError("not a binary glTF file")
    at, document, numbers = 12, {}, b""
    while at < length:
        size, kind = struct.unpack_from("<I4s", data, at)
        if kind == b"JSON":
            document = json.loads(data[at + 8:at + 8 + size])
        elif kind == b"BIN\0":
            numbers = data[at + 8:at + 8 + size]
        at += 8 + size
    return document, numbers


def numbers_of(document: dict, numbers: bytes, accessor: int) -> np.ndarray:
    """What one accessor of a file points at, a row for each thing."""
    found = document["accessors"][accessor]
    view = document["bufferViews"][found["bufferView"]]
    kind, width = KINDS[found["componentType"]], WIDTHS[found["type"]]
    start = view.get("byteOffset", 0) + found.get("byteOffset", 0)
    step = view.get("byteStride") or np.dtype(kind).itemsize * width
    rows = np.ndarray((found["count"], width), kind, numbers, start, (step, np.dtype(kind).itemsize))
    return np.array(rows)


class Writer:
    """The numbers of a file being written."""

    def __init__(self) -> None:
        self.numbers = bytearray()
        self.views: list[dict] = []
        self.accessors: list[dict] = []

    def add(self, rows: np.ndarray, width: str, use: int | None = None, bounds: bool = False) -> int:
        """Keep `rows`, and say which accessor they are. `bounds` says
        the least and the most of them too, as positions and times must."""
        rows = np.ascontiguousarray(rows)
        self.numbers += b"\0" * (-len(self.numbers) % 4)
        view = {"buffer": 0, "byteOffset": len(self.numbers), "byteLength": rows.nbytes}
        if use:
            view["target"] = use
        self.numbers += rows.tobytes()
        self.views.append(view)
        kind = next(code for code, of in KINDS.items() if of == rows.dtype.type)
        accessor = {"bufferView": len(self.views) - 1, "componentType": kind, "count": len(rows), "type": width}
        if bounds:
            flat = rows.reshape(len(rows), -1)
            accessor |= {"min": flat.min(0).tolist(), "max": flat.max(0).tolist()}
        self.accessors.append(accessor)
        return len(self.accessors) - 1

    def write(self, path: Path, document: dict) -> None:
        document = document | {"buffers": [{"byteLength": len(self.numbers)}], "bufferViews": self.views, "accessors": self.accessors}
        text = json.dumps(document, separators=(",", ":")).encode()
        text += b" " * (-len(text) % 4)
        numbers = bytes(self.numbers) + b"\0" * (-len(self.numbers) % 4)
        path.write_bytes(
            struct.pack("<4sII", b"glTF", 2, 28 + len(text) + len(numbers))
            + struct.pack("<I4s", len(text), b"JSON") + text
            + struct.pack("<I4s", len(numbers), b"BIN\0") + numbers
        )
