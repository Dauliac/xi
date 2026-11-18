#!/usr/bin/env python3
"""Stop using `·` as a bar's empty cell.

`·` was doing two unrelated jobs: separating facts along a line
(`142 drv · 98 cached`) and standing for the unfilled part of a bar
(`████····`). One glyph cannot mean two things in a system whose whole claim
is that shape and meaning agree, and the ambiguity is invisible to
`audit_semantics.py`, which has to treat `·` as structural precisely because
it is overloaded.

The unfilled cell becomes `░` (U+2591 LIGHT SHADE), which puts the whole Bar
component in one Unicode block alongside `█`, and leaves `·` with exactly one
meaning. Both are already in the font subset, so no re-subsetting is needed.

Only runs of three or more dots are touched, and only inside a console: a
single `·` is always a separator, and an ellipsis of dots in prose is not a
bar.

Usage: retire_dot_fill.py <page.html>
"""

from __future__ import annotations

import pathlib
import re
import sys

CONSOLE = re.compile(r'<div class="console">.*?</div>', re.S)
# A run of 3+ middle dots: only ever a bar's empty track.
RUN = re.compile(r"·{3,}")


def main() -> int:
    page = pathlib.Path(sys.argv[1])
    src = page.read_text()
    cells = 0
    runs = 0

    def fix_block(bm: re.Match) -> str:
        nonlocal cells, runs

        def sub(rm: re.Match) -> str:
            nonlocal cells, runs
            runs += 1
            cells += len(rm.group(0))
            return "░" * len(rm.group(0))

        return RUN.sub(sub, bm.group(0))

    src = CONSOLE.sub(fix_block, src)
    page.write_text(src)
    print("converted %d empty-track run(s), %d cell(s)" % (runs, cells))
    left = len(RUN.findall(src))
    print("dot runs of 3 or more still present: %d" % left)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
