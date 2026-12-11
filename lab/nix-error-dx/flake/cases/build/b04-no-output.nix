# CASE b04  -  the builder succeeds but produces no $out.
# Exit code 0, yet the build "fails". Probes whether the UI can explain a
# failure that has no error line anywhere in the log.
{ pkgs, ... }:
pkgs.runCommand "b04-no-output" { } ''
  echo "building artifact"
  mkdir -p "$TMPDIR/staging"
  echo "artifact contents" > "$TMPDIR/staging/result"
  echo "build finished successfully"
''
