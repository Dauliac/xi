# Tasks: xi-live-redraw-gate

Live state in beads under `change:xi-live-redraw-gate`.

## 1. Specification (P1)

- [x] 1.1 Land `specs/xi-live-redraw-gate/spec.md`.
- [x] 1.2 Cross-link `xi-output-design-system`, whose cascade requirement this
      modifies, and `xi-ui-design-system-layers`.

## 2. The gate (P1)

- [x] 2.1 `redraw_of` (`design-system/semantic/src/capability.rs:348-356`):
      replace the `tier < Synchronised` arm with `tier == Tier::Bytes`, so the
      refusal is "cannot address a cursor" rather than "cannot synchronise".
- [x] 2.2 Add an `AppendOnly` reason variant for the dumb-terminal case if the
      existing `TerminalCannotSynchronise` no longer describes any reachable
      state, and remove the variant that becomes dead. A reason enum that can
      report a state the cascade never produces is worse than no reason.
- [x] 2.3 Update `capability.rs`'s module header: the three-axis argument is
      unchanged, but the worked example for the redraw axis currently cites the
      rule being replaced.

## 3. Marker emission (P1)

- [x] 3.1 `Region::commit` (`crates/xi-live/src/region.rs`): emit the
      synchronised-update markers only when the tier advertises them. The region
      does not currently hold a `Capabilities`; thread it through
      `Unopened::new`, which already receives one and discards it after the
      gate.
- [x] 3.2 `crates/xi-live/tests/bdd_commit_protocol.rs:422`: the assertion pins
      "a region implies tier >= Synchronised". Restate it as "markers present
      iff tier >= Synchronised", over the same environment space.
- [x] 3.3 `crates/xi-live/src/opening.rs:122-138`: the doc comment argues the
      markers are unconditional _because_ a region cannot exist below Tier 2.
      That argument is being retired; replace it rather than leaving a comment
      that justifies code it no longer describes.

## 4. The override (P2)

- [x] 4.1 Add `XI_LIVE` to `Environment` and to `read`
      (`crates/xi/src/live.rs:79-95`), following the presence-not-truth
      convention the `NO_COLOR` field documents, except that `XI_LIVE` is
      tri-state and therefore reads its value.
- [x] 4.2 Apply it in the cascade, not at the call site, so one rule decides and
      `Driver::open` stays the single gate.
- [x] 4.3 `XI_LIVE=1` must not override `!stderr_is_tty`. Pin it with a
      scenario; it is the one case where an override would corrupt a log.

## 5. Diagnostics (P2)

- [x] 5.1 Surface the resolved axes with their reason variants. Decide between a
      `xi doctor` check and a dedicated flag; `xi doctor` already has the
      reporting vocabulary and would cost no new surface.
- [x] 5.2 Include the inputs as well as the outputs (`TERM`, `TERM_PROGRAM`,
      `isatty`), since the common question is which input produced the answer.

## 6. Verification (P1)

- [x] 6.1 Unit scenarios for every row of the spec, over hand-built
      `Environment` values, which is what the `Capabilities::detect`-takes-an-
      `Environment` seam exists for.
- [x] 6.2 Manual check on a plain `xterm-256color` tty: `xi build` shows the
      animated tree, and the failure frame freezes rather than erasing.
- [x] 6.3 Manual check under `tmux`, which is the case most operators are in and
      which the allowlist can never satisfy, since `TERM` there names the
      multiplexer and not the host terminal.
- [x] 6.4 Confirm a piped `xi build` is byte-for-byte unchanged against the
      current binary. This change must be invisible to CI.

Note on 6.4: there is no pre-change binary to capture a baseline from. HEAD's
`crates/xi/src/interface.rs:886` already calls `live::capability_report`, which
only this change defines, so the commit before this one does not build. The
claim is pinned instead as an exhaustive refusal -
`nothing_this_crate_writes_can_reach_a_pipe` in
`crates/xi-live/tests/bdd_commit_protocol.rs`, over every `TERM` x `NO_COLOR` x
`CLICOLOR_FORCE` x `XI_LIVE` with `stderr_is_tty` false - and confirmed against
the real binary: `XI_LIVE=1 xi doctor --capabilities` piped emits SGR and not
one cursor-movement byte.
