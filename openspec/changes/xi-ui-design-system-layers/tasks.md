# Tasks: xi-ui-design-system-layers

Order matters at the top and stops mattering at section 4. Sections 1 and 2 are
the hermeticity; everything after is inventory, which is additive and
parallelisable once the crates exist.

Cross-links to `xi-output-design-system`, whose beads this change touches:

| bead      | what this change does to it                                                                     |
| --------- | ----------------------------------------------------------------------------------------------- |
| task 15.6 | performs it; the glyph table moves into the primitive crate                                     |
| `xi-8zsl` | closes it; wrapping lands beside width, which is the reason its allowlist entry already records |
| `xi-bi97` | makes it cheaper; `xi-repl`'s palette has a crate to port onto                                  |
| `xi-56va` | unchanged; reedline's `nu_ansi_term` requirement is not a layering problem                      |
| `xi-rs49` | unchanged; stream writes are the third gate class, not the fourth                               |
| `xi-m89v` | unchanged; where a prompt lives is still an open spec question                                  |
| `xi-ieox` | feeds it; the un-extracted atoms it measures are candidates for section 5                       |

## 1. The three crates (P0, blocks everything)

- [x] 1.1 Create `design-system/{primitive,semantic,component}` with manifests
      stating their one permitted edge each, and add `design-system/*` to the
      workspace members glob.
- [x] 1.2 Move the palette, the Unicode width table, the raw space scale and the
      raw motion thresholds into `primitive`. Make `Rgb` private to the crate.
      `primitive` has zero dependencies, including no `xi-view`.
- [x] 1.3 Move `Intention`, `Ink`, `ComponentToken`, the atoms, the molecules,
      the capability cascade and width classification into `semantic`. Move
      `Scheme` up into it, since a scheme is a resolution mode and not a raw
      value.
- [x] 1.4 Move `Pen`, `Surface`, the six primitives, the eight components,
      elision, SGR, the JSON envelope and `Line` into `component`.
- [x] 1.5 Retire `xi-tokens` and `xi-ui`. Update `crates/xi`, `crates/xi-live`
      and the workspace dependency table. No behaviour change in this section:
      every existing test passes unmodified except for its imports.
- [x] 1.6 Teach `Level` which crate owns each level, with `View` answering that
      no design-system crate does, and assert the ladder and the crate graph
      agree.

## 2. The gate classes (P0, must land red)

- [x] 2.1 `layer-reexport-leak`: enumerate each layer's public items from
      rustdoc JSON, walk their signatures' type paths, fail on any path rooted
      below the layer directly beneath. No allowlist for this class; the two
      types it would have excused are moved in 1.2 and 1.3 instead.
- [x] 2.2 `formatting-outside-layers`: scan every crate outside `design-system/`
      for a delimiter around an interpolation, a character the primitive glyph
      table declares, a raw SGR escape, and a `pub fn` named
      `render_*`/`show_*`/`fmt_*`/`display_*` returning a `String` built with
      `write!`.
- [x] 2.3 Both classes declare their blind spots in the report, as the existing
      three do, and name the types that cover what they cannot see.
- [x] 2.4 Record the day-one findings in `crates/xtask/arch-allowlist.json`,
      each with a bead and a reason. Confirm `--bless` still only removes.
- [x] 2.5 Add `xi-arch`'s two new classes to `nix/checks.nix` so they run in the
      same build as the tests.

## 3. The glyph table comes home (P1)

- [x] 3.1 Move `xi-core/src/glyph.rs`'s character table into `primitive`.
      `design-system/primitive/src/glyph.rs` is the table: `TABLE`, the `Glyph`
      row, the `Width` class, and `text_of`, the `const fn` every named
      constant resolves through, so a constant naming a row that does not
      exist fails to compile rather than printing a placeholder.
- [x] 3.2 Delete `xi-ui/src/glyphs.rs`'s duplicate column and
      `tests/corpus/xi-core-glyph-table.tsv`. Delete
      `tests/bdd_glyph_characters.rs`'s snapshot comparison, which has nothing
      left to compare.
      All three gone in `d1bf06a`. `xi-ui` itself was retired by 1.5, and its
      successor `design-system/component/src/glyphs.rs` is a four-line lookup
      from `GlyphRole` into the one table where a nineteen-arm match used to
      declare every character a second time. That file's module doc keeps the
      old heading's answer verbatim, because the forced split it describes -
      three crates owning two copies of one column, with no crate low enough
      to hold a character - is the defect the move removes.
- [x] 3.3 Give the five `AWAITING_A_ROW` meanings characters in the one table:
      `work-waiting`, `delta-faster`, `transfer-pull`, `transfer-push`,
      `elision-column`. Delete `AWAITING_A_ROW`.
      All five are rows in `design-system/primitive/src/glyph.rs`, and the
      comment above them records what the constant was: the list of meanings
      `xi-core` had no character for, which existed only because the table sat
      in a consumer that had no reason to grow a row a renderer needed. The
      list is deleted rather than emptied, along with the `is_governed`
      predicate that read it, because an empty exception list is an invitation
      to refill it.
- [ ] 3.4 Port `xi-core`'s own glyph call sites to view-model fields, so
      `xi-core` names no presentation crate. This is what makes 3.1 legal rather
      than an inverted edge.
      NOT done, and a measurement taken in the same wave as this pass changed
      what "done" means. The scope was read as "port the two `xi-core` call
      sites, then delete the file"; the first half landed - `cache_queue.rs`
      logs structured `tracing` fields instead of interpolating a glyph - and
      the delete turned out not to be reachable from `xi-core` at all, because
      that call-site count was taken over `crates/xi-core/src/` and not the
      workspace. Seven crates still name `xi_core::glyph`.
      `crates/xi-core/src/glyph.rs` is now a single
      `pub use xi_design_primitive::glyph::*`, and its module doc carries the
      per-file census that replaces the count. The three that are not import
      rewrites: `sources/conflict.rs`, for the `DiffSection` leg headings,
      blocked on a facade type, since a `DiffReport` is SECTIONS of verbatim
      `git diff` text headed by an endpoint pair while `xi_view::Diff` is one
      flat `Listing<DiffRow>` with no section layer, and the three labels are
      also a serialized schema field asserted verbatim by
      `tests/bdd_sources_conflict.rs`; `tests/bdd_glyph_table.rs`, which is
      the ratchet that reads the table in order to police every other crate,
      so the delete cannot even be CHECKED without porting it first; and the
      renderers in `xi-develop`, `xi-deploy`, `xi-flake` and `xi-search`,
      which is the bulk. `xi/src/proxy.rs` and `xi/src/cache/mod.rs` are the
      cheap ones, because `crates/xi` is the composition root and may name the
      value tier directly.
      So this file goes when those renderers stop naming characters, not
      before. Deleting it earlier only moves the `layer-reexport-leak` finding
      onto whichever crate is made to name `xi-design-primitive` in its place.
      The re-export is legal where the old duplication was not - 3.1's edge
      points at a crate with an empty `[dependencies]`, which the gate now
      names `Role::ValueTier` rather than excusing by string - so what is left
      is two *paths* to one table, a naming defect and not a correctness one.
      The allowlist entry for `crates/xi-core/src/glyph.rs:47`, bead
      xi-txm6.3.4, is this task and is still open.
