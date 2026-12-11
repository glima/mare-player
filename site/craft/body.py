# SPDX-License-Identifier: GPL-3.0-only
"""The body under the costumes, and how it dances.

    body.py look SUBJECT TRIAL [FIRST LAST]    a capture as a strip of stick figures
    body.py loops SUBJECT TRIAL [FIRST LAST]   the stretches of it that come round

Every dancer has the same body: a mannequin by Quaternius, skin over a
skeleton, which bends at the elbows and knees as a body does.
Its dances are not written: each is a stretch of somebody dancing, from
Carnegie Mellon's motion capture database, put on the mannequin's skeleton
and made to come round, so that it can be danced for as long as the party
lasts. `sources.py` fetches both.

`make` writes them as one file: the body in parts (`PARTS`), each a mesh
named for what covers it, which the scene gives each dancer in their own
colours (`wear` in `models.py`), and a dance for each of `DANCES`, named
for its dancer, whose seconds are beats of the scene.
"""

from __future__ import annotations

import sys
import zipfile
from dataclasses import dataclass
from pathlib import Path

import numpy as np

import glb
import mocap
import sources
import turns


@dataclass(frozen=True)
class Capture:
    """A stretch of one of the database's captures, danced as a loop."""

    subject: int
    trial: int
    # The frames it is from and to, of 120 a second. Where the dancer
    # stands alike at both, and moves alike, the loop does not show.
    first: int
    last: int
    # How many beats of the scene it takes to come round.
    beats: int


# Who dances what. `body.py loops` finds the stretches, and says how much
# faster than it was danced each is here.
DANCES = {
    # The DJ, the astronaut: drumming, hands at work in front of them
    # and feet where they are.
    "dj": Capture(80, 13, 217, 707, 8),
    # Hi-Res audio, the gramophone: the Charleston, as when gramophones
    # were new. In five beats, a little slower than it was danced: in
    # four it was hurried.
    "hires": Capture(93, 8, 130, 408, 5),
    # Music videos, the television: the Macarena, which a video taught
    # the world. Each time round ends in a quarter turn, taken off here.
    "videos": Capture(143, 35, 404, 1040, 10),
    # Gapless, the spring: up and down on the spot.
    "gapless": Capture(49, 2, 679, 835, 2),
    # The visualizer, the robot: somebody doing the robot.
    "visualizer": Capture(120, 21, 1477, 1743, 4),
    # Synced lyrics, the microphone: the lambada, hips first.
    "lyrics": Capture(55, 2, 1205, 1451, 4),
    # Discovery, the diver: swimming, standing up. Somebody miming the
    # crawl, one arm over and then the other.
    "discovery": Capture(79, 2, 69, 773, 10),
    # The library, the jukebox: the twist.
    "library": Capture(141, 12, 121, 357, 4),
    # Media keys, the key: an Indian dance, arms wide and feet quick.
    "mpris": Capture(94, 3, 2364, 2986, 10),
    # Instant start, the rocket: jumping jacks. It can't wait.
    "instant": Capture(13, 29, 277, 411, 2),
}

# Poses kept for each beat of a dance; the scene goes smoothly between.
KEYS = 16
# Frames over which the end of a loop gives way to what came before its
# start.
FADE = 24

