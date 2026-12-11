# Design: xi-git-one-seam

## 1. The seam: intent, not a passthrough

The obvious shape is wrong. A crate exposing `git(repo, &["fetch", ...])` would
move the strings without moving the decisions: every caller would still be
spelling git, and the gate in §3 could not tell a real invocation from an
unrelated mention of the word.

So `crates/xi-git` exposes operations named for what xi wants, each of which is
a decision already made:

```
clone_config_repo(remote, branch, dest, Depth) -> Cloned
fetch_branch(repo, remote, branch)             -> FetchedTip
tip(repo)                                      -> Option<Sha>
tracked_remote(repo)                           -> Option<Url>
worktree_state(repo)                           -> Clean | Dirty(Vec<PathRef>)
read_at(repo, sha, path)                       -> Option<Vec<u8>>
hard_reset(repo, sha)                          -> Reset
force_branch_to(repo, branch, sha)             -> Checked
verify_tip(repo, sha, TrustRoots)              -> RootCheck
```

Three things this buys, in order of weight:

**It makes the gate expressible.** "No crate outside `crates/xi-git` names the
git binary" is a grep for a command name, which only works if there is exactly
one legitimate place for it to appear.

**It gives signature verification a home that is not the daemon.** `verify_tip`
lives in `xi-sources-daemon` today, which is why nothing else can call it and
why `require-signed` is inert in manual mode (bead `xi-1h9c`). Moving it into
the seam is a precondition for `xi-signed-sources`, and it is the one API entry
above that is not a straight port.

**It returns xi's own vocabulary.** `worktree_state` yielding
`Dirty(Vec<PathRef>)` rather than porcelain text means `xi-view` can render it.
Several call sites parse porcelain into prose locally today.

Note what is _absent_ from the risk register compared with the superseded `gix`
draft: every operation below still invokes the same git with the same arguments.
`checkout --force` and `reset --hard` are no longer dangerous rewrites requiring
differential proof; they are moved call sites.

## 2. Obtaining git at bootstrap, which is the only new mechanism

The flow is check-or-install nix, obtain-or-use git, clone, switch. Steps one,
three and four are understood. Step two is not, so it is stated as a measurement
with a preferred answer and a fallback.

### 2.1 It usually does not happen at all

On any host where xi was installed through nix, git arrives via
`toolPackages = [ pkgs.git ]` on the wrapper and resolution finds it
immediately. The obtain step is for the bare-host first run only, and
idempotency means it is skipped whenever resolution already succeeds. This is
worth stating because it decides how much the mechanism's cost matters: it is
paid once per machine, on a run that is about to build an entire system.

### 2.2 Candidates, in preference order

| # | Mechanism                                                              | Eval cost        | Reproducible           | Verdict           |
| - | ---------------------------------------------------------------------- | ---------------- | ---------------------- | ----------------- |
| a | `nix copy --from cache.nixos.org <pinned store path>`                  | **none**         | yes, pinned            | preferred         |
| b | `nix build --no-link --print-out-paths github:NixOS/nixpkgs/<rev>#git` | one nixpkgs eval | yes, pinned rev        | fallback          |
| c | `nix build ... nixpkgs#git` (registry)                                 | one nixpkgs eval | no, registry-dependent | rejected          |
| d | `nix profile install nixpkgs#git`                                      | one nixpkgs eval | no                     | rejected outright |
| e | reuse the config repo's own nixpkgs                                    | n/a              | n/a                    | circular          |

(a) is preferred because it needs no evaluation: substituting a known store path
is a download and nothing else. The cost is four platform paths stamped at
release time, which is the same mechanism `xi-sources-bootstrap` already plans
for its inline SHA-256, so the release pipeline grows one more templated field
rather than a new concept.

(c) is rejected because the registry is operator state, and depending on it
reintroduces exactly the ambient-resolution failure this change exists to
remove. (d) is rejected because installing into the operator's profile as a side
effect of bootstrap is a mutation nobody asked for and nothing reverses. (e) is
circular: reading the repo's nixpkgs needs the repo, which needs git.

### 2.3 What must be measured before (a) is committed to

- Does `nix copy --from https://cache.nixos.org <path>` work on a freshly
  installed Lix with default substituters and no extra configuration?
- Is the path stable enough to stamp? Bump nixpkgs, confirm the stamped path
  changes and the old one still substitutes, so a stale xi release keeps
  working.
- Four platforms, so four paths: `x86_64-linux`, `aarch64-linux`,
  `x86_64-darwin`, `aarch64-darwin`. Confirm against the three systems xi
  actually supports (commit 2bf7e84 gated that list; the fixture's four-system
  list disagreed with it once already).
