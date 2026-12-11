# CONTROL c01  -  the only case that succeeds.
# Baseline for "what does a clean run look like", needed to judge how much
# of a failing run's output is signal versus ambient noise.
{ pkgs, ... }:
pkgs.runCommand "c01-success" { } ''
  echo "preparing workspace"
  echo "step 1/1: writing artifact"
  mkdir -p $out
  echo "ok" > $out/result
''
