#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Give the documentation's pages a second address each.

Usage: redirects.py DOC_DIR FROM TO

DOC_DIR is the documentation as rustdoc wrote it, in which a crate's pages
are under the crate's name: DOC_DIR/TO and, for its sources, DOC_DIR/src/TO.
Every page there gets a page at the same path under FROM that leads to it,
so an address that has FROM for the crate's name (in a release's notes, an
issue, a bookmark) reaches the page it names, at the section it names.
"""

import html
import json
import os
import sys

PAGE = """<!doctype html><meta charset="utf-8"><title>Maré Player documentation</title>
<link rel="canonical" href="{href}">
<script>location.replace({js} + location.search + location.hash)</script>
<noscript><meta http-equiv="refresh" content="0; url={href}"></noscript>
<a href="{href}">This page is at another address</a>
"""


def redirect(doc: str, old: str, new: str) -> int:
    """Write the pages under `old` that lead to those under `new`; says how many."""
    count = 0
    for parent in ("", "src"):
        pages = os.path.join(doc, parent, new)
        for folder, _, files in os.walk(pages):
            for file in files:
                if not file.endswith(".html"):
                    continue
                page = os.path.relpath(os.path.join(folder, file), pages)
                at = os.path.join(doc, parent, old, page)
                os.makedirs(os.path.dirname(at), exist_ok=True)
                # Relative, so the documentation can be served from anywhere.
                to = os.path.relpath(os.path.join(pages, page), os.path.dirname(at)).replace(os.sep, "/")
                with open(at, "w", encoding="utf-8") as f:
                    # `<` escaped: the address is inside a script element.
                    f.write(PAGE.format(href=html.escape(to), js=json.dumps(to).replace("<", "\\u003c")))
                count += 1
    return count


def main() -> None:
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    doc, old, new = sys.argv[1:]
    if old == new:
        sys.exit(f"{old}: the two names are the same")
    if os.path.exists(os.path.join(doc, old)):
        sys.exit(f"{doc}/{old}: the documentation has pages of its own there")
    count = redirect(doc, old, new)
    if not count:
        sys.exit(f"{doc}/{new}: no pages to lead to")
    print(f"{count} page(s) under {old} lead to {new}")


if __name__ == "__main__":
    main()
