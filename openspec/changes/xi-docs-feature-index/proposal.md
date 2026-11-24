# Proposal: xi-docs-feature-index

## Why

The documentation is already Diataxis-shaped, and that part works. Four buckets
exist, the bodies mostly respect their boundaries, and `docs/README.md` explains
the framework to a reader on arrival. None of this change touches that.

What is missing is the other axis. Nothing in `docs/` records which feature a
page documents, so there is no place a reader or an author can look to see
whether a feature has a page at all. Three drifts followed from that absence and
all three are live in the tree today.

### 1. A page that exists, is linked, and is unreachable from the index

`docs/guides/vm.md` is 125 lines. It is linked from `docs/guides/nixos.md:90`
and from `docs/reference/cli.md:428`. It is absent from the guides table in
`docs/README.md`, which lists 17 of the 18 files in `docs/guides/`. A reader who
enters at the index and scans for VM support concludes there is none.

### 2. A page that exists, is cited by six code sites, and is absent from the book

`nix/docs.nix:38` generates `SUMMARY.md` by iterating

```sh
for section in tutorials guides reference explanation; do
```

`docs/adr/` is not in that list. So
`docs/adr/0001-three-crates-for-nix-state.md` is committed, is load-bearing
enough that `crates/nix-facts` names it in six places including an assertion
message at `crates/nix-facts/tests/bdd_manifest_discipline.rs:354`, and does not
appear in the published book under any heading.

### 3. Eighteen unrelated tasks in one filename-ordered list

The same generator sorts each bucket with `find ... | sort`, so `guides/`
presents its contents as: binary-cache, bootstrap-direct, bootstrap-push-gitops,
ci, clean, darwin, deploy, formatting-and-testing, home-manager,
local-iteration, module-setup, multi-flake-development, nix-proxy, nixos,
remote-build, run-and-locate, search, vm.

Adopting a laptop and garbage-collecting a store sit two rows apart because `b`
precedes `c`. Diataxis asks a how-to collection to flow with the reader's task;
alphabetical order by filename is the one ordering guaranteed not to.

### 4. The taxonomy exists, but only outside `docs/`

`TO_IMPROVE_DOC.md` states the product's own shape: four use cases, then six
verbs (Explore with its Discover, Search and Run leaves, then Build, Deploy,
Repeat, Debug, Develop). That document is a scratch file at the repository root.
It is not in the book, not in the nav, and not referenced by any page.

Checked leaf by leaf against `docs/`, with a grep per leaf rather than from
memory:

| Leaf in `TO_IMPROVE_DOC.md`   | Coverage today                                                                                                                                   |
| ----------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ |
| DX repl                       | **none.** Zero occurrences of `xi repl` anywhere in `docs/`, while `crates/xi-repl` ships and `openspec list` reads `xi-repl 0/30 tasks`         |
| debugger tool                 | **none.** Zero occurrences of `debugger` or `xi debug`                                                                                           |
| DX errors outputs             | **none** for humans. Only the machine envelope's `errors` array, at `reference/agent-envelope.md:31`                                             |
| Colored animated styles       | **none.** Zero occurrences of colour, spinner or glyph in any page, while `design-system/` is a four-tier tree                                   |
| DX builder with facts         | **none.** `xi-nix-fact-repository` reads `0/33 tasks`                                                                                            |
| Agentic interfacing           | **reference only**: `reference/cli.md:443` and `reference/agent-envelope.md`. No how-to for someone writing an agent against xi                  |
| Simplified auth with github   | **reference only**: `reference/cli.md:513`. No how-to                                                                                            |
| Gitops daemon for xi machines | **incidental**: inside `guides/bootstrap-push-gitops.md`, plus keys in the configuration and environment references. No page whose subject it is |
| CI publishing                 | **page planned and absent**: `guides/ci-publishing.md` is cited seven times by `openspec/changes/ci-nix-publish/` and does not exist             |

### CORRECTION, recorded rather than silently fixed

