# Documentation by Feature

The [Overview](./README.md) sorts these pages by what you are doing: learning,
working, looking something up, or understanding a design. This page sorts the
same pages by what xi does, so you can start from a feature and find out whether
it is written up at all.

A feature with no page gets a row saying so. That is the point of the file: an
absence you can see beats an absence you have to infer from a silence.

## What the State column means, and what it does not

`State` describes **the documentation**, not the software.

| Value            | Meaning                                                             |
| ---------------- | ------------------------------------------------------------------- |
| `documented`     | a page, or a reference entry, covers it                             |
| `reference only` | the facts are recorded, but no page walks you through the task      |
| `incidental`     | covered inside a page about something else, with no page of its own |
| `no page`        | nothing in these docs covers it                                     |
| `planned`        | a page is specified and not yet written, naming the change          |

None of these values tells you whether a feature is finished, or whether xi
itself uses it. Those are separate questions, and a column that tried to answer
all three would have to be wrong about two. For whether a requirement is
implemented, see the spec status report (`cargo run -p xtask -- spec-status`),
which is the artifact for that question.

The distinction is not academic. The CI backend selection below is `documented`,
its implementation exists, and xi's own pipelines do not use it. All three at
once.

## Install

Bootstrap a machine, and get your config onto it.

| Feature                                              | Where it is documented                                                                                                    | State        |
| ---------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------- | ------------ |
| Bootstrap a nix machine in one command               | [Bootstrap Directly from the OS](./guides/install/bootstrap-direct.md)                                                    | `documented` |
| Lix/nix embedded installer                           | [Bootstrap Directly from the OS](./guides/install/bootstrap-direct.md)                                                    | `documented` |
| Install lix and your config in one command           | [Bootstrap Directly from the OS](./guides/install/bootstrap-direct.md), [Getting Started](./tutorials/getting-started.md) | `documented` |
| Maintain and deploy shared configs from your laptops | [Push to a Server and Hand Off to GitOps](./guides/install/bootstrap-push-gitops.md)                                      | `documented` |
| Self-maintained machines through gitops              | [Push to a Server and Hand Off to GitOps](./guides/install/bootstrap-push-gitops.md)                                      | `documented` |
| Module setup (NixOS, Home Manager, flake-parts)      | [Set Up Xi Modules](./guides/install/module-setup.md), [Module Options](./reference/module-options.md)                    | `documented` |

## Explore

Find out what is there, and run it.

| Feature                     | Where it is documented                                                                      | State        |
| --------------------------- | ------------------------------------------------------------------------------------------- | ------------ |
| Well defined commands       | [CLI Reference](./reference/cli.md), [The Xi Specification](./explanation/xi-spec.md)       | `documented` |
| One CLI to beat them all    | [CLI Reference](./reference/cli.md), [Use Xi as a Nix Proxy](./guides/explore/nix-proxy.md) | `documented` |
| Colored animated styles     | nothing                                                                                     | `no page`    |
| Nix package search          | [Search Packages, Options, PRs, and Issues](./guides/explore/search.md)                     | `documented` |
| Use one package in one char | [Run flake apps and locate nixpkgs commands](./guides/explore/run-and-locate.md)            | `documented` |

The styling row is the one worth reading twice. `design-system/` is a four-tier
tree with its own palette, hue-separation measurements and snapshot tests, and
no page in these docs mentions a colour, a spinner or a glyph. It is specified
in `openspec/changes/xi-output-design-system` and
`openspec/changes/xi-ui-design-system-layers`, which are proposals rather than
documentation.

## Build

| Feature                     | Where it is documented                         | State            |
| --------------------------- | ---------------------------------------------- | ---------------- |
| DX builder with facts       | nothing                                        | `no page`        |
| Simplified auth with github | [CLI Reference: `xi auth`](./reference/cli.md) | `reference only` |

`xi auth` has a reference entry with a worked `login` invocation and no how-to,
so there is nowhere that explains when you need a token at all.

The facts builder is specified by `openspec/changes/xi-nix-fact-repository`,
which has not started. There is deliberately no page: writing a how-to for an
unbuilt feature is the failure this file is meant to prevent, not commit.

## Deploy

Get a configuration onto one machine, or onto a fleet.

| Feature                        | Where it is documented                                                                                                                                                                                             | State        |
| ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------ |
| NixOS integration              | [Manage NixOS Systems](./guides/deploy/nixos.md)                                                                                                                                                                   | `documented` |
| Home Manager integration       | [Manage Home Manager Configurations](./guides/deploy/home-manager.md)                                                                                                                                              | `documented` |
| nix-darwin integration         | [Manage nix-darwin Configurations](./guides/deploy/darwin.md)                                                                                                                                                      | `documented` |
| system-manager integration     | [Bootstrap Directly from the OS](./guides/install/bootstrap-direct.md), [CLI Reference](./reference/cli.md)                                                                                                        | `incidental` |
| Deploy a fleet of nix machines | [Deploy configurations](./guides/deploy/deploy.md)                                                                                                                                                                 | `documented` |
| Local build and push           | [Deploy configurations](./guides/deploy/deploy.md), [Build and Deploy Remotely](./guides/deploy/remote-build.md)                                                                                                   | `documented` |
| Push sources and remote build  | [Build and Deploy Remotely](./guides/deploy/remote-build.md)                                                                                                                                                       | `documented` |
| Gitops daemon for xi machines  | [Push to a Server and Hand Off to GitOps](./guides/install/bootstrap-push-gitops.md), plus keys in [Configuration](./reference/configuration.md) and [Environment Variables](./reference/environment-variables.md) | `incidental` |
| Working directory handling     | [Iterate Without a Push Round-Trip](./guides/develop/local-iteration.md)                                                                                                                                           | `documented` |
| Diff what you will deploy      | [Manage NixOS Systems](./guides/deploy/nixos.md), [Configuration](./reference/configuration.md)                                                                                                                    | `documented` |

