# CASE f02  -  a flake output that is not a derivation.
# Lives in `packages` on purpose. It produces THREE different reactions from
# three nix subcommands, which is the finding:
#   * `nix build .#f02-not-a-derivation`  -  hard error, and a confusing one
#     ("has 0 entries in its context"), phrased in evaluator internals.
#   * `nix flake show`   -  a `warning:` line, exit 0, listing continues.
#   * `nix flake check`  -  hard error.
# Same defect, three severities. Nothing tells the operator which to believe.
_ctx: "this is a string, not a derivation"
