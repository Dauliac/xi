//! `xtask arch` - the architecture gate.
//!
//! Section 15 of `openspec/changes/xi-output-design-system/tasks.md` inverts
//! the workspace's dependency graph at `xi-view`. This subcommand is the part
//! of that which a machine can hold, and it is the whole of the requirement
//! "The boundary is enforced by a gate, not by convention":
//!
//! > **THEN** it reports zero consumer-to-renderer edges, zero presentation
//! > dependencies above the facade, and zero direct stream writes outside the
//! > composition root
//! > **AND** it fails the build on any of them
//!
//! Seven classes, in seven modules, because they are established several
//! different ways and a module that claimed otherwise would be lying in its
//! signature:
//!
//! | class | module | method |
//! | ----- | ------ | ------ |
//! | consumer-to-renderer edges | [`edges`] (task 15.2) | manifest |
//! | presentation above the facade | [`presentation`] (15.5) | manifest |
//! | the nix runner outside the fact store | [`facts`] (3.2) | manifest |
//! | stream writes outside the root | [`streams`] (15.5) | source scan |
//! | the value tier re-exported | [`layers`] (2.1) | rustdoc + scan |
//! | formatting outside the layers | [`formatting`] (2.2) | source scan |
//! | a build submission naming no monitor | [`submission`] (xi-amyk) | scan |
//!
//! [`submission`] is bead xi-amyk, and it is the second class here that is
//! not about presentation: it asks whether a nix build submission can be
//! handed the live region the composition root opened. The inversion
//! [`edges`] enforces is what makes that answerable - a consumer may not
//! name a renderer, so the only legal mechanism is threading
//! `Option<&mut dyn Monitor>` down from the root - and nothing asserted
//! that the threading had happened. Its own module documentation carries
//! the measurement, including the two mute delegates deleted rather than
//! scanned, because a compiler error cannot be forgotten.
//!
//! [`layers`] and [`formatting`] are
//! `openspec/changes/xi-ui-design-system-layers`, and the second of them is
//! the one that reaches what the manifest and stream classes cannot. They
//! check manifest edges, presentation dependencies and stream handles; none
//! of them reads what a write CARRIES, so all three were green over a
//! `write!(rendered, " [default]")` in a domain crate for as long as it
//! existed.
//!
//! [`facts`] is `openspec/changes/xi-nix-fact-repository`, and it is the
//! only class here that is not about presentation at all: it asks who may
//! invoke Nix, not who may write a byte. It shares [`presentation`]'s shape
//! because the question has the same form - one banned dependency name, a
//! named set of homes - and nothing else.
//!
//! Each class states its own method in the report, and each carries its own
//! blind-spot list, which the report prints. That is the scenario "The gate
//! reports what it cannot see" - the limit of the check is documented here
//! rather than discovered later.
//!
//! # Why `arch` is a command and not only a test
//!
//! The requirement asks that the architecture "be verified mechanically, in
//! the same build that runs the tests". `crates/xtask/tests/` drives this
//! code against synthetic workspaces with known answers *and* against the
//! live tree; `nix/checks.nix`'s `xi-arch` runs the command itself, the way
//! `xi-inventory` runs the inventory gate. One is the rule's unit test, the
//! other is the rule applied to this repository.
//!
//! # Why there is an allowlist
//!
//! Two of the three classes are red in this tree today, by several beads'
//! worth of unfinished demolition. A gate that fails on the day it lands is
//! a gate that gets ignored, and then the day a *new* violation arrives
//! nothing happens - which is the only day the rule was ever for. So the
//! known violations are written down, each with the bead that removes it,
//! and the gate fails on anything that is **not** written down. See
//! [`allowlist`] for the ratchet's exact semantics and for why `--bless`
//! can only ever remove.

pub mod allowlist;
pub mod edges;
pub mod facts;
pub mod formatting;
pub mod graph;
pub mod layers;
pub mod presentation;
pub mod streams;
pub mod submission;

use std::path::Path;

use allowlist::Allowlist;
use graph::{FACADE, Role};
use serde::Serialize;

use crate::inventory::rules::Method;

