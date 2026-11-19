//! Tasks 14.2, 14.4 and 14.5 for `xi-search`, plus bead xi-8zsl, as
//! regressions rather than notes in a changelog.
//!
//! Four claims, and each one is asserted twice: once as a property of the
//! bytes a real surface writes or of the manifest, and once as a property
//! of this crate's own sources. The pair is deliberate. The behavioural
//! half says the output is right *today*; the source half says it cannot
//! drift back tomorrow, including down a code path no test happens to
//! reach.
//!
//! * **14.2 - nothing here styles.** `yansi` is gone from the manifest and from
//!   every call site, and so is the raw-SGR vocabulary this crate used to reach
//!   for through `xi_core::style::color`. Output is monochrome on purpose:
//!   `Plain` is the renderer the output architecture specifies first, so this
//!   is the baseline it gets measured against.
//! * **14.4 - one writer.** Every operator-facing byte goes through
//!   [`xi_core::sink::Sink`], which means a test owns the buffer and no
//!   terminal, environment variable or process-wide state is involved. stdout
//!   and stderr stay as distinct as they were.
//! * **14.5 - one glyph table.** This crate types no glyph of its own. The two
//!   it prints are named constants resolved from [`xi_core::glyph`], so the
//!   vocabulary is governed by the table rather than by whoever typed the
//!   character.
//! * **xi-8zsl - nothing here lays text out.** `textwrap` is gone from the
//!   manifest and with it the four `Options::with_termwidth()` calls, which
//!   were four independent reads of the terminal from inside a consumer. Width
//!   is measured once at the composition root; wrapping is a renderer's job,
//!   which the facade says itself on `Note::text`.
//!
//! The counting rules the source scans below reproduce are the ones in
//! `crates/xtask/src/inventory/rules.rs`. The gate there ratchets a number
//! that can be blessed; these scenarios pin this crate at zero and say
//! why. The redundancy is the point.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc
)]

use std::{
  fs,
  path::{Path, PathBuf},
};

use xi_core::{
  glyph,
  sink::{Sink, Stream},
};
use xi_search::args::{
  ChannelArg,
  LimitArg,
  OfflineArgs,
  PlatformsArg,
  SearchArgs,
  SearchDefault,
  SearchMode,
};

/// The four macros that write straight to a process stream, spelled the
/// way `crates/xtask/src/inventory/rules.rs` counts them.
const STREAM_MACROS: &[&str] = &["println!", "eprintln!", "print!", "eprint!"];

/// The styling vocabularies this crate is asserted free of.
///
/// The `yansi` builder methods come from the same list the gate uses; the
/// bare crate names catch a re-import, and `xi_core::style::color` catches
/// the raw-SGR vocabulary the gate explicitly cannot see.
const STYLING_METHODS: &[&str] = &[
  "fg",
  "bg",
  "paint",
  "bold",
  "dim",
  "italic",
  "underline",
  "strike",
  "blink",
  "invert",
  "conceal",
  "primary",
  "fixed",
  "rgb",
  "resetting",
  "linger",
  "mask",
  "whenever",
  "quirk",
  "black",
  "red",
  "green",
  "yellow",
  "blue",
  "magenta",
  "cyan",
  "white",
  "bright_black",
  "bright_red",
  "bright_green",
  "bright_yellow",
  "bright_blue",
  "bright_magenta",
  "bright_cyan",
  "bright_white",
  "on_black",
  "on_red",
  "on_green",
  "on_yellow",
  "on_blue",
  "on_magenta",
  "on_cyan",
  "on_white",
];

/// Crate and module names that would mean a styling decision is being
/// taken here again.
const STYLING_IMPORTS: &[&str] =
  &["yansi", "anstyle", "anstream", "Paint", "style::color"];

/// Crates that lay text out, which is a renderer's job and not a
/// consumer's.
///
/// The same set the architecture gate calls presentation, minus the
/// colour crates the scans above already cover.
const LAYOUT_CRATES: &[&str] = &["textwrap", "unicode-width", "terminal_size"];

/// Spellings that join a name and a version into one string.
///
/// `xi_core::nix_value` is where the joins live - `render_name_version`
/// and `render_entry` both return `name (1.2.3)` with the delimiter
/// chosen in the callee. Naming the module as well as the function is
/// deliberate: a second join added there would be reachable through the
/// same import and this scan would never see it otherwise.
const NAME_VERSION_JOINS: &[&str] =
  &["render_name_version", "render_entry", "nix_value"];

