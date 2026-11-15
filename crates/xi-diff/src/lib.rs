//! Closure diffing between two system generations, local or remote.
//!
//! # Output, after section 14 of `xi-output-design-system`
//!
//! * **Task 14.2.** The `<<<` / `>>>` header used to be bold. It is plain
//!   now: the demolition strips every styling decision taken outside the UI
//!   definition, and `yansi` is gone from this crate's manifest so the
//!   manifest no longer claims that this crate styles anything.
//! * **Task 14.4.** Nothing here writes to a stream directly any more. Both
//!   public entry points ([`print_dix_diff`], [`handle_nixos_diff`]) keep
//!   their signatures and delegate to a `*_to` sibling that takes the
//!   [`Sink`], so no caller in another crate had to change and a test can
//!   capture the header without a terminal. The report body goes through
//!   [`Sink::writer`] rather than a locked `io::stdout()`, because
//!   `dix::write_diff_report` streams into an [`io::Write`] and has to be
//!   able to report a write failure mid-report.
//! * **Task 14.5.** This crate prints no non-ASCII glyph, so there is
//!   nothing here to resolve out of `xi_core::glyph`.

use std::{
  fmt,
  io,
  path::{Path, PathBuf},
  thread,
};

use color_eyre::eyre::{Result, eyre};
use tracing::{debug, info, warn};
use xi_core::{
  args::DiffType,
  sink::{Sink, Stream},
};
use xi_remote::{RemoteHost, ResolvedRemoteStorePath};

const NIXOS_CURRENT_PROFILE: &str = "/run/current-system";

struct WriteFmt<W: io::Write>(W);
impl<W: io::Write> fmt::Write for WriteFmt<W> {
  fn write_str(&mut self, string: &str) -> fmt::Result {
    self.0.write_all(string.as_bytes()).map_err(|_| fmt::Error)
  }
}

struct QueriedDiff {
  old_label: PathBuf,
  new_label: PathBuf,
  report:    dix::DiffReport,
}

enum DiffEndpoint {
  Local(PathBuf),
  Remote(ResolvedRemoteStorePath),
}

impl DiffEndpoint {
  fn label(&self) -> PathBuf {
    match self {
      Self::Local(path) => display_path(path),
      Self::Remote(root) => root.path().to_path_buf(),
    }
  }

  fn query_snapshot(&self) -> Result<dix::StoreSnapshot> {
    match self {
      Self::Local(path) => dix::query_store_snapshot(path, true),
      Self::Remote(root) => root.query_snapshot(),
    }
  }
}

impl QueriedDiff {
  fn write(&self, sink: &Sink) -> Result<()> {
    print_dix_header_raw(&self.old_label, &self.new_label, sink);
    write_dix_report(&self.report, sink)
  }
}

/// Prints the difference between two generations in terms of paths and closure
/// sizes.
///
/// # Errors
///
/// Returns an error if querying the store or writing the diff report fails.
pub fn print_dix_diff(
  old_generation: &Path,
  new_generation: &Path,
) -> Result<()> {
  print_dix_diff_to(old_generation, new_generation, &Sink::stdio())
}

/// [`print_dix_diff`], writing into `sink`.
///
/// The injectable half of the pair task 14.4 asks for; see this module's
/// own documentation for why the pair exists.
///
/// # Errors
///
/// Returns an error if querying the store or writing the diff report fails.
pub fn print_dix_diff_to(
  old_generation: &Path,
  new_generation: &Path,
  sink: &Sink,
) -> Result<()> {
  query_local_dix_diff(old_generation, new_generation)?.write(sink)
}

fn query_local_dix_diff(
  old_generation: &Path,
  new_generation: &Path,
) -> Result<QueriedDiff> {
  let report = dix::query_diff_report(old_generation, new_generation, true)?;

  Ok(QueriedDiff {
    old_label: display_path(old_generation),
    new_label: display_path(new_generation),
    report,
  })
}

/// Handles NixOS system diffing for local and remote rebuilds.
///
/// # Errors
///
/// Returns an error if local or remote store snapshot queries fail, or if the
/// diff report cannot be written.
pub fn handle_nixos_diff(
  diff: &DiffType,
  target_host: Option<&RemoteHost>,
  target_profile: &Path,
  actual_store_path: Option<&Path>,
  out_path: &Path,
) -> Result<()> {
  handle_nixos_diff_to(
    diff,
    target_host,
    target_profile,
    actual_store_path,
    out_path,
    &Sink::stdio(),
  )
}

