#!/usr/bin/env python3
"""Compare the glyphs the page uses against the glyphs the inlined font carries.

A character the subset does not contain falls back to whatever the viewer has,
which for box drawing and braille is usually a different metric and sometimes
tofu. Since the whole page is a claim about column alignment, a silent fallback
is a correctness bug, not a cosmetic one.

Prints every codepoint used in page text, flags the ones outside the subset,
and emits a ready-to-paste --unicodes argument covering everything.
"""

from __future__ import annotations

import pathlib
import re
import sys
import unicodedata as ud

# The ranges currently passed to pyftsubset. Keep in sync with README.md.
SUBSET = (
    "U+0020-007E,U+00A0,U+00AB,U+00BB,U+00B7,U+00D7,U+0394,U+039E,U+03BE,"
    "U+046E,U+046F,U+2018-201D,U+2022,U+2026,U+2190-21FF,U+2211,U+2212,"
    "U+22EE,U+23F1,U+23F5,U+23F8,U+2500-257F,U+2580-259F,U+25A0-25CF,"
    "U+2713,U+2714,U+2716,U+2717,U+26A0,U+276E,U+276F,U+27F3,U+2937,"
    "U+2800-28FF,"
    "U+1D6B5,U+1D6CF,U+1D6EF,U+1D709,U+1D729,U+1D743,U+1D763,U+1D77D,"
    "U+1D79D,U+1D7B7"
)


def parse_subset(spec: str) -> set[int]:
    out: set[int] = set()
    for part in spec.split(","):
        part = part.strip().removeprefix("U+")
        if "-" in part:
            lo, hi = part.split("-")
            out.update(range(int(lo, 16), int(hi, 16) + 1))
        else:
            out.add(int(part, 16))
    return out


def page_text(html: str) -> str:
    """Text the viewer actually sees: strip tags, scripts, styles and entities."""
    html = re.sub(r"<(script|style)\b.*?</\1>", " ", html, flags=re.S | re.I)
    html = re.sub(r"<[^>]+>", " ", html)
    html = re.sub(r"&[a-zA-Z]+;|&#\d+;", " ", html)
    return html


# Deliberately outside the subset. The Coptic KSI pair is absent from Iosevka
# and from most monospace fonts, and the page's own glyph table says so: those
# two cells render in the viewer's fallback font, which is the demonstration.
# Adding them to the subset would destroy the point being made.
EXPECTED_FALLBACK = {0x2C9C, 0x2C9D}


def main() -> int:
    src = pathlib.Path(sys.argv[1]).read_text()
    have = parse_subset(SUBSET) | EXPECTED_FALLBACK
    used = {ord(c) for c in page_text(src) if ord(c) > 0x7E}

    missing = sorted(used - have)
    print("non-ASCII codepoints used : %d" % len(used))
    print("not covered by the subset : %d" % len(missing))
    if missing:
        print()
        print("%-9s %-4s %-6s %s" % ("cp", "ch", "width", "name"))
        for cp in missing:
            ch = chr(cp)
            try:
                name = ud.name(ch)
            except ValueError:
                name = "<unnamed>"
            print("U+%04X  %s   %-6s %s" % (cp, ch, ud.east_asian_width(ch), name))

    # Emit a subset spec that covers everything actually used.
    allcps = sorted(used | {c for c in range(0x20, 0x7F)})
    spec, start, prev = [], None, None
    for cp in allcps:
        if start is None:
            start = prev = cp
            continue
        if cp == prev + 1:
            prev = cp
            continue
        spec.append((start, prev))
        start = prev = cp
    if start is not None:
        spec.append((start, prev))
    parts = [
        "U+%04X" % a if a == b else "U+%04X-%04X" % (a, b) for a, b in spec
    ]
    print()
    print("subset covering everything used:")
    print(",".join(parts))
    return 1 if missing else 0


if __name__ == "__main__":
    raise SystemExit(main())
