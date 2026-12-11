# Invocation map: 131 invocations to seventeen views

This closes task 1.5 and is the evidence for SC-ODS-020. It exists because the
view set was derived from a corpus of broken builds, and a set derived from
fifteen streaming invocations has no way to know whether it covers the other
hundred and sixteen. The only way to find out is to enumerate them and assign
each one, which is what follows.

## What was counted

`lab/nix-error-dx/harness/cli_harvest.py` walks the clap tree and emits one
`########## xi <path> --help ##########` block per command path into
`lab/nix-error-dx/logs/_help-tree.txt`. Counted independently here:
`grep -c '^########## '` reports **131**, which matches the figure in
`proposal.md`, `design.md` and the `xi-output-views` delta. Every name in the
tables below is the harvested path verbatim, checked by set difference against
the harvest (zero names in the map that are not in the harvest, zero names in
the harvest that are not in the map). `lab/` is untracked and excluded from the
nix fileset, so the mapping is embedded here rather than referenced: nothing in
this document, and nothing in task 2.8's golden tests, may depend on `lab/`
existing.

The harvest is 131 `--help` invocations, so taken literally all 131 render
`help.usage` and the map would say nothing. What is mapped is therefore the
**command path**, assigned the view its own work produces. Three alternates are
universal and are not repeated per row:

- `help.usage` for any path invoked with `--help`, `-h` or (after task 0.2)
  `xi help <path>`, which is all 131;
- `report.failure` for any path's failure, which is all 131;
- `report.failure · usage` for any path's parse error, which is all 131, plus
  the two invocations the probe captured that are not command paths at all
  (`xi help` and `xi buidl`).

Where a path's primary surface is itself help, because the path only dispatches
to subcommands, the row reads `help.usage` as the primary rather than as an
alternate. There are 26 such parent nodes, 24 of which do nothing but dispatch
(`xi develop` and `xi search` both take arguments of their own and so are mapped
to the work they do).

## Reading the tables

`today` is the view the current output is a specimen of, or `none` when the
invocation produces no xi surface the view set describes. `after` is the view it
takes once the absorptions proposed in "The holes" below are adopted; `=` means
unchanged. `mutates` names the state changed on disk or on a host, blank where
the invocation only reads. `holes` carries the tags from the next section.

The block lists are the `xi-view` `Block` variants from
`crates/xi-view/src/views.rs`, which is the authoritative inventory: the six
primitives (`Frame`, `Tree`, `StatusList`, `Bar`, `KeyVal`, `Summary`) and the
eight components (`HealthCheck`, `Inventory`, `ResolvedPlan`, `ConfigLocation`,
`StepBoard`, `Usage`, `ReplTurn`, `Envelope`). Notes and remedies are fields on
`Report` rather than blocks, so they appear on every settled row by construction
and are not listed. `Frame` appears on no row below because every row is a
success path: `Frame` belongs to `report.failure`, which is a universal
alternate.

### Per-scope operations (64 invocations)