/// Spellings that mean the terminal is being measured in this crate.
///
/// `with_termwidth` is `textwrap`'s; the other two are how the same
/// question gets asked without it.
const WIDTH_READERS: &[&str] =
  &["with_termwidth", "termwidth", "terminal_size", "term_size"];

// ---------------------------------------------------------------------------
// Requirement: this crate's output is capturable without a terminal (14.4)
// ---------------------------------------------------------------------------

/// Scenario: a real search surface writes into a sink the test owns.
///
/// Task 15.6 asks for this shape as the proof the boundary is more than a
/// diagram: assert on the bytes "with no terminal, no environment variable
/// and no global involved". The renderer does not exist yet, so this is
/// the same assertion one layer down - the bytes a surface writes are
/// reachable from a value the test constructed.
///
/// Offline search with no databases is the path used because it is the one
/// operator-facing path in this crate that opens no file and makes no
/// network request. `clap` requires at least one `--db`, so the empty list
/// is reachable only from here; the four lines it prints are the real
/// surface either way.
#[test]
fn the_offline_surface_writes_into_a_sink_a_test_owns() {
  // GIVEN a sink the test owns and an offline search with nothing to search
  let sink = Sink::capture();
  let args = offline_search(Vec::new(), false);

  // WHEN the subcommand runs against that sink
  args.run(&sink).expect("offline search over no databases");

  // THEN the answer is on stdout, line for line
  let out = sink.captured(Stream::Out);
  let lines = out.lines().collect::<Vec<_>>();
  assert_eq!(
    lines.len(),
    4,
    "expected the header, the timing, a separator and the verdict; got {out:?}"
  );
  assert_eq!(lines[0], "Searching 0 offline database(s)...");
  assert!(
    lines[1].starts_with("Took ") && lines[1].ends_with("ms"),
    "the timing line is {:?}",
    lines[1]
  );
  assert_eq!(lines[2], "", "the separator is a blank line");
  assert_eq!(lines[3], "No results found.");

  // AND nothing leaked onto the other stream: a pipe downstream of `xi`
  // reads stdout as the answer, which is why the diagnostics are not here
  assert!(
    sink.captured(Stream::Err).is_empty(),
    "offline search reports no diagnostic; stderr got {:?}",
    sink.captured(Stream::Err)
  );
}

/// Scenario: the bytes carry no escape at all.
///
/// 14.2's half of the same diff, asserted on output rather than on source.
/// Monochrome is checked by looking for `ESC` itself rather than for an
/// SGR introducer, because this path emits no hyperlink either: when a
/// surface here does emit `ESC` it is an OSC-8 link target, which carries
/// a destination rather than an ink.
#[test]
fn nothing_this_crate_writes_carries_an_escape() {
  // GIVEN the same surface, through a sink the test owns
  let sink = Sink::capture();
  offline_search(Vec::new(), false)
    .run(&sink)
    .expect("offline search over no databases");

  // THEN the captured bytes are monochrome
  let out = sink.captured(Stream::Out);
  assert!(
    !out.contains('\u{1b}'),
    "output went monochrome in 14.2, but an escape survived: {out:?}"
  );
}

/// Scenario: the JSON answer is one write on stdout and nothing else.
///
/// The machine-readable surface is what something downstream of `xi` is
/// parsing, so it gets its own scenario: the document is on stdout, by
/// itself, and stderr stays empty.
#[test]
fn the_json_answer_is_alone_on_stdout() {
  // GIVEN an offline search asked for JSON
  let sink = Sink::capture();

  // WHEN it runs
  offline_search(Vec::new(), true)
    .run(&sink)
    .expect("offline search over no databases");

  // THEN stdout holds exactly one JSON document and no prose
  let out = sink.captured(Stream::Out);
  assert!(out.starts_with('{'), "stdout is a JSON document: {out:?}");
  assert!(
    !out.contains("No results found."),
    "the human verdict must not be spliced into the JSON answer: {out:?}"
  );

  // AND stderr is untouched
  assert!(
    sink.captured(Stream::Err).is_empty(),
    "stderr got {:?}",
    sink.captured(Stream::Err)
  );
}

