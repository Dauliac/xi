#!/usr/bin/env python3
"""Check that every glyph carries the intention the glyph table assigns it.

The page's severity argument rests on a pairing: a glyph and an ink always
agree, so stripping colour loses nothing and colour never contradicts shape.
That is only true if it holds in every specimen, and by hand it will not.

A green `✖` or a success-inked warning triangle is not a styling slip, it is
the page contradicting its own accessibility claim. So each non-ASCII glyph in
a console is attributed to its *innermost* styling span and compared against
the table.

Only tier 3 is inspected: a tier-0 alternative deliberately replaces glyphs
with ASCII and carries no colour at all.

Usage: audit_semantics.py <page.html>
"""

from __future__ import annotations

import collections
import html
import pathlib
import re
import sys

# glyph -> the ink classes the glyph table permits for it.
# `None` means the glyph is structural and may take any ink.
TABLE: dict[str, set[str] | None] = {
    "✖": {"err"},
    "✓": {"ok"},
    "✔": {"ok"},
    "▲": {"warn"},
    "▼": {"ok"},             # a faster-than-usual delta is good news
    "⏵": {"acc"},
    "⏸": {"i4"},
    "○": {"i3", "i4"},
    "↓": {"acc", "i3"},
    "↑": {"acc", "i3"},
    "→": {"acc"},            # one step of an ordered chain, never a cursor
    "⤷": {"acc"},
    "◇": {"acc"},
    "▸": {"acc"},            # the cursor, and nothing else since → took the chain
    "⏱": {"warn", "i3"},
    "↻": {"warn"},
    # Structural: rules, gutters, trees, bars, braille, ellipses.
    "─": None, "━": None, "│": None, "┃": None, "└": None, "┌": None,
    "┏": None, "┣": None, "┗": None, "╰": None, "·": None, "⋮": None,
    "…": None, "█": None, "░": None, "▪": None, "▌": None, "▏": None, "▎": None,
    "▸": None, "∑": None, "×": None, "«": None, "»": None, "❯": None,
    "Ξ": None, "ξ": None, "≥": None,
}
# Braille is a sparkline's plotting surface: a column height, not a state.
for _cp in range(0x2800, 0x2900):
    TABLE.setdefault(chr(_cp), None)

SPAN = re.compile(r"<(/?)span([^>]*)>|([^<]+)")
CLASS = re.compile(r'class="([^"]*)"')
PRE = re.compile(r"<pre\b([^>]*)>(.*?)</pre>", re.S)
HIDDEN = re.compile(r"\bt-only[012]\b")
INKS = {"ok", "warn", "err", "acc", "i1", "i2", "i3", "i4", "sweep", "squig",
        "squig-acc", "b", "loc", "tk-ok", "tk-warn", "tk-err", "tk-acc",
        "tk-mute", "tk-ghost"}
# The intention a component class resolves to, for attribution purposes.
ALIAS = {"tk-ok": "ok", "tk-warn": "warn", "tk-err": "err", "tk-acc": "acc",
         "tk-mute": "i3", "tk-ghost": "i4"}

# The subcomponent classes resolve intentions too, and a glyph inside one is
# still a glyph wearing that intention. Derived from the inventory rather than
# restated, so the two cannot drift: restating it is the defect the
# subcomponent layer exists to remove, and it would be absurd to reintroduce
# it here.
_INTENTION_TO_INK = {
    "ink-1": "i1", "ink-2": "i2", "ink-3": "i3", "ink-4": "i4",
    "accent": "acc", "warning": "warn", "success": "ok", "danger": "err",
}
try:
    from taxonomy import INTENTION_OF as _SUB

    for _cls, _intention in _SUB.items():
        ALIAS[_cls] = _INTENTION_TO_INK[_intention]
        INKS.add(_cls)
except ImportError:  # pragma: no cover - the checker still works standalone
    pass


def innermost_ink(stack: list[set[str]]) -> str | None:
    """The nearest enclosing class that names an ink."""
    for classes in reversed(stack):
        for c in classes:
            c = ALIAS.get(c, c)
            if c in INKS and c not in ("b", "loc", "squig", "squig-acc", "sweep"):
                return c
    return None


def main() -> int:
    src = pathlib.Path(sys.argv[1]).read_text()
    bad: collections.Counter = collections.Counter()
    seen: collections.Counter = collections.Counter()
    unknown: collections.Counter = collections.Counter()
    where: list[str] = []

    for pre in PRE.finditer(src):
        attrs, body = pre.group(1), pre.group(2)
        base_line = src[: pre.start(2)].count("\n") + 1
        if 'data-pane="before"' in attrs:
            continue
        stack: list[set[str]] = []
        hide = 0
        for m in SPAN.finditer(body):
            closing, tag_attrs, text = m.group(1), m.group(2), m.group(3)
            if text is not None:
                if hide:
                    continue
                # A comment that *quotes* a glyph is prose, not a rendered
                # state. The config specimens explain `▲ +22s` in a comment,
                # and holding that to the warning-ink rule would be asking a
                # sentence to be a status line.
                if html.unescape(text).lstrip().startswith("#"):
                    continue
                ink = innermost_ink(stack)
                for ch in html.unescape(text):
                    if ord(ch) <= 0x7E:
                        continue
                    if ch not in TABLE:
                        unknown[ch] += 1
                        continue
                    allowed = TABLE[ch]
                    seen[ch] += 1
                    if allowed is not None and ink not in allowed:
                        bad[(ch, ink or "(none)", tuple(sorted(allowed)))] += 1
                        line = base_line + body[: m.start()].count("\n")
                        where.append(
                            "      line %d: %s in %s" % (line, ch, ink or "(none)")
                        )
                continue
            if closing:
                if hide:
                    hide -= 1
                elif stack:
                    stack.pop()
                continue
            classes = set((CLASS.search(tag_attrs or "") or ["", ""])[1].split()) \
                if CLASS.search(tag_attrs or "") else set()
            if HIDDEN.search(tag_attrs or "") or hide:
                hide += 1
            else:
                stack.append(classes)

    print("glyphs checked against the table : %d" % sum(seen.values()))
    print("glyphs not in the table          : %d" % len(unknown))
    for ch, n in unknown.most_common():
        print("      %s U+%04X x%d" % (ch, ord(ch), n))
    print("intention mismatches             : %d" % sum(bad.values()))
    for (ch, got, allowed), n in bad.most_common():
        print("      %s in %-8s x%-3d  table says %s"
              % (ch, got, n, "/".join(allowed)))
    for w in where:
        print(w)

    failures = sum(bad.values()) + len(unknown)
    print()
    print("semantic violations: %d" % failures)
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
