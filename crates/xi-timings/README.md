# xi-timings

The duration history: what a derivation took last time, and what that makes it
reasonable to expect this time.

## The one rule

> **A key that changes on every rebuild is not a key.**

A `.drv` hash covers every input, so it changes on exactly the rebuilds worth
comparing. A history keyed by store path has a hit rate equal to the rate at
which the comparison was not needed. The key is `(pname, system, builder)`.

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

This crate is a **consumer**: it names `xi-view` and nothing else in the UI,
including in its dev-dependencies, because the architecture gate reads that
table too. The arrow from `xi-nixlog` is a value handed down by the composition
root, not an edge in a manifest.

## Why each component is in the key

| component | why                                                                                                              |
| --------- | ---------------------------------------------------------------------------------------------------------------- |
| `pname`   | it is what survives the rebuild, once the store hash and the version are discarded                               |
| `system`  | an aarch64 build is not a comparison for an x86_64 one                                                           |
| `builder` | a laptop against a 64-core remote builder is a delta entirely about hardware, and it comes free from `fields[1]` |

Concurrency is deliberately **not** in the key. A derivation built at
`max-jobs 16` contends for cores against fifteen siblings and is legitimately
slower, so it is recorded against a sample and suppresses the delta when it
differs, rather than splitting the history into buckets too small to have a
median.

## An invalid comparison is suppressed, not shown

A `Sample` is a duration and the `Concurrency` the run that produced it was
given. `Sample::compared_at` takes the concurrency of the run asking and returns
one of two things:

| the two limits               | what comes back                 | what may be said                                |
| ---------------------------- | ------------------------------- | ----------------------------------------------- |
| the same known number        | `Comparison::Comparable(Basis)` | the previous duration, and a delta against it   |
| different, or either unknown | `Comparison::Suppressed`        | the previous duration, shown bare, and no delta |

A confident wrong delta is worse than an absent one, so the suppression is not a
flag on a number that is still there to be used: the two outcomes are
**different types**. Whatever computes a delta takes a `Basis`, `Basis` has a
private field and a crate-private constructor, and there is no way to get one
out of a `Suppressed`.

`Concurrency::Unknown` is a real case rather than a defensive one: xi's
`--max-jobs` is an `Option<usize>` that is simply not passed through when it is
absent, and nix then resolves its own limit from `nix.conf` or from `auto`, so
the number exists and xi never learns it. An unknown limit **never agrees with
another unknown limit**, because two runs that each failed to record their limit
were not thereby given the same one. That is also why `Concurrency` has neither
`PartialEq` nor `Hash`: a derived `==` answers `true` for two unknowns, and two
values that hash alike are comparable by hashing them. `agrees_with` is the
comparison, and the wrong spelling is a compile error.

`--cores` is a second axis of contention that the requirement does not name, and
it is not modelled. A run whose `--cores` moved while its `--max-jobs` held
still is comparable as far as this crate is concerned. That is a stated gap, not
a discovered one.

## A delta clears two floors or is not printed

A comparison the concurrency gate admitted is still not news on its own.
`Basis::against` takes what this run measured and applies **both** floors:

| floor    | value             | what it silences                                                         |
| -------- | ----------------- | ------------------------------------------------------------------------ |
| relative | `5%` of the basis | ordinary run-to-run variation, a few percent on a build machine          |
| absolute | `250ms`           | a change too small to act on in itself, however large a proportion it is |

A change must clear both, which is to say it must be at least
`max(250ms, 5% of the basis)`. So 40ms on a 200ms build is `BelowAbsolute` and
2s out of eight hours is `BelowRelative`, which are the requirement's two
scenarios, and the third scenario is why the values are chosen to be quiet
rather than tight: a display that flags every run is read as decoration within a
week.

The two values come out of the scenarios and nothing else. The first two fix an
interval each: the absolute floor above 40ms and at or below 2s, the relative
floor above 0.007% and at or below 20%. Inside those, `5%` is picked by the
third scenario, since ordinary variation is a few percent. `250ms` is picked by
the interaction between the floors: a change clears both only at
`max(absolute, 5%)`, so the absolute floor is the only rule that speaks for any
build shorter than twenty times it. At `1s` that would be every build under
twenty seconds, which is most derivations in a run, and the relative rule would
be dead for all of them. At `250ms` it is builds under five seconds.

