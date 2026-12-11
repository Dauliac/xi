#!/usr/bin/env bash
# Settle what identifies a flake fact, per fetcher and per Nix runtime.
#
# Round 1 (git fetcher, one runtime) settled a contradiction between two
# design agents: one found `fingerprint` tracks content, a judge found it
# moves on a bare `touch`. Round 1 measured the GIT fetcher on the PATH
# runtime and found `fingerprint` absent in all eight states, so the key
# became `locked.narHash`.
#
# Round 2 is this script's reason to grow two axes, because round 1 could
# not see either of them:
#   FETCHER  - `path:` is a different fetcher. A `path:` fact is forbidden
#              by the design until measured, so this decides whether that
#              prohibition is permanent.
#   RUNTIME  - `fingerprint` absent on ONE runtime does not say it is absent
#              on all. This machine turns out to carry THREE real
#              runtimes, and they disagree about the field.
#
# The `nix` on PATH is xi's dev shim, a `#!` wrapper that execs
# ./target/debug/xi relative to cwd. Candidate runtimes are collected the
# way nix_command::find_real_nix_binary_uncached resolves one: honour
# $XI_NIX_BIN first when it names a file, then walk PATH skipping anything
# whose first two bytes are "#!". The shims are not discarded, they are
# READ: each one exports the XI_NIX_BIN it wants, which names a real binary
# this machine would otherwise hide.
set -uo pipefail

# The PATH half of nix-command's algorithm, kept verbatim from round 1 so
# the git table below stays comparable with the one in the write-up.
find_real_nix() {
  local dir cand
  while IFS= read -r dir; do
    cand="$dir/nix"
    [ -f "$cand" ] || continue
    [ -x "$cand" ] || continue
    if [ "$(head -c2 "$cand" 2>/dev/null)" = '#!' ]; then
      continue
    fi
    printf '%s\n' "$cand"
    return 0
  done < <(printf '%s' "$PATH" | tr ':' '\n')
  return 1
}

# Every real runtime this machine can reach, deduplicated by realpath.
# $XI_NIX_BIN comes first because that is nix-command's own precedence: an
# explicit override beats the PATH walk, so it is the runtime xi actually
# uses when the variable is set, which inside xi's devshell it is.
candidate_runtimes() {
  local dir cand shim
  {
    if [ -n "${XI_NIX_BIN:-}" ] && [ -f "${XI_NIX_BIN}" ]; then
      printf '%s\n' "$XI_NIX_BIN"
    fi
    while IFS= read -r dir; do
      cand="$dir/nix"
      [ -f "$cand" ] && [ -x "$cand" ] || continue
      if [ "$(head -c2 "$cand" 2>/dev/null)" = '#!' ]; then
        # A shim names its own runtime; take it rather than dropping it.
        shim=$(sed -n 's/^export XI_NIX_BIN="\(.*\)"$/\1/p' "$cand" | head -1)
        [ -n "$shim" ] && [ -f "$shim" ] && printf '%s\n' "$shim"
        continue
      fi
      printf '%s\n' "$cand"
    done < <(printf '%s' "$PATH" | tr ':' '\n')
  } | while IFS= read -r cand; do readlink -f "$cand"; done | awk '!seen[$0]++'
}

PY_EXTRACT='
import json, sys
raw = sys.stdin.read()
if not raw.strip():
    print("  <no output>"); raise SystemExit
d = json.loads(raw)
locked = d.get("locked", {})
def s(v):
    return v if isinstance(v, str) else repr(v)
print("  fingerprint  ", s(d.get("fingerprint", "ABSENT"))[:40])
print("  narHash      ", s(locked.get("narHash", "ABSENT"))[:40])
print("  revision     ", s(d.get("revision", "ABSENT"))[:16],
      " dirtyRev", s(d.get("dirtyRevision", "ABSENT"))[:24])
print("  lastModified ", s(locked.get("lastModified", "ABSENT")))
'

ERRLOG=$(mktemp)
trap 'rm -f "$ERRLOG"' EXIT

# $1 runtime, $2 flake URL. --no-write-lock-file is not optional: without it
# a measurement mutates the tree it is measuring.
probe() {
  "$1" --extra-experimental-features 'nix-command flakes' \
    flake metadata --json "$2" --no-write-lock-file 2>"$ERRLOG" |
    python3 -c "$PY_EXTRACT" || {
    echo "  <probe failed>"
    head -3 "$ERRLOG" | sed 's/^/    /'
  }
}

