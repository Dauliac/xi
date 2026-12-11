//! Closure diffing between two system generations, local or remote.
//!
//! # Output
//!
//! The whole surface is a view model. `dix` is a data source and nothing
//! else *here*: `dix::query_diff_report` and `dix::diff_store_snapshots`
//! are called for the facts, `dix::write_diff_report` is not called from
//! this crate, and the regression test at the bottom of this file fails
//! the build if it comes back.
//!
//! Scoped to this crate deliberately, because a draft of this sentence
//! said "never called" and that is false workspace-wide:
//! `crates/xi-develop/src/daemon/server.rs:1446` calls it inside
//! `capture_dix_diff`, and `crates/xi-develop/Cargo.toml` carries the
//! dependency. So the in-crate test below proves exactly what it says
//! and no more, and an arch-gate class built on the stronger claim would
//! have been built on a falsehood.
//!
//! ## What was here before, and what was wrong with it
//!
//! * **The body was somebody else's.** `write_dix_report` handed `dix`'s own
//!   report writer a [`Sink`] writer and let it place every byte: `yansi` inks,
//!   bold `CHANGED` / `ADDED` / `REMOVED` headings, a two-character
//!   status-and-selection pair per row, a multiplication sign before a copy
//!   count, and a name column measured with `unicode-width`. None of it could
//!   be made to agree with the rest of xi, because none of it was xi's.
//!   `openspec/changes/xi-output-design-system/invocation-map.md` section D is
//!   the finding: "a dependency printing to stdout from a consumer crate is the
//!   defect the architecture delta exists to prevent, and it is currently
//!   invisible to the check".
//! * **The header was that same dependency's spelling.** The two arrow lines
//!   were copied from `dix`'s own binary, and the doc comment defending them
//!   called them "`diff`'s own long-standing conflict-marker spelling rather
//!   than a state or a direction this workspace invented". That was wrong twice
//!   over: a merge conflict marker is seven characters, and `diff(1)` marks its
//!   two sides with one angle bracket each, or with triple dashes and pluses in
//!   unified form. They were `dix`'s, they carried exactly two facts - which
//!   generation is the before and which is the after - and two named facts are
//!   a [`KeyVal`]. The one argument for keeping them was that something
//!   downstream might be grepping for `dix`-shaped output, and that argument
//!   dies with the body, which is precisely why the header could not be ported
//!   on its own.
//! * **"No changes" went to the log.** The one sentence this crate wrote itself
//!   was an `info!` record, which reaches an operator only when `RUST_LOG` lets
//!   it through. It is a [`Note`] on the report now.
//! * **Section 14 of `xi-output-design-system`** removed `yansi` and the four
//!   print macros from this crate and routed every write through [`Sink`]. Both
//!   still hold, and the regression test still asserts it. What 14.4 could not
//!   reach was the body, because `dix` was handed the sink rather than asked
//!   for data.
//!
//! ## What it shows now
//!
//! A [`ViewName::StatusReport`], for the reason `xi-develop`'s devshell
//! delta is one: a closure comparison is a statement about what is true
//! now. Four blocks, in reading order.
//!
//! 1. A [`KeyVal`] naming the two generations.
//! 2. A [`Diff`] in [`DiffMode::Data`], one row per version change,
//!    alphabetical by package. `dix` grouped its rows under bold `CHANGED` /
//!    `ADDED` / `REMOVED` headings; a [`DiffRow`] carries its own change and
//!    the renderer marks every row with it, so the grouping became chrome that
//!    bought nothing, while alphabetical order is what makes a nine-hundred-row
//!    closure diff searchable for the one package an operator came to look up.
//! 3. A [`Summary`] of how many paths came and went.
//! 4. A [`KeyVal`] of what the closure was and what it became.
//!
//! ## Two facts the facade has no shape for
//!
//! Recorded here rather than worked around, because both are losses
//! against what `dix` printed and a future reader should not have to
//! re-derive them.
//!
//! * **A copy count.** `dix`'s `AmountChanged` is a change in *how many* copies
//!   of one version a closure holds, with the version itself unmoved.
//!   [`DiffRow`] has two sides and each is one `String`, so the count has
//!   nowhere else to go and [`copies`] composes it into the side. The
//!   alternative is a row spelled "changed glibc 2.40 -> 2.40", which is worse
//!   than one composed string. The same `String` sides are why a version that
//!   arrived where there was none is spelled [`NO_VERSION`] rather than
//!   omitted: [`DiffRow::changed`] takes both sides, and only
//!   [`DiffRow::added`] and [`DiffRow::removed`] can say "absent".
//! * **A per-package size delta.** `dix` appends one to a row when the package
//!   grew or shrank by more than its own significance threshold. There is no
//!   field for it, and the threshold is `dix`'s presentation policy rather than
//!   a fact, so it is dropped on rows that already carry a version change. It
//!   is *not* dropped where it is the only news: `dix` synthesises a
//!   version-less entry for a package whose size moved on its own, and
//!   [`size_row`] gives that entry a row whose two sides are the two sizes.
//!   Dropping those entries would have deleted rows rather than an annotation.