# Which bone of the capture each bone of the mannequin follows, and how
# the two are lined up. The two skeletons were not measured standing the
# same way (the capture's legs are apart, its arms dead level), and a bone
# that only took the capture's turn would be off by the difference. So a
# limb's bone is lined up by the bone of the mannequin after it, which
# says which way it runs; a foot by its sole (`SOLE`); and where neither
# would help (None), the turn is taken as it is.
SOLE = "sole"
FOLLOWS: dict[str, tuple[str, str | None]] = {
    "pelvis": ("root", None), "spine_01": ("lowerback", None), "spine_02": ("upperback", None), "spine_03": ("thorax", None),
    "neck_01": ("upperneck", None), "Head": ("head", None),
}
for _side in "lr":
    FOLLOWS |= {
        f"clavicle_{_side}": (f"{_side}clavicle", None),
        f"upperarm_{_side}": (f"{_side}humerus", f"lowerarm_{_side}"),
        f"lowerarm_{_side}": (f"{_side}radius", f"hand_{_side}"),
        f"hand_{_side}": (f"{_side}hand", None),
        f"thigh_{_side}": (f"{_side}femur", f"calf_{_side}"),
        f"calf_{_side}": (f"{_side}tibia", f"foot_{_side}"),
        # A foot flat on the floor is to be flat on the floor, however
        # the two skeletons have the bone inside it run.
        f"foot_{_side}": (f"{_side}foot", SOLE),
        f"ball_{_side}": (f"{_side}toes", SOLE),
    }
# The parts the body's skin is cut into: what is about the hands, the feet
# and the head, and of the rest what the mannequin has as trunk and limbs
# (`suit`) and as the joints between them (`joint`).
PARTS = ("suit", "joint", "glove", "boot", "head")
# The bones of the mannequin whose skin touches the floor, and the points
# of the capture's skeleton that do: where each of its foot's bones
# starts, and where the last ends.
FEET = ("foot_", "ball_")
SOLES = [f"{side}{bone}" for bone in ("foot", "toes") for side in "lr"]
# A dance of the mannequin's own library whose first pose has the hands
# as hands are held: the capture does not say what fingers did.
HANDS_FROM = "Idle_Loop"
FINGERS = ("index_", "middle_", "ring_", "pinky_", "thumb_")


def part(bone: str) -> str | None:
    """Which part of the body the skin about a bone is, if it is one of
    those a dancer's hands, feet and head are."""
    if bone.startswith(("hand_",) + FINGERS):
        return "glove"
    if bone.startswith(FEET):
        return "boot"
    return "head" if bone == "Head" else None


class Mannequin:
    """The mannequin as it was published, and how it stands at rest."""

    def __init__(self, folder: Path) -> None:
        with zipfile.ZipFile(sources.source(folder, sources.MANNEQUIN)) as packed:
            self.document, self.numbers = glb.read(packed.read(sources.MANNEQUIN_INSIDE))
        self.nodes = self.document["nodes"]
        self.named = {node["name"]: i for i, node in enumerate(self.nodes)}
        self.parent = {child: i for i, node in enumerate(self.nodes) for child in node.get("children", [])}
        # Each node's turn and place in the model, as it rests; parents
        # before children.
        self.order: list[int] = list(self.document["scenes"][0]["nodes"])
        self.turned: dict[int, np.ndarray] = {}
        self.at: dict[int, np.ndarray] = {}
        for i in self.order:
            self.order += self.nodes[i].get("children", [])
            turned, at = self.own(i), np.array(self.nodes[i].get("translation", [0, 0, 0]), float)
            up = self.parent.get(i)
            self.turned[i] = turned if up is None else self.turned[up] @ turned
            self.at[i] = at if up is None else self.at[up] + self.turned[up] @ at

    def own(self, node: int) -> np.ndarray:
        """A node's turn from its parent, at rest."""
        return turns.matrix(self.nodes[node].get("rotation", [0, 0, 0, 1]))

    def read(self, accessor: int) -> np.ndarray:
        return glb.numbers_of(self.document, self.numbers, accessor)

    def skin(self) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
        """The skin: where each vertex is at rest, the four joints that
        pull it (as nodes), and how much each does."""
        pieces = self.document["meshes"][0]["primitives"]
        joints = np.array(self.document["skins"][0]["joints"])
        places, pulled, weights = (
            np.concatenate([self.read(piece["attributes"][name]) for piece in pieces]) for name in ("POSITION", "JOINTS_0", "WEIGHTS_0")
        )
        return places.astype(float), joints[pulled], weights.astype(float)

    def leg(self) -> float:
        """Hip to ankle."""
        hip, knee, ankle = (self.at[self.named[bone]] for bone in ("thigh_l", "calf_l", "foot_l"))
        return float(np.linalg.norm(knee - hip) + np.linalg.norm(ankle - knee))


