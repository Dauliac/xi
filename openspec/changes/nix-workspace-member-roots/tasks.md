# Tasks: nix-workspace-member-roots

Live state in beads under `change:nix-workspace-member-roots`.

## 1. Specification (P0)

- [x] 1.1 Land `specs/nix-workspace-member-roots/spec.md`.
- [x] 1.2 Record in the spec that package name and directory basename are
      different identities, since the whole change turns on that distinction.

## 2. Member model (P0)

- [x] 2.1 Replace `cratesDir` (`nix/crane.nix:22-26`) with `memberRoots`: the
      parent directory of each glob entry in `cargoToml.workspace.members`, plus
      any literal (non-glob) entry taken as a member path directly.
- [x] 2.2 Build `memberPaths`: a `packageName -> path` attrset. For each root,
      `readDir`, keep directories containing a `Cargo.toml`, `fromTOML` it, read
      `package.name`. Skip directories with no manifest rather than assuming
      membership.
- [x] 2.3 Honour `cargoToml.workspace.exclude` when present, by path prefix,
      matching Cargo's own semantics.
- [x] 2.4 Fail evaluation with a named error when two members resolve to the
      same `package.name`, rather than letting one silently win the attrset.

## 3. Use sites (P0)

- [x] 3.1 `discoveredDeps` (`crane.nix:28-45`): read each manifest from
      `memberPaths.${name}` and keep deps whose name is in
      `builtins.attrNames memberPaths`. The comparison becomes package name
      against package name, which is what it was always meant to be.
- [x] 3.2 `mkMemberSrc` (`crane.nix:91-142`): `memberFilesets` and `mkStubs`
      index `memberPaths` instead of concatenating `cratesDir`.
- [x] 3.3 `fullSrc` (`crane.nix:145-159`): union `memberRoots` instead of the
      single `cratesDir`.
- [x] 3.4 Confirm `binaryCrate` and `excludeCrates` (`nix/workspace.nix:10-11`)
      still resolve - both are package names already (`xi`, `xtask`), so they
      should need no change. Verify rather than assume.

## 4. Build graph (P1)

- [x] 4.1 Verify `topoSort` orders `xi-design-primitive` -> `xi-design-semantic`
      -> `xi-design-component` -> consumers, by evaluating
      `nix eval .#_xi.libMembers` or the equivalent debug attr.
- [x] 4.2 Verify each design-system member gets its own `cargoBuild` derivation
      and that `artifactProvider` picks a sensible provider for it.
- [x] 4.3 Confirm `xiBinaryArtifacts = builtMembers.${lastMember}` still names
      the right terminal member once three crates joined the sort.

## 5. Parity check (P1)

- [x] 5.1 Add a check to `nix/checks.nix` comparing declared member roots
      against staged member roots, both derived from `Cargo.toml`. A literal
      list on either side defeats the purpose and must not be introduced.
- [x] 5.2 State in the check's comment which failure it exists to catch (a
      member root added to Cargo and not to the fileset), following the
      `docs-nav` check's precedent of naming the half that actually cost
      something.

## 6. Verification (P0)

- [x] 6.1 `nix build -L --no-link` succeeds from a clean store path. MEASURED
      GREEN. Two earlier passes recorded this as open on a condition of the
      working tree rather than of this change: three source files were declared
      by tracked code and were themselves untracked, so the flake's git fetcher
      staged each declaration without its module and the final `xi` derivation
      died with `error[E0583]`.

      | untracked file | tracked declaration |
      | --- | --- |
      | `crates/nix-facts/src/closure_size.rs` | `crates/nix-facts/src/lib.rs:235` |
      | `crates/nix-facts/src/invocation.rs` | `crates/nix-facts/src/lib.rs:238` |
      | `crates/xi-flake/src/flake_lib_view.rs` | `crates/xi-flake/src/lib.rs:6` |

      Those files - twelve in total across three other in-flight changes - are
      now `git add -N`-ed, which is enough for the fetcher to stage them, and
      the gate passes. The rule the next person needs: a `.rs` file added to
      this worktree MUST be `git add -N`-ed or every subsequent `nix build`
      fails with `E0583` on a module the developer can see in their tree. A
      `just check` guard for the class is filed as bead `xi-w1ie`.

      That no edit under `nix/` could have fixed it was measured rather than
      argued, and the measurement is what makes the diagnosis reusable. The
      staged source was compared against the working tree in both directions:
      all 1026 staged files were byte-identical to their worktree copies, and
      of the 1027 tracked paths under the staged entries exactly one was
      absent - `crates/xi-fact-store/tests/bdd_memo_tier.rs`, which the working
      tree deleted and the fetcher correctly honoured. `nix/crane.nix` reads
      the tree through `cfg.workspace.root = ../Cargo.toml`
      (`nix/workspace.nix:9`), a path literal resolving inside the store copy
      Nix already made, so every `readDir`, `pathExists` and fileset path in
      the module sees the git-filtered tree and nothing else. A fileset cannot
      stage a file its source does not contain.

      What the gate establishes for this change: `xi-deps` builds to
      completion where it previously died at manifest load, all three of
      `/build/source/design-system/{primitive,semantic,component}` are staged
      and compiled in the sandbox, and the per-member derivations realise with
      `cargo build --release -p <package.name>`.

      Running the gate at all needs `"$XI_NIX_BIN"`: the devshell puts a `nix`
      shim first on `PATH` that execs `./target/debug/xi nix "$@"`, which turns
      this gate into `xi build -L --no-link` and exits 2 on "-L is not a flag
      this command takes". Two runs were lost to it before
      `openspec/project.md` was taught to say so. `just workflows-sync` calls
      bare `nix build` and is hostage to the same shim.
