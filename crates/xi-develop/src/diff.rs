//! The package delta between two devshell evaluations, and the two ways
//! it gets shown.
//!
//! # Section 14 in this file
//!
//! [`PackageDiff::print_full`] was the crate's only `yansi` consumer: it
//! painted its three delta markers green, yellow and red. Task 14.2
//! removed the ink, and the markers that were left behind as bare `"+"`,
//! `"~"` and `"-"` literals were exactly the per-call-site vocabulary task
//! 14.5 exists to end, so they now resolve out of [`xi_core::glyph`] like
//! every other character this crate prints. A delta marker chosen at a
//! call site is the same defect as an ink chosen at a call site, whichever
//! code point it lands on.
//!
//! The two renderings stay separate on purpose and are not worth merging
//! here: [`PackageDiff::to_notification_raw`] returns a string the daemon
//! sends over a socket for a *consumer* to print, while
//! [`PackageDiff::print_full`] writes to this process's stderr through the
//! sink it is handed. They differ in column width and in how many entries
//! they elide, and reconciling that is a rendering decision for `xi-ui`,
//! not for a diff.

use std::{collections::HashMap, time::Duration};

use xi_core::{
  glyph,
  sink::{Sink, Stream},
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

  /// Format as plain text for notification (`Notification::render` adds
  /// prefix/color).
  pub fn to_notification_raw(
    &self,
    target: &str,
    duration: Duration,
  ) -> String {
    let target_str = if target == "default" {
      String::new()
    } else {
      format!(" '{target}'")
    };

    let mut lines = vec![format!(
      "devshell{target_str} updated ({:.1}s):",
      duration.as_secs_f64()
    )];

    let max_display = 15;
    let mut count = 0;
    let total = self.added.len() + self.updated.len() + self.removed.len();

    for pkg in &self.added {
      if count >= max_display {
        break;
      }
      let ver = pkg.version.as_deref().unwrap_or("");
      lines.push(format!(
        "  {} {:<24} {ver}",
        xi_core::style::Icon::Added.render(),
        pkg.name
      ));
      count += 1;
    }
    for (old, new) in &self.updated {
      if count >= max_display {
        break;
      }
      let old_v = old.version.as_deref().unwrap_or("?");
      let new_v = new.version.as_deref().unwrap_or("?");
      lines.push(format!(
        "  {} {:<24} {old_v} {} {new_v}",
        xi_core::style::Icon::Changed.render(),
        new.name,
        glyph::TRANSITION,
      ));
      count += 1;
    }
    for pkg in &self.removed {
      if count >= max_display {
        break;
      }
      let ver = pkg.version.as_deref().unwrap_or("");
      lines.push(format!(
        "  {} {:<24} {ver}",
        xi_core::style::Icon::Removed.render(),
        pkg.name
      ));
      count += 1;
    }
    if total > max_display {
      lines.push(format!("  ... and {} more", total - max_display));
    }
    lines.join("\n")
  }

  /// Write the full `dix`-style delta to `sink`'s stderr.
  ///
  /// Monochrome since task 14.2: the three markers used to be painted
  /// green, yellow and red, and they are now distinguished only by which
  /// glyph row they come from. That is the whole point of keeping the
  /// delta markers in [`xi_core::glyph`] even though all three are ASCII:
  /// when the ink comes back on the far side of the capability cascade, it
  /// attaches to the row rather than to this call site.
  ///
  /// Stderr, because a devshell delta is a statement about the run.
  /// Something downstream is reading stdout (`xi develop prompt` emits
  /// shell code there), so this must not land on it.
  pub fn print_full(&self, sink: &Sink) {
    if self.is_empty() {
      return;
    }

    let total = self.added.len() + self.removed.len() + self.updated.len();
    crate::ui::info(sink, format!("devshell changed ({total} packages)"));

    for pkg in &self.added {
      let ver = pkg.version.as_deref().unwrap_or("");
      sink.line(
        Stream::Err,
        format_args!(
          "         {} {:<28} {ver}",
          glyph::DELTA_ADDED,
          pkg.name
        ),
      );
    }

    for (old, new) in &self.updated {
      let old_v = old.version.as_deref().unwrap_or("?");
      let new_v = new.version.as_deref().unwrap_or("?");
      sink.line(
        Stream::Err,
        format_args!(
          "         {} {:<28} {old_v} {} {new_v}",
          glyph::DELTA_CHANGED,
          new.name,
          glyph::TRANSITION,
        ),
      );
    }

    for pkg in &self.removed {
      let ver = pkg.version.as_deref().unwrap_or("");
      sink.line(
        Stream::Err,
        format_args!(
          "         {} {:<28} {ver}",
          glyph::DELTA_REMOVED,
          pkg.name
        ),
      );
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn pkg(name: &str, version: &str) -> PackageInfo {
    PackageInfo {
      name:       name.into(),
      version:    Some(version.into()),
      store_path: format!("/nix/store/xxx-{name}-{version}/bin"),
    }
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

  #[test]
  fn print_full_writes_table_governed_markers_to_stderr() {
    let old = vec![pkg("cargo", "1.94.0"), pkg("gcc", "13.3")];
    let new = vec![pkg("cargo", "1.95.0"), pkg("python", "3.12")];
    let diff = PackageDiff::compute(&old, &new);

    let sink = Sink::capture();
    diff.print_full(&sink);
    let written = sink.captured(Stream::Err);

    // The three delta markers, each resolved from the one table.
    assert!(written.contains(&format!("{} python", glyph::DELTA_ADDED)));
    assert!(written.contains(&format!("{} cargo", glyph::DELTA_CHANGED)));
    assert!(written.contains(&format!("{} gcc", glyph::DELTA_REMOVED)));
    // And the transition between the two versions.
    assert!(written.contains(&format!("1.94.0 {} 1.95.0", glyph::TRANSITION)));

    assert!(
      sink.captured(Stream::Out).is_empty(),
      "a devshell delta is a statement about the run; `xi develop prompt` is \
       what owns stdout"
    );
  }

  #[test]
  fn print_full_is_monochrome() {
    let old = vec![pkg("cargo", "1.94.0")];
    let new = vec![pkg("cargo", "1.95.0")];
    let diff = PackageDiff::compute(&old, &new);

    let sink = Sink::capture();
    diff.print_full(&sink);

    assert!(
      !sink.captured(Stream::Err).contains('\u{1b}'),
      "task 14.2 removed the green/yellow/red ink from these markers; an \
       escape here means it came back"
    );
  }

  #[test]
  fn an_empty_diff_writes_nothing_at_all() {
    let pkgs = vec![pkg("cargo", "1.95.0")];
    let diff = PackageDiff::compute(&pkgs, &pkgs);

    let sink = Sink::capture();
    diff.print_full(&sink);

    assert!(sink.captured(Stream::Err).is_empty());
    assert!(sink.captured(Stream::Out).is_empty());
  }

  #[test]
  fn notification_format() {
    let old = vec![pkg("cargo", "1.94.0")];
    let new = vec![pkg("cargo", "1.95.0"), pkg("python", "3.12")];
    let diff = PackageDiff::compute(&old, &new);
    let notif =
      diff.to_notification_raw("default", Duration::from_secs_f64(2.3));
    assert!(notif.contains("updated"));
    assert!(notif.contains("python"));
    assert!(notif.contains("1.94.0"));
    assert!(notif.contains("1.95.0"));
  }
}
