//! The six counting rules, stated precisely enough to be reproducible.
//!
//! # What is scanned
//!
//! * **Roots.** `crates/<crate>/src/**/*.rs` and `crates/<crate>/Cargo.toml`,
//!   nothing else. `target/`, `lab/`, `openspec/`, `scripts/`, the root
//!   `tests/`, every `crates/<crate>/tests/`, `benches/`, `examples/` and every
//!   `build.rs` are outside the scan: they are harnesses and build plumbing,
//!   not operator-facing output, and the demolition in section 14 does not have
//!   to touch them.
//! * **UI-definition crates are exempt.** `xi-view`, `xi-design-component`,
//!   `xi-design-semantic` and `xi-live` are where presentation is allowed to
//!   live, so they contribute zero to every class. Any of them may be absent;
//!   the exemption is by name, not by existence - and by the `[package] name`
//!   in each manifest rather than by the directory under `crates/`, so the
//!   exemption cannot be claimed by `mkdir`.
//!
//!   `xi-nixlog` **was** on this list and is not any more, by the test stated
//!   one line above: it names no terminal and no ink, and its own crate doc
//!   calls it "a typed model of nix's internal-json log stream". A model is
//!   not a place presentation is allowed to live, so it is counted like any
//!   other crate, which costs nothing because it contributes zero to every
//!   ratcheted class today and the exemption was buying it nothing. See
//!   [`UI_DEFINITION_CRATES`].
//! * **`xtask` is exempt.** It is build tooling, including this gate; its
//!   output never reaches a user of `xi`.
//! * **Test code is exempt.** An item carrying `#[cfg(test)]` and everything up
//!   to the end of that item is skipped, in every class. An `eprintln!` in a
//!   unit test is not an operator-facing stream write, and a `yansi` call in a
//!   test is asserting on an escape sequence rather than choosing an ink.
//!
//! # How each class is counted
//!
//! Every source-scan class is counted over the *code view* of a file (see
//! [`super::lex`]) except the glyph rule, which is counted over the
//! *literal view*. A `println!` written inside a comment or inside a string
//! is therefore not a `println!`, and a non-ASCII character in a comment is
//! not a glyph literal.
//!
//! | class | method | shape |
//! | ----- | ------ | ----- |
//! | yansi styling call sites | source scan | occurrences, files, crates |
//! | direct stream writes | source scan | occurrences, files, crates |
//! | non-ASCII glyph literals | source scan | lines, files, crates |
//! | `color-eyre` | manifest | crates |
//! | `inquire` | manifest | crates |
//! | `indicatif` | manifest + source scan | crates, lines, occurrences |
//!
//! # What the gate cannot see
//!
//! Stated here rather than discovered later:
//!
//! * A direct handle to a stream (`io::stdout()`, `io::stderr()`,
//!   `StandardStream`) is **not** counted by the stream-write class, which
//!   counts the four `print` macros only. Task 15.5's architecture gate owns
//!   that class.
//! * A styling decision taken through a re-export, a helper named something
//!   else, or a raw SGR escape typed into a format string is invisible to the
//!   yansi rule. The glyph rule catches the escape only if it carries a
//!   non-ASCII character. Both spellings of a builder method *are* counted
//!   (`x.green()` and `Paint::green(&x)`), so the ceiling cannot be lowered by
//!   rewriting one as the other.
//! * A glyph written as a `\u{…}` escape is invisible to the glyph rule: the
//!   lexer keeps the escape's raw ASCII text in the literal view, so
//!   `"\u{2713}"` counts zero while emitting the same byte at runtime as `"✓"`.
//!   Rewriting glyphs as escapes would satisfy the ratchet without doing any of
//!   task 14.5's work. The tree has four `\u{` sites today, all ESC handling.
//! * A manifest class sees that a crate *names* a dependency, never whether it
//!   uses it. `[dev-dependencies]` is deliberately not read: a crate that lists
//!   `yansi` only for its tests is not a presentation consumer.

