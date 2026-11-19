#!/usr/bin/env python3
# Report CIEDE2000 separation between every pair of named colours, as seen normally and under
# simulated deuteranopia, protanopia and tritanopia. Answers "can a reader tell these hues apart",
# which WCAG contrast against a background cannot: two hues can both pass contrast and still be
# the same colour to a dichromat.
"""Usage:
  measure_hue_separation.py                      # the in-tree palette, both schemes, all tiers
  measure_hue_separation.py <name=value> [...] [--threshold N] [--candidate NAME]
  measure_hue_separation.py --scheme dark [--tier ansi_256] [--candidate violet]

A <value> is either a 6-digit sRGB hex (`red=FF6B6B`, `#` optional) or an xterm palette index
written `@N` (`cyan=@37`), because the three tiers a `Primitive` carries are measured separately
and the index tiers are what a terminal actually receives.

With no colour arguments the tool reads `design-system/primitive/src/palette.rs` and measures the
palette as it currently stands, so a clean clone reproduces the published figures without anybody
retyping a hex. `--scheme` picks one scheme, `--tier` one tier; with neither, every combination is
reported and the exit code is 0 regardless, because the incumbent palette does not clear 10
everywhere and a report that failed on that would be reporting a known, filed fact as a regression.

Prints a matrix per vision type, then the worst pair per type and a verdict against the
threshold (default 10, the conventional floor for "different without side-by-side comparison").

--candidate narrows the verdict to one colour's own separations. This is usually the question
you actually have: "may I ADD this hue to a palette I am not otherwise changing". Judging every
pair instead makes an incumbent collision look like the candidate's fault and can make the
verdict unsatisfiable for reasons that have nothing to do with the colour under test.

Provenance: this started life outside the repository, at
`~/.cache/claude/scratch/measure_hue_separation.py`, which is why every accessibility claim in
`openspec/changes/xi-ui-design-system-layers/measurement-fifth-hue.md` and `-t1kr.md` was
unreproducible on a clean clone (bead xi-thzx). The colour science below is that tool's,
unchanged; what is new is palette reading, the index tiers and the no-argument report.

Caveats, because this is a heuristic and not a clinical measurement:
  * The dichromacy simulation is Vienot, Brettel & Mollon (1999): project linear-RGB onto the
    LMS plane the missing cone type collapses to. It models a *complete* dichromat; anomalous
    trichromacy (the common case) separates better than this reports, so the numbers are a
    lower bound.
  * CIEDE2000 was fitted to small differences on surface colours under controlled lighting. On
    simulated colours on an emissive display it ranks pairs usefully but the absolute value
    carries less weight than the ordering.
  * A terminal's own theme sits underneath and is not modelled at all. That caveat bites hardest
    at `--tier ansi_16`, where all sixteen entries are whatever the operator's theme defines and
    the table below is only the xterm default.
  * A 0.0 means "indistinguishable under this model", not "bit-identical on a display".
"""
import pathlib
import re
import sys

# Vienot 1999: linear RGB -> LMS.
RGB_TO_LMS = (
    (17.8824, 43.5161, 4.11935),
    (3.45565, 27.1554, 3.86714),
    (0.0299566, 0.184309, 1.46709),
)

# Its inverse, LMS -> linear RGB.
LMS_TO_RGB = (
    (0.0809444479, -0.130504409, 0.116721066),
    (-0.0102485335, 0.0540193266, -0.113614708),
    (-0.000365296938, -0.00412161469, 0.693511405),
)

# Each dichromacy replaces one cone's response with a combination of the other two, which is
# the projection onto the plane that cone's absence collapses the gamut to.
DICHROMAT = {
    "protanopia": ("L", (0.0, 2.02344, -2.52581)),
    "deuteranopia": ("M", (0.494207, 0.0, 1.24827)),
    "tritanopia": ("S", (-0.395913, 0.801109, 0.0)),
}

# The first sixteen xterm entries. These are the ones an operator's theme overrides, so measuring
# `--tier ansi_16` measures the default and not necessarily what anyone sees; see the caveats.
ANSI_16 = (
    "000000", "800000", "008000", "808000", "000080", "800080", "008080", "C0C0C0",
    "808080", "FF0000", "00FF00", "FFFF00", "0000FF", "FF00FF", "00FFFF", "FFFFFF",
)

# 16..231 is a 6x6x6 cube whose levels are 0 then 55 + 40n; 232..255 is a 24-step grey ramp.
CUBE_LEVELS = (0, 95, 135, 175, 215, 255)

SCHEME_SUFFIX = {"dark": "d", "light": "l"}
TIERS = ("rgb", "ansi_256", "ansi_16")
VISION = ("normal", "deuteranopia", "protanopia", "tritanopia")