A first draft of this table had nine rows and five of them were wrong. It was
written from the grep that produced defect 3's filename list, which is not
evidence about coverage, and it claimed:

- `doctor` had "one table row inside `guides/ci.md`, as a CI step". It has a
  full reference entry at `reference/cli.md:321` and a how-to section at
  `guides/formatting-and-testing.md:163`. **Documented.**
- "Simplified auth with github" had "none". `reference/cli.md:513` documents
  `xi auth` including a worked `login` invocation. **Reference only.**
- "async push fallback system" had "none, `guides/binary-cache.md` covers push,
  not the fallback". That page's third line is "async background pushes,
  automatic retry, and queue management", and it documents `async_push`,
  `queue_max_size`, `queue_expiry_days` and `xi cache retry` with four flag
  variants. **Documented.**
- "Agentic interfacing" had "`reference/agent-envelope.md` only". There is also
  an Agentic section at `reference/cli.md:443`. The conclusion held but the
  evidence was half missing.
- The row count itself was wrong, which matters because "nine gaps" was about to
  become the scope of nine beads.

This is recorded in full because the mechanism that produced the error is the
one this change exists to remove. There was no artifact listing coverage per
feature, so coverage got estimated, and an estimate in a proposal is what the
next step decomposes against. The corrected table is derived from one grep per
leaf, and `by-feature.md` exists so that the next person does not have to run
them again.

That table is the deliverable this change is really for. It does not exist
anywhere today, which is why nobody noticed the nine rows.

## What changes

1. **`docs/guides/` gains feature subdirectories** named for the verbs in
   `TO_IMPROVE_DOC.md`. Only `guides/` subdivides.
2. **`docs/SUMMARY.md` becomes hand-written** and `nix/docs.nix` consumes it
   instead of synthesising one. The generator's own comment already invites
   this: "Replace with a hand-written SUMMARY.md in docs/ if a specific order is
   wanted."
3. **`docs/by-feature.md` is added**: one row per `TO_IMPROVE_DOC.md` leaf,
   naming the page that documents it or stating that none does. A gap is a
   visible row, not a silence.
4. **`docs/adr/` is wired into the nav**, so the ADR six code sites depend on is
   readable by the people those sites send there.
5. **Every inbound reference is updated**, including the four Rust string
   literals, one of which an operator reads in an error message.

## The constraint that shapes the whole change: a doc path is an API

Measured before choosing the layout. Inbound references to `docs/` from outside
`docs/`:

| Target                                        | Cited from                                                    | Count            |
| --------------------------------------------- | ------------------------------------------------------------- | ---------------- |
| `docs/guides/vm.md`                           | `crates/xi-vm/src/{lib,args,vm,list_view}.rs`                 | 4 files, 4 sites |
| `docs/adr/0001-three-crates-for-nix-state.md` | `crates/nix-facts/{src/lib.rs,Cargo.toml,tests/*}`            | 6 files, 8 sites |
| `docs/guides/nix-proxy.md:21`                 | `openspec/changes/nixos-wrap-nix-nh-compat/{design,tasks}.md` | 2                |
| `docs/guides/module-setup.md:61`              | same change                                                   | 2                |
| `docs/reference/module-options.md:28,30`      | same change                                                   | 2                |
| `docs/explanation/xi-spec.md:61`              | `openspec/changes/xi-override-input-config/*`                 | 3                |
| `docs/reference/cli.md:537`                   | same change                                                   | 2                |

Two of those matter more than the rest. `crates/xi-vm/src/vm.rs:127` and
`crates/xi-vm/src/list_view.rs:134` print the path **to an operator** inside a
diagnostic; a stale one sends a person to a 404. And the `nix-facts` citations
are not prose: `bdd_manifest_discipline.rs` asserts on a string containing the
ADR path, so moving the ADR fails a test.

