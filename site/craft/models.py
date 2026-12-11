# SPDX-License-Identifier: GPL-3.0-only
"""The props of the scene: a pool party, and who is at it.

Each is drawn the size it would be, in millimetres, standing on Z = 0 about
its own origin and facing -Y: the way the visitor looks from.
`scene/world.js` says where each one stands.

There are two kinds. What stands still (the gazebo, the booth, a speaker,
the screen, a palm's trunk) is surfaced by TextureCraft. Who dances is not:
a dancer is a set of bodies named `BONE__PART`, which the scene hangs on a
skeleton by the first half of the name (`JOINTS` says where each bone
turns), and TextureCraft would make one body of them.

A dancer is somebody in a costume. The somebody is not drawn here: every
dancer has the body of `body.py`, a mannequin of skin over a skeleton, and
`wear` says what it has on. What is drawn here is the costume alone, about
that body as it stands.
"""

from __future__ import annotations

import math

from craft import Design, Look, Point

LOOKS: dict[str, Look] = {
    # What the party is built of.
    "timber": Look("#c99a4e", material="wood_oak", size=1024),
    "walnut": Look("#6b4526", material="wood_walnut", size=512),
    "cabinet": Look("#17181c", material="plastic_matte", size=512),
    "gear": Look("#22242b", material="plastic_textured", size=256),
    "cone": Look("#d9b45a", material="gold_polished", size=256),
    "darksteel": Look("#2b2e33", material="steel_dark", size=512),
    "bark": Look("#6a5238", material="bark", size=512),
    "ink": Look("#0d0e12", roughness=0.9, size=128),
    "vinyl": Look("#0b0b0f", roughness=0.25, size=128),
    "silverlid": Look("#c9ced6", roughness=0.35, metallic=0.9, size=128),
    # What the dancers wear: plain colours, lit by the scene.
    "spacesuit": Look("#f2f0e9", roughness=0.85),
    "visor": Look("#141019", roughness=0.06, metallic=0.9),
    "rubber": Look("#4c525c", roughness=0.8),
    "white": Look("#f4f2ec", roughness=0.6),
    "black": Look("#121318", roughness=0.45),
    "gold": Look("#e8b84c", roughness=0.22, metallic=1.0),
    "brass": Look("#c2913d", roughness=0.32, metallic=1.0),
    "chrome": Look("#dfe4ea", roughness=0.12, metallic=1.0),
    "mesh": Look("#aeb6c0", roughness=0.5, metallic=1.0),
    "lead": Look("#3c4048", roughness=0.5, metallic=0.7),
    "purple": Look("#7b46d6", roughness=0.7),
    "velvet": Look("#b3202f", roughness=0.95),
    "canvas": Look("#cbb48a", roughness=0.95),
    "denim": Look("#2f4c80", roughness=0.9),
    "tights": Look("#8a93a3", roughness=0.8),
    "silver": Look("#c3c9d2", roughness=0.3, metallic=0.9),
    "robot": Look("#16181e", roughness=0.25, metallic=0.6),
    "tvcase": Look("#8a5a34", roughness=0.45),
    "jukebox": Look("#8c2f1f", roughness=0.3),
    "key": Look("#ece8dd", roughness=0.55),
    "keydark": Look("#2b2f38", roughness=0.5),
    "rocket": Look("#f1eee6", roughness=0.35),
    "rocketred": Look("#d6392d", roughness=0.35),
    "window": Look("#0d1626", roughness=0.05, metallic=0.4),
    "coil_a": Look("#5fd4c4", roughness=0.35, metallic=0.3),
    "coil_b": Look("#ddc371", roughness=0.35, metallic=0.3),
    "skin_a": Look("#c98f6b", roughness=0.7),
    "skin_b": Look("#8a5a3c", roughness=0.7),
    "hair": Look("#1b1410", roughness=0.6),
    # What shines: the scene lights these itself, by their names.
    "glow_teal": Look("#5fd4c4", roughness=0.4),
    "glow_gold": Look("#ffd36b", roughness=0.4),
    "glow_pink": Look("#ff5fa8", roughness=0.4),
    "glow_red": Look("#ff4a3a", roughness=0.4),
    "glow_tv": Look("#9fc4ff", roughness=0.3),
    "glow_flame": Look("#ffb347", roughness=0.5),
}

