//! The adapter for a profile written by `nix profile add`.
//!
//! This is the origin that knows where its elements came from:
//! `originalUrl` is the flake reference the operator typed, `attrPath`
//! is the attribute inside it, `storePaths` is what got installed and
//! `priority` is which symlink wins inside the union.
//!
//! # Why the version is read rather than assumed
//!
//! `elements` is a different shape in each version, and the difference is
//! not cosmetic:
//!
//! | version | `elements` | where the name is |
//! | ------- | ---------- | ----------------- |
//! | 1 | array | nowhere; no provenance either |
//! | 2 | array | nowhere; derived from `attrPath` or the store path |
//! | 3 | object | the key |
//!
//! A reader that assumed version 3 and met a version 2 profile would
//! deserialise an array into a map, fail, and report a profile with
//! packages in it as unreadable. A reader that assumed version 2 and met
//! a version 3 profile would lose every element name. Both are wrong
//! answers to "is this already on my machine", which is why the number is
//! load-bearing and why an unrecognised one is its own refusal
//! ([`Unreadable::UnsupportedVersion`]) rather than a parse error.
//!
//! Version 1 is read for its elements and never for provenance: the
//! format predates both fields, so every element out of one carries
//! [`Unrecorded::ManifestPredatesTheFields`].

use std::{fs, path::Path};

use serde::Deserialize;

use crate::{
  element::{Element, Priority, Provenance, Unrecorded},
  error::Unreadable,
  manifest::store_path_name,
};

/// The highest `version` this adapter reads.
pub const HIGHEST_VERSION: u64 = 3;

/// The lowest `version` this adapter reads.
pub const LOWEST_VERSION: u64 = 1;

/// The top of a `manifest.json`.
#[derive(Debug, Deserialize)]
struct Document {
  /// Which schema the rest of the file is in.
  version:  u64,
  /// An array in versions 1 and 2, an object keyed by name in version 3.
  ///
  /// Held untyped on purpose. `serde_json::Value` here is not laziness,
  /// it is the only shape that lets one deserialise step accept both
  /// layouts and then let the version - rather than a `#[serde(untagged)]`
  /// guess - decide which one it was. An untagged enum would silently
  /// take the first arm that fits, which for an empty array and an empty
  /// object is both of them.
  #[serde(default)]
  elements: serde_json::Value,
}

/// One element's entry, in whichever version wrote it.
///
/// Every field is optional because every field is optional in at least
/// one version nix has shipped, and a missing field is an absence this
/// crate has a word for rather than a reason to reject the profile.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
  /// The flake reference, when the installable was one.
  original_url: Option<String>,
  /// The attribute inside it.
  attr_path:    Option<String>,
  /// What the element installs.
  #[serde(default)]
  store_paths:  Vec<String>,
  /// Which symlink wins. Absent means nix's own default.
  priority:     Option<i64>,
  /// Whether nix considers the element active.
  ///
  /// Defaults to true. nix writes it for every element of a version 3
  /// manifest, and an element listed in a profile with the field missing
  /// is in that profile; reading `false` there would hide a package that
  /// is installed.
  active:       Option<bool>,
  /// The element's own name, where a version records one.
  name:         Option<String>,
}

impl Entry {
  /// The element this entry describes, under `name`.
  fn into_element(self, name: String, version: u64) -> Element {
    let provenance = match (self.original_url, self.attr_path) {
      (Some(original_url), Some(attr_path)) => {
        Provenance::Recorded {
          original_url,
          attr_path,
        }
      },
      // Half a flake reference. nix writes both fields out of one
      // `FlakeRef` and its fragment, so one without the other is a
      // manifest xi did not write and cannot complete. The element is
      // installed; the reference is not trustworthy enough to print.
      (Some(_), None) | (None, Some(_)) => {
        Provenance::Unrecorded(Unrecorded::HalfRecorded)
      },
      (None, None) if version < 2 => {
        Provenance::Unrecorded(Unrecorded::ManifestPredatesTheFields)
      },
      (None, None) => {
        Provenance::Unrecorded(Unrecorded::InstalledFromAStorePath)
      },
    };

    Element {
      name,
      provenance,
      store_paths: self.store_paths,
      priority: self.priority.map_or(Priority::NIX_DEFAULT, Priority::of),
      active: self.active.unwrap_or(true),
      provides: Vec::new(),
    }
  }

