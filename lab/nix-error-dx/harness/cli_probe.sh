#!/usr/bin/env bash
# Capture what xi's own invocations actually print.
#
# The failure corpus in ../flake measures what nix says. This measures what
# *xi* says on its own surfaces: status reports, inventories, plans, help and
# the parse error.
#
# Not every invocation here is read-only, and this header claimed otherwise
# until task 13.4 finished. Four `cwd` probes write and are contained; four
# `host` probes mutate a machine, so they are declared here and executed in a
# disposable one. What an invocation may touch is the `blast` column of the
# table below, declared per probe, and the runner contains it, delegates it,
# or refuses to guess.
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

# Resolved to ABSOLUTE paths before any probe runs, because a `cwd`-class
# probe changes directory and both of these are relative by default. A
# relative XI would stop resolving once the cwd moves; a relative OUT
# would scatter captures into the scratch directory and then have them
# deleted along with it. Both failures produce empty captures under a
# summary that still looks well-formed, so they are handled here rather
# than discovered later.
OUT=$(cd "$OUT" && pwd)
case $XI in
  */*) XI=$(cd "$(dirname "$XI")" && pwd)/$(basename "$XI") ;;
  *)   XI=$(command -v "$XI" || printf '%s' "$XI") ;;
esac

# One scratch root for the run, removed however the script ends.
#
# Without the trap, an interrupt mid-probe leaves the directory behind and
# the next run starts against state a probe was supposed to begin without,
# which is the contamination this model exists to prevent.
SCRATCH_ROOT=$(mktemp -d)
trap 'rm -rf "$SCRATCH_ROOT"' EXIT INT TERM

# Where the `host` class actually runs, named once.
#
# The system is spelled out rather than left as a placeholder, because a
# refusal that prints `<system>` is a refusal the reader still has to
# work out. `nix/host-probe.nix` guards itself with
# `lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux`, so on anything
# other than Linux the attribute does not exist at all and substituting
# a different system would not help.
HOST_EXECUTOR_REL=nix/host-probe.nix
HOST_EXECUTOR_CMD="nix build '.#checks.x86_64-linux.xi-host-probe'"

# Found rather than assumed, because the script is run from the repo
# root by its own header but the self-test drives it from elsewhere.
# XI_HOST_EXECUTOR overrides, which is the seam the self-test uses to
# exercise the NOT FOUND path without deleting anything.
locate_host_executor() {
  local root
  if [ -n "${XI_HOST_EXECUTOR:-}" ]; then
    # Readability checked here and not left to the parser. An override
    # pointing at nothing would otherwise parse as an empty set and be
    # reported as DISAGREES, which blames the table for a path that was
    # never opened.
    [ -r "$XI_HOST_EXECUTOR" ] && printf '%s' "$XI_HOST_EXECUTOR"
    return
  fi
  root=$(git rev-parse --show-toplevel 2>/dev/null)
  if [ -n "$root" ] && [ -r "$root/$HOST_EXECUTOR_REL" ]; then
    printf '%s' "$root/$HOST_EXECUTOR_REL"
    return
  fi
  [ -r "$HOST_EXECUTOR_REL" ] && printf '%s' "$PWD/$HOST_EXECUTOR_REL"
}

# name:blast:args
#
# `blast` is where the invocation may write, declared per probe rather
# than inferred. The runner refuses a class it cannot contain, so adding a
# mutating probe is a decision taken here and not an accident:
#
#   ro    Reads only. Runs in the caller's cwd, exactly as before, so
#         every existing capture stays byte-identical.
#   cwd   Writes no further than a directory and the user's own state.
#         Gets a fresh scratch cwd, every state path redirected into it,
#         and every target selector and credential cleared. The
#         directory is destroyed afterwards. See `confine` below.
#   host  Mutates the machine itself: a system manager generation, a
#         bootloader entry, the real store. No environment variable
#         relocates that, so it is never run here. It is declared here
#         and DELEGATED to `nix/host-probe.nix`, a runNixOSTest that
#         throws the machine away afterwards. Exit 126, with the command
#         that does run it written into the capture.
#
# Task 13.4 added the four `cwd` probes and then, once bead xi-g0rd had
# built the executor, the four `host` rows that name what it runs.
#
# A delegated row is a SECOND declaration of a set that already exists in
# `nix/host-probe.nix`, which is how two files quietly stop agreeing. So
# the runner cross-checks them at the end of every run and prints the
# verdict. `NOT FOUND` and `DISAGREES` are reported distinctly, because
# an unreadable executor must not read as agreement.
#
# Two things a `cwd` probe does NOT get, both learned by measuring:
#
#   Network.  `xi init` fetches github:NixOS/templates. Contained on
#             disk, not hermetic. A probe here can fail for want of a
#             network rather than for anything about xi.
#   Stable captures.  A `cwd` capture embeds its box path, which is a
#             fresh mktemp name per run, so these captures are not
#             byte-comparable across runs the way the `ro` ones are.
PROBES=(
  "doctor:ro:doctor"
  "show:ro:show"
  "lib:ro:lib"
  "test-list:ro:test --list"
  "develop-status:ro:develop status"
  "develop-list:ro:develop list"
  "daemon-status:ro:develop daemon status"
  "vm-list:ro:vm list"
  "vm-status:ro:vm status --all"
  "cache-status:ro:cache status"
  "cache-doctor:ro:cache doctor"
  "auth-status:ro:auth status"
  "os-info:ro:os info"
  "sources-status:ro:os sources status --explain"
  "home-status:ro:home status"
  "agent-stage:ro:agent stage"
  "agent-validate:ro:agent validate"
  "deploy-plan:ro:deploy -n"
  "help-word:ro:help"
  "typo:ro:buidl"
  "deploy-help:ro:deploy --help"

  # Beyond read-only, task 13.4. Each of these writes, and each is
  # contained by the `cwd` class rather than trusted not to.
  #
  # agent-install-user is the one that proves the containment: it takes
  # the DEFAULT scope, which is `user` (crates/xi-agent/src/args.rs:80),
  # and InstallScope::User resolves to base_dirs.home_dir()
  # (crates/xi-agent/src/install.rs:72). Uncontained it rewrites the
  # operator's real ~/.claude and ~/.codex. If the box works, this probe
  # does its full job and touches neither.
  "agent-install-user:cwd:agent install"
  "agent-install-project:cwd:agent install --scope project"
  "init:cwd:init"
  "update-no-flake:cwd:update"

  # Beyond this directory, task 13.4's second half. Name and argument
  # string are copied from `nix/host-probe.nix`, which is the executor
  # and the owner of the set; the cross-check below is what keeps the
  # copy honest. They are here so the summary table is the whole picture
  # of what is probed, rather than the part that happens to run locally.
  "clean-all:host:clean all"
  "clean-user:host:clean user"
  "os-build:host:os build"
  "os-boot:host:os boot"
)

# One newline-separated spec per line replaces the table above.
#
# This exists so cli_probe_selftest.sh can drive the `cwd` and `host`
# classes against THIS file. The alternative was a second copy of
# run_probe living in the self-test, which would have gone on passing
# after the real one changed, and a containment check that cannot
# notice containment breaking is worse than none.
if [ -n "${XI_PROBE_TABLE:-}" ]; then
  PROBES=()
  while IFS= read -r line; do
    [ -n "$line" ] && PROBES+=("$line")
  done <<SPECS
$XI_PROBE_TABLE
SPECS
fi

# The `blast` column sits second-to-last, not last, and that is load
# bearing. `cli_claims.py` reads this table positionally: `split()[1]`
# for the exit code and `split()[-1]` for the leak flag. Appending a
# column would have left the exit check working and silently turned the
# leak check into a comparison against the class name, so it would have
# reported zero leaks forever.
printf '%-18s %5s %7s %7s %-5s %s\n' \
  name exit stdout stderr blast "leaks xi source?" \
  > "$OUT/_summary.txt"

# Everything a `cwd` probe must not be able to reach, in three groups.
#
# Enumerated by scanning crates/*/src for quoted environment-variable
# names rather than by listing the ones that came to mind. That scan
# found two whole categories a redirect-HOME-and-XDG approach misses,
# which is why they are separated here instead of being one list.
#
# STATE: where xi writes. Redirected INTO the box. Note that leaving
# HOME empty is not an option: xdg_dir() in crates/xi-core/src/dirs.rs
# falls back to $HOME/.cache and then to /tmp/xi, so an unset HOME
# relocates writes rather than preventing them.
CONFINE_STATE_HOME="HOME GNUPGHOME"
CONFINE_STATE_XDG="XDG_CONFIG_HOME XDG_STATE_HOME XDG_DATA_HOME
                   XDG_CACHE_HOME XDG_RUNTIME_DIR"
