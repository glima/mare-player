// SPDX-License-Identifier: GPL-3.0-only
// How each dancer moves. Nobody was filmed: a dance is a few lines that say,
// for a time in beats, how far each joint is turned (`pose`), and `strike`
// puts a dancer's skeleton in it. Feet stay on the floor: where the hips
// go, the legs bend to follow.

const { PI, sin, cos, abs, floor, max, min, asin } = Math;

// Hip to ankle, and thigh plus shin, in metres, as `site/craft` draws them.
const LEG = 0.83;
const FOLD = 0.84;

/// A pose: every number 0 is standing still, arms hanging.
///
/// - `drop`: how far the knees are bent, radians; the hips come down with it.
/// - `sway`: the hips' shift to the dancer's left, metres.
/// - `hop`: how far off the floor, metres. `squash`: how much shorter, 0 to 1.
/// - `turn`: the whole dancer about their upright. `twist`: the hips alone.
/// - `lean`, `tilt`, `wring`: the chest forward, to the left, and about.
/// - `nod`, `yaw`, `roll`: the head forward, about, and to the side.
/// - `left`, `right`: an arm as [raised forward, raised sideways, elbow bent].
export function pose() {
  return { drop: 0, sway: 0, hop: 0, squash: 0, turn: 0, twist: 0, lean: 0, tilt: 0, wring: 0, nod: 0, yaw: 0, roll: 0, left: [0, 0, 0], right: [0, 0, 0] };
}

function rest(p) {
  p.drop = p.sway = p.hop = p.squash = p.turn = p.twist = p.lean = p.tilt = p.wring = p.nod = p.yaw = p.roll = 0;
  p.left[0] = p.left[1] = p.left[2] = p.right[0] = p.right[1] = p.right[2] = 0;
}

/// Put `who` (see `dancer` in world.js) in the pose `p`.
export function strike(who, p) {
  const { hips, chest, head, arm_l, fore_l, arm_r, fore_r, leg_l, shin_l, leg_r, shin_r } = who.bones;
  const side = asin(max(-0.5, min(0.5, p.sway / LEG)));
  const at = hips.userData.rest;
  hips.position.set(at.x + p.sway, at.y - FOLD * (1 - cos(p.drop)) - LEG * (1 - cos(side)) + p.hop, at.z);
  hips.rotation.set(0, p.twist, 0);
  for (const [leg, shin] of [[leg_l, shin_l], [leg_r, shin_r]]) {
    leg.rotation.set(-p.drop, 0, -side);
    shin.rotation.x = 2 * p.drop;
  }
  chest.rotation.set(p.lean, p.wring, p.tilt);
  head.rotation.set(p.nod, p.yaw, p.roll);
  arm_l.rotation.set(-p.left[0], 0, p.left[1]);
  fore_l.rotation.x = -p.left[2];
  arm_r.rotation.set(-p.right[0], 0, -p.right[1]);
  fore_r.rotation.x = -p.right[2];
  who.root.rotation.y = who.turn + p.turn;
  who.root.scale.set(1 + p.squash * 0.5, 1 - p.squash, 1 + p.squash * 0.5);
}

/// Down on the beat and up between: 1 on it, 0 halfway to the next.
const bounce = (t) => abs(cos(t * PI));
/// Hard on the beat, then let go: 1 on it, soon 0.
const hit = (t) => (1 - (t % 1)) ** 4;
/// From 0 to 1 and back, smoothly, once every `beats`.
const wave = (t, beats, shift = 0) => 0.5 - 0.5 * cos(((t + shift) / beats) * 2 * PI);

