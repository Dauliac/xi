# Isolation model: what a probe may touch, declared rather than assumed

This closes bead xi-fcox, which blocks task 13.4. It exists because the CLI
probe harness ran a flat loop of invocations with no isolation at all, which was
correct for the read-only set it had and could not survive a single mutating
one. Task 13.4 wants to probe beyond read-only, so the containment has to exist
before the probe does, not after.

`lab/` is untracked and excluded from the nix fileset, so the model is embedded
here rather than referenced: nothing in this document may depend on `lab/`
existing. The implementation is `lab/nix-error-dx/harness/cli_probe.sh` and its
proof is `lab/nix-error-dx/harness/cli_probe_selftest.sh`.

## Three classes, declared per probe

The probe table carries a `blast` field between the name and the arguments, so
adding a mutating probe means naming its blast radius. The runner refuses a
class it cannot contain, which makes the dangerous case a decision rather than
an accident.

| Class  | Means                                               | Containment                                                                                                          |
| ------ | --------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
| `ro`   | Reads only                                          | None. Runs in the caller's cwd, exactly as before.                                                                   |
| `cwd`  | Writes no further than a directory and user state   | Fresh scratch cwd, 12 state paths redirected into it, 30 target and credential variables cleared, destroyed on exit. |
| `host` | Needs a system manager, a remote, or the real store | Refused. Exit 126, reason written to the capture.                                                                    |

Current table: **21 `ro`**, **4 `cwd`**, **0 `host`**. The `cwd` probes were
added by task 13.4, which is what this model existed to unblock. `host` is still
empty and belongs to bead xi-g0rd; its candidates are `os switch`,
`home switch`, `deploy` without `-n`, `cache posthook` and `cache retry`.

Exit codes the runner itself produces, distinct from the ones xi produces:

| Code | Meaning                                             |
| ---- | --------------------------------------------------- |
| 126  | `host` class refused. Did not run.                  |
| 125  | Blast class not recognised. Did not run.            |
| 127  | Could not enter the scratch directory. Did not run. |

## The audit, and the two categories it found

The bead required auditing every state path a command can reach rather than
assuming. The audit was a scan of `crates/*/src` for quoted environment variable
names. It was worth doing: a first pass using a narrower pattern missed
`XDG_CACHE_HOME`, because `crates/xi-core/src/dirs.rs` reads it through an
`xdg_dir(env_key, home_fallback)` helper rather than a literal `env::var` call
at the use site. A containment list built from the obvious reads would have had
a hole in it.

The scan found that confinement is not one problem but three.

**State, 12 variables, redirected into the box.** `HOME`, `GNUPGHOME`,
`XDG_CONFIG_HOME`, `XDG_STATE_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME`,
`XDG_RUNTIME_DIR`, `XI_CONFIG`, `XI_SOURCES_STATE_DIR`, `XI_OFFLINE_DB`,
`XI_EVAL_CACHE`, `XI_LOCATE_CACHE`.

Leaving `HOME` unset is not an alternative to redirecting it. `xdg_dir` in
`crates/xi-core/src/dirs.rs` falls back to `$HOME/.cache` and then to `/tmp/xi`,
so an unset `HOME` relocates the writes instead of preventing them.

**Targets, 15 variables, cleared.** `XI_FLAKE`, `XI_OS_FLAKE`, `XI_HOME_FLAKE`,
`XI_DARWIN_FLAKE`, `XI_SYSTEM_FLAKE`, `FLAKE`, `FLAKE_URL`, `XI_FILE`,
`XI_ATTRP`, `XI_REV`, `XI_SOURCES_REMOTE`, `XI_SOURCES_BRANCH`, `XI_CACHE_URL`,
`XI_INVENTORY_ROLE`, `XI_APPLIED_ORIGIN`.

This is the category a redirect-the-state-paths approach misses entirely, and
the reason the audit mattered. A scratch cwd controls where a probe writes but
not what it points at. An inherited `XI_OS_FLAKE` would aim a perfectly
contained probe at the operator's real system flake. There is no safe value for
these, so they are cleared rather than redirected.

