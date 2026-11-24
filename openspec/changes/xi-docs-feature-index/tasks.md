# Tasks: xi-docs-feature-index

Seven steps. The ordering carries one non-obvious decision worth reading before
the list: **the nav and its completeness check land against the current layout,
before a single file moves.**

The temptation is to move first and fix the nav after, because the move is the
visible part. That gets the risk backwards. An 18-file move's most likely
residue is a nav entry nobody retargeted, and that is exactly the class of
defect the check catches. Landing the check first means it is armed while the
move happens, and it also fixes the `adr/` omission on its own, which proves the
check works against a real defect rather than a synthetic one.

Nothing here rewrites a page body. A page that is wrong today is wrong in its
new directory, and that is deliberate.

## 0. Enumerate the inbound citations (P1, blocks step 3)

- [x] 0.1 Record every citation of a `docs/guides/*` path from outside `docs/`
      as `measurement-inbound-citations.md` in this change folder: path, citing
      site as `file:line`, and which of three kinds it is. The kinds matter more
      than the count. **Prose** (a doc comment) breaks nothing when stale.
      **Assertion** (a string a test compares) fails the suite, so it is caught.
      **Operator-facing** (a string printed in a diagnostic) has neither a
      compiler nor a test holding it true, so it goes stale in silence and sends
      a person to a 404.
- [x] 0.2 Confirm the operator-facing set is exactly
      `crates/xi-vm/src/vm.rs:127` and `crates/xi-vm/src/list_view.rs:134`, both
      naming `docs/guides/vm.md`. If a third exists, it is found here rather
      than after the move, because after the move there is nothing left to grep
      for.
- [x] 0.3 Confirm no citation targets a `docs/reference/*`, `docs/explanation/*`
      or `docs/adr/*` path that this change would move. It should not, since
      those buckets do not subdivide. This task exists to make that a verified
      fact rather than a design intention, because six sites in
      `crates/nix-facts` depend on it and three of them are assertions.

## 1. Authored nav and its completeness check, current layout (P1, blocks step 3)

- [x] 1.1 Write `docs/SUMMARY.md` by hand against the layout **as it stands
      today**, enumerating all 32 pages including
      `docs/adr/0001-three-crates-for-nix-state.md`. One file, no moves yet.
- [x] 1.2 `nix/docs.nix`: delete the synthesis block at `:32` to `:53` and copy
      the committed `docs/SUMMARY.md` into `$out/src/` instead. The hardcoded
      `for section in tutorials guides reference explanation` list goes with it;
      that literal is the direct cause of the `adr/` omission, and a loop over
      four names cannot report the fifth it never heard of.
- [x] 1.3 Add the completeness check as its own derivation: compute the set of
      `*.md` files under `docs/`, compute the set of paths `SUMMARY.md` links,
      fail on a non-empty difference **in either direction**, and name the
      offending paths. Both directions are required and only one is covered by
      mdBook: it reports a dangling link, and silently drops a file that nothing
      links.
- [x] 1.4 Falsify the check twice, since a gate that has never failed is a gate
      nobody has tested. Delete one `SUMMARY.md` line and confirm the build
      fails naming that page. Point one entry at a nonexistent path and confirm
      the build fails naming the dangling entry. Record both outputs in the task
      note; revert.
- [x] 1.5 Build the book and confirm
      `docs/adr/0001-three-crates-for-nix-state.md` now has a heading in the
      published output. This closes defect 2 from the proposal on its own,
      before any file has moved, and it is the evidence that the check is worth
      the two-edits-per-new-page cost the design accepts.

## 2. `by-feature.md`, the coverage matrix (P1, independent of the move)

- [x] 2.1 Add `docs/by-feature.md`: one row per leaf of `TO_IMPROVE_DOC.md`,
      three columns (Feature, Where it is documented, State). Leaves are quoted
      verbatim from that file so the derivation can be checked against its
      input.
- [x] 2.2 Fill the nine uncovered rows the proposal's corrected table
      enumerates. Five are `no page`: DX repl, debugger, DX errors outputs,
      colored animated styles, DX builder with facts. Three are reference or
      incidental coverage with no how-to: agentic interfacing, github auth,
      gitops daemon. One is a planned page that does not exist: CI publishing.
      Use that table, not the first draft, which had nine rows of which five
      were wrong and is kept in the proposal under CORRECTION so the error is
      not re-made from memory. Every partial row states **what** is missing in
      prose. A bare "partial" cannot be acted on, which is the only reason the
      column is not two values.
- [x] 2.3 Keep the word "implemented" and its synonyms out of the State column,
      and add a line at the top of the file pointing a reader asking that
      question at the `xi-spec-status-traceability` report.
      `guides/develop/ci.md` documents `--backend nix-fast-build` accurately,
      that backend is implemented at `crates/xi-flake/src/lib.rs:1653`, and
      `xi ci` runs in none of xi's own workflows. All three hold at once, and a
      single column that tried to say so would have to lie about two.