WRIST_L: Point = (285, 0, 860)
ANKLE_L: Point = (105, 0, 90)
# Where each bone of a dancer turns, standing as costumes are drawn about
# them: arms hanging a little out from the sides, feet together. The left
# side is the dancer's own, which is +X. `build.py` writes these out for
# the scene (`site/scene/rig.json`), which lays each bone's bodies along
# that bone of the body, however the body stands.
JOINTS: dict[str, Point] = {
    "hips": (0, 0, 960),
    "chest": (0, 0, 1090),
    "head": (0, 0, 1500),
    "arm_l": (215, 0, 1420),
    "fore_l": (262, 0, 1130),
    "arm_r": (-215, 0, 1420),
    "fore_r": (-262, 0, 1130),
    "leg_l": (100, 0, 920),
    "shin_l": (105, 0, 500),
    "leg_r": (-100, 0, 920),
    "shin_r": (-105, 0, 500),
    "hand_l": WRIST_L,
    "hand_r": (-WRIST_L[0], *WRIST_L[1:]),
    "foot_l": ANKLE_L,
    "foot_r": (-ANKLE_L[0], *ANKLE_L[1:]),
}
# Which bone each bone hangs from; the hips hang from nothing.
PARENTS = {
    "chest": "hips", "head": "chest", "arm_l": "chest", "arm_r": "chest", "fore_l": "arm_l", "fore_r": "arm_r",
    "leg_l": "hips", "leg_r": "hips", "shin_l": "leg_l", "shin_r": "leg_r",
    "hand_l": "fore_l", "hand_r": "fore_r", "foot_l": "shin_l", "foot_r": "shin_r",
}


def bar(design: Design, name: str, start: Point, end: Point, radius: float, look: str) -> str:
    """A round bar from one point to another."""
    along = tuple(b - a for a, b in zip(start, end))
    return design.cylinder(name, radius, math.dist(start, end), base=start, axis=list(along), look=look)


def across(point: Point, side: int) -> Point:
    """A point of the left side, or the same on the right (`side` -1)."""
    return (point[0] * side, point[1], point[2])


# ── What stands still ─────────────────────────────────────────────────


def gazebo() -> Design:
    """A pergola: posts in pairs at each end, two long beams, rafters over
    them and laths over those, with slatted sides."""
    d = Design()
    wide, deep, tall, post = 10400, 3600, 3050, 170
    xs = (-wide / 2, -wide / 2 + 1500, wide / 2 - 1500, wide / 2)
    ys = (-deep / 2, deep / 2)
    for i, x in enumerate(xs):
        for j, y in enumerate(ys):
            d.box(f"post_{i}_{j}", (post, post, tall), (x, y, tall / 2), "timber")
            # A knee brace up to the beam, towards the middle.
            way = 1 if x < 0 else -1
            d.box(f"brace_{i}_{j}", (90, 90, 900), (x + way * 330, y, tall - 330), "timber")
            d.move(f"brace_{i}_{j}", axis=(0, 1, 0), angle=45 * way, origin=(x + way * 330, y, tall - 330))
    for j, y in enumerate(ys):
        d.box(f"beam_{j}", (wide + 900, 150, 260), (0, y, tall + 130), "timber")
    rafters = 27
    for k in range(rafters):
        x = -wide / 2 - 250 + k * (wide + 500) / (rafters - 1)
        d.box(f"rafter_{k}", (64, deep + 900, 190), (x, 0, tall + 260 + 95), "timber")
    laths = 9
    for k in range(laths):
        y = -deep / 2 - 300 + k * (deep + 600) / (laths - 1)
        d.box(f"lath_{k}", (wide + 700, 46, 46), (0, y, tall + 450 + 23), "timber")
    # The ends are closed with slats, between the front post and the back.
    for i, x in enumerate((xs[0], xs[-1])):
        for k in range(9):
            d.box(f"slat_{i}_{k}", (40, deep - post, 120), (x, 0, 330 + k * 300), "timber")
    return d


