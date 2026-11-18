# CASE e05  -  infinite recursion between two attrsets.
# The canonical "nix told me nothing useful" error: the message names no
# file, no attribute, and no cycle. --show-trace barely helps.
_ctx:
let
  a = {
    x = b.x + 1;
  };
  b = {
    x = a.x + 1;
  };
in
a.x
