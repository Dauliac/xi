#!/usr/bin/env python3
"""Show the console line around every value the taxonomy conversion recolours.

Usage: show_recolour2.py <page.html> [AtomOrMoleculeName]
"""

from __future__ import annotations

import html
import pathlib
import re
import sys

from convert_taxonomy import LEAF_SPAN, PRE, TIER, _intention_of_classes
from taxonomy import CLASS_OF, INTENTION_OF, classify_whole, find_inside

TAG = re.compile(r"<[^>]+>")


def main() -> int:
    src = pathlib.Path(sys.argv[1]).read_text()
    only = sys.argv[2] if len(sys.argv) > 2 else None
    spec = re.compile(r'class="spec__name">([^<]*)</span>')
    names = [(m.start(), m.group(1)) for m in spec.finditer(src)]

    for pre in PRE.finditer(src):
        attrs, body = pre.group(1), pre.group(2)
        if 'data-pane="before"' in attrs:
            continue
        prev = [n for p, n in names if p < pre.start()]
        owner = prev[-1] if prev else "(none)"
        for m in LEAF_SPAN.finditer(body):
            classes, raw = m.group(1), m.group(2)
            if TIER.search(classes):
                continue
            text = html.unescape(raw)
            hits = []
            nm = classify_whole(text)
            if nm:
                hits = [(0, len(text), nm)]
            else:
                hits = find_inside(text)
            for start, end, name in hits:
                if only and name != only:
                    continue
                want = INTENTION_OF[CLASS_OF[name]]
                if CLASS_OF[name] in classes.split():
                    continue
                if _intention_of_classes(classes) == want:
                    continue
                ls = body.rfind("\n", 0, m.start()) + 1
                le = body.find("\n", m.end())
                line = body[ls: le if le != -1 else len(body)]
                print("%-20s %-18s %-7s->%-7s %-22r |%s"
                      % (owner[:20], name, classes[:7], want,
                         text[start:end][:22],
                         html.unescape(TAG.sub("", line)).strip()[:48]))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
