//! BDD: `xtask inventory` is the gate of the `xi-output-architecture`
//! requirement "The boundary is enforced by a gate, not by convention", and
//! of `openspec/changes/xi-output-design-system/tasks.md` task 14.1.
//!
//! Two kinds of test live here.
//!
//! The first kind drives the real binary against a **synthetic workspace**
//! written into a temp directory, with counts that are known by
//! construction. Those tests pin the behaviour of the gate - exit codes,
//! the ratchet, `--bless`, the manifest-versus-source-scan labelling -
//! independently of whatever the live tree happens to contain today.
//!
//! The second kind runs the binary against **this** workspace and asserts
//! that the committed baseline still describes it, so the gate is honest on
//! the day it lands.

#![expect(clippy::expect_used, reason = "Fine in tests")]

use std::{
  fs,
  path::{Path, PathBuf},
  process::Command,
};

use serde_json::{Value, json};

/// Run `xtask inventory ...` with `cwd` as the working directory.
///
/// Returns the exit code and the merged output.
fn run(cwd: &Path, args: &[&str]) -> (i32, String) {
  let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
    .arg("inventory")
    .args(args)
    .current_dir(cwd)
    .output()
    .expect("spawn xtask");
  let merged = format!(
    "{}{}",
    String::from_utf8_lossy(&out.stdout),
    String::from_utf8_lossy(&out.stderr)
  );
  (out.status.code().unwrap_or(-1), merged)
}

/// This workspace's root, found the way the binary finds it.
fn workspace_root() -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR"))
    .ancestors()
    .nth(2)
    .expect("workspace root")
    .to_path_buf()
}

/// Build a `classes` map for a fixture baseline.
///
/// Each source-scanned class takes `[first, files, crates]`, where `first`
/// is occurrences for the yansi and stream classes and lines for the glyph
/// class.
fn classes(
  yansi: [usize; 3],
  stream: [usize; 3],
  glyph: [usize; 3],
  color_eyre: usize,
  inquire: usize,
) -> Value {
  json!({
    "yansi-styling": {
      "key": "yansi-styling",
      "occurrences": yansi[0],
      "files": yansi[1],
      "crates": yansi[2],
    },
    "stream-writes": {
      "key": "stream-writes",
      "occurrences": stream[0],
      "files": stream[1],
      "crates": stream[2],
    },
    "glyph-literals": {
      "key": "glyph-literals",
      "lines": glyph[0],
      "files": glyph[1],
      "crates": glyph[2],
    },
    "color-eyre": { "key": "color-eyre", "crates": color_eyre },
    "inquire": { "key": "inquire", "crates": inquire },
    "indicatif": {
      "key": "indicatif",
      "occurrences": 0,
      "lines": 0,
      "files": 0,
      "crates": 0,
    },
  })
}

/// What the fixture below measures, by construction.
fn exact_classes() -> Value {
  classes([2, 1, 1], [2, 1, 1], [1, 1, 1], 0, 0)
}

/// The fixture's one source file, assembled line by line so no formatter
/// can reflow a literal out from under the assertions.
///
/// Counted, by construction: two styling call sites, one in each of the
/// two spellings `yansi` 1.x allows for one ink decision (`.bold()` and
/// `Paint::red(..)`); two stream writes; one glyph-literal line.
/// Everything else is an adversarial case that must **not** count - a
/// `println!` named in a doc comment, one commented out, one inside a
/// string, a styled write inside `#[cfg(test)]` in both spellings, a
/// builder entry point (`Paint::new`, which picks no ink), and a
/// non-ASCII arrow in a comment.
fn demo_source() -> String {
  [
    "use yansi::Paint;",
    "",
    "/// Doc prose with an arrow \u{2192} and a `println!` that cannot count.",
    "pub fn show() {",
    "  println!(\"{}\", \"ok\".bold());",
    "  eprintln!(\"{} {}\", \"done \u{2713}\", Paint::red(\"-\"));",
    "  let _ = Paint::new(\"no ink picked here\");",
    "  // println!(\"commented out\");",
    "  let _ = \"println! inside a string\";",
    "  let _ = \"Paint::green(x) inside a string\";",
    "}",
    "",
    "#[cfg(test)]",
    "mod tests {",
    "  #[test]",
    "  fn t() {",
    "    println!(\"{} {}\", \"x\".dim(), Paint::blue(\"y\"));",
    "  }",
    "}",
    "",
  ]
  .join("\n")
}

