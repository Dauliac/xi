# CASE b02  -  a tool is missing from the build inputs.
# The single most common real build failure. The useful fix ("add X to
# nativeBuildInputs") is something nix never says.
{ pkgs, ... }:
pkgs.runCommand "b02-command-not-found" { } ''
  echo "generating parser"
  bison --version
  touch $out
''
