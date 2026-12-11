#!/usr/bin/env python3
"""Fingerprint the text every console block renders, at every tier.

A markup change that is purely about which layer names a colour must not
change a single rendered character. This makes that assertion mechanical:
fingerprint before, convert, fingerprint after, diff. Any difference is either
a bug in the converter or an intended content edit that has to be made
deliberately rather than as a side effect.

Usage:
    text_fingerprint.py <page.html>            print one hash per block
    text_fingerprint.py <page.html> <saved>    compare against a saved file
"""

from __future__ import annotations

import hashlib
import html
import pathlib
import sys

from check_tiers import Consoles


def fingerprints(src: str) -> list[str]:
    out = []
    for tier in (0, 1, 2, 3):
        parser = Consoles(tier)
        parser.feed(src)
        for i, body in enumerate(parser.blocks):
            text = html.unescape(body)
            digest = hashlib.sha256(text.encode()).hexdigest()[:16]
            out.append("t%d block%-4d %s" % (tier, i, digest))
    return out


def main() -> int:
    src = pathlib.Path(sys.argv[1]).read_text()
    now = fingerprints(src)

    if len(sys.argv) < 3:
        print("\n".join(now))
        return 0

    saved = pathlib.Path(sys.argv[2]).read_text().splitlines()
    if saved == now:
        print("identical: %d block renderings unchanged" % len(now))
        return 0

    if len(saved) != len(now):
        print("BLOCK COUNT CHANGED: %d -> %d" % (len(saved), len(now)))
    changed = [(a, b) for a, b in zip(saved, now) if a != b]
    for a, b in changed[:40]:
        print("CHANGED  %s  ->  %s" % (a, b))
    print()
    print("%d of %d block renderings changed" % (len(changed), len(now)))
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