# The most an ankle is taken to turn. Past this the capture lost the foot:
# it has it turned right over, and no boot can be stood on that.
ANKLES = 100


def ankles(moves: list[dict[str, list[float]]]) -> float:
    """The furthest either ankle is turned in these frames, in degrees
    about any one of its axes."""
    return max(abs(angle) for frame in moves for foot in ("lfoot", "rfoot") for angle in frame[foot])


def soles(skeleton: mocap.Skeleton, turned: dict[str, np.ndarray], starts: dict[str, np.ndarray]) -> np.ndarray:
    """How high each point of the capture's feet is, frame by frame: a
    row for each point."""
    points = [starts[sole][:, 1] for sole in SOLES]
    points += [(starts[toes] + turned[toes] @ skeleton.reach(toes))[:, 1] for toes in ("ltoes", "rtoes")]
    return np.array(points)


@dataclass
class Danced:
    """A capture's stretch as poses that come round, `KEYS` to the beat.
    The dancer faces +Z on the whole, about a point over the origin."""

    skeleton: mocap.Skeleton
    # Each followed bone's turn in the room, at each pose.
    room: dict[str, np.ndarray]
    # Where the hips are, and how far off the floor the feet.
    hips: np.ndarray
    lift: np.ndarray
    # For the left foot and the right: which way the top of the foot
    # faces as the skeleton was measured.
    tops: dict[str, np.ndarray]


def tops(skeleton: mocap.Skeleton, turned: dict[str, np.ndarray], starts: dict[str, np.ndarray], rate: float) -> dict[str, np.ndarray]:
    """Which way the top of each foot faces as the skeleton was measured,
    from the frames given, `rate` of them a second.

    The skeleton is measured with its legs apart and each foot square to
    its shin, so a sole leans as the shin does: some 20°. But how far
    apart a dancer's legs were is their own, and the feet are off by the
    difference. What the capture shows is better: wherever a foot is down
    and still, its top faces up, and what that is in the foot's own terms
    is the answer. A foot that is never down is taken to be square to its
    shin."""
    found = {}
    for side in "lr":
        foot, toes = f"{side}foot", f"{side}toes"
        ball = starts[toes]
        heights = [starts[foot][:, 1], ball[:, 1], (ball + turned[toes] @ skeleton.reach(toes))[:, 1]]
        still = np.linalg.norm(np.gradient(ball, axis=0), axis=1) * rate < 0.25
        down = still & np.all([height < np.percentile(height, 2) + 0.03 for height in heights], axis=0)
        if down.sum() < 4:
            found[side] = -skeleton.bones[f"{side}tibia"]["direction"]
            continue
        up = np.mean([turned[foot][frame].T @ [0, 1, 0] for frame in np.flatnonzero(down)], axis=0)
        found[side] = up / np.linalg.norm(up)
    return found


