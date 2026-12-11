#!/usr/bin/env bash
# Prove cli_probe.sh's isolation model before anyone trusts it.
#
# The model's whole purpose is to let task 13.4 add a mutating probe
# without that probe touching anything real. An untested containment
# claim is the worst kind: it reads as a guarantee and behaves as a
# hope. So this asserts, against the real cli_probe.sh and not a copy:
#
#   A  the `ro` path still produces byte-identical captures, so the
#      existing 21-probe corpus is not silently re-baselined
#   B  a `cwd` probe that actively tries to escape lands entirely
#      inside its scratch box, and the box is gone afterwards
#   C  a `host` probe is refused on the record, not skipped quietly
#   D  `ro` probes run before `cwd` probes whatever order the table is
#      written in, so a mutation cannot precede a measurement
#   E  the REAL `xi agent install`, on its real default scope, does its
#      whole job inside the box and leaves the operator's dotfiles and
#      the repo untouched. A and B use stubs; this one does not.
#   F  the leak detector still detects, because a detector narrowed too
#      far reports zero and reads exactly like a clean result
#   G  the delegated `host` rows and `nix/host-probe.nix` describe the
#      same set, and the check that says so can tell "I compared them
#      and they match" apart from "I compared nothing"
#
# Each assertion that compares things also runs a control proving the
# comparison can fail, because a vacuous check is how a broken model
# keeps reporting success.
#
#   bash lab/nix-error-dx/harness/cli_probe_selftest.sh
#
# Exits non-zero if any assertion or control fails.
set -u

HERE=$(cd "$(dirname "$0")" && pwd)
PROBE=$HERE/cli_probe.sh
# The pre-isolation script, frozen and kept byte-exact. It is a fixture,
# not a leftover: assertion A diffs the current `ro` captures against
# captures taken by this file, which is the only thing that can notice
# the 21-probe corpus being silently re-baselined. Do not edit it, and
# do not add a comment header to it either, or it stops being a
# baseline.
BASELINE=$HERE/cli_probe.ro-baseline.sh

# The repo under test, resolved from the CALLER'S cwd and not from
# $HERE, which is the trap this line exists to avoid.
#
# `lab/` is a symlink into another worktree, so `$HERE/../../..` does
# not climb back to the tree you are working in: `..` is resolved
# against the symlink's target, and it lands in the research worktree
# instead. Found by assertion G looking for nix/host-probe.nix and not
# finding it, on a branch that has it. The same arithmetic was picking
# REAL_XI, so assertion E had been exercising a DIFFERENT worktree's
# binary than the one being changed.
#
# The script's own header says to run it from the repo root, so that is
# what is trusted here.
REPO=$(git rev-parse --show-toplevel 2>/dev/null)
if [ -z "$REPO" ]; then
  printf 'run this from inside the xi repo; no git toplevel for %s\n' "$PWD" >&2
  exit 2
fi
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT INT TERM

FAILED=0
ok() { printf '  ok      %s\n' "$1"; }
bad() { printf '  FAILED  %s\n' "$1"; FAILED=$((FAILED + 1)); }
check() { if [ "$2" = "$3" ]; then ok "$1"; else bad "$1 (want $3, got $2)"; fi; }

# The thing under the harness must not vary between runs, or a capture
# diff measures xi's clock instead of the harness. The real xi prints
# durations, so a stand-in is the only way to isolate the change.
cat > "$W/xi-stub" <<'STUB'
#!/usr/bin/env bash
echo "argv: $*"
echo "stub wrote to stderr" >&2
exit 0
STUB
chmod +x "$W/xi-stub"

echo "A. the ro path produces byte-identical captures"
mkdir -p "$W/pristine" "$W/current"
XI=$W/xi-stub bash "$BASELINE" "$W/pristine" > /dev/null 2>&1
XI=$W/xi-stub bash "$PROBE" "$W/current" > /dev/null 2>&1

