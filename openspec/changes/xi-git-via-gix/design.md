# Design: xi-git-via-gix

## 1. What is unverified, and must be measured first

This design is written from a complete census of xi's own git usage, which was
measured. It is **not** written from a verified account of `gix`'s capabilities,
which was not: the capability claims below are the author's prior and every one
of them is a task-1 measurement, not a premise to build on.

State them falsifiably so they can be killed cheaply:

| Claim about `gix` | Confidence | How to kill it |
| --- | --- | --- |
| Shallow clone over https works | high | clone a public repo at `--depth=1` |
| `--local` clone works | medium | clone a path, compare object count |
| Fetch a single branch, no tags | high | fetch, compare refs with git |
| Read tip sha, read a blob, log | high | compare against `rev-parse`/`cat-file` |
| Report a dirty worktree | medium | dirty a tree 6 ways, compare verdicts |
| `reset --soft` (move a ref) | high | compare HEAD and index after |
| **Force checkout, `-B <branch>` from FETCH_HEAD** | **low** | §4 |
| **`reset --hard`** | **low** | §4 |
| Verify a commit signature | **known false** | see proposal, the carve-out |
| No C library in the closure | medium | `cargo tree`, then a nix closure diff |

If a high-confidence claim turns out false, this change shrinks to the
bootstrap subset and the rest keeps shelling out through a resolved path. That
fallback is deliberately cheap to take.

## 2. The seam: intent, not a passthrough

The obvious shape is wrong. A crate exposing `git(repo, &["fetch", ...])` would
move the strings without moving the decisions, and every caller would still be
spelling git. The gate could not then tell a real git invocation from a
comment.

So `crates/xi-git` exposes operations named for what xi wants, each of which is
a *decision already made*:

```
clone_config_repo(remote, branch, dest, Depth) -> Cloned
fetch_branch(repo, remote, branch)             -> FetchedTip
tip(repo)                                      -> Option<Sha>
tip_of(repo, refname)                           -> Option<Sha>
tracked_remote(repo)                            -> Option<Url>
worktree_state(repo)                            -> Clean | Dirty(Vec<PathRef>)
read_at(repo, sha, path)                        -> Option<Vec<u8>>
hard_reset(repo, sha)                           -> Reset        // §4
force_branch_to(repo, branch, sha)              -> Checked      // §4
```

Three properties this buys, in order of how much they matter:

**It makes the gate expressible.** A rule "no crate outside `crates/xi-git`
names the git binary" is a grep for `"git"` as a command. With a passthrough
API the string would be absent while the coupling remained. This mirrors the
existing `no_consumer_manifest_names_a_renderer` rule in
`crates/xtask/tests/bdd_architecture_edges.rs`.

**It makes the fallback possible.** Each operation can be backed by gix or by a
resolved git binary independently, behind the same signature. So §1's
low-confidence rows do not block the high-confidence ones, and the change can
land in slices rather than as one flip.

**It returns xi's own vocabulary.** `worktree_state` returning
`Dirty(Vec<PathRef>)` rather than a string means `xi-view` can render it;
today several call sites parse porcelain output into prose locally. `PathRef`
already exists in `xi-view` and already carries what kind of path it is.

## 3. The translation table

Measured census, test modules excluded. Grouped by what the operation *is*,
because that, not the subcommand name, is what decides difficulty.

### Reads, 24 of 36 operations

`rev-parse` (7), `remote` (5), `status` (4), `diff` (2), `log` (1), `show` (1),
`cat-file` (1), `stash list` (1, read-only), plus `init` (1) and `add` (2)
which are index writes with no worktree effect.

These are the whole of `cache_match.rs`, `xi-flake/src/doctor.rs`,
`xi-agent/src/{context,stage}.rs`, and most of `sources/switch.rs` and
`sources/repair.rs`. They are also the ones already written to tolerate a
missing git: `sources/switch.rs:617` returns `false` on any error, and
`sources/switch.rs:897` is gated on `.git` being a directory. So moving them is
low-risk by construction, and it removes a process spawn from the prompt and
status hot path, which is a side benefit worth having but not a reason.

### Network, 5 operations

`clone` (2: one https in `bootstrap.rs`, one `--local --no-checkout` in
`shadow.rs:195`), `fetch` (3: `shadow.rs:214`, `xi-sources-daemon/fetch.rs:53`,
one more).

The https clone is the bootstrap-critical one and the reason this change
exists. The `--local` clone is an optimisation git implements with hardlinks;
if gix does not, a plain clone of a local path is correct but slower, and
`shadow.rs` clones a config repo, not a monorepo, so the cost is bounded. Worth
measuring, not worth blocking on.

### Worktree mutation, 2 operations, and this is where the risk lives

See §4.

### Signature verification, 1 operation

Out of scope until the proposal's carve-out is decided.

