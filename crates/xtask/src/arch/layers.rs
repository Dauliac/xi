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
//! # Why a source scan and not rustdoc JSON
//!
//! The design says this class should enumerate each tier's public items
//! from rustdoc JSON and walk their signatures' type paths. Measured, that
//! is not available here: this workspace pins stable `rustc 1.95.0`, and
//! `cargo rustdoc -- -Z unstable-options --output-format json` answers
//! "1 nightly option were parsed". A nightly exists on the developer's
//! machine through rustup, but `nix/checks.nix` runs this gate inside the
//! Nix build where it does not, so the specified mechanism would pass
//! locally and be unrunnable in the gate that matters.
//!
//! So this is a text scan on stable, with the cost written into
//! [`BLIND_SPOTS`] rather than discovered later, and the rustdoc upgrade
//! filed as its own bead. The three mechanisms above and below it are why
//! that trade is affordable: this class is defence in depth over a
//! manifest edge, a `compile_fail,E0308` doctest and a crate-root test,
//! not the only thing standing between the tiers.
//!
//! # The three things it reads
//!
//! | check | what it catches |
//! | ----- | --------------- |
//! | a `pub use` of the value tier | the direct leak |
//! | a `pub` signature line naming the value tier | a leak in a return or a field |
//! | an aliased import of the value tier | the move a leak would hide behind |
//!
//! The third has no legitimate use in this workspace today, which is what
//! makes forbidding it cheap. An alias is how the first two get past a
//! text scan, so banning the alias outright is worth more here than
//! trying to resolve one.

use std::{fs, path::Path};

use serde::Serialize;

use super::{Finding, graph::Graph};
use crate::inventory::{lex, rules::rust_sources};

/// The class key, stable across the report, the JSON and the allowlist.
pub const CLASS: &str = "layer-reexport-leak";

/// One line naming what the class forbids.
pub const TITLE: &str = "the value tier is not re-exported";

/// The value tier, spelled as a `use` path spells it.
pub const VALUE_TIER: &str = "xi_design_primitive";

/// The value tier's package name, for skipping its own sources.
pub const VALUE_TIER_PACKAGE: &str = "xi-design-primitive";

/// Items of the value tier that may cross the boundary.
///
/// **Values, never types**, and the distinction is the whole of the
/// exception. A renderer has to be able to state which Unicode version its
/// widths came from; it must not be able to reach the table they came out
/// of. `UNICODE_VERSION` is a `&'static str`, so it answers the first and
/// offers no route to the second. A type is a handle on the tier below; a
/// string is not.
///
/// Adding a name here is a decision about the boundary, which is why the
/// list is in the source with this paragraph attached rather than in the
/// allowlist with a bead attached.
pub const PERMITTED_VALUE_REEXPORTS: &[&str] = &["UNICODE_VERSION"];

/// "The gate reports what it cannot see."
pub const BLIND_SPOTS: &[&str] = &[
  "- a value-tier type imported by BARE NAME and then exposed. Both",
  "  tiers declare an `Rgb`, so `use xi_design_primitive::Rgb;` then",
  "  `pub fn c() -> Rgb` mentions the tier nowhere a scanner can read.",
  "  This is the hole rustdoc JSON would close, and the reason the",
  "  upgrade is filed rather than dropped. What stands in its place is",
  "  the `compile_fail,E0308` doctest on `Ink::rgb`, which pins the two",
  "  types apart by error code rather than by text.",
  "- a public signature SPLIT ACROSS LINES by rustfmt, where the `pub`",
  "  and the type land on different lines. Mitigated, not closed: the",
  "  `pub use` check reads the whole statement, and a leak through a",
  "  wrapped return type still has to name the tier somewhere this",
  "  scan reads.",
  "- a type re-exported through a THIRD crate that names the value tier.",
  "  No such crate exists: the value tier has exactly one named",
  "  dependent, and `renderer-skips-facade`'s own exemption records why.",
  "- anything in tests/, benches/, examples/ or build.rs. Only",
  "  src/**/*.rs is scanned, the same root the other source-scan class",
  "  uses: a harness is not an API surface.",
];

/// Everything the layer class found.
#[derive(Debug, Clone, Serialize)]
pub struct Found {
  /// One per offending line.
  pub findings: Vec<Finding>,
  /// Crates whose sources were read, so a reader can tell a clean scan
  /// from one that looked at nothing.
  pub scanned:  Vec<String>,
}

/// Does this line publicly expose the value tier?
///
/// Split out so the decision is testable without a workspace on disk.
#[must_use]
pub fn leaks(code: &str) -> Option<&'static str> {
  if !code.contains(VALUE_TIER) {
    return None;
  }

  // An aliased import, which is how either leak below would hide from a
  // text scan. There is no legitimate one in this workspace.
  if code.contains(&format!("{VALUE_TIER}::")) && code.contains(" as ") {
    return Some("imports the value tier under an alias");
  }

  if code.contains("pub use") {
    // Permitted only when every name it carries is a value on the list.
    let names_only_permitted = PERMITTED_VALUE_REEXPORTS
      .iter()
      .any(|permitted| code.contains(permitted));
    return if names_only_permitted {
      None
    } else {
      Some("re-exports the value tier, which hands a renderer a path to it")
    };
  }

  if code.contains("pub ") {
    return Some("names the value tier in a public signature");
  }

  None
}

/// Scan every crate but the value tier for a public path into it.
///
/// # Errors
///
/// Fails if a crate's `src/` cannot be walked or a source file read.
pub fn check(root: &Path, graph: &Graph) -> Result<Found, String> {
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
  Ok(Found { findings, scanned })
}

#[cfg(test)]
mod tests {
  use super::*;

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
}
