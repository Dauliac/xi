# Where `flake-show-all-systems.json` came from

It is not hand-written. `openspec/changes/xi-single-build-backend/tasks.md`
task 5.4 asks for a fixture "against a committed JSON tree", and a tree
invented from the variant names in `nix-flake-output` would assert that this
crate agrees with its author rather than with Nix.

So it was captured:

```
nix flake show --json --all-systems --option warn-dirty false path:<dir>
```

- **Nix**: 2.34.7, the one this repository's dev shell puts on `PATH`
  (`/nix/store/2gkq62yzbw9kplg5yb6yhf57ckhrhrsd-nix-2.34.7/bin/nix`).
- **Input flake**: `flake-show-all-systems.flake.nix`, committed beside this
  file so the capture can be repeated. Copy it into an empty directory as
  `flake.nix` and run the command above against it.
- **Post-processing**: keys sorted and re-indented at two spaces, trailing
  newline normalised. Nothing added, nothing removed. Nix already emits
  sorted keys, so the sort is a no-op kept only so a regeneration diffs
  cleanly.

The input flake declares no inputs on purpose: no `nixpkgs`, so no fetch and
no `flake.lock`, and the capture costs one evaluation. It declares two
systems, `x86_64-linux` and `aarch64-darwin`, because a one-system tree
cannot tell a per-system walk that filters from one that ignores the filter
and gets the right answer anyway.

## What the capture showed that an invented tree would have got wrong

Six shapes here are not what the category list predicts, and each one is
pinned by a scenario in `tests/bdd_plan_from_tree.rs`:

1. `formatter.<system>` is **itself** the leaf derivation. There is no name
   level under the system key, unlike every other per-system category, so
   the installable is `formatter.<system>` and a walk that always descends
   one more level finds nothing here.
2. `legacyPackages.<system>` is `{}`. Nix refuses to walk it, so the tree
   says nothing at all about whether the flake has legacy packages - and
   `FlakeOutput::LegacyPackages` is both `is_per_system` and
   `is_devour_handled`, so the category list predicts content.
3. Flat categories Nix cannot force come back as the leaf
   `{"type": "unknown"}` - here `lib`, `deploy`, `homeConfigurations`,
   `darwinConfigurations` and `diskoConfigurations`. That is "not
   enumerated", not "empty", and reporting it as empty is how an operator
   is told their hosts built when nothing was submitted.
4. `darwinConfigurations` is in that list even though the fixture flake
   gives it exactly the `config.system.build.toplevel` shape
   `nixosConfigurations` has. Nix special-cases `nixosConfigurations`
   alone, so symmetry in the flake is not symmetry in the tree.
5. `nixosConfigurations.gary` reports `type: "nixos-configuration"`, which
   is **not** `FlakeOutputKind::Derivation`. Task 2.3 says to "filter to
   buildable outputs through `FlakeOutputKind::Derivation`"; applied
   literally that drops every host, which is a category devour-flake builds
   today (`FlakeOutput::is_devour_handled` is true for it).
6. `nixosModules.default` reports `type: "nixos-module"` and
   `templates.default` reports `type: "template"`. Neither string is one
   `FlakeOutputKind::from_nix_type` recognises; both fall through to
   `Unknown`. Harmless for this crate, which asks "is it realisable" and
   gets the right answer by accident, and recorded because the next reader
   of that function should know it is answering by default rather than by
   decision.
