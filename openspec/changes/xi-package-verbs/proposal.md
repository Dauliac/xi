# Proposal

## Why

`xi` has no package-manager verbs. It has a search that cannot be acted on, an
install hidden behind two flags on an unrelated subcommand, and no `remove`,
`list`, `history` or `info` at all. Measured against the tree on
`ui-log-output-and-ux-dx-research`:

- **A search result is a dead end.** `crates/xi-search` has five working modes
  (packages, options, offline, prs, issues) and no path from a hit to an action.
  Nothing is selectable and nothing consumes a selection.
- **Install is a flag on `xi run`.** `xi run --locate --install` reaches
  `install_package` (`crates/xi-flake/src/locate.rs:670`), which spawns
  `nix profile install` with `stdin`/`stdout`/`stderr` all inherited. On nix
  2.34.7 that subcommand answers
  `warning: 'install' is a deprecated alias for 'add'`, so xi prints a nix
  deprecation warning to operators and cannot see that it did.
- **`nix profile` has eight subcommands and xi exposes a verb for none of
  them**, while already implementing three internally and two of those better
  than nix does. `xi clean` (`crates/xi/src/clean/args.rs`) covers
  `wipe-history` with `--keep`, `--keep-since`, `--ask` and GC control against
  nix's two flags. `xi os rollback` (`crates/xi-nixos/src/args.rs:291`) covers
  `rollback` with `--to`, `--dry`, `--ask` and a package diff. Every one is
  hard-bound to `/nix/var/nix/profiles/system`, so `xi home` has no equivalent.
- **Nothing reconciles the two populations.** `xi` writes exactly one place, the
  imperative profile, and never a `.nix` file. The declaratively deployed
  closure arrives in the profile as one opaque element. On a real machine
  `nix profile list --json` reports a single `home-manager-path` element with
  `priority 5`, no `originalUrl` and no `attrPath`, because that profile has a
  `manifest.nix` rather than a `manifest.json`. No verb can answer "is this
  already on my machine".
- **`xi update` is blind to the one fact it needs.** `UpdateArgs`
  (`crates/xi-flake/src/args.rs:485`) takes `--flake` or falls back to the
  current directory. `working-dir`, "the operator's editable clone"
  (`crates/xi-core/src/sources/config.rs:913`), is already resolved by
  `resolve_working_dir` and already surfaced by `xi <scope> sources status`.
- **Fetched data is discarded.** `PackageSearchResult`
  (`crates/xi-search/src/types.rs:5`) deserialises `package_programs`,
  `package_outputs`, `package_default_output` and `package_license_set` on every
  search and renders none of them.

The collision hazard deserves its own paragraph, because it is where the DX is
lost. Adding a package whose binary is already inside the declarative closure is
a `buildEnv` conflict. nix discovers it by failing after the build, then emits
nine lines naming two store paths and offering three remedies, two of which are
magic integers and one of which would uninstall the operator's entire
home-manager closure. `--priority 4` is a mechanism leaking through a verb.

## What Changes

- **New crate `xi-profile`**: reconciles the imperative profile with the
  declaratively deployed closure behind one small interface, with two adapters
  at one seam (`manifest.json` carrying provenance, `manifest.nix` carrying
  none). It owns `shadow_for`, a pure function from the colliding set to a
  priority decision.
- **New verbs** `xi install`, `xi remove`, `xi list`, `xi history`, `xi info`,
  and `xi rollback`; `xi search` gains ranking, an installed mark, a `bin` mode
  and a selection; `xi update` gains the `working-dir` precondition and the
  deploy hand-off.
- **Shadowing replaces priority in all operator-facing output.** No xi surface
  prints an integer priority. The default is that the package just named wins,
  computed as `min(colliding) - 1`; `--behind` is the opposite; `--priority N`
  survives only as documented nix passthrough.
- **Shadows stay visible after the install**: a column in `xi list` and a
  standing check in `xi doctor`.
- **`CommandKind::Profile`** added to `nix-command`, so `nix profile` calls go
  through the typed runner and the last stdio passthrough in the tree is
  removed.
- **The generation module is lifted** out of `crates/xi-nixos` so the profile is
  a parameter, giving `xi home` parity it does not have today.
- **`Value::Size`** added to the facade, and `InventoryItem::facts` typed, so a
  byte count has somewhere to land that is not a consumer-formatted string.

## Non-Goals

- **xi does not edit `.nix` files.** Not now and not behind a flag. Every `.nix`
  write under `crates/` today is a test fixture, and this change does not add
  the first production one. When a package belongs in `home.packages` or
  `environment.systemPackages`, `xi install` names the file and stops.
- **No auto garbage collection on remove.** Removal frees nothing until a GC
  root goes; `xi remove` reports what became collectable and points at
  `xi clean`.
- **No separate xi-owned profile on `PATH` by default.** It would make
  collisions structurally impossible, and it would require xi to own a piece of
  the operator's shell init. Recorded as a considered alternative, not adopted.
- **No popularity ranking for search.** nixpkgs has no signal xi could trust,
  and inventing one is worse than having none.
