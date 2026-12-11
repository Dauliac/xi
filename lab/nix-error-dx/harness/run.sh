#!/usr/bin/env bash
#
# nix-error-dx harness: run every case in cases.list and capture each failure
# in six renderings, so the SAME error can be compared across every surface
# available to us.
#
#   human.ansi     stock nix, default log format, on a pty (what a human sees)
#   human.txt      the same, ANSI + CR resolved             (diffable)
#   pipe.txt       stock nix, default format, NOT a pty     (what CI / a pipe sees)
#   trace.txt      --show-trace                             (the "tell me more" path)
#   raw.txt        --log-format raw                         (unstructured firehose)
#   internal.jsonl --log-format internal-json --verbose     (machine-readable path)
#   xi.ansi/.txt   the same command through xi's `nix` shim (today's xi UX)
#
# IMPORTANT: on this machine `nix` on PATH is a wrapper that routes `nix
# build` to `xi build`. Capturing a stock-nix baseline therefore requires
# resolving the real binary out of XI_NIX_BIN. Both are captured: stock nix
# is the baseline, xi is the thing we are trying to improve.
#
# Deliberately NOT set -e: every case is expected to fail.

set -uo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# Resolved to a PHYSICAL path, deliberately. `lab/` is reached through a
# symlink in some worktrees (it is untracked, so `git worktree add` never
# creates it, and the working copy is shared by symlinking it in). nix
# refuses a `path:` flake reference whose ancestor is a symlink, with
# "error: path '...' is a symlink", so every cache-layer case would skip
# with "no fixture" and the harness would silently capture nothing.
LAB="$(cd "$(dirname "$HERE")" && pwd -P)"
FLAKE="path:$LAB/flake"
SUB="path:$LAB/flake/cases/subflakes"
LOGS="$LAB/logs"
CLEAN="$HERE/clean.py"

ONLY="${1:-}"

# ── resolve the stock nix binary, behind whatever shim is on PATH ─────────
XI_SHIM="$(command -v nix || true)"
NIX_BIN="${XI_NIX_BIN:-}"
if [ -z "$NIX_BIN" ] && [ -n "$XI_SHIM" ]; then
  NIX_BIN="$(sed -n 's/^export XI_NIX_BIN="\(.*\)"$/\1/p' "$XI_SHIM" 2>/dev/null | head -1)"
fi
[ -n "$NIX_BIN" ] || NIX_BIN="$XI_SHIM"
if [ ! -x "$NIX_BIN" ]; then
  echo "run.sh: cannot resolve a usable nix binary (tried XI_NIX_BIN, $XI_SHIM)" >&2
  exit 2
fi

# Is the PATH `nix` actually a shim worth capturing separately?
CAPTURE_XI=0
if [ -n "$XI_SHIM" ] && [ "$XI_SHIM" != "$NIX_BIN" ]; then CAPTURE_XI=1; fi

# Reproducible rendering: fixed width, no locale surprises.
export COLUMNS=100
export LC_ALL=C
export TERM=xterm-256color
unset NO_COLOR CLICOLOR_FORCE

have_script=1
command -v script >/dev/null 2>&1 || have_script=0

mkdir -p "$LOGS"

# ── substitution fixture (the `cache` layer) ──────────────────────────────
#
# Every other case is a pure function of the flake, so running it six times
# gives six identical renderings. A substitution is NOT: it is a property of
# a store, and it happens exactly once. The second variant of the same case
# would find the path already present and capture a no-op, so each variant
# runs against its own chroot store, wiped immediately before it starts.
#
# Two substituter flavours, because they do not emit the same events:
#   file://  populates copy-path (kind 100) only
#   https:// populates copy-path AND file-transfer (kind 101)
# A UI tested only against a local cache would never render a transfer lane,
# which is why both are captured rather than one standing in for the other.
SUBDIR="$LAB/.sub-fixture"
SUBCACHE="$SUBDIR/cache"
SUBSTORE="$SUBDIR/store"
SUBPAYLOAD=""
SUBMANY=""
SUBREMOTE=""
RESET_STORE=0
SUB_RESET_FAILED=0

# Point this at any binary cache to capture the remote flavour against it,
# including a private one. Deliberately NOT read from a config file: a
# committed corpus must be reproducible by anyone, and a private URL or a
# credential in the manifest would make it reproducible by one person.
SUB_REMOTE_URL="${XI_LAB_SUBSTITUTER:-}"

