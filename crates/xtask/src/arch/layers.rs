//! The hermetic-layer rule: the value tier is reachable from the tier
//! directly above it and from nowhere else.
//!
//! This is task 2.1 of `openspec/changes/xi-ui-design-system-layers`, and
//! the requirement "A layer's public API does not mention a layer below
//! the one beneath it".
//!
//! # What already holds the boundary, and why this class exists anyway
//!
//! Most of the rule is held by cargo, not by this gate.
//! `design-system/component/Cargo.toml` does not list
//! `xi-design-primitive`, so naming a palette entry from a renderer is
//! `E0433`, an unresolved crate. That is stronger than anything a scanner
//! can offer: it is a property of the build graph, there is no attribute
//! that allows it, and no configuration downgrades it.
//!
//! The one move a crate graph cannot see is a **re-export**. If
//! `xi-design-semantic` wrote `pub use xi_design_primitive::Rgb;` then a
//! renderer would reach a primitive type through a path cargo permits,
//! and the rule would be back to being a paragraph. This class is for
//! that move and for nothing else.
//!
//! # Rustdoc JSON, which this module used to say was unavailable
//!
//! It said: "this workspace pins stable `rustc 1.95.0`, and `cargo rustdoc
//! -- -Z unstable-options --output-format json` answers '1 nightly option
//! were parsed'". The first half is still true and the second half is true
//! only of the command as written. Measured on this tree, with the nixpkgs
//! cargo that `nix/checks.nix` runs and no rustup toolchain in sight:
//!
//! ```text
//! RUSTC_BOOTSTRAP=1 cargo rustdoc -q --offline \
//!   --target-dir target/xtask-arch-rustdoc -p xi-design-semantic -- \
//!   -Z unstable-options --output-format json --document-hidden-items
//! ```
//!
//! exits 0 and writes `format_version: 57`. `RUSTC_BOOTSTRAP` is rustc's
//! own escape hatch for building the compiler with itself; nixpkgs does not
//! patch it out, it is read by the child process so nothing outside this
//! module has to set it, and it is not part of cargo's fingerprint so it
//! causes no rebuild churn. The documented tiers have **zero external
//! dependencies** between them, which is why `--offline` is enough and why
//! the pass costs two to three seconds.
//!
//! So the premise the old paragraph rested on was wrong, and the hole it
//! accepted as the price is now closed. The text scan stays, as the
//! fallback, because an unstable schema read through an unsupported
//! environment variable is exactly the thing that should degrade to the
//! previous behaviour rather than fail a build. [`Found::method`] says
//! which of the two ran, and the report prints it: a silent permanent
//! fallback would otherwise look like a passing gate.
//!
//! # What each method reads
//!
//! * **rustdoc JSON** enumerates every public item of a tier that declares the
//!   value tier and resolves every type path its signature mentions. It catches
//!   the leak however it is spelled, because it reads the resolved path and not
//!   the text.
//! * **the text scan** reads `src/**/*.rs` of every crate, line by line, for a
//!   `pub use` of the tier, a `pub` signature line naming it, and an aliased
//!   import. It can only catch a leak that names the tier on the line that
//!   leaks.
//!
//! The rustdoc pass is **narrowly scoped on purpose**: it documents only
//! the `design-system/` crates that name the value tier in
//! `[dependencies]`. That is sound rather than arbitrary - a crate that
//! does not declare the tier cannot name it, because cargo makes that
//! `E0433` - and it is what keeps the pass offline and two seconds long.
//! The text scan still reads every crate, which is what keeps the one live
//! allowlisted finding in `crates/xi-core/src/glyph.rs` reporting under the
//! `path:line` key its allowlist entry already uses.
//!
//! # How a finding is keyed, and why that changed
//!
//! Both methods *match* by `path:line`, because rustdoc gives every item
//! a span: that is what lets the two be de-duplicated, and it is why
//! moving a check from one to the other does not change what is found.
//!
//! What a finding is **keyed** by is the path alone, with the lines in
//! its detail and the count carrying how many there are. The key used to
//! be `path:line` too, and that made an allowlist entry brittle against
//! an edit that changed nothing about the violation: the one live
//! finding in `crates/xi-core/src/glyph.rs` was re-keyed from `:47` to
//! `:80` by hand after its module doc grew and pushed the unchanged
//! `pub use` thirty-three lines down the file. An entry that has to be
//! re-pinned whenever the prose above it is edited trains a reader to
//! edit the allowlist without re-reading the violation, which is the one
//! habit a ratchet cannot survive.
//!
//! The cost, stated: two leaks in one file are now one entry with a
//! count of two, so the allowlist can no longer say "this line is known
//! and that one is not". The ratchet still holds - a third leak raises
//! the count over the entry and fails the build - and the lines are in
//! the report either way. A per-line veto is worth less than an entry
//! that survives a reformat.
//!
//! The text scan's third check, the aliased import, has no legitimate use
//! in this workspace, which is what makes forbidding it cheap. An alias is
//! how the first two get past a text scan, so banning the alias outright is
//! worth more there than trying to resolve one. Within the rustdoc scope an
//! alias needs no special case at all: rustdoc resolves a path to the crate
//! that defines it, so the alias is just a name.