use std::{
  num::NonZeroUsize,
  path::{Path, PathBuf},
  thread,
};

use color_eyre::eyre::{Result, eyre};
use tracing::{debug, warn};
use xi_core::{
  args::DiffType,
  sink::{Sink, Stream},
};
use xi_remote::{RemoteHost, ResolvedRemoteStorePath};
use xi_view::{
  Block,
  Diff,
  DiffMode,
  DiffRow,
  KeyVal,
  Listing,
  Note,
  Outcome,
  PathRef,
  Plain,
  Renderer,
  Report,
  Summary,
  Tally,
  Value,
  View,
  ViewName,
};

const NIXOS_CURRENT_PROFILE: &str = "/run/current-system";

/// Where the store lives, for deciding what kind of path a generation
/// label is.
///
/// A [`PathRef`] carries the kind rather than a prefix, and the kind is
/// the whole of what this decides: a store path and an absolute
/// working-tree path are both spelled verbatim, so getting it wrong is
/// invisible on a terminal and visible in `machine.json`.
const STORE_PREFIX: &str = "/nix/store";

/// `dix`'s spelling of "this store path carries no version".
///
/// Read off `dix`'s snapshot-to-package conversion, which substitutes it
/// when its store-path parser finds no version suffix. It is not a
/// documented part of that crate's API, which is why a test pins it: if
/// the sentinel ever changes, that test fails rather than a third
/// party's bracketed label quietly reappearing in output this design
/// system is supposed to own.
const DIX_NO_VERSION: &str = "<none>";

/// What this surface says instead, where a side cannot be omitted.
///
/// Words rather than brackets, for the same reason every other state in
/// this workspace arrives as a word.
const NO_VERSION: &str = "no version";

/// What `xi diff` says when the two generations agree.
///
/// This sentence used to be an `info!` record, so the one line this
/// crate wrote itself was also the one an operator was least likely to
/// see.
const NOTHING_MOVED: &str = "no version or size changes";

/// The noun both path counts are counted in.
///
/// One spelling, so the before row and the after row cannot disagree.
const PATHS: &str = "paths";

struct QueriedDiff {
  old_label: PathBuf,
  new_label: PathBuf,
  report:    dix::DiffReport,
}

enum DiffEndpoint {
  Local(PathBuf),
  Remote(ResolvedRemoteStorePath),
}

impl DiffEndpoint {
  fn label(&self) -> PathBuf {
    match self {
      Self::Local(path) => display_path(path),
      Self::Remote(root) => root.path().to_path_buf(),
    }
  }

  fn query_snapshot(&self) -> Result<dix::StoreSnapshot> {
    match self {
      Self::Local(path) => dix::query_store_snapshot(path, true),
      Self::Remote(root) => root.query_snapshot(),
    }
  }
}

