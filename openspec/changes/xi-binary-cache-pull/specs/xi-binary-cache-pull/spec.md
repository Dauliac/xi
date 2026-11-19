# Capability: xi-binary-cache-pull

## ADDED Requirements

### Requirement: Signing key generation

The capability MUST provide a verb that creates a target's Ed25519 signing
secret when absent, is a no-op when present, and sets mode `0600` before
returning. It MUST NOT generate a key as a side effect of any other verb.

#### Scenario: Key absent

- **GIVEN** `[cache.r2]` with no `signing_key` and no key file at the derived
  path
- **WHEN** the key verb runs
- **THEN** a secret key exists at the derived path with mode `0600`
- **AND** `config.toml` records that path as `signing_key`

#### Scenario: Key present is not regenerated

- **GIVEN** a key file already at the derived path
- **WHEN** the key verb runs again
- **THEN** the file's contents and mtime are unchanged

#### Scenario: Explicit path is not relocated

- **GIVEN** `signing_key = "/run/secrets/r2-cache"` pointing at an existing file
- **WHEN** the key verb runs
- **THEN** nothing is written and the configured path is reported as-is

#### Scenario: A push does not mint a key

- **GIVEN** `[cache.r2]` with no `signing_key` and no key file
- **WHEN** a push to that target runs
- **THEN** no key file is created
- **AND** the push reports that its paths are unsigned

### Requirement: Signing key location

The default key location MUST be derived from the target name under the xi
config directory, so the key verb takes no arguments in the common case. An
explicitly set `signing_key` MUST be honoured verbatim and MUST NOT be
relocated, so sops-nix and agenix mounts keep working.

#### Scenario: Derived default location

- **GIVEN** `[cache.r2]` with no `signing_key`
- **WHEN** the key location is resolved
- **THEN** it is derived from the target name under the xi config directory

#### Scenario: Explicit path wins

- **GIVEN** `signing_key = "/run/secrets/r2-cache"`
- **WHEN** the key location is resolved
- **THEN** it is that path verbatim

### Requirement: Config targets as a pull-config source

The capability MUST allow `[cache.<name>]` targets to supply the substituter and
trusted-public-key lists that `xi-sources-cache-prestage` writes, as an input
source alongside the existing flake-attribute reader.

A target contributes its `pull_url` and its resolved pull public key, resolved
by the existing precedence: explicit `pull_public_key`, else derived from
`signing_key`. A target with no `pull_url` contributes nothing and MUST be
reported, not skipped silently.

#### Scenario: Config-declared target is prestageable

- **GIVEN** `[cache.r2]` with `pull_url` and a resolvable public key
- **WHEN** prestage runs with the config source
- **THEN** the written settings contain that URL and that key

#### Scenario: Push-only target is named, not skipped

- **GIVEN** `[cache.r2]` with `bucket` and `credentials` but no `pull_url`
- **WHEN** prestage runs with the config source
- **THEN** no substituter is written for it
- **AND** the report names `r2` as configured for push with pull not configured

### Requirement: nix.conf ownership detection

The capability MUST determine whether a scope's `nix.conf` is declaratively
managed by testing whether the path is a symlink whose fully-resolved target
lies under the store directory, resolved relative to `XI_NIX_SYSROOT` when set.

The test MUST NOT probe for `/etc/NIXOS`, for a system-manager profile, or for
any other tool-specific marker. A regular file, a missing file, and a symlink
resolving outside the store all mean imperative.

Detection is read-only and MUST be callable from read paths.

#### Scenario: NixOS-shaped symlink is declarative

- **GIVEN** `nix.conf` is a symlink resolving to a path under the store
- **WHEN** ownership is detected
- **THEN** the answer is declarative

#### Scenario: Plain file is imperative

- **GIVEN** `nix.conf` is a regular file
- **WHEN** ownership is detected
- **THEN** the answer is imperative

#### Scenario: Missing file is imperative

- **GIVEN** no `nix.conf` exists at the scope's path
- **WHEN** ownership is detected
- **THEN** the answer is imperative

#### Scenario: Symlink outside the store is imperative

- **GIVEN** `nix.conf` is a symlink to another path in `/etc`
- **WHEN** ownership is detected
- **THEN** the answer is imperative

