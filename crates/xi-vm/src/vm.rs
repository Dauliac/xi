//! Top-level `xi vm` dispatch, wired from `crates/xi/src/interface.rs`.
//!
//! # Output, after section 14 of `xi-output-design-system`
//!
//! * **Task 14.2.** `xi_core::style`'s `bold`/`dim` wrappers are gone from
//!   here. They had already been emptied to the identity by the time this crate
//!   was ported, but a call to an emptied wrapper still *states* a styling
//!   decision at a call site, which is the thing section 14 removes. The `NAME`
//!   header is still padded to twenty columns - that is layout, not ink - and
//!   the "No VMs declared" notice is still a sentence, just not a dim one.
//! * **Task 14.4, and 15.3 after it.** Every write goes through [`Sink`], and
//!   [`run`] receives one rather than building it: the 14.4 shape here was a
//!   `run`/`run_to` pair whose first half called `Sink::stdio`, and 15.3
//!   collapsed the pair and threaded the binary's one sink in. A test reads `xi
//!   vm list`/`check`/`status` output back out of a [`Sink::capture`] with no
//!   terminal involved.
//! * **Task 14.5, and the `Icon` port after it.** The glyphs were `Icon`
//!   variants resolved out of `xi_core::glyph`'s single table, which kept
//!   characters out of this file but left the *decisions* in it. `xi vm check`
//!   assembled each verdict out of a glyph, a `: ` delimiter and a severity
//!   word spelled as prose, and hung a failing check's detail off a hand-rolled
//!   `"\n  "` with nothing counting columns. `xi vm status` held an `(Icon,
//!   &str)` pair, so one call site chose the glyph and the word together. Both
//!   are view models now ([`crate::check_view`], [`crate::status_view`]): the
//!   severity word, the glyph it resolves to and the fit of a long detail
//!   belong to the component that measured the surface. No `xi_core::style`
//!   name is left anywhere in this crate.

use std::path::PathBuf;

use color_eyre::Result;
use xi_core::sink::{Sink, Stream};
use xi_view::{Renderer, View};

use crate::{
  args::{
    VmArgs,
    VmBuildArgs,
    VmCheckArgs,
    VmConnectArgs,
    VmStartArgs,
    VmStatusArgs,
    VmStopArgs,
    VmSubcommand,
  },
  build::{self, BuildVariant},
  check_view,
  list_view,
  manifest::{self, Manifest},
  runtime,
  status_view,
};

/// `$XDG_STATE_HOME/xi`, the same state dir `xi-sources` uses, scoped
/// under a `vm/` subdirectory by [`crate::registry`].
#[must_use]
pub fn state_dir() -> PathBuf {
  xi_core::dirs::xdg_state_dir()
}

/// Entry point for `XiCommand::Vm`.
///
/// # Errors
///
/// Returns an error from whichever subcommand ran; see each of
/// [`build`], [`runtime`] and [`manifest`] for specifics.
pub fn run(args: VmArgs, sink: &Sink, renderer: &dyn Renderer) -> Result<()> {
  // `fetch_declared`, not `fetch`: a flake that declares no VMs is an
  // answer, not a failure (SC-ODS-016). `list` renders that answer and
  // exits 0; every other subcommand acts on a named VM, so it says so
  // in words rather than forwarding nix's `does not provide attribute`
  // error naming the internal `xi-vm-manifest` output.
  let declared = manifest::fetch_declared(&args.flake)?;
  let state_dir = state_dir();

  // Only `list` can answer without a manifest. Every other subcommand
  // acts on a named VM, so `declared` is unwrapped per arm rather than
  // once up front: that keeps the list arm free of a manifest it does
  // not need, and leaves no arm over to be `unreachable!`.
  match args.subcommand {
    VmSubcommand::List => {
      list(declared.as_ref(), &args.flake, &state_dir, sink, renderer)
    },
    VmSubcommand::Build(sub) => {
      run_build(&args.flake, &declared_or_bail(declared)?, &sub, sink)
    },
    VmSubcommand::Check(sub) => {
      run_check(
        &args.flake,
        &declared_or_bail(declared)?,
        sub,
        sink,
        renderer,
      )
    },
    VmSubcommand::Start(sub) => {
      run_start(
        &args.flake,
        &declared_or_bail(declared)?,
        &state_dir,
        sub,
        sink,
      )
    },
    VmSubcommand::Stop(sub) => {
      run_stop(&declared_or_bail(declared)?, &state_dir, &sub)
    },
    VmSubcommand::Connect(sub) => {
      run_connect(&declared_or_bail(declared)?, &state_dir, &sub)
    },
    VmSubcommand::Status(sub) => {
      run_status(
        &args.flake,
        &declared_or_bail(declared)?,
        &state_dir,
        &sub,
        sink,
        renderer,
      )
    },
  }
}

