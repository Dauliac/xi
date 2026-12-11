# Capability: xi-signed-sources

## ADDED Requirements

### Requirement: [SS-001] Every activation from adopted sources consults verification

When a scope requires signed sources, every path that activates from that
scope's adopted sources MUST verify the tip it is about to activate, not only
the gitops daemon's poll.

Verification is reachable from one place today, so in manual sync mode the
requirement is inert: an operator who configured it gets no check on any
activation. Activating a configuration runs arbitrary code as root, so the gate
has to sit at activation, not at one particular way of reaching it.

#### Scenario: A manual deploy verifies

- **GIVEN** a scope with signed sources required and no gitops daemon running
- **WHEN** the operator activates from adopted sources directly
- **THEN** the tip is verified before anything is built or activated
- **AND** an unverifiable tip refuses the activation (during SS-008's
  migration window, the configured requirement warns instead; the
  `--require-signed` flag refuses immediately, having no legacy behaviour to
  protect)

#### Scenario: The daemon's behaviour is unchanged

- **GIVEN** a scope with signed sources required and the daemon running
- **WHEN** it polls and the tip advances
- **THEN** it verifies as it does today, with the same verdicts

### Requirement: [SS-002] A requirement that cannot be enforced warns

A configuration requiring signed sources where no enforcing path exists MUST
report that, rather than reporting as configured.

This is the stopgap for SS-001 and the smallest part of this change. A control
that is budgeted for and absent is worse than one known to be missing.

#### Scenario: The operator is told the setting is not being honoured

- **GIVEN** a configuration requiring signed sources
- **AND** a code path that activates without verifying
- **WHEN** the operator inspects the scope's status
- **THEN** it reports that the requirement is not enforced on that path

### Requirement: [SS-003] The adopt that creates trust is itself verified

When a trust root is supplied, the adopt MUST verify the cloned tip before the
machine activates from it.

Today the daemon validates every change after the decision and not the decision
itself. The adopt is where the exposure is greatest: a binary fetched over the
network, cloning an arbitrary URL, activating as root.

#### Scenario: An adopt with a trust root refuses an unsigned repository

- **GIVEN** an adopt supplying a trust root
- **AND** a repository whose tip carries no acceptable signature
- **WHEN** the adopt runs
- **THEN** it refuses before activating
- **AND** it does not leave the machine partially adopted

#### Scenario: An adopt with a trust root accepts a signed repository

- **GIVEN** an adopt supplying a trust root
- **AND** a repository whose tip is signed by a listed principal
- **WHEN** the adopt runs
- **THEN** it proceeds

### Requirement: [SS-004] A trust root can be given by value, not only by path

The trust root MUST be expressible as a literal public key on the command line,
in addition to a path to a file.

The documented entry point is a piped shell command on a host where nothing is
on disk yet, so a path-only option cannot be used there. This is not a
convenience: without it the adopt in SS-003 is unreachable in the one flow that
needs it most.

#### Scenario: Bootstrap supplies a key inline

- **GIVEN** a bare host and a piped bootstrap invocation
- **WHEN** a public key is passed as an argument
- **THEN** it is used as the trust root for the adopt
- **AND** no file needs to pre-exist

#### Scenario: A malformed key is refused before the clone

- **GIVEN** an inline trust root that is not a well-formed public key
- **WHEN** the invocation runs
- **THEN** it fails before cloning anything
- **AND** the message names what was wrong with the value

### Requirement: [SS-005] A command-line flag may only strengthen verification

A flag MAY require verification where configuration did not. A flag MUST NOT
disable a requirement that configuration established.

A switch that turns a security gate off is a bypass anybody can append, and it
ends up in a script where nobody reviews it again. Relaxing a requirement is a
change to the configuration, which is reviewable and durable.

#### Scenario: A flag turns verification on

- **GIVEN** a scope that does not require signed sources
- **WHEN** an invocation passes the flag requiring them
- **THEN** verification is performed for that invocation

#### Scenario: No flag turns verification off

- **GIVEN** a scope whose configuration requires signed sources
- **WHEN** any combination of command-line arguments is passed
- **THEN** verification is still performed

### Requirement: [SS-006] An unverified adopt is recorded as unverified

An adopt performed with no trust root MUST record the signer's identity, and
the machine MUST be able to report that it is running from an unverified adopt.

Refusing to adopt without a trust root would make the common first-run flow
impossible. Proceeding silently makes an unverified machine indistinguishable
from a verified one. Recording the identity gives later checks something to
compare against and gives the operator something to find.

#### Scenario: The receipt records what signed the adopted tip

- **GIVEN** an adopt with no trust root supplied
- **WHEN** it completes
- **THEN** the receipt records the signer's identity, or that there was none

#### Scenario: A later change of signer is detectable

- **GIVEN** a machine adopted with a recorded signer
- **WHEN** a later tip is signed by a different identity
- **THEN** that difference can be reported

#### Scenario: Diagnostics surface an unverified adopt

- **GIVEN** a machine running from an adopt that was never verified
- **WHEN** diagnostics run
- **THEN** they report it as a finding with a remedy

### Requirement: [SS-007] Verification is not reimplemented

Verification MUST continue to delegate to git rather than reimplementing
signature checking.

For SSH signatures, only `verify-commit`'s exit code enforces that the signer is
a principal in the configured allowed-signers file. A check that validates the
signature cryptographically and stops accepts a commit signed by any key in the
world. The repository already carries a test for exactly that mistake.

#### Scenario: A signature from an unlisted key is refused

- **GIVEN** a tip signed by a key absent from the configured allowed signers
- **WHEN** it is verified by any path added by this change
- **THEN** it is refused as invalid rather than accepted as well-formed

#### Scenario: The trust root is exactly what was configured

- **GIVEN** an operator keyring containing keys the configuration does not list
- **WHEN** verification runs
- **THEN** only the configured roots are consulted

### Requirement: [SS-008] Turning this on warns before it refuses

Extending verification to paths that did not verify before MUST warn for at
least one release before it refuses, and the release that makes it an error MUST
be stated. That release is **5.0.0**
(`xi_core::sources::signing_gate::SIGNED_SOURCES_ERROR_RELEASE` carries the
same number). The adopt path is exempt from the window whenever a trust root
is supplied: there is no legacy adopt-with-root behaviour to protect, and the
adopt is where the exposure is maximal.

Every existing user with an unsigned repository is relying on the current
behaviour. A requirement that starts refusing without notice converts a working
machine into a stopped one at activation time, which is the worst moment.

#### Scenario: An unsigned repository keeps working, with a warning

- **GIVEN** a scope that did not previously verify on this path
- **AND** an unsigned repository
- **WHEN** activation runs during the warning period
- **THEN** it proceeds
- **AND** it warns, naming the setting and when it will become an error
