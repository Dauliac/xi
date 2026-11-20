# Measurement: what identifies a flake fact

Run 2026-11-20 on this machine, against the real binary rather than xi's dev
shim. Reproduce with `bash scripts/measure-flake-identity.sh` once that is
vendored, or from the script body quoted at the bottom.

## Why this had to be measured rather than reasoned

Four designs and twelve judges disagreed about it on measured evidence. One
design reported `fingerprint` present for dirty trees and concluded it tracks
content. A judge reported `fingerprint` moving on a bare `touch` of a
`path:` flake and concluded it folds in `lastModified`, which would make it
the mtime key the brief rejected. Both cannot be true of one fetcher, and no
agent could settle it because the design round forbade writing files.

## The runtime is Lix, not Nix, and that is the first finding

```
real nix: nix (Lix, like Nix) 2.95.2
```

`nix --version` reports `nix (Nix) 2.34.7` inside this repo, and that is xi's
own dev shim answering: a `#!` wrapper that execs `./target/debug/xi`
relative to the working directory. One design agent quoted 2.34.7 as the
measured runtime; it had measured the shim. The real binary is found the way
`nix_command::find_real_nix_binary_uncached` finds it - walk `PATH`, skip
anything whose first two bytes are `#!`, take the first that is not a wrapper.

Any identity scheme must therefore tolerate a runtime that is Lix on one
machine and CppNix on another.

## `fingerprint` IS ABSENT IN EVERY STATE

This is the result that decides the design. The top-ranked design's key rests
on "Nix's own fingerprint", mixed into all four of its recipes. On this
runtime the field is not emitted at all:

| state | `fingerprint` |
| --- | --- |
| clean | ABSENT |
| dirty, tracked edit | ABSENT |
| dirty, staged | ABSENT |
| dirty, untracked file | ABSENT |
| all eight states | ABSENT |

A key that depends on a field one supported runtime omits is not a key. It is
a key on some machines and nothing on others, and the failure mode is a fact
store that silently stops having an identity.

## `locked.narHash` is the answer, and here is its exact behaviour

Eight states over one git flake, each probed with
`flake metadata --json . --no-write-lock-file`:

| step | mutation | `narHash` | correct? |
| --- | --- | --- | --- |
| A | clean baseline | `q14PPS...` | - |
| B | `touch` a tracked `.nix`, content identical | `q14PPS...` unchanged | YES |
| C | edit a tracked file, UNSTAGED | `e/X9Vb...` CHANGED | YES |
| D | same content, now STAGED | `e/X9Vb...` unchanged | YES |
| E | new `.nix` file, UNTRACKED | `e/X9Vb...` unchanged | see below |
| F | that file, now IN THE INDEX | `aBGyuP...` CHANGED | YES |
| G | new DIRECTORY with a NON-nix file, untracked | `aBGyuP...` unchanged | see below |
| H | that non-nix file, now IN THE INDEX | `tpCWvB...` CHANGED | YES |

So `narHash` is content-addressed over the git index, and:

- **It is blind to mtime** (B). The judge who measured `fingerprint` moving
  on `touch` was probing a `path:` flake, which is a different fetcher. For a
  git flake, a touch moves nothing. That settles the contradiction: both
  agents measured correctly, on different fetchers.
- **It sees a non-`.nix` file enter the index** (H). This is the exact attack
  the staleness judge constructed against the top design's mtime pre-filter -
  `mkdir crates/nix-facts && git add crates/nix-facts/Cargo.toml` changes the
  flake's output set, because `nix/crane.nix:21-25` builds the member list
  from `builtins.readDir cratesDir`. The pre-filter is blind to it;
  `narHash` catches it. The judge's attack is sound and its target was the
  pre-filter, not the key.
- **`revision` disappears and `dirtyRevision` appears** the moment the tree
  is dirty (C onward), so "is this tree dirty" is answerable without
  guessing.

## The blind spot, stated precisely

`narHash` does not see untracked files (E and G).

**That is correct rather than a hazard, and the reason is the whole argument
for choosing it.** Nix's git fetcher copies the tracked tree into the store
and evaluates THAT. An untracked file is invisible to the evaluation too, so
a fact derived from eval cannot depend on one. The key's blind spot and the
evaluator's blind spot are the same blind spot, which is the only property
that makes a cheap key safe.

Where that equivalence breaks, and these are the real limits to declare:

- `--impure` evaluation, which can read outside the flake entirely.
- `builtins.readFile` or `getEnv` reaching an absolute path outside the
  tracked tree. Note `nix/crane.nix:18` does
  `lib.importTOML cfg.workspace.root`, which IS inside the tree and so is
  covered.
- `path:` flakes, a different fetcher with different behaviour - this is
  where the contradictory measurement came from, and it must be measured
  separately before any `path:` fact is stored.
- A runtime whose git fetcher differs from Lix 2.95.2's.

Facts from an impure or `path:` evaluation MUST NOT be stored. Ask, return,
store nothing - which is cheaper to implement than it is to get wrong.

## What this rules out

- **`fingerprint` as the key.** Absent on this runtime.
- **An mtime pre-filter in front of the key.** The staleness judge's logic
  is correct and worth keeping verbatim: a gate in front of a recomputation
  inherits the GATE's blindness, not the computation's exactness. Since the
  pre-filter decides whether the exact key is consulted, for every state the
  pre-filter cannot see, the pre-filter IS the key. And `narHash` is one
  subprocess, so the pre-filter buys little.
- **`flake.lock` alone**, which the spec already forbade and which this
  confirms: the lock did not move in any of the eight states.

## The script

```bash
find_real_nix() {            # xi's own algorithm: skip `#!` wrappers
  local dir cand
  while IFS= read -r dir; do
    cand="$dir/nix"
    [ -f "$cand" ] && [ -x "$cand" ] || continue
    [ "$(head -c2 "$cand")" = '#!' ] && continue
    printf '%s\n' "$cand"; return 0
  done < <(printf '%s' "$PATH" | tr ':' '\n')
}
NIX=$(find_real_nix)
probe() { "$NIX" --extra-experimental-features 'nix-command flakes' \
  flake metadata --json . --no-write-lock-file; }
```

then the eight mutations in the table above, probing after each.
