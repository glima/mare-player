// SPDX-License-Identifier: GPL-3.0-only
// What the screen behind the DJ shows: what is playing, while nobody is
// gone up to; and once somebody is, a drawing of what they stand for, under
// the title the page gives it. Drawings, not pictures of the real thing,
// but for the player's own two faces, which are its screenshots.

import * as THREE from "three";

const W = 960;
const H = 540;
const NIGHT = "#070d22";
const NAVY = "#13214a";
const SEA = "#61a2cb";
const TEAL = "#5fd4c4";
const GOLD = "#ddc371";
const INK = "#e8edf7";
const MUTED = "#9fb0cc";
const FONT = 'system-ui, "Fira Sans", sans-serif';

// What the microphone sings, a line every four beats. Nobody's song.
const LINES = ["the tide comes in", "and the night is ours", "every wave a little louder", "we go riding the tide"];

// The colour of the light each drawing throws on whoever stands near.
const TINTS = {
  "": 0x9fd8ff, player: 0xbfd6ff, hires: 0xffd98a, videos: 0xc9a2ff, gapless: 0x8ff0e0, visualizer: 0x7fe8d8,
  lyrics: 0xffc9a0, discovery: 0x9fc4ff, library: 0xff9fc8, mpris: 0x9ff0e4, instant: 0xffe08a,
};

