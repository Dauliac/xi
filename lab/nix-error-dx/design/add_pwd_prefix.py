#!/usr/bin/env python3
"""Prefix every working-tree path with `./` in rendered console output.

A bare `pkgs/api/default.nix` is relative to something the reader has to
guess. `./pkgs/api/default.nix` says "relative to where you are standing",
which is a claim, and it is only true for the tree the command ran in. Making
it explicit is what lets the input-prefixed forms (`nixpkgs:/lib/...`) read as
a different kind of thing rather than as an inconsistency.

Only console blocks are touched. Prose may say `pkgs/api/default.nix` freely;
this is about what xi prints.

Usage: add_pwd_prefix.py <page.html>
"""

import pathlib
import re
import sys

CONSOLE = re.compile(r'<div class="console">.*?</div>', re.S)
# A relative path to a .nix file that opens a span's text, not already
# prefixed, followed by a colon (line number) or the span's close.
PATH = re.compile(r">((?:[A-Za-z0-9_][\w.-]*/)+[\w.-]+\.nix)(?=[:<])")
# A flakeref immediately before the path already names its tree.
FLAKEREF_TAIL = re.compile(r"[A-Za-z0-9._/-]+:/?$")


def main() -> int:
    page = pathlib.Path(sys.argv[1])
    src = page.read_text()
    changed = 0

    def fix_block(bm: re.Match) -> str:
        nonlocal changed
        block = bm.group(0)

        def sub(pm: re.Match) -> str:
            nonlocal changed
            # Text immediately preceding the path, tags stripped, so a
            # flakeref split across spans is still detected.
            head = re.sub(r"<[^>]+>", "", block[max(0, pm.start() - 60) : pm.start()])
            if FLAKEREF_TAIL.search(head):
                return pm.group(0)
            changed += 1
            return ">./" + pm.group(1)

        return PATH.sub(sub, block)

    src = CONSOLE.sub(fix_block, src)
    page.write_text(src)
    print("prefixed %d console path(s) with ./" % changed)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