def booth() -> Design:
    """Where the DJ stands: a slatted desk with two decks, a mixer and a
    laptop on it, its lid's back to the dance floor."""
    d = Design()
    wide, deep, tall = 2200, 820, 980
    d.box("top", (wide + 90, deep + 70, 50), (0, 0, tall + 25), "walnut")
    for i, x in enumerate((-wide / 2 + 32, wide / 2 - 32)):
        d.box(f"end_{i}", (64, deep, tall), (x, 0, tall / 2), "walnut")
    d.box("back", (wide - 128, 20, tall - 30), (0, -deep / 2 + 70, tall / 2), "ink")
    for k in range(9):
        d.box(f"slat_{k}", (wide - 128, 34, 76), (0, -deep / 2 + 17, 78 + k * 102), "walnut")
    desk = tall + 50
    for side, x in (("l", -760), ("r", 760)):
        d.box(f"deck_{side}", (540, 430, 70), (x, 60, desk + 35), "gear")
        d.cylinder(f"platter_{side}", 185, 16, base=(x - 40, 60, desk + 70), look="vinyl")
        d.cylinder(f"label_{side}", 62, 5, base=(x - 40, 60, desk + 86), look="glow_teal")
        d.box(f"fader_{side}", (36, 190, 14), (x + 215, 60, desk + 77), "silverlid")
    d.box("mixer", (400, 450, 84), (300, 60, desk + 42), "gear")
    for i in range(3):
        for j in range(3):
            d.cylinder(f"knob_{i}_{j}", 17, 26, base=(200 + i * 100, -50 + j * 100, desk + 84), look="silverlid")
    for i, look in enumerate(("glow_teal", "glow_gold", "glow_pink")):
        d.box(f"meter_{i}", (20, 150, 8), (245 + i * 55, 190, desk + 88), look)
    # The laptop: its lid leans back, away from the dance floor.
    d.box("laptop", (440, 300, 18), (-200, 90, desk + 9), "silverlid")
    lid = ["lid", "logo"]
    d.box("lid", (440, 14, 300), (-200, -60, desk + 168), "silverlid")
    d.cylinder("logo", 56, 6, base=(-200, -73, desk + 175), axis="Y", look="glow_teal")
    d.move(lid, axis=(1, 0, 0), angle=14, origin=(-200, -60, desk + 18))
    return d


def speaker() -> Design:
    """A loudspeaker as tall as a person: a woofer, a horn over it and a
    port under it."""
    d = Design()
    wide, deep, tall = 680, 600, 1560
    d.box("plinth", (wide - 80, deep - 80, 60), (0, 0, 30), "ink")
    d.box("box", (wide, deep, tall), (0, 0, 60 + tall / 2), "cabinet")
    front = -deep / 2
    d.cylinder("well", 250, 30, base=(0, front - 1, 760), axis="Y", operation="cut", targets=["box"])
    d.torus("surround", 232, 26, (0, 0, 0), "ink")
    d.move("surround", axis=(1, 0, 0), angle=90, origin=(0, 0, 0))
    d.move("surround", translate=(0, front + 14, 760))
    d.cone("woofer", 210, 60, base=(0, front + 22, 760), axis="Y", top=70, look="cone")
    d.sphere("cap", 78, (0, front + 60, 760), "cone")
    d.cylinder("horn", 105, 24, base=(0, front - 6, 1290), axis="Y", look="cone")
    d.cylinder("throat", 46, 10, base=(0, front - 12, 1290), axis="Y", look="ink")
    d.box("port", (380, 30, 70), (0, front + 14, 260), operation="cut", targets=["box"])
    return d