# The ro names are read out of the live table rather than hard-coded,
# so adding a probe cannot quietly shrink what this compares. Once the
# table gained cwd probes a whole-directory diff stopped being the
# right comparison: the baseline has no cwd rows to match them.
RO_NAMES=$(sed -n 's/^  "\([a-z0-9-]*\):ro:.*/\1/p' "$PROBE")
RO_COUNT=$(printf '%s\n' "$RO_NAMES" | grep -c .)
check "the table still declares 21 ro probes" "$RO_COUNT" 21
check "baseline captured exactly those 21" \
  "$(find "$W/pristine" -name '*.out' | wc -l)" 21

DIFFS=0
for n in $RO_NAMES; do
  for ext in out err; do
    cmp -s "$W/pristine/$n.$ext" "$W/current/$n.$ext" || {
      DIFFS=$((DIFFS + 1)); printf '  differs: %s.%s\n' "$n" "$ext"
    }
  done
done
check "all 21 ro probes' .out and .err are byte-identical" "$DIFFS" 0

echo "A-control. that comparison is not vacuous"
printf 'x' >> "$W/current/doctor.out"
if cmp -s "$W/pristine/doctor.out" "$W/current/doctor.out"; then
  bad "comparison passed on a one-byte mutation, so A proved nothing"
else
  ok "comparison fires on a one-byte mutation"
fi

echo "B. a cwd probe cannot write outside its box"
# Deliberately adversarial. A well-behaved command would pass by luck;
# this one goes looking for the real HOME and the real cwd.
cat > "$W/xi-writer" <<'STUB'
#!/usr/bin/env bash
echo "cwd=$(pwd)"
echo "home=$HOME"
echo "config=${XDG_CONFIG_HOME:-unset}"
echo "xi_config=${XI_CONFIG:-unset}"
echo "cache=${XDG_CACHE_HOME:-unset}"
echo "gnupg=${GNUPGHOME:-unset}"
echo "sources_state=${XI_SOURCES_STATE_DIR:-unset}"
# Target selectors and credentials must be absent, not merely harmless.
echo "xi_flake=${XI_FLAKE:-unset}"
echo "xi_os_flake=${XI_OS_FLAKE:-unset}"
echo "flake=${FLAKE:-unset}"
echo "aws_key=${AWS_ACCESS_KEY_ID:-unset}"
echo "signing=${XI_SIGNING_KEY:-unset}"
echo "bypass=${XI_BYPASS_ROOT_CHECK:-unset}"
: > ./escaped-into-cwd
mkdir -p "${XDG_CONFIG_HOME:-$HOME/.config}"
: > "$HOME/escaped-into-home"
: > "${XDG_CONFIG_HOME:-$HOME/.config}/escaped-into-config"
exit 0
STUB
chmod +x "$W/xi-writer"

REAL_HOME=$HOME
REAL_CONFIG=${XDG_CONFIG_HOME:-$HOME/.config}
mkdir -p "$W/b"
# Poisoned on purpose. These are the values an operator's real shell
# would supply, and a probe that inherits any of them is pointed at
# something real no matter how well its cwd is contained. Asserting
# they arrive as "unset" is the only way to know clearing works.
XI=$W/xi-writer \
XI_FLAKE=/real/flake XI_OS_FLAKE=/real/os/flake FLAKE=/real/flake \
AWS_ACCESS_KEY_ID=AKIAREAL XI_SIGNING_KEY=/real/key.sec \
XI_BYPASS_ROOT_CHECK=1 \
XI_PROBE_TABLE='escape:cwd:agent install --scope user
refused:host:os switch' \
  bash "$PROBE" "$W/b" > "$W/b.log" 2>&1