/// Scenario: a resolution failure writes nothing to either stream.
///
/// Stated so the sink cannot quietly become the error channel. A failure
/// here is an `Err` the installed reporter renders; a surface that also
/// printed it would say it twice, once outside the sink.
#[test]
fn a_resolution_failure_writes_to_neither_stream() {
  // GIVEN shorthand search with no query, which cannot resolve a mode
  let sink = Sink::capture();
  let args = SearchArgs {
    limit:          LimitArg { value: 30 },
    channel:        ChannelArg {
      value: "nixos-unstable".to_owned(),
    },
    platforms:      PlatformsArg { value: false },
    json:           false,
    default_search: SearchDefault::Packages,
    mode:           None,
    query:          Vec::new(),
  };

  // WHEN it runs
  let outcome = args.run(&sink);

  // THEN it fails, and neither stream was written to
  assert!(outcome.is_err(), "an empty shorthand query cannot resolve");
  assert!(sink.captured(Stream::Out).is_empty());
  assert!(sink.captured(Stream::Err).is_empty());
}

// ---------------------------------------------------------------------------
// Requirement: the strips are regressions, not one-off cleanups
// ---------------------------------------------------------------------------

/// Scenario: no source file in this crate still calls a print macro.
#[test]
fn this_crate_holds_no_direct_stream_write() {
  let mut offenders = Vec::new();

  for path in rust_sources(&src_root()) {
    for (number, line) in read(&path).lines().enumerate() {
      let code = code_of(line);
      for macro_name in STREAM_MACROS {
        if mentions(code, macro_name) {
          offenders.push(format!(
            "{}:{} {macro_name}",
            path.display(),
            number + 1
          ));
        }
      }
    }
  }

  assert!(
    offenders.is_empty(),
    "task 14.4 routes every stream write through xi_core::sink; {} site(s) \
     still write directly:\n  {}",
    offenders.len(),
    offenders.join("\n  ")
  );
}

/// Scenario: no source file in this crate still takes a styling decision.
///
/// Both vocabularies: the `yansi`/`anstyle` builder methods the gate
/// counts, and the raw-SGR constants out of `xi_core::style::color` that it
/// cannot see. The second one matters more precisely because it is
/// invisible to the ratchet.
#[test]
fn this_crate_no_longer_styles() {
  let mut offenders = Vec::new();

  for path in rust_sources(&src_root()) {
    for (number, line) in read(&path).lines().enumerate() {
      let code = code_of(line);
      let at = format!("{}:{}", path.display(), number + 1);

      for method in STYLING_METHODS {
        if code.contains(&format!(".{method}("))
          || code.contains(&format!("Paint::{method}("))
        {
          offenders.push(format!("{at} .{method}()"));
        }
      }
      for import in STYLING_IMPORTS {
        if code.contains(import) {
          offenders.push(format!("{at} {import}"));
        }
      }
    }
  }

  assert!(
    offenders.is_empty(),
    "task 14.2 takes every styling decision out of this crate; {} site(s) \
     survive:\n  {}",
    offenders.len(),
    offenders.join("\n  ")
  );
}

/// Scenario: the manifest no longer claims this crate styles.
///
/// A dependency a crate merely names is what the gate's manifest classes
/// count, and a crate that still names `yansi` still says it styles even
/// with every call site gone. `[dev-dependencies]` is deliberately not
/// read, for the same reason the gate does not read it.
#[test]
fn the_manifest_names_no_styling_dependency() {
  let manifest = read(&crate_root().join("Cargo.toml"));
  let dependencies = manifest
    .split("[dev-dependencies]")
    .next()
    .expect("a manifest has a first section");

  for crate_name in ["yansi", "anstyle", "anstream"] {
    assert!(
      !dependencies.contains(crate_name),
      "task 14.2 drops {crate_name} from this crate's dependencies; the \
       manifest still names it"
    );
  }
}

// ---------------------------------------------------------------------------
// Requirement: this crate measures no terminal and lays out no text
// ---------------------------------------------------------------------------