def loop(capture: Capture, folder: Path) -> Danced:
    """A stretch of a capture, made to come round."""
    skeleton = mocap.Skeleton(sources.source(folder, sources.capture(capture.subject)))
    moves = mocap.frames(sources.source(folder, sources.capture(capture.subject, capture.trial)))
    if capture.first <= FADE or capture.last + 1 >= len(moves):
        raise ValueError(f"{capture} needs {FADE} frames before it and one after: the capture has {len(moves)}")
    if ankles(moves[capture.first:capture.last]) > ANKLES:
        raise ValueError(f"{capture} has an ankle turned {ankles(moves[capture.first:capture.last]):.0f}° over: the feet were lost in it")
    # From what the end fades to, up to the frame after the last.
    start = capture.first - FADE - 1
    turned, starts = mocap.solve(skeleton, moves[start:capture.last + 2])
    followed = sorted({source for source, _ in FOLLOWS.values()})
    spins = {name: np.array([turns.quaternion(m) for m in turned[name]]) for name in followed}
    span = capture.last - capture.first
    # How far off the floor the feet are: the least any point of them is
    # above where that point is when it is down. The points are inside
    # the foot, each its own way above the sole, so each is measured from
    # the lowest it comes in the whole of the capture, but for the odd
    # frame in which a marker was lost.
    whole = mocap.solve(skeleton, moves[::4])
    down = np.percentile(soles(skeleton, *whole), 2, axis=1)
    off = np.maximum(0, soles(skeleton, turned, starts) - down[:, None]).min(0)
    # Where the dancer ended up is not where they set out, nor are they
    # facing as they were. What they travelled and how far they turned
    # are taken off evenly along the way, a little each beat, so that
    # none of it is left to be made up at the end: somebody who walked
    # is walking on the spot.
    set_out = starts["root"][capture.first - start]
    travelled = starts["root"][capture.last - start] - set_out
    travelled[1] = 0
    fronts = turned["root"][[capture.first - start, capture.last - start], :, 2]
    headings = np.arctan2(fronts[:, 0], fronts[:, 2])
    veered = (headings[1] - headings[0] + np.pi) % (2 * np.pi) - np.pi

    def back(frame: float) -> np.ndarray:
        return turns.about([0, 1, 0], -veered * (frame - capture.first) / span)

    def at(name: str, frame: float) -> np.ndarray:
        whole = int(np.floor(frame))
        spin = turns.blend(spins[name][whole - start], spins[name][whole + 1 - start], frame - whole)
        return turns.quaternion(back(frame) @ turns.matrix(spin))

    def between(rows: np.ndarray, frame: float) -> np.ndarray:
        whole = int(np.floor(frame))
        return rows[whole - start] * (1 - (frame - whole)) + rows[whole + 1 - start] * (frame - whole)

    def hips_at(frame: float) -> np.ndarray:
        return back(frame) @ (between(starts["root"], frame) - travelled * (frame - capture.first) / span - set_out)

    count = capture.beats * KEYS
    room = {name: np.empty((count, 3, 3)) for name in followed}
    hips = np.empty((count, 3))
    lift = np.empty(count)
    for key in range(count):
        frame = capture.first + key / count * span
        # Towards the end, more and more of what led up to the start.
        fade = max(0.0, (frame - (capture.last - FADE)) / FADE)
        fade = fade * fade * (3 - 2 * fade)
        for name in followed:
            room[name][key] = turns.matrix(turns.blend(at(name, frame), at(name, frame - span), fade))
        hips[key] = hips_at(frame) * (1 - fade) + hips_at(frame - span) * fade
        lift[key] = between(off, frame) * (1 - fade) + between(off, frame - span) * fade
    front = room["root"][:, :, 2].mean(0)
    round_ = turns.about([0, 1, 0], -np.arctan2(front[0], front[2]))
    room = {name: round_ @ poses for name, poses in room.items()}
    hips = hips @ round_.T
    hips[:, [0, 2]] -= hips[:, [0, 2]].mean(0)
    return Danced(skeleton, room, hips, lift, tops(skeleton, *whole, mocap.RATE / 4))


def facing(forward, up) -> np.ndarray:
    """The turn of something that faces `forward` with its top towards
    `up`, as nearly as that can be: its own front, top and side as the
    columns of a matrix."""
    forward = np.asarray(forward, float) / np.linalg.norm(forward)
    up = np.asarray(up, float) - (np.asarray(up, float) @ forward) * forward
    up /= np.linalg.norm(up)
    return np.column_stack([forward, up, np.cross(forward, up)])