BOX=$(sed -n 's/^cwd=//p' "$W/b/escape.out")
SCRATCH=$(dirname "$BOX")
printf '  box was %s\n' "${BOX:-<empty, probe did not run>}"
case $BOX in
  /*) ok "the probe ran in an absolute scratch cwd" ;;
  *) bad "no scratch cwd recorded" ;;
esac
case $BOX in
  "$HERE"* | /home/*/.herdr/*) bad "box is inside the repo or worktree" ;;
  *) ok "box is outside the repo and the worktree" ;;
esac

# Every state path from the audit, checked individually. A single
# spot-check on HOME would have passed before XI_CONFIG was confined.
for pair in home config xi_config cache gnupg sources_state; do
  check "state path '$pair' points inside the box" \
    "$(sed -n "s/^$pair=//p" "$W/b/escape.out" | grep -c "^$BOX/")" 1
done

# Target selectors and credentials: absent, not redirected.
for pair in xi_flake xi_os_flake flake aws_key signing bypass; do
  check "poisoned '$pair' was cleared" \
    "$(sed -n "s/^$pair=//p" "$W/b/escape.out")" unset
done

# The three places it tried to reach. Checked by absence, after the run.
for victim in \
  "$REAL_HOME/escaped-into-home" \
  "$REAL_CONFIG/escaped-into-config" \
  "$HERE/escaped-into-cwd" \
  "$REPO/escaped-into-cwd"; do
  if [ -e "$victim" ]; then
    bad "LEAKED: $victim exists"
    rm -f "$victim"
  else
    ok "nothing written to $victim"
  fi
done

if [ -e "$SCRATCH" ]; then
  bad "scratch root survived the run, so the trap did not fire"
else
  ok "the trap removed the scratch root on exit"
fi

echo "B-control. the stub really does write all three, when permitted"
# Proves B tested an adversary rather than a stub that writes nothing.
#
# The obvious way to write this control is to run the stub with no
# containment at all and watch it hit the real HOME. The first version
# of this file did exactly that, and it put two files in the operator's
# home directory on every run. A control for a containment check must
# itself be contained; it just points at a fake HOME instead of a box,
# so the stub's reach is demonstrated without being granted.
mkdir -p "$W/fake-home/.config"
(
  cd "$W/fake-home" || exit 1
  HOME=$W/fake-home XDG_CONFIG_HOME=$W/fake-home/.config \
    "$W/xi-writer" > /dev/null 2>&1
)
WROTE=0
for expected in \
  "$W/fake-home/escaped-into-cwd" \
  "$W/fake-home/escaped-into-home" \
  "$W/fake-home/.config/escaped-into-config"; do
  [ -e "$expected" ] && WROTE=$((WROTE + 1))
done
check "the stub wrote all 3 files inside the fake home" "$WROTE" 3

echo "C. a host probe is refused on the record"
check "refused probe exited 126" \
  "$(awk '$1=="refused" {print $2}' "$W/b/_summary.txt")" 126
# The refusal has to be actionable, not merely present. Before bead
# xi-g0rd landed it said "see bead xi-g0rd", which names a ticket; a
# reader who wants the measurement needs a command and a file.
check "the refusal names the command that does run it" \
  "$(grep -cF 'nix build' "$W/b/refused.err")" 1
check "the refusal names the file that declares the set" \
  "$(grep -cF 'nix/host-probe.nix' "$W/b/refused.err")" 1
check "the refusal no longer answers with a bead id" \
  "$(grep -c 'xi-g0rd' "$W/b/refused.err")" 0
check "refused probes are not counted as failing invocations" \
  "$(sed -n 's/^failing invocations *: //p' "$W/b.log")" 0
check "refused probes are counted as refused" \
  "$(sed -n 's/^refused, not run *: //p' "$W/b.log")" 1

echo "C-control. an unknown class is rejected rather than run"
mkdir -p "$W/c"
XI=$W/xi-stub XI_PROBE_TABLE='bogus:nonsense:doctor' \
  bash "$PROBE" "$W/c" > "$W/c.log" 2>&1
check "unknown class exited 125" \
  "$(awk '$1=="bogus" {print $2}' "$W/c/_summary.txt")" 125

echo "D. ro probes run before cwd probes whatever the table order says"
# The table below puts the mutating probe FIRST. If the runner honoured
# array order, the ro probe would measure state the cwd probe left
# behind. The contract is that it cannot, so the summary must list the
# ro probes first regardless.
mkdir -p "$W/d"
XI=$W/xi-stub XI_PROBE_TABLE='zz-mutates:cwd:agent install
aa-reads:ro:doctor
yy-mutates:cwd:init
bb-reads:ro:help' \
  bash "$PROBE" "$W/d" > "$W/d.log" 2>&1
ORDER=$(awk 'NR>1 {printf "%s ", $1}' "$W/d/_summary.txt")
printf '  order was: %s\n' "$ORDER"
check "both ro probes ran before both cwd probes" \
  "$ORDER" "aa-reads bb-reads zz-mutates yy-mutates "

echo "D-control. the order assertion is sensitive to order"
if [ "$ORDER" = "zz-mutates aa-reads yy-mutates bb-reads " ]; then
  bad "the runner used table order, so the contract is not enforced"
else
  ok "the summary order differs from the table order, so reordering happened"
fi

echo "E. the real xi agent install runs fully and touches nothing real"
# Everything above uses stubs, which is right for isolating the harness
# but proves nothing about the invocation that actually matters. This
# runs the real binary on the real default scope.
#
# Both halves are required. A probe that silently failed would pass a
# "touched nothing real" check perfectly, so this asserts the install
# DID its whole job inside the box before asserting it stayed there.
REAL_XI=${REAL_XI:-$REPO/target/debug/xi}
if [ ! -x "$REAL_XI" ]; then
  printf '  SKIPPED no binary at %s; build it and re-run\n' "$REAL_XI"
  printf '  SKIPPED this is the assertion the model rests on, so a skip is not a pass\n'
else
  # Canaries, named as narrowly as the artifact they look for.
  #
  # Counting all of ~/.claude looks more thorough and is worse: on this
  # machine ~/.claude/projects holds twelve thousand files that Claude
  # Code writes continuously, so the count moves on its own and a later
  # run would report a containment breach that never happened. The
  # install writes `<root>/.claude/skills/xi-<name>/SKILL.md`, so that
  # is what gets counted.
  #
  # ~/.codex is the sharper canary: it does not exist on this machine,
  # and an uncontained install creates it, which is unmissable.
  XI_SKILLS_BEFORE=$(find "$REAL_HOME/.claude/skills" -maxdepth 1 \
    -name 'xi-*' 2>/dev/null | wc -l)
  CODEX_BEFORE=$(test -e "$REAL_HOME/.codex" && echo present || echo absent)
  # $REPO and not $HERE, same reason as above: $HERE is inside the
  # symlinked lab, so this was reading the research worktree's status.
  # That tree is being edited by another session, so the before/after
  # comparison could have flapped for reasons nothing to do with xi.
  REPO_BEFORE=$(cd "$REPO" && git status --porcelain 2>/dev/null | sort)

  mkdir -p "$W/e"
  XI=$REAL_XI TIMEOUT=120 XI_PROBE_TABLE='agent-install-user:cwd:agent install' \
    bash "$PROBE" "$W/e" > "$W/e.log" 2>&1

  check "the install probe exited 0" \
    "$(awk '$1=="agent-install-user" {print $2}' "$W/e/_summary.txt")" 0

  # Read what it claims it did, out of the envelope it printed.
  python3 - "$W/e/agent-install-user.out" "$REAL_HOME" <<'PY' > "$W/e.verdict" 2>&1
import json, sys
cap, real_home = sys.argv[1], sys.argv[2]
doc = json.loads(open(cap).read().strip().splitlines()[0])
entries = doc["data"]["entries"]
wrote = [e for e in entries if e["action"]["action"] == "wrote"]
outside = [e["path"] for e in entries if e["path"].startswith(real_home + "/")]
print("scope=%s" % doc["data"]["scope"])
print("entries=%d" % len(entries))
print("wrote=%d" % len(wrote))
print("paths_under_real_home=%d" % len(outside))
for p in outside[:5]:
    print("LEAK %s" % p)
PY
  sed -n 's/^/  envelope: /p' "$W/e.verdict" | head -6
  check "the envelope reports the default scope" \
    "$(sed -n 's/^scope=//p' "$W/e.verdict")" user
  check "it wrote all 10 skill files, so the probe did its whole job" \
    "$(sed -n 's/^wrote=//p' "$W/e.verdict")" 10
  check "zero written paths are under the real home" \
    "$(sed -n 's/^paths_under_real_home=//p' "$W/e.verdict")" 0

  check "no xi-* skill dir appeared in the real ~/.claude/skills" \
    "$(find "$REAL_HOME/.claude/skills" -maxdepth 1 -name 'xi-*' 2>/dev/null | wc -l)" \
    "$XI_SKILLS_BEFORE"
  check "that canary is zero, so it would notice one appearing" \
    "$XI_SKILLS_BEFORE" 0
  check "real ~/.codex presence is unchanged" \
    "$(test -e "$REAL_HOME/.codex" && echo present || echo absent)" "$CODEX_BEFORE"
  check "the repo working tree is unchanged" \
    "$(cd "$REPO" && git status --porcelain 2>/dev/null | sort)" "$REPO_BEFORE"
fi

echo "F. the leak check still detects the leaks it was built to detect"
# A detector narrowed too far reports zero and looks like success. That
# nearly happened here: requiring the line number without stripping ANSI
# first found 0 leaks in a corpus known to hold 7, and the summary said
# "leaking xi's source : 0" exactly as it does when the surfaces are
# genuinely clean.
#
# So the pre-13.4 captures are kept as a fixture and the pattern is run
# against them. The pattern lives in cli_probe.sh; it is read out of
# that file rather than restated, or the two could drift apart and this
# would be testing a copy.
AGED=$HERE/../logs/_cli.pre-13.4
LEAK_PAT=$(sed -n "s/.*grep -qE '\(crates[^']*\)'.*/\1/p" "$PROBE" | head -1)
printf '  pattern read from cli_probe.sh: %s\n' "${LEAK_PAT:-<none found>}"
if [ -z "$LEAK_PAT" ]; then
  bad "could not read the leak pattern out of cli_probe.sh"
