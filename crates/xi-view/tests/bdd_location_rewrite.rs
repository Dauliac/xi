//! Task 8.2: the store-path rewrite, and the rule that both paths are
//! always printed.
//!
//! The defect these measure against is counted in the proposal: across
//! the 39 failing corpus captures, **0 print a path an operator can
//! open**. Nix prints the store copy. `e07-throw`'s own capture, vendored
//! beside this file, points at
//! `/nix/store/0rw4…-source/cases/eval/e07-throw.nix:11:7` - a read-only
//! copy of a file sitting in the operator's tree.
//!
//! The scenario names are the specification's, verbatim:
//! `openspec/changes/xi-output-design-system/specs/xi-output-diagnostics`.

#![cfg(feature = "plain")]
#![allow(
  clippy::expect_used,
  clippy::missing_panics_doc,
  clippy::panic,
  clippy::unwrap_used
)]

use std::{fs, path::PathBuf};

use xi_view::{
  Block,
  Frame,
  Listing,
  Location,
  PathKind,
  Plain,
  Renderer as _,
  Report,
  SourceLine,
  StoreRewrite,
  View,
  ViewName,
};

// ---------------------------------------------------------------------
// The corpus, and the guard that keeps it inside the crate
// ---------------------------------------------------------------------

/// The one nix capture these tests measure against.
const NIX_CAPTURE: &str = "nix-e07-throw.txt";

/// The flake root `e07-throw` was evaluated from.
const ROOT: &str = "/home/op/nix-error-dx";

fn corpus_dir() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .join("tests")
    .join("corpus")
}

fn corpus(name: &str) -> String {
  let path = corpus_dir().join(name);
  fs::read_to_string(&path).unwrap_or_else(|e| {
    panic!("corpus capture {} is readable: {e}", path.display())
  })
}

#[test]
fn the_corpus_lives_inside_the_crate() {
  // `lab/` is untracked and outside the nix build's source fileset, so a
  // fixture read from there passes on the laptop that made it and aborts
  // inside `nix flake check` - the very build meant to run it.
  let dir = corpus_dir();
  let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
  assert!(
    dir.starts_with(&manifest),
    "the corpus must live inside the crate: {dir:?}"
  );
  assert!(
    !dir.to_string_lossy().contains(".."),
    "the corpus path must not climb out of the crate: {dir:?}"
  );
  assert!(
    captured_store_path().starts_with("/nix/store/"),
    "the capture must carry the store path this task rewrites"
  );
}

/// The store path `e07-throw` actually printed, read off the capture.
///
/// Read rather than typed: a fixture that restates the input by hand
/// stops measuring the capture the moment the two drift apart.
fn captured_store_path() -> String {
  let capture = corpus(NIX_CAPTURE);
  let at = capture
    .lines()
    .find_map(|line| line.trim().strip_prefix("at ").map(ToOwned::to_owned))
    .expect("the capture names where the throw was raised");
  // `…:11:7:` - the line, the column and nix's trailing colon.
  at.rsplitn(4, ':')
    .nth(3)
    .expect("the location carries a line and a column")
    .to_owned()
}

// ---------------------------------------------------------------------
// A location shows both the path and the store path
// ---------------------------------------------------------------------

#[test]
fn both_never_one() {
  let store = captured_store_path();
  let location = StoreRewrite::local_tree(ROOT).locate(&store, 11, Some(7));

  // The actionable path: what the operator opens.
  assert_eq!(location.path().kind(), &PathKind::Worktree);
  assert_eq!(location.path().path(), "cases/eval/e07-throw.nix");
  assert_eq!(location.line(), 11);
  assert_eq!(location.column(), Some(7));

  // And the store path, in the same value. Not beside it, not optional
  // at the call site, not recomputed by whoever renders it.
  assert_eq!(
    location.store().map(xi_view::PathRef::path),
    Some(store.as_str()),
    "the rewrite must keep what it rewrote from"
  );
  assert_eq!(
    location.store().map(|p| p.kind().clone()),
    Some(PathKind::Store)
  );
}

#[test]
fn both_never_one_reaches_the_rendering() {
  // The pair is worth nothing if it dies between the model and the
  // screen, so the same assertion is made over bytes.
  let store = captured_store_path();
  let rendered =
    render(StoreRewrite::local_tree(ROOT).locate(&store, 11, Some(7)));
  assert!(
    rendered.contains("--> ./cases/eval/e07-throw.nix:11:7"),
    "the openable path is the headline:\n{rendered}"
  );
  assert!(
    rendered.contains(&format!("::: {store}")),
    "the store path is printed beneath it:\n{rendered}"
  );
}

