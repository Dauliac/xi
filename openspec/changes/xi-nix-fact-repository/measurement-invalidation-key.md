# Measurement: what identifies a flake fact

Round 1 (2026-11-20) measured eight mutations of one GIT flake on ONE runtime.
Round 2, same day, adds the two axes round 1 could not see and which the on-disk
format is gated on:

- the `path:` fetcher, where two agents' measurements contradicted each other,
  and which the design forbids storing a fact from until measured;
- the RUNTIME, because `fingerprint` absent on one runtime does not say it is
  absent on the runtimes xi supports.

Reproduce all of it with `bash scripts/measure-flake-identity.sh`. It takes
about 18 seconds, needs no network, and writes no lock file.

**MEASURED** below means the output is in that script's run, quoted here.
**VERIFIED** means a named file was read and says what is claimed.

Every value quoted comes from ONE run, so they can be compared with each other.
Anything derived from a commit hash differs on every run by construction, and is
marked where it is quoted; `narHash` under the git fetcher, and the forced-date
block, are the reproducible parts.

## Why this had to be measured rather than reasoned

Four designs and twelve judges disagreed about it on measured evidence. One
design reported `fingerprint` present for dirty trees and concluded it tracks
content. A judge reported `fingerprint` moving on a bare `touch` of a `path:`
flake and concluded it folds in `lastModified`, which would make it the mtime
key the brief rejected. Both cannot be true of one fetcher on one runtime, and
no agent could settle it because the design round forbade writing files.

Round 2 settles it: **both agents were right, and they differed on BOTH axes at
once.** `fingerprint` tracks content on the git fetcher, moves on a bare `touch`
on the `path:` fetcher, and does not exist at all on Lix.

## Round 2 correction: three runtimes, and `2.34.7` was never a fiction

Round 1 said the runtime is Lix 2.95.2 and that `nix --version` reporting
`nix (Nix) 2.34.7` inside this repo was xi's dev shim answering, so a design
agent that quoted 2.34.7 "had measured the shim". **That conclusion was wrong in
a way that matters.** MEASURED:

```
PATH runtime (what round 1 measured):
  /nix/var/nix/profiles/default/bin/nix
  nix (Lix, like Nix) 2.95.2
XI_NIX_BIN: /nix/store/2gkq62yz...-nix-2.34.7/bin/nix

all candidate runtimes, in nix-command's own precedence order:
  /nix/store/yr2bi0ih...-nix-2.34.7/bin/nix    nix (Nix) 2.34.7
  /nix/store/z268ylzv...-nix-2.34.8/bin/nix    nix (Nix) 2.34.8
  /nix/store/wlpcwrjl...-lix-2.95.2/bin/nix    nix (Lix, like Nix) 2.95.2
```

Three real ELF binaries, two of them CppNix. The shim is a four-line script that
sets `XI_NIX_BIN` to a real CppNix 2.34.7 and execs `xi nix "$@"`, so the
`2.34.7` it reports is a real runtime's real version, passed through. What the
agent got wrong was only WHICH runtime it had named.

Worse for round 1: **`XI_NIX_BIN` wins.** `nix-command/src/lib.rs:306-313`
checks it BEFORE walking `PATH` (VERIFIED). xi's devshell sets it. So inside
this devshell xi invokes **CppNix 2.34.7**, and round 1's script, which
implemented only the `PATH`-walking half, measured a runtime xi was not using.
Round 1's script comment claimed parity with `find_real_nix_binary_uncached`; it
did not have it. Fixed.

Both runtimes are supported on purpose, and that is in this repo rather than in
an assumption. `nix/overlays.nix:38-46` builds the wrapper from
`realNix = prev.nix`, and its own comment documents the Lix route (VERIFIED):

```
# For Lix: apply a lix overlay *before* this one so that `prev.nix`
# is already lix, and xi wraps lix transparently
```

So which runtime a consumer gets is decided by THEIR overlay order. Any identity
scheme must hold for both.

