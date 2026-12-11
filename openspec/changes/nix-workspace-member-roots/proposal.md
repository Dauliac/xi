# Proposal

## Why

`nix build` is broken on `main`'s workspace layout, and has been since `18196fc`
("split xi-tokens and xi-ui into three tier crates"). That commit moved the
design system to a second workspace member root:

```toml
members = [ "crates/*", "design-system/*" ]   # Cargo.toml:7
```

`nix/crane.nix` was never told about the second root. It derives everything from
one hardcoded directory:

- `nix/crane.nix:22` -
  `cratesDir = builtins.dirOf cfg.workspace.root + "/crates"`
- `nix/crane.nix:23-26` - `allMemberNames` = `readDir cratesDir`, so the three
  design-system crates are not members as far as Nix is concerned.
- `nix/crane.nix:151-157` - `fullSrc`'s fileset is `.cargo`, `.config`,
  `crates`, `Cargo.toml`, `Cargo.lock`. `design-system/` is absent, so the
  derivation's source tree genuinely does not contain it.
- `nix/crane.nix:95,109-114` - `mkMemberSrc` globs `crates/${name}` for both
  full-source members and stubs.

Cargo cannot parse a workspace whose declared member manifests are missing, so
the failure is at manifest-load time, before a single crate compiles:

```
error: failed to load manifest for workspace member `/build/source/crates/xi`
Caused by: failed to read `/build/source/design-system/primitive/Cargo.toml`
Caused by: No such file or directory (os error 2)
```

Every derivation downstream of `xi-deps` fails with it, which is all of them.
`.github/workflows/build.yaml:45` runs `nix build -L --no-link`, so CI is red
for this reason and not for any reason a developer introduced.

## The part that makes this more than a one-line fix

`crane.nix` keys its entire model on the **directory basename** and uses that
same string as the **cargo package name**:

- `discoveredDeps` (`crane.nix:28-45`) keeps a dependency only when
  `builtins.elem dep allMemberNames`, comparing a cargo dependency name against
  a directory name.
- `builtMembers` (`crane.nix:212-222`) passes
  `cargoExtraArgs = "-p ${memberName}"`, which requires a cargo **package**
  name.
- `memberTests` (`crane.nix:243-259`) does the same for `cargoNextestExtraArgs`.

Under `crates/*` those two strings coincide by convention: `crates/xi-core`
holds the package `xi-core`. Under `design-system/*` they do not:

| directory                 | package name          |
| ------------------------- | --------------------- |
| `design-system/primitive` | `xi-design-primitive` |
| `design-system/semantic`  | `xi-design-semantic`  |
| `design-system/component` | `xi-design-component` |

So simply adding `design-system` as a second `cratesDir` would stage the source
and still produce `cargo build -p primitive`, which is not a package. The
identity this module is built on has to become the package name read out of each
member's own manifest, with the path carried beside it, rather than one string
doing both jobs.

## What Changes

- **Member discovery is derived from the manifest, not from one directory.**
  Read `cargoToml.workspace.members`, expand each `<dir>/*` glob by `readDir`,
  keep entries that contain a `Cargo.toml`, and parse each one for
  `package.name`. The result is a `name -> path` attrset (`memberPaths`), and it
  replaces every `cratesDir + "/${name}"` in the file.
- **`workspace.exclude` is honoured** if present, so a directory removed from
  the build on the Cargo side does not have to be removed again in Nix.
- **A grouping directory with no manifest is skipped rather than assumed to be a
  member**, which is the case the current `readDir`-every-directory model gets
  away with only because `crates/` happens to contain nothing else.
- **`fullSrc` stages every member root**, computed from the same list, so the
  set Nix stages cannot disagree with the set Cargo declares.
- **The three design-system crates join `topoSort`**, which means each gets its
  own `cargoBuild` derivation with artifact reuse, in dependency order
  (`xi-design-primitive` before `semantic` before `component` before the
  `crates/*` consumers that import them).
- **A parity check** that fails when the member roots Cargo declares are not the
  member roots the fileset stages. Both sides derived from `Cargo.toml`; neither
  side a literal list, because a literal list is the bug this change exists to
  fix wearing a check's name.
- **`openspec/project.md`'s workspace tree is corrected** - it still documents
  `crates/` only and predates both the design system and seven other crates, so
  the written architecture does not describe the repository.

## Non-Goals

- **Moving the design system back under `crates/`.** `Cargo.toml:2-6` records
  why it sits beside it (`crates/*` would match the grouping directory, and
  `exclude` is prefix-based), and that reasoning is sound. Nix is what needs to
  follow the layout, not the other way round.
- **Wiring `memberTests` into `checks`.** Measured during this investigation:
  `config._xi.memberTests` is computed and exported (`crane.nix:243`, `:356`)
  and **consumed nowhere** - the three references in
  `nix/checks.nix:122,161,181` are comments reasoning about it, not uses.
  `nix/github-actions.nix:184` already states the consequence ("no workflow runs
  `nix flake check` ... A check nothing invokes is not a gate"), and the real
  test gate is `nix develop --command cargo test`
  (`.github/workflows/test.yaml:48`), which is workspace-wide and therefore does
  cover the design system today. This change makes `memberTests` correct for all
  members; deciding whether a dead attribute should become a gate is a separate
  question with its own cost, and is filed separately rather than smuggled in
  here.
- **Per-member tests for design-system crates as a CI gate.** Same reason.

## Impact

- `nix/crane.nix` - the member model, all four use sites.
- `nix/checks.nix` - one new parity check.
- `openspec/project.md` - the stale workspace tree.
- Unblocks: `nix build`, `.github/workflows/build.yaml`, and every consumer of
  `packages.xi` including the VM and NixOS module tests.