The values are **not** public. `xi-output-components` says a threshold is read
from the component that owns it rather than restated per surface, because a
threshold rounded differently at six call sites is six behaviours. A caller gets
the decision, not the numbers it was taken with.

The refusal says which floor held the change back (`BelowAbsolute`,
`BelowRelative`, `BelowBoth`), because that is the content of the two scenarios:
each clears one floor and misses the other, and a single undifferentiated
refusal would let both tests pass against a gate that refused everything.

`Notable` deliberately carries no direction. Slower and faster resolve two
different intentions in the token layer, which owns that distinction and derives
it from the two durations `Notable` already holds. Naming it again here would be
a second vocabulary for one fact.

### What the floors cannot prevent

The token layer's `Delta::of` takes two bare durations, and
`Comparison::previous` hands one out in both of its branches, because a
suppressed duration is still _shown_. A composition root can therefore draw a
delta that both gates refused, and no type in this crate stops it. Closing that
means making the renderer's only path to a delta take a `Notable`. It cannot be
closed from here: the token layer is the UI definition and a consumer sits below
it.

`Delta::of` also returns nothing when the two durations are equal. That is a
molecule declining to draw `+0s`, not a second threshold: it refuses a strict
subset of what these floors refuse, so the two cannot disagree. A floor added
there would be the thing that made them disagree.

## The basis is a median over the retained samples

Both gates above take a previous duration as given. `History` is what produces
one. It holds the last **five** samples for a key, and `History::compared_at`
hands back the median over those the concurrency rule admits, so a single cold
cache does not become what the derivation takes.

A mean is moved by an outlier in proportion to how far out it is, which is the
opposite of what is wanted: the worse the anomaly, the more it corrupts the
basis. Four runs near 64s and one at 600s have a mean of 171s, against which the
next ordinary 64s run is a 62% improvement that clears both floors and gets
printed. The median of the same five is 65s, and the next ordinary run is
correctly nothing at all.

For an even count the **lower** of the two middle samples is taken, rather than
their mean. Averaging mints a duration no run ever took and then files it as the
thing this derivation takes, which is the same defect `Concurrency::of_max_jobs`
refuses one layer down when it declines to invent a job limit. Every basis this
crate hands out was measured.

Five, because the requirement's scenario is four typical samples and one
outlier, so a shorter window could not hold the case it is about; odd, so the
median is a sample and not a choice between two; and no longer, because a window
of `n` only adopts a genuine step change, a faster builder or a new compiler,
once it is the majority, so after `n / 2 + 1` runs. At five that is three runs.
At twenty-one it would be eleven runs each reported as notable, which is the
"cries wolf" failure arriving by a different road. The number is private for the
same reason the floors are.

The concurrency gate runs **before** the median, not after it. Taking the median
first and gating afterwards would mix durations measured under different
contention into one number and then compare against it, which is the delta the
gate exists to withhold, laundered through an average. When no retained sample
is comparable the delta is suppressed and the number shown bare is the median
over everything retained; showing the most recent sample instead would
reintroduce "one slow run becomes the usual" in the one place the operator still
reads a number.

An empty history is not a suppression. A suppression has a number and withholds
the delta; an empty history returns nothing at all, which is what "no history
means no estimate" needs to be able to tell apart.

## The traps, made unrepresentable

