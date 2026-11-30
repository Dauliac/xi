# Change: xi-test-doubles-dendritic

## Why

`nix/default.nix` already says "dendritic pattern" in a comment and already
auto-discovers every `nix/**/*.nix` through `inputs.import-tree`. The two check
files did not follow it: `nix/sources-checks.nix` (951 lines) and
`nix/cache-checks.nix` (518 lines) each hold their test doubles as top-level
`let` bindings, and because a `let` binding cannot be reached from another file,
the second file re-derives what the first already has. Four times:

| Duplicated                                                                                                                  | `sources-checks.nix`   | `cache-checks.nix`                            |
| --------------------------------------------------------------------------------------------------------------------------- | ---------------------- | --------------------------------------------- |
| `semanticConfType`, plus the 8-line "copied from nixpkgs' `config/nix.nix`" rationale                                       | L45                    | L30                                           |
| `evalHead`, including the non-obvious note that `lib` must arrive via `specialArgs` because `_module.args` cannot shadow it | L123                   | L82                                           |
| The recurring option shapes (`unspecifiedAttrs`, `fileAttrs`, `assertionsOption`)                                           | named bindings, L22-32 | hand-inlined three times inside `surfaceStub` |
| `repoRoot` and the head/type module paths                                                                                   | L8-13                  | L8-13                                         |

The duplication is self-documenting: `cache-checks.nix:371` says "Same fixture
shape as `xi-sources-nixos-module-system-manager-clash` in
`nix/sources-checks.nix`, for the same reason", and both copies of
`semanticConfType` carry their own paraphrase of the same nixpkgs provenance
note. A comment that says "same as that other file" is a missing module.

This matters beyond tidiness. A stub is the _specification of a host's option
surface_ as these checks understand it. Two drifting copies of that surface mean
a check can pass against a surface no real host has.

## What Changes

- New `nix/test-doubles/`, one file per double, auto-discovered by the
  `import-tree` call `nix/default.nix` already makes. Each file declares into
  `options._xi.testDoubles.*` as `internal` `lib.types.raw`, mirroring the house
  pattern `modules/shared/types/*.nix` already uses for `_xi.types.*`.
- The two check files keep their fixtures, cases and assertions, and read their
  doubles from `config._xi.testDoubles` instead of a local `let`.
- `homeManagerStubForActivation` (`sources-checks.nix:393`, a `//`-override of
  `homeManagerStub` that only swaps the home root) is **deleted**, not moved:
  the home root becomes a parameter of the home-manager double, so the
  specialization has nothing left to say.

The doubles stay internal. `nix/` is reached only by xi's own `flake.nix`;
`nix/modules.nix`'s exported `flake.flakeModule` imports `modules/shared` and
`modules/flake-parts`, never `nix/`, so `_xi.testDoubles` cannot leak into a
consumer's option tree.

## Non-Goals

- **No change to what any check asserts.** This is a move, a de-duplication and
  one deletion. Every existing check must still exist and still pass; a check
  whose behaviour changes is a bug in this change, not an improvement.
- **No new doubles, and no doubles for things nothing stubs yet.** The set is
  exactly what the two files already have.
- **Not the Rust test helpers.** `crates/*/tests/` doubles are Rust, where
  "dendritic" means nothing. Out of scope.
- **No `_`-prefixed filenames.** `nix/default.nix`'s own comment records that
  import-tree excludes those by default, which would silently drop a double.
