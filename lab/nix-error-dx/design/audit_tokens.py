#!/usr/bin/env python3
"""Enforce the three-layer token rule on the page's own source.

The page argues that a view names a component, a component names one
intention, and only the intention layer resolves a primitive. That argument
is checkable against the document itself, and the document is the first place
it should hold.

Four properties:

1. **No primitive outside the palette block.** A raw hex anywhere else is a
   view or a component reaching past two layers. This includes SVG
   presentation attributes, which are easy to forget because they are not
   CSS.
2. **No component rule resolves a primitive.** A `.tk-*` or `.chip-*` rule
   may only reference `var(--…)`.
3. **No dead tokens.** A custom property defined and never referenced is a
   decision nobody made.
4. **No undefined classes.** A class used in the body with no rule behind it
   renders as nothing and silently loses its meaning.

Usage: audit_tokens.py <page.html>
"""

from __future__ import annotations

import collections
import pathlib
import re
import sys

STYLE = re.compile(r"<style>(.*?)</style>", re.S)
# LAYER 0 is the only place a primitive may appear.
PALETTE = re.compile(r"/\*\s*═+\s*LAYER 0.*?(?=/\*\s*═+\s*LAYER [1-9])", re.S)
HEX = re.compile(r"#[0-9a-fA-F]{3,8}\b")
DEFINE = re.compile(r"(--[a-z0-9-]+)\s*:")
USE = re.compile(r"var\((--[a-z0-9-]+)")
CLASS_RULE = re.compile(r"\.([a-zA-Z][\w-]*)")
CLASS_USE = re.compile(r'class="([^"]*)"')
COMPONENT_RULE = re.compile(r"^\.(tk-[\w-]+|chip-[\w-]+|flow|masthead)\{([^}]*)\}", re.M)

# Classes the tier simulator and the scripts drive, never styled by name here.
DYNAMIC_OK = {"t-min1", "t-min2", "t-min3", "t-only0", "t-only1", "t-only2"}

# A hex inside <code> or a value cell is the page PRINTING a token, not a view
# USING one. The palette table has to show its own hexes or it documents
# nothing, and the three-layer explanation quotes a primitive as its example.
DOCUMENTED_HEX = re.compile(
    r"<code>[^<]*#[0-9a-fA-F]{3,8}[^<]*</code>"
    r'|<td class="val">\s*#[0-9a-fA-F]{3,8}\s*</td>'
)

# Runtime tokens are measured in terminal cells, lines and renderer
# milliseconds, so this page cannot apply them and "never referenced in CSS"
# is their correct state. See LAYER 1b.
RUNTIME_PREFIX = "--xi-"


