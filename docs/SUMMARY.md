<!-- markdownlint-disable MD025 -->

# Summary

[Overview](./README.md) [Documentation by Feature](./by-feature.md)

# Tutorials

- [Getting Started with Xi](./tutorials/getting-started.md)
- [Setting Up xi develop](./tutorials/develop-workflow.md)

# How-to Guides

- [How to Bootstrap a Machine Directly from the OS](./guides/install/bootstrap-direct.md)
- [How to Push a Config to a Server and Hand It Off to GitOps](./guides/install/bootstrap-push-gitops.md)
- [How to Set Up Xi Modules](./guides/install/module-setup.md)
- [How to Search Packages, Options, PRs, and Issues](./guides/explore/search.md)
- [How to run flake apps and locate nixpkgs commands](./guides/explore/run-and-locate.md)
- [How to Use Xi as a Nix Proxy](./guides/explore/nix-proxy.md)
- [How to Manage NixOS Systems](./guides/deploy/nixos.md)
- [How to Manage Home Manager Configurations](./guides/deploy/home-manager.md)
- [How to Manage nix-darwin Configurations](./guides/deploy/darwin.md)
- [How to deploy configurations](./guides/deploy/deploy.md)
- [How to Build and Deploy Remotely](./guides/deploy/remote-build.md)
- [How to Push to Binary Caches](./guides/repeat/binary-cache.md)
- [How to Clean the Nix Store](./guides/repeat/clean.md)
- [How to Iterate on Your Config Without a Push Round-Trip](./guides/develop/local-iteration.md)
- [How to Build Against a Local Clone of a Flake Input](./guides/develop/multi-flake-development.md)
- [How to run CI](./guides/develop/ci.md)
- [How to format, test, and inspect flakes](./guides/develop/formatting-and-testing.md)
- [VM lifecycle](./guides/develop/vm.md)

# Reference

- [CLI Reference](./reference/cli.md)
- [Configuration Reference](./reference/configuration.md)
- [Environment Variables Reference](./reference/environment-variables.md)
- [Module Options Reference](./reference/module-options.md)
- [The `xi.agent/v1` Envelope](./reference/agent-envelope.md)

# Explanation

- [Architecture and Design](./explanation/architecture.md)
- [The Xi Specification](./explanation/xi-spec.md)
- [The Develop Model](./explanation/develop-model.md)
- [Why Flake Input Overrides Work This Way](./explanation/flake-input-overrides.md)
- [Community and Heritage](./explanation/community.md)

# Decision Records

- [Nix state is three crates, not one](./adr/0001-three-crates-for-nix-state.md)
