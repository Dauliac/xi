//! `xtask inventory` - the ad-hoc-presentation gate.
//!
//! Section 14 of `openspec/changes/xi-output-design-system/tasks.md` removes
//! every presentation decision taken outside the UI definition. This
//! subcommand is the measuring instrument that makes that demolition
//! *measurable rather than asserted*, and the gate that stops it from being
//! undone.
//!
//! It implements the requirement "The boundary is enforced by a gate, not by
//! convention" from
//! `openspec/changes/xi-output-design-system/specs/xi-output-architecture/spec.
//! md`:
//!
//! * It **fails the build on an increase** over a committed baseline
//!   (`crates/xtask/inventory-baseline.json`). The target is zero outside the
//!   UI definition, so every dimension may fall freely; only a rise is an
//!   error.
//! * Ratcheting down **never happens silently**: `--bless` rewrites the
//!   baseline, and the report names the flag. Ratcheting *up* does not happen
//!   at all: a `--bless` of a tree that rose is refused, with every risen
//!   dimension named, so the gate cannot be rubber-stamped by the command that
//!   maintains it.
//! * It **states which class is checked by manifest and which by source scan**,
//!   and prints what it cannot see, so the limit of the check is documented
//!   rather than discovered later.
//!
//! The counting rules themselves live in [`rules`], with their exclusions
//! spelled out in that module's documentation.

pub mod baseline;
pub mod lex;
pub mod rules;

use std::path::Path;

use baseline::Baseline;
use rules::{CLASS_ORDER, Inventory};

/// Run the subcommand against the workspace at `root`.
///
/// Returns `true` when the gate passes.
///
/// # Errors
///
/// Fails if the tree cannot be scanned, if the baseline cannot be read or
/// written, or if there is no baseline to compare against and `--bless`
/// was not asked for.
pub fn run(
  root: &Path,
  bless: bool,
  json: bool,
  list: bool,
) -> Result<bool, String> {
  let inventory = rules::scan(root)?;
  let path = baseline::path(root);

  if bless {
    // The ratchet only ever turns one way, and `--bless` is the only
    // thing that can turn it. A bless that recorded whatever it measured
    // would leave the gate enforced by etiquette: every rise could be
    // absorbed by one unflagged command, and the file that is supposed
    // to explain every divergence would simply state the new number. So
    // a bless is compared against the committed baseline first, and
    // refuses when any dimension rose.
    if path.is_file() {
      let recorded = Baseline::read(&path)?;
      let rises = recorded.violations(&inventory);
      if !rises.is_empty() {
        if !json {
          print_report(&inventory, Some(&recorded), list);
        }
        return Err(refusal(&rises, &display(root, &path)));
      }
    }

    let next = Baseline::from_inventory(&inventory);
    next.write(&path)?;
    // `--json` is honoured here too. A scripted demolition step blesses
    // and reads the new numbers back in one invocation; printing the
    // human table at it would hand it something unparseable.
    if json {
      print_json(&inventory, Some(&next))?;
    } else {
      println!("Blessed {} with today's counts.", display(root, &path));
      print_report(&inventory, Some(&next), list);
    }
    return Ok(true);
  }

  let recorded = if path.is_file() {
    Some(Baseline::read(&path)?)
  } else {
    None
  };

  if json {
    print_json(&inventory, recorded.as_ref())?;
  }

  let Some(recorded) = recorded else {
    if !json {
      print_report(&inventory, None, list);
    }
    return Err(format!(
      "no baseline at {}; run `cargo run -p xtask -- inventory --bless` to \
       record today's counts",
      display(root, &path)
    ));
  };

  let violations = recorded.violations(&inventory);

  if !json {
    print_report(&inventory, Some(&recorded), list);
    print_verdict(&violations, &recorded, &inventory, root);
  }

  Ok(violations.is_empty())
}