def screen() -> Design:
    """A screen on two legs. What it shows is laid over its face by the
    scene: 4000 by 2250, centred on (0, -70, 3200)."""
    d = Design()
    d.box("frame", (4240, 150, 2490), (0, 0, 3200), "darksteel")
    d.box("face", (4000, 40, 2250), (0, -60, 3200), operation="cut", targets=["frame"])
    for i, x in enumerate((-1750, 1750)):
        d.box(f"leg_{i}", (150, 150, 1960), (x, 20, 980), "darksteel")
        d.box(f"foot_{i}", (260, 900, 60), (x, 60, 30), "darksteel")
        bar(d, f"stay_{i}", (x, 440, 60), (x, 60, 1500), 26, "darksteel")
    d.box("rail", (3500, 80, 80), (0, 20, 1100), "darksteel")
    return d


def trunk() -> Design:
    """A palm's trunk, to its crown: the scene grows the fronds on it,
    from (160, 0, 5600)."""
    d = Design()
    d.pipe("trunk", "XZ", [(0, 0), (-110, 1500), (-60, 3400), (160, 5500)], 330, smooth=True, look="bark")
    d.cone("foot", 300, 700, top=170, look="bark")
    d.ellipsoid("crown", (250, 250, 330), (160, 0, 5560), "bark")
    for i in range(7):
        angle = math.radians(i * 360 / 7)
        d.ellipsoid(f"boot_{i}", (80, 60, 210), (160 + 215 * math.cos(angle), 215 * math.sin(angle), 5330), "bark")
    return d


# ── Who dances ────────────────────────────────────────────────────────


def wear(d: Design, suit: str, joint: str | None = None, glove: str | None = None, boot: str | None = None, head: str | None = None) -> None:
    """What the body has on (`body.py`): the look of its trunk and limbs,
    of the joints between them, of its hands and of its feet. Its own head
    is not drawn unless it is given a look: most costumes have one.

    The costume is drawn about the dancer standing as `JOINTS` has them,
    and the scene lays each bone's bodies along that bone of the body
    (`BODY_BONES` in `scene/world.js`). What is held is named for the
    hand, not the forearm: this body's wrists turn."""
    d.worn = {"suit": suit, "joint": joint or suit, "glove": glove or suit, "boot": boot or suit, "head": head}


def shades(d: Design) -> None:
    """Dark glasses, on the body's own head: its face is this far forward,
    and this wide."""
    d.box("head__shades", (184, 36, 46), (0, -104, 1712), "black")
    for i, side in enumerate((1, -1)):
        bar(d, f"head__arm_{i}", (side * 90, -100, 1716), (side * 92, 20, 1722), 7, "black")


def upright(d: Design, name: str, major: float, minor: float, center: Point, look: str, towards: str = "Y") -> str:
    """A ring stood on its edge, looking along Y, or along X."""
    d.torus(name, major, minor, (0, 0, 0), look)
    d.move(name, axis=(1, 0, 0) if towards == "Y" else (0, 1, 0), angle=90, origin=(0, 0, 0))
    d.move(name, translate=center)
    return name


def dj() -> Design:
    """Who plays: an astronaut, with headphones on over the helmet."""
    d = Design()
    wear(d, "spacesuit", joint="rubber", glove="rubber", boot="rubber")
    d.torus("head__collar", 150, 34, (0, 0, 1512), "rubber")
    d.sphere("head__helmet", 208, (0, 0, 1700), "spacesuit")
    d.ellipsoid("head__visor", (168, 120, 132), (0, -118, 1708), "visor")
    upright(d, "head__band", 222, 22, (0, 0, 1700), "black")
    for tag, side in (("l", 1), ("r", -1)):
        d.cylinder(f"head__cup_{tag}", 82, 64, base=(side * 196, 0, 1700), axis=[side, 0, 0], look="black")
        d.cylinder(f"head__ring_{tag}", 56, 10, base=(side * 258, 0, 1700), axis=[side, 0, 0], look="glow_teal")
    d.box("chest__pack", (400, 190, 480), (0, 190, 1300), "spacesuit")
    d.box("chest__panel", (210, 60, 140), (0, -150, 1300), "rubber")
    for i, look in enumerate(("glow_teal", "glow_gold", "glow_red")):
        d.cylinder(f"chest__button_{i}", 20, 14, base=(-62 + i * 62, -188, 1320), axis="Y", look=look)
    for tag, side in (("l", 1), ("r", -1)):
        d.torus(f"fore_{tag}__cuff", 62, 16, across((278, 0, 930), side), "rubber")
        d.torus(f"shin_{tag}__cuff", 78, 18, across((105, 0, 190), side), "rubber")
    return d