# Where the values live. Resolved from this file so the tool works from any working directory,
# and overridable with --palette for measuring a palette that is not checked in yet.
PALETTE = pathlib.Path(__file__).resolve().parent.parent / "design-system/primitive/src/palette.rs"

# One `Primitive::new` line, which is the only shape that file uses. Deliberately strict: a line
# this does not match is a palette that has changed shape, and silently measuring fewer entries
# than exist would be the worst possible failure for a tool whose job is reproducibility.
ENTRY = re.compile(
    r'Primitive::new\(\s*"(?P<name>[\w-]+)"\s*,\s*'
    r"Rgb::new\(\s*(?P<r>0x[0-9A-Fa-f]{2})\s*,\s*(?P<g>0x[0-9A-Fa-f]{2})\s*,"
    r"\s*(?P<b>0x[0-9A-Fa-f]{2})\s*\)\s*,\s*(?P<a256>\d+)\s*,\s*(?P<a16>\d+)\s*,?\s*\)"
)

# A hue is `p-<hue>-<scheme>`; the recession levels are `p-grey-NNN` and `p-ash-NNN` and do not
# match, which is what separates "the five hues" from "the whole palette" without a hardcoded list.
HUE = re.compile(r"^p-(?P<hue>[a-z]+)-(?P<scheme>[dl])$")


def parse_hex(text):
    h = text.lstrip("#")
    if len(h) != 6:
        raise SystemExit(f"expected a 6-digit hex colour, got {text!r}")
    return tuple(int(h[i:i + 2], 16) / 255 for i in (0, 2, 4))


