#!/usr/bin/env python3
"""Report every console line wider than the measure the page claims.

The system's own measure rule is that a surface fits 100 columns, with the
indent subtracted from the limit rather than added to the line. A specimen
that overflows is not merely ugly: it wraps in a real terminal, and a wrapped
line breaks the column alignment every other component depends on.

Checked at tier 0 and tier 3, because a tier-0 alternative is written
separately and can overflow on its own. The `before` panes quote stock nix
verbatim and are exempt: their width is the thing being criticised.

Usage: audit_measure.py <page.html> [limit]
"""

from __future__ import annotations

import html
import pathlib
import sys

from check_tiers import Consoles


def main() -> int:
    src = pathlib.Path(sys.argv[1]).read_text()
    limit = int(sys.argv[2]) if len(sys.argv) > 2 else 100
    over: list[tuple[int, int, str]] = []

    for tier in (0, 3):
        parser = Consoles(tier)
        parser.feed(src)
        for attrs, body in zip(parser.pre_attrs, parser.blocks):
            if attrs.get("data-pane") == "before":
                continue
            for line in html.unescape(body).split("\n"):
                if len(line) > limit:
                    over.append((tier, len(line), line.strip()))

    for tier, width, line in over:
        print("tier %d  %3d cols  %s" % (tier, width, line[:72]))
    print()
    print("%d console line(s) over %d columns" % (len(over), limit))
    return 1 if over else 0


if __name__ == "__main__":
    raise SystemExit(main())