def hires() -> Design:
    """Hi-Res audio: somebody in gold from neck to toe, with a gramophone's
    horn for a head and a record on their chest."""
    d = Design()
    wear(d, "gold", joint="brass", glove="white", boot="black")
    d.cylinder("head__neck", 58, 150, base=(0, 0, 1470), look="brass")
    d.sphere("head__elbow", 78, (0, 0, 1640), "brass")
    # The horn, drawn mouth up about Z, then tipped forward. It is tipped
    # less than it will be seen: who dances the Charleston looks down as
    # they do, by up to 40°, and tipped further than 70° in all the horn
    # hides the record.
    horn = [(0, 0), (52, 0), (70, 190), (130, 380), (270, 540), (455, 640), (470, 640), (470, 664), (262, 566), (112, 400), (46, 200), (0, 200)]
    d.revolve("head__horn", horn, "brass")
    d.move("head__horn", axis=(1, 0, 0), angle=30, origin=(0, 0, 0))
    d.move("head__horn", translate=(0, 0, 1640))
    # The record lies against the chest, which comes this far forward.
    d.cylinder("chest__record", 160, 14, base=(0, -132, 1290), axis="Y", look="vinyl")
    d.cylinder("chest__label", 54, 8, base=(0, -140, 1290), axis="Y", look="glow_gold")
    return d


def videos() -> Design:
    """Music videos: a television for a head, aerial and all."""
    d = Design()
    wear(d, "purple", glove="white", boot="black")
    d.cylinder("head__neck", 54, 110, base=(0, 0, 1470), look="black")
    d.box("head__set", (500, 380, 400), (0, 0, 1770), "tvcase")
    d.box("head__well", (370, 40, 290), (-40, -190, 1775), operation="cut", targets=["head__set"])
    d.box("head__picture", (370, 16, 290), (-40, -168, 1775), "glow_tv")
    for i, z in enumerate((1850, 1760)):
        d.cylinder(f"head__knob_{i}", 24, 26, base=(196, -208, z), axis="Y", look="chrome")
    d.box("head__grille", (60, 10, 70), (196, -192, 1660), "black")
    d.sphere("head__base", 34, (0, 0, 1975), "chrome")
    for i, x in enumerate((-210, 210)):
        bar(d, f"head__aerial_{i}", (0, 0, 1975), (x, 40, 2330), 9, "chrome")
        d.sphere(f"head__tip_{i}", 20, (x, 40, 2330), "chrome")
    d.cone("chest__bow_l", 62, 96, base=(96, -128, 1446), axis=[-1, 0, 0], look="glow_gold")
    d.cone("chest__bow_r", 62, 96, base=(-96, -128, 1446), axis=[1, 0, 0], look="glow_gold")
    return d


def gapless() -> Design:
    """Gapless and normalized: a spring from head to foot, one coil after
    another with nothing between them."""
    d = Design()
    wear(d, "black", glove="white", boot="coil_b")
    coil = ("coil_a", "coil_b")
    for i in range(3):
        d.torus(f"hips__coil_{i}", 172, 34, (0, 0, 880 + i * 62), coil[i % 2])
    for i in range(7):
        d.torus(f"chest__coil_{i}", 178 + 8 * math.sin(i * 0.9), 34, (0, 0, 1066 + i * 62), coil[(i + 1) % 2])
    for tag, side in (("l", 1), ("r", -1)):
        for bone, start, end, major, minor, count in (
            (f"arm_{tag}", JOINTS["arm_l"], JOINTS["fore_l"], 66, 24, 5),
            (f"fore_{tag}", JOINTS["fore_l"], WRIST_L, 58, 22, 5),
            (f"leg_{tag}", JOINTS["leg_l"], JOINTS["shin_l"], 92, 30, 6),
            (f"shin_{tag}", JOINTS["shin_l"], ANKLE_L, 76, 27, 6),
        ):
            for i in range(count):
                t = (i + 0.6) / (count + 0.2)
                at = across(tuple(a + (b - a) * t for a, b in zip(start, end)), side)
                d.torus(f"{bone}__coil_{i}", major, minor, at, coil[i % 2])
    d.cylinder("head__neck", 50, 100, base=(0, 0, 1480), look="black")
    d.sphere("head__skull", 152, (0, 0, 1660), "white")
    d.box("head__shades", (264, 46, 60), (0, -130, 1680), "black")
    for i, (major, z) in enumerate(((74, 1818), (56, 1866), (38, 1908))):
        d.torus(f"head__spring_{i}", major, 15, (0, 0, z), coil[i % 2])
    d.sphere("head__bob", 36, (0, 0, 1962), "glow_gold")
    return d


