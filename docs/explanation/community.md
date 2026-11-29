# Community and Heritage

Xi stands on the shoulders of the Nix community. This page documents where xi
came from, what patterns it borrowed, and who deserves thanks.

## Lineage: nh

Xi is a fork of **[nh](https://github.com/nix-community/nh)** (nix helper),
originally created by [ViperML](https://github.com/viperML) and later maintained
by [NotAShelf](https://github.com/NotAShelf). Nh pioneered the idea of a
unified, Rust-based CLI for NixOS that calls `nix` directly instead of wrapping
`nixos-rebuild`.

Xi inherits nh's core architecture:

- The crate-per-platform structure (`xi-nixos`, `xi-home`, `xi-darwin`)
- The `Command` builder for subprocess execution with elevation
- The installable resolution system
- The garbage collection reimplementation
- The search backend integration with search.nixos.org
- The NixOS/Home Manager module system We owe an enormous debt to ViperML for
  creating nh and to NotAShelf for growing it into a mature, feature-rich tool
  with search, diffing, remote builds, and the many quality-of-life improvements
  that make it what it is today.

## Tools we run under the hood

### dix

[dix](https://github.com/faukah/dix) by **[faukah](https://github.com/faukah)**
is the fast package diffing library that shows what changed between system
generations. It replaced [nvd](https://sr.ht/~khumba/nvd/) by **khumba** in nh
4.2.0, providing more than twice the performance.

Xi uses dix for both local and remote diffs, comparing store path closures
before and after a switch.

## Tools we used to run

### devour-flake

[devour-flake](https://github.com/srid/devour-flake) by **srid** evaluates all
flake outputs in a single `nix build` invocation. Xi fetched and built srid's
flake directly until it grew its own copy of the same mechanism: a wrapper
flake with one input and an aggregate over every output of it. The design is
srid's and the file that replaced it says so. What changed is that the
revision was pinned where `flake.lock` could not see it and no update tooling
could reach it, and fetching it made `xi ci --offline` impossible on a cold
store.

### nix-fast-build

[nix-fast-build](https://github.com/Mic92/nix-fast-build) by **Mic92** provides
parallel evaluation with pipelined builds. Xi offered it as an alternative CI
backend until the choice itself was removed: one `nix build` over an aggregate
already evaluates the flake once and schedules every leaf against `max-jobs`,
so the second backend bought nothing and the machinery that picked between
them was the source of two filed bugs.

### nix-output-monitor (nom)

[nix-output-monitor](https://github.com/maralorn/nix-output-monitor) by
**maralorn** gave xi its build tree for years. Instead of raw Nix output, you
saw a live-updating view of which derivations were building, downloading, or
waiting, and xi piped `nix build` straight into it.

Xi no longer does. Xi now parses nix's log stream itself and draws the result
through its own design system, and one stream cannot have two owners, so the
pipe had to go. The credit stands: nom set the expectation that a Nix build
should be legible while it runs, and that expectation is the standard xi's own
renderer is held to.

None of this reflects on nom, which is unchanged and still worth running. Xi no
longer puts it on PATH, so install it yourself and invoke it directly with
`nom build .#foo`, or pipe into it with
`XI_UNWRAP=1 nix build .#foo |& nom --json` when your `nix` is xi's wrapper.

## Patterns borrowed from the community

### Profile-based GC roots (nix-direnv)

Xi's develop daemon uses `nix --profile <path>` to create GC roots, the same
approach as [nix-direnv](https://github.com/nix-community/nix-direnv). The
profile symlink is a GC root that Nix manages automatically, protecting the
entire devshell closure from garbage collection. This replaced a fragile manual
symlink approach that silently failed.

### Direnv compatibility

Xi's garbage collector understands direnv GC root layouts, including alternative
cache locations (`$XDG_CACHE_DIR/direnv/layouts`). The `--no-direnv` and
`--keep-one` flags exist specifically to cooperate with direnv users.

The develop shell hook system integrates with direnv's model of per-directory
environment activation, extending it with a daemon, live reload, and trust
management.

### SPAM databases (feel-co)

The offline search mode uses [SPAM](https://github.com/feel-co/spam) database
files from the **feel-co** organisation. These are pre-indexed Nixpkgs databases
that allow package search without network access.

### search.nixos.org

Online package and option search is powered by the community's
[search.nixos.org](https://search.nixos.org) Elasticsearch backend. Xi queries
the same API that the web interface uses.

### Test frameworks

Xi supports three community testing frameworks:

- [nix-unit](https://github.com/nix-community/nix-unit) — unit testing for Nix
  expressions
- [nixt](https://github.com/nix-community/nixt) — Nix integration testing
- [namaka](https://github.com/nix-community/namaka) — snapshot testing for Nix

### Formatters

- [alejandra](https://github.com/kamadorueda/alejandra) — opinionated Nix
  formatter by **kamadorueda**
- [treefmt](https://github.com/numtide/treefmt) — multi-language formatter by
  **numtide**
- [nixfmt](https://github.com/NixOS/nixfmt) — the NixOS official formatter

## Thank you

To everyone who has contributed to nh, talked about it, criticised it, or built
the tools it depends on — thank you. Xi would not exist without the Nix
community's collective work.
