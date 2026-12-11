# Proposal

## Why

The build-or-remote-build-with-suggestions block exists six times across the
three platform switch crates. Measured at `ff6aa86` by a 15-agent audit (6
premise-driven finders, 9 adversarial verifiers; every claim below was
re-verified line-by-line by a verifier instructed to refute it):

- `crates/xi-nixos/src/nixos.rs:659-742` already extracted the helper privately
  as `execute_build`: remote-vs-local branch, `RemoteBuildConfig` assembly, and
  `print_suggestions_on_failure` on both branches (suggest blocks at 702-709 and
  729-737).
- `crates/xi-darwin/src/darwin.rs:133-198` inlines the identical ~66-line shape
  verbatim (suggest blocks at 165-172 and 188-195).
- `crates/xi-home/src/home.rs:142-203` inlines it a third time (suggest blocks
  at 174-179 and 195-200).
- The only structural deltas between copies: `FlakeOutput` variant, the failure
  message string, and `darwin.rs:138` / `home.rs:147` hardcoding
  `target_host: None`.

A second, smaller paste rides along: the cache-push trio (`is_push_configured` /
`push_to_cache` / `enforce_required`) appears at `darwin.rs:201-205`,
`home.rs:206-210`, `nixos.rs:267-270`, `nixos.rs:841-844`, plus two uncounted
sites in `crates/xi/src/system/mod.rs` and `crates/xi-flake/src/lib.rs`.

Cost of the duplication today: a fix to the build pipeline (a new passthrough
flag, a suggestion-wording change, a remote-build bug) must be applied three
times, and the `Sink` threading for user-facing build output has six entry
points instead of one. This is the single largest production-code duplication
the audit found; every other DRY lead was refuted with evidence (see
`design.md`, "What the audit rejected").

Non-conflict check: the unmerged `impl/xi-single-build-backend` branch (96
files, +12,790 lines) touches none of the files named here (three-dot diff
against `ff6aa86` is empty for all of them), so this change does not collide
with the pending merge tracked at bead `xi-89iw`.

## What changes

- `execute_build` moves from `crates/xi-nixos/src/nixos.rs` to `xi-remote` as a
  plain public function; the three inline copies are deleted.
- SSH-guard ownership stays at every call site (see `design.md` Decision 2; this
  is a correctness constraint, not a style choice).
- A new `xi_core::cache::push_if_configured(&cache, &out_path) -> Result<()>`
  replaces the four switch-crate copies of the cache-push trio (the two sites
  outside the switch crates may adopt it opportunistically).
- One accepted behaviour delta: nixos's remote-build branch gains a `wrap_err`
  context it currently lacks (`nixos.rs:696`), so one error string changes.

Expected net: about -100 lines (verifier-corrected estimate; the finder's -140
was optimistic about rustfmt wrapping of the ~9-parameter signature).

## Capabilities

- `specs/refactor-build-dedup/spec.md`: the switch verbs obtain their build
  through one shared pipeline, and cache push after a build is one decision.
