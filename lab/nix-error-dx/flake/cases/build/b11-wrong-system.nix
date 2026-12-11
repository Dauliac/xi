# CASE b11  -  a derivation for a system this machine cannot build.
# Probes one of nix's better-phrased errors ("a 'aarch64-darwin' with
# features {} is required ... but I am a 'x86_64-linux'") and whether the
# actionable remedy (remote builder / binfmt) is ever suggested.
{ pkgs, ... }:
derivation {
  name = "b11-wrong-system";
  system = "aarch64-darwin";
  builder = "/bin/sh";
  args = [
    "-c"
    "echo hi > $out"
  ];
}
