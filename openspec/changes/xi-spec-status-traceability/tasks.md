# Tasks: xi-spec-status-traceability

Eight steps. Step 0 is already done and its result is the reason the rest is
buildable; it is kept in the list because the next person to touch the
identity convention needs to know it was measured and not assumed.

The ordering has one rule behind it: **the report lands and is read before
the gate lands.** A gate built against unmeasured numbers is how a check
arrives red with findings nobody can act on, and this repository has already
paid for that lesson once (`crates/xtask/arch-allowlist.json`, the
`formatting-outside-layers` narrowing from 382 findings to 12).

## 0. The measurement that had to precede the format (P1, DONE)

- [x] 0.1 Confirm an identity typed into a requirement heading survives
      `openspec archive`. It does, byte for byte, on `openspec 1.15.0`.
      Method and output in `measurement-archive-preserves-ids.md`. This was
      the proposal's single stated risk.
- [x] 0.2 Record the two parser rules the measurement corrected: merged
      specifications use `## Requirements` while deltas use
      `## ADDED Requirements`, and archive retains a duplicate of the delta
      that would double-count every archived requirement. Both would have
      shipped as silent wrong numbers.

## 1. The parser, both trees, with the finding that is not a requirement (P1)

- [ ] 1.1 `crates/xtask/src/spec_status/parse.rs`: read requirements from
      `openspec/specs/**/spec.md` under `## Requirements` and from
      `openspec/changes/*/specs/**/spec.md` under the four delta spellings.
      Tag each with its capability, its identity if present, and its
      provenance.
- [ ] 1.2 Exclude `openspec/changes/archive/**` and pin the exclusion with a
      test that constructs an archive-shaped fixture. The directory is empty
      today, so a comment asserting the exclusion is untestable and a test is
      the only form of the rule that survives the first archive.
- [ ] 1.3 A capability file yielding zero requirements is a reported finding,
      never an empty set. `openspec/specs/xi-repl/spec.md` is the live case:
      it parses to zero while six requirements for the same capability sit in
      `openspec/changes/xi-repl/specs/xi-repl/spec.md`. Assert on that exact
      pair as a fixture, because it is the shape the rule exists for and it
      is real.
- [ ] 1.4 Report the counts and check them against the figures in the
      proposal: 22 requirements in 3 merged capabilities, 336 across 50
      delta files, 358 total. A parser disagreeing with a hand count is
      wrong before it is useful, and this is the only moment both numbers
      exist independently.

## 2. The marker scan (P1)

- [ ] 2.1 `crates/xtask/src/spec_status/markers.rs`: scan the tracked tree
      for `satisfies: <capability>/<identity>` in a comment, in any text
      file. Not Rust-only: the requirement that motivated this change is
      satisfied by a line in `.github/workflows/`, and a Rust-only scan
      could not express it.
- [ ] 2.2 Key by file. A marker moving within its file MUST change nothing,
      asserted by a test that shifts one down by thirty lines. The number is
      not arbitrary: it is the distance a grown doc comment moved an
      unchanged declaration when the architecture gate keyed by `path:line`,
      which is the measured event that produced the rule.
- [ ] 2.3 Classify each marker's file as test or non-test, and pin the
      classification with fixtures for the shapes this workspace actually
      uses: `crates/*/tests/bdd_*.rs`, a `#[cfg(test)]` module inside a
      source file, and `src/*.rs` with no test module. The middle one is the
      case a path-only rule gets wrong, and this workspace is full of it.
- [ ] 2.4 Resolve markers against the parsed requirements and emit the five
      states. Assert each state has at least one fixture, including
      `dangling`, which has no natural example and must be constructed.

## 3. The report, read by a person, before any gate (P1, blocks step 5)

- [ ] 3.1 Table output grouped by provenance, merged first. One unmet merged
      requirement must be findable without reading three hundred proposed
      ones, which is the whole purpose of the grouping and is worth checking
      by eye on the real tree.
- [ ] 3.2 `--json` emitting `xi.spec-status/v1`, matching the versioned
      envelopes of `xi.arch/v2` and `xi.inventory/v1`.
- [ ] 3.3 Audit the wording against `[SS-004]`: take the strongest reading a
      reader could give every count label and summary line, and confirm none
      of them asserts that a requirement holds. No label may read
      "implemented". This is a prose review and it is a task because the
      requirement constrains wording, not behaviour, so no test can hold it.
- [ ] 3.4 Run it on the real tree and read the output. Record the five state
      counts in the task note. These are the numbers the baseline is seeded
      from, and seeding a baseline from numbers nobody has looked at is how
      a ratchet locks in a mistake.

## 4. Identities for the two capabilities shipped in this session (P1)

- [ ] 4.1 `openspec/changes/xi-spec-status-traceability/specs/xi-spec-status/spec.md`
      already carries `SS-001` to `SS-007`. Add `satisfies:` markers to the
      implementing modules and tests as each lands, so this change is its own
      first worked example and `verified` has a real population from day one.
