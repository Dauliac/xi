#!/usr/bin/env python3
"""Print one specimen's console block as the plain text a terminal would show.

Useful for eyeballing a mockup outside the browser and for checking that no
line exceeds the 100-column measure the system claims.

Tier variants nest (a t-min2 span contains styled spans of its own), so this
reuses check_tiers.py's HTML parser rather than stripping tags with a regex.
A regex stripper silently emits both the caret and the curve variant of the
same underline, which is exactly the kind of lie a verification tool must not
tell.

Usage: render_spec.py <page.html> <specimen name substring> [tier]
"""

import html
import pathlib
import re
import sys

from check_tiers import Consoles

NAME = re.compile(r'class="spec__name">([^<]*)</span>')


def main() -> int:
    path = pathlib.Path(sys.argv[1])
    want = sys.argv[2]
    tier = int(sys.argv[3]) if len(sys.argv) > 3 else 3

    src = path.read_text()
    parser = Consoles(tier)
    parser.feed(src)

    # Specimen names in document order, aligned to the console blocks that
    # follow them. A spec has exactly one <pre>, so the Nth name pairs with
    # the Nth block among specimen blocks.
    names = NAME.findall(src)
    if len(names) != len(parser.blocks):
        # Non-specimen consoles (the mark diagram, storyboard frames) also
        # produce blocks, so fall back to scanning by position in the source.
        hits = [
            (m.group(1), m.end())
            for m in re.finditer(r'class="spec__name">([^<]*)</span>', src)
        ]
        pres = [m.start() for m in re.finditer(r"<pre", src)]
        pairs = []
        for name, pos in hits:
            after = [p for p in pres if p > pos]
            if after:
                pairs.append((name, pres.index(after[0])))
        for name, idx in pairs:
            if want.lower() in name.lower() and idx < len(parser.blocks):
                return show(name, parser.blocks[idx], tier)
        print("no specimen matching %r" % want)
        return 1

    for name, body in zip(names, parser.blocks):
        if want.lower() in name.lower():
            return show(name, body, tier)
    print("no specimen matching %r" % want)
    return 1


def show(name: str, body: str, tier: int) -> int:
    text = html.unescape(body).strip("\n")
    lines = text.split("\n")
    over = 0
    print("=== %s   (tier %d) ===" % (name, tier))
    for line in lines:
        if len(line) > 100:
            over += 1
            print(line + "  <-- %d cols" % len(line))
        else:
            print(line)
    print("--- %d lines, %d over 100 columns ---" % (len(lines), over))
    return 1 if over else 0


if __name__ == "__main__":
    raise SystemExit(main())