use std::{
  collections::{BTreeMap, BTreeSet},
  fs,
  path::Path,
  process::Command,
};

use serde::Serialize;
use serde_json::Value;

use super::{
  Finding,
  graph::{CrateNode, Graph, Table},
};
use crate::inventory::{lex, rules::rust_sources};

/// The class key, stable across the report, the JSON and the allowlist.
pub const CLASS: &str = "layer-reexport-leak";

/// One line naming what the class forbids.
pub const TITLE: &str = "the value tier is not re-exported";

/// The value tier, spelled as a `use` path spells it.
pub const VALUE_TIER: &str = "xi_design_primitive";

/// The value tier's package name, for skipping its own sources.
pub const VALUE_TIER_PACKAGE: &str = "xi-design-primitive";

/// Where the tiers live, as [`CrateNode::dir`] spells it.
///
/// The rustdoc pass is scoped to this root rather than to the whole
/// workspace. See the module's "What each method reads".
pub const TIER_HOME: &str = "design-system/";

/// Target directory for the rustdoc pass, root-relative.
///
/// Separate from the workspace `target/` so the pass cannot contend with
/// the build lock of whatever else is compiling, at the cost of compiling
/// the two tiers once into a directory of their own. They have no external
/// dependencies, so that cost is seconds.
pub const RUSTDOC_TARGET_DIR: &str = "target/xtask-arch-rustdoc";

/// Items of the value tier that may cross the boundary.
///
/// **Values, never types**, and the distinction is the whole of the
/// exception. A renderer has to be able to state which Unicode version its
/// widths came from; it must not be able to reach the table they came out
/// of. `UNICODE_VERSION` is a `&'static str`, so it answers the first and
/// offers no route to the second. A type is a handle on the tier below; a
/// string is not.
///
/// The rustdoc pass enforces the "never types" half as a fact rather than
/// as a substring: it permits a name on this list only when rustdoc also
/// reports its kind as a `constant` or a `static`.
///
/// Adding a name here is a decision about the boundary, which is why the
/// list is in the source with this paragraph attached rather than in the
/// allowlist with a bead attached.
pub const PERMITTED_VALUE_REEXPORTS: &[&str] = &["UNICODE_VERSION"];

/// Kinds a [`PERMITTED_VALUE_REEXPORTS`] name may actually have.
///
/// Spelled as rustdoc JSON spells them. A name on the permitted list that
/// turns out to be a struct is a leak wearing a permitted name, so the kind
/// is checked and not only the spelling.
const PERMITTED_KINDS: &[&str] = &["constant", "static"];

/// Why a `pub use` of the tier is refused. Shared by both methods so an
/// allowlist entry's detail text does not change when the method does.
const REEXPORT_LEAK: &str =
  "re-exports the value tier, which hands a renderer a path to it";

/// Why a public signature naming the tier is refused.
const SIGNATURE_LEAK: &str = "names the value tier in a public signature";

/// Why an aliased import is refused. Text scan only; see the module doc.
const ALIAS_LEAK: &str = "imports the value tier under an alias";

/// "The gate reports what it cannot see."
///
/// The first two entries of the old list - a value-tier type imported by
/// BARE NAME and then exposed, and a public signature SPLIT ACROSS LINES by
/// rustfmt - are gone, because the rustdoc pass closes both. Proven on a
/// synthetic two-crate tier: `use xi_design_primitive::Rgb;` followed by
/// `pub fn leaked() -> Rgb`, by `pub channel: Rgb`, and by the same return
/// type wrapped onto its own line, all three report
/// `xi_design_primitive::palette::Rgb` with the right span, and the text
/// scan sees none of them. They come back the moment [`Found::method`] says
/// the fallback ran, which is why the report prints it.
pub const BLIND_SPOTS: &[&str] = &[
  "- a `macro_rules!` BODY. rustdoc stores a macro as its own source with",
  "  the expansion elided to `...`, so a `#[macro_export]` macro naming",
  "  the value tier is invisible to the rustdoc pass - and invisible to",
  "  the text scan too, because an expansion carries no `pub`. This one",
  "  is a hole in both, declared here rather than in neither. It is cheap",
  "  today: there is no `#[macro_export]` under `design-system/`.",
  "- a type LAUNDERED through a crate the rustdoc pass does not document.",
  "  The pass documents the `design-system/` crates that declare the value",
  "  tier, which is one. `crates/xi-core` also re-exports the tier, so a",
  "  fourth crate could reach a primitive through `xi_core::glyph`. The",
  "  text scan still reads every crate, and the hole closes when the bead",
  "  that deletes `glyph.rs` lands.",
  "- a `pub use` carrying a permitted value AND a type in one brace list,",
  "  for the TEXT SCAN only: it asks whether any name on the line is",
  "  permitted, not whether every name is. Within the rustdoc scope this",
  "  cannot happen, because rustdoc reports each imported name separately",
  "  with its own kind.",
  "- anything in tests/, benches/, examples/ or build.rs. Only",
  "  src/**/*.rs is scanned, the same root the other source-scan class",
  "  uses: a harness is not an API surface.",
];

