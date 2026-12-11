#!/usr/bin/env python3
"""Show the console lines on which given glyphs appear.

Usage: where_glyph.py <page.html> <glyph> [glyph...]
"""
import html
import pathlib
import sys

from check_tiers import Consoles


def main() -> int:
    src = pathlib.Path(sys.argv[1]).read_text()
    wanted = sys.argv[2:]
    parser = Consoles(3)
    parser.feed(src)
    for attrs, body in zip(parser.pre_attrs, parser.blocks):
        if attrs.get("data-pane") == "before":
            continue
        for line in html.unescape(body).split("\n"):
            for g in wanted:
                if g in line:
                    print("%s  |%s" % (g, line.rstrip()[:94]))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
