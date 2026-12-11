#!/usr/bin/env python3
"""Count rendered lines in each before/after pane pair.

The case headers claim a line reduction. This verifies the claim instead of
trusting it, which is the same discipline check_tiers.py applies to the
floor rule.
"""

import pathlib
import re
import sys

PANE = re.compile(r'<pre data-pane="(before|after)"[^>]*>(.*?)</pre>', re.S)
TAG = re.compile(r"<[^>]+>")
# Spans that are hidden at tier 3 (the default rendering).
HIDDEN_AT_T3 = re.compile(
    r'<span class="t-only[012][^"]*">.*?</span>', re.S
)


def rendered_lines(html: str) -> int:
    visible = HIDDEN_AT_T3.sub("", html)
    text = TAG.sub("", visible)
    return len([l for l in text.strip("\n").split("\n")])


def main() -> int:
    src = pathlib.Path(sys.argv[1]).read_text()
    panes = PANE.findall(src)
    if len(panes) % 2:
        print("odd number of panes; before/after are not paired")
        return 1
    for i in range(0, len(panes), 2):
        before = rendered_lines(panes[i][1])
        after = rendered_lines(panes[i + 1][1])
        print("before %3d   after %3d   delta %+d" % (before, after, after - before))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
