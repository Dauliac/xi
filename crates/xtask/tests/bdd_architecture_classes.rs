//! BDD: the architecture gate's other two classes, and its ratchet.
//!
//! Task 15.5 of `openspec/changes/xi-output-design-system/tasks.md`. The
//! edge class (15.2) has its own suite in `bdd_architecture_edges.rs`; this
//! one covers the two classes 15.5 adds and the allowlist both share:
//!
//! * **presentation above the facade**, checked by manifest - the scenario "The
//!   banned set is explicit and checked";
//! * **stream writes outside the composition root**, checked by source scan
//!   - the scenario "A consumer cannot write to a stream";
//! * **the method is stated** - the scenario "The gate reports what it cannot
//!   see", whose THEN clause is that the gate "states that this class is
//!   checked by source scan rather than by manifest, and reports the count it
//!   found". That is a regression test here rather than prose in a module doc.
//!
//! Every rule gets three scenarios, in this order, because a check that
//! cannot fail is not a check and a check that cannot pass is a nuisance:
//!
//! 1. it **fires** on a synthetic workspace built to break it;
//! 2. it does **not** fire on the legitimate case - the UI definition naming a
//!    colour crate, the composition root writing to a stream;
//! 3. the **live** tree is where it says it is.

#![expect(clippy::expect_used, reason = "Fine in tests")]

use std::{
  collections::BTreeMap,
  fs,
  path::{Path, PathBuf},
  process::Command,
};

use serde_json::Value;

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
fn run_json(cwd: &Path) -> (i32, Value) {
  let (code, text) = run(cwd, &["--json"]);
  let parsed =
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}"));
  (code, parsed)
}

/// This workspace's root, found the way the binary finds it.
fn workspace_root() -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR"))
    .ancestors()
    .nth(2)
    .expect("workspace root")
    .to_path_buf()
}

/// The entry for `class` in the payload's `classes` array.
fn class_of<'a>(payload: &'a Value, class: &str) -> &'a Value {
  payload["classes"]
    .as_array()
    .expect("classes array")
    .iter()
    .find(|entry| entry["key"] == class)
    .unwrap_or_else(|| panic!("class {class} is reported"))
}

/// How many findings of `class` fail the build.
fn broken(payload: &Value, class: &str) -> u64 {
  class_of(payload, class)["violations"]
    .as_u64()
    .expect("a count")
}

/// How many findings of `class` the rule matched at all.
fn found(payload: &Value, class: &str) -> u64 {
  class_of(payload, class)["findings"]
    .as_u64()
    .expect("a count")
}

const PRESENTATION: &str = "presentation-above-facade";
const STREAMS: &str = "stream-write-outside-root";
const FACTS: &str = "nix-command-outside-facts";
const SUBMISSION: &str = "build-submission-without-monitor";

/// A synthetic workspace, built one file at a time.
struct Fixture {
  root: PathBuf,
}

