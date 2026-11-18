# CASE b01  -  builder exits non-zero with a short log.
# The floor of the build layer: everything nix knows fits on one screen.
{ pkgs, ... }:
pkgs.runCommand "b01-exit-one" { } ''
  echo "preparing workspace"
  echo "resolving dependencies"
  echo "step 3/3: linking"
  echo "fatal: refusing to link against a stale artifact" >&2
  exit 1
''
