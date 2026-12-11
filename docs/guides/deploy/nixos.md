# How to Manage NixOS Systems

Activation is `xi deploy`. Everything that is not activation (building,
generations, images, the REPL) stays on `xi os`. If you are looking for
`xi os switch`, it was replaced by `xi deploy` and no longer parses.

## Activate a new configuration

On a NixOS host, with sources already adopted:

```sh
xi deploy
```

That builds, shows a package diff, activates, and makes the result the boot
default. If the host also has a fleet configured and you want to activate only
this machine, add `--local`.

To activate from a flake somewhere else on disk:

```sh
xi deploy --local /path/to/flake
```

If `XI_FLAKE` or `XI_OS_FLAKE` is set, the bare `xi deploy` already uses it.

On a host where xi cannot detect the activation mechanism, name it:

```sh
xi deploy --mechanism nixos
```

## Activate a named configuration

`xi deploy` has no `-H` flag. It infers the configuration name from the system
hostname. To pick a different one, name it in the installable:

```sh
xi deploy --local '.#myHost'
```

Xi adds the `nixosConfigurations` prefix, so `.#myHost` resolves to
`nixosConfigurations.myHost`. Passing the full attribute path is an error: use
either the bare flake reference or just the configuration name.

## Preview what would happen

Print the resolved plan without building, copying, or activating:

```sh
xi deploy -n
```

## Boot without activating

Set the new configuration as the boot default without activating it in the
running system:

```sh
xi os boot
```

## Test without making it the boot default

Activate the configuration for this session only:

```sh
xi os test
```

## Build without activating

Build the configuration and leave the result in `./result`:

```sh
xi os build
```

`xi deploy` always activates what it builds, so this is the only way to get a
build-only run for this scope.

## Rollback

Revert to the previous generation:

```sh
xi os rollback
```

Rollback to a specific generation:

```sh
xi os rollback --to 42
```

## Inspect generations

```sh
xi os info
```

Select specific columns:

```sh
xi os info --fields version,closure-size
```

## Build a VM

```sh
xi os build-vm
```

With a bootloader and immediate launch:

```sh
xi os build-vm --with-bootloader --run
```

Deprecated: builds and runs the current flake's `nixosConfiguration` as a
one-shot VM. For a declarative, named, multi-VM workflow (build, check, start,
connect, stop), see `xi vm` in
[`docs/guides/develop/vm.md`](../develop/vm.md).

## Build a disk image

```sh
xi os build-image --image-variant <VARIANT>
```

Variants come from `config.system.build.images`.

## Update flake inputs before activating

`xi deploy` carries no `--update` flag. Update first, then activate:

```sh
xi update           # all inputs
xi update nixpkgs   # one input, by name
xi deploy
```

`xi os build` still accepts `-u, --update` and `-U, --update-input <INPUT>`
directly, for when you only want to check that the updated inputs build.

## Control the diff

```sh
xi deploy --diff always   # always show
xi deploy --diff never    # never show
```

## Ask before activating

```sh
xi deploy --ask
```

## Use a classical (non-flake) configuration

`xi deploy` takes no `-f` flag, so a legacy configuration cannot be activated
through it. Build it with `xi os`, then activate with `xi os test` or
`xi os boot`:

```sh
xi os build -f '<nixpkgs/nixos>'
xi os build -f '<nixpkgs/nixos>' -- -I nixos-config=/path/to/configuration.nix
```

## Specialisations

Xi auto-detects the running specialisation. To configure detection, write the
specialisation name to `/etc/specialisation`:

```nix
{config, ...}: {
  specialisation."gaming".configuration = {
    environment.etc."specialisation".text = "gaming";
  };
}
```

`-s, --specialisation` and `-S, --no-specialisation` are `xi os` flags.
`xi deploy` does not accept them.

## Install the bootloader

`--install-bootloader` is an `xi os` flag, so force it on a `boot` run:

```sh
xi os boot --install-bootloader
```

## Enter a REPL

Load your NixOS configuration in an interactive Nix REPL:

```sh
xi os repl
```

## Show activation logs

Activation output is hidden by default. Show it for debugging:

```sh
xi deploy --show-activation-logs
```

Or set `XI_SHOW_ACTIVATION_LOGS=1` globally.
