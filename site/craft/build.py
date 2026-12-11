#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Make the scene's props: `build.py [--bare | --pack] [NAME…]`.

Writes `site/assets/models/NAME.glb` for each prop named, or for all of
them, the stone they stand on (`ground`: `site/assets/tex/stone_*.webp`),
the body the dancers have under their costumes, with its dances (`body`:
`site/assets/models/body.glb`), and what the scene is told of the dancers
(`rig`: `site/scene/rig.json`, `site/scene/wear.json`), with the working
files and a picture of each bare model under `target/site-craft/`. `--bare`
stops after SolidCraft, to look at shapes; `--pack` only packs again what
TextureCraft wrote the last time.
"""

from __future__ import annotations

import json
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import body
from craft import finish, model, pack, texture, tile
from models import DANCERS, JOINTS, LOOKS, MODELS, PARENTS

SITE = Path(__file__).resolve().parent.parent
WORK = SITE.parent / "target" / "site-craft"
OUT = SITE / "assets" / "models"
TILES = SITE / "assets" / "tex"
RIG = SITE / "scene" / "rig.json"
WEAR = SITE / "scene" / "wear.json"
# What is not a prop of `models.py`, and is made here all the same.
OTHERS = ("ground", "body", "rig")
# What the deck is made of, and the side of its repeating square in pixels.
GROUND = ("sandstone", 1024)
# No texture is drawn larger than this, whatever TextureCraft painted it at.
LARGEST = 512
# Props made of many small round bodies, each drawn a few pixels across:
# their surfaces may move further for fewer triangles (see `craft.pack`).
COARSER = {name: 0.01 for name in DANCERS}


def rig() -> str:
    """What the scene is told of the dancers: where each bone turns in a
    costume as it is drawn, in metres with Y up and Z towards the visitor,
    as glTF has the models, and which bone it hangs from; and what each
    part of the body looks like on each dancer, or nothing where it is not
    drawn."""
    bones = {
        name: {"at": [x / 1000, z / 1000, -y / 1000], "parent": PARENTS.get(name)} for name, (x, y, z) in JOINTS.items()
    }
    RIG.write_text(json.dumps(bones, indent=2) + "\n")
    worn = {name: design().worn for name, design in DANCERS.items()}
    lacking = sorted(name for name, parts in worn.items() if not parts) + sorted(set(worn) - set(body.DANCES))
    if lacking:
        sys.exit(f"nothing worn (`wear` in models.py) or no dance (body.py) for: {', '.join(lacking)}")
    wear = {
        name: {
            part: look and {"color": LOOKS[look].color, "roughness": LOOKS[look].roughness, "metallic": LOOKS[look].metallic}
            for part, look in parts.items()
        }
        for name, parts in worn.items()
    }
    WEAR.write_text(json.dumps(wear, indent=2) + "\n")
    return f"rig: {len(bones)} bones, {len(wear)} dancers"


def shared() -> str:
    """The body, with its dances: fetched, fitted, and packed as the
    props are, but for its surface, which is left as it is. It bends, and
    fewer triangles would crease where it does."""
    made, packed = WORK / "body.glb", OUT / "body.glb"
    body.make(WORK / "sources", made)
    pack(str(SITE / "node_modules" / ".bin" / "gltf-transform"), made, packed, LARGEST, simplify=False)
    return f"body: {packed.stat().st_size // 1024} KiB, {len(body.DANCES)} dance(s)"


def build(name: str, stage: str) -> str:
    if name == "ground":
        if stage == "all":
            tile(*GROUND, WORK, TILES, "stone")
        return "ground: " + ", ".join(f"{p.name} {p.stat().st_size // 1024} KiB" for p in sorted(TILES.glob("stone_*.webp")))
    if name == "rig":
        return rig()
    if name == "body":
        return shared() if stage != "bare" else "body: has no shape of its own to look at"
    bare, textured = WORK / f"{name}.glb", WORK / f"{name}.textured.glb"
    if stage != "pack":
        model(MODELS[name](), LOOKS, bare, WORK / f"{name}.png")
        if stage == "bare":
            return f"{name}: bare"
        if name in DANCERS:
            # Its bodies stay apart, to be hung on the skeleton.
            finish(LOOKS, bare, textured)
        else:
            texture(LOOKS, bare, textured)
    packed = OUT / f"{name}.glb"
    pack(str(SITE / "node_modules" / ".bin" / "gltf-transform"), textured, packed, LARGEST, COARSER.get(name, 0.003))
    return f"{name}: {packed.stat().st_size // 1024} KiB"


def main() -> None:
    arguments = sys.argv[1:]
    stage = "bare" if "--bare" in arguments else "pack" if "--pack" in arguments else "all"
    names = [a for a in arguments if not a.startswith("--")] or [*MODELS, *OTHERS]
    unknown = [n for n in names if n not in MODELS and n not in OTHERS]
    if unknown:
        sys.exit(f"no such prop: {', '.join(unknown)} (there are: {', '.join(MODELS)})")
    WORK.mkdir(parents=True, exist_ok=True)
    OUT.mkdir(parents=True, exist_ok=True)
    with ThreadPoolExecutor(max_workers=4) as pool:
        for line in pool.map(lambda n: build(n, stage), names):
            print(line)


if __name__ == "__main__":
    main()