The gitops daemon is the largest gap that is not a blank row. It is the subject
of ten `xi-sources-*` changes in `openspec/changes/`, and the only place a
reader meets it is a section of a bootstrap how-to plus scattered configuration
keys. Nothing describes the daemon as a thing that runs on your machines.

## Repeat

Make the second run cheaper than the first.

| Feature                                      | Where it is documented                                   | State        |
| -------------------------------------------- | -------------------------------------------------------- | ------------ |
| Automatic cache management and configuration | [Push to Binary Caches](./guides/repeat/binary-cache.md) | `documented` |
| Async push fallback system                   | [Push to Binary Caches](./guides/repeat/binary-cache.md) | `documented` |
| Garbage collection                           | [Clean the Nix Store](./guides/repeat/clean.md)          | `documented` |

## Debug

| Feature           | Where it is documented                                                                                                           | State        |
| ----------------- | -------------------------------------------------------------------------------------------------------------------------------- | ------------ |
| DX repl           | nothing                                                                                                                          | `no page`    |
| Debugger tool     | nothing                                                                                                                          | `no page`    |
| DX errors outputs | nothing for a human reader                                                                                                       | `no page`    |
| `doctor` command  | [CLI Reference: `xi doctor`](./reference/cli.md), [Format, test, and inspect flakes](./guides/develop/formatting-and-testing.md) | `documented` |

Three of the four rows here are blank, which is why `guides/debug/` does not
exist as a directory. An empty nav heading would promise more than the tree
delivers.

`xi repl` has zero occurrences anywhere in these docs, while `crates/xi-repl`
ships and its change reads `0/30 tasks`. The debugger has zero occurrences of
any kind. For error output, only the machine-readable side is written up, in
[The `xi.agent/v1` Envelope](./reference/agent-envelope.md); nothing describes
what a human is supposed to see when something fails.

## Develop

Work on a flake: iterate, format, test, validate, and let an agent read the
result.

| Feature                                      | Where it is documented                                                                                                                                                         | State            |
| -------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------- |
| Fast async non-blocking devshell             | [Setting Up xi develop](./tutorials/develop-workflow.md), [The Develop Model](./explanation/develop-model.md)                                                                  | `documented`     |
| DX flake inputs overrides                    | [Build Against a Local Clone of a Flake Input](./guides/develop/multi-flake-development.md), [Why Flake Input Overrides Work This Way](./explanation/flake-input-overrides.md) | `documented`     |
| CI to validate a flake in one command        | [How to run CI](./guides/develop/ci.md)                                                                                                                                        | `documented`     |
| Standardized code formatter                  | [Format, test, and inspect flakes](./guides/develop/formatting-and-testing.md)                                                                                                 | `documented`     |
| `lib` outputs                                | [Format, test, and inspect flakes](./guides/develop/formatting-and-testing.md)                                                                                                 | `documented`     |
| Module outputs                               | [Set Up Xi Modules](./guides/install/module-setup.md), [Module Options](./reference/module-options.md)                                                                         | `documented`     |
| VMs                                          | [VM lifecycle](./guides/develop/vm.md)                                                                                                                                         | `documented`     |
| Agentic interfacing                          | [CLI Reference: Agentic](./reference/cli.md), [The `xi.agent/v1` Envelope](./reference/agent-envelope.md)                                                                      | `reference only` |
| CI publishing (caches, containers, releases) | nothing yet; specified by `openspec/changes/ci-nix-publish`                                                                                                                    | `planned`        |
| Abstract community best practices            | [Architecture and Design](./explanation/architecture.md), [The Xi Specification](./explanation/xi-spec.md)                                                                     | `documented`     |

Agentic interfacing has a complete envelope contract and a command reference,
and no page addressed to the person wiring an agent up to xi. The envelope
reference tells you the shape of the reply; nothing tells you when to reach for
`xi agent` instead of parsing output, which is the decision that actually
matters and which [How to run CI](./guides/develop/ci.md) has to explain in
passing because there is nowhere else to put it.

## Where this list comes from

The feature rows are the leaves of `TO_IMPROVE_DOC.md` at the repository root,
quoted so the derivation can be checked against its source. Coverage was
established with one search per leaf rather than from memory, after a first
draft of the same table got five of nine rows wrong. That draft and its
correction are recorded in `openspec/changes/xi-docs-feature-index/proposal.md`.
