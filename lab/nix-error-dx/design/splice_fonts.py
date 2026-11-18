#!/usr/bin/env python3
"""Replace the inlined woff2 payloads in a page with the current .b64 files.

The page carries its typeface as two base64 data URIs. Re-subsetting produces
new payloads, and swapping them by hand is error prone, so this does it by
position: the first @font-face block gets Regular, the second gets Bold.

Usage: splice_fonts.py <page.html>
"""

import pathlib
import re
import sys

DATA = re.compile(r"(url\(data:font/woff2;base64,)([A-Za-z0-9+/=]+)(\))")


def main() -> int:
    page = pathlib.Path(sys.argv[1])
    src = page.read_text()
    payloads = [
        pathlib.Path("iosevka-Regular.b64").read_text().strip(),
        pathlib.Path("iosevka-Bold.b64").read_text().strip(),
    ]

    found = DATA.findall(src)
    if len(found) != 2:
        print("expected 2 inlined fonts, found %d" % len(found))
        return 1

    it = iter(payloads)
    old_sizes = [len(m[1]) for m in found]
    src = DATA.sub(lambda m: m.group(1) + next(it) + m.group(3), src, count=2)
    page.write_text(src)

    for i, (old, new) in enumerate(zip(old_sizes, payloads)):
        label = ("Regular", "Bold")[i]
        print("%-8s %d -> %d bytes of base64" % (label, old, len(new)))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