impl Fixture {
  /// A workspace whose root declares `xi-view` as a workspace dependency,
  /// so the edge classes pass and a scenario only has to arrange its own.
  fn new(name: &str) -> Self {
    let root = std::env::temp_dir()
      .join(format!("xi-arch-class-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("crates")).expect("fixture dirs");
    write(
      &root.join("Cargo.toml"),
      concat!(
        "[workspace]\n",
        "members = [ \"crates/*\" ]\n",
        "resolver = \"3\"\n",
        "\n",
        "[workspace.dependencies]\n",
        "xi-view = { path = \"crates/xi-view\", version = \"0.1.0\" }\n",
      ),
    );
    let fixture = Self { root };
    fixture.krate("xi-view", "");
    fixture
  }

  /// Add `crates/<name>/Cargo.toml` with `body` after the package table.
  fn krate(&self, name: &str, body: &str) -> &Self {
    let dir = self.root.join("crates").join(name);
    fs::create_dir_all(&dir).expect("fixture crate dir");
    write(
      &dir.join("Cargo.toml"),
      &format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n\n{body}"),
    );
    self
  }

  /// Append `line` to the root manifest's `[workspace.dependencies]`.
  ///
  /// That table is the last thing [`Fixture::new`] writes, so an append
  /// lands inside it. It exists for the inherited-rename scenario, which
  /// is the one spelling of a dependency name that the member manifest
  /// does not contain at all.
  fn workspace_dep(&self, line: &str) -> &Self {
    let path = self.root.join("Cargo.toml");
    let mut text = fs::read_to_string(&path).expect("a root manifest");
    text.push_str(line);
    text.push('\n');
    write(&path, &text);
    self
  }

  /// Add `crates/<name>/src/<file>` with `body`.
  fn source(&self, name: &str, file: &str, body: &str) -> &Self {
    let path = self.root.join("crates").join(name).join("src").join(file);
    fs::create_dir_all(path.parent().expect("a parent")).expect("src dir");
    write(&path, body);
    self
  }

  /// Write `entries` as the fixture's `arch-allowlist.json`.
  fn allowlist(&self, entries: &str) -> &Self {
    let dir = self.root.join("crates").join("xtask");
    fs::create_dir_all(&dir).expect("xtask dir");
    write(
      &dir.join("arch-allowlist.json"),
      &format!("{{ \"note\": [], \"entries\": [{entries}] }}\n"),
    );
    self
  }

  /// The allowlist as the gate last wrote it.
  fn allowlist_text(&self) -> String {
    fs::read_to_string(self.root.join("crates/xtask/arch-allowlist.json"))
      .expect("an allowlist")
  }
}

impl Drop for Fixture {
  fn drop(&mut self) {
    let _ = fs::remove_dir_all(&self.root);
  }
}

/// Write `body` to `path`.
fn write(path: &Path, body: &str) {
  fs::write(path, body).expect("fixture write");
}

// ---------------------------------------------------------------------------
// Presentation dependencies live below the facade only
// ---------------------------------------------------------------------------

#[test]
fn a_consumer_naming_a_banned_crate_fails_the_gate() {
  // GIVEN a consumer that names one of the banned set
  let fixture = Fixture::new("banned-in-consumer");
  fixture.krate("xi-core", "[dependencies]\nratatui = \"0.29\"\n");

  // WHEN the workspace manifests are read
  let (code, payload) = run_json(&fixture.root);

  // THEN the build fails, and the message names the manifest and the table.
  assert_eq!(broken(&payload, PRESENTATION), 1, "{payload:#}");
  assert_eq!(code, 1, "{payload:#}");
  let (_, text) = run(&fixture.root, &[]);
  assert!(text.contains("crates/xi-core/Cargo.toml"), "{text}");
  assert!(text.contains("ratatui"), "{text}");
  assert!(text.contains("[dependencies]"), "{text}");
}

#[test]
fn the_ui_definition_may_name_a_presentation_crate() {
  // GIVEN the three crates the spec names as the places a presentation
  // crate may live, each naming one
  let fixture = Fixture::new("banned-in-ui");
  for (krate, dep) in [
    ("xi-design-semantic", "yansi"),
    ("xi-design-component", "ratatui"),
    ("xi-live", "indicatif"),
  ] {
    fixture.krate(
      krate,
      &format!("[dependencies]\nxi-view = \"0.1.0\"\n{dep} = \"1\"\n"),
    );
  }

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN nothing is found at all: this is where presentation belongs, and a
  // rule that fired here would forbid the UI definition from being a UI.
  assert_eq!(found(&payload, PRESENTATION), 0, "{payload:#}");
  assert_eq!(code, 0, "{payload:#}");
}

#[test]
fn the_facade_itself_may_not_name_a_presentation_crate() {
  // GIVEN xi-view naming a colour crate. The facade is deliberately NOT in
  // the list of places presentation may live: "a facade that depends on a
  // renderer is not a facade, it is a re-export".
  let fixture = Fixture::new("banned-in-facade");
  fixture.krate("xi-view", "[dependencies]\nyansi = \"1\"\n");

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN it fails, so the scenario "The facade carries no presentation
  // dependency of its own" cannot be repealed by widening a list.
  assert_eq!(broken(&payload, PRESENTATION), 1, "{payload:#}");
  assert_eq!(code, 1, "{payload:#}");
}

#[test]
fn a_banned_crate_in_the_dev_table_is_reported_and_never_gated() {
  // GIVEN a consumer naming a presentation crate only for its tests. The
  // inventory gate makes the same call: a crate that lists yansi for its
  // tests is not a presentation consumer.
  let fixture = Fixture::new("banned-in-dev");
  fixture.krate("xi-core", "[dev-dependencies]\nyansi = \"1\"\n");

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN it passes, and the fact is disclosed rather than dropped.
  assert_eq!(found(&payload, PRESENTATION), 0, "{payload:#}");
  assert_eq!(code, 0, "{payload:#}");
  assert_eq!(
    payload["reported_not_gated"]["presentation_dev_only"],
    serde_json::json!(["xi-core -> yansi"]),
    "{payload:#}"
  );
}

#[test]
fn nu_ansi_term_is_in_the_banned_set() {
  // GIVEN nu-ansi-term, which bead xi-56va recorded as a colour crate that
  // appeared in NO banned list anywhere in this workspace, so every gate
  // reported green over a second colour vocabulary in xi-repl.
  let fixture = Fixture::new("nu-ansi-term");
  fixture.krate("xi-repl", "[dependencies]\nnu-ansi-term = \"0.50\"\n");

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN it fires, which is the scenario's last line - "a new crate added
  // to that list fails the check until it is placed" - working in the one
  // direction that matters: the gate stops being blind before the
  // placement work starts.
  assert_eq!(broken(&payload, PRESENTATION), 1, "{payload:#}");
  assert_eq!(code, 1, "{payload:#}");
}

// ---------------------------------------------------------------------------
// A Nix fact has exactly one owner
// ---------------------------------------------------------------------------

#[test]
fn a_crate_that_is_not_the_fact_store_may_not_name_the_nix_runner() {
  // GIVEN a crate that is not the fact store, naming the crate that knows
  // how to invoke Nix. That is the scenario "A consumer that asks Nix
  // directly fails the gate" under the requirement "A Nix fact has exactly
  // one owner" in openspec/changes/xi-nix-fact-repository/specs/
  // xi-nix-facts/spec.md.
  let fixture = Fixture::new("runner-in-consumer");
  fixture.krate("xi-core", "[dependencies]\nnix-command = \"0.2\"\n");

  // WHEN the workspace manifests are read
  let (code, payload) = run_json(&fixture.root);

  // THEN the build fails, and the message names the manifest and the table.
  assert_eq!(broken(&payload, FACTS), 1, "{payload:#}");
  assert_eq!(code, 1, "{payload:#}");
  let (_, text) = run(&fixture.root, &[]);
  assert!(text.contains("crates/xi-core/Cargo.toml"), "{text}");
  assert!(text.contains("nix-command"), "{text}");
  assert!(text.contains("[dependencies]"), "{text}");
}

#[test]
fn the_fact_store_may_name_the_nix_runner() {
  // GIVEN the fact store, which is the one crate the requirement names:
  // "Every piece of state xi learns from Nix MUST be obtained through the
  // fact store."
  //
  // That crate is `xi-fact-store`. This fixture said `nix-facts` until
  // bead xi-yrrm, and the name was stale rather than wrong-by-choice: the
  // seam moved in bead xi-c39m, because `Facts::get` must OBTAIN and
  // `nix-facts` performs no IO. Moving `FACT_HOMES` turned this assertion
  // red, which is what a pinned expectation is for - and this test is a
  // SECOND pinning of the same designation, so the one named in
  // `crates/xtask/src/arch/facts.rs` was not the only line to move.
  let fixture = Fixture::new("runner-in-facts");
  fixture.krate("xi-fact-store", "[dependencies]\nnix-command = \"0.2\"\n");

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN nothing is found at all. A rule that fired here would forbid the
  // fact store from obtaining a fact, which is its whole job.
  assert_eq!(found(&payload, FACTS), 0, "{payload:#}");
  assert_eq!(code, 0, "{payload:#}");
}

#[test]
fn the_representation_is_not_a_home_for_the_nix_runner() {
  // GIVEN `nix-facts`, which is the representation and not the store. It
  // held the only `FACT_HOMES` entry until bead xi-yrrm, and this is the
  // control that makes the scenario above mean something: without it, the
  // positive passes for a list containing EITHER name, which is exactly
  // the state the gate was in while it read 13 found / 13 known / 0 new
  // and PASS.
  //
  // MEASURED on the real crate rather than argued: `nix_command` appeared
  // in `crates/nix-facts` in two doc comments and nowhere else, and
  // dropping the dependency left `cargo check -p nix-facts --all-targets`
  // at exit 0. A permission granted to a crate that cannot use it is
  // invisible in every count the report prints.
  let fixture = Fixture::new("runner-in-representation");
  fixture.krate("nix-facts", "[dependencies]\nnix-command = \"0.2\"\n");

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN it is a finding like any other consumer's, and the build fails.
  assert_eq!(broken(&payload, FACTS), 1, "{payload:#}");
  assert_eq!(code, 1, "{payload:#}");
}

#[test]
fn the_nix_runner_in_the_dev_table_is_reported_and_never_gated() {
  // GIVEN a consumer naming the runner only for its tests. The requirement
  // is about state "xi learns from Nix", which is a property of what ships;
  // a test that shells out to Nix learns nothing the program then trusts.
  // The presentation class draws the line in the same place and for the
  // same reason, so the two manifest classes answer the dev table alike.
  //
  // No member of this workspace exercises this branch: all fourteen
  // declarations measured at 6c98ef6 sit in `[dependencies]`. The fixture
  // is therefore the only proof the filter works, which is why it exists.
  let fixture = Fixture::new("runner-in-dev");
  fixture.krate("xi-core", "[dev-dependencies]\nnix-command = \"0.2\"\n");

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN it passes, and the fact is disclosed rather than dropped.
  assert_eq!(found(&payload, FACTS), 0, "{payload:#}");
  assert_eq!(code, 0, "{payload:#}");
  assert_eq!(
    payload["reported_not_gated"]["nix_runner_dev_only"],
    serde_json::json!(["xi-core -> nix-command"]),
    "{payload:#}"
  );
}

#[test]
fn an_inherited_rename_cannot_hide_the_nix_runner() {
  // GIVEN the THIRD spelling of a dependency name, which is the one that
  // defeated three successive fixes of `crates/nix-facts`'s own manifest
  // guard: the `package =` sits in the ROOT `[workspace.dependencies]` and
  // the member writes only `workspace = true`, so nothing in the member's
  // own manifest carries the real name at all.
  //
  // It is not hypothetical in this tree. The root manifest already reads
  // `rnix-parser = { package = "rnix", version = "0.15.1" }`, so the
  // spelling is live here; it is harmless only because neither of those
  // two names is banned by any class. This scenario went red before the
  // resolution in `arch::graph::declared_dependencies` existed.
  let fixture = Fixture::new("runner-inherited-rename");
  fixture.workspace_dep(
    "runner = { package = \"nix-command\", path = \"crates/nix-command\" }",
  );
  fixture.krate("xi-core", "[dependencies]\nrunner.workspace = true\n");

  // WHEN the workspace manifests are read
  let (code, payload) = run_json(&fixture.root);

  // THEN the finding names `nix-command`, the package cargo links, rather
  // than `runner`, the key a reader of the member manifest sees.
  assert_eq!(broken(&payload, FACTS), 1, "{payload:#}");
  assert_eq!(code, 1, "{payload:#}");
  let (_, text) = run(&fixture.root, &[]);
  assert!(text.contains("crates/xi-core/Cargo.toml"), "{text}");
  assert!(text.contains("nix-command"), "{text}");
}

#[test]
fn a_local_package_field_cannot_override_an_inherited_rename() {
  // GIVEN the TWELFTH spelling, and the first one whose defect was in the
  // MODEL of cargo rather than in reading TOML. The member writes
  // `workspace = true` AND a `package =` of its own, and cargo resolves
  // the ROOT entry and discards the local value - the opposite of
  // what `arch::graph::member_package_of` used to do, and of what its own
  // doc stated as fact ("a local `package =` wins outright").
  //
  // MEASURED in a throwaway workspace of three path crates under
  // `cargo 1.95.0`: a root `alias = { package = "aaa", path = "aaa" }`
  // with a member `alias = { workspace = true, package = "bbb" }` puts
  // `aaa` in `cargo tree -p mem --depth 1`. Not silently: `cargo check`
  // prints `warning: <manifest>: unused manifest key:
  // dependencies.alias.package`, which bd:xi-1hxb said did not exist. It
  // is a warning and not an error, so it fails no build and no gate, and
  // `cargo tree` and `cargo metadata` do not print it at all.
  //
  // And MEASURED end to end against THIS gate, which is why the bead was
  // P1 rather than a guard defect. With
  // `probe-door = { package = "nix-command", path = "crates/nix-command" }`
  // planted in the real root's `[workspace.dependencies]` and
  // `probe-door = { workspace = true, package = "serde" }` appended to
  // `crates/nix-facts/Cargo.toml`, `cargo tree -p nix-facts --depth 1`
  // listed `nix-command v0.2.3` as a direct edge of a crate that is not in
  // `FACT_HOMES`, while the prebuilt `xtask arch --json` reported this
  // class at 13 found / 13 known / 0 new and the gate PASSED at exit 0.
  // Two controls make that a result: the same entry without the local
  // `package =` took the gate to exit 1 with one violation, and with
  // `package = "zzz-nothing-argues-for-this"` back to exit 0 - so the
  // reader did read the entry, and did trust the value cargo throws away.
  // Both probes restored the root manifest and verified it by sha256.
  let fixture = Fixture::new("runner-rename-override");
  fixture.workspace_dep(
    "runner = { package = \"nix-command\", path = \"crates/nix-command\" }",
  );
  fixture.krate(
    "xi-core",
    "[dependencies]\nrunner = { workspace = true, package = \"serde\" }\n",
  );

  // WHEN the workspace manifests are read
  let (code, payload) = run_json(&fixture.root);

  // THEN the finding names `nix-command`, which is what cargo links, and
  // not `serde`, which is the name the member manifest spells and cargo
  // ignores.
  assert_eq!(broken(&payload, FACTS), 1, "{payload:#}");
  assert_eq!(code, 1, "{payload:#}");
  let (_, text) = run(&fixture.root, &[]);
  assert!(text.contains("crates/xi-core/Cargo.toml"), "{text}");
  assert!(text.contains("nix-command"), "{text}");
}

#[test]
fn a_members_own_rename_still_decides_when_nothing_is_inherited() {
  // GIVEN a member-local rename with no `workspace = true` anywhere, which
  // is the CONTROL for the scenario above: a reader that fixed the
  // precedence by ignoring `package =` outright would pass that one and
  // fail here, and the two together are what pin the order rather than
  // either direction of it.
  //
  // It is also the one spelling of a rename this class had no scenario
  // for. The inherited one has had two since the resolution landed; the
  // member-local one was only ever covered by the two manifest guards,
  // which are copies of this reader rather than checks on it.
  let fixture = Fixture::new("runner-local-rename");
  fixture.krate(
    "xi-core",
    "[dependencies]\nrunner = { package = \"nix-command\" }\n",
  );

  // WHEN the workspace manifests are read
  let (code, payload) = run_json(&fixture.root);

  // THEN the finding names `nix-command` and the build fails.
  assert_eq!(broken(&payload, FACTS), 1, "{payload:#}");
  assert_eq!(code, 1, "{payload:#}");
  let (_, text) = run(&fixture.root, &[]);
  assert!(text.contains("nix-command"), "{text}");
}
#[test]
fn inheriting_an_identity_entry_resolves_to_the_key_and_not_the_local_name() {
  // GIVEN a root entry that is NOT a rename and a member that inherits it
  // while also writing a `package =` of its own. Cargo resolves the ROOT
  // entry, which here is the identity, so the edge is on `probe` and
  // `nix-command` is a name cargo never looks at - MEASURED: a root
  // `aaa = { path = "aaa" }` with a member
  // `aaa = { workspace = true, package = "bbb" }` resolves to `aaa`.
  //
  // THIS SCENARIO WAS DEMANDED BY A MUTATION, which is the only thing in
  // this file that was. Replacing `member_package_of`'s body with
  // `match inherited.get(key) { Some(renamed) if inherits => ..., _ =>
  // package_of(key, item) }` - the naive swap of the two branches, and the
  // obvious shape of the fix for bd:xi-1hxb - SURVIVED all 34 scenarios
  // here, because the swap is only wrong when `workspace = true` meets a
  // root entry with no rename to inherit and no scenario arranged that.
  // The two manifest guards killed it on their identity-root row. With
  // this scenario it reds, and the gate's own argument for being the
  // stronger reader stops depending on a guard to hold.
  let fixture = Fixture::new("runner-identity-inherit");
  fixture
    .workspace_dep("probe = { path = \"crates/probe\", version = \"0.1.0\" }");
  fixture.krate(
    "xi-core",
    "[dependencies]\nprobe = { workspace = true, package = \"nix-command\" }\n",
  );

  // WHEN the workspace manifests are read
  let (code, payload) = run_json(&fixture.root);

  // THEN nothing is found: the edge is on `probe`. A reader that fell back
  // to the local `package =` here would refuse a manifest cargo accepts,
  // which is the direction that gets a gate deleted rather than fixed.
  assert_eq!(found(&payload, FACTS), 0, "{payload:#}");
  assert_eq!(code, 0, "{payload:#}");
}

// ---------------------------------------------------------------------------
// A consumer cannot write to a stream
// ---------------------------------------------------------------------------

#[test]
fn a_print_macro_outside_the_root_fails_the_gate() {
  // GIVEN a consumer crate whose source prints
  let fixture = Fixture::new("print-in-consumer");
  fixture.krate("xi-core", "");
  fixture.source("xi-core", "lib.rs", "pub fn go() { println!(\"hi\"); }\n");

  // WHEN its source is searched for println!
  let (code, payload) = run_json(&fixture.root);

  // THEN the build fails, and the file is named.
  assert_eq!(broken(&payload, STREAMS), 1, "{payload:#}");
  assert_eq!(code, 1, "{payload:#}");
  let (_, text) = run(&fixture.root, &[]);
  assert!(text.contains("crates/xi-core/src/lib.rs"), "{text}");
}

#[test]
fn a_direct_stream_handle_outside_the_root_fails_the_gate() {
  // GIVEN a consumer that takes a handle rather than calling a macro. This
  // is the half the inventory gate explicitly does NOT count and names in
  // its own blind-spot list as task 15.5's to own.
  let fixture = Fixture::new("handle-in-consumer");
  fixture.krate("xi-core", "");
  fixture.source(
    "xi-core",
    "lib.rs",
    "pub fn go() { let _ = std::io::stdout(); }\n",
  );

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN it fires, so the hole the inventory gate documented is closed.
  assert_eq!(broken(&payload, STREAMS), 1, "{payload:#}");
  assert_eq!(code, 1, "{payload:#}");
}

#[test]
fn a_stream_reference_handed_to_a_writer_fails_the_gate() {
  // GIVEN `std::io::stderr` passed as a function rather than called, which
  // is how tracing is pointed at a stream. It acquires the stream exactly
  // as much as calling it would.
  let fixture = Fixture::new("handle-reference");
  fixture.krate("xi-core", "");
  fixture.source(
    "xi-core",
    "lib.rs",
    "pub fn go(f: fn() -> std::io::Stderr) { let _ = f; }\npub fn set() { \
     go(std::io::stderr); }\n",
  );

  // WHEN the gate runs
  // THEN it fires: the needle carries no `(` on purpose.
  let (code, payload) = run_json(&fixture.root);
  assert_eq!(broken(&payload, STREAMS), 1, "{payload:#}");
  assert_eq!(code, 1, "{payload:#}");
}

#[test]
fn the_composition_root_may_write() {
  // GIVEN the binary's entry point, which is where the capability cascade
  // has already resolved the tier, the colour decision and the stream, and
  // the sink it constructs
  let fixture = Fixture::new("root-may-write");
  fixture.krate("xi", "");
  fixture.source("xi", "lib.rs", "pub fn main() { println!(\"hi\"); }\n");
  fixture.krate("xi-core", "");
  fixture.source(
    "xi-core",
    "sink.rs",
    "pub fn emit() { let _ = std::io::stdout(); }\n",
  );

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN nothing is found. A gate that forbade the one place bytes are
  // allowed to leave the process would forbid the mechanism that makes the
  // rule satisfiable.
  assert_eq!(found(&payload, STREAMS), 0, "{payload:#}");
  assert_eq!(code, 0, "{payload:#}");
}

#[test]
fn a_sibling_of_the_composition_root_is_not_the_composition_root() {
  // GIVEN xi-core/src/sink.rs exempt, and a file beside it that is not
  let fixture = Fixture::new("root-prefix");
  fixture.krate("xi-core", "");
  fixture.source("xi-core", "sink.rs", "pub fn a() { println!(\"a\"); }\n");
  fixture.source("xi-core", "sinker.rs", "pub fn b() { println!(\"b\"); }\n");

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN only the second is found: the exemption is a path, not a prefix
  // of a name, so `sinker.rs` cannot claim it by spelling.
  assert_eq!(found(&payload, STREAMS), 1, "{payload:#}");
  assert_eq!(code, 1, "{payload:#}");
  let (_, text) = run(&fixture.root, &[]);
  assert!(text.contains("sinker.rs"), "{text}");
}

#[test]
fn a_print_macro_in_a_comment_or_a_string_is_not_a_write() {
  // GIVEN the three places a `println!` can appear without being one
  let fixture = Fixture::new("lexer");
  fixture.krate("xi-core", "");
  fixture.source(
    "xi-core",
    "lib.rs",
    "//! Do not use println! here.\n/* nested /* println! */ still a comment \
     */\npub const NAME: &str = \"println!\";\npub const RAW: &str = \
     r#\"io::stdout()\"#;\n#[cfg(test)]\nmod tests {\n  #[test]\n  fn t() { \
     println!(\"in a test\"); }\n}\n",
  );

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN none of them counts. This is the whole reason the class reuses
  // `crate::inventory::lex` instead of matching raw bytes: the claim "a
  // println! in a comment does not count" is true rather than asserted.
  assert_eq!(found(&payload, STREAMS), 0, "{payload:#}");
  assert_eq!(code, 0, "{payload:#}");
}

#[test]
fn a_command_builder_is_not_a_stream_write() {
  // GIVEN `Command::stdout`, which is spelled `.stdout(` and is process
  // plumbing rather than operator-facing output
  let fixture = Fixture::new("command-builder");
  fixture.krate("xi-core", "");
  fixture.source(
    "xi-core",
    "lib.rs",
    "pub fn go(c: &mut std::process::Command) {\n  \
     c.stdout(std::process::Stdio::piped());\n}\n",
  );

  // WHEN the gate runs
  // THEN nothing is found. A needle that matched this would report 19
  // files of plumbing and the gate would be ignored within a week.
  let (code, payload) = run_json(&fixture.root);
  assert_eq!(found(&payload, STREAMS), 0, "{payload:#}");
  assert_eq!(code, 0, "{payload:#}");
}

// ---------------------------------------------------------------------------
// The gate reports what it cannot see
// ---------------------------------------------------------------------------

#[test]
fn each_class_states_the_method_that_establishes_it() {
  // GIVEN the live workspace
  let root = workspace_root();

  // WHEN the gate runs
  let (_, payload) = run_json(&root);
  let (_, text) = run(&root, &[]);

  // THEN every class states whether it is checked by manifest or by source
  // scan, in both renderings, and reports the count it found.
  for (class, method) in [
    ("consumer-names-renderer", "manifest"),
    ("presentation-above-facade", "manifest"),
    (FACTS, "manifest"),
    ("stream-write-outside-root", "source-scan"),
  ] {
    let entry = class_of(&payload, class);
    assert_eq!(entry["method"], method, "{class}: {payload:#}");
    assert!(entry["findings"].is_u64(), "{class}: {payload:#}");
  }
  assert!(text.contains("checked by"), "{text}");
  assert!(text.contains("source scan"), "{text}");
  assert!(
    text.contains("not visible to this gate"),
    "the blind spots are printed, not left in a module doc: {text}"
  );
  for marker in [
    "the edge class, checked by manifest:",
    "the presentation class, checked by manifest:",
    // The fact class landed without one, which is the failure mode this
    // scenario is for: a class whose blind spots live only in its module
    // doc is a class whose limit a reader of the report discovers later.
    "the fact class, checked by manifest:",
    "the stream class, checked by source scan:",
  ] {
    assert!(text.contains(marker), "{marker} missing from:\n{text}");
  }
}

#[test]
fn every_exemption_is_printed_with_the_count_behind_it() {
  // GIVEN that this class exempts the UI definition, xtask and the
  // composition root
  let (_, payload) = run_json(&workspace_root());

  // WHEN the exemptions are read
  let sized = payload["reported_not_gated"]["stream_exemptions"]
    .as_array()
    .expect("stream_exemptions");

  // THEN each carries the number of writes behind it, because naming an
  // exemption without sizing it leaves a reader unable to tell a two-site
  // exemption from a ninety-site one - and xtask, this gate's own
  // reporter, is the larger of those two.
  assert!(!sized.is_empty(), "{payload:#}");
  for entry in sized {
    assert!(entry["writes"].is_u64(), "{entry}");
    assert!(
      entry["reason"].as_str().is_some_and(|r| !r.is_empty()),
      "{entry}"
    );
  }
  let xtask = sized
    .iter()
    .find(|entry| entry["what"] == "xtask")
    .expect("xtask is exempt and sized");
  assert!(
    xtask["writes"].as_u64().is_some_and(|n| n > 0),
    "the gate's own reporter writes, and says how much: {xtask}"
  );
}

#[test]
fn a_second_binarys_own_main_may_write_and_its_library_may_not() {
  // GIVEN a consumer crate that is a binary: one write in its entry
  // point, one in the library beside it.
  //
  // The entry point is exempt because a second binary is a second
  // process, and a process is assembled in its `main` - there is no
  // caller there to return a view model to, which is the only
  // alternative the scenario's THEN offers. The library half has one,
  // which is why the exemption has to stop at the file and not spread
  // to the crate.
  let fixture = Fixture::new("entry-point");
  fixture.krate("xi-sources-daemon", "");
  fixture.source(
    "xi-sources-daemon",
    "main.rs",
    "fn main() {\n  println!(\"up\");\n}\n",
  );
  fixture.source(
    "xi-sources-daemon",
    "lib.rs",
    "pub fn go() {\n  println!(\"a view model's job\");\n}\n",
  );

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN only the library half is a finding, and it fails the build
  // because nothing here is allowlisted.
  assert_eq!(found(&payload, STREAMS), 1, "{payload:#}");
  assert_eq!(broken(&payload, STREAMS), 1, "{payload:#}");
  assert_eq!(code, 1, "{payload:#}");
  let origins: Vec<String> = payload["findings"]
    .as_array()
    .expect("findings array")
    .iter()
    .filter(|found| found["class"] == STREAMS)
    .map(|found| found["origin"].as_str().unwrap_or_default().to_owned())
    .collect();
  assert_eq!(
    origins,
    vec!["crates/xi-sources-daemon/src/lib.rs".to_owned()],
    "the main is exempt and the library is not: {payload:#}"
  );

  // AND the exemption is SIZED, like every other one. An exemption
  // nobody can measure is indistinguishable from a hole.
  let entry_point = payload["reported_not_gated"]["stream_exemptions"]
    .as_array()
    .expect("stream_exemptions")
    .iter()
    .find(|entry| {
      entry["what"]
        .as_str()
        .is_some_and(|what| what.contains("main.rs"))
    })
    .expect("the entry-point exemption is disclosed")
    .clone();
  assert_eq!(entry_point["writes"], 1, "{entry_point}");
}

#[test]
fn a_finding_names_the_line_it_counted() {
  // GIVEN a file writing on two lines, one of them twice
  let fixture = Fixture::new("lines");
  fixture.krate("xi-core", "");
  fixture.source(
    "xi-core",
    "lib.rs",
    "pub fn go() {\n  println!(\"a\");\n  let _ = 1;\n  print!(\"b\"); \
     print!(\"c\");\n}\n",
  );

  // WHEN the gate runs
  let (_, payload) = run_json(&fixture.root);

  // THEN the detail carries the line numbers, not just the file. A
  // finding keyed by file alone leaves whoever acts on it re-deriving
  // the scan with a grep, and a grep reads raw bytes where this class
  // reads the lexer's code view - so the two can disagree about which
  // lines they are discussing without either one noticing.
  let detail = payload["findings"]
    .as_array()
    .expect("findings array")
    .iter()
    .find(|found| found["class"] == STREAMS)
    .expect("the one finding")["detail"]
    .as_str()
    .unwrap_or_default()
    .to_owned();
  assert!(detail.contains("lines 2, 4 (2)"), "{detail}");
}

// ---------------------------------------------------------------------------
// The allowlist, and the ratchet over it
// ---------------------------------------------------------------------------

#[test]
fn an_allowlisted_finding_passes_and_names_its_bead() {
  // GIVEN a known violation, written down with the bead that removes it
  let fixture = Fixture::new("allowed");
  fixture.krate("xi-repl", "[dependencies]\nyansi = \"1\"\n");
  fixture.allowlist(
    r#"{ "class": "presentation-above-facade", "key": "xi-repl -> yansi",
         "count": 1, "bead": "xi-bi97", "why": "the theme port" }"#,
  );

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN it passes, the finding is still counted, and the bead is on it.
  assert_eq!(found(&payload, PRESENTATION), 1, "{payload:#}");
  assert_eq!(broken(&payload, PRESENTATION), 0, "{payload:#}");
  assert_eq!(code, 0, "{payload:#}");
  assert_eq!(payload["findings"][0]["bead"], "xi-bi97", "{payload:#}");
  let (_, text) = run(&fixture.root, &[]);
  assert!(text.contains("xi-bi97"), "{text}");
}

#[test]
fn a_new_violation_beside_an_allowlisted_one_fails_the_gate() {
  // GIVEN one known violation and one nobody wrote down
  let fixture = Fixture::new("new-violation");
  fixture.krate("xi-repl", "[dependencies]\nyansi = \"1\"\n");
  fixture.krate("xi-core", "[dependencies]\nratatui = \"0.29\"\n");
  fixture.allowlist(
    r#"{ "class": "presentation-above-facade", "key": "xi-repl -> yansi",
         "count": 1, "bead": "xi-bi97", "why": "the theme port" }"#,
  );

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN only the new one fails. This is the day the gate exists for.
  assert_eq!(found(&payload, PRESENTATION), 2, "{payload:#}");
  assert_eq!(broken(&payload, PRESENTATION), 1, "{payload:#}");
  assert_eq!(code, 1, "{payload:#}");
  let (_, text) = run(&fixture.root, &[]);
  assert!(text.contains("NEW - not in the allowlist"), "{text}");
  assert!(text.contains("ratatui"), "{text}");
}

