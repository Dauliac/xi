# Change: xi-vm-dogfood-lab

## Why

`xi-vm-lifecycle` shipped a docker-compose-like multi-VM surface
(`xi.vm.<name>`, `xi vm start --all`, `stop --all`, `check`, `connect`) and xi
does not use it on itself. Two capabilities pay for that:

- **`xi-binary-cache` / `xi-binary-cache-pull` have no booted test.**
  `nix/cache-checks.nix` is entirely eval-level: `runCommand` assertions over
  `mkCacheNixSettings` output and a `surfaceStub` fixture. Nothing in this repo
  ever pushes a store path to a cache and pulls it back. The push transport is
  S3-compatible (`CacheProvider::{CloudflareR2,AwsS3,Generic}`,
  `crates/xi-core/src/args.rs:16`), which means today it can only be exercised
  against a real remote bucket, so it is not exercised at all.

- **`modules/nixos/*` is claimed to work under system-manager and is only proved
  against a stub.** `nix/cache-checks.nix:371` and `nix/sources-checks.nix`'s
  `xi-sources-nixos-module-system-manager-clash` both say so outright: "a real
  system-manager host configuration is not an input of this flake, so the
  surface is reproduced from the module classes that are."
  `flake.nixosModules.sources` (`nix/modules.nix:39`) exists specifically to be
  imported by a system-manager host, and no system-manager host has ever
  imported it here. The stub proves the option _paths_ exist; it cannot prove
  activation works.

A three-VM closed environment closes both gaps with the surface xi already
ships, and doubles as the interactive dev space for debugging those two
capabilities by hand.

## What Changes

A new fixture flake, `tests/vm-lab/`, declaring three `xi.vm.<name>` entries.
**No change to any xi crate, module, or option.** Everything this needs already
exists; see `design.md` for the four mechanisms it leans on.

- `xi.vm.store` (`kind = "nixos"`): the cache. `services.rustfs` with a fixture
  bucket, plus a committed fixture `nix` signing keypair. Pinned `hostPort` so
  the URL the other VMs are built against is stable. (Not `services.minio`:
  nixpkgs has _removed_ the minio package,
  `error: 'minio' has been removed
  since it was abandoned upstream`. See
  `design.md` for why rustfs over the garage the removal message recommends.)
- `xi.vm.host` (`kind = "nixos"`): imports `xi.nixosModules.default`,
  `programs.xi.enable = true`, `programs.xi.cache.targets.lab` pointed at the
  store VM, and an `.xi.toml` `[cache.lab]` push target with
  `provider = "generic"`. Checks assert push-then-pull round-trips.
- `xi.vm.foreign` (`kind = "distro"`, Debian 13): a non-NixOS host that
  activates `xi.nixosModules.sources` through `system-manager`, replacing the
  `surfaceStub` claim with a boot.
- `docs/guides/develop/vm-lab.md`: how to drive it (`xi vm start --all`,
  `connect`, `check`), and what each VM proves.

Two third-party inputs (`numtide/nix-vm-test`, `numtide/system-manager`) are
pinned **in the fixture flake only**, never in xi's shipped `flake.nix`. That is
the precedent `tests/flake-module/flake.nix` already set for `nix-vm-test`, and
its stated reason applies unchanged: pinning a third-party input into the tool
everyone installs is a different call from exercising it in a disposable
fixture.

## Non-Goals

- **No startup ordering.** `xi vm start --all` has no dependency edges and this
  change does not add any. It does not need them:
  `nix.settings.extra-substituters` tolerates an unreachable substituter (nix
  warns and falls back to the other substituters), and a push only happens when
  the operator runs a build. If a later lab does need ordering, that is a
  `xi-vm-lifecycle` delta, not this one.
- **Not a CI gate.** `tests/flake-module` is not referenced by any workflow or
  Justfile recipe either; these fixtures are built by hand. A full three-VM boot
  under QEMU TCG on a GitHub runner is not a gate anyone would keep green.
- **No new `xi` verb.** `--all` already exists on `start` and `stop`.