def parse_index(text):
    """An xterm palette index, 0..255, as the sRGB triple xterm resolves it to by default."""
    try:
        index = int(text)
    except ValueError:
        raise SystemExit(f"expected an xterm index after '@', got {text!r}") from None
    if not 0 <= index <= 255:
        raise SystemExit(f"an xterm index is 0..255, got {index}")
    if index < 16:
        return parse_hex(ANSI_16[index])
    if index < 232:
        n = index - 16
        return tuple(CUBE_LEVELS[c] / 255 for c in (n // 36, (n // 6) % 6, n % 6))
    level = (8 + 10 * (index - 232)) / 255
    return (level, level, level)


def parse_value(text):
    return parse_index(text[1:]) if text.startswith("@") else parse_hex(text)


def to_linear(c):
    return tuple(v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4 for v in c)


def apply(matrix, v):
    return tuple(sum(row[i] * v[i] for i in range(3)) for row in matrix)


def simulate(linear, kind):
    cone, coeffs = DICHROMAT[kind]
    lms = apply(RGB_TO_LMS, linear)
    index = {"L": 0, "M": 1, "S": 2}[cone]
    replaced: list[float] = [float(v) for v in lms]
    replaced[index] = sum(coeffs[i] * lms[i] for i in range(3))
    out = apply(LMS_TO_RGB, tuple(replaced))
    # Clamp back into gamut: the projection can land outside it, and a display would clip too.
    return tuple(min(1.0, max(0.0, v)) for v in out)


def to_lab(linear):
    # Linear sRGB -> XYZ (D65) -> CIE L*a*b*.
    x = 0.4124564 * linear[0] + 0.3575761 * linear[1] + 0.1804375 * linear[2]
    y = 0.2126729 * linear[0] + 0.7151522 * linear[1] + 0.0721750 * linear[2]
    z = 0.0193339 * linear[0] + 0.1191920 * linear[1] + 0.9503041 * linear[2]
    wx, wy, wz = 0.95047, 1.0, 1.08883

    def f(t):
        return t ** (1 / 3) if t > 216 / 24389 else (841 / 108) * t + 4 / 29

    fx, fy, fz = f(x / wx), f(y / wy), f(z / wz)
    return (116 * fy - 16, 500 * (fx - fy), 200 * (fy - fz))


def ciede2000(lab1, lab2):
    import math

    l1, a1, b1 = lab1
    l2, a2, b2 = lab2
    c1 = math.hypot(a1, b1)
    c2 = math.hypot(a2, b2)
    cbar = (c1 + c2) / 2
    g = 0.5 * (1 - math.sqrt(cbar**7 / (cbar**7 + 25**7))) if cbar else 0.0
    a1p, a2p = a1 * (1 + g), a2 * (1 + g)
    c1p, c2p = math.hypot(a1p, b1), math.hypot(a2p, b2)

    def hue(ap, bp):
        if ap == 0 and bp == 0:
            return 0.0
        return math.degrees(math.atan2(bp, ap)) % 360

    h1p, h2p = hue(a1p, b1), hue(a2p, b2)
    dlp = l2 - l1
    dcp = c2p - c1p
    if c1p * c2p == 0:
        dhp = 0.0
    elif abs(h2p - h1p) <= 180:
        dhp = h2p - h1p
    elif h2p - h1p > 180:
        dhp = h2p - h1p - 360
    else:
        dhp = h2p - h1p + 360
    dHp = 2 * math.sqrt(c1p * c2p) * math.sin(math.radians(dhp) / 2)

    lbar = (l1 + l2) / 2
    cbarp = (c1p + c2p) / 2
    if c1p * c2p == 0:
        hbarp = h1p + h2p
    elif abs(h1p - h2p) <= 180:
        hbarp = (h1p + h2p) / 2
    elif h1p + h2p < 360:
        hbarp = (h1p + h2p + 360) / 2
    else:
        hbarp = (h1p + h2p - 360) / 2

    t = (
        1
        - 0.17 * math.cos(math.radians(hbarp - 30))
        + 0.24 * math.cos(math.radians(2 * hbarp))
        + 0.32 * math.cos(math.radians(3 * hbarp + 6))
        - 0.20 * math.cos(math.radians(4 * hbarp - 63))
    )
    dtheta = 30 * math.exp(-(((hbarp - 275) / 25) ** 2))
    rc = 2 * math.sqrt(cbarp**7 / (cbarp**7 + 25**7))
    sl = 1 + (0.015 * (lbar - 50) ** 2) / math.sqrt(20 + (lbar - 50) ** 2)
    sc = 1 + 0.045 * cbarp
    sh = 1 + 0.015 * cbarp * t
    rt = -math.sin(math.radians(2 * dtheta)) * rc
    return math.sqrt(
        (dlp / sl) ** 2
        + (dcp / sc) ** 2
        + (dHp / sh) ** 2
        + rt * (dcp / sc) * (dHp / sh)
    )


def read_palette(path):
    """Every `Primitive` in palette.rs, as {name: (hex, ansi_256, ansi_16)}."""
    try:
        source = path.read_text()
    except OSError as err:
        raise SystemExit(f"cannot read the palette at {path}: {err}") from None
    entries = {}
    for match in ENTRY.finditer(source):
        channels = "".join(f"{int(match[c], 16):02X}" for c in ("r", "g", "b"))
        entries[match["name"]] = (channels, int(match["a256"]), int(match["a16"]))
    if not entries:
        raise SystemExit(
            f"{path} parsed to zero entries, so either it moved or `Primitive::new` changed "
            "shape; fix the pattern rather than trusting an empty measurement"
        )
    return entries


def hues_of(entries, scheme, tier):
    """The scheme's hues at one tier, named without their `p-` prefix and scheme suffix."""
    suffix = SCHEME_SUFFIX[scheme]
    out = {}
    for name, (channels, a256, a16) in entries.items():
        match = HUE.match(name)
        if match is None or match["scheme"] != suffix:
            continue
        value = {"rgb": channels, "ansi_256": f"@{a256}", "ansi_16": f"@{a16}"}[tier]
        out[match["hue"]] = value
    return out


def measure(colours, threshold, candidate):
    """The original report: a matrix per vision type, then a verdict.

    Returns `(below, total)` over the four verdict rows rather than an exit code, because
    `report` has to tally cells across every scheme and tier it was asked for and a boolean
    cannot be summed. The caller that wants a gate turns `below` into one.
    """
    names = list(colours)
    width = max(len(n) for n in names)
    verdicts = []

    for kind in VISION:
        print(f"\n== {kind} ==")
        labs = {}
        for name, linear in colours.items():
            seen = linear if kind == "normal" else simulate(linear, kind)
            labs[name] = to_lab(seen)

        print(" " * (width + 2) + "  ".join(f"{n:>{width}}" for n in names))
        worst = (None, None, float("inf"))
        for a in names:
            cells = []
            for b in names:
                if a == b:
                    cells.append(f"{'-':>{width}}")
                    continue
                d = ciede2000(labs[a], labs[b])
                cells.append(f"{d:>{width}.1f}")
                if d < worst[2]:
                    worst = (a, b, d)
            print(f"{a:>{width}}  " + "  ".join(cells))
        print(f"  worst pair: {worst[0]} vs {worst[1]} = {worst[2]:.1f}")
        if candidate is None:
            verdicts.append((kind, worst))
        else:
            if candidate not in labs:
                raise SystemExit(f"--candidate {candidate!r} is not one of {names}")
            own = min(
                ((candidate, b, ciede2000(labs[candidate], labs[b]))
                 for b in names if b != candidate),
                key=lambda row: row[2],
            )
            print(f"  candidate worst: {own[0]} vs {own[1]} = {own[2]:.1f}")
            verdicts.append((kind, own))

    scope = "every pair" if candidate is None else f"{candidate}'s own separations"
    print(f"\n== verdict against threshold {threshold:g}, over {scope} ==")
    below = 0
    for kind, (a, b, d) in verdicts:
        mark = "PASS" if d >= threshold else "FAIL"
        if d < threshold:
            below += 1
        print(f"  {mark}  {kind:<13} worst {a} vs {b} = {d:.1f}")
    return below, len(verdicts)


def report(entries, path, schemes, tiers, threshold, candidate):
    """Every requested scheme and tier of the palette as it stands, as a report rather than a gate.

    Exit code is 0 even where a cell is under the threshold, because the palette has carried
    collisions since before any of this was measured and a non-zero exit would report a filed,
    documented fact as a fresh regression. Use the explicit `name=value` form when you want a
    gate.

    How many cells are under the threshold is COUNTED from the run and printed, never asserted
    here. An earlier version of this docstring asserted "three of the eight 24-bit cells, twelve
    of the twenty-four across all tiers". Both were exact against the palette at b2d58e2 and
    both were stale one commit later at 23810f7, where repainting `p-red-l` and `p-cyan-l` took
    them to one of eight and eight of twenty-four. A tool vendored so that a published figure
    cannot drift from the palette it describes is the last place to keep a hand-copied figure.
    The three-of-eight number is still the one `measurement-t1kr.md` reasons from; it is a
    historical 24-bit figure there and that file says so.

    `ansi_16` remains the worst of the three tiers in both schemes (bead xi-3kuo), which the
    printed tally shows rather than claims.
    """
    print(f"# palette: {path}")
    tally = {}
    for scheme in schemes:
        for tier in tiers:
            colours = hues_of(entries, scheme, tier)
            if not colours:
                raise SystemExit(f"no `p-<hue>-{SCHEME_SUFFIX[scheme]}` entries in {path}")
            spelled = "  ".join(f"{n}={v}" for n, v in colours.items())
            print(f"\n\n### scheme {scheme}, tier {tier}\n# {spelled}")
            below, total = measure(
                {n: to_linear(parse_value(v)) for n, v in colours.items()},
                threshold, candidate)
            previous = tally.get(tier, (0, 0))
            tally[tier] = (previous[0] + below, previous[1] + total)

    print(f"\n\n# Cells below the threshold of {threshold:g}, counted from the run above:")
    for tier in tiers:
        below, total = tally[tier]
        print(f"#   {tier:<9} {below} of {total}")
    overall = (sum(b for b, _ in tally.values()), sum(t for _, t in tally.values()))
    print(f"#   {'all':<9} {overall[0]} of {overall[1]}")
    print(
        "#\n"
        "# Reported, not gated: cells under the threshold are the incumbent collisions this\n"
        "# palette has always had. They are named in\n"
        "# openspec/changes/xi-ui-design-system-layers/measurement-t1kr.md, and the criterion\n"
        "# applied there is floor-preserving (a pair that cleared 10 must still clear it, a pair\n"
        "# already below it must not get worse) rather than absolute. Quote this tally with the\n"
        "# commit it was taken at: it is a fact about one palette, not about the method."
    )
    return 0


def main(argv):
    threshold = 10.0
    candidate = None
    scheme = None
    tier = None
    palette = PALETTE
    pairs = []
    i = 0
    while i < len(argv):
        if argv[i] in ("-h", "--help"):
            raise SystemExit(__doc__)
        if argv[i] == "--threshold":
            threshold = float(argv[i + 1])
            i += 2
            continue
        if argv[i] == "--candidate":
            candidate = argv[i + 1]
            i += 2
            continue
        if argv[i] == "--scheme":
            scheme = argv[i + 1]
            if scheme not in SCHEME_SUFFIX:
                raise SystemExit(f"--scheme is one of {list(SCHEME_SUFFIX)}, got {scheme!r}")
            i += 2
            continue
        if argv[i] == "--tier":
            tier = argv[i + 1]
            if tier not in TIERS:
                raise SystemExit(f"--tier is one of {list(TIERS)}, got {tier!r}")
            i += 2
            continue
        if argv[i] == "--palette":
            palette = pathlib.Path(argv[i + 1])
            i += 2
            continue
        pairs.append(argv[i])
        i += 1

    if not pairs:
        return report(
            read_palette(palette),
            palette,
            [scheme] if scheme else list(SCHEME_SUFFIX),
            [tier] if tier else list(TIERS),
            threshold,
            candidate,
        )
    if scheme or tier:
        raise SystemExit("--scheme and --tier read the palette; drop the explicit colours or them")
    if len(pairs) < 2:
        raise SystemExit(__doc__)

    colours = {}
    for item in pairs:
        name, _, value = item.partition("=")
        if not value:
            raise SystemExit(f"expected name=hex, got {item!r}")
        colours[name] = to_linear(parse_value(value))
    below, _ = measure(colours, threshold, candidate)
    return 1 if below else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