CONFINE_STATE_XI="XI_CONFIG XI_SOURCES_STATE_DIR XI_OFFLINE_DB
                  XI_EVAL_CACHE XI_LOCATE_CACHE"

# TARGETS: what xi operates ON. CLEARED, not redirected, because there
# is no safe value. A scratch cwd contains where a probe writes but not
# what it points at, so an inherited XI_OS_FLAKE would aim a perfectly
# contained probe at the operator's real system flake. This is the gap
# that made the audit worth doing.
CONFINE_TARGETS="XI_FLAKE XI_OS_FLAKE XI_HOME_FLAKE XI_DARWIN_FLAKE
                 XI_SYSTEM_FLAKE FLAKE FLAKE_URL XI_FILE XI_ATTRP
                 XI_REV XI_SOURCES_REMOTE XI_SOURCES_BRANCH
                 XI_CACHE_URL XI_INVENTORY_ROLE XI_APPLIED_ORIGIN"

# CREDENTIALS and CONFIRMATION BYPASSES. Cleared so a probe cannot
# authenticate against anything real, and cannot have an inherited
# bypass turn a prompt it would have stopped at into a completed action.
CONFINE_CREDS="AWS_ACCESS_KEY_ID AWS_SECRET_ACCESS_KEY XI_SIGNING_KEY
               XI_GITHUB_TOKEN_FILE XI_SUDO_ASKPASS SUDO_ASKPASS
               SSH_AUTH_SOCK XI_BYPASS_ROOT_CHECK XI_BOOTSTRAP_NO_CONFIRM
               XI_BOOTSTRAP_URL_OVERRIDE XI_ELEVATION_PROGRAM
               XI_ELEVATION_STRATEGY NIXOS_INSTALL_BOOTLOADER
               HOME_MANAGER_BACKUP_EXT XI_PRESERVE_ENV"