/// Scenario: the manifest no longer claims this crate lays out text.
///
/// `textwrap` sat in `[dependencies]` for four call sites, and the
/// architecture gate permits it only to `xi-design-primitive`,
/// `xi-design-semantic`, `xi-design-component` and `xi-live`. Asserted on
/// the manifest rather than only on the call sites for the reason the
/// styling scenario above gives: a crate that still names a presentation
/// dependency still claims to take presentation decisions, even with
/// every use gone. `[dev-dependencies]` is deliberately not read, for the
/// same reason the gate does not read it.
#[test]
fn the_manifest_names_no_layout_dependency() {
  let manifest = read(&crate_root().join("Cargo.toml"));
  let dependencies = manifest
    .split("[dev-dependencies]")
    .next()
    .expect("a manifest has a first section");

  for crate_name in LAYOUT_CRATES {
    assert!(
      !dependencies.contains(crate_name),
      "wrapping belongs to a renderer; the manifest still names {crate_name}"
    );
  }
}

/// Scenario: no source file here measures the terminal.
///
/// The half that matters more than the manifest. Every removed call was
/// `textwrap::wrap(text, Options::with_termwidth())`, and
/// `with_termwidth` is the defect: it reads the terminal *here*, so the
/// crate held four independent answers to a question the composition
/// root is supposed to answer once and pass down. A re-import under
/// another name would pass the manifest scan and fail this one.
#[test]
fn this_crate_measures_no_terminal() {
  let mut offenders = Vec::new();

  for path in rust_sources(&src_root()) {
    for (number, line) in read(&path).lines().enumerate() {
      let code = code_of(line);
      for name in WIDTH_READERS {
        if code.contains(name) {
          offenders.push(format!("{}:{} {name}", path.display(), number + 1));
        }
      }
    }
  }

  assert!(
    offenders.is_empty(),
    "the width is measured once at the composition root and passed down; {} \
     site(s) measure it here:\n  {}",
    offenders.len(),
    offenders.join("\n  ")
  );
}

// ---------------------------------------------------------------------------
// Requirement: this crate joins no two facts into one (bead xi-txm6.8.1b)
// ---------------------------------------------------------------------------

/// Scenario: no source file here joins a name to a version.
///
/// `render::packages::print` opened each hit with
/// `nix_value::render_name_version(&elem.package_attr_name, version)`,
/// which spells `name (1.2.3)`. The parenthesis is a delimiter chosen in
/// a consumer, and the deeper half is that a version is a fact ABOUT the
/// thing named rather than part of its name: once the two are one string
/// no renderer can lay them out, align them or leave one of them out.
/// The version is a row on the hit's `KeyVal` block now, beside its
/// description, so the renderer owns the label column and what sits
/// between a key and its value.
///
/// # Why this claim is asserted once rather than twice
///
/// Every other requirement in this file is pinned both behaviourally and
/// over the sources. This one cannot be: `render` and `types` are
/// private modules, so an integration test can neither construct a
/// `PackageSearchResult` nor call `packages::print`, and that function
/// shells out to `nix eval` through `resolve_nixpkgs_path` before it
/// writes a byte. Widening the crate's public surface to let a test
/// reach in would be a worse trade than stating the gap here.
#[test]
fn no_source_file_joins_a_name_to_a_version() {
  let mut offenders = Vec::new();

  for path in rust_sources(&src_root()) {
    for (number, line) in read(&path).lines().enumerate() {
      let code = code_of(line);
      for name in NAME_VERSION_JOINS {
        if code.contains(name) {
          offenders.push(format!("{}:{} {name}", path.display(), number + 1));
        }
      }
    }
  }

  assert!(
    offenders.is_empty(),
    "a version is a row beside the name, not a string joined to it; {} \
     site(s) join them here:\n  {}",
    offenders.len(),
    offenders.join("\n  ")
  );
}

/// Scenario: this crate types no glyph of its own.
///
/// Counted over the code view with comments stripped, for the same reason
/// the gate counts over its literal view: a non-ASCII character in a
/// comment or in doc prose is not a printed glyph, and a rule that failed
/// on one would forbid writing a readable sentence.
#[test]
fn this_crate_types_no_glyph_of_its_own() {
  let mut offenders = Vec::new();

  for path in rust_sources(&src_root()) {
    for (number, line) in read(&path).lines().enumerate() {
      let code = code_of(line);
      if let Some(character) = code.chars().find(|c| !c.is_ascii()) {
        offenders.push(format!(
          "{}:{} {character:?} (U+{:04X})",
          path.display(),
          number + 1,
          u32::from(character)
        ));
      }
    }
  }

  assert!(
    offenders.is_empty(),
    "task 14.5 resolves every glyph from xi_core::glyph's one table; {} typed \
     character(s) remain:\n  {}",
    offenders.len(),
    offenders.join("\n  ")
  );
}