use std::{
  collections::{BTreeMap, BTreeSet},
  fs,
  path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::lex::{self, LineViews};
// The member roots are declared once, by the architecture gate, and read
// here. Two gates scanning two different sets of directories is the drift
// this whole change is about, one level up.
use crate::arch::graph;

/// Crates that *are* the UI definition and therefore owe nothing to this
/// gate. Named rather than detected, so the exemption survives a crate that
/// does not exist yet.
///
/// This list is read twice. Here it is an exemption from the ad-hoc
/// presentation counts; in [`crate::arch::graph`] it is the set the edge rule
/// calls renderers, and [`renderers()`] is that set minus the facade. One
/// list, so the two gates cannot drift apart about what the UI is.
///
/// # Why `xi-nixlog` is not on it
///
/// It was, until bead xi-w0ie. The entry was wrong in both readings:
///
/// * As an **exemption**, it excused a crate that had nothing to be excused
///   for. `xi-nixlog` contributes zero to every ratcheted class - no styling
///   call, no print macro, no glyph inside a literal - so dropping it moves no
///   ceiling in `inventory-baseline.json`.
/// * As a **UI-definition crate**, it fails this list's own membership test,
///   which is the line four bullets above: these are the crates "where
///   presentation is allowed to live". `xi-nixlog` is "a typed model of nix's
///   internal-json log stream (no terminal, no ink)", its own manifest
///   description. It names `Renderer` nowhere in `src/`, its dependencies are
///   `serde`, `serde_json` and `xi-view` for `Origin` and `Unit` alone, and the
///   design document's ladder draws it beside the consumers pointing *down* at
///   the facade rather than up at it. It holds facts; it does not draw them.
///
///   A different test was tried first and is recorded because it is wrong in
///   a way that reads as right: "a crate that implements the `Renderer`
///   trait", quoted from [`Role::Renderer`](crate::arch::graph::Role)'s own
///   doc. Measured, the production implementors are `Plain` in the facade and
///   `Json` and `Line` in `xi-design-component`; `xi-design-semantic`
///   implements none, and `xi-live`'s only `impl Renderer` are test
///   doubles under `tests/`. That test evicts `xi-design-semantic` and
///   `xi-live` too, which is not the conclusion anyone wanted, so it had
///   been applied to `xi-nixlog` alone. The presentation test survives
///   contact with all four names; the implements test survives contact
///   with one.
///
/// Consequence of the move: a consumer may name `xi-nixlog`, which is what
/// lets the crates that run `nix` read the stream they spawn. What it does
/// **not** buy is a terminal: `xi-nixlog` is now an ordinary crate as far as
/// the presentation class is concerned, so a colour crate in its manifest is
/// a violation like anywhere else, where before the exemption would have
/// waved it through.
///
/// [`renderers()`]: crate::arch::graph::renderers
/// Five, where it was four. `xi-design-semantic` and `xi-design-component` were
/// retired into the three design-system tiers, so the one name that used to
/// cover the token layer now covers two: `xi-design-primitive` holds the raw
/// values and `xi-design-semantic` resolves them. `xi-design-component` is what
/// `xi-design-component` was.
///
/// The list grew by one rather than by two because the facade and
/// `xi-live` are unchanged, and it is worth saying that the growth is not
/// a widening of the exemption. `xi-design-primitive` has an empty
/// `[dependencies]`, so the presentation exemption this list grants it is
/// an exemption it never uses.
pub const UI_DEFINITION_CRATES: &[&str] = &[
  "xi-design-component",
  "xi-design-primitive",
  "xi-design-semantic",
  "xi-live",
  "xi-view",
];

/// Crates that are build tooling rather than an operator-facing surface.
/// `xtask` is the gate itself plus the manpage and completion generators:
/// nothing it prints reaches a user of `xi`, and counting the gate's own
/// report would make every improvement to it look like a regression.
pub const TOOLING_CRATES: &[&str] = &["xtask"];

/// Is `name` outside the gate's remit?
#[must_use]
pub fn is_exempt(name: &str) -> bool {
  UI_DEFINITION_CRATES.contains(&name) || TOOLING_CRATES.contains(&name)
}

/// `yansi` / `anstyle` builder methods. An occurrence of `.<name>(` in code
/// is one styling call site.
///
/// `anstyle`'s builders are in the set on purpose: `Style::new().bold()` is
/// a presentation decision taken at a call site exactly as `.bold()` on a
/// `Painted` is, and the demolition has to remove both.
const STYLING_METHODS: &[&str] = &[
  "fg",
  "bg",
  "paint",
  "bold",
  "dim",
  "italic",
  "underline",
  "strike",
  "blink",
  "invert",
  "conceal",
  "primary",
  "fixed",
  "rgb",
  "resetting",
  "linger",
  "mask",
  "whenever",
  "quirk",
  "black",
  "red",
  "green",
  "yellow",
  "blue",
  "magenta",
  "cyan",
  "white",
  "bright_black",
  "bright_red",
  "bright_green",
  "bright_yellow",
  "bright_blue",
  "bright_magenta",
  "bright_cyan",
  "bright_white",
  "on_black",
  "on_red",
  "on_green",
  "on_yellow",
  "on_blue",
  "on_magenta",
  "on_cyan",
  "on_white",
];

/// The four macros that write straight to a process stream.
const STREAM_MACROS: &[&str] = &["println!", "eprintln!", "print!", "eprint!"];

/// `indicatif` symbols. A line mentioning any of them is a bar site.
const INDICATIF_SYMBOLS: &[&str] = &[
  "indicatif",
  "ProgressBar",
  "ProgressStyle",
  "MultiProgress",
  "ProgressDrawTarget",
  "ProgressFinish",
  "HumanBytes",
  "HumanCount",
  "HumanDuration",
];

/// Whether a class is established by reading manifests or by scanning
/// source. Requirement "The boundary is enforced by a gate, not by
/// convention" asks for this to be stated, not inferred.
#[derive(
  Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum Method {
  /// Read out of `crates/*/Cargo.toml`.
  Manifest,
  /// Read out of `crates/*/src/**/*.rs`.
  SourceScan,
  /// Both: the dependency is a manifest fact, the sites are a source fact.
  ManifestAndSourceScan,
}

impl Method {
  /// Label used in the rendered report.
  #[must_use]
  pub const fn label(self) -> &'static str {
    match self {
      Self::Manifest => "manifest",
      Self::SourceScan => "source scan",
      Self::ManifestAndSourceScan => "manifest + source scan",
    }
  }
}

