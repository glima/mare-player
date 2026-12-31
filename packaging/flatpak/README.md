# Flatpak

The panel applet as a Flatpak, `io.github.glima.CosmicExtAppletMare`, in the
form [pop-os/cosmic-flatpak](https://github.com/pop-os/cosmic-flatpak) takes:
the repository COSMIC's applets are installed from. The standalone window is
not packaged this way.

## Build and install from this tree

```sh
just flatpak
```

It needs `flatpak`, `flatpak-builder`, the Flathub remote for your user
(`flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo`)
and `uv`, or `python3` with `aiohttp` and `tomlkit`. The recipe:

1. Lists the crates of `Cargo.lock` as sources to fetch, in
   `packaging/flatpak/cargo-sources.json` (`just flatpak-sources`). The file
   is made, not kept: Git ignores it.
2. Fetches them, and from Flathub the runtime, the SDK with its Rust
   extension, and COSMIC's base application: about 5 GB on disk, once.
3. Builds the tree as it is, uncommitted changes included, with no network.
4. Installs the result for your user.

What the build keeps is under `target/flatpak`.

The Flatpak and an applet installed by a package or by `just install` go by
one id, and the desktop finds the Flatpak's entries first: with both
installed the panel runs the Flatpak. Keep one. To remove the Flatpak:

```sh
flatpak uninstall --user io.github.glima.CosmicExtAppletMare
```

Its log is the panel's, as the applet's is however it was installed:

```sh
journalctl --user _COMM=cosmic-panel -f | grep --line-buffered CosmicExtAppletMare
```

### Adding it to the panel

Flatpak 1.18.4 to 1.18.6 keep only the desktop entry keys they know of in
the entries they export, and `X-CosmicApplet` is not one: COSMIC Settings
does not list a Flatpak applet there, this one or any other
([pop-os/cosmic-panel#694](https://github.com/pop-os/cosmic-panel/issues/694)).
The Flatpak that keeps COSMIC's keys is in its development series
([flatpak/flatpak#6865](https://github.com/flatpak/flatpak/pull/6865)).
Where Settings does list it, add it as any applet: COSMIC Settings →
Desktop → Panel → Applets. The panel itself runs an applet by the id in its
settings, which is where COSMIC Store's "Place on panel" writes it.

## What the sandbox is given

| Permission | For |
|---|---|
| `--share=network` | TIDAL |
| `--socket=wayland`, `--share=ipc`, `--device=dri` | The popup, and the window of a music video |
| `--socket=pulseaudio` | Playing |
| `--filesystem=xdg-config/cosmic:ro` | The desktop's theme |
| `--filesystem=xdg-config/cosmic/io.github.cosmic-applet-mare:create` | The settings |
| `--filesystem=xdg-cache/cosmic-applet-mare:create` | The plays: the history and the stats |
| `--filesystem=xdg-config/mimeapps.list:ro` | Whether `tidal://` links reach Maré (below) |
| `--talk-name=com.system76.CosmicSettingsDaemon`, `…CosmicSettingsDaemon.*` | Hearing of settings changed |
| `--talk-name=org.freedesktop.secrets` | The sign-in, in the system keyring |
| `--own-name=org.mpris.MediaPlayer2.Mare` | Media keys and the desktop's player controls |

The name the sign-in callback is passed under on the session bus,
`io.github.glima.CosmicExtAppletMare.Login`, begins with the id, which a
Flatpak may own without asking.

The settings, the sign-in and the plays are where every other install keeps
them, so they are the same ones: nothing is signed in to again, and no
history starts over.

## What is not as in the other installs

- **Whether `tidal://` links reach Maré** is read from the desktop's lists
  of what opens what, and of those the sandbox sees the user's
  `mimeapps.list` and its own entries. A default the user chose is found;
  another TIDAL player installed with no default chosen is not, and the
  sign-in then waits for a link that goes to the other. `xdg-mime default
  io.github.glima.CosmicExtAppletMare.open.desktop x-scheme-handler/tidal`
  settles it.
- **The screenshot shortcut** saves into a `Pictures` that is the sandbox's
  own and is gone when the applet ends.

## A release for cosmic-flatpak

`just release` ends with it:

```sh
just flatpak-branch <tag>
```

pushes the branch `mare-<tag>` to the fork of cosmic-flatpak the justfile
names (`flatpak-fork`), with this machine's Git and its credentials for
that fork. The branch is cosmic-flatpak as it is, and one commit on it:
`app/io.github.glima.CosmicExtAppletMare/`, as `just flatpak-release <tag>`
writes it under `target/flatpak/app/`. That is the manifest as it is at
that tag, with the tag and its commit for the source it builds, and that
tag's `cargo-sources.json`. In a checkout of cosmic-flatpak, `just build
io.github.glima.CosmicExtAppletMare` builds it as their CI does.

The recipe ends by printing the address the pull request is opened at. The
pull request and its text are the submitter's own to write: their template
says what may be in one. Run again for the same tag, the recipe makes the
branch anew, from cosmic-flatpak as it is by then.
