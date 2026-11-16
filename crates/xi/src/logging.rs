use clap_verbosity_flag::InfoLevel;
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::{
  EnvFilter,
  filter::LevelFilter,
  fmt::{self, FormatEvent, FormatFields},
  prelude::*,
  registry::LookupSpan,
};

use crate::Result;

struct InfoFormatter {
  show_timestamp: bool,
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
    let level = metadata.level();

    // Timestamp for debug/trace output
    if self.show_timestamp && *level != Level::INFO {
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

    // Task 14.2: the ink is gone and the text is untouched. The levels are
    // still told apart, because each marker differs from the others as
    // TEXT - which is the tokens spec's rule that severity may never depend
    // on hue alone, and the reason stripping the colour here loses nothing.
    //
    // `!` and `>` are terser than `WARN` and `INFO` would be. That is a
    // legibility question for the failure surfaces of section 8, not a
    // styling decision, so it is deliberately not changed here.
    match *level {
      Level::ERROR => write!(writer, "ERROR ")?,
      Level::WARN => write!(writer, "! ")?,
      Level::INFO => write!(writer, "> ")?,
      Level::DEBUG => write!(writer, "DEBUG ")?,
      Level::TRACE => write!(writer, "TRACE ")?,
    }

    ctx.field_format().format_fields(writer.by_ref(), event)?;

    if *level != Level::INFO
      && let (Some(file), Some(line)) = (metadata.file(), metadata.line())
    {
      write!(writer, " (xi/{file}:{line})")?;
    }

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
) -> Result<()> {
  // SC-ODS-015: a handled failure must never print a path into xi's own
  // crates. That footer is for xi's developers, not its operators: it
  // displaces the location the operator can act on. See
  // `xi_core::failure` for why the reporter is replaced rather than
  // configured, and why it is installed from there rather than here.
  //
  // This is the whole installation. It takes no formatting argument, and
  // the handler it installs has no field that could hold one.
  xi_core::failure::install()?;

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
    })
    .with_filter(env_filter);

  tracing_subscriber::registry().with(layer).init();

  tracing::trace!("Logging OK");

  Ok(())
}
