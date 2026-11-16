# xi-timings

The duration history: what a derivation took last time, and what that
makes it reasonable to expect this time.

## The one rule

> **A key that changes on every rebuild is not a key.**

A `.drv` hash covers every input, so it changes on exactly the rebuilds
worth comparing. A history keyed by store path has a hit rate equal to
the rate at which the comparison was not needed. The key is
`(pname, system, builder)`.

```text
      nix --log-format internal-json
                 |
                 v
           +-------------+
           |  xi-nixlog  |   a build start, and its machine field
           +-------------+
                 |  Origin
                 v
           +-------------+
           | xi-timings  |   (pname, system, builder) -> durations
           +-------------+
                 |  depends on
                 v
           +-------------+
           |   xi-view   |   Origin: the shared vocabulary
           +-------------+
```

This crate is a **consumer**: it names `xi-view` and nothing else in the
UI, including in its dev-dependencies, because the architecture gate
reads that table too. The arrow from `xi-nixlog` is a value handed down
by the composition root, not an edge in a manifest.

## Why each component is in the key

| component | why                                                                              |
| --------- | -------------------------------------------------------------------------------- |
| `pname`   | it is what survives the rebuild, once the store hash and the version are discarded |
| `system`  | an aarch64 build is not a comparison for an x86_64 one                            |
| `builder` | a laptop against a 64-core remote builder is a delta entirely about hardware, and it comes free from `fields[1]` |

Concurrency is deliberately **not** in the key. A derivation built at
`max-jobs 16` contends for cores against fifteen siblings and is
legitimately slower, so it is recorded against a sample and suppresses
the delta when it differs, rather than splitting the history into
buckets too small to have a median.

## The traps, made unrepresentable

| trap                                        | what makes it unspellable                                                        |
| ------------------------------------------- | --------------------------------------------------------------------------------- |
| a key holding a store path                  | `HistoryKey`'s fields are private, it has no struct literal and no constructor from a path; `of_derivation` keeps only the name |
| a builder typed at a call site              | the builder component is `xi_view::Origin`, the value a build start's machine field becomes; a hostname string is a type error |
| the empty-string-means-local rule, twice    | this crate never interprets the machine field. `Remote("")` and `Local` stay two keys, which is the test that the rule lives only at the event |
| a home talked back into the store           | `HistoryHome` wraps its path privately, so the refusal cannot be undone after resolution |

Two further rules could not be put in the type system and are
constructor refusals instead, each with its own test:

- a key component that is not **one filing component** (`..`, `.`, a
  separator, a control character) is refused, because both components
  become a file name as soon as a sample is persisted, and
  `<hash>-...drv` is a well-formed store path whose name component is
  exactly two dots;
- a state home or a store that is **not absolute** is refused, because
  the component comparison that keeps this crate out of the store
  matches nothing against a relative store.

## Where the history lives

`$XDG_STATE_HOME/xi/timings`, falling back to
`$HOME/.local/state/xi/timings`, and otherwise nowhere at all. There is
no `/tmp` fallback: a history under `/tmp` is a history that disappears,
and a prediction drawn from four samples that are all from today is
worse than no prediction.

`xi/timings` rather than the bare `xi` root, because `xi-core`'s sources
model and `xi-develop`'s sidecars already share `$XDG_STATE_HOME/xi` and
`xi-core` has had to learn `xi-develop`'s file names to stop reporting
them as corruption. A new writer taking its own subdirectory is how that
list stops growing.

The nix store is immutable and garbage collected, so a history kept
there could not be appended to and would vanish at the next collection.
A resolution that lands inside the store is refused, not relocated: a
corrected path is a path nobody asked for.

## Scope

This is task 7.1 of `xi-output-design-system`: the key, and the
location. The sample shape and its recorded concurrency (7.2), the two
floors a delta must clear (7.3), the median basis (7.4) and the
corruption tolerance (7.5) are separate tasks, and `serde` arrives with
the on-disk format rather than ahead of it.
