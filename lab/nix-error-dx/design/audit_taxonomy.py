#!/usr/bin/env python3
"""Forbid a displayable that is not an atom or a molecule naming one intention.

The page's composition rule is that each level names only the level below it.
Nothing enforced it, and the specimens broke it everywhere by writing the ink
straight into the span:

    <span class="i3">18 MiB/s</span>            the view picked a colour
    <span class="at-rate">18 MiB/s</span>       the view names what it is

Five claims are checked.

1. **No value placed as a field wears a raw ink.** Every atom and molecule
   shape, wherever it is placed as a field, carries its own class. "As a
   field" matters: inside running text or a quoted config value the
   enclosing construct owns the ink, and `taxonomy._is_field_start` is where
   that line is drawn.
2. **Each class resolves exactly one intention**, naming no primitive, so the
   indirection is real rather than decorative.
3. **The reader can look any class up** in the page's own tables, and no
   table row names a class the taxonomy does not know.
4. **Every specimen declares its level and its domain**, so the index can be
   generated rather than maintained by hand.
5. **Every specimen is addressable** by an `id`, and every index entry
   resolves to one.

Usage: audit_taxonomy.py <page.html>
"""

from __future__ import annotations

import html
import pathlib
import re
import sys

from taxonomy import (
    CLASS_OF,
    INTENTION_OF,
    LEVEL_OF,
    NAME_OF_CLASS,
    classify_whole,
    find_inside,
)

LEAF_SPAN = re.compile(r'<span class="([^"]*)">([^<]*)</span>')
PRE = re.compile(r"<pre\b([^>]*)>(.*?)</pre>", re.S)
TIER = re.compile(r"\bt-(?:min|only)[0-3]\b")
STYLE_OPEN, STYLE_CLOSE = "<" + "style>", "<" + "/style>"
TABLE_ROW = re.compile(r'<tr><td class="tok">\.((?:at|mol)-[a-z-]+)</td>')
PRIMITIVE = re.compile(r"var\(--p-")
# Only the specimen container, never `spec__head` / `spec__wire`, which share
# the prefix. Matching on the prefix reported 960 violations across 320
# elements that are not specimens at all.
SPEC_DIV = re.compile(r'<div class="spec( wide)?"([^>]*)>')
SPEC_NAME = re.compile(r'class="spec__name">([^<]*)</span>')
INDEX_LINK = re.compile(r'<a class="ix__item" href="#([^"]+)"')


def check_raw_ink(src: str) -> int:
    bad = 0
    for pre in PRE.finditer(src):
        attrs, body = pre.group(1), pre.group(2)
        if 'data-pane="before"' in attrs:
            continue
        for m in LEAF_SPAN.finditer(body):
            classes, raw = m.group(1), m.group(2)
            if TIER.search(classes):
                continue
            text = html.unescape(raw)
            name = classify_whole(text)
            hits = [(0, len(text), name)] if name else find_inside(text)
            for _s, _e, nm in hits:
                if nm is None or CLASS_OF[nm] in classes.split():
                    continue
                bad += 1
                print("      L%d %-18s %-22r wears %s, not .%s"
                      % (LEVEL_OF[nm], nm, text[_s:_e][:20],
                         classes or "(none)", CLASS_OF[nm]))
    print("values placed as a field wearing a raw ink : %d" % bad)
    return bad


def check_one_intention(src: str) -> int:
    css = src.split(STYLE_OPEN)[1].split(STYLE_CLOSE)[0]
    bad = 0
    for cls, want in INTENTION_OF.items():
        rule = re.search(r"\.%s\s*\{([^}]*)\}" % re.escape(cls), css)
        if not rule:
            print("      .%s has no rule" % cls)
            bad += 1
            continue
        body = rule.group(1)
        if PRIMITIVE.search(body):
            print("      .%s reaches a primitive: %s" % (cls, body.strip()))
            bad += 1
            continue
        names = re.findall(r"var\((--c-[a-z0-9-]+)\)", body)
        if len(names) != 1:
            print("      .%s names %d intentions, must name 1" % (cls, len(names)))
            bad += 1
            continue
        got = names[0].removeprefix("--c-")
        if got != want:
            print("      .%s resolves %s, taxonomy says %s" % (cls, got, want))
            bad += 1
    print("classes not resolving exactly one intention : %d" % bad)
    return bad


def check_documented(src: str) -> int:
    listed = set(TABLE_ROW.findall(src))
    known = set(NAME_OF_CLASS)
    bad = 0
    for cls in sorted(known - listed):
        print("      .%s is in the taxonomy but not in a table" % cls)
        bad += 1
    for cls in sorted(listed - known):
        print("      .%s is in a table but not in the taxonomy" % cls)
        bad += 1
    print("classes the reader cannot look up : %d" % bad)
    return bad


def specimens(src: str):
    """(name, classes, attrs) per specimen, in document order."""
    out = []
    for m in SPEC_DIV.finditer(src):
        nm = SPEC_NAME.search(src, m.end(), m.end() + 400)
        out.append((nm.group(1) if nm else "(unnamed)", m.group(1), m.group(2)))
    return out


def check_annotated(src: str) -> int:
    bad = 0
    for name, _cls, attrs in specimens(src):
        for want in ("id=", "data-level=", "data-domain="):
            if want not in attrs:
                print("      %-30s has no %s" % (name, want.rstrip("=")))
                bad += 1
    print("specimens missing an id, a level or a domain : %d" % bad)
    return bad


def check_index(src: str) -> int:
    spec_ids = set(re.findall(r'<div class="spec[^"]*" id="([^"]+)"', src))
    # Atoms and molecules have no specimen of their own; their index entries
    # point at the generated tables, so any id in the document is a valid
    # target. Both directions still have to close.
    all_ids = set(re.findall(r'\sid="([^"]+)"', src))
    linked = set(INDEX_LINK.findall(src))
    bad = 0
    for i in sorted(spec_ids - linked):
        print("      #%s has no index entry" % i)
        bad += 1
    for i in sorted(linked - all_ids):
        print("      index entry #%s resolves to nothing" % i)
        bad += 1
    print("specimens missing from the index, or index entries dangling : %d" % bad)
    return bad


def main() -> int:
    src = pathlib.Path(sys.argv[1]).read_text()
    failures = 0
    failures += check_raw_ink(src)
    failures += check_one_intention(src)
    failures += check_documented(src)
    failures += check_annotated(src)
    failures += check_index(src)
    print()
    print("taxonomy violations: %d" % failures)
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
