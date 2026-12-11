#!/usr/bin/env python3
"""Stamp every specimen with an id, a composition level and a domain.

The index has to be generated, not maintained, or it goes stale the first
time a specimen is added. Generating it needs three facts per specimen that
the markup does not currently carry.

**id** is a slug of the specimen's name, so an index entry can link to it.

**domain** is the enclosing section, which the document already knows.

**level** is proposed from the rendered specimen, because the test for it is
structural rather than a matter of taste:

    L3 molecule   one line, no column alignment: a fixed inline phrase
    L4 component  more than one line, or aligned columns: it owns layout
    L5 view       the name is an invocation (`build.tty`), lowercase + dotted

L2 atoms have no specimens of their own; they are listed in the atom table
and shown inside the molecules and components that place them.

The proposal is overridden by OVERRIDES below, which exists because three
specimens render one line today and are components anyway: they own an
alignment that this page happens to show only one row of.

Usage:
    annotate_specs.py <page.html>            propose, print, write nothing
    annotate_specs.py <page.html> --apply    write the attributes
"""

from __future__ import annotations

import html
import pathlib
import re
import sys

SPEC_OPEN = re.compile(r'<div class="spec( wide)?"((?:\s[^>]*)?)>')
SPEC_NAME = re.compile(r'class="spec__name">([^<]*)</span>')
SECTION = re.compile(r'<section id="([^"]+)">')
PRE_IN = re.compile(r'<div class="console"><pre[^>]*>(.*?)</pre>', re.S)
TAG = re.compile(r"<[^>]+>")
ONLY0 = re.compile(r'<span class="t-only0">.*?</span>', re.S)

# Overrides are expensive and were mostly wrong. The first draft carried
# seven; six of them contradicted what the specimen actually renders, and the
# structural test was right every time:
#
#   BuildOrigin    five aligned rows, so a component
#   DerivationRef  a table of invocations, so a component
#   StorePath      the pair rule shown over three lines, so a component
#   Provenance     two aligned rows, which the test already said
#   Summary        two lines, which the test already said
#   Installable    not an installable at all, but the diagnostic for one that
#                  does not resolve; renamed NoSuchOutput and left to the test
#
# One survives: `Elision` shows three elisions on one line separated by `·`,
# so the test sees column gaps and says component. It is the molecule.
OVERRIDES = {
    "Elision": 3,
}


def slug(name: str) -> str:
    s = name.lower().replace("·", " ").replace("+", " ")
    s = re.sub(r"[^a-z0-9]+", "-", s).strip("-")
    return "spec-" + s


def rendered(block: str) -> list[str]:
    """The tier-3 text of a specimen's console."""
    body = ONLY0.sub("", block)
    return [l for l in html.unescape(TAG.sub("", body)).split("\n")]


def propose_level(name: str, lines: list[str]) -> int:
    if name in OVERRIDES:
        return OVERRIDES[name]
    base = name.split("·")[0].strip()
    if base and base[0].islower() and "." in base:
        return 5
    meaningful = [l for l in lines if l.strip()]
    if len(meaningful) > 1:
        return 4
    # One line: a column gap means it aligns something, so it owns layout.
    if meaningful and re.search(r"\S {2,}\S", meaningful[0]):
        return 4
    return 3


def main() -> int:
    path = pathlib.Path(sys.argv[1])
    src = path.read_text()

    sections = [(m.start(), m.group(1)) for m in SECTION.finditer(src)]
    out, pos, rows = [], 0, []
    seen_ids: set[str] = set()

    for m in SPEC_OPEN.finditer(src):
        wide, attrs = m.group(1) or "", m.group(2) or ""
        nm = SPEC_NAME.search(src, m.end(), m.end() + 400)
        name = nm.group(1) if nm else "(unnamed)"
        pre = PRE_IN.search(src, m.end(), m.end() + 9000)
        lines = rendered(pre.group(1)) if pre else []
        domain = [d for p, d in sections if p < m.start()]
        domain = domain[-1] if domain else "unknown"
        level = propose_level(name, lines)

        sid = slug(name)
        n = 2
        while sid in seen_ids:
            sid, n = "%s-%d" % (slug(name), n), n + 1
        seen_ids.add(sid)

        rows.append((level, domain, sid, name))
        # Always re-stamp rather than skipping an annotated specimen: a level
        # is a derived fact, and a derived fact that is only ever written once
        # is a cache with no invalidation.
        rest = re.sub(r'\s(?:id|data-level|data-domain)="[^"]*"', "", attrs)
        out.append(src[pos:m.start()])
        out.append('<div class="spec%s" id="%s" data-level="%d" data-domain="%s"%s>'
                   % (wide, sid, level, domain, rest))
        pos = m.end()

    out.append(src[pos:])

    for level in (3, 4, 5):
        group = [r for r in rows if r[0] == level]
        print("L%d  %d specimen(s)" % (level, len(group)))
        for _l, domain, sid, name in group:
            print("      %-12s %-34s %s" % (domain, name, sid))
        print()

    if "--apply" in sys.argv:
        path.write_text("".join(out))
        print("applied to %d specimen(s)" % len(rows))
    else:
        print("dry run; pass --apply to write")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