| invocation                         | mutates                | today                  | after                                         | blocks                          | holes |
| ---------------------------------- | ---------------------- | ---------------------- | --------------------------------------------- | ------------------------------- | ----- |
| `xi os`                            | -                      | help.usage             | =                                             | Usage                           | -     |
| `xi os boot`                       | switch                 | deploy.tty / deploy.ci | =                                             | Tree, StatusList, Bar, Summary  | F, D  |
| `xi os test`                       | switch                 | deploy.tty / deploy.ci | =                                             | Tree, StatusList, Bar, Summary  | F, D  |
| `xi os build`                      | -                      | build.tty / build.ci   | =                                             | Tree, Bar, StatusList, Summary  | F, D  |
| `xi os repl`                       | -                      | none                   | session.repl                                  | ReplTurn                        | A     |
| `xi os info`                       | -                      | inventory.list         | =                                             | Inventory, Summary              | -     |
| `xi os rollback`                   | switch                 | deploy.tty / deploy.ci | =                                             | StatusList, Summary             | F, D  |
| `xi os build-vm`                   | -                      | build.tty / build.ci   | =                                             | Tree, Bar, Summary              | F, D  |
| `xi os build-image`                | -                      | build.tty / build.ci   | =                                             | Tree, Bar, Summary              | F, D  |
| `xi os sources`                    | -                      | help.usage             | =                                             | Usage                           | -     |
| `xi os sources status`             | -                      | machine.json           | status.report (+ machine.json under `--json`) | KeyVal, ConfigLocation, Summary | B     |
| `xi os sources diff`               | -                      | none                   | status.report                                 | KeyVal, StatusList, Summary     | C     |
| `xi os sources sync`               | writes the working dir | status.report          | =                                             | KeyVal, StatusList, Summary     | -     |
| `xi os sources cache`              | -                      | help.usage             | =                                             | Usage                           | -     |
| `xi os sources cache prestage`     | writes `nix.conf`      | status.report          | =                                             | ConfigLocation, KeyVal, Summary | -     |
| `xi os sources cache unstage`      | writes `nix.conf`      | status.report          | =                                             | ConfigLocation, KeyVal, Summary | -     |
| `xi os sources cache status`       | -                      | status.report          | =                                             | ConfigLocation, KeyVal          | -     |
| `xi os sources log`                | -                      | help.usage             | =                                             | Usage                           | -     |
| `xi os sources log tail`           | -                      | none                   | exempt (handoff)                              | -                               | A     |
| `xi os sources events`             | -                      | inventory.list         | =                                             | Inventory, Summary              | -     |
| `xi home`                          | -                      | help.usage             | =                                             | Usage                           | -     |
| `xi home build`                    | -                      | build.tty / build.ci   | =                                             | Tree, Bar, StatusList, Summary  | F, D  |
| `xi home repl`                     | -                      | none                   | session.repl                                  | ReplTurn                        | A     |
| `xi home sources`                  | -                      | help.usage             | =                                             | Usage                           | -     |
| `xi home sources status`           | -                      | machine.json           | status.report (+ machine.json under `--json`) | KeyVal, ConfigLocation, Summary | B     |
| `xi home sources diff`             | -                      | none                   | status.report                                 | KeyVal, StatusList, Summary     | C     |
| `xi home sources sync`             | writes the working dir | status.report          | =                                             | KeyVal, StatusList, Summary     | -     |
| `xi home sources cache`            | -                      | help.usage             | =                                             | Usage                           | -     |
| `xi home sources cache prestage`   | writes `nix.conf`      | status.report          | =                                             | ConfigLocation, KeyVal, Summary | -     |
| `xi home sources cache unstage`    | writes `nix.conf`      | status.report          | =                                             | ConfigLocation, KeyVal, Summary | -     |
| `xi home sources cache status`     | -                      | status.report          | =                                             | ConfigLocation, KeyVal          | -     |
| `xi home sources log`              | -                      | help.usage             | =                                             | Usage                           | -     |
| `xi home sources log tail`         | -                      | none                   | exempt (handoff)                              | -                               | A     |
| `xi home sources events`           | -                      | inventory.list         | =                                             | Inventory, Summary              | -     |
| `xi home status`                   | -                      | status.report          | =                                             | KeyVal, Summary                 | -     |
| `xi darwin`                        | -                      | help.usage             | =                                             | Usage                           | -     |
| `xi darwin build`                  | -                      | build.tty / build.ci   | =                                             | Tree, Bar, StatusList, Summary  | F, D  |
| `xi darwin repl`                   | -                      | none                   | session.repl                                  | ReplTurn                        | A     |
| `xi darwin sources`                | -                      | help.usage             | =                                             | Usage                           | -     |
| `xi darwin sources status`         | -                      | machine.json           | status.report (+ machine.json under `--json`) | KeyVal, ConfigLocation, Summary | B     |
| `xi darwin sources diff`           | -                      | none                   | status.report                                 | KeyVal, StatusList, Summary     | C     |
| `xi darwin sources sync`           | writes the working dir | status.report          | =                                             | KeyVal, StatusList, Summary     | -     |
| `xi darwin sources cache`          | -                      | help.usage             | =                                             | Usage                           | -     |
| `xi darwin sources cache prestage` | writes `nix.conf`      | status.report          | =                                             | ConfigLocation, KeyVal, Summary | -     |
| `xi darwin sources cache unstage`  | writes `nix.conf`      | status.report          | =                                             | ConfigLocation, KeyVal, Summary | -     |
| `xi darwin sources cache status`   | -                      | status.report          | =                                             | ConfigLocation, KeyVal          | -     |
| `xi darwin sources log`            | -                      | help.usage             | =                                             | Usage                           | -     |
| `xi darwin sources log tail`       | -                      | none                   | exempt (handoff)                              | -                               | A     |
| `xi darwin sources events`         | -                      | inventory.list         | =                                             | Inventory, Summary              | -     |
| `xi system`                        | -                      | help.usage             | =                                             | Usage                           | -     |
| `xi system build`                  | -                      | build.tty / build.ci   | =                                             | Tree, Bar, StatusList, Summary  | F, D  |
| `xi system sources`                | -                      | help.usage             | =                                             | Usage                           | -     |
| `xi system sources status`         | -                      | machine.json           | status.report (+ machine.json under `--json`) | KeyVal, ConfigLocation, Summary | B     |
| `xi system sources diff`           | -                      | none                   | status.report                                 | KeyVal, StatusList, Summary     | C     |
| `xi system sources sync`           | writes the working dir | status.report          | =                                             | KeyVal, StatusList, Summary     | -     |
| `xi system sources cache`          | -                      | help.usage             | =                                             | Usage                           | -     |
| `xi system sources cache prestage` | writes `nix.conf`      | status.report          | =                                             | ConfigLocation, KeyVal, Summary | -     |
| `xi system sources cache unstage`  | writes `nix.conf`      | status.report          | =                                             | ConfigLocation, KeyVal, Summary | -     |
| `xi system sources cache status`   | -                      | status.report          | =                                             | ConfigLocation, KeyVal          | -     |
| `xi system sources log`            | -                      | help.usage             | =                                             | Usage                           | -     |
| `xi system sources log tail`       | -                      | none                   | exempt (handoff)                              | -                               | A     |
| `xi system sources events`         | -                      | inventory.list         | =                                             | Inventory, Summary              | -     |
| `xi system status`                 | -                      | status.report          | =                                             | KeyVal, Summary                 | -     |
| `xi system uninstall`              | removes a bootstrap    | none                   | pipeline.tty / pipeline.ci                    | StepBoard, Summary              | E     |

