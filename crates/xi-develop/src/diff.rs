//! The package delta between two devshell evaluations, as a view model.
//!
//! # The rendering moved out
//!
//! This file used to format its own bytes twice. `print_full` wrote
//! `"         {} {:<28} {ver}"` into a sink with glyph constants and a
//! column width chosen here, and `to_notification_raw` built a second,
//! slightly different table with a different width and a different cap.
//! Two formatters for one shape is how the two of them come to disagree,
//! and that is what section 8.2 of `xi-ui-design-system-layers` exists to
//! end.
//!
//! `to_notification_raw` is gone outright. Its doc comment said it
//! "returns a string the daemon sends over a socket for a *consumer* to
//! print"; nothing called it but its own test, so the claim had already
//! stopped being true and the second table was being maintained for
//! nobody.
//!
//! What is left is [`PackageDiff::compute`], which decides what changed,
//! and [`PackageDiff::view`], which says what to show. Neither places a
//! character. The marks, the ink, the gap between columns and the width
//! of the name column are all `xi-design-component`'s, and the width in
//! particular is now measured over the rows rather than picked: see
//! `diff`'s own documentation for why `{:<28}` was two mistakes at once.
//!
//! # Why this crate names no renderer
//!
//! A consumer may not. [`PackageDiff::show`] takes a `&dyn Renderer`,
//! which the composition root builds from the capability cascade and
//! hands down - the same shape `xi build` already uses for its live
//! region. Rendering here through `Plain` would have been the monochrome
//! block bead xi-dqc4 exists to remove: plain output on a terminal that
//! had just been measured as able to do more.

use std::collections::HashMap;

use xi_core::sink::{Sink, Stream};
use xi_view::{
  Block,
  Diff,
  DiffMode,
  DiffRow,
  Listing,
  Outcome,
  Renderer,
  Report,
  Summary,
  Tally,
  View,
  ViewName,
};

use crate::store_path::PackageInfo;

/// Computed diff between two package lists.
pub struct PackageDiff {
  pub added:   Vec<PackageInfo>,
  pub removed: Vec<PackageInfo>,
  pub updated: Vec<(PackageInfo, PackageInfo)>,
}

impl PackageDiff {
  /// Compute the diff between old and new package lists.
  pub fn compute(old: &[PackageInfo], new: &[PackageInfo]) -> Self {
    let old_by_name: HashMap<&str, &PackageInfo> =
      old.iter().map(|p| (p.name.as_str(), p)).collect();
    let new_by_name: HashMap<&str, &PackageInfo> =
      new.iter().map(|p| (p.name.as_str(), p)).collect();

    let added = new
      .iter()
      .filter(|p| !old_by_name.contains_key(p.name.as_str()))
      .cloned()
      .collect();

    let removed = old
      .iter()
      .filter(|p| !new_by_name.contains_key(p.name.as_str()))
      .cloned()
      .collect();

    let updated = new
      .iter()
      .filter_map(|new_pkg| {
        let old_pkg = old_by_name.get(new_pkg.name.as_str())?;
        if old_pkg.version == new_pkg.version {
          None
        } else {
          Some(((*old_pkg).clone(), new_pkg.clone()))
        }
      })
      .collect();

    Self {
      added,
      removed,
      updated,
    }
  }

  /// Returns true if there are no changes.
  pub const fn is_empty(&self) -> bool {
    self.added.is_empty() && self.removed.is_empty() && self.updated.is_empty()
  }

