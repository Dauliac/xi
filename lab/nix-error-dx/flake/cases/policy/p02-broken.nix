# CASE p02  -  package marked broken.
{ pkgs, ... }:
pkgs.runCommand "p02-broken"
  {
    meta = {
      broken = true;
      description = "a deliberately broken lab package";
    };
  }
  ''
    touch $out
  ''
