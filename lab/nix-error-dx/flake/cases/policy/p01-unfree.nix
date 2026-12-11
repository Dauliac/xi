# CASE p01  -  refused for an unfree licence.
# nixpkgs' refusals are the HIGHEST-quality errors in the ecosystem: they
# state the cause, name the attribute, and list three concrete remedies.
# The corpus needs them as the target to aim at.
{ pkgs, lib, ... }:
pkgs.runCommand "p01-unfree"
  {
    meta = {
      license = lib.licenses.unfree;
      description = "a deliberately unfree lab package";
    };
  }
  ''
    touch $out
  ''
