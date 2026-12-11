#!/usr/bin/env python3
"""Classify every corpus failure by the SHAPE the renderer has to handle.

The design system is organised around components, but a component only helps
if some failure actually has its shape. This groups the corpus by shape rather
than by nix layer, which is what decides whether CodeFrame, SpanMark and the
rest can render a case at all.
"""

from __future__ import annotations

import json
import pathlib
import re
import sys
from collections import Counter, defaultdict

LOGS = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "lab/nix-error-dx/logs")

# Ordered: first match wins.
SHAPES = [
    ("cycle", r"infinite recursion|stack overflow|max-call-depth"),
    ("comparison", r"hash mismatch|is required to build|with features"),
    ("multi-def", r"conflicting definition|is defined multiple times"),
    # option before absence: "The option X does not exist" is an option
    # problem with a known option set to suggest from, not a missing file.
    ("option", r"The option .* does not exist|is not of type"),
    ("installable", r"flake .* does not provide|is not a derivation|"
                    r"expected flake output attribute|has 0 entries in its context"),
    ("absence", r"failed to produce output path|does not exist|not tracked"),
    ("timeout", r"timed out"),
    ("policy", r"Refusing to evaluate|has an unfree|known vulnerability|is marked as broken"),
    ("build-log", r"builder for .* failed with exit code"),
    ("assert", r"assertion .* failed|Failed assertions"),
    ("thrown", r"evaluation aborted|^error: [a-z].*scheme|bottom of the stack"),
    ("located-span", r"undefined variable|syntax error|called with unexpected|"
                     r"attribute .* missing|expected a set|cannot coerce"),
]

# Which component renders each shape, in the v3 design system.
COVER = {
    "located-span": "CodeFrame + SpanMark",
    "build-log": "LogWindow + PhaseRibbon",
    "option": "CodeFrame + DidYouMean + Suggestion",
    "policy": "Remedies",
    "assert": "CodeFrame",
    "thrown": "Headline only",
    "cycle": None,
    "comparison": None,
    "multi-def": None,
    "absence": None,
    "timeout": None,
    "installable": None,
}


def main() -> int:
    recs = json.loads((LOGS / "_summary.json").read_text())
    by_shape: dict[str, list[str]] = defaultdict(list)

    for r in recs:
        if r["exit"] == 0:
            continue
        head = r["headline"]
        shape = "unclassified"
        for name, pat in SHAPES:
            if re.search(pat, head, re.I):
                shape = name
                break
        by_shape[shape].append(r["id"])

    total = sum(len(v) for v in by_shape.values())
    covered = 0
    print("%-14s %5s  %-38s %s" % ("SHAPE", "CASES", "COMPONENT", "IDS"))
    for shape in sorted(by_shape, key=lambda s: -len(by_shape[s])):
        ids = by_shape[shape]
        comp = COVER.get(shape)
        if comp:
            covered += len(ids)
        print("%-14s %5d  %-38s %s"
              % (shape, len(ids), comp or "** NONE **", ",".join(sorted(ids)[:3])))

    print()
    print("failing cases:        %d" % total)
    print("with a component:     %d" % covered)
    print("WITHOUT a component:  %d  (%.0f%%)"
          % (total - covered, 100 * (total - covered) / total))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
