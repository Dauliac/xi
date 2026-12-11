# CASE b09  -  the build exceeds its timeout.
# Driven by the harness passing `--option timeout 5`. Probes whether the UI
# distinguishes "your code is wrong" from "we gave up waiting".
{ pkgs, ... }:
pkgs.runCommand "b09-timeout" { } ''
  echo "starting a long-running code generation step"
  sleep 120
  touch $out
''