| trap                                          | what makes it unspellable                                                                                                                                                                                                                                   |
| --------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| a key holding a store path                    | `HistoryKey`'s fields are private, it has no struct literal and no constructor from a path; `of_derivation` keeps only the name                                                                                                                             |
| a builder typed at a call site                | the builder component is `xi_view::Origin`, the value a build start's machine field becomes; a hostname string is a type error                                                                                                                              |
| the empty-string-means-local rule, twice      | this crate never interprets the machine field. `Remote("")` and `Local` stay two keys, which is the test that the rule lives only at the event                                                                                                              |
| a home talked back into the store             | `HistoryHome` wraps its path privately, so the refusal cannot be undone after resolution                                                                                                                                                                    |
| a sample without its concurrency              | `Sample::recorded` takes both; there is no constructor from a bare duration, and an unrecorded limit is the stated `Concurrency::Unknown`                                                                                                                   |
| a previous duration read around the gate      | `Sample` has no public duration accessor. The only way out for a caller is `compared_at`, which is the function that applies the rule; the crate-private `taken` exists because a median is a decision over a series and has to sort the durations together |
| a basis over one run, while holding a history | `History` hands out no samples. A caller that could take them back could pick one and ask it for a basis, which is the single previous duration the median exists to replace                                                                                |
| a history longer than its window              | the field is private and there is no struct literal, so a reader cannot fill the retention in with however many samples it found on disk                                                                                                                    |
| the window restated at a call site            | how many samples are retained is private, for the reason the floors' values are: a retention trimmed to a different length by the writer is a second window                                                                                                 |
| a basis minted from a withheld duration       | `Basis` has a private field, and the one constructor that mints it is crate-private so a caller cannot pass itself two concurrencies it invented                                                                                                            |
| a notable change minted by hand               | `Notable` has private fields and a crate-private constructor; the only way to hold one is to have been handed it by `Basis::against` after both floors passed                                                                                               |
| a delta drawn from a change that is noise     | `Noise` names the floor that held the change back and carries no duration at all, so the refused branch has nothing in it to subtract                                                                                                                       |
| one floor asked on its own                    | both are applied by `Basis::against`, and there is no public predicate for either, so "both required" is a property of the API rather than of the call sites that remember to check twice                                                                   |
| a failed write propagated with `?`            | `Filing` is not a `Result` and implements no `Try`, so the shortest spelling of "fail the build because the history did not get written" does not compile                                                                                                   |
| a write refusal treated as an error           | `Unwritten` does not implement `Error`, and the orphan rule means no crate downstream can give it the implementation, so there is no `From` into a caller's error type                                                                                      |
| a read that can fail                          | `HistoryStore::load` returns a `History` and not a `Result<History, _>`; a state directory the operator cannot read has nowhere to become an exit code                                                                                                      |
| a store pointed at a bare path                | `HistoryStore::at` takes a `HistoryHome`, the type that already refused to resolve inside the nix store, and holds it rather than copying the path out                                                                                                      |
| a clamped duration filed as measured          | a duration too large for the format is `Unwritten::Unmeasurable` and the whole write is abandoned, because a clamped duration is a number no run took                                                                                                       |

Three further rules could not be put in the type system and are constructor
refusals instead, each with its own test:

- a key component that is not **one filing component** (`..`, `.`, a separator,
  a control character) is refused, because both components become a file name as
  soon as a sample is persisted, and `<hash>-...drv` is a well-formed store path
  whose name component is exactly two dots;
- a state home or a store that is **not absolute** is refused, because the
  component comparison that keeps this crate out of the store matches nothing
  against a relative store;
- xi's own **aggregate derivation** is refused by name, because it is built like
  any other node in the goal graph and would otherwise file a history of its own
  under a name nobody asked to build.

## Where the history lives

`$XDG_STATE_HOME/xi/timings`, falling back to `$HOME/.local/state/xi/timings`,
and otherwise nowhere at all. There is no `/tmp` fallback: a history under
`/tmp` is a history that disappears, and a prediction drawn from four samples
that are all from today is worse than no prediction.

`xi/timings` rather than the bare `xi` root, because `xi-core`'s sources model
and `xi-develop`'s sidecars already share `$XDG_STATE_HOME/xi` and `xi-core` has
had to learn `xi-develop`'s file names to stop reporting them as corruption. A
new writer taking its own subdirectory is how that list stops growing.

The nix store is immutable and garbage collected, so a history kept there could
not be appended to and would vanish at the next collection. A resolution that
lands inside the store is refused, not relocated: a corrected path is a path
nobody asked for.

## A missing or corrupt history degrades to silence

The four rules above are in memory, and a history that does not outlive the
process predicts nothing. `HistoryStore` is the file behind them, and it is the
only place in this crate where something outside the process can be wrong. So
neither of its entry points has an error arm:

| entry point            | returns   | why not a `Result`                                                                                                                                                                                                                                  |
| ---------------------- | --------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `HistoryStore::load`   | `History` | every way a read can fail means the same thing to a caller, which is that there is no previous duration. An empty history already says that, so the failure path and the cold-start path are one path rather than two that have to be kept agreeing |
| `HistoryStore::record` | `Filing`  | `Result` has a `?`. `store.record(key, sample)?` inside a `main` that returns `Result` is one keystroke, reads as diligence, and makes a read-only state directory end a build that had already succeeded                                           |

`Filing` is `Kept` or `Dropped(Unwritten)`, and `Unwritten` carries a
`std::io::ErrorKind` rather than an `io::Error`. That is the load-bearing part:
`io::Error` implements `Error`, so it converts into whatever error type the
composition root's `main` returns, and a `?` would be one `From` away.
`ErrorKind` implements no such trait, and by the orphan rule no crate downstream
of this one can give it one. Neither can `Unwritten`. "History is never the
reason a build fails" is therefore a property of the types rather than a
convention.

