# Decision: widening `xi.agent/v1` to every `--json` command

Resolves open question 5 of `proposal.md`. Gates task 9.2. Task 1.4.

## The question, verbatim

From `proposal.md`, "Open Questions", item 5:

> `xi.agent/v1` is today the schema of seven `xi agent` subcommands. The `Json`
> renderer widens it to every command that accepts `--json`, which adds
> `command` values without changing the envelope's shape. Decide whether that is
> a `v1` extension or needs `v2`. Leaning toward `v1`, because a consumer keying
> on `command` already has to tolerate values it does not know, but anything
> that parses `data` positionally per command would disagree, and that should be
> checked against `xi agent install`'s consumers before the first release that
> widens it.

`design.md` records the same pointer under the rejected alternative "A second
machine schema for the `Json` renderer": "The renderer adopts the existing
schema, which is also what makes the stdout break survivable for anything
already parsing xi. See open question 5 on whether widening it needs a version
bump."

## Decision

**`v1` extension. No `v2`.** The rule that decides it: an extension may add
members, and may add values to a field whose domain was published as open, and
MUST NOT change the meaning, the requiredness or the type of a member for a
`command` value that already exists. Widening adds `command` values and adds
`data` shapes reachable only through those new values. It touches none of the
seven that exist, so no v1 consumer can observe a changed field. The bump is not
merely unnecessary, it would be counterproductive: a `v2` carrying the same
shape forces every consumer to hold two parsers that differ in nothing.

The decision is conditional on the obligations on task 9.2 listed at the end.
Two of them prevent a widening that would genuinely require `v2`, and one
records a break that is real but is not a break of `xi.agent/v1`.

## Who consumes `xi.agent/v1` today

The task says to check `xi agent install`'s consumers first, and that check is
the single strongest piece of evidence, because `xi agent install` has **no
programmatic consumer at all**. The three Nix modules that install the skills,
`modules/home-manager/agents.nix`, `modules/nixos/agents.nix` and
`modules/flake-parts/agents.nix`, do not invoke `xi agent install` and never
read its envelope: each names the five skills in a Nix list and copies the
`SKILL.md` out of the flake source tree via `home.file` or `environment.etc`.
`openspec/specs/xi-agent/spec.md` states the same ordering in its assumptions,
that Home Manager is the primary path and `xi agent install` "is a required
alternative but not the primary path". The one command whose payload is the most
structural (`InstallPayload`, with a per-file `sha256` and a tagged
`InstallAction`) is therefore read by nobody but a human glancing at one line of
stdout.

Across the whole repository, including `modules/`, `nix/`, `scripts/`,
`.github/workflows/` and `docs/`, the consumers of the envelope are:

- **The five installed skill documents**, which are prose read by a language
  model rather than code read by a parser. Every one of them dispatches on the
  subcommand _it_ chose to invoke and then reads `data` by member name:
  `data.workspace.root`, `data.devshell.state`, `data.validation.steps[]`,
  `data.outputs[].category`, `data.clean`, `data.entries[].git-status`,
  `data.root`. Not one of the five reads `schema`, and not one reads `command`.
  There is no positional read of `data` anywhere in them, which is exactly the
  disagreement the open question flagged as the thing that would force `v2`, and
  it does not exist.
- **Three in-repo tests** that assert the literal string:
  `crates/xi-agent/tests/bdd_devshell.rs:50` and
  `crates/xi-agent/tests/bdd_context.rs:98` assert the schema member appears in
  the emitted line, and `crates/xi-agent/tests/bdd_schema_stability.rs:113`
  asserts `SCHEMA_V1` starts with `xi.agent/v` and ends with `1`.
- **Nothing else.** No shell script under `scripts/`, no CI job among the ten
  workflows (none invokes `xi agent`), no Nix module, no editor integration, no
  `jq` invocation in the documentation tree, and no mention of `xi agent` in
  `docs/` at all. MCP is explicitly out of scope for v1 per
  `openspec/specs/xi-agent/spec.md`, so the one prospective consumer that would
  parse the envelope programmatically does not exist yet.