prepare_sub_fixture() {
  rm -rf "$SUBDIR"
  mkdir -p "$SUBCACHE" "$SUBSTORE"

  # The local payload is the lab's own control output: tiny, already built,
  # no runtime references, so the closure is exactly one path.
  SUBPAYLOAD="$("$NIX_BIN" build --no-link --print-out-paths \
    "$FLAKE#c01-success" --option warn-dirty false 2>/dev/null | tail -1)"
  if [ -z "$SUBPAYLOAD" ]; then
    echo "run.sh: cannot build the substitution payload; skipping cache layer" >&2
    return 1
  fi
  "$NIX_BIN" copy --to "file://$SUBCACHE" "$SUBPAYLOAD" >/dev/null 2>&1 || return 1

  # The MANY-path payload, for s03. F10's threat to validity was that s01 and
  # s02 each substitute exactly one path, so the counts were confirmed but
  # contention, ordering and a stall among many were not observed at all.
  #
  # Built here rather than added to the lab flake as a case file, which was
  # the other option and is wrong for two reasons: these are harness fixture
  # material rather than a failure mode, and a new `packages` attribute would
  # change what `nix flake show` prints, silently perturbing the x01 and x02
  # captures that read it. The remote payload above already sets the
  # precedent for `--impure --expr` against the lab's own nixpkgs.
  #
  # The root REFERENCES each leaf by writing its store path into a file, so
  # the leaves are in the runtime closure rather than merely the build one.
  # `nix copy` copies the runtime closure, so that is what makes this many
  # paths instead of one. Each leaf has distinct content, hence a distinct
  # hash, and no references of its own, so every path in the closure is tiny
  # and the whole fixture stays cheap enough to rebuild on every run.
  SUBMANY="$("$NIX_BIN" build --no-link --print-out-paths --impure --expr "
    let
      pkgs = (builtins.getFlake \"$FLAKE\").inputs.nixpkgs.legacyPackages.\${builtins.currentSystem};
      leaf = n: pkgs.runCommand \"s03-leaf-\${toString n}\" { } ''
        mkdir -p \$out
        echo \"leaf \${toString n}\" > \$out/n
      '';
      leaves = map leaf (builtins.genList (i: i + 1) ${SUBMANY_LEAVES:-12});
    in
    pkgs.runCommand \"s03-many-paths\" { refs = leaves; } ''
      mkdir -p \$out
      for r in \$refs; do echo \"\$r\" >> \$out/refs; done
    ''
  " --option warn-dirty false 2>/dev/null | tail -1)"
  if [ -z "$SUBMANY" ]; then
    echo "run.sh: cannot build the many-path payload; s03 will be skipped" >&2
  else
    "$NIX_BIN" copy --to "file://$SUBCACHE" "$SUBMANY" >/dev/null 2>&1 \
      || SUBMANY=""
  fi

  # The remote payload must be a path the remote cache actually has and this
  # store may not. A source tarball is fixed-output with no dependencies, so
  # one path is one substitution.
  if [ -n "$SUB_REMOTE_URL" ]; then
    SUBREMOTE="$("$NIX_BIN" eval --raw --impure --expr \
      "(builtins.getFlake \"$FLAKE\").inputs.nixpkgs.legacyPackages.\${builtins.currentSystem}.hello.src.outPath" \
      2>/dev/null)"
    [ -n "$SUBREMOTE" ] || echo "run.sh: cannot resolve the remote payload" >&2
  fi
  return 0
}

HAVE_SUB=0
prepare_sub_fixture && HAVE_SUB=1

{
  printf '{\n'
  printf '  "nix_version": "%s",\n' "$("$NIX_BIN" --version | head -1)"
  printf '  "nix_bin": "%s",\n' "$NIX_BIN"
  printf '  "xi_shim": "%s",\n' "$XI_SHIM"
  printf '  "captured_xi_variant": %s,\n' "$([ "$CAPTURE_XI" = 1 ] && echo true || echo false)"
  printf '  "captured_by": "lab/nix-error-dx/harness/run.sh",\n'
  printf '  "columns": %s,\n' "$COLUMNS"
  printf '  "pty_capture": %s,\n' "$([ "$have_script" = 1 ] && echo true || echo false)"
  printf '  "log_lines_default": "%s",\n' "$("$NIX_BIN" config show log-lines 2>/dev/null || echo unknown)"
  printf '  "sandbox": "%s"\n' "$("$NIX_BIN" config show sandbox 2>/dev/null || echo unknown)"
  printf '}\n'
} >"$LOGS/_env.json"

LAST_RC=0
LAST_MS=0

run_variant() {
  # $1 outfile  $2 use_pty  $3.. argv
  #
  # Children read stdin from /dev/null on purpose: the case loop reads the
  # manifest on fd 3, but `script` would otherwise still inherit fd 0 and
  # swallow whatever is on it.
  local out="$1" pty="$2"
  shift 2
  local start end rc
  # A substitution happens once per store. Wipe it so this variant sees the
  # payload as missing, exactly as the first variant did.
  #
  # u+rwX, not u+w: a store path that is a directory lands at mode 555, and
  # its contents cannot be unlinked until the directory itself is writable.
  # Then VERIFY, because the failure mode of a half-done reset is silent and
  # expensive: nix finds the path already present, substitutes nothing, exits
  # 0, and the capture looks like a successful substitution with no events.
  if [ "$RESET_STORE" = 1 ]; then
    chmod -R u+rwX "$SUBSTORE" 2>/dev/null || true
    rm -rf "$SUBSTORE" 2>/dev/null || true
    mkdir -p "$SUBSTORE"
    local left
    left=$(find "$SUBSTORE/nix/store" -mindepth 1 -maxdepth 1 2>/dev/null | wc -l)
    if [ "$left" != 0 ]; then
      echo "run.sh: store not empty after reset ($left path(s) left in" \
        "$SUBSTORE); this capture would be a no-op" >&2
      SUB_RESET_FAILED=1
    fi
  fi
  start=$(date +%s%3N)
  if [ "$pty" = 1 ] && [ "$have_script" = 1 ]; then
    # `script` gives nix a pty, so it renders its progress bar and colours.
    # The trailing /dev/null is script's typescript file (we only want the
    # pty, not a transcript); the redirect is the child's stdin. They are
    # the same path but not the same thing, hence the shellcheck waiver.
    # shellcheck disable=SC2094
    script -qec "$(printf '%q ' "$@")" /dev/null >"$out" 2>&1 </dev/null
  else
    "$@" >"$out" 2>&1 </dev/null
  fi
  rc=$?
  end=$(date +%s%3N)
  LAST_RC=$rc
  LAST_MS=$((end - start))
  return 0
}

lines() { wc -l <"$1" 2>/dev/null | tr -d ' ' || echo 0; }
bytes() { wc -c <"$1" 2>/dev/null | tr -d ' ' || echo 0; }

total=0
# Manifest is read on fd 3 so children cannot consume it.
while IFS='|' read -r -u 3 id layer opts argv; do
  case "$id" in '' | '#'*) continue ;; esac
  if [ -n "$ONLY" ] && [[ $id != *"$ONLY"* ]]; then continue; fi

  # The cache layer needs a fixture; skip it rather than capture a no-op.
  RESET_STORE=0
  if [ "$layer" = cache ]; then
    if [ "$HAVE_SUB" != 1 ]; then
      printf '%-30s %-8s skipped (no fixture)\n' "$id" "$layer"
      continue
    fi
    if [[ $argv == *REMOTEPAYLOAD* ]] && [ -z "$SUBREMOTE" ]; then
      printf '%-30s %-8s skipped (set XI_LAB_SUBSTITUTER)\n' "$id" "$layer"
      continue
    fi
    if [[ $argv == *MANYPAYLOAD* ]] && [ -z "$SUBMANY" ]; then
      printf '%-30s %-8s skipped (no many-path payload)\n' "$id" "$layer"
      continue
    fi
    RESET_STORE=1
    SUB_RESET_FAILED=0
  fi

  # Both columns get the same tokens: a case may need a store path in its
  # options as readily as in its argv.
  #
  # Order matters. SUB is a prefix of SUBCACHE and SUBSTORE, so expanding it
  # first would turn `SUBCACHE` into `<subflakes>CACHE`. Longest token first.
  expand_tokens() {
    local s="$1"
    s="${s//FLAKE/$FLAKE}"
    s="${s//LOCALPAYLOAD/$SUBPAYLOAD}"
    s="${s//MANYPAYLOAD/$SUBMANY}"
    s="${s//REMOTEPAYLOAD/$SUBREMOTE}"
    s="${s//REMOTEURL/$SUB_REMOTE_URL}"
    s="${s//SUBCACHE/file://$SUBCACHE}"
    s="${s//SUBSTORE/local?root=$SUBSTORE}"
    s="${s//SUB/$SUB}"
    printf '%s' "$s"
  }

  read -r -a NIXARGS <<<"$(expand_tokens "$argv")"
  OPTARGS=()
  [ -n "$opts" ] && read -r -a OPTARGS <<<"$(expand_tokens "$opts")"

  dir="$LOGS/$id"
  mkdir -p "$dir"
  total=$((total + 1))
  printf '%-30s %-8s' "$id" "$layer"

  common=("${NIXARGS[@]}" ${OPTARGS[@]+"${OPTARGS[@]}"} --option warn-dirty false)
  base=("$NIX_BIN" "${common[@]}")

  printf 'nix %s\n' "${common[*]}" >"$dir/cmd"

  run_variant "$dir/human.ansi" 1 "${base[@]}"
  rc_human=$LAST_RC
  ms_human=$LAST_MS
  python3 "$CLEAN" <"$dir/human.ansi" >"$dir/human.txt"

  run_variant "$dir/pipe.txt" 0 "${base[@]}"
  rc_pipe=$LAST_RC

  run_variant "$dir/trace.txt" 0 "${base[@]}" --show-trace
  run_variant "$dir/raw.txt" 0 "${base[@]}" --log-format raw
  run_variant "$dir/internal.jsonl" 0 "${base[@]}" --log-format internal-json --verbose

  rc_xi="null"
  if [ "$CAPTURE_XI" = 1 ]; then
    run_variant "$dir/xi.ansi" 1 "$XI_SHIM" "${common[@]}"
    rc_xi=$LAST_RC
    python3 "$CLEAN" <"$dir/xi.ansi" >"$dir/xi.txt"
  fi

  {
    printf '{\n'
    printf '  "id": "%s",\n' "$id"
    printf '  "layer": "%s",\n' "$layer"
    [ "$layer" = cache ] && printf '  "store_reset_ok": %s,\n' \
      "$([ "$SUB_RESET_FAILED" = 0 ] && echo true || echo false)"
    printf '  "exit_human": %s,\n' "$rc_human"
    printf '  "exit_pipe": %s,\n' "$rc_pipe"
    printf '  "exit_xi": %s,\n' "$rc_xi"
    printf '  "duration_ms": %s,\n' "$ms_human"
    printf '  "lines": { "human": %s, "pipe": %s, "trace": %s, "raw": %s, "json": %s, "xi": %s },\n' \
      "$(lines "$dir/human.txt")" "$(lines "$dir/pipe.txt")" \
      "$(lines "$dir/trace.txt")" "$(lines "$dir/raw.txt")" \
      "$(lines "$dir/internal.jsonl")" "$(lines "$dir/xi.txt")"
    printf '  "bytes": { "human": %s, "pipe": %s, "trace": %s, "raw": %s, "json": %s, "xi": %s }\n' \
      "$(bytes "$dir/human.txt")" "$(bytes "$dir/pipe.txt")" \
      "$(bytes "$dir/trace.txt")" "$(bytes "$dir/raw.txt")" \
      "$(bytes "$dir/internal.jsonl")" "$(bytes "$dir/xi.txt")"
    printf '}\n'
  } >"$dir/meta.json"

  printf ' exit=%-3s %6sms  human=%-5s trace=%-6s json=%-6s xi=%s\n' \
    "$rc_human" "$ms_human" "$(lines "$dir/human.txt")" \
    "$(lines "$dir/trace.txt")" "$(lines "$dir/internal.jsonl")" \
    "$(lines "$dir/xi.txt")"
done 3< <(grep -v '^[[:space:]]*#' "$HERE/cases.list")

echo
echo "captured $total case(s) into $LOGS"
echo "stock nix: $NIX_BIN"
[ "$CAPTURE_XI" = 1 ] && echo "xi shim  : $XI_SHIM"
exit 0
