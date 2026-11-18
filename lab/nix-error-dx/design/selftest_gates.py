#!/usr/bin/env python3
"""Prove the three newest gates fail on the defect each one claims to catch.

A checker that has only ever been run against a clean page has not been shown
to work; it has been shown not to crash. Each case below injects exactly the
regression the gate exists for and asserts a non-zero exit.

Usage: selftest_gates.py <page.html>
"""

from __future__ import annotations

import pathlib
import subprocess
import sys
import tempfile

SPAN_OPEN = "<" + "span class=%s>"
SPAN_CLOSE = "<" + "/span>"


def span(cls: str, text: str) -> str:
    return (SPAN_OPEN % ('"%s"' % cls)) + text + SPAN_CLOSE


CASES = [
    (
        "audit_taxonomy.py",
        "an atom regressed to a raw ink",
        span("at-rate", "18 MiB/s"),
        span("i3", "18 MiB/s"),
    ),
    (
        "audit_taxonomy.py",
        "a molecule regressed to a raw ink",
        span("mol-remain", "⏸ 24 deps remain"),
        span("i4", "⏸ 24 deps remain"),
    ),
    (
        "audit_taxonomy.py",
        "a class reaching a primitive",
        ".at-rate{color:var(--c-ink-3)}",
        ".at-rate{color:var(--p-ash-500)}",
    ),
    (
        "audit_taxonomy.py",
        "a specimen losing its level",
        ' data-level="4" data-domain="live"',
        ' data-domain="live"',
    ),
    (
        "audit_taxonomy.py",
        "an index entry pointing nowhere",
        '<a class="ix__item" href="#spec-bar"',
        '<a class="ix__item" href="#spec-gone"',
    ),
    (
        "audit_glyph_table.py",
        "a glyph printed with no definition",
        span("mol-elision", "⋮ +9 more"),
        span("mol-elision", "⌁ +9 more"),
    ),
    (
        "audit_frames.py",
        "box chrome returning in its heavy form",
        "\n" + span("i4", "─ graph ──────"),
        "\n" + span("i4", "┏━ graph ──────"),
    ),
]


def main() -> int:
    src = pathlib.Path(sys.argv[1]).read_text()
    here = pathlib.Path(__file__).parent
    failures = 0

    for checker, what, old, new in CASES:
        if src.count(old) < 1:
            print("SKIP  %-24s %s (anchor not found)" % (checker, what))
            failures += 1
            continue
        mutated = src.replace(old, new, 1)
        with tempfile.NamedTemporaryFile(
            "w", suffix=".html", dir=here, delete=False
        ) as fh:
            fh.write(mutated)
            tmp = fh.name
        try:
            rc = subprocess.run(
                [sys.executable, checker, tmp],
                capture_output=True, cwd=here,
            ).returncode
        finally:
            pathlib.Path(tmp).unlink()
        ok = rc != 0
        failures += not ok
        print("%-5s %-24s %s" % ("CAUGHT" if ok else "MISSED", checker, what))

    print()
    print("%d gate(s) failed to catch their own defect" % failures)
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
