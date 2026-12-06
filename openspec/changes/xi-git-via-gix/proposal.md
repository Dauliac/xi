# Change: xi-git-via-gix

## Why

The operator stated the policy on 2026-12-06, in two parts. First:

> basically except for nix we should avoid running binaries like this. or if we
> do we should use nix path

Then, when told that a nix store path presupposes a nix store:

> at bootstrap we need to be able to curl | sh xi and xi will setup nix and all
> the deps from the hm, nixos, etc depending on the provided repo [...] I want
> something idempotent and without extra binary and extra lib

and finally:

> use gix everywhere you need git standardize the code

Three facts make this a correctness change rather than a tidy-up.

**1. Today every git call resolves against ambient `$PATH`.** All production
invocations are a bare `Command::new("git")` or `"git".to_owned()`. There is no
override, no store path, no validation, across 14 files. Compare nix, which xi
resolves properly through `nix_command::find_real_nix_binary` (honours
`XI_NIX_BIN`, walks `PATH`, rejects `#!` scripts so it cannot recurse into xi's
own wrapper) and which the nix modules point at a store path in three places.
`crates/nix-facts/src/env.rs` already states the doctrine for this, under the
heading "Passed, never sampled", and records what the `PATH` version cost:
three real nix binaries reachable from one devshell, and a measurement round
that named the wrong runtime.

**2. The bootstrap flow cannot work as specified.** `xi-sources-bootstrap`
owns a `curl | sh` that turns a bare machine into a managed host. Its
`proposal.md` and `spec.md` both say "git clone the remote URL" with no stated
precondition, and the research says `git clone --depth=1`. Neither mentions how
git reaches a bare host. Measured against `tests/flake-module`'s Debian 13
guest: there is no `git` at all. So the documented entry point dies at step
three on exactly the host it exists to serve.

**3. The installer-backend choice is ordered impossibly.**
`sources/bootstrap.rs` picks `Installer::Lix` by scanning the cloned repo for
`LIX_SUBSTITUTER` ("cache.lix.systems") via `declares_lix_cache(sources_dir)`.
But `ActionKind` orders `InstallNix` before `CloneSources`, so the repo's own
declaration cannot inform the install that precedes it. A clone that needs no
nix is what makes "install the deps depending on the provided repo" expressible
at all.

A store path fixes (1) and nothing else. Only an in-process git fixes (2) and
(3), because during bootstrap there is no store to point into, and "no extra
lib" rules out libgit2.

## What Changes

Introduce capability `xi-git-via-gix`: **one git seam for the whole
workspace, implemented in pure Rust with `gix`.**

- A new crate, `crates/xi-git`, is the only place in the workspace that
  performs git operations. It exposes intent-named operations (clone a config
  repo, fetch a branch, read the tip, report whether a tree is dirty), not a
  thin `git(args)` passthrough. Spelling git subcommands stays inside it.
- Every current call site moves onto that crate. The architecture gate gains a
  rule: no crate outside `xi-git` may name the `git` binary.
- `gix` is a pure-Rust dependency with no C library, so a statically linked xi
  carries its own git. This is what the `curl | sh` stub needs.
- `git2` is removed from `crates/xi-develop`, which is the workspace's only
  current Rust git dependency and is libgit2, a C library. Keeping both a
  C-linked and a pure-Rust git would defeat the purpose.
- `CloneSources` moves before `InstallNix`, so the repo can decide the
  installer backend. `declares_lix_cache` becomes answerable at the moment it
  is asked.

### The one carve-out, which needs a decision before implementation

`crates/xi-sources-daemon/src/signing.rs` verifies the signature on the
config repo's tip, and its module doc is explicit that the delegation is the
design:

> Every check goes through `git verify-commit` [...] `verify-commit`'s exit
> code is the only [signal]

It supports two formats: SSH (`gpg.format = ssh` against an `allowed_signers`
file in `ssh-keygen -Y verify` format) and GPG (`gpg.format = openpgp` against
configured public keys).

**`gix` cannot verify commit signatures in any format.** Neither can libgit2
without the caller supplying the crypto and the trust store. So "gix
everywhere" has exactly one place it cannot reach, and this change does not
silently pick for you. Three options, in the order this proposal recommends
them:

1. **Narrow to SSH signing and own it.** `ssh-key` (RustCrypto) verifies
   SSHSIG in pure Rust with no C dependency, and `allowed_signers` is already
   the primary path. Drops `gpg.format = openpgp` support as a product
   decision. Smallest surface that keeps the policy intact.
2. **Keep `verify-commit` as the single documented shell-out.** Honest, zero
   security risk taken on, and it does not block bootstrap because
   verification runs in the gitops daemon on an already-bootstrapped host where
   nix exists. Costs the "everywhere" property.
3. **Own both formats.** Adds `sequoia-openpgp`, whose default crypto backend
   is nettle, a C library. That violates "no extra lib" unless a pure-Rust
   backend is pinned, and it is a large security-critical surface to adopt for
   a dependency win.

Option 3 is not recommended. Signature verification is the one thing in this
change where being wrong is a security bug rather than a bug.

## Impact

- **Affected specs:** `xi-sources-bootstrap` (the clone precondition and the
  action order), `xi-sources-gitops` (the daemon's fetch and reset), and
  whichever spec owns the sources conflict model.
- **Affected code, measured with test modules excluded:** 14 files, about 36
  operations, 16 distinct subcommands.

      7 rev-parse   5 remote   4 status   3 reset   3 fetch   2 diff
      2 clone       2 add      1 each of verify-commit, stash, show, merge,
                               log, init, checkout, cat-file

  `crates/xi-core/src/sources/{bootstrap,switch,repair,shadow,conflict}.rs`,
  `crates/xi-core/src/cache_match.rs`,
  `crates/xi-sources-daemon/src/{fetch,tick,control,signing}.rs`,
  `crates/xi-deploy/src/push/orchestrate.rs`,
  `crates/xi-flake/src/doctor.rs`,
  `crates/xi-agent/src/{context,stage}.rs`.

- **Risk concentrates in two operations, not in the count.** Most of the 36 are
  reads. The worktree-mutating pair is
  `checkout --quiet --force -B <branch> FETCH_HEAD` (`sources/shadow.rs:215`)
  and `reset --quiet --hard <sha>` (`xi-sources-daemon/src/fetch.rs:71`). Both
  destroy local state by design, so a gix translation that is subtly different
  loses operator data rather than failing a test. These two get measured
  against real repositories before anything else moves.

- **Deliberately out of scope:** `sh` and `curl`. `installer_script` shells out
  to `curl -sSf -L https://install.lix.systems/lix | sh -s -- install`, and the
  code comment defends that: xi "delegates the planner complexity (SELinux,
  WSL, APFS volumes, daemon units) rather than vendoring it, and a command that
  has drifted from upstream's is a command upstream will not support". That
  judgement is correct and this change does not revisit it. The honest statement
  of the policy is therefore: **nix, `sh` and `curl` are the allowed host
  binaries; nothing else.** `sh` and `curl` are POSIX-ubiquitous in a way git is
  not.

- **Not this change, though it is the reason this one matters:** the static
  musl build and the `curl | sh` stub itself belong to
  `xi-sources-bootstrap` (its tasks 2.1 to 2.4, currently 0 of 29 done).
  Nothing in that spec or its research mentions `musl` or static linking today,
  which is a second unstated precondition of the same flow.
