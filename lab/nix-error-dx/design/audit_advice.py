#!/usr/bin/env python3
"""Flag advice that is not executable on the surface where it is printed.

A failure report goes to a shell, so it may suggest shell commands. A debugger
prompt may only suggest debugger commands: telling someone at a `❯` prompt to
run `xi build ...` means quitting the session they just opened, which is the
cost the session exists to avoid.

Heuristic: inside any console block that contains a debugger prompt, an advice
line proposing a top-level `xi <subcommand>` is suspect. Lines that follow a
shell `$` prompt are exempt, since those mockups have genuinely returned to the
shell.

Usage: audit_advice.py <page.html>
"""

import html
import pathlib
import re
import sys

BLOCK = re.compile(r'class="spec__name">([^<]*)</span>(.*?)</pre>', re.S)
TAG = re.compile(r"<[^>]+>")
ADVICE = re.compile(r"(?:=|help:)\s+(xi\s+\w[\w-]*)")
DEBUG_PROMPT = "❯"   # the debugger prompt
SHELL_PROMPT = "$"


def main() -> int:
    src = pathlib.Path(sys.argv[1]).read_text()
    suspect = 0

    for m in BLOCK.finditer(src):
        name = m.group(1)
        body = html.unescape(TAG.sub("", m.group(2)))
        if DEBUG_PROMPT not in body:
            continue

        # Walk the block tracking which prompt we last saw.
        at_shell = False
        for line in body.split("\n"):
            stripped = line.strip()
            if stripped.startswith(SHELL_PROMPT):
                at_shell = True
            elif stripped.startswith(DEBUG_PROMPT):
                at_shell = False
            if at_shell:
                continue
            hit = ADVICE.search(line)
            if hit:
                suspect += 1
                print("%-36s %s" % (name, stripped))

    if suspect:
        print()
        print("%d suspect line(s): shell advice printed at a debugger prompt" % suspect)
    else:
        print("every in-debugger suggestion is a debugger command")
    return 1 if suspect else 0


if __name__ == "__main__":
    raise SystemExit(main())