/// One counted class. Dimensions that do not apply to the class are `None`
/// rather than zero, so an absent dimension can never be mistaken for a
/// ratchet target that is already met.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassCount {
  /// Stable key, also the baseline key.
  pub key:         String,
  /// Occurrence count: one per match.
  #[serde(skip_serializing_if = "Option::is_none", default)]
  pub occurrences: Option<usize>,
  /// Source lines carrying at least one match.
  #[serde(skip_serializing_if = "Option::is_none", default)]
  pub lines:       Option<usize>,
  /// Files carrying at least one match.
  #[serde(skip_serializing_if = "Option::is_none", default)]
  pub files:       Option<usize>,
  /// Crates carrying at least one match, or naming the dependency.
  pub crates:      usize,
}

impl ClassCount {
  /// The dimensions actually present, as `(name, value)`, in report order.
  #[must_use]
  pub fn dimensions(&self) -> Vec<(&'static str, usize)> {
    let mut out = Vec::new();
    if let Some(v) = self.occurrences {
      out.push(("occurrences", v));
    }
    if let Some(v) = self.lines {
      out.push(("lines", v));
    }
    if let Some(v) = self.files {
      out.push(("files", v));
    }
    out.push(("crates", self.crates));
    out
  }
}

/// A single counted site, kept so `--list` can point at the work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Site {
  /// Workspace-relative path.
  pub file:  String,
  /// 1-indexed line.
  pub line:  usize,
  /// How many matches that line carries.
  pub count: usize,
}

/// Everything the gate found, in one value.
#[derive(Debug, Clone, Serialize)]
pub struct Inventory {
  /// Class key to count.
  pub counts:      BTreeMap<String, ClassCount>,
  /// Class key to human label.
  pub labels:      BTreeMap<String, String>,
  /// Class key to the method that established it.
  pub methods:     BTreeMap<String, Method>,
  /// Class key to the sites found, empty for manifest-only classes.
  pub sites:       BTreeMap<String, Vec<Site>>,
  /// Class key to the crates it was found in.
  pub crate_names: BTreeMap<String, Vec<String>>,
  /// UI-definition crates that exist in the tree today.
  pub exempt:      Vec<String>,
  /// What each exempt crate would have contributed to the three
  /// source-scanned classes, had it not been exempt.
  ///
  /// Reported, never ratcheted. Naming which crates are exempt without
  /// naming how much sits behind the exemption leaves a reader unable to
  /// tell a six-site exemption from an eighty-site one - and `xtask`,
  /// which is this gate's own reporter, is the larger of those two.
  pub exempt_size: Vec<ExemptSize>,
  /// Source lines carrying a non-ASCII character *anywhere*, comments and
  /// doc prose included, counted over the raw file with no test exclusion.
  ///
  /// Reported, never ratcheted. This is the number `tasks.md` section 14
  /// recorded as "450 lines", and it is not a gate: putting a ceiling on it
  /// would fail the build for writing a doc comment with an em-dash. The
  /// actionable number is the glyph-literal line count above, which is the
  /// subset task 14.5 replaces with named constants.
  pub glyph_any:   GlyphAny,
}

/// What one exempt crate holds, for disclosure only.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ExemptSize {
  /// The crate's name.
  pub name:        String,
  /// Styling call sites it would have contributed.
  pub styling:     usize,
  /// Print-macro invocations it would have contributed.
  pub streams:     usize,
  /// Glyph-literal lines it would have contributed.
  pub glyph_lines: usize,
}

/// The reported-only non-ASCII-anywhere tally.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct GlyphAny {
  /// Lines carrying a non-ASCII character anywhere.
  pub lines: usize,
  /// Files carrying at least one such line.
  pub files: usize,
}

/// Report order. Matches the table in `tasks.md` section 14.
pub const CLASS_ORDER: &[&str] = &[
  "yansi-styling",
  "stream-writes",
  "glyph-literals",
  "color-eyre",
  "inquire",
  "indicatif",
];

/// Accumulator for one source-scanned class.
#[derive(Default)]
struct Acc {
  occurrences: usize,
  lines:       usize,
  files:       BTreeSet<String>,
  crates:      BTreeSet<String>,
  sites:       Vec<Site>,
}

impl Acc {
  fn record(&mut self, krate: &str, file: &str, line: usize, count: usize) {
    if count == 0 {
      return;
    }
    self.occurrences += count;
    self.lines += 1;
    self.files.insert(file.to_owned());
    self.crates.insert(krate.to_owned());
    self.sites.push(Site {
      file: file.to_owned(),
      line,
      count,
    });
  }
}

