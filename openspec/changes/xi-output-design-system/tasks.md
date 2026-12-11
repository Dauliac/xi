# Tasks: xi-output-design-system

Live state in beads under `change:xi-output-design-system`.

Reference: `lab/nix-error-dx/design/xi-design-system.html` (the rendered design,
held to fifteen checkers) and `lab/nix-error-dx/ANALYSIS.md` (F1 to F10, the
measured findings). Corpus: `lab/nix-error-dx/logs/`, 43 captures, plus
`logs/_help-tree.txt` (131 invocations) and `logs/_cli/` (25 invocations: 21
read-only plus the four write probes task 13.4 added under the `cwd` blast
class) from `harness/cli_harvest.py` and `harness/cli_probe.sh`.

**Ordering note.** Sections 0 and 2 come before `xi-nixlog` deliberately. They
are the items that reach every invocation rather than the fifteen that stream,
and none of them needs a model of nix's log. See design.md, "The first pass
specified fifteen invocations out of 131".

## 0. The two one-line fixes (P0)

Neither is design work. Both reach all 131 invocations and ship alone.

- [x] 0.1 Stop the error reporter printing `Location: crates/…`. One change at
      one site; today seven of seven failing probes print it. Gate:
      `harness/cli_probe.sh` reports zero (SC-ODS-015). **Measured: zero of
      seven.** `crates/xi/tests/bdd_probe_cutover.rs`,
      `zero_invocations_print_a_path_into_xis_own_crates`, asserts SC-ODS-015
      over the corpus against the seven of seven that printed it, with a
      single-pattern leak detector beside it. The reporter is replaced rather
      than configured: `crates/xi-core/src/failure.rs`, installed by both
      binaries, and its module docs state why the knob rather than the footer
      was the defect.
- [x] 0.2 Re-enable clap's `help` subcommand, so `xi help` and `xi help <cmd>`
      work (SC-ODS-019). Today `xi help` exits 2 and suggests `repl`.
      **Measured: both spellings print the same page.**
      `crates/xi/tests/bdd_probe_cutover.rs`,
      `the_word_and_the_flag_print_the_same_page` and
      `a_subcommands_help_is_reachable_both_ways`, with
      `a_typo_stays_a_usage_error` as the control against satisfying SC-ODS-019
      by swallowing a mistake.

## 1. Specification (P1)

- [x] 1.1 Land the eleven `specs/*/spec.md` deltas. Eleven, not ten: the count
      predates section 15, which brought `xi-output-architecture` with it. They
      existed but were untracked for the whole change, so any commit would have
      dropped the source of truth silently; tracking them is what this task
      turned out to mean.
- [x] 1.2 Cross-link with `xi-sources-observability` (merged, unchanged),
      `xi-binary-cache` (whose transfers the cache band renders), and
      `xi-deploy-unified-verb` / `xi-push-target-pull` (whose phases the deploy
      view renders). **"None of their schemas change here" is false for three
      rows**, each an added field rather than a widened or renamed one, so none
      is a compatibility break: `plan.dry`'s build-strategy row (`DeployPlan`
      has no `build_strategy`; the row prints `build_mode`), the host board's
      generation column (nothing produces a per-host generation for a remote
      target), and `plan.dry`'s transport row. See `cross-links.md`, which also
      settles that the cache band may draw a Bar from `resSetExpected` on the
      kind-103 aggregate while `cache.push.*` may not, because `nix copy` is
      spawned `--quiet` with no event channel.
- [x] 1.3 Resolve open question 4 before task 10: whether `nom` can stay behind
      a flag without reintroducing the double rendering. **It cannot.** Resolved
      as a clean break with a named retention, nom stays on PATH as an
      operator-invoked tool and leaves xi's pipeline. The proposal is amended;
      task 10 drops the flag. See `decision-nom.md`.
- [x] 1.4 Resolve open question 5 before task 9.2: whether widening
      `xi.agent/v1` to every `--json` command is a `v1` extension or needs `v2`.
      **A `v1` extension**, conditional on obligations recorded for task 9.2.
      See `decision-agent-envelope.md`.
- [x] 1.5 Map all 131 invocations to their view and record the mapping
      (SC-ODS-020). An invocation that maps to none is a specification gap to
      close here, not a new layout to invent later. The count was verified
      rather than assumed. See `invocation-map.md`, whose holes carry a proposed
      absorption each, preferring absorption over invention because the
      component inventory is closed at six primitives and eight components.

The map found **thirty of the 131 map to no view**, in seven groups. Task 1.5
says a hole is a specification gap to close here, so they are tasks rather than
findings. None proposes an eighteenth view and none adds a component.

- [ ] 1.6 **SC-ODS-020 as written can never pass, and that is the single largest
      correction this map produces.** Twenty invocations yield stdout to another
      program: `xi run` and `xi vm start` exec, `xi nix` is a declared proxy,
      `xi develop` hands over to `nix develop`, the three `<scope> repl` verbs
      hand over to `nix repl`, the three `auth` verbs forward argv to the
      bundled `nix-auth`, `sources log tail --follow` streams, `completions` and
      `develop activate` write a script only ever `eval`ed. No view can fix
      this: inventing `session.passthrough` would be a view with no blocks, and
      `xi-output-live` already commits to the opposite rule, that producer bytes
      pass through unchanged because xi never reinterprets another program's
      control codes. Add one requirement to `specs/xi-output-views/spec.md`
      stating the exemption and **enumerating** it, with scenarios for the four
      mechanisms (exec, proxy, delegated binary, generated artifact), the rule
      that xi's pre-handoff output and its failure path still use the existing
      views, and the rule that adding an invocation to the list is a
      specification change. Amend SC-ODS-020 to "maps to exactly one of the
      seventeen views, or appears in the enumerated handoff exemption". Note
      three of the twenty build first, so their build half is `build.tty` and
      only the tail is exempt.
- [ ] 1.7 `<scope> sources status` is machine-only on all four scopes: it has no
      `--json` flag because JSON is all it has. Give it `status.report` and move
      the envelope behind `--json` like every other scope command, which is the
      `machine.json` path. `--explain`'s provenance map is exactly
      `ConfigLocation` rendered, so no new component.
- [ ] 1.8 `<scope> sources diff` has no view at all on all four scopes. Absorb
      into `status.report`: the three revisions as a KeyVal record, the
      divergent paths as a `StatusList` whose rows carry which legs disagree,
      with `Elision` and its omitted count when the set is long.
- [ ] 1.9 The closure diff is rendered by a dependency on ten invocations.
      Absorb as the closing block of the `build` or `deploy` view that requested
      it: added, removed and version-changed are three counted groups of named
      things, which is `Inventory` with `Summary` for the tally and `Elision`
      for the cap.
- [ ] 1.10 Seven invocations are nix work that is not a build. `xi update`,
      `xi init` and `xi fmt` take `build.tty` / `build.ci`, because their work
      arrives as nix activities with parents, which is what `Tree` renders.
- [ ] 1.11 The confirmation prompt is a surface with no view on fourteen
      invocations. Render it as `plan.dry · confirm`, because the thing an
      operator is asked to confirm is exactly the resolved plan, and every one
      of the fourteen already has the `-n` dry flag that renders that plan.
      Depends on the facade gaining a prompt request shape; see bead xi-r50y,
      which records that two shapes are needed, Decision and Secret.
- [ ] 1.12 Two flags change the layout rather than adding a row, which
      `specs/xi-output-views/spec.md` forbids. Render `xi vm list`
      unconditionally as an inventory so a single VM is an inventory with one
      row and `--all` adds rows; for `xi test --list`, accept that a listing
      flag and a running command are different views.

## 2. The state and reference views (P1)