/// The manifest, or a refusal stated in the operator's vocabulary.
///
/// The replaced code forwarded nix's `does not provide attribute
/// 'packages.x86_64-linux.xi-vm-manifest'`, which names an internal
/// output the operator never asked for. "Internal spellings MUST NOT
/// reach the screen."
fn declared_or_bail(declared: Option<Manifest>) -> Result<Manifest> {
  declared.ok_or_else(|| {
    color_eyre::eyre::eyre!(
      "this flake declares no VMs, so there is nothing to act on; see \
       `xi.vm.<name>` in docs/guides/develop/vm.md"
    )
  })
}

/// Render the `inventory.list` view for whatever the flake declared.
///
/// `None` is "this flake declares no VMs", which is an answer and exits
/// 0 (SC-ODS-016). It is not the same answer as an empty manifest, and
/// `list_view` says which one it is.
fn list(
  declared: Option<&Manifest>,
  flakeref: &str,
  state_dir: &std::path::Path,
  sink: &Sink,
  renderer: &dyn Renderer,
) -> Result<()> {
  let Some(manifest) = declared else {
    write(
      sink,
      renderer,
      &list_view::view(flakeref, &list_view::Declared::None),
    );
    return Ok(());
  };

  let mut rows = Vec::with_capacity(manifest.len());
  for (name, entry) in manifest {
    let kind = match entry.kind {
      manifest::VmKind::Nixos => "nixos",
      manifest::VmKind::Distro => "distro",
    };
    let running = if entry.kind == manifest::VmKind::Nixos {
      if runtime::status(manifest, state_dir, name)?.running {
        list_view::Running::Yes
      } else {
        list_view::Running::No
      }
    } else {
      list_view::Running::Unknown
    };
    rows.push(list_view::Vm {
      name: name.clone(),
      kind: kind.to_owned(),
      running,
    });
  }

  write(
    sink,
    renderer,
    &list_view::view(flakeref, &list_view::Declared::Some(rows)),
  );
  Ok(())
}

/// Write a rendered view to `sink`, one line at a time.
///
/// The one render site in this file, which is the point: the
/// composition root hands a `&dyn Renderer` down (bead `xi-dqc4`), the
/// `Plain::bare` this used to construct became that argument, and
/// nothing else moved. `xi_vm::vm::run` now receives a renderer
/// alongside its [`Sink`], so no function this crate ships names a
/// concrete one and none can tell which it was given. The one place a
/// concrete renderer is still spelled is `renderer_seam`, which is
/// `#[cfg(test)]` and names two on purpose: it proves the claim by
/// handing this function each in turn and comparing the bytes.
fn write(sink: &Sink, renderer: &dyn Renderer, view: &View) {
  for line in renderer.render_to_string(view).lines() {
    sink.line(Stream::Out, line);
  }
}

