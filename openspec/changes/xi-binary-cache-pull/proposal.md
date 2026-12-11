# Proposal

## Why

A `[cache.<name>]` target configured for push is silently unusable for pull, and
nothing in xi says so.

Found by running `xi build` in this repo with `dauliac-r2` configured. The whole
`cargo-package-*` tree rebuilt from source and the live view's Host column
listed `localhost` and `cache.nixos.org (https)` and nothing else. Three
separate silences stacked up:

1. `[cache.dauliac-r2]` has `provider`/`bucket`/`credentials` but no `pull_url`.
   `Interface::apply_cache_pull_config` (`crates/xi/src/interface.rs:589`)
   collects substituters only from `target.pull_url`, with no fallback from the
   push side, so the list came out empty and `NixPassthroughArgs::to_nix_args`
   (`crates/xi-flake/src/args.rs:137`) emitted no `--option extra-substituters`.
   Nothing logged.
2. No `signing_key` on the target, and `nix.conf` has `secret-key-files =`
   empty. Push signs only when a key is set (`crates/xi-core/src/cache.rs:701`),
   so everything already in the bucket is unsigned and would be refused on the
   way back under `require-sigs = true`. The operator is expected to know to run
   `nix key generate-secret` and `chmod 600` by hand.
3. `xi cache doctor` printed two credential rows and concluded "every configured
   target looks healthy". `check_endpoint` (`crates/xi/src/cache/mod.rs:191`)
   and `check_pull_key` (`crates/xi/src/cache/mod.rs:256`) both early-return
   `Vec::new()` when `pull_url.is_none()`, so a write-only cache is
   indistinguishable from a working one.

Underneath those three is a structural problem. The durable mechanism for pull
already exists and is pointed at the wrong input.
`xi_core::sources::cache_prestage` writes substituters into a generated
`xi.conf`, references it from `nix.conf` with one `!include xi.conf` line
(`cache_prestage.rs:68`), guards unverifiable keys, records a receipt and
reverses byte-for-byte on `unstage`. Its only source of truth is a flake
attribute read through `AttrReader`. It cannot see `[cache.*]` in `config.toml`.
So config-declared caches get pull as per-invocation CLI flags that reach only
xi subcommands, while flake-declared caches get real machine config.
`xi os sources cache status` reports `inactive` here, and the bootstrap plan's
own `Action::CachePrestage` is still a `warn!` stub
(`crates/xi-core/src/sources/bootstrap.rs:1333`).

Two further blockers surface the moment that writer is reused:

- **The writer assumes it owns `nix.conf`.** `write_atomic`
  (`cache_prestage.rs:647`) ends in `fs::rename(&temp, path)`. On a host where
  `/etc/nix/nix.conf` is a store symlink (NixOS, nix-darwin, system-manager)
  that replaces the symlink with a regular file, takes it out of declarative
  management, and the next switch reverts the prestage. `unstage` then refuses,
  because it compares against a recorded hash and the activation changed the
  file (`cache_prestage.rs:933`).
- **The privileged write has no elevation path.** Neither `cache_prestage` nor
  `cache_posthook` contains any `geteuid`, `ElevationStrategy` or `sudo`
  reference. `crates/xi-nixos/src/nixos.rs:108` reads
  `OsSubcommand::Sources(proxy) => proxy.run(Self::scope(), sink)`, dropping the
  `elevation` value every sibling arm receives, while that subcommand's own
  `--help` advertises `-e, --elevation-strategy`. So the verb needs a manual
  `sudo` and the flag it documents does nothing.

## What Changes

Four capabilities, named so the flavour split and the privilege split are
visible in the capability names rather than buried in branches.

- **`xi-binary-cache-key`**: xi owns the signing key lifecycle. Generate the
  Ed25519 secret on demand, idempotently, modelled on the one production
  precedent for this shape, `xi_vm::ssh_key::ensure_keypair`
  (`crates/xi-vm/src/ssh_key.rs:36`), which returns early when both halves exist
  and carries a test asserting it must not regenerate. `0600` on create via the
  existing `set_user_only_file` (`crates/xi/src/config.rs:934`). A default
  location derived from the target name so the common case names no path; the
  explicit `signing_key` field stays as the sops-nix / agenix escape hatch.
- **`xi-binary-cache-pull-source`**: teach the prestage reader to take
  `[cache.*]` targets as an input source alongside `AttrReader`'s flake
  attribute, so one writer serves both. Unblocks `Action::CachePrestage`.