The practical reading: there is no external contract to break, and the only
machine readers are three assertions inside this repository that stay true under
a widening. The frozen requirement that governs the question is
"Backwards-compatible schema evolution" in `openspec/specs/xi-agent/spec.md`,
whose scenario is an agent that understands an older minor version parsing a
newer response of the same major, and whose rule is "additive changes only
within a major version". A widening that adds `command` values is additive by
that definition.

## What the envelope guarantees today

Measured from `crates/xi-agent/src/schema.rs` and confirmed byte for byte
against the two captured agent invocations in the corpus. `xi agent stage`,
abridged to one entry:

```json
{
  "schema": "xi.agent/v1",
  "command": "stage",
  "generated": "2026-11-13T08:44:40.585599381Z",
  "duration_ms": 20,
  "data": {
    "entries": [
      {
        "path": "lab/nix-error-dx/.gitignore",
        "git-status": "untracked",
        "staged": false
      }
    ]
  }
}
```

`xi agent validate`, abridged to two steps:

```json
{
  "schema": "xi.agent/v1",
  "command": "validate",
  "generated": "2026-11-13T08:44:40.648536889Z",
  "duration_ms": 0,
  "data": {
    "steps": [
      {
        "id": "fmt-check",
        "command": ["xi", "fmt", "--check"],
        "purpose": "verify formatting is stable",
        "blocking": true
      },
      {
        "id": "flake-check",
        "command": ["xi", "check"],
        "purpose": "evaluate nix flake check outputs",
        "blocking": true,
        "depends-on": ["doctor"]
      }
    ]
  }
}
```

Both captures have an empty stderr file, which is the measured half of the
"progress stays on stderr" scenario: on a clean read there is no stderr at all.

**Required members, always present:**

- `schema`, a string, `SCHEMA_V1`. The published rule in
  `specs/001-xi-agent/data-model.md` is that it "MUST start with `xi.agent/v`
  followed by an integer major".
- `command`, a string, whose domain is published **open**: the data model spells
  it `"context" | "outputs" | "devshell" | ...`, with the ellipsis in the source
  document. Today it takes exactly seven values, one `pub const CMD` per module:
  `context`, `outputs`, `devshell`, `stage`, `manifest`, `validate`, `install`.
- `generated`, an RFC3339 timestamp string.
- `duration_ms`, an unsigned integer. The key is snake_case, because
  `Envelope<T>` carries no `rename_all` while every payload struct does.
- `data`, the command-specific payload, **nullable but never absent**. It
  serialises as a literal null on a hard error, which `bdd_schema_stability.rs`
  asserts directly.

**Optional members, absent when empty:** `errors` and `warnings`, both
`Vec<Diagnostic>` under `skip_serializing_if = "Vec::is_empty"`. Neither appears
in either capture, so a v1 consumer already has to tolerate their absence. A
`Diagnostic` has `code` and `message` required, `source` and `hint` optional. A
response may carry both `data` and a non-empty `errors`, which is the published
partial-success case.

`data` is keyed by `command` and is a union of seven payload types:
`AgentContext`, `OutputsPayload`, `DevshellPayload`, `StagePayload`,
`ManifestPayload`, `ValidationPlan` (or one `ValidationEvent` per line under
`--run`) and `InstallPayload`.

## Would widening change an existing field's meaning

Not by accident, and the reason is structural rather than lucky: **no `xi agent`
subcommand accepts `--json`**. The agent surface is JSON by default, and
`crates/xi-agent/src/args.rs` contains the string `json` zero times. The 46
`--json` sites measured across the 131 invocations in `logs/_help-tree.txt` are
therefore disjoint from the seven agent subcommands as sets of invocations, so a
widening cannot silently reinterpret an existing `command` value by accident.