/// A synthetic workspace whose counts are known by construction.
struct Fixture {
  root: PathBuf,
}

impl Fixture {
  fn new(name: &str) -> Self {
    let root = std::env::temp_dir().join(format!(
      "xi-inventory-fixture-{}-{name}",
      std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("crates/demo/src")).expect("fixture dirs");
    fs::create_dir_all(root.join("crates/xtask")).expect("fixture dirs");

    write(&root.join("Cargo.toml"), &[
      "[workspace]",
      "members = [ \"crates/*\" ]",
      "resolver = \"3\"",
    ]);
    write(&root.join("crates/demo/Cargo.toml"), &[
      "[package]",
      "name = \"demo\"",
      "version = \"0.1.0\"",
      "",
      "[dependencies]",
      "yansi = \"1\"",
      "",
      "[dev-dependencies]",
      "inquire = \"0.9\"",
    ]);
    // The fixture's xtask crate exists only to hold the baseline; it is
    // exempt from the scan exactly as the real one is.
    write(&root.join("crates/xtask/Cargo.toml"), &[
      "[package]",
      "name = \"xtask\"",
      "version = \"0.1.0\"",
    ]);
    fs::write(root.join("crates/demo/src/lib.rs"), demo_source())
      .expect("demo src");

    Self { root }
  }

  fn baseline(&self) -> PathBuf {
    self.root.join("crates/xtask/inventory-baseline.json")
  }

  fn write_baseline(&self, classes: &Value) {
    let doc = json!({ "note": [], "classes": classes });
    fs::write(self.baseline(), doc.to_string()).expect("fixture baseline");
  }
}

impl Drop for Fixture {
  fn drop(&mut self) {
    let _ = fs::remove_dir_all(&self.root);
  }
}

/// Write `lines` to `path`, newline separated.
fn write(path: &Path, lines: &[&str]) {
  let mut text = lines.join("\n");
  text.push('\n');
  fs::write(path, text).expect("write fixture file");
}

// -- Requirement: the gate reads the manifests, not the prose -----------

/// Scenario: the six classes are counted exactly as specified, against a
/// tree whose contents are known rather than measured.
#[test]
fn the_six_classes_are_counted_by_construction() {
  let fixture = Fixture::new("counts");
  let (code, out) = run(&fixture.root, &["--bless"]);
  assert_eq!(code, 0, "--bless must succeed: {out}");

  let text = fs::read_to_string(fixture.baseline()).expect("blessed file");
  let json: Value = serde_json::from_str(&text).expect("valid baseline JSON");

  assert_eq!(json["classes"], exact_classes(), "got {out}");
}

/// Scenario: the gate exits zero when nothing rose.
#[test]
fn the_gate_passes_when_nothing_rose() {
  let fixture = Fixture::new("pass");
  fixture.write_baseline(&exact_classes());
  let (code, out) = run(&fixture.root, &[]);
  assert_eq!(code, 0, "{out}");
  assert!(out.contains("PASS"), "{out}");
}

/// Scenario: an increase fails the build, and names the class, the
/// dimension and the size of the rise.
#[test]
fn the_gate_fails_the_build_on_an_increase() {
  let fixture = Fixture::new("increase");
  fixture.write_baseline(&classes([1, 1, 1], [0, 0, 0], [1, 1, 1], 0, 0));

  let (code, out) = run(&fixture.root, &[]);
  assert_eq!(code, 1, "an increase must fail the build: {out}");
  assert!(out.contains("FAIL"), "{out}");
  assert!(
    out.contains("stream-writes occurrences: 2 > 0 (+2)"),
    "{out}"
  );
}

/// Scenario: ratcheting down passes, is reported, and does **not** rewrite
/// the baseline. The file only ever changes under `--bless`.
#[test]
fn ratcheting_down_passes_but_never_rewrites_silently() {
  let fixture = Fixture::new("ratchet");
  fixture.write_baseline(&classes([9, 9, 9], [9, 9, 9], [9, 9, 9], 9, 9));
  let before = fs::read_to_string(fixture.baseline()).expect("baseline");

  let (code, out) = run(&fixture.root, &[]);
  assert_eq!(code, 0, "{out}");
  assert!(out.contains("fell below the baseline"), "{out}");
  assert!(
    out.contains("--bless"),
    "the report must name the flag: {out}"
  );

  let after = fs::read_to_string(fixture.baseline()).expect("baseline");
  assert_eq!(before, after, "a passing run must not rewrite the baseline");

  let (code, out) = run(&fixture.root, &["--bless"]);
  assert_eq!(code, 0, "{out}");
  let blessed = fs::read_to_string(fixture.baseline()).expect("baseline");
  assert_ne!(before, blessed, "--bless must rewrite the baseline");
}

/// Scenario: blessing a rise is refused.
///
/// The compare direction is pinned above; this pins the *record*
/// direction, which is the one that can undo it. `--bless` is the only
/// command that rewrites the ceiling, so a bless that recorded whatever
/// it measured would turn the gate into a rubber stamp: a regression plus
/// one unflagged command, and the ceiling is permanently looser with no
/// trace anywhere. The refusal names every dimension that rose, and the
/// file is left exactly as it was.
#[test]
fn blessing_a_rise_is_refused_and_the_baseline_is_left_alone() {
  // GIVEN a baseline below the tree it describes
  let fixture = Fixture::new("bless-rise");
  fixture.write_baseline(&classes([1, 1, 1], [0, 0, 0], [1, 1, 1], 0, 0));
  let before = fs::read_to_string(fixture.baseline()).expect("baseline");

  // WHEN a bless is asked for
  let (code, out) = run(&fixture.root, &["--bless"]);

  // THEN it is refused
  assert_ne!(code, 0, "blessing a rise must not succeed: {out}");
  assert!(
    out.contains("refusing to bless"),
    "the refusal has to say what it refused: {out}"
  );

  // AND it names the dimension that rose, and by how much
  assert!(
    out.contains("stream-writes occurrences: 2 > 0 (+2)"),
    "the refusal names every risen dimension: {out}"
  );

  // AND the committed ceiling is untouched
  let after = fs::read_to_string(fixture.baseline()).expect("baseline");
  assert_eq!(
    before, after,
    "a refused bless must not rewrite the baseline"
  );
}

/// Scenario: blessing a tree that only fell still works.
///
/// The refusal above must not cost the ratchet its forward gear: the
/// whole point of the file is that a demolition step re-records its own
/// progress.
#[test]
fn blessing_a_fall_records_it() {
  // GIVEN a baseline above the tree it describes
  let fixture = Fixture::new("bless-fall");
  fixture.write_baseline(&classes([9, 9, 9], [9, 9, 9], [9, 9, 9], 9, 9));

  // WHEN a bless is asked for
  let (code, out) = run(&fixture.root, &["--bless"]);

  // THEN it is recorded
  assert_eq!(code, 0, "{out}");
  assert!(out.contains("Blessed"), "{out}");

  // AND the gate now passes with nothing left over
  let (code, out) = run(&fixture.root, &[]);
  assert_eq!(code, 0, "{out}");
  assert!(out.contains("PASS: nothing rose"), "{out}");
}

/// Scenario: a missing baseline is an error, not a silent pass. A gate that
/// passes because it has nothing to compare against is not a gate.
#[test]
fn a_missing_baseline_is_an_error() {
  let fixture = Fixture::new("missing");
  let (code, out) = run(&fixture.root, &[]);
  assert_ne!(code, 0, "{out}");
  assert!(out.contains("no baseline at"), "{out}");
}

// -- Requirement: the gate reports what it cannot see -------------------

/// Scenario: every class says whether it was established by reading a
/// manifest or by scanning source, so the limit of the check is documented
/// rather than discovered later.
#[test]
fn every_class_states_its_method() {
  let fixture = Fixture::new("method");
  fixture.write_baseline(&exact_classes());
  let (code, out) = run(&fixture.root, &[]);
  assert_eq!(code, 0, "{out}");

  for (class, method) in [
    ("yansi styling call sites", "source scan"),
    ("direct println!/eprintln!", "source scan"),
    ("non-ASCII glyph literals", "source scan"),
    ("color-eyre", "manifest"),
    ("inquire prompts", "manifest"),
    ("indicatif bars", "manifest + source scan"),
  ] {
    let row = out
      .lines()
      .find(|l| l.starts_with(class))
      .unwrap_or_else(|| panic!("no row for {class} in:\n{out}"));
    assert!(
      row.contains(method),
      "{class} must be labelled `{method}`, got: {row}"
    );
  }

  assert!(
    out.contains("not visible to this gate"),
    "the gate must state its blind spots: {out}"
  );
  assert!(
    out.contains("io::stdout()"),
    "a direct stream handle is the headline blind spot: {out}"
  );
  assert!(
    out.contains(r"\u{...}"),
    "a glyph written as an escape is a way to satisfy the glyph ratchet \
     without replacing anything, so it belongs on the stated list: {out}"
  );
}

/// Scenario: `--json` carries the same facts for a machine, including the
/// method per class.
#[test]
fn json_carries_the_method_and_the_baseline() {
  let fixture = Fixture::new("json");
  fixture.write_baseline(&exact_classes());
  let (code, out) = run(&fixture.root, &["--json"]);
  assert_eq!(code, 0, "{out}");

  let json: Value =
    serde_json::from_str(&out).expect("stdout is one JSON document");
  assert_eq!(json["schema"], "xi.inventory/v1");
  assert_eq!(json["methods"]["color-eyre"], "manifest");
  assert_eq!(json["methods"]["yansi-styling"], "source-scan");
  assert_eq!(json["methods"]["indicatif"], "manifest-and-source-scan");
  assert_eq!(json["live"]["stream-writes"]["occurrences"], 2);
  assert_eq!(json["baseline"]["stream-writes"]["occurrences"], 2);
}

/// Scenario: `--bless --json` is machine-readable too.
///
/// A scripted demolition step blesses and reads the new numbers back in
/// one invocation. Printing the human table at it instead would hand it
/// something unparseable with no error, which is the opposite of task
/// 14.1's "ratcheting down never happens silently".
#[test]
fn blessing_in_json_emits_json_not_the_human_table() {
  let fixture = Fixture::new("bless-json");
  let (code, out) = run(&fixture.root, &["--bless", "--json"]);
  assert_eq!(code, 0, "{out}");

  let json: Value = serde_json::from_str(&out)
    .unwrap_or_else(|e| panic!("--bless --json must emit JSON ({e}): {out}"));
  assert_eq!(json["schema"], "xi.inventory/v1");
  // AND the numbers it reports are the ones it just wrote
  assert_eq!(json["live"], exact_classes());
  assert_eq!(json["baseline"], exact_classes());
  let written = fs::read_to_string(fixture.baseline()).expect("blessed file");
  let on_disk: Value = serde_json::from_str(&written).expect("valid JSON");
  assert_eq!(on_disk["classes"], exact_classes());
}

/// Scenario: the exemption states its own size.
///
/// Naming which crates are exempt without naming how much sits behind the
/// exemption leaves a reader unable to tell a six-site exemption from an
/// eighty-site one. `xtask` is the gate's own reporter and is the larger
/// of the two, so the disclosure is load-bearing.
#[test]
fn the_exemption_states_how_much_it_covers() {
  let fixture = Fixture::new("exempt-size");
  // Give the exempt tooling crate a source file with known counts: two
  // styling calls, one print macro, one glyph-literal line.
  fs::create_dir_all(fixture.root.join("crates/xtask/src")).expect("xtask src");
  write(&fixture.root.join("crates/xtask/src/main.rs"), &[
    "use yansi::Paint;",
    "fn main() {",
    "  println!(\"{} {}\", \"a\".bold(), Paint::green(\"\u{2713}\"));",
    "}",
  ]);
  fixture.write_baseline(&exact_classes());

  let (code, out) = run(&fixture.root, &[]);
  assert_eq!(code, 0, "an exempt crate contributes nothing: {out}");
  assert!(
    out.contains("behind the exemption"),
    "the report must state the size of the exemption: {out}"
  );
  let row = out
    .lines()
    .find(|l| l.trim_start().starts_with("xtask"))
    .unwrap_or_else(|| panic!("no xtask disclosure row in:\n{out}"));
  let numbers: Vec<usize> = row
    .split_whitespace()
    .skip(1)
    .filter_map(|t| t.parse().ok())
    .collect();
  assert_eq!(
    numbers,
    vec![2, 1, 1],
    "the disclosure is measured with the same rules, not asserted: {row}"
  );

  // AND the machine payload carries it too
  let (code, out) = run(&fixture.root, &["--json"]);
  assert_eq!(code, 0, "{out}");
  let json: Value = serde_json::from_str(&out).expect("one JSON document");
  let sizes = json["exempt_size"]
    .as_array()
    .expect("exempt_size is a list");
  let xtask = sizes
    .iter()
    .find(|s| s["name"] == "xtask")
    .expect("xtask is disclosed");
  assert_eq!(xtask["styling"], 2);
  assert_eq!(xtask["streams"], 1);
  assert_eq!(xtask["glyph_lines"], 1);
}

/// Scenario: a UI-definition crate is exempt, because that is where
/// presentation is allowed to live.
#[test]
fn ui_definition_crates_are_exempt() {
  let fixture = Fixture::new("exempt");
  fs::create_dir_all(fixture.root.join("crates/xi-design-component/src"))
    .expect("xi-design-component dirs");
  write(
    &fixture.root.join("crates/xi-design-component/Cargo.toml"),
    &[
      "[package]",
      "name = \"xi-design-component\"",
      "version = \"0.1.0\"",
      "",
      "[dependencies]",
      "yansi = \"1\"",
      "inquire = \"0.9\"",
    ],
  );
  write(
    &fixture.root.join("crates/xi-design-component/src/lib.rs"),
    &["pub fn p() { println!(\"{}\", \"x\".bold()); }"],
  );

  fixture.write_baseline(&exact_classes());
  let (code, out) = run(&fixture.root, &[]);
  assert_eq!(
    code, 0,
    "xi-design-component must contribute nothing to any class, got:\n{out}"
  );
}

/// Scenario: the exemption follows the package name, not the directory.
///
/// The exemption says which crate *is* the UI definition. A crate's
/// identity is the name cargo links it by, so keying on the directory
/// under `crates/` would let any crate claim the exemption with `mkdir
/// crates/xi-view` - a hole in a gate whose stated purpose is to make
/// evasion impossible.
#[test]
fn the_exemption_follows_the_package_name_not_the_directory() {
  // GIVEN an ordinary crate parked in a directory named after the facade
  let fixture = Fixture::new("exempt-by-package");
  fs::create_dir_all(fixture.root.join("crates/xi-view/src"))
    .expect("impostor dirs");
  write(&fixture.root.join("crates/xi-view/Cargo.toml"), &[
    "[package]",
    "name = \"impostor\"",
    "version = \"0.1.0\"",
  ]);
  write(&fixture.root.join("crates/xi-view/src/lib.rs"), &[
    "pub fn p() { println!(\"one more write\"); }",
  ]);

  // WHEN the gate runs against the baseline that described the tree
  // before it was added
  fixture.write_baseline(&exact_classes());
  let (code, out) = run(&fixture.root, &[]);

  // THEN the write is counted: `impostor` is not the UI definition,
  // whatever its directory is called
  assert_eq!(
    code, 1,
    "a directory name must not buy the exemption:\n{out}"
  );
  assert!(
    out.contains("stream-writes occurrences: 3 > 2 (+1)"),
    "{out}"
  );
}

// -- Requirement: the gate is honest on the day it lands ----------------

/// Scenario: the committed baseline describes this workspace right now.
///
/// A baseline recorded from a different tree is a gate that measures
/// nothing. If this fails, the live tree moved: re-record it with
/// `cargo xtask inventory --bless` and commit the diff, which is the
/// ratchet turning.
#[test]
fn the_committed_baseline_matches_the_live_tree() {
  let root = workspace_root();
  let (code, out) = run(&root, &["--json"]);
  assert_eq!(code, 0, "{out}");

  let json: Value =
    serde_json::from_str(&out).expect("stdout is one JSON document");

  assert_eq!(
    json["live"], json["baseline"],
    "crates/xtask/inventory-baseline.json no longer describes this tree. \
     Re-record it with `cargo xtask inventory --bless` and commit the diff."
  );
}

/// Scenario: the gate passes on this workspace today, so it lands green and
/// every later rise is attributable to the change that caused it.
#[test]
fn the_gate_passes_on_this_workspace_today() {
  let root = workspace_root();
  let (code, out) = run(&root, &[]);
  assert_eq!(code, 0, "{out}");
  assert!(out.contains("PASS"), "{out}");
}
