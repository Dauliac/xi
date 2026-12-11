#!/usr/bin/env python3
"""Dump `--help` for every xi subcommand, recursively, into one file.

The design system's view set is a claim about coverage: seventeen views for
every invocation xi exposes. That claim is only checkable against the real
command tree, so the tree is harvested rather than remembered.

Usage:
    XI=/path/to/xi python3 harness/cli_harvest.py logs/_help-tree.txt

Prints one line per invocation found, so the count can be diffed across
releases: a new subcommand that no view covers shows up here first.
"""

from __future__ import annotations

import os
import re
import subprocess
import sys

XI = os.environ.get("XI", "xi")
MAX_DEPTH = 4

CMD_RE = re.compile(r"^ {2,}([a-z][a-z0-9-]*)(?:\s{2,}(.*))?$")
SECTION_RE = re.compile(r"^[A-Z][A-Za-z ]*:")


def help_for(path: list[str]) -> str:
    r = subprocess.run(
        [XI] + path + ["--help"], capture_output=True, text=True, timeout=120
    )
    return r.stdout + r.stderr


def subcommands(text: str) -> list[str]:
    """Names listed under this page's `Commands:` block, in order.

    xi groups them under bracketed labels (`[Flake ops]`), which are skipped:
    they are headings, not commands.
    """
    out: list[str] = []
    in_block = False
    for line in text.splitlines():
        if line.startswith("Commands:"):
            in_block = True
            continue
        if in_block and SECTION_RE.match(line):
            break
        if not in_block:
            continue
        stripped = line.strip()
        if not stripped or stripped.startswith("["):
            continue
        m = CMD_RE.match(line)
        if m and m.group(1) != "help" and m.group(1) not in out:
            out.append(m.group(1))
    return out


def walk(path: list[str], fh, depth: int, index: list[str]) -> None:
    text = help_for(path)
    label = " ".join(["xi"] + path)
    index.append(label)
    fh.write("\n\n" + "#" * 10 + " " + label + " --help " + "#" * 10 + "\n")
    fh.write(text)
    if depth >= MAX_DEPTH:
        return
    for sub in subcommands(text):
        walk(path + [sub], fh, depth + 1, index)


def main() -> int:
    out_path = sys.argv[1]
    root = help_for([])
    index = ["xi"]
    with open(out_path, "w") as fh:
        fh.write("#" * 10 + " xi --help " + "#" * 10 + "\n")
        fh.write(root)
        for sub in subcommands(root):
            walk([sub], fh, 1, index)
    for label in index:
        print(label)
    print("%d invocations -> %s" % (len(index), out_path), file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
