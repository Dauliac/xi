//! The installed set, assembled from the two populations it arrives in.
//!
//! # The question this crate exists to answer
//!
//! "Is this already on my machine." `xi` could not answer it, and the
//! reason is structural rather than an omission: xi writes exactly one
//! place, the imperative Nix profile, and reads two - that profile, and
//! the declaratively deployed closure, which arrives *in* that profile as
//! one opaque element that nothing expands. So `xi search ripgrep`
//! reported "not installed" while `rg` was on `PATH`, and an install
//! walked into a `buildEnv` collision it had every fact needed to
//! predict.
//!
//! # Why a crate and not a module of `xi-core`
//!
//! `openspec/changes/xi-package-verbs/design.md` section 2 gives three
//! reasons and the third is the one that holds today: delete this crate
//! and the same reconciliation reappears in `list`, `search`, `install`,
//! `remove` and `doctor`. The second is why the shape is what it is -
//! two adapters at one seam, so the seam is real rather than
//! hypothetical.
//!
//! The first reason, that this is a fact consumer calling `Facts::get`,
//! is stated in the design in the future tense and is still in it. **This
//! crate names `nix-facts` nowhere**, because nothing in the read-only
//! reconciliation asks a question `nix` can answer better than a
//! directory read: what a store path provides is the names in its `bin`,
//! and a closure size is section 4's question, settled there. Recorded
//! here rather than left for a reader to notice the gap between the
//! design and the manifest.
//!
//! # What it reads, and what it refuses to run
//!
//! A profile directory, and nothing else. No subprocess: `open` reads
//! `manifest.json` or `manifest.nix` out of the profile and the `bin`
//! directories of the store paths they name. That is a deliberate
//! property and not a shortcut -
//! the shadow decision in particular is required by the specification to
//! be evaluable "with no profile, store or terminal", and a crate whose
//! every answer came from `nix profile list --json` could not have made
//! that true of anything else either.
//!
//! The measurement that shaped the two adapters is recorded on bead
//! `xi-3xa9.5`. Both profiles on the host it was taken on - the user
//! profile and the root profile - carry `manifest.nix`, and
//! `nix profile list --json` still answers for them: it synthesises a
//! name, an `active` flag, a `priority` and the store paths out of the
//! `nix-env` manifest and simply omits `originalUrl` and `attrPath`. So
//! the two origins differ in *which fields are present*, which is why
//! the absence is an [`Absence`](xi_view::Absence) carrying a reason
//! rather than a parse failure.
//!
//! # The vocabulary
//!
//! **Shadow**, never priority. A Nix profile priority is an integer
//! answering "which symlink wins inside the union", and nobody has that
//! question; the question is "when I type `fd`, what runs". [`Priority`]
//! is therefore a newtype with no `Display` and no `to_string`, so a
//! surface cannot print one by reaching for the obvious method, and the
//! integer leaves this crate only on its way into an argv.

#![forbid(unsafe_code)]

pub mod element;
pub mod error;
pub mod manifest;
pub mod profile;
pub mod provides;
pub mod shadow;

pub use crate::{
  element::{Element, Priority, Provenance, Unrecorded},
  error::Unreadable,
  manifest::ManifestKind,
  profile::{Answering, Profile, Provision},
  provides::{Executable, OnDisk, Provided, Store, expand},
  shadow::{Colliding, Collision, ShadowPlan, ShadowRequest, shadow_for},
};
