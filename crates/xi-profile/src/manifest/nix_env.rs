//! The adapter for a profile written by `nix-env` or by activation.
//!
//! This is the origin that knows nothing about where its elements came
//! from, and the whole point of the adapter is that it says so rather
//! than guessing. The measured file, verbatim from the host this change
//! was designed against and committed as a fixture:
//!
//! ```text
//! [ { meta = { }; name = "home-manager-path"; out = { outPath = "/nix/store/7yl7...-home-manager-path"; }; outPath = "/nix/store/7yl7...-home-manager-path"; outputs = [ "out" ]; type = "derivation"; } ]
//! ```
//!
//! One element, a name, two spellings of one store path, no flake
//! reference and no priority. Every element read here therefore carries
//! [`Unrecorded::NixEnvManifest`], which is the reason the specification
//! asks for by name: "the source column is rendered as an absence
//! carrying its reason, rather than as a blank cell or an omitted row".
//!
//! # This is not a Nix evaluator, and the limits are the contract
//!
//! `manifest.nix` is a *generated* file. nix-env writes it from a fixed
//! template and has done for fifteen years, so what is read here is one
//! shape and not a language:
//!
//! * a list of attribute sets,
//! * each with a `name` string and at least one `outPath` string,
//! * optionally a `priority` integer, which nix-env writes into `meta`.
//!
//! What the scanner understands is string values, integer values, nesting
//! and comments. What it does not understand it skips by depth: a list, a
//! nested set, a path literal, a function. There is no interpolation, no
//! `import`, no `with`, and a manifest that needed any of them would be a
//! manifest nix-env did not write - which is why the answer there is
//! [`Unreadable::Malformed`] and not a best effort.
//!
//! The alternative was shelling out to `nix eval` or
//! `nix profile list --json`. Both were rejected and the reason is in the
//! crate documentation: a reader built on `nix profile list --json` sees
//! the same missing fields with none of the information about *why*, so
//! it cannot tell "this profile records no provenance" from "this element
//! had none". The distinction is the one thing this adapter exists to
//! make.
//!
//! # Where the name differs from what `nix profile list` prints
//!
//! MEASURED, and worth knowing before trusting either. The root profile's
//! `manifest.nix` names its elements `nss-cacert-3.121` and `lix-2.95.2`;
//! `nix profile list --json` over the same profile answers `nss-cacert`
//! and `lix`. nix strips the version when it derives a version 3 key. The
//! name is kept verbatim here, because the manifest's own name is the
//! most specific thing the manifest says, and because the question this
//! crate answers - "is this already on my machine" - is answered by what
//! an element *provides* rather than by its name.

use std::{fs, path::Path};

use crate::{
  element::{Element, Priority, Provenance, Unrecorded},
  error::Unreadable,
  manifest::store_path_name,
};

/// Read the elements of a `manifest.nix` off the disk.
///
/// # Errors
///
/// [`Unreadable::Io`] if the file will not open, and whatever [`parse`]
/// answers otherwise.
pub fn read(path: &Path) -> Result<Vec<Element>, Unreadable> {
  let text = fs::read_to_string(path).map_err(|e| {
    Unreadable::Io {
      path:    path.to_path_buf(),
      because: e.to_string(),
    }
  })?;
  parse(&text, path)
}

/// Read the elements of a `manifest.nix` out of its bytes.
///
/// # Errors
///
/// [`Unreadable::Malformed`] if the text is not a list, or if an element
/// names neither a `name` nor an `outPath` - which describes nothing, and
/// is the shape a file that is not a nix-env manifest at all produces.
pub fn parse(text: &str, path: &Path) -> Result<Vec<Element>, Unreadable> {
  let malformed = |because: String| {
    Unreadable::Malformed {
      path: path.to_path_buf(),
      because,
    }
  };

  if !text.trim_start().starts_with('[') {
    return Err(malformed(
      "a nix-env manifest is a list of attribute sets, and this does not \
       start with one"
        .to_owned(),
    ));
  }

  let mut elements = Vec::new();
  for (index, group) in element_groups(text).into_iter().enumerate() {
    let assignments = scan(group);

    // `name` at the element's own depth only. A `meta` set may carry
    // attributes of its own, and reading one of those as the element's
    // name would rename a package after a field of its metadata.
    let name = assignments
      .iter()
      .find(|a| a.depth == 1 && a.key == "name")
      .and_then(|a| a.value.as_str());

    // `outPath` at any depth, because nix-env writes it twice: once on
    // the element and once inside each output's own set. A
    // multiple-output derivation has one per output and all of them are
    // installed, so all of them are kept, in the order they appear and
    // without repeats.
    let mut store_paths: Vec<String> = Vec::new();
    for assignment in &assignments {
      if assignment.key == "outPath"
        && let Some(value) = assignment.value.as_str()
        && !store_paths.iter().any(|held| held == value)
      {
        store_paths.push(value.to_owned());
      }
    }

    // `priority` at any depth, because nix-env writes it into `meta`.
    let priority = assignments
      .iter()
      .find(|a| a.key == "priority")
      .and_then(|a| a.value.as_int())
      .map_or(Priority::NIX_DEFAULT, Priority::of);

    let name = match (name, store_paths.first()) {
      (Some(name), _) if !name.is_empty() => name.to_owned(),
      (_, Some(path)) => store_path_name(path).to_owned(),
      (_, None) => {
        return Err(malformed(format!(
          "element {index} names neither a name nor an outPath, so it \
           describes nothing"
        )));
      },
    };

    elements.push(Element {
      name,
      // The one fact this whole adapter is here to state.
      provenance: Provenance::Unrecorded(Unrecorded::NixEnvManifest),
      store_paths,
      priority,
      // nix-env records no active flag, and everything a nix-env manifest
      // lists is in the profile. Reading `false` here would hide an
      // installed package, which is the failure direction this crate
      // exists to remove.
      active: true,
      provides: Vec::new(),
    });
  }

  Ok(elements)
}

