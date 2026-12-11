# CASE e11  -  cannot coerce a set to a string.
# Real-world trigger: interpolating a config attrset instead of one of its
# fields, or a derivation that lost its outPath.
_ctx:
let
  endpoint = {
    host = "alpha";
    port = 8080;
  };
in
"connecting to ${endpoint}"
