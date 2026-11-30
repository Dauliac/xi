#!/usr/bin/env python3
"""Report the substitution channel for the cache-layer captures.

The rest of the corpus is a failure corpus, and `analyze.py` reads it that
way. The cache layer is different: the cases succeed, and what is under
observation is the event stream a binary cache produces. This reports it,
and checks the one property that is easy to get wrong.

**A capture is only a substitution if the source store is the cache.** Omit
`--from` and nix finds the payload in the local store, copies it from there,
and emits a copy-path event that looks almost identical: same activity kind,
same byte expectation, same progress results. The only field that tells them
apart is the source store, so that is what this asserts.

Usage: subcheck.py [logs-dir]
"""

from __future__ import annotations

import collections
import json
import pathlib
import sys

# Activity kinds, as observed on `action:"start"`.
ACT_COPY_PATH = 100
ACT_FILE_TRANSFER = 101
# The goal-level activity a *realisation* opens around a substitution. `nix
# copy` walks a path list instead of realising a goal, so it never emits one;
# only a `nix build` whose output is missing locally does.
ACT_SUBSTITUTE = 108
# Result kinds, as observed on `action:"result"`. Numbered in a DIFFERENT
# space from the activity kinds above: type=105 is a build start on `start`
# and a progress result on `result`.
RES_PROGRESS = 105
RES_SET_EXPECTED = 106

# A source store that means "not a cache".
LOCAL_SOURCES = ("daemon", "local://", "local")


def events(path: pathlib.Path):
    for line in path.read_text(errors="replace").splitlines():
        line = line.strip()
        if not line.startswith("@nix "):
            continue
        try:
            yield json.loads(line[5:])
        except json.JSONDecodeError:
            continue


def report(case_dir: pathlib.Path) -> tuple[bool, str]:
    log = case_dir / "internal.jsonl"
    if not log.exists():
        return False, "no internal.jsonl"

    kinds: collections.Counter = collections.Counter()
    expected: dict[int, int] = {}
    expected_on: dict[int, int] = {}
    copies: list[list] = []
    transfers: list[list] = []
    substitutes: list[list] = []
    starts: dict[int, tuple] = {}
    progress_by_id: dict[int, list[tuple]] = collections.defaultdict(list)

    for d in events(log):
        action, kind = d.get("action"), d.get("type")
        kinds[(action, kind)] += 1
        fields = d.get("fields") or []
        if action == "start":
            starts[d.get("id")] = (kind, (d.get("text") or "")[:40])
        if action == "result" and kind == RES_SET_EXPECTED and len(fields) == 2:
            expected_on[fields[0]] = d.get("id")
        if action == "start" and kind == ACT_COPY_PATH:
            copies.append(fields)
        elif action == "start" and kind == ACT_FILE_TRANSFER:
            transfers.append(fields)
        elif action == "start" and kind == ACT_SUBSTITUTE:
            substitutes.append(fields)
        elif action == "result" and kind == RES_SET_EXPECTED and len(fields) == 2:
            # Last writer wins: nix revises the expectation upward.
            expected[fields[0]] = max(expected.get(fields[0], 0), fields[1])
        elif action == "result" and kind == RES_PROGRESS:
            progress_by_id[d.get("id")].append(tuple(fields))

    print("  copy-path activities    : %d" % len(copies))
    for f in copies:
        src = f[1] if len(f) > 1 else "?"
        dst = f[2] if len(f) > 2 else "?"
        print("      %s" % (f[0].rsplit("/", 1)[-1] if f else "?"))
        print("      from %s  to %s" % (src or "(empty)", dst or "(empty)"))
    print("  file-transfer activities: %d" % len(transfers))
    for f in transfers:
        print("      %s" % (f[0] if f else "?"))
    # Reported rather than asserted: zero is the correct answer for a `nix
    # copy` capture and a defect for a build one, and this script cannot tell
    # which it is looking at without parsing `cmd`.
    print("  substitute activities   : %d" % len(substitutes))
    for f in substitutes:
        print("      %s" % (f[0].rsplit("/", 1)[-1] if f else "?"))

    print("  expected per kind       : %s" % (expected or "{}"))
    if ACT_COPY_PATH in expected:
        print(
            "      kind %d is BYTES, not a path count (%d bytes)"
            % (ACT_COPY_PATH, expected[ACT_COPY_PATH])
        )
    # The payload names the kind being described; the id is whoever is
    # reporting it, which is the AGGREGATE, not the activity of that kind.
    # Keying setExpected to "the activity whose kind this is" attaches the
    # total to the wrong row.
    for kind, ident in sorted(expected_on.items()):
        host_kind = starts.get(ident, ("?",))[0]
        print("      expectation for kind %-4s arrived on id ...%s (kind %s)%s"
              % (kind, str(ident)[-4:], host_kind,
                 "  <- the aggregate, not kind %s" % kind
                 if host_kind != kind else ""))

    # Progress MUST be read per activity id, and this is the whole reason:
    # one substitution reports three denominators in three different units at
    # the same time. Merging them produces a ratio belonging to no transfer.
    print("  progress results        : %d across %d activity id(s)"
          % (sum(len(v) for v in progress_by_id.values()), len(progress_by_id)))
    for ident, rows in sorted(progress_by_id.items(), key=lambda kv: -len(kv[1])):
        kind = starts.get(ident, ("?",))[0]
        done = [r[0] for r in rows if len(r) > 1]
        exp_seen = [r[1] for r in rows if len(r) > 1]
        unit = {
            ACT_FILE_TRANSFER: "bytes, compressed on the wire",
            ACT_COPY_PATH:     "bytes, uncompressed in the store",
        }.get(kind, "paths")
        print("      id ...%s  kind=%-4s %-34s %d samples, done 0..%d of %d"
              % (str(ident)[-4:], kind, unit, len(rows),
                 max(done, default=0), max(exp_seen, default=0)))
        if done and exp_seen and max(done) > max(exp_seen):
            print("        NOTE done exceeds expected on this id; a fill needs a clamp")

    # The assertion that matters.
    cache_sourced = [
        f for f in copies
        if len(f) > 1 and f[1] and f[1] not in LOCAL_SOURCES
    ]
    if not copies:
        return False, "no copy-path activity: nothing was copied at all"
    if not cache_sourced:
        srcs = {f[1] if len(f) > 1 else "?" for f in copies}
        return False, (
            "copied from %s, not from a cache. The capture is a LOCAL COPY, "
            "not a substitution: add --from <cache>." % sorted(srcs)
        )
    return True, "substituted from %s" % sorted({f[1] for f in cache_sourced})


def main() -> int:
    root = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "logs")
    cases = sorted(d for d in root.iterdir() if d.is_dir() and d.name.startswith("s0"))
    if not cases:
        print("no cache-layer captures under %s (run harness/run.sh s0)" % root)
        return 1

    failures = 0
    for case in cases:
        print("== %s" % case.name)
        ok, msg = report(case)
        print("  verdict                 : %s" % msg)
        if not ok:
            failures += 1
        print()

    print("%d case(s), %d not a real substitution" % (len(cases), failures))
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
