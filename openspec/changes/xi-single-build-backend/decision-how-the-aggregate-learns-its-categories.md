# Decision: how the aggregate learns its output categories

Task 2.14, which asked for a decision reached by measurement rather than by
preference, and asked that the generic option be tried first because it is "the
most attractive and the least obviously possible".

It was tried. It does not work, for a reason that is not the one the task
expected. This file is the record, written after the fact: the choice is already
implemented in `crates/flake-mirror`, but nothing in the repository argued it,
and `design.md` still carries the heading "The tension this creates, and it is
not resolved here".

## The tension, restated

The aggregate must know which output categories to depend on, and it must know
that **inside Nix**, because evaluating the list in Nix is exactly what makes
the whole submission one evaluation instead of N. But `openspec/project.md`
names `crates/nix-flake-output` as the single source of truth for that taxonomy,
and that is Rust.

## What was decided

A **hybrid**, and calling it "option 1" understates it.

- The **traversal** is generic Nix. `mirror.nix`'s `reach`, `scopedOf`,
  `entriesOf` and `drvsOf` are written against a handful of builtins and
  `derivation` alone. They do not know any category's name.
- The **table** is generated from the taxonomy: an eight-row
  `{ name, perSystem, depth, path }` list spliced into `mirror.nix` from
  `FlakeOutput::DISPLAY_ORDER`. `perSystem` is read from
  `FlakeOutput::is_per_system` and is never restated in Nix, so that fact has
  one home.

Option 3's agreement test exists as well, applied to option 1 rather than
instead of it: `crates/flake-mirror/tests/bdd_consumer_flake_text.rs` asserts
that the per-system-ness, the order and the count in the generated text all
match the taxonomy.

## Why the fully generic option fails, and it is not what the task assumed

The task's framing suggests the obstacle is poverty: `mirror.nix` declares one
input with no url, so it has no `nixpkgs` and no `lib`, and a generic
enumeration might need them.

That is not the obstacle. `mirror.nix` already does non-trivial recursive
traversal with builtins alone, which is the proof. The obstacle is **semantic**,
and there are two of them. Both are written down in
`crates/flake-mirror/src/generate.rs`, and neither was attributed to this task
until now.

**1. A derivation-shaped rule is too greedy.** `legacyPackages.<system>` _is_
nixpkgs. Its inferred kind is `Derivation`, so any rule of the form "recurse
until you find derivations" includes it, and an aggregate depending on every
entry would submit on the order of a hundred thousand derivations for someone
who typed `xi ci`. A generic rule cannot see the difference between
`packages.<system>` and `legacyPackages.<system>`; only a decision can.

**2. A derivation-shaped rule is also too blind.** `apps.<name>.program` is a
_string_, not a derivation. It is a string **with context**, and that context is
precisely the dependency edge the aggregate wants. A traversal that stops at
things which look like derivations walks straight past every app.

So the generic option fails in both directions at once: it would build far too
much of one category and nothing at all of another. No amount of builtins fixes
that, because the information is not in the shape of the value.

## What the choice costs, stated plainly

A category added to `FlakeOutput` does **not** flow through untouched. The
`buildable` match in `generate.rs` is exhaustive on purpose, so adding a variant
fails to compile until someone writes down which arm it belongs in.

That is a deliberate cost and it contradicts a scenario in the capability spec,
"A newly recognised category needs no change here". The contradiction is
resolved in favour of the compiler: a silent default of "build it" is the
`legacyPackages` catastrophe above, and a silent default of "skip it" is an
output category xi claims to know about and never builds. The exhaustive match
is how the decision gets demanded rather than guessed.

## A provenance correction

`generate.rs` currently says "task 5.2 picks the first". It does not: task 5.2
lists "the taxonomy-to-Nix generation" as a deliverable and assumes the choice
without arguing it. The argument is this file, and task 2.14 is where it
belongs.

## Scale, for the record

devour-flake covered 7 categories. xi's taxonomy has 19, of which 8 are
buildable and reach the generated table; the remaining 11 return `None` from
`buildable` for three distinct reasons, which the match spells out one by one
rather than merging.
