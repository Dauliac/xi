#!/usr/bin/env bash
# Capture what xi's own read-only invocations actually print.
#
# The failure corpus in ../flake measures what nix says. This measures what
# *xi* says on its own surfaces: status reports, inventories, plans, help and
# the parse error. Every invocation here is read-only; nothing builds,
# activates, deletes or pushes.
#
# Run it from a directory that *is* a flake: several probes default to the
# current directory, and pointing them at a non-flake measures the wrong
# thing. From the xi repo root:
#
#   XI=target/debug/xi bash lab/nix-error-dx/harness/cli_probe.sh \
#       lab/nix-error-dx/logs/_cli
#
# Writes <outdir>/<name>.out and .err per invocation plus a summary table,
# with ANSI preserved so the renderer can be judged, not just the words.
set -u

XI=${XI:-xi}
OUT=${1:-logs/_cli}
TIMEOUT=${TIMEOUT:-90}
mkdir -p "$OUT"

# name:args
PROBES=(
  "doctor:doctor"
  "show:show"
  "lib:lib"
  "test-list:test --list"
  "develop-status:develop status"
  "develop-list:develop list"
  "daemon-status:develop daemon status"
  "vm-list:vm list"
  "vm-status:vm status --all"
  "cache-status:cache status"
  "cache-doctor:cache doctor"
  "auth-status:auth status"
  "os-info:os info"
  "sources-status:os sources status --explain"
  "home-status:home status"
  "agent-stage:agent stage"
  "agent-validate:agent validate"
  "deploy-plan:deploy -n"
  "help-word:help"
  "typo:buidl"
  "deploy-help:deploy --help"
)

printf '%-18s %5s %7s %7s %s\n' name exit stdout stderr "leaks xi source?" \
  > "$OUT/_summary.txt"

for spec in "${PROBES[@]}"; do
  name=${spec%%:*}
  args=${spec#*:}
  # shellcheck disable=SC2086
  timeout "$TIMEOUT" "$XI" $args > "$OUT/$name.out" 2> "$OUT/$name.err"
  rc=$?
  o=$(wc -l < "$OUT/$name.out")
  e=$(wc -l < "$OUT/$name.err")
  # The defect worth counting: a crate path and line number reaching the user.
  if grep -qE 'crates[/][a-z-]+[/]src[/]' "$OUT/$name.err"; then
    leak=yes
  else
    leak=no
  fi
  printf '%-18s %5s %7s %7s %s\n' "$name" "$rc" "$o" "$e" "$leak" \
    >> "$OUT/_summary.txt"
done

cat "$OUT/_summary.txt"
echo
echo "failing invocations : $(awk 'NR>1 && $2!=0' "$OUT/_summary.txt" | wc -l)"
echo "leaking xi's source : $(awk 'NR>1 && $5=="yes"' "$OUT/_summary.txt" | wc -l)"
