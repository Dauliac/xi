#!/usr/bin/env bash
# A/B the same xi invocations against real nix and against numtide/iets.
#
# iets picks "classic mode" (behave like `nix`) from argv[0], so the
# override must point at a file NAMED nix -> hence the symlink shim.
# xi already honours XI_NIX_BIN (nix-command/src/lib.rs:298), so no xi
# code change is needed to run this.
#
# shortcut: wall-clock via hyperfine/time, no eval-cache control. Drop
# ~/.cache/nix/eval-cache-v* between runs if you want cold numbers.
set -euo pipefail

root=$(git rev-parse --show-toplevel)
shim="$root/spike-iets/shim"
XI=${XI:-xi}
FLAKE=${FLAKE:-.}

iets_bin=${IETS_BIN:-$(command -v iets || true)}
if [ -z "$iets_bin" ]; then
  echo "no iets on PATH. get one:" >&2
  echo "  nix build github:numtide/iets && IETS_BIN=\$PWD/result/bin/iets $0" >&2
  exit 1
fi

mkdir -p "$shim"
ln -sf "$iets_bin" "$shim/nix"

# Eval-dominated, read-only xi commands. Add your own.
cmds=(
  "show --json"
  "lib"
  "check --dry-run"
)

# The verb's words arrive as separate arguments rather than as one
# string to word-split: `$args` had to stay unquoted to split `show
# --json` into two, which shellcheck flags (SC2086) and whose suggested
# fix - quoting it - would pass the whole thing as one argument.
run() {
  local label=$1 nixbin=$2
  shift 2
  local t0 t1
  t0=$(date +%s.%N)
  env XI_NIX_BIN="$nixbin" "$XI" "$@" --flake "$FLAKE" >/dev/null 2>&1 || echo "  ($label FAILED - see note)" >&2
  t1=$(date +%s.%N)
  printf '  %-8s %6.2fs\n' "$label" "$(echo "$t1 - $t0" | bc)"
}

real_nix=$(command -v nix)
for args in "${cmds[@]}"; do
  echo "xi $args"
  read -ra argv <<<"$args"
  run nix "$real_nix" "${argv[@]}"
  run iets "$shim/nix" "${argv[@]}"
done
