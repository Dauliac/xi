# CLI Reference

Every xi command, subcommand, and flag. Reference — describes what exists, does
not instruct. For task-oriented instructions, see the
[how-to guides](../README.md#how-to-guides--achieve-a-specific-goal).

## Command groups

| Group            | Commands                                                                                |
| ---------------- | --------------------------------------------------------------------------------------- |
| Per-scope ops    | `os`, `home`, `darwin`, `system`                                                        |
| Flake operations | `build`, `check`, `run`, `fmt`, `show`, `init`, `update`, `ci`, `lib`, `test`, `doctor` |
| Deployment       | `deploy`                                                                                |
| Development      | `develop`, `search`, `repl`, `vm`                                                       |
| Agentic          | `agent`, `auth`                                                                         |
| Maintenance      | `cache`, `clean`, `nix`, `completions`                                                  |

Activation is owned by one verb,
[`xi deploy`](#xi-deploy--build-and-activate-a-configuration). The per-scope
commands own everything `deploy` does not: building without activating,
generation inspection and rollback, images, the Nix REPL, and sources and
deployment-status inspection. The four `xi <scope> switch` verbs no longer
exist.

## Global options

```
xi [OPTIONS] <COMMAND>
```

| Option                                | Description                                                                               |
| ------------------------------------- | ----------------------------------------------------------------------------------------- |
| `-v, --verbose`                       | Increase log verbosity (repeat: `-vv`, `-vvv`, `-vvvv`)                                   |
| `-e, --elevation-strategy <STRATEGY>` | Privilege elevation: `auto`, `none`, `passwordless`, or `program:<path>` (doas/sudo/run0) |

## Per-scope operations

### xi os — NixOS builds, generations, and images

```
xi os <SUBCOMMAND> [INSTALLABLE] [OPTIONS]
```

| Subcommand    | Description                                      |
| ------------- | ------------------------------------------------ |
| `boot`        | Build and set as boot default without activation |
| `test`        | Build and activate without setting boot default  |
| `build`       | Build only, leave result in `./result`           |
| `repl`        | Load configuration in interactive REPL           |
| `info`        | List system generations                          |
| `rollback`    | Revert to previous generation                    |
| `build-vm`    | Build a VM activation script                     |
| `build-image` | Build a disk image                               |
| `sources`     | Inspect and manage this scope's config repo      |

There is no `switch` subcommand. Build, activate, and set as boot default is
`xi deploy --mechanism nixos`.

Flags for `boot` / `test` / `build`:

| Option                        | Description                      |
| ----------------------------- | -------------------------------- |
| `-H, --hostname <NAME>`       | NixOS configuration hostname     |
| `-s, --specialisation <NAME>` | Activate a named specialisation  |
| `-S, --no-specialisation`     | Ignore any active specialisation |
| `--install-bootloader`        | Force bootloader installation    |
| `--build-host <HOST>`         | Build on remote host (SSH)       |
| `--target-host <HOST>`        | Deploy to remote host (SSH)      |
| `-R, --bypass-root-check`     | Allow running as root (advanced) |
| `--no-validate`               | Skip pre-activation validation   |
| `--show-activation-logs`      | Show activation output           |

`-H`, `-s`, `-S`, `--install-bootloader`, `--build-host`, and `--target-host`
exist here only. `xi deploy` does not accept them.

Plus the [common build options](#common-build-options) and
[cache push options](#cache-push-options).

`xi os info`:

| Option              | Description        |
| ------------------- | ------------------ |
| `--fields <FIELDS>` | Columns to display |

`xi os rollback`:

| Option     | Description                            |
| ---------- | -------------------------------------- |
| `--to <N>` | Rollback to specific generation number |

`xi os build-vm`:

| Option                  | Description              |
| ----------------------- | ------------------------ |
| `-B, --with-bootloader` | Include bootloader in VM |
| `--run`                 | Launch VM after build    |

`xi os build-image`:

| Option                      | Description                                     |
| --------------------------- | ----------------------------------------------- |
| `--image-variant <VARIANT>` | Image variant from `config.system.build.images` |

### xi home — Home Manager

```
xi home <SUBCOMMAND> [INSTALLABLE] [OPTIONS]
```

| Subcommand | Description                                 |
| ---------- | ------------------------------------------- |
| `build`    | Build only                                  |
| `repl`     | Load in REPL                                |
| `sources`  | Inspect and manage this scope's config repo |
| `status`   | Report this scope's deployment              |

There is no `switch` subcommand. Build and activate is `xi deploy --scope user`.

| Option                         | Description                                        |
| ------------------------------ | -------------------------------------------------- |
| `-c, --configuration <NAME>`   | Home configuration name (defaults to `$USER`)      |
| `-s, --specialisation <NAME>`  | Activate a named specialisation                    |
| `-S, --no-specialisation`      | Ignore any active specialisation                   |
| `-b, --backup-extension <EXT>` | Suffix to append when backing up conflicting files |
| `--build-host <HOST>`          | Build on remote host (SSH)                         |
| `--show-activation-logs`       | Show activation output                             |

`xi home status`:

| Option   | Description                                             |
| -------- | ------------------------------------------------------- |
| `--json` | Emit the house JSON envelope instead of a human summary |

Plus the [common build options](#common-build-options) and
[cache push options](#cache-push-options).

### xi darwin — nix-darwin

```
xi darwin <SUBCOMMAND> [INSTALLABLE] [OPTIONS]
```

| Subcommand | Description                                 |
| ---------- | ------------------------------------------- |
| `build`    | Build only                                  |
| `repl`     | Load in REPL                                |
| `sources`  | Inspect and manage this scope's config repo |

There is no `switch` subcommand. Build and activate is
`xi deploy --mechanism darwin`.

| Option                    | Description                                             |
| ------------------------- | ------------------------------------------------------- |
| `-H, --hostname <NAME>`   | Darwin configuration hostname (defaults to system name) |
| `--build-host <HOST>`     | Build on remote host (SSH)                              |
| `-R, --bypass-root-check` | Allow running as root                                   |
| `--show-activation-logs`  | Show activation output                                  |

Plus the [common build options](#common-build-options) and
[cache push options](#cache-push-options).

### xi system — system-manager

For non-NixOS Linux managed by
[system-manager](https://github.com/numtide/system-manager).

```
xi system <SUBCOMMAND> [INSTALLABLE] [OPTIONS]
```

| Subcommand  | Description                                            |
| ----------- | ------------------------------------------------------ |
| `build`     | Build only                                             |
| `sources`   | Inspect and manage this scope's config repo            |
| `status`    | Report this scope's deployment                         |
| `uninstall` | Reverse a prior `--mechanism system-manager` bootstrap |

There is no `switch` subcommand. Build and activate is
`xi deploy --mechanism system-manager`.

`uninstall` reads `bootstrap-receipt.json` and undoes every recorded action in
last-applied-first order, including a delegated Nix install. It refuses when
this host has no receipt.

| Option                    | Description                           |
| ------------------------- | ------------------------------------- |
| `-H, --hostname <NAME>`   | system-manager configuration hostname |
| `-R, --bypass-root-check` | Allow running as root                 |
| `--show-activation-logs`  | Show activation output                |

Plus the [common build options](#common-build-options) and
[cache push options](#cache-push-options).

### xi &lt;scope&gt; sources

Available on all four scopes: `xi os sources`, `xi home sources`,
`xi darwin sources`, `xi system sources`. Reads config and the state directory
only. It never evaluates a flake, so it needs no working `nix` binary.

```
xi <scope> sources <SUBCOMMAND> [OPTIONS]
```

| Subcommand | Description                                                    |
| ---------- | -------------------------------------------------------------- |
| `status`   | Report the sources model for this scope as a JSON envelope     |
| `diff`     | Diff the remote, the sources dir, and the working dir          |
| `sync`     | Copy the sources dir over the working dir, one way             |
| `cache`    | Prestage, unstage, or inspect this scope's binary-cache config |
| `log`      | Read the gitops daemon's structured log for this scope         |
| `events`   | List the gitops daemon's structured events for this scope      |

## Flake operations

Each command below is a **top-level** xi subcommand. There is no `xi flake ...`
group.

### xi build — build a flake output

```
xi build [INSTALLABLE] [OPTIONS]
```

| Option                  | Description                                        |
| ----------------------- | -------------------------------------------------- |
| `--all`                 | Build every buildable output in one aggregate      |
| `--recursive`           | Build subflakes recursively (implies `--all`)      |
| `-o, --out-link <PATH>` | Result symlink location                            |
| `--no-link`             | Don't create result symlink                        |

Plus the [common build options](#common-build-options) and
[cache push options](#cache-push-options).

### xi check — run flake checks

```
xi check [TARGET] [OPTIONS]
```

Positional `TARGET` selects a specific check attribute. Without it, runs every
check in `checks.<system>`.

Plus the [common build options](#common-build-options).

### xi run — run a flake app or nixpkgs package

```
xi run [INSTALLABLE] [OPTIONS]
```

Runs the app at `apps.<system>.<name>` (or `packages.<system>.<name>.exePath`).

| Option                | Description                                                      |
| --------------------- | ---------------------------------------------------------------- |
| `-l, --locate`        | Locate mode: treat argument as a command name and search nixpkgs |
| `--shell`             | Locate mode: open a shell with the resolved package in `PATH`    |
| `--install`           | Locate mode: install the resolved package to your user profile   |
| `--cache-level <0-2>` | Locate mode cache: `0` disable, `1` choice only, `2` full        |

Locate mode approximates the `comma` workflow:
`xi run --locate ffmpeg -- -i in.mp4 out.mp4` finds `ffmpeg` in nixpkgs and runs
it once. See also `XI_RUN_LOCATE` and the `[locate]` config section.

Plus the [common build options](#common-build-options).

### xi fmt — format the tree

```
xi fmt [FLAKE_REF] [OPTIONS]
```

| Option                | Description                                                                                    |
| --------------------- | ---------------------------------------------------------------------------------------------- |
| `--backend <BACKEND>` | `auto` (default), `flake` (use the flake's own `formatter`), or a custom formatter binary name |

Plus the [common build options](#common-build-options).

### xi show — display flake outputs

```
xi show [FLAKE_REF] [OPTIONS]
```

| Option             | Description                                            |
| ------------------ | ------------------------------------------------------ |
| `-j, --json`       | JSON output                                            |
| `--raw`            | Pass through `nix flake show` output verbatim          |
| `-a, --all`        | Include internal outputs (`debug`, `allSystems`, etc.) |
| `-t, --show-trace` | Display error tracebacks                               |

Empty per-system categories (e.g. `legacyPackages`) are hidden unless `--all` is
given.

### xi init — initialise a flake

```
xi init [OPTIONS]
```

| Option                 | Description                                |
| ---------------------- | ------------------------------------------ |
| `-T, --template <REF>` | Template flake ref (e.g. `templates#full`) |

### xi update — update flake inputs

```
xi update [INPUTS...] [OPTIONS]
```

Without inputs, updates every input. With one or more input names, updates only
those.

| Option               | Description                           |
| -------------------- | ------------------------------------- |
| `-f, --flake <REF>`  | Flake to update (defaults to `.`)     |
| `--commit-lock-file` | Git-commit the resulting `flake.lock` |

Plus the [common build options](#common-build-options).

### xi ci — CI pipeline

Multi-phase validation and build. Suitable for CI systems and pre-merge checks.

```
xi ci [FLAKE_REF] [OPTIONS]
```

| Option                  | Description                                        |
| ----------------------- | -------------------------------------------------- |
| `-n, --dry-run`         | Print the plan without executing                   |
| `--no-lock-check`       | Skip `flake.lock` sync verification                |
| `--no-eval`             | Skip all-systems evaluation                        |
| `--no-build`            | Skip building (validation-only run)                |
| `--no-ifd`              | Disallow import-from-derivation                    |
| `--current-system-only` | Only run against the current system                |
| `--recursive`           | Validate and build subflakes                       |
| `--no-health-check`     | Skip the `xi doctor` phase                         |
| `--no-test`             | Skip `runTests` evaluation                         |
| `--no-lib-eval`         | Skip `lib` deep-eval                               |
| `--continue-on-error`   | Don't stop on first failure                        |

Plus the [common build options](#common-build-options).

### xi lib — inspect lib outputs

```
xi lib [FLAKE_REF] [OPTIONS]
```

| Option             | Description                                       |
| ------------------ | ------------------------------------------------- |
| `-E, --eval`       | Deep-evaluate lib outputs with `builtins.deepSeq` |
| `-t, --show-trace` | Display error tracebacks                          |

### xi test — run flake tests

```
xi test [FLAKE_REF] [OPTIONS]
```

| Option                   | Description                                                                                              |
| ------------------------ | -------------------------------------------------------------------------------------------------------- |
| `--backend <BACKEND>...` | Restrict to specific backends (repeatable). Choices: `run-tests`, `checks`, `nix-unit`, `nixt`, `namaka` |
| `-F, --filter <PATTERN>` | Glob filter on test names                                                                                |
| `-l, --list`             | List detected tests without running                                                                      |
| `--format <FORMAT>`      | `pretty` (default) or `json`                                                                             |
| `--review`               | Interactive snapshot review (namaka backend)                                                             |
| `-w, --watch`            | Re-run on file changes                                                                                   |

Plus the [common build options](#common-build-options).

### xi doctor — diagnose the flake

```
xi doctor [FLAKE_REF]
```

Checks flake input freshness, nixpkgs branch age, IFD, and other health signals.
Thresholds are configured in the `[doctor]` section of `.xi.toml`.

## Deployment

### xi deploy — build and activate a configuration

```
xi deploy [TARGETS...] [OPTIONS]
```

The single activation verb. It replaced the four `xi <scope> switch` verbs, the
`push` verb, and `deploy-legacy`. None of those parse any more.

With no flags, `xi deploy` resolves what to do from host state, in this order:
an explicit target list, then whether this host is itself a fleet member, then
whether the scope has adopted sources, then whether the relevant tree is dirty,
then whether any inventory or flake deploy outputs exist, then whether the
cached fleet digest still matches. Every one of those decisions has a flag that
forces it. The result does not depend on the current working directory.

`xi deploy` always activates what it builds. Building without activating is the
per-scope `build` subcommands.

#### Positionals

| Form                                  | Read as                                     |
| ------------------------------------- | ------------------------------------------- |
| no positional                         | this scope's recorded source                |
| one bare word matching a known target | a fleet target name                         |
| one other positional                  | a path, URL, scp spec, or flake installable |
| two or more positionals               | always a target list, never an installable  |

A known target is a `.xi.toml` `[[push.hosts]]` entry or a flake-discovered
target name. `--target` forces the target reading; `--adopt` and `--no-adopt`
force the installable reading.

#### Where

| Option                    | Description                                                              |
| ------------------------- | ------------------------------------------------------------------------ |
| `--target <TARGET>`       | Force every positional to be read as a fleet target name                 |
| `--scope <SCOPE>`         | `system` (default), `user`, or `all` (both, in sequence)                 |
| `--mechanism <MECHANISM>` | `nixos`, `darwin`, or `system-manager`, bypassing host detection         |
| `--local`, `--here`       | Activate locally, bypassing the fleet-rollout branch                     |
| `--fleet`                 | Force a whole-fleet rollout, bypassing the local-activation branches     |
| `--on <ON>`               | Filter discovered targets by tag (`@tag`) or by regex                    |
| `--branch <BRANCH>`       | Branch to track on the adopted remote                                    |
| `--adopt`                 | Read the positional as a config repo to adopt, whatever its shape        |
| `--no-adopt`              | Read the positional as a flake installable, whatever its shape           |
| `--force`                 | Allow re-pointing this scope at a different remote                       |
| `--force-dirty`           | Evaluate the working dir even when its tree is dirty                     |
| `--force-working-dir`     | Build from a positional that disagrees with the configured `working_dir` |

`--on` takes a single value and is not repeatable.

#### How it builds

| Option                            | Description                                                      |
| --------------------------------- | ---------------------------------------------------------------- |
| `--backend <BACKEND>`             | `auto` (default), `deploy-rs`, `colmena`, `builtin`              |
| `--mode <MODE>`                   | `closure`, `sources`, or `target-pull`                           |
| `--remote-build <true\|false>`    | Build on the target instead of copying a closure in              |
| `--sources-transport <TRANSPORT>` | `operator-copy` or `target-pull`                                 |
| `--build-strategy <STRATEGY>`     | `interleaved` (default) or `batched`                             |
| `--build-only`                    | Build every target upfront, write a manifest, ship nothing       |
| `--from-manifest <PATH>`          | Ship a previously built manifest instead of building             |
| `--copy-via <VIA>`                | `local` (default) or `target`                                    |
| `--parallel <N>`                  | Targets to activate concurrently (default `1`)                   |
| `--retry <N>`                     | Retry attempts for a transient SSH, rsync, or `nix copy` failure |
| `--phase <CSV>`                   | Bring-up phases to run (default `activate`)                      |
| `--interactive-sudo`              | Allocate a PTY so a remote sudo prompt reaches the terminal      |
| `-d, --diff <DIFF>`               | Package diff display                                             |
| `-o, --out-link <PATH>`           | Where to save the result link                                    |
| `--show-activation-logs`          | Show the activation script's own output                          |

`--backend auto` probes the flake: a `deploy.*` output selects deploy-rs, a
`colmenaHive` output selects colmena, otherwise xi's own SSH pipeline runs.

`--build-only` is only meaningful with `--build-strategy batched`, and conflicts
with `--from-manifest`. The manifest it writes lands in the scope's state
directory as `push-manifest.json`.

Left unset, `--sources-transport` resolves through a per-host `.xi.toml`
`[[push.hosts]]` override, then the table-level `[push] sources-transport`
default, then the compiled floor `operator-copy`. An explicit `--mode` outranks
whatever it resolves to. `--retry` resolves through the same ladder with a
compiled floor of `3`; `--retry 0` means one attempt and no retrying.

#### Safety

| Option                       | Description                                                                           |
| ---------------------------- | ------------------------------------------------------------------------------------- |
| `-n, --dry`, `--dry-run`     | Print the resolved plan only; build, copy, and activate nothing                       |
| `-a, --ask`                  | Ask for confirmation                                                                  |
| `--magic-rollback <SECONDS>` | Seconds to confirm the new generation in before rolling back (`0` = off, the default) |
| `--fail-fast`                | Stop at the first failing target instead of finishing the rest                        |
| `--reattach [<PUSH_ID>]`     | Reattach to a remote-build push; with no id, list local receipts                      |
| `--notify <COMMAND>`         | Run `COMMAND` once when a terminal outcome for this push is observed                  |

Plus the [common build options](#common-build-options) and
[cache push options](#cache-push-options).

#### Flags the switch verbs had and `deploy` does not

`xi deploy` does not accept `-H, --hostname`, `-s, --specialisation`,
`-S, --no-specialisation`, `--install-bootloader`, `--build-host`,
`--target-host`, `--update`, or `--update-input`. Those remain on the per-scope
commands only.

For worked invocations, see `xi deploy --help`, which prints an examples section
below its flag list, and the [deploy guide](../guides/deploy/deploy.md).

## Development

### xi develop — devshell management

```
xi develop [SUBCOMMAND] [OPTIONS]
```

Without a subcommand, enters the devshell for the current directory.

| Subcommand         | Description                                           |
| ------------------ | ----------------------------------------------------- |
| _(none)_           | Enter devshell for the current flake                  |
| `trust [TARGET]`   | Trust this flake for auto-activation on `cd`          |
| `untrust [TARGET]` | Revoke trust                                          |
| `activate <SHELL>` | Emit shell activation script for `bash`/`zsh`/`fish`  |
| `switch <TARGET>`  | Switch the active async devshell                      |
| `clean`            | Remove cached state for the current flake             |
| `daemon`           | Manage the background daemon: `start`/`stop`/`status` |
| `exec -- <CMD>`    | Run a command inside the devshell then exit           |
| `list`             | List packages in the active devshell                  |
| `status`           | Show active devshells                                 |

| Option                | Description                                   |
| --------------------- | --------------------------------------------- |
| `-c, --command <CMD>` | Run command then exit (when entering a shell) |
| `--flake <REF>`       | Target a different flake                      |
| `-s, --shell <SHELL>` | Force shell type (bash / zsh / fish)          |
| `--all`               | Apply to all cached flakes (`clean`)          |
| `--paths`             | Show store paths (`list`)                     |
| `--json`              | JSON output (`list`)                          |

Plus the [common build options](#common-build-options).

### xi search — package and option search

```
xi search [MODE] [OPTIONS] <QUERY>
```

If no mode is given, uses `--default-search` (or `XI_DEFAULT_SEARCH`, or
`packages`).

| Mode       | Description                                                       |
| ---------- | ----------------------------------------------------------------- |
| `packages` | Search Nixpkgs packages (default)                                 |
| `options`  | Search NixOS / Home Manager / darwin module options               |
| `offline`  | Search local [spam-db](https://github.com/feel-co/spam) databases |
| `prs`      | Search Nixpkgs pull requests                                      |
| `issues`   | Search Nixpkgs issues                                             |

| Option                    | Modes                          | Description                                 |
| ------------------------- | ------------------------------ | ------------------------------------------- |
| `--json`                  | all                            | JSON output                                 |
| `--limit <N>`             | packages, options, prs, issues | Result limit (default: 30)                  |
| `-c, --channel <CH>`      | packages, options              | Nixpkgs channel (default: `nixos-unstable`) |
| `-P, --platforms`         | packages                       | Show supported platforms                    |
| `--scope <SCOPE>`         | options                        | `nixpkgs`, `home-manager`, or `all`         |
| `-D, --db <PATH>`         | offline                        | SPAM database path (repeatable, required)   |
| `-d, --days <N>`          | prs, issues                    | Time window (default: 15)                   |
| `--default-search <MODE>` | (top-level)                    | Default when no mode is given               |

`xi search prs` reads a GitHub token from, in order: `GH_TOKEN`,
`$XDG_STATE_HOME/xi/github-token`, `~/.local/state/xi/github-token`.

### xi vm - declarative multi-VM dev-space lifecycle

```
xi vm [--flake <REF>] <SUBCOMMAND>
```

Operates on `xi.vm.<name>` entries declared by the flake at `--flake` (default
`.`). See [`docs/guides/develop/vm.md`](../guides/develop/vm.md).

| Subcommand             | Description                                                                                |
| ---------------------- | ------------------------------------------------------------------------------------------ |
| `list`                 | Every declared VM with its status                                                          |
| `build [NAME\|--all]`  | `--dev` (default)/`--test`, `-B/--with-bootloader`                                         |
| `check [NAME\|--all]`  | `--json`, `--build-only` (boot-free pre-check)                                             |
| `start [NAME\|--all]`  | `--graphical`/`--headless`, `--background`, `--allow-port-fallback`, `-B`                  |
| `stop [NAME\|--all]`   | Terminate a backgrounded instance                                                          |
| `connect NAME`         | SSH in with the xi-managed keypair; `--console` is unimplemented (see `docs/guides/develop/vm.md`) |
| `status [NAME\|--all]` | `--json`                                                                                   |

`kind = "nixos"` only for `start`/`stop`/`connect`; `kind = "distro"` supports
`list`/`build`/`check`/`start` (foreground only).

## Agentic

### xi agent: structured project context

```
xi agent <SUBCOMMAND> [OPTIONS]
```

Every subcommand writes one or more `xi.agent/v1` JSON envelopes to stdout and
human-readable progress to stderr. The envelope is specified in
[The `xi.agent/v1` Envelope](agent-envelope.md).

| Subcommand | Description                                                   |
| ---------- | ------------------------------------------------------------- |
| `context`  | One-shot context: outputs, devshell, git, and validation plan |
| `outputs`  | Enumerate flake outputs classified by kind                    |
| `devshell` | Report the xi-develop daemon's view of the current devshell   |
| `stage`    | List files that would not be visible to a Nix build           |
| `manifest` | List files reachable from `flake.nix`                         |
| `validate` | Emit or execute the validation plan for this project          |
| `install`  | Install embedded skills into agent runtimes                   |

#### xi agent context

| Option              | Description                                                      |
| ------------------- | ---------------------------------------------------------------- |
| `--system <SYSTEM>` | Override the current system (defaults to running system)         |
| `--no-daemon`       | Do not open the daemon socket; `devshell.state` is `not-running` |

#### xi agent outputs

| Option              | Description                                           |
| ------------------- | ----------------------------------------------------- |
| `--all-systems`     | Enumerate outputs for every system the flake declares |
| `--system <SYSTEM>` | Restrict enumeration to this system                   |
| `--include-hidden`  | Include categories normally hidden from `xi show`     |

#### xi agent devshell

| Option              | Description                                                                        |
| ------------------- | ---------------------------------------------------------------------------------- |
| `--timeout-ms <MS>` | Milliseconds to wait for the daemon before degrading the response (default: `500`) |

#### xi agent stage

No options.

#### xi agent manifest

No options.

#### xi agent validate

| Option        | Description                                     |
| ------------- | ----------------------------------------------- |
| `--run`       | Execute the plan instead of emitting it         |
| `--fail-fast` | Stop at the first blocking failure when running |

With `--run`, this command emits a stream of envelopes rather than one. See
[the `validate --run` stream](agent-envelope.md#the-validate---run-stream).

#### xi agent install

| Option              | Description                                                                              |
| ------------------- | ---------------------------------------------------------------------------------------- |
| `--scope <SCOPE>`   | `user` (`~/.claude`, `~/.codex`) or `project` (`./.claude`, `./.codex`). Default: `user` |
| `--target <TARGET>` | `all`, `claude-code`, or `codex`. Default: `all`                                         |
| `--force`           | Rewrite files even when their SHA-256 already matches                                    |
| `--dry-run`         | Print the plan without writing anything                                                  |

### xi auth: Nix access tokens

```
xi auth <SUBCOMMAND> [ARGS]...
```

Manages the `access-tokens` Nix needs to fetch a private flake input. Not a
command of xi's own: it runs [`nix-auth`](https://github.com/numtide/nix-auth)
and gets out of the way.

| Subcommand | Description                                                   |
| ---------- | ------------------------------------------------------------- |
| `login`    | Log in to a git forge: GitHub, GitLab, Gitea, Forgejo, others |
| `status`   | Show configured tokens and their validity                     |
| `logout`   | Remove a stored token                                         |

Requires no flake. `xi auth` is one of the few commands that declares no flake
features, so it works from any directory.

#### Arguments are forwarded verbatim

Every subcommand takes trailing arguments and passes them to `nix-auth`
unchanged, including ones that start with a hyphen. xi parses the subcommand
name and nothing after it:

```sh
xi auth login gitlab.company.com --provider gitlab --client-id <id>
```

So `nix-auth`'s own documentation is the reference for everything past the
subcommand. xi adds no flags of its own and renames none of its.

#### What xi does and does not do

`stdin`, `stdout` and `stderr` are inherited by the child process, so the OAuth
device flow is interactive and the output you see is `nix-auth`'s, not styled by
xi. The exit status is passed through: when `nix-auth` exits non-zero, xi exits
with that same code.

Writing the token is `nix-auth`'s job, not xi's. It stores tokens in
`~/.config/nix/access-tokens.conf` with mode 0600, which `nix.conf` picks up
through an `!include access-tokens.conf` line. No xi code reads or writes that
file.

#### `nix-auth` must be on PATH

xi resolves the binary by searching `PATH` at the moment you run the command.
When it is absent, the command fails before anything else happens, and says:

```
could not find `nix-auth` on PATH: <reason>
install it with `nix profile install github:numtide/nix-auth`, or ensure the
xi package's runtime PATH includes it
```

## Maintenance

### xi cache — binary cache push queue

```
xi cache <SUBCOMMAND>
```

| Subcommand | Description            |
| ---------- | ---------------------- |
| `status`   | Show pending pushes    |
| `retry`    | Drain the push queue   |
| `clear`    | Delete pending entries |

`xi cache retry`:

| Option               | Description                          |
| -------------------- | ------------------------------------ |
| `--clear-on-failure` | Discard entries that fail            |
| `--max-age-days <N>` | Only retry entries newer than N days |
| `--max-size <N>`     | Limit queue size                     |

### xi clean — garbage collection

```
xi clean <TARGET> [OPTIONS]
```

| Target           | Description                  |
| ---------------- | ---------------------------- |
| `all`            | All profiles (system + user) |
| `user`           | Current user's profiles      |
| `profile <PATH>` | Specific profile path        |

| Option                        | Description                              |
| ----------------------------- | ---------------------------------------- |
| `-k, --keep <N>`              | Minimum generations to keep (default: 1) |
| `-K, --keep-since <DURATION>` | Keep entries within duration             |
| `-n, --dry-run`               | Dry run                                  |
| `-a, --ask`                   | Confirm before deleting                  |
| `--no-gc`                     | Skip `nix store gc`                      |
| `--no-gcroots`                | Skip GC-root cleanup                     |
| `--no-direnv`                 | Preserve direnv GC roots                 |
| `--optimise`                  | Run `nix-store --optimise` afterwards    |
| `--max <BYTES>`               | Limit to `nix store gc --max`            |
| `--keep-one`                  | Keep one active direnv GC root           |
| `-x, --cross-filesystems`     | Cross filesystem boundaries              |

### xi nix — transparent nix proxy

```
xi nix [--unwrap] <ARGS...>
```

Intercepts and routes to enhanced xi implementations:

| nix invocation     | Handled by   |
| ------------------ | ------------ |
| `nix build`        | `xi build`   |
| `nix flake check`  | `xi check`   |
| `nix fmt`          | `xi fmt`     |
| `nix flake show`   | `xi show`    |
| `nix develop`      | `xi develop` |
| `nix run`          | `xi run`     |
| `nix flake init`   | `xi init`    |
| `nix flake update` | `xi update`  |

Anything else is passed through to `nix` verbatim.

| Option              | Description                                |
| ------------------- | ------------------------------------------ |
| `--unwrap`, `--raw` | Bypass xi enhancements — call the real nix |

Set `XI_UNWRAP=1` for the same effect environment-wide.

### xi completions — generate shell completions

```
xi completions <SHELL>
```

Shells: `bash`, `zsh`, `fish`, `elvish`, `powershell`, `nushell`.

## Common build options

Applied to every command that ends up invoking `nix build` (`os`, `home`,
`darwin`, `system`, `build`, `check`, `run`, `fmt`, `ci`, `test`, `update`,
`develop`).

| Option                           | Env                      | Description                           |
| -------------------------------- | ------------------------ | ------------------------------------- |
| `-j, --max-jobs <N>`             | `XI_MAX_JOBS`            | Parallel build jobs                   |
| `-k, --keep-going`               | `XI_KEEP_GOING`          | Continue on failure                   |
| `-t, --show-trace`               | `XI_SHOW_TRACE`          | Detailed Nix error traces             |
| `--impure`                       | `XI_IMPURE`              | Allow impure evaluation               |
| `--offline`                      | `XI_OFFLINE`             | No network access                     |
| `--accept-flake-config`          | `XI_ACCEPT_FLAKE_CONFIG` | Trust flake `nixConfig`               |
| `--refresh`                      | —                        | Force refresh of flake inputs         |
| `--override-input <INPUT> <REF>` | `XI_OVERRIDE_INPUT`      | Override a flake input (repeatable)   |
| `--option <NAME> <VALUE>`        | —                        | Nix configuration option (repeatable) |

## Cache push options

Applied to every command that builds outputs (`os`, `home`, `darwin`, `system`,
`build`).

| Option                | Env              | Description                                        |
| --------------------- | ---------------- | -------------------------------------------------- |
| `--push-to <URL>`     | `XI_CACHE_URL`   | Nix store URI (`s3://`, `ssh://`, `file://`)       |
| `--push-cmd <CMD>...` | —                | External push command (e.g. `cachix push mycache`) |
| `--sign-key <PATH>`   | `XI_SIGNING_KEY` | Path to secret signing key                         |
| `--no-push`           | —                | Disable cache push for this run                    |
| `--async-push`        | `XI_CACHE_ASYNC` | Queue push and return immediately                  |

## Installable resolution

When a positional argument is given, xi resolves it in this order:

1. `/nix/store/...` — store path (used directly)
2. `--file <PATH>` — file-mode evaluation
3. `--expr <EXPR>` — expression-mode evaluation
4. Everything else — flake reference with optional `#attribute.path`

Environment fallback for flake references (in priority order):

`XI_OS_FLAKE` → `XI_HOME_FLAKE` → `XI_DARWIN_FLAKE` → `XI_SYSTEM_FLAKE` →
`XI_FLAKE`.
