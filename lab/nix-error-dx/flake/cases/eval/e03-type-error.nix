# CASE e03  -  type error: attribute selection on a non-attrset.
# Real-world trigger: an option that used to be a submodule became a string.
_ctx:
let
  settings = "listenAddress=0.0.0.0";
in
settings.listenAddress