/// One thing a rule matched, whichever rule matched it.
///
/// A *finding* is not yet a verdict. It becomes a violation when the
/// allowlist does not cover it, and a disclosed-and-owned exception when it
/// does; the difference is [`Finding::bead`], which the allowlist fills in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
  /// Class key, as the class module defines it.
  pub class:  &'static str,
  /// Identity within the class, stable under edits that are not the fix.
  /// Each class module documents the shape of its own keys.
  pub key:    String,
  /// Where to look: a manifest, or a workspace-relative source path.
  pub origin: String,
  /// What is wrong, phrased so it can be fixed without re-deriving it.
  pub detail: String,
  /// Occurrences at this key. One for the manifest classes; for the stream
  /// class, a key is a file and this is how many writes it holds.
  pub count:  usize,
  /// The bead that owns removing it, when the allowlist names one.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub bead:   Option<String>,
}

/// One class's line in the report.
#[derive(Debug, Clone, Serialize)]
pub struct ClassReport {
  /// Stable key, also the allowlist key.
  pub key:        &'static str,
  /// One line naming what the class forbids.
  pub title:      &'static str,
  /// Manifest or source scan. Stated, never inferred.
  pub method:     Method,
  /// Everything the rule matched.
  pub findings:   usize,
  /// How many of those an allowlist entry covers.
  pub allowed:    usize,
  /// How many of those fail the build.
  pub violations: usize,
}

/// Run the subcommand against the workspace at `root`.
///
/// Returns `true` when every class holds, counting an allowlisted finding
/// as holding.
///
/// # Errors
///
/// Fails if the workspace manifests or sources cannot be read, if the
/// allowlist cannot be read or written, or if the JSON payload cannot be
/// rendered.
pub fn run(root: &Path, json: bool, bless: bool) -> Result<bool, String> {
  let graph = graph::read(root)?;
  let edges = edges::check(&graph);
  let presentation = presentation::check(&graph);
  let facts = facts::check(&graph);
  let streams = streams::check(root, &graph)?;
  let layers = layers::check(root, &graph)?;
  let formatting = formatting::check(root, &graph)?;
  let submission = submission::check(root, &graph)?;

  let mut findings: Vec<Finding> = Vec::new();
  for broken in &edges.violations {
    findings.push(Finding {
      class:  broken.class.key(),
      // The edge class has no allowlist entry today and is not expected to
      // acquire one: it is the class this whole section exists to make
      // true, and it is already true. The detail text is in the key so two
      // broken edges out of one manifest cannot collide; it is stable
      // because the text is a constant in `edges.rs`.
      key:    format!("{} | {}", broken.origin, broken.detail),
      origin: broken.origin.clone(),
      detail: broken.detail.clone(),
      count:  1,
      bead:   None,
    });
  }
  findings.extend(presentation.findings.iter().cloned());
  findings.extend(facts.findings.iter().cloned());
  findings.extend(streams.findings.iter().cloned());
  findings.extend(layers.findings.iter().cloned());
  findings.extend(formatting.findings.iter().cloned());
  findings.extend(submission.findings.iter().cloned());

  let path = allowlist::path(root);
  let known = Allowlist::read(&path)?;
  let rises = known.rises(&findings);
  let beadless = known.beadless();
  let unexplained = known.unexplained();
  for found in &mut findings {
    found.bead = known
      .entry(found.class, &found.key)
      .map(|entry| entry.bead.clone());
  }

  if bless {
    return bless_it(root, &path, &known, &findings, &rises, json);
  }

  let classes = classes(&edges, &findings, &known);
  let violations: Vec<&Finding> = findings
    .iter()
    .filter(|found| {
      rises
        .iter()
        .any(|rise| rise.class == found.class && rise.key == found.key)
    })
    .collect();
  // Stale and lowered entries were advisory, and `nix/checks.nix` runs
  // this without `--bless`, so an allowance wider than the violation it
  // covers outlived every CI run and pre-authorised the violations that
  // grew into it. See `allowlist`, "Why an entry the tree has outgrown
  // fails".
  let stale = known.stale(&findings);
  let lowered = known.lowered(&findings);
  let passes = violations.is_empty()
    && beadless.is_empty()
    && unexplained.is_empty()
    && stale.is_empty()
    && lowered.is_empty();

  if json {
    let payload = serde_json::json!({
      "schema": "xi.arch/v2",
      // Task 3.2 is `openspec/changes/xi-nix-fact-repository`; the other
      // two are xi-output-design-system. The numbers collide across
      // changes, which is why the schema version is not derived from them.
      "tasks": ["15.2", "15.5", "3.2"],
      "classes": &classes,
      "findings": &findings,
      "violations": &violations,
      "allowlist": {
        "path": allowlist::RELATIVE_PATH,
        "entries": known.entries.len(),
        "beadless": beadless.iter().map(|e| &e.key).collect::<Vec<_>>(),
        "unexplained": unexplained
          .iter()
          .map(|e| &e.key)
          .collect::<Vec<_>>(),
        "stale": stale
          .iter()
          .map(|e| format!("{} {}", e.class, e.key))
          .collect::<Vec<_>>(),
        "lowered": lowered
          .iter()
          .map(|(e, live)| {
            format!("{} {}: {} -> {live}", e.class, e.key, e.count)
          })
          .collect::<Vec<_>>(),
      },
      "renderers_present": &edges.renderers_present,
      "renderers_absent": &edges.renderers_absent,
      "facade_present": edges.facade_present,
      // The crates holding `Role::Root`, as a list because the report
      // states what it found rather than what it expected. A length other
      // than one is a fact worth seeing: zero means the binary is absent
      // from this tree, and more than one cannot happen while `ROOT` is a
      // single name, so if it ever does the membership test has changed.
      "composition_root": graph
        .with_role(Role::Root)
        .iter()
        .map(|node| node.name.clone())
        .collect::<Vec<_>>(),
      // Not gated, and not a finding: which method the layer class read
      // its tier with. `classes[].method` is a three-word label shared
      // with the inventory gate, so it cannot carry a schema version or a
      // fallback reason; this can.
      "layer_scan": &layers.method,
      "reported_not_gated": {
        "facade_adoption": &edges.adoption,
        "presentation_dev_only": &presentation.dev_only,
        "nix_runner_dev_only": &facts.dev_only,
        "stream_exemptions": &streams.exempt,
        "build_submission_sites": submission.sites,
        "build_submissions_naming_a_monitor": &submission.naming,
        "build_submission_exemptions": &submission.exempt,
      },
      "pass": passes,
    });
    println!(
      "{}",
      serde_json::to_string_pretty(&payload)
        .map_err(|e| format!("render JSON: {e}"))?
    );
  } else {
    print_report(
      &graph,
      &edges,
      &presentation,
      &facts,
      &streams,
      &layers,
      &formatting,
      &submission,
      &classes,
      &findings,
      &known,
      &violations,
      passes,
    );
  }

  Ok(passes)
}

