# Capability: refactor-build-dedup

## ADDED Requirements

### Requirement: The switch verbs build through one shared pipeline

Every platform switch verb (nixos, darwin, home) MUST obtain its toplevel build
by calling the shared `execute_build` in xi-remote, and MUST NOT inline the
remote-vs-local build branch, the `RemoteBuildConfig` assembly, or the
suggestions-on-failure block at the call site.

#### Scenario: A local switch builds through the helper

- **GIVEN** `xi home switch` with no build host configured
- **WHEN** the verb builds the toplevel
- **THEN** the build argv and the failure-suggestion behaviour come from
  `execute_build`
- **AND** no build branch is written in `home.rs`

#### Scenario: A remote nixos switch keeps its ControlMaster across the build

- **GIVEN** `xi nixos switch` with a build host and remote activation
- **WHEN** `execute_build` returns
- **THEN** the SSH ControlMaster opened before the build is still alive for the
  activation steps
- **AND** `execute_build` itself has neither created nor dropped an
  `SshControlGuard`

#### Scenario: A failed build suggests once, identically, on every platform

- **GIVEN** a build failure on any of the three switch verbs
- **WHEN** the failure is reported
- **THEN** `print_suggestions_on_failure` runs exactly once, from the shared
  helper, with the verb's own `FlakeOutput` and message

### Requirement: Cache push after a build is one decision

A verb that pushes a built out-path to the configured cache MUST do so through
`xi_core::cache::push_if_configured`, which owns the
configured/push/enforce-required sequence.

#### Scenario: A switch with a configured cache pushes through the helper

- **GIVEN** a switch verb completing a build with a cache configured
- **WHEN** the out-path is pushed
- **THEN** the push and its required-enforcement come from `push_if_configured`
- **AND** no verb re-implements the trio inline
