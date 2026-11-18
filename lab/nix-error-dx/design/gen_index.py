#!/usr/bin/env python3
"""Generate the atom and molecule tables, and the hamburger component index.

Three things that must never be maintained by hand, because all three go
stale the first time a specimen is added:

  GEN:atoms      the atom table, from `taxonomy.ATOMS`
  GEN:molecules  the molecule table, from `taxonomy.MOLECULES`, with the
                 composition column that is the whole point of the level
  GEN:index      every part of the system, grouped by level then by domain,
                 each entry linking to its specimen

Each region is delimited by `<!-- GEN:name -->` and `<!-- /GEN:name -->` and
is rewritten in place, so running this twice is a no-op.

Usage: gen_index.py <page.html> [--apply]
"""

from __future__ import annotations

import collections
import html
import pathlib
import re
import sys

from taxonomy import ATOMS, LEVEL_NAMES, MOLECULES

SPEC = re.compile(
    r'<div class="spec(?: wide)?" id="([^"]+)" data-level="(\d)" '
    r'data-domain="([^"]+)"[^>]*>'
)
SPEC_NAME = re.compile(r'class="spec__name">([^<]*)</span>')
SECTION_H2 = re.compile(r'<section id="([^"]+)">\s*<div class="sec-head">'
                        r'<span class="sec-num">\d+</span><h2>([^<]*)</h2>')


def region(src: str, name: str, body: str) -> str:
    open_tag, close_tag = "<!-- GEN:%s -->" % name, "<!-- /GEN:%s -->" % name
    pat = re.compile(re.escape(open_tag) + r".*?" + re.escape(close_tag), re.S)
    if not pat.search(src):
        raise SystemExit("no GEN:%s region in the page" % name)
    return pat.sub(lambda _m: open_tag + "\n" + body + "\n" + close_tag, src)


def _table(anchor: str, head: str, rows: list[str]) -> str:
    return (
        '  <div class="tbl-scroll" id="%s">\n  <table>\n' % anchor
        + "    <thead><tr>" + head + "</tr></thead>\n"
        + "    <tbody>\n" + "\n".join(rows) + "\n    </tbody>\n  </table>\n  </div>"
    )


def atom_table() -> str:
    rows = []
    for name, d in ATOMS.items():
        rows.append(
            '      <tr><td class="tok">.%s</td><td class="why">%s</td>'
            '<td class="val">%s</td><td class="why">%s</td>'
            '<td class="why">%s</td></tr>'
            % (d["cls"], name, html.escape(d["ex"]), d["ink"], d["why"])
        )
    return _table(
        "atoms",
        "<th>Class</th><th>Atom</th><th>Example</th>"
        "<th>Intention</th><th>Why that one</th>",
        rows,
    )


def molecule_table() -> str:
    rows = []
    for name, d in MOLECULES.items():
        rows.append(
            '      <tr><td class="tok">.%s</td><td class="why">%s</td>'
            '<td class="val">%s</td><td class="why">%s</td>'
            '<td class="why">%s</td><td class="why">%s</td></tr>'
            % (d["cls"], name, html.escape(d["ex"]), d["composes"],
               d["ink"], d["why"])
        )
    return _table(
        "molecules",
        "<th>Class</th><th>Molecule</th><th>Example</th>"
        "<th>Composes</th><th>Intention</th><th>Why that one</th>",
        rows,
    )


def domain_label(titles: dict[str, str], domain: str) -> str:
    """A short, consistent label for a domain.

    Section headings carry two kinds of noise the index must not inherit: a
    `Components · ` prefix, and a colon followed by the section's argument
    ("Remotes: two of them, and the mapping neither has"). Both are right in a
    heading and wrong in a one-word column.
    """
    raw = titles.get(domain, domain)
    raw = raw.split("·")[-1]
    raw = raw.split(":")[0]
    return raw.strip().capitalize()


def index_panel(src: str) -> str:
    titles = {m.group(1): m.group(2) for m in SECTION_H2.finditer(src)}
    by_level: dict[int, dict[str, list[tuple[str, str]]]] = collections.defaultdict(
        lambda: collections.defaultdict(list)
    )

    # Specimens first, so a taxonomy entry that also has a specimen links to
    # the specimen rather than appearing twice under two different domains.
    spec_target: dict[str, str] = {}
    for m in SPEC.finditer(src):
        sid, level, domain = m.group(1), int(m.group(2)), m.group(3)
        nm = SPEC_NAME.search(src, m.end(), m.end() + 400)
        name = nm.group(1) if nm else sid
        spec_target[name] = sid
        by_level[level][domain_label(titles, domain)].append((name, sid))

    # L2 and L3 come from the taxonomy; entries with no specimen point at the
    # generated table instead.
    for name, d in ATOMS.items():
        if name in spec_target:
            continue
        by_level[2][d["domain"].capitalize()].append((name, "atoms"))
    for name, d in MOLECULES.items():
        if name in spec_target:
            continue
        by_level[3][d["domain"].capitalize()].append((name, "molecules"))

    out = []
    for level in sorted(by_level):
        title, gloss = LEVEL_NAMES[level]
        out.append('    <section class="ix__level">')
        out.append('      <h3>L%d <b>%s</b> <span>%s</span></h3>'
                   % (level, title, gloss))
        for domain in sorted(by_level[level]):
            out.append('      <div class="ix__dom">')
            out.append('        <h4>%s</h4>' % html.escape(domain))
            for name, target in sorted(by_level[level][domain]):
                out.append('        <a class="ix__item" href="#%s">%s</a>'
                           % (target, html.escape(name)))
            out.append("      </div>")
        out.append("    </section>")
    return "\n".join(out)


def main() -> int:
    path = pathlib.Path(sys.argv[1])
    src = path.read_text()
    out = region(src, "atoms", atom_table())
    out = region(out, "molecules", molecule_table())
    out = region(out, "index", index_panel(out))

    n_items = out.count('class="ix__item"')
    print("atoms: %d, molecules: %d, index entries: %d"
          % (len(ATOMS), len(MOLECULES), n_items))
    if "--apply" in sys.argv:
        path.write_text(out)
        print("applied")
    else:
        print("dry run; pass --apply to write")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