The four scopes are not symmetric, and the map is where that becomes visible:
`home` and `system` have a `status`, `os` and `darwin` do not (`os info` reports
generations, which is an inventory rather than a record of one subject); only
`os` has `boot`, `test`, `rollback`, `build-vm` and `build-image`; only `system`
has `uninstall`; `system` has no `repl`. None of that is a view-set problem, and
all of it is a trap for anyone who writes the golden tests by generating rows
from a scope list.

### Flake operations and deployment (12 invocations)

| invocation  | mutates               | today                      | after                            | blocks                            | holes |
| ----------- | --------------------- | -------------------------- | -------------------------------- | --------------------------------- | ----- |
| `xi build`  | -                     | build.tty / build.ci       | =                                | Tree, Bar, StatusList, Summary    | -     |
| `xi check`  | -                     | build.tty / build.ci       | =                                | Tree, Bar, StatusList, Summary    | -     |
| `xi run`    | -                     | none                       | build.tty, then exempt (handoff) | Tree, Bar                         | A     |
| `xi fmt`    | rewrites source files | none                       | build.tty / build.ci             | Tree, StatusList, Summary         | E, A  |
| `xi show`   | -                     | inventory.list             | =                                | Inventory, Summary                | -     |
| `xi init`   | writes `flake.nix`    | none                       | build.tty / build.ci             | Tree, KeyVal, Summary             | E     |
| `xi update` | rewrites `flake.lock` | none                       | build.tty / build.ci             | Tree, StatusList, KeyVal, Summary | E     |
| `xi ci`     | -                     | pipeline.tty / pipeline.ci | =                                | StepBoard, Tree, Summary          | -     |
| `xi lib`    | -                     | inventory.list             | =                                | Inventory, Summary                | -     |
| `xi test`   | -                     | pipeline.tty / pipeline.ci | =                                | StepBoard, Tree, Summary          | G     |
| `xi doctor` | -                     | doctor.report              | =                                | HealthCheck, Summary              | -     |
| `xi deploy` | switch                | deploy.tty / deploy.ci     | =                                | Tree, StatusList, Bar, Summary    | F, D  |

### Development (28 invocations)

| invocation                 | mutates                  | today                      | after                            | blocks                   | holes |
| -------------------------- | ------------------------ | -------------------------- | -------------------------------- | ------------------------ | ----- |
| `xi develop`               | -                        | none                       | build.tty, then exempt (handoff) | Tree, Bar                | A     |
| `xi develop trust`         | writes the trust store   | status.report              | =                                | KeyVal                   | -     |
| `xi develop untrust`       | writes the trust store   | status.report              | =                                | KeyVal                   | -     |
| `xi develop activate`      | -                        | none                       | exempt (generated artifact)      | -                        | A     |
| `xi develop switch`        | writes the daemon target | status.report              | =                                | KeyVal                   | -     |
| `xi develop clean`         | removes cached state     | status.report              | =                                | KeyVal, Summary          | -     |
| `xi develop daemon`        | -                        | help.usage                 | =                                | Usage                    | -     |
| `xi develop daemon start`  | spawns a daemon          | none                       | exempt (log sink)                | -                        | A     |
| `xi develop daemon stop`   | stops a daemon           | status.report              | =                                | KeyVal                   | -     |
| `xi develop daemon status` | -                        | status.report              | =                                | KeyVal                   | -     |
| `xi develop exec`          | -                        | none                       | exempt (handoff)                 | -                        | A     |
| `xi develop list`          | -                        | inventory.list             | =                                | Inventory, Summary       | -     |
| `xi develop status`        | -                        | status.report              | =                                | KeyVal, Summary          | -     |
| `xi search`                | -                        | inventory.list             | =                                | Inventory, Summary       | -     |
| `xi search packages`       | -                        | inventory.list             | =                                | Inventory, Summary       | -     |
| `xi search options`        | -                        | inventory.list             | =                                | Inventory, Summary       | -     |
| `xi search offline`        | -                        | inventory.list             | =                                | Inventory, Summary       | -     |
| `xi search prs`            | -                        | inventory.list             | =                                | Inventory, Summary       | -     |
| `xi search issues`         | -                        | inventory.list             | =                                | Inventory, Summary       | -     |
| `xi repl`                  | -                        | session.repl               | =                                | ReplTurn                 | -     |
| `xi vm`                    | -                        | help.usage                 | =                                | Usage                    | -     |
| `xi vm list`               | -                        | inventory.list             | =                                | Inventory, Summary       | -     |
| `xi vm build`              | -                        | build.tty / build.ci       | =                                | Tree, Bar, Summary       | -     |
| `xi vm check`              | -                        | pipeline.tty / pipeline.ci | =                                | StepBoard, Tree, Summary | -     |
| `xi vm start`              | boots a VM               | none                       | build.tty, then exempt (handoff) | Tree, Bar                | A     |
| `xi vm stop`               | terminates a VM          | status.report              | =                                | KeyVal, Summary          | -     |
| `xi vm connect`            | -                        | none                       | exempt (handoff)                 | -                        | A     |
| `xi vm status`             | -                        | inventory.list             | =                                | Inventory, Summary       | G     |

