#!/usr/bin/env python3
"""The composition taxonomy: six levels, and what lives at each.

The page had three layers of tokens and three layers of composition, and the
two were never lined up, so things landed at the wrong level and nobody could
tell. `⏸ 24 deps remain` was called an atom. It is not an atom. It is a
glyph, a count, a unit and a label, composed in a fixed order:

    ⏸        24       deps     remain
    glyph    count    unit     label
    └──────────────────────────────┘
              one MOLECULE

Six levels, each one naming only the level below it:

    L0  Primitive   a literal value              #ff6b6b, U+22EE
    L1  Intention   what a value means           danger, ink-4, measure.live
    L2  Atom        one rendered value           1m04s, ./modules/base.nix
    L3  Molecule    a fixed inline phrase        ⋮ 19 derivations elided
    L4  Component   layout, wrapping, fallback   Tree, Frame, StatusList
    L5  View        one invocation's screen      build.tty

Two kinds of atom, and the difference decides what a checker can do:

  - **Shape-gated**: a store path, a duration, an installable. A regex finds
    every one of them, so a checker can demand each wears its class. These
    are the entries below.
  - **Declared**: a derivation name, a unit, a label. No shape distinguishes
    `openssl-3.4.1` from any other word, so no checker can find them. These
    are owned by the component or molecule that renders them, and that
    ownership is the discipline instead.

A molecule's atoms are DOCUMENTED, not marked. The molecule owns their order
and their presentation, which is what makes it a molecule rather than four
things that happen to be adjacent. Marking each one would triple the markup
and buy nothing: the call site cannot reorder them anyway.

This module is the single source. The page's atom and molecule tables are
GENERATED from it by `gen_index.py`, so the two cannot drift; keeping a
second copy by hand is the exact defect this layer exists to remove.
"""

from __future__ import annotations

import re

# ── L2: atoms with a shape a checker can find ────────────────────────────
ATOMS: dict[str, dict] = {
    "DurationMeasured": dict(
        cls="at-dur", pat=r"\d+m ?\d+s|\d+\.\d+s|\d+s|\d+m", ink="ink-3",
        ex="1m04s", domain="quantity",
        why="A fact about the run, not a verdict on it. Bare spelling, so it "
            "cannot be read as a prediction.",
    ),
    "DurationPredicted": dict(
        cls="at-dur-pred", pat=r"~\d+m\d+s|~\d+\.\d+s|~\d+s|~\d+m", ink="ink-3",
        ex="~2m10s", domain="quantity",
        why="<b>The same ink as a measurement, deliberately.</b> The <code>~</code> "
            "already carries the distinction, and encoding it twice is the error "
            "the glyph rule forbids: a second channel that repeats the first buys "
            "nothing and breaks when one of them is stripped.",
    ),
    "Rate": dict(
        cls="at-rate", pat=r"\d+(?:\.\d+)? [KMG]i?B/s", ink="ink-3",
        ex="18 MiB/s", domain="quantity",
        why="Measured, so it reads like every other measurement.",
    ),
    "Rev": dict(
        cls="at-rev", pat=r"\b[0-9a-f]{7}\b(?!-)", ink="ink-3",
        ex="7551cafe", domain="identity",
        why="A fact, not a verdict. It wore the success intention in three "
            "places, which quietly claimed a clean tree. Word-bounded, because "
            "an unbounded 7-hex run matches inside a 32-character store hash.",
    ),
    "OriginLocal": dict(
        cls="at-origin-local", pat=r"\blocal\b", ink="ink-3",
        ex="local", domain="identity",
        why="The unremarkable case, so it must not draw the eye. The one atom "
            "whose shape is an ordinary English word, which is why it is only "
            "matched as a whole field and never inside running prose.",
    ),
    "OriginRemote": dict(
        cls="at-origin-remote", pat=r"@[a-z][\w-]*", ink="accent",
        ex="@builder-01", domain="identity",
        why="The notable case: the machine in front of you is not the one doing "
            "the work. Read from <code>fields[1]</code>, never inferred.",
    ),
    "PathWorktree": dict(
        cls="at-path-work", pat=r"\./[\w./-]+", ink="accent",
        ex="./modules/base.nix", domain="identity",
        why="A path the operator can open. Accent, because on a failure screen "
            "it is the one thing they are meant to act on. The explicit "
            "<code>./</code> is a claim that it is relative to where they are "
            "standing.",
    ),
    "PathInput": dict(
        cls="at-path-input", pat=r"[a-z][\w-]*:/(?!/)[\w./-]+", ink="accent",
        ex="nixpkgs:/lib/modules.nix", domain="identity",
        why="A path inside a flake input. Prefixed by the input and never by "
            "<code>./</code>, which would claim it is the local tree.",
    ),
    "PathStore": dict(
        cls="at-path-store", pat=r"/nix/store/(?:[a-z0-9]{32}|…)-\S*", ink="ink-4",
        ex="/nix/store/0rw4…-source/modules/base.nix", domain="identity",
        why="Ground truth, and deliberately recessed. It survives a rebuild, "
            "which is why it is always printed; it cannot be opened, which is "
            "why it never competes with the path above it. It was wearing three "
            "different inks, one of them brighter than the openable path.",
    ),
    "Installable": dict(
        cls="at-installable", pat=r"\.#[\w.#-]+", ink="accent",
        ex=".#packages.x86_64-linux.myapp", domain="identity",
        why="What the operator asked for, and what they would type to ask "
            "again. Accent for the same reason a working-tree path is.",
    ),
    "Remote": dict(
        cls="at-remote", pat=r"(?:git\+)?(?:https?|s3|ssh|file)://[\w.@/:+-]+",
        ink="ink-2", ex="s3://xi-cache", domain="identity",
        why="A cache or a host, named as a URI. Identity ink, the same as a "
            "derivation name: it says which thing, not how it is going.",
    ),
}

