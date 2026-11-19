use tracing::{debug, trace, warn};
use xi_core::sink::{Sink, Stream};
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

    // The heading is the attribute name, alone. It used to be
    // `nix_value::render_name_version(name, version)`, which joined the
    // two with a parenthesis chosen in a consumer - bead xi-txm6.8.1b.
    // A version is a fact ABOUT the thing named rather than part of its
    // name, so it is a row beside the package's other facts now and the
    // renderer owns both the label column and what sits between a key
    // and its value.
    sink.line(Stream::Out, &elem.package_attr_name);

    // One block, not two, so the key column is computed across every
    // fact this package has rather than per field. The prose used to be
    // an unlabelled paragraph the consumer wrapped against a width it
    // read itself; it is a labelled fact now, and the renderer decides
    // how wide it may be.
    let mut fields = KeyVal::new();
    if !elem.package_pversion.is_empty() {
      fields =
        fields.with("Version", Value::text(elem.package_pversion.as_str()));
    }
    if let Some(description) = &elem.package_description {
      fields =
        fields.with("Description", Value::text(description.replace('\n', " ")));
    }
    // A hit with neither version nor description draws no block at all,
    // rather than an empty one: the previous shape printed nothing when
    // the description was absent, and an empty `KeyVal` would be a
    // silent behavioural change dressed as a port.
    if !fields.rows().is_empty() {
      common::print_block(Block::KeyVal(fields), sink);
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
