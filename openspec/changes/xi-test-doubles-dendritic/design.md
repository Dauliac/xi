# Design: xi-test-doubles-dendritic

## Why the namespace rather than a plain import

A `let` binding is invisible across files, which is the whole cause of the
duplication. But a plain `import ./test-doubles/nixos.nix { inherit lib; }`
would fix visibility while abandoning the pattern `nix/default.nix` already
declares: files are discovered, not listed, and compose through the module
system.

So the doubles are _option values_, not imports:

```nix
# nix/test-doubles/stub-nixos.nix
{ config, lib, ... }:
{
  options._xi.testDoubles.stubs.nixos = lib.mkOption {
    type = lib.types.raw;
    internal = true;
    description = "...";
  };

  config._xi.testDoubles.stubs.nixos = { ... };
}
```

Three properties this buys:

- **Discovery.** `nix/default.nix`'s `import-tree ./.` already recurses, so a
  new file under `nix/test-doubles/` is live with no import edited anywhere.
  Adding a double is adding one file.
- **One reader, many writers, no ordering.** Both check files read
  `config._xi.testDoubles.*`. Neither knows which file defined it.
- **`lib.types.raw` does not merge.** A double is a _module_ (an attrset with
  `options`/`config`, or a module function). `raw` stores it whole;
  `lib.types.attrs` would deep-merge two doubles into a chimera that evaluates
  and means nothing. This is exactly why `modules/shared/types/vm.nix` uses
  `raw` for `_xi.types.vm`, and the same reasoning applies for the same reason.

`internal = true` for the same reason that file uses it: these are not a surface
anyone configures.

## Layout

One file per _rationale_, which is also one file per double. Nine files:

| File                      | Declares                                                        | The one idea it owns                                                                                                       |
| ------------------------- | --------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| `option-shapes.nix`       | `shapes.{unspecifiedAttrs,fileAttrs,assertionsList,strList}`    | these four `mkOption` shapes recur in every stub                                                                           |
| `semantic-conf-type.nix`  | `semanticConfType`                                              | copied from nixpkgs' `config/nix.nix` because the `either atom (listOf atom)` merge _is_ the property under test           |
| `heads.nix`               | `heads.*`                                                       | the module files under test, named once, relative to one `repoRoot`                                                        |
| `renderers.nix`           | `renderers.{mkSourcesFile,mkCacheNixSettings}`                  | reached directly rather than through nix-lib's `nix-lib.lib.*` plumbing, so a fixture can evaluate one head in isolation   |
| `eval-head.nix`           | `evalHead`                                                      | `lib` must arrive via `specialArgs`, because a module resolves its own `args` first and only a specialArg can shadow `lib` |
| `stub-nixos.nix`          | `stubs.nixos`                                                   | the NixOS host surface the sources head writes into                                                                        |
| `stub-home-manager.nix`   | `stubs.homeManagerAt`, `stubs.homeManager`, `hmLib`, `userHome` | home-manager's `lib.hm.dag` is not in nixpkgs lib, so the double supplies the two bits the head touches                    |
| `stub-flake-parts.nix`    | `stubs.flakeParts`                                              | the flake-parts surface                                                                                                    |
| `stub-system-manager.nix` | `stubs.systemManagerSurface`                                    | system-manager's _reduced_ surface: the point is what it does **not** declare                                              |

Nine files for what is now two `let` blocks is more files and less code. The
exchange rate is worth it only because each file is the single definition of
something two callers need; a tenth file holding one caller's local tweak would
not be.

## The one unification that is not a pure move

`evalHead` differs between the two files today:

```nix
# sources-checks.nix:123        # cache-checks.nix:82
{ head, stub,                   { head,
  modules ? [ ],                  modules ? [ ] }:
  specialArgs ? { } }:          modules = [ cacheTypeModule
modules = [ sourcesTypeModule                sourcesTypeModule
             head                            head
             stub ] ++ modules;               cacheStub ] ++ modules;
```

The cache variant hardcodes its stub and prepends a second type module. The
merged signature takes both as arguments:

```nix
evalHead = { head, stub, typeModules ? [ ], modules ? [ ], specialArgs ? { } }:
```

with `typeModules` defaulting to `[ heads.sourcesType ]`, since both callers
need it. Each call site then names its own stub explicitly, which is also more
honest than the cache file's implicit one: a reader of
`evalHead { head = nixosHead; }` could not previously tell which surface the
head was being evaluated against.

## Verification

The checks are the test, so the gate is that they are unchanged and green:

1. `nix flake show` lists the same check names before and after. A disappeared
   check is the failure mode this refactor can actually cause (a double that
   silently evaluates to `null` makes a `runCommand` succeed vacuously), and it
   is invisible in a passing build.
2. Every eval-level check in both files builds: these are `runCommand`s over
   `evalModules` results, so they are fast and do not need a VM.
3. The `runNixOSTest` checks (`xi-sources-nixos`,
   `xi-sources-nixos-sources-module`) are _not_ run as part of this change. They
   boot. They are also the two checks that touch no double, so a move of doubles
   cannot reach them - state that rather than imply coverage.

## Risks

- **A vacuously-passing check.** The real hazard. `_xi.testDoubles.foo` with a
  declaration and no definition is an eval error, which is safe; but a check
  that asserts "this fixture set is non-empty" could pass against an empty set
  if a double's _contents_ went missing. `cache-checks.nix` already defends
  itself here with its `surfaceRenders` assertion ("the fixture evaluated but
  rendered nothing, so it proves nothing"). Verification step 1 is the general
  version of that, and it is the step to not skip.
- **`_` prefix.** `nix/default.nix` excludes `_`-prefixed files from
  import-tree. A double named `_stub-nixos.nix` would vanish and its reader
  would fail loudly on an undeclared option, so this is loud rather than silent.
  Named here only because it is the obvious mistake.
