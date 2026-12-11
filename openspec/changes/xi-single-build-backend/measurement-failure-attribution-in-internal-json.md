# Measurement: what `internal-json` actually says about a failed build

Task 2.6 and requirement `[BB-005]`, which is the gate: "if this cannot be made
to pass, phase 2 does not ship". So the first thing phase 2 does is find out
whether it can.

This measurement is of **Nix itself**, not of xi. It constrains what any
reporting implementation can possibly do.

## Method

Nix 2.34.7. Two probe flakes with no inputs, built from `~/.cache` so they sit
outside any git work tree, each leaf a bare `derivation` with `/bin/sh` as its
builder. Submitted through xi's own passthrough so the invocation is the one the
build path will make:

```
xi nix --unwrap build <leaf> <leaf> ... \
  --keep-going --no-link --log-format internal-json
```

| Probe | Leaves | Failing                                     | Stream    |
| ----- | ------ | ------------------------------------------- | --------- |
| A     | 3      | 1 (`cap-bravo`, exit 3)                     | 127 lines |
| B     | 4      | 2 (`multi-two` exit 7, `multi-four` exit 9) | captured  |

Both exited 1, and in both the non-failing leaves were still built, so
`--keep-going` does what the design assumed.

## What is structured

Every build is announced by an activity `start` of type **105**, and the
derivation is in `fields[0]`, not only in the rendered `text`:

```json
{
  "action": "start",
  "id": 9392200123154442,
  "level": 3,
  "parent": 0,
  "type": 105,
  "fields": ["/nix/store/1kgr...-cap-bravo.drv", "", 1, 1],
  "text": "building '/nix/store/1kgr...-cap-bravo.drv'"
}
```

So **the set of derivations being built, and an id for each, is available
structurally.** That half of `[BB-005]` is free.

Build log lines arrive as `result` type 101 carrying the activity `id`, so
per-derivation log capture is also structural.

## What is NOT structured, and this is the finding

**`stop` carries no status.** The failed derivation and the two that succeeded
produced byte-identical stop events:

```json
{"action":"stop","id":9392200123154442}   <- cap-bravo, FAILED
{"action":"stop","id":9392200123154443}   <- cap-alpha, succeeded
{"action":"stop","id":9392200123154444}   <- cap-charlie, succeeded
```

No `result` type carries a per-derivation outcome either. The types present
across both streams were 101 (build log line), 105 (progress) and 106 (set
expected). None says "this derivation finished, and here is whether it worked".

### The near miss, and why it is a trap

Type 105 is `resProgress`, whose fields are `[done, expected, running, failed]`.
That fourth number looks like the answer, it is fully decoded by
`crates/xi-nixlog` (`event.rs`, `Progress::failed`), and it is **non-zero in the
corpus**: `b01-exit-one` carries `[0, 0, 0, 1]`.

Measured on these two `--keep-going` streams, it is **zero in both**, including
the one where two derivations failed. The aggregate's progress never settles at
all: its last report in probe A is `[0, 3, 1, 0]`, still claiming one running
and none done, because the process leaves by the error path without a final
update.

So the counter works when nix fails the whole invocation and stops, and does not
work in exactly the mode this change is built around. An implementation that
preferred it over the diagnostics, on the reasonable grounds that a number beats
a substring match, would report **zero failures on a run that failed twice**.
`the_progress_counter_reports_no_failures_even_though_two_failed` in
`crates/xi-nixlog/tests/bdd_keep_going_attribution.rs` pins it so the
improvement cannot be made by accident.

The **only** statement of failure is a `msg` at `level: 0`, whose payload is
rendered human text with ANSI escapes embedded:

```
error: builder for '<ESC>[35;1m/nix/store/1kgr...-cap-bravo.drv<ESC>[0m' failed
with exit code 3;
       last 2 log lines:
       > sh: sleep: not found
       > bravo is going to fail
```

Success is reported by **absence**. Nothing marks `cap-alpha` as having
succeeded; it merely never appears in an error.

## An asymmetry worth knowing before implementing

With **two** failures, Nix emits three level-0 messages: one per failed builder,
plus a summary naming every failure at once.

```
error: build of '/nix/store/...-multi-two.drv^out',
                '/nix/store/...-multi-four.drv^out' failed
```

With **one** failure, that summary line is absent: probe A produced exactly one
level-0 message. An implementation that counts failures from the summary line
reports zero when exactly one thing failed, and an implementation that counts
per-builder messages must not double-count when the summary is present.

## Consequence for `[BB-005]`, and it is a conflict

`[BB-005]` says outcomes "MUST be read from Nix's structured event stream and
attributed to individual derivations. They MUST NOT be recovered by parsing
rendered human output."

As measured, those two sentences cannot both be satisfied, because Nix does not
emit a structured outcome. The achievable shape is a hybrid:

| Fact                                        | Source                                                        |
| ------------------------------------------- | ------------------------------------------------------------- |
| which derivations were built, and their ids | `start` type 105, `fields[0]` - structural                    |
| per-derivation log lines                    | `result` type 101, by id - structural                         |
| which derivation FAILED                     | `msg` level 0 - a structured envelope with a rendered payload |
| which derivations SUCCEEDED                 | inferred: built, and not named in any failure                 |

The requirement's intent is still met and is worth separating from its letter.
The thing it forbids is scraping a rendered progress view, recovering structure
that was thrown away by a renderer. What is actually needed here is narrower:
the enumeration is structural, and one field is extracted from one message whose
format is Nix's own diagnostic, not a terminal rendering. The spec should say
that, because the current wording would be read as forbidding the only
implementation Nix permits.

The three `[BB-005]` scenarios all remain achievable:

- one failure among many is named: yes, from its level-0 message;
- several failures each named: yes, two messages plus a summary;
- attribution proven with no store: yes, both streams are committed as fixtures,
  and replaying them needs no Nix.

## What this does not measure

Lix. Every number here is Nix 2.34.7. `design.md`'s mirror measurements were
taken on Lix 2.95.2, and the two implementations have already disagreed once in
this change, over whether a url-less input makes nix write a lock file. Whether
Lix emits a structured outcome where Nix does not is unknown and worth a probe
before the reporting code hard-codes the message-parsing path as the only one.
