# Design

## Decision 1: `Ground` is a new type, not a third `Scheme` variant

**Chosen:** a new `Ground { Dark, Light, Unknown(GroundUnknown) }` in
`capability.rs`, which _resolves to_ a `Scheme` plus a `Depth` cap.

**Rejected:** adding `Scheme::Unknown`.

The cheaper-looking option is the wrong one, and the reason is total functions.
`Intention::ink` is total over `Scheme` today
(`design-system/semantic/src/intention.rs:211-262` matches `(Semantic, Scheme)`
with nine meanings times two schemes and no wildcard), which is the property
that makes the intention layer a resolution rather than a lookup with holes in
it. A third variant turns that match into one of three things, all bad:

1. nine new arms resolving a palette entry for a ground the type has just said
   it cannot know - inventing pigment for an unknown case, which the proposal
   lists as a non-goal;
2. a wildcard arm aliasing `Unknown` onto `Dark`, which is the guess this whole
   change exists to remove, hidden one layer lower than anybody looks;
3. `ink` returning `Option<Ink>`, which pushes a `None` every renderer must
   handle into the one call the layering rule guarantees always succeeds.

A separate type has none of these. `Scheme` keeps its two values and its total
resolution; `Ground` carries the third answer and is the only thing that has to
know what to do with it.

It also puts the axis where the other three are. `Tier`, `Colour` and `Redraw`
are declared in `capability.rs` with their reason enums beside them, computed by
one `*_of(env)` rule each from an `Environment` value. `Ground` is the fourth of
exactly that shape. `Scheme` stays what `scheme.rs` says it is: the argument to
a resolution, named by whoever knows the operator's ground - and `Ground` is now
the thing that knows.

## Decision 2: what `Ground::Unknown` resolves to

`Ground::resolution` returns `(Scheme, Depth)`. For `Unknown` it returns
`(Scheme::Light, Depth::Ansi16)`, and the `Scheme::Light` in that pair is not a
claim that the ground is light.

Under `Depth::Ansi16` the scheme no longer selects a colour _value_. Every
palette entry's `ansi_16` field is an index in 0-15, and an index is a name
whose value the reader's own theme supplies. What the scheme still selects is
which _family_ of names: the light half lands the five hues on 1, 5, 2, 6, 3,
which is the normal family, and the dark half lands them on 9, 13, 10, 6, 11,
which is the bright family. Both are five distinct indices, so both keep the
hues separable.

The normal family is chosen because the bright family has a known failure on a
light ground - bright yellow (11) and bright green (10) on white - and the
normal family has no matching failure on a dark ground, because the normal
family _is_ what a terminal's default palette is tuned to render against its own
background in either direction.

## Decision 3: a recession level is not indexed at all

This is the part the proposal did not have and the palette forced.

`ansi_16` is ground-correct for a hue, because the reader's theme defines what
`red` is. It is not ground-correct for a recession level, because recession
means _nearer the ground_ and indices 0 and 15 **are** the two grounds. Measured
in `design-system/primitive/src/palette.rs:284-301`:

| intention | light half | dark half         |
| --------- | ---------- | ----------------- |
| `ink-1`   | 0 (black)  | 15 (bright white) |
| `ink-2`   | 0 (black)  | 7 (white)         |
| `ink-3`   | 8          | 8                 |
| `ink-4`   | 8          | 8                 |

Body text is `ink-1`. Emitting the light half's index 0 under an unknown ground
makes it invisible on a dark terminal; emitting the dark half's 15 makes it
invisible on the light log viewer this change exists for. Neither half is
admissible, and the choice between them is not the question - the question is
whether an index is the right answer for a recession level at all, and it is
not.

So under `Depth::Ansi16` a recession level is emitted as the reader's own
**default foreground**: no SGR sequence, the text written plainly. That is the
one ink whose relationship to the ground the reader has already configured. The
four recession levels collapse to one, which is the Tier 0 compromise applied
one tier up and the same argument `palette.rs:72-78` already makes for `ink-3`
and `ink-4` collapsing onto bright black.

`Ink` therefore has to be able to answer _am I a hue_, which it could not. It
now carries the flag `Intention::is_hue` already computes, set where the ink is
resolved (`Intention::ink`), so no new classification exists and nothing can
disagree with the old one.

## Decision 4: the depth travels on the `Surface`, not read off `Capabilities`

`sgr::inked` takes a `Depth` parameter rather than asking
`capabilities.ground().depth()` for itself. The reason is `Surface::on`, which
task 5.2 keeps: a test that says `.on(Scheme::Light)` has declared a known
ground, and if the depth were read off the capabilities it was constructed with,
that surface would still be capped to 16 colours because the _capabilities_
still say unknown. The override has to win end to end or it is not an override.
So `Surface` holds the `Ground`, `Surface::new` takes it from the capabilities,
`Surface::on` replaces it with a known one, and the pen passes both halves of
the resolution down.

## Decision 5: an unreadable `XI_THEME` falls through rather than short-circuiting

`XI_THEME` wins over `COLORFGBG` when it says `light` or `dark`. When it says
anything else it is **not an instruction**, and detection falls through to
`COLORFGBG` as though it were unset. This is `XI_LIVE`'s convention verbatim
(`capability.rs:221-224`: "An unrecognised value is `None` rather than an error
... guessing which direction `XI_LIVE=yes` meant would be worse than falling
through to the rule that was going to decide anyway"), and the alternative -
short-circuiting to `Unknown` - would throw away a perfectly readable
`COLORFGBG` because a second variable was misspelt.

The reason enum still distinguishes the two unknowns, and
`GroundUnknown::
DeclarationUnparsable` is reported whenever **either** variable
was present and non-empty and nothing resolved, so `XI_THEME=purple` with no
`COLORFGBG` is reported as declared-and-unreadable rather than as
nothing-declared.
