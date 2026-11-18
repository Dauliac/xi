#!/usr/bin/env python3
"""Report every location line and whether it carries its store path.

The rule: a location is named relative to PWD only when it comes from the
local working tree, which is the special case. Anything from an input is
prefixed with that input (`nixpkgs:/lib/modules.nix:401`). And in every case
the store path is printed beneath it in grey, because that is the ground
truth and losing it means losing the only identity that survives a rebuild.

Flags any `-->` or `:::` line in a console block that is not followed by a
grey store line.

Scope of the rule: it governs locations in files that were *evaluated through
the store*, which is where a store path is the ground truth. Two kinds of
location have no store identity at all, by construction, and are exempt:

  - a span of argv (`--> xi buidl .#api`), which never was a file;
  - a file xi read from the filesystem rather than from the store
    (`.xi.toml`, `nix.conf`, `bootstrap-receipt.json`).

For the second kind the ground truth is the *rung* that supplied the value,
not a store hash, and the ConfigLocation component prints that instead.
Printing a store path for either would be a fabrication, which is the defect
this checker exists to prevent, pointed the other way.

Usage: audit_locations.py <page.html>
"""

import html
import pathlib
import re
import sys

from check_tiers import Consoles

LOC = re.compile(r"^\s*(-->|:::)\s+(\S.*)$")
STORE = re.compile(r"/nix/store/[a-z0-9]{32}-")
# Locations that are not file paths: log regions, build dirs, prose.
EXEMPT = re.compile(
    r"checkPhase log|buildPhase|/tmp/nix-build|this build ran without|"
    r"log ·|failed after|^\s*(-->|:::)\s+/nix/store/|"
    # A span of argv. The location is the invocation itself.
    r"^\s*(-->|:::)\s+xi\s|"
    # A file read from the filesystem, never copied into the store. Anchored
    # on the location target so that a same-named file inside a store copy is
    # still held to the rule.
    r"^\s*(-->|:::)\s+[.\w/-]*(\.xi\.toml|nix\.conf|bootstrap-receipt\.json)\b"
)


def main() -> int:
    src = pathlib.Path(sys.argv[1]).read_text()
    parser = Consoles(3)
    parser.feed(src)

    total = 0
    bare = 0
    for body in parser.blocks:
        lines = html.unescape(body).split("\n")
        for i, line in enumerate(lines):
            m = LOC.match(line)
            if not m or EXEMPT.search(line):
                continue
            total += 1
            following = lines[i + 1] if i + 1 < len(lines) else ""
            if not STORE.search(following):
                bare += 1
                print("bare   %s" % m.group(2).strip()[:76])

    print()
    print("%d file location(s), %d without a store path beneath" % (total, bare))
    return 1 if bare else 0


if __name__ == "__main__":
    raise SystemExit(main())
