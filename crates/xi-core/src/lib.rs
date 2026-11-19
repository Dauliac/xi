//! The crate every other `xi` crate depends on.
//!
//! # Output: start here
//!
//! Section 14 of `openspec/changes/xi-output-design-system/tasks.md`
//! removes every presentation decision taken outside the UI definition.
//! Three modules in this crate are what the rest of the workspace ports
//! onto, and their own documentation is the brief:
//!
//! * [`sink`] is the one place a string becomes bytes on a process stream (task
//!   14.4). It holds no style, no ink, no glyph, no layout and no renderer: it
//!   is a byte writer, and it is a **value** rather than a global, so a test
//!   captures output with no terminal and without mutating anything
//!   process-wide. The porting pattern the consuming crates follow is written
//!   out in its module docs.
//! * [`glyph`] is the one table the glyph vocabulary is resolved from (task
//!   14.5). Name the constant, never the character. `tests/bdd_glyph_table.rs`
//!   is the checker that keeps the table complete in both directions.
//! * [`style`] is what is left of the ink (task 14.2): identity functions and
//!   empty constants, kept only so the consuming crates compile while their
//!   owners delete the call sites. Output is deliberately monochrome for the
//!   duration; `Plain` is the renderer specified first, so this is the baseline
//!   it gets measured against.
//!
//! Nothing here is the final home of any of it. `xi-view` is the facade,
//! and `xi-design-semantic` takes the glyph-to-ink pairing; see section 15 for
//! where composition moves to.

pub mod args;
pub mod cache;
pub mod cache_match;
pub mod cache_posthook;
pub mod cache_queue;
pub mod cache_registry;
pub mod checks;
pub mod cli_help;
pub mod command;
pub mod complete;
pub mod config_view;
pub mod dirs;
pub mod failure;
pub mod flake_output;
pub mod glyph;
pub mod installable;
pub mod nix_trust;
pub mod nix_value;
pub mod nixlog;
pub mod override_input;
pub mod prompt;
pub mod retry;
pub mod sink;
pub mod sources;
pub mod steps;
pub mod style;
pub mod suggest;
pub mod update;
pub mod usage_view;
pub mod util;

#[cfg(test)] pub(crate) mod test_utils;

pub const XI_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const XI_REV: Option<&str> = option_env!("XI_REV");
