# Proposal

## Why

When no region opens - a pipe, a CI log, a `TERM=dumb` terminal, or any terminal
the redraw gate refuses - `xi build` prints `nix`'s own text and nothing of
xi's. The structural view the design system exists to render is computed, is in
the session, and is thrown away.

`crates/xi-core/src/nixlog.rs:322-325` states it in the source:

> _Every other event is a fact about the run rather than a thing nix said. It is
> in the session; a surface that draws it is `xi-live`'s and is not wired yet._

Concretely, on the append path:

- `nixlog.rs:264-267` offers `graph_view::of(&session)` only when the target is
  `Target::Live`. `Target::Appending` is never offered a graph.
- `nixlog.rs:350-356` - the append target's entire behaviour is
  `sink.line(Stream::Err, text)`.
- `show` (`nixlog.rs:361-377`) forwards nix's message blocks and discards every
  structural event.

So what an operator sees is this, verbatim from nix:

```
these 9 derivations will be built:
  /nix/store/vpn2...-xi-deps-4.5.0-b506eac-dirty.drv
  ...
error: builder for '/nix/store/vpn2...' failed with exit code 101;
       last 31 log lines:
```

xi's design system contributes exactly the `>` and `!` severity markers on xi's
_own_ tracing lines (`crates/xi/src/logging.rs:76-95`). Every line about the
build itself is nix's.

`xi test` and `xi ci` do not have this problem, and the fix shape is already
written down for them. `crates/xi/src/live.rs:545-550`:

> _The view it composes is built by `xi_flake::pipeline_view`, the same function
> the append-only surface calls, so there is one board construction rather than
> a pinned copy and a printed copy that can drift._

That is the pattern. The build graph never got it.

## What Changes

- **`Target::Appending` is offered the graph too.** `graph_view::of` already
  runs behind `graph_changed`, so the projection is computed on both paths at
  the same cadence; only the delivery is gated. The gate moves from "is this
  live" to "render it the way this surface renders".
- **The append surface composes the same `DependencyGraph` view through the
  design system**, as `pipeline_view` does for the step board. One view, two
  compositions, no second construction that can drift.
- **A scrollback surface is not a region with the cursor removed.**
  `crates/xi-live/src/opening.rs:120-123` already draws this distinction - _"the
  append-only surface they get instead is not a degraded region - it is a
  different renderer"_ - and the composition must honour it. A region redraws
  one block per frame; scrollback cannot, because a frame per log line would be
  thousands of duplicated blocks. The append composition therefore renders
  **transitions and totals, not frames**: the resolved plan when it is known,
  one row per derivation as it finishes, and a closing tally. That is the
  information the region conveys by redrawing, carried by a surface that can
  only append.
- **A frame-interval equivalent for scrollback.** The region has an interval
  floor so it cannot paint faster than a human reads. The append surface needs
  the same idea expressed as a change threshold, or a long build emits a row for
  every state transition of every derivation.

## What must not change

**Nix's own message blocks stay byte-exact.** `show_message`
(`nixlog.rs:380-400`) passes them through unaltered and refuses to suppress an
error at all, and the module argues at length for why: a foreign line passes
through, an undecodable line passes through with its prefix restored, and "the
one failure mode a log cannot have" is silence. This change adds a structural
view beside nix's text. It does not reformat, re-wrap, re-colour or filter what
nix said, and it must not become a reason to.

The distinction is: xi renders _its own model of the build_, nix's words remain
nix's words.

## Non-Goals

- **Replacing `nix-output-monitor`.** `packages.xi`'s wrapper already puts `nom`
  on `PATH` (`nix/packages.nix:36-44`). This is about xi's own surface being
  coherent, not about out-building a dedicated tool.
- **Styling nix's error prose.** See above.
- **A machine-readable build surface.** `Envelope` and the JSON surfaces are a
  separate concern with their own requirement that they ignore the tier.
- **Changing the region.** The live composition is unchanged; this adds the
  second composition it has been missing.

## Impact

- `crates/xi-core/src/nixlog.rs` - `Target`, `drain_into`'s graph delivery,
  `show`'s handling of structural events.
- `crates/xi-nixlog/src/graph_view.rs` - unchanged if the view is already
  surface-agnostic; verify, since `listing` caps rows for a region's benefit.
- `crates/xi/src/live.rs` - the append composition, beside `Driver`.
- Every non-tty `xi build`: CI, pipes, and - until `xi-live-redraw-gate` lands -
  most interactive terminals too.
