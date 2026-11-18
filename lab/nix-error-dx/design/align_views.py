#!/usr/bin/env python3
"""Snap a specimen's right-aligned fields and rules to one measure.

Every console block on this page is a claim about column alignment, so a
trailing duration that lands one column off is not a cosmetic slip: it is the
document contradicting its own thesis. Padding by eye in HTML, where a run of
spaces sits between two span tags, is how the slips happen in the first place.

For each named specimen this adjusts, per line:

  * the space run before a short trailing field, so the rendered line ends
    exactly at the measure;
  * a run of fill characters in a rule or a box edge, so the rule ends there
    too.

Lines with no right-aligned field and no fill run are left alone, as are lines
whose rendered length is nowhere near the measure, which is what keeps a log
line or a left-flowing status from being stretched into a lie.

Only the tier-3 rendering is measured. A tier-0 alternative is plain text by
construction and has no columns to keep.

Usage: align_views.py <page.html> <measure> <specimen name substring>...
"""

from __future__ import annotations

import html
import pathlib
import re
import sys

TAG = re.compile(r"<[^>]*>")
SPEC = re.compile(r'(class="spec__name">([^<]*)</span>.*?<pre[^>]*>)(.*?)(</pre>)', re.S)
# Candidate gaps: every run of two or more spaces that is not inside a tag.
GAP = re.compile(r" {2,}")
# A rule or box edge: a run of one fill character, optionally closed.
FILL = re.compile(r"(.*?)([─━·]{6,})(.*)$")
HIDE = re.compile(r'class="[^"]*\b(t-only0|t-only1|t-only2)\b')


def rendered(line: str) -> str:
    return html.unescape(TAG.sub("", line))


def strip_hidden(line: str, state: list[int]) -> str:
    """Return the line with spans pinned below tier 3 removed.

    `state` carries the open-hidden-span depth across lines, since a tier-0
    alternative spans many lines and only its first carries the class.
    Returns the line unchanged when nothing on it is hidden, which is the
    signal the caller uses to decide the line is safe to re-pad.
    """
    out, i = [], 0
    for m in re.finditer(r"<(/?)span([^>]*)>", line):
        if not state[0]:
            out.append(line[i : m.start()])
            out.append(m.group(0))
        i = m.end()
        if m.group(1):
            # Inside a hidden span nothing was emitted, so this close is
            # already absent; outside one it was emitted and belongs.
            if state[0]:
                state[0] -= 1
            continue
        if HIDE.search(m.group(2)) or state[0]:
            if not state[0]:
                out.pop()        # un-emit the opening tag we just wrote
            state[0] += 1
    if not state[0]:
        out.append(line[i:])
    return "".join(out)


def fix_line(line: str, width: int) -> str:
    cur = len(rendered(line))
    if cur == width:
        return line

    # A rule or a box edge: the fill run reaches the end of the line, give or
    # take a single closing corner. A bar cell run never does, because a bar
    # is followed by its numbers, so this cannot stretch a progress bar.
    m = FILL.search(line)
    if m and len(rendered(m.group(3))) <= 1:
        fill = m.group(2)[0]
        delta = width - cur
        if len(m.group(2)) + delta >= 4:
            return m.group(1) + fill * (len(m.group(2)) + delta) + m.group(3)

    # A right-aligned trailing field: the last gap of two or more spaces, with
    # a short field after it. The field may contain single spaces, so it is
    # found by scanning gaps from the right rather than by one regex, which is
    # what lets `in 3m 41s` be recognised as one field and not three.
    # A line already close to the measure was written to reach it and is one
    # gap short; a line far from it is flowing left on purpose. Widening this
    # window does not align more lines, it fabricates columns: a transfer rate
    # that merely happened to follow two spaces gets shoved to the right
    # margin, where the reader will take it for a field that it is not.
    if abs(width - cur) > 10:
        return line
    tags = [(t.start(), t.end()) for t in TAG.finditer(line)]
    for m in reversed(list(GAP.finditer(line))):
        if any(a < m.start() < b for a, b in tags):
            continue  # whitespace inside an attribute, not a layout gap
        field = rendered(line[m.end() :])
        if not field or field != field.strip():
            continue
        if len(field) > 14 or GAP.search(field):
            continue
        pad = len(m.group(0)) + (width - cur)
        if pad >= 2:
            return line[: m.start()] + " " * pad + line[m.end() :]
        return line
    return line


def main() -> int:
    page = pathlib.Path(sys.argv[1])
    width = int(sys.argv[2])
    wanted = [w.lower() for w in sys.argv[3:]]
    src = page.read_text()
    touched = 0

    def do_spec(m: re.Match) -> str:
        nonlocal touched
        if not any(w in m.group(2).lower() for w in wanted):
            return m.group(0)
        state = [0]
        out = []
        for line in m.group(3).split("\n"):
            visible = strip_hidden(line, state)
            if not rendered(visible).strip():
                out.append(line)
                continue
            # The last line of a tier-3 variant is usually also the line that
            # opens the tier-0 alternative, so "carries hidden content" cannot
            # mean "skip": that would leave every block's summary row unaligned.
            # Re-pad the visible prefix and put the hidden tail back untouched.
            if visible != line:
                if not line.startswith(visible):
                    out.append(line)
                    continue
                new = fix_line(visible, width) + line[len(visible) :]
            else:
                new = fix_line(line, width)
            touched += new != line
            out.append(new)
        return m.group(1) + "\n".join(out) + m.group(4)

    src = SPEC.sub(do_spec, src)
    page.write_text(src)
    print("adjusted %d line(s) to a %d-column measure" % (touched, width))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
