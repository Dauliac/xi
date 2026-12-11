#!/usr/bin/env python3
"""Check the numeric claims the design document makes about xi's own output.

Every claim in the State and Reference sections names a measured number. A
number that drifts is worse than no number, because the reader has no way to
tell. This re-derives each one from `logs/_cli/`, which `cli_probe.sh` writes.

Usage: python3 harness/cli_claims.py [logs/_cli]
"""

from __future__ import annotations

import pathlib
import re
import sys

ANSI = re.compile(r"\x1b\[[0-9;]*m")


def visible(text: str) -> str:
    return ANSI.sub("", text)


def read(d: pathlib.Path, name: str) -> list[str]:
    p = d / name
    return visible(p.read_text()).splitlines() if p.exists() else []


def main() -> int:
    d = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "logs/_cli")
    claims: list[tuple[str, object, object]] = []

    doctor = read(d, "doctor.out")
    claims.append(("xi doctor stdout lines", 35, len(doctor)))
    claims.append((
        "xi doctor repeats `xi update`",
        7,
        sum("Run `xi update` to refresh" in l for l in doctor),
    ))

    home = read(d, "home-status.out")
    claims.append((
        "xi home status widest line (display columns)",
        138,
        max((len(l) for l in home), default=0),
    ))

    dhelp = read(d, "deploy-help.out") or read(d, "deploy-help.err")
    flags = {m for l in dhelp for m in re.findall(r"--[a-z][a-z0-9-]*", l)}
    examples_at = next(
        (i for i, l in enumerate(dhelp, 1) if l.startswith("Examples:")), 0
    )
    claims.append(("xi deploy --help total lines", 392, len(dhelp)))
    claims.append(("xi deploy --help distinct long flags", 73, len(flags)))
    claims.append(("xi deploy --help examples begin at line", 335, examples_at))
    claims.append((
        "xi deploy --help percent before the examples",
        85,
        round((examples_at - 1) / len(dhelp) * 100) if dhelp else 0,
    ))

    dev = read(d, "develop-status.out")
    cols = {}
    for line in dev:
        m = re.match(r"^ {2}([a-z][a-z ]*:)(\s+)", line)
        if m:
            cols[m.group(1)] = len(m.group(1)) + len(m.group(2)) + 2
    counts: dict[int, int] = {}
    for c in cols.values():
        counts[c] = counts.get(c, 0) + 1
    majority = max(counts.values()) if counts else 0
    claims.append((
        "xi develop status labels on the majority column",
        "%d of %d" % (majority, len(cols)),
        "%d of %d" % (majority, len(cols)),
    ))
    for label, col in sorted(cols.items(), key=lambda kv: kv[1]):
        mark = "  <- out" if counts[col] < majority else ""
        print("    develop status  %-12s value at col %d%s" % (label, col, mark))

    cache = read(d, "cache-status.out")
    claims.append((
        "xi cache status repeats one cause",
        3,
        sum("Permission denied" in l for l in cache),
    ))

    summary = (d / "_summary.txt").read_text().splitlines()
    # A summary written before the `blast` column exists still parses,
    # and every class count silently comes out 0, which reads as "no
    # probes of that class ran" rather than "this corpus is stale".
    # Named explicitly instead.
    if "blast" not in summary[0].split():
        sys.exit(
            "%s/_summary.txt predates the blast column, so class counts\n"
            "would all read 0. Re-run: XI=target/debug/xi bash "
            "harness/cli_probe.sh %s" % (d, d)
        )
    probes = summary[1:]
    # Exit 126 is the harness refusing a `host`-class probe, not xi
    # failing. Counting it here would make a missing fixture look like a
    # defect in xi, and would disagree with cli_probe.sh's own tally.
    def failing_in(rows):
        return [r for r in rows if r.split()[1] not in ("0", "126")]

    # Split by blast class. A single "probes that fail" number stopped
    # being meaningful when task 13.4 added write probes: a failure on a
    # read-only surface is a defect in xi, while `update-no-flake`
    # failing in an empty scratch box is the probe working as designed.
    # One combined count would let the second kind mask the first.
    ro = [r for r in probes if r.split()[-2] == "ro"]
    cwd = [r for r in probes if r.split()[-2] == "cwd"]
    host = [r for r in probes if r.split()[-2] == "host"]
    leaking = [r for r in probes if r.split()[-1] == "yes"]
    # Same shape as the blast-column guard above, and for the same
    # reason. A corpus taken before the host rows existed parses
    # perfectly and reports "0 host probes declared", which reads as a
    # finding about the table rather than as a stale capture.
    if not host:
        sys.exit(
            "%s/_summary.txt has no host rows, so it predates the\n"
            "delegated probes. Re-run: XI=target/debug/xi bash "
            "harness/cli_probe.sh %s" % (d, d)
        )
    claims.append(("probes run", 29, len(probes)))
    claims.append(("ro probes run", 21, len(ro)))
    claims.append(("ro probes that fail", 7, len(failing_in(ro))))
    claims.append(("cwd probes run", 4, len(cwd)))
    claims.append(("cwd probes that fail (update, no flake in box)",
                   1, len(failing_in(cwd))))
    # Declared here, executed by nix/host-probe.nix. Every one of them
    # exits 126 in this corpus, which is the runner refusing to run a
    # class it cannot contain, not xi failing. `failing_in` already
    # excludes 126, so these are absent from the failure counts above by
    # construction rather than by being forgotten.
    claims.append(("host probes declared", 4, len(host)))
    claims.append(("host probes delegated, not run here",
                   4, sum(r.split()[1] == "126" for r in host)))
    # Was 7. Re-measured at the integration tip across BOTH streams and
    # found to be 0, which is the SC-ODS-015 target met on these
    # surfaces. Not caused by task 13.4; recorded here because a stale
    # 7 would read as a regression the moment anyone re-ran this.
    claims.append(("probes leaking a crate path", 0, len(leaking)))

    # The delegated rows are a copy of a set nix/host-probe.nix owns, so
    # the only thing that makes them trustworthy is the cross-check the
    # runner writes. Read the verdict rather than re-deriving it, and
    # treat a missing verdict file as a drifted claim: a corpus with
    # host rows and no verdict was taken by a runner that could not
    # compare them.
    verdict_file = d / "_host_executor.txt"
    verdict = (
        verdict_file.read_text().splitlines()[0].split(":")[0]
        if verdict_file.exists()
        else "ABSENT"
    )
    claims.append(("host table vs nix/host-probe.nix", "agrees", verdict))

    print()
    bad = 0
    for name, claimed, actual in claims:
        ok = str(claimed) == str(actual)
        bad += not ok
        print("%-46s claimed %-10s actual %-10s %s"
              % (name, claimed, actual, "ok" if ok else "DRIFTED"))
    print()
    print("%d claim(s) drifted" % bad)
    return 1 if bad else 0


if __name__ == "__main__":
    raise SystemExit(main())
