# Tasks: xi-git-one-seam

Ordered so the one unknown is measured first and the gate lands before any call
site moves.

## 1. Measure the one new mechanism (P0)

Everything else here is a refactor with known behaviour. This section is the
only part that can fail in a way that changes the design.

- [ ] 1.1 Does `nix copy --from https://cache.nixos.org <store path>` work on a
      freshly installed Lix with default substituters and no extra config, with
      no evaluation? This is design.md §2.2 option (a), the preferred one.
- [ ] 1.2 Stability: bump nixpkgs, confirm the stamped path changes AND that
      the previous path still substitutes, so a stale xi release keeps working.
- [ ] 1.3 One path per supported system. Confirm the list against the three
      systems xi actually supports, not four: commit 2bf7e84 gated that list
      and `tests/flake-module`'s own list disagreed with it once already.
- [ ] 1.4 Record git's closure size, so the operator gets a number rather than
      a surprise.
- [ ] 1.5 If any of 1.1 to 1.3 fails, fall back to design.md §2.2 option (b),
      a pinned `github:NixOS/nixpkgs/<rev>#git`, and record why. One nixpkgs
      evaluation is an acceptable cost; an unpinned registry lookup is not.
- [ ] 1.6 Write it up as `measurement-obtaining-git.md`, including the options
      that failed.

## 2. The seam (P0)

- [ ] 2.1 `crates/xi-git`, with the intent-named API from design.md §1. No
      argument passthrough, per GS-002.
- [ ] 2.2 Resolution order per GS-003: override variable, then xi's declared
      tool paths, then an ambient search that is reportable. No `#!` rejection
      is needed and the reason is worth a comment, since its absence will look
      like an oversight beside `find_real_nix_binary`.
- [ ] 2.3 Return types in xi's vocabulary: a dirty verdict carrying `PathRef`s,
      not porcelain text.
- [ ] 2.4 Manifest discipline: the crate's `Cargo.toml` argued for in its own
      table, per the workspace rule.

## 3. The gate, before any call site moves (P0)

- [ ] 3.1 Rule: no crate outside `crates/xi-git` names the git binary. Model on
      `no_consumer_manifest_names_a_renderer` in
      `crates/xtask/tests/bdd_architecture_edges.rs`.
- [ ] 3.2 Rule: no manifest outside the seam declares a git library. This is
      what keeps `git2` from returning.
- [ ] 3.3 Both rules must fail on a deliberately introduced violation. A gate
      nobody has seen fail is a gate nobody knows works.

## 4. Declare git in xi's packaging (P1)

- [ ] 4.1 Pass `toolPackages = [ pkgs.git ]` from the places that build the
      wrapper. The parameter already exists in
      `modules/shared/lib/wrapper.nix` with zero callers. GS-004.
- [ ] 4.2 Measure the closure delta on a packaged xi. Commit 2067c95 exists
      because `nix-fast-build` sat in every xi's closure for a tool nothing
      invoked, so the precedent for caring is in the history.
- [ ] 4.3 Confirm an installed xi resolves git without an ambient search.

## 5. Move the call sites (P1)

Pure refactor: same binary, same arguments, different resolution and placement.

- [ ] 5.1 `crates/xi-core/src/cache_match.rs`
- [ ] 5.2 `crates/xi-flake/src/doctor.rs`
- [ ] 5.3 `crates/xi-agent/src/{context,stage}.rs`
- [ ] 5.4 `crates/xi-core/src/sources/switch.rs`. Its two tolerant sites (617
      returns false on any error, 897 gates on `.git` being a directory) now
      sit behind a resolver that reports instead of degrading silently; decide
      per site whether the fallback is still meaningful or is dead code
      implying a condition that cannot occur.
- [ ] 5.5 `crates/xi-core/src/sources/repair.rs`
- [ ] 5.6 `crates/xi-core/src/sources/shadow.rs`, including
      `clone --local --no-checkout` and the `checkout --force -B` at line 215.
- [ ] 5.7 `crates/xi-core/src/sources/conflict.rs`. Leave line 249 alone: it is
      a list of subcommand names used to recognise an in-progress git
      operation, not an invocation, and a careless sweep will "fix" it.