def visualizer() -> Design:
    """The spectrum visualizer: a robot made of boxes, over a body of dark
    metal. The bars on its chest are the scene's, which keeps them moving:
    they stand in the well cut for them, 380 by 300 about (0, -138, 1300).
    Each limb's box is drawn about the line of its bone, to lie along it
    however the limb is held."""
    d = Design()
    wear(d, "lead")
    d.box("hips__box", (390, 240, 210), (0, 0, 960), "robot")
    d.box("chest__box", (500, 290, 540), (0, 0, 1290), "robot")
    d.box("chest__well", (400, 40, 320), (0, -145, 1300), operation="cut", targets=["chest__box"])
    d.box("chest__back", (400, 10, 320), (0, -122, 1300), "ink")
    d.cylinder("head__neck", 60, 90, base=(0, 0, 1550), look="lead")
    d.box("head__box", (340, 300, 270), (0, 0, 1760), "robot")
    for i, x in enumerate((-82, 82)):
        d.cylinder(f"head__eye_{i}", 42, 16, base=(x, -158, 1790), axis="Y", look="glow_teal")
    d.box("head__mouth", (180, 10, 26), (0, -152, 1688), "glow_teal")
    for i, x in enumerate((-196, 196)):
        d.cylinder(f"head__ear_{i}", 48, 50, base=(x - 25, 0, 1760), axis="X", look="lead")
    for tag, side in (("l", 1), ("r", -1)):
        d.box(f"arm_{tag}__upper", (118, 128, 250), across((240, 0, 1262), side), "robot")
        d.sphere(f"fore_{tag}__joint", 58, across(JOINTS["fore_l"], side), "lead")
        d.box(f"fore_{tag}__lower", (106, 116, 230), across((274, 0, 990), side), "robot")
        # A mitt, with the hand inside it.
        d.box(f"hand_{tag}__claw", (124, 124, 230), across((285, 0, 760), side), "lead")
        d.box(f"leg_{tag}__thigh", (158, 170, 340), across((102, 0, 715), side), "robot")
        d.sphere(f"shin_{tag}__joint", 70, across(JOINTS["shin_l"], side), "lead")
        d.box(f"shin_{tag}__lower", (146, 158, 340), across((105, 0, 300), side), "robot")
        d.box(f"foot_{tag}__foot", (150, 310, 110), across((105, -62, 55), side), "lead")
    return d


def lyrics() -> Design:
    """Synced lyrics: a microphone for a head, in a red velvet suit and a
    bow tie. The words over it are the scene's."""
    d = Design()
    wear(d, "velvet", glove="white", boot="black")
    d.cone("head__handle", 64, 230, base=(0, 0, 1470), top=96, look="black")
    d.torus("head__collar", 118, 24, (0, 0, 1712), "chrome")
    d.sphere("head__grille", 196, (0, 0, 1846), "mesh")
    d.torus("head__band", 197, 15, (0, 0, 1846), "chrome")
    d.cone("chest__bow_l", 60, 92, base=(92, -130, 1446), axis=[-1, 0, 0], look="gold")
    d.cone("chest__bow_r", 60, 92, base=(-92, -130, 1446), axis=[1, 0, 0], look="gold")
    for i in range(3):
        d.sphere(f"chest__stud_{i}", 17, (0, -140, 1330 - i * 90), "gold")
    return d


