#!/usr/bin/env python3
"""Check that the page's own Glyph table documents every glyph it prints.

`audit_semantics.py` holds a glyph table in Python and fails on a glyph it
does not know. That keeps the *checker* complete. It says nothing about
whether the **reader** can find the glyph documented, and those are different
completeness claims: the page can print a glyph the checker knows and the
reader has never been told about.

This compares the glyphs appearing in console specimens against the glyphs
listed in the page's own Glyph table, and reports any that a reader would meet
without a definition.

Usage: audit_glyph_table.py <page.html>
"""

from __future__ import annotations

import html
import pathlib
import re
import sys

from check_tiers import Consoles

# The Glyph table's first cell holds the glyph or glyphs a row documents.
GLYPH_ROW = re.compile(r'<tr><td class="tok tk-[a-z]+">(.*?)</td>', re.S)
TAG = re.compile(r"<[^>]+>")
# The Glyph section only, which runs from its heading to the end of the
# enclosing section. The mark specimens in Foundations use the same cell
# classes to show Ξ's cousins across scripts, and those are a typographic
# argument rather than a vocabulary the reader has to learn.
#
# Deliberately spans every table under the heading: the vocabulary is split
# into state, direction and structure, and reading only the first one is how
# this checker reported twenty-seven gaps that were already documented.
GLYPH_SECTION = re.compile(r"<h3>Glyph</h3>(.*?)</section>", re.S)
# Documented elsewhere than the Glyph table, with a reason.
ELSEWHERE = {
    "Ξ": "the mark, defined in Foundations",
    "ξ": "the mark, defined in Foundations",
}


def table_glyphs(src: str) -> set[str]:
    section = GLYPH_SECTION.search(src)
    if not section:
        print("no Glyph table found")
        raise SystemExit(2)
    out: set[str] = set()
    for cell in GLYPH_ROW.findall(section.group(1)):
        text = html.unescape(TAG.sub("", cell))
        for ch in text:
            if ord(ch) > 0x7E and not ch.isspace():
                out.add(ch)
        # A row may document an ASCII locator such as `-->` or `:::`.
        for tok in re.findall(r"-->|:::", text):
            out.add(tok)
    return out


def console_glyphs(src: str) -> dict[str, int]:
    counts: dict[str, int] = {}
    for tier in (0, 3):
        parser = Consoles(tier)
        parser.feed(src)
        for attrs, body in zip(parser.pre_attrs, parser.blocks):
            if attrs.get("data-pane") == "before":
                continue
            for ch in html.unescape(body):
                if ord(ch) > 0x7E and not ch.isspace():
                    counts[ch] = counts.get(ch, 0) + 1
    return counts


def main() -> int:
    src = pathlib.Path(sys.argv[1]).read_text()
    documented = table_glyphs(src)
    used = console_glyphs(src)

    undocumented = {
        ch: n for ch, n in used.items()
        if ch not in documented and ch not in ELSEWHERE
    }
    unused = sorted(
        ch for ch in documented
        if len(ch) == 1 and ch not in used and ch not in ELSEWHERE
    )

    print("glyphs printed in specimens : %d distinct" % len(used))
    print("glyphs in the Glyph table   : %d distinct" % len(documented))
    print()
    print("printed but never documented: %d" % len(undocumented))
    for ch, n in sorted(undocumented.items(), key=lambda kv: -kv[1]):
        print("      %s U+%04X x%d" % (ch, ord(ch), n))
    print()
    print("documented but never printed: %d" % len(unused))
    for ch in unused:
        print("      %s U+%04X" % (ch, ord(ch)))

    failures = len(undocumented) + len(unused)
    print()
    print("glyph table violations: %d" % failures)
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
