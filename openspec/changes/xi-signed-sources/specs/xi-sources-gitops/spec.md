# Capability: xi-sources-gitops

## MODIFIED Requirements

### Requirement: Signed-commit verification

When `require_signed = true` the daemon MUST verify the signature of the tip
commit against `allowed_signers` (SSH, namespace `git`) and/or
`gpg_public_keys` (GPG). At least one of the two files MUST be configured when
`require_signed = true`.

Only the tip must verify; intermediate commits are not inspected.

Verification is no longer the daemon's alone: it lives in the git seam
([[xi-git-one-seam]] GS-009) and the daemon is one caller among the activation
paths [[xi-signed-sources]] SS-001 enumerates. The daemon's verdicts are
unchanged by that move; what changed is who else can ask.

#### Scenario: Unsigned tip refused

- **GIVEN** `require_signed = true` and the remote tip has no signature
- **WHEN** the tick runs
- **THEN** `sources_head` does not advance
- **AND** `xi sources status` returns `Degraded, reason:
  signature-missing`

#### Scenario: SSH-signed tip accepted

- **GIVEN** `require_signed = true` with a valid `allowed_signers` file
  containing the author's key
- **WHEN** the tick runs with a tip signed `-S` by that key
- **THEN** `sources_head` advances

#### Scenario: The daemon is not the only caller

- **GIVEN** a caller that is not the gitops daemon
- **WHEN** it asks the seam to verify a tip against the configured roots
- **THEN** it receives the same verdict the daemon would
