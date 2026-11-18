# CASE b06  -  network access from a non-fixed-output derivation.
# The sandbox denies it, but the error surfaces as a DNS/connect failure
# from curl  -  the actual cause ("this derivation is not fixed-output, so it
# has no network") appears nowhere in the output.
{ pkgs, ... }:
pkgs.runCommand "b06-network-in-sandbox" { nativeBuildInputs = [ pkgs.curl ]; } ''
  echo "fetching dependency manifest"
  curl --silent --show-error --fail https://channels.nixos.org/ > $out
''
