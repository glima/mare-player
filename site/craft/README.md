# How the scene is made

The website's first screen is a scene: a pool party at dusk, where the DJ
under the gazebo is the player and each dancer on the deck is something it
does, in a costume that says what. Nothing in it was drawn by hand or
downloaded. Every prop is a script, and three programs turn the scripts
into the files a browser draws:

```mermaid
flowchart TD
    M["models.py: each prop as SolidCraft commands"] --> S["solidcraft-cli run: bare bodies, one glTF file per prop"]
    S -- "what stands still" --> T["texturecraft-cli batch: unwrap, bake mesh maps, lay a material over each look"]
    S -- "who dances" --> F["craft.finish: each look's roughness and metal, bodies kept apart"]
    T --> G["gltf-transform optimize: fewer triangles, meshopt geometry, WebP textures"]
    F --> G
    G --> O["site/assets/models/NAME.glb"]
    M --> R["site/scene/rig.json: where each bone of a dancer turns"]
    T2["texturecraft-cli: stone on a flat square"] --> P["photocraft-cli convert: WebP for the web"]
    P --> O2["site/assets/tex/stone_*.webp"]
```

| File | What it holds |
|---|---|
| `models.py` | The props, in millimetres, the looks they are made of, and the dancers' skeleton |
| `craft.py` | `Design`, which collects SolidCraft commands, and the steps |
| `build.py` | Runs the steps for the props named, or for all of them |
| `still.py` | Takes the picture shown where the scene itself is not drawn |

The scene itself is `site/scene`: `world.js` sets the party out and draws
it, `dance.js` is how each dancer moves, `screen.js` is what the screen
behind the DJ shows, and `boot.js` decides whether the page gets the scene
at all. The palms' fronds, the water and the lights are made there, in the
browser.

## Who dances

A dancer is not one shape but a set of bodies, each named `BONE__PART`
(`head__helmet`, `fore_l__lamp`). The scene hangs each body on the bone
its name starts with and turns the bones: that is all the dancing is.
`JOINTS` in `models.py` says where each bone turns, and every dancer is
drawn standing about those points, arms hanging, feet together.

## Making the props again

The props are kept in the repository as files (`site/assets/models`,
`site/assets/tex`, `site/scene/rig.json`, `site/assets/still.jpg`), so
assembling the site (`just site`) needs none of this. To change one:

```sh
just site-props            # all of them: about a minute
just site-props lyrics     # one
python3 site/craft/build.py --bare lyrics   # its shape only: a picture in target/site-craft/lyrics.png
just site-still            # the picture of the whole scene, once the props are right
```

That takes `solidcraft-cli` ([SolidCraft](https://solidcraft.io)),
`texturecraft-cli` and `photocraft-cli` (of the
[ArtCraft](https://getartcraft.com/apps) suite) on the `PATH`,
`npm` for glTF Transform, and, for the still, Playwright with Chromium.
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
   named for their bones, and add it to `DANCERS`. `figure` draws the arms
   and legs of somebody in a suit; the rest is the costume.
2. `python3 site/craft/build.py --bare NAME` and look at the picture.
3. `just site-props NAME`, then give it a place in `site/scene/world.js`
   (`DANCERS`), a dance in `site/scene/dance.js` (`DANCES`), a drawing for
   the screen in `site/scene/screen.js` (`DRAWN`), and the words: a
   `data-subject="…"` on the element of `site/index.html` that says what it
   is. The words shown beside a dancer are the page's own.

`craft.py`, `build.py` and `still.py` began as the Avestruz website's.
