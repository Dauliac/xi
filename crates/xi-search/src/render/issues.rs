use xi_core::sink::{Sink, Stream};

use super::common;
use crate::github::Issue;

pub fn print(issues: &[Issue], sink: &Sink) {
  for issue in issues {
    // Monochrome since task 14.2: the title used to be blue and the state
    // blue-or-red. The state's own `as_str` is now the whole rendering,
    // which also means the human and JSON surfaces cannot drift apart.
    sink.line(
      Stream::Out,
      format_args!(
        "{} ({}) {}",
        issue.title,
        issue.state.as_str(),
        common::hyperlink(&format!("#{}", issue.number), &issue.url),
      ),
    );
  }
}
