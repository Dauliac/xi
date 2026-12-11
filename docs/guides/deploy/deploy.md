# How to deploy configurations

`xi deploy` is the single activation verb. It replaced `xi os switch`,
`xi home switch`, `xi darwin switch`, `xi system switch`, `xi push`, and
`xi deploy-legacy`; none of those parse any more.

It activates this host or remote ones, the system half or the user half, one
machine or a whole fleet. With no flags it resolves which of those you meant
from host state, and every one of those decisions has a flag that forces it. The
result does not depend on which directory you run it from.

`xi deploy --help` prints this same set of invocations as an examples section
below its flag list.

## Activate this host

```sh
xi deploy
```

Xi resolves local-versus-fleet from host state: whether this host is itself a
fleet member, whether the scope has adopted sources, whether the source tree is
dirty, and whether any inventory or flake deploy outputs exist at all.

To pin it to a local activation regardless of what a configured fleet would
imply:

```sh
xi deploy --local
```

## Activate the flake in your working directory

```sh
xi deploy --local .
```

If the tree has uncommitted edits, xi refuses: a generation no commit describes
is one nobody can reproduce. Say you meant it:

```sh
xi deploy --local . --force-dirty
```

The resulting generation is marked `dirty-source`.

If the path disagrees with the `working_dir` recorded for this scope, xi warns
and asks. With no TTY it refuses rather than guessing:

```sh
xi deploy --local . --force-working-dir
```

## Pick which half of the machine

```sh
xi deploy --scope system   # host-wide (the default)
xi deploy --scope user     # your dotfiles
xi deploy --scope all      # both, system first
```

## Force the activation mechanism

Xi detects NixOS, nix-darwin, or system-manager from host markers. Override it
when detection is wrong, or when there is nothing to detect yet:

```sh
xi deploy --mechanism nixos
xi deploy --mechanism darwin
xi deploy --mechanism system-manager
```

Without a detectable mechanism and without this flag, `xi deploy` fails and
tells you to pass it.

## Adopt a config repo on a fresh machine

A machine being adopted for the first time has no `.xi.toml` yet, so name the
branch on the command line:

```sh
xi deploy --adopt --branch main git@github.com:you/dotfiles.git
```

`--adopt` forces the positional to be read as a config repo whatever its shape.
`--no-adopt` forces the opposite reading. To re-point a scope that already has a
remote at a different one, add `--force`.

## Deploy one remote machine

```sh
xi deploy web-01
```

A single bare word is read as a target name when it matches a `.xi.toml`
`[[push.hosts]]` entry or a flake-discovered target. Anything that looks like a
path, URL, scp spec, or flake reference is read as an installable instead. When
a target name would be mistaken for one of those, force the reading:

```sh
xi deploy --target web-01
```

## Deploy several machines

```sh
xi deploy web-01 web-02
```

Two or more positionals are always a target list, never an installable.

## Deploy the whole fleet

```sh
xi deploy --fleet
```

Or a slice of it, by tag or by regex:

```sh
xi deploy --fleet --on @prod
xi deploy --fleet --on 'web-.*'
```

`--on` takes one value and is not repeatable.

## Preview without touching anything

```sh
xi deploy -n
```

Prints the resolved plan and stops. It builds nothing, copies nothing, and
activates nothing. Combine it with any selection to check what that selection
resolves to:

```sh
xi deploy --fleet --on @prod -n
```

## Choose where the build happens

By default xi evaluates and builds locally, then copies a closure to the target:

```sh
xi deploy web-01
```

To have the target rebuild from synced sources instead:

```sh
xi deploy web-01 --remote-build true
```

For finer control, name the mode directly:

```sh
xi deploy web-01 --mode closure      # operator builds, target receives a closure
xi deploy web-01 --mode sources      # sources are synced, target rebuilds
xi deploy web-01 --mode target-pull  # target pulls its own sources
```

`target-pull` is only correct when the target's own `xi-sources-daemon` can
reach the configured remote directly. An explicit `--mode` outranks whatever
`--sources-transport` and the `.xi.toml` ladder would resolve to.

