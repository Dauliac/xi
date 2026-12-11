#!/usr/bin/env python3
"""Print a summary of the generated component index."""
import re

OPEN = "<!-- GEN:index -->"
CLOSE = "<!-- " + "/GEN:index -->"

s = open("xi-design-system.html", encoding="utf-8").read()
body = s.split(OPEN)[1].split(CLOSE)[0]

for m in re.finditer(r"<h3>L(\d) <b>([^<]*)</b> <span>([^<]*)</span></h3>", body):
    start = m.end()
    nxt = body.find("<h3>", start)
    chunk = body[start: nxt if nxt != -1 else len(body)]
    doms = re.findall(r"<h4>([^<]*)</h4>", chunk)
    items = re.findall(r'class="ix__item" href="#[^"]*">([^<]*)</a>', chunk)
    print("L%s  %-10s  %-48s %2d domains, %2d entries"
          % (m.group(1), m.group(2), m.group(3), len(doms), len(items)))
    for d in doms:
        seg_start = chunk.find("<h4>%s</h4>" % d)
        seg_end = chunk.find("<h4>", seg_start + 1)
        seg = chunk[seg_start: seg_end if seg_end != -1 else len(chunk)]
        names = re.findall(r'class="ix__item" href="#[^"]*">([^<]*)</a>', seg)
        print("      %-14s %s" % (d, ", ".join(names)[:96]))
    print()
