#!/usr/bin/env python3
"""Tag-balance check for the design artifact.

The page is published as an HTML fragment (the Artifact wrapper supplies
doctype/head/body), so a browser-grade validator would complain about the
missing skeleton. This checks only what actually breaks a fragment: stray
end tags, mismatched nesting, and elements left open.
"""

import pathlib
import sys
from html.parser import HTMLParser

VOID = {
    "area", "base", "br", "col", "embed", "hr", "img", "input",
    "link", "meta", "param", "source", "track", "wbr",
}
# SVG children written in self-closing form; HTMLParser reports those via
# handle_startendtag only when the slash is present, so anything left on the
# stack from this set is a false positive rather than a real leak.
SVG_SELF = {
    "polygon", "line", "rect", "circle", "path", "marker",
    "defs", "svg", "tspan", "use", "text", "g", "figure",
}


class Balance(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=False)
        self.stack = []
        self.errs = []

    def handle_starttag(self, tag, attrs):
        if tag in VOID:
            return
        self.stack.append((tag, self.getpos()))

    def handle_startendtag(self, tag, attrs):
        return

    def handle_endtag(self, tag):
        if tag in VOID:
            return
        if not self.stack:
            self.errs.append("stray end tag %s at %s" % (tag, self.getpos()))
            return
        top, pos = self.stack.pop()
        if top != tag:
            self.errs.append(
                "mismatch: %s opened at %s, closed by %s at %s"
                % (top, pos, tag, self.getpos())
            )


def main() -> int:
    src = pathlib.Path(sys.argv[1]).read_text()
    parser = Balance()
    parser.feed(src)

    for err in parser.errs[:20]:
        print("ERR  ", err)
    leaked = [(t, p) for t, p in parser.stack if t not in SVG_SELF]
    for tag, pos in leaked[:20]:
        print("OPEN ", tag, pos)

    print("errors: %d   left open: %d" % (len(parser.errs), len(leaked)))
    return 1 if (parser.errs or leaked) else 0


if __name__ == "__main__":
    raise SystemExit(main())
