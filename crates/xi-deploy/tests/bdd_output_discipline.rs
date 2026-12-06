//! Tasks 14.2, 14.4 and 14.5 for `xi-deploy`, as regressions rather
//! than a one-off cleanup.
//!
//! Three properties, pinned here so re-introducing any of them fails the
//! build rather than merely nudging `xtask`'s ratchet (which can be
//! blessed):
//!
//! * **14.2 - this crate takes no styling decision.** Every `yansi` call site
//!   in the three deployment backends is gone and `yansi` is gone from the
//!   manifest, so the manifest no longer claims the crate styles. Output is
//!   monochrome **on purpose** for the duration: the `Plain` renderer is the
//!   one the output architecture specifies first, so plain text is the baseline
//!   the later renderers are measured against, not a regression.
//! * **14.4 - the sink is the only writer.** All 29 `println!`s are now
//!   [`xi_core::sink::Sink`] writes. The sink arrives as a parameter in every
//!   case, including across the [`DeployBackend`] trait boundary, so a test
//!   owns the buffer the bytes land in.
//! * **14.5 - the glyph vocabulary is governed.** The arrow and the em dash the
//!   backends printed are now [`xi_core::glyph::TRANSITION`] and
//!   [`xi_core::glyph::ASIDE`], resolved from the one table. No constant is
//!   declared locally: a per-crate constant would recreate exactly the
//!   per-call-site vocabulary task 14.5 exists to end.
//!
//! # Why both a behavioural and a source-scan half
//!
//! The behavioural scenarios prove the seam is real: a [`Sink::capture`]
//! a test constructs receives the bytes, with no terminal, no environment
//! variable and no process-wide state involved. The source-scan scenarios
//! prove it is the *only* seam, which no behavioural test can show -
//! a `println!` added tomorrow in a branch no test reaches would pass
//! every behavioural scenario here.
//!
//! The source scans deliberately carry their own two-line lexer rather
//! than depending on `xtask`: this crate's tests must not depend on the
//! gate that measures them, or a change to the gate could silently
//! disarm them.

#![allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc
)]

use std::{
  collections::BTreeSet,
  fs,
  path::{Path, PathBuf},
};

use color_eyre::Result;
use xi_core::{
  glyph,
  sink::{Sink, Stream},
};
use xi_deploy::{
  args::DeployArgs as BackendArgs,
  backend::DeployBackend,
  decision::{Decision, Facts},
  plan::{self, resolve_plan},
  plan_view,
  push::{
    args::{CopyVia, PushBackend, PushMode},
    engine::{Outcome, RemoteCommand, TargetAddr, Transport},
    reattach,
    receipt,
  },
  target::DeployTarget,
  unified_args::{DeployArgs, DeployScope},
};

/// The four macros that write straight to a process stream, spelled the
/// way `crates/xtask/src/inventory/rules.rs` counts them.
const STREAM_MACROS: &[&str] = &["println!", "eprintln!", "print!", "eprint!"];

/// The `yansi`/`anstyle` builder methods, spelled as a call site:
/// `crates/xtask/src/inventory/rules.rs`'s `STYLING_METHODS`, which is
/// the vocabulary 14.2 removes.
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

/// Crates and types that *are* a styling decision, whichever method is
/// called on them. The gate counts methods; this catches the import that
/// would bring them back.
const STYLING_IMPORTS: &[&str] =
  &["yansi", "anstyle", "anstream", "Paint", "Painted"];

// ---------------------------------------------------------------------------
// Requirement (14.4): a test owns the buffer the bytes land in
// ---------------------------------------------------------------------------

