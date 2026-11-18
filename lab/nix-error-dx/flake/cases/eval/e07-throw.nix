# CASE e07  -  builtins.throw with a hand-written message.
# The BEST-case nix error: an author-controlled sentence. Useful as the
# quality ceiling to compare every other case against.
_ctx:
let
  mkUrl =
    scheme:
    if scheme == "https" then
      "https://example.invalid"
    else
      throw "unsupported URL scheme '${scheme}': xi only speaks https, got it from sources.toml";
in
mkUrl "gopher"