- [ ] 5.8 `crates/xi-sources-daemon/src/{fetch,tick,control}.rs`, including
      `reset --hard` at `fetch.rs:71`.
- [ ] 5.9 `crates/xi-deploy/src/push/orchestrate.rs`
- [ ] 5.10 `crates/xi-core/src/sources/bootstrap.rs`, the https clone.
- [ ] 5.11 Delete `git2` from `crates/xi-develop/Cargo.toml` and move its usage
      onto the seam. GS-001.

## 6. Move verification into the seam (P1)

- [ ] 6.1 Move `verify_tip` and its two trust-root checks from
      `crates/xi-sources-daemon/src/signing.rs` into `crates/xi-git`, keeping
      the delegation to `verify-commit` exactly as it is. GS-009.
- [ ] 6.2 Keep the scratch `GNUPGHOME` per verification. Its point is that the
      trust root is exactly the configured file and never the operator's
      keyring, and losing that in a move would silently widen trust.
- [ ] 6.3 Keep `%G?` used only after `verify-commit` has failed, to distinguish
      "no signature" from "bad signature". Using it as the acceptance check is
      the trap: for SSH it does not reflect whether the signer is a listed
      principal.
- [ ] 6.4 The existing tests move with it unchanged, including
      `a_signature_from_an_untrusted_key_is_refused_as_signature_invalid`,
      which is the one that would catch the trap in 6.3.
- [ ] 6.5 This task does NOT change when verification happens. Generalizing it
      is `xi-signed-sources`.

## 7. Bootstrap flow and ordering (P1)

- [ ] 7.1 New `ObtainGit` action between `InstallNix` and `CloneSources`.
      GS-005.
- [ ] 7.2 Skip it when resolution already finds a git. GS-005, second scenario.
- [ ] 7.3 Root the obtained path so it survives garbage collection, and record
      in the receipt whether the root is xi's to remove. GS-006.
- [ ] 7.4 Hand rooting over to the activated configuration when it declares
      xi's module, so bootstrap and steady state converge on one store path.
- [ ] 7.5 Reversal removes only what xi rooted.

## 8. Installer policy (P1)

- [ ] 8.1 Default to Lix unconditionally. GS-007.
- [ ] 8.2 An explicit override for the other backend.
- [ ] 8.3 Delete `declares_lix_cache` and `LIX_SUBSTITUTER`'s use as a
      selector. The capability was never reachable, and leaving the function
      implies xi honours a repository's declaration.
- [ ] 8.4 Confirm `CachePrestage` still runs after the clone and before the
      first build, which is where cache hits are actually decided and what
      bounds the cost of 8.1.

## 9. Idempotent install (P1)

- [ ] 9.1 Detect a pre-existing nix with `nix_command::find_real_nix_binary`,
      reused rather than rewritten so the `#!` rejection is inherited and xi's
      own wrapper is not mistaken for nix. GS-008.
- [ ] 9.2 Record "pre-existing" in the receipt, so reversal never uninstalls a
      nix xi did not install.
- [ ] 9.3 BDD for the three states in design.md §6, including a second run.

## 10. Fix what this change exposes (P2)

- [ ] 10.1 `xi-sources-bootstrap` tasks 2.4 and 6.2 say
      `exec xi system switch <remote-url>`. That verb is gone; it is
      `xi deploy`. On a bare host the stale spelling fails as a parse error
      that does not look like one.
- [ ] 10.2 State the git precondition in `xi-sources-bootstrap`'s spec, which
      today says "git clone the remote URL" with no precondition at all.
- [ ] 10.3 Write the allowed-host-binary policy where a reader will find it:
      nix, `sh` and `curl`, and nothing else. `installer_script` shells out to
      `curl | sh` deliberately and that is not changing.

## 11. Verification (P1)

- [ ] 11.1 The bare-host test: no nix, no git, bootstrap succeeds and the clone
      used a store git. GS-005. Needs the distro VM, so it needs `xi-laj7`
      fixed first, since a `kind = "distro"` check currently builds a driver
      and never boots the guest.
- [ ] 11.2 Assert no manifest declares a git library and no crate outside the
      seam names the binary. GS-001.
- [ ] 11.3 Garbage-collect after a bootstrap and confirm git survives. GS-006.
- [ ] 11.4 Signature verdicts unchanged after the move. GS-009.
