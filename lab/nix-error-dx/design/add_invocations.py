#!/usr/bin/env python3
"""Add the invocation that produces each specimen's output.

A mockup without its command is an assertion; with the command it is a claim
someone can check. The line goes in the spec head rather than inside the
console, so the console stays exactly what a terminal would show.

Usage: add_invocations.py <page.html>
"""

import pathlib
import re
import sys

# specimen name substring -> the command that produces it
CMD = {
    "Headline": "xi build .#api",
    "Location": "xi build .#api",
    "SourceResolution": "xi build .#api",
    "CodeFrame": "xi build .#api",
    "MultiSpan": "xi system build",
    "Suggestion": "xi system build",
    "DidYouMean": "xi system build",
    "Fold": "xi build .#api",
    "ThrownMessage": "xi build .#api",
    "AssertFailed": "xi build .#api",
    "Remedies": "xi build .#chrome",
    "CycleTrace": "xi build .#api",
    "Comparison": "xi build .#vendored-tarball",
    "MultiDefinition": "xi system build",
    "Absence": "xi build .#api",
    "Timeout": "xi build .#slow --option timeout 5",
    "Installable": "xi build .#totally-bogus-package",
    "Frame": "xi build .#api",
    "PhaseList": "xi build .#api",
    "StorePath": "xi build .#api",
    "Ancestry": "xi build .#image",
    "BuildTimeline": "xi build .#image",
    "CriticalPath": "xi build .#image",
    "LiveRegion": "xi build .#xi",
    "BuildBox": "xi build .#xi",
    "BuildOrigin": "xi build .#xi",
    "PhaseRibbon": "xi build .#api",
    "TransferLane": "xi build .#xi --cache s3://xi-cache",
    "StallMarker": "xi build .#linux",
    "Summary": "xi build .#image",
    "FleetBoard · collapsed": "xi deploy --fleet prod",
    "FleetBoard": "xi deploy --fleet prod",
    "FocusedLog": "xi deploy --fleet prod",
    "LogWindow": "xi build .#api",
    "Tree": "xi system build",
    "Provenance": "xi check",
    "Elision": "xi build .#api",
    "Transcript": "xi deploy --fleet prod",
    "DebugEntry · full fidelity": "xi debug",
    "DebugEntry · degraded": "xi debug",
    "DebugPrompt": "xi debug",
    "DebugConfig": "cat xi.toml",
    "DebugStepper · phases": "xi debug",
    "DebugStepper · audit": "xi debug",
    "DebugStepper · derivations": "xi debug",
    "DebugStepper · moving": "xi debug",
    "DebugStepper · detach": "xi debug",
    "DerivationRef · ambiguous": "xi debug ^libfoo",
    "DerivationRef": "xi debug --help",
}

HEAD_END = re.compile(r'(<p class="spec__what">.*?</p></div>)\n', re.S)
NAME = re.compile(r'class="spec__name">([^<]*)</span>')


def main() -> int:
    page = pathlib.Path(sys.argv[1])
    lines = page.read_text().split("\n")
    out: list[str] = []
    added = 0
    missing: list[str] = []

    i = 0
    while i < len(lines):
        out.append(lines[i])
        names = NAME.findall(lines[i])
        if names:
            label = names[0]
            # Find the end of this spec head (the line closing the head div).
            j = i
            while j < len(lines) and "</p></div>" not in lines[j]:
                j += 1
                out.append(lines[j])
            # Longest key first so "FleetBoard · collapsed" beats "FleetBoard".
            hit = None
            for key in sorted(CMD, key=len, reverse=True):
                if key.lower() in label.lower():
                    hit = CMD[key]
                    break
            if hit and 'class="spec__cmd"' not in lines[min(j + 1, len(lines) - 1)]:
                out.append('      <div class="spec__cmd">%s</div>' % hit)
                added += 1
            elif not hit:
                missing.append(label)
            i = j + 1
            continue
        i += 1

    page.write_text("\n".join(out))
    print("added %d invocation line(s)" % added)
    for m in missing:
        print("  no command mapped for: %s" % m)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