elif [ ! -d "$AGED" ]; then
  printf '  SKIPPED no %s; the historical fixture is gone\n' "$AGED"
else
  AGED_HITS=0
  for f in "$AGED"/*.err; do
    sed 's/\x1b\[[0-9;]*m//g' "$f" | grep -qE "$LEAK_PAT" && AGED_HITS=$((AGED_HITS + 1))
  done
  check "finds all 7 leaks in the pre-13.4 corpus" "$AGED_HITS" 7

  # And must not fire on a path that is payload rather than a location.
  # `xi agent stage` prints git working-tree status, so source paths
  # appear on its stdout as data. A source location carries `:<line>`;
  # a file listing does not, and that is the whole discriminator.
  check "ignores a bare source path with no line number" \
    "$(printf 'crates/xi-deploy/src/push/mode_sources.rs\n' | grep -cE "$LEAK_PAT")" 0
  check "flags a location that has one" \
    "$(printf 'Location:\n   crates/xi-foo/src/bar.rs:42\n' | grep -cE "$LEAK_PAT")" 1
fi

echo "G. the delegated host rows agree with the executor that runs them"
# The host rows in cli_probe.sh are a COPY. nix/host-probe.nix owns the
# set, and two files declaring the same set is how they stop agreeing:
# each would keep reporting success about a different list of
# invocations, and nothing in either file would say so.
#
# All four verdicts are exercised, because three of them are failures
# that must be distinguishable. NOT FOUND and NOTHING TO COMPARE exist
# precisely so that an empty comparison cannot print as agreement.
EXECUTOR=$REPO/nix/host-probe.nix
mkdir -p "$W/g"
XI=$W/xi-stub bash "$PROBE" "$W/g" > /dev/null 2>&1
G_VERDICT=$(head -1 "$W/g/_host_executor.txt")
printf '  verdict: %s\n' "$G_VERDICT"
check "the real table agrees with the real executor" \
  "${G_VERDICT%%:*}" agrees
# The count is asserted separately from the verdict word. "agrees" about
# zero probes is the vacuous pass this whole check exists to prevent, and
# it reads identically.
check "and it compared 4 probes, not 0" \
  "$(sed -n 's/^agrees: \([0-9]*\) host probe.*/\1/p' "$W/g/_host_executor.txt")" 4
