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

# Where each bone of a dancer turns, standing as it is drawn: arms hanging
# a little out from the sides, feet together. The left side is the
# dancer's own, which is +X. `build.py` writes these out for the scene
# (`site/scene/rig.json`), which hangs the bodies on them.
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
}
# Which bone each bone hangs from; the hips hang from nothing.
PARENTS = {
    "chest": "hips", "head": "chest", "arm_l": "chest", "arm_r": "chest", "fore_l": "arm_l", "fore_r": "arm_r",
    "leg_l": "hips", "leg_r": "hips", "shin_l": "leg_l", "shin_r": "leg_r",
}
WRIST_L: Point = (285, 0, 860)
ANKLE_L: Point = (105, 0, 90)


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


def figure(d: Design, suit: str, glove: str | None = None, boot: str | None = None, girth: float = 1.0, torso: bool = True) -> None:
    """Somebody in a suit that covers them: a trunk, arms and legs, with
    no head. `girth` is how stout the suit is."""
    g = girth
    if torso:
        d.ellipsoid("hips__pelvis", (185 * g, 135 * g, 150), JOINTS["hips"], suit)
        d.ellipsoid("chest__torso", (212 * g, 140 * g, 300), (0, 0, 1275), suit)
    for tag, side in (("l", 1), ("r", -1)):
        shoulder, elbow, wrist = across(JOINTS["arm_l"], side), across(JOINTS["fore_l"], side), across(WRIST_L, side)
        hip, knee, ankle = across(JOINTS["leg_l"], side), across(JOINTS["shin_l"], side), across(ANKLE_L, side)
        d.sphere(f"arm_{tag}__shoulder", 80 * g, shoulder, suit)
        bar(d, f"arm_{tag}__upper", shoulder, elbow, 62 * g, suit)
        d.sphere(f"fore_{tag}__elbow", 61 * g, elbow, suit)
        bar(d, f"fore_{tag}__lower", elbow, wrist, 53 * g, suit)
        d.sphere(f"fore_{tag}__hand", 70, wrist, glove or suit)
        d.sphere(f"leg_{tag}__hip", 92 * g, hip, suit)
        bar(d, f"leg_{tag}__thigh", hip, knee, 88 * g, suit)
        d.sphere(f"shin_{tag}__knee", 78 * g, knee, suit)
        bar(d, f"shin_{tag}__lower", knee, ankle, 66 * g, suit)
        d.ellipsoid(f"shin_{tag}__boot", (92, 158, 66), (ankle[0], -48, 66), boot or suit)


def face(d: Design, skin: str, hair: str | None = "hair") -> None:
    """A head with dark glasses on, and hair if it has any."""
    d.cylinder("head__neck", 56, 90, base=(0, 0, 1480), look=skin)
    d.sphere("head__skull", 150, (0, 0, 1660), skin)
    d.box("head__shades", (262, 46, 62), (0, -128, 1682), "black")
    d.sphere("head__nose", 22, (0, -150, 1640), skin)
    if hair:
        d.ellipsoid("head__hair", (158, 160, 110), (0, 22, 1735), hair)


def upright(d: Design, name: str, major: float, minor: float, center: Point, look: str, towards: str = "Y") -> str:
    """A ring stood on its edge, looking along Y, or along X."""
    d.torus(name, major, minor, (0, 0, 0), look)
    d.move(name, axis=(1, 0, 0) if towards == "Y" else (0, 1, 0), angle=90, origin=(0, 0, 0))
    d.move(name, translate=center)
    return name