/// Why a `--bless` was refused, naming every dimension that rose.
///
/// Spelled out rather than summarised: the operator asking for a bless is
/// about to be told no, and the only useful answer is which numbers went
/// the wrong way and by how much.
fn refusal(rises: &[baseline::Violation], path: &str) -> String {
  let mut out = format!(
    "refusing to bless {path}: {} dimension(s) rose above the recorded \
     baseline. The ratchet only turns one way - a dimension may fall freely, \
     and a rise is the regression this gate exists to catch. Remove the new \
     presentation rather than recording it:",
    rises.len()
  );
  for rise in rises {
    out.push_str(&format!(
      "\n  {} {}: {} > {} (+{})",
      rise.class,
      rise.dimension,
      rise.live,
      rise.recorded,
      rise.live.saturating_sub(rise.recorded)
    ));
  }
  out
}

/// Render the `xi.inventory/v1` payload. The one JSON writer, so
/// `--bless --json` and a plain `--json` can never disagree about shape.
fn print_json(
  inventory: &Inventory,
  recorded: Option<&Baseline>,
) -> Result<(), String> {
  let payload = serde_json::json!({
    "schema": "xi.inventory/v1",
    "live": &inventory.counts,
    "labels": &inventory.labels,
    "methods": &inventory.methods,
    "crates": &inventory.crate_names,
    "exempt": &inventory.exempt,
    "exempt_size": &inventory.exempt_size,
    "reported_not_ratcheted": { "non_ascii_anywhere": &inventory.glyph_any },
    "baseline": recorded.map(|b| &b.classes),
  });
  println!(
    "{}",
    serde_json::to_string_pretty(&payload)
      .map_err(|e| format!("render JSON: {e}"))?
  );
  Ok(())
}

/// Path relative to `root` when possible, for a readable message.
fn display(root: &Path, path: &Path) -> String {
  path
    .strip_prefix(root)
    .unwrap_or(path)
    .to_string_lossy()
    .replace('\\', "/")
}