/// The text of each attribute set at the top of the list.
///
/// Brace depth only. The outer `[` and `]` are brackets, so an element is
/// a brace group that opens at brace depth zero, and the slices come back
/// including their own braces so [`scan`] can count depth from one.
fn element_groups(text: &str) -> Vec<&str> {
  let bytes = text.as_bytes();
  let mut out = Vec::new();
  let mut depth = 0_usize;
  let mut start = None;
  let mut index = 0;
  while index < bytes.len() {
    match bytes[index] {
      b'"' => {
        index = end_of_string(bytes, index);
        continue;
      },
      b'#' => {
        while index < bytes.len() && bytes[index] != b'\n' {
          index += 1;
        }
        continue;
      },
      b'{' => {
        if depth == 0 {
          start = Some(index);
        }
        depth += 1;
      },
      b'}' => {
        depth = depth.saturating_sub(1);
        if depth == 0
          && let Some(opened) = start.take()
        {
          out.push(&text[opened..=index]);
        }
      },
      _ => {},
    }
    index += 1;
  }
  out
}

/// A value this scanner reads, or the fact that it did not.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Scalar<'a> {
  /// A string literal, with its quotes removed.
  Str(&'a str),
  /// An integer literal.
  Int(i64),
  /// A list, a nested set, a path, a function: skipped by depth.
  Skipped,
}

impl<'a> Scalar<'a> {
  const fn as_str(&self) -> Option<&'a str> {
    match self {
      Self::Str(value) => Some(value),
      _ => None,
    }
  }

  const fn as_int(&self) -> Option<i64> {
    match self {
      Self::Int(value) => Some(*value),
      _ => None,
    }
  }
}

/// One `key = value` pair and how deep in the expression it sits.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Assignment<'a> {
  /// One inside the element's own set, two inside a set nested in it.
  depth: usize,
  /// The attribute name.
  key:   &'a str,
  /// What it was assigned.
  value: Scalar<'a>,
}

/// Every assignment in `group`, with its depth.
///
/// Depth is counted over braces and brackets together, which is what
/// makes `outputs = [ "out" ]` not look like a set: the bracket raises
/// the depth, the string inside is skipped by the string arm, and the
/// closing bracket lowers it again.
fn scan(group: &str) -> Vec<Assignment<'_>> {
  let bytes = group.as_bytes();
  let mut out = Vec::new();
  let mut depth = 0_usize;
  let mut index = 0;
  while index < bytes.len() {
    let byte = bytes[index];
    if byte == b'{' || byte == b'[' {
      depth += 1;
      index += 1;
    } else if byte == b'}' || byte == b']' {
      depth = depth.saturating_sub(1);
      index += 1;
    } else if byte == b'#' {
      while index < bytes.len() && bytes[index] != b'\n' {
        index += 1;
      }
    } else if byte == b'"' {
      index = end_of_string(bytes, index);
    } else if is_identifier_start(byte) {
      let start = index;
      while index < bytes.len() && is_identifier(bytes[index]) {
        index += 1;
      }
      let key = &group[start..index];
      let mut after = index;
      while after < bytes.len() && bytes[after].is_ascii_whitespace() {
        after += 1;
      }
      // `=` and not `==`: an equality inside a manifest would be a
      // manifest nix-env did not write, and reading one as an assignment
      // would invent an attribute.
      if bytes.get(after) == Some(&b'=') && bytes.get(after + 1) != Some(&b'=')
      {
        after += 1;
        while after < bytes.len() && bytes[after].is_ascii_whitespace() {
          after += 1;
        }
        let (value, next) = scalar(group, after);
        out.push(Assignment { depth, key, value });
        index = next;
      }
    } else {
      index += 1;
    }
  }
  out
}