It can do so on purpose, and that is the trap the open question described. Two
of the 46 are near-synonyms of an agent subcommand: `xi develop --json` and
`xi develop list --json` sit next to `xi agent devshell`, and `xi show --json`
sits next to `xi agent outputs`. If the widened renderer named `xi develop`'s
envelope `command: "devshell"`, a consumer keying on `devshell` would receive a
payload that is not a `DevshellPayload`, while `schema` still read
`xi.agent/v1`. That is exactly the case of a field that always described an
agent operation starting to describe something else, and it is a `v2` trigger.
It is also entirely avoidable by naming discipline, which is why obligation 1
below is a condition of this decision rather than advice.

The other reading worth closing: a consumer that parsed `data` positionally per
command would disagree with the widening. No such consumer exists (see above),
and the contract never promised one. The data model publishes `command` with an
open domain and publishes evolution as additive, so a consumer that assumed a
closed seven-value enum assumed something the document does not say.

## The break that is real, and it is not `xi.agent/v1`'s

The 46 `--json` invocations do not share one convention today. They split three
ways, and the widening is a different kind of event for each.

- **Twelve invocations carry their own version member.**
  `xi <scope> sources
  diff`, `sync` and `events`, across the four scopes, emit
  a struct whose first member is `schema_version: u32`, set from
  `SOURCES_SCHEMA_VERSION = 1` at `crates/xi-core/src/sources.rs:758`. This is a
  second envelope, independently versioned, and it is **frozen by a merged
  spec**: `openspec/specs/xi-sources-observability/spec.md` requires that "the
  output is a two-row envelope: a schema version header followed by body rows,
  sorted descending by time". Wrapping these in `xi.agent/v1` must preserve
  `schema_version` inside `data` rather than replacing it, because dropping it
  would violate a merged requirement this change does not amend.
- **Thirty-four invocations carry nothing.** Everything else, including
  `xi <scope> sources cache prestage`, `unstage` and `status` (which, unlike
  their siblings in the same file, serialise the bare report with no version
  member), the whole `build` / `boot` / `test` / `build-vm` / `build-image`
  family, `xi show`, `xi deploy`, `xi develop`, `xi develop list`, the six
  `xi search` forms, `xi vm check` and `status`, and `xi home|system status`.
  These print `serde_json::to_string_pretty` of a payload struct straight to
  stdout. For them the widening is a **breaking change on their own surface**: a
  payload that was the whole document becomes the value of `data`.

So the compatibility cost of this change does not land on `xi.agent/v1`, which
gains only new `command` values. It lands on the 46 `--json` surfaces, which
gain a wrapper. That break belongs in task 10.5's documentation of the stdout
break alongside the `nom` cutover, and the version question it raises is a
question about `SOURCES_SCHEMA_VERSION`, not about `xi.agent/v`.

## Expressibility against the shipped `xi-view` facade

Whatever 9.2 emits has to come out of `crates/xi-view/src/json.rs`, which is
already committed. Two findings, one clean and one that needs a call in 9.2.

**The `Json` value type is sufficient.** Every member of `xi.agent/v1` maps to a
committed variant: `generated` to `Str` (RFC3339 is a string, so the absent
float variant costs nothing here), `duration_ms` to `Uint`, a null `data` to
`Null`, `ahead_behind: Option<(u32, u32)>` to an `Arr` of two `Uint`, every enum
to `Str` through its kebab-case serde name, every boolean to `Bool`. No v1
payload contains a floating-point number anywhere, so the writer's deliberate
omission of a float variant does not block the schema. `Obj` being a `Vec` of
pairs in insertion order is what makes the byte-identical requirement
(SC-ODS-021) reachable at all.

One thing the writer will not do for you: `xi.agent/v1` mixes key conventions.
The envelope's own `duration_ms` is snake_case while every payload member is
kebab-case (`git-status`, `depends-on`, `xi-config`, `package-count`,
`all-blocking-passed`), because `Envelope<T>` has no `rename_all` and the
payload structs all do. Both captures above show the mix inside one line. The
ordered-pair writer reproduces it exactly, but only if 9.2 spells each key as a
literal rather than deriving keys from one convention. A renderer that
normalised the envelope to kebab-case would rename a required member, and a
rename _is_ a `v2` trigger under the published rule. This is the one way task
9.2 could accidentally need `v2`.