/// Scenario: the resolved plan lands on stdout in a sink the test owns.
///
/// `plan::print_plan` is `xi deploy`'s one unconditional write - the
/// resolved scope, mechanism and destination an operator cannot see any
/// other way. It is the answer the invocation was asked for, so it stays
/// on stdout, and stderr must stay empty: something downstream of `xi`
/// reads one and not the other.
#[test]
fn the_resolved_plan_lands_on_stdout_in_a_sink_a_test_owns() {
  // GIVEN a resolved plan and a capturing sink, with no terminal in
  // sight and nothing process-wide touched
  let plan = a_local_plan();
  let sink = Sink::capture();

  // WHEN the plan is printed
  plan::print_plan(&plan, a_provenance(), &sink);

  // THEN the test reads the bytes back off stdout
  //
  // The spellings are the flag's, not the variant's: task 2.4 moved
  // this surface onto `plan.dry`, where `scope: System` became
  // `scope: system` (matching `--scope system`) and the destination
  // became the verdict, stated first because the rest is moot.
  let out = sink.captured(Stream::Out);
  assert!(
    has_row(&out, "scope", "system"),
    "the plan names its scope; got {out:?}"
  );
  assert!(
    out.contains("would activate this host locally"),
    "the plan states its verdict; got {out:?}"
  );
  assert!(out.ends_with('\n'), "a line write ends the line: {out:?}");

  // AND stderr stayed empty: the plan is an answer, not a diagnostic
  assert_eq!(
    sink.captured(Stream::Err),
    "",
    "the resolved plan belongs on stdout alone"
  );
}

/// Scenario: `--dry` prints the plan and runs no dispatch.
///
/// The one seam `--dry` changes, asserted through the sink rather than
/// through the process's streams, so the assertion does not depend on
/// test ordering.
#[test]
fn a_dry_run_prints_the_plan_through_the_sink_and_dispatches_nothing() {
  // GIVEN `--dry` and a sink the test owns
  let args = parse_deploy_args(&["--dry"]);
  let plan = a_local_plan();
  let sink = Sink::capture();
  let mut dispatched = false;

  // WHEN the preview runs
  plan::run_or_preview(&args, &plan, &sink, || {
    dispatched = true;
    Ok(())
  })
  // A dry run of a plan that *would run* succeeds. A plan that would
  // refuse now exits non-zero (SC-ODS-022), which the fixture below
  // covers; this one activates locally.
  .expect("a dry run of a runnable plan succeeds");

  // THEN the plan was written and the dispatch closure never ran
  assert!(
    has_row(&sink.captured(Stream::Out), "scope", "system"),
    "`--dry`'s whole visible effect is the plan"
  );
  assert!(!dispatched, "`--dry` previews without dispatching");
}

/// Scenario: a reattach listing lands on stdout in a sink the test owns.
///
/// The empty-id path's whole output. Asserted here because it is the one
/// `xi push --reattach` line a downstream reader parses, and because it
/// proves the sink threads all the way through a function that also does
/// filesystem and transport work.
#[test]
fn a_reattach_listing_lands_on_stdout_in_a_sink_a_test_owns() {
  // GIVEN a state dir with no receipts in it and a sink the test owns
  let state_dir = tempfile::tempdir().expect("tempdir");
  let sink = Sink::capture();

  // WHEN the no-id reattach path lists them
  reattach::run("", state_dir.path(), &UnreachableTransport, &sink)
    .expect("an empty listing is not an error");

  // THEN the listing is on stdout, and stderr stayed empty
  assert_eq!(
    sink.captured(Stream::Out),
    "no in-flight push receipts\n",
    "the listing is the answer `--reattach` was asked for"
  );
  assert_eq!(sink.captured(Stream::Err), "");
}