The discovery that finds the hidden runtimes is reading `XI_NIX_BIN` back out of
the shims rather than skipping them. **Guard proved:** with that one branch
replaced by `shim=""`, and with `XI_NIX_BIN` unset so nothing else can supply
the answer, discovery returns only `lix-2.95.2` - round 1's blindness exactly.
Restored, it returns all three, with or without `XI_NIX_BIN` set.

## `fingerprint` IS RUNTIME-DEPENDENT (bead 1.2)

MEASURED, all eight git states and all eight `path:` states, per runtime:

| runtime       | `fingerprint`     |
| ------------- | ----------------- |
| CppNix 2.34.7 | PRESENT in all 16 |
| CppNix 2.34.8 | PRESENT in all 16 |
| Lix 2.95.2    | ABSENT in all 16  |

Round 1's headline, "`fingerprint` is absent in every state", is true of Lix and
FALSE of CppNix. The design's conclusion does not change, but its reason has to
be stated correctly: not "the field does not exist" but **"the field exists on
some supported runtimes and not others, and the consumer's overlay order decides
which"**.

It is otherwise a well-behaved value, and this is recorded so a future reader
does not rediscover it and think something was missed:

- **it is deterministic across runtimes, not per-process.** MEASURED on one tree
  with forced commit dates, probed by all three runtimes in turn:

  | runtime       | `fingerprint`         | `narHash`     |
  | ------------- | --------------------- | ------------- |
  | CppNix 2.34.7 | `26941c211b9a21e6...` | `A8+bdPEP...` |
  | CppNix 2.34.8 | `26941c211b9a21e6...` | `A8+bdPEP...` |
  | Lix 2.95.2    | ABSENT                | `A8+bdPEP...` |

  The two CppNix versions agree to the byte, and `26941c21...` reproduced across
  separate runs of the script as well. This needed its own block, because the
  per-runtime suites each build their own repository and so their own commit
  hash, and cannot answer the question.
- on the GIT fetcher it partitions the eight states exactly as `narHash` does:
  `A=B` (`a2a94f45`), `C=D=E` (`9c2e694a`), `F=G` (`b5baacbf`), `H`
  (`ff0bf499`). Those four values are per-run, because the commit hash is.
- it catches the one thing `narHash` misses (see "the hole", below).

**WE STILL DO NOT USE IT, and the reasons are measured, not aesthetic:**

1. It is absent on Lix. A key that is a key on one machine and nothing on
   another has a failure mode no operator can see.
2. On the `path:` fetcher it **MOVES ON A BARE `touch`**: step B, `1471916a` ->
   `ad3a9740`, with `narHash` unchanged at `sha256-wMSjImV7...`. It folds in
   `lastModified`, which for that fetcher is the directory's mtime. The judge's
   measurement was correct. Keying on it would reintroduce the mtime key the
   brief rejected, for one whole fetcher.
3. It is not cheaper. It arrives in the same single `flake metadata --json` call
   as `narHash`, so there is nothing to buy by preferring it.

To settle this on a machine that is not this one, the question is one line per
candidate binary, which is what the script's runtime loop automates:

```
"$candidate" --extra-experimental-features 'nix-command flakes' \
  flake metadata --json . --no-write-lock-file | grep -c '"fingerprint"'
```

## The `path:` fetcher (bead 1.1)

The same eight mutations, the same tree, probed as `path:$dir` instead of
`$dir`. MEASURED on CppNix 2.34.7; Lix 2.95.2 gives the same equivalence classes
with `fingerprint` absent throughout.

