# Design: xi-package-verbs

## 1. The constraint that shapes everything

`xi` writes exactly one place: the imperative Nix profile. It reads two: that
profile, and the declaratively deployed closure. The asymmetry is the design
problem, and it is a reporting problem rather than a routing one.

```
xi install / remove ──(nix profile add/remove)──▶ imperative profile
                                                         │
xi list / search    ┄┄┄┄┄┄┄┄ reads both ┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄ ├─▶ reconcile
                                                         │
                    ┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄┄ deployed closure┘
                                           (xi never writes this)
```

Without reconciliation, `xi search ripgrep` reports "not installed" while `rg`
is on `PATH` from home-manager, and `xi install` walks into a `buildEnv`
collision it could have predicted.

An earlier draft of this design proposed a three-way destination resolver
(profile / declarative config / devshell). That was wrong: xi has one write
path, so there is nothing to resolve. The resolver is deleted from this design
rather than demoted, and the reconciliation takes its place.

## 2. Seam: `xi-profile`

A new crate, not a module of `xi-core`. Three reasons, in this repo's own
vocabulary:

1. **It is a fact consumer.** It calls `Facts::get`, and
   `docs/adr/0001-three-crates-for-nix-state.md` states the fact store may name
   an xi crate but must not name a consumer. A module inside `xi-core` would
   make `xi-core` a consumer, and `xi-core` is named by everything.
2. **Two adapters at one seam.** A profile written by `nix profile add` has a
   `manifest.json` with `originalUrl` and `attrPath`; one written by `nix-env`
   or home-manager activation has a `manifest.nix` with neither. One adapter
   would make the seam hypothetical; two make it real.
3. **It survives the deletion test.** Delete it and the same reconciliation
   reappears in `list`, `search`, `install`, `remove` and `doctor`.

Interface, deliberately four questions:

```
open(scope_or_path) -> Profile      both origins, already reconciled
elements()          -> &[Element]   what is installed, and from where
provides(name)      -> Provision    "when I type fd, what runs"
shadow_for(cand)    -> ShadowPlan   the priority decision, as a pure function
```

`shadow_for` takes the colliding set and returns the decision. No store, no
profile, no terminal, so the rule that replaces `--priority` is unit-testable.

## 3. The shadow rule

Priority answers "which symlink wins inside the union". Nobody has that
question. The question is "when I type `fd`, what runs". The rule, total over
its input:

| Situation                  | Passed to nix                   |
| -------------------------- | ------------------------------- |
| nothing else provides it   | no `--priority` at all          |
| something else provides it | `--priority min(colliding) - 1` |
| `--behind` given           | `--priority max(colliding) + 1` |
| `--priority N` given       | `N`, as nix passthrough         |

The operator-facing vocabulary is **shadow**, which they already hold from
`PATH`. No xi surface prints an integer priority, and `AtShadow` is an atom with
one field so that is structural rather than a convention.

Detection happens before evaluation, which nix cannot do: the reconciliation in
section 2 has read both populations already.

## 4. Design-system placement

The rule is the system's own: a value names the level directly below it. A
consumer emits a view model and never bytes.

**Reuse unchanged.** `Block::Inventory` + `InventoryItem` carry `xi list` and
`xi history`: the item already splits `name` from `version`, already caps
members at `MEMBER_LIMIT` with a stated elision, and its `default` field is
documented as "whether a bare invocation would pick this one", which is the
shadow flag under another name. `Value::Absent(Absence { because })` carries the
empty-provenance column with its reason, and its own doc argues this exact case.
`Finding` / `HealthCheck` / `Remedy` carry the doctor check, folding instances
and printing one remedy. `Listing::capped_with`, `Block::KeyVal`,
`Block::Summary` and `Block::Diff` cover the rest.

**Two components withdrawn.** An earlier draft proposed `Catalog` and `Card`.
Both fail the deletion test: `Catalog` is `Block::Inventory` plus a selection
number, and the number belongs to the interaction; `Card` is `KeyVal` plus
`Summary` composed in a `Report`.

**Extend four.** `Value::Size(u64)` (seven variants and none holds a byte count;
`Count { n, unit }` would render `12582912 bytes`). `InventoryItem::facts` typed
rather than `Vec<String>` (otherwise a size in a fact is a consumer formatting
bytes, and the fourth formatter is born). `CommandKind::Profile` (thirteen
kinds, none is `profile`, which is why the raw spawn exists).
`xi-core::prompt::Selection`, routed through the existing `route()` table so an
unattended run refuses rather than taking option one.

**Create four.** A size intention and the `AtSize` and `AtShadow` atoms in the
semantic tier, and `Pick` in the facade. `Pick` is the only genuinely new
component: a selection request has a pending answer, which no block models.

## 5. Gates this must not trip

Each is an existing test, not a review preference.

- A consumer formatting bytes trips the token and layer-leak gate classes.
- A second `inquire` dependency trips
  `crates/xi-core/tests/bdd_prompt_surface.rs`, which asserts exactly one
  manifest declares it, in both TOML spellings. `Pick` lands behind
  `xi-core::prompt`, not beside it.
- An unargued dependency, or any `xi-*` name in a fact-store-side dependency
  table including Cargo's rename form, trips `bdd_manifest_discipline.rs`.
- A silent cap trips the component tier: no primitive takes a slice, they take
  `Drawn`, whose only constructor takes a `Listing` whole.

## 6. Ordering rationale

`xi info` is first because it mutates nothing, forces the size intention, and
spends the four discarded search fields. The reconciliation is next-to-last
before the mutating verbs because both of them need it and it can be shipped
read-only. `xi update` is independent of all of it and can land at any point.

## 7. Alternatives considered

- **A destination resolver over three install targets.** Rejected: xi has one
  write path. See section 1.
- **A separate xi-owned profile earlier on `PATH`.** Makes collisions
  structurally impossible and moves resolution to `PATH` order, which operators
  model correctly. Not adopted as the default: it requires owning part of the
  shell init, and it breaks the property that `nix profile list` still sees
  everything xi did. Worth offering as opt-in later.
- **Refusing on collision instead of deciding.** Safe and annoying. The operator
  typed the name of the thing they want; every other package manager reads that
  as intent.
- **Keeping the batched `nix path-info -Sh --json` call instead of per-element
  `Facts::get`.** Left open deliberately: `get_closure_sizes_batch` does one
  subprocess for many paths, `Facts::get` memoises per question. The trade is
  real and is settled during task 4, not assumed here. Note that `-Sh` asks nix
  to format the number, and `crates/nix-facts/src/closure_size.rs` already
  records that formatting a number is not a fact.
