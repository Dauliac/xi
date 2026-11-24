//! `xi-view` is the facade between code that knows *what happened* and
//! code that knows *how it looks*.
//!
//! # The one rule
//!
//! **A consumer emits a view model and never formatted bytes.**
//!
//! Every other rule in this crate is that one made structural. A consumer
//! cannot name a colour, because the type it returns has no field a
//! colour could go in: there is no `Color`, no `Style`, no `Glyph` and no
//! `&'static str` of box-drawing characters anywhere in this crate's
//! public surface. Severity and intention are *semantic*
//! ([`Outcome`], [`RowState`], [`SkipCause`], [`Origin`]); a renderer maps
//! semantics to ink, and owns both the glyph and the hue so the two
//! cannot disagree.
//!
//! # The inverted edge
//!
//! ```text
//!   consumers:  xi-core  xi-deploy  xi-flake  xi-nixos  xi-home  ...
//!                   |
//!                   | depend on, and on nothing else in the UI
//!                   v
//!            +----------------------+
//!            |  xi-view  (facade)   |   view models + the Renderer trait
//!            |  no colour crate     |   no terminal, width or prompt crate
//!            +----------------------+
//!                   ^
//!                   | implement it
//!         xi-design-component   xi-design-semantic   xi-live
//! ```
//!
//! Both sides point at the middle. That is the whole of the inversion,
//! and it is why a facade that re-exported a renderer would not be a
//! facade: a consumer's test would drag a terminal in through the back
//! door.
//!
//! # What belongs here, and what belongs in `xi-design-component`
//!
//! | here (`xi-view`)                              | there (`xi-design-component`, `xi-design-semantic`, `xi-live`)       |
//! | --------------------------------------------- | --------------------------------------------- |
//! | what happened, as data                         | what it looks like                            |
//! | [`Outcome`], [`RowState`], [`SkipCause`]       | the hue and the glyph each one resolves to    |
//! | [`Bar`] and its measured total                 | how many cells it is wide and what fills them |
//! | [`KeyVal`] and its rows                        | the padding, the separator, the ink           |
//! | [`Elision`] and its count                      | the spelling of "and 3 more"                  |
//! | [`LogSelection`] and what it matched           | the `>` and the gap counts around it          |
//! | the [`Renderer`] trait                         | `Line`, `Tui` and `Json`, which implement it  |
//! | [`Plain`], which needs nothing at all          | everything that needs a terminal              |
//!
//! `yansi`, `owo-colors`, `colored`, `console`, `crossterm`, `ratatui`,
//! `indicatif`, `comfy-table`, `tabled`, `textwrap`, `unicode-width`,
//! `terminal_size`, `dialoguer`, `inquire` and `color-eyre` MUST NOT
//! appear in this crate's manifest. `tests/bdd_manifest_discipline.rs`
//! asserts it, so the rule is a regression rather than a review opinion.
//!
//! # What is unrepresentable on purpose
//!
//! - **A fabricated bar.** [`Bar::measured`] takes a
//!   [`NonZeroU64`](core::num::NonZeroU64); there is no constructor taking a
//!   percentage, and no field a fraction could be written into. A total that
//!   has not arrived is [`Bar::Indeterminate`], never zero.
//!
//!   ```compile_fail
//!   use xi_view::{Bar, Unit};
//!   // There is no percentage constructor, and never will be.
//!   let _ = Bar::from_percent(Unit::StoreBytes, 50.0);
//!   ```
//!
//!   ```compile_fail
//!   use xi_view::{Bar, Unit};
//!   // A total of zero cannot be passed: `measured` takes a NonZeroU64.
//!   let _ = Bar::measured(Unit::StoreBytes, 512, 0_u64);
//!   ```
//!
//! - **A silent skip.** [`RowState::Skipped`] carries a [`SkipCause`], every
//!   variant of which names a cause. There is no empty variant and no `Option`
//!   to leave `None`.
//!
//!   ```compile_fail
//!   use xi_view::RowState;
//!   // `Skipped` is not a unit variant: there is no cause-free skip.
//!   let state: RowState = RowState::Skipped;
//!   ```
//!
//! - **A silent cap.** [`Listing::capped`] computes the [`Elision`] itself, and
//!   [`Elision`] holds a [`NonZeroUsize`](core::num::NonZeroUsize) plus a
//!   non-optional reason. The *threshold* lives on the component too -
//!   [`HealthCheck::FOLD_LIMIT`], [`InventoryGroup::MEMBER_LIMIT`],
//!   [`StatusList::ROW_LIMIT`] - so none of the collapsing constructors takes a
//!   limit from its caller and six surfaces cannot become six behaviours.
//!
//! - **A refusal that exits zero.** [`Verdict`]'s fields are private and its
//!   only constructors are [`Verdict::would_run`] and
//!   [`Verdict::would_refuse`], so the severity and the sentence cannot
//!   disagree.
//!
//!   ```compile_fail
//!   use xi_view::{Outcome, Verdict};
//!   // A refusal spelled as a warning is not a value that can be built.
//!   let _ = Verdict { outcome: Outcome::Warn, statement: "refuse".into() };
//!   ```
//!
//! - **Cross-block alignment.** [`KeyVal`] owns its rows and exposes
//!   [`KeyVal::key_width`] as a *method over its own rows*. There is no
//!   settable width field and no handle on a sibling block, so "pad these two
//!   blocks to a common column" has nothing to say it with.
//!
//!   ```compile_fail
//!   use xi_view::KeyVal;
//!   let mut block = KeyVal::new();
//!   // There is no shared-width field to set.
//!   block.key_width = 24;
//!   ```
//!
//! - **A failure with no cause.** Every constructor - [`Failure::rejected`],
//!   [`Failure::defect`] and [`Failure::raised`] - takes the cause; there is no
//!   empty one and no setter, so a failure that reached a renderer without its
//!   cause is not a value that exists. The cause is held in one field and
//!   written before anything else, which is "the cause is printed first" as a
//!   property rather than as a habit.
//!
//!   ```compile_fail
//!   use xi_view::{Failure, Layer};
//!   // There is no cause-free constructor.
//!   let _ = Failure::rejected(Layer::Build);
//!   ```
//!
//! - **A folded frame nobody counted.** [`Failure::tracing`] is the only way to
//!   set the trail, it partitions through [`Listing::folding`], which computes
//!   the [`Elision`] itself, and it requires the flag that reveals what it
//!   folded.
//!
//!   ```compile_fail
//!   use xi_view::{Failure, Layer};
//!   let mut failure = Failure::rejected(Layer::Evaluation, "nope");
//!   // The field is private: frames cannot be assigned past the fold.
//!   failure.frames = Vec::new();
//!   ```
//!
//! - **A build failure that withholds its derivation.** [`BuildContext`] keeps
//!   it in a private, non-optional field with no setter, because an operator
//!   cannot ask for a verbosity flag once the build has failed.
//!
//!   ```compile_fail
//!   use xi_view::{BuildContext, Origin};
//!   // There is no constructor that omits the derivation.
//!   let _ = BuildContext::new(Origin::Local);
//!   ```
//!
//! - **A failure filed under another view.** [`View::failure`] takes no
//!   [`ViewName`], so `report.failure` is the only name a failure can carry,
//!   and [`View::report`] will not accept a [`Failure`] in place of a
//!   [`Report`].
//!
//!   ```compile_fail
//!   use xi_view::{Failure, Layer, View, ViewName};
//!   let failure = Failure::rejected(Layer::Cli, "nope");
//!   // A failure is not a report, and `report` is the only named
//!   // constructor.
//!   let _ = View::report(ViewName::StatusReport, failure);
//!   ```
//!
//! - **A `Debug`-spelled value in a plan.** [`PlanRow`] takes a [`Spelling`],
//!   whose constructor rejects a bare `UpperCamel` identifier - a variant name
//!   carries no separator and an operator-typed value almost always does. That
//!   is how `mechanism: SystemManager` stops being reachable without
//!   `github:NixOS/nixpkgs` going with it.
//!
//! - **A rewrite that drops the store path.** [`StoreRewrite::locate`] writes
//!   the openable path and the store path into one value, and [`Location`]'s
//!   fields are private with no setter. "Both, never one" is not a rule a
//!   caller has to keep; it is the only shape the value has.
//!
//!   ```compile_fail
//!   use xi_view::StoreRewrite;
//!   let mut location = StoreRewrite::local_tree("/home/op/host")
//!     .locate("/nix/store/aaa-source/flake.nix", 1, None);
//!   // The field is private: what was rewritten cannot be taken back out.
//!   location.store = None;
//!   ```
//!
//! - **A fabricated store identity.** A span of argv and a file `xi` read from
//!   the filesystem never passed through the store, and there is no field
//!   through which one could be invented for them.
//!
//!   ```compile_fail
//!   use xi_view::{Location, PathRef};
//!   let mut location = Location::on_disk(".xi.toml", 3, None);
//!   // There is nowhere to write a store path a file does not have.
//!   location.store = Some(PathRef::store("/nix/store/aaa-source"));
//!   ```
//!
//! - **A rewrite that never asked which flakeref form resolved.** The store
//!   copy answers to a tree on this machine only for `git+file:` and `path:`; a
//!   `github:` ref fetched somebody else's. There is no constructor that takes
//!   a store path without being told which, because [`StoreRewrite`] *is* the
//!   answer to that question.
//!
//!   ```compile_fail
//!   use xi_view::Location;
//!   // A store path cannot be placed without a form to place it against.
//!   let _ = Location::in_store("/nix/store/aaa-source/flake.nix", 1, None);
//!   ```
//!
//! - **A path wearing two rooting claims.** `./` says "relative to where you
//!   are standing" and `nixpkgs:/` says "relative to that input's root".
//!   [`PathRef`]'s fields are private and its constructors strip any claim a
//!   caller wrote into the path, so `nixpkgs:./lib/modules.nix` - a file in the
//!   input *and* in the local tree - has no value behind it.
//!
//!   ```compile_fail
//!   use xi_view::{PathKind, PathRef};
//!   // The prefix is a spelling, and there is no field to write one into.
//!   let _ = PathRef {
//!     kind: PathKind::Input { input: "nixpkgs".to_owned() },
//!     path: "./lib/modules.nix".to_owned(),
//!   };
//!   ```
//!
//!   ```compile_fail
//!   use xi_view::PathRef;
//!   let mut reference = PathRef::worktree("modules/base.nix");
//!   // Nor one to write it into afterwards.
//!   reference.path = "./modules/base.nix".to_owned();
//!   ```
//!
//! - **A second spelling of a path.** [`PathRef::spelled`] is the only place a
//!   prefix is written, and both renderers call it. A surface that wanted its
//!   own prefix table would have to rebuild the value, and the value carries no
//!   prefix.
//!
//! - **A frame assembled a field at a time.** [`Frame`]'s fields are private
//!   and its three constructors each settle the `:::` row once, at the moment
//!   the frame is made. A frame that has a location but not yet the second
//!   place it is about is not a value that exists, which is what stops a
//!   diagnostic being printed as two stacked frames.
//!
//!   ```compile_fail
//!   use xi_view::{Frame, Location};
//!   let mut frame = Frame::at(Location::on_disk("flake.nix", 1, None));
//!   // The field is private: there is nowhere to write a second place.
//!   frame.beneath = Vec::new();
//!   ```
//!
//! - **A fabricated store path beneath a location.** [`Beneath::Store`] is
//!   derived by [`Frame`] from the [`Location`] it was handed. A caller may
//!   spell the variant and has nothing to put it in: the accessor hands back a
//!   shared slice.
//!
//!   ```compile_fail
//!   use xi_view::{Beneath, Frame, Location, PathRef};
//!   let frame = Frame::at(Location::on_disk(".xi.toml", 3, None));
//!   // `beneath()` is a read: there is no row list to push onto.
//!   frame.beneath().push(Beneath::Store(PathRef::store("/nix/store/aaa")));
//!   ```
//!
//! - **A fifth gutter mark.** [`Gutter`] is four variants, none of them a
//!   vertical rule or a corner, so a renderer reaching for box chrome has to
//!   leave the vocabulary to find any.
//!
//!   ```compile_fail
//!   use xi_view::Gutter;
//!   // There is no mark for a side, because only the top edge is real.
//!   let _ = Gutter::Border;
//!   ```
//!
//! - **A fabricated `file://` link.** [`Location::open_uri`] answers from an
//!   absolute path the rewrite actually knew. A link built from the printed
//!   `./` spelling resolves against the terminal emulator's working directory,
//!   which opens the wrong file or nothing.
//!
//!   ```compile_fail
//!   use xi_view::Location;
//!   let mut location = Location::on_disk("flake.nix", 1, None);
//!   // There is no field to write a guessed working directory into.
//!   location.openable = Some("/guessed/cwd/flake.nix".to_owned());
//!   ```
//!
//! - **A log window selected by position.** The constructor that takes
//!   caller-chosen lines is private. [`LogSelection`] is the only public way to
//!   make one, it holds no offset, head count or tail count, and it is handed
//!   the output whole. "Keep the last 25 lines" - which is what nix does, and
//!   what puts `b07-long-log`'s only real error seventeen lines outside the
//!   window - has nothing to say itself with.
//!
//!   ```compile_fail
//!   use xi_view::{SourceLine, VerbatimOutput};
//!   // There is no public constructor taking the lines a caller picked.
//!   let _ = VerbatimOutput::window("builder", 2002, Vec::<SourceLine>::new());
//!   ```
//!
//!   ```compile_fail
//!   use xi_view::LogSelection;
//!   // Nor one taking a count of lines from either end: "the last 25" is
//!   // a position, and a selection is made of matches.
//!   let _ = LogSelection::tail(25);
//!   ```
//!
//!   ```compile_fail
//!   use xi_view::{LogSelection, Outcome};
//!   // The field is private, and it is the only field: there is nowhere a
//!   // position could be written even if one were added beside it.
//!   let _ = LogSelection { keep: Outcome::Fail };
//!   ```
//!
//! - **An apply command a reader never saw.** [`Applicability::Machine`] is a
//!   tag on the remedy's *own* command, not a second command beside it, so what
//!   xi would run is always the line it printed. There is no field for a hidden
//!   one, which is also what stops a suggestion needing judgement from
//!   acquiring an apply command: [`Remedy::apply_command`] is derived from the
//!   tag and answers `None` for every other applicability.
//!
//!   ```compile_fail
//!   use xi_view::{Applicability, Remedy};
//!   let mut remedy = Remedy::always("xi update", "refresh the inputs");
//!   // `Machine` is a tag, not a carrier: there is no apply command to
//!   // write into it.
//!   remedy.applicability = Applicability::Machine {
//!     apply: "xi fix --apply".to_owned(),
//!   };
//!   ```
//!
//! - **Nix's own advice for a gitignored file.** `git add` on an excluded file
//!   exits zero and does nothing, so [`MissingSource`] derives the remedy from
//!   which case it is rather than taking one. The ignored case is reachable
//!   only through [`MissingSource::ignored`], which demands the [`IgnoreRule`],
//!   and [`MissingSource::remedy`] gives it the forcing form with that rule
//!   named.
//!
//!   ```compile_fail
//!   use xi_view::MissingSource;
//!   // There is no constructor taking a command, so the no-op cannot be
//!   // handed to the case it is a no-op for.
//!   let _ = MissingSource::ignored("secret.nix", "git add secret.nix");
//!   ```
//!
//!   ```compile_fail
//!   use xi_view::{IgnoreRule, MissingSource};
//!   let rule = IgnoreRule::new(".gitignore", 12, "*.nix");
//!   let mut missing = MissingSource::ignored("secret.nix", rule);
//!   // The rule is private: an ignored file cannot be quietly
//!   // downgraded to an untracked one, which restores the no-op.
//!   missing.rule = None;
//!   ```
//!
//!   ```compile_fail
//!   use xi_view::{MissingSource, PathRef};
//!   // The kind is settled by the constructor, not chosen by the caller:
//!   // there is no overload taking an already-kinded path.
//!   let _ = MissingSource::untracked(PathRef::store("/nix/store/aaa-source"));
//!   ```
//!
//! - **A reworded author's message.** A `throw` and an `abort` carry a sentence
//!   a person wrote, and rewording it overrides the one person who knew what
//!   went wrong. [`Failure::raised`] is the only way to either kind, it takes
//!   the message as an [`Authored`] and writes it into the summary unchanged,
//!   and neither value has a setter. The constructor that takes a kind and free
//!   text is private, so "a failure claiming an author, carrying a sentence no
//!   author wrote" is not a value this crate can make.
//!
//!   ```compile_fail
//!   use xi_view::{Failure, FailureKind, Layer};
//!   // The kind-and-text constructor is private: an authored kind
//!   // cannot be paired with a sentence the caller invented.
//!   let _ = Failure::new(Layer::Evaluation, FailureKind::Thrown, "it broke");
//!   ```
//!
//!   ```compile_fail
//!   use xi_view::Authored;
//!   // There is no constructor taking a message and a headline, because
//!   // a headline that is not the message is the defect.
//!   let _ = Authored::thrown("no https in sources.toml", "evaluation failed");
//!   ```
//!
//!   ```compile_fail
//!   use xi_view::Authored;
//!   let mut authored = Authored::aborted("generation index went backwards");
//!   // The field is private: the message cannot be edited afterwards
//!   // either.
//!   authored.message = "internal error".to_owned();
//!   ```
//!
//! - **A "report this" remedy on a `throw`.** A `throw` is the flake declining
//!   an input, which is the flake working; an `abort` is the flake discovering
//!   it was already wrong, which the operator cannot fix by retyping anything.
//!   Only the second earns the remedy, and the remedy is derived from the kind
//!   and the raise site by a private function. There is no public constructor
//!   for it, so a caller cannot obtain it and attach it to the other case.
//!
//!   ```compile_fail
//!   // The derivation is private: the remedy is reachable only through a
//!   // failure whose kind earned it, and the only way to that kind is
//!   // `Authored::aborted`.
//!   use xi_view::failure::report_remedy;
//!   ```
//!
//!   ```compile_fail
//!   use xi_view::{Failure, Layer, Remedies};
//!   let mut failure = Failure::rejected(Layer::Build, "exit 1");
//!   // `remedies` is derived on the way out: there is no set to push a
//!   // hand-written "report this" into behind the model's back.
//!   failure.remedies = Remedies::new();
//!   ```
//!
//! # Rendering, with no terminal
//!
//! The reference renderer sits behind the default-on `plain` feature, so
//! this example is written to compile either way. With the feature off
//! the facade still carries the view models and the [`Renderer`] trait,
//! which is the whole of what a consumer may name.
//!
//! ```
//! # #[cfg(feature = "plain")] {
//! use xi_view::{
//!   Block,
//!   KeyVal,
//!   Outcome,
//!   Plain,
//!   Renderer,
//!   Report,
//!   Subject,
//!   SubjectKind,
//!   Value,
//!   View,
//!   ViewName,
//! };
//!
//! let report = Report::new()
//!   .about(Subject::new(SubjectKind::Flake, "."))
//!   .with(Block::KeyVal(
//!     KeyVal::new()
//!       .with("session", Value::State {
//!         outcome: Outcome::Warn,
//!         text:    "not active".to_owned(),
//!       })
//!       .with("watched", Value::Count {
//!         n:    7,
//!         unit: "files".to_owned(),
//!       }),
//!   ));
//!
//! let view = View::report(ViewName::StatusReport, report);
//! let bytes = Plain::new().render_to_string(&view);
//!
//! assert_eq!(
//!   bytes,
//!   "\
//! view: status.report
//! subject: flake .
//!   session: not active (warn)
//!   watched: 7 files
//! "
//! );
//! # }
//! ```

