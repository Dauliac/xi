# How to Manage Home Manager Configurations

Activation is `xi deploy --scope user`. Everything that is not activation
(building, the REPL, sources and status inspection) stays on `xi home`. If you
are looking for `xi home switch`, it was replaced by `xi deploy` and no longer
parses.

## Activate a new configuration

```sh
xi deploy --scope user
```

To activate from a flake somewhere else on disk:

```sh
xi deploy --scope user --local /path/to/flake
```

If `XI_FLAKE` or `XI_HOME_FLAKE` is set, the bare command already uses it.

To activate both halves of the machine in sequence, system then user:

```sh
xi deploy --scope all
```

## Select a configuration name

`xi deploy` has no `-c` flag. It discovers the configuration name automatically.
To pick a different one, give the full attribute path in the installable:

```sh
xi deploy --scope user --local '.#homeConfigurations.myConfig'
```

Unlike the NixOS scope, a bare `.#myConfig` is used verbatim here rather than
being prefixed, so name `homeConfigurations` explicitly. `-c, --configuration`
is still available on `xi home build`.

## Preview what would happen

Print the resolved plan without building or activating:

```sh
xi deploy --scope user -n
```

## Build without activating

```sh
xi home build
```

`xi deploy` always activates what it builds, so this is the only way to get a
build-only run for this scope.

## Back up conflicting files

Home Manager refuses to overwrite files it does not own. Give it a backup suffix
on a build, then activate:

```sh
xi home build -b .bak
```

## Enter a REPL

```sh
xi home repl
```

## Report what is deployed

Xi's version, the sources git hashes, and the active generation:

```sh
xi home status
xi home status --json
```

## Update flake inputs before activating

`xi deploy` carries no `--update` flag. Update first, then activate:

```sh
xi update           # all inputs
xi update nixpkgs   # one input, by name
xi deploy --scope user
```

## Specialisations

Home Manager specialisations are read from
`~/.local/share/home-manager/specialisation`. Configure them in your Home
Manager config:

```nix
{config, ...}: {
  specialisation."work".configuration = {
    xdg.dataFile."home-manager/specialisation".text = "work";
  };
}
```

`-s, --specialisation` and `-S, --no-specialisation` are `xi home` flags.
`xi deploy` does not accept them.

## Show activation logs

```sh
xi deploy --scope user --show-activation-logs
```

## Control the diff

```sh
xi deploy --scope user --diff always
xi deploy --scope user --diff never
```
