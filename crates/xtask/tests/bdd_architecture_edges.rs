//! BDD: the dependency graph is inverted at the facade.
//!
//! Task 15.2 of `openspec/changes/xi-output-design-system/tasks.md`, and the
//! scenario of the same name under the requirement "The facade is the only UI
//! crate a consumer may name" in
//! `specs/xi-output-architecture/spec.md`.
//!
//! Two kinds of scenario live here, the same split the inventory gate's suite
//! uses.
//!
//! The **synthetic** ones write a workspace into a temp directory whose
//! answer is known by construction, and drive the real binary against it.
//! They are the ones that matter today: `xi-design-component`,
//! `xi-design-semantic` and `xi-live` are sections 4, 5 and 6 of the plan and
//! are not in the tree, so a rule tested only against the live workspace would
//! be a rule tested against an empty set. Each renderer scenario below builds
//! the workspace that *will* exist and asserts the rule already decides it
//! correctly, which is the whole reason the rule is written before its subject.
//!
//! The **live** ones run the binary against this workspace, so the claim
//! "no edge runs from a consumer to a renderer" is about this repository and
//! not about a fixture. One of them reads the manifests directly rather than
//! trusting the binary, because a gate that is only checked by itself is a
//! gate that can agree with its own bug.

#![expect(clippy::expect_used, reason = "Fine in tests")]

use std::{
  fs,
  path::{Path, PathBuf},
  process::Command,
};

use serde_json::Value;

/// The renderer crates, named rather than detected, exactly as
/// `crates/xtask/src/inventory/rules.rs` names the UI definition. None of
/// them exists yet; that is the point.
///
/// These are the three crates where presentation is allowed to live, which
/// is the membership test `rules.rs` states and the only one that survives
/// contact with all of them: `xi-design-component` implements the trait and
/// draws, `xi-design-semantic` is the ink and width vocabulary itself, and
/// `xi-live` emits escape sequences and drives a `&dyn Renderer`.
///
/// `xi-nixlog` was a fourth entry until bead xi-w0ie and is deliberately not
/// one now: a typed model of nix's internal-json stream, no terminal, no
/// ink, `Renderer` named nowhere in its source. It classifies as a consumer,
/// and the crates that spawn `nix` may name it.
///
/// Do not restate that test as "implements the `Renderer` trait", however
/// much it sounds like the rule. The production implementors are `Plain` in
/// the facade and `Json` and `Line` in `xi-design-component`;
/// `xi-design-semantic` implements none and `xi-live`'s only `impl Renderer`
/// are the test doubles in its own `tests/`. That test would evict two of the
/// three names above.
///
/// The copy of this list that decides the gate lives in `rules.rs`; this one
/// is the test's independent statement of the same set, which is why both
/// have to be edited for the reclassification to take, and why the scenarios
/// below assert the outcome rather than the list.
const RENDERERS: &[&str] =
  &["xi-design-component", "xi-design-semantic", "xi-live"];

/// The composition root: the one crate that may name a renderer.
///
/// Spelled here as well as in `graph.rs` for the reason `RENDERERS` is:
/// this file is the test's independent statement of the rule, so a typo in
/// one place shows up as a failure rather than as agreement.
const ROOT: &str = "xi";

/// The crate that left [`RENDERERS`], and the edge that move was for.
const MODEL: &str = "xi-nixlog";

/// The facade: the one UI crate a consumer may name.
const FACADE: &str = "xi-view";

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

/// Run against `cwd` and parse the `xi.arch/v1` payload.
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

/// How many violations of `class` the payload reports.
fn broken(payload: &Value, class: &str) -> u64 {
  payload["classes"]
    .as_array()
    .expect("classes array")
    .iter()
    .find(|entry| entry["key"] == class)
    .unwrap_or_else(|| panic!("class {class} is reported"))["violations"]
    .as_u64()
    .expect("a count")
}

/// A synthetic workspace, built one manifest at a time.
///
/// Only manifests are written: the edge rule is a manifest fact, and a
/// fixture that also needed sources would be asserting something else.
struct Fixture {
  root: PathBuf,
}

