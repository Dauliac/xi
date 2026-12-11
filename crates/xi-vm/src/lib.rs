//! `xi-vm-lifecycle`: declarative multi-VM dev-space management.
//!
//! "Vagrant / docker-compose, but for NixOS machines, inside xi." See
//! `openspec/changes/xi-vm-lifecycle/{proposal,design}.md` for the full
//! design, and `docs/guides/develop/vm.md` for the operator-facing workflow.
//!
//! Module map:
//! - [`args`][]: the `xi vm` CLI surface.
//! - [`manifest`][]: parses the `xi-vm-manifest.json`
//!   `modules/flake-parts/vm.nix` renders.
//! - [`attrs`][]: the flake attribute naming convention that module uses, so
//!   the heavy build/check derivations can be built directly.
//! - [`build`][]: `build`/`check`.
//! - [`check_view`][]: `xi vm check`'s verdicts as a view model.
//! - [`list_view`][]: `xi vm list`'s inventory as a view model.
//! - [`status_view`][]: `xi vm status`'s records as a view model.
//! - [`port`][]: runtime host-port resolution.
//! - [`registry`][]: the per-VM running-instance record (see its header comment
//!   for how this differs from the control-socket design the proposal
//!   describes).
//! - [`ssh_key`][]: the xi-managed throwaway SSH keypair.
//! - [`runtime`][]: `start`/`stop`/`connect`/`status`.
//! - [`vm`][]: top-level dispatch, called from `crates/xi/src/interface.rs`.

pub mod args;
pub mod attrs;
pub mod build;
pub mod check_view;
pub mod list_view;
pub mod manifest;
pub mod port;
pub mod registry;
pub mod runtime;
pub mod ssh_key;
pub mod status_view;
pub mod vm;
