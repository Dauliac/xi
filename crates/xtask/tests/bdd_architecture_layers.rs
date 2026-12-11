//! BDD: the hermetic-layer class, which until now had no suite at all.
//!
//! Task 2.1 of `openspec/changes/xi-ui-design-system-layers`, and the
//! requirement "A layer's public API does not mention a layer below the one
//! beneath it". `bdd_architecture_classes.rs` covers the presentation and
//! stream classes; the layer class had six unit tests on one function and
//! nothing driving the binary, which is how it stayed "unproven against a
//! live violation" for the tier boundary it exists to hold.
//!
//! Three scenarios, in the order this suite's sibling establishes, because
//! a check that cannot fail is not a check and a check that cannot pass is
//! a nuisance:
//!
//! 1. it **fires** on a leak the text scan is structurally blind to - a
//!    value-tier type imported by bare name and then returned. This is the
//!    scenario that was impossible before `xtask arch` read rustdoc JSON: no
//!    line of that source names the tier, so no text scan can see it;
//! 2. it does **not** fire on the legitimate case - the one permitted value
//!    crossing the boundary, and a private import of the tier, which is what
//!    every module of the semantic tier does by design;
//! 3. the **live** tree reads its tier with rustdoc and stays green, so a
//!    permanent silent fallback to the weaker method is a test failure here
//!    rather than a quieter gate reporting the same PASS.

#![expect(clippy::expect_used, reason = "Fine in tests")]

use std::{
  fs,
  path::{Path, PathBuf},
  process::Command,
};

use serde_json::Value;

/// The class key, as `arch::layers::CLASS` spells it.
const LAYERS: &str = "layer-reexport-leak";

/// Where the gate puts its rustdoc output, as `arch::layers` spells it.
///
/// Spelled again rather than imported: `xtask` has no library target, so an
/// integration test reaches it only as a binary. That is a feature here -
/// the scenario asserts the gate's behaviour without sharing its constants.
const RUSTDOC_TARGET_DIR: &str = "target/xtask-arch-rustdoc";

