# Tasks: xi-append-surface-parity

Live state in beads under `change:xi-append-surface-parity`.

## 1. Specification (P1)

- [ ] 1.1 Land `specs/xi-append-surface-parity/spec.md`.
- [ ] 1.2 Cross-link `xi-output-live` (whose live requirements this mirrors) and
      `xi-output-scheme-axis` (the colour half of the same "the non-interactive
      surface is a first-class surface" argument).

## 2. Delivery (P1)

- [ ] 2.1 `drain_into` (`crates/xi-core/src/nixlog.rs:245-272`): offer the graph
      to both targets. The `graph_changed` gate and the projection cost argument
      in `Monitor::graph`'s doc apply unchanged to either surface.
- [ ] 2.2 Decide the seam. `Monitor` is documented as being about "lines and
      time, not frames", which already fits a scrollback surface; the
      alternative is a sibling trait. Prefer reusing `Monitor` if
      `finish(failed)` means the same thing on both - record the decision.
- [ ] 2.3 `show` (`nixlog.rs:361-377`): the comment at `:322-325` says a surface
      for non-message events "is not wired yet". Wire it or restate the comment;
      a comment describing an unimplemented plan is the kind this change exists
      to close.

## 3. Composition (P1)

- [ ] 3.1 Add the append composition beside `Driver` in `crates/xi/src/live.rs`,
      following `Steps`/`pipeline_view`'s precedent of one view function called
      by both surfaces.
- [ ] 3.2 Verify `graph_view::of` is surface-agnostic. `listing`
      (`crates/xi-nixlog/src/graph_view.rs:87-89`) caps rows because "a graph is
      the one block whose length the producer chooses" - a cap that exists for a
      fixed-height region may be wrong for scrollback. Decide whether the cap is
      a property of the view or of the composition, and move it if it is the
      latter.
- [ ] 3.3 Render through the design system's row vocabulary, not with ad-hoc
      formatting. The inventory guard already counts styling decisions taken at
      call sites; this composition must not add any.

## 4. Cadence (P1)

- [ ] 4.1 Define the change threshold that plays the role the region's frame
      interval plays. State it as a rule in one place, as the interval floor is,
      rather than as a condition at the emission site.
- [ ] 4.2 Pin the long-build scenario: rows proportional to derivations and
      their transitions, not to log lines. This is the scenario that fails if
      the append surface is implemented as "a region that forgot to move the
      cursor".

## 5. Passthrough (P0)

- [ ] 5.1 Golden test: a failing build's nix error block is byte-identical
      before and after this change.
- [ ] 5.2 Golden test: a foreign line and an undecodable line still pass
      through, the latter with its `PREFIX` restored.
- [ ] 5.3 Confirm `show_message`'s refusal to suppress at `Verbosity::Error` is
      untouched.

## 6. Verification (P1)

- [ ] 6.1 `xi build 2>&1 | cat` on a multi-derivation build: structural rows
      present, no escape sequence for cursor movement.
- [ ] 6.2 The same under `TERM=dumb` on a tty.
- [ ] 6.3 A failing build on both surfaces names the same failing derivation.
- [ ] 6.4 Compare live and append output for one recorded session and confirm
      they agree on derivations and outcomes, which is the "one view, two
      compositions" requirement made checkable.