/// Resolve `--all`/`<name>` into the set of VM names to act on.
///
/// `name` is returned verbatim even if unknown to `manifest` - the
/// downstream build/runtime call is what reports "no VM named '...'",
/// so the error always comes from one place.
fn require_name<'a>(
  manifest: &'a Manifest,
  name: Option<&'a str>,
  all: bool,
) -> Result<Vec<&'a str>> {
  if all {
    return Ok(manifest.keys().map(String::as_str).collect());
  }
  let name =
    name.ok_or_else(|| color_eyre::eyre::eyre!("pass a VM name, or --all"))?;
  Ok(vec![name])
}

fn run_build(
  flakeref: &str,
  manifest: &Manifest,
  args: &VmBuildArgs,
  sink: &Sink,
) -> Result<()> {
  let names = require_name(manifest, args.name.as_deref(), args.all)?;
  let variant = if args.test {
    BuildVariant::Test
  } else {
    BuildVariant::Dev
  };
  for name in names {
    let entry = manifest.get(name);
    let path = match entry.map(|e| e.kind) {
      Some(manifest::VmKind::Distro) => {
        build::build_distro(flakeref, manifest, name)?
      },
      _ => {
        build::build_one(
          flakeref,
          manifest,
          name,
          variant,
          args.with_bootloader,
        )?
      },
    };
    sink.line(Stream::Out, path.display());

    if xi_core::cache::is_push_configured(&args.cache) {
      let push_result = xi_core::cache::push_to_cache(&args.cache, &path);
      xi_core::cache::enforce_required(&push_result)?;
    }
  }
  Ok(())
}

fn run_check(
  flakeref: &str,
  manifest: &Manifest,
  args: VmCheckArgs,
  sink: &Sink,
  renderer: &dyn Renderer,
) -> Result<()> {
  let outcomes = if args.all {
    build::check_all(flakeref, manifest, args.build_only)?
  } else {
    let name = args
      .name
      .ok_or_else(|| color_eyre::eyre::eyre!("pass a VM name, or --all"))?;
    vec![build::check_one(
      flakeref,
      manifest,
      &name,
      args.build_only,
    )?]
  };

  if args.json {
    let envelope = serde_json::json!({
      "schema_version": 1,
      "status": if outcomes.iter().all(|o| o.status == "ok") { "ok" } else { "failed" },
      "results": outcomes,
    });
    sink.line(Stream::Out, serde_json::to_string_pretty(&envelope)?);
  } else {
    write(sink, renderer, &check_view::view(flakeref, &outcomes));
  }

  // The exit code still comes from the verdicts, not from the view: the
  // `--json` branch has no view at all and must exit the same way. That
  // the two agree is what `bdd_check_view`'s `is_failure` test pins.
  if outcomes.iter().any(|o| o.status != "ok") {
    color_eyre::eyre::bail!("one or more VM checks failed");
  }
  Ok(())
}

fn run_start(
  flakeref: &str,
  manifest: &Manifest,
  state_dir: &std::path::Path,
  args: VmStartArgs,
  sink: &Sink,
) -> Result<()> {
  if args.all {
    let headless_default_for_all = !args.graphical;
    for (name, entry) in manifest {
      if entry.kind != manifest::VmKind::Nixos {
        sink.line(
          Stream::Out,
          format_args!(
            "{name}: skipped (kind = \"distro\" has no --background instance \
             to start under --all)"
          ),
        );
        continue;
      }
      runtime::start(
        flakeref,
        manifest,
        state_dir,
        name,
        args.graphical,
        headless_default_for_all,
        true,
        args.allow_port_fallback,
        args.with_bootloader,
      )?;
    }
    return Ok(());
  }

  let name = args
    .name
    .ok_or_else(|| color_eyre::eyre::eyre!("pass a VM name, or --all"))?;
  runtime::start(
    flakeref,
    manifest,
    state_dir,
    &name,
    args.graphical,
    args.headless,
    args.background,
    args.allow_port_fallback,
    args.with_bootloader,
  )
}

fn run_stop(
  manifest: &Manifest,
  state_dir: &std::path::Path,
  args: &VmStopArgs,
) -> Result<()> {
  let names = require_name(manifest, args.name.as_deref(), args.all)?;
  for name in names {
    runtime::stop(manifest, state_dir, name)?;
  }
  Ok(())
}