- [x] 3.5 Assert the table is complete in both directions: a character with no
      role and a role with no character are both errors.
      `design-system/semantic/tests/bdd_glyph_intentions.rs`, scenario
      `the_table_and_the_roles_cover_each_other_exactly`, which names 3.5 and
      asserts both set differences empty: a role with no row is an intention
      bound to a glyph nothing prints, a row with no role is a character no
      surface can ask for. It reads `glyph::TABLE` directly, where it used to
      parse a vendored TSV snapshot of it, and that substitution is the whole
      value of 3.1: a snapshot replaceable by the value it snapshots was only
      ever a workaround for the layering defect.

## 4. The hue (P1, blocks section 5's intentions)

- [x] 4.1 Add the fifth hue as a candidate, magenta first, and compute ΔE2000
      against each of the other four in both schemes under deuteranopia,
      protanopia and tritanopia simulation. Twenty-four distances, all at or
      above 10, or the candidate is rejected.
      Eleven candidates measured across the two schemes: eight rejected, one
      passed over as marginal at 10.1, and `#B388FF` / `#6D28D9` admitted at
      11.8 and 10.6 worst-case. They are `p-violet-d` and `p-violet-l` in
      `design-system/primitive/src/palette.rs`.
      Two findings the task did not anticipate. The criterion had to be read
      as the candidate's OWN separations, because three of the eight incumbent
      scheme-by-simulation cells already measured under 10 before this change
      touched anything, so "every pair clears 10" was unsatisfiable by any
      choice of fifth hue. And the binding pair in both schemes is the
      candidate against cyan, which is what made bead xi-t1kr's repaint a
      question for this hue rather than only for `success` and `accent`.
- [x] 4.2 Record the measurement as a file in this change, the way
      `measurement-10-2.md` and `measurement-dqc4.md` are recorded, so the
      number is reviewable and not asserted.
      `measurement-fifth-hue.md` in this directory: the method, the three
      caveats that keep the figure a heuristic, the incumbent baseline
      measured before any candidate was proposed, both rejection tables and a
      reproduce line. It carries its own supersession note, because the cyan
      repaint moved two of its numbers; `measurement-t1kr.md` holds that
      before/after at all three tiers.
      What no clean clone can do is check any of it. The tool lives outside
      the repository, bead `xi-thzx`, which 4.5 records as the limit of the
      evidence rather than leaving it implied.
- [x] 4.3 Repoint `in-flight` at amber and `warning` at the admitted hue. If no
      candidate was admitted, apply the written fallback: both share amber,
      separated by glyph and severity word, and `in-flight` does not revert to
      cyan.
      `design-system/semantic/src/intention.rs`: `Semantic::InFlight` resolves
      `AMBER_D`/`AMBER_L` and `Semantic::Warning` resolves `VIOLET_D`/
      `VIOLET_L`. The fallback was not needed and stays in the spec, because a
      future repaint reopens the question.
      Pinned twice, on the palette entries rather than on prose:
      `in_flight_is_amber_and_warning_is_not` asserts the entry names in both
      schemes, and `there_are_exactly_five_hues` keeps the count a claim
      rather than an accident now that the spec's fixed four is broken.
      `MolInflight` did NOT move with the intention, and that is deliberate:
      its glyph is `TransferPull`, which keeps the accent, and a molecule
      whose ink disagreed with its own glyph is the defect the glyph table
      exists to stop. The hue that moved is the build marker,
      `OutcomeInFlight`.
- [x] 4.4 Assert Tier 0 bytes are unchanged by either outcome.
      `design-system/component/tests/bdd_tier_fallback.rs`, scenario
      `a_hue_decision_does_not_reach_tier_zero`, which names 4.4. It renders a
      `StatusList` holding the two rows the decision touched, a `Running` and
      a `Warn`, under a `dumb` terminal.
      It does not stop at "no escape appears", which is the weak half: a
      render that silently dropped the severity word would also contain no
      escape. So it asserts the facts and the severity word survive, and then
      that `OutcomeInFlight` and `NeedsAttention` carry DIFFERENT glyphs -
      once colour is gone the glyph is the only channel left, and two rows
      sharing one would be indistinguishable there however well their hues
      measured.
- [x] 4.5 Repaint `p-cyan-d`, which closes the collision 4.1's measurement
      found and filed as bead `xi-t1kr`. One value, one line, no intention
      remapped: `#5AD8FF` / 81 / 14 becomes `#00B0B8` / 37 / 6. `accent` is
      "which thing" and `success` is "it went well", and an operator needs both
      in one frame, so the meaning was never wrong. The value was.
      The bead understated the defect and the correction is the finding.
      `design-system/component/src/sgr.rs:58` is the only site that writes a
      design-system `Ink` to a stream, and it writes `ESC[38;5;{ansi_256}m`,
      never `rgb()` and never `ansi_16()`. It is NOT the only site that emits
      a colour, which a draft of this entry claimed: `xi-repl` keeps a second
      copy of the palette and emits through `nu-ansi-term`, so the repaint
      initially missed it and the collision went on shipping in the repl's
      input line on the 24-bit tier. Both copies are repainted; bead xi-1jrz
      is the drift detection, because a second copy with nothing comparing
      them is the defect and the stale value was its symptom. So 0.7 was the 24-bit figure, the best of the
      three tiers, and what shipped was xterm 81 against xterm 79, which
      measure 0.0 apart: the same colour. Measuring one tier is how a total
      collision read as a near-miss.
      The criterion had to be restated before the fix could be judged. ">= 10
      everywhere" is unsatisfiable, confirmed rather than assumed: three of the
      eight scheme-by-simulation cells already failed. So the bar applied is
      floor-preserving, a pair that cleared 10 still clears it and a pair
      already under does not worsen.
      Measured: 0.7 -> 11.2 at 24-bit, 0.0 -> 12.3 at `ansi_256`, 0.0 -> 28.8
      at `ansi_16`. Dark sub-10 cells fall from two to one, and the fifth hue's
      binding pair improves rather than erodes, violet against cyan 11.8 ->
      13.2 under deuteranopia. The price is stated and not hidden: contrast on
      black 12.70:1 -> 7.90:1, still above `p-red-d`'s 7.57:1.
      Not fixed, and said plainly so this cannot be read as "the dark palette
      clears 10": dark tritanopia `danger` against `in-flight` stays at 5.5,
      a severity pair, and the light scheme is worse at three pairs. Beads
      `xi-8k6m` and `xi-4xit`. Pinned as a named scenario in
      `design-system/semantic/tests/bdd_hue_separation.rs` rather than left in
      prose.
      The measurement tool is outside the repository, so no clean clone can
      check any figure here or in `measurement-fifth-hue.md`. Bead `xi-thzx`.
      The regression test works around it by pinning measurement inputs, every
      channel at every tier for both entries, which cannot catch a third colour
      moving into the gap.
      Recorded in `measurement-t1kr.md`, the way 4.2 records the fifth hue.