`xi vm status` is mapped to `inventory.list` rather than `status.report`
deliberately, even for a single named VM, because `--all` otherwise turns a
record of one subject into a list of many, which is a layout change driven by a
flag and the `xi-output-views` delta forbids exactly that. One row is an
inventory of one.

### Agentic (12 invocations)

| invocation          | mutates                     | today        | after                     | blocks   | holes |
| ------------------- | --------------------------- | ------------ | ------------------------- | -------- | ----- |
| `xi agent`          | -                           | help.usage   | =                         | Usage    | -     |
| `xi agent context`  | -                           | machine.json | =                         | Envelope | -     |
| `xi agent outputs`  | -                           | machine.json | =                         | Envelope | -     |
| `xi agent devshell` | -                           | machine.json | =                         | Envelope | -     |
| `xi agent stage`    | -                           | machine.json | =                         | Envelope | -     |
| `xi agent manifest` | -                           | machine.json | =                         | Envelope | -     |
| `xi agent validate` | -                           | machine.json | =                         | Envelope | -     |
| `xi agent install`  | writes agent runtimes       | machine.json | =                         | Envelope | -     |
| `xi auth`           | -                           | help.usage   | =                         | Usage    | -     |
| `xi auth login`     | writes `access-tokens.conf` | none         | exempt (delegated binary) | -        | A, F  |
| `xi auth status`    | -                           | none         | exempt (delegated binary) | -        | A     |
| `xi auth logout`    | removes a token             | none         | exempt (delegated binary) | -        | A     |

The `xi agent` family is the one family already correct: its own help states
that every subcommand emits one `xi.agent/v1` envelope on stdout and human
progress on stderr, which is `machine.json` as specified, including the
"progress stays on stderr" scenario. It is the existence proof that the envelope
requirement is a description rather than a wish.

### Other (15 invocations)

| invocation                  | mutates                        | today                          | after                       | blocks                         | holes |
| --------------------------- | ------------------------------ | ------------------------------ | --------------------------- | ------------------------------ | ----- |
| `xi` (root)                 | -                              | help.usage                     | =                           | Usage                          | -     |
| `xi cache`                  | -                              | help.usage                     | =                           | Usage                          | -     |
| `xi cache status`           | -                              | status.report                  | =                           | StatusList, KeyVal, Summary    | -     |
| `xi cache retry`            | pushes to a cache              | cache.push.tty / cache.push.ci | =                           | StatusList, Bar, Summary       | -     |
| `xi cache clear`            | drops the queue                | status.report                  | =                           | KeyVal, Summary                | -     |
| `xi cache doctor`           | -                              | doctor.report                  | =                           | HealthCheck, Summary           | -     |
| `xi cache posthook`         | -                              | help.usage                     | =                           | Usage                          | -     |
| `xi cache posthook enable`  | writes `nix.conf`              | status.report                  | =                           | ConfigLocation, KeyVal         | -     |
| `xi cache posthook disable` | writes `nix.conf`              | status.report                  | =                           | ConfigLocation, KeyVal         | -     |
| `xi clean`                  | -                              | help.usage                     | =                           | Usage                          | -     |
| `xi clean all`              | deletes generations, runs gc   | none                           | pipeline.tty / pipeline.ci  | StepBoard, StatusList, Summary | E, F  |
| `xi clean user`             | deletes generations, runs gc   | none                           | pipeline.tty / pipeline.ci  | StepBoard, StatusList, Summary | E, F  |
| `xi clean profile`          | deletes generations, runs gc   | none                           | pipeline.tty / pipeline.ci  | StepBoard, StatusList, Summary | E, F  |
| `xi nix`                    | depends on the proxied command | none                           | exempt (proxy)              | -                              | A     |
| `xi completions`            | -                              | none                           | exempt (generated artifact) | -                              | A     |

## The holes

Thirty of the 131 map to no view as the specification stands. Seven tags cover
them, and two of the tags (D and F) are sub-surfaces rather than whole
invocations, so they describe surfaces that are missing from invocations that do
otherwise map. Every hole below proposes absorption into an existing view; one
of them (A) argues instead for a named exemption, and none proposes an
eighteenth view.

### A. The handoff: 20 invocations, 19 of which print nothing of xi's own

**What they do today.** Each of these either replaces xi's process with another
program, proxies another program's stdout byte for byte, or writes a generated
artifact to stdout for a shell to consume. `xi run` builds then execs the app.
`xi nix` is a declared proxy ("passthrough for the rest"). `xi develop` and
`xi develop exec` hand over to `nix develop`. `xi os repl`, `xi home repl` and
`xi darwin repl` load the configuration into `nix repl`, which owns the terminal
from then on, unlike `xi repl`, which is xi's own loop against the `xi-develop`
daemon's `ExprEval` query. `xi auth login`, `xi auth status` and
`xi auth logout` forward argv to the bundled `nix-auth` binary verbatim; the
captured `logs/_cli/auth-status.err` is xi's own failure when that binary is
absent, not a surface of xi's design. `xi vm connect` attaches to a console or
an ssh session; `xi vm start` builds, then with `--console` or `--graphical`
hands over the VM's console. The four `sources log tail` invocations stream the
resolved sink's log with `--follow`. `xi develop daemon start` is a foreground
daemon whose output is its own structured log. `xi completions` and
`xi develop activate` write a shell script to stdout which is only ever
`eval`ed.