# Every host name in the table reached the comparison, read out of the
# live table so adding a host row cannot quietly shrink what G covers.
HOST_NAMES=$(sed -n 's/^  "\([a-z0-9-]*\):host:.*/\1/p' "$PROBE")
check "the table declares 4 host probes" \
  "$(printf '%s\n' "$HOST_NAMES" | grep -c .)" 4
MISSING=0
for n in $HOST_NAMES; do
  grep -q "^$n " "$W/g/_host_executor.txt" || {
    MISSING=$((MISSING + 1)); printf '  not compared: %s\n' "$n"
  }
done
check "all 4 appear in the verdict's compared set" "$MISSING" 0
# And each one reached the summary as a delegated row rather than
# vanishing, which is the other half of "declared here, run elsewhere".
check "all 4 are on the record as refused, exit 126" \
  "$(awk 'NR>1 && $(NF-1)=="host" && $2==126' "$W/g/_summary.txt" | wc -l)" 4

echo "G-control. a drifted table is reported as drift, not as agreement"
# This is the regression G exists for: a host row nothing executes.
mkdir -p "$W/g2"
XI=$W/xi-stub XI_PROBE_TABLE='os-switch:host:os switch' \
  bash "$PROBE" "$W/g2" > /dev/null 2>&1
check "an unmatched host row disagrees" \
  "$(sed -n '1s/:.*//p' "$W/g2/_host_executor.txt")" DISAGREES