#[test]
fn a_rise_above_an_entries_count_fails_the_gate() {
  // GIVEN a file allowed two writes, holding three
  let fixture = Fixture::new("rise");
  fixture.krate("xi-core", "");
  fixture.source(
    "xi-core",
    "lib.rs",
    "pub fn go() {\n  println!(\"a\");\n  println!(\"b\");\n  \
     println!(\"c\");\n}\n",
  );
  fixture.allowlist(
    r#"{ "class": "stream-write-outside-root",
         "key": "crates/xi-core/src/lib.rs", "count": 2,
         "bead": "xi-rs49", "why": "the sink port" }"#,
  );

  // WHEN the gate runs
  // THEN it fails: an entry is a ceiling, not a licence for the file.
  let (code, payload) = run_json(&fixture.root);
  assert_eq!(broken(&payload, STREAMS), 1, "{payload:#}");
  assert_eq!(code, 1, "{payload:#}");
}

#[test]
fn blessing_a_rise_is_refused() {
  // GIVEN the same tree, and an operator reaching for --bless
  let fixture = Fixture::new("bless-refused");
  fixture.krate("xi-core", "[dependencies]\nratatui = \"0.29\"\n");

  // WHEN the bless is attempted
  let (code, text) = run(&fixture.root, &["--bless"]);

  // THEN it is refused, and the refusal names what is not covered and says
  // what to do instead. There is no single command that absorbs a new
  // violation: adding an entry is a hand edit, with a bead, so it is
  // visible in review.
  assert_eq!(code, 1, "{text}");
  assert!(text.contains("refusing to bless"), "{text}");
  assert!(text.contains("only ever REMOVES"), "{text}");
  assert!(text.contains("xi-core -> ratatui"), "{text}");
}

