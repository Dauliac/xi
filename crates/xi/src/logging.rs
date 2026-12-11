use clap_verbosity_flag::InfoLevel;
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::{
  EnvFilter,
  filter::LevelFilter,
  fmt::{self, FormatEvent, FormatFields},
  prelude::*,
  registry::LookupSpan,
};
use xi_design_component::{Pen, Surface, role_of};
use xi_design_semantic::Capabilities;
use xi_view::Outcome;

use crate::Result;

/// Which severity, as the facade's own vocabulary, or none.
///
/// Routed through [`Outcome`] rather than straight to a `GlyphRole` so
/// that [`xi_design_component::role_of`] stays the one severity-to-row
/// table in the workspace. A second table here could disagree with it
/// and nothing would notice.
const fn outcome_of(level: Level) -> Option<Outcome> {
  match level {
    Level::ERROR => Some(Outcome::Fail),
    Level::WARN => Some(Outcome::Warn),
    Level::INFO => Some(Outcome::Info),
    // DEBUG and TRACE are not outcomes. `xi_view::Outcome` has four
    // variants because the tokens specification defines exactly four
    // semantic hues, and none of them means "a developer diagnostic".
    // The nearest rows, `ComponentToken::AtProse` and `AtEmpty`, are
    // semantically false for a `debug!` line, and picking one would be
    // a call site choosing a row for its ink rather than its meaning,
    // which is the one failure this layer exists to prevent. Uninked is
    // the honest answer and also the safe one: the tokens rule forbids
    // severity riding on hue ALONE, and no hue cannot violate it.
    Level::DEBUG | Level::TRACE => None,
  }
}

/// The levels addressed to xi's developers rather than its operators.
///
/// Both the timestamp and the source footer are for these two and only
/// these two. One predicate rather than two copies of
/// `*level != Level::INFO`, because the two gates drifted apart once
/// already: the footer reached WARN and ERROR (bead xi-9n7n) while the
/// timestamp silently did too, and fixing one without the other leaves
/// WARN wearing a clock and no location.
const fn is_developer_facing(level: Level) -> bool {
  matches!(level, Level::DEBUG | Level::TRACE)
}

/// Write the severity marker, inked when the surface permits it.
///
/// The ink is ADDED to the marker, never substituted for it. Each
/// marker still differs from the others as TEXT, which is the tokens
/// spec's rule that severity may never depend on hue alone and what
/// task 14.2 preserved. Strip the SGR and the bytes are exactly task
/// 14.2's.
///
/// `Outcome::Info` resolving `ink-2` rather than accent is a documented
/// compromise this function did not create: `xi-design-component`'s own
/// "What this crate asked for and did not get" records that `Info`
/// takes the `state-stated` row because "the only accent-bearing
/// `GlyphRole`s mean *in flight*, *pulling* and *pushing*, and
/// `Intention::ACCENT` is `pub(crate)`". Taking the same compromise
/// puts the tracing channel on identical footing with every
/// `Value::State` already rendered with `Outcome::Info`, so one later
/// fix repairs both. INFO is deliberately not mapped to `Outcome::Ok`:
/// `> Building flake output` is not a success.
///
/// # Errors
///
/// Propagates whatever `out` returns.
fn write_marker(
  out: &mut dyn core::fmt::Write,
  surface: Surface,
  level: Level,
) -> core::fmt::Result {
  let marker = match level {
    Level::ERROR => "ERROR",
    Level::WARN => "!",
    Level::INFO => ">",
    Level::DEBUG => "DEBUG",
    Level::TRACE => "TRACE",
  };
  match outcome_of(level) {
    Some(outcome) => {
      Pen::new(&mut *out, surface).roled(role_of(outcome), marker)?;
    },
    None => out.write_str(marker)?,
  }
  // Outside the inked run deliberately: `Pen::roled` wraps its text in
  // an SGR run and a reset, and bracketing a trailing space inside that
  // reset is meaningless for a foreground colour and the kind of thing
  // a log scraper mangles. Suppressed bytes are identical either way.
  out.write_str(" ")
}

