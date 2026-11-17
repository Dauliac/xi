//! BDD: the shipped skills describe the keys the code actually emits.
//!
//! `xi agent install` writes `crates/xi-agent/skills/` into Claude Code
//! and Codex. So a skill that names a field wrong is not a documentation
//! defect, it is xi handing another tool's agent a key that never appears
//! on the wire. The agent reads `undefined` and gets silence rather than
//! an error.
//!
//! That is what happened: `xi-validate-changes/SKILL.md` documented
//! `duration-ms`, `total-ms` and `all-blocking-passed`, while the wire
//! carries `duration_ms`, `total_ms` and `all_blocking_passed`.
//!
//! # Why the trap is easy to fall into
//!
//! Every payload *struct* in `schema.rs` carries
//! `#[serde(rename_all = "kebab-case")]`, so its fields really are
//! kebab-case on the wire. `ValidationEvent` is an *enum*, and on an enum
//! `rename_all` renames the variants and the enum-typed values, not the
//! fields of struct variants. Renaming those needs `rename_all_fields`,
//! which this workspace does not use anywhere.
//!
//! One file documents both: `ValidationStep` is a struct, so `depends-on`
//! is correct, while `ValidationEvent::Finished` is a variant, so
//! `duration_ms` is correct. Applying one convention to both is the bug.
//!
//! # Why these assertions derive their expectations
//!
//! Nothing below hard-codes a field name. The expected spellings are
//! taken from `serde_json`'s own output for a constructed value, and the
//! forbidden spellings are computed from those. A test that hard-coded
//! the names would be a second copy of the same claim and would drift the
//! same way the skill did.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc
)]

use chrono::TimeZone as _;
use serde::Serialize;
use serde_json::Value;
use xi_agent::{SKILLS, schema::*};

/// Every skill this crate ships, as `(directory, markdown)`.
///
/// Read from [`SKILLS`], the `include_dir!` static compiled from
/// `$CARGO_MANIFEST_DIR/skills`, rather than from a path on disk. That is
/// deliberate and it is the fixture rule: a test reading a file from the
/// working tree passes on the machine that wrote it and aborts inside
/// `nix flake check`, which builds from the git tree. These bytes are
/// compiled into the test binary from inside the crate, so there is no
/// path to get wrong, and they are the same bytes `xi agent install`
/// writes out.
fn skills() -> Vec<(String, String)> {
  SKILLS
    .dirs()
    .filter_map(|dir| {
      let name = dir.path().to_string_lossy().into_owned();
      let md = dir.get_file(format!("{name}/SKILL.md"))?;
      Some((name, md.contents_utf8()?.to_owned()))
    })
    .collect()
}

/// The JSON object keys serde actually produces for `value`.
fn wire_keys<T: Serialize>(value: &T) -> Vec<String> {
  match serde_json::to_value(value).unwrap() {
    Value::Object(map) => map.keys().cloned().collect(),
    other => panic!("expected a JSON object, got {other}"),
  }
}

/// Keys made of more than one word, which are the only ones a case
/// convention can get wrong. A single-word key is spelled the same under
/// every convention and cannot drift.
fn multiword(keys: Vec<String>) -> Vec<String> {
  keys
    .into_iter()
    .filter(|k| k.contains('_') || k.contains('-'))
    .collect()
}

fn fixed_time() -> chrono::DateTime<chrono::Utc> {
  chrono::Utc.with_ymd_and_hms(2026, 8, 1, 12, 0, 0).unwrap()
}

/// Every variant of the event stream, so no key escapes the scan.
fn every_validation_event() -> Vec<ValidationEvent> {
  vec![
    ValidationEvent::Started {
      id: "cargo-test".into(),
      at: fixed_time(),
    },
    ValidationEvent::Progress {
      id:      "cargo-test".into(),
      message: "running".into(),
    },
    ValidationEvent::Finished {
      id:          "cargo-test".into(),
      status:      ValidationStatus::Passed,
      duration_ms: 1234,
      error:       None,
    },
    ValidationEvent::Complete {
      total_ms:            5678,
      all_blocking_passed: true,
    },
  ]
}

// ---------------------------------------------------------------------
// The guard
// ---------------------------------------------------------------------

/// Scenario: the skills travel with the crate.
///
/// Behind every assertion below. Without it the suite goes green by
/// scanning nothing at all, which is the failure mode an absence
/// assertion always has.
#[test]
fn the_skills_are_embedded_in_the_crate() {
  let skills = skills();

  assert_eq!(
    skills.len(),
    5,
    "expected the five shipped skills, found {:?}",
    skills.iter().map(|(n, _)| n).collect::<Vec<_>>()
  );

  assert!(
    skills.iter().any(|(n, _)| n == "xi-validate-changes"),
    "the skill this suite was written against must be among them"
  );

  for (name, body) in &skills {
    assert!(
      body.len() > 200,
      "{name}/SKILL.md is suspiciously short ({} bytes), the scan would be \
       vacuous",
      body.len()
    );
  }
}