To let the target substitute the closure from its own caches rather than
uploading it over a slow link:

```sh
xi deploy web-01 --copy-via target
```

## Build now, ship later

Build every selected target upfront, write a manifest, and stop before shipping
anything:

```sh
xi deploy --fleet --build-strategy batched --build-only
```

The manifest lands in the scope's state directory as `push-manifest.json`. Ship
it later without rebuilding:

```sh
xi deploy --fleet --from-manifest <path to that manifest>
```

`--build-only` is only meaningful with `--build-strategy batched`: there is
nothing to build upfront under the default interleaved strategy. It conflicts
with `--from-manifest`.

## Build without activating anything

`xi deploy` always activates what it builds. For a build-only run, use the
per-scope build verbs:

```sh
xi os build       # NixOS
xi darwin build   # nix-darwin
xi system build   # system-manager
xi home build     # home-manager
```

## Guard a risky rollout

```sh
xi deploy --fleet --ask --magic-rollback 60 --fail-fast
```

- `--ask` confirms before activating.
- `--magic-rollback 60` rolls a target back if the new generation is not
  confirmed within 60 seconds. `0`, the default, disables it.
- `--fail-fast` stops at the first failing target instead of finishing the rest.

To go faster on a fleet you trust, activate several targets at once:

```sh
xi deploy --fleet --parallel 4
```

## Survive a dropped connection

A remote-build push writes a local receipt. If your connection drops, list the
receipts and reattach:

```sh
xi deploy --reattach
```

To run something once the push reaches a terminal outcome, whether this process
observes it or a later `--reattach` does:

```sh
xi deploy web-01 --notify 'notify-send "deploy finished"'
```

## Force the deployment backend

```sh
xi deploy --backend deploy-rs
xi deploy --backend colmena
xi deploy --backend builtin
```

`auto`, the default, probes the flake: a `deploy.*` output selects deploy-rs, a
`colmenaHive` output selects colmena, otherwise xi's own SSH pipeline runs. Use
an explicit backend when your flake exposes more than one deployment output and
auto-detection picks the wrong one.

Three flags the old `deploy-legacy` verb had do not exist on `xi deploy`:

| Old flag               | Now                                                       |
| ---------------------- | --------------------------------------------------------- |
| `--confirm-timeout 90` | `--magic-rollback 90`                                     |
| `--no-magic-rollback`  | the default; `--magic-rollback 0` states it explicitly    |
| `--skip-checks`        | gone. deploy-rs `deployChecks` always run on that backend |

There is also no `--` passthrough for backend-specific flags. Configure those in
the flake or in `.xi.toml` instead.

## Show more when something fails

Activation output is swallowed by default, so a failure otherwise surfaces as a
bare exit status:

```sh
xi deploy --show-activation-logs
```

Or set `XI_SHOW_ACTIVATION_LOGS=1` globally.

For Nix evaluation tracebacks from the build itself:

```sh
xi deploy --show-trace
```

## Remote rebuild of a single host

`xi os switch --target-host` is gone. The equivalent is a one-target deploy:

| Situation                                 | Use                                     |
| ----------------------------------------- | --------------------------------------- |
| One-off remote rebuild of a single host   | `xi deploy web-01`                      |
| Fleet, tag selection, parallel activation | `xi deploy --fleet --on @tag`           |
| Rollback-on-failure needed                | `xi deploy --magic-rollback 60`         |
| Build on the target, not here             | `xi deploy web-01 --remote-build true`  |
| Non-flake config                          | `xi os build -f ...`, then `xi os test` |

`--build-host` and `--target-host` still exist on the per-scope commands for the
cases `xi deploy` does not model.

## See also

- [CLI Reference: `xi deploy`](../../reference/cli.md#xi-deploy--build-and-activate-a-configuration)
- [Remote Build](remote-build.md) — building on one host and deploying from
  another
- [Binary Cache](../repeat/binary-cache.md) — pushing built closures to a shared
  cache before deploy
