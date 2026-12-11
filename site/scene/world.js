// SPDX-License-Identifier: GPL-3.0-only
// A pool party at dusk: a gazebo with a DJ in it, a screen behind them, a
// pool in front, and on the deck between the two a dancer for each thing
// the player does, each in a suit of their own.
//
// The props are files made by `site/craft` (SolidCraft shapes, TextureCraft
// surfaces, and under the costumes a body that was somebody else's work);
// what is here sets them out, lights them, makes them dance and lets the
// visitor go up to each one. The words shown beside a dancer are
// the page's own: its `data-subject` elements, so they read the same with
// the scene and without. The screen shows what the dancer gone up to is
// about.

import * as THREE from "three";
import { MeshoptDecoder } from "three/addons/libs/meshopt_decoder.module.js";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";
import { Reflector } from "three/addons/objects/Reflector.js";
import { EffectComposer } from "three/addons/postprocessing/EffectComposer.js";
import { OutputPass } from "three/addons/postprocessing/OutputPass.js";
import { RenderPass } from "three/addons/postprocessing/RenderPass.js";
import { UnrealBloomPass } from "three/addons/postprocessing/UnrealBloomPass.js";
import { mergeGeometries } from "three/addons/utils/BufferGeometryUtils.js";
import { clone as cloneSkinned } from "three/addons/utils/SkeletonUtils.js";

import RIG from "./rig.json";
import WEAR from "./wear.json";
import { billboard } from "./screen.js";

const ASSETS = new URL("../assets/", import.meta.url);

// Metres; x to the right, y up, z towards the visitor. The deck is at 0,
// the gazebo's floor a little above it, the water a little below.
const FLOOR = 0.42;
const POOL = { near: 7.9, far: 40, half: 15, water: -0.14 };
// Where each prop stands, and how far it is turned about its upright.
const PLACES = {
  gazebo: { at: [0, FLOOR, -4.3] },
  screen: { at: [0, FLOOR, -1.95] },
  booth: { at: [0, FLOOR, -0.75] },
  speaker0: { at: [-1.78, FLOOR, -0.95], turn: 0.18 },
  speaker1: { at: [1.78, FLOOR, -0.95], turn: -0.18 },
};
// Who dances where: the DJ behind the booth, the rest on the deck in two
// rows, the back row in the gaps of the front one, each turned a little
// towards the middle.
const DANCERS = {
  player: { model: "dj", at: [0, FLOOR, -1.42], turn: 0 },
  hires: { model: "hires", at: [-3.3, 0, 5.0], turn: 0.3 },
  gapless: { model: "gapless", at: [-1.65, 0, 5.4], turn: 0.15 },
  mpris: { model: "mpris", at: [0, 0, 5.6], turn: 0 },
  discovery: { model: "discovery", at: [1.65, 0, 5.4], turn: -0.15 },
  instant: { model: "instant", at: [3.3, 0, 5.0], turn: -0.3 },
  videos: { model: "videos", at: [-2.5, 0, 2.8], turn: 0.25 },
  visualizer: { model: "visualizer", at: [-0.85, 0, 3.1], turn: 0.1 },
  lyrics: { model: "lyrics", at: [0.85, 0, 3.1], turn: -0.1 },
  library: { model: "library", at: [2.5, 0, 2.8], turn: -0.25 },
};
// Palms: where, how tall against the model's 5.6 m, and how turned.
const PALMS = [
  [-9.2, -3.2, 1.15, 0.3], [-7.4, -8.4, 1.45, 1.4], [-3.6, -9.6, 1.6, 2.6], [1.2, -10.4, 1.75, 4.1], [5.6, -9.0, 1.5, 5.2],
  [9.0, -3.8, 1.2, 0.9], [-12.5, 0.6, 1.0, 3.3], [12.4, 0.2, 1.05, 2.2], [-14, -9, 1.7, 5.9], [14.5, -10, 1.8, 1.1],
  [-10, -14, 2.0, 0.2], [-1.5, -15, 2.2, 3.0], [8, -14.5, 2.0, 4.4], [-18, -3, 1.3, 2.0], [18.5, -2.5, 1.4, 0.5],
  [-5.4, -13.5, 2.1, 1.0], [3.6, -13, 1.95, 2.0], [-21, -11, 2.2, 4.0], [21, -12, 2.3, 5.0],
];

const HOME = { from: new THREE.Vector3(0, 4.6, 20.5), look: new THREE.Vector3(0, 0.8, 0) };
// Where a dancer gone up to steps out to: in front of the rest, by the water.
const SPOT = new THREE.Vector3(0, 0, 6.9);
const SCREEN_AT = new THREE.Vector3(0, FLOOR + 3.2, -1.88);
const BPM = 112;
const TEAL = new THREE.Color(0x5fd4c4);
const GOLD = new THREE.Color(0xddc371);
const PINK = new THREE.Color(0xff5fa8);
// Where a note is that is not on its way: drawn as nothing.
const NOWHERE = new THREE.Matrix4().makeScale(0, 0, 0);

