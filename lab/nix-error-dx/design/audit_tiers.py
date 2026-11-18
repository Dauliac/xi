#!/usr/bin/env python3
"""Report, per console block, how much text sits outside any tier wrapper.

The defect this finds: a block that offers a `t-only0` plain-text alternative
but leaves the rich version unwrapped, so at Tier 0 the terminal would print
both spellings of the same line.
"""

from __future__ import annotations

import pathlib
import re
import sys

TIER_CLASSES = ("t-min1", "t-min2", "t-min3", "t-only0", "t-only1", "t-only2")
SPAN = re.compile(r"<span\b[^>]*>|</span>|<a\b[^>]*>|</a>", re.S)
CLASS = re.compile(r'class="([^"]*)"')


def unwrapped_text(pre: str) -> str:
    """Text not inside any span/anchor carrying a tier class."""
    out = []
    depth = 0          # nesting depth inside a tier-classed element
    stack: list[bool] = []
    pos = 0
    for m in SPAN.finditer(pre):
        if depth == 0:
            out.append(pre[pos:m.start()])
        pos = m.end()
        tag = m.group(0)
        if tag.startswith("</"):
            if stack and stack.pop():
                depth -= 1
        else:
            cm = CLASS.search(tag)
            classes = set((cm.group(1) if cm else "").split())
            tiered = bool(classes & set(TIER_CLASSES))
            stack.append(tiered)
            if tiered:
                depth += 1
    if depth == 0:
        out.append(pre[pos:])
    text = re.sub(r"<[^>]+>", "", "".join(out))
    return re.sub(r"\s+", " ", text).strip()


def main() -> int:
    src = pathlib.Path(sys.argv[1]).read_text()
    pres = re.findall(r"<pre\b.*?</pre>", src, re.S)
    bad = 0
    for i, pre in enumerate(pres):
        if "t-only0" not in pre:
            continue
        stray = unwrapped_text(pre)
        # Length alone over-reports: most blocks legitimately carry shared
        # content (a kind slug, a diff) outside any tier wrapper, with only a
        # glyph or a badge varying. The real defect is narrower: a t-only0
        # alternative whose OPENING WORDS also appear unwrapped, which means
        # both spellings of the same line render at tier 0.
        doubled = []
        for only0 in re.findall(r'<span class="t-only0">(.*?)</span>', pre, re.S):
            plain = re.sub(r"<[^>]+>", "", only0)
            head = " ".join(re.sub(r"\s+", " ", plain).strip().split()[:2])
            if len(head) > 3 and head in stray:
                doubled.append(head)
        flag = "DOUBLES AT T0" if doubled else "ok"
        if doubled:
            bad += 1
        print(
            "block #%-3d %-14s unwrapped=%3d  %s"
            % (i, flag, len(stray), ("echoes " + repr(doubled)) if doubled else "")
        )
    print("blocks that would double at tier 0: %d" % bad)
    return 1 if bad else 0


if __name__ == "__main__":
    raise SystemExit(main())
