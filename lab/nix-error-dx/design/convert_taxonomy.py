#!/usr/bin/env python3
"""Move every console value onto its atom or molecule class.

Two cases, and the second is why the first pass under-reached:

  whole span   <span class="i3">1m04s</span>
               -> <span class="at-dur">1m04s</span>

  mixed span   <span class="i4">    └ ⋮ 3 elided</span>
               -> <span class="i4">    └ </span><span class="mol-elision">⋮ 3 elided</span>

The second is a SPLIT: structure keeps its class, the value takes its own.
Without it, an elision sitting behind a tree connector is invisible to the
rule, which is exactly where the page was hiding fifteen of them.

Text is never touched, only the spans around it. `text_fingerprint.py`
proves that.

Usage: convert_taxonomy.py <page.html> [--apply]
"""

from __future__ import annotations

import collections
import html
import pathlib
import re
import sys

from taxonomy import CLASS_OF, INTENTION_OF, classify_whole, find_inside

LEAF_SPAN = re.compile(r'<span class="([^"]*)">([^<]*)</span>')
PRE = re.compile(r"<pre\b([^>]*)>(.*?)</pre>", re.S)
TIER = re.compile(r"\bt-(?:min|only)[0-3]\b")
OLD = re.compile(r"\bsc-[a-z-]+\b")

_INK_TO_INTENTION = {
    "i1": "ink-1", "i2": "ink-2", "i3": "ink-3", "i4": "ink-4",
    "acc": "accent", "ok": "success", "warn": "warning", "err": "danger",
}


def _intention_of_classes(classes: str) -> str | None:
    for c in classes.split():
        if c in _INK_TO_INTENTION:
            return _INK_TO_INTENTION[c]
        if c in INTENTION_OF:
            return INTENTION_OF[c]
    return None


def convert(src: str):
    whole = collections.Counter()
    split = collections.Counter()

    def fix_pre(pm: re.Match) -> str:
        attrs, body = pm.group(1), pm.group(2)
        if 'data-pane="before"' in attrs:
            return pm.group(0)

        def fix_span(m: re.Match) -> str:
            classes, raw = m.group(1), m.group(2)
            if TIER.search(classes):
                return m.group(0)
            text = html.unescape(raw)
            keep_bold = [c for c in classes.split() if c == "b"]

            name = classify_whole(text)
            if name is not None:
                new = CLASS_OF[name]
                if new in classes.split():
                    return m.group(0)
                whole[(name, classes)] += 1
                return '<span class="%s">%s</span>' % (
                    " ".join([new] + keep_bold), raw
                )

            hits = find_inside(text)
            if not hits:
                return m.group(0)
            # Rebuild: structure keeps `classes`, each value takes its class.
            out, pos = [], 0
            for start, end, nm in hits:
                new = CLASS_OF[nm]
                if new in classes.split():
                    continue
                if start > pos:
                    out.append('<span class="%s">%s</span>'
                               % (classes, _esc(text[pos:start])))
                out.append('<span class="%s">%s</span>'
                           % (" ".join([new] + keep_bold), _esc(text[start:end])))
                pos = end
                split[(nm, classes)] += 1
            if pos == 0:
                return m.group(0)
            if pos < len(text):
                out.append('<span class="%s">%s</span>'
                           % (classes, _esc(text[pos:])))
            return "".join(out)

        return "<pre%s>%s</pre>" % (attrs, LEAF_SPAN.sub(fix_span, body))

    out = PRE.sub(fix_pre, src)
    # The first pass's prefix is retired; its classes are renamed in place.
    return out, whole, split


def _esc(s: str) -> str:
    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def _report(title: str, counter: collections.Counter) -> int:
    recolour = 0
    if not counter:
        return 0
    print(title)
    for (name, old), n in sorted(counter.items(), key=lambda kv: -kv[1]):
        want = INTENTION_OF[CLASS_OF[name]]
        same = _intention_of_classes(old) == want
        recolour += 0 if same else n
        print("      %-18s from %-16s x%-4d %s"
              % (name, old or "(none)", n, "" if same else "<-- RECOLOURS"))
    print()
    return recolour


def main() -> int:
    path = pathlib.Path(sys.argv[1])
    src = path.read_text()
    out, whole, split = convert(src)
    r1 = _report("reclassified whole spans:", whole)
    r2 = _report("split out of a mixed span:", split)
    print("%d whole, %d split, %d recolour(s)"
          % (sum(whole.values()), sum(split.values()), r1 + r2))
    if "--apply" in sys.argv:
        path.write_text(out)
        print("applied")
    else:
        print("dry run; pass --apply to write")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