# A fresh git flake, committed once. Hooks are disabled because this repo's
# global core.hooksPath runs gitleaks on every commit, and 20 lines of hook
# output per suite buries the table this script exists to print.
make_flake() {
  local d
  d=$(mktemp -d)
  (
    cd "$d" || exit 1
    git init -q
    git config core.hooksPath /dev/null
    git config commit.gpgsign false
    git config user.email a@b
    git config user.name a
    printf '{ outputs = _: { x = "one"; }; }\n' >flake.nix
    mkdir -p modules
    printf '{ y = 1; }\n' >modules/dev.nix
    git add -A
    git commit -qm init >/dev/null 2>&1
  ) || return 1
  printf '%s\n' "$d"
}

# $1 runtime, $2 fetcher ("git" or "path"), $3 label.
# The eight mutations are identical in both suites, on purpose: the only
# variable between the two tables is which fetcher reads them.
suite() {
  local nix=$1 fetcher=$2 label=$3 d url
  d=$(make_flake) || {
    echo "cannot create flake"
    return 1
  }
  if [ "$fetcher" = path ]; then url="path:$d"; else url="$d"; fi
  printf '\n### SUITE %s  fetcher=%s\n' "$label" "$fetcher"
  printf '# url %s\n' "$url"

  step() {
    printf '\n== %s\n' "$1"
    probe "$nix" "$url"
  }

  step "A clean baseline"
  sleep 1

  touch "$d/modules/dev.nix"
  step "B mtime only, content identical, TRACKED file"

  sed -i s/one/two/ "$d/flake.nix"
  step "C tracked edit, UNSTAGED"

  git -C "$d" add flake.nix
  step "D same content as C, now STAGED"

  printf '{ z = 1; }\n' >"$d/extra.nix"
  step "E new .nix file, UNTRACKED and not in index"

  git -C "$d" add extra.nix
  step "F same new file, now IN THE INDEX"

  mkdir -p "$d/crates/newcrate"
  printf 'x\n' >"$d/crates/newcrate/Cargo.toml"
  step "G new DIRECTORY with a NON-nix file, untracked"

  git -C "$d" add crates/newcrate/Cargo.toml
  step "H that non-nix file, now IN THE INDEX"

  rm -rf "$d"
}

# Row D of the `path:` table moves narHash although no working-tree file
# changed, and the only thing that did change is `.git/`. That is a claim
# about what the path fetcher COPIES, so it gets measured rather than
# inferred: a flake with no git at all, then `git init` (which adds nothing
# but `.git/`), then `git add`. narHash is mtime-blind, so any movement here
# can only come from new file CONTENT, and the only new content is git's.
prove_path_copies_dotgit() {
  local nix=$1 d
  d=$(mktemp -d)
  printf '{ outputs = _: { x = "one"; }; }\n' >"$d/flake.nix"
  printf '\n### DOES THE path: FETCHER COPY .git?\n'
  printf '\n== P1 no .git at all\n'
  probe "$nix" "path:$d"
  git -C "$d" init -q
  git -C "$d" config core.hooksPath /dev/null
  printf '\n== P2 git init only, NO working-tree file changed\n'
  probe "$nix" "path:$d"
  git -C "$d" add -A
  printf '\n== P3 git add, still NO working-tree file changed\n'
  probe "$nix" "path:$d"
  # Direct observation rather than inference from hashes: does the store
  # copy literally contain .git? This is also the cost argument, because
  # computing the key copies whatever it includes.
  local sp
  sp=$("$nix" --extra-experimental-features 'nix-command flakes' \
    flake metadata --json "path:$d" --no-write-lock-file 2>/dev/null |
    python3 -c 'import json,sys; print(json.load(sys.stdin).get("path",""))')
  printf '\n== P4 the store copy itself\n'
  printf '  store path     %s\n' "${sp:-<none>}"
  if [ -n "$sp" ] && [ -e "$sp/.git" ]; then
    # shellcheck disable=SC2012  # a count of entries, not their names;
    # `find` would recurse and count the directory itself.
    printf '  .git in store  PRESENT (%s entries)\n' \
      "$(ls -a "$sp/.git" | wc -l)"
  else
    printf '  .git in store  absent\n'
  fi
  rm -rf "$d"
}