#[test]
fn omission_is_not_deferrable_to_a_verbosity_flag() {
  // `locate` takes no verbosity, `store()` has no companion setter and
  // the renderer reads no flag: there is nowhere for "print it only if
  // they asked" to live. An operator cannot ask for a flag once the
  // build has already failed.
  let store = captured_store_path();
  let quiet = render(StoreRewrite::local_tree(ROOT).locate(&store, 11, None));
  assert!(quiet.contains(&format!("::: {store}")), "{quiet}");
}

#[test]
fn a_location_with_no_store_identity_is_not_given_one() {
  // A span of argv, and a file xi read from the filesystem itself: the
  // spec's two examples. Neither constructor has a parameter a store
  // path could enter through.
  let argv = Location::in_argv("xi buidl", Some(4));
  assert!(argv.store().is_none());
  assert_eq!(argv.path().kind(), &PathKind::Argv);
  assert!(
    !render(argv).contains(":::"),
    "argv has no store copy to name"
  );

  let config = Location::on_disk(".xi.toml", 3, None);
  assert!(config.store().is_none());
  assert!(
    !render(config).contains("/nix/store/"),
    "a file xi opened itself has no store identity to invent"
  );
}

#[test]
fn an_unrewritable_store_path_is_not_printed_twice() {
  // A `github:` flakeref fetched somebody else's tree: the store copy
  // is the only copy here, so it *is* the location. Repeating it under
  // `:::` would print one fact twice, which is the three-times defect
  // in miniature.
  let store = captured_store_path();
  let location = StoreRewrite::fetched().locate(&store, 11, Some(7));
  assert_eq!(location.path().kind(), &PathKind::Store);
  assert!(location.store().is_none());

  let rendered = render(location);
  assert_eq!(
    rendered.matches(store.as_str()).count(),
    1,
    "the store path appears once, not twice:\n{rendered}"
  );
}

#[test]
fn a_store_path_never_loses_its_identity() {
  // The property behind "both, never one", over every shape `locate`
  // accepts: a store path that went in is still nameable on the way
  // out, either as the location itself or as the store path beneath it.
  let store = captured_store_path();
  let entry = store.split('/').take(4).collect::<Vec<_>>().join("/");
  for rewrite in [StoreRewrite::local_tree(ROOT), StoreRewrite::fetched()] {
    for path in [store.as_str(), entry.as_str()] {
      let located = rewrite.locate(path, 1, None);
      let named = located.store().map_or_else(
        || located.path().path().to_owned(),
        |store| store.path().to_owned(),
      );
      assert_eq!(named, path, "{rewrite:?} dropped the store path for {path}");
      assert!(
        located.store().is_some() || *located.path().kind() == PathKind::Store,
        "{rewrite:?} rewrote {path} away from the store without keeping it"
      );
    }
  }
}

// ---------------------------------------------------------------------
// Which flakeref form resolved, before anything is rewritten
// ---------------------------------------------------------------------

#[test]
fn the_store_entry_itself_has_no_subpath_to_rewrite() {
  // `/nix/store/<entry>` with nothing after it names the entry, not a
  // file inside a copied tree. Joining it to the root would invent
  // `<root>` as the answer, which is a different file entirely.
  let entry = "/nix/store/0rw4gdh428adakpd9lj18b7jcpx7cq3n-source";
  let located = StoreRewrite::local_tree(ROOT).locate(entry, 1, None);
  assert_eq!(located.path().kind(), &PathKind::Store);
  assert_eq!(located.path().path(), entry);
}

#[test]
fn a_path_nix_already_reported_as_real_is_left_alone() {
  // ANALYSIS F1: with `git+file:` the paths nix prints are real. The
  // rewrite must pass those through rather than mangle them, and spell
  // them relative to the root when they are inside it.
  let rewrite = StoreRewrite::local_tree(ROOT);
  let inside =
    rewrite.locate(&format!("{ROOT}/cases/eval/e07-throw.nix"), 11, Some(7));
  assert_eq!(inside.path().kind(), &PathKind::Worktree);
  assert_eq!(inside.path().path(), "cases/eval/e07-throw.nix");
  assert!(
    inside.store().is_none(),
    "nix named no store copy, and one computed from the root would be \
     invented rather than reported"
  );
}

#[test]
fn a_neighbouring_directory_is_not_inside_the_root() {
  // `/home/op/nix-error-dx-old` shares a textual prefix with the root
  // and is a different tree. A prefix match with no separator would
  // report `old/flake.nix` as living inside it.
  let outside = StoreRewrite::local_tree(ROOT).locate(
    "/home/op/nix-error-dx-old/flake.nix",
    1,
    None,
  );
  assert_eq!(outside.path().path(), "/home/op/nix-error-dx-old/flake.nix");
}

