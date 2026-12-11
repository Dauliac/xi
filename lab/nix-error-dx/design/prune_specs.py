#!/usr/bin/env python3
"""Delete named specimen cards from the page.

The document accumulated rejected alternatives while a decision was being
made. A reference is read to find out what the system *is*, so once a choice
is settled the losing specimens are cost, not context. The reasoning survives
in prose; the mockups go.

Blocks are matched by brace-free indent tracking rather than regex, because a
spec contains nested divs and a non-greedy match would stop at the first
closing tag.

Usage: prune_specs.py <page.html> <name substring> [<name substring> ...]
"""

import pathlib
import re
import sys

OPEN = re.compile(r'^(\s*)<div class="spec( wide)?">\s*$')
NAME = re.compile(r'class="spec__name">([^<]*)</span>')


def main() -> int:
    page = pathlib.Path(sys.argv[1])
    wanted = [w.lower() for w in sys.argv[2:]]
    lines = page.read_text().split("\n")

    out: list[str] = []
    i = 0
    removed: list[str] = []

    while i < len(lines):
        m = OPEN.match(lines[i])
        if not m:
            out.append(lines[i])
            i += 1
            continue

        indent = m.group(1)
        close = indent + "</div>"
        j = i + 1
        while j < len(lines) and lines[j] != close:
            j += 1
        block = lines[i : j + 1]

        names = [n for line in block for n in NAME.findall(line)]
        label = names[0] if names else ""
        if any(w in label.lower() for w in wanted):
            removed.append(label)
            i = j + 1
            # Drop one trailing blank line so the gallery does not gap.
            if i < len(lines) and not lines[i].strip():
                i += 1
            continue

        out.extend(block)
        i = j + 1

    page.write_text("\n".join(out))
    for name in removed:
        print("removed  %s" % name)
    print("%d specimen(s) removed" % len(removed))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