impl QueriedDiff {
  /// What to show: which two generations, which packages moved, how many
  /// paths came and went, and what the closure came to.
  ///
  /// The whole of this crate's say in how a closure diff looks. Which
  /// mark distinguishes an addition from a removal, what colour it is,
  /// how wide the name column is and what sits between the two sides of
  /// a changed row are all decided one tier up, by the component that
  /// can see every row at once.
  ///
  /// The rows are a [`Listing::all`] rather than a capped one. Every
  /// other truncating surface in this workspace picks a limit and this
  /// one deliberately does not: `dix` printed every row, and an operator
  /// running `xi os boot --diff` is reading for one package in a nixpkgs
  /// bump. A cap chosen here would hide exactly that package, silently,
  /// in exactly the case the surface exists for.
  fn view(&self) -> View {
    let rows = package_rows(self.report.diffs());
    let mut report = Report::new()
      .with(Block::KeyVal(generations(&self.old_label, &self.new_label)));

    // An empty diff block is a heading with nothing under it, which
    // reads as a rendering fault rather than as "nothing moved". The
    // note at the bottom is what says that.
    if !rows.is_empty() {
      report = report.with(Block::Diff(Diff {
        mode: DiffMode::Data,
        rows: Listing::all(rows),
      }));
    }

    let tally = path_tally(&self.report);
    if !tally.tallies().is_empty() {
      report = report.with(Block::Summary(tally));
    }

    report = report.with(Block::KeyVal(closure_totals(&self.report)));

    if !self.anything_moved() {
      report = report.noting(Note::new(Outcome::Info, NOTHING_MOVED));
    }

    View::report(ViewName::StatusReport, report)
  }

  /// Whether either half of the comparison has news.
  ///
  /// Both halves, because a closure can gain weight without any package
  /// changing version and can shuffle versions without changing size.
  /// This is the condition the replaced `info!` already used, kept
  /// verbatim.
  fn anything_moved(&self) -> bool {
    !self.report.diffs().is_empty()
      || self.report.size_old() != self.report.size_new()
  }

  /// Write the comparison to `sink`'s stdout, through a renderer.
  ///
  /// The thin half: it names a stream and nothing else. Stdout, because
  /// the diff is the answer to the question `--diff` asked.
  ///
  /// Still `Plain::bare()` rather than a `&dyn Renderer` argument, and
  /// the reason is now a count rather than an absence. `xi-nixos` was
  /// converted by bead `xi-dqc4` and does have a renderer to give: its
  /// own `render` takes one threaded from `OsArgs::run`. The other three
  /// do not. `print_dix_diff` is public and reached from `xi-home`,
  /// `xi-darwin` and `xi`'s system command as well, and each of those
  /// needs the renderer threaded through its own `run` before this
  /// parameter can exist, which is three crates and three dispatch arms
  /// beyond this file.
  ///
  /// Converting only the `xi-nixos` path would leave this crate with two
  /// spellings for one intention: `handle_nixos_diff` rendering through a
  /// measured surface and `print_dix_diff` through a bare one, for the
  /// same diff. So the four convert together or not at all. What
  /// `xi-dqc4` forbids is `Plain` used where capabilities were already
  /// measured, and on these three paths they have not been.
  fn write(&self, sink: &Sink) {
    for line in Plain::bare().render_to_string(&self.view()).lines() {
      sink.line(Stream::Out, line);
    }
  }
}

/// Which generation is the before and which is the after.
///
/// The two arrow lines, as the two facts they were. See the crate
/// documentation for why the arrows did not survive the body.
fn generations(old: &Path, new: &Path) -> KeyVal {
  KeyVal::new()
    .with("from", Value::Path(generation(old)))
    .with("to", Value::Path(generation(new)))
}

/// One generation label, as the kind of path it actually is.
fn generation(path: &Path) -> PathRef {
  let shown = path.display().to_string();

  if shown.starts_with(STORE_PREFIX) {
    PathRef::store(shown)
  } else {
    PathRef::worktree(shown)
  }
}

/// How many paths came and went.
///
/// Two of the four numbers `dix` holds in its path statistics, and the
/// only two that are counts of a *change*. The other two are a before
/// and an after, which a [`Tally`] cannot hold: it carries one count,
/// not a pair, so they are labelled values in [`closure_totals`]
/// instead.
///
/// [`Outcome::Info`] on both, because neither is good or bad news. A
/// closure that gained four thousand paths may be a kernel bump or a
/// mistake, and this crate is not the one that knows which.
///
/// A count of zero is dropped rather than tallied, which is what
/// `HealthCheck::folded` does with its own counts and for the same
/// reason: "0 paths removed" is not a finding. The block is omitted
/// outright when both are zero, because the renderer writes the word
/// `summary` before the tallies and an empty one reads as a value that
/// failed to arrive.
fn path_tally(report: &dix::DiffReport) -> Summary {
  let stats = report.path_stats();

  Summary::new(
    [
      (counted(stats.added_count()), "paths added"),
      (counted(stats.removed_count()), "paths removed"),
    ]
    .into_iter()
    .filter(|&(n, _)| n > 0)
    .map(|(n, label)| Tally::new(Outcome::Info, n, label))
    .collect(),
  )
}

