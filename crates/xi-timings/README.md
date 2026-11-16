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

## An invalid comparison is suppressed, not shown

A `Sample` is a duration and the `Concurrency` the run that produced it
was given. `Sample::compared_at` takes the concurrency of the run asking
and returns one of two things:

| the two limits          | what comes back     | what may be said                         |
| ----------------------- | ------------------- | ---------------------------------------- |
| the same known number   | `Comparison::Comparable(Basis)` | the previous duration, and a delta against it |
| different, or either unknown | `Comparison::Suppressed` | the previous duration, shown bare, and no delta |

A confident wrong delta is worse than an absent one, so the suppression
is not a flag on a number that is still there to be used: the two
outcomes are **different types**. Whatever computes a delta takes a
`Basis`, `Basis` has a private field and a crate-private constructor,
and there is no way to get one out of a `Suppressed`.

`Concurrency::Unknown` is a real case rather than a defensive one: xi's
`--max-jobs` is an `Option<usize>` that is simply not passed through
when it is absent, and nix then resolves its own limit from `nix.conf`
or from `auto`, so the number exists and xi never learns it. An unknown
limit **never agrees with another unknown limit**, because two runs that
each failed to record their limit were not thereby given the same one.
That is also why `Concurrency` has neither `PartialEq` nor `Hash`: a
derived `==` answers `true` for two unknowns, and two values that hash
alike are comparable by hashing them. `agrees_with` is the comparison,
and the wrong spelling is a compile error.

`--cores` is a second axis of contention that the requirement does not
name, and it is not modelled. A run whose `--cores` moved while its
`--max-jobs` held still is comparable as far as this crate is concerned.
That is a stated gap, not a discovered one.

## A delta clears two floors or is not printed

A comparison the concurrency gate admitted is still not news on its own.
`Basis::against` takes what this run measured and applies **both**
floors:

| floor    | value             | what it silences                                    |
| -------- | ----------------- | --------------------------------------------------- |
| relative | `5%` of the basis | ordinary run-to-run variation, a few percent on a build machine |
| absolute | `250ms`           | a change too small to act on in itself, however large a proportion it is |

A change must clear both, which is to say it must be at least
`max(250ms, 5% of the basis)`. So 40ms on a 200ms build is
`BelowAbsolute` and 2s out of eight hours is `BelowRelative`, which are
the requirement's two scenarios, and the third scenario is why the
values are chosen to be quiet rather than tight: a display that flags
every run is read as decoration within a week.

The two values come out of the scenarios and nothing else. The first two
fix an interval each: the absolute floor above 40ms and at or below 2s,
the relative floor above 0.007% and at or below 20%. Inside those, `5%`
is picked by the third scenario, since ordinary variation is a few
percent. `250ms` is picked by the interaction between the floors: a
change clears both only at `max(absolute, 5%)`, so the absolute floor is
the only rule that speaks for any build shorter than twenty times it. At
`1s` that would be every build under twenty seconds, which is most
derivations in a run, and the relative rule would be dead for all of
them. At `250ms` it is builds under five seconds.

The values are **not** public. `xi-output-components` says a threshold is
read from the component that owns it rather than restated per surface,
because a threshold rounded differently at six call sites is six
behaviours. A caller gets the decision, not the numbers it was taken
with.

The refusal says which floor held the change back (`BelowAbsolute`,
`BelowRelative`, `BelowBoth`), because that is the content of the two
scenarios: each clears one floor and misses the other, and a single
undifferentiated refusal would let both tests pass against a gate that
refused everything.

`Notable` deliberately carries no direction. Slower and faster resolve
two different intentions in the token layer, which owns that distinction
and derives it from the two durations `Notable` already holds. Naming it
again here would be a second vocabulary for one fact.

### What the floors cannot prevent

The token layer's `Delta::of` takes two bare durations, and
`Comparison::previous` hands one out in both of its branches, because a
suppressed duration is still *shown*. A composition root can therefore
draw a delta that both gates refused, and no type in this crate stops it.
Closing that means making the renderer's only path to a delta take a
`Notable`. It cannot be closed from here: the token layer is the UI
definition and a consumer sits below it.

`Delta::of` also returns nothing when the two durations are equal. That
is a molecule declining to draw `+0s`, not a second threshold: it
refuses a strict subset of what these floors refuse, so the two cannot
disagree. A floor added there would be the thing that made them
disagree.

## The traps, made unrepresentable

| trap                                        | what makes it unspellable                                                        |
| ------------------------------------------- | --------------------------------------------------------------------------------- |
| a key holding a store path                  | `HistoryKey`'s fields are private, it has no struct literal and no constructor from a path; `of_derivation` keeps only the name |
| a builder typed at a call site              | the builder component is `xi_view::Origin`, the value a build start's machine field becomes; a hostname string is a type error |
| the empty-string-means-local rule, twice    | this crate never interprets the machine field. `Remote("")` and `Local` stay two keys, which is the test that the rule lives only at the event |
| a home talked back into the store           | `HistoryHome` wraps its path privately, so the refusal cannot be undone after resolution |
| a sample without its concurrency            | `Sample::recorded` takes both; there is no constructor from a bare duration, and an unrecorded limit is the stated `Concurrency::Unknown` |
| a previous duration read around the gate    | `Sample` has no duration accessor. The only way to a previous duration is `compared_at`, which is the function that applies the rule |
| a basis minted from a withheld duration     | `Basis` has a private field, and the one constructor that mints it is crate-private so a caller cannot pass itself two concurrencies it invented |
| a notable change minted by hand             | `Notable` has private fields and a crate-private constructor; the only way to hold one is to have been handed it by `Basis::against` after both floors passed |
| a delta drawn from a change that is noise   | `Noise` names the floor that held the change back and carries no duration at all, so the refused branch has nothing in it to subtract |
| one floor asked on its own                  | both are applied by `Basis::against`, and there is no public predicate for either, so "both required" is a property of the API rather than of the call sites that remember to check twice |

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

Tasks 7.1, 7.2 and 7.3 of `xi-output-design-system`: the key, the
location, the sample shape, the concurrency gate and the two floors. The
median basis (7.4) and the corruption tolerance (7.5) are separate
tasks. A single sample is still what a delta is measured against; 7.4
replaces that with a median over the retained samples, and it replaces
what `compared_at` reads rather than anything the floors do.

Nothing here reads or writes a file yet, which is why `serde` is still
not a dependency. 7.1 deferred it to "the on-disk format"; 7.2 and 7.3
are the shape of a sample and the two decisions taken over it, all in
memory, and none of them needs an encoding. The encoding belongs with the reader that has
to degrade a corrupt file to silence, which is 7.5's requirement and has
7.5's test.