/// Which of the two methods established the layer class this run.
///
/// Carried into the report and the JSON payload rather than inferred,
/// because the interesting failure of this class is not a finding, it is a
/// permanent silent downgrade to the weaker method.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "read_by", rename_all = "snake_case")]
pub enum Scan {
  /// Rustdoc JSON answered, for the crates named.
  Rustdoc {
    /// The schema version rustdoc emitted. Reported, never compared: the
    /// pass guards on the keys being present so a compiler bump shows up
    /// as a number that moved and not as a failed build.
    format_version: u64,
    /// Packages documented, in graph order.
    crates:         Vec<String>,
  },
  /// Rustdoc JSON did not answer, and this is what it said.
  Text {
    /// The reason, as cargo or the parser gave it.
    why: String,
  },
}

impl Scan {
  /// One line for the rendered report.
  #[must_use]
  pub fn label(&self) -> String {
    match *self {
      Self::Rustdoc {
        format_version,
        ref crates,
      } => {
        format!(
          "rustdoc JSON (format {format_version}) over {}, plus a text scan",
          crates.join(", ")
        )
      },
      Self::Text { ref why } => {
        format!("the text scan alone, because {why}")
      },
    }
  }
}

/// Everything the layer class found.
#[derive(Debug, Clone, Serialize)]
pub struct Found {
  /// One per offending FILE, counting the lines it leaks on. See the
  /// module doc for why this is not one per line.
  pub findings: Vec<Finding>,
  /// Crates whose sources were read, so a reader can tell a clean scan
  /// from one that looked at nothing.
  pub scanned:  Vec<String>,
  /// Which method established the class. See [`Scan`].
  pub method:   Scan,
}

impl Found {
  /// Total leaking lines, across every file.
  ///
  /// A finding is a FILE now, so `findings.len()` answers "how many files
  /// leak" and no longer "how many leaks are there". The report prints
  /// both, because a class whose only visible number silently changed
  /// meaning is a class a reader will keep mis-reading.
  #[must_use]
  pub fn leaks(&self) -> usize {
    self.findings.iter().map(|found| found.count).sum()
  }
}

/// Does this line publicly expose the value tier?
///
/// The fallback method, kept whole. Split out so the decision is testable
/// without a workspace on disk.
#[must_use]
pub fn leaks(code: &str) -> Option<&'static str> {
  if !code.contains(VALUE_TIER) {
    return None;
  }

  // An aliased import, which is how either leak below would hide from a
  // text scan. There is no legitimate one in this workspace.
  if code.contains(&format!("{VALUE_TIER}::")) && code.contains(" as ") {
    return Some(ALIAS_LEAK);
  }

  if code.contains("pub use") {
    // Permitted when a name on the list is on the line. `any`, not `all`,
    // and the gap is the third entry in `BLIND_SPOTS`: closing it in a
    // text scan means parsing brace lists, which buys a new false
    // positive on a wrapped `pub use` for a hole the rustdoc pass already
    // closes where the rule lives.
    let names_a_permitted_value = PERMITTED_VALUE_REEXPORTS
      .iter()
      .any(|permitted| code.contains(permitted));
    return if names_a_permitted_value {
      None
    } else {
      Some(REEXPORT_LEAK)
    };
  }

  if code.contains("pub ") {
    return Some(SIGNATURE_LEAK);
  }

  None
}

/// The crates the rustdoc pass documents.
///
/// A tier that does not declare the value tier in `[dependencies]` cannot
/// name it, so documenting it would read a file to learn something cargo
/// already refused. A dev-dependency is not enough: a harness is not an API
/// surface, the same rule the text scan's root applies.
fn rustdoc_scope(graph: &Graph) -> Vec<&CrateNode> {
  graph
    .crates
    .iter()
    .filter(|node| {
      node.dir.starts_with(TIER_HOME)
        && node.name != VALUE_TIER_PACKAGE
        && node
          .tables_naming(VALUE_TIER_PACKAGE)
          .contains(&Table::Normal)
    })
    .collect()
}