/// Walk the workspace at `root` and count every class.
///
/// # Errors
///
/// Fails if a member root cannot be read, or if a manifest under one is
/// not valid TOML.
pub fn scan(root: &Path) -> Result<Inventory, String> {
  let mut crate_dirs: Vec<(String, PathBuf)> = Vec::new();
  let mut exempt_dirs: Vec<(String, PathBuf)> = Vec::new();

  // Both member roots, for the reason [`MEMBER_ROOTS`] gives: the design
  // system lives under `design-system/`, and a gate that scanned only
  // `crates/` would pass by not looking. Here the stake is the exempt
  // tally rather than a violation count - the three tiers ARE the UI
  // definition, so they land in `exempt_dirs` and their size gets
  // measured and printed rather than capped. Missing them would make the
  // exemption look smaller than it is, which is the number this gate
  // exists to keep honest.
  let mut entries = Vec::new();
  for member_root in graph::MEMBER_ROOTS {
    let dir = root.join(member_root);
    if !dir.is_dir() {
      continue;
    }
    let read =
      fs::read_dir(&dir).map_err(|e| format!("read {}: {e}", dir.display()))?;
    for entry in read {
      entries.push(entry.map_err(|e| format!("read {member_root}/: {e}"))?);
    }
  }

  for entry in entries {
    if !entry.path().is_dir() {
      continue;
    }
    // The package name, not the directory name. The exemption is a
    // statement about which crate IS the UI definition, and a crate's
    // identity is what cargo links it by. Keying on the directory would
    // hand the exemption to anything placed in a directory spelled
    // `xi-view`, and withhold it from the real `xi-view` the day it
    // moved. The directory name is the fallback for a directory with no
    // manifest, which contributes nothing anyway.
    let dir = entry.path();
    let name = match package_name_of(&dir)? {
      Some(name) => name,
      None => entry.file_name().to_string_lossy().into_owned(),
    };
    if is_exempt(&name) {
      exempt_dirs.push((name, dir));
      continue;
    }
    crate_dirs.push((name, dir));
  }
  crate_dirs.sort();
  exempt_dirs.sort();
  let exempt_present: Vec<String> =
    exempt_dirs.iter().map(|(name, _)| name.clone()).collect();

  // What the exemption covers, measured rather than asserted. Counted
  // with the same rules and discarded into a separate tally, so it can be
  // printed without ever reaching a ceiling.
  let mut exempt_size: Vec<ExemptSize> = Vec::new();
  for (name, dir) in &exempt_dirs {
    let mut size = ExemptSize {
      name: name.clone(),
      ..ExemptSize::default()
    };
    for path in rust_sources(&dir.join("src"))? {
      let text = fs::read_to_string(&path)
        .map_err(|e| format!("read {}: {e}", path.display()))?;
      let lines = lex::split(&text);
      let test = test_lines(&lines);
      for (idx, line) in lines.iter().enumerate() {
        if test[idx] {
          continue;
        }
        size.styling += styling_calls(&line.code);
        size.streams += stream_writes(&line.code);
        if glyph_chars(&line.literal) > 0 {
          size.glyph_lines += 1;
        }
      }
    }
    exempt_size.push(size);
  }

  let mut yansi = Acc::default();
  let mut streams = Acc::default();
  let mut glyphs = Acc::default();
  let mut bars = Acc::default();
  let mut glyph_any = GlyphAny::default();
  let mut manifest: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();

  for (name, dir) in &crate_dirs {
    let manifest_path = dir.join("Cargo.toml");
    if manifest_path.is_file() {
      let text = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("read {}: {e}", manifest_path.display()))?;
      for dep in runtime_dependencies(&text)
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?
      {
        if matches!(dep.as_str(), "color-eyre" | "inquire" | "indicatif") {
          manifest
            .entry(match dep.as_str() {
              "color-eyre" => "color-eyre",
              "inquire" => "inquire",
              _ => "indicatif",
            })
            .or_default()
            .insert(name.clone());
        }
      }
    }

    for path in rust_sources(&dir.join("src"))? {
      let rel = path
        .strip_prefix(root)
        .unwrap_or(&path)
        .to_string_lossy()
        .replace('\\', "/");
      let text = fs::read_to_string(&path)
        .map_err(|e| format!("read {}: {e}", path.display()))?;
      let raw_any = text.lines().filter(|l| !l.is_ascii()).count();
      if raw_any > 0 {
        glyph_any.lines += raw_any;
        glyph_any.files += 1;
      }

      let lines = lex::split(&text);
      let test = test_lines(&lines);

      for (idx, line) in lines.iter().enumerate() {
        if test[idx] {
          continue;
        }
        yansi.record(name, &rel, line.number, styling_calls(&line.code));
        streams.record(name, &rel, line.number, stream_writes(&line.code));
        glyphs.record(name, &rel, line.number, glyph_chars(&line.literal));
        bars.record(name, &rel, line.number, indicatif_refs(&line.code));
      }
    }
  }

  let mut counts = BTreeMap::new();
  let mut labels = BTreeMap::new();
  let mut methods = BTreeMap::new();
  let mut sites = BTreeMap::new();
  let mut crate_names = BTreeMap::new();

  let mut push_source =
    |key: &str, label: &str, acc: Acc, with_lines: bool, with_occ: bool| {
      counts.insert(key.to_owned(), ClassCount {
        key:         key.to_owned(),
        occurrences: with_occ.then_some(acc.occurrences),
        lines:       with_lines.then_some(acc.lines),
        files:       Some(acc.files.len()),
        crates:      acc.crates.len(),
      });
      labels.insert(key.to_owned(), label.to_owned());
      methods.insert(key.to_owned(), Method::SourceScan);
      sites.insert(key.to_owned(), acc.sites);
      crate_names.insert(key.to_owned(), acc.crates.into_iter().collect());
    };

  push_source(
    "yansi-styling",
    "yansi styling call sites",
    yansi,
    false,
    true,
  );
  push_source(
    "stream-writes",
    "direct println!/eprintln!",
    streams,
    false,
    true,
  );
  push_source(
    "glyph-literals",
    "non-ASCII glyph literals",
    glyphs,
    true,
    false,
  );

  // `indicatif` is the one class with both facets: which crates name it is
  // a manifest fact, where the bars are built is a source fact.
  let indicatif_crates = manifest.remove("indicatif").unwrap_or_default();
  counts.insert("indicatif".to_owned(), ClassCount {
    key:         "indicatif".to_owned(),
    occurrences: Some(bars.occurrences),
    lines:       Some(bars.lines),
    files:       Some(bars.files.len()),
    crates:      indicatif_crates.len(),
  });
  labels.insert("indicatif".to_owned(), "indicatif bars".to_owned());
  methods.insert("indicatif".to_owned(), Method::ManifestAndSourceScan);
  sites.insert("indicatif".to_owned(), bars.sites);
  crate_names.insert(
    "indicatif".to_owned(),
    indicatif_crates.into_iter().collect(),
  );

  for (key, label) in
    [("color-eyre", "color-eyre"), ("inquire", "inquire prompts")]
  {
    let found = manifest.remove(key).unwrap_or_default();
    counts.insert(key.to_owned(), ClassCount {
      key:         key.to_owned(),
      occurrences: None,
      lines:       None,
      files:       None,
      crates:      found.len(),
    });
    labels.insert(key.to_owned(), label.to_owned());
    methods.insert(key.to_owned(), Method::Manifest);
    sites.insert(key.to_owned(), Vec::new());
    crate_names.insert(key.to_owned(), found.into_iter().collect());
  }

  Ok(Inventory {
    counts,
    labels,
    methods,
    sites,
    crate_names,
    exempt: exempt_present,
    exempt_size,
    glyph_any,
  })
}