#[test]
fn blessing_prunes_what_the_tree_no_longer_needs() {
  // GIVEN an allowlist carrying an entry for a violation that is gone, and
  // one whose count has fallen
  let fixture = Fixture::new("bless-prunes");
  fixture.krate("xi-core", "");
  fixture.source("xi-core", "lib.rs", "pub fn go() { println!(\"a\"); }\n");
  fixture.allowlist(
    r#"{ "class": "presentation-above-facade", "key": "xi-core -> yansi",
         "count": 1, "bead": "xi-u2d4", "why": "already removed" },
       { "class": "stream-write-outside-root",
         "key": "crates/xi-core/src/lib.rs", "count": 4,
         "bead": "xi-rs49", "why": "three of the four are gone" }"#,
  );

  // WHEN the ratchet is turned
  // THEN it was FAILING until it was. This asserted a pass, and that is
  // the hole: `nix/checks.nix` runs the gate without `--bless`, so a stale
  // entry and a count above what the tree holds both survived every CI run
  // while the report advised. The second is the dangerous one - an entry at
  // a real key with a count of 99 pre-authorises 98 violations nobody has
  // reviewed.
  let (before_code, before) = run(&fixture.root, &[]);
  assert_eq!(before_code, 1, "{before}");
  assert!(before.contains("FAILING, ratchet not turned"), "{before}");
  let (code, text) = run(&fixture.root, &["--bless"]);

  // THEN the stale entry is dropped and the fallen count is lowered - and
  // the bead and the reason of the entry that survives are preserved,
  // because they are the hand-written part of the file.
  assert_eq!(code, 0, "{text}");
  assert!(text.contains("1 entry(ies) dropped"), "{text}");
  let after = fixture.allowlist_text();
  assert!(!after.contains("xi-core -> yansi"), "{after}");
  assert!(after.contains("\"count\": 1"), "{after}");
  assert!(after.contains("xi-rs49"), "{after}");
  assert!(after.contains("three of the four are gone"), "{after}");

  // AND the gate is green again, so the failure above is a demand for the
  // ratchet and not a wall.
  let (after_code, after_text) = run(&fixture.root, &[]);
  assert_eq!(after_code, 0, "{after_text}");
}

