#!/usr/bin/env python3
"""Add the `xi debug` advice line to every failure report, plus the nav entry.

A report that tells you to read more log lines but not that an interactive
session exists is advertising the weaker of the two options, so the advice
belongs next to the existing log note rather than only in its own section.

Usage: add_debug_advice.py <page.html>
"""

import pathlib
import re
import sys

NOTE = re.compile(
    r'(<span class="i4">    = </span><span class="i3">note: (\d+) more log lines, '
    r'run `xi log ([a-z0-9.\-]+) --phase check`</span>)'
)


def main() -> int:
    page = pathlib.Path(sys.argv[1])
    src = page.read_text()

    def add(m: re.Match) -> str:
        drv = m.group(3)
        advice = (
            '<span class="acc b">help</span><span class="i1">: debug it '
            "interactively with `xi debug %s --phase check`</span>" % drv
        )
        return m.group(1) + "\n" + advice

    src, n = NOTE.subn(add, src)
    print("added debug advice to %d report(s)" % n)

    nav_from = '<a href="#storyboard">Storyboard</a>'
    nav_to = nav_from + '\n    <a href="#debug">Debug</a>'
    if '<a href="#debug">' not in src:
        src = src.replace(nav_from, nav_to, 1)
        print("added nav entry")

    page.write_text(src)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
