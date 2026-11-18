# CASE e06  -  assertion failure.
# nix prints the assertion EXPRESSION but never the offending VALUE, so you
# are told `port < 65536` failed without being told port was 99999.
_ctx:
let
  port = 99999;
in
assert port < 65536;
port