These need `xi-tokens` (section 4) and `xi-ui` (section 5) and **nothing else**:
no parser, no activity graph, no live region, no timing cache. They cover the
large majority of the 131 invocations, so they ship as soon as sections 4 and 5
land, ahead of `xi-nixlog`.

- [x] 2.1 `status.report`: KeyVal, Absence, Remedies, nothing new. Absent facts
      render absent rather than being omitted. One label column; today
      `xi develop status` has five of six labels aligned. **Measured: six of six
      labels in one column.** `crates/xi-develop/tests/bdd_status_view.rs`,
      `every_value_begins_in_the_same_column`,
      `a_missing_optional_fact_is_rendered_absent` and
      `each_remedy_is_printed_once_below_the_record`. The five-of-six
      before-state is still pinned, at
      `the_captured_record_aligns_five_of_six_labels` over the vendored capture
      `tests/corpus/develop-status.ansi`, so the fix cannot go quiet.
- [x] 2.2 `doctor.report`: HealthCheck folds instances under one finding,
      remedies print once each, worst first, tally last. Acceptance: `xi doctor`
      on the xi flake prints `xi update` exactly once (SC-ODS-017), against
      seven times today. **Measured: once, against seven times.**
      `crates/xi/tests/bdd_probe_cutover.rs`,
      `a_remedy_is_printed_once_where_it_was_printed_seven_times`, with
      `no_remedy_string_appears_twice_in_one_invocation` generalising it past
      the one known case. The dedup is in the model, `Report::all_remedies`
      (`crates/xi-view/src/views.rs:312`), so SC-ODS-017 holds for every
      renderer rather than for one.
- [x] 2.3 `inventory.list`: InventoryGroup, Elision, Summary. Empty groups are
      stated, hidden groups are counted and name their flag, capped result sets
      say how many were dropped. Acceptance: `xi vm list` in a VM-less flake
      exits 0 with an empty inventory (SC-ODS-016). **Measured: exit 0 on an
      empty inventory.** `crates/xi/tests/bdd_probe_cutover.rs`,
      `an_absent_inventory_is_an_answer_at_exit_zero`, is SC-ODS-016. The gap is
      recorded rather than left to discovery:
      `the_invocations_still_answering_absence_with_a_failure_are_named`
      enumerates the invocations not yet ported.
- [x] 2.4 `plan.dry`: ResolvedPlan with a provenance column on every row,
      verdict first, flag spellings not `Debug` output (SC-ODS-018), and a
      non-zero exit when the plan would refuse (SC-ODS-022). **Measured: flag
      spellings, and a non-zero exit.** `crates/xi/tests/bdd_probe_cutover.rs`,
      `a_resolved_plan_is_spelled_the_way_its_flags_are` and
      `no_capture_contains_a_camel_case_identifier` are SC-ODS-018;
      `a_dry_run_exits_non_zero_when_the_plan_refuses` is SC-ODS-022. The
      provenance column is the component's own invariant,
      `crates/xi-view/src/components.rs:625`.
- [x] 2.5 `help.usage`: UsageBlock, examples above the flag list, the remainder
      elided behind a flag with the count stated. Group labels unbracketed, and
      carrying a colon at Tier 0. **Measured: three of three clauses on a
      subcommand page, and the root page is not one yet.**
      `crates/xi/tests/bdd_help_usage.rs`, `examples_come_above_the_flag_list`,
      `the_remainder_is_elided_behind_a_flag_with_the_count_stated` and
      `group_labels_are_unbracketed_and_carry_a_colon`. The deviation is pinned
      rather than asserted away: `crates/xi/tests/bdd_probe_cutover.rs`,
      `the_root_help_page_is_not_ported_yet`, records that `xi help` still
      renders `interface::grouped_help()` wrapping clap's own page. Filed as
      bead xi-g4q7, so porting the root page fails that assertion and updates
      the record.
- [x] 2.6 `report.failure · usage`: route clap's parse errors through the
      existing Headline, Frame, DidYouMean and Remedies, with the span covering
      the offending argv token. Exit code stays 2. Depends on 0.2, because the
      remedy it prints names `xi help`. **Measured: through the existing report,
      exit code unchanged.** `crates/xi/tests/bdd_parse_error.rs`,
      `a_parse_error_is_a_variant_of_report_failure`,
      `the_span_covers_the_offending_argv_token`,
      `the_frame_spans_argv_rather_than_a_file`,
      `every_parse_error_offers_xi_help` (the remedy 0.2 had to land first) and
      `the_exit_code_stays_two`.
      `a_kind_this_does_not_model_falls_through_to_clap` is the honest limit.
- [x] 2.7 `ConfigLocation`: the gutter carrying a rung where a store path would
      be, plus the next rung down when one exists. `audit_locations.py` is
      already scoped for this. **Measured: one component, one gutter.**
      `crates/xi-view/src/components.rs:637` is the type;
      `crates/xi-view/tests/bdd_gutter_grammar.rs` renders it through the same
      gutter as every other located block, which is the point of putting the
      rung where a store path would be rather than inventing a second grammar.
- [x] 2.8 Golden tests from `logs/_cli/` for each of the above, which is what
      makes the four prohibitions regressions rather than opinions. **Measured:
      two corpora inside the crate.** `crates/xi/tests/corpus-plain`, 44
      captures, is 14.8's plain baseline; `crates/xi/tests/corpus-cutover`, 49
      captures, is what the ported surfaces print, and `bdd_probe_cutover.rs`,
      `the_three_corpora_measure_the_same_invocations`, refuses a diff taken
      against a different invocation set. `the_corpus_lives_inside_the_crate`
      keeps them readable under `nix flake check`, where `lab/` does not exist.

## 3. xi-nixlog: own the model (P1)

This is the gate for everything that **streams**. Nothing live can be built on
text. Section 2 does not wait for it.

**Shipped as `crates/xi-nixlog`.** Eight modules and twelve BDD suites. Paths
below are relative to `crates/xi-nixlog/`.

- [x] 3.1 `Event` as a typed enum keyed on the **pair** `(action, type)`, not on
      `type`. The two numbering spaces are the single most likely source of a
      silent bug: `type=105` is a build start on `start` and a progress result
      on `result`. **Measured: keyed on the pair.** `src/event.rs:585` holds
      `(action, type)` as one value, and `tests/bdd_event_numbering.rs` is the
      `type=105` collision as a scenario rather than a comment.
- [x] 3.2 Activity graph from `parent` ids, so a log line can be attributed to
      its derivation and its phase. **Measured: the parent chain is the graph.**
      `src/activity.rs`, whose module docs state that the wire's `parent: 0` is
      not a node; `tests/bdd_activity_graph.rs`.
- [x] 3.3 `fields[1]` of a build start is the machine; empty means local. Expose
      it as an `Origin`, never as a boolean. **Measured: an `Origin`, never a
      boolean.** `tests/bdd_build_origin.rs` over `src/activity.rs`.
- [x] 3.4 Progress keyed per activity id with its unit (compressed wire bytes,
      uncompressed store bytes, path count). **Never merge ids**: the compressed
      total exceeds the uncompressed one, so a merge fabricates an overflow.
      **Measured: three denominators in three units, and a merge refused.**
      `tests/bdd_progress_per_id.rs`, `three_denominators_in_three_units` and
      `merging_ids_fabricates_an_overflow`, which is the fabricated overflow as
      a failing case rather than a warning.
- [x] 3.5 Expectations attach to the reporting activity, which is the aggregate,
      not to the activity whose kind the payload names. **Measured: on the
      aggregate, not on the named kind.** `tests/bdd_expectations.rs`,
      `the_expectation_for_copy_path_arrives_on_the_aggregate`,
      `no_total_in_the_corpus_is_reported_by_an_activity_of_its_own_kind` and
      `the_ledger_never_resolves_a_kind_to_an_activity`.
