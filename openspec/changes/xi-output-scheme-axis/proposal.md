# Proposal

## Why

Every surface xi renders is coloured for a dark ground, in every terminal, on
every stream, whether or not a human is watching. Not because the light palette
is missing - it is complete, contrast-measured and tested - but because nothing
ever selects it.

The whole mechanism is already built:

- `design-system/semantic/src/scheme.rs:29-39` defines `Scheme { Dark, Light }`.
- `design-system/semantic/src/intention.rs:222-252` resolves every semantic
  intention per scheme: `(Danger, Dark) -> RED_D`, `(Danger, Light) -> RED_L`,
  and so on for warning, success, accent and in-flight.
- `design-system/primitive/src/palette.rs` carries both halves of all five hues
  (`p-red-l`/`p-red-d`, `p-amber-l`/`p-amber-d`, `p-green-l`/`p-green-d`,
  `p-cyan-l`/`p-cyan-d`, `p-violet-l`/`p-violet-d`), each with contrast
  reasoning in the comments.
- `design-system/component/src/surface.rs:48` gives `Surface` a `scheme` field,
  `:75-78` gives it an `on(scheme)` builder, and `:348,372,402` resolve ink
  through it.

And then:

- `design-system/component/src/surface.rs:57-64` - `Surface::new` hardcodes
  `scheme: Scheme::Dark`.
- Every production construction is `Surface::new(...)` with no `.on(...)`:
  `crates/xi/src/live.rs:323`, `:557`, `:766`, `crates/xi/src/logging.rs:285`.
  (Re-measured. The proposal was written against `:152`, `:386`, `:595`; bead
  xi-9o4y's `capability_report` landed above them and moved all three. Four
  sites, same four functions, still no `.on(...)` between them.)
- Measured: every `Scheme::` reference outside `intention.rs` is in a test file.
  No production code path has ever selected a scheme.

So the light half of the design system is specification, not behaviour. An
operator on a light terminal gets ink chosen to be legible against `p-grey-900`
(`#0F1A18`).

## The question this change answers

> Should only animated components support both flavours?

No, and the cascade's own reasoning is why. `capability.rs`'s module header sets
the rule: _"independent axes may share an input, they may not share an answer."_
Redraw and colour are already separated on exactly this grounds, and the
argument given for separating them applies verbatim here:

- **Redraw** answers _is there a cursor to move_.
- **Ground** answers _what colour is the surface the ink lands on_.

Those have nothing to do with each other. A static line printed to a
light-background terminal is exactly as unreadable as an animated one would be,
and the append-only surface is where the problem is **worse**, not better.
`capability.rs:364-376` makes that concrete and asserts it as a test:

> _CI. `isatty(stderr)` is false, `NO_COLOR` is unset. The output must be
> append-only, because there is no cursor to move, and coloured, because the log
> viewer renders SGR._

So the surface xi deliberately colours without any terminal on the other end is
precisely the surface whose ground it knows least about. A GitHub Actions log
read in light mode receives `#3DDC97` on white today. The non-interactive case
needs the ground axis more than the interactive one, because an interactive
terminal at least has an operator who configured it.

## What Changes

- **A fourth independent axis on `Capabilities`: `Ground`.** Three values, not
  two: `Dark`, `Light`, `Unknown`. It is computed by its own rule from its own
  inputs and gates neither of the other three, exactly as `tier`, `colour` and
  `redraw` do today.
- **`Unknown` is not a synonym for `Dark`.** It constrains colour _depth_
  instead of picking a scheme: an unknown ground may emit only the `ansi_16`
  representation each `Primitive` already carries
  (`design-system/primitive/src/palette.rs:72-79`). ANSI indices 0-15 are
  resolved by the terminal or the log viewer against its own theme, so they are
  ground-correct by construction rather than by guess. A known ground may emit
  the 24-bit or 256-colour value from the matching scheme.

  This is the part worth stating plainly: the right answer to "I don't know the
  background" is not "assume the common one", it is "emit the colours whose
  meaning the reader's own configuration defines".
- **`Surface::new` stops deciding.** It takes the ground from the `Capabilities`
  it is already handed, so the default stops being a silent `Scheme::Dark` at
  the bottom of the stack. `Surface::on` stays, for tests and for an explicit
  override.
