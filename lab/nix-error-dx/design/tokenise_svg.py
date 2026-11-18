#!/usr/bin/env python3
"""Replace literal hues in the inline SVG figures with intention tokens.

Two reasons, and the second is the one that matters.

The purity reason: a presentation attribute is still a view reaching past the
component and intention layers to grab a primitive. CSS custom properties
work in SVG presentation attributes, so there is no technical excuse.

The bug: the figures hardcode the LIGHT accent. In dark mode every diagram
drew its emphasis in a hue chosen for a white ground, against a near-black
one. Routing through `var(--accent)` makes the figures theme-aware for free,
because the intention layer is already redefined per theme.

`currentColor` is left alone: it was already doing the right thing.

Usage: tokenise_svg.py <page.html>
"""

from __future__ import annotations

import pathlib
import re
import sys

SVG = re.compile(r"<svg\b.*?</svg>", re.S)

# literal -> the intention that already means this
HUES = {
    "#0b6ea8": "var(--accent)",
    "#c62828": "var(--danger)",
    "#b26a00": "var(--warning)",
    "#1f8a56": "var(--success)",
}


def main() -> int:
    page = pathlib.Path(sys.argv[1])
    src = page.read_text()
    swapped = 0

    def fix(m: re.Match) -> str:
        nonlocal swapped
        block = m.group(0)
        for literal, token in HUES.items():
            n = block.count(literal)
            if n:
                block = block.replace(literal, token)
                swapped += n
        return block

    src = SVG.sub(fix, src)
    page.write_text(src)
    print("replaced %d literal hue(s) inside <svg> with intention tokens" % swapped)

    left = sum(src.count(h) for h in HUES)
    print("literal hues still present anywhere in the page: %d" % left)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