/// Write the source footer, for the two levels it is addressed to.
///
/// SC-ODS-015: "a handled failure must never print a path into xi's own
/// crates. That footer is for xi's developers, not its operators: it
/// displaces the location the operator can act on." The output design
/// system's proposal requires ZERO invocations printing a
/// `crates/<name>/src/` path, with no ERROR carve-out, and
/// `xi_core::failure::install()` already strips the eyre `Location:`
/// footer, which is the same information on the other error channel.
/// Keeping it at tracing ERROR would mean xi strips it from one error
/// path and prints it on the other in the same run. An operator who
/// wants source locations raises verbosity, which enables DEBUG, which
/// still carries them.
///
/// The `xi/` prefix is gone, and that is a correction rather than a
/// trim: `metadata.file()` is already workspace-relative, so xi's own
/// events printed `(xi/crates/xi/src/...)` with the prefix doubled
/// (measured on `xi system status`), and for the `warn!` and `error!`
/// sites in `xi-core`, `xi-deploy` and the rest it claimed an
/// `xi-core` file belongs to `xi`. That is a false statement, not a
/// cosmetic one.
///
/// # Errors
///
/// Propagates whatever `out` returns.
fn write_origin(
  out: &mut dyn core::fmt::Write,
  level: Level,
  file: Option<&str>,
  line: Option<u32>,
) -> core::fmt::Result {
  if is_developer_facing(level)
    && let (Some(file), Some(line)) = (file, line)
  {
    write!(out, " ({file}:{line})")?;
  }
  Ok(())
}

struct InfoFormatter {
  show_timestamp: bool,
  /// The cascade's answer, resolved once at [`setup_logging`] and
  /// carried as a value. `live.rs` states the rule: "if
  /// `Capabilities::detect` read `std::env` or `isatty`, every test of
  /// it would need a serialised global and the composition root would
  /// have been smuggled downward". A [`Surface`] rather than a bare
  /// [`Capabilities`] because `Pen::new` takes one, and it carries the
  /// scheme too, so this channel and `live::renderer()` agree on the
  /// ground by construction.
  surface:        Surface,
}

impl<S, N> FormatEvent<S, N> for InfoFormatter
where
  S: Subscriber + for<'a> LookupSpan<'a>,
  N: for<'a> FormatFields<'a> + 'static,
{
  fn format_event(
    &self,
    ctx: &fmt::FmtContext<'_, S, N>,
    mut writer: fmt::format::Writer,
    event: &Event,
  ) -> std::fmt::Result {
    let metadata = event.metadata();
    let level = *metadata.level();

    // Timestamp for debug/trace output
    if self.show_timestamp && is_developer_facing(level) {
      let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
      let secs = now.as_secs() % 86400; // time of day
      let h = secs / 3600;
      let m = (secs % 3600) / 60;
      let s = secs % 60;
      let ms = now.subsec_millis();
      write!(writer, "{h:02}:{m:02}:{s:02}.{ms:03} ")?;
    }

    // Task 14.2 took the ink out as a precondition and nothing put it
    // back, which is bead xi-nrwd.4. It is back now, and the text is
    // still untouched: the levels are told apart as TEXT first, which
    // is the tokens spec's rule that severity may never depend on hue
    // alone, and the hue is added on top of that rather than instead of
    // it.
    //
    // A free function rather than a match here, so the guards can reach
    // this without installing the process-global subscriber. Nothing
    // asserted the ink was supposed to come back, which is the whole
    // reason it did not.
    //
    // `!` and `>` are terser than `WARN` and `INFO` would be. That is a
    // legibility question, and it is now a filed bead with a
    // measurement attached rather than a deferral to a section that
    // does not exist.
    write_marker(&mut writer, self.surface, level)?;

    ctx.field_format().format_fields(writer.by_ref(), event)?;

    write_origin(&mut writer, level, metadata.file(), metadata.line())?;

    writeln!(writer)?;
    Ok(())
  }
}