**Credentials and confirmation bypasses, 15 variables, cleared.**
`AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `XI_SIGNING_KEY`,
`XI_GITHUB_TOKEN_FILE`, `XI_SUDO_ASKPASS`, `SUDO_ASKPASS`, `SSH_AUTH_SOCK`,
`XI_BYPASS_ROOT_CHECK`, `XI_BOOTSTRAP_NO_CONFIRM`, `XI_BOOTSTRAP_URL_OVERRIDE`,
`XI_ELEVATION_PROGRAM`, `XI_ELEVATION_STRATEGY`, `NIXOS_INSTALL_BOOTLOADER`,
`HOME_MANAGER_BACKUP_EXT`, `XI_PRESERVE_ENV`.

Cleared so a probe cannot authenticate against anything real, and so an
inherited bypass cannot turn a prompt the probe would have stopped at into a
completed action.

```
12 redirected  +  30 cleared  =  42 variables confined, 0 duplicates
```

## The ordering contract is enforced, not documented

Mutating probes are not commutative with read-only ones: anything a `cwd` probe
leaves in the real store or a shared cache is state a later `ro` probe would
measure and report as xi's behaviour. This is the same class of defect as the
self-interference recorded for task 13.1, where an auto-discovered flake
attribute changed what `nix flake show` printed and would have perturbed the
captures that read it. A measurement corrupting its own instrument.

Array order cannot carry that contract, because the next person to add a probe
appends it wherever it reads best. So the runner groups by class and runs `ro`
first, every time, whatever order the table is written in. Probes keep their
relative order within a class, which is what keeps the `ro` captures identical.
A class the runner does not recognise is neither run nor silently dropped: it
reaches the summary with exit 125.

## Why both fixtures are needed, and which owns what

The question was whether the isolation model should target the `runNixOSTest`
fixture at `nix/sources-checks.nix:696` or a lighter local one. **Both, for
different invocation classes, and neither substitutes for the other**, because
the two classes fail in different ways.

The `cwd` class is contained by redirection: the blast radius genuinely is a
directory plus user state, so pointing those at a temp directory is sufficient
and a VM would only add minutes per probe. This is the class that covers
`xi
init`, `xi update`, and `xi agent install` in both its scopes. The fourth
example this paragraph originally gave, a `xi cache push` to a `file://` cache,
does not exist; see the amendment below.

The `host` class cannot be contained by redirection at all, because the thing it
mutates is the machine: a system manager generation, a bootloader entry, a
remote. No environment variable relocates that. It needs a disposable machine,
which is what `runNixOSTest` provides, and which bead xi-g0rd owns.

So the split is by ownership rather than by preference. This model is the
classification, the refusal, and the local containment. The `runNixOSTest`
fixture is a separate executor for the class this model refuses. Task 13.4 can
proceed on the `cwd` class now and stays blocked on xi-g0rd only for `host`.

## The proof, and its controls

An untested containment claim reads as a guarantee and behaves as a hope, so the
model has a self-test with **42 passing assertions** that runs against the real
script rather than a copy. Six groups, four of them with a separate control
proving the check can fail, and two whose assertions are themselves paired
positive and negative cases:

- **A** the 21 `ro` captures are byte-identical to captures taken by the
  pre-isolation script, which is kept frozen as `cli_probe.ro-baseline.sh`. The
  `ro` names are read out of the live probe table, so adding a probe cannot
  quietly shrink what this compares. Compared under a deterministic stand-in for
  xi, because the real xi prints durations and the diff would otherwise measure
  its clock. Control: a one-byte mutation makes the comparison fail.
- **B** a deliberately adversarial probe that goes looking for the real `HOME`
  and the real cwd lands entirely inside its box; all 12 state paths point into
  it; 6 poisoned target and credential values arrive cleared; the box is gone
  afterwards. Control: the same stub does write all three of its files when
  pointed at a fake home, so B tested an adversary and not a no-op.
- **C** a `host` probe exits 126 with its reason on disk, is counted as refused,
  and is not counted as a failing invocation. Control: an unrecognised class
  exits 125.
- **D** with the table written mutating-probe-first, the summary still lists
  both `ro` probes before both `cwd` probes. Control: the assertion is sensitive
  to order, so it would notice the runner honouring the table.

The self-test needs a seam to drive the `cwd` and `host` classes, which is
`XI_PROBE_TABLE`, unset in every normal run. The alternative was a second copy
of the runner inside the self-test, which would have gone on passing after the
real one changed. A containment check that cannot notice containment breaking is
worse than none.

### One finding from writing the proof

The first version of control B ran the adversarial stub with no containment at
all, to show what the assertions would have caught. It wrote two files into the
operator's real home directory on every run, and the next run detected them as a
leak. The lesson is narrow and worth keeping: **a control for a containment
check must itself be contained.** It now points at a fake home instead of a box,
which demonstrates the stub's reach without granting it. Three consecutive runs
leave the real home directory and the worktree clean.

A related inconsistency was fixed in `lab/nix-error-dx/harness/cli_claims.py`,
which counted any non-zero exit as a failing probe. That would have read a
refused `host` probe as a defect in xi. It now excludes 126, matching the
runner's own tally.

## Amendment, 2026-11-17: what the first four cwd probes corrected

Task 13.4 used this model to add the first probes beyond read-only. Four claims
above did not survive contact, and they are corrected here rather than worked
around.

**`xi cache push` does not exist.** The paragraph on the `cwd` class offered it
as an example, inherited from the bead text. `xi cache` has five subcommands:
`status`, `retry`, `clear`, `doctor`, `posthook`. There is no direct push-a-path
verb. The two that do push are both `host`, not `cwd`: `cache posthook`
registers xi as the Nix daemon's `post-build-hook`, which rewires the machine,
and `cache retry` drains the queue to configured remotes. So the example was
wrong about the command and about the class.