/// Scenario: the glyphs this crate does print are rows of the one table.
///
/// The other direction of the same completeness question, and the one that
/// gives the previous scenario its meaning: a crate can satisfy "types no
/// glyph" by printing nothing. This asserts the crate still names a
/// vocabulary, and that every name it reaches for is a row - resolved
/// through [`glyph::constant_ident`], so there is no second list to keep
/// in step with the table.
#[test]
fn the_glyphs_it_names_are_governed_by_the_table() {
  let governed = glyph::TABLE
    .iter()
    .map(|row| glyph::constant_ident(row.name))
    .collect::<Vec<_>>();

  let mut referenced = Vec::new();
  for path in rust_sources(&src_root()) {
    for line in read(&path).lines() {
      referenced.extend(glyph_constants(code_of(line)));
    }
  }
  referenced.sort();
  referenced.dedup();

  assert!(
    !referenced.is_empty(),
    "this crate prints a tree stem, so it has to name the table's rows; none \
     were found, which means the glyphs went somewhere the table does not \
     govern"
  );
  for name in &referenced {
    assert!(
      governed.contains(name),
      "glyph::{name} is not a row of xi_core::glyph::TABLE; the table is the \
       vocabulary, so a name it does not carry is not vocabulary"
    );
  }
  assert!(
    referenced.contains(&"TREE_LAST_CHILD".to_owned())
      && referenced.contains(&"RULE".to_owned()),
    "the reachability stem is built from the tree and rule rows; found \
     {referenced:?}"
  );
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// An offline search over `databases`, constructed rather than parsed.
fn offline_search(databases: Vec<PathBuf>, json: bool) -> SearchArgs {
  SearchArgs {
    limit: LimitArg { value: 30 },
    channel: ChannelArg {
      value: "nixos-unstable".to_owned(),
    },
    platforms: PlatformsArg { value: false },
    json,
    default_search: SearchDefault::Packages,
    mode: Some(SearchMode::Offline(OfflineArgs {
      limit: LimitArg { value: 30 },
      databases,
      query: vec!["anything".to_owned()],
    })),
    query: Vec::new(),
  }
}

fn crate_root() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn src_root() -> PathBuf {
  crate_root().join("src")
}

fn read(path: &Path) -> String {
  fs::read_to_string(path)
    .unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// The code half of a source line, with any `//` comment removed.
///
/// Textual, like the equivalent in `xi-core`'s scans: a `//` inside a
/// string literal truncates the line early, which can only ever hide a
/// match, and only on a line that both carries a `//`-bearing literal and
/// offends after it.
fn code_of(line: &str) -> &str {
  line.split_once("//").map_or(line, |(code, _)| code)
}

/// Does `code` invoke `macro_name`, rather than merely containing its
/// letters as part of a longer identifier?
fn mentions(code: &str, macro_name: &str) -> bool {
  let bytes = code.as_bytes();
  let mut from = 0;
  while let Some(rel) = code[from..].find(macro_name) {
    let at = from + rel;
    let prev = at.checked_sub(1).map(|k| bytes[k]);
    if !prev.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_') {
      return true;
    }
    from = at + macro_name.len();
  }
  false
}

/// Every `glyph::SCREAMING_SNAKE` identifier named in `code`.
fn glyph_constants(code: &str) -> Vec<String> {
  const PREFIX: &str = "glyph::";
  let mut found = Vec::new();
  let mut from = 0;
  while let Some(rel) = code[from..].find(PREFIX) {
    let start = from + rel + PREFIX.len();
    let name = code[start..]
      .chars()
      .take_while(|c| c.is_ascii_uppercase() || *c == '_' || c.is_ascii_digit())
      .collect::<String>();
    if !name.is_empty() {
      found.push(name);
    }
    from = start;
  }
  found
}

fn rust_sources(dir: &Path) -> Vec<PathBuf> {
  let mut out = Vec::new();
  if !dir.is_dir() {
    return out;
  }
  let entries = fs::read_dir(dir)
    .unwrap_or_else(|e| panic!("read_dir {}: {e}", dir.display()));
  for entry in entries {
    let path = entry.expect("readable directory entry").path();
    if path.is_dir() {
      out.extend(rust_sources(&path));
    } else if path.extension().is_some_and(|ext| ext == "rs") {
      out.push(path);
    }
  }
  out.sort();
  out
}