# ── L3: molecules, a fixed inline phrase of atoms ────────────────────────
MOLECULES: dict[str, dict] = {
    "Elision": dict(
        cls="mol-elision",
        pat=r"[⋮…] ?\+?[\d ]+(?: [a-z]+)?(?: elided| more| lines)|\+\d+ more",
        ink="ink-4", ex="⋮ 19 derivations elided", domain="quantity",
        composes="glyph <code>⋮</code> or <code>…</code> + count + unit + label",
        why="What was left out, and how much. A silent cap is forbidden, so the "
            "count is not optional. Recessed because the content is what matters "
            "and this is the note about its absence.",
    ),
    "Remaining": dict(
        cls="mol-remain", pat=r"⏸ [\d ]+ \w+ remain", ink="ink-4",
        ex="⏸ 24 deps remain", domain="quantity",
        composes="glyph <code>⏸</code> + count + unit + label",
        why="Work not started. Recessed, because nothing is happening to it "
            "yet. Carries the waiting glyph, so it survives with no colour.",
    ),
    "InFlight": dict(
        cls="mol-inflight", pat=r"[↓↑] [\d ]+ \w+ing", ink="accent",
        ex="↓ 23 pulling", domain="quantity",
        composes="direction glyph + count + label",
        why="Work moving right now. The accent marks what is live; the "
            "direction glyph says which way.",
    ),
    "DeltaOver": dict(
        cls="mol-delta-over", pat=r"▲ \+\d+m?\d*s|▲ \+\d+%", ink="warning",
        ex="▲ +22s", domain="quantity",
        composes="glyph <code>▲</code> + sign + duration",
        why="Slower than its usual. Something to look at. The sign and the "
            "glyph carry it without colour.",
    ),
    "DeltaUnder": dict(
        cls="mol-delta-under", pat=r"▼ -\d+m?\d*s|▼ -\d+%", ink="success",
        ex="▼ -18s", domain="quantity",
        composes="glyph <code>▼</code> + sign + duration",
        why="Faster than its usual. Good news, so not the warning intention. "
            "The one split in the delta family that is meaning, not drift.",
    ),
}