### A non-operation worth noting

`sources/conflict.rs:249` is `&["pull", "merge", "rebase", "fetch",
"cherry-pick", "am"]`, which reads like six hard operations and is not: it is a
list of subcommand *names*, used to recognise an in-progress git operation.
Nothing invokes merge or rebase. This is recorded because the naive census
counts it as six and badly overstates the work.

## 4. The two operations that can lose operator data

```
sources/shadow.rs:215            checkout --quiet --force -B <branch> FETCH_HEAD
xi-sources-daemon/fetch.rs:71    reset --quiet --hard <sha>
```

Both destroy local state deliberately. A gix translation that differs subtly
does not fail a test, it eats an operator's uncommitted work, and it does so in
the gitops daemon where nobody is watching. They get a different standard of
evidence from everything else:

- **Differential testing against real git, not assertion against expectation.**
  Build a repository fixture, apply the operation with git and with gix into two
  copies, and compare the full resulting state: HEAD, every ref, the index, the
  worktree file set with modes, and the object database reachable from HEAD.
  Equality of those is the contract. Anything less tests what the author thought
  the operation does.
- **The cases that matter are the dirty ones.** A clean tree is the easy half.
  The fixture matrix must include: an untracked file, a modified tracked file, a
  staged change, a deleted tracked file, a file replaced by a directory, a mode
  change, and a symlink. These are where `--force` and `--hard` differ from each
  other and from the obvious implementation.
- **If equivalence cannot be demonstrated, these two keep shelling out.** That
  is an acceptable outcome, not a failure of the change: they run post-bootstrap
  where nix exists, so a resolved store path satisfies the policy for them. The
  bootstrap property is preserved either way.

## 5. Ordering: `CloneSources` before `InstallNix`

Today `ActionKind` is `CheckPreflight, InstallNix, CloneSources,
CachePrestage, FirstSwitch, EnableGitops, WriteReceipt`, and
`declares_lix_cache(sources_dir)` scans the cloned repo to choose the
installer. The repo is not there yet when the choice is made.

With an in-process clone the order becomes `CheckPreflight, CloneSources,
InstallNix, ...`, and the choice is answerable. Consequences to handle rather
than discover:

- **The receipt's reversal order inverts.** `Receipt` records applied actions
  and reverses them; a clone that now precedes the install must be removable
  after the install is removed. The existing per-backend reversal commands are
  unaffected, but the sequence is not.
- **`CachePrestage` is unmoved and still after the install.** It configures
  substituters before the first build, which needs nix. It reads the cloned
  repo, which it now can, more honestly than before.
- **Preflight gains a reason to exist.** Checking "not already xi-managed"
  before cloning anything is cheaper than after.
- **A clone into a sources dir under `/var/lib` still needs that directory.**
  This change does not fix `xi-q8ba`; it moves the failure earlier and makes it
  reachable without nix, which arguably makes `xi-q8ba` more urgent rather than
  less.

## 6. Idempotent `--install-nix`

The operator asked for idempotency. Most of it exists: `Receipt`,
`applied(ActionKind)`, and `nix_installed_by` already record whether xi
installed nix and with which backend. What is missing is the case the receipt
cannot answer.

Three states, and only the first is handled today:

| State | Today | Wanted |
| --- | --- | --- |
| Receipt says xi installed nix | skip | skip |
| No receipt, **nix present** | would install over it | detect and skip, record "pre-existing" |
| No receipt, no nix | install | install |

The detector already exists and should be reused rather than written:
`nix_command::find_real_nix_binary`. Reusing it also inherits its `#!`
rejection, which matters here because xi's own nix wrapper is a shell script
and a naive `which nix` would find the wrapper and conclude nix is installed
when it is xi.

Recording *that xi did not install it* is the half that makes reversal safe:
uninstalling a nix xi never installed is the destructive mistake this table
exists to prevent.

## 7. Surface

The operator asked whether `deploy` and `--install-nix` can be hidden. They
can, by implication rather than by hiding:

- `--repo <url>` implies the adopt path, so the verb is inferable.
- nix absent on the host implies `--install-nix`, which §6's detector already
  answers.

So `curl ... | sh -s -- --repo https://github.com/me/myrepo.git` is the whole
documented surface, with the explicit verb and flag retained as escape hatches
and as what `-n` prints back. Note `xi deploy` already describes itself as "the
one verb that replaces `os switch`, `home switch`, `darwin switch`,
`system switch`, and `push`", so the implication is consistent with its
existing framing.

One correction this change should carry: `xi-sources-bootstrap`'s stub tasks
(2.4, 6.2) still say `exec xi system switch <remote-url>`. That verb no longer
exists. On a bare host the stale spelling fails as a parse error that does not
look like one: exit 2, `--> argv:xi system switch:1:11`.
