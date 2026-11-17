# Isolation model: what a probe may touch, declared rather than assumed

This closes bead xi-fcox, which blocks task 13.4. It exists because the CLI
probe harness ran a flat loop of invocations with no isolation at all, which
was correct for the read-only set it had and could not survive a single
mutating one. Task 13.4 wants to probe beyond read-only, so the containment has
to exist before the probe does, not after.

`lab/` is untracked and excluded from the nix fileset, so the model is embedded
here rather than referenced: nothing in this document may depend on `lab/`
existing. The implementation is `lab/nix-error-dx/harness/cli_probe.sh` and its
proof is `lab/nix-error-dx/harness/cli_probe_selftest.sh`.

## Three classes, declared per probe

The probe table carries a `blast` field between the name and the arguments, so
adding a mutating probe means naming its blast radius. The runner refuses a
class it cannot contain, which makes the dangerous case a decision rather than
an accident.

| Class  | Means                                              | Containment |
| ------ | -------------------------------------------------- | ----------- |
| `ro`   | Reads only                                         | None. Runs in the caller's cwd, exactly as before. |
| `cwd`  | Writes no further than a directory and user state  | Fresh scratch cwd, 12 state paths redirected into it, 30 target and credential variables cleared, destroyed on exit. |
| `host` | Needs a system manager, a remote, or the real store | Refused. Exit 126, reason written to the capture. |

Current table: **21 `ro`**, **0 `cwd`**, **0 `host`**. The classes exist ahead
of their first use on purpose.

Exit codes the runner itself produces, distinct from the ones xi produces:

| Code | Meaning                                              |
| ---- | ---------------------------------------------------- |
| 126  | `host` class refused. Did not run.                   |
| 125  | Blast class not recognised. Did not run.             |
| 127  | Could not enter the scratch directory. Did not run.  |

## The audit, and the two categories it found

The bead required auditing every state path a command can reach rather than
assuming. The audit was a scan of `crates/*/src` for quoted environment
variable names. It was worth doing: a first pass using a narrower pattern
missed `XDG_CACHE_HOME`, because `crates/xi-core/src/dirs.rs` reads it through
an `xdg_dir(env_key, home_fallback)` helper rather than a literal `env::var`
call at the use site. A containment list built from the obvious reads would
have had a hole in it.

The scan found that confinement is not one problem but three.

**State, 12 variables, redirected into the box.** `HOME`, `GNUPGHOME`,
`XDG_CONFIG_HOME`, `XDG_STATE_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME`,
`XDG_RUNTIME_DIR`, `XI_CONFIG`, `XI_SOURCES_STATE_DIR`, `XI_OFFLINE_DB`,
`XI_EVAL_CACHE`, `XI_LOCATE_CACHE`.

Leaving `HOME` unset is not an alternative to redirecting it. `xdg_dir` in
`crates/xi-core/src/dirs.rs` falls back to `$HOME/.cache` and then to
`/tmp/xi`, so an unset `HOME` relocates the writes instead of preventing them.

**Targets, 15 variables, cleared.** `XI_FLAKE`, `XI_OS_FLAKE`,
`XI_HOME_FLAKE`, `XI_DARWIN_FLAKE`, `XI_SYSTEM_FLAKE`, `FLAKE`, `FLAKE_URL`,
`XI_FILE`, `XI_ATTRP`, `XI_REV`, `XI_SOURCES_REMOTE`, `XI_SOURCES_BRANCH`,
`XI_CACHE_URL`, `XI_INVENTORY_ROLE`, `XI_APPLIED_ORIGIN`.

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
and a VM would only add minutes per probe. This is the class that covers `xi
init`, `xi update`, `xi agent install --scope project`, and a `xi cache push`
to a `file://` cache.

The `host` class cannot be contained by redirection at all, because the thing
it mutates is the machine: a system manager generation, a bootloader entry, a
remote. No environment variable relocates that. It needs a disposable machine,
which is what `runNixOSTest` provides, and which bead xi-g0rd owns.

So the split is by ownership rather than by preference. This model is the
classification, the refusal, and the local containment. The `runNixOSTest`
fixture is a separate executor for the class this model refuses. Task 13.4 can
proceed on the `cwd` class now and stays blocked on xi-g0rd only for `host`.

## The proof, and its controls

An untested containment claim reads as a guarantee and behaves as a hope, so
the model has a self-test with **31 passing assertions** that runs against the
real script rather than a copy. Four groups, each with a control proving the
check can fail:

- **A** the 21 `ro` captures are byte-identical to captures taken by the
  pre-isolation script, which is kept frozen as `cli_probe.ro-baseline.sh`.
  Compared under a deterministic stand-in for xi, because the real xi prints
  durations and the diff would otherwise measure its clock. Control: a one-byte
  mutation makes the comparison fail.
- **B** a deliberately adversarial probe that goes looking for the real `HOME`
  and the real cwd lands entirely inside its box; all 12 state paths point into
  it; 6 poisoned target and credential values arrive cleared; the box is gone
  afterwards. Control: the same stub does write all three of its files when
  pointed at a fake home, so B tested an adversary and not a no-op.
- **C** a `host` probe exits 126 with its reason on disk, is counted as
  refused, and is not counted as a failing invocation. Control: an unrecognised
  class exits 125.
- **D** with the table written mutating-probe-first, the summary still lists
  both `ro` probes before both `cwd` probes. Control: the assertion is
  sensitive to order, so it would notice the runner honouring the table.

The self-test needs a seam to drive the `cwd` and `host` classes, which is
`XI_PROBE_TABLE`, unset in every normal run. The alternative was a second copy
of the runner inside the self-test, which would have gone on passing after the
real one changed. A containment check that cannot notice containment breaking
is worse than none.

### One finding from writing the proof

The first version of control B ran the adversarial stub with no containment at
all, to show what the assertions would have caught. It wrote two files into the
operator's real home directory on every run, and the next run detected them as
a leak. The lesson is narrow and worth keeping: **a control for a containment
check must itself be contained.** It now points at a fake home instead of a
box, which demonstrates the stub's reach without granting it. Three consecutive
runs leave the real home directory and the worktree clean.

A related inconsistency was fixed in `lab/nix-error-dx/harness/cli_claims.py`,
which counted any non-zero exit as a failing probe. That would have read a
refused `host` probe as a defect in xi. It now excludes 126, matching the
runner's own tally.