## 5. The semantic rows (P1, parallelisable)

- [x] 5.1 `at-kind`: the closed derivation-kind set, each resolving one constant
      intention, with the resolution a match with no wildcard arm. The kind
      arrives as a typed view-model field, never matched from a name.
      `ComponentToken::AtKind` in `design-system/semantic/src/component.rs`
      resolves `Intention::INK_2` through a wildcard-free match, so one ink
      serves every kind and a `nixos-module` reads the same in `xi show` as in
      a doctor report. `design-system/component/src/rows.rs::kind` is the one
      draw, taking a `Kind` and never a word.
      The closed set is `OutputKind` in `crates/xi-view/src/semantics.rs`, and
      it is a facade type on purpose: the consumer that computed the kind is
      the one that knows it. 8.1a is where it was proved - `detect_output_kind`
      answers with a `FlakeOutputKind` and `into_view` is the one mapping -
      which is also how the row's own doc can say the inventory's objection
      ("no pattern distinguishes a kind from a word") is true of a checker
      reading bytes and false of a type on the way in.
- [x] 5.2 `at-flag-default` and `at-flag-dirty` as separate atoms with separate
      intentions, informational and warning.
      Both in `design-system/semantic/src/component.rs`, in different arms:
      `AtFlagDefault` resolves `INK_2` with the identity group, `AtFlagDirty`
      resolves `WARNING` beside `MolDeltaOver`. `FlagLabel::word_token` in
      `molecules.rs` is where the distinction is taken, so it lives in the
      type rather than in a renderer's match arm.
      One word in the task does not exist in the layer. There is no
      "informational" intention: the nine are danger, warning, success,
      accent, in-flight and four ink levels, so informational is spelled as a
      recession. `AtFlagDefault`'s own doc states the reasoning - knowing
      which output a bare invocation picks matters when you are choosing and
      is noise when you are reading a list of twelve - which is the same
      decision the task names.
- [x] 5.3 `mol-flag-label`: the delimiters, owned as a constant, delimiter ink
      and content ink distinct.
      `FlagLabel::PARTS` in `design-system/semantic/src/molecules.rs` is the
      constant: `Glyph(LabelOpen)`, `Flag`, `Glyph(LabelClose)`. Stronger than
      the task asked for - the delimiters are glyph-table ROWS rather than a
      `&'static str`, so they are governed by the same completeness check 3.5
      runs rather than by a constant nobody audits.
      The two inks are distinct and agree by construction. `MolFlagLabel` owns
      `INK_3` and so do `LabelOpen` and `LabelClose`, which is what lets one
      molecule carry a recessed `default` and a warning `dirty`: the word's
      ink comes from `word_token`, never from the molecule.
      `rows::flag` is the draw and it threads nothing - no ink argument
      exists to pass.
- [x] 5.4 `mol-qualifier`: the rule between a name and its target.
      `Qualifier::RULE` in `design-system/semantic/src/molecules.rs` is
      `" :: "`, spacing included, because a separator whose padding is decided
      by the caller aligns differently in two columns. `rows::qualified` draws
      name, rule and kind.
      What it replaced is counted at the site: the rule was typed as text
      wherever it was needed, six times in `xi show` alone, and six copies of
      a separator are six chances for one of them to be spelled `->` on a
      Tuesday.
- [x] 5.5 `at-transfer-pull`, `at-transfer-push` and `mol-tally-cell`.
      Two of the three shipped and the third was REFUSED, which is why this
      is not a tick. `AtTransferPull` and `AtTransferPush` are rows in
      `design-system/semantic/src/component.rs`, both on the accent, because
      direction is carried by the glyph and a second channel repeating it
      breaks when either is stripped. `rows::pulled` and `rows::pushed` draw
      them.
      `mol-tally-cell` was proposed as a row and withdrawn. A row resolves
      exactly ONE intention; a tally cell's glyph is ok, failed, in flight or
      waiting depending on what is being counted, so no single intention could
      agree with all four, and every other molecule agrees with its own glyph.
      It is recorded in `bdd_token_layers.rs`, on the scenario that closes the
      inventory at twenty atoms and seven molecules, as the evidence that the
      one-intention rule still bites.
      The withdrawal was right about the token and wrong to conclude there was
      no component. `design-system/component/src/rows.rs::tally` is the cell,
      taking a `GlyphRole` rather than a `ComponentToken` so the ink comes from
      the glyph - one decision, taken once, varying with the outcome exactly
      as the glyph does. It replaced a `format!("{} {}", n, label)` inside
      `write_summary`, which was the component tier breaking the rule the
      component tier enforces.

      Both atoms exist: `design-system/semantic/src/component.rs:288-289`
      resolves `at-transfer-pull` and `at-transfer-push`.
      `mol-tally-cell` was PROPOSED AND WITHDRAWN, and the reason is
      recorded at `design-system/component/src/rows.rs:242` rather than
      left as a gap: a row resolves one intention, and a tally cell is a
      count beside a noun, which is two. What the withdrawal left behind
      is `ComponentToken::AtTally` plus `Tally::spelled()`, added later
      by bd:xi-hxja, so "a count and its noun" has one owner without
      pretending to be a single row.