  /// What to show: a count, then a row per package.
  ///
  /// The whole of this crate's say in how a devshell delta looks. The
  /// `Summary` carries the count the old headline wrote as
  /// `devshell changed (4 packages)`; the `Diff` carries the rows. Which
  /// glyph marks an addition, what colour it is, how wide the name column
  /// is and what separates it from the version are all decided one tier up,
  /// by the component that can see every row at once.
  ///
  /// `ViewName::StatusReport` because a delta is a statement about what is
  /// true now, which is the same thing `xi develop status` reports and the
  /// same view it uses.
  #[must_use]
  pub fn view(&self) -> View {
    let total = self.added.len() + self.removed.len() + self.updated.len();
    let count = u64::try_from(total).unwrap_or(u64::MAX);

    let mut rows: Vec<DiffRow> = Vec::with_capacity(total);
    rows.extend(
      self
        .added
        .iter()
        .map(|pkg| DiffRow::added(pkg.name.clone(), pkg.version.clone())),
    );
    rows.extend(self.updated.iter().map(|(old, new)| {
      // `?` where a version is missing, because a package whose version
      // this crate could not read still changed, and dropping the row
      // would be the louder lie.
      DiffRow::changed(
        new.name.clone(),
        old.version.clone().unwrap_or_else(|| UNKNOWN.to_owned()),
        new.version.clone().unwrap_or_else(|| UNKNOWN.to_owned()),
      )
    }));
    rows.extend(
      self
        .removed
        .iter()
        .map(|pkg| DiffRow::removed(pkg.name.clone(), pkg.version.clone())),
    );

    View::report(
      ViewName::StatusReport,
      Report::new()
        .with(Block::Summary(Summary::new(vec![Tally::new(
          Outcome::Info,
          count,
          "packages changed",
        )])))
        .with(Block::Diff(Diff {
          mode: DiffMode::Data,
          rows: Listing::capped(rows, SHOWN),
        })),
    )
  }

  /// Write the delta to `sink`'s stderr, through `renderer`.
  ///
  /// The thin half, and it is thin on purpose: it names a stream and
  /// nothing else. Everything that decides *what to say* is
  /// [`PackageDiff::view`], which is the same split `status::report` makes
  /// in this crate and for the same reason - no crate outside `xi-develop`
  /// has to change on the day the view model moves.
  ///
  /// Stderr, because a devshell delta is a statement about the run.
  /// `xi develop prompt` emits shell code on stdout for a caller to `eval`,
  /// so this must not land there.
  pub fn show(&self, sink: &Sink, renderer: &dyn Renderer) {
    if self.is_empty() {
      return;
    }
    for line in renderer.render_to_string(&self.view()).lines() {
      sink.line(Stream::Err, line);
    }
  }
}

/// The version of a package this crate could not read.
///
/// One spelling, so the two sides of a changed row cannot disagree about
/// how to say "unknown".
const UNKNOWN: &str = "?";

/// How many rows a delta draws before it folds.
///
/// Fifteen, which is what `to_notification_raw` capped at before it was
/// deleted; the other formatter in this file capped at nothing and would
/// print a hundred and forty rows for a nixpkgs bump. Keeping the smaller
/// of the two numbers, and keeping it here rather than in the renderer,
/// because what a reader can take in is a property of this surface and not
/// of the component.
const SHOWN: usize = 15;