/// Ask rustdoc for `package`'s public API as JSON, and return the text.
///
/// `--locked` is deliberately absent: a synthetic workspace in
/// `crates/xtask/tests/` has no `Cargo.lock`, and `--locked` would turn
/// every such scenario into a fallback. `--offline` is what holds the
/// hermeticity, and it holds because the tiers have no external
/// dependencies.
///
/// `--document-hidden-items` is NOT optional. Without it rustdoc omits
/// `#[doc(hidden)]` items entirely, so a `#[doc(hidden)] pub use` of the
/// tier would be caught by the text scan and missed here - a port that
/// dropped the flag would be a regression, which is why it is written down
/// next to the flag that needs it.
fn document(root: &Path, package: &str) -> Result<String, String> {
  let target = root.join(RUSTDOC_TARGET_DIR);
  let out = Command::new("cargo")
    .current_dir(root)
    // rustc's own escape hatch for unstable options on a stable
    // compiler. Set on the child, so nothing outside this process needs
    // it and `nix/checks.nix` needs no edit.
    .env("RUSTC_BOOTSTRAP", "1")
    .args(["rustdoc", "-q", "--offline", "-p", package, "--target-dir"])
    .arg(&target)
    .args([
      "--",
      "-Z",
      "unstable-options",
      "--output-format",
      "json",
      "--document-hidden-items",
    ])
    .output()
    .map_err(|e| format!("cargo rustdoc could not be run: {e}"))?;

  if !out.status.success() {
    let stderr = String::from_utf8_lossy(&out.stderr);
    let last = stderr
      .lines()
      .rev()
      .find(|line| !line.trim().is_empty())
      .unwrap_or("it printed nothing");
    return Err(format!("cargo rustdoc -p {package} failed: {last}"));
  }

  let json = target
    .join("doc")
    .join(format!("{}.json", package.replace('-', "_")));
  fs::read_to_string(&json).map_err(|e| format!("read {}: {e}", json.display()))
}

/// One public item of a tier reaching one item of the value tier.
#[derive(Debug)]
struct Reach {
  /// Root-relative `path:line` of the reaching item, when rustdoc gave it
  /// a span. Absent only for an item no source line owns.
  at:   Option<String>,
  /// The reaching item's kind, as the single key of rustdoc's `inner`.
  what: String,
  /// The reached item's kind, from rustdoc's `paths` table.
  kind: String,
  /// The reached item's full path in the value tier.
  path: String,
}

/// Every integer under a key named `id`, anywhere in `node`.
///
/// The detector is a sweep rather than a walk of known shapes, and that is
/// the one design decision in this module worth stating. A walk of
/// `resolved_path` alone misses a `use` item, whose target sits under
/// `inner.use.id`, and a `dyn Trait`, whose path sits under `trait`. The
/// sweep cannot over-report: an id belonging to this crate resolves to
/// `crate_id` 0, and only an id resolving to the value tier is a hit.
fn ids_in(node: &Value, out: &mut BTreeSet<u64>) {
  match *node {
    Value::Object(ref table) => {
      for (key, value) in table {
        match (key.as_str(), value.as_u64()) {
          ("id", Some(id)) => {
            out.insert(id);
          },
          _ => ids_in(value, out),
        }
      }
    },
    Value::Array(ref items) => {
      for item in items {
        ids_in(item, out);
      }
    },
    _ => {},
  }
}

/// Is a path of `kind` allowed across the boundary?
fn permitted(kind: &str, path: &str) -> bool {
  let Some(name) = path.rsplit("::").next() else {
    return false;
  };
  PERMITTED_KINDS.contains(&kind) && PERMITTED_VALUE_REEXPORTS.contains(&name)
}

/// `path:line` for a rustdoc item, from its span.
fn span_of(item: &Value, root: &Path) -> Option<String> {
  let span = item.get("span")?;
  let file = span.get("filename")?.as_str()?;
  let line = span.get("begin")?.as_array()?.first()?.as_u64()?;
  // Spans are relative to the cwd rustdoc ran in, which is `root`. Strip
  // the prefix anyway, so an absolute span cannot key a finding by a path
  // no other class spells.
  let absolute = Path::new(file);
  let relative = absolute
    .strip_prefix(root)
    .unwrap_or(absolute)
    .to_string_lossy()
    .replace('\\', "/");
  Some(format!("{relative}:{line}"))
}

