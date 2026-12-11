# SPDX-License-Identifier: GPL-3.0-only
"""Motion capture as Carnegie Mellon's database has it: a skeleton (`.asf`)
and what it did, frame by frame (`.amc`).

A skeleton is a tree of bones, each a direction and a length from where
its parent ends, as the subject stood to be measured: arms out, palms
down. A frame is how far each bone is turned from that, in degrees about
the bone's own axes, and where the root of the tree is. `solve` works the
tree out, so that what is known of every frame is where each bone starts
and how it is turned *in the room*, which is what another skeleton can be
made to follow (`body.py`).

The room has Y up; the subject's left is +X and their front +Z when they
stand as measured. Lengths come out in metres.
"""

from __future__ import annotations

import math
import re
from pathlib import Path

import numpy as np

# The files count in inches over 0.45.
METRES = 0.0254 / 0.45
# Frames a second, of every capture used here.
RATE = 120


def _turned(axis: str, degrees: float) -> np.ndarray:
    c, s = math.cos(math.radians(degrees)), math.sin(math.radians(degrees))
    if axis == "x":
        return np.array([[1, 0, 0], [0, c, -s], [0, s, c]])
    if axis == "y":
        return np.array([[c, 0, s], [0, 1, 0], [-s, 0, c]])
    return np.array([[c, -s, 0], [s, c, 0], [0, 0, 1]])


def _euler(rx: float, ry: float, rz: float) -> np.ndarray:
    """Turned about X, then Y, then Z: the order the files mean."""
    return _turned("z", rz) @ _turned("y", ry) @ _turned("x", rx)


class Skeleton:
    """What an `.asf` file says: the bones, and which hangs from which."""

    def __init__(self, path: Path) -> None:
        text = path.read_text()
        # The root is a bone of no length whose six numbers place the whole.
        self.bones: dict[str, dict] = {
            "root": {"direction": np.zeros(3), "length": 0.0, "axes": np.eye(3), "moves": ["tx", "ty", "tz", "rx", "ry", "rz"]}
        }
        for block in re.findall(r"begin(.*?)end", text.split(":bonedata")[1].split(":hierarchy")[0], re.S):
            bone: dict = {"moves": []}
            for line in block.strip().splitlines():
                key, *words = line.split()
                if key == "name":
                    name = words[0]
                elif key == "direction":
                    bone["direction"] = np.array([float(w) for w in words])
                elif key == "length":
                    bone["length"] = float(words[0]) * METRES
                elif key == "axis":
                    bone["axes"] = _euler(*(float(w) for w in words[:3]))
                elif key == "dof":
                    bone["moves"] = words
            self.bones[name] = bone
        self.parent: dict[str, str] = {}
        for line in text.split(":hierarchy")[1].strip().splitlines():
            first, *children = line.split()
            if first not in ("begin", "end"):
                self.parent |= {child: first for child in children}
        # Parents before children.
        self.order = ["root"]
        for name in self.order:
            self.order += [child for child, parent in self.parent.items() if parent == name]

    def reach(self, name: str) -> np.ndarray:
        """From where a bone starts to where it ends, as measured."""
        return self.bones[name]["direction"] * self.bones[name]["length"]


def frames(path: Path) -> list[dict[str, list[float]]]:
    """What an `.amc` file says: for each frame, each bone's numbers."""
    found: list[dict[str, list[float]]] = []
    for line in path.read_text().splitlines():
        words = line.split()
        if not words or line[0] in "#:":
            continue
        if len(words) == 1 and words[0].isdigit():
            found.append({})
        elif found:
            found[-1][words[0]] = [float(w) for w in words[1:]]
    return found


def solve(skeleton: Skeleton, moves: list[dict[str, list[float]]]) -> tuple[dict[str, np.ndarray], dict[str, np.ndarray]]:
    """For each bone, over the frames given: how it is turned in the room
    from how it was measured (frames × 3 × 3), and where it starts
    (frames × 3)."""
    turned = {name: np.empty((len(moves), 3, 3)) for name in skeleton.order}
    starts = {name: np.empty((len(moves), 3)) for name in skeleton.order}
    for i, frame in enumerate(moves):
        for name in skeleton.order:
            bone = skeleton.bones[name]
            by = dict(zip(bone["moves"], frame.get(name, [])))
            own = bone["axes"] @ _euler(by.get("rx", 0), by.get("ry", 0), by.get("rz", 0)) @ bone["axes"].T
            if name == "root":
                turned[name][i] = own
                starts[name][i] = np.array([by["tx"], by["ty"], by["tz"]]) * METRES
            else:
                up = skeleton.parent[name]
                turned[name][i] = turned[up][i] @ own
                starts[name][i] = starts[up][i] + turned[up][i] @ skeleton.reach(up)
    return turned, starts
