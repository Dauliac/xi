use std::time::Instant;

use color_eyre::{Result, eyre::bail};
use nix_command::{CommandKind, NixCommand};
use tracing::{debug, info};
use xi_core::sink::{Sink, Stream};
use xi_view::{Renderer, View};

use crate::{
  args::LibArgs,
  ensure_flake_locked,
  flake_lib_view::{self, Attrs},
  resolve_local_flake_dir,
  show::DISCOVER_ATTRS_NIX,
};

// ---------------------------------------------------------------------------
// Counting
// ---------------------------------------------------------------------------

/// Count all leaf attrs in a discovered JSON tree recursively.
pub fn count_lib_attrs(value: &serde_json::Value) -> usize {
  if let serde_json::Value::Object(obj) = value {
    obj.values().map(count_lib_attrs).sum()
  } else {
    1
  }
}

// ---------------------------------------------------------------------------
// Discovery
// ---------------------------------------------------------------------------

/// Discover `lib` attrs using `nix eval <flake>#lib --apply <expr> --json`.
///
/// Returns `None` if the flake has no `lib` output.
pub fn discover_lib(flake_ref: &str) -> Option<serde_json::Value> {
  let attr = format!("{flake_ref}#lib");

  debug!(attr, "Discovering lib attributes");

  let cmd = NixCommand::new(CommandKind::Eval)
    .arg(&attr)
    .arg("--apply")
    .arg(DISCOVER_ATTRS_NIX)
    .arg("--json");

  let output = cmd.output().ok()?;
  if !output.status.success() {
    debug!(
      attr,
      stderr = %String::from_utf8_lossy(&output.stderr),
      "nix eval failed for lib, likely no lib output"
    );
    return None;
  }

  let value: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;

  if value.is_null() {
    return None;
  }

  Some(value)
}

// ---------------------------------------------------------------------------
// The walk
// ---------------------------------------------------------------------------

/// Collect every leaf of a discovered lib tree as a dotted path.
///
/// Pure: no sink, no terminal, no nix. The whole of `xi lib`'s walk is
/// reachable from a test through this one function, which is the shape
/// [`show::collect_outputs`](crate::show::collect_outputs) took in the
/// sibling port.
///
/// Replaces `render_lib_tree`, which walked and printed in one pass and
/// chose its own indent - two spaces per level, typed here. Monochrome
/// since task 14.2, and now unstyled for good: a renderer owns the
/// nesting mark as it owns the ink.
///
/// # Why the count still agrees with [`count_lib_attrs`]
///
/// A leaf is any value that is not an object, which is exactly what
/// `count_lib_attrs` counts as one. [`DISCOVER_ATTRS_NIX`] only ever
/// answers with `null` or a nested attribute set, so in practice the two
/// definitions coincide; spelling it "not an object" rather than "is
/// null" keeps them agreeing if that expression ever widens. An empty
/// attribute set contributes nothing to either.
#[must_use]
pub fn collect_lib_attrs(value: &serde_json::Value) -> Attrs {
  let mut paths = Vec::new();
  if let Some(obj) = value.as_object() {
    walk_lib_attrs(obj, "", &mut paths);
  }
  Attrs { paths }
}

/// Append every leaf under `obj`, prefixed with the path that reached it.
fn walk_lib_attrs(
  obj: &serde_json::Map<String, serde_json::Value>,
  prefix: &str,
  out: &mut Vec<String>,
) {
  for (name, value) in obj {
    let path = if prefix.is_empty() {
      name.clone()
    } else {
      format!("{prefix}.{name}")
    };
    match value.as_object() {
      Some(child) => walk_lib_attrs(child, &path, out),
      None => out.push(path),
    }
  }
}

/// Write a rendered view to the sink, one line at a time.
///
/// The same three lines `show::render_flake_outputs` and
/// `DoctorArgs::run` each hold. Recorded on bead xi-nrwd.2.1.4 as a
/// candidate for the facade rather than widened here: it would remove a
/// repetition and not a formatting decision, so it does not buy what the
/// other facade additions in this change bought.
fn emit(sink: &Sink, renderer: &dyn Renderer, view: &View) {
  for line in renderer.render_to_string(view).lines() {
    sink.line(Stream::Out, line);
  }
}

