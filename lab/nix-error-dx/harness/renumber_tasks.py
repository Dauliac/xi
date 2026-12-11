#!/usr/bin/env python3
"""Renumber an OpenSpec tasks.md so every section is plainly numbered.

`beads-plan` parses `## <n>. Title` and `- [ ] <n>.<m> ...`. Sections written
as `1b` and `10b`, and a task written as `9.2b`, match neither, and they are
**silently dropped**: the dry run reported 62 tasks from 12 sections against a
file holding 73 from 14. The eleven lost tasks included all eight of the
highest-value ones, the state and reference views that ship before the parser.

Silent task loss is the same defect class the design work has been hunting all
along, so it is fixed at the source rather than worked around.

Walks the file in order, assigns section numbers by appearance and task
numbers within each section, then repairs the prose cross-references that
named the old numbers.

Usage: renumber_tasks.py <tasks.md> [--apply]
"""

from __future__ import annotations

import pathlib
import re
import sys

HEADER = re.compile(r"^## (\d+[a-z]?)\. (.*)$")
TASK = re.compile(r"^- \[([ x])\] (\d+[a-z]?\.\d+[a-z]?) (.*)$")


def renumber(src: str) -> tuple[str, dict[str, str], dict[str, str]]:
    out: list[str] = []
    sec_map: dict[str, str] = {}
    task_map: dict[str, str] = {}
    sec_n = -1
    task_n = 0

    for line in src.split("\n"):
        h = HEADER.match(line)
        if h:
            sec_n += 1
            sec_map[h.group(1)] = str(sec_n)
            task_n = 0
            out.append("## %d. %s" % (sec_n, h.group(2)))
            continue
        t = TASK.match(line)
        if t:
            task_n += 1
            new = "%d.%d" % (sec_n, task_n)
            task_map[t.group(2)] = new
            out.append("- [%s] %s %s" % (t.group(1), new, t.group(3)))
            continue
        out.append(line)
    return "\n".join(out), sec_map, task_map


# Prose that names a number. Applied after renumbering, longest first so a
# shorter string never eats a longer one's prefix.
PROSE = [
    ("**Ordering note.** Sections 0 and 1b come before `xi-nixlog`",
     "**Ordering note.** Sections 0 and 2 come before `xi-nixlog`"),
    ("Section 1b does not wait for it.", "Section 2 does not wait for it."),
    ("## 5. xi-ui (P1, because 1b depends on it)",
     "## 5. xi-ui (P1, because section 2 depends on it)"),
    ("These need `xi-tokens` (section 3) and `xi-ui` (section 4)",
     "These need `xi-tokens` (section 4) and `xi-ui` (section 5)"),
    ("they ship as soon as\nsections 3 and 4 land, ahead of `xi-nixlog`",
     "they ship as soon as\nsections 4 and 5 land, ahead of `xi-nixlog`"),
    ("Resolve open question 4 before task 9:",
     "Resolve open question 4 before task 10:"),
    ("Resolve open question 5 before task 8.2:",
     "Resolve open question 5 before task 9.2:"),
]


def main() -> int:
    path = pathlib.Path(sys.argv[1])
    src = path.read_text()
    out, sec_map, task_map = renumber(src)

    missed = []
    for old, new in PROSE:
        if out.count(old) == 1:
            out = out.replace(old, new)
        else:
            missed.append(old[:52])

    renamed = {k: v for k, v in sec_map.items() if k != v}
    print("sections renumbered: %d of %d" % (len(renamed), len(sec_map)))
    for old, new in renamed.items():
        print("      %-4s -> %s" % (old, new))
    print("tasks renumbered   : %d of %d"
          % (sum(1 for k, v in task_map.items() if k != v), len(task_map)))
    if missed:
        print("prose anchors NOT found (fix by hand):")
        for m in missed:
            print("      %r" % m)

    if "--apply" in sys.argv:
        path.write_text(out)
        print("applied")
    else:
        print("dry run; pass --apply to write")
    return 1 if missed else 0


if __name__ == "__main__":
    raise SystemExit(main())
