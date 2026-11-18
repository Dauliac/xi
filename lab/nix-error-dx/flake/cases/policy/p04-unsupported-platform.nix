# CASE p04  -  meta.platforms excludes the host.
# Contrast with b11: same underlying situation ("wrong machine"), but
# caught at EVAL by nixpkgs policy rather than at BUILD by the daemon, and
# the two messages look nothing alike.
{ pkgs, ... }:
pkgs.runCommand "p04-unsupported-platform"
  {
    meta = {
      platforms = [ "aarch64-darwin" ];
      description = "a lab package that claims to be darwin-only";
    };
  }
  ''
    touch $out
  ''
