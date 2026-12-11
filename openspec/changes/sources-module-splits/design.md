# Design

## Decision 1: file-plus-directory, never mod.rs, all three files or none

The house style for a module with children is `sources.rs` + `sources/`, so the
splits produce `cache_prestage.rs` + `cache_prestage/`, `bootstrap.rs` +
`bootstrap/`, and remote.rs keeping its crate-root role. Splitting only one file
was rejected: `sources/` is deliberately flat today, and a lone split would
leave the convention ambiguous (the audit's verifier flagged exactly this:
"either justify splitting only bootstrap.rs or propose the convention change
explicitly"). This change does all three so the convention has one clear shape
afterwards.

## Decision 2: zero consumer churn via root re-exports

Every split keeps the capability root re-exporting the current public surface.
Consumers already import `cache_prestage::Symbol` / `bootstrap::Symbol` /
`xi_remote::Symbol` paths, so no file outside the split module changes. This is
the gate that makes the diffs reviewable commit-per-file-split.

## Decision 3: test placement follows two rules

1. Each new leaf file keeps its tests at its own bottom: the
   `sources::conflict::lint` walker (`conflict.rs:361-410`) stops per-file at
   the first `#[cfg(test)]`, and the tests-at-bottom contract is documented in
   cache_prestage itself (file comment at 2839-2842).
2. Machine-level test modules stay with the orchestrator. In cache_prestage,
   only `ownership_tests` (~320 lines) is section-local and moves (into
   paths.rs); `conf_owner_tests`, `pull_source_tests` and
   `double_declaration_tests` (~1100 lines) are driven through `Prestage` with
   fakes spanning four sections and stay in the root. In bootstrap, the shared
   fixtures (`facts()` :2211, `prestager()` :2226, `full_plan()` :2711) cross
   topic groups and get a small shared test-support module.

## Decision 4: corrected manifests (the audit's verifiers fixed these)

- cache_prestage leaf files: paths (:103-331), discovery (:332-757),
  declared-key guard (:758-1005, the only reqwest user), conf (:1006-1362),
  owner (:1363-1695), receipt (:1696-1774). Root keeps errors, status types, the
  `Prestage` orchestrator (:2051-2778), CLI defaults, and the three
  machine-level test modules: ~2150 lines remain, stated honestly.
- bootstrap: receipt.rs takes :978-1343 INCLUDING `ActionKind`, `Reversal`,
  `ReceiptEntry`, `Receipt` (the receipt vocabulary that `sources/receipt.rs`
  documents bootstrap as owning); plan.rs takes only :1344-2027
  (`BootstrapError`, `SwitchBackend`, `Action`, `BootstrapPlan`, `uninstall`);
  runner.rs (:71-299), prestage.rs (:300-562), preflight.rs (:563-826),
  installer.rs (:827-977), ssh.rs (:2028-2195). `argv`/`is_root` (:694-706)
  promote to `pub(super)` in runner.rs.
- remote: host.rs (:464-657 plus the host-parse tests :1844-2165, ~320 test
  lines); ssh.rs takes the interrupt/control-socket statics and handlers
  (:44-55, :193-460), ssh opts/env/shell_quote (:660-760), the previously
  unassigned block :754-907 (`should_cleanup_remote`, `attempt_remote_cleanup`,
  `get_flake_flags`, `convert_extra_args`, `nix_argv_to_strings`;
  `get_flake_flags` is imported by copy.rs),
  `run_remote_command`/`validate_closure_remote` (:909-1070), and the ssh-helper
  tests :2166-2554 (they test private fns and can only live here); activate.rs
  (:73-192, :1073-1366); build.rs (:1368-1792). ~8 helpers become `pub(crate)`;
  copy.rs/dix.rs switch `super::` imports to `crate::ssh::`/`crate::host::`.

## Decision 5: no new abstractions, stated LOC honesty

No trait is added anywhere (the existing five cache_prestage traits and
Runner/CachePrestager already have fakes). Budget the ceremony explicitly:
+50-80 (remote), ~+100 (cache_prestage), +120-200 (bootstrap). If an
implementation bead finds itself inventing an abstraction to make a split work,
stop and bd note the bead: that is drift from this design.

## Gates the implementation must not trip

- Zero files outside the three split modules change (except copy.rs/dix.rs
  import-path fixes inside xi-remote).
- `cargo xtask arch`: no class change, before and after each split.
- `sources::conflict::lint` still passes (tests-at-bottom per new file).
- Full workspace test suite green with no test edited except moved verbatim.
- Byte-identical `--help` and user-facing output (nothing user-visible is
  touched).

## What the audit rejected (do not resurrect in this change)

- Splitting `conflict.rs` (88% tests), `sources/config.rs` (84% tests),
  `orchestrate.rs` (63% tests): mostly-test files, not god modules.
- Any "Runner is the workspace exec seam" framing: Runner has zero users outside
  the bootstrap capability.
- Merging the design-system three-crate split (the crate boundary is the tier
  enforcement: deliberate E0433, `design-system/component/
  Cargo.toml:10-17`).