def fit(mannequin: Mannequin, danced: Danced) -> tuple[dict[str, np.ndarray], np.ndarray]:
    """A loop on the mannequin: each following bone's turn from its
    parent at each pose (quaternions), and where the pelvis is from its
    parent."""
    skeleton, room, hips, lift = danced.skeleton, danced.room, danced.hips, danced.lift
    named, parent = mannequin.named, mannequin.parent
    lined = {}
    for bone, (source, how) in FOLLOWS.items():
        if how is None:
            lined[bone] = np.eye(3)
        elif how == SOLE:
            # The mannequin rests with its soles on the floor, toes to
            # the front. The capture's toes say which way its front is,
            # and its soles lean (`tops`).
            side = source[0]
            lined[bone] = facing(skeleton.bones[f"{side}toes"]["direction"], danced.tops[side]) @ facing([0, 0, 1], [0, 1, 0]).T
        else:
            lined[bone] = turns.between(mannequin.at[named[how]] - mannequin.at[named[bone]], skeleton.bones[source]["direction"])
    # The hips go as far as the mannequin's legs are long against the
    # dancer's: with the dancer's own travel, shorter legs would slide.
    stride = mannequin.leg() / (skeleton.bones["lfemur"]["length"] + skeleton.bones["ltibia"]["length"])
    count, pelvis = len(hips), named["pelvis"]
    turned = {i: np.empty((count, 3, 3)) for i in mannequin.order}
    at = {i: np.empty((count, 3)) for i in mannequin.order}
    for key in range(count):
        for i in mannequin.order:
            up, bone = parent.get(i), mannequin.nodes[i].get("name")
            if up is None:
                turned[i][key], at[i][key] = mannequin.turned[i], mannequin.at[i]
                continue
            if bone in FOLLOWS:
                turned[i][key] = room[FOLLOWS[bone][0]][key] @ lined[bone] @ mannequin.turned[i]
            else:
                turned[i][key] = turned[up][key] @ mannequin.own(i)
            if i == pelvis:
                at[i][key] = hips[key] * stride
            else:
                at[i][key] = at[up][key] + turned[up][key] @ np.array(mannequin.nodes[i].get("translation", [0, 0, 0]), float)
    # On the floor. The mannequin's feet are not the dancer's, nor its
    # legs as long, so where the hips put them is not where the floor is:
    # at each pose the whole of it is moved up or down, until the lowest
    # of the skin of its feet is as far off the floor as the dancer's feet
    # were. A foot that was down is down, and a hop is as high as it was.
    rest, pulled, weights = mannequin.skin()
    soles = np.array([mannequin.nodes[node]["name"].startswith(FEET) for node in pulled[:, 0]])
    rest, pulled, weights = rest[soles], pulled[soles], weights[soles]
    low = np.empty(count)
    for key in range(count):
        skin = np.zeros_like(rest)
        for slot in range(4):
            for node in np.unique(pulled[:, slot]):
                these = pulled[:, slot] == node
                moved = (rest[these] - mannequin.at[node]) @ (turned[node][key] @ mannequin.turned[node].T).T + at[node][key]
                skin[these] += weights[these, slot:slot + 1] * moved
        low[key] = skin[:, 1].min()
    raise_ = lift * stride - low
    # Smoothed a little, round the loop: the lowest point goes from one
    # part of a foot to another, and the hips should not show it.
    raise_ = 0.25 * np.roll(raise_, 1) + 0.5 * raise_ + 0.25 * np.roll(raise_, -1)
    spins = {}
    for bone in FOLLOWS:
        i = named[bone]
        spin = np.array([turns.quaternion(turned[parent[i]][key].T @ turned[i][key]) for key in range(count)])
        # A quaternion and its negative are one turn; kept on one side,
        # going between two of them does not go the long way round.
        for key in range(1, count):
            if spin[key] @ spin[key - 1] < 0:
                spin[key] = -spin[key]
        spins[bone] = spin
    up = parent[pelvis]
    places = np.array([turned[up][key].T @ (at[pelvis][key] + [0, raise_[key], 0] - at[up][key]) for key in range(count)])
    return spins, places


