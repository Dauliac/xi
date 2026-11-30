# What is wrong with Nix error output, measured

Evidence base: 45 captures, each in six renderings, by `harness/run.sh`. Nix
2.34.8, sandbox on, `log-lines = 25`. Three groups, and every statistic below is
over the first one:

- **39 failing cases** in `flake/cases/`. The failure corpus.
- **1 control case** (`c01-success`), so a clean run can be told from a noisy
  one.
- **4 cache cases** (`s01`-`s04`), which also succeed. These are not flake
  expressions: substitution is a property of a store, not of an expression, so
  they live in the harness rather than in `flake/cases/`. See F10. Every number
  below comes from `logs/_summary.json`; regenerate with
  `python3 harness/analyze.py`.

This is a study of the _presentation_ layer. Nix almost always knows the right
answer. The complaint is about what it does with it.

## Headline numbers

| measurement                                                         | value                                                                                           |
| ------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------- |
| failing cases that name a file you can open and edit                | **0 / 39** (but see F1: this is an artifact of the lab's `path:` flakerefs, not a general fact) |
| median lines of output before the line that says what is wrong      | **8**                                                                                           |
| worst case (module layer)                                           | **25**                                                                                          |
| cases where the cause is the last thing on screen                   | 15 / 39                                                                                         |
| `--show-trace` output amplification                                 | median **1.8x**, max **9.7x**                                                                   |
| cases offering any remedy                                           | 20 / 39                                                                                         |
| cases where `internal-json` exposes file/line as data               | 8 / 39                                                                                          |
| cases where `internal-json`'s `raw_msg` still contains ANSI escapes | 23 / 39                                                                                         |
| xi's output volume vs stock nix, summed over failing cases          | **5.8x** (3452 vs 597 lines)                                                                    |

Noise before the cause, by layer:

| layer  | n  | mean | max |
| ------ | -- | ---- | --- |
| build  | 11 | 2.9  | 3   |
| flake  | 4  | 4.5  | 8   |
| eval   | 12 | 7.4  | 17  |
| cli    | 2  | 12.0 | 24  |
| policy | 4  | 17.0 | 17  |
| module | 6  | 17.5 | 25  |

## F1 - No error names a file you can open

Zero of 39 failures print a path the operator can open in an editor. Flake
evaluation copies the source into the store first, so every location nix reports
looks like this:

```
error: undefined variable 'recipient'
at /nix/store/avsx1rmnsw6y72f9qggjpjgnhc2jmgi7-source/cases/eval/e02-undefined-variable.nix:8:16
```

That path is read-only, and its hash changes on the next edit, so it is stale
the moment you fix anything. The editor integration everyone has for
`file:line:col` does not fire.

**This is not nix's renderer being bad.** The exact same expression, evaluated
as a plain file instead of through a flake, reports the real path:

```
$ nix eval --impure --expr 'import ./flake/cases/eval/e02-undefined-variable.nix {}'
error: undefined variable 'recipient'
at /home/…/lab/nix-error-dx/flake/cases/eval/e02-undefined-variable.nix:8:16
```

### Correction: the 0 of 39 is an artifact of this lab's flakerefs

The first version of this finding claimed the store indirection was universal
and "mechanically reversible" for any flake. **Both halves were wrong**, and the
error was mine: the harness drives every case with a `path:` flakeref, and
`path:` is the one local form that always copies to the store.

Re-measured directly against nix 2.34.8 on a scratch git repo, the path nix
reports depends entirely on the flakeref:

| Flakeref                                    | Path nix reports                                       | Openable               |
| ------------------------------------------- | ------------------------------------------------------ | ---------------------- |
| `git+file:///repo` or `.` (no explicit rev) | `/repo/settings.nix:1:10`                              | **yes, already**       |
| `path:/repo`                                | `/nix/store/<hash>-source/settings.nix:1:10`           | no                     |
| `git+file:///repo?rev=<sha>`                | `«git+file:///repo?ref=…&rev=<sha>»/settings.nix:1:10` | no                     |
| `github:o/r`, tarball                       | `«https://…»/lib/modules.nix:401:9`                    | no, not on disk at all |

So for the ordinary case an operator hits most often, running `nix build .`
inside a git repo, **nix already prints a real working-tree path**. The lab
never exercised that case.

What survives, narrowed and still worth fixing:

- `path:` flakerefs resolve to a store copy. xi can map `<hash>-source/<rel>`
  back to the source directory exactly, because `path:` copies the directory
  verbatim.
- A pinned-rev flakeref resolves to a local repository **at a different
  commit**. Rewriting it to the working tree would point at a line number that
  may have moved, so the honest action is `git show <rev>:<rel>`, not a silent
  rewrite.
- A fetched input has no local path at all. The best available rendering is
  `nixpkgs/lib/modules.nix:401` plus, when the flakeref carries a rev, a web
  permalink.

In other words `Location` needs a **resolution state**, not a string rewrite.
The design system's four-state ladder replaces the claim made here.

The module and policy layers are worse still: they report locations inside the
_nixpkgs input_, rendered as a 200-character URL with the narHash
percent-encoded into it:

```
at «https://releases.nixos.org/nixos/unstable/nixos-26.11pre1027867.d407951447dc/nixexprs.tar.xz?lastModified=1783224372&narHash=sha256-FGQ8TfSm9WviNE%2FfQAWsKs%2By4GkX8fU4EScewpw54Y8%3D&rev=d407951447dcd00442e97087bf374aad70c04cea»/lib/modules.nix:401:9
```

The useful part of that is `nixpkgs/lib/modules.nix:401`.

## F2 - The cause is printed last, the irrelevant context first

Nix prints the evaluation context innermost-frame-first and the actual error
last. The median failure buries the cause under 8 lines; `m03` buries it
under 25. `p01-unfree` is the clearest example: 17 lines of `assert
condition;`
from `lib/customisation.nix` and `check-meta.nix`, which the operator did not
write and cannot change, before:

```
error: Refusing to evaluate package 'p01-unfree' … because it has an unfree license
a) To temporarily allow unfree packages …
```

Only 15 of 39 cases leave the cause as the last line, which is the one position
that survives a scrolling terminal. The rest end on a log window, a remedy
block, or a truncation notice.

The ordering is defensible for a _stack trace_. It is wrong for a _headline_.
Both exist in the same stream with nothing distinguishing them.

## F3 - `--show-trace` is a volume knob, not a detail knob

Median 1.8x more output, up to 9.7x (`e12`), and `m03-module-recursion` goes
from 31 lines to **204**. The added frames are almost entirely inside
`nixpkgs/lib/modules.nix` and nix's own builtins. In no case in this corpus did
`--show-trace` reveal a new fact about the user's own code that the default
output had withheld.

Meanwhile the default output _advertises_ it:

```
(stack trace truncated; use '--show-trace' to show the full, detailed trace)
```

So the operator is invited to pay a 2x-10x readability cost for, usually,
nothing. What they actually want is the opposite filter: show me only the frames
in code I wrote.

## F4 - Every build failure is announced as a `.drv` failure

All 11 build cases produce a headline of the same shape:

```
error: builder for '/nix/store/csk2…-b08-check-phase-0.1.0.drv' failed with exit code 1;
       last 19 log lines:
```

The derivation path is the least useful fact available. `b08` is a _test_
failure; nothing in the headline says so, even though the log two lines below
contains `Running phase: checkPhase` and `test result: FAILED`. `b04` ("builder
failed to produce output path") and `b09` ("timed out") are the only two build
cases whose headline describes the actual situation.

Phase information is not merely inferable from the log text - it arrives as a
**dedicated structured event** (see F6). Nix has it and discards it.

## F5 - Log truncation is positional, not semantic

`b07-long-log` emits 2000 progress lines with the real error at line 1961:

```
src/link.c:118:7: error: undefined reference to 'xi_session_open'
```

The retained window is the last 25 lines. Result: the window contains 24 lines
of `[1977/2000] CC src/module_1977.o` plus
`collect2: error: ld
returned 1 exit status`, and **the actual error is not in
it**. The operator is told to run `nix log <drv>` and go find it in 2000 lines
by hand.

A last-N window is a reasonable default only if errors cluster at the end. In
real build systems that run tasks in parallel or keep going after a failure,
they do not.

## F6 - `internal-json` is well structured for progress and poorly for errors

This matters most, because it is the only machine-readable surface and therefore
the one any better UI must be built on.

What it does well, verified against `logs/b08-check-phase/internal.jsonl`:

```jsonc
{"action":"start", "type":105, "id":14986601184624644,
 "fields":["/nix/store/csk2…-b08-check-phase-0.1.0.drv","",1,1]}   // a build starts
{"action":"result","type":104, "id":14986601184624644,
 "fields":["checkPhase"]}                                           // phase change
{"action":"result","type":101, "id":14986601184624644,
 "fields":["test config::rejects_bad_port .......... FAILED"]}      // one log line
```

Every build log line is a discrete event carrying the activity id of the
derivation that produced it, and phase transitions arrive as their own event
type. **A consumer can attribute any log line to a derivation and a phase.**
That is strictly more than the human renderer gives you, and it is everything F4
and F5 need.

Three further facts, counted across the whole corpus rather than one case:

- **`type` is numbered in two independent spaces.** `type=105` is a build start
  on `action:"start"` and a progress result on `action:"result"`. Across the
  corpus it occurs 10 times as the former and 106 as the latter. A parser keyed
  on `type` alone merges unrelated events and will look correct on small inputs.
- **`fields[1]` of a build start is the machine**, empty for a local build. So
  local versus remote is read, not inferred. All 10 build starts here report it
  empty, because the lab builds locally.
- **The substitution channel is present in every run and zero in the failure
  corpus.** All 39 failure cases emit `resSetExpected` for activity kinds 100
  (copy path) and 101 (file transfer), 53 of each, with `expected` always 0,
  because those cases build locally and pull from no cache. The `cache` layer
  (`s01`-`s04`) exists to populate it; see F10.

What it does badly:

- Errors are mostly _not_ structured. Only 8 of 39 cases populate
  `file`/`line`/`column`; the rest leave them null, including every build
  failure.
- The `msg` field is not a message, it is the **fully rendered terminal
  block** - trace frames, source snippets, caret markers and ANSI escapes, all
  as one string with embedded newlines. Trace frames exist _only_ in there.
  There is no structured frame list.
- `raw_msg` is the right idea (just the message, no trace) but is not actually
  raw: 23 of 39 cases have ANSI escape codes inside it, e.g.
  `undefined variable '[35;1mrecipient[0m'`. A consumer must strip terminal
  styling out of a JSON field.
- `file` duplicates line and column as a suffix (`"…e02.nix:8:16"`) while also
  providing `line` and `column` separately.

So: build the progress and attribution model on `internal-json`, but expect to
parse the error text, and expect to strip ANSI from fields that promise not to
contain it.

## F7 - The same defect has three different severities

`f02-not-a-derivation` puts a string where `packages.<system>.<name>` should
hold a derivation. Three subcommands disagree about how bad that is:

| command                            | reaction                                                                                          | exit  |
| ---------------------------------- | ------------------------------------------------------------------------------------------------- | ----- |
| `nix build .#f02-not-a-derivation` | `error: string '…' has 0 entries in its context. It should only have exactly one`                 | 1     |
| `nix flake show`                   | `warning: packages.x86_64-linux.f02-not-a-derivation.name is not a derivation`, listing continues | **0** |
| `nix flake check`                  | hard error                                                                                        | 1     |

The `nix build` phrasing is also the worst message in the corpus: it is written
in terms of string-context internals and never says "this is not a derivation",
which is the actual problem and is exactly what `flake show` manages to say.

## F8 - nixpkgs' refusals are the quality ceiling

The best errors in the corpus are not nix's, they are nixpkgs':

```
error: Refusing to evaluate package 'p01-unfree' in …/cases/policy/p01-unfree.nix:10
       because it has an unfree license ('unfree')
       a) To temporarily allow unfree packages, you can use an environment variable
          for a single invocation of the nix tools.
            $ export NIXPKGS_ALLOW_UNFREE=1
          Note: When using `nix shell`, `nix build`, … with a flake,
                then pass `--impure` …
       b) For `nixos-rebuild` you can set
         { nixpkgs.config.allowUnfree = true; }
       …
```

Cause, the offending attribute by name, the source location, and three remedies
with runnable commands. `m01`'s `Did you mean 'services.demo.enable'?` is the
other good one.

That is the target. Note what both have in common: they are written by someone
who knew the specific failure mode. Generic machinery cannot invent them, which
is why a remedy catalogue keyed by error kind is a real piece of work, not a
formatting pass.

The 20/39 "offers a remedy" figure is flattering: strip out "For full logs, run:
nix log …" and "use '--show-trace'" - both of which just defer the work - and
genuinely actionable remedies are essentially only these nixpkgs ones.

## F9 - xi today makes all of this measurably worse

Captured through xi's own `nix` shim, same commands, same cases:

| measurement                       | stock nix | xi              |
| --------------------------------- | --------- | --------------- |
| total lines over 39 failing cases | 597       | **3452** (5.8x) |
| `b07-long-log`                    | 29        | **2094** (72x)  |
| `b04-no-output`                   | 1         | 38              |
| `f01-no-such-output`              | 1         | 30              |

Three distinct defects, all visible in `logs/b08-check-phase/xi.txt`:

1. **The error is printed three times** - once streamed, once in nix's own
   `last N log lines` block, once more inside nom's `┏━ 1 Errors:` box. The full
   19-line test output appears in all three.
2. **nix-output-monitor crashes on UTF-8 and prints the crash**, 10 of 39 cases,
   up to 16 consecutive lines of:
   ```
   nix-output-monitor error: DerivationReadError /nix/store/…-xgcc-15.2.0.drv:
   hGetContents: invalid argument (cannot decode byte sequence starting from 226)
   ```
   Byte 226 is `0xE2`, the lead byte of `…`, `┃`, `⏱` - nom is reading
   derivation files with a non-UTF-8 locale. These lines are pure noise to the
   operator and appear _before_ anything real.
3. **xi leaks its own source location to the user**, 19 of 39 cases:
   ```
   Error:
      0: Command exited with status ExitStatus(Exited(1))
   Location:
      crates/xi-flake/src/lib.rs:1256
   ```
   A path into xi's Rust source is never actionable for someone whose Nix code
   is broken. It belongs behind `--debug`.

The root cause of (1) and (2) is architectural: xi runs
`--log-format internal-json --verbose` and pipes it straight into `nom` without
parsing it (`crates/xi-core/src/command.rs:1267`,
`crates/xi-develop/src/enter.rs:295`, `crates/xi-flake/src/lib.rs:1248`,
`crates/xi-remote/src/remote.rs:1741`). No crate in the workspace deserialises
nix's internal-json. xi therefore has no model of the failure and cannot do
anything but forward bytes - and it forwards two renderings of them at once.

## F10 - A cache gives you three denominators in three units at once

The failure corpus never substitutes, so the `cache` layer was added to cover
the channel a cache-progress display would be built on. Four cases, all
succeeding, all verified by `harness/subcheck.py` (4 cases, 0 not a real
substitution):

| case                    | substituter | copy-path | file-transfer | expectation     |
| ----------------------- | ----------- | --------- | ------------- | --------------- |
| `s01-substitute-local`  | `file://`   | 1         | **0**         | 288 bytes       |
| `s02-substitute-remote` | `https://`  | 1         | 1             | 1 189 320 bytes |
| `s03-substitute-many`   | `file://`   | **13**    | **0**         | **4 400 bytes** |
| `s04-substitute-build`  | `file://`   | 1         | **0**         | 288 + **168** b |

`s03` was added by task 13.1 to close the threat to validity this finding
originally ended on. Its payload is a closure of 13 tiny paths, 663 bytes:
twelve distinct leaves plus a root referencing each by writing its store path
into a file, so the leaves sit in the runtime closure that `nix copy` walks.

Four findings, each of which changes what a renderer must do.

**A local cache and a remote cache do not emit the same events.** `file://`
substitution produces copy-path (kind 100) and **no file-transfer activity at
all**. A progress display tested only against a local cache would never render
its transfer lane, and would look correct the whole time.

**One substitution reports three progress streams on three activity ids, in
three different units, simultaneously.** From `s02`:

| activity id | kind | unit                             | reaches   |
| ----------- | ---- | -------------------------------- | --------- |
| `…9351`     | 101  | bytes, compressed on the wire    | 1 189 356 |
| `…9350`     | 100  | bytes, uncompressed in the store | 1 189 320 |
| `…9349`     | 103  | paths                            | 1         |

Merging them is how a progress bar ends up with a ratio that belongs to no
transfer. Keyed per id, `done` never exceeds `expected`; merged across ids, it
appears to, because the compressed total is larger than the uncompressed one. My
own first pass made exactly this mistake and reported a spurious overflow.

**`resSetExpected` names a kind in its payload but arrives on the aggregate's
id.** In both `nix copy` cases the expectation for kind 100 arrives on the
kind-103 activity, not on the kind-100 one. Attaching the total to "the activity
whose kind this is" attaches it to the wrong row. _Which_ aggregate it is,
however, is not fixed; see `s04` below.

**The expectation for kind 100 is bytes, not a path count.** 288 bytes for a
288-byte payload, 1 189 320 for a 1.1 MiB one. So a byte-denominated cache bar
has a real measured total, which is what distinguishes it from a build bar,
which has none.

### What `s03` added, and what it settled

**The aggregate's byte expectation is a SUM.** The finding one path could not
produce. In `s01` the aggregate expectation and the only path's own total are
both 288, so the capture is consistent with either reading. In `s03` they
separate: 12 leaves x 288 = 3 456, plus the root's 944, is exactly the 4 400
that arrives once on the aggregate, while each of the 13 paths carries its own
expectation on its own id. Attaching the aggregate figure to a path is wrong,
and the one-path corpus could not show it.

**The kind-103 aggregate counts paths, visibly.** `done 0..13 of 13` in `s03`,
against `0..1 of 1` in both `s01` and `s02`. At one path a path counter is
indistinguishable from a flag that flips once.

**Every path is its own activity id.** 39 progress results across 14 ids: the
aggregate plus one per path. There is no single copy-path activity to anchor a
bar to, which is why the per-id rule above is forced rather than advisable.

**Ordering is constrained, not arbitrary, and not sorted.** The 13 copy-path
activities start as
`leaf-5 leaf-8 leaf-4 leaf-10 leaf-1 leaf-6 leaf-2 leaf-3
leaf-12 leaf-9 leaf-7 leaf-11 many-paths`.
The twelve leaves arrive in an order that is neither alphabetical nor numeric,
so no stable sort may be assumed; the root arrives last, after every leaf it
references, because nix copies dependencies before dependents. Siblings are
unordered, dependents are not.

**The local flavour still emits no transfer activity at 13 paths**, so the first
finding above holds at scale rather than only for one path.

**Threat to validity, reduced but not closed**: contention and ordering among
many are now observed. A _stalled_ transfer among many is not. Every path in
`s03` completes, and provoking a stall needs a substituter that can be
interrupted mid-stream rather than a local directory; `s02` is the only remote
case and it substitutes one path. A renderer built on this corpus has not seen a
stall.

### What `s04` added, and what it settled

`s01`-`s03` are all `nix copy`. Copy walks a path list; it does not realise a
goal, so it never opens `actSubstitute` (kind 108) - and 108 is the only fetch
kind `xi_nixlog::graph_view::is_shown` draws a row for. The cache layer
therefore populated the progress channel and drew nothing, untested in both
directions: nothing proved the substitute row was reachable, and nothing would
have noticed if it had stopped being. `s04` is a `nix build` whose output is
missing from the target store and present in the cache, which is what a
warm-store build is.

**`nix copy` never opens `actSubstitute`; a build does.** `harness/subcheck.py`
now counts the activity rather than assuming it: 0, 0, 0, 1 across `s01`-`s04`.

**Under a build, copy-path is a CHILD of the substitute activity.** In `s01` the
copy-path is parented to the root. Same fetch, same two kinds, a different tree,
decided by which command asked for it - so a renderer that indents by parent
depth cannot be calibrated on `nix copy` alone.

**The expectation arrives on `actRealise`, not on `actCopyPaths`.** Both of
`s04`'s expectations report on the kind-102 activity. The finding above holds -
it is an aggregate, never the activity of the kind named - but _which_ aggregate
is not fixed, so keying on kind 103 would drop the total on every build.

**A `file://` substitution reports a file-transfer total with no file-transfer
activity.** `s04` carries `expected` = 168 bytes for kind 101 and zero kind-101
activities. A transfer lane sized from the expectation alone draws a denominator
for a row that never arrives.

**The builds aggregate reaches `done 0 of 1`.** Nix opens `actBuilds`, expects
one derivation and completes none, because the output was fetched instead. A
build bar fed from kind 104 sits at 0/1 for the whole of a warm build and then
vanishes. That is the answer to what a warm-store build draws, and it had no
capture behind it before this one.

**Threat to validity**: `s04` substitutes the output of a derivation whose
`.drv` is absent from the target store, so nix prints "don't know how to build
these paths" before fetching. That is the honest consequence of
`--eval-store auto`, which is what keeps the capture from having to receive
nixpkgs. A build that holds its own derivation and substitutes only _some_ of
its inputs would emit `actSubstitute` beside `actBuild`, and no capture shows
that pairing.

## Proposal

### A failure model

Parse `internal-json` into a value, and render from the value. Sketch:

```rust
struct NixFailure {
    layer:    Layer,              // Eval | Flake | Build | Module | Policy | Cli
    kind:     Kind,               // UndefinedVariable | MissingAttribute | …
    summary:  String,             // one line, no ANSI, no trace
    location: Option<SourceLoc>,  // store paths already rewritten (F1)
    snippet:  Option<Snippet>,
    frames:   Vec<Frame>,         // each tagged Origin::{UserCode,Nixpkgs,NixInternal}
    build:    Option<BuildCtx>,   // drv, pname, phase, log window, log path
    remedies: Vec<Remedy>,        // text + optional runnable command
    raw:      String,             // verbatim nix output, always kept
}
```

`raw` is not optional. Anything that reformats errors must be able to show
exactly what nix said, or it becomes impossible to debug the formatter and
impossible to search the message on the internet.

### Rendering rules, each tied to a finding

1. **Rewrite store paths to repo paths** (F1). `/nix/store/<hash>-source/x.nix`
   becomes `x.nix` relative to the flake root, emitted as `path:line:col`. Map
   nixpkgs-input URLs to `nixpkgs/lib/modules.nix:401`. Highest value, lowest
   cost, no upstream dependency.
2. **Cause first** (F2). Summary line, then location, then snippet, then
   remedies. Context frames come after, or not at all.
3. **Fold frames by origin** (F3). Expand `Origin::UserCode`; collapse the rest
   to `… 37 frames in nixpkgs/lib/modules.nix (--trace to expand)`. This inverts
   `--show-trace`: the default becomes _more_ useful than the verbose flag
   instead of less.
4. **Headline the phase, not the drv** (F4).
   `checkPhase failed:
   b08-check-phase` instead of
   `builder for '/nix/store/csk2….drv' failed`. The phase is already a
   structured event (`result type=104`).
5. **Choose the log window semantically** (F5). Scan the _whole_ captured log
   for error-shaped lines, show those with surrounding context, and state how
   many lines were omitted. Fall back to last-N when nothing matches. xi already
   receives every log line as a discrete event (`result type=101`), so it does
   not need `nix log` to do this.
6. **Print the error exactly once** (F9.1), and never render both a streamed and
   a summarised copy of the same bytes.
7. **xi's own errors are not the user's errors** (F9.3). Internal Rust locations
   and `ExitStatus` debug formatting go behind `--debug`.
8. **A remedy catalogue keyed by `Kind`** (F8). This is where the real product
   value is, and where xi can beat nix rather than merely tidy it:
   `b02-command-not-found` should say _add this to `nativeBuildInputs`_;
   `b06-network-in-sandbox` should say _this derivation is not fixed-output, so
   it has no network_; `f04` should say _this file exists in your tree but is
   not tracked by git_. Nix cannot say these because it lacks the context. xi
   has it.

### Sequencing

The parser is the gate: everything except rule 1 depends on having a
`NixFailure` value. Rule 1 is a pure string rewrite over nix's existing output
and can ship on its own, immediately, as a filter on the bytes xi already
forwards.

Independently and cheaply: fix nom's UTF-8 locale crash or stop shipping its
output when it fails (F9.2), and stop printing xi's Rust source location (F9.3).
Both are bugs, not design work.

## Threats to validity

- One machine, one nix version (2.34.8), one nixpkgs pin. Error texts change
  between nix releases; `logs/_env.json` records the provenance.
- The lab is driven with `path:` flakerefs. A `git+file:` flakeref would produce
  the same store-path indirection (F1 holds), but a dirty git tree adds
  `warning: Git tree is dirty` noise the corpus does not capture.
- The build cases are small and synthetic. Real builds have deeper dependency
  graphs, so F5 (truncation) and F9 (volume) are if anything understated -
  `b07`'s 72x blow-up came from a single derivation.
- `noise_before_cause` is measured on the non-pty (`pipe.txt`) rendering, which
  is what CI sees. The pty rendering differs slightly because nix erases its
  progress bar before printing the error.
- "Offers a remedy" is keyword-matched (`analyze.py:REMEDY`) and deliberately
  generous; F8 explains why the real figure is much lower.

## Appendix - per-case measurements

`pipe` / `trace` are line counts. `amp` is trace÷pipe. `noise` is lines before
the line stating the cause. `where` is what kind of location the cause is
attached to. `openable` is whether any path in the output can be opened in an
editor. `json-loc` is whether `internal-json` exposed file/line as structured
fields.

| id                           | layer   | pipe | trace | amp  | noise | where                   | openable | remedy | json-loc |
| ---------------------------- | ------- | ---- | ----- | ---- | ----- | ----------------------- | -------- | ------ | -------- |
| `b01-exit-one`               | build   | 11   | 11    | 1.0x | 3     | drv-path                | NO       | yes    | no       |
| `b02-command-not-found`      | build   | 9    | 9     | 1.0x | 3     | drv-path                | NO       | yes    | no       |
| `b03-compile-error`          | build   | 18   | 18    | 1.0x | 3     | drv-path                | NO       | yes    | no       |
| `b04-no-output`              | build   | 4    | 4     | 1.0x | 3     | drv-path                | NO       | no     | no       |
| `b05-hash-mismatch`          | build   | 9    | 9     | 1.0x | 3     | drv-path                | NO       | no     | no       |
| `b06-network-in-sandbox`     | build   | 9    | 9     | 1.0x | 3     | drv-path                | NO       | yes    | no       |
| `b07-long-log`               | build   | 32   | 32    | 1.0x | 3     | drv-path                | NO       | yes    | no       |
| `b08-check-phase`            | build   | 26   | 26    | 1.0x | 3     | drv-path                | NO       | yes    | no       |
| `b09-timeout`                | build   | 4    | 4     | 1.0x | 3     | drv-path                | NO       | no     | no       |
| `b10-collision`              | build   | 13   | 13    | 1.0x | 3     | drv-path                | NO       | yes    | no       |
| `b11-wrong-system`           | build   | 3    | 3     | 1.0x | 2     | drv-path                | NO       | no     | no       |
| `c01-success`                | control | 0    | 0     | -    | 0     | none                    | NO       | no     | no       |
| `e01-syntax-error`           | eval    | 14   | 28    | 2.0x | 8     | store-copy-of-your-code | NO       | no     | yes      |
| `e02-undefined-variable`     | eval    | 14   | 28    | 2.0x | 8     | store-copy-of-your-code | NO       | no     | yes      |
| `e03-type-error`             | eval    | 9    | 37    | 4.1x | 8     | none                    | NO       | no     | no       |
| `e04-missing-attribute`      | eval    | 15   | 43    | 2.9x | 8     | store-copy-of-your-code | NO       | yes    | yes      |
| `e05-infinite-recursion`     | eval    | 23   | 56    | 2.4x | 17    | store-copy-of-your-code | NO       | yes    | yes      |
| `e06-assert-failed`          | eval    | 6    | 35    | 5.8x | 0     | store-copy-of-your-code | NO       | no     | yes      |
| `e07-throw`                  | eval    | 9    | 51    | 5.7x | 8     | none                    | NO       | no     | no       |
| `e08-abort`                  | eval    | 9    | 37    | 4.1x | 8     | none                    | NO       | no     | no       |
| `e09-deep-trace`             | eval    | 9    | 60    | 6.7x | 8     | none                    | NO       | no     | no       |
| `e10-arity-mismatch`         | eval    | 15   | 43    | 2.9x | 8     | store-copy-of-your-code | NO       | yes    | yes      |
| `e11-coerce-error`           | eval    | 9    | 37    | 4.1x | 8     | none                    | NO       | no     | no       |
| `e12-stack-overflow`         | eval    | 6    | 58    | 9.7x | 0     | store-copy-of-your-code | NO       | no     | yes      |
| `f01-no-such-output`         | flake   | 1    | 1     | 1.0x | 0     | none                    | NO       | no     | no       |
| `f02-not-a-derivation`       | flake   | 4    | 4     | 1.0x | 3     | none                    | NO       | no     | no       |
| `f03-bad-input`              | flake   | 8    | 8     | 1.0x | 7     | none                    | NO       | no     | no       |
| `f04-missing-source-file`    | flake   | 9    | 9     | 1.0x | 8     | store-copy-of-your-code | NO       | no     | no       |
| `m01-undefined-option`       | module  | 21   | 54    | 2.6x | 17    | none                    | NO       | yes    | no       |
| `m02-conflict`               | module  | 23   | 112   | 4.9x | 19    | none                    | NO       | yes    | no       |
| `m03-module-recursion`       | module  | 31   | 204   | 6.6x | 25    | nixpkgs-internal        | NO       | yes    | yes      |
| `m04-option-type-mismatch`   | module  | 21   | 82    | 3.9x | 19    | none                    | NO       | yes    | no       |
| `m05-assertion`              | module  | 10   | 38    | 3.8x | 8     | none                    | NO       | no     | no       |
| `m06-nixos-undefined-option` | module  | 21   | 54    | 2.6x | 17    | none                    | NO       | yes    | no       |
| `p01-unfree`                 | policy  | 39   | 65    | 1.7x | 17    | store-copy-of-your-code | NO       | yes    | no       |
| `p02-broken`                 | policy  | 31   | 57    | 1.8x | 17    | store-copy-of-your-code | NO       | yes    | no       |
| `p03-insecure`               | policy  | 53   | 79    | 1.5x | 17    | store-copy-of-your-code | NO       | yes    | no       |
| `p04-unsupported-platform`   | policy  | 39   | 65    | 1.7x | 17    | store-copy-of-your-code | NO       | yes    | no       |
| `x01-flake-show`             | cli     | 44   | 44    | 1.0x | 0     | none                    | NO       | no     | no       |
| `x02-flake-check`            | cli     | 46   | 86    | 1.9x | 24    | store-copy-of-your-code | NO       | yes    | no       |
| `x03-bad-installable`        | cli     | 1    | 1     | 1.0x | 0     | nixpkgs-internal        | NO       | no     | no       |
