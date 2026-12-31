#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Adds up the program's code by what it is for.

`cargo bloat --crates` says how much of the code (the `.text` section) is
each crate's: some three hundred and sixty lines. This reads that list as
JSON and adds the crates up into the dozen parts the guide's page on the
architecture shows ("What the program weighs"), so that its pie chart and
table can be measured again and not guessed at:

    cargo bloat --profile release-bloat --crates -n 0 --message-format json \\
        | tools/bloat-shares/shares.py

or `just bloat-shares`, which runs that; `just bloat-shares
--no-default-features --features wgpu` does it for the standalone window.

A crate is counted under a part when its name says it is of that part
(`wayland_client`, `iced_widget`), or when it is in the program for one
crate of that part alone and is not small (`num_bigint`, which only the
database uses). Crates of general use (hashing, errors, serde, the async
plumbing) and crates that serve several parts are "Everything else",
together with what `cargo bloat` gives to no crate at all: both the code
it lists as `[Unknown]` and the part of `.text` its list does not add up
to.

The shares are `cargo bloat`'s best guess, as it says itself: code made
from one crate's generics for another's types has no one owner, and some
is given to crates that only run at build time (`pkg_config`).
"""

import json
import re
import sys

# The parts, in the order they are matched: a crate is of the first whose
# pattern matches the beginning of its name. A `$` ends a name that is also
# the beginning of others (`ron`, `url`). The toolkit is last, because
# what begins with `cosmic_` and is not the windows' or the text's is its.
# The order they are printed in is by share.
PARTS = [
    ("Drawing on the GPU", r"naga|wgpu|iced_wgpu|ash$|gpu_|glow$|khronos|spirv|codespan|hexf|guillotiere|glyphon|etagere"),
    ("The cache database", r"turso|icu_collator|num_bigint|bigdecimal"),
    ("Maré itself", r"cosmic_ext_applet_mare"),
    ("Rust's standard library", r"(std|core|alloc)$"),
    (
        "The web",
        r"aws_lc|reqwest|rustls|h2$|tokio|futures|hyper|http|webpki|tower|url$|idna|encoding_rs|mio$|socket2|want$"
        r"|ipnet|percent_encoding|form_urlencoded|serde_urlencoded|mime$|sync_wrapper|bytes$|iri_string|atomic_waker",
    ),
    ("D-Bus", r"zbus|dbus|zvariant|zruntime|keyring|secret_service|ashpd|mpris|libdbus"),
    (
        "Windows, Wayland and X11",
        r"iced_winit|winit|wayland|clipboard_|x11|smithay|xkb|calloop|cosmic_client_toolkit|cosmic_protocols"
        r"|window_clipboard|xkeysym|sctk|xcursor|raw_window_handle|softbuffer|cursor_icon|dnd$|drm|gbm",
    ),
    (
        "Text",
        r"harfrust|skrifa|read_fonts|rustybuzz|cosmic_text|zeno|swash|fontdb|ttf_parser|font_types|fontconfig|yazi"
        r"|unicode|i18n|fluent|intl|unic_|sys_locale|rust_embed|icu_|zerovec|yoke|litemap|tinystr|writeable|zerotrie"
        r"|potential_utf|utf8_iter|zerofrom|rangemap",
    ),
    (
        "Pictures",
        r"image|usvg|resvg|tiny_skia|zune|png$|jpeg|gif$|tiff$|fdeflate|miniz_oxide|weezl|kurbo|svgtypes|roxmltree"
        r"|simplecss|data_url|exif$|xmlwriter|strict_num|color_quant",
    ),
    ("Accessibility", r"accesskit|atspi"),
    ("TIDAL", r"tidlers"),
    ("The toolkit", r"cosmic|iced|taffy|ron$|palette|notify$"),
]

PATTERNS = [(part, re.compile(rf"^(?:{words})")) for part, words in PARTS]

# Shares that round to less than this are not worth naming in a row.
NAMED_FROM = 0.3


def part_of(crate):
    """The part a crate is counted under, or `None` for everything else."""
    for part, pattern in PATTERNS:
        if pattern.match(crate):
            return part
    return None


def main():
    bloat = json.load(sys.stdin)
    text = bloat["text-section-size"]
    share = lambda size: 100.0 * size / text

    parts = {part: [] for part, _ in PARTS}
    rest = []
    for crate in bloat["crates"]:
        parts.get(part_of(crate["name"]), rest).append((crate["size"], crate["name"]))

    print(f"{len(bloat['crates'])} crates, {text / 2**20:.1f} MiB of code (.text)")
    print("(the size installed is the stripped one `just bloat-check` prints)")
    print()
    rows = [(sum(size for size, _ in crates), part, sorted(crates, reverse=True)) for part, crates in parts.items()]
    counted = 0.0
    for total, part, crates in sorted(rows, reverse=True):
        if round(share(total), 1) == 0.0:
            # A part this build has none of: its few bytes are in the rest.
            rest.extend(crates)
            continue
        counted += round(share(total), 1)
        named = ", ".join(f"`{name}` {share(size):.1f}" for size, name in crates if round(share(size), 1) >= NAMED_FROM)
        print(f"| {part} | {share(total):.1f}% | {named} |")

    # What is left of 100, so that the rounded shares add up.
    listed = sum(size for size, _ in rest)
    nobody = text - sum(crate["size"] for crate in bloat["crates"]) + sum(size for size, name in rest if name == "[Unknown]")
    named = ", ".join(
        f"`{name}` {share(size):.1f}"
        for size, name in sorted(rest, reverse=True)
        if round(share(size), 1) >= NAMED_FROM and name != "[Unknown]"
    )
    print(f"| Everything else | {100.0 - counted:.1f}% | {named}; given to no crate {share(nobody):.1f} |")
    largest = max((size, name) for size, name in rest if name != "[Unknown]")
    print()
    print(f"In everything else: {len(rest)} crates adding up to {share(listed):.1f}, the largest `{largest[1]}` at {share(largest[0]):.1f}.")


if __name__ == "__main__":
    main()