/// `--bless`: prune what the tree no longer needs, and refuse a rise.
fn bless_it(
  root: &Path,
  path: &Path,
  known: &Allowlist,
  findings: &[Finding],
  rises: &[allowlist::Rise],
  json: bool,
) -> Result<bool, String> {
  if !rises.is_empty() {
    return Err(refusal(rises, &display(root, path)));
  }
  let next = known.pruned(findings);
  let dropped = known.entries.len() - next.entries.len();
  next.write(path)?;
  if json {
    println!(
      "{}",
      serde_json::to_string_pretty(&serde_json::json!({
        "schema": "xi.arch/v2",
        "blessed": display(root, path),
        "entries": next.entries.len(),
        "dropped": dropped,
      }))
      .map_err(|e| format!("render JSON: {e}"))?
    );
  } else {
    println!(
      "Blessed {}: {dropped} entry(ies) dropped, {} left.",
      display(root, path),
      next.entries.len()
    );
    println!(
      "Nothing was added. A new violation is a hand edit of that file, with \
       its bead and its reason."
    );
  }
  Ok(true)
}

/// Why a `--bless` was refused, naming every finding that is not covered.
fn refusal(rises: &[allowlist::Rise], path: &str) -> String {
  let mut out = format!(
    "refusing to bless {path}: {} finding(s) the allowlist does not cover. \
     `--bless` only ever REMOVES - it prunes entries the tree no longer needs \
     and lowers counts that fell. Adding one is a hand edit, with the bead \
     that owns removing it and the reason it is still here, because that is \
     what makes a new exception visible in review:",
    rises.len()
  );
  for rise in rises {
    out.push_str(&format!(
      "\n  {} {}: {} > {} ({}) at {}",
      rise.class,
      rise.key,
      rise.live,
      rise.allowed,
      if rise.is_entry {
        "over its entry"
      } else {
        "no entry"
      },
      rise.origin
    ));
  }
  out
}

