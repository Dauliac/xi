---
status: accepted
---

# Nix state is three crates, not one

xi learns things from Nix and needs to stop re-learning them. We are
splitting that into three modules rather than one: `nix-command` (existing)
builds invocations, `nix-facts` (new) holds the typed representation of what
Nix said and decodes it, and the fact store (new) owns lifetime and
invalidation. The reason is not tidiness: **decode and invalidation are
different risks with different test shapes, and folding them together makes
the dangerous one untestable.**

## Considered options

**One crate for all Nix state.** Simplest to describe and the first thing
proposed. Rejected on the test surface: a staleness rule can only be tested
by constructing state that *should* be stale, and if decode lives in the
same module, that test has to go through decode - so it needs real Nix
output fixtures, a real flake and a way to dirty it. In practice that test
does not get written, and invalidation is the half that can silently serve a
wrong answer.

**Two crates: invocation, and everything else.** Better, and nearly right.
Rejected for the same reason one crate was, just less severely: the
invalidation tests still have to reach through decode to set up a fact.

**Three crates.** Decode is tested with captured Nix output and no store.
Invalidation is tested with facts constructed as literals and no Nix at all.
Each dangerous thing gets a test that cannot be blocked by the other.

## Why this is believable here

Both halves already have a working precedent in this workspace, which is
what moved this from argument to evidence:

- `crates/nix-command` carries 25 tests and needs no Nix store, because it
  only *builds* commands. Its entire dependency list is `subprocess` and
  `thiserror`; it names zero xi crates. That is the independence and the
  dependency inversion we want, demonstrated one layer down.
- `crates/xi-develop/src/status.rs` already splits `observe()` (impure) from
  `rows()` and `flake_report()` (pure over `FlakeFacts`), and its tests build
  `FlakeFacts` as a literal at `tests/bdd_status_view.rs:32,50`. The shape
  works; it is just local to one crate instead of owned by one module.

## Consequences

`nix-command` and `nix-facts` stay xi-agnostic and publishable, so neither
may name an xi crate - the inversion is a property of the manifests, not a
convention. The fact store is xi-specific, because it knows xi's state
directory and the develop daemon; it may name xi crates but must not name a
consumer, which is the same shape as the existing `renderer-names-consumer`
rule and is intended to become a gate class.

The cost is three manifests and three test suites where one would do, and a
reader has to learn which of three places a given concern lives in. That is
accepted. The thing being bought is that the invalidation key - the only
part of this design that can turn a latency complaint into a wrong build -
is testable without a Nix store.

The invalidation key itself is NOT decided by this ADR. It is the open
question of `openspec/changes/xi-nix-fact-repository`, and a wrong answer
there is worse than having no fact store at all.