def make(folder: Path, out: Path) -> None:
    """Write the body and its dances to `out`, from the sources kept in
    `folder`."""
    mannequin = Mannequin(folder)
    document, nodes = mannequin.document, mannequin.nodes
    skin = document["skins"][0]
    joints = [nodes[joint]["name"] for joint in skin["joints"]]
    writer = glb.Writer()

    # The skin, cut into its parts. The mannequin has it in two pieces
    # already, the second being the joints.
    cut: dict[str, list[tuple[dict[str, np.ndarray], np.ndarray]]] = {}
    for was, piece in zip(("suit", "joint"), document["meshes"][0]["primitives"]):
        vertices = {name: mannequin.read(piece["attributes"][name]) for name in ("POSITION", "NORMAL", "JOINTS_0", "WEIGHTS_0")}
        corners = mannequin.read(piece["indices"]).reshape(-1, 3)
        # A vertex is of the bone that pulls it most, and a triangle of
        # the part most of its corners are of.
        most = vertices["JOINTS_0"][np.arange(len(vertices["WEIGHTS_0"])), vertices["WEIGHTS_0"].argmax(1)]
        of_vertex = np.array([part(joints[joint]) or was for joint in most])
        of_triangle = np.array([max(sorted(set(three)), key=list(three).count) for three in of_vertex[corners]])
        for name in sorted(set(of_triangle)):
            used, renumbered = np.unique(corners[of_triangle == name], return_inverse=True)
            cut.setdefault(name, []).append(({key: rows[used] for key, rows in vertices.items()}, renumbered.reshape(-1, 3)))
    # Each part is a mesh of its own, on a node of its name beside the
    # skeleton: the first where the mannequin's one mesh was, so that the
    # numbers the skeleton and the dances know the nodes by stay good.
    whole = next(i for i, node in enumerate(nodes) if "mesh" in node)
    holder = mannequin.parent[whole]
    meshes = []
    for name in PARTS:
        vertices = {key: np.concatenate([rows[key] for rows, _ in cut[name]]) for key in cut[name][0][0]}
        offsets = np.cumsum([0] + [len(rows["POSITION"]) for rows, _ in cut[name]])
        corners = np.concatenate([triangles + offset for (_, triangles), offset in zip(cut[name], offsets)])
        meshes.append({"name": name, "primitives": [{
            "attributes": {
                "POSITION": writer.add(vertices["POSITION"].astype(np.float32), "VEC3", glb.VERTICES, bounds=True),
                "NORMAL": writer.add(vertices["NORMAL"].astype(np.float32), "VEC3", glb.VERTICES),
                "JOINTS_0": writer.add(vertices["JOINTS_0"].astype(np.uint8), "VEC4", glb.VERTICES),
                "WEIGHTS_0": writer.add(vertices["WEIGHTS_0"].astype(np.float32), "VEC4", glb.VERTICES),
            },
            "indices": writer.add(corners.ravel().astype(np.uint16), "SCALAR", glb.CORNERS),
            "material": 0,
        }]})
        node = {"name": name, "mesh": len(meshes) - 1, "skin": 0}
        if len(meshes) == 1:
            nodes[whole] = node
        else:
            nodes.append(node)
            nodes[holder]["children"].append(len(nodes) - 1)

    # The fingers, held as in the mannequin's own idling.
    idle = next(animation for animation in document["animations"] if animation["name"] == HANDS_FROM)
    for channel in idle["channels"]:
        node = nodes[channel["target"]["node"]]
        if channel["target"]["path"] == "rotation" and node["name"].startswith(FINGERS):
            node["rotation"] = mannequin.read(idle["samplers"][channel["sampler"]]["output"])[0].astype(float).tolist()

    dances = []
    for name, capture in DANCES.items():
        spins, places = fit(mannequin, loop(capture, folder))
        # The first pose again at the end: that is where it comes round.
        count = len(places)
        times = writer.add((np.arange(count + 1, dtype=np.float32) / KEYS).reshape(-1, 1), "SCALAR", bounds=True)
        samplers = [{"input": times, "output": writer.add(np.vstack([places, places[:1]]).astype(np.float32), "VEC3"), "interpolation": "LINEAR"}]
        channels = [{"sampler": 0, "target": {"node": mannequin.named["pelvis"], "path": "translation"}}]
        for bone, spin in spins.items():
            samplers.append({"input": times, "output": writer.add(np.vstack([spin, spin[:1]]).astype(np.float32), "VEC4"), "interpolation": "LINEAR"})
            channels.append({"sampler": len(samplers) - 1, "target": {"node": mannequin.named[bone], "path": "rotation"}})
        dances.append({"name": name, "samplers": samplers, "channels": channels})

    writer.write(out, {
        "asset": {"version": "2.0", "generator": "mare-player site/craft"},
        "scene": 0,
        "scenes": document["scenes"],
        "nodes": nodes,
        "meshes": meshes,
        # The scene's to change: this is for looking at the file alone.
        "materials": [{"name": "body", "pbrMetallicRoughness": {"baseColorFactor": [0.6, 0.6, 0.6, 1], "metallicFactor": 0, "roughnessFactor": 0.7}}],
        "skins": [skin | {"inverseBindMatrices": writer.add(mannequin.read(skin["inverseBindMatrices"]).astype(np.float32), "MAT4")}],
        "animations": dances,
    })