- [x] 4.2 Assign identities in
      `openspec/changes/xi-docs-feature-index/specs/xi-docs-structure/spec.md`,
      prefix `DS`. Done: `DS-001` to `DS-005`. The marker that resolves them
      is still outstanding, and it is the interesting one: the completeness
      check from that change's task 1.3 lives in `nix/docs.nix`, so it
      becomes the first non-Rust satisfying site in the tree and the first
      real test of the any-text-file rule from `[SS-002]`.
- [ ] 4.3 Do **not** backfill the other 48 delta files. They are `unkeyed`,
      that is the baseline, and the baseline only falls.

## 5. The gate (P1, blocked by step 3)

- [ ] 5.1 `crates/xtask/spec-status-baseline.json`: per-identity recorded
      state plus a per-capability `unkeyed` ceiling, each ceiling naming a
      bead. Per-identity is unavoidable and the reason is specific: a
      requirement losing its last test marker leaves every total unchanged,
      so totals alone cannot see it.
- [ ] 5.2 Fail on `dangling`, unconditionally. Fail on `unkeyed` above a
      ceiling. Fail on an identity regressing out of `verified`. Pass on
      `missing`, always, including when all 336 proposed requirements are
      unmet, asserted by a test that constructs exactly that tree.
- [ ] 5.3 `--bless` that only removes and only lowers, and refuses outright
      while any `dangling` finding exists. Copied from `xtask arch --bless`,
      which already enforces both halves.
- [ ] 5.4 Put the durable prose in a `NOTE` constant in Rust rather than in
      the JSON. The arch allowlist lost a sentence this way: its note array
      is regenerated on every bless, and a sentence that lived only there was
      silently deleted by the next one.
- [ ] 5.5 Falsify the gate in all three directions before trusting it: a
      planted dangling marker, a planted `unkeyed` over ceiling, and a
      deleted test marker on a `verified` requirement. Record each failure
      message; revert each.

## 6. Wire it in (P1)

- [ ] 6.1 `nix/checks.nix`: add `xi-spec-status` beside `xi-arch` and
      `xi-inventory`, same `craneLib.mkCargoDerivation` shape.
- [ ] 6.2 `Justfile`: add to the `check` recipe, so `just check` and the
      flake check agree. They currently do for clippy by explicit intent
      (the recipe's own comment says it mirrors `nix/checks.nix`), and a
      third gate that only one of them runs reintroduces the divergence that
      comment exists to prevent.
- [ ] 6.3 `openspec/project.md`: document the identity convention and the
      marker syntax under Tracking, next to the existing note that beads owns
      live task state. That file is what a new agent reads first.
- [ ] 6.4 Link the report from `docs/by-feature.md`, which
      `xi-docs-feature-index` task 2.3 forbids from answering the
      implementation question itself.

## 7. File what this change measured and refuses to fix (P1)

- [ ] 7.1 Bead, P0: `.github/workflows/test.yaml:55` and `:76` pass
      `--no-nom` to `xi os switch` and `xi darwin switch`. The flag was
      removed and `crates/xi-deploy/src/unified_args.rs:391` is a test named
      `the_removed_no_nom_flag_is_rejected`. Both steps fail at argument
      parsing. This is a live red pipeline and it is P0 on its own merits,
      not because of this change.
- [ ] 7.2 Bead: no workflow runs `xi ci`. `build.yaml` runs
      `nix build -L --no-link`, `check.yaml` runs `just check`, `test.yaml`
      runs `nix develop --command cargo test`. Write the requirement first,
      in a capability, with an identity, so the gap is reported rather than
      remembered. That requirement being `missing` is the worked example this
      whole change exists to produce.
- [ ] 7.3 Bead: a gate asserting the project's own pipelines invoke only
      flags its CLI accepts. The `--no-nom` defect proves the class is real
      and `satisfies:` markers cannot catch it: a marker on `test.yaml` would
      declare the file satisfies a CI requirement and say nothing about the
      flags inside it.
- [ ] 7.4 Bead: reconcile `openspec/specs/xi-repl/spec.md`, which holds zero
      requirements in archive's output shape, against the six in
      `openspec/changes/xi-repl/specs/xi-repl/spec.md`. Either archive the
      change or delete the premature merged file. Two specifications for one
      capability, disagreeing, is the condition `[SS-007]` reports and
      nothing fixes.
- [ ] 7.5 Bead: `xi-sources-observability` reads `0/25 tasks` with eleven
      modules shipped, and its task 2.1 names
      `crates/xi-sources/src/observability.rs`, which does not exist. Correct
      the checkboxes and the path. Worth doing by hand once, and worth
      recording that doing it by hand fixes the number without fixing
      anything about the mechanism that lost it.
