#!/usr/bin/env python3
"""Report any specimen that has no invocation line.

A mockup without its command is an assertion rather than a checkable claim,
so this is a completeness gate on the gallery.

Usage: audit_invocations.py <page.html>
"""

import pathlib
import re
import sys

NAME = re.compile(r'class="spec__name">([^<]*)</span>')


def main() -> int:
    lines = pathlib.Path(sys.argv[1]).read_text().split("\n")
    missing = []
    for i, line in enumerate(lines):
        m = NAME.search(line)
        if not m:
            continue
        window = "\n".join(lines[i : i + 10])
        if "spec__cmd" not in window:
            missing.append((i + 1, m.group(1)))

    for lineno, name in missing:
        print("line %-6d %s" % (lineno, name))
    print("%d specimen(s) without an invocation" % len(missing))
    return 1 if missing else 0


if __name__ == "__main__":
    raise SystemExit(main())
