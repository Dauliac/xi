#!/usr/bin/env python3
"""Render captured terminal bytes the way a terminal would, then emit plain text.

Reads stdin, writes stdout. Used by run.sh to derive a diffable .txt from a
pty capture while the raw .ansi bytes are kept alongside it.

Naively *stripping* ANSI is wrong for nix: its progress bar overdraws lines
with CR / CUP / erase-line sequences, so stripping leaves the tail of the
longer previous line glued onto the shorter new one ("error:g <path>...").
We therefore interpret the handful of sequences nix actually uses and drop
the rest.
"""

import re
import sys

CSI = re.compile(r"\x1b\[([0-9;?]*)([ -/]*)([@-~])")
OSC = re.compile(r"\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)")
ESC1 = re.compile(r"\x1b[@-Z\\-_]")


class Line:
    """A single terminal line: a character buffer plus a cursor column."""

    __slots__ = ("buf", "col")

    def __init__(self) -> None:
        self.buf: list[str] = []
        self.col = 0

    def write(self, text: str) -> None:
        for ch in text:
            while len(self.buf) <= self.col:
                self.buf.append(" ")
            self.buf[self.col] = ch
            self.col += 1

    def erase_all(self) -> None:
        self.buf = []
        self.col = 0

    def erase_to_end(self) -> None:
        del self.buf[self.col :]

    def erase_to_start(self) -> None:
        for i in range(min(self.col, len(self.buf))):
            self.buf[i] = " "

    def text(self) -> str:
        return "".join(self.buf).rstrip()


def render(data: str) -> str:
    data = OSC.sub("", data)
    lines = [Line()]
    cur = lines[-1]
    i = 0
    n = len(data)

    while i < n:
        m = CSI.match(data, i)
        if m:
            params, _inter, final = m.groups()
            nums = [int(p) for p in params.split(";") if p.isdigit()]
            first = nums[0] if nums else 0
            if final == "K":  # erase in line
                if first == 0:
                    cur.erase_to_end()
                elif first == 1:
                    cur.erase_to_start()
                else:
                    cur.erase_all()
            elif final == "G":  # cursor to absolute column (1-based)
                cur.col = max(0, (first or 1) - 1)
            elif final in ("A", "F"):
                # Cursor up / previous line. nix uses this to redraw the
                # progress block. Treat the lines it climbs over as
                # transient and drop them.
                count = max(1, first)
                for _ in range(count):
                    if len(lines) > 1:
                        lines.pop()
                cur = lines[-1]
                if final == "F":
                    cur.col = 0
            # Everything else (SGR colours, cursor hide/show, sync markers)
            # has no effect on the plain-text rendering.
            i = m.end()
            continue

        m = ESC1.match(data, i)
        if m:
            i = m.end()
            continue

        ch = data[i]
        if ch == "\n":
            lines.append(Line())
            cur = lines[-1]
        elif ch == "\r":
            cur.col = 0
        elif ch == "\t":
            cur.write(" " * (8 - (cur.col % 8)))
        elif ch == "\x08":
            cur.col = max(0, cur.col - 1)
        else:
            cur.write(ch)
        i += 1

    return "\n".join(line.text() for line in lines)


def main() -> None:
    data = sys.stdin.buffer.read().decode("utf-8", errors="replace")
    out = render(data)
    # Collapse the trailing blank lines a progress bar leaves behind.
    sys.stdout.write(out.rstrip("\n") + "\n")


if __name__ == "__main__":
    main()
