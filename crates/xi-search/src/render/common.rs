use std::sync::OnceLock;

use regex::Regex;
use subprocess::Redirection;
use tracing::warn;
use xi_core::{
  command::{CommandKind, NixCommand},
  sink::{Sink, Stream},
};
use xi_view::{Block, Plain, Renderer as _, Report, View, ViewName};

static HYPERLINKS_SUPPORTED: OnceLock<bool> = OnceLock::new();

/// `text`, wrapped in an OSC-8 hyperlink to `link` where the terminal
/// supports one.
///
/// Monochrome since task 14.2: the label used to be wrapped in a dim/reset
/// SGR pair taken from `xi_core::style::color`, which was the workspace's
/// second styling vocabulary and the one the inventory gate cannot see. The
/// OSC-8 sequence itself is not styling - it carries the link target, not
/// an ink - so it stays until the capability cascade of task 4.3 owns the
/// decision.
pub(super) fn hyperlink(text: &str, link: &str) -> String {
  let hyperlinks =
    *HYPERLINKS_SUPPORTED.get_or_init(supports_hyperlinks::supports_hyperlinks);

  if hyperlinks {
    format!("\x1b]8;;{link}\x1b\\{text}\x1b]8;;\x1b\\")
  } else {
    text.to_owned()
  }
}

pub(super) fn print_field_link(label: &str, url: &str, sink: &Sink) {
  print_field_hyperlink(label, url, url, sink);
}

pub(super) fn print_field_hyperlink(
  label: &str,
  text: &str,
  link: &str,
  sink: &Sink,
) {
  // One write where there used to be two: the pair assembled a single
  // line between them, and the bytes are unchanged.
  sink.line(
    Stream::Out,
    format_args!("  {label}: {}", hyperlink(text, link)),
  );
}

/// Draw `block` into `sink`, one line at a time.
///
/// # What used to be here, and why it went
///
/// `print_wrapped` and `print_wrapped_field`, which both called
/// `textwrap::wrap(.., Options::with_termwidth())`. Two defects in one
/// expression. `textwrap` is in the presentation set the architecture
/// gate permits only to the three design-system crates and `xi-live`, so
/// a consumer naming it is presentation above the facade. The worse half
/// is `with_termwidth`: it reads the terminal ITSELF, here, so this crate
/// held FOUR independent measurements of a width that is supposed to be
/// taken once at the composition root and passed down as a `Measure`.
/// Four, not the three a brief of this port counted: two here, one per
/// function, and two in `offline.rs`. The miss was not a grep that is
/// too narrow. All four said `textwrap::wrap(` on a single line, so
/// `git grep "textwrap::wrap(" -- crates/xi-search/` returns all four;
/// the one left out was `print_wrapped_field`, a whole second function.
/// `crates/xi-view/src/lib.rs` lists `textwrap` among the crates the
/// facade will never name, so the wrap cannot be re-imported through it
/// either: wrapping is a renderer's job, which is exactly what
/// `Note`'s own doc on the facade says.
///
/// So the consumer stops wrapping and hands over the text. The labelled
/// fields it used to wrap are a [`Block::KeyVal`], and the renderer
/// computes the key column from the block's own rows - which is why the
/// hand-built `" ".repeat(prefix.chars().count())` continuation indent
/// went with it.
///
/// # Why `Plain`
///
/// `xi search` is dispatched as `args.run(&sink)` from
/// `crates/xi/src/interface.rs:744`, so no `&dyn Renderer` reaches this
/// crate. Per the ruling on bead xi-dqc4 a `Plain` built here is an
/// acceptable documented intermediate while that holds; it becomes an
/// argument the day the composition root threads a renderer down, and
/// nothing else in this module has to change when it does.
///
/// # What the operator loses today, stated rather than hidden
///
/// `Plain` does not wrap, so a description longer than the terminal
/// overhangs instead of folding. The component tier would *fit* it
/// (truncate with a stated elision) rather than fold it, because
/// `Value::Text` goes through `Pen::fitted`; only `Note`, `Frame` notes
/// and `UsageBlock::about` are wrapped there. Either way the decision is
/// now the renderer's and is taken once, which is the property that was
/// missing.
pub fn print_block(block: Block, sink: &Sink) {
  let view = View::report(ViewName::StatusReport, Report::new().with(block));
  for line in Plain::bare().render_to_string(&view).lines() {
    sink.line(Stream::Out, line);
  }
}

pub(super) fn strip_html(html: &str) -> String {
  static HTML_TAG: OnceLock<Regex> = OnceLock::new();
  let re = HTML_TAG.get_or_init(|| {
    Regex::new(r"<[^>]*>").unwrap_or_else(|err| {
      warn!("invalid HTML strip regex: {err}");
      #[allow(clippy::expect_used)]
      Regex::new("$^").expect("Regex $^ should always be valid")
    })
  });
  re.replace_all(html, "").trim().to_string()
}

pub(super) fn resolve_nixpkgs_path(channel: &str) -> String {
  let flake_ref = if channel == "nixos-unstable" {
    "github:NixOS/nixpkgs/nixos-unstable".to_string()
  } else if channel.starts_with("nixos-") {
    format!("github:NixOS/nixpkgs/{channel}")
  } else {
    "nixpkgs".to_string()
  };

  let flake_path = format!("{flake_ref}#path");
  capture_nix_eval(&["--raw", &flake_path])
    .or_else(|| capture_nix_eval(&["-f", "<nixpkgs>", "path"]))
    .unwrap_or_default()
}

fn capture_nix_eval(args: &[&str]) -> Option<String> {
  let capture = NixCommand::new(CommandKind::Eval)
    .args(args)
    .to_exec()
    .stderr(Redirection::None)
    .stdout(Redirection::Pipe)
    .capture()
    .ok()?;

  capture
    .exit_status
    .success()
    .then(|| capture.stdout_str().trim().to_string())
    .filter(|path| !path.is_empty())
}