| step | mutation                             | `path:` `narHash`    | git `narHash` |
| ---- | ------------------------------------ | -------------------- | ------------- |
| A    | clean baseline                       | `sha256-wMSjImV7...` | `q14PPS...`   |
| B    | `touch` tracked `.nix`, same content | unchanged            | unchanged     |
| C    | edit tracked file, UNSTAGED          | CHANGED              | CHANGED       |
| D    | same content, now STAGED             | **CHANGED**          | unchanged     |
| E    | new `.nix` file, UNTRACKED           | **CHANGED**          | unchanged     |
| F    | that file, now IN THE INDEX          | CHANGED              | CHANGED       |
| G    | new dir + NON-nix file, untracked    | **CHANGED**          | unchanged     |
| H    | that non-nix file, IN THE INDEX      | CHANGED              | CHANGED       |

Only the `path:` baseline is quoted, and only to anchor the run. The other seven
absolute values are deliberately not recorded: `path:` hashes are not
reproducible between runs, for the reason P3 below makes explicit. The git
column's values ARE reproducible and are in the git table further down.

Three differences from the git fetcher, and each one matters:

- **It is still blind to mtime** (B). Checked beyond the single run, because one
  `path:` row looked like it disagreed with an earlier run and that had to be
  resolved rather than averaged: six further isolated touch-probe pairs, three
  per runtime, left `narHash` byte-identical every time. The earlier row did not
  disagree; it had been misread.
- **It sees untracked files** (E, G). The path fetcher copies the whole
  directory, so there is no tracked/untracked blind spot at all. On this axis a
  `path:` key is STRICTLY MORE exact than a git one.
- **It moves when nothing in the working tree moved** (D). Staging content that
  is already on disk changes `narHash`. That is not noise to shrug at, it is a
  statement about what gets copied, so it was measured directly rather than
  inferred.

### The path fetcher copies `.git`

MEASURED. A flake directory with no git at all, then `git init` (which adds
nothing but `.git/`), then `git add`:

| step | what changed on disk              | `narHash`                       |
| ---- | --------------------------------- | ------------------------------- |
| P1   | nothing, no `.git`                | `sha256-A8+bdPEP...`            |
| P2   | `git init` only                   | `sha256-uWR3F/G1...`            |
| P3   | `git add`, no working-tree change | differs per run AND per runtime |

`narHash` is mtime-blind, so movement here can only come from new file CONTENT,
and the only new content is git's own. P1 and P2 are byte-identical across all
three runtimes, which rules out a per-runtime quirk.

P3 is the sharper result: it differs between runtimes and between runs, on a
tree whose working-tree files are identical every time. So **a `path:` `narHash`
is not a function of content alone.** The likely mechanism is `.git/index`,
which carries per-file stat data, but that part is inference and does not need
to be settled: what is MEASURED is that the value is not reproducible, and that
alone disqualifies it as a stored key.

Direct confirmation rather than inference from hashes, step P4:

```
store path     /nix/store/xdadj8zh...-source
.git in store  PRESENT (10 entries)
```

### Verdict on `path:` facts, and it is not the verdict the design assumed

The design forbade storing a `path:` fact because the fetcher's staleness
behaviour was unknown. Measured, the `path:` key is MORE exact than the git key
about working-tree content: it sees untracked files, and it has no
tracked/untracked blind spot at all.

It has exactly one blind spot, and it is the same one the git key has: step B
moves `lastModified` (`...9556` -> `...9557`) and leaves `narHash` unchanged, so
everything in "THE HOLE" below applies here too, and applies MORE easily,
because for this fetcher a bare `touch` is enough to move `lastModified` where
the git fetcher needs a commit.

The prohibition should be KEPT, for two further measured reasons that are not
about staleness at all:

1. **It would thrash.** Any git operation that rewrites `.git/index` moves the
   key with no change to anything Nix evaluates. `git add`, `git
   commit`, a
   `git status` that refreshes the index. A fact whose key moves on `git status`
   is a fact that is never read twice.
2. **Computing the key is not cheap for this fetcher.** The key copies what it
   hashes, and P4 shows that includes `.git`. On xi's own repository that is the
   whole history into the store on every key computation. The git fetcher copies
   the tracked tree only.

So: keep "ask, return, store nothing" for `path:`, and record that it is now a
COST and THRASH decision backed by P1-P4, not an unknown-staleness one. If a
later wave wants `path:` facts, the measured route is a key that excludes
`.git`, not a new fetcher.