/// Run `xtask arch ...` with `cwd` as the working directory.
fn run(cwd: &Path, args: &[&str]) -> (i32, String) {
  let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
    .arg("arch")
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

/// Run against `cwd` and parse the `xi.arch/v2` payload.
fn run_json(cwd: &Path) -> Value {
  let (_, text) = run(cwd, &["--json"]);
  serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

/// This workspace's root, found the way the binary finds it.
fn workspace_root() -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR"))
    .ancestors()
    .nth(2)
    .expect("workspace root")
    .to_path_buf()
}

/// The entry for the layer class in the payload's `classes` array.
fn layer_class(payload: &Value) -> &Value {
  payload["classes"]
    .as_array()
    .expect("classes array")
    .iter()
    .find(|entry| entry["key"] == LAYERS)
    .expect("the layer class is reported")
}

/// Every layer finding's `origin: detail`, so a scenario can assert on the
/// line the gate named and on how it learned about it.
fn layer_findings(payload: &Value) -> Vec<String> {
  payload["findings"]
    .as_array()
    .expect("findings array")
    .iter()
    .filter(|found| found["class"] == LAYERS)
    .map(|found| {
      format!(
        "{}: {}",
        found["origin"].as_str().unwrap_or_default(),
        found["detail"].as_str().unwrap_or_default()
      )
    })
    .collect()
}

/// A synthetic two-tier design system that actually COMPILES.
///
/// The `Fixture` in `bdd_architecture_classes.rs` writes manifests with no
/// sources, which is all a manifest-read class needs. Rustdoc has to build
/// what it documents, so this one writes real crates: a value tier with a
/// colour and a Unicode version in it, a facade so the edge classes have
/// something to find, and whatever `src/lib.rs` the scenario hands it.
struct Tier {
  root: PathBuf,
}

impl Tier {
  /// A workspace whose `design-system/semantic` holds `body`.
  fn new(name: &str, body: &str) -> Self {
    let root = std::env::temp_dir()
      .join(format!("xi-arch-layer-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let tier = Self { root };

    tier.write(
      "Cargo.toml",
      concat!(
        "[workspace]\n",
        "members = [ \"crates/*\", \"design-system/*\" ]\n",
        "resolver = \"2\"\n",
        "\n",
        "[workspace.dependencies]\n",
        "xi-view = { path = \"crates/xi-view\", version = \"0.1.0\" }\n",
      ),
    );
    tier.krate("crates/xi-view", "xi-view", "");
    tier.write("crates/xi-view/src/lib.rs", "// The facade.\n");
    tier.krate("design-system/primitive", "xi-design-primitive", "");
    tier.write("design-system/primitive/src/lib.rs", VALUE_TIER_SOURCE);
    tier.krate(
      "design-system/semantic",
      "xi-design-semantic",
      concat!(
        "[dependencies]\n",
        "xi-design-primitive = { path = \"../primitive\", ",
        "version = \"0.1.0\" }\n",
      ),
    );
    tier.write("design-system/semantic/src/lib.rs", body);
    tier
  }

  /// Add `<dir>/Cargo.toml` naming `package`, with `body` after it.
  fn krate(&self, dir: &str, package: &str, body: &str) {
    self.write(
      &format!("{dir}/Cargo.toml"),
      &format!(
        "[package]\nname = \"{package}\"\nversion = \"0.1.0\"\nedition = \
         \"2021\"\n\n{body}"
      ),
    );
  }

  /// Write `body` to a root-relative path, creating its parents.
  fn write(&self, rel: &str, body: &str) {
    let path = self.root.join(rel);
    fs::create_dir_all(path.parent().expect("a parent")).expect("a dir");
    fs::write(&path, body).expect("fixture write");
  }
}

impl Drop for Tier {
  fn drop(&mut self) {
    let _ = fs::remove_dir_all(&self.root);
  }
}

/// The value tier both scenarios document against: one type, one value.
const VALUE_TIER_SOURCE: &str = concat!(
  "pub mod palette {\n",
  "  #[derive(Clone, Copy)]\n",
  "  pub struct Rgb(pub u8);\n",
  "}\n",
  "\n",
  "pub mod width_table {\n",
  "  pub const UNICODE_VERSION: &str = \"16.0\";\n",
  "}\n",
  "\n",
  "pub use palette::Rgb;\n",
  "pub use width_table::UNICODE_VERSION;\n",
);

// ---------------------------------------------------------------------------
// It fires, on the leak no text scan can read
// ---------------------------------------------------------------------------

/// A semantic tier that imports `Rgb` by bare name and then hands it out.
///
/// Line 3 is the only line that names the value tier, and it is a PRIVATE
/// import, which the tier is required to be able to do. The two public
/// items that leak - line 6 and line 12 - mention nothing a scanner could
/// match on.
const LEAKS_BY_BARE_NAME: &str = concat!(
  "// A tier that leaks the value tier by bare name.\n",
  "\n",
  "use xi_design_primitive::Rgb;\n",
  "\n",
  "// The leak a text scan cannot read: no line below names the tier.\n",
  "pub fn leaked() -> Rgb {\n",
  "  Rgb(1)\n",
  "}\n",
  "\n",
  "// The same leak, as a public field.\n",
  "pub struct Holder {\n",
  "  pub channel: Rgb,\n",
  "}\n",
);

#[test]
fn a_bare_name_leak_fires_where_the_text_scan_is_blind() {
  // GIVEN a semantic tier whose public API returns and holds a value-tier
  // type it imported by bare name
  let tier = Tier::new("bare-name", LEAKS_BY_BARE_NAME);

  // Nothing a text scan reads is a leak here. Asserted against the fixture
  // itself rather than described, because if this stops being true the
  // scenario below stops proving anything.
  for (number, line) in LEAKS_BY_BARE_NAME.lines().enumerate() {
    assert!(
      !(line.contains("pub") && line.contains("xi_design_primitive")),
      "line {} of the fixture is readable by a text scan: {line}",
      number + 1
    );
  }

  // WHEN the gate runs
  let payload = run_json(&tier.root);
  let class = layer_class(&payload);
  let findings = layer_findings(&payload);

  // The rustdoc pass is what this scenario is about, so its absence is
  // asserted first and by name. Without this the failure below would read
  // as "the leak was not found" when the cause was "cargo would not run".
  assert_eq!(
    payload["layer_scan"]["read_by"], "rustdoc",
    "the gate fell back to the text scan, which cannot see this leak: {}",
    payload["layer_scan"]["why"]
  );

  // THEN both leaks are found - as ONE finding keyed by the file, whose
  // count is two and whose detail names both lines. The key stopped
  // carrying a line number because an entry keyed that way had to be
  // re-pinned by hand every time the prose above the violation grew; the
  // cost is exactly this, that two leaks in one file can no longer be
  // allowed and refused separately. The ratchet on the count is what
  // still catches a third, and this fails the build either way because
  // nothing in this tree is allowlisted.
  assert_eq!(class["findings"], 1, "{payload:#}");
  assert_eq!(class["violations"], 1, "{payload:#}");
  let leak = payload["findings"]
    .as_array()
    .expect("findings array")
    .iter()
    .find(|found| found["class"] == LAYERS)
    .expect("the one layer finding");
  assert_eq!(
    leak["key"], "design-system/semantic/src/lib.rs",
    "{payload:#}"
  );
  assert_eq!(leak["count"], 2, "{payload:#}");
  let detail = leak["detail"].as_str().unwrap_or_default();
  assert!(
    detail.contains("line 6:"),
    "the returned type is named with its line: {detail}"
  );
  assert!(
    detail.contains("line 12:"),
    "the public field is named with its line: {detail}"
  );

  // AND each one names the item and the tier path it resolved to, which is
  // the fact only rustdoc has. A text scan can quote a line; it cannot say
  // that `Rgb` is `xi_design_primitive::palette::Rgb`.
  for found in &findings {
    assert!(
      found.contains("reaches struct xi_design_primitive::palette::Rgb"),
      "{found}"
    );
  }
}

// ---------------------------------------------------------------------------
// It does not fire on the tier doing what the tier is for
// ---------------------------------------------------------------------------

/// A semantic tier that resolves the value tier and keeps it.
///
/// `UNICODE_VERSION` crosses because it is a `&'static str`: an answer with
/// no route back to the width table. `Rgb` is used in a body and never
/// appears in a signature.
const RESOLVES_WITHOUT_LEAKING: &str = concat!(
  "// A tier that resolves the value tier without handing it out.\n",
  "\n",
  "use xi_design_primitive::Rgb;\n",
  "\n",
  "pub use xi_design_primitive::UNICODE_VERSION;\n",
  "\n",
  "pub struct Ink(u8);\n",
  "\n",
  "impl Ink {\n",
  "  #[must_use]\n",
  "  pub fn of(channel: u8) -> Self {\n",
  "    let _primitive = Rgb(channel);\n",
  "    Self(channel)\n",
  "  }\n",
  "}\n",
);

#[test]
fn the_permitted_value_crosses_and_a_private_use_does_not_count() {
  // GIVEN a semantic tier re-exporting the one permitted value, importing
  // the tier privately, and resolving to its own type
  let tier = Tier::new("permitted", RESOLVES_WITHOUT_LEAKING);

  // WHEN the gate runs
  let payload = run_json(&tier.root);

  // THEN nothing is found at all. A rule that fired here would forbid the
  // dependency the semantic tier exists to have, and would make a renderer
  // unable to state which Unicode version its widths came from.
  assert_eq!(layer_class(&payload)["findings"], 0, "{payload:#}");

  // AND the rustdoc pass is what established that, so this is a clean
  // document rather than a pass that looked at nothing.
  assert_eq!(
    payload["layer_scan"]["read_by"], "rustdoc",
    "the gate fell back to the text scan, so this scenario proved nothing \
     about the rustdoc pass: {}",
    payload["layer_scan"]["why"]
  );
  assert_eq!(
    payload["layer_scan"]["crates"],
    serde_json::json!(["xi-design-semantic"]),
    "{payload:#}"
  );
}

// ---------------------------------------------------------------------------
// The live tree
// ---------------------------------------------------------------------------

/// Can rustdoc JSON be produced in THIS environment, by hand?
///
/// The gate falls back to the text scan rather than failing when rustdoc
/// cannot answer, which is right, and silent, which is the risk. This probe
/// is the other half of the invariant: the gate must use rustdoc exactly
/// when rustdoc is available. A compiler that dropped `RUSTC_BOOTSTRAP`, or
/// a sandbox without cargo, fails the probe too, so the scenario below
/// still asserts something rather than passing by accident.
fn rustdoc_json_is_available(root: &Path) -> bool {
  Command::new("cargo")
    .current_dir(root)
    .env("RUSTC_BOOTSTRAP", "1")
    .args([
      "rustdoc",
      "-q",
      "--offline",
      "-p",
      "xi-design-semantic",
      "--target-dir",
    ])
    .arg(root.join(RUSTDOC_TARGET_DIR))
    .args([
      "--",
      "-Z",
      "unstable-options",
      "--output-format",
      "json",
      "--document-hidden-items",
    ])
    .output()
    .is_ok_and(|out| out.status.success())
}

#[test]
fn the_live_tree_reads_its_tier_with_rustdoc_and_stays_green() {
  // GIVEN the live workspace
  let root = workspace_root();

  // WHEN the gate runs
  let payload = run_json(&root);
  let class = layer_class(&payload);

  // THEN every layer finding is written down, so the class holds. The
  // count is NOT pinned: the one live finding lives in a crate another bead
  // is deleting, and a test that failed when the violation went away would
  // be a test that punishes the fix.
  assert!(class["findings"].is_u64(), "{payload:#}");
  assert_eq!(
    class["violations"], 0,
    "a layer leak that is not in the allowlist: {payload:#}"
  );

  // AND the method is stated, and it is the stronger one wherever the
  // stronger one can run. Without this the class could degrade to the text
  // scan for good and report the same PASS with two blind spots back.
  let scan = &payload["layer_scan"];
  if rustdoc_json_is_available(&root) {
    assert_eq!(
      scan["read_by"], "rustdoc",
      "rustdoc answers here, so the gate must not be reading the tier with a \
       text scan: {payload:#}"
    );
    assert!(scan["format_version"].is_u64(), "{payload:#}");
    assert_eq!(
      scan["crates"],
      serde_json::json!(["xi-design-semantic"]),
      "{payload:#}"
    );
  } else {
    assert_eq!(scan["read_by"], "text", "{payload:#}");
    assert!(
      scan["why"].as_str().is_some_and(|why| !why.is_empty()),
      "a fallback states its reason: {payload:#}"
    );
  }

  // AND the rendered report says so too, next to the tier it read.
  let (_, text) = run(&root, &[]);
  assert!(text.contains("a path into it is read by:"), "{text}");
  assert!(
    text.contains("the layer class, checked by rustdoc JSON and source scan:"),
    "the class states its method above its blind spots: {text}"
  );
}