/// Every `.rs` file under `dir`, recursively, sorted.
///
/// Public because `crate::arch::streams` scans the same roots with the same
/// symlink rule; two walkers that were supposed to agree about what a source
/// file is would eventually stop agreeing.
///
/// # Errors
///
/// Fails if a directory under `dir` cannot be read or an entry stat'd.
pub fn rust_sources(dir: &Path) -> Result<Vec<PathBuf>, String> {
  let mut out = Vec::new();
  if !dir.is_dir() {
    return Ok(out);
  }
  let mut stack = vec![dir.to_path_buf()];
  while let Some(current) = stack.pop() {
    let entries = fs::read_dir(&current)
      .map_err(|e| format!("read {}: {e}", current.display()))?;
    for entry in entries {
      let entry = entry.map_err(|e| format!("read dir: {e}"))?;
      let path = entry.path();
      // `file_type` does not follow the link, where `Path::is_dir` would.
      // A symlinked directory under `crates/<name>/src` would otherwise be
      // recursed into - pulling `target/` back into a scan whose module
      // doc promises it is outside - and a symlink cycle would make the
      // gate hang, which inside `nix flake check` is a build timeout
      // rather than a readable failure.
      let kind = entry
        .file_type()
        .map_err(|e| format!("stat {}: {e}", path.display()))?;
      if kind.is_symlink() {
        continue;
      }
      if kind.is_dir() {
        stack.push(path);
      } else if path.extension().is_some_and(|e| e == "rs") {
        out.push(path);
      }
    }
  }
  out.sort();
  Ok(out)
}

/// Dependency names a manifest declares for its *shipped* targets.
///
/// `[dependencies]`, `[build-dependencies]` and their `[target.…]` forms
/// count. `[dev-dependencies]` deliberately does not: a crate that lists a
/// presentation crate only for its tests is not a presentation consumer.
///
/// # Errors
///
/// Fails if `text` is not valid TOML.
pub fn runtime_dependencies(text: &str) -> Result<BTreeSet<String>, String> {
  let doc: toml_edit::DocumentMut =
    text.parse().map_err(|e| format!("parse TOML: {e}"))?;
  let mut out = BTreeSet::new();

  let mut collect = |item: Option<&toml_edit::Item>| {
    if let Some(table) = item.and_then(toml_edit::Item::as_table_like) {
      for (name, _) in table.iter() {
        out.insert(name.to_owned());
      }
    }
  };

  collect(doc.get("dependencies"));
  collect(doc.get("build-dependencies"));

  if let Some(targets) =
    doc.get("target").and_then(toml_edit::Item::as_table_like)
  {
    for (_, cfg) in targets.iter() {
      if let Some(cfg) = cfg.as_table_like() {
        collect(cfg.get("dependencies"));
        collect(cfg.get("build-dependencies"));
      }
    }
  }

  Ok(out)
}

/// The `[package] name` declared by `dir/Cargo.toml`.
///
/// `None` when there is no manifest, or when it declares no package.
///
/// # Errors
///
/// Fails if the manifest cannot be read, or is not valid TOML.
fn package_name_of(dir: &Path) -> Result<Option<String>, String> {
  let manifest = dir.join("Cargo.toml");
  if !manifest.is_file() {
    return Ok(None);
  }
  let text = fs::read_to_string(&manifest)
    .map_err(|e| format!("read {}: {e}", manifest.display()))?;
  let doc: toml_edit::DocumentMut = text
    .parse()
    .map_err(|e| format!("{}: parse TOML: {e}", manifest.display()))?;
  Ok(
    doc
      .get("package")
      .and_then(toml_edit::Item::as_table_like)
      .and_then(|package| package.get("name"))
      .and_then(|name| name.as_str())
      .map(ToOwned::to_owned),
  )
}