# Point every state path into $1 and clear every target and credential.
# Called inside the subshell, so it mutates only that probe's env.
confine() {
  local box=$1 key
  for key in $CONFINE_STATE_HOME; do
    export "$key=$box/home"
  done
  for key in $CONFINE_STATE_XDG; do
    export "$key=$box/home/$key"
  done
  for key in $CONFINE_STATE_XI; do
    export "$key=$box/state/$key"
  done
  for key in $CONFINE_TARGETS $CONFINE_CREDS; do
    unset "$key"
  done
  mkdir -p "$box/home" "$box/state"
}

# Run one probe under the containment its class declares.
#
# Deliberately a function so the three classes cannot drift apart inside
# one long loop body, and so the `ro` path is visibly the same two lines
# it always was.
run_probe() {
  local name=$1 blast=$2
  shift 2

  case $blast in
    ro)
      # Unchanged, on purpose. Every existing capture was taken this way
      # and the corpus is compared against them, so this path must stay
      # byte-for-byte what it was.
      timeout "$TIMEOUT" "$XI" "$@" > "$OUT/$name.out" 2> "$OUT/$name.err"
      ;;
    cwd)
      # A fresh directory per probe, entered, confined, and destroyed.
      # All three are needed: a scratch cwd alone still lets an
      # invocation write to the real HOME, and `xi agent install`
      # defaults to `--scope user`, which writes into dotfiles under it.
      local box="$SCRATCH_ROOT/$name"
      mkdir -p "$box"
      (
        cd "$box" || exit 127
        confine "$box"
        timeout "$TIMEOUT" "$XI" "$@"
      ) > "$OUT/$name.out" 2> "$OUT/$name.err"
      ;;
    host)
      # Delegated. Still not run here, and still exit 126: what bead
      # xi-g0rd changed is the reason, not the refusal. The old text
      # said "see bead xi-g0rd", which names a ticket; a reader who
      # wants the measurement needs a command.
      #
      # The capture files are written even though nothing ran, so the
      # summary has a row and the reason is on disk. A probe that
      # silently vanishes reads as a probe that passed.
      : > "$OUT/$name.out"
      {
        printf 'refused here: blast class "host" mutates the machine itself.\n'
        printf 'No environment variable relocates a system-manager generation,\n'
        printf 'a bootloader entry or the real store, so this probe runs in a\n'
        printf 'machine that is thrown away afterwards:\n\n'
        printf '  %s\n\n' "$HOST_EXECUTOR_CMD"
        printf 'Declared in %s, which owns this set.\n' "$HOST_EXECUTOR_REL"
        printf 'On a green run the captures are copied out as\n'
        printf 'result/%s.{rc,out,err}, and each probe also prints its own\n' "$name"
        printf 'capture into the driver log before the assertions, so a red\n'
        printf 'run does not destroy its own evidence.\n'
      } > "$OUT/$name.err"
      return 126
      ;;
    *)
      printf 'unknown blast class "%s" for probe "%s"\n' "$blast" "$name" >&2
      return 125
      ;;
  esac
}