#[test]
fn an_entry_that_gives_no_reason_fails_the_gate() {
  // GIVEN an entry that names its bead and says nothing a reviewer can read
  let fixture = Fixture::new("unexplained");
  fixture.krate("xi-repl", "[dependencies]\nyansi = \"1\"\n");
  fixture.allowlist(
    r#"{ "class": "presentation-above-facade", "key": "xi-repl -> yansi",
         "count": 1, "bead": "xi-bi97", "why": "   " }"#,
  );

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN it fails, like a missing bead. `why` was declared required and
  // then read by no code path, so an empty one passed silently for as long
  // as the field existed.
  assert_eq!(code, 1, "{payload:#}");
  assert_eq!(
    payload["allowlist"]["unexplained"],
    serde_json::json!(["xi-repl -> yansi"]),
    "{payload:#}"
  );
}

#[test]
fn an_entry_that_names_no_bead_fails_the_gate() {
  // GIVEN an allowlist entry with nobody on the hook for removing it
  let fixture = Fixture::new("beadless");
  fixture.krate("xi-repl", "[dependencies]\nyansi = \"1\"\n");
  fixture.allowlist(
    r#"{ "class": "presentation-above-facade", "key": "xi-repl -> yansi",
         "count": 1, "bead": "", "why": "someone will get to it" }"#,
  );

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN it fails anyway, so an allowlisted violation can never decay into
  // a forgotten one.
  assert_eq!(code, 1, "{payload:#}");
  assert_eq!(
    payload["allowlist"]["beadless"],
    serde_json::json!(["xi-repl -> yansi"]),
    "{payload:#}"
  );
}