/// Scenario: a receipted reattach listing names its receipt, monochrome.
///
/// The populated half of the same path, which is where the `yansi` ban
/// actually bites: a row is read by an operator *and* by whatever parses
/// `xi push --reattach`, and an escape sequence in it would break the
/// second reader silently.
#[test]
fn a_receipted_listing_is_plain_text_on_stdout() {
  // GIVEN one receipt on disk
  let state_dir = tempfile::tempdir().expect("tempdir");
  let written = receipt::PushReceipt::new(
    &TargetAddr {
      name:     "web1".to_owned(),
      ssh_host: "web1".to_owned(),
      ssh_opts: Vec::new(),
    },
    "xi-push-web1-1",
    xi_core::sources::Scope::System,
  );
  receipt::write(state_dir.path(), "web1-push", &written).expect("write");
  let sink = Sink::capture();

  // WHEN the listing runs against a transport that answers the probe
  reattach::run("", state_dir.path(), &ReachableTransport, &sink)
    .expect("listing one receipt is not an error");

  // THEN the row names the receipt and carries no escape at all
  let out = sink.captured(Stream::Out);
  assert!(
    out.contains("web1-push"),
    "the row names its push id: {out:?}"
  );
  assert!(
    out.contains("reachable"),
    "the probe's answer is in the row"
  );
  assert!(
    !out.contains('\u{1b}'),
    "output went monochrome in 14.2, but an escape survived: {out:?}"
  );
  assert_eq!(sink.captured(Stream::Err), "");
}

/// Scenario: the backend trait boundary carries the sink.
///
/// The three real backends all shell out (to `nix`, to `ssh`, to
/// `colmena`) before their last line, so none can be driven end to end
/// from a test. What *can* be pinned, and is the property 14.4 is
/// actually after, is that [`DeployBackend::deploy`] receives the sink
/// rather than constructing one: a backend added tomorrow cannot reach a
/// process stream without the caller handing it the way there, which is
/// what makes task 15.3's single composition site possible at all.
#[test]
fn a_backend_cannot_reach_a_stream_except_through_the_sink_it_is_given() {
  // GIVEN a backend that writes the same shape the three real ones do,
  // and a sink the test owns
  let sink = Sink::capture();
  let args = parse_backend_args(&["--dry"]);

  // WHEN it deploys
  RecordingBackend
    .deploy(".", &args, &sink)
    .expect("the recording backend never fails");

  // THEN every line is in the test's own buffer
  let out = sink.captured(Stream::Out);
  assert!(
    out.contains("Deploying 1 node(s) via recording"),
    "the banner is in the sink: {out:?}"
  );
  assert!(
    out.contains(glyph::TRANSITION),
    "the plan line's arrow is the table's: {out:?}"
  );
  assert!(
    !out.contains('\u{1b}'),
    "a backend's output is monochrome: {out:?}"
  );
  assert_eq!(sink.captured(Stream::Err), "");
}

// ---------------------------------------------------------------------------
// Requirement (14.5): the glyph vocabulary is the table's, not this crate's
// ---------------------------------------------------------------------------

/// Scenario: the two glyphs this crate prints are the table's rows.
///
/// Not "a constant exists" but "the constant resolves to the row keyed by
/// the meaning the call site intends": [`glyph::row_for_text`] is the
/// reader's own question asked backwards, and it fails if a future edit
/// repoints either constant at a different row.
#[test]
fn the_glyphs_this_crate_prints_are_resolved_from_the_one_table() {
  // GIVEN the two glyphs the deployment backends print
  // WHEN each is looked up by the character it puts on the stream
  // THEN the row it lands on is the meaning the call site intends
  assert_eq!(
    glyph::row_for_text(glyph::TRANSITION).map(|row| row.name),
    Some("transition"),
    "the plan line means `target became hostname`"
  );
  assert_eq!(
    glyph::row_for_text(glyph::ASIDE).map(|row| row.name),
    Some("aside"),
    "`Dry run - nothing deployed` sets the second clause off from the first"
  );

  // AND both fit a surface that aligns by counting characters, which the
  // plan listing does
  for name in ["transition", "aside"] {
    let row = glyph::row(name).expect("a row this crate prints");
    assert!(
      row.width.fits_an_aligned_surface(),
      "{name} is {:?}: two cells under every configuration",
      row.width
    );
  }
}

