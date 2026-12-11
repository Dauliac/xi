# Design

## Decision 1: the helper lives in xi-remote

`xi-remote` is the only crate that sees both `build_remote` and
`xi_core::command::Build` without inverting the dependency graph: all three
switch crates already depend on it, and it already depends on xi-core. Putting
the helper in xi-core would force xi-core to depend on xi-remote (cycle);
leaving it in xi-nixos would force darwin/home to depend on a sibling verb crate
(layering violation `cargo xtask arch` would flag).

## Decision 2: SSH-guard ownership stays at call sites

This is the constraint the audit's adversarial pass caught, and it is the one
way this refactor can corrupt behaviour while every test stays green:

- nixos creates its `SshControlGuard` at the caller (`nixos.rs:234`) because the
  ControlMaster must outlive the build: the later remote-activation steps reuse
  it.
- `SshControlGuard::drop` (`crates/xi-remote/src/remote.rs:221-224`) tears down
  ALL sockets in the shared control directory, not just its own.
- Therefore a helper that absorbed darwin/home's inline guards (`darwin.rs:156`,
  `home.rs:165`) would, when called from nixos, drop a nested guard at build-end
  and sever the live master connection nixos still needs.

So: the shared `execute_build` takes no guard and creates none. nixos keeps its
caller-level guard; darwin and home keep a one-line
`let _ssh_guard = xi_remote::init_ssh_control()` before the call.

## Decision 3: a plain function, no trait

The helper is parameterized by value: toplevel `Installable`, `out_path`,
`build_host`/`target_host` as `Option<RemoteHost>`, the
`NixBuildPassthroughArgs`, `extra_args`, `FlakeOutput`, failure message, and
`&Sink`. No trait is introduced: there is exactly one behaviour, so a trait
would have one impl and no fake (two-adapter rule). Deletion test passes:
removing the function re-inlines ~70 lines into three crates.

This also serves the logic/UI split: the `Sink` threading for build output gets
one choke point instead of six.

## Decision 4: the error-text delta is accepted and stated

nixos's remote branch currently lacks the `wrap_err` context darwin/home add.
The shared function wraps both branches with a message-derived `wrap_err`. One
nixos error string changes; this is unified, not hidden.

## Decision 5: `push_if_configured` covers the four switch sites first

`xi_core::cache::push_if_configured(&cache, &out_path)` folds the
`is_push_configured` / `push_to_cache` / `enforce_required` trio. The four
switch-crate sites migrate in this change. The two additional sites
(`crates/xi/src/system/mod.rs`, `crates/xi-flake/src/lib.rs`) are optional
riders: migrate them only if their semantics are byte-identical; otherwise leave
them and note why in the bead.

## Gates the implementation must not trip

- `cargo xtask arch`: no class may change (xi-remote gaining the helper must not
  create a new layering edge; it uses only existing deps).
- The BDD suites of all three switch crates stay green unmodified, except tests
  that assert the one nixos remote error string.
- A real remote `xi nixos switch` against a build host must be smoke-tested
  manually: the guard regression of Decision 2 is invisible to unit tests (it
  only manifests as a dropped ControlMaster between build and activation).
- Byte-identical user-facing output on the success paths.

## What the audit rejected (do not resurrect in this change)

- No trait for the build pipeline (one impl, no fake).
- No macro for the `Has*Args` plumbing (~30 lines/crate, LOC-neutral ceremony).
- No unification of the per-settlement step reporting with `xi_view::StepBoard`
  (two surfaces by design, `ci.rs:525`).