  /// The name a version that records none would have this element under.
  ///
  /// `attrPath`'s last component first, because that is what the
  /// operator typed and what nix itself derives the version 3 key from.
  /// The store path's package name second. `unnamed` last, which is
  /// reachable only for an entry with neither - an element with no store
  /// path at all - and is a name rather than an empty string so a row
  /// cannot render as a blank.
  fn derived_name(&self) -> String {
    self
      .attr_path
      .as_deref()
      .and_then(|path| path.rsplit('.').next())
      .filter(|last| !last.is_empty())
      .map(ToOwned::to_owned)
      .or_else(|| {
        self
          .store_paths
          .first()
          .map(|path| store_path_name(path).to_owned())
      })
      .unwrap_or_else(|| "unnamed".to_owned())
  }
}

/// Read the elements of a `manifest.json` off the disk.
///
/// # Errors
///
/// [`Unreadable::Io`] if the file will not open, and whatever
/// [`parse`] answers otherwise.
pub fn read(path: &Path) -> Result<Vec<Element>, Unreadable> {
  let text = fs::read_to_string(path).map_err(|e| {
    Unreadable::Io {
      path:    path.to_path_buf(),
      because: e.to_string(),
    }
  })?;
  parse(&text, path)
}

/// Read the elements of a `manifest.json` out of its bytes.
///
/// Separate from [`read`] because every interesting case is about the
/// bytes, and a suite that had to write a file to state one would be a
/// suite about the filesystem. `path` is carried only so a refusal can
/// name the file it is about.
///
/// # Errors
///
/// [`Unreadable::Malformed`] if the text is not JSON, or if `elements`
/// is neither an array nor an object, or if a version 3 entry is not an
/// object. [`Unreadable::UnsupportedVersion`] if `version` is outside
/// the range from [`LOWEST_VERSION`] to [`HIGHEST_VERSION`] inclusive.
pub fn parse(text: &str, path: &Path) -> Result<Vec<Element>, Unreadable> {
  let malformed = |because: String| {
    Unreadable::Malformed {
      path: path.to_path_buf(),
      because,
    }
  };

  let document: Document =
    serde_json::from_str(text).map_err(|e| malformed(e.to_string()))?;

  if !(LOWEST_VERSION..=HIGHEST_VERSION).contains(&document.version) {
    return Err(Unreadable::UnsupportedVersion {
      path:    path.to_path_buf(),
      version: document.version,
    });
  }

  let version = document.version;
  match document.elements {
    // Version 3: a map keyed by the element name.
    serde_json::Value::Object(map) => {
      let mut elements = Vec::with_capacity(map.len());
      for (name, value) in map {
        let entry: Entry = serde_json::from_value(value).map_err(|e| {
          malformed(format!("element `{name}` is not an object: {e}"))
        })?;
        elements.push(entry.into_element(name, version));
      }
      // Deterministic, and in the order a reader expects: a map has no
      // order of its own, and `xi list` must not reshuffle between two
      // invocations over one unchanged profile.
      elements.sort_by(|a, b| a.name.cmp(&b.name));
      Ok(elements)
    },
    // Versions 1 and 2: an array, with the name derived per entry.
    serde_json::Value::Array(items) => {
      let mut elements = Vec::with_capacity(items.len());
      for (index, value) in items.into_iter().enumerate() {
        let entry: Entry = serde_json::from_value(value).map_err(|e| {
          malformed(format!("element {index} is not an object: {e}"))
        })?;
        let name = entry
          .name
          .clone()
          .filter(|name| !name.is_empty())
          .unwrap_or_else(|| entry.derived_name());
        elements.push(entry.into_element(name, version));
      }
      Ok(elements)
    },
    other => {
      Err(malformed(format!(
        "`elements` is {}, which is neither an array nor an object",
        kind_of(&other)
      )))
    },
  }
}

/// What a JSON value is, for a refusal that names the shape it met.
const fn kind_of(value: &serde_json::Value) -> &'static str {
  match value {
    serde_json::Value::Null => "null",
    serde_json::Value::Bool(_) => "a boolean",
    serde_json::Value::Number(_) => "a number",
    serde_json::Value::String(_) => "a string",
    serde_json::Value::Array(_) => "an array",
    serde_json::Value::Object(_) => "an object",
  }
}
