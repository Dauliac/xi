# Tasks: xi-output-scheme-axis

Live state in beads under `change:xi-output-scheme-axis`.

## 1. Specification (P1)

- [ ] 1.1 Land `specs/xi-output-scheme-axis/spec.md`.
- [ ] 1.2 Cross-link `xi-output-design-system` (the three-axis cascade this
      extends) and `xi-append-surface-parity` (the other half of "the
      non-interactive surface is a first-class surface").

## 2. The type (P1)

- [ ] 2.1 Decide the shape: a new `Ground { Dark, Light, Unknown }` that
      _resolves to_ a `Scheme` plus a depth cap, versus a third `Scheme`
      variant. Prefer the former - `Intention::ink` is total over `Scheme` today
      (`intention.rs:222-252`) and a third variant would make it resolve a
      palette entry for a ground it cannot know. Record the decision and the
      reason, because the cheaper-looking option is the wrong one.
- [ ] 2.2 Add the axis to `Capabilities` (`capability.rs:224-240`) with its own
      `ground_of` rule, following the existing per-axis shape.
- [ ] 2.3 Give the unknown case a reason enum, as `ColourSuppressed` and
      `AppendOnly` have, so the diagnostic surface can say _why_ it is unknown
      (nothing declared, versus declared and unparsable).

## 3. Detection (P1)

- [ ] 3.1 Add `xi_theme` and `colorfgbg` to `Environment`
      (`capability.rs:124-159`), documented in the same presence-versus-truth
      style the `no_color` field establishes.
- [ ] 3.2 Fill them in `read` (`crates/xi/src/live.rs:79-95`), which is the one
      place that touches the process environment.
- [ ] 3.3 Parse `COLORFGBG` as `fg;bg` (and the three-field `fg;?;bg` variant
      some terminals emit): background in `0..=6` or `8` is dark, `7` or
      `9..=15` is light, anything else unknown.
- [ ] 3.4 Pin that a malformed value yields unknown rather than a default. This
      is the scenario that keeps a stale inherited variable from confidently
      mis-colouring a multiplexer session.

## 4. Depth cap (P1)

- [ ] 4.1 `design-system/component/src/sgr.rs`: emit the `ansi_16` field when
      the ground is unknown, the richer representation when it is known.
- [ ] 4.2 Confirm the existing tier-based degradation and the new ground-based
      cap compose rather than conflict - a Tier 1 terminal with a known dark
      ground and an unknown ground at Tier 3 must each resolve one answer. Write
      the matrix down; this is where a second rule would quietly contradict the
      first.
- [ ] 4.3 Audit `design-system/component`'s inventory tests, which assert the
      published atom corpus, for rows that now have a third representation.

## 5. Surface (P1)

- [ ] 5.1 `Surface::new` (`surface.rs:57-64`): take the ground from
      `capabilities` instead of hardcoding `Scheme::Dark`.
- [ ] 5.2 Keep `Surface::on` for tests and explicit override; it is the seam the
      scheme tests already use.
- [ ] 5.3 Confirm the four production construction sites (`live.rs:152,386,595`,
      `logging.rs:285`) need no edit once the ground travels inside
      `Capabilities`. If any does, the axis is in the wrong place.

## 6. Guard (P2)

- [ ] 6.1 Add an inventory-style guard asserting no non-test call site names a
      `Scheme`. The current state - a complete light palette reachable only from
      tests - is exactly what such a guard would have caught, and it went
      unnoticed through two design-system changes.
- [ ] 6.2 Derive the guard's notion of "non-test" from the manifest rather than
      from a path substring; a guard keyed on `/tests/` in the path is the kind
      this repository has already had to fix three times.

## 7. Verification (P1)

- [ ] 7.1 Unit scenarios for every spec row, over hand-built `Environment`
      values.
- [ ] 7.2 Visual check on a light terminal: `xi build`, `xi doctor` and a
      failing command are each legible.
- [ ] 7.3 Visual check in a light-themed CI log viewer, which is the case this
      change is mostly for.
- [ ] 7.4 Confirm contrast for the light scheme against its own ground with
      whatever the `xi-output-tokens` work used, so the shipped pairing is
      measured and not assumed.
