#!/usr/bin/env python3
"""Rename a specimen and every wire-note cross-reference to it.

Usage: rename_spec.py <page.html> <OldName> <NewName>
"""

from __future__ import annotations

import pathlib
import re
import sys

CLOSE_A = "</" + "a>"
CLOSE_SPAN = "</" + "span>"


def main() -> int:
    path, old, new = pathlib.Path(sys.argv[1]), sys.argv[2], sys.argv[3]
    src = path.read_text()

    decl = 'class="spec__name">%s%s' % (old, CLOSE_SPAN)
    if src.count(decl) != 1:
        print("expected 1 declaration of %r, found %d" % (old, src.count(decl)))
        return 1
    src = src.replace(decl, 'class="spec__name">%s%s' % (new, CLOSE_SPAN))

    link = re.compile(r"(>)%s(%s)" % (re.escape(old), re.escape(CLOSE_A)))
    src, n = link.subn(lambda m: m.group(1) + new + m.group(2), src)

    path.write_text(src)
    print("renamed %s -> %s, %d cross-reference(s) updated" % (old, new, n))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