pub mod components;
pub mod failure;
pub mod json;
pub mod location;
pub mod primitives;
pub mod renderers;
pub mod semantics;
pub mod views;

pub use components::{
  ConfigLocation,
  Envelope,
  Example,
  Finding,
  FlagEntry,
  FlagGroup,
  HealthCheck,
  HostBoard,
  HostRow,
  Inventory,
  InventoryGroup,
  InventoryItem,
  Observation,
  PlanRow,
  ReplTurn,
  ResolvedPlan,
  Step,
  StepBoard,
  StepProgress,
  TurnResult,
  UnitProgress,
  UsageBlock,
  Verdict,
};
pub use failure::{
  Authored,
  BuildContext,
  Failure,
  FailureKind,
  Layer,
  LogSelection,
  OutputSegment,
  VerbatimOutput,
};
pub use json::Json;
pub use location::{Location, StoreRewrite};
pub use primitives::{
  Bar,
  Beneath,
  Change,
  DependencyGraph,
  DeterminateBar,
  Diff,
  DiffMode,
  DiffRow,
  Frame,
  GraphNode,
  Gutter,
  IndeterminateBar,
  KeyVal,
  KeyValRow,
  SourceLine,
  Span,
  StatusList,
  StatusRow,
  Summary,
  Tally,
  Transfers,
  Tree,
  TreeNode,
};
#[cfg(feature = "plain")] pub use renderers::Plain;
pub use renderers::Renderer;
pub use semantics::{
  Absence,
  Applicability,
  ByteSize,
  Elision,
  ElisionReason,
  IgnoreRule,
  Listing,
  MissingSource,
  NotASpelling,
  Note,
  Origin,
  Outcome,
  OutputKind,
  PathKind,
  PathRef,
  Remedies,
  Remedy,
  RowState,
  Rung,
  SkipCause,
  Spelling,
  Subject,
  SubjectKind,
  Timing,
  Unit,
  Value,
};
pub use views::{Band, Block, Board, Body, Report, View, ViewName};
