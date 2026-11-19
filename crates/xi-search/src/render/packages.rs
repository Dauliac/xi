use tracing::{debug, trace, warn};
use xi_core::{
  nix_value,
  sink::{Sink, Stream},
};
use xi_view::{Block, KeyVal, Value};

use super::common;
use crate::types::PackageSearchResult;

pub fn print(
  channel: &str,
  platforms: bool,
  documents: &[PackageSearchResult],
  sink: &Sink,
) {
  let nixpkgs_path = common::resolve_nixpkgs_path(channel);
  debug!("nixpkgs_path: {:?}", nixpkgs_path);

  for elem in documents.iter().rev() {
    sink.blank(Stream::Out);
    trace!("{elem:#?}");

    let version = &elem.package_pversion;
    let version = if version.is_empty() {
      None
    } else {
      Some(version.as_str())
    };
    sink.line(
      Stream::Out,
      nix_value::render_name_version(&elem.package_attr_name, version),
    );

    // The prose used to be an unlabelled paragraph the consumer wrapped
    // against a width it read itself; it is a labelled fact about the
    // package now, and the renderer decides how wide it may be.
    if let Some(description) = &elem.package_description {
      common::print_block(
        Block::KeyVal(
          KeyVal::new()
            .with("Description", Value::text(description.replace('\n', " "))),
        ),
        sink,
      );
    }

    for url in &elem.package_homepage {
      common::print_field_link("Homepage", url, sink);
    }

    if platforms && !elem.package_platforms.is_empty() {
      sink.line(
        Stream::Out,
        format_args!("  Platforms: {}", elem.package_platforms.join(", ")),
      );
    }

    if let Some(package_position) = &elem.package_position {
      match package_position.split(':').next() {
        Some(position) => {
          if !nixpkgs_path.is_empty() {
            common::print_field_hyperlink(
              "Defined at",
              position,
              &format!("file://{nixpkgs_path}/{position}"),
              sink,
            );
          }

          let github_nixpkgs_url =
            format!("https://github.com/NixOS/nixpkgs/blob/{channel}");
          let url = format!("{github_nixpkgs_url}/{position}");
          common::print_field_link("GitHub link", &url, sink);
        },
        None => {
          warn!(
            "Position should have at least one part; received \
             {package_position}"
          );
        },
      }
    }
  }
}
