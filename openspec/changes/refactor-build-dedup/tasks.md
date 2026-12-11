# Tasks

Section 1 is a prerequisite for 2, 3 and 4. Sections 2, 3 and 4 are independent
of each other and can run in parallel (one crate each). Section 5 is the cache
rider and is independent of 1-4 until its final migration step. Section 6
verifies the whole.

Read `design.md` Decision 2 before touching anything: the SSH-guard ownership
rule is the one way this refactor breaks production while tests stay green.

- [ ] 1.1 Move `execute_build` from xi-nixos to xi-remote
  - Source: `crates/xi-nixos/src/nixos.rs:659-742`.
  - Parameterize: toplevel `Installable`, `out_path`, `build_host`/
    `target_host` `Option<RemoteHost>`, `&NixBuildPassthroughArgs`,
    `extra_args`, `FlakeOutput`, failure message, `&Sink`.
  - The function creates no `SshControlGuard` and takes none (design.md Decision
    2).
  - Both branches wrap errors with a message-derived `wrap_err` (design.md
    Decision 4).
- [ ] 2.1 Migrate xi-nixos to the shared helper
  - Delete the private `execute_build`; call the xi-remote one.
  - The caller-level guard at `nixos.rs:234` stays exactly where it is.
  - Accept the one changed error string on the remote branch; update any test
    asserting it.
- [ ] 3.1 Migrate xi-darwin to the shared helper
  - Delete the inline block at `darwin.rs:133-198`.
  - Keep a one-line `let _ssh_guard = xi_remote::init_ssh_control()` before the
    call (the inline guard at `darwin.rs:156` today).
- [ ] 4.1 Migrate xi-home to the shared helper
  - Delete the inline block at `home.rs:142-203`.
  - Same one-line guard rule as darwin (`home.rs:165` today).
- [ ] 5.1 Add `xi_core::cache::push_if_configured`
  - Folds `is_push_configured` / `push_to_cache` / `enforce_required`.
- [ ] 5.2 Migrate the four switch-crate cache-push sites
  - `darwin.rs:201-205`, `home.rs:206-210`, `nixos.rs:267-270`,
    `nixos.rs:841-844`.
  - The two sites in `crates/xi/src/system/mod.rs` and
    `crates/xi-flake/src/lib.rs` migrate only if byte-identical in semantics;
    otherwise `bd note` why they stayed.
- [ ] 6.1 Run the gates
  - `cargo xtask arch` before and after: no class change.
  - All three switch-crate BDD suites green.
  - Byte-identical success-path output.
- [ ] 6.2 Manual remote smoke test
  - One real `xi nixos switch` with a build host and remote activation: confirm
    the ControlMaster survives the build (design.md Decision 2 is invisible to
    unit tests).
