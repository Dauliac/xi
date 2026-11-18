# CASE b05  -  fixed-output derivation hash mismatch.
# Reproduced WITHOUT network: the builder writes known bytes while the
# declared hash is all zeros. Same error text as a bad `sha256 =` on a
# fetchurl, which is the real-world form.
{ pkgs, lib, ... }:
pkgs.runCommand "b05-hash-mismatch"
  {
    outputHashMode = "flat";
    outputHashAlgo = "sha256";
    outputHash = lib.fakeSha256;
  }
  ''
    printf 'the bytes that were actually produced\n' > $out
  ''
