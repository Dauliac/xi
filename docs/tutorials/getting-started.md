# Getting Started with Xi

This tutorial takes you from zero to your first NixOS system activation with xi.
By the end you will have xi installed, understand the basic command structure,
and have activated your running NixOS system using xi instead of
`nixos-rebuild`.

## Prerequisites

- A running NixOS system with flakes enabled
- A flake-based NixOS configuration (a directory containing `flake.nix` with
  `nixosConfigurations.<hostname>`)

## Install xi

Run xi directly from its flake without installing anything permanently:

```sh
nix shell github:Dauliac/xi
```

Verify it works:

```sh
xi --version
```

You should see the current xi version printed.

## Explore the CLI

Xi organises commands by platform. Run `xi --help` to see the top-level
structure:

```sh
xi --help
```

Notice the groups. `deploy` is the one verb that activates a configuration, on
this machine or across a fleet. `os`, `home`, and `darwin` hold the per-scope
work that is not activation: building, generations, images, the REPL. Each has
its own `--help` page.

## Set your flake path

Xi needs to know where your NixOS configuration lives. Set the `XI_FLAKE`
variable so you do not need to pass the path every time:

```sh
export XI_FLAKE="$HOME/nixos-config"
```

You can make this permanent later by setting `programs.xi.flake` in your NixOS
module (see [Module Setup](../guides/install/module-setup.md)).

## Activate your system

With `XI_FLAKE` set, activate your NixOS configuration for this session:

```sh
xi os test
```

Xi will:

1. Evaluate your NixOS configuration
2. Build derivations, showing live progress rendered by xi
3. Display a diff of changed packages via **dix**
4. Ask for confirmation (press `y`)
5. Activate the new system

You have just completed your first xi activation. Notice that `test` left your
boot default alone: reboot and you are back where you started. That is what
makes it the safe first step.

## See what changed

Xi shows a package diff automatically. If you want to see it again without
activating, build and compare:

```sh
xi os build
```

## Make it permanent

`xi os test` is a session. The command that builds, activates, and sets the boot
default is `xi deploy`:

```sh
xi deploy
```

Run that now and xi will tell you there are no sources configured for the system
scope. That is expected, and it is the one real concept to learn here:
`xi deploy` activates from a config repo it manages itself, not from whatever
directory you happen to be standing in. Hand it your config once:

```sh
xi deploy --adopt "$XI_FLAKE"
```

From then on, `xi deploy` with no arguments activates the recorded commit, and
the same command works unchanged on one machine or across a fleet.

Adopting a system-scope repo writes to `/var/lib/xi` and needs a little
first-run setup. Follow
[How to Bootstrap a Machine Directly from the OS](../guides/install/bootstrap-direct.md)
for that step, then come back here.

## Search for a package

Try the built-in search — it queries search.nixos.org directly:

```sh
xi search hello
```

Results appear instantly with package names, versions, and descriptions.

## Clean up old generations

Remove old system generations and reclaim disk space:

```sh
xi clean all --keep 3 --keep-since 7d
```

This keeps the 3 most recent generations and anything less than 7 days old, then
runs garbage collection.

## Next steps

- Read the [NixOS guide](../guides/deploy/nixos.md) for boot, test, rollback,
  and image workflows
- Read the [deploy guide](../guides/deploy/deploy.md) for fleets, previews, and
  build-now-ship-later rollouts
- Set up xi permanently with the
  [Module Setup](../guides/install/module-setup.md) guide
- Explore [xi develop](./develop-workflow.md) for daemon-driven devshells
- See the full [CLI Reference](../reference/cli.md) for every flag