#[test]
fn a_missing_allowlist_makes_the_gate_stricter_never_looser() {
  // GIVEN a workspace with a violation and no allowlist file at all. The
  // inventory gate errors on a missing baseline; this one deliberately
  // does not, because an empty allowlist can only ever fail more.
  let fixture = Fixture::new("no-allowlist");
  fixture.krate("xi-core", "[dependencies]\nratatui = \"0.29\"\n");

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN it fails, rather than refusing to run. A missing file can never
  // be the reason something passed.
  assert_eq!(code, 1, "{payload:#}");
  assert_eq!(payload["allowlist"]["entries"], 0, "{payload:#}");
  assert_eq!(broken(&payload, PRESENTATION), 1, "{payload:#}");
}

// ---------------------------------------------------------------------------
// Every nix build submission says something about drawing
// ---------------------------------------------------------------------------

#[test]
fn a_build_submission_in_a_file_naming_no_monitor_fails_the_gate() {
  // GIVEN a crate that constructs a nix build and never names the type
  // that could draw it. Bead xi-amyk: a developer who adds a build
  // submission must make a visible choice about whether it draws, and
  // "forgot to pass a monitor" has to fail something.
  let fixture = Fixture::new("mute-submission");
  fixture.krate("xi-vm", "");
  fixture.source(
    "xi-vm",
    "manifest.rs",
    "pub fn go() {\n  let c = NixCommand::new(CommandKind::Build);\n  \
     c.output();\n}\n",
  );

  // WHEN the sources are scanned
  let (code, payload) = run_json(&fixture.root);

  // THEN the gate fails and names the file, with the line it counted.
  assert_eq!(code, 1, "{payload:#}");
  assert_eq!(broken(&payload, SUBMISSION), 1, "{payload:#}");
  let finding = payload["violations"]
    .as_array()
    .expect("violations")
    .iter()
    .find(|f| f["class"] == SUBMISSION)
    .expect("the submission finding");
  assert_eq!(finding["key"], "crates/xi-vm/src/manifest.rs", "{finding}");
  assert!(
    finding["detail"]
      .as_str()
      .is_some_and(|d| d.contains("line 2")),
    "the finding names the line it counted: {finding}"
  );
}

