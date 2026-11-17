//! What the session injected, and where it put it.
//!
//! Task 11.3 of `openspec/changes/xi-output-design-system/tasks.md`,
//! bead `xi-l5pq.12.3`. The requirement is in the `xi-output-debug`
//! delta:
//!
//! > The session MUST list every tool, dev shell and path change it
//! > injected. A debug environment that cannot be characterised is not
//! > a debug environment.
//!
//! Test names are the scenario sentences, verbatim.

#![allow(
  clippy::expect_used,
  clippy::missing_panics_doc,
  clippy::panic,
  clippy::unwrap_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]

use xi_debug::{
  Cursor,
  DebugConfig,
  Fidelity,
  Injection,
  Injections,
  PathMode,
  Session,
};
use xi_view::{Failure, Layer, PathRef, Plain, Renderer, View};

fn derivation() -> PathRef {
  PathRef::store("/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-hello-2.12.drv")
}

/// The build's own path: coreutils, which is where `ls` comes from in
/// every stdenv build.
fn build_path() -> Vec<PathRef> {
  vec![
    PathRef::store("/nix/store/11111111111111111111111111111111-coreutils/bin"),
    PathRef::store("/nix/store/22222222222222222222222222222222-gnumake/bin"),
  ]
}

fn tool(name: &str, hash: &str) -> Injection {
  Injection::tool(
    name,
    PathRef::store(format!("/nix/store/{hash}-{name}/bin")),
  )
}

fn session(injections: Injections, mode: PathMode) -> Session {
  Session::over(
    Cursor::on(derivation()),
    Failure::rejected(Layer::Build, "builder for hello-2.12 exited 1"),
    vec!["error: nope".to_owned()],
    Fidelity::Gone,
    DebugConfig {
      path_mode: mode,
      ..DebugConfig::default()
    },
  )
  .injecting(injections)
  .over_build_path(build_path())
}

fn rendered(view: &View) -> String {
  Plain::new().render_to_string(view)
}

/// The value of the `key:` row of a rendered record.
///
/// A reader rather than a `contains`, because `KeyVal` pads its keys to
/// a common column, so the gap between `key:` and its value is however
/// wide the widest key on the page happened to be. A test that matched
/// `"path mode: augmented"` literally would pass today and fail the
/// first time a longer key is added beside it, which is a test that
/// fails for a reason nobody wrote it for.
fn row<'a>(page: &'a str, key: &str) -> Option<&'a str> {
  page.lines().find_map(|line| {
    line
      .trim_start()
      .strip_prefix(key)?
      .strip_prefix(':')
      .map(str::trim)
  })
}

// ---------------------------------------------------------------------
// Requirement: everything injected is listed
// ---------------------------------------------------------------------

#[test]
fn injected_tools_are_enumerated() {
  // GIVEN a session with debug tools and a dev shell merged in
  let injections = Injections::new()
    .with(tool("gdb", "33333333333333333333333333333333"))
    .with(tool("strace", "44444444444444444444444444444444"))
    .with(tool("ltrace", "55555555555555555555555555555555"))
    .with(Injection::dev_shell(
      ".#default",
      PathRef::store(
        "/nix/store/66666666666666666666666666666666-devshell/bin",
      ),
    ));

  // WHEN it starts
  let page =
    rendered(&session(injections.clone(), PathMode::Augmented).state());

  // THEN every injection is listed, by what it is and where it came
  // from, so the operator knows how the environment differs from the
  // build's own.
  assert_eq!(injections.len(), 4);
  for injection in injections.entries() {
    assert!(page.contains(&injection.label()), "{page}");
    assert!(page.contains(&injection.from().spelled()), "{page}");
  }

  // AND the dev shell is listed as a dev shell rather than as a tool,
  // because "optionally a dev shell merged in" is a different fact
  // about the environment and reads differently.
  assert!(page.contains("injected dev shell .#default"), "{page}");
  assert!(page.contains("injected tool gdb"), "{page}");

  // AND the path mode is stated, because it is what decides whether
  // the rows above are on the path or only on disk.
  assert_eq!(row(&page, "path mode"), Some("augmented"), "{page}");
}

#[test]
fn the_listing_has_no_cap_anywhere_near_it() {
  // The sharpest form of "every injection is listed". Every other list
  // this crate shows is bounded, and a `Listing` here would quietly
  // make the environment uncharacterisable, which is the thing the
  // requirement forbids.
  let mut injections = Injections::new();
  for n in 0..64 {
    injections = injections.with(tool(
      &format!("tool{n}"),
      &format!("{n:032}").replace(' ', "0"),
    ));
  }
  let page =
    rendered(&session(injections.clone(), PathMode::Augmented).state());

  assert_eq!(injections.len(), 64);
  for injection in injections.entries() {
    assert!(
      page.contains(&injection.label()),
      "{} missing",
      injection.name()
    );
  }
  // AND nothing on the page says anything was left out. The needle is
  // the elision's own rendering, `... N more (reason)`, rather than a
  // loose word: `more` on its own matches prose, and a test that can
  // be tripped by a warning's wording is a test about the wording.
  for elision in ["... ", " more ("] {
    assert!(
      !page.contains(elision),
      "the listing elided something:\n{page}"
    );
  }
}

#[test]
fn a_session_that_injected_nothing_lists_nothing() {
  // The positive control for the two above. A `state()` that printed a
  // fixed set of rows, or that always said "injected tool gdb", would
  // satisfy both of them and be wrong.
  let page = rendered(&session(Injections::new(), PathMode::Augmented).state());
  assert!(!page.contains("injected"), "{page}");
  assert_eq!(row(&page, "path mode"), Some("augmented"), "{page}");
}