probe_one() {
  local spec=$1 name rest blast args rc o e leak
  name=${spec%%:*}
  rest=${spec#*:}
  blast=${rest%%:*}
  args=${rest#*:}
  # shellcheck disable=SC2086
  run_probe "$name" "$blast" $args
  rc=$?
  o=$(wc -l < "$OUT/$name.out")
  e=$(wc -l < "$OUT/$name.err")
  # The defect worth counting: a crate path AND LINE NUMBER reaching the
  # user, which is the error reporter's `Location:` footer.
  #
  # Both streams, not just stderr. Reading `.err` alone made the check
  # blind to a regression that printed the same footer to stdout.
  #
  # The line number is what makes widening it safe, and it is required
  # rather than optional. `xi agent stage` reports git working-tree
  # status as its PAYLOAD, so `crates/xi-deploy/src/push/mode_sources.rs`
  # appears on its stdout as data. Matching a bare path counted that as
  # a leak. A source location carries `:<line>`; a file listing does
  # not. Verified both ways: this pattern still finds all 7 historical
  # leaks in logs/_cli.pre-13.4 and reports 0 on the current corpus.
  #
  # Matched on ANSI-STRIPPED text. The reporter colourises the path, so
  # the raw bytes are `...auth.rs<ESC>[0m:16` and a pattern requiring
  # `.rs:` immediately adjacent finds nothing. That is not hypothetical:
  # requiring the line number without stripping first reported 0 leaks
  # against a corpus known to contain 7.
  if sed 's/\x1b\[[0-9;]*m//g' "$OUT/$name.err" "$OUT/$name.out" \
      | grep -qE 'crates[/][a-z-]+[/]src[/][^[:space:]]*[.]rs:[0-9]+'; then
    leak=yes
  else
    leak=no
  fi
  printf '%-18s %5s %7s %7s %-5s %s\n' \
    "$name" "$rc" "$o" "$e" "$blast" "$leak" \
    >> "$OUT/_summary.txt"
}

# The ordering contract, enforced rather than documented.
#
# Mutating probes are not commutative with read-only ones: anything a
# `cwd` probe leaves in the real store or in a shared cache is state a
# later `ro` probe would measure and report as xi's behaviour. The
# array order alone cannot carry that, because the next person to add a
# probe appends it wherever it reads best.
#
# So the runner groups by class and runs `ro` first, every time,
# whatever order the table is written in. Probes keep their relative
# order within a class, which is what keeps the `ro` captures identical.
for class in ro cwd host; do
  for spec in "${PROBES[@]}"; do
    rest=${spec#*:}
    [ "${rest%%:*}" = "$class" ] || continue
    probe_one "$spec"
  done
done
# Any class not named above is neither run nor silently dropped.
for spec in "${PROBES[@]}"; do
  rest=${spec#*:}
  case ${rest%%:*} in
    ro | cwd | host) ;;
    *) probe_one "$spec" ;;
  esac
done

# The two declarations of the `host` set, compared.
#
# `nix/host-probe.nix` owns the set: being in that file is what declares
# a probe's blast radius. The rows in this table are a copy, kept so the
# summary is the whole picture rather than the locally runnable part of
# it. A copy nothing compares is a copy that drifts, and the drift would
# be invisible: both files would keep reporting success about different
# sets of invocations.
#
# Parsed out of the nix file rather than restated here, for the same
# reason the self-test reads the leak pattern out of this file.
executor_probe_set() {
  awk '
    /probes = \[/ { inb = 1; next }
    inb && /^[[:space:]]*\];[[:space:]]*$/ { inb = 0 }
    inb && match($0, /name = "[^"]*"/) {
      n = substr($0, RSTART + 8, RLENGTH - 9)
    }
    inb && match($0, /argv = "[^"]*"/) {
      print n " " substr($0, RSTART + 8, RLENGTH - 9)
    }
  ' "$1" | sort
}