/// The value starting at `from`, and where reading it ended.
fn scalar(group: &str, from: usize) -> (Scalar<'_>, usize) {
  let bytes = group.as_bytes();
  match bytes.get(from) {
    Some(&b'"') => {
      let end = end_of_string(bytes, from);
      // `end` is one past the closing quote, so the content is between
      // the two quotes. A string that never closed ends at the group's
      // end, and slicing it is still in bounds.
      let close = end.saturating_sub(1).max(from + 1);
      (Scalar::Str(&group[from + 1..close]), end)
    },
    Some(byte) if byte.is_ascii_digit() || *byte == b'-' => {
      let mut end = from + 1;
      while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
      }
      group[from..end]
        .parse::<i64>()
        .map_or((Scalar::Skipped, end), |value| (Scalar::Int(value), end))
    },
    // A set, a list, a path, a function, a reference: left to the depth
    // counter, which is why `from` is returned unadvanced.
    _ => (Scalar::Skipped, from),
  }
}

/// One past the closing quote of the string that starts at `open`.
///
/// Escape-aware, so `"a \" b"` is one string. nix-env writes store paths
/// and package names and neither contains a quote, but a scanner that
/// got this wrong would mis-count depth for the whole rest of the file
/// rather than mis-read one value.
fn end_of_string(bytes: &[u8], open: usize) -> usize {
  let mut index = open + 1;
  while index < bytes.len() {
    match bytes[index] {
      b'\\' => index += 2,
      b'"' => return index + 1,
      _ => index += 1,
    }
  }
  bytes.len()
}

const fn is_identifier_start(byte: u8) -> bool {
  byte.is_ascii_alphabetic() || byte == b'_'
}

const fn is_identifier(byte: u8) -> bool {
  byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-' || byte == b'\''
}

#[cfg(test)]
// A unit test states what it expects and panics when it is wrong; that is
// the whole mechanism. The workspace lints warn on `expect_used` because a
// library must not, and the two are the same word for two different acts.
#[expect(
  clippy::expect_used,
  reason = "a failing expectation is how a unit test reports"
)]
mod tests {
  use super::*;

  #[test]
  fn a_list_of_two_sets_is_two_groups() {
    let groups = element_groups("[ { a = 1; } { b = 2; } ]");
    assert_eq!(groups, vec!["{ a = 1; }", "{ b = 2; }"]);
  }

  #[test]
  fn a_nested_set_does_not_close_its_parent() {
    let groups = element_groups("[ { a = { b = 1; }; } ]");
    assert_eq!(groups, vec!["{ a = { b = 1; }; }"]);
  }

  #[test]
  fn a_brace_inside_a_string_is_not_a_brace() {
    let groups = element_groups(r#"[ { a = "}{"; } ]"#);
    assert_eq!(groups, vec![r#"{ a = "}{"; }"#]);
  }

  #[test]
  fn a_nested_out_path_is_read_at_depth_two() {
    let assignments = scan(r#"{ out = { outPath = "/nix/store/x-y"; }; }"#);
    let nested = assignments
      .iter()
      .find(|a| a.key == "outPath")
      .expect("outPath is found");
    assert_eq!(nested.depth, 2);
    assert_eq!(nested.value, Scalar::Str("/nix/store/x-y"));
  }

  #[test]
  fn a_list_value_is_skipped_rather_than_misread() {
    let assignments = scan(r#"{ outputs = [ "out" "dev" ]; }"#);
    let outputs = assignments
      .iter()
      .find(|a| a.key == "outputs")
      .expect("outputs is found");
    assert_eq!(outputs.value, Scalar::Skipped);
    assert_eq!(outputs.depth, 1, "the list does not raise its own depth");
  }

  #[test]
  fn an_integer_is_read_as_an_integer() {
    let assignments = scan("{ meta = { priority = -3; }; }");
    let priority = assignments
      .iter()
      .find(|a| a.key == "priority")
      .expect("priority is found");
    assert_eq!(priority.value, Scalar::Int(-3));
  }

  #[test]
  fn a_comment_is_not_an_assignment() {
    let assignments = scan("{ # name = \"ignored\";\n real = \"kept\"; }");
    assert_eq!(assignments.len(), 1);
    assert_eq!(assignments[0].key, "real");
  }
}