Related, and worth recording because the error surface is what this change is
about: `xi cache push` fails with a remedy suggesting `xi posthook push`, which
is also not a command. Filed separately.

**`xi init` reaches the network.** It fetches `github:NixOS/templates` and
writes nix's own fetcher and eval caches. The redirection holds, and those
caches landed inside the box rather than in the real `~/.cache`, which is
independent evidence that the `XDG_CACHE_HOME` leg of the audit was load
bearing. But the `cwd` class is contained on disk, not hermetic: a probe here
can fail for want of a network rather than for anything about xi.

**`cwd` captures are not byte-comparable across runs.** A `cwd` capture embeds
its box path, which is a fresh `mktemp` name every time. The `ro` corpus can be
diffed against a baseline; this set cannot, and assertion A in the self-test was
narrowed to the `ro` names, read out of the live table, for exactly this reason.

**An empty `HOME` is unsafe for a second, independent reason.** The note above
derives it from `xdg_dir` falling back to `/tmp/xi`. The `directories` crate
reaches the real home by a different route: `dirs-sys` 0.4.1 `home_dir()` reads
`$HOME`, and when it is empty falls back to `getpwuid`, which no environment
variable can redirect. Since `InstallScope::User` resolves through
`base_dirs.home_dir()`, an empty `HOME` would have sent the install straight
into the operator's real dotfiles. `HOME` must point somewhere, not nowhere.

### The containment, demonstrated rather than argued

`xi agent install` on its **default** scope is the invocation that proves the
model or exposes it. Measured through the harness, with the real binary:

```
envelope scope          : user          <- the default, not a safe override
entries                 : 10
action "wrote"          : 10            <- it did its whole job
paths under real $HOME  : 0
real ~/.claude          : 25493 files before, 25493 after
real ~/.codex           : absent before, absent after
repo working tree       : unchanged
```

The `~/.codex` line is the sharpest of these. It did not exist before the probe
and does not exist after, and an uncontained install creates it. Both halves
matter: a probe that silently failed would pass "touched nothing real"
perfectly, so the self-test asserts all ten files were written inside the box
before it asserts none were written outside it.

### One harness defect found while measuring

The leak check read `.err` only, so it could not see a crate path printed to
stdout. Once such a check reports zero it keeps reporting zero through exactly
the regression it exists to catch. It now greps both streams. Measured at the
time of the change: zero crate paths on either stream across all 25 probes, so
widening it did not change the count, it stopped the count from being able to
lie.

That zero is itself a change. The recorded claim was 7 leaking probes; the
re-measurement at the integration tip finds 0 on the same 21 read-only surfaces,
which is the SC-ODS-015 target met there. It is not an effect of task 13.4, and
the error surfaces still print real errors with real remedies, so it is a
genuine improvement from the merged rendering work rather than output going
quiet.

### Two ways the measurement nearly lied, both found by re-running it

**The leak detector was narrowed into uselessness, and that looked like
success.** Widening the check to stdout produced a false positive:
`xi agent
stage` prints git working-tree status as its payload, so a source path
appears on its stdout as data rather than as a diagnostic. The fix was to
require the line number, because a source location carries `:<line>` and a file
listing does not. That fix then reported **zero leaks against a corpus known to
hold seven**, because the reporter colourises the path and the raw bytes are
`auth.rs<ESC>[0m:16`, so `.rs:` is never adjacent. The pattern now runs on
ANSI-stripped text.

Both failure modes print the same line: `leaking xi's source : 0`. It is
indistinguishable from the surfaces being genuinely clean. So the pre-13.4
captures are kept as `logs/_cli.pre-13.4` and the self-test asserts the pattern
still finds all seven of them, reads that pattern out of `cli_probe.sh` rather
than restating it, and checks both that a bare path is ignored and a real
location is caught.

**A canary that counted too much would have reported a breach that never
happened.** The first version of assertion E counted every file under the real
`~/.claude`. On this machine `~/.claude/projects` holds roughly twelve thousand
files that the operator's coding agent writes continuously, so the count moved
between runs for reasons having nothing to do with xi. Counting more looked more
thorough and was strictly worse. The canary now counts `~/.claude/skills/xi-*`,
which is exactly what the install creates, and asserts that count is zero so
that it would notice one appearing.

The general shape of both: a check is only as good as its demonstrated ability
to fail, and "more" is not the same as "sharper".

### Correct cwd matters, and the header already said so

The sweep that produced these numbers must run from a directory that is a flake,
which the script header states. Run from `lab/nix-error-dx` instead, two `ro`
rows change: `doctor` moves from exit 0 to exit 1, and `agent stage` reports the
other worktree's modified files, because `lab/` is a symlink into the
integration lane. Neither is an xi defect and both would have been recorded as
one. The canonical corpus is regenerated from the repo root.
