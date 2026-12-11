# Tasks

The checks are the test. No task may change what a check asserts; if one seems
to need that, it is a separate change.

## 1. Baseline, before touching anything

- [ ] 1.1 Record the current check names: `nix flake show --json` filtered to
      `checks.x86_64-linux`, saved outside the tree. This is the list task 5.1
      diffs against, and it only exists if captured first.
- [ ] 1.2 Build the eval-level checks of both files once, green, so a later
      failure is attributable to this change and not pre-existing.

## 2. The shared primitives

- [ ] 2.1 `nix/test-doubles/option-shapes.nix`: declare
      `_xi.testDoubles.shapes.{unspecifiedAttrs,fileAttrs,assertionsList,strList}`
      as `internal` `lib.types.raw`. `strList` is the
      `listOf str`/`default = [ ]` shape that `systemd.tmpfiles.rules` and
      `warnings` both use.
- [ ] 2.2 `nix/test-doubles/semantic-conf-type.nix`: one
      `_xi.testDoubles.semanticConfType`, carrying the nixpkgs provenance
      comment **once**. Both existing copies are deleted in task 4.
- [ ] 2.3 `nix/test-doubles/heads.nix`: one `repoRoot` and
      `_xi.testDoubles.heads.{sourcesType,cacheType,nixosSources,homeManagerSources,flakePartsSources,nixosCache,homeManagerCache}`.
- [ ] 2.4 `nix/test-doubles/renderers.nix`:
      `_xi.testDoubles.renderers.{mkSourcesFile,mkCacheNixSettings}`, with the
      "reached directly rather than through nix-lib's plumbing" rationale once
      instead of twice.

## 3. The stubs

- [ ] 3.1 `nix/test-doubles/eval-head.nix`: the merged
      `evalHead { head, stub, typeModules ? [ heads.sourcesType ], modules ? [ ], specialArgs ? { } }`.
      Keep the `specialArgs`-vs-`_module.args` comment; it is the only record of
      why `lib` is threaded that way.
- [ ] 3.2 `nix/test-doubles/stub-nixos.nix` from `sources-checks.nix:64`,
      reading `shapes.*` and `renderers.mkSourcesFile`. Keep the "No default:
      the real default lives in `modules/nixos/package.nix`" comment on
      `programs.xi.package` - it explains an absence, which no reader can
      reconstruct.
- [ ] 3.3 `nix/test-doubles/stub-home-manager.nix` from `sources-checks.nix:96`,
      as `stubs.homeManagerAt = home: {...}` plus
      `stubs.homeManager = stubs.homeManagerAt userHome`. Also `hmLib` and
      `userHome`.
- [ ] 3.4 `nix/test-doubles/stub-flake-parts.nix` from `sources-checks.nix:116`.
- [ ] 3.5 `nix/test-doubles/stub-cache.nix` from `cache-checks.nix:50`. It is a
      module _function_ (`{ config, ... }: ...`) because `programs.xi.sources`
      needs the shared type; keep that comment, it explains a shape a reader
      would otherwise simplify and break.
- [ ] 3.6 `nix/test-doubles/stub-system-manager.nix` from
      `cache-checks.nix:383`, expressed through `shapes.*` rather than the three
      hand-inlined `mkOption`s. Its description must say what the double is
      _for_: system-manager's surface is interesting for what it omits, so an
      option added here on a whim silently weakens the check that exists to
      catch exactly that.

## 4. Rewire the readers

- [ ] 4.1 `nix/cache-checks.nix`: take `config`, drop the `let` bindings now
      owned by group 2/3, and read `config._xi.testDoubles.*`. Fixtures,
      `cases`, `broken`, and every assertion stay exactly as they are.
- [ ] 4.2 `nix/sources-checks.nix`: same, and replace
      `homeManagerStubForActivation` with
      `stubs.homeManagerAt homeManagerActivationHome`, deleting the
      `//`-override.
- [ ] 4.3 Grep both files for a surviving `semanticConfType =`, `evalHead =`,
      `repoRoot =` or `Stub =` definition. Any hit means a copy was left behind
      and the duplication this change exists to delete is still there.

## 5. Verify

- [ ] 5.1 Diff the check-name list against 1.1's baseline. It must be identical.
      A missing name is the failure mode a green build hides.
- [ ] 5.2 Rebuild every eval-level check in both files. Green.
- [ ] 5.3 Note explicitly, in the bead, that `xi-sources-nixos` and
      `xi-sources-nixos-sources-module` were not run, and why it is sound not
      to: they use real module classes, not doubles, so nothing in groups 2-4 is
      reachable from them.
- [ ] 5.4 `nix fmt` the new files, and read the diff before applying it.