fn run_connect(
  manifest: &Manifest,
  state_dir: &std::path::Path,
  args: &VmConnectArgs,
) -> Result<()> {
  runtime::connect(manifest, state_dir, &args.name, args.console)
}

fn run_status(
  flakeref: &str,
  manifest: &Manifest,
  state_dir: &std::path::Path,
  args: &VmStatusArgs,
  sink: &Sink,
  renderer: &dyn Renderer,
) -> Result<()> {
  let names = require_name(manifest, args.name.as_deref(), args.all)?;
  let statuses: Vec<_> = names
    .into_iter()
    .map(|name| runtime::status(manifest, state_dir, name))
    .collect::<Result<_>>()?;

  if args.json {
    let envelope = serde_json::json!({ "schema_version": 1, "vms": statuses });
    sink.line(Stream::Out, serde_json::to_string_pretty(&envelope)?);
  } else {
    write(sink, renderer, &status_view::view(flakeref, &statuses));
  }
  Ok(())
}

/// `xi vm` renders through the renderer it was handed, and through no
/// other.
///
/// Bead `xi-nrwd.2.7`, which swapped one expression in [`write`]: the
/// page is now drawn by `renderer.render_to_string`, where it used to be
/// drawn by a `Plain::bare()` constructed inside the function. Reverting
/// that expression changes no signature and breaks no build, and before
/// this module it left every test in the workspace passing, because the
/// three `bdd_*_view.rs` suites each build their own `Plain::bare()` and
/// none of them enters [`write`] at all. That is the gap bead
/// `xi-nrwd.11` records for the parse-error path, and the same assertion
/// shape `crates/xi-flake/tests/bdd_show_renderer_seam.rs` applies to
/// `xi show`.
///
/// MEASURED, rather than argued, by doing it: with the expression
/// reverted to `Plain::bare().render_to_string(view)` the crate still
/// compiles, `a_styling_renderer_reaches_the_sink_as_escape_bytes` and
/// `the_two_renderers_differ_in_ink_and_in_nothing_else` fail, and the
/// other 50 tests in the crate pass. With it restored all 52 pass.
///
/// # What was measured, from the binary
///
/// `xi vm list --flake path:<dir>` against a flake declaring no VMs,
/// `target/debug/xi` freshly built, stdout and stderr redirected to
/// separate files. Escape (`0x1b`) bytes:
///
/// | environment           | stdout ESC | stderr ESC | stdout bytes |
/// | --------------------- | ---------- | ---------- | ------------ |
/// | default, both piped   |         10 |          0 |          347 |
/// | `NO_COLOR=1`          |          0 |          0 |          272 |
/// | `TERM=dumb`           |          0 |          0 |          272 |
/// | `CLICOLOR_FORCE=1`    |         10 |          0 |          347 |
/// | `TERM` unset entirely |         10 |          0 |          347 |
///
/// **No lever was needed to force the styled path.** A piped stderr
/// still colours, by design: `xi-design-semantic`'s
/// `Capabilities::colour_of` suppresses on `NO_COLOR` and on a dumb
/// terminal and allows otherwise, and its own unit test is named
/// `ci_is_coloured_and_append_only`. So the default row is the honest
/// default rather than a forced one. `TERM` unset is on the table for
/// the same reason: it changes nothing, so neither `isatty` nor `TERM`
/// is what turns the ink on here.
///
/// Stripping SGR from the default stdout gives the `NO_COLOR=1` stdout
/// byte for byte (`cmp` reports no difference), which is what says the
/// suppression removes ink and not content.
///
/// # Why these scenarios do not spawn the binary
///
/// The three environment answers are produced by `xi::live::renderer`,
/// one crate up, and `xi-vm` can name neither it nor the `Line` it
/// builds: the styled renderers live below the facade in
/// `xi-design-component`, which the architecture gate does not let a
/// consumer crate name even for a test. `CARGO_BIN_EXE_xi` is defined
/// only for integration tests of the package that declares the binary,
/// and `cargo nextest run -p xi-vm` does not build that binary at all,
/// so a spawn here would assert against whatever `target/` last held,
/// which is the false green bead `xi-nrwd.2.1.5` demonstrated rather
/// than theorised. `xi vm list` additionally shells out to `nix`, which
/// the sandbox `nix flake check` runs in does not have.
///
/// So this module guards the half that lives in `xi-vm`: that the
/// renderer parameter is the thing that draws the page. The other half,
/// that the `interface.rs` arm hands it `live::renderer()` and not a
/// hardcoded `Plain`, is only observable from the process bytes and
/// belongs in `crates/xi/tests/`, where `xi-nrwd.11` already scopes the
/// same harness.
#[cfg(test)]
#[expect(
  clippy::expect_used,
  reason = "a test must be allowed to insist on the shape it set up"
)]
mod renderer_seam {
  use core::fmt;