**The `Envelope` component is under-specified for this job, and that is a
finding.** `crates/xi-view/src/components.rs` ships
`Envelope { schema: String, payload: Json }`, two members, and the `Plain`
reference renderer writes it as two lines, the schema on the first and the
payload on the second. The component therefore has no named home for `command`,
`generated`, `duration_ms`, `data`, `errors` or `warnings`, five of which
`specs/xi-output-reference/spec.md` requires the envelope to carry: "both carry
`schema`, `command`, `generated`, `duration_ms` and `data`, with `schema`
reading `xi.agent/v1`". Task 9.2 must resolve this one way and say which: either
`payload` is the complete v1 object including its own `schema` member, in which
case the component's `schema` is a projection for the human renderers and
`Plain`'s two-line form prints the schema twice, or the component grows the four
remaining required members and `payload` comes to mean `data` alone. The second
is the honest shape and matches the spec's wording, but it edits a committed
file, so it belongs to 9.2 rather than to this decision. Either way the facade
needs no new dependency: this is a shape question, not a serialisation one.

## What task 9.2 must therefore do

1. **Name every widened `command` by its argv path, dotted, and never reuse one
   of the seven.** `xi develop` is `develop.status`, not `devshell`; `xi show`
   is `flake.show`, not `outputs`; `xi home sources cache status` is
   `home.sources.cache.status`. Hold it with a test asserting that the set of
   widened values is disjoint from the seven existing `CMD` constants and that
   each widened value is its invocation's argv path with spaces replaced by
   dots. This test is what keeps the `v1` decision true: without it, the next
   command added can reinterpret an existing value in silence, which is the one
   failure the version number would be unable to warn anybody about.
2. **Keep `data` keyed by `command` and never positional, and keep `schema`
   reading `xi.agent/v1` exactly.** Do not introduce a second version member, a
   `kind` discriminator beside `command`, or any per-command top-level member.
   Emit the five required keys always, including a literal null `data` on a hard
   error, and omit `errors` and `warnings` when empty, matching the bytes both
   corpus captures show. Spell `duration_ms` snake_case and every payload key
   kebab-case.
3. **Preserve `schema_version` inside `data` for the twelve sources invocations
   that carry it, and document the wrapper as a break for all 46.**
   `openspec/specs/xi-sources-observability/spec.md` is merged and requires the
   schema-version header, so the widening nests the two versions rather than
   replacing one with the other. The break for the thirty-four unversioned
   surfaces is a genuine stdout break and goes in task 10.5's note with the
   `nom` cutover, not into this envelope's version number.
4. **Decide the `Envelope` component's shape** as described above and record
   which reading was taken, since `specs/xi-output-components/spec.md` makes
   `machine.json` the Envelope component and nothing else, so the component's
   members are the whole view.
5. **Carry the JSONL case forward unchanged.** The merged agent contract has
   `xi agent validate --run` emit one envelope per line, and
   `xi <scope> sources events` and `sources log tail` have the same streaming
   shape. The reference spec's "stdout carries exactly one envelope and nothing
   else" is a rule about progress not polluting stdout, and on a streaming
   command it reads per event. State that in 9.2 rather than leaving two
   requirements looking contradictory.

## What would reopen this and force `v2`

Three things, none of them in scope here: reusing one of the seven `command`
values for a different payload (obligation 1 exists to prevent it); renaming or
re-typing any of `schema`, `command`, `generated`, `duration_ms` or `data`
(obligation 2); or making `errors` or `warnings` required, which would break the
absent-when-empty shape both captures rely on. A fourth, later candidate: if MCP
lands and parses the envelope positionally, the contract it wants should be
negotiated then, against a document that will by then have carried the widened
`command` domain for a release.
