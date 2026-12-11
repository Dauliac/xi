#!/usr/bin/env python3
"""Remove the redundant `= timing` block from every failure report.

Its first row restated the total already on the phases line, and its sibling
rows described *other* derivations, which belong to the run summary rather
than to this derivation's error. The failing derivation's build origin is the
one fact worth keeping, so it moves onto the `= derivation` line.

Usage: drop_timing.py <page.html>
"""

import pathlib
import re
import sys

# The whole block: the `= timing` line plus its continuation rows.
BLOCK = re.compile(
    r'^<span class="i4">    = </span><span class="i3">timing</span>.*\n'
    r'(?:^<span class="i4">              </span>.*\n)+',
    re.M,
)

# Append the origin to the derivation line, once, where it is missing.
DRV = re.compile(
    r'(<span class="i4">    = </span><span class="i3">derivation</span>  '
    r'<span class="i2">/nix/store/[a-z0-9]+-[^<]*</span>)(?!\s*<span class="i3">built)'
)


def main() -> int:
    page = pathlib.Path(sys.argv[1])
    src = page.read_text()

    src, dropped = BLOCK.subn("", src)
    src, tagged = DRV.subn(
        lambda m: m.group(1) + '   <span class="i3">built local</span>', src
    )

    page.write_text(src)
    print("dropped %d timing block(s), tagged %d derivation line(s)" % (dropped, tagged))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