/// Render the table. `recorded` is the committed baseline, when there is
/// one.
fn print_report(
  inventory: &Inventory,
  recorded: Option<&Baseline>,
  list: bool,
) {
  println!("ad-hoc presentation inventory");
  println!();
  println!(
    "{:<26}  {:<22}  {:>11}  {:>9}  {:>6}",
    "class", "checked by", "dimension", "live", "base"
  );
  println!("{}", "-".repeat(82));

  for key in CLASS_ORDER {
    let Some(count) = inventory.counts.get(*key) else {
      continue;
    };
    let label = inventory.labels.get(*key).map_or(*key, String::as_str);
    let method = inventory
      .methods
      .get(*key)
      .map_or("?", |m| rules::Method::label(*m));
    let base = recorded.and_then(|b| b.classes.get(*key));

    let mut first = true;
    for (dimension, value) in count.dimensions() {
      let recorded_value = base.and_then(|b| dimension_of(b, dimension));
      let shown_base =
        recorded_value.map_or_else(|| "-".to_owned(), |v| v.to_string());
      let marker = match recorded_value {
        Some(v) if value > v => " OVER",
        Some(v) if value < v => " down",
        _ => "",
      };
      println!(
        "{:<26}  {:<22}  {:>11}  {:>9}  {:>6}{}",
        if first { label } else { "" },
        if first { method } else { "" },
        dimension,
        value,
        shown_base,
        marker
      );
      first = false;
    }
  }

  println!();
  for key in CLASS_ORDER {
    if let Some(names) = inventory.crate_names.get(*key)
      && !names.is_empty()
    {
      let label = inventory.labels.get(*key).map_or(*key, String::as_str);
      println!("{label}: {}", names.join(", "));
    }
  }

  println!();
  println!("exempt (UI definition and tooling, not counted):");
  println!("  by name:  {}", rules::UI_DEFINITION_CRATES.join(", "));
  println!("  tooling:  {}", rules::TOOLING_CRATES.join(", "));
  println!(
    "  present:  {}",
    if inventory.exempt.is_empty() {
      "none of them exist yet".to_owned()
    } else {
      inventory.exempt.join(", ")
    }
  );
  if !inventory.exempt_size.is_empty() {
    println!(
      "  behind the exemption (measured, never ratcheted; styling / print \
       macros / glyph lines):"
    );
    for size in &inventory.exempt_size {
      println!(
        "    {:<12} {:>5} {:>5} {:>5}",
        size.name, size.styling, size.streams, size.glyph_lines
      );
    }
  }

  println!();
  println!("reported, never ratcheted:");
  println!(
    "  non-ASCII anywhere in a source line (comments and doc prose included): \
     {} lines in {} files.",
    inventory.glyph_any.lines, inventory.glyph_any.files
  );
  println!(
    "  This is the \"450 lines\" of tasks.md section 14, re-measured. It is \
     NOT ratcheted, because"
  );
  println!(
    "  a ceiling on it would fail the build for writing a doc comment with an \
     em-dash."
  );
  println!(
    "  The glyph-literal line count above is the subset task 14.5 actually \
     replaces,"
  );
  println!(
    "  and it is 7x smaller: section 14 sizes task 14.5 by that subset, not \
     by this line count."
  );

  println!();
  println!("not visible to this gate (stated, not discovered later):");
  println!(
    "  - a direct stream handle (io::stdout(), io::stderr()); the stream"
  );
  println!("    class counts the four print macros only");
  println!("  - a raw SGR escape typed into a format string");
  println!(
    "  - a glyph written as a \\u{{...}} escape: the literal view keeps"
  );
  println!("    the escape's ASCII text, so it counts zero while printing the");
  println!("    same byte. Rewriting glyphs as escapes would satisfy the");
  println!("    ratchet without replacing anything");
  println!("  - test code: #[cfg(test)] items are skipped in every class");
  println!("  - a manifest class sees that a crate names a dependency,");
  println!("    never whether it uses it; [dev-dependencies] is not read");

  if list {
    println!();
    println!("sites:");
    for key in CLASS_ORDER {
      let Some(sites) = inventory.sites.get(*key) else {
        continue;
      };
      if sites.is_empty() {
        continue;
      }
      let label = inventory.labels.get(*key).map_or(*key, String::as_str);
      println!("  {label}:");
      for site in sites {
        println!("    {}:{}  x{}", site.file, site.line, site.count);
      }
    }
  }
}

/// Print the pass/fail line and, on failure, every dimension that rose.
fn print_verdict(
  violations: &[baseline::Violation],
  recorded: &Baseline,
  inventory: &Inventory,
  root: &Path,
) {
  println!();
  if violations.is_empty() {
    let lowered = recorded.lowered(inventory);
    if lowered.is_empty() {
      println!("PASS: nothing rose above the recorded baseline.");
    } else {
      println!(
        "PASS: {} dimension(s) fell below the baseline. Ratchet them down \
         with `cargo run -p xtask -- inventory --bless`; the baseline is \
         never rewritten silently.",
        lowered.len()
      );
      for (key, dimension, from, to) in lowered {
        println!("  {key} {dimension}: {from} -> {to}");
      }
    }
    return;
  }

  println!("FAIL: ad-hoc presentation increased over the recorded baseline.");
  for violation in violations {
    println!(
      "  {} {}: {} > {} (+{})",
      violation.class,
      violation.dimension,
      violation.live,
      violation.recorded,
      violation.live - violation.recorded
    );
  }
  println!();
  println!(
    "The target is zero outside the UI definition ({}).",
    rules::UI_DEFINITION_CRATES.join(", ")
  );
  println!(
    "Move the decision into the UI definition, or, if the rise is deliberate, \
     say so explicitly by re-recording {}.",
    display(root, &baseline::path(root))
  );
}

/// Read one named dimension out of a recorded class.
fn dimension_of(count: &rules::ClassCount, dimension: &str) -> Option<usize> {
  match dimension {
    "occurrences" => count.occurrences,
    "lines" => count.lines,
    "files" => count.files,
    "crates" => Some(count.crates),
    _ => None,
  }
}