/// Build the per-class lines, in report order.
fn classes(
  edges: &edges::Report,
  findings: &[Finding],
  known: &Allowlist,
) -> Vec<ClassReport> {
  let mut out: Vec<ClassReport> = edges::Class::ALL
    .iter()
    .map(|class| {
      ClassReport {
        key:        class.key(),
        title:      class.title(),
        method:     Method::Manifest,
        findings:   edges.of_class(*class).len(),
        allowed:    0,
        violations: edges.of_class(*class).len(),
      }
    })
    .collect();
  out.push(class_line(
    presentation::CLASS,
    presentation::TITLE,
    Method::Manifest,
    findings,
    known,
  ));
  out.push(class_line(
    facts::CLASS,
    facts::TITLE,
    Method::Manifest,
    findings,
    known,
  ));
  out.push(class_line(
    streams::CLASS,
    streams::TITLE,
    Method::SourceScan,
    findings,
    known,
  ));
  out.push(class_line(
    layers::CLASS,
    layers::TITLE,
    Method::SourceScan,
    findings,
    known,
  ));
  out.push(class_line(
    formatting::CLASS,
    formatting::TITLE,
    Method::SourceScan,
    findings,
    known,
  ));
  out.push(class_line(
    submission::CLASS,
    submission::TITLE,
    Method::SourceScan,
    findings,
    known,
  ));
  out
}

/// One class line, counting its findings against the allowlist.
fn class_line(
  key: &'static str,
  title: &'static str,
  method: Method,
  findings: &[Finding],
  known: &Allowlist,
) -> ClassReport {
  let mine: Vec<&Finding> =
    findings.iter().filter(|found| found.class == key).collect();
  let violations = mine
    .iter()
    .filter(|found| {
      found.count > known.entry(key, &found.key).map_or(0, |e| e.count)
    })
    .count();
  ClassReport {
    key,
    title,
    method,
    findings: mine.len(),
    allowed: mine.len() - violations,
    violations,
  }
}

