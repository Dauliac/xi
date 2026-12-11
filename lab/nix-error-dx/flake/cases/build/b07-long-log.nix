# CASE b07  -  2000 lines of progress, then a failure.
# The truncation case. nix shows the last `log-lines` (default 25) and
# points at `nix log`. Probes: is the retained window the RIGHT window?
# Here the real error is emitted 40 lines before the end, so the default
# window happens to catch it  -  but the 1960 lines of noise above it are
# what a human has to wade through in `nix log`.
{ pkgs, ... }:
pkgs.runCommand "b07-long-log" { } ''
  for i in $(seq 1 1960); do
    echo "[$i/2000] CC   src/module_$i.o"
  done
  echo "src/link.c:118:7: error: undefined reference to 'xi_session_open'" >&2
  for i in $(seq 1961 2000); do
    echo "[$i/2000] CC   src/module_$i.o"
  done
  echo "collect2: error: ld returned 1 exit status" >&2
  exit 1
''
