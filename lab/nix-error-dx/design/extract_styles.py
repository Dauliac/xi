#!/usr/bin/env python3
"""Move every inline style attribute into the component token layer.

The page argues for a three-layer token system and then carried 66 inline
style attributes, four of them raw hex. That is the system's own rule broken
in its own source: a view may name a component, a component may name one
intention, and only the intention layer resolves a primitive. An inline
`style="background:#c62828"` skips all three.

Usage: extract_styles.py <page.html>
"""

import pathlib
import re
import sys

# inline value -> component class
MAP = {
    "color:var(--success)": "tk-ok",
    "color:var(--warning)": "tk-warn",
    "color:var(--danger)": "tk-err",
    "color:var(--accent)": "tk-acc",
    "color:var(--ink-3)": "tk-mute",
    "color:var(--ink-4)": "tk-ghost",
    "font-size:1.15rem": "tk-glyph",
    "background:#c62828": "chip-err",
    "background:#b26a00": "chip-warn",
    "background:#1f8a56": "chip-ok",
    "background:#0b6ea8": "chip-acc",
    "margin:1.2rem 0": "flow",
    "padding-top:3.5rem": "masthead",
}

# The component-layer rules these classes resolve to. Only the chips touch a
# primitive, and they do it through the intention tokens rather than a hex.
CSS = """
/* ═══ LAYER 2  -  COMPONENT (document surface) ════════════════════════
   Extracted from inline style attributes. A view names one of these and
   never an intention directly, and never a primitive at all. */
.tk-ok{color:var(--success)}
.tk-warn{color:var(--warning)}
.tk-err{color:var(--danger)}
.tk-acc{color:var(--accent)}
.tk-mute{color:var(--ink-3)}
.tk-ghost{color:var(--ink-4)}
.tk-glyph{font-size:1.15rem; line-height:1}
.chip-err{background:var(--danger)}
.chip-warn{background:var(--warning)}
.chip-ok{background:var(--success)}
.chip-acc{background:var(--accent)}
.flow{margin:var(--block-section) 0}
.masthead{padding-top:3.5rem}
"""

STYLE = re.compile(r'\s+style="([^"]+)"')
CLASS = re.compile(r'class="([^"]*)"')


def main() -> int:
    page = pathlib.Path(sys.argv[1])
    src = page.read_text()
    unmapped: dict[str, int] = {}
    moved = 0

    def swap(m: re.Match) -> str:
        nonlocal moved
        value = m.group(1).strip()
        cls = MAP.get(value)
        if not cls:
            unmapped[value] = unmapped.get(value, 0) + 1
            return m.group(0)
        moved += 1
        # Stash the class so the second pass can fold it into class="".
        return ' data-tkclass="%s"' % cls

    src = STYLE.sub(swap, src)

    # Fold each stashed class into the element's existing class attribute,
    # or add one when the element has none.
    def fold(line: str) -> str:
        while True:
            m = re.search(r'<([a-z]+)([^>]*?)\s+data-tkclass="([^"]+)"([^>]*)>', line)
            if not m:
                return line
            tag, pre, cls, post = m.groups()
            attrs = pre + post
            cm = CLASS.search(attrs)
            if cm:
                attrs = attrs.replace(
                    cm.group(0), 'class="%s %s"' % (cm.group(1), cls), 1
                )
            else:
                attrs = ' class="%s"%s' % (cls, attrs)
            line = line[: m.start()] + "<%s%s>" % (tag, attrs) + line[m.end() :]

    src = "\n".join(fold(l) for l in src.split("\n"))

    # Append the component rules just before the reduced-motion block, so they
    # sit at the end of the cascade with the rest of the component layer.
    anchor = "@media (prefers-reduced-motion:reduce){"
    assert anchor in src, "cannot find the CSS anchor"
    src = src.replace(anchor, CSS.strip() + "\n\n" + anchor, 1)

    page.write_text(src)
    print("moved %d inline style(s) into the component layer" % moved)
    for value, n in sorted(unmapped.items(), key=lambda kv: -kv[1]):
        print("  unmapped x%-3d %s" % (n, value))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
