//! `xi info <pkg>` as a `status.report`.
//!
//! Task 2.7 and 2.8 of `openspec/changes/xi-package-verbs`. The verb
//! exists because search fetched four fields on every query and rendered
//! none of them, which `proposal.md` records as the measurement that
//! earned it:
//!
//! > `PackageSearchResult` deserialises `package_programs`,
//! > `package_outputs`, `package_default_output` and
//! > `package_license_set` on every search and renders none of them.
//!
//! All four answer a question an operator has before installing
//! something, and the first is the one `xi search` cannot answer at all:
//! "when I type this, what do I get on `PATH`".
//!
//! # No new component, and why it needs none
//!
//! `design.md` section 4 withdrew `Card` - "`KeyVal` plus `Summary`
//! composed in a `Report`" - on the deletion test. This is that
//! composition, written at the call site where the composition is a
//! one-liner, which is what withdrawing it predicted.
//!
//! # What this module may not do
//!
//! Format. Every value crossing into the view is a [`Value`], so the
//! list of programs is a `Value::List` and not a `join`, and a field the
//! backend did not fill is a `Value::Absent` carrying its reason and not
//! an empty string. `xi-search` is a consumer: it knows the answers and
//! names no token.

use xi_view::{
  Absence,
  Block,
  KeyVal,
  Outcome,
  Report,
  Subject,
  SubjectKind,
  Summary,
  Tally,
  Value,
  View,
  ViewName,
};

use crate::types::PackageSearchResult;

/// A list of names, or an absence saying why there is none.
///
/// The shape every one of the four discarded fields needs. An empty
/// `Vec` reaching a reader as an empty `Value::List` would render as a
/// row with nothing after the colon, which is the dangling-separator
/// defect `InventoryItem::description`'s own documentation names; and
/// dropping the row instead would make "this package declares none" look
/// exactly like "xi does not report this".
fn listed(names: &[String], because: &str) -> Value {
  if names.is_empty() {
    Value::Absent(Absence::new(because))
  } else {
    Value::list(names)
  }
}

/// Prose, or an absence saying why there is none.
fn said(prose: Option<&String>, because: &str) -> Value {
  prose.map_or_else(
    || Value::Absent(Absence::new(because)),
    |text| Value::text(text.replace('\n', " ")),
  )
}

/// The facts about one package, in the order a reader asks for them.
///
/// Version and description first, because they are what identifies the
/// hit as the right one. Then the four fields this verb exists to spend,
/// programs before outputs because `programs` is the one an operator
/// acts on: `xi install fd` puts `fd` on `PATH` and `xi install
/// fd-find`, had nixpkgs such a thing, would too, and the only way to
/// tell is this row.
fn fields(package: &PackageSearchResult) -> KeyVal {
  KeyVal::new()
    .with(
      "version",
      if package.package_pversion.is_empty() {
        Value::Absent(Absence::new(
          "this package declares no version in its `meta`",
        ))
      } else {
        Value::text(package.package_pversion.as_str())
      },
    )
    .with(
      "description",
      said(
        package.package_description.as_ref(),
        "this package declares no `meta.description`",
      ),
    )
    .with(
      "programs",
      listed(
        &package.package_programs,
        "this package puts no executables on PATH, so installing it adds no \
         command",
      ),
    )
    .with(
      "outputs",
      listed(
        &package.package_outputs,
        "the search backend reported no outputs for this package",
      ),
    )
    .with(
      "default output",
      said(
        package.package_default_output.as_ref(),
        "this package names no default output, so nix installs the first one \
         it declares",
      ),
    )
    .with(
      "licence",
      listed(
        &package.package_license_set,
        "this package declares no `meta.license`, which is the state `xi \
         doctor` reports as a missing field rather than as permission",
      ),
    )
    .with(
      "platforms",
      listed(
        &package.package_platforms,
        "this package declares no `meta.platforms`",
      ),
    )
    .with(
      "homepage",
      listed(
        &package.package_homepage,
        "this package declares no `meta.homepage`",
      ),
    )
    .with(
      "defined at",
      said(
        package.package_position.as_ref(),
        "the search backend recorded no position in nixpkgs for this package",
      ),
    )
}

/// What the reader is getting, counted.
///
/// Three tallies and no severity among them: every one of these is a
/// fact about the package rather than a verdict on it, so they are all
/// [`Outcome::Info`]. A package with no programs is not a FAILING
/// package - a library is the normal case - which is why the count is
/// stated and not warned about.
///
/// The programs count is the one that earns the block. It is the answer
/// to "what does installing this put on my PATH", it is the field the
/// search backend has been fetching and discarding on every query, and
/// it is a number a reader wants before the list of names rather than
/// after it.
fn summary(package: &PackageSearchResult) -> Summary {
  Summary::new(vec![
    Tally::new(
      Outcome::Info,
      package.package_programs.len() as u64,
      "programs",
    ),
    Tally::new(
      Outcome::Info,
      package.package_outputs.len() as u64,
      "outputs",
    ),
    Tally::new(
      Outcome::Info,
      package.package_license_set.len() as u64,
      "licences",
    ),
  ])
}

/// Build the `status.report` view for one package.
///
/// Pure: same value in, same bytes out. Takes no network, no store and
/// no terminal, which is what lets every scenario in
/// `tests/bdd_info_view.rs` run inside `nix flake check`.
#[must_use]
pub fn view(package: &PackageSearchResult) -> View {
  View::report(
    ViewName::StatusReport,
    Report::new()
      .about(Subject::new(
        SubjectKind::Package,
        package.package_attr_name.as_str(),
      ))
      .with(Block::KeyVal(fields(package)))
      .with(Block::Summary(summary(package))),
  )
}
