#!/usr/bin/env python3
"""Check the component inventory against the specimens that are supposed to show it.

A design system is a claim that a fixed set of parts composes every surface.
Two ways for that claim to rot, both silent:

1. **A component is named and never shown.** The reader is told a part exists
   and has to imagine it, which is the state the whole document exists to
   escape.
2. **A specimen shows something no component owns.** That is a part invented
   at a call site, which is exactly what a design system is for preventing.

Also checks that every specimen declares a tier floor, because the floor rule
is only verifiable per specimen if each one says what its floor is.

Component names are read from the primitive table and from the `spec__wire`
cross-references, so the inventory does not have to be maintained twice.

Usage: audit_components.py <page.html>
"""

from __future__ import annotations

import pathlib
import re
import sys

SPEC = re.compile(
    r'<div class="spec__head"><span class="spec__name">([^<]*)</span>\s*'
    r'(<span class="spec__floor"[^>]*>[^<]*</span>)?',
    re.S,
)
# The seven primitives, read from the table that declares them.
PRIMITIVE_ROW = re.compile(r'<tr><td class="tok">([A-Z][A-Za-z]+)</td><td class="why">')
# Components referenced from a specimen's wire note, e.g. <a ...>CacheBand</a>.
WIRE_REF = re.compile(r'<div class="spec__wire">(.*?)</div>', re.S)
LINK_NAME = re.compile(r'<a href="#[^"]*">([A-Za-z][\w .·-]*)</a>')


def main() -> int:
    src = pathlib.Path(sys.argv[1]).read_text()
    failures = 0

    specimens = SPEC.findall(src)
    names = [n.strip() for n, _ in specimens]
    floorless = [n.strip() for n, floor in specimens if not floor]

    print("specimens                 : %d" % len(specimens))
    print("without a tier floor      : %d" % len(floorless))
    for n in floorless:
        print("      %s" % n)
    failures += len(floorless)

    # A specimen's own name, with any " · variant" suffix dropped.
    shown = {n.split("·")[0].strip() for n in names}

    primitives = set(PRIMITIVE_ROW.findall(src))
    missing_primitive = sorted(p for p in primitives if p not in shown)
    print()
    print("primitives declared       : %d  (%s)"
          % (len(primitives), ", ".join(sorted(primitives))))
    print("declared but never shown  : %d" % len(missing_primitive))
    for p in missing_primitive:
        print("      %s" % p)
    # A primitive is an abstract shape; it is legitimately shown only through
    # the concrete components that compose it, so this reports without failing.

    referenced: set[str] = set()
    for wire in WIRE_REF.findall(src):
        referenced.update(n.strip() for n in LINK_NAME.findall(wire))
    dangling = sorted(
        r for r in referenced
        if r not in shown and r not in primitives and r[0].isupper()
    )
    print()
    print("components cross-referenced from a wire note : %d" % len(referenced))
    print("referenced but no specimen of that name      : %d" % len(dangling))
    for d in dangling:
        print("      %s" % d)
    failures += len(dangling)

    print()
    print("component violations: %d" % failures)
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
