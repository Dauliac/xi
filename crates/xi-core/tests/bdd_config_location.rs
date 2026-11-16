//! `xi <scope> sources status` as `ConfigLocation`s.
//!
//! Task 2.7: "the gutter carrying a rung where a store path would be,
//! plus the next rung down when one exists."

use xi_core::{
  config_view::{location, locations, rung_of, view},
  sources::config::{Layers, Provenance, ResolvedSources, SourcesConfig},
};
use xi_view::{Plain, Renderer as _};

/// A ladder in which `cli` and `toml` both set a remote, so the toml
/// rung is shadowed by the flag.
fn two_rungs() -> ResolvedSources {
  Layers {
    cli:        SourcesConfig {
      remote: Some("git@github.com:op/from-flag.git".to_owned()),
      ..SourcesConfig::default()
    },
    env:        SourcesConfig::default(),
    toml:       SourcesConfig {
      remote: Some("git@github.com:op/from-toml.git".to_owned()),
      branch: Some("next".to_owned()),
      ..SourcesConfig::default()
    },
    nix_module: SourcesConfig::default(),
  }
  .resolve()
}

/// A ladder in which nothing is set, so every key falls to its default.
fn no_rungs() -> ResolvedSources {
  Layers {
    cli:        SourcesConfig::default(),
    env:        SourcesConfig::default(),
    toml:       SourcesConfig::default(),
    nix_module: SourcesConfig::default(),
  }
  .resolve()
}

fn render(resolved: &ResolvedSources) -> String {
  Plain::bare().render_to_string(&view("user", resolved))
}

/// The `-->` row belonging to `key`, which is where the rung is.
///
/// Task 8.4 put `ConfigLocation` on the gutter in both renderers.
/// `Plain` used to pack the rung onto the key's own row as
/// `[from cli-flag]` while `Line` drew `--> cli-flag` beneath it, which
/// is one component with two shapes depending on who was drawing. The
/// spec has one sentence about it - "it uses the same gutter and
/// carries, in place of the store path, the rung" - so these scenarios
/// now read the rung off the row the gutter puts it on.
fn rung_row<'a>(rendered: &'a str, key: &str) -> &'a str {
  let mut lines = rendered
    .lines()
    .skip_while(|line| !line.trim_start().starts_with(&format!("{key} = ")));
  lines
    .next()
    .unwrap_or_else(|| panic!("the {key} row:\n{rendered}"));
  lines
    .next()
    .unwrap_or_else(|| panic!("the {key} rung row:\n{rendered}"))
}

// ---------------------------------------------------------------------
// The rung, where a store path would be
// ---------------------------------------------------------------------

/// `ConfigLocation` earns its place because "it carries a rung where a
/// frame would carry a store path". Every row has one, and it is not
/// optional: "a value with no provenance is a value nobody can change".
#[test]
fn every_row_carries_the_rung_that_answered() {
  for resolved in [two_rungs(), no_rungs()] {
    let rendered = render(&resolved);
    let rows: Vec<&str> =
      rendered.lines().filter(|l| l.contains(" = ")).collect();

    assert!(!rows.is_empty(), "there are rows:\n{rendered}");
    for row in rows {
      let key = row.trim_start().split(' ').next().expect("a key");
      let rung = rung_row(&rendered, key);
      assert!(
        rung.trim_start().starts_with("--> "),
        "every row names its rung under the gutter: {rung:?}"
      );
    }
  }
}

/// The rung is named the way the documentation and the `--json`
/// envelope name it, so the two surfaces cannot disagree about what a
/// rung is called.
#[test]
fn the_rung_is_named_the_way_the_envelope_names_it() {
  for provenance in [
    Provenance::CliFlag,
    Provenance::EnvVar,
    Provenance::TomlFile,
    Provenance::NixModule,
    Provenance::StateDir,
    Provenance::Default,
  ] {
    assert_eq!(
      rung_of(provenance).name,
      provenance.as_str(),
      "the report and the envelope share one spelling"
    );
  }
}

/// A rung backed by a file names the file, because that is what the
/// operator opens.
#[test]
fn a_rung_backed_by_a_file_names_it() {
  assert_eq!(
    rung_of(Provenance::TomlFile).source.as_deref(),
    Some(".xi.toml")
  );
  assert_eq!(
    rung_of(Provenance::NixModule).source.as_deref(),
    Some("sources.toml")
  );
  // A flag and a built-in default are not files, and do not pretend to
  // be one.
  assert_eq!(rung_of(Provenance::CliFlag).source, None);
  assert_eq!(rung_of(Provenance::Default).source, None);
}

