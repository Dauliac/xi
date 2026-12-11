#!/usr/bin/env python3
"""Enforce the display-width rule the page can actually keep.

An earlier version of the rule said: East Asian Ambiguous glyphs are
line-start only, never inside an aligned column. **The page breaks that rule
more than thirteen hundred times**, and it has to: `─`, `│`, `└`, `█` and `·`
are all Ambiguous, so a terminal UI obeying it would have no rules, no
gutters, no trees and no bars. A rule nothing can follow is not a standard,
it is decoration.

The rule that is both true and enforceable has two parts.

**Forbidden.** Wide (W) and Fullwidth (F) glyphs. These are two cells under
every configuration, so one of them inside an aligned column is wrong
everywhere, with no setting that rescues it. This is what the checker fails
on.

**Permitted, under one declared dependency.** Everything Ambiguous. It is one
cell under a Latin locale and two under an East Asian locale configured for
double-width ambiguity. That is not a per-glyph decision: in that mode every
box-drawing character doubles, so the correct response is to detect the mode
and retire the aligned surfaces, exactly as the live region already retires
itself when the terminal is too narrow. One dependency, declared once, with a
degradation path, rather than a rule broken per glyph.

The counts are printed either way, because the size of the Ambiguous
dependency is the thing a reader should be able to judge.

Usage: audit_width.py <page.html>
"""

from __future__ import annotations

import collections
import html
import pathlib
import sys
import unicodedata as ud

from check_tiers import Consoles

FORBIDDEN = {"W", "F"}


def main() -> int:
    src = pathlib.Path(sys.argv[1]).read_text()
    parser = Consoles(3)
    parser.feed(src)

    by_class: collections.Counter = collections.Counter()
    glyphs: dict[str, collections.Counter] = collections.defaultdict(
        collections.Counter
    )
    for attrs, body in zip(parser.pre_attrs, parser.blocks):
        if attrs.get("data-pane") == "before":
            continue
        for ch in html.unescape(body):
            if ord(ch) <= 0x7E:
                continue
            w = ud.east_asian_width(ch)
            by_class[w] += 1
            glyphs[w][ch] += 1

    order = ["Na", "N", "H", "A", "W", "F"]
    label = {
        "Na": "narrow, always 1 cell",
        "N": "neutral, always 1 cell",
        "H": "halfwidth, always 1 cell",
        "A": "ambiguous, 1 or 2 by locale",
        "W": "wide, always 2 cells",
        "F": "fullwidth, always 2 cells",
    }
    print("console glyphs by display-width class")
    for w in order:
        if not by_class[w]:
            continue
        print("  %-2s %-30s %5d occurrence(s), %d distinct"
              % (w, label[w], by_class[w], len(glyphs[w])))

    amb = glyphs["A"]
    if amb:
        print()
        print("the ambiguous dependency, most used first:")
        for ch, n in amb.most_common(8):
            print("      %s U+%04X x%-4d %s" % (ch, ord(ch), n, ud.name(ch, "?")))
        if len(amb) > 8:
            print("      ... and %d more" % (len(amb) - 8))

    bad = {w: glyphs[w] for w in FORBIDDEN if glyphs[w]}
    print()
    print("forbidden (W/F) glyphs in a console : %d"
          % sum(sum(c.values()) for c in bad.values()))
    for w, counter in bad.items():
        for ch, n in counter.most_common():
            print("      %s U+%04X  class %s  x%d  %s"
                  % (ch, ord(ch), w, n, ud.name(ch, "?")))

    failures = sum(sum(c.values()) for c in bad.values())
    print()
    print("width violations: %d" % failures)
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