def dj() -> Design:
    """Who plays: an astronaut, with headphones on over the helmet."""
    d = Design()
    figure(d, "spacesuit", glove="rubber", boot="rubber", girth=1.14)
    d.torus("head__collar", 150, 34, (0, 0, 1512), "rubber")
    d.sphere("head__helmet", 208, (0, 0, 1700), "spacesuit")
    d.ellipsoid("head__visor", (168, 120, 132), (0, -118, 1708), "visor")
    upright(d, "head__band", 222, 22, (0, 0, 1700), "black")
    for tag, side in (("l", 1), ("r", -1)):
        d.cylinder(f"head__cup_{tag}", 82, 64, base=(side * 196, 0, 1700), axis=[side, 0, 0], look="black")
        d.cylinder(f"head__ring_{tag}", 56, 10, base=(side * 258, 0, 1700), axis=[side, 0, 0], look="glow_teal")
    d.box("chest__pack", (400, 190, 480), (0, 190, 1300), "spacesuit")
    d.box("chest__panel", (210, 60, 140), (0, -168, 1300), "rubber")
    for i, look in enumerate(("glow_teal", "glow_gold", "glow_red")):
        d.cylinder(f"chest__button_{i}", 20, 14, base=(-62 + i * 62, -206, 1320), axis="Y", look=look)
    for tag, side in (("l", 1), ("r", -1)):
        d.torus(f"fore_{tag}__cuff", 62, 16, across((278, 0, 930), side), "rubber")
        d.torus(f"shin_{tag}__cuff", 78, 18, across((105, 0, 190), side), "rubber")
    return d


def hires() -> Design:
    """Hi-Res audio: somebody in gold from neck to toe, with a gramophone's
    horn for a head and a record on their chest."""
    d = Design()
    figure(d, "gold", glove="white", boot="black")
    d.cylinder("head__neck", 58, 150, base=(0, 0, 1470), look="brass")
    d.sphere("head__elbow", 78, (0, 0, 1640), "brass")
    # The horn, drawn mouth up about Z, then tipped to sing at the floor.
    horn = [(0, 0), (52, 0), (70, 190), (130, 380), (270, 540), (455, 640), (470, 640), (470, 664), (262, 566), (112, 400), (46, 200), (0, 200)]
    d.revolve("head__horn", horn, "brass")
    d.move("head__horn", axis=(1, 0, 0), angle=68, origin=(0, 0, 0))
    d.move("head__horn", translate=(0, 0, 1640))
    d.cylinder("chest__record", 160, 14, base=(0, -146, 1290), axis="Y", look="vinyl")
    d.cylinder("chest__label", 54, 8, base=(0, -154, 1290), axis="Y", look="glow_gold")
    return d


def videos() -> Design:
    """Music videos: a television for a head, aerial and all."""
    d = Design()
    figure(d, "purple", glove="white", boot="black")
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
    figure(d, "black", glove="white", boot="coil_b", girth=0.62)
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
    """The spectrum visualizer: a robot made of boxes. The bars on its
    chest and along its head are the scene's, which keeps them moving: the
    chest's stand in the well cut for them, 380 by 300 about (0, -138, 1300)."""
    d = Design()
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
        d.sphere(f"arm_{tag}__joint", 74, across((276, 0, 1440), side), "lead")
        d.box(f"arm_{tag}__upper", (118, 128, 300), across((296, 0, 1280), side), "robot")
        d.sphere(f"fore_{tag}__joint", 58, across((300, 0, 1120), side), "lead")
        d.box(f"fore_{tag}__lower", (106, 116, 270), across((304, 0, 975), side), "robot")
        d.box(f"fore_{tag}__claw", (128, 128, 96), across((306, 0, 810), side), "lead")
        d.box(f"leg_{tag}__thigh", (158, 170, 400), across((105, 0, 715), side), "robot")
        d.sphere(f"shin_{tag}__joint", 70, across((105, 0, 500), side), "lead")
        d.box(f"shin_{tag}__lower", (146, 158, 370), across((105, 0, 295), side), "robot")
        d.box(f"shin_{tag}__foot", (176, 300, 96), across((105, -52, 48), side), "lead")
    return d


