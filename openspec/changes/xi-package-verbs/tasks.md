# Tasks: xi-package-verbs

Live state in beads under `change:xi-package-verbs`.

Sections 2, 3 and 4 are independent of each other and may run in parallel.
Section 5 depends on 2 (for the size atom) and gates sections 6. Section 7 is
independent of everything and may land at any point.

## 1. Specification (P1)

- [ ] 1.1 Land `specs/xi-package-verbs/spec.md`.
- [ ] 1.2 Record in `GLOSSARY.md` that "shadow" is xi's word for a profile name
      being taken over, and that "priority" is the Nix mechanism behind it and
      is not operator-facing vocabulary.
- [ ] 1.3 Cross-link the capability with `xi clean` (already covers
      `nix profile wipe-history`) and `xi os rollback` (already covers
      `nix profile rollback`), so neither is reimplemented.

## 2. The size value, and the facts search already fetches (P1)

Mutates nothing on a host, so it lands first and gives every later section the
one value type they all need.

- [ ] 2.1 Add a measured-size intention to `design-system/semantic`, with its
      resolution per scheme.
- [ ] 2.2 Add the `AtSize` atom and its `ComponentToken`, one field, no style
      field.
- [ ] 2.3 Add `Value::Size(u64)` to `xi-view`, with a doc comment stating why
      `Count { n, unit }` does not fit.
- [ ] 2.4 Give `InventoryItem::facts` typed entries instead of `Vec<String>`, so
      a size can reach the component without a consumer formatting it. Port the
      two existing callers (`xi_nixos::info_view::describe`,
      `xi_vm::list_view::view`).
- [ ] 2.5 Render `nix-facts`' `ClosureSize` through the new atom at one call
      site, and delete `xi_nixos`'s `bytes_to_gb_string`.
- [ ] 2.6 Retire the other two byte formatters
      (`xi-core/src/sources/deployment.rs`, `xi-deploy/src/push/preflight.rs`)
      onto the same atom.
- [ ] 2.7 New `xi info <pkg>` verb rendering a `KeyVal` plus `Summary`, with no
      new component.
- [ ] 2.8 `xi info` renders `package_programs`, `package_outputs`,
      `package_default_output` and `package_license_set`, which search already
      deserialises and discards.
- [ ] 2.9 BDD: a capped or absent size renders as an absence with a reason, not
      as a blank.

## 3. Pick, and search onto Inventory (P1)

- [ ] 3.1 Add `Pick` to `xi-view` as a selection request with a pending answer.
- [ ] 3.2 Add `prompt::Selection` to `xi-core::prompt`, routed through the
      existing `route()` table so `NoOneToAsk` is a refusal.
- [ ] 3.3 Renderer for `Pick` in `design-system/component`.
- [ ] 3.4 Port `pick_numbered_menu` (`crates/xi-flake/src/locate.rs:401`) onto
      `Pick`, deleting the hand-rolled menu and its direct `stdin` read.
- [ ] 3.5 Port `crates/xi-search/src/render/packages.rs` from one
      `Block::KeyVal` per hit to one `Block::Inventory` for the result set, so
      columns align across hits.
- [ ] 3.6 Route search's `--limit` through `Listing::capped_with` so the
      omission is stated.
- [ ] 3.7 Rank results explicitly: exact pname, then prefix, then a hit in
      `programs`, then description. Keep best-nearest-the-prompt ordering and
      state it as a rule rather than leaving it to a reversed loop.
- [ ] 3.8 New `xi search bin <cmd>` mode exposing the `nix-locate` path that is
      currently reachable only as tier 3 of `xi run`.
- [ ] 3.9 BDD: an unattended selection refuses and never takes candidate one.

## 4. Lift the generation module out of xi-nixos (P1)

Independent of sections 2 and 3.

- [ ] 4.1 Move `crates/xi-nixos/src/generations.rs` to a profile-generic home
      and make the profile a parameter rather than a constant.
- [ ] 4.2 Fold `crates/xi/src/clean`'s `GENERATION_REGEX` into it, so the
      `<name>-<N>-link` grammar is parsed in one place.
- [ ] 4.3 Settle the batch-versus-memo question for closure sizes: one
      `nix path-info` for many paths against per-question `Facts::get`. Record
      the decision in `design.md` section 7.
- [ ] 4.4 New `xi list` verb over `Block::Inventory`, with a profile selector.
- [ ] 4.5 `xi list` with no selector enumerates every profile on the machine
      with its current generation and date, which nix has no command for.
