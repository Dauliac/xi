# Use cases

- Bootstrap a nix machine in one command
- Maintain and deploy shared nix configs from your laptops
- Self maintained machines thank's to gitops
- Magic automatic async cache

Features:

- Lix/nix embedded installer
- Install lix, and your config in one command on your machine Explore:
  - Discover:
    - well defined commands
    - one cli to beat them all
    - Colored animated styles
  - Search:
    - DX nix package search sts
  - Run:
    - use one package in one char
- Build:
  - DX builder with facts
  - Simplified auth with github
- Deploy:
  - home-manager/Darwin/nixOs/System-manager intégration
  - Deploy parc of nix machines:
    - local build and push
    - push sources and remote build
  - Gitops daemon for xi machines
  - working dir handling to deploy from your
  - Diff to be able to see what you will deploy
    - configs, services, packages
- Repeat:
  - Automatic cache management and configuration
  - async push fallback system
- Debug:
  - DX repl
  - debugger tool
  - DX errors outputs
  - doctor command
- Develop:
  - Abstract and standardize community best practices:
  - lib
  - modules outputs
  - standardized code formatter
  - ci to validate a flake in one command
  - vms
  - debugger
  - Fast async non blocking devshell
  - DX flake inputs overrides
  - Agentic interfacing
