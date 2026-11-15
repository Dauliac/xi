//! Top-level `xi vm` dispatch, wired from `crates/xi/src/interface.rs`.
//!
//! # Output, after section 14 of `xi-output-design-system`
//!
//! * **Task 14.2.** `xi_core::style`'s `bold`/`dim` wrappers are gone from
//!   here. They had already been emptied to the identity by the time this
//!   crate was ported, but a call to an emptied wrapper still *states* a
//!   styling decision at a call site, which is the thing section 14
//!   removes. The `NAME` header is still padded to twenty columns - that is
//!   layout, not ink - and the "No VMs declared" notice is still a
//!   sentence, just not a dim one.
//! * **Task 14.4.** Every write goes through [`Sink`]. [`run`] keeps its
//!   signature and constructs [`Sink::stdio`]; [`run_to`] holds the body,
//!   so a test can read `xi vm list`/`check`/`status` output back out of a
//!   [`Sink::capture`] with no terminal involved.
//! * **Task 14.5.** The status glyphs are [`Icon`] variants, and
//!   `Icon::glyph` resolves each one out of `xi_core::glyph`'s single
//!   table. No character is typed in this file. `Icon::glyph` is preferred
//!   over the older `Icon::render` because `render` was the *styled*
//!   spelling: it is the identity now, but naming it here would suggest
//!   this file still decides how an icon looks.

use std::path::PathBuf;

use color_eyre::Result;
use serde::Serialize;
use xi_core::{
  sink::{Sink, Stream},
  style::Icon,
};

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
  manifest::{self, Manifest},
  runtime,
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
pub fn run(args: VmArgs) -> Result<()> {
  run_to(args, &Sink::stdio())
}

/// [`run`], writing operator-facing output into `sink`.
///
/// The injectable half of the pair task 14.4 asks for; see this module's
/// own documentation. `Stop` and `Connect` take it without using it:
/// `stop` reports through `tracing` and `connect` hands the terminal to a
/// child process, so neither has a line of its own to place.
///
/// # Errors
///
/// Returns an error from whichever subcommand ran; see each of
/// [`build`], [`runtime`] and [`manifest`] for specifics.
pub fn run_to(args: VmArgs, sink: &Sink) -> Result<()> {
  let manifest = manifest::fetch(&args.flake)?;
  let state_dir = state_dir();

  match args.subcommand {
    VmSubcommand::List => list(&manifest, &state_dir, sink),
    VmSubcommand::Build(sub) => run_build(&args.flake, &manifest, &sub, sink),
    VmSubcommand::Check(sub) => run_check(&args.flake, &manifest, sub, sink),
    VmSubcommand::Start(sub) => {
      run_start(&args.flake, &manifest, &state_dir, sub, sink)
    },
    VmSubcommand::Stop(sub) => run_stop(&manifest, &state_dir, &sub),
    VmSubcommand::Connect(sub) => run_connect(&manifest, &state_dir, &sub),
    VmSubcommand::Status(sub) => run_status(&manifest, &state_dir, &sub, sink),
  }
}

#[derive(Serialize)]
struct ListEntry {
  name:    String,
  kind:    &'static str,
  running: &'static str,
}

fn list(
  manifest: &Manifest,
  state_dir: &std::path::Path,
  sink: &Sink,
) -> Result<()> {
  let mut rows = Vec::with_capacity(manifest.len());
  for (name, entry) in manifest {
    let kind = match entry.kind {
      manifest::VmKind::Nixos => "nixos",
      manifest::VmKind::Distro => "distro",
    };
    let running = if entry.kind == manifest::VmKind::Nixos {
      if runtime::status(manifest, state_dir, name)?.running {
        "running"
      } else {
        "stopped"
      }
    } else {
      "unknown"
    };
    rows.push(ListEntry {
      name: name.clone(),
      kind,
      running,
    });
  }

  if rows.is_empty() {
    sink.line(
      Stream::Out,
      "No VMs declared. See `xi.vm.<name>` in docs/guides/vm.md.",
    );
    return Ok(());
  }

  sink.line(
    Stream::Out,
    format_args!("{:<20} {:<10} {:<10}", "NAME", "KIND", "STATUS"),
  );
  for row in rows {
    let status_icon = match row.running {
      "running" => Icon::Success,
      "stopped" => Icon::Info,
      _ => Icon::Warn,
    };
    sink.line(
      Stream::Out,
      format_args!(
        "{:<20} {:<10} {} {}",
        row.name,
        row.kind,
        status_icon.glyph(),
        row.running
      ),
    );
  }
  Ok(())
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
  }
  Ok(())
}

fn run_check(
  flakeref: &str,
  manifest: &Manifest,
  args: VmCheckArgs,
  sink: &Sink,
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
    for outcome in &outcomes {
      match outcome.reason.as_deref() {
        None => {
          sink.line(
            Stream::Out,
            format_args!("{} {}: ok", Icon::Success.glyph(), outcome.name),
          );
        },
        Some(reason) => {
          sink.line(
            Stream::Out,
            format_args!(
              "{} {}: failed ({reason}){}",
              Icon::Error.glyph(),
              outcome.name,
              outcome
                .detail
                .as_deref()
                .map(|d| format!("\n  {d}"))
                .unwrap_or_default()
            ),
          );
        },
      }
    }
  }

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
            "{name}: skipped (kind = \"distro\" has no --background \
             instance to start under --all)"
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
  manifest: &Manifest,
  state_dir: &std::path::Path,
  args: &VmStatusArgs,
  sink: &Sink,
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
    for status in &statuses {
      let (icon, running) = if status.running {
        (Icon::Success, "running")
      } else {
        (Icon::Info, "stopped")
      };
      sink.line(
        Stream::Out,
        format_args!("{} {}: {running}", icon.glyph(), status.name),
      );
    }
  }
  Ok(())
}