/// Every public item of this document that reaches the value tier.
///
/// # Errors
///
/// Fails if the text is not JSON, or if it is JSON without the three
/// tables this reads. The version is reported and never compared: a
/// compiler bump that renames a key degrades the class to the text scan,
/// which is the point of returning an error here instead of panicking.
fn leaks_in_json(text: &str, root: &Path) -> Result<(u64, Vec<Reach>), String> {
  let doc: Value = serde_json::from_str(text)
    .map_err(|e| format!("rustdoc JSON did not parse: {e}"))?;
  let version = doc
    .get("format_version")
    .and_then(Value::as_u64)
    .ok_or_else(|| "rustdoc JSON has no format_version".to_owned())?;
  let table = |name: &str| {
    doc
      .get(name)
      .and_then(Value::as_object)
      .ok_or_else(|| format!("rustdoc JSON {version} has no {name} table"))
  };
  let index = table("index")?;
  let paths = table("paths")?;
  let externs = table("external_crates")?;

  // The value tier's id in THIS document. Looked up rather than assumed:
  // the number is assigned per compilation.
  let tier: BTreeSet<u64> = externs
    .iter()
    .filter(|(_, crate_)| {
      crate_.get("name").and_then(Value::as_str) == Some(VALUE_TIER)
    })
    .filter_map(|(id, _)| id.parse::<u64>().ok())
    .collect();
  if tier.is_empty() {
    // Not an error. A tier that declares the dependency and never uses it
    // has nothing to leak.
    return Ok((version, Vec::new()));
  }

  let mut reached = Vec::new();
  for item in index.values() {
    let Some(inner) = item.get("inner") else {
      continue;
    };
    // `inner` is a one-key object, and that key is the item's kind.
    let Some(what) = inner.as_object().and_then(|kinds| kinds.keys().next())
    else {
      continue;
    };
    let mut ids = BTreeSet::new();
    ids_in(inner, &mut ids);
    for id in ids {
      let Some(target) = paths.get(&id.to_string()) else {
        continue;
      };
      let crate_of = target.get("crate_id").and_then(Value::as_u64);
      if !crate_of.is_some_and(|id| tier.contains(&id)) {
        continue;
      }
      let path = target
        .get("path")
        .and_then(Value::as_array)
        .map(|segments| {
          segments
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("::")
        })
        .unwrap_or_default();
      let kind = target
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or("item")
        .to_owned();
      if permitted(&kind, &path) {
        continue;
      }
      reached.push(Reach {
        at: span_of(item, root),
        what: what.clone(),
        kind,
        path,
      });
    }
  }
  Ok((version, reached))
}

/// Run the rustdoc pass over every crate in scope.
///
/// # Errors
///
/// Fails with the reason the caller should print as the fallback's `why`:
/// an empty scope, a cargo that would not run, or a document that would
/// not parse. Never fails the build.
fn rustdoc_pass(
  root: &Path,
  graph: &Graph,
) -> Result<(u64, Vec<String>, Vec<Finding>), String> {
  let scope = rustdoc_scope(graph);
  if scope.is_empty() {
    return Err(format!(
      "no crate under {TIER_HOME} declares {VALUE_TIER_PACKAGE}"
    ));
  }

  let mut version = 0;
  let mut documented = Vec::with_capacity(scope.len());
  // Keyed, so two signatures reaching the same tier item from one line
  // report once. A single `pub fn` can mention `Rgb` three times.
  let mut found: BTreeMap<String, Finding> = BTreeMap::new();

  for node in scope {
    let text = document(root, &node.name)?;
    let (seen, reached) = leaks_in_json(&text, root)?;
    version = seen;
    documented.push(node.name.clone());

    for reach in reached {
      let key = reach
        .at
        .clone()
        .unwrap_or_else(|| format!("{}:{}", node.name, reach.path));
      let why = if reach.what == "use" {
        REEXPORT_LEAK
      } else {
        SIGNATURE_LEAK
      };
      let detail = format!(
        "{why}: the public {} reaches {} {}",
        reach.what, reach.kind, reach.path
      );
      found.entry(key.clone()).or_insert_with(|| {
        Finding {
          class: CLASS,
          key: key.clone(),
          origin: key,
          detail,
          count: 1,
          bead: None,
        }
      });
    }
  }

  Ok((version, documented, found.into_values().collect()))
}