def lyrics() -> Design:
    """Synced lyrics: a microphone for a head, in a red velvet suit and a
    bow tie. The words over it are the scene's."""
    d = Design()
    figure(d, "velvet", glove="white", boot="black")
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
    figure(d, "canvas", glove="rubber", boot="lead", girth=1.1)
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
    d.cylinder("fore_l__lamp_cap", 62, 26, base=(hand[0], -20, hand[2] - 110), look="brass")
    d.cylinder("fore_l__lamp", 54, 130, base=(hand[0], -20, hand[2] - 240), look="glow_gold")
    d.cylinder("fore_l__lamp_foot", 62, 26, base=(hand[0], -20, hand[2] - 266), look="brass")
    return d


def library() -> Design:
    """The library, and search: a jukebox to wear, records showing through
    its window, and a magnifying glass to find the one wanted."""
    d = Design()
    figure(d, "denim", glove="skin_b", boot="black")
    face(d, "skin_b")
    d.ellipsoid("head__quiff", (120, 150, 86), (0, -70, 1800), "hair")
    # The cabinet: a box with a round top, worn from the knees to the neck.
    d.box("chest__cabinet", (580, 340, 470), (0, 0, 1005), "jukebox")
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
    for i in range(5):
        d.box(f"chest__slat_{i}", (420, 22, 26), (0, -172, 810 + i * 44), "gold")
    # The glass, held in the right hand.
    hand = across(WRIST_L, -1)
    bar(d, "fore_r__handle", (hand[0], -30, hand[2] + 20), (hand[0], -70, hand[2] - 190), 17, "black")
    upright(d, "fore_r__rim", 112, 15, (hand[0], -90, hand[2] - 300), "chrome")
    d.cylinder("fore_r__lens", 104, 8, base=(hand[0], -94, hand[2] - 300), axis="Y", look="window")
    return d


def mpris() -> Design:
    """Media keys and MPRIS: a key off a keyboard, play and pause on it,
    with the keys for the track before and the track after as gloves."""
    d = Design()
    figure(d, "tights", glove="keydark", boot="keydark")
    face(d, "skin_a", hair=None)
    d.ellipsoid("head__cap", (160, 162, 96), (0, 12, 1752), "keydark")
    d.box("head__peak", (230, 150, 18), (0, -170, 1716), "keydark")
    d.box("chest__key", (660, 300, 660), (0, 0, 1150), "key")
    d.fillet("chest__key", [(330, 0, 1480), (-330, 0, 1480), (330, 0, 820), (-330, 0, 820)], 90)
    d.box("chest__dish", (560, 24, 560), (0, -150, 1150), operation="cut", targets=["chest__key"])
    face_y = -138
    d.extrude("chest__play", "facing", [(-175, 1010), (-175, 1290), (45, 1150)], 16, offset=face_y, look="glow_teal")
    d.extrude("chest__pause_a", "facing", [(85, 1010), (140, 1010), (140, 1290), (85, 1290)], 16, offset=face_y, look="glow_teal")
    d.extrude("chest__pause_b", "facing", [(180, 1010), (235, 1010), (235, 1290), (180, 1290)], 16, offset=face_y, look="glow_teal")
    for tag, side in (("l", 1), ("r", -1)):
        hand = across(WRIST_L, side)
        d.box(f"fore_{tag}__key", (200, 200, 170), (hand[0], 0, hand[2] - 30), "keydark")
        front, z = -100, hand[2] - 30
        # Two arrowheads pointing away from the body: before, and after.
        for i in range(2):
            x = hand[0] + side * (-62 + i * 62)
            d.extrude(f"fore_{tag}__arrow_{i}", "facing", [(x, z - 52), (x, z + 52), (x + side * 58, z)], 12, offset=front, look="glow_gold")
    return d


def instant() -> Design:
    """Instant start: a rocket with somebody in it, already lit."""
    d = Design()
    figure(d, "silver", glove="rocketred", boot="rocketred", torso=False)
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
DANCERS = {
    "dj": dj, "hires": hires, "videos": videos, "gapless": gapless, "visualizer": visualizer,
    "lyrics": lyrics, "discovery": discovery, "library": library, "mpris": mpris, "instant": instant,
}
MODELS = {**STILL, **DANCERS}
