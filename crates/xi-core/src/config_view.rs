//! `xi <scope> sources status` as a `status.report` of
//! [`ConfigLocation`]s.
//!
//! The eighth consumer port, and the home of the one component that had
//! none: `ConfigLocation` earns its place because "it carries a rung
//! where a frame would carry a store path". A [`Frame`](xi_view::Frame)
//! points at a place in a file; this points at a *rung of the
//! precedence ladder*, which is the thing an operator has to go and
//! edit when a value is not what they expected.
//!
//! # Why the shadowed rung is the point
//!
//! The ladder already recorded which rung answered. What it did not
//! record is the next one down, and that is the fact that makes the
//! report actionable: an operator who edits the rung the report names,
//! reruns, and sees no change has no way to learn that a lower rung was
//! holding the same key all along. "the next rung down when one exists"
//! is task 2.7's own phrasing, and `Layers::resolve` now carries it.
//!
//! # Why this is not `--explain`
//!
//! `--explain` added a `provenance` map to the JSON envelope, so the
//! provenance was reachable only by a machine. The invocation map's
//! hole B says this surface becomes `status.report` with
//! `machine.json` under `--json`, which is what the port does: the
//! envelope is unchanged and still available, and the human surface
//! stops being a JSON dump.

use xi_view::{
  Block,
  ConfigLocation,
  Report,
  Rung,
  Subject,
  SubjectKind,
  View,
  ViewName,
};

use crate::sources::config::{Provenance, ResolvedSources};

/// The rung a [`Provenance`] names, with the file behind it when there
/// is one.
///
/// The name is the wire spelling, which is also the documented one, so
/// the report and the `--json` envelope cannot disagree about what a
/// rung is called. The source is what an operator would open.
#[must_use]
pub fn rung_of(provenance: Provenance) -> Rung {
  // A rung's source is what an operator would open to change it. A
  // flag and a built-in default have none: one is typed, the other is
  // compiled in, and naming a file for either would send the operator
  // somewhere that cannot be edited.
  let source = match provenance {
    Provenance::CliFlag | Provenance::Default => None,
    Provenance::EnvVar => Some("XI_SOURCES_*"),
    Provenance::TomlFile => Some(".xi.toml"),
    Provenance::NixModule => Some("sources.toml"),
    Provenance::StateDir => Some("the state dir"),
  };
  source.map_or_else(
    || Rung::named(provenance.as_str()),
    |source| Rung::from_file(provenance.as_str(), source),
  )
}

/// One resolved key, as a [`ConfigLocation`].
///
/// `None` when the ladder has no provenance for `key`, which means the
/// key is not one the ladder resolves and printing a rung for it would
/// be an invention.
#[must_use]
pub fn location(
  resolved: &ResolvedSources,
  key: &str,
  value: impl Into<String>,
) -> Option<ConfigLocation> {
  let provenance = resolved.provenance.get(key)?;
  Some(ConfigLocation {
    key:      key.to_owned(),
    value:    value.into(),
    rung:     rung_of(provenance),
    shadowed: resolved.shadowed.get(key).map(rung_of),
  })
}

/// Every resolved key worth showing, in a fixed order.
///
/// Fixed rather than derived from the map: a `BTreeMap` would order
/// them alphabetically, and the order an operator reads these in is the
/// order they matter, not the order they sort.
#[must_use]
pub fn locations(resolved: &ResolvedSources) -> Vec<ConfigLocation> {
  [
    location(resolved, "remote", unset_or(resolved.remote.as_deref())),
    location(resolved, "branch", resolved.branch.clone()),
  ]
  .into_iter()
  .flatten()
  .collect()
}

/// A value, or the words for not having one.
///
/// `ConfigLocation` carries a `String`, not a
/// [`Value`](xi_view::Value), so an unset key has nowhere to put an
/// absence and the first cut rendered `remote =  [from default]` -
/// a row with a separator and nothing after it, which is the dangling
/// separator `xi-output-state` forbids.
///
/// The sentence is true as written: the rung really is the built-in
/// default, and the built-in default for a remote really is to have
/// none.
fn unset_or(value: Option<&str>) -> String {
  value
    .filter(|v| !v.trim().is_empty())
    .map_or_else(|| "none set".to_owned(), ToOwned::to_owned)
}

/// Build the `status.report` for a resolved ladder.
///
/// Pure: same resolution in, same bytes out.
#[must_use]
pub fn view(scope: &str, resolved: &ResolvedSources) -> View {
  let mut report =
    Report::new().about(Subject::new(SubjectKind::Scope, scope.to_owned()));
  for location in locations(resolved) {
    report = report.with(Block::ConfigLocation(location));
  }
  View::report(ViewName::StatusReport, report)
}