/// Read every crate's sources for a public path into the value tier.
///
/// # Errors
///
/// Fails if a crate's `src/` cannot be walked or a source file read.
fn text_pass(
  root: &Path,
  graph: &Graph,
) -> Result<(Vec<Finding>, Vec<String>), String> {
  let mut findings = Vec::new();
  let mut scanned = Vec::new();

  for node in &graph.crates {
    // The value tier names itself constantly and legitimately.
    if node.name == VALUE_TIER_PACKAGE {
      continue;
    }

    // `node.dir` is root-relative; see `edges::manifest_of`.
    let dir = root.join(&node.dir).join("src");
    let sources = rust_sources(&dir)?;
    if sources.is_empty() {
      continue;
    }
    scanned.push(node.name.clone());

    for path in sources {
      let rel = path
        .strip_prefix(root)
        .unwrap_or(&path)
        .to_string_lossy()
        .replace('\\', "/");
      let text = fs::read_to_string(&path)
        .map_err(|e| format!("read {}: {e}", path.display()))?;

      for view in lex::split(&text) {
        // The `code` view, so a crate NAMING the tier in its own prose
        // is not a finding. Every module in the semantic tier documents
        // what it resolves and why, and a gate that counted that would
        // make writing the documentation the violation.
        let Some(why) = leaks(&view.code) else {
          continue;
        };
        let key = format!("{rel}:{}", view.number);
        findings.push(Finding {
          class:  CLASS,
          key:    key.clone(),
          origin: key,
          detail: format!("{why}: {}", view.code.trim()),
          count:  1,
          bead:   None,
        });
      }
    }
  }

  scanned.sort();
  Ok((findings, scanned))
}

/// Fold per-line findings into one per file.
///
/// The input is keyed `path:line` so the two methods can agree about
/// what they both found; the output is keyed by path, which is what an
/// allowlist entry is written against. See the module doc for the edit
/// that forced the move.
///
/// A rustdoc finding whose item carried no span is keyed
/// `<crate>:<item::path>` instead, which has no line to split off. Those
/// are passed through whole: a key that is not a location cannot be
/// folded into one, and guessing would silently merge unrelated items.
fn by_file(findings: Vec<Finding>) -> Vec<Finding> {
  let mut folded: BTreeMap<String, Vec<(u32, String)>> = BTreeMap::new();
  let mut passed: Vec<Finding> = Vec::new();

  for found in findings {
    let Some((path, number)) = found
      .key
      .rsplit_once(':')
      .and_then(|(path, tail)| tail.parse::<u32>().ok().map(|n| (path, n)))
    else {
      passed.push(found);
      continue;
    };
    folded
      .entry(path.to_owned())
      .or_default()
      .push((number, found.detail));
  }

  let mut out: Vec<Finding> = folded
    .into_iter()
    .map(|(path, mut lines)| {
      lines.sort_unstable();
      let detail = lines
        .iter()
        .map(|(number, why)| format!("line {number}: {why}"))
        .collect::<Vec<_>>()
        .join("; ");
      Finding {
        class: CLASS,
        key: path.clone(),
        origin: path,
        detail,
        count: lines.len(),
        bead: None,
      }
    })
    .collect();
  out.append(&mut passed);
  out
}

