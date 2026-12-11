# How to Build and Deploy Remotely

Xi supports SSH-based remote builds and deployments. Derivations are copied to
the remote host, built there, and results transferred back.

There are two routes, and they are not interchangeable:

- **`xi deploy <target>`** for anything in your fleet. Targets are named: they
  come from a `.xi.toml` `[[push.hosts]]` entry or from a flake-discovered
  configuration. An ad-hoc `user@host` SSH spec is not a valid target name.
- **`xi os` with `--build-host` / `--target-host`** for a one-off host that is
  in no inventory. `xi deploy` carries neither flag.

## Deploy to a fleet target

Once the host is named, deploying to it is one word:

```sh
xi deploy web-01
```

Name it in `.xi.toml` if it is not a flake-discovered configuration:

```toml
[[push.hosts]]
name = "web-01"
ssh  = "root@server.example.com"
```

`ssh` takes `[user@]hostname[:port]`.

## Choose where a fleet target builds

By default xi builds locally and copies a closure in. To have the target build
itself from synced sources:

```sh
xi deploy --remote-build true web-01
```

Or set it per host, so you do not repeat the flag:

```toml
[[push.hosts]]
name         = "web-01"
ssh          = "root@server.example.com"
remote-build = true
```

To let the target fetch the closure from its own substituters rather than
receiving it over SSH:

```sh
xi deploy --copy-via target web-01
```

## Build on a remote builder, activate here

This is an `xi os` flow. `xi deploy` has no `--build-host`:

```sh
xi os test --build-host user@builder.example.com    # this session only
xi os boot --build-host user@builder.example.com    # next boot
xi os build --build-host user@builder.example.com   # build only
```

The flow:

1. Evaluate locally
2. Copy derivations to the remote builder via `nix copy`
3. Build on the remote host
4. Copy results back to the local machine
5. Activate locally (`test`/`boot` only)

## Rebuild a one-off host that is in no inventory

Also an `xi os` flow, since `xi deploy` has no `--target-host`:

```sh
xi os test --target-host root@server.example.com
xi os boot --target-host root@server.example.com
```

The flow:

1. Evaluate locally
2. Build locally
3. Copy closure to the target
4. Activate on the target over SSH

`test` activates without touching the boot default; `boot` sets the boot default
without activating. If you want both, as the removed `switch` verb did, give the
host a `[[push.hosts]]` entry and use `xi deploy` instead.

## Build remotely and deploy remotely

```sh
xi os boot --build-host builder@build.local --target-host root@prod.local
```

## Host specification formats

```sh
--target-host hostname
--target-host user@hostname
--target-host ssh-ng://user@hostname
--target-host user@[::1]          # IPv6
```

## SSH configuration

Xi respects your `~/.ssh/config`. For repeated connections, enable
`ControlMaster` to reuse SSH sessions:

```
Host builder.example.com
  ControlMaster auto
  ControlPath ~/.ssh/cm-%r@%h:%p
  ControlPersist 10m
```

Pass extra SSH options:

```sh
export XI_SSHOPTS="-o StrictHostKeyChecking=no"
```

Or per-invocation:

```sh
XI_SSHOPTS="-p 2222" xi deploy web-01
```

## Elevation on the remote host

By default, xi elevates with `sudo` on the remote. If the remote user is already
root, no elevation is attempted.

For passwordless sudo:

```sh
xi deploy --elevation-strategy passwordless web-01
```

For no elevation:

```sh
xi deploy --elevation-strategy none web-01
```

If the remote sudo prompts for a password interactively, give it a PTY so the
prompt reaches your terminal:

```sh
xi deploy --interactive-sudo web-01
```

## Use binary cache substitutes during copy

```sh
xi deploy --use-substitutes web-01
```

The target host fetches paths from its configured substituters instead of
receiving everything over SSH.

## Retry a flaky link

A transient SSH, rsync, or `nix copy` failure is retried three times by default.
Override it per invocation:

```sh
xi deploy --retry 5 web-01
xi deploy --retry 0 web-01   # one attempt, no retrying
```

Or per host, via `retry-attempts` in the `[[push.hosts]]` entry.

## Skip pre-activation validation

This is an `xi os` flag:

```sh
xi os test --target-host root@host --no-validate
```

Or set `XI_NO_VALIDATE=1`.

## Clean up remote processes on interrupt

Opt-in. When Ctrl+C is pressed, xi can attempt to kill remote Nix processes:

```sh
export XI_REMOTE_CLEANUP=1
xi deploy web-01
```

## Remote diff

Xi displays package diffs for remote deployments by querying the target's
current system profile over SSH before building.

## Build-location floor (opt-in)

The build-location ladder decides whether a target builds itself (remote-build)
or gets built locally and copied (closure) when nothing else resolves the
question: no `--remote-build` flag, no `.xi.toml [push]` entry (table-level or
per-host), and no Nix-module default. That floor has always defaulted to
closure: every build runs on the operator's own machine, even for a large,
genuinely remote fleet where each target building itself would spread the load
instead.

Set `XI_BUILD_FLOOR_REMOTE=1` to opt into the new floor: an unconfigured target
that is not the machine `xi deploy` is running on resolves to remote-build by
default. A target that _is_ the local machine never consults the floor at all;
nothing changes there.

Every existing override still outranks the floor, highest first:
`--remote-build` on the command line, a per-host `[[push.hosts]]` entry, the
table-level `.xi.toml [push] remote-build`, then the Nix-module default. Only
the answer when none of those apply changes.

This is a one-release opt-in before the floor flips by default. To keep today's
closure-built-by-operator behavior once that happens, set `remote-build = false`
at the table level in `.xi.toml [push]` (or the equivalent Nix-module option)
once, before the opt-in window ends. `xi deploy` prints this same fix as a
one-time warning whenever a rollout resolves at least one target through the new
floor.