- [x] 2.4 Link `by-feature.md` from `docs/README.md` as the second entry point,
      next to the Diataxis explanation, and add it to `SUMMARY.md`. Two axes,
      two doors, stated as such rather than left for a reader to discover.

## 3. The move (P1, blocked by steps 0 and 1)

- [x] 3.1 Create `docs/guides/{install,explore,deploy,repeat,develop}/` and
      `git mv` the 18 pages per the proposal's mapping table. `build/` and
      `debug/` are **not** created: both verbs have zero pages, and an empty nav
      heading is a worse lie than the honest `no page` rows step 2 wrote.
- [x] 3.2 Retarget the 11 intra-docs links that point at `../guides/*`: 4 to
      `module-setup.md`, 3 to `multi-flake-development.md`, and one each to
      `vm.md`, `run-and-locate.md`, `remote-build.md`, `nixos.md`. Links between
      two pages that both moved into the same directory become same-directory
      links and must be checked, not assumed.
- [x] 3.3 Update the four `crates/xi-vm/` literals to
      `docs/guides/develop/vm.md`, then
      `grep -rn 'docs/guides/vm.md' crates/ modules/ nix/` and require zero
      hits. The grep is the verification, not the build: two of those four
      strings are printed to an operator and no test asserts on them, so a
      passing suite proves nothing about them.
- [x] 3.4 Rebuild the guides table in `docs/README.md` from the new layout,
      grouped by feature directory, **and add the `vm.md` row it has never
      had**. That omission is defect 1 from the proposal: the page is 125 lines,
      is linked from two other pages, and the index lists 17 of 18.
- [x] 3.5 Retarget `docs/SUMMARY.md` to the new paths, ordering each feature
      directory by the reader's path rather than alphabetically, per the
      design's ordering section. Confirm the step 1.3 check passes; it is the
      thing standing between this move and a dropped page.

## 4. Citations in pending openspec changes (P2, after step 3)

- [x] 4.1 `openspec/changes/nixos-wrap-nix-nh-compat/{design.md,tasks.md}` cite
      `docs/guides/nix-proxy.md:21` and `docs/guides/module-setup.md:61`. Both
      files move, so both references become wrong. Update the paths and re-check
      the line numbers, which this change does not alter but the edits in that
      change will.
- [x] 4.2 Leave the citations of `docs/reference/module-options.md:28,30`,
      `docs/reference/cli.md:537` and `docs/explanation/xi-spec.md:61` untouched
      and say so in the task note. Those buckets do not move, which is the whole
      point of confining subdivision to `guides/`, and a future reader should
      find that recorded rather than wonder whether they were missed.

## 5. The Diataxis boundary audit (P2, blocks nothing)

- [x] 5.1 Read `docs/guides/develop/formatting-and-testing.md` (251 lines)
      against the four-type test and report whether it mixes how-to with
      reference. **Report only.** This change moves pages between feature
      directories, never between buckets, and a reclassification is a separate
      change with its own inbound-link cost.
- [x] 5.2 Same for `docs/reference/cli.md` (694 lines), which is cited by eight
      intra-docs links and by a pending openspec change at `:537`, so a split
      there is expensive and must be proposed rather than performed.
- [x] 5.3 If either audit finds mixing, file it as a bead with the measured
      evidence. Do not act on it in this change.

## 6. File the gaps (P1, after step 2)

- [x] 6.1 One bead per `no page` row from `by-feature.md`, each linked as
      blocked by the change that ships the feature where one exists (`xi-repl`
      for the repl page, `xi-flake-doctor-checks` for `doctor`). A how-to for an
      unshipped feature is the exact failure `xi-spec-status-traceability`
      exists to prevent, so these beads wait on their feature rather than on an
      author.
- [x] 6.2 One bead to delete `TO_IMPROVE_DOC.md` once `by-feature.md` has been
      reviewed against it. Not now: it is the input to the matrix, and deleting
      it in the same change that derives from it removes the ability to check
      the derivation.

## 7. Gates (P1)

- [x] 7.1 `nix build .#checks.x86_64-linux.lint-vale` passes. Vale runs over
      `**/*.md` on every PR, so 18 moved files and two new ones are 20 new
      chances for it to object.
- [x] 7.2 `nix build .#legacyPackages.x86_64-linux.docs` passes with the
      completeness check armed, and the built book contains all 33 pages (the 32
      that exist today, plus `by-feature.md`).

## Plan drift, recorded rather than silently absorbed

Four things diverged from the plan above. Each is recorded here because a later
bead decomposes against this file.