/// Mark the lines that belong to a `#[cfg(test)]` item.
///
/// The attribute is found in the code view, so a `#[cfg(test)]` written
/// inside a doc comment does not suppress anything. The item it attributes
/// ends at the `}` that closes its first brace group, or at the first `;`
/// when it has none (`#[cfg(test)] mod tests;`).
#[must_use]
pub fn test_lines(lines: &[LineViews]) -> Vec<bool> {
  const NEEDLE: &str = "cfg(test)";

  let mut flat: Vec<(usize, char)> = Vec::new();
  for (idx, line) in lines.iter().enumerate() {
    for ch in line.code.chars() {
      flat.push((idx, ch));
    }
    flat.push((idx, '\n'));
  }

  let mut skip = vec![false; lines.len()];
  let needle: Vec<char> = NEEDLE.chars().collect();
  let mut k = 0_usize;

  while k < flat.len() {
    let hit = needle
      .iter()
      .enumerate()
      .all(|(off, &c)| flat.get(k + off).is_some_and(|&(_, fc)| fc == c));
    if !hit {
      k += 1;
      continue;
    }

    let start = flat[k].0;
    let mut end = start;
    let mut depth = 0_i32;
    let mut seen_brace = false;
    let mut m = k + needle.len();
    while m < flat.len() {
      let (ln, ch) = flat[m];
      end = ln;
      match ch {
        '{' => {
          depth += 1;
          seen_brace = true;
        },
        '}' => {
          depth -= 1;
          if seen_brace && depth <= 0 {
            break;
          }
        },
        ';' if !seen_brace => break,
        _ => {},
      }
      m += 1;
    }
    for flag in skip.iter_mut().take(end + 1).skip(start) {
      *flag = true;
    }
    k = m + 1;
  }

  skip
}

/// Count styling call sites in one line of code view.
///
/// A *call site* is one builder method, in either of its two spellings:
/// `x.green()` and `Paint::green(&x)`.
///
/// # The counting convention, stated
///
/// `Paint::new(x)` and `Style::new()` are deliberately **not** counted:
/// neither picks an ink, and the method chained onto them is what does.
/// Counting both would make every `Paint::new(s).fg(c)` two decisions
/// instead of one.
///
/// This matters to anyone re-deriving the headline number. Over the tree
/// at the time of writing the two conventions are far apart: 254 builder
/// *methods* against 219 builder *entry points* (`Paint::new` 215,
/// `Style::new` 4), so counting entry points as well would report 473.
/// The number in the baseline and in the spec is the method count. See
/// `builder_entry_points_are_not_call_sites` below, which pins it.
#[must_use]
pub fn styling_calls(code: &str) -> usize {
  STYLING_METHODS.iter().map(|m| count_method(code, m)).sum()
}

/// Count stream-writing macro invocations in one line of code view.
#[must_use]
pub fn stream_writes(code: &str) -> usize {
  STREAM_MACROS.iter().map(|m| count_token(code, m)).sum()
}

/// Count `indicatif` references in one line of code view.
#[must_use]
pub fn indicatif_refs(code: &str) -> usize {
  INDICATIF_SYMBOLS.iter().map(|s| count_token(code, s)).sum()
}

/// Count non-ASCII characters in one line of literal view.
#[must_use]
pub fn glyph_chars(literal: &str) -> usize {
  literal.chars().filter(|c| !c.is_ascii()).count()
}

/// Receivers whose associated-function spelling is the same decision as
/// the method spelling.
///
/// In `yansi` 1.x `Paint` is a *trait*, so `Paint::green("+")` and
/// `"+".green()` are the identical ink decision written two ways, and the
/// tree contains both. Counting only the method form would let a
/// demolition lower the ceiling by rewriting `x.bold()` as
/// `Paint::bold(&x)` without removing a single decision, which is exactly
/// the evasion a ratchet exists to prevent.
const STYLING_RECEIVERS: &[&str] = &["Paint", "Painted", "Style"];

/// Occurrences of `.<name>(`, plus the UFCS form `<Receiver>::<name>(`.
fn count_method(code: &str, name: &str) -> usize {
  // The leading `.` is the token boundary: `.on_red(` can never also match
  // `.red(`, because `red` there is not preceded by a dot. The `::` form
  // is disjoint from it for the same reason, so nothing is double counted.
  let dotted = code.matches(&format!(".{name}(")).count();
  let qualified: usize = STYLING_RECEIVERS
    .iter()
    .map(|recv| code.matches(&format!("{recv}::{name}(")).count())
    .sum();
  dotted + qualified
}

/// Occurrences of `needle` not preceded by an identifier character.
///
/// Public because `crate::arch::streams` counts its stream-handle needles
/// with the same boundary rule; a second copy would be a second definition
/// of what "a token" means.
#[must_use]
pub fn count_token(code: &str, needle: &str) -> usize {
  let bytes = code.as_bytes();
  let mut n = 0;
  let mut from = 0;
  while let Some(rel) = code[from..].find(needle) {
    let at = from + rel;
    let prev = if at == 0 { None } else { Some(bytes[at - 1]) };
    if !prev.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_') {
      n += 1;
    }
    from = at + needle.len();
  }
  n
}

