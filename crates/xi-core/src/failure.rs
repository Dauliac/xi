//! The failure reporter both binaries install.
//!
//! Task 14.7 of `xi-output-design-system`. SC-ODS-015 says a handled
//! failure must never print a path into xi's own crates: that footer is
//! for xi's developers, and it displaces the location the operator can act
//! on. `color-eyre`'s reporter prints it by default.
//!
//! The reporter lives here, in the crate both shipped binaries already
//! depend on, rather than in either of them. `xi` had the replacement,
//! while `xi-sources-daemon` (a systemd unit whose failures land in the
//! journal) still called color-eyre's own installer, so the leak survived
//! task 14.7 in the binary nobody runs by hand. A reporter installed in
//! two places is two reporters; this is one, named once, installed by one
//! function.
//!
//! `xi-view` is the eventual home of rendering, but it has zero
//! dependencies in both manifest tables and `color-eyre` is a dependency,
//! so the intermediate home is here - the same reasoning, and the same
//! destination, as [`crate::prompt`].
//!
//! # Why the reporter is replaced rather than configured
//!
//! color-eyre's reporter is reachable only through its hook builder, and
//! every constructor that builder offers - `new`, `default` and even
//! `blank` - starts with the location footer turned *on*. Suppressing the
//! `crates/<name>/src/...` footer through that object therefore means
//! carrying a `false` at a call site, one keystroke away from being a
//! `true` again. The footer's value was never the defect; the knob is.
//!
//! So this is what both binaries install instead: a handler with no
//! fields, no builder and no formatting parameters. It writes the failure
//! and its causes, and stops. There is nothing to switch off because there
//! is no location to print: `EyreHandler::track_caller`'s default
//! implementation discards the caller it is handed, so the path that used
//! to reach the operator is never recorded in the first place.
//!
//! One thing this deliberately gives up: color-eyre's colours and section
//! headers. Section 14 is the strip - output is monochrome until the
//! renderer section 15 specifies exists, and `xi-output-architecture` is
//! explicit that the error reporter is a renderer rather than a
//! dependency. When the failure model lands, this handler is the one site
//! that renders it.
//!
//! The bug-report URL color-eyre's *panic* hook printed is not given up:
//! it is re-homed onto [`install`]'s own panic hook, which needs none of
//! color-eyre's configuration surface to print one line.

use color_eyre::Result;

/// Where a panic is worth reporting.
///
/// color-eyre's panic-section setting carried this before task 14.7. That
/// setting is configured on the hook builder, and the hook builder also
/// carries the location-section setting, so keeping the URL through
/// color-eyre meant keeping the knob the task removes. The URL is a
/// property of the product, not of the reporter, so it moved rather than
/// went away.
///
/// Spelled in prose rather than with the setting's name because the
/// structural scan in `crates/xi/tests/bdd_output_oneliners.rs` fails the
/// build on that vocabulary appearing anywhere under `crates/*/src`,
/// comments included - a named knob in a comment is a suggestion to put
/// the knob back.
pub const BUG_REPORT: &str =
  "This is a bug. Please report it at https://github.com/Dauliac/xi/issues";

/// xi's error reporter, in full.
///
/// A zero-sized type: there is no field an opinion could be stored in, and
/// the structural test in `crates/xi/tests/bdd_output_oneliners.rs` asserts
/// that from the outside.
#[derive(Debug, Clone, Copy, Default)]
pub struct FailureReport;

impl color_eyre::eyre::EyreHandler for FailureReport {
  fn debug(
    &self,
    error: &(dyn std::error::Error + 'static),
    f: &mut std::fmt::Formatter<'_>,
  ) -> std::fmt::Result {
    // `{:#?}` keeps meaning "the error's own Debug", as it does for every
    // other eyre handler.
    if f.alternate() {
      return std::fmt::Debug::fmt(error, f);
    }

    write!(f, "{error}")?;

    let mut causes = color_eyre::eyre::Chain::new(error).skip(1).peekable();
    if causes.peek().is_some() {
      write!(f, "\n\nCaused by:")?;
      for cause in causes {
        write!(f, "\n  {cause}")?;
      }
    }

    Ok(())
  }
}

/// Install [`FailureReport`] as the process's error reporter, and name
/// where to report a panic.
///
/// The one installation site in the workspace. It takes no formatting
/// argument, and the handler it installs has no field that could hold one.
///
/// # Errors
///
/// Fails if an eyre hook has already been installed in this process.
pub fn install(sink: &crate::sink::Sink) -> Result<()> {
  color_eyre::eyre::set_hook(Box::new(|_| Box::new(FailureReport)))?;

  // The standard library's hook already names the file, the line and the
  // message a bug report needs; this adds the address to send them to.
  // Chained rather than replaced, so nothing that was printed stops being
  // printed.
  //
  // The sink, not `eprintln!`, and the distinction still matters here: a
  // panic hook that panics aborts the process before the inherited
  // hook's output is flushed, and `eprintln!` panics when the write
  // fails - which it does whenever stderr has been closed or the reader
  // has gone away. `Sink::line` writes through `write_fmt` and DROPS the
  // error, which is exactly the property the raw locked-stderr write
  // this replaces was keeping (bead xi-rs49's last port).
  let hook_sink = sink.clone();
  let inherited = std::panic::take_hook();
  std::panic::set_hook(Box::new(move |info| {
    inherited(info);
    hook_sink.line(crate::sink::Stream::Err, BUG_REPORT);
  }));

  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;

  // -- Requirement: the reporter can hold no formatting opinion --------

  /// Scenario: the handler has nowhere to keep one.
  #[test]
  fn the_reporter_is_zero_sized() {
    // GIVEN xi's reporter
    // WHEN its size is taken
    // THEN there is no field an opinion could be stored in
    assert_eq!(size_of::<FailureReport>(), 0);
  }

  /// Scenario: a panic still says where to report it.
  ///
  /// The URL color-eyre's panic hook printed is a product property, so
  /// losing it to a formatting cleanup would be a user-visible regression
  /// riding inside a refactor. This pins that it still exists and still
  /// names the issue tracker.
  #[test]
  fn a_panic_still_names_where_to_report_it() {
    // GIVEN the note the panic hook prints
    // WHEN it is read
    // THEN it names the issue tracker
    assert!(BUG_REPORT.contains("https://github.com/Dauliac/xi/issues"));
  }
}
