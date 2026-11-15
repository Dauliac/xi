//! `xtask arch` - the architecture gate, starting with the edge rule.
//!
//! Section 15 of `openspec/changes/xi-output-design-system/tasks.md` inverts
//! the workspace's dependency graph at `xi-view`. This subcommand is the part
//! of that which a machine can hold: it reads `Cargo.toml`, not prose, and
//! fails the build when an edge runs the wrong way.
//!
//! Task **15.2** (the edge rule) is implemented here, in [`edges`]. Task
//! **15.5** (presentation dependencies above the facade, and direct stream
//! writes outside the composition root) extends the same report with further
//! [`edges::Class`] variants; it does not need a second command, a second
//! walk of the tree or a second notion of what a consumer is.
//!
//! Why it is a command and not only a test: the requirement asks that the
//! architecture "be verified mechanically, in the same build that runs the
//! tests". `crates/xtask/tests/bdd_architecture_edges.rs` drives this code
//! against synthetic workspaces with known answers *and* against the live
//! tree; `nix/checks.nix`'s `xi-arch` runs the command itself, the way
//! `xi-inventory` runs the inventory gate. One is the rule's unit test, the
//! other is the rule applied to this repository.

pub mod edges;
pub mod graph;

use std::path::Path;

use edges::{Class, Report};
use graph::{FACADE, Role};

/// Run the subcommand against the workspace at `root`.
///
/// Returns `true` when the edge rule holds.
///
/// # Errors
///
/// Fails if the workspace manifests cannot be read or parsed, or if the JSON
/// payload cannot be rendered.
pub fn run(root: &Path, json: bool) -> Result<bool, String> {
  let graph = graph::read(root)?;
  let report = edges::check(&graph);

  if json {
    let payload = serde_json::json!({
      "schema": "xi.arch/v1",
      "task": "15.2",
      "classes": Class::ALL
        .iter()
        .map(|class| serde_json::json!({
          "key": class,
          "title": class.title(),
          "method": "manifest",
          "violations": report.of_class(*class).len(),
        }))
        .collect::<Vec<_>>(),
      "violations": &report.violations,
      "renderers_present": &report.renderers_present,
      "renderers_absent": &report.renderers_absent,
      "facade_present": report.facade_present,
      "reported_not_gated": { "facade_adoption": &report.adoption },
      "pass": report.passes(),
    });
    println!(
      "{}",
      serde_json::to_string_pretty(&payload)
        .map_err(|e| format!("render JSON: {e}"))?
    );
  } else {
    print_report(&graph, &report);
  }

  Ok(report.passes())
}

/// The human table. One line per class, then the detail of anything broken.
fn print_report(graph: &graph::Graph, report: &Report) {
  println!("xi architecture: the edge rule (task 15.2)\n");
  println!("  {:<42} {:<10} result", "rule", "method");
  for class in Class::ALL {
    let broken = report.of_class(*class).len();
    let result = if broken == 0 {
      "ok".to_owned()
    } else {
      format!("{broken} broken")
    };
    println!("  {:<42} {:<10} {result}", class.title(), "manifest");
  }

  println!("\nroles, by name rather than by detection:");
  println!(
    "  {:<10} {FACADE} ({})",
    format!("{}:", Role::Facade.label()),
    if report.facade_present {
      "in the tree"
    } else {
      "not in the tree"
    }
  );
  println!(
    "  {:<10} in the tree {}; named and not yet in the tree {}",
    format!("{}:", Role::Renderer.label()),
    list(&report.renderers_present),
    list(&report.renderers_absent)
  );
  println!(
    "  {:<10} {} ({})",
    format!("{}:", Role::Consumer.label()),
    report.adoption.consumers,
    list(
      &graph
        .with_role(Role::Consumer)
        .iter()
        .map(|node| node.name.clone())
        .collect::<Vec<_>>()
    )
  );

  if !report.violations.is_empty() {
    println!("\nbroken edges:");
    for found in &report.violations {
      println!("  {}: {}", found.origin, found.detail);
    }
  }

  println!("\nreported, never gated:");
  println!(
    "  consumers naming the facade: {} of {}{}",
    report.adoption.naming.len(),
    report.adoption.consumers,
    if report.adoption.naming.is_empty() {
      String::new()
    } else {
      format!(" ({})", list(&report.adoption.naming))
    }
  );
  for line in WHY_ADOPTION_IS_NOT_GATED {
    println!("  {line}");
  }

  println!("\nnot visible to this rule (stated, not discovered later):");
  for line in BLIND_SPOTS {
    println!("  {line}");
  }

  if report.passes() {
    println!("\nPASS: no edge runs from a consumer to a renderer, or back.");
  } else {
    println!(
      "\nFAIL: {} broken edge(s). The facade is the only UI crate a consumer \
       may name.",
      report.violations.len()
    );
  }
}

/// Why the positive half of the rule is counted rather than gated.
///
/// Printed rather than left to a reader of this file, because the reason a
/// number is zero is the part that goes missing first.
const WHY_ADOPTION_IS_NOT_GATED: &[&str] = &[
  "The spec sentence has two halves. \"No edge runs from a consumer to a",
  "renderer or back\" is a negative, and every rule above gates it.",
  "\"Consumers depend on xi-view\" is a positive, and the view models a",
  "consumer would emit are the porting work of sections 2 and 10 and of",
  "task 15.6. Gating it today could only be satisfied by a dependency no",
  "code uses, which clippy flags and which is dishonest besides, so it is",
  "counted here instead. The enabling half IS gated: the facade is a",
  "workspace dependency, so adopting it is one line and never a version",
  "decision taken at a call site.",
];

/// What a manifest cannot reveal. "The gate reports what it cannot see."
const BLIND_SPOTS: &[&str] = &[
  "- a manifest edge is all this reads. Whether a crate USES what it names",
  "  is a source fact; an unused dependency passes here, and is caught by",
  "  clippy and by review rather than by this.",
  "- a [patch] table or a .cargo/config.toml redirect that makes one",
  "  package name resolve to a different crate is not read. A `package =`",
  "  rename inside a dependency entry IS resolved.",
  "- a renderer reached through a re-export of some third crate is an edge",
  "  to that third crate, which this cannot tell from any other edge. The",
  "  renderers exist to be named, so the hole only opens if someone builds",
  "  a crate whose purpose is to launder one.",
  "- presentation dependencies above the facade, and direct stream writes",
  "  outside the composition root, are the other two classes of this same",
  "  requirement. They are task 15.5 and are not checked here yet; until",
  "  then `cargo run -p xtask -- inventory` is the measure of the first.",
];

/// `a, b, c`, or `none` for an empty list.
fn list(names: &[String]) -> String {
  if names.is_empty() {
    "none".to_owned()
  } else {
    names.join(", ")
  }
}