- [x] 3.6 ANSI stripping by **interpreting** escape sequences, not deleting
      escape bytes. Naive stripping produced `error:g /home/...` in the lab;
      `harness/clean.py` is the reference behaviour. **Measured: interpreted,
      not deleted.** `tests/bdd_ansi_interpretation.rs`,
      `interpreting_a_capture_reproduces_the_reference_rendering` against
      `harness/clean.py`, with
      `deleting_escape_bytes_glues_the_overdrawn_line_to_the_error` keeping the
      glued `error:g` line as a live counter-example.
- [x] 3.7 Golden tests over all 43 corpus captures. These are the regression
      suite for every later task. **Measured: 43 golden files over 44 corpus
      entries.** `tests/bdd_corpus_golden.rs`, `tests/golden/` and
      `tests/corpus/`.

## 4. xi-tokens (P1)

**Shipped as two crates, not one, and neither is called `xi-tokens`.** The tier
is `xi-design-primitive` (values with no meaning, an empty `[dependencies]`) and
`xi-design-semantic` (intention, atom, molecule), split that way by
`xi-ui-design-system-layers` section 1 so the glyph character table had a crate
low enough to hold it. Paths below are relative to `design-system/`. Evidence
for the ticks: `cargo nextest run -p xi-design-primitive -p xi-design-semantic`,
114 tests, 114 passing.

- [x] 4.1 Palette, intention and component layers as three types, with the
      resolution direction enforced by the type system rather than by
      convention. `primitive/src/palette.rs::Primitive`,
      `semantic/src/intention.rs::Intention` (opaque: a newtype over a private
      `Semantic`, so no variant and no constructor is nameable) and
      `semantic/src/component.rs::ComponentToken`, whose `intention()` is the
      only way to obtain one. Backwards is not merely checked, it is
      unresolvable: `xi-design-component` declares no edge to
      `xi-design-primitive`, so naming a palette entry from a renderer is E0433,
      an unresolved crate, which no attribute allows and no configuration
      downgrades. Asserted in `semantic/tests/bdd_token_layers.rs`, whose
      `the_intention_layer_is_enumerable_but_not_nameable` is the opacity
      itself.
- [x] 4.2 `Ink`, `Space` (Indent, Gap and Block as **distinct** types),
      `Measure`, `Motion`, `Glyph` families. `semantic/src/ink.rs::Ink`,
      `semantic/src/space.rs` (`Indent`, `Gap`, `VerticalSpace`, `Measure`, four
      separate newtypes), `semantic/src/motion.rs::Motion`, and
      `semantic/src/glyph.rs::GlyphRole` over `primitive/src/glyph.rs`. One
      rename, recorded rather than silent: the `block` token is the Rust type
      `VerticalSpace`, because `xi_view::Block` is already a drawable region and
      `xi-design-component` depends on both, so one spelling for "a region" and
      "the blank lines between regions" would be exactly the vocabulary split
      this change exists to end. The three are distinct as asked, and two of
      them are not even in the same unit: `Indent` and `Gap` count cells,
      `VerticalSpace` counts lines.
- [x] 4.3 Capability detection cascade in one place. **Redraw and colour are
      separate outputs** of it, not one tier number gating both.
      `semantic/src/capability.rs::Capabilities::detect` is the only cascade in
      the workspace; every other match for the name is a call site or a doc
      example. `tier()`, `colour()` and `redraw()` are three separate answers
      off one `Capabilities`, and `ColourSuppressed` and `AppendOnly` say why
      each was withheld. Its inputs arrive as an `Environment` value, so no
      layer below the root reads the process; the one site that does is
      `crates/xi/src/live.rs::environment`. Asserted in
      `semantic/tests/bdd_capability_cascade.rs`, whose
      `flipping_one_axis_never_moves_the_other` is the independence itself
      rather than two sampled environments.
- [x] 4.4 The glyph-to-intention table as data, so the pairing is checkable in a
      unit test the way `audit_semantics.py` checks the document. The table is
      complete in both directions: a glyph with no entry and an entry no surface
      prints are both errors. `semantic/src/glyph.rs::GlyphRole::intention`,
      keyed on the row names of `primitive/src/glyph.rs::TABLE`, and
      `semantic/tests/bdd_glyph_intentions.rs`,
      `the_table_and_the_roles_cover_each_other_exactly`, is the both-directions
      check. Two things the task did not anticipate, and the implementation
      records both. First, the vendored TSV snapshot the width check used to
      read is **gone**:
      `the_classifier_is_never_more_permissive_than_the_snapshot` now maps
      across `glyph::Width` exhaustively instead of parsing a text column, so a
      new variant one tier down stops the build rather than reaching a `panic!`
      arm, and a snapshot replaceable by the value it snapshots was only ever a
      workaround for a layering defect. Second, a completeness check cannot see
      a row name carrying two meanings, so `GlyphRole::Elision` (U+2026, text
      truncated inside a line) and `GlyphRole::ColumnElision` (rows dropped from
      a column, row `elision-column`) are two roles with two rows, held apart by
      `the_column_elision_is_not_a_spelling_of_the_in_line_one`.
- [x] 4.5 Width classification: refuse Wide and Fullwidth in aligned surfaces;
      treat Ambiguous as one declared dependency with a retirement path.
      `semantic/src/width.rs`: `WidthClass::fits_an_aligned_surface` refuses
      Wide and Fullwidth, `AlignedSurface::admit` returns a `Refusal` that names
      the reason rather than a bare `None`, and `AmbiguousPolicy` (`OneCell`,
      `TwoCells`) is the single declared dependency on the terminal's
      configuration. The retirement path is the surface retiring **itself**
      under `TwoCells` rather than an exception list growing one entry per
      glyph, which is the shape that cannot rot. Asserted in
      `semantic/tests/bdd_width_classification.rs`, ten scenarios including
      `ambiguity_retires_the_surface_rather_than_excepting_a_glyph` and
      `the_classifier_answers_every_scalar_value`.
- [x] 4.6 The eleven atoms and five molecules as types: `DurationMeasured`,
      `DurationPredicted`, `Rate`, `Rev`, `OriginLocal`, `OriginRemote`,
      `PathWorktree`, `PathInput`, `PathStore`, `Installable`, `Remote`, then
      `Elision`, `Remaining`, `InFlight`, `DeltaOver`, `DeltaUnder`. Each
      resolves exactly one intention **at the type level**, so a renderer cannot
      pass an ink. A molecule owns the order and spelling of its atoms, so a
      call site cannot vary them. This is the layering rule made unrepresentable
      rather than merely checked. All sixteen exist. `semantic/src/atoms.rs`
      carries the eleven atoms under those names; `semantic/src/molecules.rs`
      carries `Remaining`, `InFlight`, `DeltaOver`, `DeltaUnder` and the elision
      molecule. The layering is unrepresentable as asked: every atom is a
      newtype whose single field holds the value and nothing else, and
      `molecules.rs::Molecule::PARTS` is an associated **constant**, not a
      parameter, asserted by `bdd_corpus_atoms.rs`,
      `a_molecule_s_parts_are_a_constant_and_not_a_parameter`. Two deviations,
      both recorded rather than tidied away. The elision molecule is spelled
      `ElidedCount`, because `xi_view::Elision` is the model it resolves and a
      crate depending on both would have to alias one of them; the class is
      still `mol-elision`. And the inventory is **twenty atoms and seven
      molecules** today, not eleven and five, pinned by
      `bdd_token_layers.rs::the_inventory_is_twenty_atoms_and_seven_molecules`.
      The nine and two that arrived later are `at-kind`, `at-flag-default`,
      `at-flag-dirty`, `at-transfer-pull`, `at-transfer-push`, `at-title-h1`,
      `at-title-h2`, `at-prose`, `at-empty`, `mol-flag-label` and
      `mol-qualifier`, every one of them owned by `xi-ui-design-system-layers`
      sections 5 and 6, which track them individually. So this task's own scope
      is met and the growth is another change's ledger. **What is not reconciled
      is the spec**: `specs/xi-output-tokens/spec.md`, scenario "The inventory
      is closed and small", still enumerates `at-dur` through `at-remote` and
      the five original molecules, and nothing has MODIFIED it. The whole
      closure argument rests on that number, so the disagreement matters. Fixing
      it is a delta-spec edit outside this task, and it is written down here so
      it is not inherited silently a second time.