- [ ] 6.2 `nix flake check` evaluates, including the new parity check. STILL
      PARTIAL, and deliberately no longer load-bearing. The check is listed by
      `nix eval` over `.#checks.<system>`, and
      `nix build .#checks.<system>.member-roots` exits 0. The whole-flake
      command itself exits 1 inside the **docs partition**, on a store path it
      wants realised and that is absent here (`... -docs is not valid`, raised
      from `partitions.docs.extraInputs`). Nothing this change edits is reached
      from there, and `legacyPackages` evaluates on its own.

      This task was written assuming `nix flake check` is how the new check
      reaches CI. It is not, and `nix/github-actions.nix:183-186` already said
      so in as many words: no workflow runs `nix flake check`, so an attribute
      in `checks` that nothing invokes is not a gate. Task 8.1 wires
      `member-roots` into a workflow instead; this task stays open as a report
      on the docs partition and is not a prerequisite for the gate.
- [ ] 6.3 `nix develop --command cargo test` still passes, to confirm nothing in
      the member model changed what cargo sees locally. STILL OPEN: exits 101
      compiling TEST targets of `nix-facts` and `xi-fact-store`, on API drift in
      unrelated in-flight work (`E0004` on `nix_facts::Error::Absent`, `E0053`
      on `decode`, `E0277`/`E0599` on `NoAnswer`). This change edits no `.rs`
      file. `just check`'s `cargo check`, `clippy`, `cargo fmt` and `taplo` all
      pass on the same tree, because none of them compiles test targets.
- [x] 6.4a Negative half. The procedure first written here - "temporarily add a
      member root to `Cargo.toml` without touching Nix, confirm the parity check
      fails and the build does not" - cannot fail the check once the member set
      is fully derived, and the spec says so: "A newly added member root needs
      no second declaration ... THEN the build succeeds". A check that failed
      there would be asserting the bug. The negative test that does bite is the
      regression the check exists to catch, so it runs in that direction: pin
      `fullSrc`'s union back to a literal `crates` root, leave `Cargo.toml`
      alone, and confirm the check fails and names `design-system/`. Measured:
      it does, and it also lists the three member manifests the stage dropped.
      Re-measured generically under task 8.2 against synthetic source trees,
      where a declared-but-absent root `tools/*` is named and exits 1.
