//! `xi-timings` is the duration history: what a derivation took last
//! time, and what that makes it reasonable to expect this time.
//!
//! # The one rule
//!
//! **A key that changes on every rebuild is not a key.**
//!
//! A `.drv` hash covers every input, so it changes on exactly the
//! rebuilds worth comparing. A history keyed by store path has a hit
//! rate equal to the rate at which the comparison was not needed. The
//! key is [`HistoryKey`], and it is `(pname, system, builder)`.
//!
//! # Where it sits
//!
//! ```text
//!       nix --log-format internal-json
//!                  |
//!                  v
//!            +-------------+
//!            |  xi-nixlog  |   a build start, and its machine field
//!            +-------------+
//!                  |  Origin
//!                  v
//!            +-------------+
//!            | xi-timings  |   (pname, system, builder) -> durations
//!            +-------------+
//!                  |  depends on
//!                  v
//!            +-------------+
//!            |   xi-view   |   Origin: the shared vocabulary
//!            +-------------+
//! ```
//!
//! This crate is a **consumer**, so it names `xi-view` and nothing else
//! in the UI. It does not name `xi-nixlog`, including in its
//! dev-dependencies, because the architecture gate reads that table
//! too. The arrow above is a value handed down by the composition root,
//! not an edge in a manifest.
//!
//! # Why this crate writes outside the store
//!
//! It is the only one that does. The nix store is immutable and garbage
//! collected: a history kept there could not be appended to and would
//! vanish at the next collection. [`HistoryHome`] resolves to
//! `$XDG_STATE_HOME/xi/timings`, and refuses outright if that lands
//! inside the store rather than quietly relocating itself.
//!
//! # What is unrepresentable on purpose
//!
//! - **A key holding a store path.** [`HistoryKey`]'s fields are private and it
//!   has no struct literal, so there is no field a path could be added to.
//!   [`HistoryKey::of_derivation`] takes one and keeps only the name.
//!
//!   ```compile_fail
//!   use xi_timings::{HistoryKey, Pname, System};
//!   use xi_view::Origin;
//!
//!   let Some(pname) = Pname::of_derivation(
//!     "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-hello-2.12.1.drv",
//!   ) else {
//!     return;
//!   };
//!   let Some(system) = System::new("x86_64-linux") else { return };
//!
//!   // The fields are private: there is no struct literal, and so no
//!   // field a derivation path could be put in later.
//!   let _ = HistoryKey {
//!     pname,
//!     system,
//!     builder: Origin::Local,
//!   };
//!   ```
//!
//!   ```compile_fail
//!   use xi_timings::HistoryKey;
//!
//!   // There is no constructor from a store path, and never will be.
//!   let _ = HistoryKey::of_store_path(
//!     "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-hello-2.12.1.drv",
//!   );
//!   ```
//!
//! - **A builder typed at a call site.** The builder component is an
//!   [`Origin`](xi_view::Origin), which is what a build start's machine field
//!   becomes. A hostname read from a flag is not one.
//!
//!   ```compile_fail
//!   use xi_timings::{HistoryKey, Pname, System};
//!
//!   let Some(pname) = Pname::of_derivation(
//!     "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-hello-2.12.1.drv",
//!   ) else {
//!     return;
//!   };
//!   let Some(system) = System::new("x86_64-linux") else { return };
//!
//!   // A builder is an `Origin`, not a string somebody typed.
//!   let _ = HistoryKey::new(pname, system, "builder-01");
//!   ```
//!
//! - **A home talked back into the store.** [`HistoryHome`] wraps its path
//!   privately, so the refusal cannot be undone after the fact.
//!
//!   ```compile_fail
//!   use std::path::PathBuf;
//!
//!   use xi_timings::HistoryHome;
//!
//!   let Some(mut home) = HistoryHome::resolve() else { return };
//!   // There is no settable path.
//!   home.0 = PathBuf::from("/nix/store/abc");
//!   ```
//!
//! # What is refused rather than made unspellable
//!
//! Two rules could not be put in the type system, so they are
//! constructor refusals and are tested as such:
//!
//! - **A key component that is not one filing component.** `..`, `.`, a path
//!   separator and a control character are refused by [`Pname::of_derivation`]
//!   and [`System::new`]. Both components become a file name as soon as a
//!   sample is persisted, and `<hash>-...drv` is a well-formed store path whose
//!   name component is exactly two dots.
//! - **A home that cannot be proved outside the store.** Both the state home
//!   and the store must be absolute, or [`HistoryHome::under`] returns nothing.
//!   A relative store makes the component comparison match nothing at all,
//!   which is how a history inside the store would otherwise be reached.
//!
//! # Building a key
//!
//! ```
//! use xi_timings::{HistoryKey, System};
//! use xi_view::Origin;
//!
//! let Some(system) = System::new("x86_64-linux") else {
//!   panic!("a system double is one word")
//! };
//!
//! // The same package, rebuilt after an edit to one of its inputs.
//! let before = HistoryKey::of_derivation(
//!   "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-hello-2.12.1.drv",
//!   system.clone(),
//!   Origin::Local,
//! );
//! let after = HistoryKey::of_derivation(
//!   "/nix/store/zyxwvsrqpnmlkjihgfdcba9876543210-hello-2.12.1.drv",
//!   system,
//!   Origin::Local,
//! );
//!
//! // Two store paths, one key, which is the whole point.
//! assert_eq!(before, after);
//!
//! let Some(key) = before else {
//!   panic!("a store path carries a name")
//! };
//! assert_eq!(key.pname().as_str(), "hello");
//! assert_eq!(key.builder(), &Origin::Local);
//! ```
#![forbid(unsafe_code)]

pub mod home;
pub mod key;

pub use home::HistoryHome;
pub use key::{HistoryKey, Pname, System};