table_host_set() {
  local spec rest
  for spec in "${PROBES[@]}"; do
    rest=${spec#*:}
    [ "${rest%%:*}" = host ] || continue
    printf '%s %s\n' "${spec%%:*}" "${rest#*:}"
  done | sort
}

# Four outcomes, and three of them are not success.
#
# NOT FOUND and NOTHING TO COMPARE are reported distinctly rather than
# folded into either answer, because an executor that cannot be read and
# a parse that returns nothing both produce an empty set, and an empty
# set compares equal to an empty set. That is the vacuous pass this
# change exists to prevent: it would print agreement about a comparison
# that never happened.
cross_check_host_executor() {
  local exe tset eset n
  exe=$(locate_host_executor)
  tset=$(table_host_set)
  n=$(printf '%s' "$tset" | grep -c . )
  eset=
  [ -n "$exe" ] && eset=$(executor_probe_set "$exe")
  # One chain and no early return, because an early `return` out of the
  # redirected group below leaves the verdict half-written, and a
  # truncated verdict still has a first word for the checker to read.
  {
    if [ -z "$exe" ]; then
      printf 'NOT FOUND: no readable %s, so %s host row(s) are unchecked\n' \
        "${XI_HOST_EXECUTOR:-$HOST_EXECUTOR_REL}" "$n"
      printf '\nset XI_HOST_EXECUTOR, or run from the repo root.\n'
      printf '\ntable:\n%s\n' "$tset"
    elif [ -z "$tset" ] && [ -z "$eset" ]; then
      printf 'NOTHING TO COMPARE: no host rows here and none parsed from %s\n' "$exe"
      printf '\nTwo empty sets are equal, which is why this is not reported\n'
      printf 'as agreement. Either the table lost its host rows or the\n'
      printf 'probes block in the executor stopped being parseable.\n'
    elif [ "$tset" = "$eset" ]; then
      printf 'agrees: %s host probe(s) match %s\n' "$n" "$exe"
      printf '\n%s\n' "$tset"
    else
      printf 'DISAGREES: the table and %s declare different host probes\n' "$exe"
      printf '\nonly in this table:\n%s\n' \
        "$(comm -23 <(printf '%s\n' "$tset") <(printf '%s\n' "$eset"))"
      printf '\nonly in the executor:\n%s\n' \
        "$(comm -13 <(printf '%s\n' "$tset") <(printf '%s\n' "$eset"))"
    fi
  } > "$OUT/_host_executor.txt"
}

cross_check_host_executor

cat "$OUT/_summary.txt"
echo
# A refused `host` probe exits 126 and is NOT a failing invocation: it did
# not run. Counted separately, because folding it into the failure count
# would make a missing fixture look like a defect in xi, and folding it
# into neither would make a probe that never ran look like one that
# passed.
echo "failing invocations : $(awk 'NR>1 && $2!=0 && $2!=126' "$OUT/_summary.txt" | wc -l)"
echo "refused, not run    : $(awk 'NR>1 && $2==126' "$OUT/_summary.txt" | wc -l)"
echo "leaking xi's source : $(awk 'NR>1 && $NF=="yes"' "$OUT/_summary.txt" | wc -l)"
# Anything but `agrees` means the delegated rows above describe a set
# that nothing confirmed. The full verdict, including which names differ,
# is in _host_executor.txt; cli_claims.py asserts on the first word.
echo "host executor       : $(head -1 "$OUT/_host_executor.txt")"
