#!/usr/bin/env python3
"""Turn the captured corpus into measurements.

Reads logs/<id>/ and emits:
  * logs/_summary.json   -  one record per case
  * stdout               -  a markdown table suitable for pasting into ANALYSIS.md
  * stderr               -  aggregate statistics

The measurements all serve one question: when nix fails, how much work does
the operator have to do before they know which file to open and what to
change in it?
"""

from __future__ import annotations

import json
import pathlib
import re
import sys

LAB = pathlib.Path(__file__).resolve().parent.parent
LOGS = LAB / "logs"
REPO_MARKER = "/lab/nix-error-dx/"

ERR_LINE = re.compile(r"^\s*error:")
STORE_SOURCE = re.compile(r"/nix/store/[a-z0-9]{32}-source\b")
STORE_DRV = re.compile(r"/nix/store/[a-z0-9]{32}-\S*\.drv")
STORE_ANY = re.compile(r"/nix/store/[a-z0-9]{32}-")
FLAKE_INPUT = re.compile(r"«[^»]+»")
SRC_LOC = re.compile(r"[\w./-]+\.nix:\d+:\d+")
# A location inside a fetched flake input, e.g. «https://...»/lib/modules.nix:401:9.
# Must be masked before scanning for openable paths, otherwise the fragment
# after the closing guillemet looks like an absolute path.
INPUT_PATH = re.compile(r"«[^»]*»[\w./-]*")
LOG_WINDOW = re.compile(r"last (\d+) log lines")

# Phrases that tell the operator what to DO next, as opposed to merely
# restating what happened.
REMEDY = [
    "to temporarily allow",
    "you can set",
    "you can use",
    "to override",
    "for full logs",
    "--show-trace",
    "nix log ",
    "did you mean",
    "consider ",
]

ANSI_IN_FIELD = re.compile(r"\x1b\[")


def read(path: pathlib.Path) -> str:
    try:
        return path.read_text(errors="replace")
    except OSError:
        return ""


def headline(text: str) -> tuple[str, int, int]:
    """Return (message, 0-based index of it, total lines).

    nix prints the *contextual* frames first and the actual cause last, so
    the last `error:` line is the one that matters.
    """
    lines = text.split("\n")
    idx = -1
    for i, ln in enumerate(lines):
        if ERR_LINE.match(ln):
            idx = i
    if idx < 0:
        return ("", -1, len(lines))
    return (lines[idx].strip(), idx, len(lines))


def classify_location(text: str, idx: int) -> str:
    """What kind of 'where' does the output give, for the cause itself?

    Scoped to the headline and the few lines under it, because that is the
    location a reader associates with the error. Ordered most- to
    least-specific.
    """
    lines = text.split("\n")
    window = "\n".join(lines[max(idx, 0) : max(idx, 0) + 4])
    if STORE_DRV.search(window):
        return "drv-path"
    if FLAKE_INPUT.search(window):
        return "nixpkgs-internal"
    if STORE_SOURCE.search(window):
        return "store-copy-of-your-code"
    if STORE_ANY.search(window):
        return "store-path"
    if SRC_LOC.search(window):
        return "source-path"
    return "none"


def points_at_openable_file(text: str) -> bool:
    """Does the output name a path the operator can open and edit right now?

    Excluded, because none of them are editable in place:
      * a store copy of your own source  -  read-only, and its hash changes on
        every edit, so the path you were just given is already stale;
      * a location inside a fetched flake input;
      * a .drv path.

    Note this is a property of FLAKE evaluation, not of nix's error
    renderer: the same expression evaluated as a plain file reports the real
    absolute path. See ANALYSIS.md, finding F1.
    """
    masked = INPUT_PATH.sub("<flake-input>", text)
    for m in SRC_LOC.finditer(masked):
        path = m.group(0)
        if path.startswith("/nix/store/"):
            continue
        if not path.startswith("/"):
            continue  # a bare fragment the reader cannot resolve
        return True
    return False


def has_remedy(text: str) -> bool:
    low = text.lower()
    return any(p in low for p in REMEDY)


def iter_json(path: pathlib.Path):
    for ln in read(path).split("\n"):
        ln = ln.strip()
        if not ln.startswith("@nix "):
            continue
        try:
            yield json.loads(ln[5:])
        except json.JSONDecodeError:
            continue


