//! `xi doctor` as a `doctor.report`.
//!
//! The third consumer port. [`view`] is pure: it takes the checks that
//! already ran and returns a [`View`], consulting no terminal and no
//! flake. `doctor.rs` keeps the half that reads `flake.lock`, shells out
//! to `nix flake metadata` and probes the git tree.
//!
//! # Why the remedy is keyed on the check code
//!
//! `xi-output-state`'s "A remedy belongs to the finding, not to the row"
//! scenario records the defect this port removes: `xi doctor` on the xi
//! flake printed ``Run `xi update` to refresh`` seven times, once per
//! stale input, because the remedy was a sentence inside each
//! instance's message. A sentence cannot be deduplicated; a
//! [`Remedy`] can.
//!
//! The key is [`CheckResult::code`], not the title and not the message.
//! The code is already the check's stable identity - it is the public
//! `.xi.toml` `[doctor.rules]` key, documented not to change across
//! releases - so keying on it means a reworded message cannot silently
//! drop a remedy, and two checks cannot accidentally share one.
//!
//! # Why the table is short on purpose
//!
//! [`remedy_for`] answers for one check. The other twenty-five report
//! conditions with no single command that fixes them: a missing
//! `meta.platforms` is an edit to the package, not an invocation. A
//! remedy invented for the sake of a full table would be advice xi
//! cannot stand behind, and "a prohibition without a measurement is not
//! landed" cuts both ways. Adding a row here is the whole cost of
//! giving a check a remedy.

use xi_view::{
  Block,
  HealthCheck,
  Observation,
  Remedy,
  Report,
  Subject,
  SubjectKind,
  View,
  ViewName,
};

use crate::doctor::{CheckResult, CheckStatus};

/// The remedy for a check, when one command fixes every instance of it.
///
/// Keyed on the stable `[doctor.rules]` code. See the module docs for
/// why this is one entry rather than twenty-six.
#[must_use]
pub fn remedy_for(code: &str) -> Option<Remedy> {
  match code {
    "input-freshness" => {
      Some(Remedy::always("xi update", "refresh the stale inputs"))
    },
    "require-signed-unenforced" => {
      Some(Remedy::always(
        "programs.xi.sources.gitops.enable = true",
        "run the gitops daemon, the one path that refuses today",
      ))
    },
    "unverified-adopt" => {
      Some(Remedy::always(
        "xi deploy --adopt --allowed-signer '<ssh public key>' <remote-url>",
        "re-adopt against an explicit trust root",
      ))
    },
    "obtained-git-root-redundant" => {
      Some(Remedy::always(
        "rm <the git-root link the finding names>",
        "the system closure roots git now; the transient root only pins a \
         second copy",
      ))
    },
    _ => None,
  }
}

/// Turn one check result into an observation.
///
/// The message becomes the *instance* detail, the name becomes the
/// finding's title, and the code carries both the grouping identity and
/// the remedy lookup.
fn observation(result: &CheckResult) -> Observation {
  let (outcome, detail) = match &result.status {
    CheckStatus::Ok(msg) => (xi_view::Outcome::Ok, msg),
    CheckStatus::Warn(msg) => (xi_view::Outcome::Warn, msg),
    CheckStatus::Fail(msg) => (xi_view::Outcome::Fail, msg),
  };
  let observation =
    Observation::new(result.code, result.name, outcome, detail.clone());
  match remedy_for(result.code) {
    Some(remedy) => observation.with_remedy(remedy),
    None => observation,
  }
}

/// Build the `doctor.report` view for `results`.
///
/// Pure: same checks in, same bytes out, on any machine.
///
/// The fold, the worst-first ordering, the capped instance list and the
/// tally are all [`HealthCheck::folded`]'s; this function chooses the
/// subject and the remedies and nothing else. That is deliberate - the
/// fold threshold lives on the component so six surfaces cannot become
/// six behaviours.
#[must_use]
pub fn view(flake_ref: &str, results: &[CheckResult]) -> View {
  let health = HealthCheck::folded(results.iter().map(observation));
  let remedies = health.remedies();
  let report = Report::new()
    .about(Subject::new(SubjectKind::Flake, flake_ref))
    .with(Block::HealthCheck(health))
    .remedying_all(&remedies);
  View::report(ViewName::DoctorReport, report)
}
