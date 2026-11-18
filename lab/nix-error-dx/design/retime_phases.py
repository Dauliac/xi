#!/usr/bin/env python3
"""Rewrite every phase ribbon to the inline-with-durations form.

The ribbon previously carried only the three states and a total. Putting each
phase's own duration inline keeps it to one line and removes the need for a
separate expanded list in the default report, so this replaces all occurrences
in one pass rather than by hand.

Usage: retime_phases.py <page.html>
"""

import pathlib
import re
import sys

S = '<span class="%s">%s</span>'


def ribbon(total: str) -> str:
    return (
        '<span class="i4">    = </span><span class="i3">phases</span>  '
        + S % ("ok", "✓") + ' <span class="i3">patch</span> <span class="i4">(2s)</span>  '
        + S % ("ok", "✓") + ' <span class="i3">configure</span> <span class="i4">(1ms)</span>  '
        + S % ("ok", "✓") + ' <span class="i3">build</span> <span class="i4">(40s)</span>  '
        + S % ("err", "✖") + ' <span class="i1 b">check</span> <span class="i3">(4s)</span>  '
        + '<span class="i4">○ install</span>'
        + '   <span class="i3">%s</span>' % total
    )


def main() -> int:
    page = pathlib.Path(sys.argv[1])
    src = page.read_text()
    # Each ribbon is exactly one line; match the whole line and swap it.
    pat = re.compile(
        r'^<span class="i4">    = </span><span class="i3">phases</span>  '
        r'<span class="ok">✓</span>.*$',
        re.M,
    )
    found = pat.findall(src)
    if not found:
        print("no phase ribbons found")
        return 1
    # Preserve whatever total each site already stated.
    totals = []
    for line in found:
        m = re.search(r'<span class="i3">(\d[^<]*)</span>\s*$', line)
        totals.append(m.group(1) if m else "46s")

    it = iter(totals)
    src = pat.sub(lambda _m: ribbon(next(it)), src)
    page.write_text(src)
    print("rewrote %d phase ribbons, totals: %s" % (len(found), ", ".join(totals)))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