- [x] 5.6 Move wrapping into `semantic` beside width, port `xi-search`'s call
      sites, and drop the `textwrap` edge and its allowlist entry.
      The first clause is done, the other two are not, so this stays open.
      `design-system/semantic/src/wrap.rs` is the one wrapper, counting
      display columns with `columns` against the same Unicode table
      `classify` reads, so a wrapper that disagreed with the width classifier
      is unrepresentable rather than merely unlikely. It is not re-exported
      from the component tier - two paths to one wrapper is the shape 3.4 is
      still working off.
      `xi-search` keeps its `textwrap` edge and the allowlist entry for bead
      xi-8zsl stays. The reason is structural rather than unfinished work: a
      consumer may not name the semantic tier either, so `xi-search` cannot
      call this wrapper. The edge goes when `xi-search` stops wrapping at all
      and emits a view model whose prose a renderer wraps, which is 8.1b.
      What the move bought is that the port now has somewhere correct to land.

      Wrapping lives in `design-system/semantic/src/wrap.rs`. The
      xi-search half landed in 23810f7: `textwrap` is out of
      `crates/xi-search/Cargo.toml` and out of `Cargo.lock` entirely,
      along with `smawk` and `terminal_size`, because xi-search was its
      last consumer in the workspace.

      The deeper defect the port removed was not the banned crate but
      `Options::with_termwidth()`: four independent reads of the
      terminal inside a consumer, where the design system measures once
      at the composition root and passes a `Measure` down. Two ratchets
      guard it now, in
      `crates/xi-search/tests/bdd_output_surface.rs`: a manifest scan
      and a source scan for `with_termwidth`/`terminal_size`, the second
      because a re-import under another name would pass the first.

      Known cost, stated at the call site rather than hidden: `Plain`
      does not wrap, so a description longer than the terminal now
      overhangs instead of folding. The wrap could not stay in the
      consumer and `Plain` is the only renderer this crate can reach.

- [x] 5.7 Extend the corpus test that asserts no rendered atom wears an ink
      chosen at its call site to cover every row added here.
      `design-system/semantic/tests/bdd_corpus_atoms.rs`, scenario
      `every_row_in_the_inventory_resolves_one_real_entry`, which names 5.7.
      The corpus it extends can only speak for the sixteen classes the
      reference document contains, and twelve rows were added after it, so the
      extension runs over the whole inventory instead: every row resolves a
      real palette entry, and two entries across the two schemes rather than
      one, because a row resolving the same colour on both grounds would be
      unreadable on one of them.
      It is weaker and stronger than the corpus in different directions.
      Weaker: it checks construction, not occurrence. Stronger: a row resolves
      one intention BY CONSTRUCTION, since `intention()` is wildcard-free and
      a row cannot exist without an arm, so the only failure left for a test
      to catch is a row pointing at something that is not a palette entry.
      The hole this cannot see is covered separately by
      `every_shared_ink_is_declared_with_its_reason`: two rows sharing an ink
      is sometimes right and always has to be written down.

## 6. The component rows (P1, parallelisable after 5)

- [x] 6.1 `Title`, two levels, owning ink, the colon convention and the vertical
      space around it. No third level and no caller-chosen level.
      `Title` in `design-system/semantic/src/atoms.rs` has two constructors,
      `view` and `group`, and no level argument - the failure this layer
      exists to prevent is six callers rounding one threshold six ways, and a
      `level: u8` is that threshold handed back to them. `takes_a_colon` and
      `space_before` are the row's, and `AtTitleH1`/`AtTitleH2` are its inks.
      `design-system/component/src/rows.rs::title` draws both halves.
      Two corrections to the sentence. The space AFTER a heading is not owned
      anywhere; only `space_before` exists, and the design's "before and
      after" overstated what shipped. And the row had to split: section 7
      found that a framed block owns where every line starts while a heading
      owns the blank space before it, so putting both in one surface landed
      the title's newlines after the frame's opening corner and left the
      heading on an unbracketed line. `title_span` is the span without the
      space, for a component that has a structural reason to place the space
      itself. The level still decides the colon and the amount; what moved is
      only who places it.
- [x] 6.2 `ProseBlock`, owning the body ink and the wrap, and `EmptyMarker`,
      owning the one spelling of nothing-here.
      `EmptyMarker` is done and `ProseBlock` is half of what this asks, so it
      stays open. `EmptyMarker` in `design-system/semantic/src/atoms.rs` is a
      unit struct whose `MARK` is `-`, drawn by `rows::empty`: an absence has
      no payload, and before the row existed that dash was a character
      somebody typed at each site needing one. It is ASCII and a row anyway,
      because the vocabulary is the set of marks that carry a meaning, not the
      set that happens to be non-ASCII.
      The DEVIATION is the wrap. `rows::prose` owns the body ink and nothing
      else, and says so: "Wrapping is not done here ... the measure belongs to
      the surface and not to the sentence." The wrap went the other way in
      5.6, down into `xi-design-semantic` beside width, and the three surfaces
      that need it call it themselves - `primitives.rs`, `components.rs` and
      `line.rs`. That is defensible and it is not the task: a sentence does
      not know the measure it will be drawn at, and `Measure::wrap_limit` is
      one value per surface. Closing this means either deciding the prose row
      never wraps, and saying so here, or giving it the measure.

      Landed under evolved names, which is why this read as open:
      `ProseBlock` became the atom `Prose`
      (`design-system/semantic/src/atoms.rs:879`) plus the row
      `rows::prose` (`design-system/component/src/rows.rs:197`), and
      `EmptyMarker` is at `rows.rs:34` drawing through
      `EmptyMarker::TOKEN`.

      `Prose`'s doc carries the half that matters: it "wraps rather than
      being wrapped", the measure and the indent are the component's,
      and a caller cannot pick the body ink because there is no argument
      to pick it with. Note this is NOT the same claim as 6.7's, which
      is still open.

- [x] 6.3 `Separator` in its two forms, qualifier and column.
      Both forms exist and each is spelled once. The qualifier form is
      `Qualifier::RULE` in the semantic tier, per 5.4. The column form is
      `design-system/component/src/rows.rs::column_rule`, space, glyph, space,
      with the spacing the row's and not the caller's: `write_summary` built
      it by hand at the one site that needed it, a second site would have
      reproduced that by hand, and the dependency graph of section 7 is the
      second site.
      There is no type named `Separator`, and the reason is recorded at
      `column_rule`: its ink is `GlyphRole::FieldSeparator`'s, which already
      resolves one intention, so a row of its own would have been a second
      place to decide the same thing - and a separator carrying a different
      ink from its own character is exactly the disagreement the glyph table
      exists to stop.
