# CASE m03  -  infinite recursion through the module fixpoint.
# The single most feared NixOS error. The cycle runs through `config`, so
# the trace is all module-system internals and none of the user's code.
{ lib, ... }:
(lib.evalModules {
  modules = [
    {
      options.alpha = lib.mkOption { type = lib.types.int; };
      options.beta = lib.mkOption { type = lib.types.int; };
    }
    (
      { config, ... }:
      {
        alpha = config.beta + 1;
        beta = config.alpha + 1;
      }
    )
  ];
}).config.alpha