- **`xi-binary-cache-conf-owner`**: the two flavours. A `ConfOwner` seam with an
  imperative implementation (today's `write_atomic` path) and a declarative
  implementation that refuses to write and renders module settings instead.
  Which one applies is **detected**, not configured: `/etc/nix/nix.conf` is
  store-managed iff it is a symlink resolving under `/nix/store`. That test is
  tool-agnostic and covers NixOS, nix-darwin and system-manager without probing
  for any of them.
- **`xi-binary-cache-privilege`**: the root / non-root contract. A trust gate, a
  plan/apply split for the privileged write, the rule that no read-path verb may
  elevate, and the `nixos.rs:108` fix.

Plus the module half for the declarative flavour: `programs.xi.cache` rendering
`nix.settings.extra-substituters` / `extra-trusted-public-keys`, on **two**
module heads. A system-manager-safe head for the system scope, and the
home-manager head for the user scope. The second is not a nicety: home-manager's
own `nix.settings` writes `~/.config/nix/nix.conf` through `xdg.configFile`, a
store symlink exactly like a NixOS `environment.etc` entry, so a user scope can
be declaratively managed too. A standalone-home-manager user on a non-NixOS host
has `/etc/nix` imperative but root-owned and `~/.config/nix` possibly
module-managed, which leaves the home-manager option as their only non-root
route. The `cachePrestage.enable` / `trustDeclaredKeys` options already exist in
`modules/shared/types/sources.nix:222` and are unwired; beads `xi-23ug` and
`xi-wsb2` track that wiring.

Ownership is therefore a property of a **path**, not of a scope, and it is not
specific to `nix.conf`. xi's own home-manager module already store-symlinks
`xi/config.toml` (`modules/home-manager/settings.nix:48`) and `xi/sources.toml`
(`modules/home-manager/sources.nix:56`). That matters immediately for the key
verb: `write_private` (`crates/xi/src/config.rs:907`) opens with
`truncate(true)`, which follows a symlink into the read-only store and fails
`EROFS`, so `ConfigStore::save` cannot run at all under the home-manager module.
The key verb must apply the same ownership test to `config.toml` and print the
`programs.xi.settings.cache.<name>.signing_key` assignment instead of writing.

Out of scope, stated so it is not mistaken for an oversight: remote `xi deploy`
targets. A deploy pushes a closure to a host whose `/etc/nix` ownership is its
own, so flavour detection would have to run per-target over the wire. Filed
separately rather than smuggled in here.

## What this reverses

The flags-only behaviour is **not an oversight**. `xi-binary-cache`'s spec
carries an explicit requirement, "Pull configuration is per-invocation flags,
not a file write", whose text reads "This requirement MUST NOT write or amend
`nix.conf`." This change lifts that prohibition, so it is recorded as a
`MODIFIED` delta against that capability rather than quietly diverging from it.

The reason to lift it: flags reach only the subprocesses xi spawns. A plain
`nix build`, any other user on the host, the daemon's own substitution during a
switch, and every non-xi tool all run without the operator's cache. The
reproduction above is that failure mode. What the original decision was right
about is preserved as the read-path rule: a build applies flags and never
writes. The file write moves to separate, explicit, reversible verbs.

Two drifts in that same requirement are corrected while it is open. Its text
names `--option substituters` / `--option trusted-public-keys`, but the
implementation has always emitted the `extra-` prefixed forms
(`crates/xi-core/src/args.rs:634`, `crates/xi-flake/src/args.rs:139`), with the
rationale recorded at `crates/xi-core/src/args.rs:725`. The `extra-` prefix is
what makes the requirement's own "flags are additive" scenario true, so the spec
text, not the code, is what was wrong.

Because `xi-binary-cache` is still an open change, this change's deltas can only
archive after it does.

## Capabilities

- `xi-binary-cache-key` (new)
- `xi-binary-cache-pull-source` (new)
- `xi-binary-cache-conf-owner` (new)
- `xi-binary-cache-privilege` (new)
- `xi-binary-cache-doctor` (modified: stop calling a push-only target healthy)
- `xi-sources-cache-prestage` (modified: writer gains the `ConfOwner` seam and a
  second input source; `nix.conf`-owning behaviour is no longer assumed)

## Cross-links

- `xi-nixos-module-system-manager-clash` establishes
  `flake.nixosModules.sources`, the narrower system-manager-safe module head.
  The declarative flavour's module belongs on that head, not on `.default`, for
  exactly the reasons that change documents.
- `xi-sources-cache-prestage` is the writer being generalised. Its receipt,
  unstage and key-guard contracts are preserved, not replaced.
- `xi-sources-race` (`xi-wtrq`, open) already notes the sources lock is not
  taken in cache-prestage. The new write paths inherit that gap and must not
  widen it.
- Beads: `xi-2ffs` (doctor silence), `xi-klc3` (key lifecycle), `xi-nswk`
  (prestage from config), `xi-n75c` (missing warn on empty substituter list).
