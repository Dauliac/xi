# CASE m02  -  two modules define the same option with different values.
# The error names the values but NOT which module supplied each one, which
# is the only thing the operator actually needs.
{ lib, ... }:
(lib.evalModules {
  modules = [
    { options.networking.hostName = lib.mkOption { type = lib.types.str; }; }
    {
      _file = "modules/base.nix";
      networking.hostName = "alpha";
    }
    {
      _file = "modules/overrides.nix";
      networking.hostName = "beta";
    }
  ];
}).config.networking.hostName