  use xi_view::Plain;

  use super::*;

  /// The byte that makes colour observable.
  const ESC: char = '\u{1b}';

  /// A renderer that emits SGR, standing in for `Line`.
  ///
  /// It delegates the words to `Plain` and inks each line, so the only
  /// difference between this renderer's bytes and `Plain`'s is the
  /// escape sequences. That is deliberate: one scenario below subtracts
  /// the ink and asserts the content survived, which a stand-in that
  /// also reworded the page could not support.
  ///
  /// Per line and not once around the page, which is what `Line` does
  /// and also what keeps the subtraction exact: a reset written after
  /// the render's trailing newline becomes a final empty line, which
  /// [`write`] would faithfully forward to the sink as one more
  /// `sink.line`.
  struct Sgr;

  impl Renderer for Sgr {
    fn render(&self, view: &View, out: &mut dyn fmt::Write) -> fmt::Result {
      for line in Plain::bare().render_to_string(view).lines() {
        writeln!(out, "\u{1b}[1m{line}\u{1b}[0m")?;
      }
      Ok(())
    }
  }

  fn escapes(page: &str) -> usize {
    page.chars().filter(|&c| c == ESC).count()
  }

  /// Remove every SGR sequence, leaving the characters a reader sees.
  fn strip_sgr(page: &str) -> String {
    let mut out = String::with_capacity(page.len());
    let mut rest = page;
    while let Some(at) = rest.find(ESC) {
      out.push_str(&rest[..at]);
      match rest[at..].find('m') {
        Some(end) => rest = &rest[at + end + 1..],
        None => return out,
      }
    }
    out.push_str(rest);
    out
  }