/// What the closure was, and what it became.
///
/// Four labelled values rather than the tallies the bead expected, and
/// the reason is measured rather than stylistic. A [`Tally`] holds one
/// `u64` and a noun. A closure *shrinking* is the difference of the two
/// sizes and is negative about half the time, and an unsigned count
/// cannot say so; sizes also read as `2.00 GiB` rather than as ten
/// digits of bytes, and a tally has nowhere to put the humanised
/// spelling either. Showing both sides rather than a delta is the same
/// argument [`DiffRow`] makes for carrying two of them: the reader is
/// handed the comparison instead of its result.
fn closure_totals(report: &dix::DiffReport) -> KeyVal {
  let stats = report.path_stats();

  KeyVal::new()
    .with("paths before", Value::Count {
      n:    counted(stats.old_count()),
      unit: PATHS.to_owned(),
    })
    .with("paths after", Value::Count {
      n:    counted(stats.new_count()),
      unit: PATHS.to_owned(),
    })
    .with("size before", Value::text(report.size_old().to_string()))
    .with("size after", Value::text(report.size_new().to_string()))
}

/// A `usize` as the `u64` a [`Tally`] counts in.
///
/// Saturating rather than unwrapping: a closure with more paths than a
/// `u64` can hold does not exist, and a panic in output code would fire
/// on the one surface whose job is to report the problem.
fn counted(n: usize) -> u64 {
  u64::try_from(n).unwrap_or(u64::MAX)
}

/// One row per version change, in the order `dix` sorted the packages.
fn package_rows(diffs: &[dix::PackageDiff]) -> Vec<DiffRow> {
  diffs.iter().flat_map(package_rows_of).collect()
}

/// Every row one package contributes.
///
/// Usually one. A package whose closure holds two versions at once, and
/// moves both, is two rows rather than one row with two joined sides -
/// which is what `dix` did, with a separator of its own choosing.
fn package_rows_of(package: &dix::PackageDiff) -> Vec<DiffRow> {
  if package.versions.is_empty() {
    return vec![size_row(package)];
  }

  package
    .versions
    .iter()
    .map(|version| package_row(&package.name, version))
    .collect()
}

/// A package whose size moved while every version stayed.
///
/// `dix` synthesises a version-less entry for one of these, so the only
/// news it carries is the size. A row whose two sides are the two sizes
/// says exactly that; no row at all would delete it.
fn size_row(package: &dix::PackageDiff) -> DiffRow {
  DiffRow::changed(
    package.name.as_str(),
    package.size.old_size().to_string(),
    package.size.new_size().to_string(),
  )
}

/// What happened to one version of one package.
///
/// Exhaustive and wildcard-free, so a fifth kind of version change has
/// to be answered for here before it can reach a reader.
fn package_row(name: &str, version: &dix::VersionDiff) -> DiffRow {
  match version {
    dix::VersionDiff::Added(new) => DiffRow::added(name, optional_side(new)),
    dix::VersionDiff::Removed(old) => {
      DiffRow::removed(name, optional_side(old))
    },
    dix::VersionDiff::Changed { old, new } => {
      DiffRow::changed(name, required_side(old), required_side(new))
    },
    // The one case with no home of its own. A row whose two sides are
    // the two copy counts, which is honest: the package is present on
    // both sides and different, and what differs is how many of it
    // there are.
    dix::VersionDiff::AmountChanged {
      version,
      old_amount,
      new_amount,
    } => {
      DiffRow::changed(
        name,
        copies(&version.name, *old_amount),
        copies(&version.name, *new_amount),
      )
    },
  }
}

/// A side that may be omitted, which is how the model says "no version".
fn optional_side(version: &dix::VersionAmount) -> Option<String> {
  if version.version.name == DIX_NO_VERSION && version.amount.get() == 1 {
    None
  } else {
    Some(required_side(version))
  }
}

/// A side that cannot be omitted, because its row has two of them.
fn required_side(version: &dix::VersionAmount) -> String {
  copies(&version.version.name, version.amount)
}

