# CASE b03  -  a real compiler diagnostic inside the build log.
# Probes the nesting problem: gcc already emits a structured, well-designed
# error (file:line:col, caret, note). Nix wraps it in an UNSTRUCTURED log
# and then truncates it. Good diagnostics get destroyed by the transport.
{ pkgs, ... }:
pkgs.runCommandCC "b03-compile-error" { } ''
  cat > main.c <<'CEOF'
  #include <stdio.h>

  int main(void) {
      int count = 3;
      printf("%d\n", cuont);
      return 0;
  }
  CEOF
  echo "compiling main.c"
  $CC -Wall -Werror -o hello main.c
  mkdir -p $out/bin && cp hello $out/bin/
''
