#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Checks the links to sections in the built documentation.

rustdoc checks that a link in a doc comment leads to an item that exists
(`[`flows`](crate::guide::flows)`), and `just doc` fails when one does not.
It does not check the part after a `#`: a link to a section of a page
(`crate::guide::flows#skipping-fast`, or `#the-loop` within a page) is
written out whether or not the page has a heading by that name. A heading
that is reworded, or one rustdoc renames because its id is taken (`Search`
becomes `search-1`: the search box has `search`), leaves such a link
pointing at the top of the page, with nothing said.

This reads the pages rustdoc wrote for the crates named and, for every
link with a fragment that leads to a page under the same documentation,
checks that the page has an element with that id.

    check.py <doc directory> <crate> [<crate> ...]

Not checked: links that leave the documentation (`https://...`), links
into the source listing (`src/`), whose line anchors are made by script,
and links to a file that does not exist. The last are not ours: an
intra-doc link always leads to a page rustdoc wrote, and the ones that do
not come with the documentation of other crates' traits, copied onto our
types with relative links that only worked where they were written.
"""

import html
import pathlib
import re
import sys
import urllib.parse

HREF = re.compile(r'href="([^"]*#[^"]*)"')
ID = re.compile(r'\bid="([^"]+)"')


def main() -> int:
    if len(sys.argv) < 3:
        print(__doc__, file=sys.stderr)
        return 2
    root = pathlib.Path(sys.argv[1]).resolve()
    crates = sys.argv[2:]

    ids: dict[pathlib.Path, set[str] | None] = {}

    def ids_of(page: pathlib.Path) -> set[str] | None:
        """The ids a page has, or None if there is no such page."""
        if page not in ids:
            try:
                text = page.read_text(encoding="utf-8")
            except OSError:
                ids[page] = None
            else:
                ids[page] = {html.unescape(found) for found in ID.findall(text)}
        return ids[page]

    checked = 0
    broken: list[str] = []
    for crate in crates:
        pages = sorted((root / crate).rglob("*.html"))
        if not pages:
            print(f"no pages for {crate} under {root}: build them with `just doc`", file=sys.stderr)
            return 2
        for page in pages:
            for href in HREF.findall(page.read_text(encoding="utf-8")):
                href = html.unescape(href)
                if urllib.parse.urlsplit(href).scheme:
                    continue
                target, fragment = href.split("#", 1)
                if not fragment:
                    continue
                target_page = (page.parent / urllib.parse.unquote(target)).resolve() if target else page
                if root / "src" in target_page.parents:
                    continue
                found = ids_of(target_page)
                if found is None:
                    continue
                checked += 1
                # rustdoc's own ids for impl blocks are percent-encoded in the
                # id itself (`impl-From%3CT%3E-for-T`); a heading's is not, and
                # a link to one may be (`#the-client-mar%C3%A9...`).
                if fragment not in found and urllib.parse.unquote(fragment) not in found:
                    broken.append(f"{page.relative_to(root)}: {href}")

    for line in sorted(set(broken)):
        print(line)
    print(f"{checked} section link(s) checked, {len(set(broken))} broken")
    return 1 if broken else 0


if __name__ == "__main__":
    sys.exit(main())