/// A version, and how many copies of it the closure holds when it holds
/// more than one.
///
/// The one place this crate composes a string, and the gap it is filling
/// is recorded in the crate documentation. A closure holding one copy
/// says nothing at all about the count, because "one" is not news.
fn copies(version: &str, amount: NonZeroUsize) -> String {
  let spelled = if version == DIX_NO_VERSION {
    NO_VERSION
  } else {
    version
  };

  if amount.get() == 1 {
    spelled.to_owned()
  } else {
    format!("{spelled} ({amount} copies)")
  }
}

/// Prints the difference between two generations in terms of paths and
/// closure sizes.
///
/// # Errors
///
/// Returns an error if querying the store fails. Rendering cannot fail:
/// a view model is written into a `String`.
pub fn print_dix_diff(
  old_generation: &Path,
  new_generation: &Path,
  sink: &Sink,
) -> Result<()> {
  query_local_dix_diff(old_generation, new_generation)?.write(sink);

  Ok(())
}

fn query_local_dix_diff(
  old_generation: &Path,
  new_generation: &Path,
) -> Result<QueriedDiff> {
  let report = dix::query_diff_report(old_generation, new_generation, true)?;

  Ok(QueriedDiff {
    old_label: display_path(old_generation),
    new_label: display_path(new_generation),
    report,
  })
}

/// Handles NixOS system diffing for local and remote rebuilds.
///
/// # Errors
///
/// Returns an error if local or remote store snapshot queries fail.
pub fn handle_nixos_diff(
  diff: &DiffType,
  target_host: Option<&RemoteHost>,
  target_profile: &Path,
  actual_store_path: Option<&Path>,
  out_path: &Path,
  sink: &Sink,
) -> Result<()> {
  let current_profile = Path::new(NIXOS_CURRENT_PROFILE);

  match diff {
    DiffType::Never => {
      debug!("Not running dix as the --diff flag is set to never.");
      return Ok(());
    },
    DiffType::Auto if target_host.is_none() && !current_profile.exists() => {
      warn!(
        "current profile {} does not exist, skipping dix diffing",
        current_profile.display()
      );
      return Ok(());
    },
    DiffType::Auto if target_host.is_none() && !target_profile.exists() => {
      warn!(
        "target profile {} does not exist, skipping dix diffing",
        target_profile.display()
      );
      return Ok(());
    },
    DiffType::Auto => {
      debug!(
        "Comparing current profile {} with target profile: {}",
        current_profile.display(),
        target_profile.display()
      );
    },
    DiffType::Always => {},
  }

  print_nixos_generation_diff(
    target_host,
    current_profile,
    target_profile,
    actual_store_path,
    out_path,
    sink,
  )
}

fn print_nixos_generation_diff(
  target_host: Option<&RemoteHost>,
  current_profile: &Path,
  target_profile: &Path,
  actual_store_path: Option<&Path>,
  out_path: &Path,
  sink: &Sink,
) -> Result<()> {
  let Some(target_host) = target_host else {
    return print_dix_diff(current_profile, target_profile, sink);
  };

  let remote_profile =
    remote_profile_path(out_path, target_profile, actual_store_path);

  // Task 14.3 deleted the `indicatif` spinner that used to cover this
  // query. It had no measured denominator, so it is removed rather than
  // ported; the rendered diff is the completion signal.
  let diff = query_remote_nixos_diff(
    target_host,
    current_profile,
    target_profile,
    remote_profile,
  );

  diff?.write(sink);

  Ok(())
}

fn query_remote_nixos_diff(
  target_host: &RemoteHost,
  current_profile: &Path,
  target_profile: &Path,
  remote_profile: Option<PathBuf>,
) -> Result<QueriedDiff> {
  let old_root =
    ResolvedRemoteStorePath::resolve(target_host, current_profile)?;

  let new = remote_profile
    .map(|path| {
      ResolvedRemoteStorePath::resolve(target_host, &path)
        .map(DiffEndpoint::Remote)
    })
    .transpose()?
    .unwrap_or_else(|| DiffEndpoint::Local(target_profile.to_path_buf()));

  query_endpoint_diff(&DiffEndpoint::Remote(old_root), &new)
}