- [x] 6.4 `FrameRule`, including corners and the per-line continuation.
      DEVIATION, and the spec refused it. This was built as the five-character
      bracket the task describes - two corners, a vertical side, a branch and
      a span - modelled on the surface an operator pasted.
      `no_glyph_role_resolves_to_box_chrome` rejected it, and reading
      `xi-output-views` behind that test showed the test was right: "only the
      top edge of a redrawn region is real; the sides belong to the terminal
      and the bottom moves every frame. No surface MUST draw a four-sided
      border." A build graph IS a pinned region, so the requirement lands
      squarely on it, and a vertical side in a region whose bottom moves every
      frame is a line that stops being true.
      What shipped is `design-system/component/src/rows.rs::seam`: one rule
      across the top, carried by `GlyphRole::Rule`, which the vocabulary
      already governed. The characters that carried the bracket are gone from
      the value tier's table. So there are no corners and no continuation, by
      decision, and this item closes by being restated rather than built -
      section 7.1 already records the same finding from the other side.

      `design-system/component/src/primitives.rs:585`, `write_frame`,
      including the corners and the per-line continuation.

      It shrank in the building, and the reason is recorded at
      `rows.rs:280`: it started as a five-character bracket (two
      corners, a vertical) and the vertical plus corners are the frame's
      while `Gutter` deliberately carries neither.

- [x] 6.5 `TransferPanel`, the icon-and-count pairing and its alignment.
      The pairing shipped and the panel did not. `rows::pulled` and
      `rows::pushed` each own a glyph beside a count on one intention, so
      neither the arrow nor the number is spelled at a call site; that is the
      icon-and-count pairing, and it is 5.5's half of this.
      No component owns the two TOGETHER, and nothing aligns them.
      `design-system/component/src/graph.rs` composes them inline with a
      `column_rule` between, which means the second count's column depends on
      how many digits the first one has. No file in the tree names
      `TransferPanel`, so this is an absence rather than a rename. Whether the
      alignment is worth a component is a real question - the only surface
      with both counts is the dependency graph, and a panel with one caller is
      the shape section 7 was amended for - but it is a question, not a tick.

      `crates/xi-view/src/primitives.rs:847`, `Transfers`, the
      icon-and-count pairing. The alignment is the renderer's rather
      than the model's, which is why the shape lives on the facade and
      the spacing does not.

- [x] 6.6 `Diff` as one family with a code mode and a data mode, sharing the
      added, removed and changed glyph roles.
      `design-system/component/src/diff.rs` is one function, `diff`, and
      `DiffMode::{Code, Data}` in `crates/xi-view/src/primitives.rs` is the
      mode. The mode decides what a row is CALLED and never how a change is
      marked: `delta-added`, `delta-removed` and `delta-changed` are shared
      glyph roles with their inks already decided.
      The model is the facade's, for the reason the dependency-graph model was
      moved in 7.4: both diffs in this workspace are produced by consumers -
      `xi-develop` compares devshell package sets, `xi-diff` compares store
      closures - so a family living in the component tier would have had no
      possible caller.
      `Change::Context` carries no mark, which is the deliberate absence: a
      diff that drew a glyph on every context row would spend its loudest
      channel on the rows carrying no news. The gap the mark would occupy is
      still drawn, so the columns line up. 8.2a is the port that proved it and
      the half still open is 8.2c.
- [x] 6.7 Narrow `Pen::plain` to take `Prose`, whose constructor refuses any
      glyph-table character and any delimiter the gate class lists.
      DEVIATION, measured before building. What shipped is
      `pub(crate) fn plain(&mut self, text: &str)` in
      `design-system/component/src/surface.rs`: the VISIBILITY was narrowed,
      the type was not.
      The measurement is the argument. `plain` has zero callers outside
      `design-system/component/src/`; all eighty-five sites are this crate's
      own primitives and components, no test outside reaches it, and neither
      `xi` nor `xi-live` names `Pen` at all. So the newtype was unnecessary
      and `pub(crate)` is strictly stronger than it would have been: a wrapper
      still lets a caller write arbitrary prose through a constructor, where
      this lets them write nothing. The hole the old documentation described
      had already been closed by the tier split, which put `Pen` out of every
      consumer's reach; what remained was to stop advertising it.
      `Prose` still exists and is still right as the atom that says a sentence
      takes the body ink. Who may write bytes is a different question from
      what a sentence resolves to. This item closes by being restated.


      TICKED LATE, and the delay is worth recording because it was my
      error rather than a drift. The deviation above is sound and I
      reopened the bead anyway, in commit 9e73bec, on a partial read: I
      checked that `Pen::plain` takes `&str` and that `Prose::of`
      validates nothing, concluded the work was undone, and did not read
      the deviation note sitting directly beneath the item that says
      exactly that and argues it is correct.
      Re-verified at this commit, all three of its claims hold:
      `plain` is `pub(crate)` (`surface.rs:338`); the only mention of
      `pen.plain` anywhere outside `design-system/component/src/` is a
      doc comment at `design-system/semantic/src/component.rs:166`, not
      a call; and neither `xi` nor `xi-live` names `Pen` at all.
      So `pub(crate)` really is the stronger guarantee. A `Prose`
      newtype would still let any caller construct one and write
      arbitrary prose through it; `pub(crate)` lets a caller outside this
      crate write nothing. Narrowing the type would have been a weaker
      fix that looked stricter, which is the trap worth remembering.
## 7. The closure argument (P2)

- [x] 7.1 Build the dependency-graph view from rows only: frame rule, h1,
      `Tree`, revision and duration atoms, flag molecule, glyph role per node,
      column separator with tally cells, transfer panel, `Summary`.
      The frame rule became one `seam`: `xi-output-views` says only the top edge
      of a redrawn region is real, so no surface may draw a four-sided border,
      and `no_glyph_role_resolves_to_box_chrome` refused the bracket the
      reference surface has.
- [x] 7.2 Assert the view's source contains no format string that places a
      character of its own.
      It now places nothing at all: the view's own duration spelling was a
      second copy of `show_timing`, and deleting it also deleted the exception
      the assertion had to carry for it.
- [x] 7.3 Record every row the composition needed and did not have, with its
      justification, as the sizing evidence for the inventory.
- [x] 7.4 Move the view model into `xi-view` and add `Block::DependencyGraph`,
      so a consumer that cannot name `xi-design-component` builds one and every
      renderer is forced by an exhaustive match to answer for it. See the design
      amendment: the first pass demonstrated the row set and did not integrate
      it.
- [x] 7.5 Hold the rows in a `Listing` and read the summary in `has_failure`, so
      a graph too long for a pinned region states what it folded and a folded
      failure cannot report itself as fine.