/// xi's error reporter, re-exported from the crate that defines it.
///
/// The reporter itself lives in [`xi_core::failure`], because `xi` is not
/// the only binary this workspace ships: `xi-sources-daemon` is a systemd
/// unit, and a reporter defined in one binary is a reporter the other
/// cannot install. Re-exported rather than re-declared so that the name
/// `logging::FailureReport` keeps meaning what it meant, and so that there
/// is exactly one type to assert against.
///
/// See that module for why the reporter is *replaced* rather than
/// configured, and for what the replacement gives up.
pub use xi_core::failure::FailureReport;

/// Configure error reporting and tracing output.
///
/// # Errors
///
/// Returns an error if installing the error hook fails or if tracing filter
/// directives cannot be parsed.
pub fn setup_logging(
  verbosity: clap_verbosity_flag::Verbosity<InfoLevel>,
  sink: &xi_core::sink::Sink,
) -> Result<()> {
  // SC-ODS-015: a handled failure must never print a path into xi's own
  // crates. That footer is for xi's developers, not its operators: it
  // displaces the location the operator can act on. See
  // `xi_core::failure` for why the reporter is replaced rather than
  // configured, and why it is installed from there rather than here.
  //
  // This is the whole installation. It takes no formatting argument, and
  // the handler it installs has no field that could hold one.
  //
  // The tracing formatter used to add a footer of its own, independently
  // and at every non-INFO level, which is bead xi-9n7n. `write_origin`
  // holds the same rule for this channel now, so the two error paths
  // agree within one run.
  xi_core::failure::install(sink)?;

  let fallback_level =
    verbosity.log_level().map_or(LevelFilter::WARN, |level| {
      match level {
        clap_verbosity_flag::log::Level::Error => LevelFilter::ERROR,
        clap_verbosity_flag::log::Level::Warn => LevelFilter::WARN,
        clap_verbosity_flag::log::Level::Info => LevelFilter::INFO,
        clap_verbosity_flag::log::Level::Debug => LevelFilter::DEBUG,
        clap_verbosity_flag::log::Level::Trace => LevelFilter::TRACE,
      }
    });

  // When XI_LOG is set, the user controls the filter entirely.
  // When not set, use the verbosity flag's level as the default.
  let env_filter = if std::env::var("XI_LOG").is_ok() {
    EnvFilter::from_env("XI_LOG").add_directive("dix=WARN".parse()?)
  } else {
    EnvFilter::from_env("XI_LOG")
      .add_directive(fallback_level.into())
      .add_directive("dix=WARN".parse()?)
  };

  let is_debug = std::env::var("XI_LOG").is_ok();
  let layer = fmt::layer()
    .with_writer(std::io::stderr)
    .compact()
    .with_line_number(true)
    .event_format(InfoFormatter {
      show_timestamp: is_debug,
      // Resolved ONCE, here, and carried as a value. Reading
      // `std::env` or `isatty` per event would be a syscall per log
      // line and a thing no test could control.
      //
      // Not `crate::live::renderer()`: that returns a `Line` rather
      // than a `Surface`, and calls `winsize()`, a `tcgetwinsize`
      // ioctl, which per event is a syscall per log line. Its own doc
      // says "Built per call rather than held". Not `.measuring()` or
      // `.under()` either: this formatter never measures anything, and
      // a width captured at install outlives the width it was built
      // for.
      //
      // `crate::live::environment()` reads `std::io::stderr()`, the
      // same stream `with_writer` above takes, so the capability
      // answer is about the stream this layer actually writes to.
      surface:        Surface::new(Capabilities::detect(
        &crate::live::environment(),
      )),
    })
    .with_filter(env_filter);

  tracing_subscriber::registry().with(layer).init();

  tracing::trace!("Logging OK");

  Ok(())
}