/// Scenario: no source file in this crate types a glyph.
///
/// The half `glyph::row_for_text` cannot show. A literal typed at a call
/// site is ungoverned whether or not the table happens to contain the
/// same character, which is exactly the defect 14.5 names: "the glyph
/// vocabulary is governed by the table rather than by whoever typed the
/// character."
///
/// Scanned over the *literal* view only: a non-ASCII character in a
/// comment or in doc prose is not a glyph this crate prints, and a rule
/// that failed the build for writing an em dash in a doc comment would
/// be turned off within the week.
#[test]
fn no_source_file_in_this_crate_types_a_glyph() {
  let mut offenders = Vec::new();

  for path in rust_sources(&crate_root().join("src")) {
    let text = read(&path);
    for (number, line) in text.lines().enumerate() {
      for ch in literal_of(line).chars() {
        if !ch.is_ascii() {
          offenders.push(format!(
            "{}:{} U+{:04X} {ch:?}",
            path.display(),
            number + 1,
            u32::from(ch),
          ));
        }
      }
    }
  }

  assert!(
    offenders.is_empty(),
    "task 14.5 names every glyph through xi_core::glyph; {} literal(s) still \
     type one:\n  {}",
    offenders.len(),
    offenders.join("\n  ")
  );
}

/// Scenario: this crate declares no glyph constant of its own.
///
/// A local `const ARROW: &str = ...` would satisfy the scan above while
/// recreating the per-call-site vocabulary 14.5 exists to end, and would
/// be invisible to `xi-core`'s own table checker, which asks its
/// questions about `xi_core::glyph::TABLE`'s rows. So the shape is banned
/// here, in the crate that would be tempted.
#[test]
fn this_crate_declares_no_glyph_constant_of_its_own() {
  let table_rows: BTreeSet<&str> =
    glyph::TABLE.iter().map(|row| row.name).collect();
  assert!(
    table_rows.contains("transition") && table_rows.contains("aside"),
    "the rows this crate relies on are still in the table"
  );

  let mut offenders = Vec::new();
  for path in rust_sources(&crate_root().join("src")) {
    let text = read(&path);
    for (number, line) in text.lines().enumerate() {
      let code = code_of(line);
      let declares_str_const = code.contains("const ") && code.contains("&str");
      let names_a_row = glyph::TABLE
        .iter()
        .any(|row| code.contains(&glyph::constant_ident(row.name)));
      if declares_str_const && names_a_row {
        offenders.push(format!(
          "{}:{} {}",
          path.display(),
          number + 1,
          code.trim()
        ));
      }
    }
  }

  assert!(
    offenders.is_empty(),
    "a glyph constant belongs in xi_core::glyph::TABLE, not in a consuming \
     crate; found:\n  {}",
    offenders.join("\n  ")
  );
}

// ---------------------------------------------------------------------------
// Requirement (14.4): the sink is the only writer, everywhere
// ---------------------------------------------------------------------------