# The hole the eight states cannot show, because all eight keep one commit.
# `locked.narHash` is a hash of CONTENT. `self.rev`, `self.shortRev` and
# `self.lastModified` are EVALUABLE and are not content: re-committing an
# identical tree moves all three. xi's own flake evaluates one of them at
# nix/crane.nix:17 (`self.shortRev or self.dirtyShortRev or "dirty"`), which
# is where the store path `xi-4.5.0-2ea9c82` gets its suffix. So this is not
# a hypothetical: it asks whether a fact derived from an eval can outlive
# the key that is supposed to bound it.
prove_narhash_blind_to_rev() {
  local nix=$1 d
  d=$(mktemp -d)
  (
    cd "$d" || exit 1
    git init -q
    git config core.hooksPath /dev/null
    git config commit.gpgsign false
    git config user.email a@b
    git config user.name a
    printf '{ outputs = { self, ... }: { x = self.shortRev or "none"; }; }\n' \
      >flake.nix
    git add -A
    git commit -qm one >/dev/null 2>&1
  ) || {
    echo "cannot create flake"
    return 1
  }

  evaluated() {
    "$nix" --extra-experimental-features 'nix-command flakes' \
      eval --raw --no-write-lock-file "$d#x" 2>/dev/null
  }

  printf '\n### IS narHash BLIND TO rev AND lastModified?\n'
  printf '\n== Q1 one commit, clean\n'
  probe "$nix" "$d"
  printf '  EVALUATED x   %s\n' "$(evaluated)"

  # Q2 moves two things at once (the fallback string AND dirtiness), so it
  # proves nothing on its own. It is here to set up Q3, where the tree is
  # byte-identical and only the history moves.
  sed -i 's/none/nothing/' "$d/flake.nix"
  printf '\n== Q2 a tracked edit, UNCOMMITTED\n'
  probe "$nix" "$d"
  printf '  EVALUATED x   %s\n' "$(evaluated)"

  # The ordinary case, and the one that matters: committing work already
  # done. The TREE is byte-identical to Q2, so narHash cannot move, but the
  # flake stops being dirty and self.shortRev starts existing.
  git -C "$d" add -A
  git -C "$d" commit -qm two >/dev/null 2>&1
  printf '\n== Q3 that same edit, now COMMITTED, tree identical to Q2\n'
  probe "$nix" "$d"
  printf '  EVALUATED x   %s\n' "$(evaluated)"

  # Identical TREE, different commit. --amend with both dates forced is the
  # smallest mutation that moves the revision without touching content.
  GIT_COMMITTER_DATE='2030-01-01T00:00:00 +0000' git -C "$d" \
    commit -q --amend --no-edit --date='2030-01-01T00:00:00 +0000' \
    >/dev/null 2>&1
  printf '\n== Q4 same tree again, RE-COMMITTED (amend, forced dates)\n'
  probe "$nix" "$d"
  printf '  EVALUATED x   %s\n' "$(evaluated)"
  rm -rf "$d"
}

# One tree, every runtime. The per-runtime suites below cannot answer
# "do two runtimes agree about the same flake", because each suite builds
# its own repository and so its own commit hash. This block fixes the
# commit dates so the tree is identical for everyone, and asks.
compare_runtimes_on_one_tree() {
  local d r
  d=$(mktemp -d)
  (
    cd "$d" || exit 1
    git init -q
    git config core.hooksPath /dev/null
    git config commit.gpgsign false
    git config user.email a@b
    git config user.name a
    printf '{ outputs = _: { x = "one"; }; }\n' >flake.nix
    git add -A
    GIT_COMMITTER_DATE='2030-01-01T00:00:00 +0000' \
      git commit -qm init --date='2030-01-01T00:00:00 +0000' >/dev/null 2>&1
  ) || {
    echo "cannot create flake"
    return 1
  }
  printf '\n### DO THE RUNTIMES AGREE ABOUT ONE IDENTICAL TREE?\n'
  while IFS= read -r r; do
    [ -n "$r" ] || continue
    printf '\n== %s\n' "$("$r" --version 2>&1 | head -1)"
    probe "$r" "$d"
  done <<<"$(candidate_runtimes)"
  rm -rf "$d"
}

# ---------------------------------------------------------------- runtimes

PATH_NIX=$(find_real_nix) || {
  echo "no real nix found on PATH"
  exit 1
}
echo "PATH runtime (what round 1 measured):"
echo "  $PATH_NIX"
echo "  $("$PATH_NIX" --version 2>&1 | head -1)"
echo "XI_NIX_BIN: ${XI_NIX_BIN:-<unset>}"
echo
echo "all candidate runtimes, in nix-command's own precedence order:"
RUNTIMES=$(candidate_runtimes)
printf '%s\n' "$RUNTIMES" | while IFS= read -r r; do
  [ -n "$r" ] || continue
  printf '  %-72s %s\n' "$r" "$("$r" --version 2>&1 | head -1)"
done

# ------------------------------------------------------- the eight states
# Every runtime crossed with every fetcher. Round 1 measured one cell of
# this grid and the design read it as the whole grid.
i=0
while IFS= read -r r; do
  [ -n "$r" ] || continue
  i=$((i + 1))
  ver=$("$r" --version 2>&1 | head -1)
  printf '\n\n########## RUNTIME %d: %s\n' "$i" "$ver"
  printf '# %s\n' "$r"
  suite "$r" git "R$i $ver"
  suite "$r" path "R$i $ver"
  prove_path_copies_dotgit "$r"
  prove_narhash_blind_to_rev "$r"
done <<<"$RUNTIMES"

compare_runtimes_on_one_tree

printf '\n== done\n'