- Closure size of git, so the operator sees a number rather than a surprise.

If (a) fails any of these, (b) is correct and costs one nixpkgs evaluation.

### 2.4 The obtained git must outlive the bootstrap

This is the subtlety the flow hides. A store path that nothing roots is
garbage-collectable. If xi substitutes git, finishes bootstrap, and the operator
later runs `nix-collect-garbage`, the gitops daemon loses its git and starts
failing on a machine that was working.

So the obtained path MUST be rooted, and there are two tiers:

- **Transient, during bootstrap:** xi creates a GC root for the obtained git so
  it survives until the first activation completes.
- **Durable, after activation:** the activated configuration declares git
  through xi's own module, which roots it as part of the system closure. That is
  the same `toolPackages` edge as §2.1, so the steady state and the bootstrap
  converge on one store path rather than two.

Where the operator's configuration does **not** enable xi's module, the
transient root must simply persist. The receipt records which case applied, so a
later reversal knows whether the root is xi's to remove.

## 3. The gate

Model on the existing `no_consumer_manifest_names_a_renderer` in
`crates/xtask/tests/bdd_architecture_edges.rs`, which greps consumer manifests
for renderer crate names and is the precedent for a textual architecture rule in
this repo.

Two rules:

- No crate outside `crates/xi-git` names the git binary.
- No manifest outside `crates/xi-git` declares a git library. This is what keeps
  `git2` from returning.

Landing the gate **before** any call site moves means every later slice is
checked as it lands, rather than audited at the end.

## 4. Resolution order, and the one honest fallback

Mirror `find_real_nix_binary`, which is the precedent the operator asked for:

1. `XI_GIT_BIN`, if it names an existing file.
2. The wrapper's declared PATH prefix, which is where `toolPackages` puts the
   store path.
3. An ambient `PATH` search, **and say so when this is the one that answered.**

Step 3 is kept because xi must work when invoked outside its wrapper, for
instance from a developer shell or a container. But an ambient git is exactly
the unreproducible case the policy is against, so it is reported rather than
silent: a diagnostic in `xi doctor`, not a failure.

Unlike nix, no `#!` rejection is needed: there is no xi git wrapper to recurse
into. Stated because its absence will otherwise look like an oversight next to
the nix resolver.

## 5. Installer choice: policy, not inspection

`declares_lix_cache(sources_dir)` scans the cloned repo for `LIX_SUBSTITUTER` to
pick `Installer::Lix`, while `ActionKind` orders `InstallNix` before
`CloneSources`. The scan can never see the repo. It is not a bug to be reordered
around; it is a capability that was never reachable.

With nix installed first by design, the choice becomes policy:

- **Lix by default**, per the operator.
- An explicit override for the other backend.
- `declares_lix_cache` **deleted**, not kept. A dead function that implies xi
  honours a repo's declaration is worse than its absence, because a reader will
  believe it.

The cost is that a repo declaring a non-default substituter gets a backend
mismatch and therefore cache misses on its first build. That is a real cost and
it is bounded: `CachePrestage` already runs after the clone and before the first
build, so the repo's substituters are configured before anything is built, which
is where cache hits are actually decided.

## 6. Idempotent install

Three states; only the first is handled today.

| State                         | Today            | Wanted                              |
| ----------------------------- | ---------------- | ----------------------------------- |
| Receipt says xi installed nix | skip             | skip                                |
| No receipt, **nix present**   | installs over it | detect, skip, record "pre-existing" |
| No receipt, no nix            | install          | install                             |

Reuse `nix_command::find_real_nix_binary` rather than writing a detector. It
already rejects `#!` scripts, which matters here: xi's own nix wrapper is a
shell script, and a naive `which nix` would find the wrapper and conclude nix is
installed when what it found was xi.

Recording _that xi did not install it_ is the half that makes reversal safe.
Uninstalling a nix xi never installed is the destructive mistake this table
exists to prevent.

## 7. Surface

`--repo <url>` implies the adopt path, and nix being absent implies the install,
which §6's detector already answers. So

    curl ... | sh -s -- --repo https://github.com/me/myrepo.git

is the whole documented surface, with the verb and the install flag retained as
escape hatches and as what `-n` prints back. This is consistent with
`xi deploy`'s existing self-description as "the one verb that replaces
`os switch`, `home switch`, `darwin switch`, `system switch`, and `push`".

One correction to carry: `xi-sources-bootstrap`'s stub tasks 2.4 and 6.2 still
say `exec xi system switch <remote-url>`. That verb no longer exists, and on a
bare host the stale spelling fails as a parse error that does not look like one:
exit 2, `--> argv:xi system switch:1:11`.
