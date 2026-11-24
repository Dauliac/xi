# Design: xi-docs-feature-index

## The decision this document exists to make

Diataxis and a feature taxonomy are both trees, and a filesystem holds one tree.
Choosing which one owns the directories is the whole design; everything after it
is bookkeeping.

The two axes are not symmetric, and that asymmetry decides it.

**Diataxis partitions by what the reader is doing.** A reader is either learning
or working, and either acting or understanding. That state is a property of the
reader at the moment they arrive, and it is mutually exclusive: nobody is
simultaneously studying and shipping.

**A feature taxonomy partitions by what the software does.** That is a property
of the subject, and it is not mutually exclusive. `xi ci` is a Develop concern
per `TO_IMPROVE_DOC.md`, and it also builds (Build), and it also runs in a
pipeline that pushes to a cache (Repeat). One page, three leaves.

A filesystem forces exactly one parent per file. Giving the directories to the
non-exclusive axis means either duplicating pages or picking a winner
arbitrarily and hiding the other two memberships. Giving them to the exclusive
axis costs nothing, because the reader's state genuinely is one value.

So: **Diataxis owns the directories, the feature taxonomy owns an index.**
`docs/by-feature.md` can list `guides/develop/ci.md` under three leaves because
a markdown table has no such constraint. The axis that needs many-to-many gets
the structure that permits it.

### Why subdivide `guides/` and only `guides/`

Feature subdirectories inside the other three buckets would be wrong for three
different reasons, each worth stating so a later change does not "finish the
job":

- **`tutorials/`** holds two files. Diataxis holds that a tutorial collection
  should stay small and ordered by what a newcomer meets first. Subdividing two
  files by feature replaces an ordering with a classification and gains nothing.
- **`reference/`** must mirror the product's own structure, not a narrative one.
  `reference/cli.md` already mirrors the command tree, which _is_ the feature
  tree, one level finer. Wrapping it in feature directories would state the same
  partition twice and leave the two free to disagree.
- **`explanation/`** is where the cross-cutting pieces live by definition.
  `explanation/xi-spec.md` explains naming, cascades and elevation, which apply
  to every verb. Filing it under one verb would be a lie, and filing it under
  all six is the many-to-many problem again.

`guides/` is the one bucket where the partition is real: a how-to serves one
task, a task belongs to one verb, and the collection is large enough (18 files)
for the flat list to have already failed.

## Why the nav stops being generated

`nix/docs.nix:32` to `:53` synthesises `SUMMARY.md` at build time: enumerate
four hardcoded section names, `find | sort` each, derive the heading from the
first `#` line. Its own comment says this keeps the TOC "coherent even without
curated ordering" and invites replacement.

Generation is the direct cause of defect 2 in the proposal. The section list is
a literal in a Nix string, so adding `docs/adr/` requires editing the generator,
and nothing anywhere fails when a directory is missing from it. The failure is
silent by construction: a `for` loop over four names cannot report the fifth it
never heard of.

A hand-written `SUMMARY.md` inverts that. mdBook resolves every link in it, so a
path that moves without the nav following produces a build error, and a file
present in `src/` but absent from the nav is reported by mdBook rather than
dropped in silence. The nav becomes the thing that fails.

The cost is real and worth naming: a new page now requires two edits (the file,
and the nav line). That is the trade this change accepts, because the
alternative has already lost a page for an unknown number of months.

### The completeness check

Hand-writing moves the failure from silent to loud, but "loud" means an mdBook
warning in a build log that CI does not read.
`nix build
.#legacyPackages.x86_64-linux.docs` succeeds today with `adr/`
missing.

So the check is explicit rather than inherited: a derivation step that diffs the
set of `*.md` files under `docs/` against the set of paths `SUMMARY.md` links,
and fails on a non-empty difference in either direction. Missing-from-nav
catches the `adr/` class of defect. Present-in-nav-but-not-on-disk catches a
rename that forgot the nav, which is exactly what an 18-file move is most likely
to leave behind.

Both halves are needed. Only the second is caught by mdBook.

## What `by-feature.md` is, precisely

