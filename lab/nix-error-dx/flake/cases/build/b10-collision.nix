# CASE b10  -  buildEnv collision between two packages owning the same path.
# The home-manager / environment.systemPackages classic. The error names
# two STORE PATHS, which the operator must reverse-map to package names
# themselves  -  nix does not do that mapping.
{ pkgs, ... }:
pkgs.buildEnv {
  name = "b10-collision";
  paths = [
    (pkgs.writeTextDir "bin/xi-tool" "#!/bin/sh\necho from-package-a\n")
    (pkgs.writeTextDir "bin/xi-tool" "#!/bin/sh\necho from-package-b\n")
  ];
}
