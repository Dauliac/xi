#!/usr/bin/env python3
"""Report any specimen drawing a box: a corner, or a spine down the left edge.

The frame decision settled on the rustc gutter (`-->`, `:::`, `|`) for located
evidence and on a single seam (`─ hosts ───`) for a live region's boundaries.
**Nothing draws a box.** Only the TOP edge of a redrawn region is real: the
left and right edges belong to the terminal and the bottom one moves every
frame.

An earlier version of this checker looked for the single string `╭─` and
carried an exemption list naming the live surfaces. Both were wrong, and the
same specimen proved it twice:

  - `BuildBox` drew its container with the HEAVY forms, `┏━ ┃ ┣━ ┗━`, which
    the `╭─` pattern never saw;
  - and it was on the exemption list by name, so even a matching pattern
    would have been skipped.

So the pattern now covers every corner in the box-drawing block, the rule is
universal, and the exemption list is gone. If a future surface genuinely needs
an edge, deleting a line here is the honest way to say so.

What the rule must NOT catch, and why the test is positional:

  - A tree connector (`└─`, `┌─`, `├─`) is always INDENTED and attached to a
    node. It joins a parent to a child, not an edge to an edge.
  - The diagnostic gutter (`│`) is always indented by at least one cell,
    because the locator line above it is.
  - A seam (`─ hosts ───`) starts with a horizontal, never a corner.

Therefore: a corner or a vertical at **column 0** is chrome; the same glyph
indented is vocabulary.

Usage: audit_frames.py <page.html>
"""

from __future__ import annotations

import html
import pathlib
import re
import sys

SPEC = re.compile(r'class="spec__name">([^<]*)</span>(.*?)</pre>', re.S)
TAG = re.compile(r"<[^>]+>")

# Every corner and tee in the light, heavy and rounded box-drawing sets, plus
# the two verticals. Matched only at the start of a line.
CHROME = re.compile(
    r"^[┌┐└┘┏┓┗┛╭╮╰╯├┤┣┫┠┨╠╣│┃]",
    re.M,
)


def main() -> int:
    src = pathlib.Path(sys.argv[1]).read_text()
    found: list[tuple[str, str]] = []

    for m in SPEC.finditer(src):
        name = m.group(1)
        body = html.unescape(TAG.sub("", m.group(2)))
        for line in body.split("\n"):
            if CHROME.match(line):
                found.append((name, line.rstrip()[:60]))

    for name, line in found:
        print("chrome  %-28s |%s" % (name, line))
    print()
    print("%d line(s) drawing a box edge at column 0" % len(found))
    return 1 if found else 0


if __name__ == "__main__":
    raise SystemExit(main())