/// [`handle_nixos_diff`], writing into `sink`.
///
/// The injectable half of the pair task 14.4 asks for; see this module's
/// own documentation for why the pair exists.
///
/// # Errors
///
/// Returns an error if local or remote store snapshot queries fail, or if the
/// diff report cannot be written.
pub fn handle_nixos_diff_to(
  diff: &DiffType,
  target_host: Option<&RemoteHost>,
  target_profile: &Path,
  actual_store_path: Option<&Path>,
  out_path: &Path,
  sink: &Sink,
) -> Result<()> {
  let current_profile = Path::new(NIXOS_CURRENT_PROFILE);

  match diff {
    DiffType::Never => {
      debug!("Not running dix as the --diff flag is set to never.");
      return Ok(());
    },
    DiffType::Auto if target_host.is_none() && !current_profile.exists() => {
      warn!(
        "current profile {} does not exist, skipping dix diffing",
        current_profile.display()
      );
      return Ok(());
    },
    DiffType::Auto if target_host.is_none() && !target_profile.exists() => {
      warn!(
        "target profile {} does not exist, skipping dix diffing",
        target_profile.display()
      );
      return Ok(());
    },
    DiffType::Auto => {
      debug!(
        "Comparing current profile {} with target profile: {}",
        current_profile.display(),
        target_profile.display()
      );
    },
    DiffType::Always => {},
  }

  print_nixos_generation_diff(
    target_host,
    current_profile,
    target_profile,
    actual_store_path,
    out_path,
    sink,
  )
}

fn print_nixos_generation_diff(
  target_host: Option<&RemoteHost>,
  current_profile: &Path,
  target_profile: &Path,
  actual_store_path: Option<&Path>,
  out_path: &Path,
  sink: &Sink,
) -> Result<()> {
  let Some(target_host) = target_host else {
    return print_dix_diff_to(current_profile, target_profile, sink);
  };

  let remote_profile =
    remote_profile_path(out_path, target_profile, actual_store_path);

  // Task 14.3 deleted the `indicatif` spinner that used to cover this
  // query. It had no measured denominator, so it is removed rather than
  // ported; the rendered diff is the completion signal.
  let diff = query_remote_nixos_diff(
    target_host,
    current_profile,
    target_profile,
    remote_profile,
  );

  diff?.write(sink)
}

fn query_remote_nixos_diff(
  target_host: &RemoteHost,
  current_profile: &Path,
  target_profile: &Path,
  remote_profile: Option<PathBuf>,
) -> Result<QueriedDiff> {
  let old_root =
    ResolvedRemoteStorePath::resolve(target_host, current_profile)?;

  let new = remote_profile
    .map(|path| {
      ResolvedRemoteStorePath::resolve(target_host, &path)
        .map(DiffEndpoint::Remote)
    })
    .transpose()?
    .unwrap_or_else(|| DiffEndpoint::Local(target_profile.to_path_buf()));

  query_endpoint_diff(&DiffEndpoint::Remote(old_root), &new)
}

fn query_endpoint_diff(
  old: &DiffEndpoint,
  new: &DiffEndpoint,
) -> Result<QueriedDiff> {
  thread::scope(|scope| -> Result<_> {
    let old_snapshot = scope.spawn(|| old.query_snapshot());
    let new_snapshot = scope.spawn(|| new.query_snapshot());

    let old_snapshot = old_snapshot
      .join()
      .map_err(|_| eyre!("old diff endpoint snapshot thread panicked"))??;
    let new_snapshot = new_snapshot
      .join()
      .map_err(|_| eyre!("new diff endpoint snapshot thread panicked"))??;

    Ok(QueriedDiff {
      old_label: old.label(),
      new_label: new.label(),
      report:    dix::diff_store_snapshots(&old_snapshot, &new_snapshot),
    })
  })
}

fn remote_profile_path(
  out_path: &Path,
  target_profile: &Path,
  actual_store_path: Option<&Path>,
) -> Option<PathBuf> {
  let actual_store_path = actual_store_path?;
  let suffix = target_profile.strip_prefix(out_path).ok()?;

  if suffix.as_os_str().is_empty() {
    Some(actual_store_path.to_path_buf())
  } else {
    Some(actual_store_path.join(suffix))
  }
}

