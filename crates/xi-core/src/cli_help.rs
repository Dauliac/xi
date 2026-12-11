//! Single source of truth for clap `--help` styling, and the one stream
//! hand-assembled help text goes out on.
//!
//! # 14.2: the styling definition is now the empty one
//!
//! [`styles`] used to give clap bold headers and bold-yellow literals.
//! Task 14.2 takes every styling decision outside the UI definition away,
//! so it returns [`Styles::plain`] and the help renders monochrome. The
//! function stays, and stays the single definition, because that is what
//! makes the colour decision re-landable at one site once the capability
//! cascade in `xi-design-semantic` exists to make it.
//!
//! # 8.3: what `grouped_help` was, and why it is gone
//!
//! This module also held `grouped_help` and `splice_command_groups`:
//! they rendered a `clap::Command`'s own long help, found its
//! `Commands:` block, and spliced `"  [{group}]"` lines into it by
//! matching each line's leading token against a `(heading, names)`
//! table. That is how `xi --help` grew its bounded-context headings.
//!
//! Three things were wrong with it, and all three are why the
//! replacement is a view rather than a tidier splicer:
//!
//! * `"  [{group}]"` is a hand-drawn h2 heading - bracket, indent and all -
//!   chosen inside a consumer. It was the one finding the
//!   formatting-outside-layers gate had in this file.
//! * The result was clap's bytes with xi's bytes cut into them: two renderers
//!   on one page, which is the objection that deferred the diff view.
//! * The match was textual, so a command the table did not name kept whatever
//!   heading happened to precede it. It was misfiled and it looked filed.
//!
//! The replacement is `xi_core::usage_view::usage_of_grouped`, which
//! builds the same page as a `UsageBlock` whose flag groups ARE the
//! bounded contexts, and `xi::interface::grouped_help`, which renders it
//! through the composition root's renderer. An unfiled command now lands
//! in a visibly separate `Commands` group instead of a wrong one.
//!
//! [`print_styled`] survives the port because the page still has to
//! reach stdout through [`crate::sink`], like every other
//! operator-facing line in this crate.

use clap::builder::Styles;

use crate::sink::{Sink, Stream};

/// The [`Styles`] applied to every xi `clap::Command` tree.
///
/// Plain: no header style, no literal style, no ink anywhere. See this
/// module's own documentation for why the function outlived its contents.
#[must_use]
pub const fn styles() -> Styles {
  Styles::plain()
}

/// Print `text` to stdout.
///
/// Through the one sink. Whether `text` carries ink is the renderer's
/// decision and not this function's: the composition root measures the
/// surface once and the page arrives already drawn, so there is nothing
/// here to detect and nothing to strip.
pub fn print_styled(text: &str, sink: &Sink) {
  sink.fragment(Stream::Out, text);
}

#[cfg(test)]
mod tests {
  use super::*;

  /// 14.2's assertion, inverted from what it used to be: the styling
  /// definition now decides nothing.
  #[test]
  fn styles_are_plain() {
    use clap::builder::styling::Style;

    let s = styles();
    // Compared against the empty style rather than probed effect by
    // effect: "plain" is the whole of it, not an absence of three
    // particular decisions.
    assert_eq!(*s.get_header(), Style::new());
    assert_eq!(*s.get_literal(), Style::new());
    assert_eq!(*s.get_placeholder(), Style::new());
    assert_eq!(*s.get_usage(), Style::new());
  }

  #[test]
  fn print_styled_writes_the_text_to_stdout_and_nothing_to_stderr() {
    let sink = Sink::capture();
    print_styled("grouped help\n", &sink);

    assert_eq!(sink.captured(Stream::Out), "grouped help\n");
    assert!(sink.captured(Stream::Err).is_empty());
  }
}