/// The human report: one line per class, then the detail of anything broken.
#[expect(
  clippy::too_many_arguments,
  reason = "One printer over seven classes, which is the point of having \
            one report rather than seven gates"
)]
fn print_report(
  graph: &graph::Graph,
  edges: &edges::Report,
  presentation: &presentation::Found,
  facts: &facts::Found,
  streams: &streams::Found,
  layers: &layers::Found,
  formatting: &formatting::Found,
  submission: &submission::Found,
  classes: &[ClassReport],
  findings: &[Finding],
  known: &Allowlist,
  violations: &[&Finding],
  passes: bool,
) {
  println!("xi architecture gate (tasks 15.2, 15.5 and 3.2)\n");
  println!(
    "  {:<44} {:<12} {:>5} {:>5} {:>5}",
    "rule", "checked by", "found", "known", "new"
  );
  for class in classes {
    println!(
      "  {:<44} {:<12} {:>5} {:>5} {:>5}",
      class.title,
      class.method.label(),
      class.findings,
      class.allowed,
      class.violations
    );
  }

  println!("\nroles, by name rather than by detection:");
  println!(
    "  {:<18} {FACADE} ({})",
    format!("{}:", Role::Facade.label()),
    if edges.facade_present {
      "in the tree"
    } else {
      "not in the tree"
    }
  );
  println!(
    "  {:<18} {} (the one crate that may name a renderer)",
    format!("{}:", Role::Root.label()),
    list(
      &graph
        .with_role(Role::Root)
        .iter()
        .map(|node| node.name.clone())
        .collect::<Vec<_>>()
    )
  );
  println!(
    "  {:<18} in the tree {}; named and not yet in the tree {}",
    format!("{}:", Role::Renderer.label()),
    list(&edges.renderers_present),
    list(&edges.renderers_absent)
  );
  println!(
    "  {:<18} {} ({})",
    format!("{}:", Role::Consumer.label()),
    edges.adoption.consumers,
    list(
      &graph
        .with_role(Role::Consumer)
        .iter()
        .map(|node| node.name.clone())
        .collect::<Vec<_>>()
    )
  );
  println!(
    "  presentation may live in: {}",
    presentation::PRESENTATION_HOMES.join(", ")
  );
  // The homes, not the banned name: a reader checking this class needs to
  // know who is ALLOWED, because that is the half no finding can reveal.
  println!(
    "  the nix runner may be named by: {}",
    facts::FACT_HOMES.join(", ")
  );
  println!(
    "  the composition root is: {}",
    streams::COMPOSITION_ROOT.join(", ")
  );
  println!(
    "  stream writes outside it: {} in {} file(s)",
    streams.writes(),
    streams.findings.len()
  );
  // Coverage, not just violations. A source-scan class that looked at
  // nothing reports clean, and the only way a reader can tell that apart
  // from a tree with nothing to find is the denominator.
  println!(
    "  the value tier is: {} ({} crate(s) scanned for a path into it)",
    layers::VALUE_TIER_PACKAGE,
    layers.scanned.len()
  );
  // Both numbers, because a finding here is a FILE and its count is how
  // many lines of that file leak. See `layers::Found::leaks`.
  println!(
    "  public paths into it: {} line(s) in {} file(s)",
    layers.leaks(),
    layers.findings.len()
  );
  // Which of that class's two methods actually answered. A rustdoc pass
  // that quietly degraded to the text scan is a weaker gate printing the
  // same PASS, so the method is stated rather than left to be inferred.
  println!("  a path into it is read by: {}", layers.method.label());
  println!(
    "  presentation bytes outside the layers: {} in {} file(s), with {} \
     crate(s) exempt",
    formatting.bytes(),
    formatting.findings.len(),
    formatting.exempt.len()
  );
  // The denominator again, and for the stronger reason: this class is
  // clean for a file that names a monitor ANYWHERE in it, so the number
  // of sites it decided about is the only way to see that it decided.
  println!(
    "  a nix build is submitted in: {} file(s), of which {} name a \
     `Monitor`",
    submission.sites,
    submission.naming.len()
  );
  println!(
    "  submissions that name none: {} in {} file(s)",
    submission.submissions(),
    submission.findings.len()
  );

  if !violations.is_empty() {
    println!("\nNEW - not in the allowlist, and these fail the build:");
    for found in violations {
      println!("  [{}] {}: {}", found.class, found.origin, found.detail);
    }
  }

  let beadless = known.beadless();
  if !beadless.is_empty() {
    println!(
      "\nallowlist entries that name no bead ({} is a failure on its own, \
       because an allowlisted violation that owns nobody is a forgotten one):",
      allowlist::RELATIVE_PATH
    );
    for entry in &beadless {
      println!("  {} {}", entry.class, entry.key);
    }
  }

  let unexplained = known.unexplained();
  if !unexplained.is_empty() {
    println!(
      "\nallowlist entries that give no reason (also a failure on its own: \
       the field was declared required and read by nothing, so a reviewer \
       had no way to judge the exception):"
    );
    for entry in &unexplained {
      println!("  {} {}", entry.class, entry.key);
    }
  }

  let owned: Vec<&Finding> = findings
    .iter()
    .filter(|found| found.bead.is_some())
    .collect();
  if !owned.is_empty() {
    println!(
      // NAMING, not owned. Six entries named a bead that had closed with
      // the violation still live, and this heading is what said they were
      // in hand (bd:xi-f1rn). Nothing here resolves an id.
      "\nknown, allowlisted in {}, each NAMING a bead - an id this gate \
       does not resolve:",
      allowlist::RELATIVE_PATH
    );
    for found in owned {
      println!(
        "  {:<10} {:<42} {}",
        found.bead.as_deref().unwrap_or("-"),
        found.origin,
        found.detail
      );
    }
  }

  let stale = known.stale(findings);
  let lowered = known.lowered(findings);
  if !stale.is_empty() || !lowered.is_empty() {
    println!(
      "\nFAILING, ratchet not turned - `cargo run -p xtask -- arch --bless`. \
       An entry wider than the violation it covers allows the ones that grow \
       into it:"
    );
    for entry in &stale {
      println!("  gone:  {} {} ({})", entry.class, entry.key, entry.bead);
    }
    for (entry, live) in &lowered {
      println!(
        "  fell:  {} {}: {} -> {live}",
        entry.class, entry.key, entry.count
      );
    }
  }

  println!("\nreported, never gated:");
  println!(
    "  consumers naming the facade: {} of {}{}",
    edges.adoption.naming.len(),
    edges.adoption.consumers,
    if edges.adoption.naming.is_empty() {
      String::new()
    } else {
      format!(" ({})", list(&edges.adoption.naming))
    }
  );
  for line in WHY_ADOPTION_IS_NOT_GATED {
    println!("  {line}");
  }
  println!(
    "  presentation crates named only in [dev-dependencies]: {}",
    list(&presentation.dev_only)
  );
  println!(
    "  the nix runner named only in [dev-dependencies]: {}",
    list(&facts.dev_only)
  );
  println!("  stream writes behind an exemption, sized:");
  for exempt in &streams.exempt {
    println!(
      "    {:>5}  {:<46} {}",
      exempt.writes, exempt.what, exempt.reason
    );
  }
  println!("  build submissions behind an exemption, sized:");
  for exempt in &submission.exempt {
    println!(
      "    {:>5}  {:<46} {}",
      exempt.submissions, exempt.what, exempt.reason
    );
  }
  println!(
    "  files submitting a build and naming a monitor: {}",
    list(&submission.naming)
  );

  println!("\nnot visible to this gate (stated, not discovered later):");
  println!("  the edge class, checked by manifest:");
  for line in edges::BLIND_SPOTS {
    println!("  {line}");
  }
  println!("  the presentation class, checked by manifest:");
  for line in presentation::BLIND_SPOTS {
    println!("  {line}");
  }
  println!("  the fact class, checked by manifest:");
  for line in facts::BLIND_SPOTS {
    println!("  {line}");
  }
  println!("  the stream class, checked by source scan:");
  for line in streams::BLIND_SPOTS {
    println!("  {line}");
  }
  println!("  the layer class, checked by rustdoc JSON and source scan:");
  for line in layers::BLIND_SPOTS {
    println!("  {line}");
  }
  println!("  the formatting class, checked by source scan:");
  for line in formatting::BLIND_SPOTS {
    println!("  {line}");
  }
  println!("  the submission class, checked by source scan:");
  for line in submission::BLIND_SPOTS {
    println!("  {line}");
  }

  if passes {
    println!(
      "\nPASS: no edge runs from a consumer to a renderer, no presentation \
       crate sits\nabove the facade, no crate but the fact store names the \
       nix runner, no stream\nis written outside the composition root, the \
       value tier is not re-exported, no presentation byte is\nwritten \
       outside the design system and no nix build is submitted by a file \
       that\nnames no monitor, except the {} finding(s) the allowlist \
       names, each naming\na bead and giving a reason.",
      findings.len()
    );
  } else {
    println!(
      "\nFAIL: {} finding(s) the allowlist does not cover, {} entry(ies) \
       naming no bead, {} giving no reason, {} the tree no longer needs and \
       {} allowing more than the tree holds.",
      violations.len(),
      beadless.len(),
      unexplained.len(),
      stale.len(),
      lowered.len()
    );
  }
}

/// Why the positive half of the edge rule is counted rather than gated.
///
/// Printed rather than left to a reader of this file, because the reason a
/// number is zero is the part that goes missing first.
const WHY_ADOPTION_IS_NOT_GATED: &[&str] = &[
  "The spec sentence has two halves. \"No edge runs from a consumer to a",
  "renderer or back\" is a negative, and every edge rule gates it.",
  "\"Consumers depend on xi-view\" is a positive, and the view models a",
  "consumer would emit are the porting work of sections 2 and 10 and of",
  "task 15.6. Gating it today could only be satisfied by a dependency no",
  "code uses, which clippy flags and which is dishonest besides, so it is",
  "counted here instead. The enabling half IS gated: the facade is a",
  "workspace dependency, so adopting it is one line and never a version",
  "decision taken at a call site.",
];

/// Path relative to `root` when possible, for a readable message.
fn display(root: &Path, path: &Path) -> String {
  path
    .strip_prefix(root)
    .unwrap_or(path)
    .to_string_lossy()
    .replace('\\', "/")
}

/// `a, b, c`, or `none` for an empty list.
fn list(names: &[String]) -> String {
  if names.is_empty() {
    "none".to_owned()
  } else {
    names.join(", ")
  }
}