/// Scenario: the derivation itself is not vacuous.
///
/// If `wire_keys` or `multiword` silently returned nothing, every
/// assertion below would pass against any text at all.
#[test]
fn the_derived_key_set_is_not_empty() {
  let derived: Vec<String> = every_validation_event()
    .iter()
    .flat_map(|ev| multiword(wire_keys(ev)))
    .collect();

  assert!(
    derived.len() >= 3,
    "expected at least the three multi-word event keys, derived {derived:?}"
  );

  // AND the derivation really does produce snake_case, which is the
  // whole premise. If serde ever starts renaming struct-variant fields,
  // this fails and the suite below is re-read rather than trusted.
  assert!(
    derived.iter().all(|k| !k.contains('-')),
    "ValidationEvent fields are expected to stay snake_case: {derived:?}"
  );
}

// ---------------------------------------------------------------------
// The contract
// ---------------------------------------------------------------------

/// Scenario: the validate skill spells the event keys as the wire does.
///
/// GIVEN the keys serde emits for every `ValidationEvent` variant
/// WHEN `xi-validate-changes/SKILL.md` is read
/// THEN every multi-word key appears in it, spelled as the wire spells it
#[test]
fn the_validate_skill_documents_the_real_event_keys() {
  let (_, body) = skills()
    .into_iter()
    .find(|(n, _)| n == "xi-validate-changes")
    .expect("the validate skill");

  for event in every_validation_event() {
    for key in multiword(wire_keys(&event)) {
      assert!(
        body.contains(&key),
        "xi-validate-changes/SKILL.md must document `{key}`, which is what \
         the wire carries"
      );
    }
  }
}

/// Scenario: and it does not offer the kebab spelling instead.
///
/// The negative control. Without it this suite passes against a skill
/// that documents both spellings, or one that documents the wrong one
/// beside a stray mention of the right one.
///
/// The forbidden spelling is computed from the real key rather than
/// written down, so it cannot fall out of step with it.
#[test]
fn the_validate_skill_offers_no_kebab_spelling_of_an_event_key() {
  let (_, body) = skills()
    .into_iter()
    .find(|(n, _)| n == "xi-validate-changes")
    .expect("the validate skill");

  for event in every_validation_event() {
    for key in multiword(wire_keys(&event)) {
      let kebab = key.replace('_', "-");
      assert!(
        !body.contains(&kebab),
        "xi-validate-changes/SKILL.md names `{kebab}`, which never appears on \
         the wire. The key is `{key}`. `ValidationEvent` is an enum, so \
         `rename_all` does not touch its struct-variant fields."
      );
    }
  }
}

/// Scenario: no skill snake-cases a key the structs emit as kebab.
///
/// The mirror image, across every shipped skill rather than one. The
/// payload structs really are kebab-case, so a skill writing
/// `entered_command` would be wrong in the opposite direction, and the
/// same reader would be misled the same way.
#[test]
fn no_skill_snake_cases_a_kebab_payload_key() {
  let devshell = DevshellPayload {
    state:               DevshellState::Ready,
    target:              Some("default".into()),
    package_count:       3,
    daemon_state:        Some("running".into()),
    active_cache_pushes: vec!["s3".into()],
    entered_command:     "xi develop".into(),
  };
  let step = ValidationStep {
    id:         "cargo-test".into(),
    command:    vec!["cargo".into(), "test".into()],
    purpose:    "unit tests".into(),
    blocking:   true,
    depends_on: vec!["fmt-check".into()],
  };
  let manifest = ManifestEntry {
    path:        "flake.nix".into(),
    imported_by: vec!["flake.nix".into()],
    kind:        ManifestKind::FlakeRoot,
  };
  let stage = StageEntry {
    path:          "flake.nix".into(),
    git_status:    GitStatus::Modified,
    staged:        true,
    referenced_by: vec![],
  };

  let mut kebab_keys = Vec::new();
  kebab_keys.extend(multiword(wire_keys(&devshell)));
  kebab_keys.extend(multiword(wire_keys(&step)));
  kebab_keys.extend(multiword(wire_keys(&manifest)));
  kebab_keys.extend(multiword(wire_keys(&stage)));

  assert!(
    !kebab_keys.is_empty() && kebab_keys.iter().all(|k| k.contains('-')),
    "these payloads are structs and must serialise kebab-case: {kebab_keys:?}"
  );

  for (name, body) in skills() {
    for key in &kebab_keys {
      let snake = key.replace('-', "_");
      assert!(
        !body.contains(&snake),
        "{name}/SKILL.md names `{snake}`, but the wire carries `{key}`"
      );
    }
  }
}