impl Fixture {
  /// A workspace whose root declares `xi-view` as a workspace dependency,
  /// so the "facade is nameable" class passes unless a scenario removes it.
  fn new(name: &str) -> Self {
    let root = std::env::temp_dir()
      .join(format!("xi-arch-fixture-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("crates")).expect("fixture dirs");
    write(&root.join("Cargo.toml"), &[
      "[workspace]",
      "members = [ \"crates/*\" ]",
      "resolver = \"3\"",
      "",
      "[workspace.dependencies]",
      "xi-view = { path = \"crates/xi-view\", version = \"0.1.0\" }",
    ]);
    let fixture = Self { root };
    fixture.crate_named(FACADE, &[]);
    fixture
  }

  /// The same, with no `[workspace.dependencies]` at all.
  fn without_workspace_table(name: &str) -> Self {
    let fixture = Self::new(name);
    write(&fixture.root.join("Cargo.toml"), &[
      "[workspace]",
      "members = [ \"crates/*\" ]",
      "resolver = \"3\"",
    ]);
    fixture
  }

  /// Add `crates/<name>/Cargo.toml` with `body` appended after the package
  /// table.
  fn crate_named(&self, name: &str, body: &[&str]) -> &Self {
    self.crate_in_dir(name, name, body)
  }

  /// The same, with the directory spelled differently from the package.
  ///
  /// Cargo does not require the two to match, and nothing in this
  /// workspace enforces it, so the gate must not take the directory name
  /// for the crate's identity.
  fn crate_in_dir(&self, dir: &str, name: &str, body: &[&str]) -> &Self {
    let dir = self.root.join("crates").join(dir);
    fs::create_dir_all(&dir).expect("fixture crate dir");
    let header = [
      "[package]".to_owned(),
      format!("name = \"{name}\""),
      "version = \"0.1.0\"".to_owned(),
      String::new(),
    ];
    let lines: Vec<String> = header
      .into_iter()
      .chain(body.iter().map(|line| (*line).to_owned()))
      .collect();
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    write(&dir.join("Cargo.toml"), &refs);
    self
  }
}

impl Drop for Fixture {
  fn drop(&mut self) {
    let _ = fs::remove_dir_all(&self.root);
  }
}

/// Write `lines` to `path`, newline separated.
fn write(path: &Path, lines: &[&str]) {
  fs::write(path, format!("{}\n", lines.join("\n"))).expect("fixture write");
}

// ---------------------------------------------------------------------------
// The live workspace
// ---------------------------------------------------------------------------

#[test]
fn the_dependency_graph_is_inverted_at_the_facade() {
  // GIVEN the workspace dependency graph
  let root = workspace_root();

  // WHEN the edges into the UI are listed
  let (code, payload) = run_json(&root);

  // THEN no edge runs from a consumer to a renderer, nor from a renderer to
  // a consumer, so neither can reach the other's internals.
  //
  // Asserted class by class rather than over the whole report. Since task
  // 15.5 the same report carries two further classes - presentation above
  // the facade, and stream writes outside the composition root - and both
  // are red in this tree behind an allowlist. A blanket assertion on
  // `violations` would still pass today and would, the day one of those
  // regressed, fail under a test named after the edge rule.
  for class in [
    "consumer-names-renderer",
    "renderer-names-consumer",
    "renderer-skips-facade",
    "facade-names-renderer",
    "facade-not-nameable",
  ] {
    assert_eq!(broken(&payload, class), 0, "{class}: {payload:#}");
  }
  assert_eq!(payload["pass"], Value::Bool(true), "{payload:#}");
  assert_eq!(code, 0, "{payload:#}");
}

#[test]
fn no_consumer_manifest_names_a_renderer() {
  // GIVEN every crate manifest in this workspace, read directly rather than
  // through the gate: a gate checked only by itself can agree with its own
  // bug.
  let crates = workspace_root().join("crates");
  let entries = fs::read_dir(&crates).expect("crates/ is readable");

  for entry in entries.flatten() {
    let name = entry.file_name().to_string_lossy().into_owned();
    let manifest = entry.path().join("Cargo.toml");
    if !manifest.is_file() {
      continue;
    }
    // The UI definition is allowed to name itself.
    if name == FACADE || RENDERERS.contains(&name.as_str()) {
      continue;
    }
    // The composition root is allowed to name a renderer: the requirement
    // "Composition happens once, at the binary's root" says the concrete
    // renderer MUST be chosen in exactly one place, and it cannot be
    // chosen without naming the crate that defines it. Bead xi-ksbh.
    // `the_root_may_name_a_renderer_and_a_consumer_still_may_not` is the
    // scenario that keeps this exemption honest, with the control that
    // fails.
    if name == ROOT {
      continue;
    }
    let text = fs::read_to_string(&manifest).expect("a manifest is readable");

    // WHEN its source is searched for a renderer
    // THEN there are none.
    for renderer in RENDERERS {
      assert!(
        !text.contains(renderer),
        "crates/{name}/Cargo.toml names the renderer `{renderer}`"
      );
    }
  }
}

#[test]
fn the_root_may_name_a_renderer_and_a_consumer_still_may_not() {
  // GIVEN the workspace the requirement "Composition happens once, at the
  // binary's root" describes: the root picks a concrete renderer, and an
  // ordinary consumer does not.
  let names_renderer = [
    "[dependencies]",
    "xi-view = \"0.1.0\"",
    "xi-design-component = \"0.1.0\"",
  ];

  let fixture = Fixture::new("root-names-renderer");
  fixture.crate_named("xi-design-component", &[
    "[dependencies]",
    "xi-view = \"0.1.0\"",
  ]);
  fixture.crate_named(ROOT, &names_renderer);

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN the edge is permitted.
  assert_eq!(
    broken(&payload, "consumer-names-renderer"),
    0,
    "{payload:#}"
  );
  assert_eq!(code, 0, "{payload:#}");

  // AND THE CONTROL, which is the whole value of this scenario. A test
  // that only proves the root MAY name a renderer passes just as happily
  // against a gate that stopped checking the class at all, or against
  // `ROOT` misspelled so that nothing matched it. The same fixture, the
  // same renderer, the same table, one crate that is not the root: it
  // must FAIL.
  let control = Fixture::new("root-control-consumer");
  control.crate_named("xi-design-component", &[
    "[dependencies]",
    "xi-view = \"0.1.0\"",
  ]);
  control.crate_named("xi-core", &names_renderer);

  let (control_code, control_payload) = run_json(&control.root);
  assert_eq!(
    broken(&control_payload, "consumer-names-renderer"),
    1,
    "a crate that is not the root must still be refused the edge: \
     {control_payload:#}"
  );
  assert_eq!(control_code, 1, "{control_payload:#}");
}

#[test]
fn rootness_is_one_name_and_cannot_be_claimed_by_resemblance() {
  // GIVEN three crates that are not the root but look like it from
  // different angles: a prefix match, a suffix match, and the root's
  // own name used as a DIRECTORY around a differently named package.
  //
  // This is the trap a list or a path prefix would walk into. Rootness
  // switches off the class that the whole inversion rests on, so the
  // membership test has to be one name compared with `==`.
  let fixture = Fixture::new("root-resemblance");
  fixture.crate_named("xi-design-component", &[
    "[dependencies]",
    "xi-view = \"0.1.0\"",
  ]);
  fixture.crate_named("xi-core", &[
    "[dependencies]",
    "xi-design-component = \"0.1.0\"",
  ]);
  fixture.crate_named("my-xi", &[
    "[dependencies]",
    "xi-design-component = \"0.1.0\"",
  ]);
  // Directory `xi`, package `impostor`: cargo links by package name, so
  // the gate must too. A rule keyed on the directory would hand rootness
  // out with `mv`.
  fixture.crate_in_dir(ROOT, "impostor", &[
    "[dependencies]",
    "xi-design-component = \"0.1.0\"",
  ]);

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN all three are refused, and none of them inherited the root's
  // permission.
  assert_eq!(
    broken(&payload, "consumer-names-renderer"),
    3,
    "{payload:#}"
  );
  assert_eq!(code, 1, "{payload:#}");
  let (_, text) = run(&fixture.root, &[]);
  assert!(text.contains("crates/xi-core/Cargo.toml"), "{text}");
  assert!(text.contains("crates/my-xi/Cargo.toml"), "{text}");
  assert!(text.contains("crates/xi/Cargo.toml"), "{text}");
}

#[test]
fn a_renderer_naming_the_composition_root_fails_the_gate() {
  // GIVEN a renderer that reaches back into the binary.
  //
  // This is the half of the root permission that is easy to lose. The
  // class that forbids the reverse edge was written as "renderers x
  // consumers", so the moment the root stopped being a consumer it would
  // have dropped out of that product too, and a renderer could have named
  // the binary with nothing to say so. Nothing about "the root may choose
  // a renderer" implies the converse.
  let fixture = Fixture::new("renderer-names-root");
  fixture.crate_named(ROOT, &[]);
  fixture.crate_named("xi-design-component", &[
    "[dependencies]",
    "xi-view = \"0.1.0\"",
    "xi = \"0.1.0\"",
  ]);

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN it is refused, exactly as naming any other crate on that side
  // would be.
  assert_eq!(
    broken(&payload, "renderer-names-consumer"),
    1,
    "{payload:#}"
  );
  assert_eq!(code, 1, "{payload:#}");
}

#[test]
fn the_live_workspace_root_is_classified_as_the_root() {
  // GIVEN this workspace, not a fixture: the synthetic scenarios above
  // prove the rule decides correctly, and this proves it is deciding
  // about the crate everyone means by "the binary".
  let (code, payload) = run_json(&workspace_root());

  // WHEN the report names the composition root
  // THEN it is `xi`, and the gate still passes.
  assert_eq!(
    payload["composition_root"],
    serde_json::json!([ROOT]),
    "{payload:#}"
  );
  assert_eq!(code, 0, "{payload:#}");

  // AND the root is not counted among the consumers, because the two
  // roles are what this bead separated.
  let (_, text) = run(&workspace_root(), &[]);
  assert!(text.contains("composition root:"), "{text}");
}

#[test]
fn the_model_crate_is_not_classified_as_a_renderer() {
  // GIVEN the gate's own account of which crates are renderers. Bead
  // xi-w0ie moved `xi-nixlog` out of that set: a renderer is "a crate that
  // implements the `Renderer` trait the facade defines", and `xi-nixlog`
  // implements none - it is a typed model of nix's internal-json stream,
  // with no terminal and no ink.
  let (_, payload) = run_json(&workspace_root());
  let listed: Vec<&Value> = payload["renderers_present"]
    .as_array()
    .expect("renderers_present")
    .iter()
    .chain(payload["renderers_absent"].as_array().expect("absent"))
    .collect();

  // WHEN the rule is asked which renderers it knows
  // THEN the model is not among them, in either list. Asserted over
  // present-plus-absent for the same reason
  // `the_renderer_crates_are_known_by_name_before_they_exist` is: a name
  // that merely moved from one list to the other would otherwise read as a
  // reclassification that never happened.
  assert!(
    !listed.iter().any(|name| *name == MODEL),
    "`{MODEL}` is still classified as a renderer: {payload:#}"
  );

  // AND the three that remain are still known, so this test cannot pass by
  // the rule having forgotten its whole list.
  for renderer in RENDERERS {
    assert!(
      listed.iter().any(|name| *name == renderer),
      "the rule no longer knows `{renderer}`: {payload:#}"
    );
  }
}

#[test]
fn a_crate_that_holds_facts_is_nameable_by_a_consumer_and_one_that_draws_is_not()
 {
  // GIVEN a consumer that names the model crate, which is the edge bead
  // xi-w0ie exists to allow: a crate that spawns `nix` reads the stream it
  // started.
  let names_model = format!("{MODEL} = \"0.1.0\"");
  let fixture = Fixture::new("model-edge");
  fixture.crate_named(MODEL, &["[dependencies]", "xi-view = \"0.1.0\""]);
  fixture.crate_named("xi-core", &[
    "[dependencies]",
    "xi-view = \"0.1.0\"",
    names_model.as_str(),
  ]);

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN it passes, and the model is counted as an ordinary crate rather
  // than held out of the report.
  assert_eq!(
    broken(&payload, "consumer-names-renderer"),
    0,
    "{payload:#}"
  );
  assert_eq!(code, 0, "{payload:#}");

  // AND the control, which is the whole value of this scenario: the same
  // fixture naming a crate where presentation lives must FAIL. Without it
  // this test would pass just as happily against a gate that had stopped
  // checking the class at all, or against `MODEL` misspelled - it asserts
  // an absence, and an absence is what a broken check also reports.
  let control = Fixture::new("model-edge-control");
  control.crate_named("xi-live", &["[dependencies]", "xi-view = \"0.1.0\""]);
  control.crate_named("xi-core", &[
    "[dependencies]",
    "xi-view = \"0.1.0\"",
    "xi-live = \"0.1.0\"",
  ]);
  let (control_code, control_payload) = run_json(&control.root);
  assert_eq!(
    broken(&control_payload, "consumer-names-renderer"),
    1,
    "a consumer naming a crate where presentation lives must still fail: \
     {control_payload:#}"
  );
  assert_eq!(control_code, 1, "{control_payload:#}");
}

#[test]
fn leaving_the_ui_definition_is_not_a_promotion_into_it() {
  // GIVEN that leaving the UI definition cost `xi-nixlog` its exemption
  // from the presentation class rather than earning it a terminal. Before
  // bead xi-w0ie the crate was on `UI_DEFINITION_CRATES` and a colour crate
  // in its manifest would have been waved through as "UI"; it is an
  // ordinary crate now, so it is caught by the same rule as `xi-core`.
  let fixture = Fixture::new("model-presentation");
  fixture.crate_named(MODEL, &[
    "[dependencies]",
    "xi-view = \"0.1.0\"",
    "crossterm = \"0.29\"",
  ]);

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN the presentation class fires. The reclassification is a move
  // sideways out of the UI, not a promotion into it.
  assert_eq!(
    broken(&payload, "presentation-above-facade"),
    1,
    "{payload:#}"
  );
  assert_eq!(code, 1, "{payload:#}");

  // AND the control: the same banned crate inside a crate that IS a
  // presentation home passes, so this scenario is reading the placement
  // rule rather than merely noticing the word `crossterm`.
  let home = Fixture::new("model-presentation-control");
  home.crate_named("xi-live", &[
    "[dependencies]",
    "xi-view = \"0.1.0\"",
    "crossterm = \"0.29\"",
  ]);
  let (home_code, home_payload) = run_json(&home.root);
  assert_eq!(
    broken(&home_payload, "presentation-above-facade"),
    0,
    "a presentation home may name a presentation crate: {home_payload:#}"
  );
  assert_eq!(home_code, 0, "{home_payload:#}");
}

#[test]
fn the_facade_is_nameable_in_one_line() {
  // GIVEN the root manifest
  let text = fs::read_to_string(workspace_root().join("Cargo.toml"))
    .expect("root manifest");

  // WHEN a consumer comes to adopt the facade
  // THEN it is already a workspace dependency, so adoption is
  // `xi-view.workspace = true` and never a path or a version decision taken
  // at a call site.
  assert!(
    text.contains("xi-view"),
    "[workspace.dependencies] does not declare the facade"
  );
  let (_, payload) = run_json(&workspace_root());
  assert_eq!(broken(&payload, "facade-not-nameable"), 0, "{payload:#}");
}

#[test]
fn facade_adoption_is_reported_and_never_gated() {
  // GIVEN a workspace where no consumer emits a view model yet: the models
  // they would emit are the porting work of sections 2 and 10 and of task
  // 15.6, and a dependency no code uses is one clippy flags.
  let (code, payload) = run_json(&workspace_root());

  // WHEN the gate runs
  // THEN adoption is disclosed with a denominator rather than gated, so the
  // half of the rule that cannot be true yet is visible instead of silent.
  let adoption = &payload["reported_not_gated"]["facade_adoption"];
  assert!(
    adoption["consumers"].as_u64().is_some_and(|n| n > 0),
    "{payload:#}"
  );
  assert!(adoption["naming"].is_array(), "{payload:#}");
  assert_eq!(code, 0, "adoption is reported, never gated: {payload:#}");
}

#[test]
fn the_renderer_crates_are_known_by_name_before_they_exist() {
  // GIVEN that xi-design-component, xi-design-semantic and xi-live are sections
  // 4 to 6 of the plan, and that they land one at a time
  let (_, payload) = run_json(&workspace_root());
  let known: Vec<&Value> = payload["renderers_present"]
    .as_array()
    .expect("renderers_present")
    .iter()
    .chain(payload["renderers_absent"].as_array().expect("absent"))
    .collect();

  // WHEN the rule is asked which renderers it knows
  // THEN it names every one, whether or not the crate exists today, so each
  // class fires on the day its crate lands rather than being retrofitted
  // after the edge is already in the manifest.
  //
  // Asserted over present-plus-absent rather than over absent alone. The
  // rule's claim is that it knows the name; which of the two lists a name
  // is in is a fact about what has shipped, and asserting on that would
  // make this test fail for the good reason instead of the bad one.
  for renderer in RENDERERS {
    assert!(
      known.iter().any(|name| *name == renderer),
      "the rule does not know `{renderer}`: {payload:#}"
    );
  }
  assert_eq!(payload["facade_present"], Value::Bool(true), "{payload:#}");
}

// ---------------------------------------------------------------------------
// The workspace that will exist
// ---------------------------------------------------------------------------

#[test]
fn a_consumer_naming_a_renderer_fails_the_gate() {
  // GIVEN a consumer that names a renderer in [dependencies]
  let fixture = Fixture::new("consumer-to-renderer");
  fixture.crate_named("xi-design-component", &[
    "[dependencies]",
    "xi-view = \"0.1.0\"",
  ]);
  fixture.crate_named("xi-core", &[
    "[dependencies]",
    "xi-design-component = \"0.1.0\"",
  ]);

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN the build fails, and the message names the manifest and the table.
  assert_eq!(
    broken(&payload, "consumer-names-renderer"),
    1,
    "{payload:#}"
  );
  assert_eq!(code, 1, "{payload:#}");
  let (_, text) = run(&fixture.root, &[]);
  assert!(text.contains("crates/xi-core/Cargo.toml"), "{text}");
  assert!(text.contains("[dependencies]"), "{text}");
}

#[test]
fn a_consumer_naming_a_renderer_in_its_dev_table_fails_the_gate() {
  // GIVEN a consumer that names a renderer only for its tests. The
  // inventory gate deliberately ignores [dev-dependencies]; the edge rule
  // deliberately does not, because a renderer in the test graph is a
  // renderer whose internals a consumer's test can reach.
  let fixture = Fixture::new("dev-edge");
  fixture.crate_named("xi-design-component", &[
    "[dependencies]",
    "xi-view = \"0.1.0\"",
  ]);
  fixture.crate_named("xi-core", &[
    "[dev-dependencies]",
    "xi-design-component = \"0.1.0\"",
  ]);

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN it is a violation like any other.
  assert_eq!(
    broken(&payload, "consumer-names-renderer"),
    1,
    "{payload:#}"
  );
  assert_eq!(code, 1, "{payload:#}");
}

#[test]
fn a_renamed_renderer_dependency_cannot_hide_the_edge() {
  // GIVEN a consumer that names a renderer under another key
  let fixture = Fixture::new("renamed");
  fixture.crate_named("xi-design-component", &[
    "[dependencies]",
    "xi-view = \"0.1.0\"",
  ]);
  fixture.crate_named("xi-core", &[
    "[dependencies]",
    "ui = { package = \"xi-design-component\", version = \"0.1.0\" }",
  ]);

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN the edge is to what cargo links, not to what the key spells.
  assert_eq!(
    broken(&payload, "consumer-names-renderer"),
    1,
    "{payload:#}"
  );
  assert_eq!(code, 1, "{payload:#}");
}

#[test]
fn a_renderer_naming_a_consumer_fails_the_gate() {
  // GIVEN a renderer that reaches back into a consumer for its input types
  let fixture = Fixture::new("renderer-to-consumer");
  fixture.crate_named("xi-core", &[]);
  fixture.crate_named("xi-design-component", &[
    "[dependencies]",
    "xi-view = \"0.1.0\"",
    "xi-core = \"0.1.0\"",
  ]);

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN the edge is refused in that direction too: neither side may reach
  // the other's internals.
  assert_eq!(
    broken(&payload, "renderer-names-consumer"),
    1,
    "{payload:#}"
  );
  assert_eq!(code, 1, "{payload:#}");
}

#[test]
fn a_renderer_is_classified_by_its_package_name_not_its_directory() {
  // GIVEN a renderer whose directory is spelled anything else, reaching
  // back into a consumer
  let fixture = Fixture::new("renderer-renamed-dir");
  fixture.crate_named("xi-core", &[]);
  fixture.crate_in_dir("zz-probe", "xi-design-component", &[
    "[dependencies]",
    "xi-view = \"0.1.0\"",
    "xi-core = \"0.1.0\"",
  ]);

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN it is still a renderer, and the edge into a consumer is still
  // refused. Cargo links by package name, so a rule that classified by
  // directory name could be stepped around by `mv`.
  assert_eq!(
    broken(&payload, "renderer-names-consumer"),
    1,
    "{payload:#}"
  );
  assert_eq!(code, 1, "{payload:#}");
}

#[test]
fn a_consumer_is_not_a_renderer_for_sitting_in_a_renderer_directory() {
  // GIVEN an ordinary consumer parked in a directory named
  // `xi-design-component`
  let fixture = Fixture::new("consumer-renamed-dir");
  fixture.crate_in_dir("xi-design-component", "app", &[]);

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN nothing is broken: `app` is a consumer, so the renderer rules -
  // including "a renderer depends on the facade" - do not apply to it.
  // Classifying by directory would fail this workspace for a rule its
  // crates are not subject to, which is the same bug seen from the other
  // side: a false positive where the other scenario has a false negative.
  assert_eq!(
    payload["violations"].as_array().map(Vec::len),
    Some(0),
    "{payload:#}"
  );
  assert_eq!(code, 0, "{payload:#}");
}

#[test]
fn a_renderer_that_skips_the_facade_fails_the_gate() {
  // GIVEN a renderer that does not depend on the trait it implements
  let fixture = Fixture::new("renderer-skips-facade");
  fixture.crate_named("xi-design-semantic", &[]);

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN the positive half of the rule - "xi-design-component,
  // xi-design-semantic and xi-live also depend on xi-view" - is enforced for
  // the side that can be, because a renderer with no facade edge is not an
  // implementor.
  assert_eq!(broken(&payload, "renderer-skips-facade"), 1, "{payload:#}");
  assert_eq!(code, 1, "{payload:#}");
}

#[test]
fn a_renderer_pointing_at_the_facade_passes() {
  // GIVEN the workspace sections 4, 5 and 6 will build: both sides point at
  // the middle, and the consumer names the facade and nothing else in the UI
  let fixture = Fixture::new("inverted");
  for renderer in RENDERERS {
    fixture.crate_named(renderer, &["[dependencies]", "xi-view = \"0.1.0\""]);
  }
  fixture.crate_named("xi-core", &["[dependencies]", "xi-view = \"0.1.0\""]);
  fixture.crate_named("xi-deploy", &["[dependencies]", "xi-core = \"0.1.0\""]);

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN it passes. One of the two consumers names the facade and the other
  // does not, and that difference is counted rather than required: the rule
  // forbids the wrong edge, it does not mandate the right one.
  assert_eq!(code, 0, "{payload:#}");
  assert_eq!(
    payload["reported_not_gated"]["facade_adoption"]["naming"],
    serde_json::json!(["xi-core"]),
    "{payload:#}"
  );
  assert_eq!(
    payload["reported_not_gated"]["facade_adoption"]["consumers"],
    serde_json::json!(2),
    "{payload:#}"
  );
}

#[test]
fn the_facade_naming_a_renderer_fails_the_gate() {
  // GIVEN a facade that re-exports its implementation
  let fixture = Fixture::new("re-export");
  fixture.crate_named("xi-design-component", &[
    "[dependencies]",
    "xi-view = \"0.1.0\"",
  ]);
  fixture.crate_named(FACADE, &[
    "[dependencies]",
    "xi-design-component = \"0.1.0\"",
  ]);

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN it is refused: a facade that depends on a renderer is not a
  // facade, it is a longer import path, and a consumer's test would drag a
  // terminal in through the back door.
  assert_eq!(broken(&payload, "facade-names-renderer"), 1, "{payload:#}");
  assert_eq!(code, 1, "{payload:#}");
}

#[test]
fn a_facade_missing_from_the_workspace_table_fails_the_gate() {
  // GIVEN a root manifest that does not declare the facade
  let fixture = Fixture::without_workspace_table("not-nameable");
  fixture.crate_named("xi-core", &[]);

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN the enabling half of "consumers depend on xi-view" fails: a
  // consumer could only adopt it by inventing a path or a version of its
  // own, which is a presentation decision taken at a call site in another
  // costume.
  assert_eq!(broken(&payload, "facade-not-nameable"), 1, "{payload:#}");
  assert_eq!(code, 1, "{payload:#}");
}

#[test]
fn a_consumer_may_name_the_facade() {
  // GIVEN a consumer that names xi-view, which is the end state sections 2
  // and 10 move every consumer to
  let fixture = Fixture::new("adoption");
  fixture.crate_named("xi-core", &["[dependencies]", "xi-view = \"0.1.0\""]);

  // WHEN the gate runs
  let (code, payload) = run_json(&fixture.root);

  // THEN it passes, and the adoption is counted.
  assert_eq!(code, 0, "{payload:#}");
  assert_eq!(
    payload["reported_not_gated"]["facade_adoption"]["naming"],
    serde_json::json!(["xi-core"]),
    "{payload:#}"
  );
}

#[test]
fn the_gate_states_which_class_it_checks_how() {
  // GIVEN the report
  let (_, text) = run(&workspace_root(), &[]);

  // WHEN it is read
  // THEN every class names the method that established it, and the report
  // states what it cannot see, so the limit of the check is documented
  // rather than discovered later.
  assert!(text.contains("checked by"), "{text}");
  assert!(text.contains("manifest"), "{text}");
  assert!(text.contains("not visible to this gate"), "{text}");
  assert!(
    text.contains("the edge class, checked by manifest:"),
    "{text}"
  );

  // AND the two classes this report used to list as task 15.5's unfinished
  // business are now checked, not deferred. Until 15.5 landed, the blind
  // spot list ended with "presentation dependencies above the facade, and
  // direct stream writes outside the composition root ... are task 15.5 and
  // are not checked here yet". They are checked here now, so the promise
  // has to be gone from the text as well as kept in the code - a gate that
  // still disclaims a class it checks is a gate nobody can read.
  assert!(
    !text.contains("are not checked here yet"),
    "the report still defers a class it now checks: {text}"
  );
  assert!(text.contains("source scan"), "{text}");
}
