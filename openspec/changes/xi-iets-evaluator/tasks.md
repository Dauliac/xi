# Tasks

Section 1 is a prerequisite for every other section: without a working harness
and a floor measured on the same host, no later number is interpretable.
**Sections 2, 3 and 4 are independent of each other** and can run in parallel.
Section 5 depends on 2, 3 and 4. **Section 6 runs only if section 5 concludes
go** and is expected to be skipped.

Read `design.md`'s "Gates the implementation must not trip" before starting any
task, and "How to reproduce the measurement" before recording any number. Each
checkbox is a one-line imperative title; the detail is in the sub-bullets, so a
bead's title reads on its own.

## 1. Harness and floor

- [ ] 1.1 Get an iets binary and record its version
  - `nix build github:numtide/iets`, then note the revision and the version
    string. It is not packaged in this flake and must not be added to it.
- [ ] 1.2 Symlink it under the basename `nix`
  - `argv[0]` selects classic mode. `spike-iets/ab.sh` already does this; the
    task is to confirm the symlink is what `XI_NIX_BIN` receives.
- [ ] 1.3 Record the non-evaluation floor on the measuring host
  - `xi --version` for xi's own cost, `xi nix eval --expr 1 --impure` for
    process start plus daemon connect, under both clients.
  - Measured on the author's host: 7 ms and 52 ms respectively, debug build.
- [ ] 1.4 Confirm the store mode the host is in
  - `auto` resolves to a local store when the Nix database is writable,
    otherwise the daemon. The floor differs between them and the comparison is
    only valid within one mode.
- [ ] 1.5 Extend the harness to emit conditions alongside each number
  - Eval cache on or off, warm or cold, flake measured, client, store mode.
  - A row without all five is rejected by the spec's measurement requirement.

## 2. Correctness probes

- [ ] 2.1 Probe `--impure`
  - xi emits it from `crates/xi-core/src/args.rs:598` and
    `crates/xi-flake/src/args.rs:105`. iets is pure by default.
  - Record whether it is accepted, rejected, or silently ignored. Silently
    ignored is the dangerous answer.
- [ ] 2.2 Probe a flake that uses import-from-derivation
  - `xi ci` already carries a `--no-ifd` switch, so the tool knows IFD hurts.
    Determine the failure mode under iets, not just that it fails.
- [ ] 2.3 Probe a remote flake root
  - `github:owner/repo#attr` and a registry-resolved `nixpkgs#hello`.
  - Confirm whether classic-mode delegation to real nix covers it transparently
    or whether the command fails.
- [ ] 2.4 Compare store paths across the two clients
  - Realise the same installable through each, compare the printed paths.
  - A divergence is a hard stop under the spec, independent of the speedup.
- [ ] 2.5 Confirm redaction holds under the alternative client
  - A cache URL carrying credentials must be redacted identically in output and
    logs. Gate 4 in `design.md`.
- [ ] 2.6 Record which commands fall back and whether the fallback is visible
  - `update`, `repl`, the three `<scope> repl` verbs, and anything from 2.3.
  - Gate 3: a client the operator cannot attribute fails the spec.

## 3. Single-eval measurement on a real configuration

- [ ] 3.1 Pick a real NixOS configuration and pin it
  - This repo's own flake is too small to be representative: its eval share is
    milliseconds. Record the revision so the numbers are reproducible.
- [ ] 3.2 Measure `os build` under both clients
  - The closest command to iets's own published benchmark.
- [ ] 3.3 Measure `show --json`, `lib`, `check` and `test` under both clients
  - These are the near-pure-eval commands, so they bound the achievable ratio.
  - On this repo: `show --json` is 848 ms with a 94% eval share.
- [ ] 3.4 Measure `develop` entry, cold and on repeat
  - iets caches evaluation across invocations and implements `print-dev-env`
    natively (`crates/xi-develop/src/enter.rs:232`). The repeat case may exceed
    the single-core factor; confirm or disprove.
- [ ] 3.5 Report each result as a ratio against its own floor
  - `total / (floor + eval / factor)`, not the headline factor.

## 4. Fan-out measurement

- [ ] 4.1 Measure `xi ci` under both clients
  - `crates/xi-flake/src/ci.rs:215` evaluates every output across every system.
    The largest projected win in the proposal.
  - Note that the lock-check step at `ci.rs:58` has no iets backend.
- [ ] 4.2 Measure `xi deploy` eval time across a multi-host fleet
  - `crates/xi-deploy/src/push/engine.rs:385` evaluates once per host.
  - Separate eval time from copy time; only the first can improve.
- [ ] 4.3 Measure the same two commands against `nix-eval-jobs`
  - Alternative C in `design.md`. It delivers the parallel win today and is not
    experimental. If it matches iets here, the case for iets narrows to the
    single-eval commands only.
- [ ] 4.4 Record how many workers each client actually used
  - The 3.3-5x claim is a four-worker number. A one-worker run that reports a
    four-worker ratio is a measurement error.

## 5. Decision record

- [ ] 5.1 Write the go or no-go into `spike-iets/findings.md`
  - Numbers, conditions, and what would reopen the question. No-go is a valid
    and expected outcome.
- [ ] 5.2 Record the better non-evaluator fixes the measurement exposed
  - Alternative D: `xi vm list` spends a full evaluation to learn an attribute
    is absent (`crates/xi-vm/src/manifest.rs:105`). Not calling nix beats any
    evaluator for that command. File it as its own work, do not bundle it here.
- [ ] 5.3 Note the outcome on the bead and close the change either way

## 6. Routing, only if section 5 concludes go

- [ ] 6.1 Route by invocation shape at the single resolution point
  - `Eval`, `Build`, `PrintDevEnv` to the alternative client; every other kind
    to nix. One decision, per gate 1.
- [ ] 6.2 Make the serving client discoverable in output or logs
  - Gate 3.
- [ ] 6.3 Keep it opt-in with nix as the fallback
  - The upstream README calls itself experimental and substantially
    LLM-generated. Default-on fails the proposal's non-goals.
- [ ] 6.4 Add the one test that pins the routing
  - An invocation shape the alternative client must never serve, asserted at the
    resolution point. `Flake` + `update` is the cheapest case: it shares a kind
    with a shape that IS routed.