- **Detection, with no probing**, in precedence order:
  1. `XI_THEME=light|dark` - explicit, wins over everything.
  2. `COLORFGBG` - `fg;bg`, where a background index in `0..=6` or `8` is dark
     and `7` or `9..=15` is light. Set by rxvt, urxvt and konsole.
  3. Anything else is `Unknown`.

  Notably **not** OSC 11. `capability.rs:193-195` refuses probes because "a
  query may never be answered and a renderer that blocks on startup is worse
  than one that is plain", and that holds for background queries as much as for
  feature queries.
- **A stale or unparsable `COLORFGBG` resolves to `Unknown`, not to a guess.**
  The variable is inherited into multiplexers and survives theme changes, so a
  value that cannot be trusted must degrade to the honest answer rather than the
  confident one.

## What this does not cost

The lossiness of `ansi_16` is already accepted and already documented:
`palette.rs:72-78` records that `ink-3` and `ink-4` both land on bright black,
collapsing two recession levels, and argues it is survivable "precisely because
severity never rides on hue alone - the glyph and the severity word carry it".
That is the same argument Tier 0 rests on, and the same argument
`scheme.rs:34-38` uses to ship `Light` despite red, amber and green not being
mutually separable under deuteranopia on a light ground. Nothing new is being
compromised; an existing compromise is being reused where it is the correct one.

## Non-Goals

- **Probing the background with OSC 11.** See above.
- **Reacting to a theme change mid-run.** The ground is read once at the
  composition root, like the other three axes. A build that started on a dark
  ground finishes on one.
- **A per-component flavour override.** The ground belongs to the surface, and a
  component that could pick its own would be the per-call-site styling decision
  the design system exists to abolish.
- **New palette entries.** Both halves already exist. This change adds a
  producer, not pigment.

## Impact

- `design-system/semantic/src/capability.rs` - the fourth axis and its rule.
- `design-system/semantic/src/scheme.rs` - `Scheme` gains, or is wrapped by, the
  `Unknown` case; decide whether `Ground` is a new type or `Scheme` extended. A
  third variant on `Scheme` would make `Intention::ink` total over a value it
  cannot resolve, so a separate `Ground` that _resolves to_ a `Scheme` plus a
  depth cap is the likelier shape.
- `design-system/component/src/surface.rs` - `new` reads the ground; the SGR
  writer respects the depth cap.
- `design-system/component/src/sgr.rs` - emitting `ansi_16` where today it emits
  24-bit.
- `crates/xi/src/live.rs`, `crates/xi/src/logging.rs` - the four construction
  sites, which need no change if the ground travels inside `Capabilities`.
- Affects every surface in the workspace, interactive and not.

## Related changes

Two, and each carries half of what makes this one coherent rather than
decorative.

- `openspec/changes/xi-output-design-system` is the three-axis cascade this
  extends. Its `capability.rs` module header states the rule the fourth axis
  obeys - _"independent axes may share an input, they may not share an
  answer"_ - and `Tier`, `Colour` and `Redraw` are the three shapes `Ground` is
  copied from: one answer, a reason enum for the degraded case, one `*_of(env)`
  rule, no process state. Read `specs/xi-output-design-system/` before this one;
  the ground is unintelligible without the cascade it joins.
- `openspec/changes/xi-append-surface-parity` is the other half of _"the
  non-interactive surface is a first-class surface"_. That change gives the
  append-only surface the components the live region already had; this one gives
  it ink its reader can see. The two meet at `capability.rs:364-376`, the
  asserted scenario in which output is append-only **and** coloured, which is
  the one case where xi deliberately colours with no terminal on the other end
  and therefore the one whose ground it knows least about.

Neither is archived, so neither has merged into `openspec/specs/` yet. See the
spec delta note below for which account of a `Surface` wins when one of them
does.

## Spec delta note

The surface requirement supersedes `xi-output-architecture`'s account of how a
`Surface` resolves ink, which is not archived yet. It is stated as ADDED because
that target spec does not exist under `openspec/specs/`; whichever change
archives first, the other must be reconciled against it.