**What the specification is missing.** Not a layout. SC-ODS-020 as written
("every one of the 131 invocations maps to exactly one of the seventeen views")
is false for these twenty, and it is false in a way no new view can fix:
inventing `session.passthrough` would be a view with no blocks, and the
`xi-output-live` delta already commits to the opposite rule ("producer bytes
pass through unchanged ... because xi never reinterprets another program's
control codes"). What is missing is the **exemption**, stated once and
enumerated so that it is closed rather than open-ended, plus the statement of
what xi still owns on these paths: everything printed before the handoff and
every failure after it. `xi run`, `xi develop` and `xi vm start` build first, so
their build half is `build.tty` and only the tail is exempt; the other seventeen
print nothing of xi's own on the success path.

**Proposed resolution.** Add one requirement to `specs/xi-output-views/spec.md`
along the lines of "An invocation that yields stdout to another program is
exempt, and the exemption is enumerated", with scenarios covering the four
mechanisms (exec, proxy, delegated binary, generated artifact), the rule that
xi's pre-handoff output and its failure path still use the existing views, and
the rule that adding an invocation to the exemption list is a specification
change rather than an implementation detail. Amend SC-ODS-020 to "maps to
exactly one of the seventeen views, or appears in the enumerated handoff
exemption". That is the single largest correction this map produces, and the
alternative, leaving SC-ODS-020 as written, means it can never pass.

### B. `sources status` is machine-only: 4 invocations

**What they do today.** `xi <scope> sources status` is described by its own help
as "Report the sources model for this scope as a JSON envelope". It has no
`--json` flag because JSON is all it has, and `--explain` adds a `provenance`
map naming the rung that answered for each key. The probe captured
`os sources status --explain`: it exits 1, prints nothing on stdout, and prints
`Permission denied (os error 13)` with
`Location: crates/xi-core/src/sources/args.rs:730`.

**What the specification is missing.** The `plan.dry` requirement already leans
on this command ("using the same provenance that `xi sources status --explain`
already computes"), and the `ConfigLocation` component exists precisely to carry
"a rung where a store path would be". So the design already assumes a human
rendering of the sources model that the CLI does not have. These four are the
only `status` paths in xi with no `status.report`.

**Proposed resolution.** Absorb into `status.report` with `ConfigLocation` rows,
and move the envelope behind `--json` like every other scope command, which is
the `machine.json` path. No new component: `ConfigLocation` is exactly the
`--explain` provenance map rendered. This also removes the asymmetry whereby
`xi home status` is human and `xi home sources status` is not.

### C. `sources diff` has no view at all: 4 invocations

**What they do today.** "Diff the remote, the sources dir and the working dir",
with `--json`. Three legs, so the answer is a three-way comparison, and nothing
in the view set describes a comparison.

**What the specification is missing.** A diff looks like a new primitive and is
not one. The subject is single (this scope's sources), the legs are labelled
values, and the divergent paths are rows carrying a state. That is `KeyVal` plus
`StatusList`, which is `status.report`.

**Proposed resolution.** Absorb into `status.report`: the three legs as the
record (remote revision, sources-dir revision, working-dir state), the divergent
paths as a `StatusList` whose rows carry which legs disagree, and the usual
`Elision` with its omitted count when the set is long. Preferred over
`inventory.list` because the question is about one subject's agreement with
itself, not about counted groups of named things.

### D. The closure diff is rendered by a dependency: 10 invocations

**What it is.** `-d, --diff` is present on `xi os boot`, `xi os test`,
`xi os build`, `xi os rollback`, `xi os build-vm`, `xi os build-image`,
`xi home build`, `xi darwin build`, `xi system build` and `xi deploy`, ten of
the 131. `crates/xi-diff/src/lib.rs` prints it with `println!` through the `dix`
crate (`print_dix_header_raw`, `write_dix_report`), so the surface is composed
and coloured by a third-party renderer below no facade at all.

**What the specification is missing.** Two things. First, the view set has no
entry for a closure comparison, and this is a sub-surface of ten invocations
that otherwise map cleanly, so it is a component hole rather than a view hole.
Second, `dix` is a presentation dependency that the `xi-output-architecture`
delta's banned set does not list (`yansi`, `owo-colors`, `colored`, `console`,
`crossterm`, `ratatouille`, `indicatif`, `comfy-table`, `tabled`, `textwrap`,
`unicode-width`, `terminal_size`, `dialoguer`, `inquire`), so the gate that is
supposed to make the boundary real would pass with this surface outside it.

**Proposed resolution.** Absorb the surface into `inventory.list` nested in the
closing block of the `build` or `deploy` view that requested it: added, removed
and version-changed are three counted groups of named things, which is exactly
`Inventory`, with `Summary` for the tally and `Elision` for the cap. Separately,
add `dix` to the banned-set scenario so the architecture gate sees it, or state
explicitly that `dix` is consumed as a data source whose own printing is never
called. The second half is the part that matters: a dependency printing to
stdout from a consumer crate is the defect the architecture delta exists to
prevent, and it is currently invisible to the check.

### E. Nix work that is not a build: 7 invocations

**What they do today.** `xi update` fetches inputs and rewrites `flake.lock`.
`xi init` fetches a template. `xi fmt` builds or resolves a formatter and then
runs it over the tree. `xi clean all`, `xi clean user` and `xi clean profile`
delete generations and gcroots and run `nix store gc`, optionally
`nix-store --optimise`. `xi system uninstall` reads `bootstrap-receipt.json` and
undoes every recorded action in last-applied-first order. All seven stream real
work for a long time, and none of them is a build, a pipeline, a cache push or a
deploy, which are the only four streaming views that exist.

**What the specification is missing.** The streaming views are named for four
commands, and the `xi-output-views` delta requires a view to be named for "the
invocation and the conditions that produce it". Read strictly, that naming rule
is what creates the hole: `xi update`'s fetch graph cannot be `build.tty`
because `xi update` is not a build. Read as intended, `build.tty` is the view
for any nix-driven realisation whose shape is an activity graph, and
`pipeline.tty` is the view for any run whose membership is known before it
starts, which is precisely the property the `StepBoard` component was admitted
for.

**Proposed resolution.** Absorb, and say so in the spec rather than leaving it
to inference. `xi update`, `xi init` and `xi fmt` take `build.tty / build.ci`:
their work arrives as nix activities with parents, which is what the `Tree`
renders, and `xi update`'s closing block carries the per-input transitions as
`KeyVal`. `xi clean all`, `xi clean user`, `xi clean profile` and
`xi system uninstall` take `pipeline.tty / pipeline.ci`: the step set is known
upfront (the profiles to sweep, the gcroots to scan, the gc, the optimise; or
the recorded actions in the receipt), each `--no-gc`, `--no-gcroots`,
`--no-direnv` and `--optimise` flag adds or removes exactly one step row, which
is the additive rule holding, and a non-run step says why, which is the
`StatusList` rule holding. Add one scenario to the `xi-output-views` delta
stating that the four streaming views are not restricted to the four commands
they are named for, and name the absorbing view for each of these seven. The
alternative, minting new streaming views, costs two views each because every
streaming view has a tty and a ci spelling, and would take the set from
seventeen to twenty-five for no reader benefit.

One detail the absorption must carry: `nix store gc` reports no denominator, so
`xi clean` gets a count and never a `Bar`, by the same rule that denies a build
row a fill.

### F. The confirmation prompt is a surface with no view: 14 invocations

**What it is.** `-a, --ask` is present on thirteen invocations (`xi os boot`,
`xi os test`, `xi os build`, `xi os rollback`, `xi os build-vm`,
`xi os build-image`, `xi home build`, `xi darwin build`, `xi system build`,
`xi deploy`, `xi clean all`, `xi clean user`, `xi clean profile`), and
`xi auth login` prompts for a Personal Access Token when the device flow is
unavailable, which is fourteen. The `xi-output-architecture` delta already rules
on the dependency question ("a prompt is a UI surface like any other ... because
a prompt chooses glyphs, colours and a layout exactly as a report does"), and
`inquire` is now lifted behind `crates/xi-core/src/prompt.rs`. But no view names
the prompt, so the surface has an architectural home and no specification of
what it looks like.

**What the specification is missing.** The rendering. What is drawn above the
question, what the default is, what Tier 0 does when colour is gone, and what
the answer's echo looks like.

**Proposed resolution.** Absorb into `plan.dry` as the variant
`plan.dry · confirm`. This is not a convenience: the thing an operator is being
asked to confirm is exactly the resolved plan, every one of the fourteen
invocations that prompts also has the `-n` dry flag that renders that plan
already (except `xi auth login`), and `plan.dry` is specified to lead with the
verdict and carry provenance on every row, which is the only honest content for
a confirmation. The variant mechanism exists for this (`report.failure · usage`
is the precedent), so this costs no view and no component. `xi auth login`'s PAT
prompt stays inside the handoff exemption of hole A, since the prompt is
`nix-auth`'s.

### G. Two flags change the layout rather than adding a row: 2 invocations

**What it is.** `xi test --list` prints an inventory (the captured
`logs/_cli/test-list.out` reads `runTests (0 tests)` then `checks (11 checks)`
with eleven rows), while `xi test` without it runs a pipeline. `xi vm status`
reports one VM and `xi vm status --all` reports every VM. In both cases a flag
moves the invocation between two views, which the `xi-output-views` delta
forbids ("a flag adds a row or a column, never a layout").

**Proposed resolution.** For `xi vm status`, map to `inventory.list`
unconditionally, as the table above does: a single VM is an inventory with one
row, and `--all` then adds rows rather than changing the layout. For
`xi test --list`, accept that a listing flag and a running command are different
invocations in everything but spelling, and record it as the one deliberate
exception, with `xi test --list` mapped to `inventory.list` and `xi test` to
`pipeline.tty / pipeline.ci`. Pretending otherwise would mean either a pipeline
board with no run behind it or an inventory that streams.

## Coverage arithmetic

As the specification stands, by primary view:

| view                           | invocations | share    |
| ------------------------------ | ----------- | -------- |
| none (holes A, C, E)           | 30          | 22.9%    |
| status.report                  | 30          | 22.9%    |
| help.usage                     | 24          | 18.3%    |
| inventory.list                 | 16          | 12.2%    |
| machine.json                   | 11          | 8.4%     |
| build.tty / build.ci           | 9           | 6.9%     |
| deploy.tty / deploy.ci         | 4           | 3.1%     |
| pipeline.tty / pipeline.ci     | 3           | 2.3%     |
| doctor.report                  | 2           | 1.5%     |
| session.repl                   | 1           | 0.8%     |
| cache.push.tty / cache.push.ci | 1           | 0.8%     |
| plan.dry                       | 0           | 0%       |
| **total**                      | **131**     | **100%** |

After the absorptions above:

| view                           | invocations           | share    |
| ------------------------------ | --------------------- | -------- |
| status.report                  | 38                    | 29.0%    |
| help.usage                     | 24                    | 18.3%    |
| inventory.list                 | 16                    | 12.2%    |
| build.tty / build.ci           | 12, plus 3 partial    | 9.2%     |
| exempt (handoff, hole A)       | 13 pure, 3 partial    | 9.9%     |
| pipeline.tty / pipeline.ci     | 7                     | 5.3%     |
| machine.json                   | 7                     | 5.3%     |
| deploy.tty / deploy.ci         | 4                     | 3.1%     |
| session.repl                   | 4                     | 3.1%     |
| doctor.report                  | 2                     | 1.5%     |
| cache.push.tty / cache.push.ci | 1                     | 0.8%     |
| plan.dry                       | 0 primary, 16 by flag | -        |
| **total**                      | **131**               | **100%** |

118 of the 131 then map to one of the seventeen views and 13 are exempt, with
three of those thirteen holding a `build.tty` for their pre-handoff half.
`plan.dry` is nobody's primary view and is the `-n` mode of sixteen invocations
(`xi os boot`, `xi os test`, `xi os build`, `xi os rollback`, `xi os build-vm`,
`xi os build-image`, `xi home build`, `xi darwin build`, `xi system build`,
`xi build`, `xi ci`, `xi deploy`, `xi agent install --dry-run`, `xi clean all`,
`xi clean user`, `xi clean profile`). `report.failure` and
`report.failure · usage` reach all 131. `machine.json` is reachable from the 46
invocations whose own help declares a `--json` option, well beyond the 7 that
emit it unconditionally, which is the scope of open question 5 (task 1.4) and
the reason it has to be answered before task 9.2.

### The majority claim holds

`design.md` and task section 2 both assert that the state and reference views
"cover the large majority of the 131 invocations", and that this is why section
2 ships ahead of `xi-nixlog`. Counting `status.report`, `doctor.report`,
`inventory.list`, `help.usage` and `machine.json` as the section-2 set: **83 of
131 (63.4%) today, 87 of 131 (66.4%) after absorption**, and 99 of 131 (75.6%)
once `plan.dry`'s sixteen flag-reached invocations are added, none of which
needs a parser, an activity graph, a live region or a timing cache. Against
that, the four streaming views are the primary view of **24 of 131 (18.3%)**
after absorption, 27 (20.6%) counting the three partial handoffs.

So the claim holds, and it holds by a factor of three and a half. The ordering
in `tasks.md` is right, and the two one-line fixes in section 0 are better still
because they reach all 131. The one correction the arithmetic forces is to the
wording rather than the plan: "the large majority" is two thirds, not nine
tenths, because 24 invocations stream and 13 are exempt. A claim of two thirds
is enough to justify the ordering and is defensible against a recount, which a
vaguer claim is not.

## Which invocations mutate

A map that does not distinguish a read from a switch is a trap for task 2.8:
thirty-nine of the 131 change state, and a golden test that runs one of them in
a worktree will change the worktree. The nineteen read-only probes in
`harness/cli_probe.sh` are read-only by construction, and they cover nineteen of
the 131 command paths (`doctor`, `show`, `lib`, `test --list`, `develop status`,
`develop list`, `develop daemon status`, `vm list`, `vm status --all`,
`cache status`, `cache doctor`, `auth status`, `os info`,
`os sources status --explain`, `home status`, `agent stage`, `agent validate`,
`deploy -n`, `deploy --help`), plus the two invocations that are not command
paths (`xi help`, `xi buidl`). Golden tests for the other twenty must be built
from recorded fixtures or from view models constructed in-process, which is what
the architecture delta's "a test renders without a terminal" scenario already
requires.

| invocation                         | what it changes                             | view                           |
| ---------------------------------- | ------------------------------------------- | ------------------------------ |
| `xi os boot`                       | switches the boot default                   | deploy.tty / deploy.ci         |
| `xi os test`                       | activates without making it the default     | deploy.tty / deploy.ci         |
| `xi os rollback`                   | switches to an earlier generation           | deploy.tty / deploy.ci         |
| `xi deploy`                        | builds and activates, here or on a fleet    | deploy.tty / deploy.ci         |
| `xi os sources sync`               | copies the sources dir over the working dir | status.report                  |
| `xi home sources sync`             | copies the sources dir over the working dir | status.report                  |
| `xi darwin sources sync`           | copies the sources dir over the working dir | status.report                  |
| `xi system sources sync`           | copies the sources dir over the working dir | status.report                  |
| `xi os sources cache prestage`     | writes `nix.conf`                           | status.report                  |
| `xi os sources cache unstage`      | restores `nix.conf`                         | status.report                  |
| `xi home sources cache prestage`   | writes `nix.conf`                           | status.report                  |
| `xi home sources cache unstage`    | restores `nix.conf`                         | status.report                  |
| `xi darwin sources cache prestage` | writes `nix.conf`                           | status.report                  |
| `xi darwin sources cache unstage`  | restores `nix.conf`                         | status.report                  |
| `xi system sources cache prestage` | writes `nix.conf`                           | status.report                  |
| `xi system sources cache unstage`  | restores `nix.conf`                         | status.report                  |
| `xi system uninstall`              | undoes a bootstrap, Nix install included    | pipeline.tty / pipeline.ci     |
| `xi fmt`                           | rewrites source files in place              | build.tty / build.ci           |
| `xi init`                          | writes `flake.nix`                          | build.tty / build.ci           |
| `xi update`                        | rewrites `flake.lock`                       | build.tty / build.ci           |
| `xi develop trust`                 | writes the trust store                      | status.report                  |
| `xi develop untrust`               | writes the trust store                      | status.report                  |
| `xi develop switch`                | writes the async devshell target            | status.report                  |
| `xi develop clean`                 | removes env files, meta and GC roots        | status.report                  |
| `xi develop daemon start`          | spawns a daemon                             | exempt (log sink)              |
| `xi develop daemon stop`           | stops a daemon                              | status.report                  |
| `xi vm start`                      | boots a VM                                  | build.tty, then exempt         |
| `xi vm stop`                       | terminates a backgrounded VM                | status.report                  |
| `xi agent install`                 | writes skills into agent runtimes           | machine.json                   |
| `xi auth login`                    | writes `access-tokens.conf`                 | exempt (delegated binary)      |
| `xi auth logout`                   | removes a stored token                      | exempt (delegated binary)      |
| `xi cache retry`                   | pushes store paths to a cache               | cache.push.tty / cache.push.ci |
| `xi cache clear`                   | drops the push queue                        | status.report                  |
| `xi cache posthook enable`         | writes `nix.conf`'s `post-build-hook`       | status.report                  |
| `xi cache posthook disable`        | removes `nix.conf`'s `post-build-hook`      | status.report                  |
| `xi clean all`                     | deletes generations and gcroots, runs gc    | pipeline.tty / pipeline.ci     |
| `xi clean user`                    | deletes the user's generations, runs gc     | pipeline.tty / pipeline.ci     |
| `xi clean profile`                 | deletes one profile's generations, runs gc  | pipeline.tty / pipeline.ci     |
| `xi nix`                           | whatever the proxied nix command changes    | exempt (proxy)                 |

Two asymmetries in that list are worth recording even though they are not output
defects. Sixteen of the thirty-nine destructive invocations have a `-n` dry flag
and thirteen have `-a, --ask`, but `xi system uninstall` has neither, despite
undoing a bootstrap including a delegated Nix install; and the four
`sources sync` invocations have neither, despite overwriting the working dir one
way (they have `--force-dirty`, which is a safety override rather than a
preview). SC-ODS-022 makes a refusing `plan.dry` exit non-zero, which is the
right rule, but it only binds invocations that have a dry run to begin with.

## What this map asks the specification to change

Five amendments, all inside this change, none of them a new view or a new
component:

1. `specs/xi-output-views/spec.md`: one new requirement naming the handoff
   exemption and enumerating its twenty invocations, with the rule that xi's
   pre-handoff output and its failure path still use the existing views (hole
   A).
2. `proposal.md`, SC-ODS-020: amend to "maps to exactly one of the seventeen
   views, or appears in the enumerated handoff exemption", because as written it
   cannot pass (hole A).
3. `specs/xi-output-views/spec.md`: one new scenario stating that the four
   streaming views are not restricted to the four commands they are named for,
   naming `build.tty` for `xi update`, `xi init` and `xi fmt` and `pipeline.tty`
   for the three `xi clean` paths and `xi system uninstall` (hole E).
4. `specs/xi-output-state/spec.md`: `xi <scope> sources status` gains a
   `status.report` with its envelope behind `--json` (hole B), and
   `xi <scope> sources diff` renders as a `status.report` (hole C).
5. `specs/xi-output-architecture/spec.md`: add `dix` to the banned presentation
   set, or state that it is consumed as a data source and its printing never
   called, so the closure diff on ten invocations is inside the boundary rather
   than outside the check (hole D). The surface itself absorbs into
   `inventory.list`.

Plus the `plan.dry · confirm` variant for the fourteen prompting invocations
(hole F), which is a variant rather than an amendment, and the `xi test --list`
exception recorded explicitly (hole G).
