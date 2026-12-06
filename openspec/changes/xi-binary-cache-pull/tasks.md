# Tasks

Ordered so the key comes first: prestaging a `pull_url` is pointless while
nothing signs the pushed paths.

## 1. Signing key lifecycle (`xi-binary-cache-key`)

- [x] 1.1 A `ensure_signing_key` function in `crates/xi-core/src/cache.rs`,
      modelled on `xi_vm::ssh_key::ensure_keypair`
      (`crates/xi-vm/src/ssh_key.rs:36`): early-return when the file exists,
      shell out to `nix key generate-secret --key-name <target>-1` otherwise,
      set `0600` before returning.
- [x] 1.2 Derive the default key path from the target name under the xi config
      directory. Honour an explicit `signing_key` verbatim, without relocating
      it.
- [x] 1.3 A `xi cache key` verb wiring 1.1 and 1.2, taking no arguments in the
      common case.
- [x] 1.4 Persist the derived path back into `config.toml` via
      `ConfigStore::save` (`crates/xi/src/config.rs:692`) **only when
      `config.toml` is not store-managed**. First production caller of `save`;
      confirm `write_private` leaves the file readable by the invoking user only
      where it already did. Depends on §2's detector, applied to `config.toml`
      rather than `nix.conf`.
- [x] 1.4a When `config.toml` is store-managed, generate the key but do not
      write, and print the `programs.xi.settings.cache.<name>.signing_key`
      assignment to add. Required because `write_private`
      (`crates/xi/src/config.rs:907`) opens with `truncate(true)`, which follows
      the symlink home-manager's `xdg.configFile."xi/config.toml"`
      (`modules/home-manager/settings.nix:48`) installs and fails `EROFS`
      against the read-only store. The raw error must not be how the operator
      learns the file is managed.
- [x] 1.4b Unit: store-managed `config.toml` yields a generated key, no write,
      no `EROFS`, and output naming the module assignment.
- [x] 1.5 Unit: key absent creates with `0600`; key present is byte- and
      mtime-identical on a second run.
- [x] 1.6 Unit: an explicit `signing_key` is neither written nor relocated.
- [x] 1.7 BDD: a push against a keyless target creates no key and reports its
      paths as unsigned.

## 2. nix.conf ownership detection (`xi-binary-cache-conf-owner`)

- [x] 2.1 An `Ownership` enum (`Imperative` / `Declarative`) and a detector in
      `crates/xi-core/src/sources/cache_prestage.rs`: symlink whose
      fully-resolved target lies under the store directory, resolved relative to
      `XI_NIX_SYSROOT`. Takes the path to test as an argument, so it serves
      `nix.conf`, `config.toml` and `sources.toml` alike. Ownership is a
      property of a path, not of a scope.
- [x] 2.2 Extend `ConfPaths` (or a sibling) so the store directory is derived
      from the same root, not hardcoded, so a fixture sysroot can present both
      flavours.
- [x] 2.3 Unit table over the four cases: store symlink, regular file, missing
      file, symlink resolving outside the store.
- [x] 2.4 Assert the detector performs no write and needs no privilege, so read
      paths may call it.

## 3. The `ConfOwner` seam (`xi-binary-cache-conf-owner`)

- [x] 3.1 A `ConfOwner` trait beside `AttrReader` / `KeyAdvertiser` /
      `DaemonReload`, same rationale as their module header.
- [x] 3.2 `Imperative` implementation: today's `amend_nix_conf` +
      `write_atomic` + receipt path, moved behind the trait with no behaviour
      change. Existing prestage/unstage round-trip tests must pass untouched.
- [x] 3.3 `Declarative` implementation: writes nothing, returns the settings it
      would have written plus the module option name. Reports a distinct
      non-error status, following `cache_prestage.rs:852`'s precedent that a
      "nothing happened" answer is not a malfunction.
- [x] 3.4 Select the implementation from §2's detector, per scope.
- [x] 3.5 BDD: system prestage on a store-symlinked `nix.conf` writes nothing,
      records no receipt, names the module option, exits zero.
- [x] 3.6 BDD: user prestage with an unmanaged `~/.config/nix/nix.conf` writes
      `~/.config/nix/xi.conf` normally.
- [x] 3.7 BDD: user prestage with a **store-managed** `~/.config/nix/nix.conf`,
      as home-manager's own `nix.settings` produces via `xdg.configFile`, writes
      nothing and names the home-manager option rather than the NixOS one. The
      bottom-right cell of the design's 2x2; without this the user scope is
      wrongly assumed always writable.

## 4. Config targets as a pull source (`xi-binary-cache-pull-source`)

- [x] 4.1 A second input source feeding the same `CacheSettings`
      (`cache_prestage.rs:176`) from `[cache.*]` targets, using
      `cache_match::select_targets` for scoping and
      `cache::resolve_pull_public_key` for the key.
- [x] 4.2 A target with no `pull_url` contributes nothing and is carried into
      the report by name rather than dropped.
- [x] 4.3 Replace `Action::CachePrestage`'s `warn!` stub
      (`crates/xi-core/src/sources/bootstrap.rs:1333`) with a real apply, and
      the `Reversal::pending` with a real reversal.
- [x] 4.4 Unit: a config-declared target yields its URL and key in the written
      settings.
- [x] 4.5 BDD: a push-only target is named in the report as "push configured,
      pull not configured".