def discovery() -> Design:
    """Discovery: a diver out of the deep, in a brass helmet with a window
    on every side, a lamp in hand."""
    d = Design()
    wear(d, "canvas", glove="rubber", boot="lead")
    d.ellipsoid("chest__corselet", (300, 200, 120), (0, 0, 1462), "brass")
    d.torus("head__collar", 160, 32, (0, 0, 1530), "brass")
    d.sphere("head__helmet", 218, (0, 0, 1706), "brass")
    upright(d, "head__port_front", 100, 20, (0, -212, 1712), "brass")
    d.cylinder("head__glass_front", 96, 20, base=(0, -222, 1712), axis="Y", look="window")
    for tag, side in (("l", 1), ("r", -1)):
        upright(d, f"head__port_{tag}", 74, 16, (side * 214, 0, 1712), "brass", towards="X")
        d.cylinder(f"head__glass_{tag}", 70, 18, base=(side * 206, 0, 1712), axis=[side, 0, 0], look="window")
    d.torus("head__port_top", 66, 15, (0, 0, 1916), "brass")
    d.pipe("head__hose", "YZ", [(150, 1850), (420, 2050), (470, 2400), (300, 2700)], 54, smooth=True, look="rubber")
    d.box("chest__weight", (170, 70, 190), (0, -170, 1250), "lead")
    for tag, side in (("l", 1), ("r", -1)):
        d.torus(f"fore_{tag}__cuff", 62, 15, across((279, 0, 925), side), "brass")
    # The lamp hangs from the left hand.
    hand = WRIST_L
    d.cylinder("hand_l__lamp_cap", 62, 26, base=(hand[0], -20, hand[2] - 110), look="brass")
    d.cylinder("hand_l__lamp", 54, 130, base=(hand[0], -20, hand[2] - 240), look="glow_gold")
    d.cylinder("hand_l__lamp_foot", 62, 26, base=(hand[0], -20, hand[2] - 266), look="brass")
    return d


def library() -> Design:
    """The library, and search: a jukebox to wear, records showing through
    its window, and a magnifying glass to find the one wanted."""
    d = Design()
    wear(d, "denim", glove="skin_b", boot="black", head="skin_b")
    shades(d)
    d.ellipsoid("head__hair", (96, 118, 62), (0, 14, 1792), "hair")
    d.ellipsoid("head__quiff", (74, 96, 50), (0, -62, 1822), "hair")
    # The cabinet: a box with a round top, worn from the hips to the neck,
    # so that the legs are free of it.
    d.box("chest__cabinet", (580, 340, 310), (0, 0, 1085), "jukebox")
    d.cylinder("chest__arch", 290, 340, base=(0, -170, 1240), axis="Y", look="jukebox")
    d.join("chest__cabinet", "chest__arch")
    d.cylinder("chest__well", 205, 60, base=(0, -200, 1255), axis="Y", operation="cut", targets=["chest__cabinet"])
    d.cylinder("chest__window", 205, 10, base=(0, -146, 1255), axis="Y", look="ink")
    for i, x in enumerate((-105, 0, 105)):
        d.cylinder(f"chest__record_{i}", 92, 8, base=(x, -158 - i * 4, 1255 + (30 if i == 1 else 0)), axis="Y", look="vinyl")
        d.cylinder(f"chest__label_{i}", 30, 6, base=(x, -164 - i * 4, 1255 + (30 if i == 1 else 0)), axis="Y", look=("glow_gold", "glow_pink", "glow_teal")[i])
    # Tubes of light round the top, one inside the other.
    for i, (reach, look) in enumerate(((268, "glow_pink"), (228, "glow_teal"))):
        arc = [(reach * math.cos(math.radians(a)), 1250 + reach * math.sin(math.radians(a))) for a in range(-20, 201, 20)]
        d.pipe(f"chest__tube_{i}", "XZ", arc, 30, offset=-184, smooth=True, look=look)
    for i in range(2):
        d.box(f"chest__slat_{i}", (420, 22, 26), (0, -172, 958 + i * 44), "gold")
    # The glass, held in the right hand.
    hand = across(WRIST_L, -1)
    bar(d, "hand_r__handle", (hand[0], -30, hand[2] + 20), (hand[0], -70, hand[2] - 190), 17, "black")
    upright(d, "hand_r__rim", 112, 15, (hand[0], -90, hand[2] - 300), "chrome")
    d.cylinder("hand_r__lens", 104, 8, base=(hand[0], -94, hand[2] - 300), axis="Y", look="window")
    return d