fn display_path(path: &Path) -> PathBuf {
  std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The two-line header naming which generation is which.
///
/// Monochrome since task 14.2: the arrows used to be bold. `<<<` and `>>>`
/// stay as they are under task 14.5 - that task governs the characters
/// that carry a *meaning* out of `xi_core::glyph`, and these two are
/// `diff`'s own long-standing conflict-marker spelling rather than a state
/// or a direction this workspace invented. They are also ASCII, so no
/// terminal has to agree about how wide they are.
fn print_dix_header_raw(old_label: &Path, new_label: &Path, sink: &Sink) {
  sink.line(
    Stream::Out,
    format_args!("<<< {old}", old = old_label.display()),
  );
  sink.line(
    Stream::Out,
    format_args!(">>> {new}", new = new_label.display()),
  );
}

fn write_dix_report(report: &dix::DiffReport, sink: &Sink) -> Result<()> {
  let mut out = WriteFmt(sink.writer(Stream::Out));
  let wrote = dix::write_diff_report(&mut out, report)?;

  if wrote == 0 && report.size_old() == report.size_new() {
    info!("No version or size changes.");
  }

  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn remote_profile_path_uses_store_path_for_base_profile() {
    let out_path = Path::new("result");
    let actual = Path::new("/nix/store/abc-system");

    assert_eq!(
      remote_profile_path(out_path, out_path, Some(actual)).as_deref(),
      Some(actual)
    );
  }

  /// Scenario: the diff header is plain text on stdout, and nothing
  /// reaches stderr.
  ///
  /// GIVEN a capturing sink
  /// WHEN the dix header is written into it
  /// THEN stdout carries the two ASCII arrow lines with no ANSI escape
  /// AND stderr stays empty.
  ///
  /// Pins task 14.2 (the arrows used to be `Paint::new(..).bold()`) and
  /// task 14.4 (this used to be two `println!` calls, which no test could
  /// observe) in one scenario, because neither is interesting without the
  /// other: a bold line written through the sink would still be styled,
  /// and a plain line written with `println!` would still be unobservable.
  #[test]
  fn the_dix_header_is_plain_text_on_stdout() {
    let sink = Sink::capture();

    print_dix_header_raw(
      Path::new("/nix/var/nix/profiles/system-1-link"),
      Path::new("/nix/var/nix/profiles/system-2-link"),
      &sink,
    );

    let out = sink.captured(Stream::Out);
    assert_eq!(
      out,
      "<<< /nix/var/nix/profiles/system-1-link\n>>> \
       /nix/var/nix/profiles/system-2-link\n"
    );
    assert!(
      !out.contains('\u{1b}'),
      "output went monochrome in task 14.2; the header still carries an \
       escape: {out:?}"
    );
    assert!(
      sink.captured(Stream::Err).is_empty(),
      "the header is the answer to the question asked, so it belongs on \
       stdout and nothing belongs on stderr"
    );
  }

  /// Scenario: this crate owns no direct stream write and no styling call.
  ///
  /// GIVEN this crate's own source, up to the start of this test module
  /// WHEN it is scanned for the four print macros, for a raw stream handle
  /// and for `yansi`
  /// THEN none of them appear.
  ///
  /// A regression guard rather than a one-off cleanup: the next `println!`
  /// added here fails the build instead of quietly reappearing in the
  /// inventory gate's next run.
  #[test]
  fn the_crate_neither_styles_nor_writes_to_a_stream_directly() {
    let source = include_str!("lib.rs");
    // Everything before this module, with comment lines dropped: the
    // module documentation above *names* `println!` and `io::stdout()` in
    // order to say they are gone, and a scan that counted prose would
    // forbid explaining itself.
    let code: String = source
      .split("\n#[cfg(test)]")
      .next()
      .unwrap_or(source)
      .lines()
      .filter(|line| !line.trim_start().starts_with("//"))
      .collect::<Vec<_>>()
      .join("\n");

    for forbidden in [
      "println!",
      "eprintln!",
      "print!",
      "eprint!",
      "io::stdout()",
      "io::stderr()",
      "yansi",
      "Paint::",
    ] {
      assert!(
        !code.contains(forbidden),
        "{forbidden} is back in xi-diff; section 14 routed every write \
         through xi_core::sink and removed every styling call site"
      );
    }
  }

  #[test]
  fn remote_profile_path_preserves_specialisation_suffix() {
    let out_path = Path::new("result");
    let target_profile = Path::new("result/specialisation/foo");
    let actual = Path::new("/nix/store/abc-system");

    assert_eq!(
      remote_profile_path(out_path, target_profile, Some(actual)).as_deref(),
      Some(Path::new("/nix/store/abc-system/specialisation/foo"))
    );
  }
}