/// Scenario: no source file in this crate still calls a print macro.
///
/// `xtask`'s gate ratchets a count and can be blessed; this pins it at
/// zero for one crate and says why. The redundancy is deliberate.
#[test]
fn this_crate_holds_no_direct_stream_write() {
  let mut offenders = Vec::new();

  for path in rust_sources(&crate_root().join("src")) {
    let text = read(&path);
    for (number, line) in text.lines().enumerate() {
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

/// Scenario: no source file in this crate holds a raw stream handle.
///
/// Stated because `xtask`'s stream class explicitly cannot see it: it
/// counts the four print macros only. A crate that swapped `println!`
/// for `io::stdout().write_all` would make the gate's number fall
/// without routing anything through the sink.
#[test]
fn this_crate_holds_no_raw_stream_handle() {
  const RAW_HANDLES: &[&str] =
    &["io::stdout(", "io::stderr(", "stdout()", "stderr()"];
  let mut offenders = Vec::new();

  for path in rust_sources(&crate_root().join("src")) {
    let text = read(&path);
    for (number, line) in text.lines().enumerate() {
      let code = code_of(line);
      for handle in RAW_HANDLES {
        if code.contains(handle) {
          offenders.push(format!("{}:{} {handle}", path.display(), number + 1));
        }
      }
    }
  }

  assert!(
    offenders.is_empty(),
    "a raw stream handle bypasses the sink and is invisible to the inventory \
     gate; found:\n  {}",
    offenders.join("\n  ")
  );
}

// ---------------------------------------------------------------------------
// Requirement (14.2): this crate takes no styling decision
// ---------------------------------------------------------------------------

/// Scenario: no source file in this crate styles anything.
///
/// Both spellings are caught, because `xtask` counts both: a `.green()`
/// rewritten as `Paint::green(&x)` is the same decision taken in the same
/// place.
#[test]
fn this_crate_takes_no_styling_decision() {
  let mut offenders = Vec::new();

  for path in rust_sources(&crate_root().join("src")) {
    let text = read(&path);
    for (number, line) in text.lines().enumerate() {
      let code = code_of(line);
      for method in STYLING_METHODS {
        if code.contains(&format!(".{method}(")) {
          offenders.push(format!(
            "{}:{} .{method}(",
            path.display(),
            number + 1
          ));
        }
      }
      for import in STYLING_IMPORTS {
        if code.contains(import) {
          offenders.push(format!("{}:{} {import}", path.display(), number + 1));
        }
      }
    }
  }

  assert!(
    offenders.is_empty(),
    "task 14.2 removes every styling call site from this crate; output is \
     monochrome on purpose until a renderer owns the decision (task 15.3). {} \
     site(s) still style:\n  {}",
    offenders.len(),
    offenders.join("\n  ")
  );
}

/// Scenario: the manifest no longer claims this crate styles.
///
/// The last site going is not enough: `xtask`'s manifest classes read
/// what a crate *names*, and a `yansi` left in `[dependencies]` says the
/// crate is still a presentation consumer even once nothing calls it.
#[test]
fn the_manifest_names_no_styling_dependency() {
  let manifest = read(&crate_root().join("Cargo.toml"));

  for dependency in ["yansi", "anstyle", "anstream", "owo-colors", "colored"] {
    assert!(
      !manifest.contains(dependency),
      "{dependency} is still in xi-deploy's manifest, which says the crate \
       styles even though no call site does"
    );
  }
}

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

/// A plan that resolves to local activation, built the way `xi deploy`
/// builds one rather than assembled field by field, so the printed shape
/// Whether `rendered` carries a `label: value` row.
///
/// Matched on the row rather than on `label: value`, because a resolved
/// plan pads its labels to a common column: a single-space assertion
/// would be asserting the padding instead of the fact.
fn has_row(rendered: &str, label: &str, value: &str) -> bool {
  rendered.lines().any(|line| {
    line
      .trim_start()
      .split_once(':')
      .is_some_and(|(found, rest)| {
        found == label && rest.trim().starts_with(value)
      })
  })
}

/// A provenance for the fixtures: every value at its default rung.
///
/// `print_plan` takes one because every resolved row carries the rung
/// that decided it - "a value with no provenance is a value nobody can
/// change" - so there is no call that omits it.
fn a_provenance() -> plan_view::Provenance {
  plan_view::Provenance {
    scope:      plan_view::Source::Default,
    mechanism:  plan_view::Source::HostState,
    backend:    plan_view::Source::Default,
    build_mode: plan_view::Source::Default,
  }
}

/// stays the real one.
fn a_local_plan() -> xi_deploy::plan::DeployPlan {
  let args = parse_deploy_args(&[]);
  let facts = Facts {
    scope_adopted: true,
    ..Facts::default()
  };
  let plan = resolve_plan(&args, &facts, &BTreeSet::new(), DeployScope::System);
  assert!(
    matches!(plan.decision, Decision::ActivateLocal(_)),
    "this fixture is the local-activation shape; got {:?}",
    plan.decision
  );
  plan
}

fn parse_deploy_args(args: &[&str]) -> DeployArgs {
  #[derive(Debug, clap::Parser)]
  struct Cli {
    #[command(flatten)]
    args: DeployArgs,
  }

  <Cli as clap::Parser>::try_parse_from(
    std::iter::once("xi").chain(args.iter().copied()),
  )
  .expect("the fixture's flags parse")
  .args
}

fn parse_backend_args(args: &[&str]) -> BackendArgs {
  #[derive(Debug, clap::Parser)]
  struct Cli {
    #[command(flatten)]
    args: BackendArgs,
  }

  <Cli as clap::Parser>::try_parse_from(
    std::iter::once("xi").chain(args.iter().copied()),
  )
  .expect("the fixture's flags parse")
  .args
}

/// A backend that prints the same shape the three real ones do and
/// shells out to nothing, so the trait boundary's sink can be asserted
/// on without a `nix`, an `ssh` or a `colmena` anywhere near the test.
struct RecordingBackend;

impl DeployBackend for RecordingBackend {
  fn name(&self) -> &'static str {
    "recording"
  }

  fn discover_targets(&self, _flake_ref: &str) -> Result<Vec<DeployTarget>> {
    Ok(vec![DeployTarget {
      name:            "web1".to_owned(),
      hostname:        "web1.example".to_owned(),
      profiles:        Vec::new(),
      ssh_user:        None,
      ssh_opts:        Vec::new(),
      tags:            Vec::new(),
      magic_rollback:  false,
      confirm_timeout: 30,
    }])
  }

  fn deploy(
    &self,
    flake_ref: &str,
    _args: &BackendArgs,
    sink: &Sink,
  ) -> Result<()> {
    let targets = self.discover_targets(flake_ref)?;
    sink.blank(Stream::Out);
    sink.line(
      Stream::Out,
      format_args!("  Deploying {} node(s) via recording", targets.len()),
    );
    for target in &targets {
      sink.line(
        Stream::Out,
        format_args!(
          "    {} {} {}",
          target.name,
          glyph::TRANSITION,
          target.hostname
        ),
      );
    }
    Ok(())
  }
}

/// Answers the reachability probe in the negative and nothing else, for
/// the listing path that makes no probe at all.
struct UnreachableTransport;

/// Answers the reachability probe in the affirmative.
struct ReachableTransport;

macro_rules! stub_transport {
  ($name:ty, $reachable:expr) => {
    impl Transport for $name {
      fn run(
        &self,
        _target: &TargetAddr,
        _cmd: &RemoteCommand,
      ) -> Result<Outcome> {
        if $reachable {
          Ok(Outcome::ok(""))
        } else {
          Ok(Outcome::failed("probe refused"))
        }
      }

      fn copy_closure(
        &self,
        _target: &TargetAddr,
        _store_path: &str,
        _via: CopyVia,
        _retry_attempts: u32,
      ) -> Result<()> {
        unreachable!("the listing path copies nothing")
      }

      fn upload_secret(
        &self,
        _target: &TargetAddr,
        _local: &Path,
        _spec: &xi_core::sources::secrets::SecretSpec,
        _interactive_sudo: bool,
        _retry_attempts: u32,
      ) -> Result<()> {
        unreachable!("the listing path uploads nothing")
      }

      fn sync_dir(
        &self,
        _target: &TargetAddr,
        _local: &Path,
        _remote: &str,
        _excludes: &[&str],
        _delete: bool,
        _retry_attempts: u32,
      ) -> Result<()> {
        unreachable!("the listing path mirrors nothing")
      }
    }
  };
}

stub_transport!(UnreachableTransport, false);
stub_transport!(ReachableTransport, true);

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// The code half of a source line, with any `//` comment removed.
///
/// Textual, like `xi-core`'s equivalent in `bdd_sink_surface.rs`: a `//`
/// inside a string literal truncates the line early, which can only ever
/// hide a match, and only on a line that both carries a `//`-bearing
/// literal and offends after it.
fn code_of(line: &str) -> &str {
  line.split_once("//").map_or(line, |(code, _)| code)
}

/// The literal half of a source line: the bodies of its double-quoted
/// string literals, concatenated.
///
/// Deliberately crude, and deliberately crude in the safe direction. A
/// multi-line literal's continuation lines read as non-literal, and a
/// line whose quotes do not pair reads as having no literal at all - both
/// of which can only miss an offender, never invent one. That is the
/// right bias for a scan whose failure message accuses a specific line.
/// The two glyphs this crate printed were both single-line literals, as
/// `xtask`'s own lexer (which is exact) confirms by reporting the same
/// four sites.
fn literal_of(line: &str) -> String {
  let code = code_of(line);
  let mut out = String::new();
  let mut inside = false;
  let mut escaped = false;
  for ch in code.chars() {
    if escaped {
      escaped = false;
      continue;
    }
    match ch {
      '\\' if inside => escaped = true,
      '"' => inside = !inside,
      _ if inside => out.push(ch),
      _ => {},
    }
  }
  out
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

fn read(path: &Path) -> String {
  fs::read_to_string(path)
    .unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn crate_root() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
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

/// Scenario: the printed plan still names every field it resolved.
///
/// The sink replaced the `println!` and nothing else: the payload is
/// `format_plan`'s, unchanged. Pinned because 14.4's whole promise to
/// the next task is "the next step can replace the payload rather than
/// hunt for the writers", and a payload silently narrowed during the
/// re-plumbing would make that promise worthless.
#[test]
fn the_printed_plan_names_its_backend_and_build_mode() {
  // GIVEN a plan and a sink
  let plan = a_local_plan();
  let sink = Sink::capture();

  // WHEN it is printed
  plan::print_plan(&plan, a_provenance(), &sink);
  let out = sink.captured(Stream::Out);

  // THEN every field of the plan is named in the output, so a reader can
  // see the whole resolution rather than the half that changed.
  //
  // `destination:` is no longer a row: it is the verdict, which leads
  // the block. The other four are rows, each now carrying the rung
  // that decided it.
  for field in ["scope:", "mechanism:", "backend:", "build strategy:"] {
    assert!(out.contains(field), "the plan names {field}; got {out:?}");
  }
  assert!(
    out.contains("would activate this host locally"),
    "the verdict replaces the destination row; got {out:?}"
  );

  // SC-ODS-018: no row is spelled the way Rust spells it.
  for variant in ["System", "SystemManager", "Closure", "FleetMember"] {
    assert!(
      !out.contains(variant),
      "{variant} is a Rust variant name, not a value an operator could type; \
       got {out:?}"
    );
  }
  assert_eq!(
    plan.backend,
    PushBackend::Auto,
    "the fixture leaves the backend unforced"
  );
  assert_eq!(
    plan.build_mode,
    PushMode::Closure,
    "the fixture leaves the build mode at its default"
  );
  // An adopted System scope resolves a mechanism from the scope alone, with
  // no host facts gathered, so this is Some rather than None. The value is
  // pinned rather than merely asserted non-empty because it is the one the
  // measured corpus recorded: crates/xi-view/tests/corpus/deploy-plan.out
  // reads "mechanism: SystemManager" for this same shape.
  assert_eq!(
    plan.mechanism,
    Some(xi_deploy::unified_args::DeployMechanism::SystemManager),
    "an adopted System scope resolves SystemManager; got {:?}",
    plan.mechanism
  );
}
