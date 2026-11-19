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

- [ ] 3.1 Move `xi-core/src/glyph.rs`'s character table into `primitive`.
- [ ] 3.2 Delete `xi-ui/src/glyphs.rs`'s duplicate column and
      `tests/corpus/xi-core-glyph-table.tsv`. Delete
      `tests/bdd_glyph_characters.rs`'s snapshot comparison, which has nothing
      left to compare.
- [ ] 3.3 Give the five `AWAITING_A_ROW` meanings characters in the one table:
      `work-waiting`, `delta-faster`, `transfer-pull`, `transfer-push`,
      `elision-column`. Delete `AWAITING_A_ROW`.
- [ ] 3.4 Port `xi-core`'s own glyph call sites to view-model fields, so
      `xi-core` names no presentation crate. This is what makes 3.1 legal rather
      than an inverted edge.
- [ ] 3.5 Assert the table is complete in both directions: a character with no
      role and a role with no character are both errors.

## 4. The hue (P1, blocks section 5's intentions)

- [ ] 4.1 Add the fifth hue as a candidate, magenta first, and compute ΔE2000
      against each of the other four in both schemes under deuteranopia,
      protanopia and tritanopia simulation. Twenty-four distances, all at or
      above 10, or the candidate is rejected.
- [ ] 4.2 Record the measurement as a file in this change, the way
      `measurement-10-2.md` and `measurement-dqc4.md` are recorded, so the
      number is reviewable and not asserted.
- [ ] 4.3 Repoint `in-flight` at amber and `warning` at the admitted hue. If no
      candidate was admitted, apply the written fallback: both share amber,
      separated by glyph and severity word, and `in-flight` does not revert to
      cyan.
- [ ] 4.4 Assert Tier 0 bytes are unchanged by either outcome.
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

- [ ] 5.1 `at-kind`: the closed derivation-kind set, each resolving one constant
      intention, with the resolution a match with no wildcard arm. The kind
      arrives as a typed view-model field, never matched from a name.
- [ ] 5.2 `at-flag-default` and `at-flag-dirty` as separate atoms with separate
      intentions, informational and warning.
- [ ] 5.3 `mol-flag-label`: the delimiters, owned as a constant, delimiter ink
      and content ink distinct.
- [ ] 5.4 `mol-qualifier`: the rule between a name and its target.
- [ ] 5.5 `at-transfer-pull`, `at-transfer-push` and `mol-tally-cell`.
- [ ] 5.6 Move wrapping into `semantic` beside width, port `xi-search`'s call
      sites, and drop the `textwrap` edge and its allowlist entry.
- [ ] 5.7 Extend the corpus test that asserts no rendered atom wears an ink
      chosen at its call site to cover every row added here.

## 6. The component rows (P1, parallelisable after 5)

- [ ] 6.1 `Title`, two levels, owning ink, the colon convention and the vertical
      space around it. No third level and no caller-chosen level.
- [ ] 6.2 `ProseBlock`, owning the body ink and the wrap, and `EmptyMarker`,
      owning the one spelling of nothing-here.
- [ ] 6.3 `Separator` in its two forms, qualifier and column.
- [ ] 6.4 `FrameRule`, including corners and the per-line continuation.
- [ ] 6.5 `TransferPanel`, the icon-and-count pairing and its alignment.
- [ ] 6.6 `Diff` as one family with a code mode and a data mode, sharing the
      added, removed and changed glyph roles.
- [ ] 6.7 Narrow `Pen::plain` to take `Prose`, whose constructor refuses any
      glyph-table character and any delimiter the gate class lists.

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
- [ ] 8.1b Port `xi search`. Still uses `nix_value::render_name_version`, which
      is the name-and-version join rather than the flag rendering, so it is a
      smaller case than `xi flake show` was. Blocked on the same thing it was
      before: `xi-search` has a `textwrap` edge (bead xi-8zsl) and does not
      render through the facade.
- [ ] 8.1c The byte-pinning test. Deferred with 8.1b, because what it is meant
      to pin is the cross-view identity between `xi flake show` and
      `xi search`, and half of that is not ported yet.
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
- [ ] 8.2c Port `xi-diff/src/lib.rs`. Measured as possible after 8.2a:
      `dix::DiffReport::diffs()` is public and `dix::PackageDiff` carries
      `name`, `versions` and `status`, with `VersionDiff` mapping onto `Change`
      almost directly. So the body can be xi's rows rather than
      `dix::write_diff_report`'s bytes.
      Not done with 8.2a on purpose: restyling the `<<<`/`>>>` header while the
      body stays `dix`-styled would make the two halves of one surface
      disagree, which is worse than leaving both alone. The port is the whole
      surface or none of it. Bead xi-fd93.
- [ ] 8.3 Port `xi-core/src/cli_help.rs` onto `Title` and `ProseBlock`.
      Measured, and bigger than this line: the heading cannot become a `Title`
      on its own, because `xi-core` may not name the component tier and a
      renderer renders a `View` rather than a fragment. The `Commands:` section
      is an `Inventory` - counted groups of named things, noun `commands` - and
      after 8.1 the component already draws its group heading, name column and
      description. But `UsageBlock` carries flag groups and not command groups,
      so the page is not expressible as one block, and taking the heading
      without the page would put two renderers on one surface. Bead xi-s7q9
      carries the analysis and the surface.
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
- [ ] 8.4c The remaining 20 `Icon` sites. `xi-develop/src/ui.rs` (5, behind 19
      callers of its five helpers), `xi-develop/src/daemon/protocol.rs` (5),
      `xi-vm/src/vm.rs` (4), `xi-flake/src/locate.rs` (3),
      `xi-core/src/cache.rs` (2), `xi-develop/src/lib.rs` (1). All in consumer
      crates, so each needs a `&dyn Renderer` threaded the way 8.2b threaded
      one to the devshell delta. `Icon` itself cannot be deleted until they
      are: it fuses three facade vocabularies (`Outcome`, `RowState::Running`,
      `Change`), and its own module documentation now carries the mapping
      table so each site can say which of the three it meant.
- [ ] 8.5 Work the remaining allowlist entries from 2.4 down to zero, or restate
      any that turn out to be a spec question rather than a port, the way the
      `inquire` entry already is.

## 9. Reconcile the sibling change (P3)

- [ ] 9.1 `xi-output-design-system`'s `tasks.md` has sections 4 and 5 entirely
      unchecked while the code implements 4.1 through 4.8 and 5.1 through 5.6.
      Check them off against the code, or state per task what is genuinely
      outstanding. Filed here so this change does not inherit the staleness, and
      scoped out of sections 1 to 8 so it cannot block them.
