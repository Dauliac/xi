# What flake.nix actually declares: the nixos-unstable channel tarball.
# (flake.lock still carries a stale github/nixpkgs-unstable entry from Feb 2026,
# so a real build re-resolves this input anyway.)
builtins.fetchTarball {
  url = "https://channels.nixos.org/nixos-unstable/nixexprs.tar.xz";
}