- [x] 6.4b Positive half: add a third member root and confirm the member set
      grows with no edit under `nix/`. Previously ticked and NOT measured - the
      log it pointed at, `/tmp/xi-p8v7-negative-newroot.log`, held only a SQLite
      `disk I/O error`. Now measured, and the procedure is recorded because the
      first attempt at it failed on the environment rather than on the code:

      `tools/demo-member/{Cargo.toml,src/lib.rs}` was created declaring
      `package.name = "xi-demo-member"`, `"tools/*"` appended to
      `workspace.members`, and both new files `git add -N`-ed - without which
      the flake's git fetcher excludes them and `builtins.readDir` throws on a
      root that is in the manifest and not in the store copy (the same
      mechanism as task 6.1). No file under `nix/` was edited, verified by
      `sha256sum -c` on `nix/crane.nix` and `nix/checks.nix` across the run.

      Result: `nix build .#checks.x86_64-linux.member-roots` exits 0 printing
      "Cargo.toml declares 30 workspace member(s) under crates, design-system,
      tools", and `nix derivation show` reports
      `_xi.memberRelPaths` at 30 entries including `tools/demo-member`. The
      member set followed the manifest with no second declaration, which is the
      scenario at `specs/nix-workspace-member-roots/spec.md:18-23`. Reverted:
      `Cargo.toml` restored byte-identical by `sha256sum`, `tools/` removed,
      index entries dropped.

      This half does NOT establish that the new member also builds - it would
      need a `Cargo.lock` entry, and adding one to a worktree carrying another
      change's lock edits is not a cost this task is worth. What it establishes
      is discovery and staging, which is what the requirement claims. The build
      half is covered for a real added root by task 6.1, where the three
      `design-system` members reached the sandbox and compiled.

## 7. Documentation (P2)

- [x] 7.1 Correct `openspec/project.md`'s workspace tree: add `design-system/`
      with its three tiers and the seven `crates/*` members it omits.
- [x] 7.2 Note in `nix/crane.nix`'s header comment that the member identity is
      the package name and the path is carried beside it, so the next person
      does not reintroduce basename keying.

## 8. Rejection repair (P0)

Two of three adversarial review lenses rejected this change after `nix build`
went green. The member model was confirmed correct; four defects were in the
change's own new code.

- [x] 8.1 Wire `member-roots` into an automated gate. It was a key in the
      `checks` attrset and no workflow invoked it, which reproduced the
      unconsumed-producer failure inside the change written to fix it -
      `nix/github-actions.nix:183-186` states the standard verbatim: "A check
      nothing invokes is not a gate." `nix/github-actions.nix` gained
      `workflows.workspace-members`, triggered on `Cargo.toml`, `Cargo.lock`,
      `crates/**/Cargo.toml`, `design-system/**/Cargo.toml`, `nix/**`,
      `flake.nix`, `flake.lock` and its own YAML, plus `push` to `main`.
      Regenerated with `just workflows-sync`; the invocation is at
      `.github/workflows/workspace-members.yml:14`. Nothing under
      `.github/workflows/` was hand-edited.

      NOT a step beside `docs-nav`, which was the obvious move and the wrong
      one: `lint-docs` fires on `**/*.md`, `.vale*` and `nix/checks.nix`, and
      the edit `member-roots` exists to catch - a new root in
      `workspace.members` with no answering edit under `nix/` - matches none of
      them. A gate the guarded change cannot trigger is the same defect in a
      second costume.
- [x] 8.2 Make the parity check's reverse direction real. The `extra` branch, a
      difference of `declared` against `staged`, could never fire: both sides
      descend from `workspace.members` under the same `exclude` predicate, so
      `declared` is a subset of `staged` by construction, and the branch's
      message described the opposite of what the difference computes. The check
      now walks the staged tree - `staged_on_disk`, the immediate children of
      each glob root holding a `Cargo.toml` - and reports
      `staged_on_disk - declared`. That condition is reachable today: `fullSrc`
      unions each member root WHOLE while `memberRelPaths` honours
      `workspace.exclude` member by member, so an `exclude` entry drops a crate
      from the build and leaves it in every derivation's source closure.
      `declared - staged` is kept, renamed `undiscovered`, and described for
      what it is.
- [x] 8.3 Fix `topoSort`'s non-termination. `libMemberDeps`
      (`nix/crane.nix:135`) filtered the KEYS of `discoveredDeps` to
      `libMemberNames` and left the dependency VALUES unfiltered, so a lib
      member depending on `binaryCrate` or an `excludeCrates` entry was never
      ready and `go` recursed until a `max-call-depth` stack overflow. The
      values are now filtered too, and `go` throws a named cycle error instead
      of overflowing when `ready` is empty over a non-empty `remaining`.
      `topoSort` predates this change, but this change made the member set
      follow `workspace.members`, so one `Cargo.toml` edit reaches it - a
      dev-dependency on the binary crate is the ordinary way to integration-test
      a library. Pinned as two scenarios in
      `specs/nix-workspace-member-roots/spec.md`.
- [x] 8.4 Correct this file against measured state: task 6.1 re-ticked with the
      `git add -N` resolution, task 6.2 demoted from prerequisite to report,
      task 6.4 split into the half that was measured and the half that was
      ticked without being measured, and the second half measured.