/// Both methods, text scan first.
///
/// The order is load-bearing. Both key by `path:line`, so a leak the two
/// agree on keeps the text scan's finding, whose detail carries the
/// offending source line - and whose key is the one an allowlist entry was
/// written against.
///
/// # Errors
///
/// Fails if a crate's `src/` cannot be walked or a source file read. A
/// rustdoc pass that cannot run is NOT an error: it is a [`Scan::Text`]
/// with the reason attached, because an architecture gate that stops
/// passing because a compiler changed an unstable schema is a gate that
/// gets switched off.
pub fn check(root: &Path, graph: &Graph) -> Result<Found, String> {
  let (mut findings, scanned) = text_pass(root, graph)?;

  let method = match rustdoc_pass(root, graph) {
    Ok((format_version, crates, extra)) => {
      let seen: BTreeSet<&str> =
        findings.iter().map(|found| found.key.as_str()).collect();
      let mut fresh: Vec<Finding> = extra
        .into_iter()
        .filter(|found| !seen.contains(found.key.as_str()))
        .collect();
      findings.append(&mut fresh);
      Scan::Rustdoc {
        format_version,
        crates,
      }
    },
    Err(why) => Scan::Text { why },
  };

  Ok(Found {
    findings: by_file(findings),
    scanned,
    method,
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  fn at(key: &str, detail: &str) -> Finding {
    Finding {
      class:  CLASS,
      key:    key.to_owned(),
      origin: key.to_owned(),
      detail: detail.to_owned(),
      count:  1,
      bead:   None,
    }
  }

  #[test]
  fn a_key_survives_the_line_moving_under_it() {
    // The edit this change exists for: a module doc grew and pushed an
    // unchanged `pub use` down the file, so the allowlist entry had to
    // be re-pinned by hand for a violation that had not moved.
    let before = by_file(vec![at("crates/xi-core/src/glyph.rs:47", "a")]);
    let after = by_file(vec![at("crates/xi-core/src/glyph.rs:80", "a")]);
    assert_eq!(before[0].key, "crates/xi-core/src/glyph.rs");
    assert_eq!(before[0].key, after[0].key);
    // And the line is not lost, it moves into the detail where a reader
    // can act on it without re-deriving the scan.
    assert!(after[0].detail.contains("line 80"), "{}", after[0].detail);
  }

  #[test]
  fn two_leaks_in_one_file_become_one_entry_with_a_count_of_two() {
    // The cost of the move, asserted rather than left in prose: the
    // allowlist can no longer allow one line and refuse its neighbour.
    // The ratchet is what still holds - a third raises this over its
    // entry and fails the build.
    let folded = by_file(vec![
      at("crates/xi-core/src/glyph.rs:80", "re-exports"),
      at("crates/xi-core/src/glyph.rs:12", "names it publicly"),
    ]);
    assert_eq!(folded.len(), 1);
    assert_eq!(folded[0].count, 2);
    // Sorted by line, so the detail reads in source order whichever
    // method reported first.
    assert!(
      folded[0].detail.starts_with("line 12:"),
      "{}",
      folded[0].detail
    );
  }

  #[test]
  fn a_rustdoc_item_with_no_span_is_passed_through_whole() {
    // Its key is `<crate>:<item::path>`, which has no line to split off.
    // Folding it on the last colon would merge unrelated items under a
    // key that is not a location at all.
    let key = "xi-design-semantic:xi_design_primitive::palette::Rgb";
    let folded = by_file(vec![at(key, "names the value tier")]);
    assert_eq!(folded.len(), 1);
    assert_eq!(folded[0].key, key);
  }

  #[test]
  fn a_plain_re_export_of_the_value_tier_leaks() {
    assert!(leaks("pub use xi_design_primitive::Rgb;").is_some());
    assert!(
      leaks("pub use xi_design_primitive::palette::Primitive;").is_some()
    );
  }

  #[test]
  fn the_permitted_value_crosses() {
    // A `&'static str` is an answer with no route back to the table.
    assert!(leaks("pub use xi_design_primitive::UNICODE_VERSION;").is_none());
  }

  #[test]
  fn a_public_signature_naming_the_tier_leaks() {
    assert!(
      leaks("  pub fn rgb(self) -> xi_design_primitive::Rgb {").is_some()
    );
    assert!(leaks("  pub entry: xi_design_primitive::Primitive,").is_some());
  }

  #[test]
  fn an_alias_leaks_even_when_it_is_private() {
    // An alias is how either leak above hides from a text scan, so it is
    // refused outright rather than resolved.
    assert!(leaks("use xi_design_primitive::Rgb as Channels;").is_some());
  }

  #[test]
  fn a_private_import_is_not_a_leak() {
    // The semantic tier does this in every module, by design. A gate that
    // counted it would be forbidding the dependency the tier exists to
    // have.
    assert!(leaks("use xi_design_primitive::Primitive;").is_none());
    assert!(leaks("use xi_design_primitive::{AMBER_D, RED_D};").is_none());
  }

  #[test]
  fn a_line_not_mentioning_the_tier_is_never_a_leak() {
    assert!(leaks("pub use crate::ink::{Ink, Rgb};").is_none());
    assert!(leaks("pub fn ink(self) -> Ink {").is_none());
  }

  #[test]
  fn a_brace_list_hiding_a_type_behind_a_permitted_value_is_missed() {
    // The third `BLIND_SPOTS` entry, pinned rather than described. The
    // rustdoc pass reports `UNICODE_VERSION` and `Rgb` separately with
    // their own kinds, so this is a limit of the FALLBACK. If someone
    // fixes `leaks`, this test is the one that should fail.
    assert!(
      leaks("pub use xi_design_primitive::{UNICODE_VERSION, Rgb};").is_none()
    );
  }

  /// A rustdoc document with one external crate and one item in it.
  fn document_of(items: &str, paths: &str) -> String {
    format!(
      "{{\"format_version\":57,\"external_crates\":{{\"7\":{{\"name\":\"\
       xi_design_primitive\"}}}},\"index\":{{{items}}},\"paths\":{{{paths}}}}}"
    )
  }

  /// [`leaks_in_json`] flattened so a test needs no `expect`.
  ///
  /// A document that failed to parse arrives as version 0 with nothing
  /// reached, and every assertion below checks the version, so a silent
  /// parse failure cannot read as a clean document.
  fn reaches_in(text: &str) -> (u64, Vec<Reach>) {
    leaks_in_json(text, Path::new("/nowhere")).unwrap_or((0, Vec::new()))
  }

  #[test]
  fn a_bare_name_return_type_is_a_leak_in_the_json() {
    // The blind spot the old module declared and this closes: the source
    // line reads `pub fn leaked() -> Rgb`, which `leaks` cannot see.
    assert!(leaks("pub fn leaked() -> Rgb { Rgb(1) }").is_none());
    let text = document_of(
      "\"9\":{\"span\":{\"filename\":\"design-system/semantic/src/lib.rs\",\"\
       begin\":[4,1]},\"inner\":{\"function\":{\"sig\":{\"output\":{\"\
       resolved_path\":{\"id\":3,\"path\":\"Rgb\"}}}}}}",
      "\"3\":{\"crate_id\":7,\"path\":[\"xi_design_primitive\",\"palette\",\"\
       Rgb\"],\"kind\":\"struct\"}",
    );
    let (version, reached) = reaches_in(&text);
    assert_eq!(version, 57);
    assert_eq!(reached.len(), 1, "{reached:?}");
    assert_eq!(
      reached[0].at.as_deref(),
      Some("design-system/semantic/src/lib.rs:4")
    );
    assert_eq!(reached[0].kind, "struct");
    assert_eq!(reached[0].path, "xi_design_primitive::palette::Rgb");
  }

  #[test]
  fn the_permitted_value_crosses_in_the_json_and_only_as_a_value() {
    let constant = document_of(
      "\"9\":{\"span\":{\"filename\":\"a.rs\",\"begin\":[1,1]},\"inner\":{\"\
       use\":{\"id\":3,\"is_glob\":false}}}",
      "\"3\":{\"crate_id\":7,\"path\":[\"xi_design_primitive\",\"width_table\"\
       ,\"UNICODE_VERSION\"],\"kind\":\"constant\"}",
    );
    let (version, reached) = reaches_in(&constant);
    assert_eq!(version, 57);
    assert!(reached.is_empty(), "{reached:?}");

    // The same NAME, as a struct. The exception is for values, so the
    // kind is what decides and not the spelling.
    let struct_ = constant.replace("\"constant\"", "\"struct\"");
    let (version, reached) = reaches_in(&struct_);
    assert_eq!(version, 57);
    assert_eq!(reached.len(), 1, "{reached:?}");
  }

  #[test]
  fn a_glob_re_export_of_a_tier_module_is_a_leak_in_the_json() {
    // `pub use xi_design_primitive::palette::*;` resolves to the MODULE,
    // which is not a permitted kind however it is named.
    let text = document_of(
      "\"9\":{\"span\":{\"filename\":\"a.rs\",\"begin\":[2,1]},\"inner\":{\"\
       use\":{\"id\":3,\"is_glob\":true}}}",
      "\"3\":{\"crate_id\":7,\"path\":[\"xi_design_primitive\",\"palette\"],\"\
       kind\":\"module\"}",
    );
    let (version, reached) = reaches_in(&text);
    assert_eq!(version, 57);
    assert_eq!(reached.len(), 1, "{reached:?}");
    assert_eq!(reached[0].what, "use");
  }

  #[test]
  fn an_id_resolving_to_this_crate_is_not_a_leak() {
    // The sweep's safety property: a local item carries `crate_id` 0.
    let text = document_of(
      "\"9\":{\"span\":{\"filename\":\"a.rs\",\"begin\":[1,1]},\"inner\":{\"\
       use\":{\"id\":3,\"is_glob\":false}}}",
      "\"3\":{\"crate_id\":0,\"path\":[\"mine\",\"Rgb\"],\"kind\":\"struct\"}",
    );
    let (version, reached) = reaches_in(&text);
    assert_eq!(version, 57);
    assert!(reached.is_empty(), "{reached:?}");
  }

  #[test]
  fn a_document_without_the_tables_degrades_rather_than_panics() {
    assert!(leaks_in_json("not json", Path::new("/")).is_err());
    assert!(leaks_in_json("{\"index\":{}}", Path::new("/")).is_err());
    assert!(
      leaks_in_json("{\"format_version\":99}", Path::new("/")).is_err(),
      "a schema that lost its tables is a fallback, not a failure"
    );
  }

  #[test]
  fn the_method_says_which_one_ran() {
    assert!(
      Scan::Rustdoc {
        format_version: 57,
        crates:         vec!["xi-design-semantic".to_owned()],
      }
      .label()
      .contains("rustdoc JSON (format 57)")
    );
    assert!(
      Scan::Text {
        why: "cargo is absent".to_owned(),
      }
      .label()
      .contains("cargo is absent")
    );
  }
}