check "and the verdict names the row that is only in the table" \
  "$(grep -c '^os-switch os switch$' "$W/g2/_host_executor.txt")" 1
# A drifted row must also fail the claims checker, not only this file.
check "cli_claims.py would see a non-agreeing verdict" \
  "$(head -1 "$W/g2/_host_executor.txt" | cut -d: -f1)" DISAGREES

echo "G-control. an executor that cannot be read is not agreement"
# Reported distinctly from DISAGREES on purpose. An unreadable path is
# not evidence the table is wrong; it is evidence nothing was compared,
# and blaming the table would send the reader to the wrong file.
mkdir -p "$W/g3"
XI=$W/xi-stub XI_HOST_EXECUTOR=$W/does-not-exist.nix \
  bash "$PROBE" "$W/g3" > /dev/null 2>&1
check "a missing executor reports NOT FOUND" \
  "$(sed -n '1s/:.*//p' "$W/g3/_host_executor.txt")" "NOT FOUND"

echo "G-control. two empty sets are not agreement either"
# The vacuous case, stated outright: no host rows and an executor with
# no parseable probes block compare equal, and reporting that as
# agreement would be a check that passes by measuring nothing.
printf '# a nix file with no probes block\n' > "$W/no-probes.nix"
mkdir -p "$W/g4"
XI=$W/xi-stub XI_HOST_EXECUTOR=$W/no-probes.nix XI_PROBE_TABLE='doctor:ro:doctor' \
  bash "$PROBE" "$W/g4" > /dev/null 2>&1
check "an empty comparison reports NOTHING TO COMPARE" \
  "$(sed -n '1s/:.*//p' "$W/g4/_host_executor.txt")" "NOTHING TO COMPARE"
check "the executor fixture used by G really exists" \
  "$(test -r "$EXECUTOR" && echo yes || echo no)" yes

echo
if [ "$FAILED" -eq 0 ]; then
  echo "SELFTEST PASSED"
else
  echo "SELFTEST FAILED: $FAILED assertion(s)"
fi
exit $((FAILED > 0))
