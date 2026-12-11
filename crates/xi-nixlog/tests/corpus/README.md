# `crates/xi-nixlog/tests/corpus`

The 44 captures taken by `lab/nix-error-dx/harness/run.sh`, vendored into this
crate. Each directory holds one invocation:

| file             | what it is                                              |
| ---------------- | ------------------------------------------------------- |
| `cmd`            | the invocation, verbatim                                |
| `meta.json`      | exit codes, duration and line/byte counts per channel   |
| `internal.jsonl` | the `--log-format internal-json` stream: what is parsed |
| `human.ansi`     | what nix printed to a pty, escapes intact               |
| `human.txt`      | the same, rendered by `harness/clean.py`                |

`human.ansi` and `human.txt` are a **pair**, and that pair is the oracle for
`bdd_ansi_interpretation.rs`: the Rust interpreter must reproduce the second
from the first, byte for byte, on all 44.

They live here, inside the crate's own `tests/` tree, rather than being read out
of `lab/`, because `lab/` is a scratch directory. It is untracked, and it is
excluded from `nix/crane.nix`'s build fileset, which builds from the git tree. A
fixture reading a capture from there passes on the laptop that made it and
aborts inside `nix flake check` - in the very build meant to run it.
`the_corpus_lives_inside_the_crate` in `bdd_corpus_golden.rs` is the guard that
keeps it that way.

Treat these files as read-only. They are measurements, not fixtures to be
adjusted until a test passes.

## Size

About 1.6 MiB, dominated by `m06-nixos-undefined-option` (772 KiB) and
`b07-long-log` (216 KiB). Both are kept: the first is the only capture that
exercises a stream large enough for a quadratic parse to show up, and the second
is the only one with a long builder log to attribute. `human.txt` for
`c01-success` is one byte, because a build that works prints nothing - that is
the measurement, not a broken capture.