/// The same numbers every visit, so the plants are where they were.
function seeded(seed) {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/// How loud each of `count` bands is at `beats` (a time in beats), 0 to 1:
/// no sound is listened to, so this is made up, low bands on the beat.
function spectrum(beats, count, out) {
  const kick = (1 - (beats % 1)) ** 3;
  const snare = (1 - ((beats + 1) % 2) / 2) ** 6;
  for (let i = 0; i < count; i++) {
    const high = i / (count - 1);
    const wander = 0.5 + 0.5 * Math.sin(beats * (1.3 + i * 0.37) + i * 1.9) * Math.sin(beats * 0.61 + i * 0.7);
    out[i] = Math.min(1, 0.1 + kick * (1 - high) ** 1.6 * 0.85 + snare * high * 0.45 + wander * (0.25 + 0.3 * (1 - Math.abs(high - 0.45))));
  }
  return out;
}

// ── The sky ───────────────────────────────────────────────────────────────────

const SUN = new THREE.Vector3(-0.86, 0.04, -0.5).normalize();

function sky() {
  return new THREE.Mesh(
    new THREE.SphereGeometry(400, 48, 24),
    new THREE.ShaderMaterial({
      side: THREE.BackSide,
      depthWrite: false,
      fog: false,
      uniforms: { sun: { value: SUN } },
      vertexShader: `
        varying vec3 direction;
        void main() {
          direction = normalize(position);
          gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
        }`,
      fragmentShader: `
        uniform vec3 sun;
        varying vec3 direction;
        void main() {
          vec3 d = normalize(direction);
          float up = clamp(d.y, 0.0, 1.0);
          vec3 zenith = vec3(0.03, 0.1, 0.26);
          vec3 high = vec3(0.1, 0.24, 0.42);
          vec3 low = vec3(0.5, 0.42, 0.38);
          vec3 color = mix(low, high, smoothstep(0.0, 0.32, up));
          color = mix(color, zenith, smoothstep(0.2, 0.8, up));
          // Towards where the sun is going down, the sky is gold.
          float toward = max(dot(normalize(vec3(d.x, 0.0, d.z)), normalize(vec3(sun.x, 0.0, sun.z))), 0.0);
          float band = 1.0 - smoothstep(0.0, 0.4, up);
          color += vec3(0.75, 0.42, 0.12) * pow(toward, 3.0) * band;
          color = mix(color, vec3(0.1, 0.16, 0.2), smoothstep(0.0, -0.06, d.y));
          gl_FragColor = vec4(color, 1.0);
        }`,
    }),
  );
}

function stars(random) {
  const count = 700;
  const positions = new Float32Array(count * 3);
  const seeds = new Float32Array(count);
  for (let i = 0; i < count; i++) {
    const turn = random() * Math.PI * 2;
    const lift = 0.1 + random() ** 1.5 * 1.3;
    positions.set([Math.cos(turn) * Math.cos(lift) * 380, Math.sin(lift) * 380, Math.sin(turn) * Math.cos(lift) * 380], i * 3);
    seeds[i] = random();
  }
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute("position", new THREE.BufferAttribute(positions, 3));
  geometry.setAttribute("seed", new THREE.BufferAttribute(seeds, 1));
  return new THREE.Points(
    geometry,
    new THREE.ShaderMaterial({
      transparent: true,
      depthWrite: false,
      fog: false,
      blending: THREE.AdditiveBlending,
      uniforms: { time: { value: 0 }, scale: { value: 1 } },
      vertexShader: `
        attribute float seed;
        uniform float time;
        uniform float scale;
        varying float shine;
        void main() {
          shine = (0.35 + 0.65 * seed) * (0.75 + 0.25 * sin(time * (0.6 + seed * 2.0) + seed * 60.0));
          gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
          gl_PointSize = (1.2 + seed * 2.0) * scale;
        }`,
      fragmentShader: `
        varying float shine;
        void main() {
          float d = length(gl_PointCoord - 0.5);
          gl_FragColor = vec4(vec3(0.85, 0.92, 1.0) * shine, smoothstep(0.5, 0.05, d));
        }`,
    }),
  );
}

// ── What grows ────────────────────────────────────────────────────────────────

/// A frond, as a picture: a rib with leaflets off it, on nothing.
function frondPicture() {
  const canvas = document.createElement("canvas");
  canvas.width = 256;
  canvas.height = 1024;
  const pen = canvas.getContext("2d");
  pen.lineCap = "round";
  for (let i = 0; i < 58; i++) {
    const along = i / 57;
    const y = 1004 - along * 968;
    const reach = (26 + 98 * Math.sin(Math.PI * (0.1 + along * 0.88)) ** 0.6) * (1 - along * 0.2);
    for (const side of [-1, 1]) {
      const shade = 104 + Math.round(52 * along) + (side > 0 ? 16 : 0) + (i % 2) * 10;
      pen.strokeStyle = `rgb(${Math.round(shade * 0.6)} ${shade} ${Math.round(shade * 0.34)})`;
      pen.lineWidth = 19 - along * 8;
      pen.beginPath();
      pen.moveTo(128, y);
      pen.quadraticCurveTo(128 + side * reach * 0.6, y - 30, 128 + side * reach, y - 22 + reach * 0.2);
      pen.stroke();
    }
  }
  pen.strokeStyle = "rgb(104 124 60)";
  pen.lineWidth = 7;
  pen.beginPath();
  pen.moveTo(128, 1020);
  pen.lineTo(128, 30);
  pen.stroke();
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  texture.anisotropy = 4;
  return texture;
}

/// One frond: a strip from its foot at the origin, arching over through
/// `droop` radians as it goes, its leaflets hanging off the rib.
function frond(length, width, droop) {
  const geometry = new THREE.PlaneGeometry(width, length, 2, 9);
  const at = geometry.attributes.position;
  const radius = length / droop;
  for (let i = 0; i < at.count; i++) {
    const along = at.getY(i) / length + 0.5;
    const off = Math.abs(at.getX(i));
    const bend = along * droop;
    at.setXYZ(i, at.getX(i), radius * Math.sin(bend) - off * 0.3 * Math.sin(bend), radius * (1 - Math.cos(bend)) + off * 0.3 * Math.cos(bend) * -1);
  }
  geometry.computeVertexNormals();
  return geometry;
}

/// A head of fronds about the origin, as one shape: `count` of them, the
/// first standing nearly up and the last hanging nearly down.
function crown(random, count, length, upright) {
  const fronds = [];
  const turn = new THREE.Matrix4();
  const tip = new THREE.Matrix4();
  for (let i = 0; i < count; i++) {
    const out = upright ? 0.15 + (i / count) * 0.75 : 0.25 + (i / count) * 1.25;
    const long = length * (0.75 + random() * 0.4);
    const piece = frond(long, long * 0.34, upright ? 0.7 + random() * 0.5 : 1.0 + random() * 0.7);
    piece.applyMatrix4(tip.makeRotationX(out));
    piece.applyMatrix4(turn.makeRotationY(i * 2.399963 + random() * 0.4));
    fronds.push(piece);
  }
  return mergeGeometries(fronds);
}

// ── The water ─────────────────────────────────────────────────────────────────

/// The pool's surface: what is over it, upside down and never still, on
/// water lit from under.
function water(ratio) {
  const pool = new Reflector(new THREE.PlaneGeometry(POOL.half * 2, POOL.far - POOL.near), {
    textureWidth: Math.round(innerWidth * ratio * 0.5),
    textureHeight: Math.round(innerHeight * ratio * 0.5),
    clipBias: 0.003,
    shader: {
      name: "PoolShader",
      uniforms: {
        color: { value: null },
        tDiffuse: { value: null },
        textureMatrix: { value: null },
        time: { value: 0 },
        beat: { value: 0 },
      },
      vertexShader: `
        uniform mat4 textureMatrix;
        varying vec4 mirrored;
        varying vec3 place;
        void main() {
          mirrored = textureMatrix * vec4(position, 1.0);
          place = (modelMatrix * vec4(position, 1.0)).xyz;
          gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
        }`,
      fragmentShader: `
        uniform vec3 color;
        uniform sampler2D tDiffuse;
        uniform float time;
        uniform float beat;
        varying vec4 mirrored;
        varying vec3 place;
        void main() {
          vec2 w = place.xz;
          float a = sin(w.x * 1.3 + time * 1.1) + sin(w.y * 1.7 - time * 0.9) + sin((w.x + w.y) * 0.9 + time * 0.7);
          float b = sin(w.x * 2.9 - time * 1.3) + sin(w.y * 2.3 + time * 1.6) + sin((w.x - w.y) * 1.1 - time * 0.5);
          vec4 uv = mirrored;
          uv.xy += vec2(a, b) * 0.009 * uv.w;
          vec3 above = texture2DProj(tDiffuse, uv).rgb;
          // Light from under, in the lines it draws on a pool's floor.
          float lines = pow(0.5 + 0.5 * sin(w.x * 2.6 + a * 1.4 + time * 0.6), 6.0) + pow(0.5 + 0.5 * sin(w.y * 2.2 + b * 1.4 - time * 0.5), 6.0);
          vec3 lit = color * (0.55 + 0.5 * lines + beat * 0.12);
          gl_FragColor = vec4(lit + above * 0.72, 1.0);
        }`,
    },
  });
  pool.material.uniforms.color.value = new THREE.Color(0.02, 0.2, 0.26);
  pool.rotation.x = -Math.PI / 2;
  pool.position.set(0, POOL.water, (POOL.near + POOL.far) / 2);
  return pool;
}

// ── Who dances ────────────────────────────────────────────────────────────────

// A dancer is somebody in a costume. The costume is a model whose bodies
// are each named for the bone they hang from (`BONE__PART`). The somebody
// is the same for all: a body (`body.glb`), skin over a skeleton, which
// dances as somebody once danced (`site/craft/body.py`), in the colours
// `WEAR` has for each dancer.

// Which bone of the body a costume's bone is. The two do not
// stand alike: a costume is drawn about arms that hang and legs that are
// straight under the hips, and the body rests with its arms held out. So
// a limb's bodies are laid along the body's bone: `lay` names the two
// joints of `RIG` the bone runs between in the costume, and the two bones
// of the body it runs between there. What has no `lay` stands in the body
// where it does in the costume.
const BODY_BONES = { hips: { bone: "pelvis" }, chest: { bone: "spine_03" }, head: { bone: "Head" } };
for (const s of "lr") {
  Object.assign(BODY_BONES, {
    [`arm_${s}`]: { bone: `upperarm_${s}`, lay: [`arm_${s}`, `fore_${s}`, `upperarm_${s}`, `lowerarm_${s}`] },
    [`fore_${s}`]: { bone: `lowerarm_${s}`, lay: [`fore_${s}`, `hand_${s}`, `lowerarm_${s}`, `hand_${s}`] },
    // A hand is laid as its forearm is, about the wrist.
    [`hand_${s}`]: { bone: `hand_${s}`, lay: [`fore_${s}`, `hand_${s}`, `lowerarm_${s}`, `hand_${s}`], about: 1 },
    [`leg_${s}`]: { bone: `thigh_${s}`, lay: [`leg_${s}`, `shin_${s}`, `thigh_${s}`, `calf_${s}`] },
    [`shin_${s}`]: { bone: `calf_${s}`, lay: [`shin_${s}`, `foot_${s}`, `calf_${s}`, `foot_${s}`] },
    [`foot_${s}`]: { bone: `foot_${s}` },
  });
}

/// The body, for one dancer: a copy with its own skeleton, each part in
/// the look `wear` has for it, or not drawn where it has none. Its dance
/// is `dance`, whose seconds are beats.
function skeleton(body, wear, dance) {
  const root = cloneSkinned(body.scene);
  root.updateMatrixWorld(true);
  const bones = {};
  const into = {};
  const place = (name) => root.getObjectByName(name).getWorldPosition(new THREE.Vector3());
  const joint = (name) => new THREE.Vector3().fromArray(RIG[name].at);
  for (const [name, { bone, lay, about = 0 }] of Object.entries(BODY_BONES)) {
    bones[name] = root.getObjectByName(bone);
    into[name] = bones[name].matrixWorld.clone().invert();
    if (!lay) continue;
    // From the costume to the body at rest: the bone's run turned onto
    // the body's, about the end the two are held together at.
    const [from, to, theirFrom, theirTo] = lay;
    const turn = new THREE.Quaternion().setFromUnitVectors(joint(to).sub(joint(from)).normalize(), place(theirTo).sub(place(theirFrom)).normalize());
    const held = [joint(about ? to : from), place(about ? theirTo : theirFrom)];
    const laid = new THREE.Matrix4().makeTranslation(held[1]).multiply(new THREE.Matrix4().makeRotationFromQuaternion(turn)).multiply(new THREE.Matrix4().makeTranslation(held[0].negate()));
    into[name].multiply(laid);
  }
  const skins = [];
  root.traverse((part) => {
    if (!part.isSkinnedMesh) return;
    const look = wear[part.name];
    if (!look) {
      part.visible = false;
      return;
    }
    part.material = new THREE.MeshStandardMaterial({ color: look.color, roughness: look.roughness, metalness: look.metallic });
    part.castShadow = part.receiveShadow = true;
    // It is where its bones are, not where it was drawn: whether it is
    // in view cannot be told from its shape at rest.
    part.frustumCulled = false;
    skins.push(part);
  });
  const mixer = new THREE.AnimationMixer(root);
  mixer.clipAction(dance).play();
  return { root, bones, into, mixer, skins };
}

/// A dancer out of a costume and a skeleton: the costume's bodies, each
/// put on the bone it is named for. The bodies of a bone that are of one
/// look are drawn as one.
function dancer(model, { root, bones, into: ways, mixer, skins }) {
  model.updateMatrixWorld(true);
  const pieces = new Map();
  const spot = new THREE.Vector3();
  const upright = new THREE.Matrix3();
  const into = new THREE.Matrix4();
  model.traverse((part) => {
    if (!part.isMesh) return;
    const bone = part.name.split("__")[0];
    if (!bones[bone]) throw new Error(`${part.name} hangs from no bone of this dancer`);
    into.copy(ways[bone]).multiply(part.matrixWorld);
    upright.getNormalMatrix(into);
    // The model's numbers are packed small; these are plain ones, in the
    // bone's own space.
    const { position, normal } = part.geometry.attributes;
    const places = new Float32Array(position.count * 3);
    const normals = new Float32Array(position.count * 3);
    for (let i = 0; i < position.count; i++) {
      spot.fromBufferAttribute(position, i).applyMatrix4(into).toArray(places, i * 3);
      spot.fromBufferAttribute(normal, i).applyMatrix3(upright).normalize().toArray(normals, i * 3);
    }
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute("position", new THREE.BufferAttribute(places, 3));
    geometry.setAttribute("normal", new THREE.BufferAttribute(normals, 3));
    geometry.setIndex(Array.from(part.geometry.index.array));
    const key = `${bone} ${part.material.name}`;
    if (!pieces.has(key)) pieces.set(key, { bone, material: part.material, shapes: [] });
    pieces.get(key).shapes.push(geometry);
  });
  const glows = {};
  for (const { bone, material, shapes } of pieces.values()) {
    const mesh = new THREE.Mesh(mergeGeometries(shapes), material);
    mesh.castShadow = mesh.receiveShadow = true;
    bones[bone].add(mesh);
    if (material.name.startsWith("glow_")) {
      material.emissive = material.color.clone();
      material.emissiveIntensity = 1.0;
      mesh.castShadow = false;
      glows[material.name] = material;
    }
  }
  // Where something of the scene's can be put on a bone, by where it
  // would be in the costume as that is drawn.
  const frames = {};
  const frame = (bone) => {
    if (!frames[bone]) {
      frames[bone] = new THREE.Group();
      frames[bone].applyMatrix4(ways[bone]);
      bones[bone].add(frames[bone]);
    }
    return frames[bone];
  };
  return { root, frame, glows, mixer, skins };
}

/// Put a dancer in the pose their dance has for `beats`.
function danceAt(who, beats) {
  who.mixer.setTime(beats);
  who.root.rotation.y = who.turn;
}

// ── The scene ─────────────────────────────────────────────────────────────────

export async function start(stage) {
  const canvas = document.createElement("canvas");
  canvas.setAttribute("aria-hidden", "true");
  const renderer = new THREE.WebGLRenderer({ canvas, antialias: false, powerPreference: "high-performance" });
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  renderer.toneMappingExposure = 1.05;
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = THREE.PCFShadowMap;
  const ratio = Math.min(devicePixelRatio, 1.75);

  const random = seeded(1986);
  const scene = new THREE.Scene();
  scene.fog = new THREE.FogExp2(0x3c5560, 0.011);
  const camera = new THREE.PerspectiveCamera(38, 1, 0.1, 900);

  const dome = sky();
  const night = stars(random);
  scene.add(dome, night);
  // What shiny things reflect is the sky itself.
  const pmrem = new THREE.PMREMGenerator(renderer);
  const above = new THREE.Scene();
  above.add(dome.clone());
  scene.environment = pmrem.fromScene(above, 0, 1, 500).texture;
  scene.environmentIntensity = 1.1;
  pmrem.dispose();

  const moon = new THREE.Mesh(new THREE.CircleGeometry(7, 40), new THREE.MeshBasicMaterial({ color: new THREE.Color(1.1, 1.08, 1.0), fog: false }));
  moon.position.set(105, 118, -300);
  moon.lookAt(0, 0, 0);
  scene.add(moon);

  // The last of the sun, low and from the left; the moon's cool light
  // from behind on the right; and the sky's own, from everywhere.
  const sun = new THREE.DirectionalLight(0xffc98f, 3.3);
  sun.position.set(-17, 9, 9);
  sun.castShadow = true;
  sun.shadow.mapSize.set(2048, 2048);
  sun.shadow.bias = -0.0004;
  sun.shadow.normalBias = 0.04;
  Object.assign(sun.shadow.camera, { left: -20, right: 20, top: 16, bottom: -16, near: 1, far: 70 });
  const moonlight = new THREE.DirectionalLight(0x8fb4ff, 0.8);
  moonlight.position.set(12, 10, -12);
  scene.add(sun, moonlight, new THREE.HemisphereLight(0x9cc0e8, 0x5a4a36, 1.45));

  // ── The props ──
  const loader = new GLTFLoader().setMeshoptDecoder(MeshoptDecoder);
  const textures = new THREE.TextureLoader();
  const names = ["gazebo", "screen", "booth", "speaker", "trunk", "body", ...new Set(Object.values(DANCERS).map(({ model }) => model))];
  const [stone, bumps, ...loaded] = await Promise.all([
    textures.loadAsync(new URL("tex/stone_color.webp", ASSETS).href),
    textures.loadAsync(new URL("tex/stone_normal.webp", ASSETS).href),
    ...names.map((name) => loader.loadAsync(new URL(`models/${name}.glb`, ASSETS).href)),
  ]);
  const models = Object.fromEntries(names.map((name, i) => [name, loaded[i].scene]));
  const body = loaded[names.indexOf("body")];
  const shining = [];
  for (const name of ["gazebo", "screen", "booth", "speaker", "trunk"]) {
    models[name].traverse((part) => {
      if (!part.isMesh) return;
      part.castShadow = part.receiveShadow = true;
      if (part.material.name.startsWith("glow_")) {
        part.material.emissive = part.material.color.clone();
        part.material.emissiveIntensity = 2.4;
        shining.push(part.material);
      }
    });
  }

  function place(model, [x, y, z], turn = 0, size = 1) {
    model.position.set(x, y, z);
    model.rotation.y = turn;
    model.scale.setScalar(size);
    scene.add(model);
    return model;
  }
  const gazebo = place(models.gazebo, PLACES.gazebo.at);
  const stand = place(models.screen, PLACES.screen.at);
  place(models.booth, PLACES.booth.at);
  const speakers = [place(models.speaker, PLACES.speaker0.at, PLACES.speaker0.turn), place(models.speaker.clone(), PLACES.speaker1.at, PLACES.speaker1.turn)];

  // ── The ground: a stone deck, the gazebo's floor and its steps, and
  // the pool's edge ──
  for (const texture of [stone, bumps]) {
    texture.wrapS = texture.wrapT = THREE.RepeatWrapping;
    texture.anisotropy = 8;
  }
  stone.colorSpace = THREE.SRGBColorSpace;
  function paved(wide, deep, tint) {
    const [color, normal] = [stone.clone(), bumps.clone()];
    for (const texture of [color, normal]) texture.repeat.set(wide / 2.4, deep / 2.4);
    return new THREE.MeshStandardMaterial({ map: color, normalMap: normal, roughness: 0.82, color: tint });
  }
  function slab(wide, tall, deep, [x, top, z], tint = 0xb8a98f) {
    const block = new THREE.Mesh(new THREE.BoxGeometry(wide, tall, deep), paved(wide, deep, tint));
    block.position.set(x, top - tall / 2, z);
    block.receiveShadow = true;
    block.castShadow = tall > 0.1;
    scene.add(block);
    return block;
  }
  slab(140, 1, 70 + POOL.near, [0, 0, (POOL.near - 70) / 2]);
  for (const side of [-1, 1]) slab(70 - POOL.half, 1, POOL.far - POOL.near, [side * (POOL.half + (70 - POOL.half) / 2), 0, (POOL.near + POOL.far) / 2]);
  slab(13.6, FLOOR, 7.2, [0, FLOOR, -3.6], 0xc7b592);
  slab(13.6, 0.28, 0.5, [0, 0.28, 0.25], 0xc7b592);
  slab(13.6, 0.14, 0.5, [0, 0.14, 0.75], 0xc7b592);
  // The coping: a pale lip along the water.
  slab(POOL.half * 2 + 1.2, 0.07, 0.6, [0, 0.07, POOL.near - 0.2], 0xe9dcc0);
  for (const side of [-1, 1]) slab(0.6, 0.07, POOL.far - POOL.near, [side * (POOL.half + 0.2), 0.07, (POOL.near + POOL.far) / 2], 0xe9dcc0);
  const pool = water(ratio);
  scene.add(pool);
  const poolLights = [-7, 7].map((x) => {
    const light = new THREE.PointLight(0x4fe3d2, 26, 16, 1.7);
    light.position.set(x, 0.5, POOL.near + 0.6);
    scene.add(light);
    return light;
  });

  // ── What grows: palms, and under them whatever fills the gaps ──
  const leafMap = frondPicture();
  const leaves = [0xb9d48a, 0x9fc47a, 0xd2cf86].map((color) => new THREE.MeshStandardMaterial({ map: leafMap, alphaTest: 0.45, side: THREE.DoubleSide, roughness: 0.75, color }));
  const heads = [crown(random, 26, 3.6, false), crown(random, 23, 3.2, false), crown(random, 29, 4.0, false)];
  const palms = PALMS.map(([x, z, size, turn], i) => {
    const trunk = place(i ? models.trunk.clone() : models.trunk, [x, 0, z], turn, size);
    const head = new THREE.Mesh(heads[i % heads.length], leaves[i % leaves.length]);
    head.castShadow = true;
    head.position.set(0.16, 5.55, 0);
    head.rotation.y = random() * 6.283;
    trunk.add(head);
    return head;
  });
  const tuft = crown(random, 15, 2.1, true);
  const BUSHES = 120;
  const bushes = new THREE.InstancedMesh(tuft, leaves[1], BUSHES);
  bushes.castShadow = true;
  const matrix = new THREE.Matrix4();
  const turnBy = new THREE.Quaternion();
  const upAxis = new THREE.Vector3(0, 1, 0);
  const sizeBy = new THREE.Vector3();
  for (let i = 0; i < BUSHES; i++) {
    // Round the back of the gazebo and down both its sides, thinning out.
    const along = i / (BUSHES - 1);
    const angle = Math.PI * (1.02 + along * 0.96);
    const reach = 8.4 + random() ** 1.6 * 11 + Math.abs(Math.cos(angle)) * 3.5;
    const size = 0.9 + random() * 1.3;
    matrix.compose(new THREE.Vector3(Math.cos(angle) * reach, 0, Math.sin(angle) * reach * 0.62 - 3.5), turnBy.setFromAxisAngle(upAxis, random() * 6.283), sizeBy.set(size, size * (0.8 + random() * 0.5), size));
    bushes.setMatrixAt(i, matrix);
  }
  scene.add(bushes);

  // ── Light: bulbs strung along the gazebo, lamps under its roof, and
  // three that sweep the deck ──
  const bulbs = new THREE.InstancedMesh(new THREE.SphereGeometry(0.055, 10, 8), new THREE.MeshBasicMaterial({ color: new THREE.Color(3.2, 2.2, 1.0), fog: false }), 46);
  for (let i = 0; i < 46; i++) {
    const along = i / 45;
    const span = (along * 4) % 1;
    matrix.makeTranslation(-5.4 + along * 10.8, FLOOR + 3.02 - 0.42 * 4 * span * (1 - span) * 0.5, PLACES.gazebo.at[2] + 1.92);
    bulbs.setMatrixAt(i, matrix);
  }
  scene.add(bulbs);
  for (const x of [-3.9, 0, 3.9]) {
    const lamp = new THREE.PointLight(0xffc27a, 16, 9, 1.8);
    lamp.position.set(x, FLOOR + 2.7, PLACES.gazebo.at[2] + 0.4);
    scene.add(lamp);
  }
  const beamShape = new THREE.ConeGeometry(1, 1, 24, 1, true).translate(0, -0.5, 0);
  const sweeps = [[-3.4, TEAL], [0, PINK], [3.4, GOLD]].map(([x, color], i) => {
    const lamp = new THREE.SpotLight(color, 60, 20, 0.3, 0.6, 1.4);
    lamp.position.set(x, FLOOR + 3.6, PLACES.gazebo.at[2] + 2.2);
    scene.add(lamp, lamp.target);
    const beam = new THREE.Mesh(beamShape, new THREE.MeshBasicMaterial({ color: color.clone().multiplyScalar(0.5), transparent: true, opacity: 0.1, depthWrite: false, side: THREE.DoubleSide, blending: THREE.AdditiveBlending, fog: false }));
    beam.position.copy(lamp.position);
    scene.add(beam);
    return { lamp, beam, phase: i * 2.1 };
  });

  // ── The screen, and the light off it ──
  const pictures = await Promise.all(
    ["screenshot_applet.png", "screenshot_standalone.png"].map((name) => textures.loadAsync(new URL(name, ASSETS).href).then((texture) => texture.image, () => null)),
  );
  const show = billboard(pictures);
  show.face.position.set(0, 3.2, 0.075);
  stand.add(show.face);
  const glow = new THREE.PointLight(0x9fd8ff, 16, 11, 1.8);
  glow.position.set(0, FLOOR + 3.0, -0.6);
  scene.add(glow);

  // ── The dancers ──
  const dancers = {};
  for (const [id, { model, at, turn }] of Object.entries(DANCERS)) {
    const dance = body.animations.find(({ name }) => name === model);
    const made = dancer(models[model], skeleton(body, WEAR[model], dance));
    made.root.position.fromArray(at);
    made.root.rotation.y = turn;
    made.turn = made.faces = turn;
    // Where they dance, where they are, and where they are going: they
    // make way for whoever is gone up to (see `part`).
    made.home = new THREE.Vector3().fromArray(at);
    made.at = made.home.clone();
    made.goal = made.home.clone();
    scene.add(made.root);
    dancers[id] = made;
    // As they are on the first beat: what is measured of a dancer below
    // is measured of them dancing. Skin is where its bones were when it
    // was last drawn, so the bones are told.
    danceAt(made, 0);
    made.root.updateMatrixWorld(true);
    for (const skin of made.skins) {
      skin.skeleton.update();
      skin.computeBoundingBox();
    }
  }
  // The robot's chest is a spectrum: bars standing in the well cut for them.
  const BARS = 8;
  const bars = Array.from({ length: BARS }, (_, i) => {
    const bar = new THREE.Mesh(new THREE.BoxGeometry(0.034, 1, 0.012).translate(0, 0.5, 0), new THREE.MeshBasicMaterial({ color: TEAL.clone().lerp(GOLD, i / (BARS - 1)).multiplyScalar(2.2) }));
    bar.position.set(-0.168 + i * 0.048, 1.3 - 0.14, 0.128);
    dancers.visualizer.frame("chest").add(bar);
    return bar;
  });
  const levels = new Float32Array(32);
  // The line being sung, over the microphone's head.
  const sung = (() => {
    const label = document.createElement("canvas");
    label.width = 512;
    label.height = 96;
    const texture = new THREE.CanvasTexture(label);
    texture.colorSpace = THREE.SRGBColorSpace;
    const sprite = new THREE.Sprite(new THREE.SpriteMaterial({ map: texture, transparent: true, depthWrite: false, fog: false }));
    sprite.scale.set(2.2, 0.41, 1);
    sprite.position.set(0, 2.42, 0);
    dancers.lyrics.root.add(sprite);
    let said = -1;
    return (line, text) => {
      // Sung to everybody, or to whoever came up to listen: not over
      // somebody else's shoulder.
      sprite.visible = !selected || selected === "lyrics";
      if (line === said) return;
      said = line;
      const pen = label.getContext("2d");
      pen.clearRect(0, 0, 512, 96);
      pen.font = "italic 600 40px system-ui, sans-serif";
      pen.textAlign = "center";
      pen.textBaseline = "middle";
      pen.fillStyle = "#ffe9a8";
      pen.fillText(text, 256, 50);
      texture.needsUpdate = true;
    };
  })();

  // ── What drifts: notes off the speakers, and things afloat ──
  const noteMap = (() => {
    const picture = document.createElement("canvas");
    picture.width = picture.height = 128;
    const pen = picture.getContext("2d");
    pen.fillStyle = pen.strokeStyle = "#fff";
    pen.lineWidth = 9;
    pen.lineCap = "round";
    for (const x of [34, 84]) {
      pen.beginPath();
      pen.ellipse(x, 96, 18, 13, -0.4, 0, Math.PI * 2);
      pen.fill();
      pen.beginPath();
      pen.moveTo(x + 15, 92);
      pen.lineTo(x + 15, 26);
      pen.stroke();
    }
    pen.lineWidth = 15;
    pen.beginPath();
    pen.moveTo(49, 30);
    pen.lineTo(99, 30);
    pen.stroke();
    const texture = new THREE.CanvasTexture(picture);
    texture.colorSpace = THREE.SRGBColorSpace;
    return texture;
  })();
  const NOTES = 22;
  const notes = new THREE.InstancedMesh(new THREE.PlaneGeometry(0.42, 0.42), new THREE.MeshBasicMaterial({ map: noteMap, transparent: true, depthWrite: false, fog: false, side: THREE.DoubleSide }), NOTES);
  notes.frustumCulled = false;
  const tints = [TEAL.clone().multiplyScalar(1.6), GOLD.clone().multiplyScalar(1.7), PINK.clone().multiplyScalar(1.5), new THREE.Color(1.5, 1.5, 1.5)];
  const rising = Array.from({ length: NOTES }, (_, i) => ({ start: random() * 9, life: 6 + random() * 5, side: i % 2 ? 1 : -1, drift: random() - 0.5, spin: random() * 6 }));
  rising.forEach((_, i) => notes.setColorAt(i, tints[i % tints.length]));
  scene.add(notes);

  const ring = new THREE.Mesh(new THREE.TorusGeometry(0.62, 0.22, 14, 36).rotateX(Math.PI / 2), new THREE.MeshStandardMaterial({ color: 0xff5fa8, roughness: 0.3 }));
  const ball = new THREE.Mesh(new THREE.SphereGeometry(0.3, 24, 16), new THREE.MeshStandardMaterial({ color: 0xf2e8c8, roughness: 0.35 }));
  const band = new THREE.Mesh(new THREE.TorusGeometry(0.3, 0.035, 8, 32), new THREE.MeshStandardMaterial({ color: 0x5fd4c4, roughness: 0.35 }));
  ball.add(band);
  for (const floating of [ring, ball]) floating.castShadow = true;
  scene.add(ring, ball);

  // ── Going up to things ──
  const articles = [...document.querySelectorAll("[data-subject]")].filter((article) => dancers[article.dataset.subject]);
  const order = articles.map((article) => article.dataset.subject);
  const titles = Object.fromEntries(articles.map((article) => [article.dataset.subject, article.dataset.title ?? article.querySelector("h3").textContent]));
  const hits = [];
  const marks = {};
  const tops = {};
  for (const id of order) {
    const who = dancers[id];
    const box = new THREE.Box3().setFromObject(who.root).expandByScalar(0.2);
    const proxy = new THREE.Mesh(new THREE.BoxGeometry(...box.getSize(new THREE.Vector3()).toArray()), new THREE.MeshBasicMaterial({ visible: false }));
    // What the pointer can be on: a box about the dancer, which goes
    // where they go, and the top of it, where their name is said.
    who.reach = box.getCenter(new THREE.Vector3()).sub(who.home);
    who.tall = box.max.y - who.home.y;
    proxy.userData.subject = id;
    who.proxy = proxy;
    hits.push(proxy);
    tops[id] = new THREE.Vector3();
    const mark = new THREE.Mesh(
      new THREE.RingGeometry(0.68, 0.73, 64).rotateX(-Math.PI / 2),
      new THREE.MeshBasicMaterial({ color: TEAL.clone().multiplyScalar(1.4), transparent: true, opacity: 0.3, depthWrite: false, blending: THREE.AdditiveBlending }),
    );
    // The DJ's ring would be under the booth.
    mark.visible = id !== "player";
    scene.add(mark);
    marks[id] = mark;
  }

  const label = document.createElement("div");
  label.className = "stage-label";
  label.hidden = true;
  const tour = document.getElementById("tour");
  const tourBody = tour.querySelector(".tour-body");
  const tourCount = tour.querySelector(".tour-count");
  const strip = document.getElementById("tour-strip");
  stage.append(canvas, label);

  let selected = null;
  let hovered = null;
  const chips = {};
  for (const id of order) {
    const chip = document.createElement("button");
    chip.type = "button";
    chip.textContent = titles[id];
    chip.addEventListener("click", () => select(selected === id ? null : id));
    strip.append(chip);
    chips[id] = chip;
  }
  strip.hidden = false;

  const goal = { from: HOME.from.clone(), look: HOME.look.clone() };
  const eye = { from: HOME.from.clone(), look: HOME.look.clone() };
  let aspect = 1;
  function home() {
    // A narrow window stands further back, to take the same party in.
    const back = THREE.MathUtils.clamp(1.7 / aspect, 1, 2.2);
    goal.from.set(HOME.from.x, HOME.from.y + (back - 1) * 2.6, HOME.from.z + (back - 1) * 12);
    goal.look.copy(HOME.look);
  }

  const away = new THREE.Vector3();
  const chest = new THREE.Vector3();
  function select(id) {
    selected = id;
    for (const [other, chip] of Object.entries(chips)) chip.setAttribute("aria-pressed", String(other === id));
    tour.hidden = !id;
    stage.classList.toggle("touring", Boolean(id));
    show.about(id, id ? titles[id] : "");
    // Whoever is gone up to steps out in front of the rest, by the
    // water; everybody else is where they dance.
    for (const [other, who] of Object.entries(dancers)) who.goal.copy(other === id && id !== "player" ? SPOT : who.home);
    if (!id) {
      home();
      return;
    }
    const back = THREE.MathUtils.clamp(1.5 / aspect, 1, 1.8);
    if (id === "player") {
      // From over the dancers' heads.
      goal.from.set(0.9, FLOOR + 3.0, 8.6 + 3 * (back - 1));
      goal.look.set(0, FLOOR + 2.0, -1.6);
    } else {
      // From over the water: the dancer near, and what the screen says
      // of them beyond, over their head.
      chest.copy(SPOT).setY(1.3);
      away.subVectors(chest, SCREEN_AT).setY(0).normalize();
      goal.from.copy(chest).addScaledVector(away, 6.2 * back).setY(1.6);
      goal.look.lerpVectors(chest, SCREEN_AT, 0.2);
    }
    tourBody.replaceChildren(...articles.find((article) => article.dataset.subject === id).cloneNode(true).childNodes);
    tourCount.textContent = `${order.indexOf(id) + 1} / ${order.length}`;
  }
  function step(by) {
    const at = selected ? order.indexOf(selected) : by > 0 ? -1 : 0;
    select(order[(at + by + order.length) % order.length]);
  }
  tour.querySelector(".tour-close").addEventListener("click", () => select(null));
  for (const button of tour.querySelectorAll("[data-step]")) button.addEventListener("click", () => step(Number(button.dataset.step)));
  addEventListener("keydown", (event) => {
    if (!selected || !running || event.target.closest?.("input, textarea, select")) return;
    if (event.key === "Escape") select(null);
    else if (event.key === "ArrowRight") step(1);
    else if (event.key === "ArrowLeft") step(-1);
  });

  const pointer = new THREE.Vector2(0, 0);
  // Seconds the scene has run for, as of the frame last drawn.
  let now = 0;
  let over = false;
  let moved = 0;
  const ray = new THREE.Raycaster();
  function aim(event) {
    const box = canvas.getBoundingClientRect();
    pointer.set(((event.clientX - box.left) / box.width) * 2 - 1, -((event.clientY - box.top) / box.height) * 2 + 1);
  }
  canvas.addEventListener("pointermove", (event) => {
    aim(event);
    over = true;
    moved = now;
  });
  canvas.addEventListener("pointerleave", () => {
    over = false;
    hovered = null;
  });
  function under() {
    ray.setFromCamera(pointer, camera);
    return ray.intersectObjects(hits, false)[0]?.object.userData.subject ?? null;
  }
  canvas.addEventListener("click", (event) => {
    aim(event);
    const id = under();
    select(id === selected ? null : id);
  });

  // ── Drawing it ──
  const target = new THREE.WebGLRenderTarget(1, 1, { type: THREE.HalfFloatType, samples: 4 });
  const composer = new EffectComposer(renderer, target);
  const bloom = new UnrealBloomPass(new THREE.Vector2(1, 1), 0.2, 0.5, 1.1);
  composer.addPass(new RenderPass(scene, camera));
  composer.addPass(bloom);
  composer.addPass(new OutputPass());

  function resize() {
    const wide = Math.max(1, stage.clientWidth);
    const tall = Math.max(1, stage.clientHeight);
    aspect = wide / tall;
    renderer.setPixelRatio(ratio);
    renderer.setSize(wide, tall, false);
    composer.setPixelRatio(ratio);
    composer.setSize(wide, tall);
    pool.getRenderTarget().setSize(Math.round(wide * ratio * 0.5), Math.round(tall * ratio * 0.5));
    camera.aspect = aspect;
    camera.updateProjectionMatrix();
    night.material.uniforms.scale.value = ratio * Math.max(1, tall / 900);
    if (selected) select(selected);
    else home();
  }
  new ResizeObserver(resize).observe(stage);

  const timer = new THREE.Timer();
  timer.connect(document);
  const facing = new THREE.Matrix4();
  const spot = new THREE.Vector3();
  const spin = new THREE.Matrix4();
  const projected = new THREE.Vector3();
  // How far what is looked at is put off the middle of the picture, as a
  // share of its width and height: out from under the words about it.
  const aside = new THREE.Vector2();
  const asideGoal = new THREE.Vector2();
  const narrow = matchMedia("(max-width: 56rem)");
  const lookAt = new THREE.Vector3();

  function frame() {
    timer.update();
    const dt = Math.min(timer.getDelta(), 0.1);
    now = timer.getElapsed();
    const beats = (now * BPM) / 60;
    const kick = (1 - (beats % 1)) ** 3;
    spectrum(beats, levels.length, levels);

    // The camera eases to where it is going, and leans with the pointer.
    const ease = 1 - Math.exp(-dt * 2.4);
    eye.from.lerp(goal.from, ease);
    eye.look.lerp(goal.look, ease);
    const lean = selected ? 0.25 : 1;
    camera.position.set(eye.from.x + pointer.x * 1.1 * lean + Math.sin(now * 0.11) * 0.3, eye.from.y + pointer.y * 0.3 * lean + Math.sin(now * 0.17) * 0.06, eye.from.z);
    camera.lookAt(lookAt.copy(eye.look));
    // The words about a subject are on the right, or on a narrow screen
    // at the bottom: the subject goes to the middle of what is left. With
    // nobody gone up to, the page's own words are on the left.
    asideGoal.set(selected ? (narrow.matches ? 0 : 0.14) : narrow.matches ? 0 : -0.16, selected ? (narrow.matches ? 0.2 : 0.13) : 0);
    aside.lerp(asideGoal, ease);
    const [wide, tall] = [stage.clientWidth, stage.clientHeight];
    camera.setViewOffset(wide, tall, aside.x * wide, aside.y * tall, wide, tall);

    night.material.uniforms.time.value = now;
    pool.material.uniforms.time.value = now;
    pool.material.uniforms.beat.value = kick;
    for (const light of poolLights) light.intensity = 22 + kick * 9;

    // Everybody dances, each their own way, to the one beat.
    for (const [id, who] of Object.entries(dancers)) {
      danceAt(who, beats);
      who.at.lerp(who.goal, 1 - Math.exp(-dt * 3.2));
      // Out in front, they face whoever came up to them.
      who.turn += ((id === selected ? 0 : who.faces) - who.turn) * Math.min(1, dt * 4);
      who.root.position.copy(who.at);
      if (!who.proxy) continue;
      who.proxy.position.addVectors(who.at, who.reach);
      who.proxy.updateMatrixWorld();
      tops[id].set(who.at.x, who.at.y + who.tall, who.at.z);
      marks[id].position.set(who.at.x, who.at.y + 0.03, who.at.z);
    }
    bars.forEach((bar, i) => bar.scale.setY(0.03 + levels[i * 2] * 0.26));
    const line = Math.floor(beats / 4) % show.lines.length;
    sung(line, show.lines[line]);
    const tv = dancers.videos.glows.glow_tv;
    if (tv) tv.emissive.setHSL((now * 0.07) % 1, 0.7, 0.55);
    const flame = dancers.instant.glows.glow_flame;
    if (flame) flame.emissiveIntensity = 2.4 + Math.sin(now * 37) * 0.9 + kick * 1.5;
    for (const material of shining) material.emissiveIntensity = 1.6 + kick * 2.2;
    for (const [i, speaker] of speakers.entries()) speaker.scale.set(1 + kick * 0.02, 1 + levels[i] * 0.035, 1 + kick * 0.02);

    // The palms in what wind there is.
    palms.forEach((head, i) => {
      head.rotation.x = Math.sin(now * 0.5 + i * 1.7) * 0.035;
      head.rotation.z = Math.sin(now * 0.37 + i * 2.3) * 0.045;
    });

    // The lamps sweep the deck, and stop on whoever is gone up to.
    sweeps.forEach(({ lamp, beam, phase }, i) => {
      if (selected && selected !== "player" && i === 1) spot.copy(dancers[selected].at);
      else spot.set(Math.sin(now * 0.31 + phase) * 4.6, 0, 4.4 + Math.sin(now * 0.47 + phase * 1.7) * 1.8);
      lamp.target.position.lerp(spot, Math.min(1, dt * 3));
      lamp.intensity = 46 + kick * 34;
      beam.lookAt(lamp.target.position);
      beam.rotateX(-Math.PI / 2);
      const reach = beam.position.distanceTo(lamp.target.position);
      beam.scale.set(reach * 0.3, reach, reach * 0.3);
      beam.material.opacity = 0.07 + kick * 0.06;
    });

    // Notes off the speakers, each facing whoever looks.
    facing.extractRotation(camera.matrixWorld);
    rising.forEach((note, i) => {
      const age = ((now + note.start) % note.life) / note.life;
      const from = speakers[note.side > 0 ? 1 : 0].position;
      spot.set(from.x + note.side * age * (2.5 + note.drift * 4) + Math.sin(now * 0.9 + note.spin) * 0.35, from.y + 1.5 + age * 4.6, from.z + 0.5 + age * (3 + note.drift * 5));
      const size = Math.sin(Math.PI * Math.min(1, age * 1.15)) ** 0.6;
      notes.setMatrixAt(i, age > 0.87 ? NOWHERE : spin.copy(facing).multiply(matrix.makeRotationZ(Math.sin(now * 1.3 + note.spin) * 0.5)).scale(sizeBy.setScalar(size)).setPosition(spot));
    });
    notes.instanceMatrix.needsUpdate = true;

    // What is afloat goes where the water takes it.
    ring.position.set(-6.2 + Math.sin(now * 0.09) * 1.4, POOL.water + 0.1 + Math.sin(now * 1.1) * 0.02, POOL.near + 1.9 + Math.cos(now * 0.07) * 0.6);
    ring.rotation.set(Math.sin(now * 0.9) * 0.05, now * 0.12, Math.cos(now * 0.8) * 0.05);
    ball.position.set(6.4 + Math.cos(now * 0.08) * 1.2, POOL.water + 0.17 + Math.sin(now * 1.3 + 1) * 0.025, POOL.near + 1.5 + Math.sin(now * 0.1) * 0.5);
    ball.rotation.set(now * 0.2, now * 0.13, 0);

    show.draw(now, beats, levels);
    glow.color.lerp(show.tint, Math.min(1, dt * 2));
    glow.intensity = 13 + kick * 6;

    // What the pointer is on, said over it.
    hovered = over && now - moved < 8 ? under() : null;
    canvas.style.cursor = hovered ? "pointer" : "";
    const named = hovered && hovered !== selected ? hovered : null;
    label.hidden = !named;
    if (named) {
      projected.copy(tops[named]).project(camera);
      label.textContent = titles[named];
      label.style.transform = `translate(-50%, -100%) translate(${((projected.x + 1) / 2) * stage.clientWidth}px, ${((1 - projected.y) / 2) * stage.clientHeight - 12}px)`;
    }
    for (const [id, mark] of Object.entries(marks)) {
      const strength = id === selected ? 0.95 : id === hovered ? 0.8 : 0.2 + 0.12 * kick;
      mark.material.opacity += (strength - mark.material.opacity) * Math.min(1, dt * 6);
    }

    composer.render(dt);
  }

  // Only drawn while it is the scene's page and the scene is in view.
  let wanted = false;
  let visible = true;
  let running = false;
  function update() {
    const run = wanted && visible && !document.hidden;
    if (run === running) return;
    running = run;
    renderer.setAnimationLoop(run ? frame : null);
  }
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    update();
  }).observe(stage);
  document.addEventListener("visibilitychange", update);

  resize();
  eye.from.copy(goal.from);
  eye.look.copy(goal.look);
  // `?see=lyrics` opens on a subject.
  const see = new URLSearchParams(location.search).get("see");
  if (order.includes(see)) {
    select(see);
    eye.from.copy(goal.from);
    eye.look.copy(goal.look);
    aside.copy(asideGoal.set(narrow.matches ? 0 : 0.14, narrow.matches ? 0.2 : 0.13));
    for (const who of Object.values(dancers)) who.at.copy(who.goal);
  }
  frame();
  document.documentElement.classList.add("scene-ready");

  // The gazebo is only stood there; nothing about it moves.
  gazebo.matrixAutoUpdate = false;
  gazebo.updateMatrix();

  return {
    pause() {
      wanted = false;
      update();
    },
    resume() {
      wanted = true;
      update();
    },
  };
}