  /// Two VMs of the `distro` kind, which is the one shape [`list`] can
  /// render without asking a runtime whether anything is alive.
  ///
  /// `nixos` entries route through `runtime::status`, which reads the
  /// registry under `state_dir`; a scenario about ink has no business
  /// touching the filesystem to get there.
  fn two_declared_vms() -> Manifest {
    manifest::parse(
      r#"{
        "patrick": {
          "kind": "distro",
          "display": "headless",
          "withBootloader": false,
          "sshUser": "xi",
          "ports": [],
          "distro": "debian",
          "version": "13"
        },
        "sandy": {
          "kind": "distro",
          "display": "headless",
          "withBootloader": false,
          "sshUser": "xi",
          "ports": [],
          "distro": "ubuntu",
          "version": "24.04"
        }
      }"#,
    )
    .expect("the fixture manifest parses")
  }

  /// One passing and one failing verdict, so `xi vm check`'s page has
  /// both severities on it.
  fn check_outcomes() -> Vec<build::CheckOutcome> {
    vec![
      build::CheckOutcome {
        name:   "patrick".to_owned(),
        status: "ok",
        reason: None,
        detail: None,
      },
      build::CheckOutcome {
        name:   "sandy".to_owned(),
        status: "failed",
        reason: Some("the check derivation failed".to_owned()),
        detail: Some("assertion failed at line 12".to_owned()),
      },
    ]
  }

  /// One running and one stopped VM, so `xi vm status`'s page has both.
  fn statuses() -> Vec<runtime::Status> {
    vec![
      runtime::Status {
        name:      "patrick".to_owned(),
        running:   true,
        ssh_port:  Some(2222),
        app_ports: Vec::new(),
      },
      runtime::Status {
        name:      "sandy".to_owned(),
        running:   false,
        ssh_port:  None,
        app_ports: Vec::new(),
      },
    ]
  }

  /// Run the real production path and hand back what reached stdout.
  fn list_page(declared: Option<&Manifest>, renderer: &dyn Renderer) -> String {
    let sink = Sink::capture();
    list(
      declared,
      ".",
      std::path::Path::new("/nonexistent-state-dir"),
      &sink,
      renderer,
    )
    .expect("a distro inventory renders without a runtime");
    sink.captured(Stream::Out)
  }

  /// The one render site, reached directly, for the two views whose
  /// production callers ([`run_check`] and [`run_status`]) need a `nix`
  /// build and a live registry to get here.
  fn written(view: &View, renderer: &dyn Renderer) -> String {
    let sink = Sink::capture();
    write(&sink, renderer, view);
    sink.captured(Stream::Out)
  }

  /// Every view this crate renders, as `(name, view)`.
  ///
  /// The two `--json` arms are absent on purpose: they are
  /// `serde_json::to_string_pretty` straight onto the sink and reach no
  /// renderer at all, which is why the swap did not touch them.
  fn surfaces() -> Vec<(&'static str, View)> {
    let declared = list_view::Declared::Some(vec![list_view::Vm {
      name:    "patrick".to_owned(),
      kind:    "distro".to_owned(),
      running: list_view::Running::Unknown,
    }]);
    vec![
      ("list, declared", list_view::view(".", &declared)),
      (
        "list, absent",
        list_view::view(".", &list_view::Declared::None),
      ),
      ("check", check_view::view(".", &check_outcomes())),
      ("status", status_view::view(".", &statuses())),
    ]
  }

  // -------------------------------------------------------------------
  // The fixtures are the shapes that make the seam worth asserting on
  // -------------------------------------------------------------------

  /// Without this, every scenario below could pass on an empty page,
  /// where no renderer has anything to decide.
  #[test]
  fn the_fixtures_really_produce_pages_with_rows_on_them() {
    let declared = two_declared_vms();
    let page = list_page(Some(&declared), &Plain::bare());
    assert!(page.contains("patrick"), "{page}");
    assert!(page.contains("sandy"), "{page}");

    let absent = list_page(None, &Plain::bare());
    assert!(absent.contains("declares no VMs"), "{absent}");

    for (name, view) in surfaces() {
      // The absent inventory is the one surface with no row on it, and
      // it is still a page: a header, an empty inventory and a sentence
      // saying why. Its marker is that sentence.
      let marker = if name == "list, absent" {
        "declares no VMs"
      } else {
        "patrick"
      };
      let rendered = written(&view, &Plain::bare());
      assert!(rendered.contains(marker), "{name}: {rendered}");
      assert!(rendered.lines().count() > 1, "{name}: {rendered}");
    }
  }

  // -------------------------------------------------------------------
  // Requirement: the renderer handed in is the renderer that draws
  // -------------------------------------------------------------------

  /// This is the assertion the revert fails: a [`write`] that builds its
  /// own `Plain::bare()` writes a page with no escape bytes on it,
  /// whatever it was handed.
  #[test]
  fn a_styling_renderer_reaches_the_sink_as_escape_bytes() {
    let declared = two_declared_vms();
    let mut pages = vec![
      (
        "list, declared, through `list`",
        list_page(Some(&declared), &Sgr),
      ),
      ("list, absent, through `list`", list_page(None, &Sgr)),
    ];
    for (name, view) in surfaces() {
      pages.push((name, written(&view, &Sgr)));
    }

    for (surface, page) in pages {
      assert!(
        escapes(&page) > 0,
        "{surface}: the renderer's escape bytes never reached the sink: \
         {page:?}"
      );
    }
  }

  /// The other direction, and the reason one scenario is not enough.
  ///
  /// Asserting only that colour appears would still pass if this crate
  /// had been hardcoded to a styling renderer, or if it decorated the
  /// renderer's bytes on the way to the sink. Both are regressions, in
  /// the direction `NO_COLOR=1` and `TERM=dumb` exist to rule out: an
  /// operator who asked for no ink gets an unstyled renderer from the
  /// composition root, and this crate must not put the ink back.
  #[test]
  fn a_plain_renderer_reaches_the_sink_with_no_escape_bytes() {
    let declared = two_declared_vms();
    let mut pages = vec![
      (
        "list, declared, through `list`",
        list_page(Some(&declared), &Plain::bare()),
      ),
      (
        "list, absent, through `list`",
        list_page(None, &Plain::bare()),
      ),
    ];
    for (name, view) in surfaces() {
      pages.push((name, written(&view, &Plain::bare())));
    }

    for (surface, page) in pages {
      assert_eq!(
        escapes(&page),
        0,
        "{surface}: this crate added ink of its own: {page:?}"
      );
    }
  }

  /// The scenario that says the *whole* page goes through the renderer.
  ///
  /// A `list` that printed the subject header itself and only delegated
  /// the inventory would satisfy both scenarios above and still leave a
  /// surface no renderer could suppress.
  #[test]
  fn the_two_renderers_differ_in_ink_and_in_nothing_else() {
    let declared = two_declared_vms();
    let pairs = [
      (
        "list, declared",
        list_page(Some(&declared), &Sgr),
        list_page(Some(&declared), &Plain::bare()),
      ),
      (
        "list, absent",
        list_page(None, &Sgr),
        list_page(None, &Plain::bare()),
      ),
    ];

    for (surface, styled, plain) in pairs {
      assert!(escapes(&styled) > 0, "{surface}: {styled:?}");
      assert_eq!(
        strip_sgr(&styled),
        plain,
        "{surface}: the two renderers disagree about content, not just ink"
      );
    }
  }

  // -------------------------------------------------------------------
  // Requirement: absence is an empty result, not a failure
  // -------------------------------------------------------------------

  /// SC-ODS-016, for the half of it that is already right.
  ///
  /// `xi vm list` against a flake that declares no VMs answers with a
  /// page and `Ok(())`. Its sibling `xi vm status --all` still routes
  /// through [`declared_or_bail`] and exits 1 on the identical absence,
  /// which is bead `xi-skg2` and is deliberately NOT fixed here.
  /// Measured against `target/debug/xi` at this commit: `xi vm status
  /// --all` on a VM-less flake writes nothing to stdout, one `Error:`
  /// line to stderr, and exits 1. Changing an exit code is a
  /// compatibility call, not a side effect of a rendering port.
  #[test]
  fn an_absent_manifest_is_an_answer_rather_than_an_error() {
    let page = list_page(None, &Plain::bare());
    assert!(page.contains("declares no VMs"), "{page}");

    assert!(
      declared_or_bail(None).is_err(),
      "xi-skg2 is still open; when it closes, this line is what tells you to \
       re-read the bead rather than delete the assertion"
    );
  }

  /// The view model, not the renderer, decides whether a page is a
  /// failure, so neither renderer can turn an answer into one.
  #[test]
  fn neither_renderer_turns_the_empty_inventory_into_a_failure() {
    let view = list_view::view(".", &list_view::Declared::None);
    assert!(
      !view.is_failure(),
      "absence is an answer, and answers exit 0"
    );

    for page in [written(&view, &Sgr), written(&view, &Plain::bare())] {
      assert!(
        !page.contains("xi-vm-manifest"),
        "an internal output name must not reach the screen: {page}"
      );
    }
  }
}
