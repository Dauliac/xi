# Tasks

Section 1 is a prerequisite for 2 and 3. **Sections 2 and 3 are independent of
each other** and can run in parallel: section 2 touches the `build` and `check`
verbs, section 3 moves the devour-flake helpers out. Section 4 depends on both.

Every task names what it must not break. Read `design.md`'s "Gates the
implementation must not trip" before starting any of them.

Each checkbox is a one-line imperative title; the detail sits in the sub-bullets
under it, so a bead's title is readable on its own.

## 1. Wire the planner

- [ ] 1.1 Declare xi-build-plan in the workspace dependency table
  - Root `Cargo.toml`, `[workspace.dependencies]`, alphabetical position.
  - `version = "0.1.0"`, not `version.workspace`: the crate is published on its
    own, per the comment in `crates/xi-build-plan/Cargo.toml`.
- [ ] 1.2 Declare xi-build-plan in xi-flake's manifest
  - `xi-build-plan.workspace = true` in `crates/xi-flake/Cargo.toml`.
  - `xi-flake` already holds the verb arguments every `Plan` is built from.
- [ ] 1.3 Confirm the planner's own manifest guard still passes
  - `crates/xi-build-plan/tests/bdd_manifest_discipline.rs` reads the planner's
    manifest. Adding a dependent must not affect it.
  - If it fails, the edge was added in the wrong direction.
- [ ] 1.4 Record the architecture gate before and after
  - `cargo xtask arch`, output pasted into the bead. No class should change.

## 2. The verbs submit through a plan

- [ ] 2.1 Accept several installables on the build verb
  - `crates/xi-flake/src/lib.rs:250` reads one installable today.
  - The clap surface, the completion helper and `installable_to_args` follow.
- [ ] 2.2 Obtain the build argv from Plan::invocation
  - Replaces the hand-assembled `NixCommand` at
    `crates/xi-flake/src/lib.rs:260-263`.
- [ ] 2.3 Reconcile no-link against out-link
  - Per `design.md` Decision 4: omit the plan's `--no-link` when an out-link was
    requested, and refuse the combination when more than one installable was
    named.
- [ ] 2.4 Route the check verb's attribute branch through Plan::Installables
  - `crates/xi-flake/src/lib.rs:464-468`.
- [ ] 2.5 Route the check verb's whole-flake branch through Plan::FlakeCheck
  - `crates/xi-flake/src/lib.rs:484-489`.
  - `execute_flake_check` and its noise filter stay as they are.
- [ ] 2.6 Leave execute_build_live unchanged
  - `crates/xi-flake/src/lib.rs:177`. If it needs to change, stop: the seam was
    wrong and the design needs revisiting.
- [ ] 2.7 Verify the other execute_build callers are unaffected
  - `crates/xi-flake/src/test.rs:387`, `crates/xi-flake/src/locate.rs:459`,
    `crates/xi-flake/src/ci.rs:449`.
- [ ] 2.8 Test multi-installable submission and the out-link reconciliation
  - Every scenario under "Several installables are one submission" and "A
    requested output link suppresses the plan's no-link".
- [ ] 2.9 Test that every failure in a submission is reported
  - This is the behaviour change. The test must fail under first-failure-wins.

## 3. Extract flake-mirror

- [ ] 3.1 Create the flake-mirror crate with its own version
  - `crates/flake-mirror/`, publishable, empty `xi-*` dependency set.
  - Copy the manifest-guard reasoning from `crates/xi-build-plan/Cargo.toml`.
- [ ] 3.2 Write the manifest guard first, reading TOML not text
  - `tests/bdd_manifest_discipline.rs` via `toml_edit`.
  - `crates/nix-facts`'s guard comment records eleven TOML spellings that
    defeated a text-only check, each at exit 0 with a forbidden crate present.
- [ ] 3.3 Move the mirror pin and the override rewrite across
  - `DEVOUR_FLAKE_REV` (`crates/xi-flake/src/lib.rs:110`) and
    `transform_override_inputs` (`:1606`), with their three existing tests at
    `:1811`, `:1825`, `:1845`.
  - Move, do not copy: a second copy is what `design.md` Decision 1 withdrew.
- [ ] 3.4 Give the crate the entry point NeedsMirror hands off to
  - Takes a flake reference, a passthrough and a resolved backend; returns the
    complete argv.
- [ ] 3.5 Carry the nix-fast-build backend across
  - Both shapes stay reachable.
  - `resolve_backend` (`crates/xi-flake/src/lib.rs:1633`) and
    `detect_nix_fast_build` (`:1624`) stay in `xi-flake`: they read `.xi.toml`
    and `$PATH`, and this crate must be pure.
- [ ] 3.6 Route the aggregate build through the plan and the mirror
  - `build_all_for_flake_ref` (`crates/xi-flake/src/lib.rs:1516`) goes
    `Plan::Aggregate`, `Invocation::NeedsMirror`, `flake-mirror`.
  - The flake-lock preamble (`:1521-1526`) stays in `xi-flake`; it is IO.
- [ ] 3.7 Update the remaining aggregate call sites
  - `crates/xi-flake/src/ci.rs:830` and the two `--all` sites at
    `crates/xi-flake/src/lib.rs:327,372`.
- [ ] 3.8 Test the mirror hand-off and the backend ownership
  - Every scenario under "The mirror is reached through a hand-off" and "The
    mirror owns which backend materialises the aggregate".

## 4. Close out

- [ ] 4.1 Resolve whether buildable_installables has a caller
  - `design.md` leaves this open. It must not stay open silently: either wire a
    caller or document it as deliberately uncalled.
- [ ] 4.2 Confirm no progress bar was reintroduced
  - `crates/xi-core/tests/bdd_no_progress_bars.rs` and the `indicatif` rule at
    `crates/xtask/src/inventory/rules.rs:1137`.
- [ ] 4.3 Run the repo's declared gates and paste the real output
  - `fix`, `lint`, `build`, `test`. Do not report a gate you did not run.
- [ ] 4.4 Measure the win on this workspace rather than citing it
  - Time ten installables individually against one submission, record both.
  - The 5x in `proposal.md` is `xi-build-plan`'s figure on Lix 2.95.2, not this
    change's.
