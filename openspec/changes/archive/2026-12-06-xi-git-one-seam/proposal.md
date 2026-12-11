# Change: xi-git-one-seam

## Why

This change replaces an earlier draft of itself. The draft proposed a pure-Rust
git via `gix`, and it was wrong. The reason it was wrong is the interesting
part, because it is also the reason this version is right.

### The policy

> basically except for nix we should avoid running binaries like this. or if we
> do we should use nix path

Today xi honours that for nix and for nothing else. `nix` resolves through
`nix_command::find_real_nix_binary`, which prefers `XI_NIX_BIN`, walks `PATH`,
and rejects `#!` scripts so it cannot recurse into xi's own wrapper; the nix
modules point that variable at a store path in three places;
`crates/nix-facts/src/env.rs` states the doctrine as "Passed, never sampled" and
records what the `PATH` version cost (three nix binaries reachable from one
devshell, and a measurement round that named the wrong runtime).

**git gets none of it.** Every production invocation is a bare
`Command::new("git")` against ambient `PATH`, in 14 files, with no override, no
store path and no validation.

### Why not a pure-Rust git, which is what the draft said

Because xi verifies commit signatures, and `gix` cannot.

`crates/xi-sources-daemon/src/signing.rs` gates activation on the config repo's
tip carrying a signature that verifies against a configured trust root. Its
module doc is explicit that the delegation is the design, and names the trap:

> `%G?` reports whether the cryptographic signature is well-formed, but for SSH
> signatures it does **not** reflect whether the signer is actually a principal
> in the configured `allowed_signers` file. `verify-commit`'s exit code is the
> only place that check is enforced.

A test pins exactly that:
`a_signature_from_an_untrusted_key_is_refused_as_signature_invalid`, whose
comment reads "`%G?` alone reports the signature as merely 'unknown validity'
and would wrongly accept it". So a reimplementation that validates the
cryptography and stops accepts a commit signed by **any key in the world**. The
cryptography is the easy half; the authorization check against the operator's
allowed-signers list is the half that is easy to omit and fatal to omit.

The operator's second instruction in the same breath was to generalize signature
verification, including to the adopt path. Those two asks are in direct conflict
with `gix`: **if the bootstrap clone must be verifiable, the bootstrap needs
real git anyway.** A `gix` clone would buy a repository xi then could not check,
and real git would have to be fetched before activation regardless. The
dependency would be pure cost.

So: real git, obtained from the nix store, uniformly, including at bootstrap.

### What that unlocks, which the draft had to work around

The draft had to fight an ordering problem. `declares_lix_cache(sources_dir)`
chooses `Installer::Lix` by scanning the **cloned** repo for
`cache.lix.systems`, while `ActionKind` orders `InstallNix` before
`CloneSources`, so the scan runs against a directory that does not exist. The
draft "fixed" this by cloning first, which only a no-nix clone allows.

Installing nix first dissolves the problem instead of solving it: the installer
is chosen by policy, not by inspection. Lix is the unconditional default, per
the operator ("that will setup lix (by default) using the lix installer"), with
an explicit override. `declares_lix_cache` becomes dead and is deleted rather
than left to imply a capability that was never reachable.

## What Changes

Introduce capability `xi-git-one-seam`.

- **One crate, `crates/xi-git`, is the only place that performs git
  operations.** It exposes intent-named operations, not a `git(args)`
  passthrough, and it is the single place that resolves the binary.
- **The binary is resolved, never sampled**, by the same shape nix uses:
  `XI_GIT_BIN` first, then the wrapper's declared PATH, and only then an ambient
  search as a last resort that says so when it is taken.
- **The nix modules declare it.** `modules/shared/lib/wrapper.nix` already
  accepts `toolPackages ? [ ]` and prepends `lib.makeBinPath` to PATH, and
  **nothing in the repo passes it** (zero callers). That is a declared, unused
  hook for exactly this, and `[ pkgs.git ]` is its first member. On any normally
  installed xi, git then comes from the store at zero runtime cost.
- **Bootstrap obtains git after nix and before the clone**, which is the
  operator's flow: check-or-install nix, obtain-or-use git from the store,
  clone, switch. §Design covers how, because the obvious way is slower than it
  needs to be.
- **The action order becomes**
  `CheckPreflight, InstallNix, ObtainGit,
  CloneSources, CachePrestage, FirstSwitch, EnableGitops, WriteReceipt`.
- **`git2` is removed from `crates/xi-develop`.** It is libgit2, a C library,
  and it is the workspace's only current Rust git dependency. With git coming
  from the store there is no reason to also link one.
- **Installing nix is idempotent**, including on a host that has nix and no xi
  receipt, which today would be installed over.
- **An architecture gate** forbids any crate outside `crates/xi-git` from naming
  the git binary, modelled on the existing
  `no_consumer_manifest_names_a_renderer`.

### What this change does NOT do

Signature verification is not touched here beyond keeping it working. It is
currently called from exactly one place (`tick.rs:106`), which means
`require-signed = true` is inert in manual sync mode and the first adopt is
never verified at all. That is bead `xi-1h9c` and change `xi-signed-sources`,
which depends on this one: verifying an adopt needs real git at adopt time,
which is what this change provides.

## Impact

- **Affected specs:** `xi-sources-bootstrap` (the git precondition it never
  states, and the action order), `xi-sources-gitops` (the daemon's git calls).
- **Affected code, measured with test modules excluded:** 14 files, about 36
  operations, 16 distinct subcommands.

      7 rev-parse   5 remote   4 status   3 reset   3 fetch   2 diff
      2 clone       2 add      1 each of verify-commit, stash, show, merge,
                               log, init, checkout, cat-file

  `crates/xi-core/src/sources/{bootstrap,switch,repair,shadow,conflict}.rs`,
  `crates/xi-core/src/cache_match.rs`,
  `crates/xi-sources-daemon/src/{fetch,tick,control,signing}.rs`,
  `crates/xi-deploy/src/push/orchestrate.rs`, `crates/xi-flake/src/doctor.rs`,
  `crates/xi-agent/src/{context,stage}.rs`.

- **This is now a refactor, not a reimplementation.** Every call site keeps
  invoking the same git with the same arguments; only resolution and placement
  change. The draft's two highest risks are gone with it: no differential
  testing of `checkout --force` and `reset --hard` against a reimplementation,
  and no carve-out for signature verification.

- **The one genuinely new mechanism** is obtaining git during bootstrap. It is
  the only part with an unknown, and §Design states it as a measurement rather
  than a plan.

- **Deliberately out of scope: `sh` and `curl`.** `installer_script` shells out
  to `curl -sSf -L https://install.lix.systems/lix | sh -s -- install`, and the
  code comment defends it: xi "delegates the planner complexity (SELinux, WSL,
  APFS volumes, daemon units) rather than vendoring it, and a command that has
  drifted from upstream's is a command upstream will not support". That
  judgement is correct. So the honest statement of the policy is **nix, `sh` and
  `curl` are the allowed host binaries, and nothing else**, where `sh` and
  `curl` are POSIX-ubiquitous in a way git is not.

- **Still not addressed, and still a precondition of the same flow:** nothing in
  `xi-sources-bootstrap` or its research mentions `musl` or static linking, yet
  a `curl | sh` binary must run on a host xi knows nothing about. That belongs
  to that change's tasks 2.1 to 2.4, currently 0 of 29 done.