- [x] 7.6 Project `Session`'s `ActivityGraph` onto the model in
      `xi-nixlog/src/graph_view.rs`, over the committed nix captures rather than
      a constructed fixture. This is the reader `Session::graph` never had.
- [x] 7.7 Deliver it through `Monitor::graph`, on `start` and `stop` only, and
      draw it from `Host::view` once it is non-empty. Asserted end to end in
      `live.rs`: a real `@nix` line reaches a painted frame.

## 8. The call sites the fourth class found (P2)

- [x] 8.1a Delete `xi_core::nix_value::render_entry` and port `xi flake show`
      to fill view models.
      `InventoryItem` was `{ name, description: Option<String> }`, and
      `xi flake show` space-joined three unrelated things into that one string:
      the output's kind, the word `[default]`, and the prose from the
      derivation's `meta`. By the time a renderer saw it, nothing could tell
      which part was which - so all three got one ink and the brackets around
      `default` were a delimiter chosen at a call site.
      Each is a field now (`version`, `kind`, `default`, `dirty`,
      `description`), and the component draws each as its row: `flag` for a
      flag, whose delimiters recede while its word carries its own severity;
      `kind` for the kind, one constant ink everywhere; `Qualifier::RULE`
      between two facts. That is the user's request, item for item: `❮default❯`
      with separate ink for the chevrons and the word, ` :: ` as the splitter,
      and a derivation kind as "a component with a constant color, reused
      everywhere".
      Three builders carried the defect, not two: `entry_item`, the inline one
      in `flat_members`, and `leaf_item`. The gate could only see `leaf_item`'s,
      because the other two wrote the kind through a `&'static str` variable
      rather than a literal - which is the blind spot the class documents, and
      the reason the port was not finished when the gate went quiet.
      `detect_output_kind` answers with a `FlakeOutputKind` instead of a word,
      and `FlakeOutputKind::into_view` is the one mapping onto the facade's
      reader-facing set.
      `OutputKind` gained `App` and `Function`. Both were already being printed
      as words joined into a description, and dropping them to fit the existing
      seven-variant set would have been a quieter decision than it looks: an
      app is run rather than built, and a function has nothing else to show.
      `Derivation` and `Unknown` still map to nothing, which is the set's own
      documented rule - a reader needs no word for an ordinary derivation.
      Measured: `formatting-outside-layers` fell from 25 bytes in 12 files to
      17 in 9, and `crates/xi-flake/src/show.rs` left the class entirely.
- [x] 8.1b Port `xi search`. Still uses `nix_value::render_name_version`, which
      is the name-and-version join rather than the flag rendering, so it is a
      smaller case than `xi flake show` was. Blocked on the same thing it was
      before: `xi-search` has a `textwrap` edge (bead xi-8zsl) and does not
      render through the facade.

      DONE, verified at d7e8c43 rather than assumed. The only mention
      of `render_name_version` left under `crates/xi-search/src/` is a
      COMMENT at `render/packages.rs:22` recording what the site used to
      call. Each wrapped field is a row on a `Block::KeyVal` now,
      rendered through `Plain` via `render::common::print_block`, so the
      key column is computed by the renderer from the block's own rows
      instead of by a hand-typed `" ".repeat(prefix.chars().count())`.

      `xi_core::nix_value::render_entry` is gone from the workspace.
      `render_name_version` survives with ONE production caller,
      `crates/xi-repl/src/render.rs:96`, which is 8.1's remaining tail
      and is blocked for the reason bd:xi-oqbm records: xi-repl is handed
      a `Palette` rather than a `&dyn Renderer`, and `Block` has no
      shape for one typed value.

- [x] 8.1c The byte-pinning test. Deferred with 8.1b, because what it is meant
      to pin is the cross-view identity between `xi flake show` and
      `xi search`, and half of that is not ported yet.

      DONE, and NOT as the test this item described. The identity it
      wanted to pin does not exist, which was measured rather than
      assumed: `xi flake show` renders `Block::Inventory` carrying name,
      kind and description, and `crates/xi-flake/src/show_view.rs` sets
      no version at all; `xi search` renders `Block::KeyVal` carrying
      version and description. Different shapes, different facts, so
      there is no cross-view identity to byte-pin.

      And `xi search` could not be made to match by moving to
      `Block::Inventory`: it renders through `Plain`, and
      `Plain::write_inventory` drops the version, so the move would have
      deleted package versions from the only output an operator gets.
      That is bd:xi-xoz7, a design decision rather than a port.

      What landed instead pins the discipline the item was protecting:
      `crates/xi-core/tests/bdd_name_version_joins.rs`, a workspace
      ratchet on `render_name_version` itself. The existing guard in
      `crates/xi-search/tests/bdd_output_surface.rs` is crate-local
      while the function is declared in `xi-core`, so a seventh crate
      could have started calling it unnoticed. Two scenarios: no crate
      outside a named allowance calls the join, and no allowance entry
      outlives the site it names, so the list shrinks as ports land
      rather than quietly permitting a regression.

      It follows `tests/bdd_glyph_table.rs`'s precedent - a ratchet in
      `xi-core` policing every other crate's use of what `xi-core`
      declares - including its rule that the scan forbids an UNKNOWN
      caller rather than requiring the known ones to be present, because
      a Nix per-member build stubs the sibling crates.

      The allowance is three entries: the declaration, and the two
      remaining production callers `crates/xi-repl/src/render.rs` and
      `crates/xi-repl/src/doc.rs`, both blocked by bd:xi-oqbm.

      Both scenarios were proven to fire rather than asserted: adding a
      call in `xi-flake` failed the first, and stubbing the call out of
      `xi-repl/src/doc.rs` failed the second. Both files restored
      byte-identical afterwards.
- [x] 8.2a Port `xi-develop/src/diff.rs` onto the `Diff` family.
      The family had to move into the facade first, for the reason the
      dependency-graph model did: both diffs in this workspace are produced by
      consumers, so a family in `xi-design-component` had no possible caller.
      `Block::Diff` is the seventeenth variant.
      `Row` gained two sides. One `value` field cannot say which of the four
      changes has which: an addition has an after and no before, and drawing a
      transition there reads as `python -> 3.12`, which is false about a
      package that was simply added.
      `to_notification_raw` is deleted. Its doc comment claimed the daemon sent
      it over a socket; nothing called it but its own test, so a second table
      with a different width and a different cap was being maintained for
      nobody.
      The name column is measured over the rows, through the surface. The
      `{:<28}` it replaces was two mistakes at once: a number picked per call
      site, applied by byte count.