## 5. Trust gate (`xi-binary-cache-privilege`)

- [x] 5.1 Read the effective `trusted-users` and `trusted-substituters`. Reuse
      the existing nix-settings read path if one exists; otherwise a narrow
      reader behind a trait, for the usual testability reason.
- [ ] 5.2 Gate every pull-config write on the answer. Refuse rather than write
      config the daemon would ignore.
- [x] 5.3 The refusal names both remedies: add the user to `trusted-users`, or
      have an administrator list the cache in `trusted-substituters`.
- [x] 5.4 Unit table: trusted user writes; untrusted user with the substituter
      pre-approved writes; untrusted user with neither is refused without a
      write.

## 6. Privilege contract (`xi-binary-cache-privilege`)

- [x] 6.1 Thread `elevation` into the `Sources` arm at
      `crates/xi-nixos/src/nixos.rs:108`, which currently drops the value every
      sibling arm receives while the subcommand's `--help` advertises `-e`.
- [x] 6.2 Audit the same arm on the darwin, home and system heads. For the home
      head the correct scope is User, so the fix is confirming no system write
      is reachable rather than adding elevation.
- [ ] 6.3 A plan/apply split for the system-scope write, reusing
      `bootstrap.rs`'s `Action::describe()` / `apply()` / `Reversal` shape, so
      an unprivileged `prestage --scope system` prints the plan and the elevated
      command instead of raising `EACCES` from inside `write_atomic`.
- [x] 6.4 Assert the read-path rule in tests: `xi build` requests no elevation
      and writes no system path when pull config is absent.
- [ ] 6.5 BDD: unprivileged system prestage with `--elevation-strategy none`
      prints plan plus command, modifies nothing, surfaces no write error.
- [ ] 6.6 BDD: with an available strategy, the write goes through it.

## 7. Module half (`xi-binary-cache-conf-owner`)

- [x] 7.1 A `programs.xi.cache` option tree rendering
      `nix.settings.extra-substituters` and
      `nix.settings.extra-trusted-public-keys`.
- [x] 7.2 Place it on the system-manager-safe module head
      `flake.nixosModules.sources` from `xi-nixos-module-system-manager-clash`,
      not on `.default`, and assign into no option path system-manager does not
      declare.
- [x] 7.3 Wire the already-declared but unused `cachePrestage.enable` /
      `trustDeclaredKeys` options (`modules/shared/types/sources.nix:222`).
      Close or cross-link beads `xi-23ug` and `xi-wsb2`.
- [x] 7.4 Nix eval check: the lists render additively.
- [x] 7.5 Nix eval check: the head evaluates under system-manager's reduced
      surface.
- [x] 7.6 The same rendering on the **home-manager** head, beside
      `modules/home-manager/settings.nix`. Required, not optional: a
      standalone-home-manager user on a non-NixOS host has `/etc/nix` imperative
      but root-owned and `~/.config/nix` possibly module-managed, so this is
      their only non-root route.
- [x] 7.7 Nix eval check: the home-manager head renders the user-scope nix
      settings.
- [ ] 7.8 Remedy text is scope-aware. A user who cannot write `/etc/nix` must be
      pointed at the home-manager option, never at an `/etc/nix` edit as the
      only route.

## 8. Double declaration (`xi-binary-cache-conf-owner`)

- [x] 8.1 Detect overlap between module-declared and imperatively-prestaged
      substituters for the same scope. Follow `HomeActivationMode`
      (`crates/xi-core/src/sources/deployment.rs:286`): same four-way resolution
      over two independent signals, same shared warning text so `status` and the
      decision site cannot drift, same surfacing before the decision.
- [ ] 8.2 `status` names the substituter and both sources.
- [x] 8.3 `prestage` refuses to duplicate, with a remedy naming `unstage`,
      following `cache_posthook::AmendError::ExistingHook`'s precedent.
- [x] 8.4 BDD: overlap reported; duplicate prestage refused without a write.

## 9. Doctor and reporting (`xi-binary-cache-doctor`)

- [x] 9.1 `check_endpoint` (`crates/xi/src/cache/mod.rs:191`) and
      `check_pull_key` (`:256`) stop returning `Vec::new()` for a target with no
      `pull_url`; emit an observation stating pull is not configured.
- [x] 9.2 A new check: no signing key anywhere while effective `require-sigs` is
      true means pushed paths would be refused on pull. Remedy names §1.3's
      verb.
- [x] 9.3 The summary stops claiming every target looks healthy when any target
      cannot serve a pull.
- [x] 9.4 Report the empty resolved substituter list in
      `apply_cache_pull_config` (`crates/xi/src/interface.rs:571`), naming the
      resolved match candidate. Warn when targets exist, debug when none do.
      Closes bead `xi-n75c` and honours `cache_match.rs`'s documented contract
      that the caller warns.
- [x] 9.5 BDD: the exact reproduction from the proposal (push-only R2 target)
      produces a non-healthy doctor verdict naming both gaps.

## 10. Deferred

- [ ] 10.1 Per-target ownership detection for remote `xi deploy`. A deploy's
      target host owns its own `/etc/nix`, so detection would run over the wire.
      Out of scope here; file as its own change.
- [ ] 10.2 Take the sources lock on the new write paths. `xi-sources-race` (bead
      `xi-wtrq`) already records that cache-prestage does not take it; this
      change must not widen the gap but does not close it either.
