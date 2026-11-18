#!/usr/bin/env python3
"""Give every bare `:::` file location its grey store path beneath it.

A location names a file; the store path is the ground truth under it. Showing
only the name loses the one identity that survives a rebuild, and showing only
the store path loses the one a human can act on. Both, every time, with the
store path an ink level down so it never competes.

Also prefixes a bare relative path with `./`, since relative is the special
case that means "the working tree you are standing in" and should look
deliberate rather than accidental.

Usage: add_store_ghost.py <page.html>
"""

import pathlib
import re
import sys

LOC = re.compile(
    r'^(<span class="acc">  :::</span> <span class="acc">)([^<]+?)(</span>.*)$'
)

# file in the mockups -> the store path it was copied to
STORE = {
    "pkgs/api/default.nix": "/nix/store/0rw4gdh428adakpd9lj18b7jcpx7cq3n-source/pkgs/api/default.nix",
    "cases/build/b08-check-phase.nix": "/nix/store/0rw4gdh428adakpd9lj18b7jcpx7cq3n-source/cases/build/b08-check-phase.nix",
}
GHOST = '<span class="i4">      %s</span>'


def main() -> int:
    page = pathlib.Path(sys.argv[1])
    lines = page.read_text().split("\n")
    out: list[str] = []
    added = 0

    for i, line in enumerate(lines):
        m = LOC.match(line)
        if not m:
            out.append(line)
            continue

        name = m.group(2)
        base = name.split(":")[0].lstrip("./")
        store = STORE.get(base)
        nxt = lines[i + 1] if i + 1 < len(lines) else ""

        # Mark the working-tree case as deliberate. A flakeref already
        # names its own tree (nixpkgs:/..., github:owner/repo:/...) and
        # must never get "./", which would claim it is the local tree.
        head = name.split("/")[0]
        is_flakeref = ":" in head
        shown = name if name.startswith((".", "/")) or is_flakeref else "./" + name
        out.append(m.group(1) + shown + m.group(3))

        if store and "/nix/store/" not in nxt:
            out.append(GHOST % store)
            added += 1

    page.write_text("\n".join(out))
    print("added %d store path(s) beneath a location" % added)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