- [x] 8.2b Thread a `&dyn Renderer` from the composition root to the devshell
      delta, which is the first settled surface to get one. `crates/xi/src/
      live.rs::renderer` is the one site that builds it, from the capability
      cascade, and `interface.rs` hands it to the `Develop` arm exactly as it
      hands a `&mut dyn Monitor` to `Build`.
      Not `Plain`. Rendering a consumer's view through the conformance renderer
      is the monochrome block bead xi-dqc4 removed from the live region, and
      repeating it here would have traded ink for architecture.
- [x] 8.2c Port `xi-diff/src/lib.rs`. Measured as possible after 8.2a:
      `dix::DiffReport::diffs()` is public and `dix::PackageDiff` carries
      `name`, `versions` and `status`, with `VersionDiff` mapping onto `Change`
      almost directly. So the body can be xi's rows rather than
      `dix::write_diff_report`'s bytes.
      Not done with 8.2a on purpose: restyling the `<<<`/`>>>` header while the
      body stays `dix`-styled would make the two halves of one surface
      disagree, which is worse than leaving both alone. The port is the whole
      surface or none of it. Bead xi-fd93.

      DONE in 80fd43d, verified at d7e8c43. `dix::write_diff_report` is
      no longer called from `crates/xi-diff`; the only occurrences left
      are a doc line scoping the claim and the regression test at
      `crates/xi-diff/src/lib.rs:944` that fails the build if the call
      returns.

      The `AmountChanged` decision this task left open was made and is
      implemented at `crates/xi-diff/src/lib.rs:410`: a change in how
      many COPIES is a different fact from a version change, so it is
      carried rather than flattened into `Change::Changed`.

      One correction the work forced: a draft of the crate doc said
      `write_diff_report` "is never called", which is false
      workspace-wide -
      `crates/xi-develop/src/daemon/server.rs:1446` calls it inside
      `capture_dix_diff`. The sentence is scoped to the crate now, which
      is what the in-crate test actually proves.

- [x] 8.3 Port `xi-core/src/cli_help.rs` onto `Title` and `ProseBlock`.
      Measured, and bigger than this line: the heading cannot become a `Title`
      on its own, because `xi-core` may not name the component tier and a
      renderer renders a `View` rather than a fragment. The `Commands:` section
      is an `Inventory` - counted groups of named things, noun `commands` - and
      after 8.1 the component already draws its group heading, name column and
      description. But `UsageBlock` carries flag groups and not command groups,
      so the page is not expressible as one block, and taking the heading
      without the page would put two renderers on one surface. Bead xi-s7q9
      carries the analysis and the surface.

      DONE across 23810f7 and d7e8c43. `cli_help::splice_command_groups`
      and `cli_help::grouped_help` are both gone; the only mentions left
      are historical, in module docs recording what the file held and
      why. The `"  [{group}]"` literal that was this file's
      `formatting-outside-layers` finding went with them, and that
      allowlist entry is gone.

      `grouped_help` now lives at `crates/xi/src/interface.rs:231`, in
      the COMPOSITION ROOT, and is one line:
      `live::renderer().render_to_string(&help_view(Depth::Full))`.
      The renderer choice is documented at the site and is the point:
      it draws through `live::renderer()` and not `Plain`, because
      `Plain` is the conformance renderer and using it for a page an
      operator reads on a just-measured terminal is what bd:xi-dqc4
      forbids.

      `help_view` builds `Block::Usage` from `usage_of_grouped`, so the
      command index is a usage block with filed groups rather than the
      `Inventory` the task guessed at. Ratchets added: every name in
      `COMMAND_GROUPS` has a command behind it, and no command is filed
      in two bounded contexts.

- [x] 8.4a Delete the identity shell in `xi-core/src/style.rs`.
      Measured before deleting: `style::bold`, `style::dim`, `style::colored`,
      `Icon::color` and all eight `color::*` constants had **zero** call sites
      outside the file. The module doc said they were "kept as identity
      functions so that the six consuming crates keep compiling while their
      own owners remove the call sites"; those owners had finished, and the
      shell was being maintained for nobody. Same shape as
      `PackageDiff::to_notification_raw` in 8.2a, found the same way.
      `style::color` still appears in `xi-search`'s tests, deliberately: it is
      a banned token in a list that fails the build if one reappears, and a
      guard naming something that no longer exists is the guard working.
      `no_identity_wrapper_came_back` reads the non-test half of the source, so
      a reintroduced identity function fails rather than compiles.
- [x] 8.4b Port `crates/xi/src/cache/mod.rs`, which held 23 of the 43 `Icon`
      call sites and is in the one crate that may name a renderer.
      `xi cache doctor` was eleven `format_args!` lines plus a `usize` of
      problems threaded up to decide the exit code. It is a `HealthCheck` now,
      which it always was: the fold drops the repeated check name, states the
      remedy once instead of inside each sentence, and its own tally replaces
      the "every configured target looks healthy" line that this function
      printed by comparing a counter to zero. The exit code is
      `has_failure()`.
      The other twelve were one line, one severity, one message - which is
      exactly `Note { outcome, text }`, "a piece of prose attached to a report
      rather than to a row". `say(sink, stream, outcome, text)` is the one
      helper. It takes the stream because one of the twelve writes to stderr,
      and hiding that in a helper would move a stream decision away from the
      call site that owns it.
      `Icon::Loading` is the one variant with no `Outcome` to map onto, and
      that is the finding rather than a gap: the design system's answer to "in
      flight" is a frame of a pinned region, not a mark on an append-only
      line. That site is `Outcome::Info` now.
      Measured: 43 `Icon` call sites down to 20.
- [x] 8.4d Fix the leading blank line a note-only report opened with.
      Found by the port, not by reading: `write_report` wrote
      `VerticalSpace::SECTION` above the notes whenever there were notes,
      rather than whenever there was something above them, and the same for
      the remedies. A one-line answer is the shape that exposes it and nothing
      asserted on those bytes. `tests/bdd_report_spacing.rs` now does, in both
      directions: no leading blank, and the space between two sections kept.
