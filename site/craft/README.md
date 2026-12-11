# How the scene is made

The website's first screen is a scene: a pool party at dusk, where the DJ
under the gazebo is the player and each dancer on the deck is something it
does, in a costume that says what. Nothing in it was drawn by hand: every
prop is a script, and three programs turn the scripts into the files a
browser draws. Two things in it were not made here, and are fetched as
their makers published them: the body under the costumes, and the dancing
it does ([whose they are](#what-was-not-made-here)).

```mermaid
flowchart TD
    M["models.py: each prop as SolidCraft commands"] --> S["solidcraft-cli run: bare bodies, one glTF file per prop"]
    S -- "what stands still" --> T["texturecraft-cli batch: unwrap, bake mesh maps, lay a material over each look"]
    S -- "who dances" --> F["craft.finish: each look's roughness and metal, bodies kept apart"]
    T --> G["gltf-transform optimize: fewer triangles, meshopt geometry, WebP textures"]
    F --> G
    G --> O["site/assets/models/NAME.glb"]
    M --> R["site/scene/rig.json: where each bone of a dancer turns"]
    M --> W["site/scene/wear.json: what the body has on, dancer by dancer"]
    Q["a mannequin: skin over a skeleton"] --> B["body.py: the dance on the mannequin's skeleton, as a loop"]
    C["motion capture: somebody dancing"] --> B
    B --> G
    T2["texturecraft-cli: stone on a flat square"] --> P["photocraft-cli convert: WebP for the web"]
    P --> O2["site/assets/tex/stone_*.webp"]
```

| File | What it holds |
|---|---|
| `models.py` | The props, in millimetres, the looks they are made of, and the dancers' skeleton |
| `craft.py` | `Design`, which collects SolidCraft commands, and the steps |
| `body.py` | The body the dancers share, and who dances what on it |
| `sources.py` | Fetches what that takes, and checks it is the file meant |
| `mocap.py`, `glb.py`, `turns.py` | Reading motion capture, reading and writing glTF, and the arithmetic of turning |
| `build.py` | Runs the steps for the props named, or for all of them |
| `still.py` | Takes the picture shown where the scene itself is not drawn |

The scene itself is `site/scene`: `world.js` sets the party out and draws
it, `screen.js` is what the screen behind the DJ shows, and `boot.js`
decides whether the page gets the scene at all. The palms' fronds, the
water and the lights are made there, in the browser.

## Who dances

A dancer is somebody in a costume. The somebody is the same for all ten:
a mannequin, skin over a skeleton of 65 bones, which bends at the elbows
and knees as a body does (`body.glb`). `wear` in `models.py` says what
colours it has on each dancer, and whether its own head shows. Its dance
is somebody's dancing, captured, and put on the mannequin's skeleton by
`body.py`.

The costume is the dancer's model: not one shape but a set of bodies,
each named `BONE__PART` (`head__helmet`, `hand_l__lamp`), which the scene
hangs on the bone its name starts with. It is drawn about a dancer
standing as `JOINTS` in `models.py` has them, arms hanging, feet
together. The body rests with its arms held out, so the scene lays the
bodies of each limb along that limb of the body (`BODY_BONES` in
`site/scene/world.js`). What is held is named for the hand, which turns
at the wrist.

What `body.py` does with a capture: it takes a stretch of it that ends
about as it began (`Capture` says from which frame to which), has each
bone of the mannequin take the turn of the capture's bone it follows
(`FOLLOWS`), fades the last fifth of a second into what led up to the
first frame, takes off evenly what the dancer travelled, turns them to
face the visitor, and scales how far the hips go to the mannequin's
shorter legs. Then it stands them on the floor: at each pose the whole
body is moved up or down until the lowest of its boots is as far off the
floor as the dancer's feet were, so a foot that was down is down and a
jump is as high as it was. A foot is turned so that its sole is level
whenever the dancer's was down and still, which is found from the capture
itself. The loop is kept as sixteen poses a beat, and its seconds are
beats, so the scene asks for the pose of the beat it is at.

Somebody who walked across the room walks on the spot: what they
travelled and turned is taken off along the way. That is how the
Macarena, which ends each time round facing another wall, keeps facing
the visitor.

Two things it does not do. A foot that was planted is not pinned where
it was planted: on legs of another length it may slide a little. And a
capture that lost a foot, which shows as an ankle turned right over, is
refused, not mended.

## Making the props again

The props are kept in the repository as files (`site/assets/models`,
`site/assets/tex`, `site/scene/rig.json`, `site/assets/still.jpg`), so
assembling the site (`just site`) needs none of this. To change one:

```sh
just site-props            # all of them: about a minute
just site-props lyrics     # one
just site-props body rig   # the body with its dances, and what each dancer has on
python3 site/craft/build.py --bare lyrics   # its shape only: a picture in target/site-craft/lyrics.png
just site-still            # the picture of the whole scene, once the props are right
```

That takes `solidcraft-cli` ([SolidCraft](https://solidcraft.io)),
`texturecraft-cli` and `photocraft-cli` (of the
[ArtCraft](https://getartcraft.com/apps) suite) on the `PATH`,
`npm` for glTF Transform, and, for the still, Playwright with Chromium.
The body takes Python's `numpy` and the network besides: what it
is made from is fetched to `target/site-craft/sources/` the first time.
What TextureCraft paints depends on its version and on the GPU it bakes
with, so files made again are not the same byte for byte.

`site/package.json` overrides one package under glTF Transform's command
line. Its argument parser asks for a `glob` whose releases all have
advisories against them, and never calls it: it is for finding commands in a
folder, which this tool does not do. A current `glob` is put in its place,
so nothing with an advisory is installed. When the parser asks for a fixed
one itself, the override can go.

## Adding a dancer

1. Write a function in `models.py` that returns a `Design` whose bodies are
   named for their bones, and add it to `DANCERS`. `wear` says what the
   body has on; the rest is the costume.
2. `python3 site/craft/build.py --bare NAME` and look at the picture.
3. Give them a dance: a `Capture` in `body.py` (`DANCES`), which is a
   trial of the motion capture database, the frames to dance from and
   to, and how many beats they take.
4. `just site-props NAME body rig`, then give it a place in
   `site/scene/world.js` (`DANCERS`), a drawing for the screen in
   `site/scene/screen.js` (`DRAWN`), and the words: a `data-subject="…"`
   on the element of `site/index.html` that says what it is. The words
   shown beside a dancer are the page's own.

To choose a dance:

```sh
python3 site/craft/body.py look 143 34     # the trial as stick figures: target/site-craft/look-143_34.png
python3 site/craft/body.py loops 143 34    # the stretches of it that come round, and in how many beats
```

Both fetch the trial and print the lines for `sources.py`, where every
file built from is kept with its SHA-256.

## What was not made here

| What | Whose | Terms |
|---|---|---|
| The body: the mannequin of the [Universal Animation Library](https://quaternius.com/packs/universalanimationlibrary.html), its skin, its skeleton and how it holds its fingers | Quaternius | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/): public domain, no credit asked |
| The dances on it, each a stretch of one trial (below) | The [CMU Graphics Lab Motion Capture Database](https://mocap.cs.cmu.edu/) | "May be copied, modified, or redistributed without permission"; may be included in products, not resold as data |

| Dancer | Subject, trial | What the database calls it |
|---|---|---|
| The DJ | 80, 13 | drumming |
| The gramophone | 93, 8 | xtra fancY charleston |
| The television | 143, 35 | Macarena Dance |
| The spring | 49, 2 | jump up and down, hop on one foot |
| The robot | 120, 21 | Robot |
| The microphone | 55, 2 | lambada dance |
| The diver | 79, 2 | swimming |
| The rocket | 13, 29 | jumping jacks, side twists, bend over, squats |
| The jukebox | 141, 12 | Dance, Twist |
| The key | 94, 3 | indian dance |

The data used in this project was obtained from mocap.cs.cmu.edu. The
database was created with funding from NSF EIA-0196217.

Neither is kept in the repository as it was published. What is kept is
`site/assets/models/body.glb`, made from both.

`craft.py`, `build.py` and `still.py` began as the Avestruz website's.