- [x] 4.7 `DurationPredicted` resolves the **same** intention as
      `DurationMeasured`. The `~` carries the distinction; a second channel
      repeating it breaks when either is stripped. `DeltaOver` and `DeltaUnder`
      do differ, because there the difference is meaning.
      `ComponentToken::AtDur` and `AtDurPred` are two rows resolving one
      intention, and `MolDeltaOver` and `MolDeltaUnder` resolve two. Asserted in
      `semantic/tests/bdd_token_layers.rs` by
      `a_prediction_resolves_the_same_intention_as_a_measurement`,
      `a_delta_s_two_directions_resolve_different_intentions` and
      `the_rule_is_about_whether_the_spelling_already_says_it`, which is the
      rule stated over the whole inventory rather than the two known cases
      listed.
- [ ] 4.8 A test over the corpus that no rendered atom wears an ink chosen at
      its call site, which is `audit_taxonomy.py` applied to output rather than
      to the document. **Left open, and the reason is the second half of that
      sentence.** `semantic/tests/bdd_corpus_atoms.rs` names itself task 4.8 and
      does the work over 261 occurrences
      (`each_class_resolves_exactly_one_intention_across_the_whole_corpus`
      drives the measured 7 inks per duration down to 1 by construction, and
      `every_shared_ink_is_declared_with_its_reason` closes the sharing hole).
      But its corpus is `tests/corpus/atom-spans.tsv`, extracted from
      `lab/nix-error-dx/design/xi-design-system.html`, and the module's own
      documentation says so: that is `audit_taxonomy.py` applied to the
      **document**, which is precisely what this task asks it to stop being. The
      output side exists and is deliberately partial.
      `component/tests/bdd_everything_is_a_token.rs` pins composed writes at
      **thirty remaining sites** (`COMPOSED_WRITES: usize = 30`) as a ratchet
      that may fall and may not rise, and
      `component/tests/bdd_rendered_rows.rs::the_corpus_matches_the_renderer`
      asserts the rows are what this crate draws while stating that it does not
      assert the bytes are right. So the claim holds over the document and is
      only ratcheted over the output. This closes when the ratchet reaches zero,
      or when a taxonomy check over rendered output replaces the document
      extract. Ticking it now would retire the only pressure left on those
      thirty sites.

## 5. xi-ui (P1, because section 2 depends on it)

**Shipped as `xi-design-component`.** There is no `xi-ui` crate; the name
changed with the three-tier split, and the crate carries the six primitives, the
eight components and the one `Line` renderer. Paths below are relative to
`design-system/component/` unless stated otherwise. Evidence for the ticks:
`cargo nextest run -p xi-design-component`, 137 tests, 137 passing.

- [x] 5.1 The six layout primitives (Frame, Tree, StatusList, Bar, KeyVal,
      Summary), each owning its own alignment, elision and tier fallback.
      Elision is a molecule, not a seventh primitive: it owns no layout.
      `src/primitives.rs::Primitive` is the closure as a type, with
      `NAMES: [&str; 6]` beside it, so a seventh surface part is an edit to that
      file and not something a call site can introduce. Each computes its
      columns from its own rows and from nothing else: a `KeyVal` pads to the
      widest key in **that** block, a `StatusList` to the widest name in that
      list, and no primitive takes a shared width or exposes a settable one.
      Asserted by
      `tests/bdd_layout_primitives.rs::two_keyval_blocks_align_independently`
      and `the_layout_primitives_are_six`. Tier fallback is
      `tests/bdd_tier_fallback.rs`, whose `tier_zero_carries_the_whole_message`
      is the rule rather than a sample. Elision sits below as asked: it owns no
      layout, so it is `xi_design_semantic::molecules::ElidedCount` reached
      through `src/elide.rs`, and the placement is asserted rather than asserted
      in prose, by `../semantic/tests/bdd_corpus_atoms.rs`,
      `elision_owns_no_layout_so_it_sits_below_the_primitives`.
- [x] 5.2 `Bar` requires a measured total at the type level, so a predicted
      duration cannot be passed to it at all.
      `crates/xi-view/src/primitives.rs`: `Bar::measured` takes a `NonZeroU64`
      total, so "no total yet" cannot be smuggled in as zero, and
      `Bar::reported` is the only place a zero or absent total is accepted,
      where it is converted rather than propagated. There is no percentage
      constructor and no field a fraction could be written into. The second
      variant, `Bar::Indeterminate`, is not an escape hatch from this task: it
      is this change's own scenario, `specs/xi-output-components/spec.md`, "No
      total yet is indeterminate, not zero", and it draws a `Sweep` rather than
      a `Fill` precisely so no claim is made about remaining work. The
      predicted-duration half is `tests/bdd_layout_primitives.rs`,
      `a_predicted_duration_is_a_number_and_never_a_fill`, beside
      `no_total_yet_sweeps_and_claims_nothing`. Note for anyone reading the two
      documents side by side: the one-line summary above is a lossy paraphrase
      of the spec requirement of the same name, which already carries the
      indeterminate scenario. Nothing is outstanding there.
- [x] 5.3 Prose wrapping in display columns, with the limit subtracting the
      indent. This is what `xi home status`'s 138-column warning line needs.
      Done, and **one tier lower than this task placed it**, which is the
      deviation worth recording. The wrapper is `../semantic/src/wrap.rs::wrap`,
      over `../semantic/src/space.rs::Measure::wrap_limit`, which does the
      subtracting; the component crate owns `src/prose.rs`, which calls it,
      documents why adding the indent is the defect, and holds `Fitted`, the
      type for text that really was dropped, with one constructor that measures
      the loss itself. Wrapping moved down because the pen was the escape hatch
      that let a call site wrap for itself. The arithmetic is
      `tests/bdd_prose_wrapping.rs::the_limit_subtracts_the_gutter`, which also
      checks the right edge lands on the same column at every depth; the unit is
      `wrapping_counts_display_columns`; the 138-column line is
      `tests/bdd_corpus_surfaces.rs::home_status_wraps_its_warning`. No
      `textwrap` and no `unicode-width` in any of the three manifests: a second
      opinion about how wide a character is would be a second answer whichever
      one is right.
- [x] 5.4 Elision is mandatory on every truncating primitive.
      `src/elide.rs::Drawn` is the only way a sequence reaches a primitive, its
      only constructor `Drawn::of` takes a `Listing` whole, and
      `Drawn::write_elision` is the single site the note is spelled, so no
      primitive can iterate rows that have already lost their omission. The
      module carries a `compile_fail` doctest proving there is no slice
      constructor to reach for. Three layers hold the one rule and the module
      documents the division: `xi_view::Listing` forbids capping without
      computing the omission, `ElidedCount::reason` forbids the count without
      the cause, `Drawn` forbids drawing one without the other.
      `tests/bdd_elision.rs`, eight scenarios including
      `an_elision_of_nothing_cannot_be_built`.