## `locked.narHash` on the git fetcher: round 1, reproduced exactly

Eight states, `flake metadata --json . --no-write-lock-file`. Round 2 reproduced
every value byte-for-byte, on all three runtimes:

| step | mutation                                     | `narHash`             | correct?  |
| ---- | -------------------------------------------- | --------------------- | --------- |
| A    | clean baseline                               | `q14PPS...`           | -         |
| B    | `touch` a tracked `.nix`, content identical  | `q14PPS...` unchanged | YES       |
| C    | edit a tracked file, UNSTAGED                | `e/X9Vb...` CHANGED   | YES       |
| D    | same content, now STAGED                     | `e/X9Vb...` unchanged | YES       |
| E    | new `.nix` file, UNTRACKED                   | `e/X9Vb...` unchanged | see below |
| F    | that file, now IN THE INDEX                  | `aBGyuP...` CHANGED   | YES       |
| G    | new DIRECTORY with a NON-nix file, untracked | `aBGyuP...` unchanged | see below |
| H    | that non-nix file, now IN THE INDEX          | `tpCWvB...` CHANGED   | YES       |

Identical values on CppNix 2.34.7, CppNix 2.34.8 and Lix 2.95.2, which is a new
result worth having: **`narHash` is runtime-independent where `fingerprint` is
not even runtime-present.**

So `narHash` is content-addressed over the git index, and:

- **It is blind to mtime** (B).
- **It sees a non-`.nix` file enter the index** (H). This is the exact attack
  the staleness judge constructed against the top design's mtime pre-filter -
  `mkdir crates/nix-facts && git add
  crates/nix-facts/Cargo.toml` changes the
  flake's output set, because `nix/crane.nix:21-26` builds the member list from
  `builtins.readDir
  cratesDir`. The pre-filter is blind to it; `narHash`
  catches it.
- **`revision` disappears and `dirtyRevision` appears** the moment the tree is
  dirty (C onward), so "is this tree dirty" is answerable without guessing.

### The untracked blind spot, which is the reason to choose this key

`narHash` does not see untracked files (E and G) on the git fetcher.

**That is correct rather than a hazard.** Nix's git fetcher copies the tracked
tree into the store and evaluates THAT. An untracked file is invisible to the
evaluation too, so a fact derived from eval cannot depend on one. The key's
blind spot and the evaluator's blind spot are the same blind spot, which is the
only property that makes a cheap key safe.

Where that equivalence breaks, and these are the real limits to declare:

- `--impure` evaluation, which can read outside the flake entirely.
- `builtins.readFile` or `getEnv` reaching an absolute path outside the tracked
  tree. Note `nix/crane.nix:18` does `lib.importTOML cfg.workspace.root`, which
  IS inside the tree and so is covered.
- `path:` flakes - measured above; the prohibition stands.
- A runtime whose git fetcher differs. Measured across three; all agree.

## THE HOLE: `narHash` is blind to `revision` and `lastModified`

This is round 2's finding that the eight states could not show, because all
eight of them keep one commit. It changes what a `FlakeSource` key has to
contain.

`locked.narHash` hashes CONTENT. `self.rev`, `self.shortRev` and
`self.lastModified` are EVALUABLE and are not content: re-committing an
identical tree moves all three. **xi's own flake evaluates one**, at
`nix/crane.nix:17` (VERIFIED):

```nix
rev = self.shortRev or self.dirtyShortRev or "dirty";
```

which is where the store path `xi-4.5.0-2ea9c82` gets its suffix. So this is not
hypothetical. MEASURED, with a flake whose single output is
`self.shortRev or "nothing"`, evaluated for real at each step:

| step | state                           | `narHash`        | `revision` | EVALUATED output |
| ---- | ------------------------------- | ---------------- | ---------- | ---------------- |
| Q1   | one commit, clean               | `1R9RuP...`      | `90a4423b` | `90a4423`        |
| Q2   | a tracked edit, UNCOMMITTED     | `aDgUvE...`      | dirty      | `nothing`        |
| Q3   | same edit, now COMMITTED        | `aDgUvE...` SAME | `c7be35b9` | `c7be35b`        |
| Q4   | same tree, amended, forced date | `aDgUvE...` SAME | `f15d3eed` | `f15d3ee`        |

Q2, Q3 and Q4 are three byte-identical working trees with ONE `narHash` and
THREE different evaluated answers. The two `narHash` values are reproducible;
the revisions are per-run. Identical pattern on all three runtimes.
`fingerprint` moves at every step here, which is precisely what it adds over
`narHash`.

Q2's own eval output moved for two reasons at once (the edit changed the
fallback string AND the tree went dirty), so it carries no weight on its own.
The claim rests on Q2 -> Q3 and Q3 -> Q4, where the working tree is
byte-identical and only history moved.

Q2 -> Q3 is not an exotic mutation. It is committing work already done, the most
ordinary operation there is. Under a key of `locked.narHash` alone, a fact
computed while the tree was dirty stays "valid" after the commit, and any answer
that embeds `shortRev` or `lastModified` is then served STALE.

**The remedy is inside the design's existing shape, so it is recorded here
rather than acted on.** Key recipes are chosen by the question's author, and the
`FlakeSource` recipe output is a design decision in `design.md` section 2, where
it currently reads `locked.narHash`. The measurement says it needs to be
`locked.narHash` PLUS `revision` or `dirtyRevision` PLUS `locked.lastModified`.
All three arrive in the SAME single `flake metadata --json` call, so the cost is
unchanged, one subprocess, and the seam in section 3 is untouched. **This is an
escalation, not a change made here.**

## What this rules out

- **`fingerprint` as the key.** Absent on Lix, and on the `path:` fetcher it is
  an mtime key.
- **An mtime pre-filter in front of the key.** The staleness judge's logic is
  correct and worth keeping verbatim: a gate in front of a recomputation
  inherits the GATE's blindness, not the computation's exactness. Since the
  pre-filter decides whether the exact key is consulted, for every state the
  pre-filter cannot see, the pre-filter IS the key. And `narHash` is one
  subprocess, so the pre-filter buys little.
- **`flake.lock` alone**, which the spec already forbade and which this
  confirms: the lock did not move in any of the eight states.
- **`locked.narHash` ALONE**, newly, by Q2-Q4 above.
- **Storing a `path:` fact**, newly for a measured reason rather than an unknown
  one.

## The script

`scripts/measure-flake-identity.sh`, six blocks:

| block                          | question                                                       |
| ------------------------------ | -------------------------------------------------------------- |
| `find_real_nix`                | round 1's `PATH` walk, kept so the git table stays comparable  |
| `candidate_runtimes`           | every real runtime, `XI_NIX_BIN` first, shims read not skipped |
| `suite`                        | the eight mutations A-H, once per runtime per fetcher          |
| `prove_path_copies_dotgit`     | P1-P4, what the `path:` fetcher copies                         |
| `prove_narhash_blind_to_rev`   | Q1-Q4, with a real `nix eval` at each step                     |
| `compare_runtimes_on_one_tree` | do the runtimes agree about one fixed tree                     |

It writes only into its own temp directories, plus whatever the fetchers copy
into the Nix store in the course of answering. It disables git hooks in those
directories (this repo's global `core.hooksPath` would otherwise print twenty
lines of hook output per commit), and it passes `--no-write-lock-file`
everywhere, because without it a measurement mutates the tree it is measuring.

One reproduction hazard, recorded because it cost most of an hour: the script
makes temp directories under `/tmp`, which here is a tmpfs with a fixed inode
budget. With that budget exhausted by something else, the script does not fail,
it HANGS, and so does everything else. `df -i /tmp` is the first thing to check
if a run takes more than a minute.
