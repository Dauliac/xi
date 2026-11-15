use std::collections::HashMap;

use xi_core::{
  glyph,
  sink::{Sink, Stream},
};

use super::common;
use crate::{
  branches::BranchPlan,
  github::{
    BranchReachability,
    BranchReachabilityStatus,
    PullRequest,
    PullRequestState,
  },
};

pub fn print(
  prs: &[PullRequest],
  plans: &[BranchPlan],
  reachability_by_pr: &[Vec<BranchReachability>],
  sink: &Sink,
) {
  for ((pr, plan), reachability) in
    prs.iter().zip(plans).zip(reachability_by_pr)
  {
    // Monochrome since task 14.2: the title used to be blue and the state
    // blue/red/green. The state's own `as_str` is now the whole rendering,
    // so the human and JSON surfaces cannot drift apart.
    sink.line(
      Stream::Out,
      format_args!(
        "{} ({}) {}",
        pr.title,
        pr.state.as_str(),
        common::hyperlink(&format!("#{}", pr.number), &pr.url),
      ),
    );

    if matches!(pr.state, PullRequestState::Merged)
      && pr.merge_commit_sha.is_some()
    {
      print_branch_reachability(reachability, plan.summary_targets(), sink);
    }
  }
}

/// The `   <last-child><rule> ` stem every reachability line hangs off.
///
/// Composed out of [`glyph`]'s rows rather than typed, so the two
/// characters are the vocabulary the table governs; task 14.5 forbids a
/// crate choosing its own. It is one place rather than four because the
/// four lines are one shape, not because the shape is private vocabulary.
fn branch_stem() -> String {
  format!("   {}{} ", glyph::TREE_LAST_CHILD, glyph::RULE)
}

fn print_branch_reachability(
  reachability: &[BranchReachability],
  summary_targets: &[String],
  sink: &Sink,
) {
  let reachability_by_branch = reachability
    .iter()
    .map(|branch| (branch.branch.as_str(), branch))
    .collect::<HashMap<_, _>>();
  let summary_reachability = summary_targets
    .iter()
    .filter_map(|branch| reachability_by_branch.get(branch.as_str()).copied())
    .collect::<Vec<_>>();

  let reached = summary_reachability
    .iter()
    .filter(|branch| {
      matches!(branch.status, BranchReachabilityStatus::Contains)
    })
    .map(|branch| branch.branch.as_str())
    .collect::<Vec<_>>();
  let unknown = summary_reachability
    .iter()
    .filter(|branch| {
      matches!(branch.status, BranchReachabilityStatus::Unknown(_))
    })
    .copied()
    .collect::<Vec<_>>();

  let stem = branch_stem();

  if reached.is_empty() && !unknown.is_empty() {
    sink.line(Stream::Out, format_args!("{stem}Reachable in: Unknown"));
  } else if reached.is_empty() {
    sink.line(Stream::Out, format_args!("{stem}Reachable in: None"));
  } else {
    let branches = reached.join(", ");
    sink.line(Stream::Out, format_args!("{stem}Reachable in: {branches}"));
  }

  if !unknown.is_empty() {
    let branches = unknown
      .iter()
      .map(|branch| format_unknown_check(branch))
      .collect::<Vec<_>>()
      .join(", ");

    sink.line(
      Stream::Out,
      format_args!("{stem}Unknown checks: {branches}"),
    );
  }
}

fn format_unknown_check(branch: &BranchReachability) -> String {
  let error = match &branch.status {
    BranchReachabilityStatus::Unknown(error) => error,
    BranchReachabilityStatus::Contains | BranchReachabilityStatus::Missing => {
      return branch.branch.clone();
    },
  };
  let error = error.lines().next().unwrap_or("unknown error");
  let mut chars = error.chars();
  let truncated = chars.by_ref().take(96).collect::<String>();
  let error = if chars.next().is_some() {
    format!("{truncated}...")
  } else {
    truncated
  };

  format!("{} ({error})", branch.branch)
}
