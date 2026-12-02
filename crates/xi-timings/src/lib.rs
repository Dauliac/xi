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
//! # The rule that follows from it
//!
//! **An invalid comparison is suppressed, not shown.**
//!
//! Keeping the concurrency out of the key is what makes the history
//! accumulate enough samples to have a median, and it is also what
//! makes a sample comparable to a run it should not be compared to.
//! The concurrency is therefore recorded *alongside* each [`Sample`],
//! and [`Sample::compared_at`] withholds the delta when it differs: the
//! previous duration is shown bare instead. A confident wrong delta is
//! worse than an absent one. [`History::compared_at`] applies the same
//! rule to a series, and applies it *before* the median rather than
//! after, so an incomparable sample is gone rather than averaged in.
//!
//! # The rule that follows from that one
//!
//! **A delta clears two floors or is not printed.**
//!
//! A comparison the concurrency gate admitted is still not news on its
//! own. A change has to be large *in proportion* and large *in itself*:
//! either floor alone admits a whole class of change nobody would act
//! on, 40ms on a 200ms build or 2s on an eight-hour one.
//! [`Basis::against`] applies both, and there is no entry point that
//! applies one. A display that flags every run is read as decoration
//! within a week, so the floors are chosen to be quiet rather than
//! tight, and the values stay private to [`floor`] for the reason
//! `xi-output-components` gives: a threshold restated at six call sites
//! is six behaviours.
//!
//! # The rule about what those two are applied to
//!
//! **A single previous run may itself have been the outlier.**
//!
//! Both gates above take a previous duration as given. [`History`] is
//! what produces one: it retains the last few samples for a key, and
//! [`History::compared_at`] hands back the median over those the
//! concurrency rule admits, so one cold cache does not become what the
//! derivation takes. The median is the lower of the two middle samples
//! for an even count rather than their mean, which keeps every basis a
//! duration some run really measured; and the window is private to
//! [`history`] for the reason [`floor`]'s two values are.
//!
//! # The rule that lets the other four survive a restart
//!
//! **A missing or corrupt history degrades every prediction to silence,
//! never to a wrong number.**
//!
//! Everything above is in memory, and a history that does not outlive
//! the process predicts nothing. [`HistoryStore`] is the file behind
//! it, and it is the one place in this crate where something outside
//! the process can be wrong. So neither of its two entry points has an
//! error arm: [`HistoryStore::load`] returns a [`History`], where every
//! way a read can fail is already spelled "empty"; and
//! [`HistoryStore::record`] returns a [`Filing`], which is not a
//! `Result`, so the one-character way to turn a failed write into a
//! failed build does not compile. [`Unwritten`] carries an
//! [`ErrorKind`](std::io::ErrorKind) rather than an
//! [`io::Error`](std::io::Error) for the same reason, and the orphan
//! rule is what makes that stick.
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
//! - **A sample without its concurrency.** [`Sample::recorded`] takes both, and
//!   there is no constructor taking a bare duration. A run whose job limit was
//!   never recorded still *states* that, as [`Concurrency::Unknown`].
//!
//!   ```compile_fail
//!   use core::time::Duration;
//!
//!   use xi_timings::Sample;
//!
//!   // There is no sample that is only a duration.
//!   let _ = Sample::recorded(Duration::from_secs(64));
//!   ```
//!
//! - **Two concurrencies compared with `==`.** [`Concurrency`] has no
//!   [`PartialEq`], because a derived one answers `true` for two unknowns and
//!   an unrecorded limit is not evidence that the limit held still.
//!   [`Concurrency::agrees_with`] is the comparison.
//!
//!   ```compile_fail
//!   use xi_timings::Concurrency;
//!
//!   // `Unknown == Unknown` would be the one confident wrong answer.
//!   let _ = Concurrency::Unknown == Concurrency::Unknown;
//!   ```
//!
//! - **A delta from a suppressed comparison.** The two outcomes of the
//!   concurrency gate are different types. Whatever computes a delta takes a
//!   [`Basis`], and [`Suppressed`] is not one.
//!
//!   ```compile_fail
//!   use core::time::Duration;
//!
//!   use xi_timings::{Basis, Concurrency, Sample};
//!
//!   let sample =
//!     Sample::recorded(Duration::from_secs(64), Concurrency::Jobs(16));
//!   let comparison = sample.compared_at(Concurrency::Jobs(1));
//!
//!   fn delta_against(_: Basis, _: Duration) {}
//!
//!   // A suppressed comparison carries a `Suppressed`, not a `Basis`.
//!   let xi_timings::Comparison::Suppressed(bare) = comparison else {
//!     return;
//!   };
//!   delta_against(bare, Duration::from_secs(70));
//!   ```
//!
//! - **A basis minted from a duration the gate withheld.** [`Basis`] has a
//!   private field and a crate-private constructor, so the only way to hold one
//!   is to have been handed it by [`Sample::compared_at`].
//!
//!   ```compile_fail
//!   use core::time::Duration;
//!
//!   use xi_timings::{Basis, Concurrency, Sample};
//!
//!   let sample =
//!     Sample::recorded(Duration::from_secs(64), Concurrency::Jobs(16));
//!   let suppressed = sample.compared_at(Concurrency::Jobs(1));
//!
//!   // The duration is readable, because it is shown bare. Calling it a
//!   // basis is not.
//!   let _ = Basis(suppressed.previous());
//!   ```
//!
//! - **A notable change minted by hand.** [`Notable`] has private fields and a
//!   crate-private constructor, so the only way to hold one is to have been
//!   handed it by [`Basis::against`] after it applied both floors.
//!
//!   ```compile_fail
//!   use core::time::Duration;
//!
//!   use xi_timings::Notable;
//!
//!   // The fields are private: there is no struct literal, and so no
//!   // way to call a change notable that the floors refused.
//!   let _ = Notable {
//!     basis:    Duration::from_millis(200),
//!     measured: Duration::from_millis(240),
//!   };
//!   ```
//!
//! - **A delta drawn from a change that is noise.** [`Noise`] says which floor
//!   held the change back and carries no duration at all, so the refused branch
//!   has nothing in it to subtract.
//!
//!   ```compile_fail
//!   use core::time::Duration;
//!
//!   use xi_timings::{Concurrency, Movement, Sample};
//!
//!   let sample =
//!     Sample::recorded(Duration::from_millis(200), Concurrency::Jobs(16));
//!   let Some(basis) = sample.compared_at(Concurrency::Jobs(16)).basis() else {
//!     return;
//!   };
//!   let Movement::Noise(noise) = basis.against(Duration::from_millis(240))
//!   else {
//!     return;
//!   };
//!
//!   // Only the notable branch carries the two durations a delta needs.
//!   let _ = noise.measured();
//!   ```
//!
//! - **One floor asked on its own.** Both are applied by one function. There is
//!   no public predicate for either, which is what makes "both required" a
//!   property of the API rather than of the call sites that remember to check
//!   twice.
//!
//!   ```compile_fail
//!   use core::time::Duration;
//!
//!   use xi_timings::{Concurrency, Sample};
//!
//!   let sample =
//!     Sample::recorded(Duration::from_millis(200), Concurrency::Jobs(16));
//!   let Some(basis) = sample.compared_at(Concurrency::Jobs(16)).basis() else {
//!     return;
//!   };
//!
//!   // There is `against`, which applies both, and nothing else.
//!   let _ = basis.clears_absolute(Duration::from_millis(240));
//!   ```
//!
//! - **A basis over one run, while holding a history.** [`History`] hands out
//!   no samples. A caller that could take them back could pick one, ask it for
//!   a basis and have the single previous duration the median exists to
//!   replace.
//!
//!   ```compile_fail
//!   use core::time::Duration;
//!
//!   use xi_timings::{Concurrency, History, Sample};
//!
//!   let history = History::of([
//!     Sample::recorded(Duration::from_secs(64), Concurrency::Jobs(16)),
//!     Sample::recorded(Duration::from_secs(600), Concurrency::Jobs(16)),
//!   ]);
//!
//!   // The samples go in and a decision comes out.
//!   let _ = history.samples();
//!   ```
//!
//!   The accessor exists and is crate-private, because
//!   [`HistoryStore`] has to write the retained window back to disk and
//!   cannot do that one sample at a time through a gate. That is the
//!   same privacy `Sample::taken` has and for the same reason: the
//!   readers are both inside this crate, and both are the thing the
//!   gate protects rather than a way around it.
//!
//! - **A history longer than its window.** The field is private and there is no
//!   struct literal, so the retention cannot be filled in from outside with
//!   however many samples a reader happened to find on disk.
//!
//!   ```compile_fail
//!   use core::time::Duration;
//!
//!   use xi_timings::{Concurrency, History, Sample};
//!
//!   // There is no field to put twenty samples in.
//!   let _ = History {
//!     samples: vec![
//!       Sample::recorded(Duration::from_secs(64), Concurrency::Jobs(16));
//!       20
//!     ],
//!   };
//!   ```
//!
//! - **The window restated at a call site.** How many samples are retained is
//!   private to [`history`], for the reason [`floor`]'s values are: a retention
//!   trimmed to a different length by the caller that writes the file is a
//!   second window.
//!
//!   ```compile_fail
//!   // A caller gets the decision, not the constant it was taken with.
//!   let _ = xi_timings::history::RETAINED;
//!   ```
//!
//! - **A sample's duration, read straight out.** [`Sample`] has no public
//!   accessor for what the build took. The median needs the raw durations and
//!   is inside this crate; a caller is not.
//!
//!   ```compile_fail
//!   use core::time::Duration;
//!
//!   use xi_timings::{Concurrency, Sample};
//!
//!   let sample =
//!     Sample::recorded(Duration::from_secs(64), Concurrency::Jobs(16));
//!
//!   // The way out is `compared_at`, which is the gate.
//!   let _ = sample.taken();
//!   ```
//!
//! - **A failed write, propagated with `?`.** [`Filing`] is not a `Result` and
//!   implements no [`Try`](core::ops::Try). The shortest spelling of "make the
//!   build fail because the history did not get written" is not available.
//!
//!   ```compile_fail
//!   use core::time::Duration;
//!   use std::path::Path;
//!
//!   use xi_timings::{
//!     Concurrency,
//!     HistoryHome,
//!     HistoryKey,
//!     HistoryStore,
//!     Sample,
//!     System,
//!   };
//!   use xi_view::Origin;
//!
//!   fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     let Some(home) = HistoryHome::under(
//!       Path::new("/var/empty/xi-timings-doctest"),
//!       Path::new("/nix/store"),
//!     ) else {
//!       return Ok(());
//!     };
//!     let Some(system) = System::new("x86_64-linux") else { return Ok(()) };
//!     let Some(key) = HistoryKey::of_derivation(
//!       "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-hello-2.12.1.drv",
//!       system,
//!       Origin::Local,
//!     ) else {
//!       return Ok(());
//!     };
//!     let store = HistoryStore::at(&home);
//!
//!     // A history that could not be written is not this build's failure.
//!     store.record(
//!       &key,
//!       Sample::recorded(Duration::from_secs(64), Concurrency::Jobs(16)),
//!     )?;
//!     Ok(())
//!   }
//!   ```
//!
//! - **A write refusal treated as an error.** [`Unwritten`] does not implement
//!   [`Error`](std::error::Error), and the orphan rule means no crate
//!   downstream of this one can give it the implementation. There is therefore
//!   no `From` that would convert it into a caller's error type.
//!
//!   ```compile_fail
//!   use xi_timings::Unwritten;
//!
//!   fn as_error(_: impl std::error::Error) {}
//!
//!   // A refusal is a value to write down, not a failure to raise.
//!   as_error(Unwritten::Unfilable);
//!   ```
//!
//! - **A read that can fail.** [`HistoryStore::load`] returns a [`History`] and
//!   not a `Result<History, _>`, so a state directory the operator cannot read
//!   has nowhere to become a build's exit code.
//!
//!   ```compile_fail
//!   use std::path::Path;
//!
//!   use xi_timings::{History, HistoryHome, HistoryKey, HistoryStore, System};
//!   use xi_view::Origin;
//!
//!   let Some(home) = HistoryHome::under(
//!     Path::new("/var/empty/xi-timings-doctest"),
//!     Path::new("/nix/store"),
//!   ) else {
//!     return;
//!   };
//!   let Some(system) = System::new("x86_64-linux") else { return };
//!   let Some(key) = HistoryKey::of_derivation(
//!     "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-hello-2.12.1.drv",
//!     system,
//!     Origin::Local,
//!   ) else {
//!     return;
//!   };
//!   let store = HistoryStore::at(&home);
//!
//!   // There is no error arm, because every read failure is one answer.
//!   let _: Result<History, std::io::Error> = store.load(&key);
//!   ```
//!
//! - **A store pointed at a bare path.** [`HistoryStore::at`] takes a
//!   [`HistoryHome`], which is the type that already refused to resolve inside
//!   the nix store. There is no constructor that skips that refusal.
//!
//!   ```compile_fail
//!   use std::path::Path;
//!
//!   use xi_timings::HistoryStore;
//!
//!   // A path is not a home, and a home is what carries the refusal.
//!   let _ = HistoryStore::at(Path::new("/nix/store/abc"));
//!   ```
//!
//! # What is refused rather than made unspellable
//!
//! Three rules could not be put in the type system, so they are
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
//! - **xi's own aggregate derivation.** [`Pname::of_derivation`] refuses the
//!   name xi gives the aggregate it submits for `--all` and `ci`. That
//!   derivation is built like any other node in the goal graph, so it would
//!   otherwise file a history of its own under a name nobody asked to build.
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
//!
//! # Comparing against what it took last time
//!
//! ```
//! use core::time::Duration;
//!
//! use xi_timings::{Comparison, Concurrency, Sample};
//!
//! // What it took last time, and what that run was given.
//! let last = Sample::recorded(Duration::from_secs(64), Concurrency::Jobs(16));
//!
//! // The same limit: the previous duration is a basis for a delta.
//! let comparable = last.compared_at(Concurrency::Jobs(16));
//! assert!(matches!(comparable, Comparison::Comparable(_)));
//! assert!(comparable.basis().is_some());
//!
//! // A different limit: the duration is shown bare and there is
//! // nothing to compute a delta from.
//! let alone = last.compared_at(Concurrency::Jobs(1));
//! assert!(alone.is_suppressed());
//! assert_eq!(alone.basis(), None);
//! assert_eq!(alone.previous(), Duration::from_secs(64));
//! ```
//!
//! # What it usually takes, over one run that went wrong
//!
//! ```
//! use core::time::Duration;
//!
//! use xi_timings::{Concurrency, History, Sample};
//!
//! let at_sixteen =
//!   |secs| Sample::recorded(Duration::from_secs(secs), Concurrency::Jobs(16));
//!
//! // Four typical runs and one cold cache.
//! let history = History::of([
//!   at_sixteen(62),
//!   at_sixteen(63),
//!   at_sixteen(600),
//!   at_sixteen(65),
//!   at_sixteen(66),
//! ]);
//!
//! let comparison = history
//!   .compared_at(Concurrency::Jobs(16))
//!   .expect("five samples are a history");
//! let basis = comparison.basis().expect("the same limit is comparable");
//!
//! // The median, so the outlier did not become the usual. A mean would
//! // have put the basis at 171s.
//! assert_eq!(basis.previous(), Duration::from_secs(65));
//!
//! // And an ordinary run against it is not news.
//! assert!(basis.against(Duration::from_secs(64)).is_noise());
//!
//! // An empty history is not a suppression: there is no number at all.
//! assert!(
//!   History::empty()
//!     .compared_at(Concurrency::Jobs(16))
//!     .is_none()
//! );
//! ```
//!
//! # Deciding whether the change is news
//!
//! ```
//! use core::time::Duration;
//!
//! use xi_timings::{Concurrency, Movement, Noise, Sample};
//!
//! // A short build that moved by a fifth of itself.
//! let short =
//!   Sample::recorded(Duration::from_millis(200), Concurrency::Jobs(16));
//! let Some(basis) = short.compared_at(Concurrency::Jobs(16)).basis() else {
//!   panic!("the same limit is comparable")
//! };
//!
//! // A fifth of 200ms is 40ms. Large in proportion, nothing in itself.
//! let movement = basis.against(Duration::from_millis(240));
//! assert_eq!(movement.notable(), None);
//! assert_eq!(movement.noise(), Some(Noise::BelowAbsolute));
//!
//! // The same build, three times as slow: both floors cleared.
//! let movement = basis.against(Duration::from_millis(600));
//! let Movement::Notable(notable) = movement else {
//!   panic!("tripling is news")
//! };
//! assert_eq!(notable.by(), Duration::from_millis(400));
//! ```
//!
//! # A history that is not there
//!
//! ```
//! use std::path::Path;
//!
//! use xi_timings::{
//!   Concurrency,
//!   HistoryHome,
//!   HistoryKey,
//!   HistoryStore,
//!   System,
//! };
//! use xi_view::Origin;
//!
//! let Some(home) = HistoryHome::under(
//!   Path::new("/var/empty/xi-timings-that-does-not-exist"),
//!   Path::new("/nix/store"),
//! ) else {
//!   panic!("a state home outside the store resolves")
//! };
//! let Some(system) = System::new("x86_64-linux") else {
//!   panic!("a system double is one word")
//! };
//! let Some(key) = HistoryKey::of_derivation(
//!   "/nix/store/0123456789abcdfghijklmnpqrsvwxyz-hello-2.12.1.drv",
//!   system,
//!   Origin::Local,
//! ) else {
//!   panic!("a store path carries a name")
//! };
//!
//! // Nothing on disk, and nothing to say about it.
//! let history = HistoryStore::at(&home).load(&key);
//! assert!(history.is_empty());
//! assert!(history.compared_at(Concurrency::Jobs(16)).is_none());
//! ```
#![forbid(unsafe_code)]

pub mod compare;
pub mod floor;
pub mod history;
pub mod home;
pub mod key;
pub mod sample;
pub mod store;

pub use compare::{Basis, Comparison, Suppressed};
pub use floor::{Movement, Noise, Notable};
pub use history::History;
pub use home::HistoryHome;
pub use key::{HistoryKey, Pname, System};
pub use sample::{Concurrency, Sample};
pub use store::{Filing, HistoryStore, Unwritten};
