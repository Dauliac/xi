# How to Manage nix-darwin Configurations

Activation is `xi deploy`. Everything that is not activation (building, the
REPL, sources inspection) stays on `xi darwin`. If you are looking for
`xi darwin switch`, it was replaced by `xi deploy` and no longer parses.

## Activate a new configuration

On a macOS host, with sources already adopted:

```sh
xi deploy
```

To activate from a flake somewhere else on disk:

```sh
xi deploy --local /path/to/flake
```

If `XI_FLAKE` or `XI_DARWIN_FLAKE` is set, the bare `xi deploy` already uses it.

If xi cannot detect the activation mechanism, name it:

```sh
xi deploy --mechanism darwin
```

## Activate a named configuration

`xi deploy` has no `-H` flag. It infers the configuration name from the system
name. To pick a different one, name it in the installable:

```sh
xi deploy --local '.#myMac'
```

Xi adds the `darwinConfigurations` prefix, so `.#myMac` resolves to
`darwinConfigurations.myMac`. `-H, --hostname` is still available on
`xi darwin build`.

## Preview what would happen

Print the resolved plan without building or activating:

```sh
xi deploy -n
```

## Build without activating

```sh
xi darwin build
```

`xi deploy` always activates what it builds, so this is the only way to get a
build-only run for this scope.

## Enter a REPL

```sh
xi darwin repl
```

## Update inputs before activating

`xi deploy` carries no `--update` flag. Update first, then activate:

```sh
xi update           # all inputs
xi update nixpkgs   # one input, by name
xi deploy
```

`xi darwin build` still accepts `-u, --update` and `-U, --update-input <INPUT>`
directly.

## Show activation logs

Activation output is hidden by default. nix-darwin's activation scripts are
chatty, so a failure otherwise surfaces as a bare exit status:

```sh
xi deploy --show-activation-logs
```

Or set `XI_SHOW_ACTIVATION_LOGS=1` globally.
