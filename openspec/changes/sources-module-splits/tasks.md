# Tasks

Sections 1, 2 and 3 are independent of each other (one crate or file each) and
can run in parallel. Section 4 verifies the whole and depends on all three. Each
split should land as one reviewable commit per file.

Read `design.md` Decision 4 before cutting: the line-range manifests there are
the verifier-corrected ones; the original finder manifests misplaced the
bootstrap receipt vocabulary and the remote ssh tests.

- [ ] 1.1 Split xi-remote/src/remote.rs into host / ssh / activate / build
  - remote.rs stays the crate root (`[lib] path = "src/remote.rs"`) and shrinks
    to mod decls (host, ssh, activate, build, copy, dix) plus re-exports.
  - ssh.rs takes the process-global interrupt/control-socket state, the
    unassigned :754-907 block, and the ssh-helper tests :2166-2554 (they test
    private fns).
  - host.rs takes :464-657 plus only the host-parse tests (:1844-2165).
  - ~8 helpers become pub(crate); copy.rs/dix.rs super:: imports become
    crate::ssh:: / crate::host::.
- [ ] 2.1 Split xi-core/src/sources/cache_prestage.rs into six leaf modules
  - paths, discovery, declared-key guard, conf, owner, receipt per design.md
    Decision 4 line ranges; root keeps orchestrator, errors, status, CLI
    defaults.
  - Only ownership_tests moves (into paths.rs, at its bottom); the three
    Prestage-driven test modules stay in the root.
  - Cross-section privates (store_dir_with, XI_CONF_HEADER, KEY_FETCH_TIMEOUT,
    the constants section :55-101) get pub(super).
- [ ] 3.1 Split xi-core/src/sources/bootstrap.rs along its banners
  - runner / prestage / preflight / installer / receipt / plan / ssh per
    design.md Decision 4; receipt.rs includes ActionKind, Reversal,
    ReceiptEntry, Receipt.
  - argv/is_root promote to pub(super) in runner.rs.
  - Shared test fixtures (facts, prestager, full_plan) get a small shared
    test-support module.
- [ ] 4.1 Run the gates on the combined result
  - Zero consumer-file changes outside the three modules (git diff name-only
    check).
  - `cargo xtask arch` class-identical before/after.
  - `sources::conflict::lint` passes; full workspace suite green with no test
    edited except moved verbatim.
- [ ] 4.2 Record the convention outcome
  - bd note the epic with the measured final LOC deltas vs the design budget
    (+50-80 / ~+100 / +120-200), so the next outgrown file has a real reference
    point.