### Requirement: Declarative hosts are never written

When a scope's `nix.conf` is declaratively managed, the capability MUST NOT
write `nix.conf`, MUST NOT write `xi.conf` beside it, and MUST NOT record a
prestage receipt for that scope.

It MUST instead report a distinct non-error status naming the module option that
carries the same settings, so the operator can declare it and switch. Refusal
MUST NOT be reported as a failure.

#### Scenario: Prestage refuses a store-managed nix.conf

- **GIVEN** a system scope whose `nix.conf` is a store symlink
- **WHEN** prestage runs for that scope
- **THEN** neither `nix.conf` nor `xi.conf` is modified
- **AND** no receipt is written
- **AND** the status names the module option to set
- **AND** the exit status is success

#### Scenario: User scope with an unmanaged nix.conf still writes

- **GIVEN** a host whose `/etc/nix/nix.conf` is a store symlink
- **AND** a user scope whose `~/.config/nix/nix.conf` is a regular file or
  absent
- **WHEN** prestage runs for the user scope
- **THEN** the user-scope `xi.conf` is written normally

#### Scenario: home-manager-managed user nix.conf is also refused

- **GIVEN** a user scope whose `~/.config/nix/nix.conf` is a store symlink, as
  home-manager's own `nix.settings` produces via `xdg.configFile`
- **WHEN** prestage runs for the user scope
- **THEN** nothing is written
- **AND** the status names the home-manager option to set, not the NixOS one
- **AND** the exit status is success

### Requirement: Ownership applies to every file xi writes

The ownership test MUST be applied to each file xi is about to write, not only
to `nix.conf`, because a declarative module may own any of them. A write MUST
NOT be attempted against a store-managed path, and a raw filesystem error MUST
NOT be how the operator learns a file is managed.

Generating key material is never subject to this, because the key lives at a
path no module declares. Only recording its path in `config.toml` is.

#### Scenario: Key verb refuses to write a managed config.toml

- **GIVEN** `~/.config/xi/config.toml` is a store symlink
- **WHEN** the key verb runs and would record a derived `signing_key`
- **THEN** the key file is still generated
- **AND** `config.toml` is not written and no `EROFS` or `EACCES` error surfaces
- **AND** the output names the `programs.xi.settings.cache.<name>.signing_key`
  assignment to add

#### Scenario: Key verb writes an unmanaged config.toml

- **GIVEN** `~/.config/xi/config.toml` is a regular file or absent
- **WHEN** the key verb runs and would record a derived `signing_key`
- **THEN** `config.toml` records the path

### Requirement: Module-declared settings for home-manager hosts

The capability MUST provide the same substituter and trusted-public-key
rendering on the home-manager module head, so a user whose `~/.config/nix` is
declaratively managed, or who has no root at all, has a workable path.

#### Scenario: home-manager head renders the lists

- **GIVEN** a home-manager config declaring one cache URL and one key
- **WHEN** the configuration is evaluated
- **THEN** the user-scope nix settings contain that URL and that key

#### Scenario: No-root user is pointed at the home-manager option

- **GIVEN** an invoking user who cannot write `/etc/nix`
- **AND** a `~/.config/nix/nix.conf` that is store-managed
- **WHEN** the operator asks how to configure pull
- **THEN** the remedy names the home-manager option
- **AND** does not name a `/etc/nix` edit as the only route

### Requirement: Module-declared settings for declarative hosts

The capability MUST provide a module option tree that renders the same
substituter and trusted-public-key lists into `nix.settings.extra-substituters`
and `nix.settings.extra-trusted-public-keys`.

The option tree MUST live on a module head that evaluates under system-manager's
reduced option surface, and MUST NOT assign into any option path system-manager
does not declare. This head covers the system scope; the home-manager head
covers the user scope.

#### Scenario: Module renders the lists additively

- **GIVEN** a module config declaring one cache URL and one key
- **WHEN** the configuration is evaluated
- **THEN** `nix.settings.extra-substituters` contains that URL
- **AND** `nix.settings.extra-trusted-public-keys` contains that key

#### Scenario: Module head evaluates under system-manager

- **GIVEN** the cache module imported into a system-manager host configuration
- **WHEN** the configuration is evaluated
- **THEN** evaluation succeeds