// ---------------------------------------------------------------------
// Requirement: injection never changes the output hash
// ---------------------------------------------------------------------

#[test]
fn injection_never_changes_the_output_hash() {
  // GIVEN debug tools added to a session
  let bare = session(Injections::new(), PathMode::Augmented);
  let injections = Injections::new()
    .with(tool("gdb", "33333333333333333333333333333333"))
    .with(Injection::dev_shell(
      ".#default",
      PathRef::store(
        "/nix/store/66666666666666666666666666666666-devshell/bin",
      ),
    ));
  let injected = session(injections, PathMode::Augmented);

  // WHEN they are injected
  // THEN they enter the shell only, never the derivation. The store
  // path of a `.drv` *is* its hash, so a derivation whose path is
  // byte-identical is a derivation whose output hash is unchanged.
  assert_eq!(bare.derivation(), injected.derivation());
  assert_eq!(bare.derivation(), &derivation());
  assert_eq!(bare.cursor(), injected.cursor());

  // AND nothing else about the build moved either: the recap is the
  // same failure, cut the same way.
  assert_eq!(bare.recap(), injected.recap());

  // AND the control, because every assertion above is an equality and
  // a `Session` that ignored its injections entirely would satisfy all
  // of them: the shell did change.
  assert_ne!(bare.shell_path(), injected.shell_path());
  assert_eq!(injected.injections().len(), 2);
}

#[test]
fn the_path_is_assembled_without_being_handed_a_derivation() {
  // The signature half of the claim above, stated where a reader will
  // look for it. `Injections::path` takes a mode and the build's own
  // path entries. A derivation is not among them, so no edit to its
  // body can reach one; and a list of path entries is not a derivation
  // either, having no inputs, no outputs and no hash.
  let injections =
    Injections::new().with(tool("gdb", "33333333333333333333333333333333"));
  let path = injections.path(PathMode::Augmented, build_path());

  assert_eq!(path.entries().len(), build_path().len() + 1);
  for entry in path.entries() {
    assert_ne!(entry, &derivation(), "a derivation reached the path");
    assert!(!entry.spelled().contains(".drv"), "{entry:?}");
  }
}

// ---------------------------------------------------------------------
// Requirement: extra tools are appended, never prepended
// ---------------------------------------------------------------------

#[test]
fn extra_tools_are_appended_never_prepended() {
  // GIVEN a session in its augmented path mode, injecting a tool whose
  // name collides with one the build itself relies on
  let shadow = Injection::tool(
    "coreutils",
    PathRef::store("/nix/store/77777777777777777777777777777777-busybox/bin"),
  );
  let injections = Injections::new().with(shadow.clone());

  // WHEN the path is assembled
  let path = session(injections, PathMode::Augmented).shell_path();

  // THEN debug tools are appended: the build's own entries come first,
  // in their own order, and the injected ones come after.
  assert_eq!(path.builds_own(), build_path().as_slice());
  assert_eq!(path.injected(), [shadow.from().clone()].as_slice());
  assert_eq!(
    path.entries().first(),
    build_path().first(),
    "the build's own copy is no longer first"
  );

  // AND so a tool the build itself relies on is never shadowed: every
  // build entry resolves before every injected one.
  let own = path.builds_own().len();
  for (at, entry) in path.entries().iter().enumerate() {
    let is_injected = at >= own;
    assert_eq!(
      is_injected,
      path.injected().contains(entry),
      "entry {at} is on the wrong side of the split: {entry:?}"
    );
  }

  // AND the control: something was actually appended. "Never shadowed"
  // is also true of a path that dropped the debug tools entirely, so
  // the assertions above are worth nothing without this one.
  assert!(!path.injected().is_empty());
  assert!(path.spelled().ends_with(&shadow.from().spelled()));
}

#[test]
fn the_build_mode_puts_nothing_on_the_path_and_still_lists_it() {
  // The second control, and the reason the mode is not a boolean read
  // as "inject or not": in `build` mode the tools are still injected
  // and still listed, they are simply not on the path. A mode that
  // dropped them from the listing would make the two modes two
  // different vocabularies.
  let injections =
    Injections::new().with(tool("gdb", "33333333333333333333333333333333"));
  let built = session(injections.clone(), PathMode::Build);
  let path = built.shell_path();

  assert_eq!(path.entries(), build_path().as_slice());
  assert!(path.injected().is_empty());
  assert_eq!(path.builds_own(), build_path().as_slice());

  let page = rendered(&built.state());
  assert_eq!(row(&page, "path mode"), Some("build"), "{page}");
  assert!(page.contains("injected tool gdb"), "{page}");
  assert!(
    page.contains(&injections.entries()[0].from().spelled()),
    "the tool is unreachable and unlisted:\n{page}"
  );
}

#[test]
fn a_mode_is_a_name_and_an_unknown_one_is_an_error() {
  // The mode is typed as a name rather than a boolean because a third
  // one is plausible: a boolean would have to be replaced to admit it,
  // and replacing a configuration key breaks every file that set it.
  for mode in PathMode::ALL {
    assert_eq!(PathMode::of_key(mode.key()), Ok(mode));
    assert_eq!(mode.to_string(), mode.key());
  }
  assert!(
    PathMode::ALL.len() >= 2,
    "a name with one value is a constant"
  );

  let wrong = PathMode::of_key("true").expect_err("`true` is not a mode");
  assert_eq!(wrong.offending, "true");
  let sentence = wrong.to_string();
  assert!(sentence.contains("true"), "{sentence}");
  for mode in PathMode::ALL {
    assert!(sentence.contains(mode.key()), "{sentence}");
  }
}
