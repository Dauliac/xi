//! The committed baseline and the ratchet.
//!
//! The baseline is a file, not a constant, for one reason: section 14 is a
//! demolition, so the numbers move every day. A constant would make every
//! step of the demolition a source edit in two places. A file lets the gate
//! say "you removed eleven call sites, re-record" and lets review see the
//! ratchet move in the diff.
//!
//! The ratchet only ever turns one way. A dimension that *rises* fails the
//! build. A dimension that *falls* passes, and is reported, but the file is
//! rewritten only by an explicit `--bless`, never as a side effect of a
//! passing run.
//!
//! `--bless` is not an escape hatch from the direction. It records a tree
//! that is at or below the committed ceiling and refuses a tree that is
//! above it, so there is no single command that absorbs a regression. A
//! deliberate rise is a hand edit of this file, which is what makes it
//! visible in review.

use std::{
  collections::BTreeMap,
  fs,
  path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::rules::{CLASS_ORDER, ClassCount, Inventory, UI_DEFINITION_CRATES};

/// Where the baseline lives, relative to the workspace root.
pub const RELATIVE_PATH: &str = "crates/xtask/inventory-baseline.json";

/// Absolute path of the baseline for a workspace at `root`.
#[must_use]
pub fn path(root: &Path) -> PathBuf {
  root.join(RELATIVE_PATH)
}

/// One dimension that rose above its recorded value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
  /// Class key.
  pub class:     String,
  /// Dimension name: `occurrences`, `lines`, `files` or `crates`.
  pub dimension: &'static str,
  /// What the tree has today.
  pub live:      usize,
  /// What the baseline recorded.
  pub recorded:  usize,
}

/// The committed counts.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Baseline {
  /// Human-readable preamble, carried in the file so a reader who opens it
  /// without this module to hand still knows what the numbers mean.
  pub note:    Vec<String>,
  /// Class key to recorded count.
  pub classes: BTreeMap<String, ClassCount>,
}

impl Baseline {
  /// Capture the counts a scan just produced.
  #[must_use]
  pub fn from_inventory(inventory: &Inventory) -> Self {
    Self {
      note:    vec![
        "Baseline for `xtask inventory`, the ad-hoc-presentation gate of \
         openspec/changes/xi-output-design-system task 14.1."
          .to_owned(),
        "Every dimension here is a ceiling: the gate fails the build when the \
         live tree exceeds one."
          .to_owned(),
        // Interpolated, never spelled out. This line named five crates
        // while `UI_DEFINITION_CRATES` named four for as long as it took
        // bead xi-w0ie to notice, and a note that misreports the gate's
        // own exemption is worse than no note: it is the first thing a
        // reader checks their mental model against.
        format!(
          "The target is zero outside the UI definition ({}).",
          UI_DEFINITION_CRATES.join(", ")
        ),
        "Ratchet down with `cargo run -p xtask -- inventory --bless`. It is \
         never rewritten silently, and a bless refuses outright when any \
         dimension rose: the ratchet cannot be turned backwards by the same \
         command that turns it forwards."
          .to_owned(),
        "Counting rules, exclusions and known blind spots: \
         crates/xtask/src/inventory/rules.rs."
          .to_owned(),
        "Where these numbers differ from the three tasks.md section 14 \
         records, the difference is explained rather than silent. The live \
         figure in each explanation is interpolated from the scan that wrote \
         this file, so an explanation cannot go stale while the classes below \
         move:"
          .to_owned(),
        format!(
          "yansi: {} call sites in {} files today, where section 14's first \
           hand count recorded 249 in 26. That measurement matched `.method(` \
           only, so five UFCS calls in xi-develop (`Paint::green(\"+\")`, and \
           one whole file, src/diff.rs) were invisible. `x.green()` and \
           `Paint::green(&x)` are one ink decision in two spellings, and both \
           now count - otherwise the ceiling could be lowered by rewriting \
           one as the other.",
          figure(inventory, "yansi-styling", "occurrences"),
          figure(inventory, "yansi-styling", "files"),
        ),
        format!(
          "stream-writes: {} writes in {} files today, where section 14's \
           first hand count recorded 395 in 48. Eleven of those were never \
           operator-facing: xtask's 6 (the gate's own reporter, now exempt), \
           3 doc-comment mentions and 2 sites inside `#[cfg(test)]`. The file \
           that drops out is crates/xi-core/src/nix_value.rs, whose only \
           match was the doc-comment one.",
          figure(inventory, "stream-writes", "occurrences"),
          figure(inventory, "stream-writes", "files"),
        ),
        format!(
          "glyph-literals: {} lines today, where section 14 records 450. \
           Those are different quantities, not a correction: 450 is lines \
           carrying a non-ASCII character ANYWHERE, comments and doc prose \
           included, which this gate reports but never ratchets (see \
           `reported, never ratcheted` in the report). The ratcheted number \
           is lines carrying one inside a string or char literal, which is \
           the subset task 14.5 actually replaces, and task 14.5 is sized by \
           that subset.",
          figure(inventory, "glyph-literals", "lines"),
        ),
        "Counting convention for yansi, stated because re-deriving it the \
         other way gives a very different number: a call site is one builder \
         METHOD. `Paint::new(x)` and `Style::new()` are entry points, not \
         call sites; counting those too would report 473."
          .to_owned(),
      ],
      classes: inventory.counts.clone(),
    }
  }