Not a second table of contents. A **coverage matrix**, keyed on
`TO_IMPROVE_DOC.md`'s leaves, whose purpose is that an uncovered leaf is a
visible row.

Three columns:

| Column                 | Content                                          |
| ---------------------- | ------------------------------------------------ |
| Feature                | the leaf, verbatim from `TO_IMPROVE_DOC.md`      |
| Where it is documented | links, possibly several, possibly across buckets |
| State                  | `documented`, `partial`, or `no page`            |

`partial` carries its own prose, because "partial" without a reason is
unactionable. For the `doctor` row: "one table row inside
`guides/develop/ci.md`, as a CI step; no page covers running it directly".

### The honest limit of this file, stated once

`by-feature.md` records whether a **page exists**. It cannot record whether the
**feature works**. Those are different facts and conflating them is the specific
way documentation lies: `guides/develop/ci.md` documents
`--backend nix-fast-build` accurately, and that backend is implemented
(`crates/xi-flake/src/lib.rs:1653`), and `xi ci` runs in none of xi's own
workflows. All three are true at once.

A reader who wants "is this implemented" is asking the question
`xi-spec-status-traceability` answers, and `by-feature.md` must link to that
answer rather than imply it. The `State` column is about pages. The word
`implemented` is therefore banned from it, which is a constraint on the column's
vocabulary and belongs in the spec.

## The move, and the one inbound reference that is not prose

Eighteen `git mv` operations, eleven intra-docs links, four Rust literals.
Mechanical except for one case.

`crates/nix-facts/tests/bdd_manifest_discipline.rs` contains the ADR path inside
assertion messages at `:354` and `:457`. The ADR does not move in this change,
so those lines are untouched. This is recorded because it is the reason `adr/`
keeps its path while `guides/` does not: a test that asserts on a documentation
path makes that path a build dependency, and discovering that after the move is
how a green suite turns red for a reason nobody connects to a docs commit.

`crates/xi-vm/src/vm.rs:127` and `crates/xi-vm/src/list_view.rs:134` are the
opposite case: they put the path in front of an **operator**, inside a
diagnostic telling them where to learn about declaring a VM. Those strings have
no test asserting on them, which means the compiler will not catch a stale one
and neither will the suite. They are updated by hand and verified by grep, and
the verification is a task rather than an assumption.

## Ordering within each directory

`find | sort` goes away, so an order has to be chosen. Diataxis says a how-to
collection should flow with the reader's task.

Within each feature directory, pages are ordered **by the order a reader meets
them**, not alphabetically:

- `install/`: `bootstrap-direct.md`, then `bootstrap-push-gitops.md`, then
  `module-setup.md`. Sitting at the machine comes before pushing to one;
  configuring the module comes after you have a working install.
- `deploy/`: `nixos.md`, `home-manager.md`, `darwin.md`, then `deploy.md`, then
  `remote-build.md`. Single machine before fleet, fleet before the
  remote-builder refinement.
- `develop/`: `local-iteration.md`, `multi-flake-development.md`, `ci.md`,
  `formatting-and-testing.md`, `vm.md`. The loop you run every minute first, the
  gate you run at the end later.
- `explore/` and `repeat/` have three and two pages; order is stated in the nav
  and needs no rule.

This ordering is a judgement, not a measurement, and it is recorded here so a
later reader can disagree with a reason rather than re-derive it.

## What this change deliberately does not decide

- **Whether any page is in the right Diataxis bucket.** Two are suspicious by
  length alone (`guides/formatting-and-testing.md` at 251 lines,
  `reference/cli.md` at 694). Length is not evidence of mixing, and neither has
  been read against the four-type test. The audit is scheduled as its own task
  with its own method; this change moves files between feature directories,
  never between buckets.
- **The fate of `TO_IMPROVE_DOC.md`.** It is the input to `by-feature.md`.
  Deleting it in the same change that derives from it removes the ability to
  check the derivation. It is deleted once, in a follow-up, after the matrix has
  been reviewed against it.
- **Whether `build/` and `debug/` should eventually exist.** They are empty
  today. If the nine missing pages land, the question reopens with evidence.