#[cfg(test)]
mod tests {
  use super::*;

  fn views(src: &str) -> Vec<LineViews> {
    lex::split(src)
  }

  fn scan_code<F: Fn(&str) -> usize>(src: &str, f: F) -> usize {
    let lines = views(src);
    let test = test_lines(&lines);
    lines
      .iter()
      .enumerate()
      .filter(|(i, _)| !test[*i])
      .map(|(_, l)| f(&l.code))
      .sum()
  }

  // -- Requirement: the counting rules are reproducible -----------------

  /// Scenario: a styling call is counted once per occurrence.
  #[test]
  fn styling_counts_each_call() {
    let src = "let s = x.bold().dim().fg(Color::Red);";
    assert_eq!(scan_code(src, styling_calls), 3);
  }

  /// Scenario: the builder entry point is not itself a styling decision,
  /// so `Paint::new(s).fg(c)` is one call site and not two.
  #[test]
  fn builder_entry_points_are_not_call_sites() {
    assert_eq!(scan_code("Paint::new(s).fg(Color::Red)", styling_calls), 1);
    assert_eq!(scan_code("anstyle::Style::new().bold()", styling_calls), 1);
  }

  /// Scenario: the two spellings of one ink decision both count.
  ///
  /// In `yansi` 1.x `Paint` is a trait, so `Paint::green("+")` is the
  /// method call `"+".green()` written the other way round, and the tree
  /// contains both. If only the method form counted, a demolition could
  /// lower the ceiling by rewriting call sites without removing any.
  #[test]
  fn a_qualified_call_is_a_call_site_too() {
    assert_eq!(scan_code(r#"Paint::green("+")"#, styling_calls), 1);
    assert_eq!(scan_code(r#"yansi::Paint::red("-")"#, styling_calls), 1);
    assert_eq!(scan_code("Style::bold(&s)", styling_calls), 1);
    // The two forms on one line are two decisions, not one and not three.
    assert_eq!(
      scan_code(r#"Paint::green("o"), Paint::new(&n).bold()"#, styling_calls),
      2
    );
    // And the entry point is still not a call site in either spelling.
    assert_eq!(scan_code("Paint::new(s)", styling_calls), 0);
    assert_eq!(scan_code("Style::new()", styling_calls), 0);
    // A qualified call in a comment or a string is still not a call.
    assert_eq!(
      scan_code(
        "// Paint::green(\"+\")\nlet s = \"Paint::red(x)\";",
        styling_calls
      ),
      0
    );
  }

  /// Scenario: a background helper is not also read as its foreground.
  #[test]
  fn on_red_is_one_call_not_two() {
    assert_eq!(styling_calls("x.on_red()"), 1);
  }

  /// Scenario: a styling word in a comment or a string is not a call.
  #[test]
  fn styling_ignores_comments_and_strings() {
    let src = "// x.bold()\nlet s = \"y.dim()\";";
    assert_eq!(scan_code(src, styling_calls), 0);
  }

  /// Scenario: a stream write is counted per occurrence, all four macros.
  #[test]
  fn stream_writes_count_all_four_macros() {
    let src =
      "println!(\"a\"); eprintln!(\"b\"); print!(\"c\"); eprint!(\"d\");";
    assert_eq!(scan_code(src, stream_writes), 4);
  }

  /// Scenario: a `println!` inside a comment must not count.
  #[test]
  fn stream_writes_ignore_comments() {
    let src = "// println!(\"nope\")\n/* eprintln!(\"nope\") */\n";
    assert_eq!(scan_code(src, stream_writes), 0);
  }

  /// Scenario: a `println!` inside a string must not count.
  #[test]
  fn stream_writes_ignore_strings() {
    let src = "let s = \"println! eprintln!\";";
    assert_eq!(scan_code(src, stream_writes), 0);
  }

  /// Scenario: a doc comment naming the macro must not count. This is the
  /// live case in `xi-core/src/nix_value.rs`.
  #[test]
  fn stream_writes_ignore_doc_comments() {
    let src =
      "//! Callers decide how to emit (`println!`, a preview)\npub fn f() {}";
    assert_eq!(scan_code(src, stream_writes), 0);
  }

  /// Scenario: a macro whose name merely ends in `println!` is not one.
  #[test]
  fn stream_writes_require_a_token_boundary() {
    assert_eq!(stream_writes("my_println!(\"x\")"), 0);
    assert_eq!(stream_writes("std::println!(\"x\")"), 1);
  }

  /// Scenario: `eprintln!` inside a `#[cfg(test)]` block is exempt. Pinned
  /// here because the decision, not the number, is what later tasks rely
  /// on: test code is not operator-facing output.
  #[test]
  fn cfg_test_blocks_are_exempt() {
    let src = "fn real() { println!(\"a\"); }\n#[cfg(test)]\nmod tests \
               {\n#[test]\nfn t() { eprintln!(\"b\"); println!(\"c\"); \
               }\n}\nfn after() { println!(\"d\"); }\n";
    assert_eq!(scan_code(src, stream_writes), 2);
  }

  /// Scenario: a `#[cfg(test)]` on an item with no brace group ends at its
  /// semicolon and suppresses nothing after it.
  #[test]
  fn cfg_test_on_a_mod_decl_ends_at_the_semicolon() {
    let src = "#[cfg(test)]\nmod tests;\nfn after() { println!(\"d\"); }\n";
    assert_eq!(scan_code(src, stream_writes), 1);
  }

  /// Scenario: nested braces inside a test module do not end it early.
  #[test]
  fn cfg_test_handles_nested_braces() {
    let src = "#[cfg(test)]\nmod t {\n fn a() { if x { println!(\"i\"); } \
               }\n}\nfn after() { println!(\"d\"); }\n";
    assert_eq!(scan_code(src, stream_writes), 1);
  }

  /// Scenario: `cfg(not(test))` is production code and stays counted.
  #[test]
  fn cfg_not_test_is_not_exempt() {
    let src = "#[cfg(not(test))]\nfn f() { println!(\"x\"); }\n";
    assert_eq!(scan_code(src, stream_writes), 1);
  }

  // -- Requirement: a glyph literal is a literal, not a comment ---------

  /// Scenario: a non-ASCII character in a string literal is a glyph line.
  #[test]
  fn glyph_counts_literal_characters() {
    let lines = views("let ok = \"\u{2713} done\";");
    assert_eq!(glyph_chars(&lines[0].literal), 1);
  }

  /// Scenario: a non-ASCII character in a comment is not a glyph literal.
  #[test]
  fn glyph_ignores_comments() {
    let lines = views("// the arrow \u{2192} is prose\n/// \u{2014} dash\n");
    assert_eq!(glyph_chars(&lines[0].literal), 0);
    assert_eq!(glyph_chars(&lines[1].literal), 0);
  }

  /// Scenario: an escaped code point is ASCII source and is not a glyph.
  #[test]
  fn glyph_ignores_unicode_escapes() {
    let lines = views("let ok = \"\\u{2713}\";");
    assert_eq!(glyph_chars(&lines[0].literal), 0);
  }

  /// Scenario: the shape asked for is a line count, so a line carrying
  /// eight glyphs is one line and eight occurrences.
  #[test]
  fn glyph_line_and_occurrence_shapes_differ() {
    let src = "const F: &[&str] = &[\"\u{28F9}\", \"\u{28FA}\", \"\u{28FC}\"];";
    let lines = views(src);
    assert_eq!(lines.len(), 1);
    assert_eq!(glyph_chars(&lines[0].literal), 3);
  }

  // -- Requirement: manifest classes read manifests ---------------------

  /// Scenario: a runtime dependency is seen.
  #[test]
  fn manifest_sees_runtime_dependencies() {
    let toml =
      "[package]\nname = \"a\"\n\n[dependencies]\nyansi.workspace = true\n";
    let deps = runtime_dependencies(toml).expect("valid toml");
    assert!(deps.contains("yansi"));
  }

  /// Scenario: a crate listing a presentation crate in `[dev-dependencies]`
  /// only does not count. Pinned: tests may style, shipped code may not.
  #[test]
  fn manifest_ignores_dev_dependencies() {
    let toml =
      "[package]\nname = \"a\"\n\n[dev-dependencies]\nyansi.workspace = true\n";
    let deps = runtime_dependencies(toml).expect("valid toml");
    assert!(!deps.contains("yansi"));
  }

  /// Scenario: a target-gated dependency still counts.
  #[test]
  fn manifest_sees_target_dependencies() {
    let toml = "[package]\nname = \
                \"a\"\n\n[target.'cfg(unix)'.dependencies]\ninquire.workspace \
                = true\n";
    let deps = runtime_dependencies(toml).expect("valid toml");
    assert!(deps.contains("inquire"));
  }

  /// Scenario: a build dependency counts, because a build script that
  /// styles is still a presentation decision in a manifest.
  #[test]
  fn manifest_sees_build_dependencies() {
    let toml = "[package]\nname = \
                \"a\"\n\n[build-dependencies]\ncolor-eyre.workspace = true\n";
    let deps = runtime_dependencies(toml).expect("valid toml");
    assert!(deps.contains("color-eyre"));
  }

  /// Scenario: invalid TOML is an error, never a silent zero.
  #[test]
  fn manifest_parse_failure_is_an_error() {
    assert!(runtime_dependencies("[package\nname =").is_err());
  }

  // -- Requirement: indicatif ------------------------------------------

  /// Scenario: every indicatif symbol on a line is an occurrence, and the
  /// line is one bar site line.
  #[test]
  fn indicatif_counts_symbols() {
    assert_eq!(
      indicatif_refs("use indicatif::{ProgressBar, ProgressStyle};"),
      3
    );
    assert_eq!(indicatif_refs("let b = ProgressBar::new_spinner();"), 1);
    assert_eq!(indicatif_refs("let n = my_ProgressBar;"), 0);
  }

  // -- Requirement: dimensions are reported in the shape asked for ------

  /// Scenario: a manifest class carries only a crate count.
  #[test]
  fn manifest_class_has_one_dimension() {
    let c = ClassCount {
      key:         "color-eyre".to_owned(),
      occurrences: None,
      lines:       None,
      files:       None,
      crates:      16,
    };
    assert_eq!(c.dimensions(), vec![("crates", 16)]);
  }
}