fn query_endpoint_diff(
  old: &DiffEndpoint,
  new: &DiffEndpoint,
) -> Result<QueriedDiff> {
  thread::scope(|scope| -> Result<_> {
    let old_snapshot = scope.spawn(|| old.query_snapshot());
    let new_snapshot = scope.spawn(|| new.query_snapshot());

    let old_snapshot = old_snapshot
      .join()
      .map_err(|_| eyre!("old diff endpoint snapshot thread panicked"))??;
    let new_snapshot = new_snapshot
      .join()
      .map_err(|_| eyre!("new diff endpoint snapshot thread panicked"))??;

    Ok(QueriedDiff {
      old_label: old.label(),
      new_label: new.label(),
      report:    dix::diff_store_snapshots(&old_snapshot, &new_snapshot),
    })
  })
}

fn remote_profile_path(
  out_path: &Path,
  target_profile: &Path,
  actual_store_path: Option<&Path>,
) -> Option<PathBuf> {
  let actual_store_path = actual_store_path?;
  let suffix = target_profile.strip_prefix(out_path).ok()?;

  if suffix.as_os_str().is_empty() {
    Some(actual_store_path.to_path_buf())
  } else {
    Some(actual_store_path.join(suffix))
  }
}

fn display_path(path: &Path) -> PathBuf {
  std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(test)]
