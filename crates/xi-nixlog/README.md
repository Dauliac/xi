# xi-nixlog

A typed model of `nix --log-format internal-json`.

## The one rule

> **Nothing live can be built on text.**

Every surface that streams needs facts the rendered output does not carry: which
derivation a log line belongs to, which phase it is in, how far along a transfer
is and _in what unit_. All of it is on the wire. This crate turns the wire into
values, and holds no renderer, no terminal, no colour and no width.

```text
nix --log-format internal-json
         |
         v
   +-------------+
   |  xi-nixlog  |   events, activities, progress, diagnostics
   +-------------+
         |  depends on
         v
   +-------------+
   |   xi-view   |   Origin, Unit, Outcome: the shared vocabulary
   +-------------+
         ^
         |  implement it
 xi-design-component   xi-design-semantic   xi-live
```

## The four traps, made unrepresentable

| trap                                                  | what makes it unspellable                                                                                                                                                                                       |
| ----------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `type=105` is a build start **and** a progress report | `ActivityKind` and `ResultKind` are two types, each with one constructor named for its action                                                                                                                   |
| a _unit-carrying_ proportion merged across ids        | `ProgressLedger` has no `total`; `Completion`'s fields are private, it has no constructor and no `Add`. The raw `u64`s stay public, so the arithmetic is possible and only the result that claims a unit is not |
| a total hung off "the activity whose kind this is"    | `ReportedExpectation` carries `reporter` and `about` separately; the ledger is keyed by reporter                                                                                                                |
| a build's machine as a boolean                        | `fields[1]` becomes `xi_view::Origin`, which carries the name                                                                                                                                                   |

And one about bytes rather than types: ANSI is removed by **interpreting** the
sequences. Deleting the escape bytes leaves nix's overdrawn progress line in the
buffer and produces `error:g "/home/...`, which the lab measured and
`bdd_ansi_interpretation.rs` reproduces on purpose.

## Dependencies

Three, each argued for in `tests/bdd_manifest_discipline.rs`, which fails the
build on a fourth:

- `serde`, `serde_json` - the stream is JSON.
- `xi-view` - `Origin` and `Unit` are already defined there with the
  justification this crate needs them for. A second copy would mean two
  vocabularies for one fact.

## The corpus

43 real captures in `tests/corpus/`, vendored into the crate so they survive a
fresh clone and `nix flake check`. `tests/golden/` holds one digest per capture;
a failure names the capture, the line and both values. Regenerate with:

```sh
XI_NIXLOG_BLESS=1 cargo test -p xi-nixlog --test bdd_corpus_golden
```

Read the diff before committing it. A golden updated without being read is a
test that has been switched off.
