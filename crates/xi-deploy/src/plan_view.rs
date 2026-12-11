//! `xi deploy --dry` as a `plan.dry`.
//!
//! The fifth consumer port, and the one carrying two success criteria.
//!
//! # SC-ODS-018: a printed value is a value the operator could type
//!
//! The replaced `format_plan` rendered four of its five rows through
//! `{:?}`, so `xi deploy -n` answered `mechanism: SystemManager` and
//! `build strategy: Closure`. Those are Rust variant names. The flag
//! that sets them spells them `system-manager` and `closure`.
//!
//! The spellings here are not a second table. Every one of these enums
//! is a [`clap::ValueEnum`], so clap already owns the exact string the
//! parser accepts, and [`spelling`] reads it back out of
//! [`ValueEnum::to_possible_value`]. A hand-written match would be a
//! second place to forget when a variant is added; this cannot drift
//! from the flag because it *is* the flag's own definition.
//!
//! [`Spelling`] rejects a bare `UpperCamel` identifier, so even if that
//! mechanism were bypassed, `SystemManager` could not be built into a
//! row.
//!
//! # SC-ODS-022: a dry run exits non-zero when the real run would refuse
//!
//! `xi deploy -n` printed `destination: refuse (NotAdopted)` and exited
//! 0 - it described a run that would not happen and called that
//! success. [`Verdict::would_refuse`] carries the severity with the
//! sentence, and `View::is_failure` is what the caller exits on, so the
//! two cannot disagree.

use clap::ValueEnum;
use xi_view::{
  Block,
  Outcome,
  PlanRow,
  Remedy,
  Report,
  ResolvedPlan,
  Rung,
  Spelling,
  Verdict,
  View,
  ViewName,
};

use crate::{
  decision::{Decision, LocalReason, RefuseReason},
  plan::DeployPlan,
};

/// Which rung of the precedence ladder supplied a value.
///
/// Not optional anywhere: "a value with no provenance is a value nobody
/// can change". The four rungs are the four ways `xi deploy` can learn
/// a setting, and each names the thing an operator would edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
  /// An explicit flag on this invocation.
  Flag(&'static str),
  /// xi's own default, because no flag and no file said otherwise.
  Default,
  /// Probed from this host's state.
  HostState,
  /// The decision tree resolved it from the facts.
  DecisionTree,
}

impl Source {
  /// The rung, as the documentation spells it.
  #[must_use]
  pub fn rung(self) -> Rung {
    match self {
      Self::Flag(flag) => Rung::from_file("flag", flag),
      Self::Default => Rung::named("built-in default"),
      Self::HostState => Rung::named("host state"),
      Self::DecisionTree => Rung::named("decision tree"),
    }
  }
}

/// Where each resolved row came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Provenance {
  /// Which rung supplied the scope.
  pub scope:      Source,
  /// Which rung supplied the mechanism.
  pub mechanism:  Source,
  /// Which rung supplied the backend.
  pub backend:    Source,
  /// Which rung supplied the build strategy.
  pub build_mode: Source,
}

/// The exact string clap's parser accepts for `value`.
///
/// The single source of truth for SC-ODS-018. See the module docs.
#[must_use]
pub fn spelling<T: ValueEnum>(value: &T) -> String {
  value
    .to_possible_value()
    .map_or_else(|| "unknown".to_owned(), |v| v.get_name().to_owned())
}

/// `text` as a [`Spelling`].
///
/// [`Spelling::new`] rejects exactly one shape: alphanumerics only with
/// an uppercase first character, which is a Rust variant name and
/// nothing else. Every value reaching here comes from
/// [`ValueEnum::to_possible_value`] or from an `as_str`, all of them
/// kebab-case, so the first attempt is the one that runs.
///
/// Should a variant name ever reach this - the exact bug SC-ODS-018
/// exists to prevent - it is labelled rather than printed bare. The
/// label starts with a lowercase letter, which is not the rejected
/// shape, so the second attempt always succeeds and the loop runs at
/// most twice. A dry run is not a place to panic, and no `expect` here
/// could be discharged by the type.
fn spelled(text: String) -> Spelling {
  let mut candidate = text;
  loop {
    match Spelling::new(candidate) {
      Ok(spelling) => return spelling,
      Err(rejected) => {
        candidate = format!("not typeable: {}", rejected.offending);
      },
    }
  }
}

/// What a local activation is, in words.
const fn local_reason(reason: LocalReason) -> &'static str {
  match reason {
    LocalReason::FleetMember => "this host is itself an inventory entry",
    LocalReason::Dirty => {
      "the tree is dirty, so untested changes activate here first"
    },
    LocalReason::NothingToFanOutTo => "there is no fleet to fan out to",
    LocalReason::Forced => "`--local` forced it",
  }
}

/// Why the plan refuses, in words rather than as a variant name.
const fn refuse_reason(reason: RefuseReason) -> &'static str {
  match reason {
    RefuseReason::NotAdopted => {
      "this scope has adopted no config remote, so there is nothing to \
       activate or roll out"
    },
  }
}

/// The verdict: what would happen, stated first because the rest is moot.
#[must_use]
pub fn verdict(decision: &Decision) -> Verdict {
  match decision {
    Decision::ActivateLocal(reason) => {
      Verdict::would_run(format!(
        "would activate this host locally, because {}",
        local_reason(*reason)
      ))
    },
    Decision::RolloutFleet { targets, .. } if targets.is_empty() => {
      Verdict::would_run("would roll out to the whole discovered fleet")
    },
    Decision::RolloutFleet { targets, .. } => {
      Verdict::would_run(format!("would roll out to {}", targets.join(", ")))
    },
    Decision::Refuse(reason) => {
      Verdict::would_refuse(format!("would refuse: {}", refuse_reason(*reason)))
    },
  }
}

/// Build the `plan.dry` view.
///
/// Pure: same plan in, same bytes out.
#[must_use]
pub fn view(plan: &DeployPlan, provenance: Provenance) -> View {
  let mechanism = plan
    .mechanism
    .map_or_else(|| "none detected".to_owned(), |m| spelling(&m));

  let rows = vec![
    PlanRow::new(
      "scope",
      spelled(spelling(&plan.scope)),
      provenance.scope.rung(),
    ),
    PlanRow::new("mechanism", spelled(mechanism), provenance.mechanism.rung()),
    PlanRow::new(
      "backend",
      spelled(plan.backend.as_str().to_owned()),
      provenance.backend.rung(),
    ),
    PlanRow::new(
      "build strategy",
      spelled(spelling(&plan.build_mode)),
      provenance.build_mode.rung(),
    ),
  ];

  let verdict = verdict(&plan.decision);
  let refuses = verdict.would_not_run();
  let mut report =
    Report::new().with(Block::ResolvedPlan(ResolvedPlan { verdict, rows }));

  if refuses {
    report = report.remedying(Remedy::always(
      "xi deploy --adopt <remote-url>",
      "adopt a config remote for this scope",
    ));
  }

  View::report(ViewName::PlanDry, report)
}

/// Whether this plan would refuse, which is what decides the exit code.
///
/// Read off the [`Verdict`] rather than re-matched on the [`Decision`],
/// so the sentence the operator reads and the status the shell reads
/// come from one place.
#[must_use]
pub fn would_refuse(plan: &DeployPlan) -> bool {
  verdict(&plan.decision).would_not_run()
}

/// The severity of a plan, for a caller that wants it without the view.
#[must_use]
pub fn outcome(plan: &DeployPlan) -> Outcome {
  verdict(&plan.decision).outcome()
}