def main() -> int:
    page = pathlib.Path(sys.argv[1])
    src = page.read_text()
    m = STYLE.search(src)
    if not m:
        print("no <style> block found")
        return 1
    css = m.group(1)
    body = src[: m.start()] + src[m.end() :]
    failures = 0

    # ---- 1. primitives only in the palette -------------------------------
    pal = PALETTE.search(css)
    pal_span = (pal.start(), pal.end()) if pal else (0, 0)
    stray_css = [
        h.group(0)
        for h in HEX.finditer(css)
        if not (pal_span[0] <= h.start() < pal_span[1])
    ]
    # Blank out the spans where a hex is being documented rather than used,
    # keeping the offsets so nothing else shifts.
    documented = DOCUMENTED_HEX.sub(lambda m: " " * len(m.group(0)), body)
    stray_body = collections.Counter(HEX.findall(documented))

    print("primitives outside LAYER 0")
    print("  in the stylesheet : %d" % len(stray_css))
    for h in sorted(set(stray_css)):
        print("      %s" % h)
    print("  in the body       : %d occurrence(s), %d distinct"
          % (sum(stray_body.values()), len(stray_body)))
    for h, n in stray_body.most_common():
        print("      %-10s x%d" % (h, n))
    failures += len(stray_css) + sum(stray_body.values())

    # ---- 2. component rules resolve intentions, never primitives ---------
    bad_component = [
        (name, decl) for name, decl in COMPONENT_RULE.findall(css) if HEX.search(decl)
    ]
    print()
    print("component rules resolving a primitive : %d" % len(bad_component))
    for name, decl in bad_component:
        print("      .%s{%s}" % (name, decl))
    failures += len(bad_component)

    # ---- 3. dead custom properties ---------------------------------------
    defined = set(DEFINE.findall(css))
    used = set(USE.findall(css)) | set(USE.findall(body))
    runtime = {d for d in defined if d.startswith(RUNTIME_PREFIX)}
    dead = sorted(defined - used - runtime)
    # A runtime token still has to be printed somewhere, or the reader never
    # meets the value. The token tables spell them dotted (`t.reveal`), so
    # that is what is looked for.
    # The dotted spelling only. Matching a bare last segment would pass on
    # coincidence: `measure-live` would be "documented" by the word "live"
    # appearing anywhere on the page, which is how a checker starts lying.
    undocumented = sorted(
        r for r in runtime
        if r.removeprefix(RUNTIME_PREFIX).replace("-", ".", 1) not in body
    )
    print()
    print("defined custom properties : %d" % len(defined))
    print("  of which runtime (--xi-): %d" % len(runtime))
    print("never referenced          : %d" % len(dead))
    for d in dead:
        print("      %s" % d)
    print("runtime, never documented : %d" % len(undocumented))
    for d in undocumented:
        print("      %s" % d)
    failures += len(dead) + len(undocumented)

    # ---- 4. classes used but never defined -------------------------------
    styled = set(CLASS_RULE.findall(css))
    used_classes: set[str] = set()
    for attr in CLASS_USE.findall(body):
        used_classes.update(attr.split())
    undefined = sorted(used_classes - styled - DYNAMIC_OK)
    # ---- 5. tokens named at a call site but never declared ---------------
    # A wire note that says `ci.tick = 30s` is naming a token. If no table row
    # declares it, that token was invented at the call site, which is the one
    # thing a design system exists to prevent. Spotting it needs no judgement:
    # the dotted spelling is distinctive.
    declared_rows = set()
    for cell in re.findall(r'<td class="tok">(.*?)</td>', src, re.S):
        for name in re.findall(r"[a-z][a-z0-9]*\.[a-z][a-z0-9_]*", cell):
            declared_rows.add(name)
    cited: collections.Counter = collections.Counter()
    for frag in re.findall(r"<code>([^<]*)</code>", body):
        for name in re.findall(r"\b([a-z][a-z0-9]*\.[a-z][a-z0-9_]*)\b", frag):
            cited[name] += 1
    # Flakerefs, file names and command fragments also contain a dot.
    # `inputs.drvs` is a field of nix's derivation JSON, not an xi token; the
    # rest are flakerefs, file names and command fragments.
    NOT_A_TOKEN = re.compile(
        r"^(nix|xi|flake|default|self|github|path|file|ssh|s3|local|inputs|"
        r"cache|config|sources|push|build|deploy|system|home|os|darwin)\.|"
        r"\.(nix|toml|rs|md|json|jsonl|lock|py|sh|service|org|html|drv|c|h|txt)$"
    )
    orphan = sorted(
        n for n in cited
        if n not in declared_rows and not NOT_A_TOKEN.search(n)
    )
    print()
    print("dotted token names cited in prose : %d" % len(cited))
    print("cited but never declared          : %d" % len(orphan))
    for n in orphan:
        print("      %s  (x%d)" % (n, cited[n]))
    failures += len(orphan)

    print()
    print("classes used in the body  : %d" % len(used_classes))
    print("used but never styled     : %d" % len(undefined))
    for c in undefined:
        print("      .%s" % c)
    failures += len(undefined)

    print()
    print("token violations: %d" % failures)
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