// ---------------------------------------------------------------------------
// Eval (deepSeq)
// ---------------------------------------------------------------------------

/// Deeply evaluate `lib` using `builtins.deepSeq`.
///
/// # Errors
///
/// Returns an error if nix evaluation fails (type errors, missing attrs, etc.).
pub fn eval_lib(
  flake_ref: &str,
  show_trace: bool,
) -> Result<std::time::Duration> {
  let attr = format!("{flake_ref}#lib");

  debug!(attr, "Deep-evaluating lib with deepSeq");

  let mut cmd = NixCommand::new(CommandKind::Eval)
    .arg(&attr)
    .arg("--apply")
    .arg("x: builtins.deepSeq x true")
    .arg("--json");

  if show_trace {
    cmd = cmd.arg("--show-trace");
  }

  let start = Instant::now();
  let output = cmd
    .output()
    .map_err(|e| color_eyre::eyre::eyre!("Failed to run nix eval: {e}"))?;

  let duration = start.elapsed();

  if !output.status.success() {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let error_msg = stderr
      .lines()
      .rfind(|l| {
        let t = l.trim();
        !t.is_empty() && !t.starts_with("fetching ")
      })
      .unwrap_or("lib evaluation failed")
      .to_string();
    bail!("{error_msg}");
  }

  Ok(duration)
}

/// Check whether the flake has a `lib` output (cheap: uses `nix eval --apply`
/// on the flake outputs).
#[must_use]
pub fn has_lib_output(flake_ref: &str) -> bool {
  let attr = format!("{flake_ref}#lib");
  let cmd = NixCommand::new(CommandKind::Eval)
    .arg(&attr)
    .arg("--apply")
    .arg("_: true")
    .arg("--json");

  cmd.output().ok().is_some_and(|o| o.status.success())
}

// ---------------------------------------------------------------------------
// CLI entry point
// ---------------------------------------------------------------------------

impl LibArgs {
  /// Run the lib command.
  ///
  /// # Errors
  ///
  /// Returns an error if nix evaluation fails.
  pub fn run(self, sink: &Sink, renderer: &dyn Renderer) -> Result<()> {
    let flake_ref = self.flake_ref.as_deref().unwrap_or(".");
    ensure_flake_locked(resolve_local_flake_dir(Some(flake_ref)))?;

    if self.eval {
      info!("Evaluating lib outputs");

      // No `sink.fragment` placeholder and no carriage return. The
      // replaced pair wrote `  Evaluating lib (deepSeq) ...` and then
      // redrew it with a bare `\r`, which is live-region work done by
      // hand: `xi-live` owns the commit protocol a redraw needs, and
      // with stdout on a pipe both halves landed in the log instead.
      // The progress is reported once, settled, as a measured timing.
      // `flake_lib_view`'s module docs state what that costs.
      match eval_lib(flake_ref, self.show_trace) {
        Ok(duration) => {
          let view = flake_lib_view::evaluated(flake_ref, duration);
          emit(sink, renderer, &view);
        },
        Err(e) => {
          emit(
            sink,
            renderer,
            &flake_lib_view::evaluation_failed(flake_ref),
          );
          bail!("lib evaluation failed: {e}");
        },
      }

      return Ok(());
    }

    // Default: list lib attrs
    info!("Listing lib outputs");

    // An absent `lib` is an answer, so both arms end in the same
    // `Ok(())`: the exit code does not depend on which of the two the
    // flake gave. SC-ODS-016, and `xi lib` was already right about it.
    let discovered = discover_lib(flake_ref);
    let view = discovered.as_ref().map_or_else(
      || flake_lib_view::absent(flake_ref),
      |value| flake_lib_view::listing(flake_ref, &collect_lib_attrs(value)),
    );
    emit(sink, renderer, &view);

    Ok(())
  }
}
