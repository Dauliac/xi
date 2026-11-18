# CASE e01  -  parse error.
# The most basic failure: nix cannot even read the file.
# Real-world trigger: a missing semicolon after a let binding.
_ctx:
let
  host = "alpha"
  port = 8080;
in
"${host}:${toString port}"
