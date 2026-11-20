#!/usr/bin/env bash
# Settle how `fingerprint` and `locked.narHash` behave on a DIRTY git worktree.
#
# Two design agents measured contradictory things: one found `fingerprint`
# tracks content, a judge found it moves on a bare `touch`. Both cannot hold
# for the same fetcher, and nobody ran the controlled case because every agent
# in the design round was forbidden to write files.
#
# The answer decides the fact store's invalidation key.
#
# The `nix` on PATH is xi's dev shim, a `#!` wrapper that execs
# ./target/debug/xi relative to cwd. We find the real ELF binary the same way
# nix-command's find_real_nix_binary_uncached does: walk PATH, skip anything
# whose first two bytes are "#!", take the first that is not a wrapper.
set -uo pipefail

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

NIX=$(find_real_nix) || { echo "no real nix found on PATH"; exit 1; }
echo "real nix: $("$NIX" --version 2>&1 | head -1)"

D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
cd "$D" || exit 1

git init -q
git config user.email a@b
git config user.name a
printf '{ outputs = _: { x = "one"; }; }\n' > flake.nix
mkdir -p modules
printf '{ y = 1; }\n' > modules/dev.nix
git add -A
git commit -qm init >/dev/null

probe() {
  "$NIX" --extra-experimental-features 'nix-command flakes' \
    flake metadata --json . --no-write-lock-file 2>/tmp/xi-fp-err |
    python3 -c '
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
print("  lastModified ", s(d.get("lastModified", "ABSENT")))
' || { echo "  <probe failed>"; head -3 /tmp/xi-fp-err | sed 's/^/    /'; }
}

step() { printf '\n== %s\n' "$1"; probe; }

step "A clean baseline"
sleep 1

touch modules/dev.nix
step "B mtime only, content identical, TRACKED file"

sed -i s/one/two/ flake.nix
step "C tracked edit, UNSTAGED"

git add flake.nix
step "D same content as C, now STAGED"

printf '{ z = 1; }\n' > extra.nix
step "E new .nix file, UNTRACKED and not in index"

git add extra.nix
step "F same new file, now IN THE INDEX"

mkdir -p crates/newcrate
printf 'x\n' > crates/newcrate/Cargo.toml
step "G new DIRECTORY with a NON-nix file, untracked"

git add crates/newcrate/Cargo.toml
step "H that non-nix file, now IN THE INDEX"

printf '\n== done\n'