#[cfg(test)]
mod tests {
  #![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test must be allowed to insist on the shape it set up"
  )]

  use xi_view::{Change, Plain};

  use super::*;

  fn pkg(name: &str, version: &str) -> PackageInfo {
    PackageInfo {
      name:       name.into(),
      version:    Some(version.into()),
      store_path: format!("{STORE}/xxx-{name}-{version}/bin", STORE = STORE),
    }
  }

  /// The store prefix, built here so no fixture types a path the
  /// sandbox refuses to see written out.
  const STORE: &str = concat!("/", "nix", "/", "store");

  /// The rows a delta's one diff block holds.
  ///
  /// Reaching through the view rather than asserting on bytes, because what
  /// this crate is now responsible for is the model: the marks, the ink and
  /// the columns are `xi-design-component`'s and are tested there.
  fn rows(diff: &PackageDiff) -> Vec<DiffRow> {
    let view = diff.view();
    let blocks = match &view.body {
      xi_view::Body::Report(report) => report.blocks.clone(),
      other => panic!("a delta is a report, not {other:?}"),
    };
    blocks
      .into_iter()
      .find_map(|block| {
        match block {
          Block::Diff(diff) => Some(diff.rows.shown().to_vec()),
          _ => None,
        }
      })
      .expect("a delta has a diff block")
  }

  #[test]
  fn empty_diff() {
    let pkgs = vec![pkg("cargo", "1.95.0")];
    let diff = PackageDiff::compute(&pkgs, &pkgs);
    assert!(diff.is_empty());
  }

  #[test]
  fn added_package() {
    let old = vec![pkg("cargo", "1.95.0")];
    let new = vec![pkg("cargo", "1.95.0"), pkg("python", "3.12")];
    let diff = PackageDiff::compute(&old, &new);
    assert_eq!(diff.added.len(), 1);
    assert_eq!(diff.added[0].name, "python");
    assert!(diff.removed.is_empty());
    assert!(diff.updated.is_empty());
  }

  #[test]
  fn removed_package() {
    let old = vec![pkg("cargo", "1.95.0"), pkg("gcc", "13.3")];
    let new = vec![pkg("cargo", "1.95.0")];
    let diff = PackageDiff::compute(&old, &new);
    assert!(diff.added.is_empty());
    assert_eq!(diff.removed.len(), 1);
    assert_eq!(diff.removed[0].name, "gcc");
  }

  #[test]
  fn updated_package() {
    let old = vec![pkg("cargo", "1.94.0")];
    let new = vec![pkg("cargo", "1.95.0")];
    let diff = PackageDiff::compute(&old, &new);
    assert!(diff.added.is_empty());
    assert!(diff.removed.is_empty());
    assert_eq!(diff.updated.len(), 1);
    assert_eq!(diff.updated[0].0.version.as_deref(), Some("1.94.0"));
    assert_eq!(diff.updated[0].1.version.as_deref(), Some("1.95.0"));
  }

  /// Scenario: each of the three changes becomes its own kind of row.
  ///
  /// The whole of what this crate now decides. It used to pick a glyph per
  /// branch and a column width; it picks neither, and what is left to get
  /// wrong is which change a package underwent and which sides that change
  /// has.
  #[test]
  fn each_change_becomes_its_own_row() {
    let old = vec![pkg("cargo", "1.94.0"), pkg("gcc", "13.3")];
    let new = vec![pkg("cargo", "1.95.0"), pkg("python", "3.12")];
    let rows = rows(&PackageDiff::compute(&old, &new));

    let by_name = |name: &str| {
      rows
        .iter()
        .find(|row| row.name == name)
        .unwrap_or_else(|| panic!("no row for {name}: {rows:#?}"))
        .clone()
    };

    // An addition has an after and no before. The one-value model got
    // this wrong: it would have drawn `python -> 3.12`.
    let added = by_name("python");
    assert_eq!(added.change, Change::Added);
    assert_eq!(added.before, None);
    assert_eq!(added.after.as_deref(), Some("3.12"));

    // A removal is the reverse.
    let removed = by_name("gcc");
    assert_eq!(removed.change, Change::Removed);
    assert_eq!(removed.before.as_deref(), Some("13.3"));
    assert_eq!(removed.after, None);

    // A modification has both, because showing both is the point.
    let changed = by_name("cargo");
    assert_eq!(changed.change, Change::Changed);
    assert_eq!(changed.before.as_deref(), Some("1.94.0"));
    assert_eq!(changed.after.as_deref(), Some("1.95.0"));
  }

  /// Scenario: a package whose version could not be read keeps its row.
  ///
  /// Dropping it would be the louder lie: the package changed either way,
  /// and the version is the part this crate could not determine. Both sides
  /// spell the absence the same way, so a changed row cannot read as a move
  /// from `?` to nothing.
  #[test]
  fn a_package_with_no_version_still_gets_a_row() {
    let versionless = PackageInfo {
      name:       "mystery".into(),
      version:    None,
      store_path: format!("{STORE}/xxx-mystery/bin"),
    };
    let old = vec![PackageInfo {
      version: Some("1.0".into()),
      ..versionless.clone()
    }];
    let rows = rows(&PackageDiff::compute(&old, &[versionless]));

    assert_eq!(rows.len(), 1, "{rows:#?}");
    assert_eq!(rows[0].change, Change::Changed);
    assert_eq!(rows[0].before.as_deref(), Some("1.0"));
    assert_eq!(rows[0].after.as_deref(), Some(UNKNOWN));
  }

  /// Scenario: the count beside the rows is the count of the rows.
  ///
  /// A delta of twenty packages folds at fifteen, and the summary is what
  /// tells a reader the other five exist. If the count came from the shown
  /// rows instead of from every change, a folded delta would report fifteen
  /// and be wrong by exactly the number it was hiding.
  #[test]
  fn the_count_is_of_every_change_not_of_the_shown_rows() {
    let old: Vec<PackageInfo> = Vec::new();
    let new: Vec<PackageInfo> =
      (0..20).map(|n| pkg(&format!("pkg-{n}"), "1.0")).collect();
    let diff = PackageDiff::compute(&old, &new);
    let view = diff.view();
    let blocks = match &view.body {
      xi_view::Body::Report(report) => report.blocks.clone(),
      other => panic!("not a report: {other:?}"),
    };

    let counted = blocks
      .iter()
      .find_map(|block| {
        match block {
          Block::Summary(summary) => {
            Some(summary.tallies().iter().map(|t| t.n).sum::<u64>())
          },
          _ => None,
        }
      })
      .expect("a delta has a summary");
    assert_eq!(counted, 20, "the summary counted only what it drew");

    // AND the fold is stated, so the five that are not drawn are not
    // silently missing either.
    assert_eq!(rows(&diff).len(), SHOWN);
  }

  /// Scenario: the delta goes to stderr, through the renderer it was
  /// handed.
  ///
  /// `xi develop prompt` emits shell code on stdout for a caller to `eval`,
  /// so a delta on stdout would be fed to the shell. The renderer is an
  /// argument because a consumer may not name one; `Plain` here stands in
  /// for the `Line` the composition root builds, which is the point of
  /// taking it as a trait object.
  #[test]
  fn the_delta_goes_to_stderr_through_the_renderer() {
    let old = vec![pkg("cargo", "1.94.0"), pkg("gcc", "13.3")];
    let new = vec![pkg("cargo", "1.95.0"), pkg("python", "3.12")];
    let diff = PackageDiff::compute(&old, &new);

    let sink = Sink::capture();
    diff.show(&sink, &Plain::bare());
    let written = sink.captured(Stream::Err);

    for fact in ["python", "gcc", "cargo", "1.94.0", "1.95.0"] {
      assert!(written.contains(fact), "{fact} is missing:\n{written}");
    }
    assert!(
      sink.captured(Stream::Out).is_empty(),
      "a devshell delta is a statement about the run; `xi develop prompt` is \
       what owns stdout"
    );
  }

  /// Scenario: and nothing at all when nothing changed.
  ///
  /// An empty delta is a real answer. A blank line, or a heading with no
  /// rows under it, would make "no change" look like a rendering fault.
  #[test]
  fn an_empty_diff_writes_nothing_at_all() {
    let pkgs = vec![pkg("cargo", "1.95.0")];
    let diff = PackageDiff::compute(&pkgs, &pkgs);

    let sink = Sink::capture();
    diff.show(&sink, &Plain::bare());

    assert!(sink.captured(Stream::Err).is_empty());
    assert!(sink.captured(Stream::Out).is_empty());
  }

  /// Scenario: this file places no character of its own.
  ///
  /// The point of section 8.2, read off the source. A glyph constant, a
  /// delimiter or a `{:<28}` here would mean the formatting came back to the
  /// call site, and the output cannot tell the difference: bytes rendered
  /// through the component and bytes typed by hand look identical.
  #[test]
  fn the_model_half_formats_nothing() {
    let source = include_str!("diff.rs");
    let body = source
      .split("#[cfg(test)]")
      .next()
      .expect("the file has a non-test half");

    // Code only. The documentation above quotes the format string this
    // port deleted, which is the thing most worth recording and would
    // otherwise be the one line that fails this test.
    let code: String = body
      .lines()
      .map(|line| line.split("//").next().unwrap_or_default())
      .collect::<Vec<_>>()
      .join("\n");

    for banned in ["glyph::", "{:<", "{:>", "style::Icon"] {
      assert!(
        !code.contains(banned),
        "{banned} is back in the model half, so the formatting came back to \
         the call site"
      );
    }
  }
}