There is deliberately no `Outcome` on a refusal. The requirement caps the
consequence of a failed write at "a debug-level note", the facade's severities
start at `Info`, and a consumer that attached one would be asserting a loudness
the spec forbids. It hands a value back and the composition root decides whether
anything is written down.

### The format

```text
xi-timings 1
64000000000 16
63000000000 -
```

A magic word and a format number, then one line per sample, oldest first: a
duration in nanoseconds and the job limit the run was given, with `-` for a
limit nobody recorded.

No dependency parses it, which is why the dependency table is still one crate.
`serde` was expected here and the reason it did not arrive is the requirement
rather than thrift: the contract is that a malformed file degrades to silence
and never to a wrong number, so what "malformed" means is load-bearing and has
to be this crate's answer rather than a third party's.

| rule                                   | what it catches                                                                                                                                                                          |
| -------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| the file must end in a newline         | a write cut off mid-line. `64000000000 16` truncated to `6400000000 1` **parses**: it is 6.4s at a job limit of 1, an order of magnitude out. The newline is the only thing that sees it |
| one bad line discards the whole file   | salvage is how a corrupt file becomes a wrong number, since the truncated line above is also a well-formed one                                                                           |
| a byte cap before the read             | "never blocks a build" has to survive a four-gigabyte file under this crate's own name, and reading it to discover it is malformed is the block the contract forbids                     |
| digits only, so one spelling per value | `u64::from_str` accepts a leading `+`, which the writer never writes. A format with two spellings is one whose round trip can pass while the bytes differ                                |
| the format number is part of the magic | a later format read by this reader is a wrong number, not an unknown one                                                                                                                 |

A file truncated exactly at a line boundary is the limit of this, and it cannot
be detected: what it costs is a shorter window, and every sample that survived
was still measured. Nothing calls `fsync`, for the same trade. Two runs
recording one key at once both read, both append and both rename, so one sample
is lost and none is invented.

### Where a key lands

```text
<home>/<system>/local/<pname>.timings
<home>/<system>/remote/<builder>/<pname>.timings
```

`local` and `remote` are two directories rather than one namespace, so a remote
builder literally called `local` cannot be filed where the local builds are. The
`.timings` suffix does the same job one level down: a write renames from
`<pname>.timings.<pid>`, and no history file ends in digits, so the two names
cannot collide however a package is spelled.

`Origin::Remote` carries an **unvalidated** `String`, because `xi-nixlog` reads
it verbatim out of a build start's machine field and a validator narrower than
the thing it validates turns a working machine into a silent one. A machine
field of `../../..` is therefore representable, and joining it would file this
key on top of another one: a _hit_ against a history belonging to a different
derivation, which is the one outcome worse than no history at all. So the
builder passes the same `is_one_filing_component` test `pname` and `system`
already pass, at the store rather than on the key: a builder that fails it has
no path, and a key with no path reads empty and writes `Unwritten::Unfilable`.
The refusal is not on `HistoryKey` because that would have made the key fallible
for a reason the key does not have.

## Scope

Tasks 7.1 through 7.5 of `xi-output-design-system`: the key, the location, the
sample shape, the concurrency gate, the two floors, the median basis and the
corruption tolerance. Section 7 is complete.

7.4 changed what a delta is measured against and nothing about the two decisions
taken over it. `Sample::compared_at` is still the concurrency gate and still
answers for one sample, because that is what 7.2's requirement is about and the
median of a single sample is itself; `History::compared_at` is the entry point a
store will use, and it is the one that cannot be stepped around, because a
history hands out no samples to ask individually.

7.5 is the one that reads and writes a file, and it is where `serde` was
deferred to by each of the four before it. It still did not arrive, for the
reason the format section gives: the decisions a deserialiser would own are the
requirement. The dependency table is one crate, and the test suite is thirteen
committed files under `tests/corrupt/`, one per kind of damage, plus a
well-formed one.

That well-formed file is the point of the suite rather than a detail of it.
Every other fixture asserts that the reader produced _nothing_, and a reader
that always produced nothing would pass all of them; the control is what fails
when it does. The same reasoning is why each guard above was checked by breaking
it on purpose and confirming a named test noticed.