#[cfg(test)]
mod tests {
  #![allow(clippy::expect_used, reason = "Fine in tests")]
  // Named here rather than at module scope: used only by these guards,
  // and a non-test build that imported it would carry an unused import
  // that the clippy gate denies.
  use xi_design_semantic::Environment;

  use super::*;

  /// Every level, so no guard can quietly cover four of five.
  const ALL_LEVELS: [Level; 5] = [
    Level::ERROR,
    Level::WARN,
    Level::INFO,
    Level::DEBUG,
    Level::TRACE,
  ];

  /// Task 14.2's bytes, which a suppressing surface still has to write.
  const PLAIN_MARKERS: [&str; 5] = ["ERROR ", "! ", "> ", "DEBUG ", "TRACE "];

  /// The three corners that must suppress, built from `Environment`
  /// values rather than from the process. The idiom is `live.rs`'s, for
  /// exactly this pair of corners: the cascade reads its inputs from a
  /// value, never from the process, so these are tests of the rules and
  /// not of the machine they ran on.
  fn suppressing_surfaces() -> Vec<(&'static str, Surface)> {
    let mut no_colour = Environment::tty("xterm-kitty");
    no_colour.no_color = true;
    vec![
      (
        "NO_COLOR on a capable tty",
        Surface::new(Capabilities::detect(&no_colour)),
      ),
      (
        "TERM=dumb",
        Surface::new(Capabilities::detect(&Environment::tty("dumb"))),
      ),
      ("Surface::plain", Surface::plain()),
    ]
  }

  /// The corner that must ink: a pipe. The cascade gives a non-dumb
  /// non-tty the SGR tier and allows its colour, which is why a CI log
  /// is read in colour.
  fn inking_surface() -> Surface {
    Surface::new(Capabilities::detect(&Environment::piped()))
  }

  fn marker_on(surface: Surface, level: Level) -> String {
    let mut out = String::new();
    write_marker(&mut out, surface, level)
      .expect("writing into a String cannot fail");
    out
  }

  fn origin_on(level: Level) -> String {
    let mut out = String::new();
    write_origin(
      &mut out,
      level,
      Some("crates/xi/src/interface.rs"),
      Some(1022),
    )
    .expect("writing into a String cannot fail");
    out
  }

  /// Guard 1: suppression is BYTE-IDENTICAL to task 14.2's output, not
  /// merely free of escape bytes.
  ///
  /// An equality rather than a "contains no escape", because the second
  /// phrasing would also pass for output that had gained a severity
  /// word, a wrap or a remedy slot. The bytes an operator with
  /// `NO_COLOR=1` or `TERM=dumb` sees are the bytes they saw before the
  /// ink came back, exactly.
  #[test]
  fn a_suppressed_surface_writes_task_14_2s_bytes_exactly() {
    for (name, surface) in suppressing_surfaces() {
      for (level, expected) in ALL_LEVELS.into_iter().zip(PLAIN_MARKERS) {
        assert_eq!(
          marker_on(surface, level),
          expected,
          "{name} changed the suppressed bytes at {level}"
        );
      }
    }
  }

  /// Guard 2: severity never rides on hue ALONE.
  ///
  /// Strip the SGR at every corner, including the inked one, and the
  /// five markers must still be pairwise distinct. This turns the
  /// comment task 14.2 left behind into an assertion: a design that
  /// replaced `!` with a red glyph would collapse two markers to one
  /// stripped text and fail here.
  #[test]
  fn severity_is_legible_as_text_at_every_corner() {
    let mut corners = suppressing_surfaces();
    corners.push(("a pipe", inking_surface()));
    for (name, surface) in corners {
      let stripped: Vec<String> = ALL_LEVELS
        .into_iter()
        .map(|level| {
          anstream::adapter::strip_str(&marker_on(surface, level)).to_string()
        })
        .collect();
      for (index, left) in stripped.iter().enumerate() {
        for right in stripped.iter().skip(index + 1) {
          assert_ne!(
            left, right,
            "{name}: two severities share one stripped marker, so severity \
             there depends on hue alone"
          );
        }
      }
    }
  }