#[test]
fn a_file_that_names_a_monitor_is_not_a_finding() {
  // GIVEN the legitimate case: the same submission in a file that takes
  // the capability in a signature. It may still pass `None` - the class
  // does not read the argument, and this is the half that makes muteness
  // explicit rather than forbidden.
  let fixture = Fixture::new("named-monitor");
  fixture.krate("xi-flake", "");
  fixture.source(
    "xi-flake",
    "lib.rs",
    "pub fn go(m: Option<&mut dyn xi_core::nixlog::Monitor>) {\n  \
     let c = NixCommand::new(CommandKind::Build);\n  run_live(c, m);\n}\n",
  );

  // WHEN the sources are scanned
  let (code, payload) = run_json(&fixture.root);

  // THEN nothing is reported, and the site is disclosed as one the class
  // decided about rather than one it never saw. A scan that looked at
  // nothing also reports clean.
  assert_eq!(code, 0, "{payload:#}");
  assert_eq!(found(&payload, SUBMISSION), 0, "{payload:#}");
  assert_eq!(
    payload["reported_not_gated"]["build_submission_sites"], 1,
    "{payload:#}"
  );
  assert_eq!(
    payload["reported_not_gated"]["build_submissions_naming_a_monitor"],
    serde_json::json!(["crates/xi-flake/src/lib.rs"]),
    "{payload:#}"
  );
}

#[test]
fn a_monitor_named_only_in_a_comment_does_not_clear_a_file() {
  // GIVEN the shape that made the code view load-bearing rather than
  // merely tidy: crates/xi-flake/src/ci.rs's only occurrence of the word
  // `Monitor` is a comment saying `xi ci` has none to pass, while the
  // build beside it is mute. A scan over raw bytes would call that clean.
  let fixture = Fixture::new("monitor-in-a-comment");
  fixture.krate("xi-flake", "");
  fixture.source(
    "xi-flake",
    "ci.rs",
    "// `xi ci` has no `Monitor` to pass yet.\npub fn go() {\n  \
     let c = NixCommand::new(CommandKind::Build);\n  c.output();\n}\n",
  );

  // WHEN the sources are scanned
  let (code, payload) = run_json(&fixture.root);

  // THEN it is still a finding.
  assert_eq!(code, 1, "{payload:#}");
  assert_eq!(broken(&payload, SUBMISSION), 1, "{payload:#}");
}

// ---------------------------------------------------------------------------
// The live workspace
// ---------------------------------------------------------------------------

#[test]
fn the_live_tree_has_no_unallowed_violation() {
  // GIVEN this workspace
  let root = workspace_root();

  // WHEN the architecture gate runs
  let (code, payload) = run_json(&root);

  // THEN it passes: every finding is written down with the bead that
  // removes it, and anything that is not is a failed build.
  assert_eq!(
    payload["violations"].as_array().map(Vec::len),
    Some(0),
    "{payload:#}"
  );
  assert_eq!(payload["pass"], Value::Bool(true), "{payload:#}");
  assert_eq!(code, 0, "{payload:#}");
}

#[test]
fn every_live_finding_names_a_bead() {
  // GIVEN the findings this tree still carries
  let (_, payload) = run_json(&workspace_root());
  let findings = payload["findings"].as_array().expect("findings");

  // WHEN each is read
  // THEN every one names the bead that removes it, so the allowlist is a
  // worklist rather than a drawer.
  assert!(!findings.is_empty(), "{payload:#}");
  for finding in findings {
    assert!(
      finding["bead"]
        .as_str()
        .is_some_and(|b| b.starts_with("xi-")),
      "a live finding with no bead: {finding}"
    );
  }
  assert_eq!(
    payload["allowlist"]["beadless"],
    serde_json::json!([]),
    "{payload:#}"
  );
}

#[test]
fn the_live_tree_still_carries_the_nu_ansi_term_finding() {
  // GIVEN bead xi-21dt: nu-ansi-term is declared at
  // crates/xi-repl/Cargo.toml, forced by reedline's Highlighter trait, and
  // was in no banned list anywhere. xi-56va is what made the gate SEE it,
  // and it closed with the placement unmade and this entry pointing at it,
  // which is bd:xi-f1rn
  let (_, payload) = run_json(&workspace_root());

  // WHEN the presentation class runs over this tree
  let found = payload["findings"]
    .as_array()
    .expect("findings")
    .iter()
    .find(|f| f["key"] == "xi-repl -> nu-ansi-term");

  // THEN the gate sees it. It is allowlisted, not silenced: the day the
  // dependency goes, the entry becomes stale and --bless removes it.
  let found = found.expect("the nu-ansi-term finding is visible");
  assert_eq!(found["bead"], "xi-21dt", "{found}");
  assert_eq!(found["origin"], "crates/xi-repl/Cargo.toml", "{found}");
}