# ── Choosing a dance ──────────────────────────────────────────────────
#
# What a capture is called says little of what is in it, and less of where
# in it a dance comes round. These two are for finding out, before a
# `Capture` is written: neither is part of making the body.

# The scene's beats a minute (`BPM` in `scene/world.js`).
BPM = 112
# The joints a pose is known by, for telling whether two are alike.
TELLING = ("lfemur", "ltibia", "lfoot", "rfemur", "rtibia", "rfoot", "lhumerus", "lradius", "lwrist", "rhumerus", "rradius", "rwrist", "head", "thorax")


def solved(folder: Path, subject: int, trial: int, first: int | None, last: int | None):
    skeleton = mocap.Skeleton(sources.source(folder, sources.capture(subject), known=False))
    moves = mocap.frames(sources.source(folder, sources.capture(subject, trial), known=False))
    first, last = first or 0, min(last or len(moves), len(moves))
    return skeleton, first, last, moves, *mocap.solve(skeleton, moves[first:last])


def look(folder: Path, out: Path, subject: int, trial: int, first: int | None = None, last: int | None = None, count: int = 30) -> None:
    """Draw a capture, or the frames of it from `first` to `last`, as
    `count` stick figures seen from the front of the room, each with its
    frame under it. Left limbs are drawn lighter."""
    from PIL import Image, ImageDraw

    skeleton, first, last, moves, turned, starts = solved(folder, subject, trial, first, last)
    whole = len(moves)
    wide, tall, scale = 150, 300, 135
    sheet = Image.new("RGB", (wide * min(count, 15), tall * -(-count // 15)), "#20232a")
    pen = ImageDraw.Draw(sheet)
    for shot in range(count):
        frame = round(shot * (last - first - 1) / (count - 1))
        left, top = shot % 15 * wide, shot // 15 * tall
        middle = starts["root"][frame]
        for name in skeleton.order[1:]:
            ends = [starts[name][frame], starts[name][frame] + turned[name][frame] @ skeleton.reach(name)]
            line = [(left + wide / 2 + (p[0] - middle[0]) * scale, top + tall - 28 - p[1] * scale) for p in ends]
            pen.line(line, fill="#ffd36b" if name.startswith("l") else "#5fd4c4" if name.startswith("r") else "#e8e8e8", width=3)
        pen.text((left + 6, top + tall - 16), str(first + frame), fill="#9aa0aa")
    sheet.save(out)
    print(f"{out}: frames {first} to {last} of {whole}, {(last - first) / mocap.RATE:.1f} s")


def loops(folder: Path, subject: int, trial: int, first: int | None = None, last: int | None = None, shortest: float = 1.0, longest: float = 9.0) -> None:
    """Say which stretches of a capture, of `shortest` to `longest`
    seconds, end most as they began: in the pose the dancer is in, seen
    from their own front, and in how it is changing. With each, how far it
    is from coming round (centimetres a joint, about; under 10 hardly
    shows), how much the dancer moves in it (centimetres a joint each
    tenth of a second: standing about comes round best of all, and is
    left out), how they have turned and travelled meanwhile, and the
    beats it would best be danced in, with how much faster that is.
    Stretches in which the capture lost a foot (`ANKLES`) are left out."""
    skeleton, first, last, moves, turned, starts = solved(folder, subject, trial, first, last)
    front = turned["root"][:, :, 2]
    heading = np.arctan2(front[:, 0], front[:, 2])
    c, s = np.cos(-heading), np.sin(-heading)
    seen = []
    for name in TELLING:
        from_hips = starts[name] - starts["root"]
        seen += [c * from_hips[:, 0] + s * from_hips[:, 2], from_hips[:, 1], -s * from_hips[:, 0] + c * from_hips[:, 2]]
    seen.append(starts["root"][:, 1])
    pose = np.stack(seen, 1)
    # Where it is, and where it will be a tenth of a second on.
    told = np.concatenate([pose, np.gradient(pose, axis=0) * mocap.RATE / 10], 1)
    moving = np.linalg.norm(told[:, pose.shape[1]:], axis=1) / np.sqrt(len(TELLING))
    moved = np.concatenate([[0], np.cumsum(moving)])
    found = []
    for span in range(int(shortest * mocap.RATE), min(int(longest * mocap.RATE), len(told) - FADE - 2), 2):
        apart = np.linalg.norm(told[span + FADE + 1:-1] - told[FADE + 1:-span - 1], axis=1) / np.sqrt(len(TELLING))
        lively = (moved[span + FADE + 1:-1] - moved[FADE + 1:-span - 1]) / span
        found += [(distance, FADE + 1 + begin, FADE + 1 + begin + span) for begin, distance in enumerate(apart) if lively[begin] > 0.04]
    shown: list[tuple[int, int]] = []
    for distance, begin, end in sorted(found):
        if any(abs(begin - b) < 30 and abs(end - e) < 30 for b, e in shown) or ankles(moves[first + begin:first + end]) > ANKLES:
            continue
        shown.append((begin, end))
        seconds = (end - begin) / mocap.RATE
        beats = max(1, round(seconds * BPM / 60 / 2)) * 2
        travelled = starts["root"][end] - starts["root"][begin]
        turn = np.degrees((heading[end] - heading[begin] + np.pi) % (2 * np.pi) - np.pi)
        print(
            f"{first + begin:6} to {first + end:6}  {seconds:5.2f} s  {distance * 100:5.1f} cm  moves {(moved[end] - moved[begin]) / (end - begin) * 100:4.1f}  turned {turn:6.1f}°  travelled {np.hypot(travelled[0], travelled[2]):.2f} m"
            f"  {beats} beats, {seconds * BPM / 60 / beats - 1:+.0%} faster"
        )
        if len(shown) == 8:
            break


if __name__ == "__main__":
    work = Path(__file__).resolve().parent.parent.parent / "target" / "site-craft"
    tool, numbers = sys.argv[1] if len(sys.argv) > 1 else "", [int(word) for word in sys.argv[2:]]
    if tool == "look" and len(numbers) in (2, 4):
        look(work / "sources", work / f"look-{numbers[0]}_{numbers[1]}.png", *numbers)
    elif tool == "loops" and len(numbers) in (2, 4):
        loops(work / "sources", *numbers)
    else:
        sys.exit(__doc__)
