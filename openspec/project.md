# Project: xi

Rust CLI that wraps `nix` commands and orchestrates a per-flake devshell daemon,
formatter, CI pipeline, and agent-context surface. Cross-platform (Linux,
macOS); Nix is required at runtime.

## Workspace

`Cargo.toml` declares `members = [ "crates/*", "design-system/*" ]`. There are
TWO member roots, not one, and anything that walks the workspace (including
`nix/crane.nix`) has to read them out of the manifest rather than assume
`crates/`.

```
crates/
├── xi                       # binary entry point + top-level CLI plumbing
├── xi-core                  # shared types: FlakeOutput taxonomy, installable parsing, suggestions, completions
├── xi-flake                 # flake subcommand family (show, check, ci, fmt, project config)
├── xi-agent                 # agent-facing structured context (outputs, devshell, stage, validate)
├── xi-develop               # per-flake devshell daemon (state, jobs, IPC over Unix socket)
├── xi-nixos / xi-home / xi-darwin  # config subcommands per platform
├── xi-search                # search / info surface
├── xi-remote                # remote deploy backends (deploy-rs, colmena, builtin)
├── xi-deploy                # deployment backends (deploy-rs, colmena, builtin)
├── xi-diff                  # diff surface
├── xi-repl                  # repl surface
├── xi-debug                 # debug session: a cursor over a failed derivation
├── xi-auth                  # registry and substituter credentials
├── xi-vm                    # VM build and run surface
├── xi-timings               # duration history, keyed by package/system/builder
├── xi-fact-store            # lifetime and invalidation for facts learned from Nix
├── xi-nixlog                # typed model of nix's internal-json log stream
├── xi-live                  # the live region: pinned block, commit protocol, redraw
├── xi-view                  # renderer-agnostic view models (the facade crate)
├── xi-sources-daemon        # pull-GitOps daemon for xi sources
├── xi-sources-observability # metrics and health for the sources daemon
├── nix-command              # low-level Nix invocation wrapper
├── nix-facts                # typed representation of what Nix said, and the decode
└── xtask                    # repo automation
design-system/
├── primitive                # tier one: raw values with no meaning (package `xi-design-primitive`)
├── semantic                 # tier two: meanings and their one resolution (package `xi-design-semantic`)
└── component                # tier three: layout, components, the one Renderer (package `xi-design-component`)
```

The design system sits beside `crates/` and not inside it because `crates/*`
would match the grouping directory, which holds no manifest, and `exclude` is
prefix-based so excluding the parent would exclude the tiers with it
(`Cargo.toml:2-6`).

Its directory basenames are NOT its package names: `design-system/primitive`
holds `xi-design-primitive`. Anything that needs a `cargo -p` argument must read
`package.name` from the member's own manifest; anything that needs a path must
carry the path. One string cannot do both jobs here.

## Conventions

- **Errors**: `color-eyre` at the binary; `eyre::Result` or typed enums inside
  crates. Never `unwrap` on a runtime path.
- **CLI**: `clap` derive. Subcommand-per-crate; shared arg types live in
  `xi-core`.
- **Logs**: `tracing` with structured fields. `stdout` is machine-readable
  output; `stderr` is human-facing progress and diagnostics.
- **Serialization**: `serde_json` for machine surfaces; every response envelope
  carries a schema version.
- **Testing**: unit tests colocated with modules; BDD-style scenario tests under
  `crates/*/tests/bdd_*.rs`.
- **Nix modules**: three parallel entry points under
  `modules/{flake-parts,home-manager,nixos}/`; shared helpers under
  `modules/shared/lib/`.

## Build environment

- No global `cargo` / `rustc` — always use nix store paths or `nix develop`.
- The `nh` wrapper intercepts `nix develop -c cargo …`; prefer explicit
  `PATH="<cargo>:<rustc>:$PATH" cargo …` when scripting.
- The devshell also puts a `nix` SHIM first on `PATH` (`xi.shellHook.nixAlias`,
  `nix/devShells.nix`), a two-line script whose body is
  `exec "$XI_DEV_BIN" nix "$@"`. `XI_DEV_BIN` is exported by the devshell's own
  shellHook and holds an absolute path to the local debug build; a CWD-relative
  one breaks under nextest, which chdirs each test binary into its own crate.
  Inside the shell `nix build -L --no-link`
  therefore becomes `xi build -L --no-link` and exits 2 with "`-L` is not a flag
  this command takes", which reads like a broken flake rather than a wrapper
  that answered. The shim exports `XI_NIX_BIN` holding the real binary, so run
  flake gates as `"$XI_NIX_BIN" build -L --no-link`. Two runs of this change's
  `nix build` gate were spent on that message.
- Formatter dispatch: `xi fmt` picks the flake formatter if present, else
  `nixfmt`. Backend is a string, not an enum — any external command works.

## Cross-cutting invariants

- **FlakeOutput taxonomy** is the single source of truth for output categories
  (`xi-core/src/flake_output.rs`). Every crate that talks about "packages",
  "devShells", "checks", etc. must go through it.
- **Devshell state** is owned by the `xi-develop` daemon. Other crates read;
  they never re-derive.
- **Response envelope**: schema version + typed status
  (`Ready | Pending | Missing | Degraded`) on every machine surface, so an agent
  one minor version behind still parses the reply.
- **Never modify user files implicitly** (`.gitignore`, `flake.nix`,
  `.xi.toml`). Any write is explicit and reversible.

## Tracking

- Design work: this directory (`openspec/`).
- Live task state: `bd` (beads). Cross-reference the change folder from bead
  descriptions.
- Legacy `specs/00N-*/` directories are kept until the openspec migration is
  fully reviewed, then removed.