- [x] 5.5 The eight further components: HealthCheck, InventoryGroup,
      ResolvedPlan, ConfigLocation, StepBoard, UsageBlock, ReplTurn, Envelope.
      Each is a shape over data another crate computed, which is why they live
      here and not in a crate of their own. `src/components.rs::Component`,
      closed at eight with `NAMES: [&str; 8]`, each drawing a model that
      `crates/xi-view/src/components.rs` computed. The module states, per
      component, the property no primitive has, which is what makes eight a
      claim rather than a count. Two of the eight carry a second spelling, and
      only one of them is a real divergence. `Component::Usage` draws the
      facade's `UsageBlock` and reports the specification's name, so the type
      agrees and only the variant is shortened. `Component::Inventory` is the
      divergence: the specification says `InventoryGroup`, `NAMES` says it too,
      and the facade has a type by that name, but the variant holds
      `xi_view::Inventory`, the whole set of groups plus its elision, because
      stating what the set hid is a fact about the set and no single group can
      carry it.
- [x] 5.6 `Envelope` does not consult the tier at all, and a unit test asserts
      byte-identical output across tty, pipe, file, `NO_COLOR` set and unset
      (SC-ODS-021). `src/components.rs::write_envelope` over `src/json.rs`,
      which takes the writer and not the pen, so there is no surface and no
      indent to consult. `tests/bdd_envelope_ignores_the_tier.rs`,
      `the_same_envelope_renders_identically_everywhere`, renders one envelope
      across eight environments and both schemes, and then asserts the
      environments really did resolve all four tiers, so the identity is a
      property rather than an accident of a flat cascade. The environments cover
      the five SC-ODS-021 names and three more: a pipe, a file, a tty, a tty
      with `NO_COLOR`, a pipe with `CLICOLOR_FORCE`, `TERM=dumb`, a Tier 2 tty
      and a Tier 3 tty. Beside it, `an_envelope_never_carries_an_escape_byte`,
      `an_envelope_is_one_json_object_per_line`, `an_envelope_is_deterministic`
      and `a_caller_string_cannot_inject_a_member_or_a_line`.

## 6. xi-live (P2)

**Shipped as `crates/xi-live`**, nine modules and six BDD suites. Paths below
are relative to `crates/xi-live/`. The region is built and tested; constructing
it from the parsed stream was a separate bead (xi-pxlh, closed), because a
renderer cannot be named by a consumer and the root had to do it.

- [x] 6.1 The commit protocol: synchronised update, hide cursor, erase upward,
      write complete lines, redraw, show cursor. **Measured:**
      `tests/bdd_commit_protocol.rs`.
- [x] 6.2 The four safeguards, each with its own test: partial-line grace,
      resize retry (three attempts), height anchoring, permanent retirement.
      **Measured: four safeguards, a scenario each.** `tests/bdd_safeguards.rs`.
- [x] 6.3 Byte-exact passthrough of producer output. **Measured:**
      `tests/bdd_passthrough.rs`.
- [x] 6.4 Open on plan, freeze on failure into scrollback. **Measured:**
      `tests/bdd_opening.rs` over `src/opening.rs` and `src/retirement.rs`.
- [x] 6.5 Stall detection as a warning that never changes the exit code.
      **Measured:** `tests/bdd_stall.rs` over `src/stall.rs`.

## 7. xi-timings (P2)

**Shipped as `crates/xi-timings`**, eight modules and seven BDD suites. Paths
below are relative to `crates/xi-timings/`.

- [x] 7.1 Store outside the nix store, keyed `(pname, system, builder)`.
      **Measured:** `src/home.rs`, `src/key.rs` and `src/store.rs`, with
      `tests/bdd_history_home.rs` and `tests/bdd_history_key.rs`.
- [x] 7.2 Record concurrency alongside; suppress the delta when it differs.
      **Measured:** `tests/bdd_sample_concurrency.rs`.
- [x] 7.3 Two floors, both required, before a delta is printed. **Measured:**
      `src/floor.rs`, `tests/bdd_delta_floors.rs`.
- [x] 7.4 Median over retained samples as the basis. **Measured:**
      `tests/bdd_median_basis.rs`.
- [x] 7.5 Failure-tolerant by construction: a missing or corrupt history
      degrades every prediction to silence, never to a wrong number. Test with a
      deliberately corrupt file. **Measured against twelve deliberately broken
      files.** `tests/bdd_history_tolerance.rs` over `tests/corrupt/`:
      `not-utf8`, `truncated-mid-number`, `truncated-mid-line`, `negative`,
      `missing-column`, `one-bad-line`, `leading-plus`, `blank-line`, `empty`,
      `header-only`, `later-format` and `not-a-history`, beside a `well-formed`
      control, with `a_missing_history_degrades_to_silence`. The task asked for
      one corrupt file; the suite carries twelve.

## 8. xi-failure, xi-diagnostic, xi-remedy (P2)

- [ ] 8.1 The failure model: layer, kind, summary, location, folded frames,
      build context, verbatim output.
- [ ] 8.2 Location rewriting. Owns the store-path rewrite because it is the only
      place holding both the store path and the flake root. **Both are always
      printed**, never one.
- [ ] 8.3 The `./` prefix rule for working-tree paths, and the input prefix for
      paths from an input. Never both.
- [ ] 8.4 The gutter grammar: `-->`, `:::`, `|`, `=`. No four-sided box.
- [ ] 8.5 Semantic log selection, so the real error is shown regardless of its
      position in a 2 002-line log.
- [ ] 8.6 Remedies with applicability. The gitignored-file case corrects nix's
      own advice, which is a silent no-op there.
- [ ] 8.7 Author messages verbatim; distinguish a catchable throw from an
      uncatchable abort and give only the latter a "report this" remedy.

## 9. xi-view (P2)

- [x] 9.1 `Report` and `Board` view models. A `Report` is **not** a failure
      report: `status.report`, `doctor.report`, `inventory.list`, `plan.dry` and
      `help.usage` are all `Report`s with no failure in them, and modelling them
      otherwise is what made the state surfaces invisible to the first pass.
      **Measured: two models, neither a failure.**
      `crates/xi-view/src/views.rs:244` `Report` and `:357` `Board`, with `:386`
      `Body` as the union, so `status.report`, `doctor.report`,
      `inventory.list`, `plan.dry` and `help.usage` are `Report`s carrying no
      failure at all.
- [ ] 9.2 The `Renderer` trait with Line, Tui, Json and Plain. **Plain is
      byte-identical for fixed input**, which is what makes golden tests stable
      and `NO_COLOR` free. Json emits `xi.agent/v1`, the schema `xi agent`
      already uses, not a second one. 1.4 is resolved: widening is a `v1`
      extension, **conditional on obligations this task must honour**, two of
      which exist precisely to prevent a widening that would require `v2`. Read
      `decision-agent-envelope.md`'s closing section before widening anything.
      Note the facade already ships an `Envelope` component and a
      zero-dependency canonical JSON writer (`crates/xi-view/src/json.rs`:
      ordered pairs, no float variant, deterministic), so whatever this task
      emits must be expressible by that writer.
- [x] 9.3 The seventeen views, assembled rather than designed. **Measured:
      seventeen, exactly.** `crates/xi-view/src/views.rs`, `ViewName` with
      seventeen variants, and no renderer matches on it, so adding a view is a
      variant assembling existing `Block`s and touches no renderer.
- [x] 9.4 The deploy board: one row per host, copy and activate as columns of
      one table, generation as the progress measure. **Measured: one row per
      host, two phase columns, a count never a percentage.**
      `crates/xi-view/tests/bdd_host_board.rs`,
      `a_host_past_copying_is_not_listed_twice`,
      `both_phases_are_columns_of_one_row`,
      `the_generation_column_is_the_progress_measure` and
      `progress_is_a_count_never_a_percentage`, over
      `crates/xi-view/src/components.rs:775`.

## 10. Cut over (P1)

**Open question 4 is resolved and it confirms this section as written rather
than amending it.** The question asked whether `nom` could stay behind a flag
for one release. It cannot, so the answer is the clean break 10.1 and 10.4
already describe: `proxy.rs` stops piping, and `--no-nom` becomes a no-op
because there is no longer a pipe for it to suppress. The retention is that nom
stays on PATH as an operator-invoked tool, which costs this section nothing.
Reasoning and the five pipe sites: `decision-nom.md`.