- [ ] 4.6 New `xi history` verb over the same module.
- [ ] 4.7 Unbind `xi os rollback` into `xi rollback` with a profile selector,
      keeping `--to`, `--dry`, `--ask` and the package diff.
- [ ] 4.8 BDD: a host with a user profile and no NixOS system profile reports
      the user profile and does not error.

## 5. Reconcile the two populations (P1)

Depends on section 2 for the size value. Read-only: nothing is written, so the
reconciliation can be wrong cheaply and in public.

- [ ] 5.1 New crate `xi-profile` with its manifest-discipline test, asserting
      the dependency set is argued for.
- [ ] 5.2 Adapter: read a `manifest.json` profile, carrying `originalUrl`,
      `attrPath`, `storePaths` and `priority`.
- [ ] 5.3 Adapter: read a `manifest.nix` / `user-environment` profile, which
      carries no provenance, and say so as an `Absence` with a reason.
- [ ] 5.4 Expand the declarative blob into the binaries it actually provides, so
      a declaratively installed package is not reported as absent.
- [ ] 5.5 `provides(name)` answering "when I type this, what runs".
- [ ] 5.6 `shadow_for(candidate)` as a pure function over the colliding set,
      with the four-row rule from `design.md` section 3.
- [ ] 5.7 Unit tests for `shadow_for` with no store, no profile and no terminal.
- [ ] 5.8 Add the `AtShadow` atom, which must never resolve to an integer.
- [ ] 5.9 Wire the installed mark into `xi search` and the shadow column into
      `xi list`.
- [ ] 5.10 Add the profile-shadowing check to `xi doctor` as a `Finding` with a
      folded `Listing` and one `Remedy`, reporting both directions.
- [ ] 5.11 BDD: an element permanently behind another is reported, not hidden.

## 6. xi install and xi remove (P1)

Depends on section 5.

- [ ] 6.1 Add `CommandKind::Profile` to `nix-command` with its `COMMAND_SPECS`
      row.
- [ ] 6.2 Replace `install_package` (`crates/xi-flake/src/locate.rs:670`) with a
      typed call that names `add`, not the deprecated `install` alias, and does
      not inherit stderr.
- [ ] 6.3 Route the install build through `xi-nixlog` and `xi-live`, removing
      the last stdio passthrough in the tree.
- [ ] 6.4 New `xi install` verb: one transaction for N packages, one
      confirmation, one build.
- [ ] 6.5 Compute the take-over before any evaluation runs, and state it in the
      confirmation prompt.
- [ ] 6.6 `--behind` flag; `--priority N` kept only as documented nix
      passthrough, out of the verb's own flag list.
- [ ] 6.7 Closing output names what the binary now resolves to and what it
      resolved to before.
- [ ] 6.8 `xi install` declines to edit a `.nix` file, names the file, and
      stops.
- [ ] 6.9 New `xi remove` verb supporting name, `--regex`, store path and
      `--all`.
- [ ] 6.10 `xi remove` refuses precisely on a package present only through the
      declarative closure.
- [ ] 6.11 `xi remove` reports what became collectable and names `xi clean`, and
      collects nothing.
- [ ] 6.12 `--dry-run` on both verbs lands on the existing `plan.dry` view.
- [ ] 6.13 BDD: no production code path writes a `.nix` file.

## 7. xi update (P1)

Independent of every other section.

- [ ] 7.1 `xi update` resolves `working-dir` for the target scope through
      `resolve_working_dir`.
- [ ] 7.2 Refuse by name when `working-dir` is unset or no longer a directory,
      with no fallback to the process working directory.
- [ ] 7.3 Update the lock in the clone and render the delta as a `Block::Diff`,
      per input, old rev to new rev.
- [ ] 7.4 Confirm through the existing `Confirmation` route table, then hand off
      to `xi deploy` for the scope.
- [ ] 7.5 Refuse on a dirty clone unless forced, reusing `sources::conflict`'s
      scanner.
- [ ] 7.6 `--check` stops after the diff and exits without asking, so the verb
      is usable from a timer.
- [ ] 7.7 Profile half: classify each element as upgradable, pinned or current,
      and report the pinned ones with the reason and the re-add instruction.
- [ ] 7.8 BDD: an unset `working-dir` refuses and updates nothing.

## 8. Documentation (P2)

- [ ] 8.1 `docs/reference/cli.md`: the new verbs and their flags.
- [ ] 8.2 `docs/guides/`: a task guide for installing, removing and listing
      packages, stating plainly that xi does not edit Nix files.
- [ ] 8.3 `docs/explanation/`: why shadowing replaces priority, and the
      considered alternative of a separate profile on `PATH`.
- [ ] 8.4 `CHANGELOG.md`.
