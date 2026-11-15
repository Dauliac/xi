use tracing::{debug, trace};
use xi_core::sink::{Sink, Stream};

use super::common;
use crate::types::OptionSearchResult;

pub fn print(channel: &str, documents: &[OptionSearchResult], sink: &Sink) {
  let nixpkgs_path = common::resolve_nixpkgs_path(channel);
  debug!("nixpkgs_path: {:?}", nixpkgs_path);

  for elem in documents.iter().rev() {
    sink.blank(Stream::Out);
    trace!("{elem:#?}");

    // Monochrome since task 14.2: the name was blue, the type green and
    // the example yellow. The three fragments still assemble one line, so
    // they are still three writes and the bytes are unchanged.
    sink.fragment(Stream::Out, &elem.option_name);

    if let Some(option_type) = &elem.option_type {
      sink.fragment(Stream::Out, format_args!(" :: {option_type}"));
    }

    if let Some(example) = &elem.option_example {
      sink.fragment(Stream::Out, format_args!(" (example: {example})"));
    }

    sink.blank(Stream::Out);
    sink.line(Stream::Out, format_args!("  Scope: {}", elem.r#type));

    if let Some(description) = &elem.option_description {
      let description = common::strip_html(description);
      common::print_wrapped(&description.replace('\n', " "), sink);
    }

    if let Some(default) = &elem.option_default {
      common::print_wrapped_field("Default", default, sink);
    }

    if let Some(source) = &elem.option_source {
      let is_home_manager = elem.r#type == "home-manager-option";
      let filepath = source.split(':').next().unwrap_or(source);

      if !is_home_manager && !nixpkgs_path.is_empty() {
        common::print_field_hyperlink(
          "Defined at",
          filepath,
          &format!("file://{nixpkgs_path}/{filepath}"),
          sink,
        );
      }

      if is_home_manager {
        let url = format!(
          "https://github.com/nix-community/home-manager/blob/master/{filepath}"
        );
        common::print_field_link("Source", &url, sink);
      } else {
        let url =
          format!("https://github.com/NixOS/nixpkgs/blob/{channel}/{filepath}");
        common::print_field_link("Source", &url, sink);
      }
    }
  }
}