- [x] 10.1 `proxy.rs` stops piping to `nom`. **Measured: no pipe left.**
      `crates/xi/src/proxy.rs`'s only remaining mention of nom is the `--bare`
      doc line at `:17`; `crates/xi/tests/bdd_nom_cutover.rs` guards the
      removal.
- [x] 10.2 Re-run the harness and assert SC-ODS-001 through SC-ODS-004 against
      the corpus: not more lines than stock nix, no error printed twice, every
      openable location paired with its store path, cause first. **Measured: one
      of four met.** SC-ODS-002 passes, 0 of 39 cases print an error twice, and
      nom's residue is 0 where it was 19 of 39. 001 is 1.30x where it was 5.71x,
      so not met but 2 633 lines lighter. 003 and 004 are not met and both wait
      on section 8, the failure renderer, which does not exist: 0 of 24 printed
      locations are paired with a store path, and 19 of 39 cases print a
      preamble before the cause. Figures and attribution: `measurement-10-2.md`.
- [x] 10.3 Re-run `harness/cli_probe.sh` and assert SC-ODS-015 through
      SC-ODS-019 and SC-ODS-022 against xi's own surfaces. **Measured: all six
      criteria asserted against the re-run captures.**
      `crates/xi/tests/bdd_probe_cutover.rs` names SC-ODS-014 through 019 and
      022 in 41 places and carries a scenario for each, over
      `tests/corpus-cutover/`.
- [x] 10.4 `--no-nom` becomes a no-op rather than an error. **Measured, and the
      outcome is the opposite of the wording.** The flag is gone, not ignored:
      `crates/xi-deploy/src/unified_args.rs`,
      `the_removed_no_nom_flag_is_rejected`, and
      `crates/xi/tests/bdd_nom_cutover.rs`, `the_no_nom_flag_is_gone` and
      `the_build_nom_config_key_is_gone`. Bead xi-1mo7 overrode this task
      deliberately, and `bdd_nom_cutover.rs` states the reason: a flag naming a
      feature that no longer exists is worse than one that errors, because it
      tells an operator the knob still does something. The break is in
      `CHANGELOG.md`. One `--no-nom` legitimately survives and is a different
      flag on a different command, pinned at
      `nix_fast_build_is_told_no_nom_unconditionally`. The cost of the override
      is open bug xi-8igc: `.github/workflows/test.yaml` still passes the flag,
      so both switch steps fail at clap parsing.
- [x] 10.5 Document the stdout break and the `Json` renderer as its replacement
      in the release notes. **Measured: in the changelog, not in a note.**
      `CHANGELOG.md` documents the stdout break and names the `xi.agent/v1`
      envelope and the `Json` renderer as the replacement, with the migration
      instruction to read the envelope rather than match human lines; a second
      entry documents `--no-nom`, `XI_NO_NOM` and the `[build] nom` key going
      with it.

## 11. xi-output-debug (P3)

Deliberately last: it depends on the model, the components and the live region,
and it is the only part with no existing behaviour to regress.

**Shipped as `crates/xi-debug`**, nine modules and six BDD suites. Paths below
are relative to `crates/xi-debug/`.

- [x] 11.1 Session entry, recap, and the honest degraded path when no build tree
      was kept. **Measured:** `src/session.rs`, `src/recap.rs` and
      `src/fidelity.rs`, with `tests/bdd_session_entry.rs`; the degraded path is
      `src/fidelity.rs`.
- [x] 11.2 The `(derivation, phase)` cursor and the commands that move it.
      **Measured:** `src/cursor.rs` and `src/phase.rs`, `tests/bdd_cursor.rs`.
- [x] 11.3 Injection listing, shell-only injection, append-never-prepend path
      mode. **Measured:** `src/inject.rs`, `tests/bdd_injection.rs`.
- [x] 11.4 Reference resolution that refuses an ambiguous prefix. **Measured:**
      `src/resolve.rs`, `tests/bdd_reference.rs`.
- [x] 11.5 The config table, scalars before sub-tables, unknown key is an error.
      **Measured:** `src/config.rs`, `tests/bdd_debug_config.rs`.

## 12. session.repl and pipeline (P3)

- [x] 12.1 `pipeline.tty` / `pipeline.ci` for `xi ci` and `xi test`: StepBoard
      above the tree that already exists, `n of m` and never a percentage, every
      declared step shown even before it starts. Depends on the live region, so
      it sits here rather than in 1b. **Measured: the board is a trait a
      consumer sees, and the root implements it.**
      `crates/xi-core/src/steps.rs:36` `StepBoard`, implemented at
      `crates/xi/src/live.rs:677` by `StepDriver` (which owns the ioctl and the
      clock) and taken as `Option<&mut dyn StepBoard>` by
      `crates/xi-flake/src/test.rs:685`, so `xi ci` and `xi test` declare their
      steps without naming a renderer. `steps.rs`'s module docs state why the
      trait and not a `Region`.
- [ ] 12.2 `session.repl`: ReplTurn with the kind as a word so the
      classification survives Tier 0, and a failed turn rendered at one indent
      rather than as a full report. Blocked on open question 6.

## 13. Close the corpus gaps (P3)

- [x] 13.1 Add a cache case that substitutes **many** paths, so contention,
      ordering and a stall among many are observed rather than assumed. This is
      open question 1 and the stated gap in the nix-side evidence base.
      **Measured: the case exists.**
      `lab/nix-error-dx/logs/s03-substitute-many`, beside `s01-substitute-local`
      and `s02-substitute-remote`, so contention and ordering among many are
      observed.
- [x] 13.2 Re-run `harness/subcheck.py` and fold the result into ANALYSIS.md
      F10. The durable half is `substitution-evidence.md`, because a fold into
      an untracked file leaves this bead with no reviewable deliverable.
      **Measured: the durable half shipped.** `substitution-evidence.md`, which
      is the reviewable deliverable this task's own text asked for in place of a
      fold into an untracked file.
- [x] 13.3 Capture the daemon's `ExprEval` responses across a range of
      expression kinds, so `ReplTurn` rests on observed shapes rather than on
      one. This is open question 6 and the stated gap in the xi-side evidence
      base. **Measured: seven shapes, one per `ExprEvalResult` variant.**
      `crates/xi-develop/tests/corpus/expr-eval/`, each capture a real reply
      from `v3_handlers::handle_envelope` over a genuine `nix eval`, written and
      checked by `crates/xi-develop/tests/bdd_expr_eval_shapes.rs` and
      re-blessable with `XI_BLESS_EXPR_EVAL=1`. Vendored into the crate rather
      than referenced from `lab/`, which `nix/crane.nix`'s fileset does not
      carry; the README states so.
- [x] 13.4 Extend `harness/cli_probe.sh` beyond read-only invocations. The `cwd`
      class is done: four write probes now run contained, taking the table from
      21 read-only invocations to 25. The decisive one is
      `xi agent
      install` on its DEFAULT `--scope user`, which uncontained
      rewrites the operator's real `~/.claude` and `~/.codex`; measured through
      the harness it wrote all 10 skill files inside its scratch box, 0 paths
      under the real home, and `~/.codex` is still absent afterwards. The
      isolation model and the measurements are `isolation-model.md`, amended in
      the same commit where the probes contradicted it. The `host` class stays
      with bead xi-g0rd: `os switch`, `home switch`, `deploy` without `-n`, and
      both pushing cache verbs need a disposable machine, which no environment
      variable can substitute for.

## 14. Preconditions: strip the ad-hoc presentation (RUNS FIRST, P0)

**Section numbers are identities, not order.** This section and section 15 are
appended so the 73 existing beads keep their ids, and both run **before every
rendering section**. The dependency graph carries the order; see the beads under
`change:xi-output-design-system`.