LEVEL_OF: dict[str, int] = {}
CLASS_OF: dict[str, str] = {}
INTENTION_OF: dict[str, str] = {}
PATTERN_OF: dict[str, str] = {}

for _n, _d in ATOMS.items():
    LEVEL_OF[_n] = 2
    CLASS_OF[_n] = _d["cls"]
    INTENTION_OF[_d["cls"]] = _d["ink"]
    PATTERN_OF[_n] = _d["pat"]
for _n, _d in MOLECULES.items():
    LEVEL_OF[_n] = 3
    CLASS_OF[_n] = _d["cls"]
    INTENTION_OF[_d["cls"]] = _d["ink"]
    PATTERN_OF[_n] = _d["pat"]

NAME_OF_CLASS = {c: n for n, c in CLASS_OF.items()}

LEVEL_NAMES = {
    2: ("Atom", "one rendered value"),
    3: ("Molecule", "a fixed inline phrase of atoms"),
    4: ("Component", "owns layout: alignment, wrapping, elision, tier fallback"),
    5: ("View", "what one invocation prints"),
}

# Matching order is specificity, not declaration order, and getting it wrong
# is silent. Molecules come first because `▲ +22s` ends in a duration-shaped
# tail and the molecule is the truth. Within the atoms, the long structured
# shapes come before the short ones they contain: a store path contains a
# 7-hex run, an installable contains a dotted attribute, a rate contains a
# number. Shortest-first would shred every one of them from the inside.
ATOM_ORDER = [
    "PathStore", "PathInput", "PathWorktree", "Installable", "Remote",
    "Rate", "DurationPredicted", "DurationMeasured",
    "OriginRemote", "Rev", "OriginLocal",
]
assert set(ATOM_ORDER) == set(ATOMS), sorted(set(ATOMS) ^ set(ATOM_ORDER))

ORDER = list(MOLECULES) + ATOM_ORDER
COMPILED = [(n, re.compile(PATTERN_OF[n])) for n in ORDER]
WHOLE = [(n, re.compile(r"^(?:%s)$" % PATTERN_OF[n])) for n in ORDER]


def classify_whole(text: str) -> str | None:
    """The atom or molecule a whole span's text is, or None."""
    s = text.strip()
    if not s:
        return None
    for name, rx in WHOLE:
        if rx.match(s):
            return name
    return None


# A value takes its own intention when it is placed as a FIELD. Inside
# running text, a quoted config value or a runnable command line, the
# enclosing construct owns the ink and the value is just part of a sentence.
#
# The discriminator is the left boundary, and one rule covers every case the
# page actually contains:
#
#   `= derivation  /nix/store/…`   two spaces  -> a field, takes ink-4
#   `$ xi debug /nix/store/…`      one space   -> an argument, stays bright
#   `xi deploy --local .`          after `-`   -> a flag, not an origin
#   `no local build tree`          one space   -> prose, not an origin
#   `"ssh://nix@builder-01"`       after `"`   -> a config value
#   `└ ⋮ 3 elided`                 connector   -> a field
#
# Without it, `\blocal\b` recolours the word "local" in four sentences and
# the `--local` flag twice, which is how a shape-gated rule starts lying.
STRUCTURAL = "│└┌├─⋮…>|"


def _is_field_start(text: str, i: int) -> bool:
    if i == 0:
        return True
    prev = text[i - 1]
    if prev in STRUCTURAL:
        return True
    if prev == " ":
        if i >= 2 and text[i - 2] in " " + STRUCTURAL:
            return True
        return False
    return False


def find_inside(text: str):
    """Yield (start, end, name) for every atom or molecule placed as a field.

    Non-overlapping, most-specific-first.
    """
    taken: list[tuple[int, int]] = []
    out: list[tuple[int, int, str]] = []
    for name, rx in COMPILED:
        for m in rx.finditer(text):
            if not _is_field_start(text, m.start()):
                continue
            if any(not (m.end() <= a or m.start() >= b) for a, b in taken):
                continue
            taken.append((m.start(), m.end()))
            out.append((m.start(), m.end(), name))
    return sorted(out)