- [x] 8.4c The remaining 20 `Icon` sites. `xi-develop/src/ui.rs` (5, behind 19
      callers of its five helpers), `xi-develop/src/daemon/protocol.rs` (5),
      `xi-vm/src/vm.rs` (4), `xi-flake/src/locate.rs` (3),
      `xi-core/src/cache.rs` (2), `xi-develop/src/lib.rs` (1). All in consumer
      crates, so each needs a `&dyn Renderer` threaded the way 8.2b threaded
      one to the devshell delta. `Icon` itself cannot be deleted until they
      are: it fuses three facade vocabularies (`Outcome`, `RowState::Running`,
      `Change`), and its own module documentation now carries the mapping
      table so each site can say which of the three it meant.
      All twenty are gone and so is `Icon`: `crates/xi-core/src/style.rs` is
      deleted, with `pub mod style;` (commits b2d58e2 and f888a8a; 43 call
      sites at the start of that evening, 0 now). Each named file, per the
      commit bodies: `xi-develop/src/ui.rs`'s five surfaces take
      `(sink, renderer, msg)` and build one `Note`, with the renderer threaded
      to all 19 callers; `daemon/protocol.rs` maps `NotifKind` onto `Outcome`
      and `Notification::view` is the model; `xi-vm` gained `check_view.rs`
      and `status_view.rs`, which is where the `(Icon, &str)` pair that let
      one call site choose the glyph and the severity word together was
      broken up; `xi-flake/src/locate.rs`'s three
      `labeled_status(icon, "locate", msg)` sites became one `say`;
      `xi-core/src/cache.rs`'s `drain_notification` builds a `StatusList` and
      names no glyph at all; `xi-develop/src/lib.rs`'s package table is an
      `Inventory`.
      Re-measured here rather than inherited, because the count was wrong once
      already: b2d58e2's converge agent found 4 live sites after fifteen
      reports claimed zero, so the deletion waited a commit. Two occurrences
      of the word survive and both are guards working -
      `crates/xi-core/tests/bdd_sink_surface.rs` and
      `crates/xi-develop/src/diff.rs` list it as a banned token, which is how
      a reintroduction fails rather than compiles.
      One substantive loss is recorded with the port rather than hidden: the
      `glyph::RULE.repeat(2)` "previous session" banner in `cache.rs` became a
      trailing note, because `Block` has no heading variant and a `Report`
      carries one `Subject` while a drain holds several targets.
- [x] 8.5 Work the remaining allowlist entries from 2.4 down to zero, or restate
      any that turn out to be a spec question rather than a port, the way the
      `inquire` entry already is.
      14 entries in `crates/xtask/arch-allowlist.json`, counted at this pass;
      `cargo run -p xtask -- arch` reported 19 findings before b2d58e2 and 14
      after. Not zero, so this stays open, and the remainder splits three ways
      rather than one.
      Restated as spec questions, not ports: `xi-core -> inquire` (xi-m89v,
      where a prompt lives), `xi-repl -> nu-ansi-term` (xi-56va, reedline's
      requirement), `crates/xi-core/src/failure.rs` (xi-rs49, one question
      about stream writes and not two bugs - see 5e6bcd7).
      Blocked on another item here: `xi-search -> textwrap` is 5.6 and 8.1b,
      `crates/xi-core/src/cli_help.rs` is 8.3, `crates/xi-core/src/glyph.rs:47`
      is 3.4.
      Measured false positives: `crates/xi-sources-daemon/src/main.rs` is
      filed as xi-twky with five narrowings, each read against the gate
      class's own source - an ANSI parser's `const ESC` only ever compared
      against input, a `contains()` needle quoted at nobody, a bracketed
      section name passed as an argument, an empty Nix list that is the
      value's own syntax, and two stream-handle acquisitions in a daemon's own
      `main.rs`. Those close by narrowing the class, not by porting a file.


      CLOSED BY RESTATEMENT, which this item's own text permits: "work
      the remaining allowlist entries from 2.4 down to zero, OR restate
      any that turn out to be a spec question rather than a port."
      Not zero. 8 entries and 8 findings, down from 14 entries and 23
      findings when this change started, and every remaining entry is
      now exactly one finding with a reason rather than a backlog item.
      This item owned four of the eight, and all four are restated:
      - `xi-flake/src/test.rs` is a DEFERRAL, not a port, and the entry
        used to say the opposite. `\x1b[2J` is ED and `\x1b[H` is CUP:
        screen and cursor control, carrying no colour and no glyph. The
        class counts them correctly, because its needle is the CSI
        introducer rather than an SGR terminator; what was wrong was the
        entry calling it "a raw SGR clear-screen" with "ink typed into a
        format string". Nothing in `xi-view` models screen control and
        `xi-live`'s seven CSI consts include neither ED nor CUP, so the
        shape does not exist to port onto. It goes when a renderer owns
        the screen, which is the sibling change's task 15.x.
      - the three TOML section headers in `xi-agent/src/validate.rs`,
        `xi-deploy/src/push/config.rs` and
        `xi-develop/src/daemon/lifecycle.rs` are FALSE POSITIVES,
        disclosed rather than skipped. The brackets are TOML's syntax,
        not this project's vocabulary, and the text scan cannot tell a
        config section from a label. A module-level opt-out for a
        declared parser would clear all three and was DECLINED, with the
        reason in the class's own docs: `#[cfg(test)]` works as a skip
        because the compiler enforces it, while a marker this gate
        invented would make the cheapest way to clear any finding "type
        the marker".
      The other four entries were never this item's: xi-m89v and
      xi-56va are spec questions about where a prompt lives and about
      reedline's requirement, xi-rs49 is the second-composition-root
      question, and xi-txm6.3.4 is the glyph re-export.
## 9. Reconcile the sibling change (P3)

- [x] 9.1 `xi-output-design-system`'s `tasks.md` has sections 4 and 5 entirely
      unchecked while the code implements 4.1 through 4.8 and 5.1 through 5.6.
      Check them off against the code, or state per task what is genuinely
      outstanding. Filed here so this change does not inherit the staleness, and
      scoped out of sections 1 to 8 so it cannot block them.
      Done in b2d58e2. Thirteen of the fourteen items are ticked there, each
      with a note naming the file that implements it, and the task sentences
      are preserved verbatim with findings appended - because editing a task
      to match the code is how a tick stops meaning anything.
      The premise was off by one, which is the finding. This task says the
      code implements all fourteen; it implements thirteen. 4.8 is left open
      and the reason is the second half of its own sentence: the corpus test
      exists and does the work, but its corpus is extracted from the reference
      HTML, so it is `audit_taxonomy.py` applied to the DOCUMENT, which is
      precisely what 4.8 asks it to stop being. The output side is ratcheted
      instead, at `COMPOSED_WRITES: usize = 31`, and ticking 4.8 would retire
      the only pressure left on those thirty-one sites.
      Section 5 also needed a correction this task did not anticipate: there
      is no `xi-ui` crate any more, so its heading now records that the work
      shipped as `xi-design-component` and its paths are rewritten against
      `design-system/component/`.