export function billboard(pictures) {
  const canvas = document.createElement("canvas");
  canvas.width = W;
  canvas.height = H;
  const pen = canvas.getContext("2d");
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  texture.anisotropy = 4;
  const face = new THREE.Mesh(new THREE.PlaneGeometry(4.0, 2.25), new THREE.MeshBasicMaterial({ map: texture, color: new THREE.Color(1.3, 1.3, 1.3), fog: false }));
  const tint = new THREE.Color(TINTS[""]);
  let subject = "";
  let title = "";
  let since = 0;
  let last = -1;

  function box(x, y, wide, tall, radius, fill) {
    pen.fillStyle = fill;
    pen.beginPath();
    pen.roundRect(x, y, wide, tall, radius);
    pen.fill();
  }
  function say(text, x, y, size, fill = INK, weight = 700, align = "left") {
    pen.font = `${weight} ${size}px ${FONT}`;
    pen.textAlign = align;
    pen.textBaseline = "alphabetic";
    pen.fillStyle = fill;
    pen.fillText(text, x, y);
  }
  function shade(from, to, y0 = 0, y1 = H) {
    const fill = pen.createLinearGradient(0, y0, 0, y1);
    fill.addColorStop(0, from);
    fill.addColorStop(1, to);
    return fill;
  }
  /// The bars of a spectrum, standing on `foot`, low notes in the middle.
  function bars(levels, x, foot, wide, tall, count) {
    const each = wide / count;
    pen.fillStyle = shade(GOLD, TEAL, foot - tall, foot);
    for (let i = 0; i < count; i++) {
      const band = Math.abs(i - (count - 1) / 2) / ((count - 1) / 2);
      const level = levels[Math.min(levels.length - 1, Math.floor(band * (levels.length - 1)))];
      const high = Math.max(4, level * tall);
      pen.beginPath();
      pen.roundRect(x + i * each + each * 0.14, foot - high, each * 0.72, high, Math.min(6, each * 0.3));
      pen.fill();
    }
  }
  function tide(y, tall, now, fill, speed) {
    pen.fillStyle = fill;
    pen.beginPath();
    pen.moveTo(0, H);
    for (let x = 0; x <= W; x += 16) pen.lineTo(x, y + Math.sin(x * 0.012 + now * speed) * tall + Math.sin(x * 0.027 - now * speed * 1.4) * tall * 0.4);
    pen.lineTo(W, H);
    pen.fill();
  }
  function heading() {
    say(title.toUpperCase(), 44, 64, 30, GOLD, 800);
    say("MARÉ", W - 44, 64, 26, MUTED, 800, "right");
    box(44, 80, W - 88, 2, 1, "rgb(255 255 255 / 0.14)");
  }
  function cover(image, x, y, wide, tall) {
    if (!image) return box(x, y, wide, tall, 14, NAVY);
    const scale = Math.max(wide / image.width, tall / image.height);
    pen.save();
    pen.beginPath();
    pen.roundRect(x, y, wide, tall, 14);
    pen.clip();
    pen.drawImage(image, x + (wide - image.width * scale) / 2, y, image.width * scale, image.height * scale);
    pen.restore();
  }

  const DRAWN = {
    /// Nobody gone up to: what is playing.
    ""(now, beats, levels) {
      box(44, 60, 250, 250, 20, shade("#1b3a7a", "#0b1430", 60, 310));
      pen.save();
      pen.beginPath();
      pen.roundRect(44, 60, 250, 250, 20);
      pen.clip();
      pen.fillStyle = "#f3ecd2";
      pen.beginPath();
      pen.arc(226, 124, 34, 0, Math.PI * 2);
      pen.fill();
      tide(214, 12, now, "rgb(97 162 203 / 0.75)", 1.1);
      tide(246, 10, now + 2, "rgb(95 212 196 / 0.9)", 1.6);
      pen.restore();
      say("NOW PLAYING", 330, 96, 22, GOLD, 800);
      say("Riding the tide", 330, 158, 58, INK, 800);
      say("Maré Player", 330, 204, 32, MUTED, 500);
      box(330, 232, 250, 44, 22, "rgb(221 195 113 / 0.16)");
      say("HI-RES · 24-bit / 192 kHz", 350, 262, 20, GOLD, 700);
      const played = (now % 40) / 40;
      box(330, 296, 586, 6, 3, "rgb(255 255 255 / 0.16)");
      box(330, 296, 586 * played, 6, 3, TEAL);
      bars(levels, 44, H - 30, W - 88, 168, 40);
    },

    /// The player itself: its two faces, as they are.
    player() {
      heading();
      cover(pictures[0], 150, 104, 270, 400);
      cover(pictures[1], 540, 104, 270, 400);
      for (const [x, name] of [[285, "Panel applet"], [675, "Standalone window"]]) {
        box(x - 110, 458, 220, 38, 19, "rgb(7 13 34 / 0.82)");
        say(name, x, 485, 22, INK, 700, "center");
      }
    },

    /// Hi-Res: a wave drawn fine, and the numbers.
    hires(now) {
      heading();
      say("24-bit / 192 kHz", W / 2, 208, 92, INK, 800, "center");
      say("FLAC · lossless, bit for bit", W / 2, 256, 30, GOLD, 600, "center");
      pen.lineWidth = 5;
      pen.lineJoin = "round";
      for (const [fill, shift, tall] of [["rgb(97 162 203 / 0.5)", 1.3, 54], [GOLD, 0, 76]]) {
        pen.strokeStyle = fill;
        pen.beginPath();
        for (let x = 44; x <= W - 44; x += 4) {
          const y = 392 + Math.sin(x * 0.022 + now * 2.2 + shift) * tall * Math.sin((x - 44) * 0.0036) + Math.sin(x * 0.071 - now * 3.1 + shift) * tall * 0.22;
          x === 44 ? pen.moveTo(x, y) : pen.lineTo(x, y);
        }
        pen.stroke();
      }
    },

    /// Music videos: a picture that moves, with the bar under it.
    videos(now) {
      heading();
      pen.save();
      pen.beginPath();
      pen.roundRect(120, 104, 720, 356, 16);
      pen.clip();
      pen.fillStyle = "#1a1238";
      pen.fillRect(120, 104, 720, 356);
      for (let i = 0; i < 5; i++) {
        const x = 480 + Math.sin(now * (0.5 + i * 0.13) + i * 2) * 290;
        const y = 282 + Math.cos(now * (0.4 + i * 0.17) + i) * 120;
        const blob = pen.createRadialGradient(x, y, 0, x, y, 190);
        blob.addColorStop(0, `hsl(${(now * 22 + i * 70) % 360} 80% 62% / 0.75)`);
        blob.addColorStop(1, "transparent");
        pen.fillStyle = blob;
        pen.fillRect(120, 104, 720, 356);
      }
      pen.restore();
      pen.fillStyle = INK;
      pen.beginPath();
      pen.moveTo(140, 482);
      pen.lineTo(140, 516);
      pen.lineTo(168, 499);
      pen.fill();
      box(190, 495, 650, 8, 4, "rgb(255 255 255 / 0.18)");
      box(190, 495, 650 * ((now % 30) / 30), 8, 4, GOLD);
    },

    /// Gapless: one track into the next with nothing between, and both
    /// as loud as each other.
    gapless(now) {
      heading();
      const at = (now * 0.16) % 1;
      for (const [x, name, fill] of [[60, "Track 7", "rgb(97 162 203 / 0.22)"], [480, "Track 8", "rgb(95 212 196 / 0.22)"]]) {
        box(x, 150, 420, 230, 0, fill);
        say(name, x + 20, 190, 26, INK, 700);
      }
      pen.strokeStyle = INK;
      pen.lineWidth = 3;
      pen.beginPath();
      for (let x = 60; x <= 900; x += 5) {
        const y = 284 + Math.sin(x * 0.05) * 46 * (0.6 + 0.4 * Math.sin(x * 0.013 + 1));
        x === 60 ? pen.moveTo(x, y) : pen.lineTo(x, y);
      }
      pen.stroke();
      box(60 + at * 840 - 2, 138, 4, 254, 2, GOLD);
      say("0 ms between them", W / 2, 446, 38, GOLD, 800, "center");
      say("and one loudness for both", W / 2, 490, 26, MUTED, 500, "center");
    },

    /// The visualizer: nothing but the bars.
    visualizer(now, beats, levels) {
      heading();
      bars(levels, 44, H - 36, W - 88, 390, 48);
    },

    /// Synced lyrics: the line being sung lit, the others waiting.
    lyrics(now, beats) {
      heading();
      const line = Math.floor(beats / 4) % LINES.length;
      const through = (beats / 4) % 1;
      LINES.forEach((text, i) => {
        const y = 176 + i * 92;
        if (i !== line) return say(text, W / 2, y, 44, "rgb(159 176 204 / 0.5)", 600, "center");
        say(text, W / 2, y, 60, INK, 800, "center");
        const wide = pen.measureText(text).width;
        box(W / 2 - wide / 2, y + 16, wide * through, 6, 3, GOLD);
      });
    },

    /// Discovery: covers to choose among, one of them looked at.
    discovery(now) {
      heading();
      const looked = Math.floor(now / 1.4) % 10;
      for (let i = 0; i < 10; i++) {
        const [x, y] = [60 + (i % 5) * 172, 112 + Math.floor(i / 5) * 208];
        box(x, y, 152, 152, 14, `hsl(${(i * 47 + 190) % 360} 55% ${i === looked ? 62 : 38}%)`);
        pen.fillStyle = "rgb(255 255 255 / 0.25)";
        pen.beginPath();
        pen.arc(x + 76, y + 76, 30 + (i % 3) * 10, 0, Math.PI * 2);
        pen.fill();
        box(x, y + 164, 110 + (i % 4) * 10, 10, 5, i === looked ? INK : "rgb(159 176 204 / 0.5)");
        if (i !== looked) continue;
        pen.strokeStyle = GOLD;
        pen.lineWidth = 5;
        pen.beginPath();
        pen.roundRect(x - 5, y - 5, 162, 162, 17);
        pen.stroke();
      }
    },

    /// The library and search: what is typed, and what it finds.
    library(now) {
      heading();
      const typed = "jazz bass".slice(0, 1 + (Math.floor(now * 3) % 12));
      box(60, 106, 840, 60, 30, "rgb(255 255 255 / 0.1)");
      say(typed + (Math.floor(now * 2) % 2 ? "|" : ""), 96, 147, 30, INK, 600);
      for (let i = 0; i < 4; i++) {
        const y = 190 + i * 84;
        box(60, y, 840, 70, 16, "rgb(255 255 255 / 0.05)");
        box(74, y + 9, 52, 52, 26, `hsl(${(i * 80 + 200) % 360} 50% 50%)`);
        box(146, y + 16, 240 + ((i * 97) % 200), 14, 7, INK);
        box(146, y + 42, 150 + ((i * 53) % 120), 10, 5, "rgb(159 176 204 / 0.6)");
        say("♥", 864, y + 48, 32, i % 2 ? "rgb(159 176 204 / 0.5)" : "#ff5fa8", 400, "center");
      }
    },

    /// Media keys: the three of them, one pressed on each beat.
    mpris(now, beats) {
      heading();
      const pressed = [0, 1, 2, 1][Math.floor(beats) % 4];
      const down = (1 - (beats % 1)) ** 3;
      [0, 1, 2].forEach((key) => {
        const sink = key === pressed ? down * 14 : 0;
        const [x, y] = [150 + key * 240, 170 + sink];
        box(x, y + 22 - sink, 180, 200, 28, "#0a1026");
        box(x, y, 180, 200, 28, key === pressed ? shade("#3a5fa8", NAVY, y, y + 200) : NAVY);
        pen.fillStyle = key === pressed ? TEAL : INK;
        const [cx, cy] = [x + 90, y + 100];
        const head = (at, way) => {
          pen.beginPath();
          pen.moveTo(at - way * 22, cy - 34);
          pen.lineTo(at - way * 22, cy + 34);
          pen.lineTo(at + way * 26, cy);
          pen.fill();
        };
        if (key === 1) {
          head(cx - 20, 1);
          pen.fillRect(cx + 22, cy - 34, 12, 68);
          pen.fillRect(cx + 44, cy - 34, 12, 68);
        } else {
          const way = key === 0 ? -1 : 1;
          head(cx - way * 20, way);
          head(cx + way * 24, way);
        }
      });
      say("playerctl · KDE Connect · your keyboard", W / 2, 470, 28, MUTED, 500, "center");
    },

    /// Instant start: everything there before the count has begun.
    instant(now) {
      heading();
      const again = (now % 5) / 5;
      say("0.0 s", 250, 330, 150, INK, 800, "center");
      say("to your library", 250, 384, 30, GOLD, 600, "center");
      for (let i = 0; i < 5; i++) {
        const there = again > 0.04 + i * 0.012;
        const y = 118 + i * 78;
        box(500, y, 400, 64, 14, there ? "rgb(255 255 255 / 0.07)" : "rgb(255 255 255 / 0.02)");
        if (!there) continue;
        box(512, y + 8, 48, 48, 10, `hsl(${(i * 63 + 30) % 360} 60% 55%)`);
        box(576, y + 14, 200 + ((i * 71) % 100), 12, 6, INK);
        box(576, y + 38, 130, 9, 5, "rgb(159 176 204 / 0.6)");
      }
    },
  };

  return {
    face,
    tint,
    lines: LINES,
    /// Show what `id` is about, under `heading`; nothing, what is playing.
    about(id, heading) {
      subject = DRAWN[id] ? id : "";
      title = heading;
      since = -1;
      tint.set(TINTS[subject]);
    },
    /// Draw the screen as of `now`, at most thirty times a second.
    draw(now, beats, levels) {
      if (since < 0) since = now;
      else if (now - last < 1 / 30) return;
      last = now;
      pen.fillStyle = shade("#0d1a3d", NIGHT);
      pen.fillRect(0, 0, W, H);
      DRAWN[subject](now, beats, levels);
      // A drawing comes up out of the dark.
      const up = Math.min(1, (now - since) / 0.35);
      if (up < 1) {
        pen.fillStyle = `rgb(7 13 34 / ${1 - up})`;
        pen.fillRect(0, 0, W, H);
      }
      texture.needsUpdate = true;
    },
  };
}
