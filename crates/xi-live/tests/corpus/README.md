# `crates/xi-live/tests/corpus`

The producer output `bdd_passthrough.rs` feeds through
[`Pending`](../../src/pending.rs) and [`Region::commit`](../../src/region.rs) to
assert that not one byte of it is examined, rewritten, normalised, reordered or
dropped.

They live here, inside the crate's own `tests/` tree, rather than being read out
of `lab/` or out of a sibling crate, for the reason
`crates/xi-view/tests/corpus/README.md` gives: `lab/` is outside the nix build's
source fileset, so a test reading from it passes in one dirty worktree and
aborts inside `nix flake check`. A sibling crate's corpus is no better - it
would make a `tests/` path of `xi-nixlog`'s part of this crate's build, which
nothing declares and nothing would notice breaking.
`the_corpus_lives_inside_the_crate` asserts the directory resolves under
`CARGO_MANIFEST_DIR`. Treat these files as read-only.

## The six real captures

Copied verbatim from `crates/xi-nixlog/tests/corpus/<case>/human.ansi`, which
took them from `lab/nix-error-dx/harness/` with nix's own ANSI intact. They are
nix's human output, which is _producer_ output from this crate's point of view:
`xi-live` is handed bytes that another program wrote and its whole job is to not
look at them.

| file                        | bytes | newlines | why this one                                                                                                                                        |
| --------------------------- | ----- | -------- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| `s01-substitute-local.ansi` | 12    | 0        | the smallest capture there is, and it is all control code and no text                                                                               |
| `c01-success.ansi`          | 169   | 0        | a whole successful build that never terminates a line: nix's progress bar rewrites one row with `CR`, so the entire capture is an unterminated tail |
| `b08-check-phase.ansi`      | 1754  | 23       | a check phase's own output, nested inside nix's                                                                                                     |
| `b03-compile-error.ansi`    | 1893  | 15       | a **sub-producer**: gcc's `ESC[01;31m` inside nix's `ESC[31;1m`, two programs' colour vocabularies in one stream                                    |
| `x02-flake-check.ansi`      | 2489  | 41       | many lines, and multi-byte UTF-8                                                                                                                    |
| `p03-insecure.ansi`         | 2768  | 53       | the largest, with `«` and `»` so a char-wise rewrite would show                                                                                     |

What they are collectively **thin** on, which is why the seventh file exists:
across all six, every escape sequence is a CSI whose final byte is `m` or `K`.
Nix sets colour and erases to end of line, and does nothing else. A corpus of
only those would let a passthrough claim pass while every interesting control
code went untested.

## The seventh, synthetic, capture

`hostile-synthetic.ansi` is not a capture of anything. It is written for this
crate and it holds, one per line, what a producer may legally emit that nix
never does. Enumerated here because a reader cannot audit control codes by
looking at them:

1. `ESC[2A` and `ESC[B` - vertical cursor motion, which ninja, cmake and docker
   all emit and which is the one producer construct this crate passes through
   _and is miscounted by_. See
   `a_line_that_moves_the_cursor_up_is_passed_through_and_miscounted`.
2. `ESC[12;40H` and `ESC[2J` - absolute positioning and erase-display.
3. `ESC[?25l` / `ESC[?25h` and `ESC[?1049h` / `ESC[?1049l` - private modes over
   state this crate also owns: the producer hiding the cursor, and the producer
   asking for the alternate screen.
4. `ESC[1 q` - a CSI carrying an intermediate byte in `0x20..=0x2F`. A scanner
   that stopped at the parameter bytes would find its final byte one position
   early and read the rest of the line as text.
5. `ESC[38;2;255;128;0m` - six parameters, against the one and two the real
   captures carry.
6. `ESC]0;...BEL` and `ESC]8;;...ESC\` - OSC, terminated two different ways, so
   neither terminator is assumed.
7. `ESC7` / `ESC8`, `ESC M` and `ESC#8` - escapes that are not CSI at all.
8. `BEL`, `BS`, `HT`, `VT`, `FF`, `NUL` and `DEL` inside a line - C0 controls
   that are not `LF` and therefore terminate nothing.
9. `U+009B` - the C1 CSI introducer. One byte on the wire, two bytes of UTF-8
   here, which is this crate's stated limit made visible rather than described.
   See `the_byte_claim_is_about_a_decoded_line`.
10. `CR` alone, `CRLF`, an empty line and a bare `CRLF` line.
11. `«`, `→`, `✔`, a precomposed `é`, a decomposed `e` + `U+0301`, a variation
    selector, a zero-width joiner and an astral-plane glyph, so that a char-wise
    rewrite or a width-driven truncation shows as a diff.
12. A 4096-byte line, to outrun a buffer tempted to truncate.
13. The same unterminated `CR ESC[0m ESC[K CR ESC[K` tail all six real captures
    end with.
