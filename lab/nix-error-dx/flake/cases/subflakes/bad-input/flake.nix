{
  description = "CASE f03  -  a flake input that cannot be resolved";

  # Points at a path that does not exist. The failure happens during
  # LOCKING, before any of this flake's own code is evaluated  -  a distinct
  # phase that the CLI does not visually separate from evaluation.
  inputs.vendored.url = "path:/var/empty/xi-lab-no-such-flake";

  outputs =
    { self, vendored }:
    {
      value = vendored.outPath;
    };
}