### 1. The move happened before the check ran green, not after

The ordering argument at the top of this file is still the right one, and it was
not followed. `by-feature.md` (step 2) was written against post-move paths, and
`docs/SUMMARY.md` links `by-feature.md`, so the step 1.3 check could not pass
until the pages had moved. Step 3 therefore ran before step 1 went green.

What the ordering was protecting was not lost: the check was armed before the 11
links, the 4 Rust literals, and the pending-change citations were touched, which
is where residue actually hides. And step 1.4's first falsification reproduces
the exact `adr/` defect as a build failure, so the check is still evidenced
against a real defect rather than a synthetic one.

The lesson for the next reorg: a coverage matrix written against the target
layout forces the move earlier than the plan wants. Write the matrix against the
current layout, or accept this reordering deliberately.

### 2. The check lives in `nix/checks.nix`, not `nix/docs.nix`

Task 1.3 said "its own derivation" and the obvious home looked like
`nix/docs.nix`, beside the book build. That was wrong and the build said so:
`nix eval .#checks.x86_64-linux` did not list `docs-nav` after it was added
there.

`nix/docs.nix` is inside the `docs` flake partition (`nix/default.nix` sets
`partitions.docs` and imports it there), and only
`partitionedAttrs.legacyPackages` is partitioned. A check declared in that
partition is never exposed and never runs. Moving all of `checks` into the
partition would have dragged the doc-only inputs into every check, so the check
moved instead.

The check also takes a deliberately narrow `lib.fileset` over `docs/` alone, so
a code change does not rebuild it.

### 3. Added to scope: the Vale vocabulary, which was already failing

Task 7.1 asked for `lint-vale` to pass. It did not pass before this change
either: 47 errors, of which **40 predate it**, in files whose flagged lines this
change does not touch (`reference/configuration.md` at nine lines when only line
92 changed; `reference/cli.md` at three when only line 428 changed).

Seven of the 47 were new: six in `by-feature.md` and one in the `vm.md` row
added to the README.

Fixing only the seven would have left the gate red, which matters more than
usual here because step 7.3 wires `docs-nav` into the same workflow job that
runs Vale. So 25 entries were added to
`.vale/styles/config/vocabularies/xi/accept.txt` (343 to 368), covering all 19
flagged terms plus obvious siblings, and the gate now reports
`0 errors in 34 files`.

This is scope growth and it is stated rather than buried. Shipping a docs reorg
whose own prose gate is red would make every later docs PR unverifiable.

### 4. Added to scope: wiring `docs-nav` into CI

Not in the original task list. A check that no workflow invokes is not a gate,
and no workflow runs `nix flake check`: `build.yaml` runs `nix build`,
`check.yaml` runs `just check`, `test.yaml` runs `cargo test`. So
`nix/github-actions.nix` gained a step in the `lint-docs` job, plus
`nix/checks.nix` in that workflow's path filter, and
`.github/workflows/lint-docs.yml` was regenerated with `just workflows-sync`.

## Verification actually run

| Gate                                              | Result                                                       |
| ------------------------------------------------- | ------------------------------------------------------------ |
| `nix build .#checks.x86_64-linux.docs-nav`        | passes, "links all 33 page(s) under docs/, and nothing else" |
| same, with one nav line deleted                   | fails, naming `docs/adr/0001-three-crates-for-nix-state.md`  |
| same, with one entry pointed at the pre-move path | fails in both directions at once                             |
| `nix build .#legacyPackages.x86_64-linux.docs`    | passes, 36 HTML pages, `adr/0001-*.html` present and linked  |
| `nix build .#checks.x86_64-linux.lint-vale`       | passes, 0 errors in 34 files, from 47                        |
| `cargo fmt --check` (workspace)                   | passes                                                       |
| `cargo check -p xi-vm`                            | passes                                                       |
| `cargo test -p xi-vm`                             | 11 passed                                                    |
| `cargo test -p xi --test bdd_probe_cutover`       | 16 passed, with the captures deliberately unedited           |
| `cargo test -p xi --test bdd_nom_cutover`         | 7 passed                                                     |
| broken intra-docs links                           | 0, down from 63                                              |

One formatting note worth keeping. Lengthening the literal at
`crates/xi-vm/src/list_view.rs` pushed it to 86 columns against
`max_width = 80`, and `format_strings = true`, so rustfmt rewrote it as a line
continuation. Running the devShell's bare `rustfmt` to inspect that was a
mistake: it cannot enable `unstable_features`, so it silently dropped
`format_strings` and reformatted the file's imports and field alignment instead.
Reverted and re-run through `cargo fmt -p xi-vm`, which honours the config and
produced exactly the one-line split. The split falls before the path, not inside
it, so `docs/guides/develop/vm.md` is still greppable in one piece.
