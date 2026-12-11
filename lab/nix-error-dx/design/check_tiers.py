#!/usr/bin/env python3
"""Verify the floor rule holds for every console specimen on the page.

The page's central claim is that a component may get plainer as the terminal
capability tier drops, but never ambiguous. The mechanical part of that claim
is checkable: simulate the tier-switching CSS and assert that every console
block still renders non-trivial text at Tier 0, and that no block renders the
same content twice because two tier variants were both left visible.

Usage: check_tiers.py xi-diagnostics.html
"""

from __future__ import annotations

import pathlib
import re
import sys
from html.parser import HTMLParser

# Mirrors the CSS in the page. A class is hidden when the active tier is
# below its minimum, or when it is pinned to a different tier.
MIN = {"t-min1": 1, "t-min2": 2, "t-min3": 3}
ONLY = {"t-only0": 0, "t-only1": 1, "t-only2": 2}


def hidden_at(classes: set[str], tier: int) -> bool:
    for cls, floor in MIN.items():
        if cls in classes and tier < floor:
            return True
    for cls, pinned in ONLY.items():
        if cls in classes and tier != pinned:
            return True
    return False


class Consoles(HTMLParser):
    """Collects the visible text of every <pre> at a given tier."""

    def __init__(self, tier: int):
        super().__init__(convert_charrefs=True)
        self.tier = tier
        self.depth = 0          # nesting depth inside a <pre>
        self.hide = 0           # nesting depth inside a hidden span
        self.stack: list[bool] = []
        self.buf: list[str] = []
        self.blocks: list[str] = []
        self.pre_attrs: list[dict] = []
        self.cur_attrs: dict = {}

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == "pre":
            self.depth = 1
            self.buf = []
            self.cur_attrs = a
            return
        if not self.depth:
            return
        self.depth += 1
        classes = set((a.get("class") or "").split())
        is_hidden = hidden_at(classes, self.tier)
        self.stack.append(is_hidden)
        if is_hidden:
            self.hide += 1

    def handle_endtag(self, tag):
        if tag == "pre" and self.depth:
            self.depth = 0
            self.blocks.append("".join(self.buf))
            self.pre_attrs.append(self.cur_attrs)
            self.stack.clear()
            self.hide = 0
            return
        if not self.depth:
            return
        self.depth -= 1
        if self.stack:
            if self.stack.pop():
                self.hide -= 1

    def handle_data(self, data):
        if self.depth and not self.hide:
            self.buf.append(data)


def main() -> int:
    src = pathlib.Path(sys.argv[1]).read_text()
    failures = 0

    for tier in (0, 1, 2, 3):
        p = Consoles(tier)
        p.feed(src)
        for i, (text, attrs) in enumerate(zip(p.blocks, p.pre_attrs)):
            # The "before" panes quote stock nix and are not tier-aware.
            if attrs.get("data-pane") == "before":
                continue
            stripped = re.sub(r"\s+", " ", text).strip()
            if len(stripped) < 12:
                print(
                    "FAIL tier %d: console block #%d renders only %r"
                    % (tier, i, stripped)
                )
                failures += 1

        if tier == 0:
            print("tier 0: %d console blocks, all non-empty" % len(p.blocks))

    # A block that carries tier markup MUST render differently at tier 0 and
    # tier 3. If it does not, either the variant is inert, or - the real bug -
    # a t-only0 alternative was added without wrapping the default in t-min1,
    # so both render at tier 0 and the content is duplicated.
    t0 = Consoles(0); t0.feed(src)
    t3 = Consoles(3); t3.feed(src)
    pres = re.findall(r"<pre\b.*?</pre>", src, re.S)

    varied = 0
    for i, (a, b) in enumerate(zip(t0.blocks, t3.blocks)):
        na = re.sub(r"\s+", " ", a).strip()
        nb = re.sub(r"\s+", " ", b).strip()
        if na != nb:
            varied += 1
            continue
        raw = pres[i] if i < len(pres) else ""
        # The Location component's tier difference is the hyperlink itself,
        # not the characters, so identical text across tiers is correct there.
        if 'class="loc"' in raw:
            continue
        if any(c in raw for c in list(MIN) + list(ONLY)):
            print(
                "FAIL block #%d carries tier markup but renders identically at "
                "tier 0 and tier 3 (inert variant, or duplicated content): %r"
                % (i, na[:70])
            )
            failures += 1
    print("blocks that actually change between tier 0 and tier 3: %d" % varied)

    print("failures: %d" % failures)
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