  /// Read the baseline from `path`.
  ///
  /// # Errors
  ///
  /// Fails if the file cannot be read or is not valid JSON.
  pub fn read(path: &Path) -> Result<Self, String> {
    let text = fs::read_to_string(path)
      .map_err(|e| format!("read {}: {e}", path.display()))?;
    serde_json::from_str(&text)
      .map_err(|e| format!("parse {}: {e}", path.display()))
  }

  /// Write the baseline to `path`, with a trailing newline.
  ///
  /// # Errors
  ///
  /// Fails if the file cannot be written.
  pub fn write(&self, path: &Path) -> Result<(), String> {
    let mut text = serde_json::to_string_pretty(self)
      .map_err(|e| format!("render baseline: {e}"))?;
    text.push('\n');
    fs::write(path, text).map_err(|e| format!("write {}: {e}", path.display()))
  }

  /// Every dimension that rose above its recorded value.
  ///
  /// A class present in the live scan but absent from the baseline counts
  /// as a rise from zero: a new class can never be introduced for free.
  #[must_use]
  pub fn violations(&self, inventory: &Inventory) -> Vec<Violation> {
    let mut out = Vec::new();
    for key in CLASS_ORDER {
      let Some(live) = inventory.counts.get(*key) else {
        continue;
      };
      let recorded = self.classes.get(*key);
      for (dimension, value) in live.dimensions() {
        let ceiling = recorded.and_then(|c| read(c, dimension)).unwrap_or(0);
        if value > ceiling {
          out.push(Violation {
            class: (*key).to_owned(),
            dimension,
            live: value,
            recorded: ceiling,
          });
        }
      }
    }
    out
  }

  /// Every dimension that fell below its recorded value, as
  /// `(class, dimension, recorded, live)`.
  #[must_use]
  pub fn lowered(
    &self,
    inventory: &Inventory,
  ) -> Vec<(String, &'static str, usize, usize)> {
    let mut out = Vec::new();
    for key in CLASS_ORDER {
      let Some(live) = inventory.counts.get(*key) else {
        continue;
      };
      let Some(recorded) = self.classes.get(*key) else {
        continue;
      };
      for (dimension, value) in live.dimensions() {
        if let Some(ceiling) = read(recorded, dimension)
          && value < ceiling
        {
          out.push(((*key).to_owned(), dimension, ceiling, value));
        }
      }
    }
    out
  }
}

/// One dimension of one class, for the explanatory note.
///
/// Zero when the class or the dimension is absent: a note is prose, and
/// prose that refuses to render would fail a bless over a missing figure.
fn figure(inventory: &Inventory, class: &str, dimension: &str) -> usize {
  inventory
    .counts
    .get(class)
    .and_then(|count| read(count, dimension))
    .unwrap_or(0)
}

/// Read one named dimension out of a recorded class.
fn read(count: &ClassCount, dimension: &str) -> Option<usize> {
  match dimension {
    "occurrences" => count.occurrences,
    "lines" => count.lines,
    "files" => count.files,
    "crates" => Some(count.crates),
    _ => None,
  }
}

#[cfg(test)]
mod tests {
  use std::collections::BTreeMap;

  use super::*;

