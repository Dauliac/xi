use tracing::{debug, trace};
use xi_core::sink::{Sink, Stream};
use xi_view::{Block, KeyVal, Value};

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

    // Scope, prose and default were three writes with three different
    // shapes: a hand-formatted line, an unlabelled wrapped paragraph and
    // a wrapped field that re-indented its own continuations. They are
    // one record about one option, so they are one block, and the key
    // column is the renderer's to compute from the rows it was given.
    // The prose gained the `Description` label it always deserved: it
    // used to float unlabelled between two labelled fields.
    let mut fields = KeyVal::new().with("Scope", Value::text(&*elem.r#type));

    if let Some(description) = &elem.option_description {
      let description = common::strip_html(description);
      fields =
        fields.with("Description", Value::text(description.replace('\n', " ")));
    }

    if let Some(default) = &elem.option_default {
      fields = fields.with("Default", Value::text(&**default));
    }

    common::print_block(Block::KeyVal(fields), sink);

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
