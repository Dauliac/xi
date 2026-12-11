# Change: xi-signed-sources

## Why

The operator asked to generalize commit-signature verification and to make the
trust root configurable. Measuring first turned a feature request into a bug
report: verification already exists, is already configurable, and is reachable
from exactly one place.

`verify_tip` is called from `crates/xi-sources-daemon/src/tick.rs:106` and
nowhere else. A search for `require_signed` outside the daemon finds only config
parsing. `crates/xi-core/src/sources/bootstrap.rs` contains no mention of
signing, signature or verify at all.

Two consequences, both bad, tracked as bead `xi-1h9c`.

**`require-signed = true` is inert in manual sync mode.** `xi system status` on
a host with no daemon reports "sync mode: manual (the gitops daemon is not
running; push or switch directly)". In that mode an operator who sets
`require-signed = true`, points `allowed-signers` at a real file, and passes
`check_consistency` gets no verification on any activation, and no warning that
the setting does nothing. A security control that reports as configured and does
nothing is worse than an absent one, because it is budgeted for.

**The first adopt is never verified, in any mode.** The daemon checks every
subsequent tip, but the initial clone, the one that establishes what the machine
trusts, is unchecked. That inverts the risk: xi validates every change after the
decision and not the decision itself. Exposure is maximal there, because the
documented entry point is a `curl | sh` binary from the network cloning an
arbitrary URL and activating as root.

Why any of this matters, for a reader who has not read `signing.rs`: activating
a NixOS or home-manager configuration runs arbitrary code as root through
activation scripts, systemd units and package closures. Whoever can move the
tracked branch runs code as root on every subscribed machine, unattended.
Verification is what moves the trust anchor from "can push to this remote" to
"holds a key the operator listed". While it is inert, push access is root
access.

## What Changes

Introduce capability `xi-signed-sources`.

- **Every path that activates from adopted sources consults verification**, not
  only the daemon tick. At minimum: manual deploy, and the adopt that creates
  the trust relationship.
- **The adopt path can verify**, which requires the trust root to be available
  before the clone it gates.
- **At bootstrap the trust root is passable by value.** A
  `--allowed-signers
  <path>` flag is useless in a `curl | sh`, because nothing
  is on disk yet. An SSH public key given literally as an argument is the only
  form available, so that form exists.
- **A flag may only strengthen.** Enabling verification from the command line is
  allowed; disabling a configured requirement from the command line is not,
  because a flag that turns a security gate off is a bypass anyone can append
  and will end up in a script.
- **A configured-but-unenforceable requirement warns.** Until every path
  verifies, `require-signed = true` with no enforcing path must say so rather
  than pass silently. This is the smallest piece and should land first.
- **Trust on first use is recorded, not assumed.** When an adopt happens with no
  trust root supplied, the signer's identity is recorded in the receipt so that
  later ticks can detect a change of signer, and so `xi doctor` can report that
  the machine is running on an unverified adopt.

### What this change does not do

It does not reimplement verification. The existing delegation to
`git verify-commit` is kept exactly, for the reason recorded in `signing.rs`:
for SSH signatures only `verify-commit`'s exit code enforces that the signer is
a principal in the configured allowed-signers file, and a check that validates
the cryptography alone accepts a commit signed by any key. The test
`a_signature_from_an_untrusted_key_is_refused_as_signature_invalid` exists
because that mistake is easy to make.

## Impact

- **Depends on `xi-git-one-seam`.** Verifying an adopt needs real git at adopt
  time, and needs `verify_tip` reachable from outside the daemon. That change
  moves it into the seam (its GS-009) without changing when it runs; this one
  changes when it runs.

- **Affected specs:** `xi-sources-gitops` (verification is no longer the
  daemon's alone), `xi-sources-bootstrap` (the adopt gains a trust root and a
  by-value form).

- **Affected code:** `crates/xi-sources-daemon/src/tick.rs` (keeps calling it),
  `crates/xi-core/src/sources/bootstrap.rs` (gains the check), the deploy path,
  `crates/xi-core/src/sources/config.rs` (the keys exist already:
  `require-signed`, `allowed-signers`, `gpg-public-keys`, with
  `check_consistency` enforcing at least one root), and the CLI argument
  surface, which has no signing flags today.

- **The hard part is not the plumbing, it is the default.** Turning verification
  on everywhere changes behaviour for every existing user whose repository is
  unsigned. The migration has to be a warning before it is an error, and the
  change should state which release makes it an error rather than leaving it to
  a later argument. Compare requirement BB-007 elsewhere in this repository,
  which already establishes the house pattern that a removed key warns and is
  ignored rather than hard-failing a stale configuration.

- **An unresolved question worth deciding explicitly:** should a fleet push
  verify on the receiving machine? `xi deploy <targets>` sends a configuration
  to remote hosts. If the receiver trusts the pusher's say-so, a compromised
  operator workstation bypasses every signature check on the fleet. If it
  verifies, the pusher must supply a signed tip the receiver's trust root
  accepts, which is stricter and probably correct, and is a larger change. This
  proposal does not resolve it; it names it so it is not discovered later.