  /// Guard 3: the ink is actually there. The guard this bead turns on.
  ///
  /// Task 14.2 stripped the colour as a PRECONDITION and nothing put it
  /// back, for a whole section, because nothing asserted the ink was
  /// supposed to return: no test in the workspace named `InfoFormatter`
  /// and no test asserted on a severity marker. This is that
  /// assertion. Reverting `write_marker` to a bare `write!` fails here.
  #[test]
  fn an_inking_surface_puts_a_hue_on_the_operator_facing_levels() {
    let surface = inking_surface();
    // ERROR and WARN are hues, and a hue is ground-correct as an ANSI
    // index, so they carry ink even on a pipe that declares no ground.
    for level in [Level::ERROR, Level::WARN] {
      assert!(
        marker_on(surface, level).contains('\u{1b}'),
        "{level} reached a surface that accepts colour with none on it"
      );
    }
    // INFO's row is `state-stated`, which is recession (`ink-2`), and
    // xi-output-scheme-axis forbids an index for recession under an
    // unknown ground: on the undeclared pipe the marker is the reader's
    // own foreground, bare. The ink is still there to return - the same
    // marker on a ground-declaring pipe carries it, which is what keeps
    // this guard able to catch a bare `write!` revert on the Info path.
    assert!(
      !marker_on(surface, Level::INFO).contains('\u{1b}'),
      "a recession ink was indexed under an unknown ground"
    );
    let mut declaring = Environment::piped();
    declaring.xi_theme = Some("dark".to_owned());
    let grounded = Surface::new(Capabilities::detect(&declaring));
    assert!(
      marker_on(grounded, Level::INFO).contains('\u{1b}'),
      "INFO reached a ground-declaring surface that accepts colour with none \
       on it"
    );
    // DEBUG and TRACE resolve no `Outcome`, so they carry no hue: none
    // of the four semantic hues means "a developer diagnostic", and
    // inventing one is the failure this layer prevents.
    for level in [Level::DEBUG, Level::TRACE] {
      assert!(
        !marker_on(surface, level).contains('\u{1b}'),
        "{level} was given a hue it has no meaning for"
      );
    }
  }

  /// Guard 4, bead xi-9n7n and SC-ODS-015, standing in for the gate
  /// `nix/host-probe.nix` was supposed to be.
  ///
  /// That file does not exist on this branch, so the bead's "asserted
  /// for equality" protection is fiction and the footer fix would
  /// otherwise land ungated. The pattern is copied byte-identically
  /// from `crates/xi/tests/bdd_output_oneliners.rs`, which copied it
  /// from `harness/cli_probe.sh`, so this unit guard and the corpus
  /// leak detector cannot drift about what a leak is.
  ///
  /// Restoring `*level != Level::INFO` at either gate fails here, and
  /// the timestamp half is caught with it because both gates are now
  /// one predicate.
  #[test]
  fn only_the_developer_facing_levels_name_xis_own_source() {
    let leak = regex::Regex::new(r"crates[/][a-z-]+[/]src[/]")
      .expect("a literal pattern compiles");
    for level in [Level::ERROR, Level::WARN, Level::INFO] {
      let rendered = origin_on(level);
      assert!(
        !leak.is_match(&rendered),
        "{level} is operator-facing and printed a path into xi's own crates: \
         {rendered:?}"
      );
      assert!(
        rendered.is_empty(),
        "{level} wrote a footer at all: {rendered:?}"
      );
    }
    for level in [Level::DEBUG, Level::TRACE] {
      let rendered = origin_on(level);
      assert!(
        leak.is_match(&rendered),
        "{level} is developer-facing and lost its location: {rendered:?}"
      );
      // The doubled prefix is gone: `metadata.file()` is already
      // workspace-relative, so the old form printed the crate twice.
      assert!(
        !rendered.contains("(xi/"),
        "the doubled prefix came back: {rendered:?}"
      );
    }
  }
}