### Requirement: Double-declaration conflict

When a substituter is both declared by the module and present in an imperative
`xi.conf` for the same scope, the capability MUST report the overlap naming the
substituter and both sources.

Prestage MUST refuse to add an imperative entry for a substituter the module
already declares, and the refusal MUST carry a remedy naming the unstage verb.

#### Scenario: Overlap is reported

- **GIVEN** a module declaring `https://cache.example`
- **AND** an imperative `xi.conf` listing the same URL
- **WHEN** status runs
- **THEN** the output names the URL and both sources

#### Scenario: Prestage refuses to duplicate

- **GIVEN** a module already declaring `https://cache.example`
- **WHEN** prestage would add the same URL imperatively
- **THEN** it refuses without writing
- **AND** the remedy names the unstage verb

### Requirement: Trust gate before writing pull config

Because `substituters` is a trusted Nix setting, the capability MUST determine
whether the invoking user may select substituters before writing any pull
config, and MUST NOT write config the daemon would ignore. A refusal MUST name
both remedies: adding the user to `trusted-users`, or having an administrator
list the cache in `trusted-substituters`.

#### Scenario: Trusted user writes user scope

- **GIVEN** an invoking user listed in `trusted-users`
- **WHEN** prestage runs for the user scope
- **THEN** the user-scope `xi.conf` is written

#### Scenario: Untrusted user is refused, not silently written

- **GIVEN** an invoking user absent from `trusted-users`
- **AND** the substituter absent from `trusted-substituters`
- **WHEN** prestage runs for the user scope
- **THEN** no file is written
- **AND** the report names both remedies

#### Scenario: Untrusted user with a pre-approved substituter

- **GIVEN** an invoking user absent from `trusted-users`
- **AND** the substituter present in `trusted-substituters`
- **WHEN** prestage runs for the user scope
- **THEN** the user-scope `xi.conf` is written

### Requirement: Read paths never elevate and never write

`xi build`, `xi cache doctor` and the cache status verb MUST NOT request
privilege elevation and MUST NOT write any file under a system scope.

A read path that detects missing or ineffective pull config MUST report it with
a remedy naming the privileged verb, and MUST NOT perform that verb.

#### Scenario: A build does not prompt for elevation

- **GIVEN** a host with no pull config prestaged
- **WHEN** `xi build` runs as an unprivileged user
- **THEN** no elevation is requested
- **AND** no system path is written

#### Scenario: Doctor names the verb instead of running it

- **GIVEN** a target whose pull config is not in effect
- **WHEN** the doctor runs
- **THEN** the finding carries a remedy naming the prestage verb
- **AND** no file is written

### Requirement: Privileged writes plan before they apply

A system-scope write requested by a user who cannot perform it MUST render the
planned effect and the exact elevated command to perform it, and MUST exit
without a partial write.

When an elevation strategy is available and the operator has not declined it,
the capability MUST apply the write through that strategy rather than failing
with a permission error raised from inside the file write.

#### Scenario: Unprivileged system prestage plans instead of failing

- **GIVEN** an unprivileged invoking user and an imperative system `nix.conf`
- **AND** an elevation strategy of `none`
- **WHEN** prestage runs for the system scope
- **THEN** the planned settings and the elevated command are printed
- **AND** no file is modified
- **AND** no permission error is surfaced from a write call

#### Scenario: Elevation strategy is honoured on the sources path

- **GIVEN** `--elevation-strategy` naming an available program
- **WHEN** prestage runs for the system scope as an unprivileged user
- **THEN** the write is performed through that program

### Requirement: Empty resolved pull config is reported

When the resolved substituter list for an invocation is empty, the capability
MUST say so once, naming the resolved match candidate. The report MUST be a
warning when at least one `[cache.*]` target is configured, and MAY be a debug
line when none is.

#### Scenario: Targets exist but none yields a substituter

- **GIVEN** one `[cache.*]` target with no `pull_url`
- **WHEN** a build resolves its pull config
- **THEN** a warning names the resolved match candidate and the empty result

#### Scenario: No targets configured is quiet

- **GIVEN** no `[cache.*]` targets
- **WHEN** a build resolves its pull config
- **THEN** no warning is emitted
