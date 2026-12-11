//! A build request plus a flake output tree, resolved into one Nix
//! submission and its argv.
//!
//! # What this crate is for
//!
//! `openspec/changes/xi-single-build-backend/design.md` splits the build
//! path "by what can be tested, not by noun", and the line it draws here
//! is between **deciding what to submit** and **submitting it**.
//! Deciding needs no Nix, no store and no network: a request and a
//! `nix flake show --json` tree go in, one submission and its argv come
//! out. That is this crate, and it is why its whole test suite is a
//! committed JSON file.
//!
//! `[BB-003]` is the requirement that makes the decision worth
//! separating: "Nix schedules the work; xi decides only what to submit".
//! There is exactly one thing left for xi to get right, so it is worth
//! being able to test it on its own.
//!
//! # No IO, and what that costs the interface
//!
//! Nothing here runs a process, reads a file or touches a clock. Two
//! consequences are visible in the types and would otherwise look like
//! omissions:
//!
//! * [`Plan::argv`] does **not** include `argv[0]`. Which `nix` binary runs is
//!   `XI_NIX_BIN` and a `PATH` lookup, which is `nix-command`'s job; the argv
//!   here starts at the subcommand, so `build` or `flake check`.
//! * The aggregate's installable arrives in the [`Request`] as an opaque
//!   [`Aggregate`], already built. See the next section.
//!
//! # Why `flake-mirror` is not named here
//!
//! Task 5.4 states the constraint and `design.md` gives the reason: "The
//! composition root hands it to `flake-mirror`, so the planner never
//! learns how a mirror is materialised and the mirror never learns how a
//! plan was chosen. Both read the taxonomy; neither names the other."
//!
//! Materialising a mirror is IO - a store path or a cache directory -
//! and task 5.2 puts the aggregate's argv contract ("the attribute is
//! `#default`, the input is named `flake`") inside that crate. So this
//! crate must not rebuild that contract either, or there would be two
//! declarations of it. [`Aggregate`] is therefore a newtype over the
//! argv fragment the mirror produced, opaque here, and
//! [`Plan::Aggregate`] splices it rather than composing it.
//!
//! That keeps [`Plan::argv`] total: no `Option`, no error, no
//! `unwrap`. The ordering obligation ("materialise, then plan") lands in
//! the composition root, which is the one place that already names both
//! crates.
//!
//! # `Request` is defined here, and that is not a preference
//!
//! Task 5.4's word "request" reads as if it names an existing type. It
//! does not: MEASURED, nothing in this workspace declares `Plan`,
//! `Installables`, `FlakeCheck`, `BuildPlan` or `BuildRequest`. The
//! closest existing thing is [`xi_flake::args::BuildArgs`] - a
//! `clap::Args` derive carrying `installable`, `all`, `dry`, `no_link`,
//! `backend`, `extra_args` and a flattened `NixPassthroughArgs`.
//!
//! Naming it is forbidden twice over. It lives in `xi-flake`, so the
//! edge would be the `xi-*` dependency task 5.6 refuses; and it is a
//! parser, so it carries `clap` attributes, `env` names and a
//! `CiBackend` this change deletes. [`Request`] is the subset that
//! survives translation, and mapping `BuildArgs` onto it is the
//! composition root's job.
//!
//! [`xi_flake::args::BuildArgs`]: https://docs.rs/xi-flake

pub mod plan;
pub mod tree;

// The facade. Both modules stay public - a reader following
// `[BB-004]` into the walk should land in `tree`, not in a re-export -
// but the names a consumer needs are all reachable from the crate root,
// so the composition root writes one `use` line and not three.
pub use plan::{Aggregate, Flags, InputOverride, Plan, Request, Shape, plan};
pub use tree::{
  Buildable,
  Reason,
  Systems,
  Tree,
  Unenumerated,
  realisable,
  realisation_suffix,
};
