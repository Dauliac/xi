# CASE m04  -  a definition that does not match the option's declared type.
# One of the few nix errors that names the file (`_file`) AND the value.
# Useful as a positive example of what good looks like.
{ lib, ... }:
(lib.evalModules {
  modules = [
    { options.networking.hostName = lib.mkOption { type = lib.types.str; }; }
    {
      _file = "modules/hosts/alpha.nix";
      networking.hostName = 42;
    }
  ];
}).config.networking.hostName
