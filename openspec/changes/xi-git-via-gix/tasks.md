# Tasks: xi-git-via-gix

Ordered so that the cheapest thing that could invalidate the change runs
first, and so that nothing destructive moves until it is proved.

## 0. Decide the carve-out (P0, blocks section 6 only)

- [ ] 0.1 Record the decision on signature verification: narrow to SSH and own
      it with `ssh-key`, keep `verify-commit` as the single documented
      shell-out, or own both formats. The proposal recommends the first two
      and argues against the third. Write the answer as
      `decision-signature-verification.md` beside this file, with the reason,
      because a later reader will otherwise assume it was never considered.

## 1. Kill the premises before building on them (P0)

Every row of design.md section 1 is a claim, not a fact. This section exists
to make the change cheap to abandon.

- [ ] 1.1 Add `gix` to the workspace and build it. Measure the closure: does
      any C library arrive? Record `cargo tree` output and a nix closure diff
      against the current xi. If a C library is unavoidable, stop: GX-003 fails
      and the change is dead in its current form.
- [ ] 1.2 Shallow clone a public repo over https with gix. This is GX-004 and
      the reason the change exists; if it does not work, nothing else matters.
- [ ] 1.3 Probe the medium-confidence reads against real repositories and
      compare with git: tip sha, blob read, log, tracked remote, and a dirty
      verdict across the six dirty shapes in design.md section 4.
- [ ] 1.4 Probe `--local` clone. If gix has no hardlink optimisation, measure
      the cost on a config-repo-sized tree and decide whether plain clone is
      acceptable. It probably is; record the number rather than the opinion.
- [ ] 1.5 Write the findings into `measurement-gix-capability.md`, including
      every claim that turned out false. The false ones are the valuable half.

## 2. The seam (P0)

- [ ] 2.1 `crates/xi-git`: the crate, with the intent-named API from design.md
      section 2. No argument passthrough, per GX-002.
- [ ] 2.2 Return types in xi's own vocabulary: a dirty verdict carrying
      `PathRef`s rather than porcelain text.
- [ ] 2.3 Back each operation so it can fall back to a resolved git binary
      independently, so section 1's low-confidence rows cannot block the rest.
- [ ] 2.4 Manifest discipline: the crate's `Cargo.toml` argued for in its own
      table, per the workspace's existing rule.

## 3. The architecture gate (P1, before any call site moves)

Landing the gate first means every later slice is checked as it lands.

- [ ] 3.1 Rule in `crates/xtask/tests/bdd_architecture_edges.rs`: no crate
      outside `crates/xi-git` names the `git` binary. Model it on the existing
      `no_consumer_manifest_names_a_renderer`.
- [ ] 3.2 The verification call site is the single named exception, per
      GX-008. Adding a second exception MUST fail.
- [ ] 3.3 Rule: no manifest declares a git library outside the seam. This is
      what keeps `git2` from coming back.

## 4. Move the reads (P1)

24 of 36 operations, and the ones already written to tolerate a missing git,
so this is the low-risk bulk.

- [ ] 4.1 `crates/xi-core/src/cache_match.rs`
- [ ] 4.2 `crates/xi-flake/src/doctor.rs`
- [ ] 4.3 `crates/xi-agent/src/{context,stage}.rs`
- [ ] 4.4 `crates/xi-core/src/sources/switch.rs`, including the two tolerant
      sites at lines 617 and 897. Their graceful degradation is now
      unreachable, so delete the dead fallbacks rather than leaving them to
      imply a condition that cannot occur.
- [ ] 4.5 `crates/xi-core/src/sources/repair.rs`
- [ ] 4.6 `crates/xi-core/src/sources/conflict.rs`, reads only. Note line 249
      is a list of subcommand names, not invocations; leave it alone.
- [ ] 4.7 `crates/xi-deploy/src/push/orchestrate.rs`
- [ ] 4.8 Delete `git2` from `crates/xi-develop/Cargo.toml` and move its usage
      onto the seam.

## 5. Move clone and fetch (P1)

- [ ] 5.1 The https clone in `crates/xi-core/src/sources/bootstrap.rs`. This
      satisfies GX-004.
- [ ] 5.2 The `--local --no-checkout` clone in `sources/shadow.rs:195`.
- [ ] 5.3 The three fetches: `shadow.rs:214`,
      `crates/xi-sources-daemon/src/fetch.rs:53`, and the third site.
- [ ] 5.4 `reset --soft` in `sources/conflict.rs:1585`, which is a ref write
      and belongs with the easy group despite its name.

## 6. Reorder bootstrap so the repo decides (P1, needs 5.1)

- [ ] 6.1 Move `CloneSources` before `InstallNix` in the action order.
- [ ] 6.2 `declares_lix_cache` now answerable at the point of use; confirm Lix
      is selected for a repo that declares the Lix substituter. GX-005.
- [ ] 6.3 Reversal order inverts; update it and test that a reversal unwinds
      in the inverse of the order applied.
- [ ] 6.4 Confirm `CachePrestage` still runs after the install and now reads a
      repo that genuinely exists.

## 7. Idempotent install (P1)

- [ ] 7.1 Detect a pre-existing nix via `nix_command::find_real_nix_binary`,
      reused rather than rewritten, so the `#!` rejection is inherited and
      xi's own wrapper is not mistaken for nix. GX-006.
- [ ] 7.2 Record in the receipt that nix was pre-existing, so reversal never
      uninstalls a nix xi did not install.
- [ ] 7.3 BDD: the three states in design.md section 6, including running
      bootstrap twice.

## 8. The destructive pair (P1, gated on proof)

Nothing here moves until 8.1 passes. If it cannot, 8.3 is the answer and that
is an acceptable outcome.

- [ ] 8.1 Differential harness: apply an operation with git and with the seam
      to two copies of a fixture, and compare HEAD, every ref, the index, and
      the worktree file set with modes. Fixture matrix per design.md section 4:
      untracked, modified, staged, deleted, file-replaced-by-directory, mode
      change, symlink.
- [ ] 8.2 Move `checkout --force -B <branch> FETCH_HEAD` (`shadow.rs:215`) and
      `reset --hard <sha>` (`xi-sources-daemon/src/fetch.rs:71`) only if 8.1
      shows equivalence. GX-007.
- [ ] 8.3 If it does not: keep both on a git binary resolved to an explicit
      path, never an ambient search. Record why in
      `measurement-gix-capability.md`. The bootstrap property survives either
      way.

## 9. Fix what this change exposes (P2)

- [ ] 9.1 `xi-sources-bootstrap` stub tasks 2.4 and 6.2 say
      `exec xi system switch <remote-url>`. That verb is gone; it is
      `xi deploy`. On a bare host the stale spelling fails as a parse error
      that does not look like one.
- [ ] 9.2 State the git precondition's removal in `xi-sources-bootstrap`'s
      spec, which currently says "git clone the remote URL" with no
      precondition at all.
- [ ] 9.3 State the allowed-host-binary policy somewhere a reader will find
      it: nix, `sh` and `curl`, and nothing else. `installer_script` shells out
      to `curl | sh` deliberately and that is not changing.

## 10. Verification (P1)

- [ ] 10.1 The bare-host test: no git, no nix, clone succeeds. This is GX-004
      and it needs the distro VM, which means it needs `xi-laj7` fixed first
      (a `kind = "distro"` check currently builds a driver and never boots the
      guest, so it cannot fail).
- [ ] 10.2 Closure assertion: no libgit2, no `git` package, no `git2` in any
      manifest. GX-003.
- [ ] 10.3 Confirm signature verification's verdicts are unchanged. GX-008.
