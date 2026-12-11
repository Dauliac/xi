# Capability: xi-binary-cache

## MODIFIED Requirements

### Requirement: Pull configuration is applied as flags and MAY be prestaged to a file

A target's `pull_url` and resolved public key MUST be applied as
`--option extra-substituters` / `--option extra-trusted-public-keys` on every
`nix` subprocess xi itself spawns. The `extra-` prefix is load-bearing: Nix
appends to those lists rather than replacing them, which is what makes the
"additive" scenario below true. The prior text named `--option substituters` /
`--option trusted-public-keys`, which the implementation never used
(`crates/xi-core/src/args.rs:634`, `crates/xi-flake/src/args.rs:139`, with the
rationale at `crates/xi-core/src/args.rs:725`); this corrects the spec to the
shipped and correct behaviour.

The prior text also stated that this requirement MUST NOT write or amend
`nix.conf`. That prohibition is **lifted**, and deliberately so rather than by
drift. Flags reach only the subprocesses xi spawns, which means a plain
`nix build`, any other user on the box, the daemon's own substitution during a
switch, and every non-xi tool all run without the operator's cache. The
reproduction in `xi-binary-cache-pull`'s proposal is that failure mode. Writing
a file is therefore permitted, but only through the separate, explicit,
reversible verbs specified by `xi-binary-cache-pull`, and never as a side effect
of a build.

Flag application remains the behaviour of every read path. No read path may
write `nix.conf` or request privilege elevation.

#### Scenario: Pull flags are additive

- **GIVEN** a `nix build` invocation xi is about to spawn, and a resolved
  `[cache.<name>]` with `pull_url` set
- **WHEN** xi builds the subprocess command
- **THEN** the cache's `pull_url` is appended to whatever substituters the
  flake/system already declare, never replacing them

#### Scenario: Auto-derived public key from a signing key

- **GIVEN** a target with `signing_key` set and no `pull_public_key`
- **WHEN** the target's effective trusted key is resolved
- **THEN** it equals the output of
  `nix key convert-secret-to-public < signing_key`, computed once and cached
  next to the key file until the key file's mtime changes

#### Scenario: Explicit public key overrides auto-derivation

- **GIVEN** a target with both `signing_key` and an explicit `pull_public_key`
  set
- **WHEN** the target's effective trusted key is resolved
- **THEN** the explicit `pull_public_key` is used, and
  `nix key convert-secret-to-public` is not invoked

#### Scenario: A build still writes no nix.conf

- **GIVEN** a resolved target with `pull_url` set
- **WHEN** `xi build` runs
- **THEN** the pull config is applied as flags only
- **AND** neither `nix.conf` nor `xi.conf` is created or amended at any scope

#### Scenario: An empty resolved list is reported

- **GIVEN** at least one `[cache.*]` target configured, none yielding a
  `pull_url`
- **WHEN** xi resolves pull config for a build
- **THEN** a warning names the resolved match candidate and the empty result,
  rather than the build proceeding silently with default substituters

### Requirement: `xi cache doctor` diagnoses targets before a real push or pull

A new `xi cache doctor` subcommand MUST check, per configured target: credential
files are mounted and readable, the endpoint is reachable, the signing key is
readable and yields a public key, and that public key is present among the
`trusted-public-keys` xi would actually apply for a pull from that target. Any
failing check MUST exit non-zero and name the specific problem.

Checks that cannot run because a field is absent MUST NOT be silently omitted
from the report. Specifically: a target with no `pull_url` MUST produce an
observation stating that pull is not configured, and a target for which no
signing key can be resolved MUST produce an observation stating that its pushed
paths would be refused on pull while the effective `require-sigs` is true.

The summary MUST NOT claim that every configured target looks healthy when any
target cannot serve a pull. The prior behaviour returned `Vec::new()` from
`check_endpoint` and `check_pull_key` whenever `pull_url` was absent
(`crates/xi/src/cache/mod.rs:191`, `:256`), which made a push-only target
indistinguishable from a fully working one.

#### Scenario: Missing credential file is named specifically

- **GIVEN** a target whose `secret-access-key-file` does not exist
- **WHEN** `xi cache doctor` runs
- **THEN** it exits non-zero and its output names that target and that specific
  missing file, not a generic "misconfigured" message

#### Scenario: Push-only target is not called healthy

- **GIVEN** a target with `provider`, `bucket` and `credentials`, and no
  `pull_url`
- **WHEN** `xi cache doctor` runs
- **THEN** an observation states that pull is not configured for that target
- **AND** the summary does not claim every configured target looks healthy

#### Scenario: Unsigned pushes under require-sigs are flagged

- **GIVEN** a target with no `signing_key` and no `pull_public_key`
- **AND** an effective `secret-key-files` that is empty
- **AND** an effective `require-sigs` of true
- **WHEN** `xi cache doctor` runs
- **THEN** an observation states that pushed paths would be refused on pull
- **AND** its remedy names the signing-key verb
