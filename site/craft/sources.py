# SPDX-License-Identifier: GPL-3.0-only
"""What the scene has that was not made here, fetched as its makers
published it: the body under the dancers' costumes and the motion they
dance to. `site/craft/README.md` says whose each is and on what terms.

Each file is kept under `target/site-craft/sources/` and is known by its
SHA-256, so what is built from it is built from the file meant, however
it was come by.
"""

from __future__ import annotations

import hashlib
import json
import sys
import urllib.request
from pathlib import Path

# Quaternius' Universal Animation Library (CC0): a mannequin, with a
# skeleton, in `Unreal-Godot/UAL1_Standard.glb`. itch.io hands out an
# address to fetch it from, good for a minute, when asked this way.
MANNEQUIN = "ual1.zip"
MANNEQUIN_INSIDE = "Universal Animation Library[Standard]/Unreal-Godot/UAL1_Standard.glb"
MANNEQUIN_PAGE = "https://quaternius.itch.io/universal-animation-library"
ITCH = MANNEQUIN_PAGE + "/file/17958403?source=game_download&as_props=1"
# Carnegie Mellon's motion capture database. Its certificate is not one
# every machine knows, and the files are checked against their hashes
# anyway, so they are asked for plainly.
CMU = "http://mocap.cs.cmu.edu/subjects/{subject}/{name}"

SHA256 = {
    MANNEQUIN: "cc73fc4e495b82958207316596317a3f40b9fa38065bde1027937452da537724",
    "93.asf": "59abe28573493f3dc91dc2a5376252558b873b4a3f9cf867ace4352cb05c47b7",
    "93_08.amc": "d0361ba6507dc94eac09eed32e8586981b26891e12e9aa59caab1001685b19d7",
    "13.asf": "eb33390bcbccb739d7622bd583fd9be55020868f68689aa6f2060ad688df10dc",
    "13_29.amc": "b8ffec0ea28ea24acc46ac6f4775604378ab1120388c45477c7b436ded00c42c",
    "49.asf": "2496dbef32b4e2e736699c4ea528499d3c8a1d31012974c68ae23d4a787584cb",
    "49_02.amc": "e53f7db5907c6dd5adb3d5c79b1ef31c622316d44d34eec309ab1eee9989dfcb",
    "55.asf": "fd9bc721979964c2ab0723437bc881e5cabf4b0a1f1eef001f91a21c11600a32",
    "55_02.amc": "8c5267b81b22ea3511eafdcfe2e277f3b754a97038ec0e86ff70c3a905ff2f4c",
    "141.asf": "e32993b8079c0914ed4d865ad53f7b9646398808855233e6f650d4f4417df2bb",
    "141_12.amc": "f3dc6f547373714baaa3b158de3d3a13400373a10b903022fefd8230f893ab77",
    "143.asf": "6d7207da3bb9eceeaa32f23fb641b69f5836d11242b00c052e7d64f0cbe20a35",
    "120.asf": "094e4d66dde664a779f82c84646872b09a933355486a834be4b0de8f118e5a38",
    "120_21.amc": "02bacc33362bbb4f7cdc0943f3889f5ee6da3097eb7800567d768a94f6bc6c35",
    "80.asf": "5fd77816c7506adcffe141fb4ce679aaf75102d1857e0f2da00e8dec2c49f7cc",
    "80_13.amc": "e1acb2539693673cb4b776526940e8a879d3f83493eaf5eff4dc3ae41d7d562e",
    "143_35.amc": "13a166d4d67cca0fa4e577c680ea109d91ab6c87556ce3db3dccd4257dd9690b",
    "94.asf": "72542bb182dbdfa46ffb7c5c5c7650972afccbe1e029ffed0cff626fd923c9d7",
    "94_03.amc": "5c8b6048e19ca3b1e13ca8c75cef326f52ea07c6f8a8051166f73adb8d4be4c4",
    "79.asf": "aa7fb254b0e7b9155df59e0f0cf76cbe34c476c6f4b3f015e63d5ae170d2fe2d",
    "79_02.amc": "67f26c3ac109f8ad559177111b70fb831be0303a7bed92d7ec5cdaea6a1f71ae",
}


def capture(subject: int, trial: int | None = None) -> str:
    """What the database calls a subject's skeleton, or one of their
    trials."""
    return f"{subject:02}.asf" if trial is None else f"{subject:02}_{trial:02}.amc"


def _get(address: str, data: bytes | None = None) -> bytes:
    request = urllib.request.Request(address, data=data, headers={"User-Agent": "mare-player site/craft"})
    with urllib.request.urlopen(request, timeout=120) as answer:
        return answer.read()


def source(folder: Path, name: str, known: bool = True) -> Path:
    """The file `name`, fetched if it is not in `folder` yet, and the one
    meant. With `known` off, a file there is no hash for is fetched all
    the same, to be looked at before it is built from, and its hash said."""
    if name not in SHA256 and known:
        sys.exit(f"{name} is not a source known here: add it to SHA256 in {Path(__file__).name}, with its hash")
    path = folder / name
    if not path.exists():
        folder.mkdir(parents=True, exist_ok=True)
        try:
            if name == MANNEQUIN:
                data = _get(json.loads(_get(ITCH, data=b""))["url"])
            else:
                data = _get(CMU.format(subject=name.split(".")[0].split("_")[0], name=name))
        except (OSError, KeyError, ValueError) as error:
            where = MANNEQUIN_PAGE if name == MANNEQUIN else CMU.format(subject=name.split(".")[0].split("_")[0], name=name)
            sys.exit(f"could not fetch {name} ({error}): get it from {where} and put it at {path}")
        path.write_bytes(data)
    found = hashlib.sha256(path.read_bytes()).hexdigest()
    if name not in SHA256:
        print(f'    "{name}": "{found}",', file=sys.stderr)
    elif found != SHA256[name]:
        sys.exit(f"{path} is not the file meant: its SHA-256 is {found}, not {SHA256[name]}")
    return path