// ---------------------------------------------------------------------
// The next rung down
// ---------------------------------------------------------------------

/// "plus the next rung down when one exists".
///
/// This is the fact that makes the report actionable. An operator who
/// edits the rung the report names, reruns, and sees no change has no
/// way to learn that a lower rung was holding the same key all along.
#[test]
fn a_shadowed_rung_is_named_when_one_exists() {
  let resolved = two_rungs();

  assert_eq!(
    resolved.provenance.get("remote"),
    Some(Provenance::CliFlag),
    "the flag wins"
  );
  assert_eq!(
    resolved.shadowed.get("remote"),
    Some(Provenance::TomlFile),
    "and the toml rung is what it shadows"
  );

  let rendered = render(&resolved);
  assert!(
    rung_row(&rendered, "remote").contains("cli-flag"),
    "got {:?}",
    rung_row(&rendered, "remote")
  );

  // The shadowed rung gets its own line under the row, which is where
  // the renderer puts it: the winning rung is the answer, the shadowed
  // one is the footnote that stops the operator editing the wrong file
  // twice. It is a `:::` row because that is the gutter's mark for what
  // stands beneath a location.
  assert!(
    rendered.contains("::: shadowing toml-file"),
    "the next rung down is named:\n{rendered}"
  );
}

/// A key only one rung set shadows nothing, and the row says nothing
/// about a rung that is not there.
#[test]
fn a_key_with_one_rung_shadows_nothing() {
  let resolved = two_rungs();

  // `branch` is set only by the toml layer in this fixture.
  assert_eq!(
    resolved.provenance.get("branch"),
    Some(Provenance::TomlFile)
  );
  assert_eq!(resolved.shadowed.get("branch"), None);

  let rendered = render(&resolved);
  assert_eq!(
    rendered.matches("--> toml-file").count(),
    1,
    "one rung, named once:\n{rendered}"
  );
  assert!(
    !rendered.contains("shadowing nix-module"),
    "nothing is shadowed here:\n{rendered}"
  );
}

/// A value nothing set falls to the built-in default, and that is a
/// rung like any other rather than a blank.
#[test]
fn an_unset_key_names_the_default_rung() {
  let rendered = render(&no_rungs());
  for key in ["remote", "branch"] {
    let rung = rung_row(&rendered, key);
    assert!(rung.contains("default"), "got {rung:?}");
  }
}

// ---------------------------------------------------------------------
// No dangling values
// ---------------------------------------------------------------------

/// `ConfigLocation` carries a `String`, not a `Value`, so an unset key
/// has nowhere to put an absence. The first cut rendered
/// `remote =  [from default]`: a separator with nothing after it, which
/// is the dangling-separator defect in a second place.
#[test]
fn no_row_is_a_separator_with_nothing_after_it() {
  let rendered = render(&no_rungs());

  for row in rendered.lines().filter(|l| l.contains(" = ")) {
    let (_, rest) = row.split_once(" = ").expect("a separator");
    let value = rest.split(" [from ").next().unwrap_or("").trim();
    assert!(
      !value.is_empty(),
      "a row must not be a separator with nothing after it: {row:?}"
    );
  }
  assert!(rendered.contains("remote = none set"), "{rendered}");
}

/// A key the ladder does not resolve gets no location, rather than a
/// row with an invented rung.
#[test]
fn an_unresolved_key_gets_no_location() {
  assert!(location(&no_rungs(), "no-such-key", "x").is_none());
}

/// The fixed order is the order these matter in, not the order a
/// `BTreeMap` happens to sort them.
#[test]
fn the_rows_are_in_a_fixed_order() {
  let keys: Vec<String> =
    locations(&two_rungs()).into_iter().map(|l| l.key).collect();
  assert_eq!(keys, vec!["remote".to_owned(), "branch".to_owned()]);
}

/// SC-ODS-015 again, on a surface that is not a failure.
#[test]
fn no_rendering_names_xis_own_source() {
  for resolved in [two_rungs(), no_rungs()] {
    assert!(!render(&resolved).contains("crates/"));
  }
}