Nothing new is built here. Everything that decides how output looks, outside the
UI definition that does not exist yet, is removed first, so the new layer lands
on a surface with no competing opinions. Measured starting point:

| what                          | count    | files     |
| ----------------------------- | -------- | --------- |
| yansi styling call sites      | 254      | 27        |
| direct `println!`/`eprintln!` | 384      | 47        |
| non-ASCII glyph literals      | 63 lines | 20        |
| `color-eyre`                  | -        | 16 crates |
| `inquire` prompts             | -        | 7 crates  |
| `indicatif` bars              | 4        | 2 crates  |

**These three numbers were restated once, after 14.1 measured them.** The table
first recorded 249/26, 395/48 and 450 lines from a hand count; it now records
what `cargo run -p xtask -- inventory` measures, and the differences are stated
rather than silent, because a number that changes without a reason cannot be
told from a typo:

- **yansi 254/27, was 249/26.** The hand count matched `.method(` only, so five
  UFCS call sites in `xi-develop` were invisible, including the whole of
  `src/diff.rs`. `x.green()` and `Paint::green(&x)` are one ink decision in two
  spellings and both are counted, so the ceiling cannot be lowered by rewriting
  one as the other. This is a correction of an undercount.
- **stream writes 384/47, was 395/48.** The eleven that drop out are `xtask`'s
  six (the gate's own reporter, exempt so it cannot count itself), three
  doc-comment mentions, which are not call sites, and two sites inside
  `#[cfg(test)]`. The file that drops out is `crates/xi-core/src/nix_value.rs`,
  whose only match was the doc comment. This is a correction of an overcount.
- **glyph literals 63 lines, alongside 450.** These are two different
  quantities, not a correction. 450 is lines carrying a non-ASCII character
  _anywhere_, comments and doc prose included; the gate still reports it (450
  lines in 88 files) but never ratchets it, because a ceiling on it would fail
  the build for writing a doc comment with an em dash. 63 is the
  string-and-char-literal subset, which is what 14.5 actually replaces, so 14.5
  is sized by the 63.

The exact counting rules, exclusions and blind spots behind each figure are in
`crates/xtask/src/inventory/rules.rs`; the same explanation is recorded in the
`note` array of `crates/xtask/inventory-baseline.json`.

**Where that table stands today.** The figures above are the measured STARTING
point and are left as they were recorded. Re-measured with
`cargo run -p xtask -- inventory`, exit 0: yansi 0, stream writes 0, glyph
literals 0, `color-eyre` 16, `inquire` 1, `indicatif` 0. Five of the six classes
are at zero; `color-eyre` is task 14.7 and is the one still open. Note that the
stream class reads zero here while the sibling architecture gate reports one
write outside the composition root, at `crates/xi-core/src/failure.rs`, which is
the blind spot this gate documents about itself (it counts the four print
macros, never a raw stream handle) and is why 14.4 stays unticked.

- [x] 14.1 Write the inventory gate first, reporting the six counts above, so
      the demolition is measurable rather than asserted. It fails on an increase
      from the day it lands, and its target is zero outside the UI definition.
      **Measured: the gate runs and reports all six.**
      `cargo run -p xtask -- inventory` exits 0 and prints every class with its
      live figure beside its ceiling. It also states its own blind spots out
      loud (a raw stream handle, a raw SGR escape, a unicode escape glyph,
      `#[cfg(test)]`, and that a manifest class sees naming and never use),
      which is what makes the zeros below readable rather than merely green. The
      one-way ratchet is enforced in both directions: `--bless` refuses a rise
      and names every risen dimension, a defect found by adversarial review
      after this bead first closed.
- [x] 14.2 Strip the 254 yansi call sites to plain text. Output goes
      deliberately monochrome for the duration; `Plain` is the renderer
      specified first anyway, so this is the baseline it will be measured
      against, not a regression. (254, not the 249 first recorded: the hand
      count matched `.method(` only and missed five UFCS sites in `xi-develop`,
      so the scope is five call sites and one file larger than it read.)
      **Measured: 0 occurrences, 0 files, 0 crates, down from 254 in 27.** The
      gate reports zero and no manifest declares `yansi`: the pin survives only
      in the root `[workspace.dependencies]` at `Cargo.toml:120`, and no crate
      names it. Read the MANIFESTS for this, not the sources: a source grep for
      `yansi` still returns 31 files, and every match is the gate rule that
      detects the crate (`crates/xtask/src/inventory/rules.rs`, including the
      UFCS assertion `a_qualified_call_is_a_call_site_too`), a forbidden-token
      string (`crates/xi-diff/src/lib.rs`), or prose
      (`crates/xi-repl/src/theme.rs`'s six are all doc comments). The last 34
      sites were the REPL's own palette and were ported onto the design-system
      tokens by bead xi-bi97 rather than deleted, which is why
      `crates/xi-repl/Cargo.toml` carries a comment where the dependency was.
- [x] 14.3 Remove the 4 `indicatif` bars. Three of them have no measured
      denominator, which is the defect `Bar` exists to prevent, so they are
      deleted rather than ported. **Measured: 0 occurrences, 0 lines, 0 files, 0
      crates.** No manifest in the workspace mentions `indicatif` at all, the
      root pin included. The surviving source matches are the gate rule
      (`crates/xtask/src/inventory/rules.rs`, `indicatif_counts_symbols`) and
      the comment recording that task 14.3 deleted the spinner, in
      `crates/xi-remote/src/copy.rs`, `crates/xi-search/src/prs.rs`,
      `crates/xi-search/src/issues.rs`, `crates/xi-flake/src/ci.rs` and
      `crates/xi-diff/src/lib.rs`, which is also the record of something this
      task's own brief got wrong. The four bars were not two files: two of the
      four reached `indicatif` through the `xi_core::progress` re-export, so a
      manifest scan could not see them and `xi-flake`'s pin looked dead when it
      was live.
- [ ] 14.4 Route the 384 direct stream writes through a single sink. Nothing
      renders yet; the sink just takes the string and writes it, so the call
      sites become countable and the next step can replace the payload rather
      than hunt for the writers. (384, not the 395 first recorded: the eleven
      that drop out are `xtask`'s six, which this gate exempts so it cannot
      count itself, three doc-comment mentions and two `#[cfg(test)]` sites,
      none of them operator-facing writers.)
- [x] 14.5 Replace the 63 glyph-literal lines with named constants resolved from
      one table, so the glyph vocabulary is governed by `audit_glyph_table.py`'s
      Rust counterpart rather than by whoever typed the character. The 63 is the
      string-and-char-literal subset, which is what a named constant can
      actually replace. (63, not the 450 first recorded, and that is a change of
      quantity rather than a correction: 450 counts lines carrying a non-ASCII
      character anywhere, comments and doc prose included. That figure still
      exists, reported by the gate as a diagnostic at 450 lines in 88 files, and
      is deliberately never ratcheted, because a ceiling on it would fail the
      build for writing a doc comment with an em dash. This task is sized by the
      63 and leaves the other 387 lines of prose alone.) **Measured: 0 lines, 0
      files, 0 crates, down from 63.** The never-ratcheted diagnostic beside it
      has moved too and the figure in this task's parenthetical is now stale:
      the gate reports 360 lines in 84 files where section 14 recorded 450
      in 88. It is still deliberately never ratcheted, for the reason stated
      above.
- [x] 14.6 Lift the 7 crates' `inquire` prompts behind one confirmation
      function. A prompt picks glyphs, colours and a layout exactly as a report
      does, so it is a UI surface and may not stay at the call site. **Measured:
      one crate, not seven.** The gate reports `inquire prompts` at 1 and names
      it: `xi-core`. Eleven call sites across seven crates now go through
      `crates/xi-core/src/prompt.rs` (a `Confirmation` builder: `new`,
      `default_yes`, `assume_yes_when`, `ask`, `ask_with` and `ask_or_refuse`,
      plus `secret()` for the masked fields, since a password is not a boolean),
      pinned by `crates/xi-core/tests/bdd_prompt_surface.rs`,
      `inquire_is_declared_by_exactly_one_crate`. The home is `xi-core` rather
      than the facade because `xi-view` must keep both manifest tables empty.
      The property this nearly shipped without: `ask()` hardcoded
      `interactive = true`, so `Answer::Unattended` was unreachable from
      production while fifteen well-named tests described dead code.
      `attended()` now samples both `stdin().is_terminal()` and an opened
      controlling terminal, which also restores the behaviour of the `inquire`
      calls it replaced for ten of the eleven sites under piped stdin.
- [ ] 14.7 Strip `color-eyre`'s formatting configuration from all 16 crates,
      leaving the error type and removing the reporter's opinions. This is what
      prints a path into xi's own crates on seven of seven failing invocations
      (task 0.1 removes the footer; this removes the ability to reintroduce it).
- [x] 14.8 Re-run `harness/cli_probe.sh` and record the plain baseline into
      `logs/_cli-plain/`. Every later rendering task is a diff against this,
      which is the only way to show the new layer improved anything. **Measured:
      43 captures.** `lab/nix-error-dx/logs/_cli-plain/`, and the in-crate copy
      `crates/xi/tests/corpus-plain/` (44 files), which is what the cutover
      diffs against under `nix flake check`.

## 15. Architecture: the facade and the inverted dependency (RUNS FIRST, P0)

Capability: `xi-output-architecture`. Runs alongside section 14 and before every
rendering section. The rule is one line: **a consumer emits a view model and
never formatted bytes**, and it is worth nothing unless the dependency graph
makes the alternative unavailable.

- [x] 15.1 Create `xi-view` as the facade: the view models and the `Renderer`
      trait, and nothing else. Its manifest names no terminal, colour, width,
      prompt or progress crate. A facade that depends on a renderer is a
      re-export. **Measured: both manifest tables empty.**
      `crates/xi-view/Cargo.toml` declares no `[dependencies]` and no
      `[dev-dependencies]`, and
      `crates/xi-view/tests/bdd_manifest_discipline.rs` fails the build if
      either gains an entry, so the facade rule is a regression rather than a
      code-review opinion. `serde` and `insta` were both declined; `src/json.rs`
      is a 97-line ordered value type with no hash map and no float variant. One
      decision taken during implementation and recorded rather than buried:
      `Plain` ships inside the facade behind a default-on `plain` feature,
      because 15.6 needs a renderer with zero dependencies and `Plain` is pure
      `core::fmt`, so it does not violate the checkable constraint. Moving it
      later is a feature flip.
- [x] 15.2 Invert the edges. Consumers depend on `xi-view`; `xi-ui`, `xi-tokens`
      and `xi-live` also depend on `xi-view`. No edge runs from a consumer to a
      renderer or back. **Measured: five edge rules, 0 found on each.**
      `cargo run -p xtask -- arch` exits 0 with zero findings for "no consumer
      names a renderer", "no renderer names a consumer", "every renderer names
      the facade", "the facade names no renderer" and "the facade is a workspace
      dependency". The names changed with the three-tier split: the renderers
      are `xi-design-component`, `xi-design-semantic` and `xi-live`, and there
      is no `xi-ui` or `xi-tokens`. The positive half of the sentence is
      reported and deliberately not gated, at 12 of 23 consumers naming the
      facade, and `crates/xtask/src/arch/edges.rs` states why: gating it today
      could only be satisfied by a dependency no code uses, which clippy flags
      and which is dishonest besides. The enabling half IS gated, so adopting
      the facade is one line and never a version decision at a call site.
- [x] 15.3 Move composition to the binary's entry point: exactly one site
      constructs a renderer, after the capability cascade has resolved the tier,
      the colour decision and the stream. **Measured: one site, 37 before.** The
      only `Sink::stdio()` under `crates/*/src` outside the sink's own
      definition is `crates/xi/src/lib.rs:155`, and
      `crates/xi/tests/bdd_composition_root.rs`, `one_construction_site`, fails
      the build if a second appears, checking `Sink::default()` and
      `Sink::new()` beside it so a second door cannot open under another
      spelling. All 36 `*_to` delegate pairs that 14.4's porting pattern created
      are collapsed and the suffix is gone workspace-wide. Two deviations from
      this task's wording, both recorded. The root sits ABOVE clap parsing, not
      after the cascade: `xi --help`, `xi <cmd> --help` and a missing subcommand
      all print and exit before logging exists, so one sink above them is the
      only arrangement where they and the dispatch share one; a comment in
      `main()` says so. The consequence is task 4.3's, and it is a real trade:
      the capability cascade wants the parsed global flags, which are not
      available that early, so the colour decision either moves below the parse
      or reads argv itself. Whether the API break needs a version bump is bead
      xi-mpqk.
- [x] 15.4 Forbid a global renderer or style in any library crate. A global is
      the composition root smuggled into a library, and it makes the boundary
      untestable. **Measured: no library global, and two captures that cannot
      see each other.** `crates/xi/tests/bdd_composition_root.rs`,
      `a_library_crate_holds_no_global_renderer`,
      `a_test_renders_without_a_terminal` and `two_captures_do_not_share_state`.
      The property is paid for by the sink being a VALUE: `Sink::capture()` is
      passed in, so a test needs no terminal, no environment variable, no global
      and no ordering. A free-function pair would have satisfied 14.4's "a
      single sink" and violated this task in the same stroke, because there
      would have been nothing to substitute.
- [x] 15.5 The architecture gate: read the workspace manifests and assert zero
      consumer-to-renderer edges, zero presentation dependencies above the
      facade, and zero direct stream writes outside the composition root. It
      states which classes it checks by manifest and which by source scan, so
      the limit of the check is documented rather than discovered. **Measured:
      ten rules, not the two this task names, and the gate exits 0.**
      `crates/xtask/src/arch/` carries `allowlist.rs`, `edges.rs`, `facts.rs`,
      `formatting.rs`, `graph.rs`, `layers.rs`, `mod.rs`, `presentation.rs` and
      `streams.rs`; only `edges.rs` holds a `Class` enum, with five variants,
      and the other five rules live one per module. Each row states whether it
      is checked by manifest or by source scan, which is this task's "the limit
      of the check is documented rather than discovered", and the report carries
      a "not visible to this gate" section spelling out that a manifest edge
      sees naming and never use. The baseline refuses a rise in both directions:
      `crates/xtask/arch-allowlist.json` plus `allowlist.rs` fail a finding with
      no entry as new and a count above its entry as a rise, with every
      remaining finding named and owned by a bead. Three findings nobody
      predicted: `textwrap` sat undeclared-as-banned in
      `crates/xi-search/Cargo.toml` because no gate read manifests for
      presentation crates; `nu-ansi-term` was in no banned list anywhere while a
      consumer carried a second colour vocabulary; and the stream class counted
      25 writes in 11 files where the sibling inventory ratchet counted 13 in 4,
      which is exactly the blind spot that ratchet documents about itself.
- [x] 15.6 One consumer ported end to end as the proof: it returns a view model,
      a unit test renders it with `Plain` and asserts on the bytes with no
      terminal, no environment variable and no global involved. Until one
      exists, the boundary is a diagram. **Measured: one consumer, one renderer,
      no terminal.** `crates/xi-develop/src/status.rs` names itself this task's
      proof and returns a view model;
      `crates/xi-develop/tests/bdd_status_view.rs`,
      `a_test_renders_without_a_terminal`, renders it with `Plain` and asserts
      on the bytes. The boundary is no longer a diagram, and `xi develop status`
      is the surface 2.1 measures.