#[test]
fn the_two_gates_agree_about_which_crates_write() {
  // GIVEN that the inventory gate counts the four print macros over
  // crates/*/src with `crate::inventory::lex`, and that this class counts
  // the same macros PLUS the direct handles over the same roots with the
  // same lexer
  let root = workspace_root();
  let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
    .args(["inventory", "--json"])
    .current_dir(&root)
    .output()
    .expect("spawn xtask");
  let inventory: Value =
    serde_json::from_slice(&out.stdout).expect("inventory JSON");
  let macro_crates: Vec<String> = inventory["crates"]["stream-writes"]
    .as_array()
    .expect("the inventory names the crates that print")
    .iter()
    .filter_map(|name| name.as_str().map(ToOwned::to_owned))
    .collect();

  // WHEN both are read
  let (_, payload) = run_json(&root);
  let writing: Vec<String> = payload["findings"]
    .as_array()
    .expect("findings")
    .iter()
    .filter(|found| found["class"] == STREAMS)
    .filter_map(|found| found["origin"].as_str())
    .filter_map(|origin| origin.split('/').nth(1).map(ToOwned::to_owned))
    .collect();

  // THEN no crate outside the exempt set reaches a stream through a
  // print macro.
  //
  // This assertion read `!macro_crates.is_empty()` until bead xi-esk8.
  // When it was written there were 384 print macros across 47 files, and
  // the thing worth checking was that both gates saw the same ones. Task
  // 0.1 and section 14 took that count to zero, which made the old
  // spelling unsatisfiable by construction: no tree can ever pass it
  // again, and a gate that cannot pass is a gate that gets deleted
  // rather than read.
  //
  // What this does NOT say is that one `Sink` is the only writer. The
  // handle half of this very class still finds writes outside the
  // composition root, in several crates, each allowlisted against the
  // bead that removes it - `the_live_tree_has_no_unallowed_violation` is
  // where that is measured. Pinning "nothing writes" here would put a
  // claim in the build that the same binary's own report contradicts,
  // and the allowlist would be the thing holding the contradiction
  // open. The narrower fact is the one the demolition actually
  // delivered, it is exactly what `macro_crates` measures, and it
  // regresses one `println!` at a time, which is what a gate is for.
  assert!(
    macro_crates.is_empty(),
    "a print macro is back outside the exempt set; the demolition took this \
     to zero and nothing else catches the first one returning: {inventory:#}"
  );
  for krate in &macro_crates {
    assert!(
      writing.contains(krate),
      "the inventory counts print macros in {krate}; this gate does not        see them: {payload:#}"
    );
  }

  // AND the two gates agree about the writes they can both still see.
  //
  // The loop above is the agreement this test is named for, and with
  // `macro_crates` empty it runs zero times, so inverting the assertion
  // alone would leave the name unsupported. The exemption accounting is
  // the half that still carries a live number: `inventory` builds it in
  // `rules::scan` and `arch` builds it in `streams::check`, from
  // separate walks and separate exemption lists, and the two have the
  // same excuse to disagree as the macro lists did, which is none.
  let inventory_streams: BTreeMap<String, u64> = inventory["exempt_size"]
    .as_array()
    .expect("the inventory sizes every exemption")
    .iter()
    .filter_map(|entry| {
      Some((
        entry["name"].as_str()?.to_owned(),
        entry["streams"].as_u64()?,
      ))
    })
    .collect();
  let arch_streams: BTreeMap<String, u64> =
    payload["reported_not_gated"]["stream_exemptions"]
      .as_array()
      .expect("this gate sizes every exemption")
      .iter()
      .filter_map(|entry| {
        Some((
          entry["what"].as_str()?.to_owned(),
          entry["writes"].as_u64()?,
        ))
      })
      .collect();

  let mut compared = 0_usize;
  let mut non_zero = 0_usize;
  for (name, counted) in &inventory_streams {
    // `what` is a crate name for every exemption but the composition
    // root, which is a pair of paths and has no inventory counterpart.
    let Some(found) = arch_streams.get(name) else {
      continue;
    };
    compared = compared.saturating_add(1);
    if *counted > 0 {
      non_zero = non_zero.saturating_add(1);
    }
    assert_eq!(
      counted, found,
      "the two gates disagree about how much {name} writes: the inventory \
       counts {counted}, this gate counts {found}. They read the same roots \
       with the same lexer, so one of them has a bug: {payload:#}"
    );
  }
  assert!(
    compared > 0,
    "the two gates name no exemption in common, so nothing was compared: \
     {inventory:#}"
  );
  // The control. Every count above being zero would make the agreement
  // an equality between two empty measurements, which is what the macro
  // half has already become. `xtask` is build tooling and prints by
  // design, so this stays live.
  assert!(
    non_zero > 0,
    "every exemption counted zero writes, so the two gates agreed about \
     nothing measurable: {inventory:#}"
  );

  // This assertion used to be its own inverse: "this gate sees strictly
  // more, because it also counts the direct handles", with a comment
  // saying that if every handle outside the composition root was ever
  // gone, that would be "worth noticing, not asserting past". That
  // moment arrived when bead xi-rs49's last port moved failure.rs's
  // panic-hook write onto the Sink: the handle half of this class is
  // now EMPTY outside the composition roots, and the stronger truth is
  // pinned in that direction - a crate that writes a stream handle
  // without printing is a regression, not a measurement.
  assert!(
    writing.iter().all(|krate| macro_crates.contains(krate)),
    "a crate writes a stream handle without printing, which bead xi-rs49 \
     reduced to zero; the regression: {payload:#}"
  );
}

#[test]
fn the_live_tree_still_carries_the_eight_mute_build_submissions() {
  // GIVEN bead xi-amyk, which landed this class with every mute site in
  // the tree written down: five owned by xi-n8ci, two by xi-pnjf, and one
  // - crates/xi-remote/src/remote.rs - that this class's own measurement
  // is what found, so it got bead xi-yghl rather than borrowing an id
  // that would have named work nobody had scoped.
  let (code, payload) = run_json(&workspace_root());

  // WHEN the class runs over this tree
  // THEN all eight are visible, all eight are allowlisted, and none is a
  // violation. The entries had to be written by hand before the class was
  // registered, because `--bless` can never add one.
  assert_eq!(code, 0, "{payload:#}");
  assert_eq!(found(&payload, SUBMISSION), 8, "{payload:#}");
  assert_eq!(broken(&payload, SUBMISSION), 0, "{payload:#}");

  let remote = payload["findings"]
    .as_array()
    .expect("findings")
    .iter()
    .find(|f| f["key"] == "crates/xi-remote/src/remote.rs")
    .expect("the remote build finding");
  assert_eq!(remote["class"], SUBMISSION, "{remote}");
  assert_eq!(remote["bead"], "xi-yghl", "{remote}");

  // And the one PERMANENT exemption is disclosed WITH its count, because
  // naming an exemption without sizing it leaves a reader unable to tell
  // a three-submission exemption from an eighty-submission one.
  let exempt = &payload["reported_not_gated"]["build_submission_exemptions"];
  assert_eq!(
    exempt[0]["what"], "crates/xi-core/src/override_input/tests.rs",
    "{exempt}"
  );
  assert_eq!(exempt[0]["submissions"], 3, "{exempt}");
}

#[test]
fn the_live_tree_has_no_mute_delegate_left_to_hide_a_submission_behind() {
  // GIVEN the compiler half of bead xi-amyk. `xi_core::nixlog::run` and
  // `run_filtered` were public append-only doors with no caller left, and
  // `xi_flake::execute_build`'s entire body was `execute_build_live(cmd,
  // dry, sink, None)` with four callers that had never typed that `None`.
  // The scan cannot see a mute call inside a file that already names a
  // monitor, which is exactly where two of those four sat, so deleting
  // them is the half that reaches in there.
  let root = workspace_root();
  let mut found = Vec::new();
  for (file, needle) in [
    ("crates/xi-core/src/nixlog.rs", "pub fn run("),
    ("crates/xi-core/src/nixlog.rs", "pub fn run_filtered("),
    ("crates/xi-flake/src/lib.rs", "fn execute_build("),
  ] {
    let text = fs::read_to_string(root.join(file)).expect("a source file");
    if text.contains(needle) {
      found.push(format!("{file} still declares `{needle}`"));
    }
  }

  // WHEN the three declarations are looked for
  // THEN none is there. A new mute submission now has to write the word
  // `None` where a reviewer reads it, in every file - including the ones
  // this gate's file key calls clean.
  assert!(found.is_empty(), "{found:#?}");
}