#[test]
fn an_absolute_path_is_not_spelled_relative_to_nowhere() {
  // `./` claims "relative to where you are standing". An absolute path
  // is not, and `.//home/op/...` opens nothing.
  let rendered = render(Location::on_disk("/etc/nix/nix.conf", 4, None));
  assert!(
    rendered.contains("--> /etc/nix/nix.conf:4"),
    "an absolute path keeps its own spelling:\n{rendered}"
  );
  assert!(!rendered.contains(".//"), "{rendered}");
}

#[test]
fn a_store_path_cannot_be_smuggled_past_the_rewrite() {
  // The door the always-both rule would otherwise leave open: not
  // calling the rewrite at all. `on_disk` is for files xi opened
  // itself, and a store path handed to it stays a store path rather
  // than being spelled as the operator's own file with the identity
  // that survives a rebuild quietly gone.
  let store = captured_store_path();
  let smuggled = Location::on_disk(&store, 11, Some(7));
  assert_eq!(
    smuggled.path().kind(),
    &PathKind::Store,
    "a store path spelled as the operator's own file"
  );
  let rendered = render(smuggled);
  assert!(!rendered.contains("--> ./nix/store"), "{rendered}");
  assert!(rendered.contains(&format!("--> {store}")), "{rendered}");
}

#[test]
fn a_root_that_answers_for_nothing_rewrites_nothing() {
  // An empty root is a prefix of every absolute path, so a rewrite that
  // took it at its word would join `cases/eval/e07-throw.nix` onto
  // nothing and call the result a file the operator can open.
  let store = captured_store_path();
  for root in ["", "relative/root", "/"] {
    let located = StoreRewrite::local_tree(root).locate(&store, 11, None);
    assert_eq!(
      located.path().kind(),
      &PathKind::Store,
      "root {root:?} answered for a store copy it cannot reach"
    );
    assert_eq!(
      StoreRewrite::local_tree(root),
      StoreRewrite::fetched(),
      "root {root:?} is no root at all"
    );
  }
}

// ---------------------------------------------------------------------
// The link is a path, not a spelling
// ---------------------------------------------------------------------

#[test]
fn a_relative_path_yields_no_link() {
  // A `file://` built from the printed spelling resolves against
  // whatever working directory the terminal emulator happens to hold.
  // The rewrite knows the root, so where it rewrote, it can answer.
  let store = captured_store_path();
  let rewritten = StoreRewrite::local_tree(ROOT).locate(&store, 11, Some(7));
  assert_eq!(
    rewritten.open_uri().as_deref(),
    Some("file:///home/op/nix-error-dx/cases/eval/e07-throw.nix"),
    "the link is the absolute path, not the printed `./` spelling"
  );

  assert_eq!(
    Location::on_disk("cases/eval/e07-throw.nix", 11, None).open_uri(),
    None,
    "a relative path with no root to resolve it against gets no link"
  );
  assert_eq!(Location::in_argv("xi buidl", None).open_uri(), None);
}

// ---------------------------------------------------------------------
// A path from an input keeps the copy it was read from
// ---------------------------------------------------------------------

#[test]
fn a_path_from_an_input_keeps_its_store_copy() {
  // An input's store copy is the only copy on this machine, which is
  // exactly why it is worth printing. The path inside the input is
  // derived from the store path, so the two cannot disagree.
  let located = Location::in_input(
    "nixpkgs",
    "/nix/store/1111111111111111111111111111111z-source/lib/trivial.nix",
    42,
    None,
  );
  assert_eq!(located.path().kind(), &PathKind::Input {
    input: "nixpkgs".to_owned(),
  });
  assert_eq!(located.path().path(), "lib/trivial.nix");
  assert!(located.store().is_some());

  let rendered = render(located);
  assert!(
    rendered.contains("--> nixpkgs:/lib/trivial.nix:42"),
    "{rendered}"
  );
  assert!(!rendered.contains("./nixpkgs"), "{rendered}");
}

// ---------------------------------------------------------------------
// Rendering helper
// ---------------------------------------------------------------------

/// One location, through the frame that prints it.
fn render(location: Location) -> String {
  let frame = Frame {
    location,
    lines: Listing::all(vec![SourceLine {
      number: 11,
      text:   "      throw \"unsupported URL scheme\";".to_owned(),
    }]),
    span: None,
    notes: Vec::new(),
  };
  Plain::new().render_to_string(&View::report(
    ViewName::StatusReport,
    Report::new().with(Block::Frame(frame)),
  ))
}
