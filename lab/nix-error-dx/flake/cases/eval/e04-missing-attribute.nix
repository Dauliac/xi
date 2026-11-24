# CASE e04  -  missing attribute, with a near-miss typo.
# Probes whether nix offers a "did you mean" suggestion, and whether it
# tells you WHICH attrset was missing the key (it usually does not).
_ctx:
let
  cfg = {
    enable = true;
    settings = {
      port = 8080;
      bindAddress = "127.0.0.1";
    };
  };
in
cfg.settings.bindAddress
