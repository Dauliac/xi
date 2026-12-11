# CASE m01  -  definition for an option that does not exist (typo).
# `enabled` vs `enable`. The module system knows every declared option name
# and still does not offer the near-miss.
{ lib, ... }:
(lib.evalModules {
  modules = [
    {
      options.services.demo.enable = lib.mkOption {
        type = lib.types.bool;
        default = false;
      };
    }
    { services.demo.enabled = true; }
  ];
}).config
