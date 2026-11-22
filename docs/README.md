<!-- markdownlint-disable MD033 MD041 -->
<div align="center">
  <h1 id="header">xi</h1>
  <a alt="CI" href="https://github.com/Dauliac/xi/actions">
    <img
      src="https://github.com/Dauliac/xi/actions/workflows/build.yaml/badge.svg"
      alt="Build Status"
    />
  </a>
  <a alt="Deps" href="https://deps.rs/repo/github/Dauliac/xi">
    <img
      src="https://deps.rs/repo/github/Dauliac/xi/status.svg"
      alt="Dependency Status"
    />
  </a>
  <a alt="License" href="https://github.com/Dauliac/xi/blob/master/LICENSE">
    <img
      src="https://img.shields.io/github/license/Dauliac/xi?label=License"
      alt="License"
    />
  </a>
</div>

---

**xi** (/ksaɪ/) — the Greek letter, nix reversed without the n, and a
two-character CLI. A modern, unified tool for the Nix ecosystem. It reimplements
and extends the interfaces of `nixos-rebuild`, `home-manager`, `darwin-rebuild`,
`nix search`, and `nix-collect-garbage` into a single, cohesive tool with pretty
output, fast diffing, and daemon-driven development shells.

Xi is a fork of [nh](https://github.com/nix-community/nh) by
[ViperML](https://github.com/viperML) and
[NotAShelf](https://github.com/NotAShelf). See
[Community and Heritage](explanation/community.md) for full acknowledgments.

```sh
nix shell github:Dauliac/xi  # try it now
```

## Documentation

This documentation follows the [Diataxis](https://diataxis.fr/) framework. Pick
the section that matches what you need right now.

If you would rather start from a feature than from what you are doing, see
[Documentation by Feature](by-feature.md). It lists every xi feature with the
page that covers it, and says plainly which ones have no page yet.

### Tutorials — learn by doing

Start here if you are new to xi.

| Guide                                             | What you will build                               |
| ------------------------------------------------- | ------------------------------------------------- |
| [Getting Started](tutorials/getting-started.md)   | Install xi and switch your first NixOS generation |
| [Develop Workflow](tutorials/develop-workflow.md) | Set up daemon-driven devshells with live reload   |

### How-to Guides

Jump to the guide that matches your task. Grouped by what you are trying to
do; see [Documentation by Feature](by-feature.md) for the same pages indexed
against xi's feature list.

#### Install

| Guide                                                                              | Goal                                                                        |
| ---------------------------------------------------------------------------------- | --------------------------------------------------------------------------- |
| [Bootstrap Directly from the OS](guides/install/bootstrap-direct.md)               | Adopt a config repo and switch on a laptop or workstation you're sitting at |
| [Push to a Server and Hand Off to GitOps](guides/install/bootstrap-push-gitops.md) | Push once to a lab or server, then let its own daemon keep it in sync       |
| [Module Setup](guides/install/module-setup.md)                                     | Configure NixOS, Home Manager, or flake-parts modules                      |

#### Explore

| Guide                                              | Goal                                                    |
| -------------------------------------------------- | ------------------------------------------------------- |
| [Search](guides/explore/search.md)                 | Search packages, options, PRs, and issues               |
| [Run and locate](guides/explore/run-and-locate.md) | Run flake apps and locate nixpkgs commands (comma-style) |
| [Nix Proxy](guides/explore/nix-proxy.md)           | Use xi as a transparent replacement for the nix CLI     |

#### Deploy

| Guide                                             | Goal                                                                   |
| ------------------------------------------------- | ---------------------------------------------------------------------- |
| [NixOS](guides/deploy/nixos.md)                   | Switch, boot, test, build, rollback NixOS systems                      |
| [Home Manager](guides/deploy/home-manager.md)     | Switch and build Home Manager configurations                           |
| [Darwin](guides/deploy/darwin.md)                 | Switch and build nix-darwin configurations                             |
| [Deploy](guides/deploy/deploy.md)                 | Deploy configurations to remote machines (deploy-rs, colmena, builtin) |
| [Remote Build](guides/deploy/remote-build.md)     | Build on remote hosts and activate over SSH                            |

#### Repeat

| Guide                                           | Goal                                            |
| ----------------------------------------------- | ----------------------------------------------- |
| [Binary Cache](guides/repeat/binary-cache.md)   | Push build results to S3, SSH, or Cachix        |
| [Clean](guides/repeat/clean.md)                 | Garbage-collect the Nix store with fine-grained control |

#### Develop

| Guide                                                                           | Goal                                                                  |
| ------------------------------------------------------------------------------- | --------------------------------------------------------------------- |
| [Iterate Without a Push Round-Trip](guides/develop/local-iteration.md)          | Point xi at a local checkout so switches pick up commits with no push |
| [Multi-flake Development](guides/develop/multi-flake-development.md)            | Build against a local clone of a flake input                          |
| [CI and Materialization](guides/develop/ci.md)                                  | Validate and build a flake in CI, with materialised outputs           |
| [Formatting, Testing, and Inspection](guides/develop/formatting-and-testing.md) | Format code, run tests, inspect outputs, evaluate libs                |
| [VM lifecycle](guides/develop/vm.md)                                            | Declare, build, start, connect to, and stop flake-declared VMs        |

### Reference — look up facts

Precise, complete specifications for every knob xi exposes.

| Document                                                    | Covers                                       |
| ----------------------------------------------------------- | -------------------------------------------- |
| [CLI Reference](reference/cli.md)                           | Every command, subcommand, and flag          |
| [Environment Variables](reference/environment-variables.md) | All `XI_*` and forwarded `NIX_*` variables   |
| [Configuration](reference/configuration.md)                 | `config.toml` and `.xi.toml` format          |
| [Module Options](reference/module-options.md)               | NixOS, Home Manager, and flake-parts options |
| [Agent Envelope](reference/agent-envelope.md)               | The `xi.agent/v1` machine-readable output contract |

### Explanation — understand the design

Read these when you want to understand _why_ xi works the way it does.

| Document                                                      | Topic                                                               |
| ------------------------------------------------------------- | ------------------------------------------------------------------- |
| [Architecture](explanation/architecture.md)                   | Design philosophy and how xi works under the hood                   |
| [Community and Heritage](explanation/community.md)            | nh lineage, borrowed patterns, and acknowledgments                  |
| [The Xi Specification](explanation/xi-spec.md)                | Conventions and guarantees: naming, cascades, elevation             |
| [Flake Input Overrides](explanation/flake-input-overrides.md) | Why --override-input is the only mechanism, and the traps it leaves |
| [The Develop Model](explanation/develop-model.md)             | Daemon, shell integration, trust, and live reload                   |

### Decision Records

Architectural decisions, with the measurement that settled them.

| Document                                                                 | Decision                                                  |
| ------------------------------------------------------------------------ | --------------------------------------------------------- |
| [ADR 0001](adr/0001-three-crates-for-nix-state.md)                       | Nix state is three crates, not one                        |
