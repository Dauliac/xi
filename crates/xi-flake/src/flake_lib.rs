use std::time::Instant;

use color_eyre::{Result, eyre::bail};
use nix_command::{CommandKind, NixCommand};
use tracing::{debug, info};
use xi_core::sink::{Sink, Stream};

use crate::{
  args::LibArgs,
  ensure_flake_locked,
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
// Rendering
// ---------------------------------------------------------------------------

/// Render a discovered lib tree recursively.
///
/// Monochrome since task 14.2: the blue-for-leaf / cyan-for-branch
/// distinction was an ink chosen here rather than in a UI definition,
/// and the indent already carries the nesting.
fn render_lib_tree(
  obj: &serde_json::Map<String, serde_json::Value>,
  indent: usize,
  sink: &Sink,
) {
  for (name, value) in obj {
    let prefix = "  ".repeat(indent);
    if value.is_null() {
      sink.line(Stream::Out, format_args!("{prefix}{name}"));
    } else if let Some(child_obj) = value.as_object() {
      sink.line(Stream::Out, format_args!("{prefix}{name}"));
      render_lib_tree(child_obj, indent + 1, sink);
    }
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
  pub fn run(self) -> Result<()> {
    self.run_to(&Sink::stdio())
  }

  /// [`LibArgs::run`], with the sink supplied.
  ///
  /// The injectable half of the pair documented in [`xi_core::sink`]:
  /// `run` keeps its signature for the binary, and a test asserts on
  /// these bytes with no terminal attached.
  ///
  /// # Errors
  ///
  /// Returns an error if nix evaluation fails.
  pub fn run_to(self, sink: &Sink) -> Result<()> {
    let flake_ref = self.flake_ref.as_deref().unwrap_or(".");
    ensure_flake_locked(resolve_local_flake_dir(Some(flake_ref)))?;

    if self.eval {
      info!("Evaluating lib outputs");
      sink.fragment(Stream::Out, "  Evaluating lib (deepSeq) ...");

      match eval_lib(flake_ref, self.show_trace) {
        Ok(duration) => {
          sink.line(
            Stream::Out,
            format_args!(
              "\r  Evaluating lib (deepSeq) ok ({:.1}s)",
              duration.as_secs_f64()
            ),
          );
        },
        Err(e) => {
          sink.line(Stream::Out, "\r  Evaluating lib (deepSeq) FAIL");
          bail!("lib evaluation failed: {e}");
        },
      }

      return Ok(());
    }

    // Default: list lib attrs
    info!("Listing lib outputs");

    let tree = discover_lib(flake_ref);

    match tree {
      None => {
        sink.line(Stream::Out, "No lib output found in this flake");
      },
      Some(ref value) => {
        let count = count_lib_attrs(value);
        sink.line(Stream::Out, format_args!("lib ({count} attrs)"));
        if let Some(obj) = value.as_object() {
          render_lib_tree(obj, 1, sink);
        }
      },
    }

    Ok(())
  }
}