export const DANCES = {
  /// The DJ: a hand on the deck, a fist in the air, and the head going.
  /// Every eight beats the hands change over.
  dj(p, t) {
    rest(p);
    const down = bounce(t);
    p.drop = 0.1 * down;
    p.nod = 0.2 * down;
    p.lean = 0.06;
    p.tilt = 0.04 * sin(t * PI);
    const deck = [0.82 + 0.07 * sin(t * PI * 4), 0.05, 0.35];
    const fist = [2.55 + 0.3 * down, 0.3, 0.55 + 0.5 * down];
    const swapped = floor(t / 8) % 2 === 1;
    p.left.splice(0, 3, ...(swapped ? fist : deck));
    p.right.splice(0, 3, ...(swapped ? deck : fist));
  },

  /// Hi-Res audio, the gramophone: it conducts, at half the tempo.
  hires(p, t) {
    rest(p);
    const sweep = t * PI * 0.5;
    p.drop = 0.07 * bounce(t / 2);
    p.sway = 0.06 * sin(sweep);
    p.tilt = 0.07 * sin(sweep);
    p.roll = 0.12 * sin(sweep + 0.6);
    p.nod = -0.12;
    p.right.splice(0, 3, 1.25 + 0.4 * sin(sweep * 2), 0.55 + 0.4 * cos(sweep * 2), 0.7);
    p.left.splice(0, 3, 1.25 + 0.4 * sin(sweep * 2 + PI), 0.55 + 0.4 * cos(sweep * 2 + PI), 0.7);
  },

  /// Music videos, the television: a finger at the sky, then at the floor
  /// across itself, hips going the other way.
  videos(p, t) {
    rest(p);
    const up = wave(t, 2);
    p.drop = 0.12 * bounce(t);
    p.sway = 0.1 * (up * 2 - 1);
    p.tilt = -0.12 * (up * 2 - 1);
    p.twist = 0.25 * (up * 2 - 1);
    p.yaw = 0.3 * (up * 2 - 1);
    p.right.splice(0, 3, 0.5 * (1 - up), 2.5 * up - 0.5 * (1 - up), 0.1);
    p.left.splice(0, 3, 0.2, 0.55, 1.5);
  },

  /// Gapless, the spring: up and down with no stop between, shorter each
  /// time it lands.
  gapless(p, t) {
    rest(p);
    const air = abs(sin(t * PI));
    p.hop = 0.3 * air;
    p.squash = 0.13 * (1 - air) ** 3;
    p.drop = 0.25 * (1 - air) ** 2;
    p.roll = 0.2 * sin(t * PI);
    p.left.splice(0, 3, 0.2, 0.5 + 0.9 * air, 0.3 * (1 - air));
    p.right.splice(0, 3, 0.2, 0.5 + 0.9 * air, 0.3 * (1 - air));
  },

  /// The visualizer, the robot: the robot. Square corners, held for half
  /// a beat each.
  visualizer(p, t) {
    rest(p);
    const step = floor(t * 2);
    const snap = min(1, ((t * 2) % 1) * 5);
    const corner = (k) => [[1.57, 0, 0], [1.57, 0, 1.57], [0, 1.57, 1.57], [0, 1.57, 0], [0, 0, 1.57], [3.0, 0, 0]][((k % 6) + 6) % 6];
    const blend = (from, to) => from.map((angle, i) => angle + (to[i] - angle) * snap);
    p.left.splice(0, 3, ...blend(corner(step - 1), corner(step)));
    p.right.splice(0, 3, ...blend(corner(step + 2), corner(step + 3)));
    const look = (k) => ((((k % 4) + 4) % 4) - 1.5) * 0.42;
    p.yaw = look(step - 1) + (look(step) - look(step - 1)) * snap;
    p.drop = 0.1 * hit(t);
    p.sway = 0.05 * (step % 4 < 2 ? 1 : -1);
  },

  /// Synced lyrics, the microphone: a crooner, one hand on the heart and
  /// the other out to whoever listens.
  lyrics(p, t) {
    rest(p);
    const slow = t * PI * 0.5;
    p.sway = 0.09 * sin(slow);
    p.tilt = 0.08 * sin(slow);
    p.lean = -0.1;
    p.nod = -0.15 + 0.08 * sin(slow * 2);
    p.roll = 0.14 * sin(slow);
    p.drop = 0.06 * bounce(t);
    p.right.splice(0, 3, 1.15 + 0.2 * sin(slow), 0.85 + 0.25 * sin(slow * 2), 0.25);
    p.left.splice(0, 3, 0.75, -0.25, 2.0);
  },

  /// Discovery, the diver: as if the deck were the sea bed. Heavy steps
  /// at half the tempo, one arm swimming, the lamp held out.
  discovery(p, t) {
    rest(p);
    const slow = t * PI * 0.5;
    p.sway = 0.13 * sin(slow);
    p.drop = 0.16 * abs(cos(slow));
    p.tilt = 0.1 * sin(slow);
    p.yaw = 0.5 * sin(slow * 0.5);
    p.turn = 0.35 * sin(slow * 0.5);
    p.right.splice(0, 3, 1.3 + 0.25 * sin(slow * 2), 0.2 + 1.1 * wave(t, 2), 0.35);
    p.left.splice(0, 3, 0.95 + 0.2 * sin(slow), 0.3, 0.5);
  },

  /// The library, the jukebox: the twist. Hips one way, shoulders the
  /// other, knees bent, elbows in.
  library(p, t) {
    rest(p);
    const way = sin(t * PI);
    p.twist = 0.45 * way;
    p.wring = -0.75 * way;
    p.drop = 0.24 + 0.08 * sin(t * PI * 2);
    p.lean = 0.12;
    p.nod = -0.1;
    p.yaw = 0.3 * way;
    p.left.splice(0, 3, 0.55 + 0.45 * way, 0.25, 1.5);
    p.right.splice(0, 3, 0.55 - 0.45 * way, 0.25, 1.5);
  },

  /// Media keys, the key: pressed on every beat, and pointing to the
  /// track before and the track after by turns.
  mpris(p, t) {
    rest(p);
    const pressed = hit(t);
    p.squash = 0.1 * pressed;
    p.drop = 0.22 * pressed;
    const after = floor(t) % 2 === 0;
    const out = 1.5 * min(1, (t % 1) * 6) * (1 - 0.15 * (t % 1));
    p.left.splice(0, 3, 0, after ? out : 0.25, 0);
    p.right.splice(0, 3, 0, after ? 0.25 : out, 0);
    p.yaw = (after ? 0.55 : -0.55) * min(1, (t % 1) * 6);
    p.tilt = (after ? 0.08 : -0.08) * min(1, (t % 1) * 6);
  },

  /// Instant start, the rocket: it can't wait. Twice the tempo, arms up,
  /// shaking, and off the ground on every fourth beat.
  instant(p, t) {
    rest(p);
    p.hop = 0.05 * abs(sin(t * PI * 2));
    if (floor(t) % 4 === 3) p.hop += 0.42 * sin((t % 1) * PI);
    p.drop = 0.12 * bounce(t * 2);
    const shake = 0.07 * sin(t * 41);
    p.left.splice(0, 3, 0, 2.55 + shake, 0.15);
    p.right.splice(0, 3, 0, 2.55 - shake, 0.15);
    p.tilt = 0.05 * sin(t * PI * 2);
  },
};
