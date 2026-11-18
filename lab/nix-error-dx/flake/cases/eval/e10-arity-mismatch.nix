# CASE e10  -  function called with an unexpected argument.
# Extremely common with overlays and flake-parts modules, where the caller
# is framework code the user never wrote.
_ctx:
let
  mkService =
    {
      name,
      port,
    }:
    "${name}:${toString port}";
in
mkService {
  name = "api";
  port = 8080;
  prot = "tcp";
}
