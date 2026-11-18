#!/usr/bin/env python3
"""Renumber section badges in document order and rebuild the nav from them.

Inserting a section by hand leaves the badges stale and the nav incomplete.
An earlier version of this script also carried one-off id repairs, which made
it unsafe to run twice; it is now purely positional, so running it is always
correct and never destructive.

The nav label is the section's own heading, truncated at the first separator,
so `Components · Live` navigates as `Live` and a renamed section cannot leave
a stale label behind.

Usage: renumber.py <page.html>
"""

import pathlib
import re
import sys

NUM = re.compile(r'(<span class="sec-num">)(\d+)(</span>)')
HEAD = re.compile(
    r'<section id="([^"]+)">\s*'
    r'<div class="sec-head"><span class="sec-num">\d+</span><h2>([^<]+)</h2>'
)
NAV = re.compile(r'(<nav[^>]*>)(.*?)(</nav>)', re.S)


def label(heading: str) -> str:
    """`Components · Live` -> `Live`; `What ships first` -> itself."""
    return heading.split("·")[-1].split(":")[0].strip()


def main() -> int:
    page = pathlib.Path(sys.argv[1])
    src = page.read_text()

    counter = iter(range(1, 99))
    src = NUM.sub(lambda m: "%s%02d%s" % (m.group(1), next(counter), m.group(3)), src)

    sections = HEAD.findall(src)
    links = "\n    ".join(
        '<a href="#%s">%s</a>' % (sid, label(head)) for sid, head in sections
    )

    def rebuild(m: re.Match) -> str:
        return "%s\n    %s\n  %s" % (m.group(1), links, m.group(3))

    src, n = NAV.subn(rebuild, src, count=1)
    if not n:
        print("WARN no <nav> found; badges renumbered, nav untouched")

    page.write_text(src)
    nums = re.findall(r'<span class="sec-num">(\d+)</span>', src)
    print("sections renumbered: %s" % " ".join(nums))
    print("nav entries: %s" % ", ".join(label(h) for _, h in sections))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
