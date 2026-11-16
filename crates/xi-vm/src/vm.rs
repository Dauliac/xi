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
//! * **Task 14.5.** The status glyphs are [`Icon`] variants, and `Icon::glyph`
//!   resolves each one out of `xi_core::glyph`'s single table. No character is
//!   typed in this file. `Icon::glyph` is preferred over the older
//!   `Icon::render` because `render` was the *styled* spelling: it is the
//!   identity now, but naming it here would suggest this file still decides how
//!   an icon looks.

use std::path::PathBuf;

use color_eyre::Result;
use xi_core::{
  sink::{Sink, Stream},
  style::Icon,
};
use xi_view::{Plain, Renderer as _};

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
  list_view,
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
pub fn run(args: VmArgs, sink: &Sink) -> Result<()> {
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
      list(declared.as_ref(), &args.flake, &state_dir, sink)
    },
    VmSubcommand::Build(sub) => {
      run_build(&args.flake, &declared_or_bail(declared)?, &sub, sink)
    },
    VmSubcommand::Check(sub) => {
      run_check(&args.flake, &declared_or_bail(declared)?, sub, sink)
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
      run_status(&declared_or_bail(declared)?, &state_dir, &sub, sink)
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
       `xi.vm.<name>` in docs/guides/vm.md"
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
) -> Result<()> {
  let Some(manifest) = declared else {
    render(sink, flakeref, &list_view::Declared::None);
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

  render(sink, flakeref, &list_view::Declared::Some(rows));
  Ok(())
}

/// Write the rendered inventory to `sink`.
fn render(sink: &Sink, flakeref: &str, declared: &list_view::Declared) {
  for line in Plain::bare()
    .render_to_string(&list_view::view(flakeref, declared))
    .lines()
  {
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
