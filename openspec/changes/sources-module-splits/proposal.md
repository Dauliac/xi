# Proposal

## Why

Three files bundle five to ten responsibilities each, measured at `ff6aa86` by a
15-agent audit (finders plus adversarial verifiers; the numbers below are the
verifier-corrected ones):

- `crates/xi-core/src/sources/cache_prestage.rs`: 4268 lines (2828 logic), 16
  banner-comment sections, five internal traits with test fakes, reqwest
  confined to one section. 10 consumer files, all importing via
  `cache_prestage::Symbol` paths.
- `crates/xi-core/src/sources/bootstrap.rs`: 3289 lines (2199 logic), 12 banner
  sections. External surface is only 8 symbols from 3 non-test files.
- `crates/xi-remote/src/remote.rs`: 2554 lines (1793 logic). Its consumers
  already import along exactly four clusters (host parsing x5, ssh-control
  plumbing x6, build x6, activate x5), and its internal call graph is a clean
  DAG (host <- ssh <- {activate, build}).

The concrete pain is not size for its own sake: remote.rs spreads process-global
state (the SIGINT handler and control-socket statics) through build and activate
code, which is why edits to it are risky; the two xi-core files each hold many
distinct reasons-to-change behind one editing surface.

Why this needs a design decision and not just a diff: `sources/` is today
uniformly flat (19 single-file capabilities, zero subdirectories). Splitting one
file ad hoc would contradict that convention silently. This change states the
convention explicitly and applies it to the three files at once.

What this is NOT: no new abstractions anywhere. The five internal traits in
cache_prestage already exist with fakes; the splits are pure module extraction
with the public surface re-exported from the capability root, so zero consumer
files change. Honest cost, verifier-corrected: +50 to +80 lines (remote), ~+100
(cache_prestage), +120 to +200 (bootstrap) of import/ re-export ceremony, bought
against isolation of reasons-to-change and quarantined process-global state.

Non-conflict check: the unmerged `impl/xi-single-build-backend` branch touches
none of these three files (empty three-dot diff at `ff6aa86`).

## What changes

- A stated convention: a `sources/`-style capability file whose logic half
  outgrows roughly 2000 lines MAY become a file-plus-directory module
  (`cache_prestage.rs` + `cache_prestage/`, matching the existing `sources.rs` +
  `sources/` pattern; never `mod.rs`), split along its own banner sections, with
  the capability root re-exporting the public surface.
- `remote.rs` splits into host / ssh / activate / build modules; remote.rs stays
  the crate root (`Cargo.toml` sets `[lib] path = "src/remote.rs"`; there is no
  lib.rs) and shrinks to mod decls plus re-exports.
- `cache_prestage.rs` extracts six leaf modules; the orchestrator and its
  machine-level test modules stay in the root (~2150 lines remain there, stated
  honestly).
- `bootstrap.rs` splits along its banners as a readability refactor (the audit
  refuted the "workspace seam" justification: `Runner` is private to this
  capability).

## Capabilities

- `specs/sources-module-splits/spec.md`: the capability-module layout convention
  and its two invariants (zero consumer churn, tests at each file's bottom for
  the `sources::conflict` lint).