  fn inventory_with(key: &str, count: ClassCount) -> Inventory {
    let mut counts = BTreeMap::new();
    counts.insert(key.to_owned(), count);
    Inventory {
      counts,
      labels: BTreeMap::new(),
      methods: BTreeMap::new(),
      sites: BTreeMap::new(),
      crate_names: BTreeMap::new(),
      exempt: Vec::new(),
      exempt_size: Vec::new(),
      glyph_any: crate::inventory::rules::GlyphAny::default(),
    }
  }

  fn class(occurrences: usize, files: usize, crates: usize) -> ClassCount {
    ClassCount {
      key: "yansi-styling".to_owned(),
      occurrences: Some(occurrences),
      lines: None,
      files: Some(files),
      crates,
    }
  }

  fn baseline_of(count: ClassCount) -> Baseline {
    let inventory = inventory_with("yansi-styling", count);
    Baseline::from_inventory(&inventory)
  }

  // -- Requirement: the gate fails on an increase ----------------------

  /// Scenario: one more styling call site than recorded fails the gate.
  #[test]
  fn an_increase_is_a_violation() {
    let base = baseline_of(class(249, 26, 8));
    let live = inventory_with("yansi-styling", class(250, 26, 8));
    let violations = base.violations(&live);
    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].dimension, "occurrences");
    assert_eq!(violations[0].live, 250);
    assert_eq!(violations[0].recorded, 249);
  }

  /// Scenario: the same counts pass.
  #[test]
  fn equality_passes() {
    let base = baseline_of(class(249, 26, 8));
    let live = inventory_with("yansi-styling", class(249, 26, 8));
    assert!(base.violations(&live).is_empty());
  }

  /// Scenario: ratcheting down passes, and is reported so the operator
  /// knows a `--bless` is owed.
  #[test]
  fn a_decrease_passes_and_is_reported() {
    let base = baseline_of(class(249, 26, 8));
    let live = inventory_with("yansi-styling", class(200, 20, 7));
    assert!(base.violations(&live).is_empty());
    let lowered = base.lowered(&live);
    assert_eq!(lowered.len(), 3);
    assert!(
      lowered
        .iter()
        .any(|(_, d, f, t)| { *d == "occurrences" && *f == 249 && *t == 200 })
    );
  }

  /// Scenario: a crate count that rises is a violation on its own, even
  /// when the occurrence count falls. A new crate naming a presentation
  /// dependency is a regression however few sites it has.
  #[test]
  fn a_crate_count_rise_is_a_violation_by_itself() {
    let base = baseline_of(class(249, 26, 8));
    let live = inventory_with("yansi-styling", class(10, 2, 9));
    let violations = base.violations(&live);
    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].dimension, "crates");
  }

  /// Scenario: a class the baseline never recorded is a rise from zero, so
  /// a new class cannot be introduced for free.
  #[test]
  fn an_unrecorded_class_is_a_rise_from_zero() {
    let base = Baseline {
      note:    Vec::new(),
      classes: BTreeMap::new(),
    };
    let live = inventory_with("yansi-styling", class(1, 1, 1));
    assert_eq!(base.violations(&live).len(), 3);
  }

  // -- Requirement: ratcheting down is explicit ------------------------

  /// Scenario: the file round-trips, so `--bless` and the next run agree.
  #[test]
  fn the_baseline_round_trips() {
    let dir = std::env::temp_dir().join(format!(
      "xi-inventory-{}-{}",
      std::process::id(),
      "round-trip"
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let file = dir.join("inventory-baseline.json");

    let base = baseline_of(class(249, 26, 8));
    base.write(&file).expect("write");
    let back = Baseline::read(&file).expect("read");

    assert_eq!(back.classes, base.classes);
    assert!(!back.note.is_empty(), "the note must survive a round trip");

    std::fs::remove_dir_all(&dir).ok();
  }

  /// Scenario: the recorded shape keeps absent dimensions absent, so a
  /// manifest class never grows an occurrence ceiling of zero that the
  /// next scan would trip over.
  #[test]
  fn absent_dimensions_stay_absent() {
    let manifest = ClassCount {
      key:         "color-eyre".to_owned(),
      occurrences: None,
      lines:       None,
      files:       None,
      crates:      16,
    };
    let inventory = inventory_with("color-eyre", manifest);
    let base = Baseline::from_inventory(&inventory);
    let json = serde_json::to_string(&base).expect("render");
    assert!(!json.contains("occurrences"), "got {json}");
    assert!(base.violations(&inventory).is_empty());
  }
}
