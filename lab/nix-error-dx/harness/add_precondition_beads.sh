#!/usr/bin/env bash
# Add the precondition and architecture epics to the xi-output-design-system
# DAG, and wire them as blockers of every rendering section.
#
# These two sections are appended to tasks.md as 14 and 15 so the 73 beads
# beads-plan already created keep their ids. Section numbers are identities;
# the edges below are the order.
set -u

ROOT=xi-l5pq
L="change:xi-output-design-system"

mk() { # title, labels-suffix -> prints id
  bd create "$1" --type task --priority 0 --labels "$L,$2" 2>/dev/null \
    | grep -oE 'xi-[a-z0-9.]+' | head -1
}
mkepic() {
  bd create "$1" --type epic --priority 0 --labels "$L,$2" 2>/dev/null \
    | grep -oE 'xi-[a-z0-9.]+' | head -1
}
link() { bd link "$1" "$2" >/dev/null 2>&1 && echo "  $1 <- $2" || echo "  FAILED $1 <- $2"; }

echo "=== epics ==="
PRE=$(mkepic "14. Preconditions: strip the ad-hoc presentation (RUNS FIRST)" "phase:precondition")
ARCH=$(mkepic "15. Architecture: the facade and the inverted dependency (RUNS FIRST)" "phase:architecture")
echo "  preconditions: $PRE"
echo "  architecture : $ARCH"
link "$PRE" "$ROOT"
link "$ARCH" "$ROOT"

echo "=== precondition tasks ==="
P1=$(mk "14.1 Inventory gate first: report the six counts so demolition is measurable" "phase:precondition")
P2=$(mk "14.2 Strip 249 yansi styling call sites across 26 files to plain text" "phase:precondition")
P3=$(mk "14.3 Delete the 4 indicatif bars; 3 have no measured denominator" "phase:precondition")
P4=$(mk "14.4 Route 395 direct stream writes through one sink" "phase:precondition")
P5=$(mk "14.5 Replace 450 glyph literals with named constants from one table" "phase:precondition")
P6=$(mk "14.6 Lift inquire prompts from 7 crates behind one confirmation function" "phase:precondition")
P7=$(mk "14.7 Strip color-eyre formatting config from 16 crates" "phase:precondition")
P8=$(mk "14.8 Record the plain baseline into logs/_cli-plain/ for later diffs" "phase:precondition")
for t in $P1 $P2 $P3 $P4 $P5 $P6 $P7 $P8; do link "$t" "$PRE"; done
# the gate lands before the demolition it measures
for t in $P2 $P3 $P4 $P5 $P6 $P7; do link "$t" "$P1"; done
link "$P8" "$P2"; link "$P8" "$P4"

echo "=== architecture tasks ==="
A1=$(mk "15.1 Create xi-view facade: view models + Renderer trait, no presentation deps" "phase:architecture")
A2=$(mk "15.2 Invert the edges: consumers and renderers both depend on xi-view" "phase:architecture")
A3=$(mk "15.3 Move composition to the binary entry point, exactly one site" "phase:architecture")
A4=$(mk "15.4 Forbid a global renderer or style in any library crate" "phase:architecture")
A5=$(mk "15.5 Architecture gate: zero consumer-to-renderer edges, zero presentation deps above the facade" "phase:architecture")
A6=$(mk "15.6 Port one consumer end to end; unit test renders with Plain, no terminal" "phase:architecture")
for t in $A1 $A2 $A3 $A4 $A5 $A6; do link "$t" "$ARCH"; done
link "$A2" "$A1"; link "$A3" "$A2"; link "$A4" "$A3"; link "$A5" "$A2"; link "$A6" "$A5"

echo "=== preconditions block every rendering section ==="
# 3=state views, 5=xi-tokens, 6=xi-ui, 7=xi-live, 8=xi-timings,
# 9=xi-failure, 10=xi-view, 12=debug, 13=repl+pipeline
for s in 3 5 6 7 8 9 10 12 13; do
  link "$ROOT.$s" "$PRE"
  link "$ROOT.$s" "$ARCH"
done

echo
echo "=== ready queue ==="
bd ready 2>/dev/null | head -8
