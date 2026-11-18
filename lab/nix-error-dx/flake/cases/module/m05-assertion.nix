# CASE m05  -  a failing module-system `assertions` entry.
# nixpkgs' own best-practice error channel: an author-written sentence
# delivered through the module system. Compare against e06 (bare assert).
{ lib, ... }:
let
  evaluated = lib.evalModules {
    modules = [
      {
        options.assertions = lib.mkOption {
          type = lib.types.listOf lib.types.unspecified;
          default = [ ];
        };
      }
      {
        _file = "modules/xi/sources.nix";
        assertions = [
          {
            assertion = false;
            message = "xi.sources.remote is set but xi.sources.branch is empty; set a branch or unset the remote";
          }
        ];
      }
    ];
  };
  failed = builtins.filter (a: !a.assertion) evaluated.config.assertions;
in
if failed == [ ] then
  "ok"
else
  throw "Failed assertions:\n${lib.concatMapStringsSep "\n" (a: "- ${a.message}") failed}"