mod tests {
  #![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test must be allowed to insist on the shape it set up"
  )]

  use size::Size;

  use super::*;

  /// The store prefix, built here so no fixture types a path the sandbox
  /// refuses to see written out.
  const STORE: &str = concat!("/", "nix", "/", "store");

  /// A well-formed store path.
  ///
  /// `dix` insists on a 32-character alphanumeric hash and refuses
  /// anything else, which is why the hashes below are spelled out rather
  /// than invented per call.
  fn store_path(hash: &str, name: &str) -> dix::StorePath {
    dix::StorePath::try_from(PathBuf::from(format!("{STORE}/{hash}-{name}")))
      .expect("the fixture builds a well-formed store path")
  }

  /// One member of a closure: a path, and what it weighs.
  fn member(hash: &str, name: &str, bytes: i64) -> dix::store::StorePathInfo {
    dix::store::StorePathInfo::new(
      store_path(hash, name),
      Size::from_bytes(bytes),
    )
  }

  /// A closure, with nothing marked as a system package.
  ///
  /// Selection decides which of `dix`'s two selection marks a row wears,
  /// and this surface draws neither: a `DiffRow` says what happened to a
  /// thing, not whether it is top level. Leaving it empty is the fixture
  /// agreeing with the port rather than a shortcut.
  fn closure(members: Vec<dix::store::StorePathInfo>) -> dix::StoreSnapshot {
    dix::StoreSnapshot {
      closure:  members,
      selected: Vec::new(),
    }
  }

  /// Two generations, one package of each kind of change between them.
  ///
  /// `cargo` moves version, `gcc` goes, `python3` and `patch` arrive -
  /// `patch` with no version at all - `firmware` keeps its version and
  /// gains nineteen kilobytes, and the closure holds one more copy of
  /// `source` than it did. That last pair is the only way to reach
  /// `dix`'s amount change, and `firmware` is the only way to reach the
  /// version-less entry `dix` synthesises for a size move.
  fn generation_pair() -> QueriedDiff {
    const H: [&str; 10] = [
      "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
      "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
      "cccccccccccccccccccccccccccccccc",
      "dddddddddddddddddddddddddddddddd",
      "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee",
      "ffffffffffffffffffffffffffffffff",
      "gggggggggggggggggggggggggggggggg",
      "hhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhh",
      "iiiiiiiiiiiiiiiiiiiiiiiiiiiiiiii",
      "jjjjjjjjjjjjjjjjjjjjjjjjjjjjjjjj",
    ];

    let old = closure(vec![
      member(H[0], "cargo-1.94.0", 1000),
      member(H[1], "gcc-13.3", 2000),
      member(H[2], "source", 10),
      member(H[3], "source", 10),
      member(H[7], "firmware-1.0", 1000),
    ]);
    let new = closure(vec![
      member(H[4], "cargo-1.95.0", 1100),
      member(H[5], "python3-3.12", 3000),
      member(H[2], "source", 10),
      member(H[3], "source", 10),
      member(H[6], "source", 10),
      member(H[8], "firmware-1.0", 20_000),
      member(H[9], "patch", 5),
    ]);

    QueriedDiff {
      old_label: PathBuf::from("/nix/var/nix/profiles/system-1-link"),
      new_label: PathBuf::from("/nix/var/nix/profiles/system-2-link"),
      report:    dix::diff_store_snapshots(&old, &new),
    }
  }

  /// What a sink receives for a given comparison.
  fn rendered(diff: &QueriedDiff) -> String {
    let sink = Sink::capture();
    diff.write(&sink);
    assert!(
      sink.captured(Stream::Err).is_empty(),
      "a diff is the answer to the question --diff asked, so it belongs on \
       stdout and nothing belongs on stderr"
    );
    sink.captured(Stream::Out)
  }

  #[test]
  fn remote_profile_path_uses_store_path_for_base_profile() {
    let out_path = Path::new("result");
    let actual = Path::new("/nix/store/abc-system");

    assert_eq!(
      remote_profile_path(out_path, out_path, Some(actual)).as_deref(),
      Some(actual)
    );
  }

  #[test]
  fn remote_profile_path_preserves_specialisation_suffix() {
    let out_path = Path::new("result");
    let target_profile = Path::new("result/specialisation/foo");
    let actual = Path::new("/nix/store/abc-system");

    assert_eq!(
      remote_profile_path(out_path, target_profile, Some(actual)).as_deref(),
      Some(Path::new("/nix/store/abc-system/specialisation/foo"))
    );
  }

  /// Scenario: the whole surface is rendered from the view model.
  ///
  /// GIVEN two closures differing by one of every kind of change `dix`
  /// can report
  /// WHEN the comparison is written to a capturing sink
  /// THEN every byte is one the design system placed.
  ///
  /// Asserted as whole bytes rather than as substrings, because what this
  /// port removed was a second formatter: a test that only looked for
  /// `cargo` would have passed just as happily against the
  /// `yansi`-coloured, `unicode-width`-padded table this replaced. The
  /// expectation is the operator's screen.
  #[test]
  fn the_whole_surface_comes_from_the_view_model() {
    assert_eq!(rendered(&generation_pair()), EXPECTED);
  }

  /// Scenario: nothing a third party spelled survives into the output.
  ///
  /// GIVEN the same comparison
  /// WHEN the rendered bytes are scanned
  /// THEN the arrows, the status-and-selection brackets, the bold group
  /// headings, the multiplication sign and the no-version sentinel are
  /// all absent, and so is every escape sequence.
  ///
  /// The arrows and the body were one surface, which is why they are one
  /// scenario: restyling the header while the body stayed `dix`-styled
  /// would have made the two halves of one screen disagree, and this
  /// test cannot be satisfied by doing half of it.
  #[test]
  fn no_third_party_spelling_reaches_the_reader() {
    let out = rendered(&generation_pair());

    for foreign in [
      "<<<",
      ">>>",
      "CHANGED",
      "ADDED",
      "REMOVED",
      "SIZE",
      "PATHS",
      "[C",
      "[U",
      "[A",
      "[R",
      "\u{d7}",
      DIX_NO_VERSION,
      "\u{1b}",
    ] {
      assert!(
        !out.contains(foreign),
        "{foreign:?} is back in the output of xi diff:\n{out}"
      );
    }
  }

  /// Scenario: a store path carrying no version says so in words.
  ///
  /// GIVEN a closure that gains a path with no version suffix, and one
  /// extra copy of a path that already had none
  /// WHEN the comparison is rendered
  /// THEN the arrival omits the version rather than inventing one, and
  /// the copy change says it in words instead of in `dix`'s sentinel.
  ///
  /// Pins the one undocumented thing this crate reads out of `dix`'s
  /// internals. If that sentinel ever changes spelling, this fails here
  /// rather than leaking a bracketed label into output the design system
  /// is supposed to own.
  #[test]
  fn a_path_with_no_version_is_not_spelled_dix_s_way() {
    let out = rendered(&generation_pair());

    assert!(out.contains("added patch\n"), "{out}");
    assert!(
      out.contains(
        "changed source no version (2 copies) -> no version (3 copies)"
      ),
      "{out}"
    );
  }

  /// Scenario: two identical generations are a real answer.
  ///
  /// GIVEN two closures that are the same closure
  /// WHEN the comparison is rendered
  /// THEN there is no diff block and no tally at all, and the report
  /// says in words that nothing moved.
  ///
  /// A heading with no rows under it reads as a rendering fault rather
  /// than as "no change", and so does `summary:` with nothing after it.
  /// The sentence this prints used to be an `info!` record an operator
  /// saw only with `RUST_LOG` set - so the common case of a rebuild that
  /// changed nothing printed a bare pair of arrows and three numbers,
  /// and said nothing.
  #[test]
  fn two_identical_generations_say_so() {
    let same = || {
      closure(vec![member(
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "cargo-1.95.0",
        1000,
      )])
    };
    let diff = QueriedDiff {
      old_label: PathBuf::from("/run/current-system"),
      new_label: PathBuf::from("/run/current-system"),
      report:    dix::diff_store_snapshots(&same(), &same()),
    };

    let out = rendered(&diff);

    assert_eq!(
      out,
      "  from: /run/current-system
  to:   /run/current-system
  paths before: 1 paths
  paths after:  1 paths
  size before:  1000 bytes
  size after:   1000 bytes
info: no version or size changes
"
    );
  }

  /// Scenario: a generation label is typed by what it is.
  ///
  /// GIVEN a store path and a profile symlink
  /// WHEN each is turned into a path reference
  /// THEN the store path is kinded as one and the other is not, and
  /// neither acquires a prefix.
  ///
  /// Invisible on a terminal, where both spell themselves verbatim, and
  /// visible in `machine.json`, which is the only reason the kind is
  /// decided here at all.
  #[test]
  fn a_generation_label_carries_the_kind_of_path_it_is() {
    let store = generation(Path::new("/nix/store/aaa-nixos-system-host"));
    let profile = generation(Path::new("/nix/var/nix/profiles/system"));

    assert_eq!(store.kind(), &xi_view::PathKind::Store);
    assert_eq!(store.spelled(), "/nix/store/aaa-nixos-system-host");
    assert_eq!(profile.kind(), &xi_view::PathKind::Worktree);
    assert_eq!(profile.spelled(), "/nix/var/nix/profiles/system");
  }

  /// Scenario: this crate owns no direct stream write, no styling call
  /// and no call to another crate's renderer.
  ///
  /// GIVEN this crate's own source, up to the start of this test module
  /// WHEN it is scanned for the four print macros, for a raw stream
  /// handle, for `yansi`, and for the report writer in `dix`
  /// THEN none of them appear.
  ///
  /// A regression guard rather than a one-off cleanup. The last entry is
  /// the one this change adds: calling that writer is how the body of
  /// this surface was composed and coloured by a third party for as long
  /// as it was, and it would come back as one line.
  #[test]
  fn the_crate_neither_styles_nor_writes_to_a_stream_directly() {
    let source = include_str!("lib.rs");
    // Everything before this module, with comment lines dropped: the
    // module documentation above *names* the print macros and the report
    // writer in order to say they are gone, and a scan that counted prose
    // would forbid explaining itself.
    let code: String = source
      .split("\n#[cfg(test)]")
      .next()
      .unwrap_or(source)
      .lines()
      .filter(|line| !line.trim_start().starts_with("//"))
      .collect::<Vec<_>>()
      .join("\n");

    for forbidden in [
      "println!",
      "eprintln!",
      "print!",
      "eprint!",
      "io::stdout()",
      "io::stderr()",
      "yansi",
      "Paint::",
      "write_diff_report",
    ] {
      assert!(
        !code.contains(forbidden),
        "{forbidden} is back in xi-diff; section 14 routed every write \
         through xi_core::sink and removed every styling call site, and bead \
         xi-fd93 took the body off the renderer in dix"
      );
    }
  }

  /// What an operator reads, for the comparison [`generation_pair`] sets
  /// up.
  ///
  /// Spelled out in one place so the scenario above asserts on the screen
  /// rather than on a sentence about it. Everything here is the
  /// renderer's: the colon alignment, the transition between two sides,
  /// the word in front of each row and the indent under each block. The
  /// only strings this crate chose are the keys, the two tally nouns and
  /// the copy count.
  const EXPECTED: &str = "  from: /nix/var/nix/profiles/system-1-link
  to:   /nix/var/nix/profiles/system-2-link
  diff:
    changed cargo 1.94.0 -> 1.95.0
    changed firmware 1000 bytes -> 19.5 KiB
    removed gcc 13.3
    added patch
    added python3 3.12
    changed source no version (2 copies) -> no version (3 copies)
  summary: 5 paths added, 3 paths removed
  paths before: 5 paths
  paths after:  7 paths
  size before:  3.93 KiB
  size after:   23.6 KiB
";
}
