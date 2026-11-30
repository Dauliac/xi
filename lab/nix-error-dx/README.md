# nix-error-dx

A lab for studying how Nix reports failure, and for designing something better
on top of it.

It is a flake engineered to break in 41 different ways, plus four store-level
cases that succeed in order to capture what a binary cache emits, plus a harness
that runs all 45 and records each in six renderings. The captured corpus lives
in `logs/` and is committed: it is the research artifact, not a build product.

The findings are in [ANALYSIS.md](ANALYSIS.md).

## Layout

```
flake/            the deliberately broken flake (its own dir so that
  flake.nix       writing logs/ does not change the flake's store hash)
  flake.lock      pinned to the same nixpkgs the parent repo already has
  cases/
    eval/         Nix-language evaluation failures      (e01..e12)
    build/        derivation realisation failures       (b01..b11, f02, c01)
    module/       module-system failures                (m01..m06)
    policy/       nixpkgs meta/licence refusals         (p01..p04)
    subflakes/    whole-flake failures needing their own flake.nix
harness/
  cases.list      the case manifest
  run.sh          runs every case, writes logs/
  clean.py        renders captured pty bytes to plain text
  analyze.py      turns logs/ into measurements
logs/             the corpus (committed)
  _env.json       nix version, sandbox, log-lines, which binaries were used
  _summary.json   one measurement record per case
  <case-id>/      per-case captures
```

## Running it

```bash
bash harness/run.sh            # all cases, ~3 min
bash harness/run.sh e05        # only cases whose id contains "e05"
python3 harness/analyze.py     # table on stdout, stats on stderr
python3 harness/subcheck.py    # the cache layer's substitution events
```

`run.sh` is intentionally not `set -e`: every case except `c01-success` and the
`cache` layer is supposed to fail.

### The cache layer

`s01`-`s04` capture what a binary cache emits, which the failure corpus never
does: all 39 failing cases report `expected 0` for the copy and file-transfer
activity kinds because they build locally.

```bash
bash harness/run.sh s01                                  # hermetic, offline
XI_LAB_SUBSTITUTER=https://cache.nixos.org \
  bash harness/run.sh s02                                # exercises HTTP too
bash harness/run.sh s04                                  # a BUILD that fetches
```

`s01` needs no network: `run.sh` seeds a `file://` cache from the lab's own
control output and substitutes it into a throwaway chroot store. `s02` is
skipped unless `XI_LAB_SUBSTITUTER` is set, and **any** binary cache works
there, including a private one. It is an environment variable rather than a
config file on purpose: a committed corpus has to be reproducible by anyone, and
a private URL or a credential in the manifest makes it reproducible by one
person.

Both flavours are captured because they do not emit the same events. A `file://`
cache produces no file-transfer activity at all, so a transfer display tested
only against a local cache is never exercised and looks correct the whole time.
See `ANALYSIS.md` F10.

Two traps this layer has that the others do not:

- **A substitution happens once per store.** The harness runs six variants per
  case, so each one wipes the chroot store first and then verifies it is empty,
  recording `store_reset_ok` in `meta.json`. A half-done reset is silent: nix
  finds the path present, substitutes nothing, and exits 0.
- **`--from` is mandatory.** Without it nix finds the payload in the local store
  and copies it from there, emitting a near-identical copy-path event. The
  source-store field is the only thing that distinguishes a substitution from a
  local copy, which is what `subcheck.py` asserts.
- **`nix copy` is not a build.** `s01`-`s03` copy, which walks a path list and
  never opens `actSubstitute`. Only `s04` realises a goal, and it does it with
  `--eval-store auto` so evaluation stays in the real store and the chroot store
  never has to receive nixpkgs. `subcheck.py` counts the activity per case.

### A trap worth knowing about

On a machine where xi is installed, `nix` on `$PATH` is a **wrapper** that
routes `nix build` to `xi build`:

```
#!/…/bash
export XI_NIX_BIN="/nix/store/…-nix-2.34.8/bin/nix"
exec /nix/store/…-xi-…/bin/xi nix "$@"
```

A baseline captured through that wrapper is a measurement of xi, not of Nix.
`run.sh` resolves `XI_NIX_BIN` out of the wrapper and captures **both**: stock
nix as the baseline, and the xi shim as the thing being improved.

## What gets captured per case

| file                 | what it is                                  | why it matters                                        |
| -------------------- | ------------------------------------------- | ----------------------------------------------------- |
| `cmd`                | the exact argv                              | reproducibility                                       |
| `human.ansi`         | stock nix on a pty, raw bytes               | what a human actually sees, colours and all           |
| `human.txt`          | the same, rendered to plain text            | diffable                                              |
| `pipe.txt`           | stock nix, not a pty                        | what CI and `2>&1 \| tee` see; nix changes its output |
| `trace.txt`          | `--show-trace`                              | the "tell me more" path                               |
| `raw.txt`            | `--log-format raw`                          | the unstructured firehose                             |
| `internal.jsonl`     | `--log-format internal-json --verbose`      | the machine-readable path                             |
| `xi.ansi` / `xi.txt` | the same command through the xi shim        | today's xi UX                                         |
| `meta.json`          | exit codes, durations, line and byte counts | the measurements                                      |

`human.txt` is produced by `clean.py`, which _interprets_ the escape sequences
rather than stripping them. Stripping is wrong for nix: its progress bar
overdraws lines with CR and erase-line sequences, so naive stripping glues the
tail of a longer previous line onto a shorter new one (`error:g /home/...`).

## Adding a case

1. Drop a file in the matching `flake/cases/<layer>/` directory. It is a
   function taking the lab context (`{ pkgs, lib, system, nixpkgs, ... }`) and
   returning either a value (eval/module layers) or a derivation (build/policy
   layers). Discovery is automatic via `builtins.readDir`, and imports are lazy,
   so a parse error in one case cannot poison the others.
2. Add a row to `harness/cases.list`.
3. Re-run the harness.

Start the file with a comment saying what real-world mistake produces this
failure. The corpus is only useful if each case is traceable to something people
actually do.

### Manifest format

Pipe-separated, `id|layer|opts|argv`. Not tab-separated: tab is IFS whitespace,
so bash collapses runs of tabs and an empty `opts` column silently disappears
into the next field.

Tokens are replaced in **both** `opts` and `argv`. Longest first, because `SUB`
is a prefix of `SUBCACHE` and `SUBSTORE` and expanding it first would corrupt
them.

| token           | becomes                                  |
| --------------- | ---------------------------------------- |
| `FLAKE`         | the lab's flakeref                       |
| `SUB`           | the subflakes directory                  |
| `SUBCACHE`      | the seeded `file://` cache (cache layer) |
| `SUBSTORE`      | the throwaway chroot store (cache layer) |
| `LOCALPAYLOAD`  | the store path seeded into `SUBCACHE`    |
| `REMOTEURL`     | `$XI_LAB_SUBSTITUTER`                    |
| `REMOTEPAYLOAD` | a zero-dependency path that cache holds  |

## Reproducibility notes

- The flake lives in `flake/` so that writing `logs/` does not change the
  flake's store hash. Editing any case file does change it, so store paths in
  the corpus shift whenever the cases change. Re-run the whole harness after
  editing cases, never a subset, or the corpus will mix hashes.
- `nixpkgs` is pinned by digest to the same tarball the parent xi repo locks, so
  the lab costs no extra fetch and does not drift with the channel.
- The harness fixes `COLUMNS=100`, `LC_ALL=C` and `TERM=xterm-256color`. Nix's
  output is width-sensitive.
- `b09-timeout` relies on the harness passing `--option timeout 5`;
  `e12-stack-overflow` on `--option max-call-depth 500`. Both are in the
  manifest's `opts` column.
