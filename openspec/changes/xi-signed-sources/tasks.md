# Tasks: xi-signed-sources

Depends on `xi-git-one-seam`, whose GS-009 moves `verify_tip` out of the daemon
so anything else can call it. Section 1 here is deliberately independent of that
dependency, so the worst of the bug stops being silent immediately.

## 1. Stop lying first (P0, no dependency)

The smallest useful piece. Land it before the rest.

- [x] 1.1 Detect the inert case: a scope requiring signed sources where the
      activating path does not verify. SS-002.
- [x] 1.2 Report it in the scope's status output, next to the sync mode that
      causes it. `xi system status` already prints "sync mode: manual (the
      gitops daemon is not running...)", which is exactly where an operator
      looking for this will be.
- [x] 1.3 Report it as a `xi doctor` finding with a remedy, since that is where
      this repository puts actionable diagnostics.
- [x] 1.4 BDD: a configuration requiring signed sources with no daemon reports
      unenforced rather than reporting as configured.

## 2. Verify on every activation path (P1, needs GS-009)

- [x] 2.1 Call verification from the manual deploy path. SS-001.
- [x] 2.2 Audit for any other path that activates from adopted sources and add
      it. The census to beat: `verify_tip` has one caller today
      (`xi-sources-daemon/src/tick.rs:106`).
- [x] 2.3 Verification must run before anything is built, not merely before
      activation. A build from an untrusted tree is already code execution
      through a derivation's builder.
- [x] 2.4 BDD: manual activation of an unverifiable tip refuses; the daemon's
      verdicts are unchanged.

## 3. Verify the adopt (P1, needs GS-005 and GS-009)

- [x] 3.1 Accept a trust root on the adopt path and verify the cloned tip
      before activation. SS-003.
- [x] 3.2 Refusal must not leave a partially adopted machine. The receipt and
      reversal machinery already exist for this; use them rather than adding a
      cleanup path.
- [x] 3.3 BDD: adopt with a trust root refuses an unsigned repository and
      accepts a signed one.

## 4. Trust root by value (P1)

- [x] 4.1 Accept a literal public key as an argument, not only a path. SS-004.
      Without this the adopt check is unreachable from the piped bootstrap,
      which is the flow that needs it most.
- [x] 4.2 Validate the value before cloning anything, and name what was wrong.
- [x] 4.3 Materialise it into an allowed-signers file in a location the
      verification path can read, with the same scratch-root discipline the GPG
      path already uses: the trust root must be exactly the supplied key and
      never the operator's keyring.
- [x] 4.4 Do not log the key's content at a level that reaches the daemon's
      diagnostics. It is public, so this is tidiness rather than secrecy, but
      this repository has a redaction lint and a public key in a log line is a
      false positive waiting to be argued about.
- [x] 4.5 BDD: inline key accepted; malformed key refused before the clone.

## 5. Flag direction (P1)

- [x] 5.1 A flag that requires verification where configuration did not.
      SS-005.
- [x] 5.2 No flag that disables a configured requirement, and a test proving no
      argument combination does. The test is the requirement: this is the kind
      of rule that erodes one convenience flag at a time.
- [x] 5.3 Document the asymmetry where the flags are documented, because it
      will read as an omission otherwise.

## 6. Record an unverified adopt (P2)

- [x] 6.1 Record the adopted tip's signer identity, or its absence, in the
      receipt. SS-006.
- [x] 6.2 Detect a later change of signer against that record.
- [x] 6.3 A `xi doctor` finding for a machine running from an unverified adopt,
      with a remedy.
- [x] 6.4 Decide and write down whether a changed signer is a warning or a
      refusal. It is a judgement call about key rotation and should not be
      discovered by whoever implements 6.2.

## 7. Migration (P1, gates the default change)

- [x] 7.1 Warn for at least one release on paths that did not verify before,
      naming the setting and the release that makes it an error. SS-008.
- [x] 7.2 State that release in the spec rather than leaving it to a later
      argument.
- [x] 7.3 Follow the house pattern already established for a removed
      configuration key: warn and proceed rather than hard-fail a stale
      configuration before any work begins.
- [x] 7.4 BDD: an unsigned repository keeps working during the warning period
      and the warning names the deadline.

## 8. The open question (P2, decide before 2.1 ships)

- [ ] 8.1 Decide whether a fleet push verifies on the receiving machine. If the
      receiver trusts the pusher, a compromised operator workstation bypasses
      every signature check on the fleet; if it verifies, the pusher must
      supply a tip the receiver's trust root accepts. Record the decision and
      its reason as `decision-fleet-push-trust.md`, whichever way it goes.

## 9. Verification (P1)

- [x] 9.1 The matrix that matters: for each of daemon tick, manual deploy and
      adopt, cross signed-by-listed-key, signed-by-unlisted-key, and unsigned.
      Nine cases, and the current code passes three of them.
- [x] 9.2 Confirm the trust root is exactly the configured one, by verifying
      against an operator keyring that trusts a key the configuration does not
      list. SS-007.
- [x] 9.3 Confirm the existing daemon verdicts are byte-identical after the
      change, so this is additive rather than a rewrite of what worked.