def mpris() -> Design:
    """Media keys and MPRIS: somebody in a cap, wearing a key off a
    keyboard with play and pause on it. The key is no wider than they are
    and stops above the hips, so that arms and legs are free of it; the
    keys for the track before and the track after light up on the wrists."""
    d = Design()
    wear(d, "tights", glove="skin_a", boot="keydark", head="skin_a")
    shades(d)
    d.ellipsoid("head__cap", (98, 122, 66), (0, 12, 1784), "keydark")
    d.box("head__peak", (150, 110, 12), (0, -128, 1768), "keydark")
    d.box("chest__key", (360, 330, 440), (0, 10, 1235), "key")
    d.fillet("chest__key", [(180, 10, 1455), (-180, 10, 1455), (180, 10, 1015), (-180, 10, 1015)], 60)
    d.box("chest__dish", (300, 24, 380), (0, -155, 1235), operation="cut", targets=["chest__key"])
    face_y = -143
    d.extrude("chest__play", "facing", [(-110, 1150), (-110, 1320), (25, 1235)], 14, offset=face_y, look="glow_teal")
    d.extrude("chest__pause_a", "facing", [(50, 1150), (82, 1150), (82, 1320), (50, 1320)], 14, offset=face_y, look="glow_teal")
    d.extrude("chest__pause_b", "facing", [(104, 1150), (136, 1150), (136, 1320), (104, 1320)], 14, offset=face_y, look="glow_teal")
    for tag, side in (("l", 1), ("r", -1)):
        d.torus(f"fore_{tag}__band", 56, 15, across((281, 0, 905), side), "glow_gold")
    return d


def instant() -> Design:
    """Instant start: a rocket with somebody in it, already lit."""
    d = Design()
    wear(d, "silver", glove="rocketred", boot="rocketred")
    hull = [(0, 830), (236, 830), (262, 1080), (256, 1480), (212, 1780), (0, 1780)]
    d.revolve("chest__hull", hull, "rocket")
    nose = [(0, 1780), (216, 1780), (150, 1980), (70, 2130), (0, 2190)]
    d.revolve("chest__nose", nose, "rocketred")
    d.torus("chest__band", 262, 20, (0, 0, 1090), "rocketred")
    upright(d, "chest__port", 104, 20, (0, -236, 1560), "rocketred")
    d.cylinder("chest__glass", 100, 30, base=(0, -252, 1560), axis="Y", look="window")
    # Three fins, the first pointing straight back.
    fin = [(236, 1260), (500, 800), (500, 690), (250, 900)]
    for i in range(3):
        d.extrude(f"chest__fin_{i}", "XZ", fin, 36, offset=-18, look="rocketred")
        d.move(f"chest__fin_{i}", axis=(0, 0, 1), angle=90 + 120 * i, origin=(0, 0, 0))
    d.cylinder("chest__nozzle", 150, 70, base=(0, 0, 770), look="lead")
    d.cone("chest__flame", 120, -330, base=(0, 0, 770), look="glow_flame")
    d.cone("chest__flame_core", 62, -220, base=(0, 0, 772), look="glow_gold")
    return d


# The props TextureCraft surfaces, and the dancers, which it does not.
STILL = {"gazebo": gazebo, "booth": booth, "speaker": speaker, "screen": screen, "trunk": trunk}
# Every one of them wears the body (`wear`).
DANCERS = {
    "dj": dj, "hires": hires, "videos": videos, "gapless": gapless, "visualizer": visualizer,
    "lyrics": lyrics, "discovery": discovery, "library": library, "mpris": mpris, "instant": instant,
}
MODELS = {**STILL, **DANCERS}