This is why the layout subdivides `guides/` and nothing else. `reference/`,
`explanation/` and `adr/` paths stay byte-identical, which keeps nine of the
eleven external citations untouched and leaves the two pending openspec changes
above able to apply their `file:line` edits without first being rewritten. The
four `vm.md` literals are updated in this change, deliberately and with the
error-message path called out as a test case.

## The layout, and the one place it departs from the approved sketch

Five directories are created, not six. The mapping follows `TO_IMPROVE_DOC.md`
leaf by leaf rather than intuition, which moves two pages away from where a
reader might guess:

| Directory  | Pages                                                                                             | Source leaf                                                                                                                                                    |
| ---------- | ------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `install/` | `bootstrap-direct.md`, `bootstrap-push-gitops.md`, `module-setup.md`                              | the pre-verb head section: "Bootstrap a nix machine in one command", "Install lix, and your config in one command"                                             |
| `explore/` | `search.md`, `run-and-locate.md`, `nix-proxy.md`                                                  | Explore: Discover, Search, Run                                                                                                                                 |
| `deploy/`  | `nixos.md`, `home-manager.md`, `darwin.md`, `deploy.md`, `remote-build.md`                        | Deploy                                                                                                                                                         |
| `repeat/`  | `binary-cache.md`, `clean.md`                                                                     | Repeat: cache management                                                                                                                                       |
| `develop/` | `ci.md`, `formatting-and-testing.md`, `vm.md`, `local-iteration.md`, `multi-flake-development.md` | Develop, which is where `TO_IMPROVE_DOC.md` puts "ci to validate a flake in one command", "vms", "standardized code formatter" and "DX flake inputs overrides" |

**`install/` is the departure.** The approved sketch had six verb directories
and no install bucket. `TO_IMPROVE_DOC.md` has a head section above the verbs
("Use cases", "Features") that is entirely about bootstrap and installation, and
three existing pages serve exactly that. Folding them into `deploy/` would say
that adopting a config on the laptop you are sitting at is the same task as
pushing to a fleet, which is the distinction `bootstrap-direct.md` and
`bootstrap-push-gitops.md` exist to draw.

**`build/` and `debug/` are not created.** Both verbs have zero pages:
`TO_IMPROVE_DOC.md` puts CI under Develop, and nothing documents `doctor`, the
repl, or the debugger. An empty nav heading is worse than an honest gap, so
those two verbs appear in `by-feature.md` as rows with no page rather than as
directories with no contents.

## What is explicitly NOT in scope

- **Writing the nine missing pages.** This change makes the gaps visible and
  files them. Several of them document features that are themselves unfinished
  (`xi-repl` reads `0/30 tasks`), and writing a how-to for an unshipped feature
  is the failure mode `xi-spec-status-traceability` exists to prevent. Pages
  land when the feature does.
- **Rewriting any page body.** Placement, nav, and inbound references only. A
  page that is wrong today is wrong in its new directory.
- **Reclassifying pages across Diataxis buckets.**
  `guides/formatting-and-testing.md` is 251 lines and may be carrying reference
  material, and `reference/cli.md` is 694 lines and may be carrying how-to
  material. Both are plausible and neither is measured, so this change schedules
  the audit and rules on nothing.
- **`TO_IMPROVE_DOC.md` itself.** It stays a root scratch file until
  `by-feature.md` demonstrably replaces it, then it is deleted in a follow-up
  rather than left as a second source of truth.

## Impact

- **Affected specs**: a new `xi-docs-structure` capability.
- **Affected code**: `nix/docs.nix` (stop synthesising `SUMMARY.md`), and four
  string literals in `crates/xi-vm/`.
- **Affected docs**: 18 files move inside `guides/`; 11 intra-docs links
  retarget; `docs/README.md`'s guides table is rebuilt from the new layout and
  gains the `vm.md` row it is missing.
- **Risk**: low and mechanical. mdBook drops any `src/` file absent from a
  hand-written `SUMMARY.md`, which converts the current silent omission of
  `adr/` into a build-visible one, so the nav file needs a completeness check
  rather than trust. That check is task 5.