def json_facts(path: pathlib.Path) -> dict:
    errs = [o for o in iter_json(path) if o.get("action") == "msg" and o.get("level") == 0]
    build_lines = sum(
        1 for o in iter_json(path) if o.get("action") == "result" and o.get("type") == 101
    )
    first = errs[0] if errs else {}
    raw = first.get("raw_msg")
    return {
        "json_error_msgs": len(errs),
        # Does internal-json hand us the leaf source location as DATA
        # (file/line/column fields) rather than only inside a rendered blob?
        "json_has_location_fields": bool(first.get("file")),
        # Is there a message field free of the rendered trace?
        "json_has_raw_msg": raw is not None,
        # ... and is that "raw" message actually raw, or does it still carry
        # terminal escape codes a consumer must strip?
        "json_raw_msg_has_ansi": bool(raw and ANSI_IN_FIELD.search(raw)),
        # Build output delivered as discrete, activity-attributed events.
        "json_build_log_lines": build_lines,
    }


def main() -> None:
    records = []
    for d in sorted(LOGS.iterdir()):
        if not d.is_dir():
            continue
        meta_path = d / "meta.json"
        if not meta_path.exists():
            continue
        meta = json.loads(read(meta_path))

        pipe = read(d / "pipe.txt")
        human = read(d / "human.txt")

        msg, idx, _total = headline(pipe)
        n_pipe = meta["lines"]["pipe"]
        n_trace = meta["lines"]["trace"]

        window = LOG_WINDOW.search(pipe)

        rec = {
            "id": meta["id"],
            "layer": meta["layer"],
            "exit": meta["exit_pipe"],
            "headline": msg,
            "lines_pipe": n_pipe,
            "lines_trace": n_trace,
            "lines_human": meta["lines"]["human"],
            "lines_xi": meta["lines"]["xi"],
            # How many lines precede the line that actually says what is
            # wrong. 0 == the first thing you read is the answer.
            "noise_before_cause": max(idx, 0),
            # Is the cause the last thing on screen (what survives scrollback)?
            "cause_is_last_line": idx >= 0 and idx >= n_pipe - 2,
            "trace_amplification": round(n_trace / n_pipe, 1) if n_pipe else None,
            "location_kind": classify_location(pipe, idx),
            "points_at_openable_file": points_at_openable_file(pipe),
            "offers_remedy": has_remedy(pipe),
            "build_log_window": int(window.group(1)) if window else None,
            "human_differs_from_pipe": human.strip() != pipe.strip(),
        }
        rec.update(json_facts(d / "internal.jsonl"))
        records.append(rec)

    (LOGS / "_summary.json").write_text(json.dumps(records, indent=2) + "\n")

    hdr = ["id", "layer", "pipe", "trace", "amp", "noise", "where", "openable", "remedy", "json-loc"]
    print("| " + " | ".join(hdr) + " |")
    print("|" + "|".join("---" for _ in hdr) + "|")
    for r in records:
        amp = f"{r['trace_amplification']}x" if r["trace_amplification"] else "-"
        print(
            f"| `{r['id']}` | {r['layer']} | {r['lines_pipe']} | {r['lines_trace']} | "
            f"{amp} | {r['noise_before_cause']} | {r['location_kind']} | "
            f"{'yes' if r['points_at_openable_file'] else 'NO'} | "
            f"{'yes' if r['offers_remedy'] else 'no'} | "
            f"{'yes' if r['json_has_location_fields'] else 'no'} |"
        )

    failing = [r for r in records if r["exit"] != 0]
    p = lambda *a: print(*a, file=sys.stderr)  # noqa: E731
    p()
    p(f"cases:                         {len(records)} ({len(failing)} failing)")
    if not failing:
        return
    noise = sorted(r["noise_before_cause"] for r in failing)
    p(f"noise before cause (median):   {noise[len(noise) // 2]} lines")
    p(f"noise before cause (max):      {noise[-1]} lines")
    amps = [r["trace_amplification"] for r in failing if r["trace_amplification"]]
    p(f"--show-trace amplification:    median {sorted(amps)[len(amps) // 2]}x, max {max(amps)}x")
    p(f"cause is the last line:        {sum(1 for r in failing if r['cause_is_last_line'])}/{len(failing)}")
    p(f"names an openable file:        {sum(1 for r in failing if r['points_at_openable_file'])}/{len(failing)}")
    p(f"offers a remedy:               {sum(1 for r in failing if r['offers_remedy'])}/{len(failing)}")
    p(f"internal-json has file/line:   {sum(1 for r in failing if r['json_has_location_fields'])}/{len(failing)}")
    p(f"internal-json raw_msg has ANSI:{sum(1 for r in failing if r['json_raw_msg_has_ansi'])}/{len(failing)}")
    by_layer: dict[str, list[int]] = {}
    for r in failing:
        by_layer.setdefault(r["layer"], []).append(r["noise_before_cause"])
    p()
    p("noise before cause, by layer:")
    for layer, vals in sorted(by_layer.items()):
        p(f"  {layer:8s} n={len(vals):2d}  mean={sum(vals) / len(vals):5.1f}  max={max(vals)}")


if __name__ == "__main__":
    main()
