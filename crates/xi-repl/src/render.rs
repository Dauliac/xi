//! Value rendering: one colored line per [`ExprEvalResult`] kind (Phase 0),
//! plus Phase 2's structured tree view for attrset/list `Scalar` results
//! (`openspec/changes/xi-repl/tasks.md` task 6.2). The `Derivation` case
//! (task 6.3) and any derivation-shaped leaf found while walking a tree
//! (task 6.2's "using the shared renderer ... for any derivation-valued
//! leaf") both reuse [`xi_core::nix_value::render_name_version`], so a
//! package printed by `xi repl` - top-level or nested - and one printed by
//! `xi flake show` agree on how the name and version read.
//!
//! That link used to name `render_entry`, which is gone: it also drew the
//! inventory's flags (`default`, `dirty`), and every call from here passed
//! `is_default: false` with a clean tree, so the flags it rendered were
//! never reachable from a REPL result. The flags belong to the inventory
//! row, and the shared part - the only part this crate ever used - is the
//! name and its version.
//!
//! ## Tree rendering scope: non-interactive
//!
//! Task 6.2 names "expand/collapse" as a nice-to-have, explicitly allowing
//! a non-interactive nested/indented view as acceptable Phase 2 scope. This
//! module builds the latter: [`render_tree`] prints the whole structure at
//! once, fully expanded, with 2-space indentation per nesting level. There
//! is no fold/collapse interaction  -  by the time [`render`] is called, the
//! `reedline` prompt has already returned control for the *next* line, so
//! there is no live widget left to toggle against; building one would mean
//! a second interactive render loop over the printed result, which is out
//! of scope here.

use std::fmt::Write as _;

use xi_core::nix_value::{self, VersionInfo};
use xi_develop::daemon::protocol_v3::ExprEvalResult;

use crate::theme::{Palette, Role};

/// Render one [`ExprEvalResult`] as a single colored line, ready to print.
///
/// `palette` is a value, threaded from [`crate::args::ReplArgs::run`]; see
/// [`crate::theme`] for why it is not read from a global any more.
#[must_use]
pub fn render(palette: Palette, result: &ExprEvalResult) -> String {
  match result {
    // The shallow listing - what you get back when you type `pkgs` - is
    // a list of attribute *names*, so it takes the role an attribute name
    // takes anywhere else in this file (see `render_object`, where a key
    // is `Role::Identifier`). It carried `Role::Structural` from Phase 0
    // until bead `xi-bi97`'s review: that spelling read as emphasis while
    // `structural` was the loudest colour on the line, and as suppression
    // the moment `structural` became the most recessed rung. One
    // attribute name painted two ways depending on which code path
    // printed it is the drift the token layer exists to end.
    ExprEvalResult::Attrs(names) => {
      palette.inked(Role::Identifier, &names.join(", "))
    },
    ExprEvalResult::Derivation {
      name,
      version,
      description,
    } => {
      render_derivation(
        palette,
        name.as_deref(),
        version.as_deref(),
        description.as_deref(),
      )
    },
    ExprEvalResult::Scalar(value) => render_scalar(palette, value),
    ExprEvalResult::Lambda => palette.inked(Role::Keyword, "<lambda>"),
    ExprEvalResult::Thunk => palette.inked(Role::Thunk, "<thunk>"),
    ExprEvalResult::Unrepresentable => {
      palette.inked(Role::Warning, "<unrepresentable: contains a function>")
    },
    ExprEvalResult::Error { message } => palette.inked(Role::Error, message),
  }
}

fn render_derivation(
  palette: Palette,
  name: Option<&str>,
  version: Option<&str>,
  description: Option<&str>,
) -> String {
  let name = name.unwrap_or("<unnamed derivation>");
  let version_info = version.map(|v| {
    VersionInfo {
      version: v,
      dirty:   false,
    }
  });
  // `render_name_version`, not `render_entry`: this call site passed
  // `is_default: false` every time, so the flags it rendered were
  // never reachable from here. The flags are the inventory's, drawn
  // as the `flag` row; what this wanted was the name and its
  // version.
  let mut line =
    nix_value::render_name_version(name, version_info.map(|vi| vi.version));
  if let Some(desc) = description {
    // The recession *is* the dimming. The old spelling asked for a dim
    // attribute on top of a dim colour, which is two channels saying one
    // thing - and the second one is the one a terminal is free to ignore.
    //
    // The separator is a different matter, and a known defect that
    // cannot be fixed from inside this crate. A name and the prose that
    // qualifies it is a pair the design system already draws - the
    // component tier's inventory row, over `name`/`version`/
    // `description` - and what it puts between the two columns is the
    // semantic tier's qualifier rule: one constant, whose stated reason
    // for existing is that the separator used to be typed as text at
    // every site that needed it, so one of the copies could end up
    // spelled differently. This is one more such site. The rule is not
    // reachable from here: `xi-view` exports no qualifier rule, and
    // `xi-repl` is a consumer, so it may not name the semantic tier (see
    // `crate::theme`, "this is a hole, not a design"). Substituting a
    // glyph that *is* nameable (`xi_core::glyph`'s field separator or
    // its aside) would be a third spelling of one separator, and both of
    // those glyphs sit in `xtask`'s glyph list, so it would trade a byte
    // the gate cannot see for one it fails on. The port is for this
    // crate to hand an inventory-shaped view model up and let a renderer
    // the composition root owns draw it.
    //
    // Half of what that needed now exists and half still does not, so
    // the remainder is stated rather than left as "the facade should
    // carry the rule". `InventoryItem` carries a `facts` list as of bead
    // xi-0jfi, so the three facts this line joins - a name, a version,
    // a description - have homes and the separator between them is the
    // component tier's. What is still missing is a way to GET there:
    // `ReplArgs::run` is handed a `Palette` and not a `&dyn Renderer`,
    // and `Block::Inventory` is the wrong shape for one value anyway -
    // `Plain::write_inventory` emits an `inventory:` heading and a group
    // header above the row, which a one-value-per-line repl has nowhere
    // to put. A `Block` variant for a single typed value is the missing
    // piece, and it is a design decision with a stated cost: `Block` is
    // matched wildcard-free in three places, which is the property those
    // matches exist to have.
    let _ = write!(line, "  -  {}", palette.inked(Role::Dim, desc));
  }
  line
}

fn scalar_text(value: &serde_json::Value) -> String {
  match value {
    serde_json::Value::String(s) => s.clone(),
    other => other.to_string(),
  }
}

/// Render an `ExprEvalResult::Scalar`'s JSON payload: a non-empty attrset
/// or list goes through [`render_tree`]'s structured view (task 6.2); every
/// other shape (string, number, bool, null, and the degenerate empty
/// `{}`/`[]`, which `render_tree` itself renders as one-liners) keeps the
/// existing flat single-line rendering so Phase 0's established behavior
/// (e.g. a bare string result prints unquoted) does not change underfoot.
fn render_scalar(palette: Palette, value: &serde_json::Value) -> String {
  match value {
    serde_json::Value::Object(_) | serde_json::Value::Array(_) => {
      render_tree(palette, value, 0)
    },
    _ => palette.inked(Role::Text, &scalar_text(value)),
  }
}

/// Render `value` as a colorized, indented tree at nesting depth `level`
/// (`level` counts how many enclosing attrsets/lists this value sits
/// inside; the value's own closing delimiter is indented to `level`, its
/// children to `level + 1`  -  see the module doc comment for why this
/// stays non-interactive).
fn render_tree(
  palette: Palette,
  value: &serde_json::Value,
  level: usize,
) -> String {
  match value {
    serde_json::Value::Object(map) => render_object(palette, map, level),
    serde_json::Value::Array(items) => render_array(palette, items, level),
    serde_json::Value::String(s) => {
      palette.inked(Role::Text, &format!("{s:?}"))
    },
    serde_json::Value::Number(n) => palette.inked(Role::Number, &n.to_string()),
    // `true`/`false`/`null` are plain bound identifiers in Nix (not
    // keywords  -  see `crate::highlight`'s doc comment), but still take
    // three different roles here rather than the one an identifier takes:
    // `true`/`false` read as a verdict, which is the one place in a
    // rendered Nix value where a severity hue is honest, and `null` is an
    // absence rather than a boolean, so it recedes instead.
    serde_json::Value::Bool(true) => palette.inked(Role::BoolTrue, "true"),
    serde_json::Value::Bool(false) => palette.inked(Role::BoolFalse, "false"),
    serde_json::Value::Null => palette.inked(Role::Dim, "null"),
  }
}

/// Render a JSON object as a brace-delimited tree, unless it carries Nix's
/// `type = "derivation"` marker (the same convention
/// `xi_develop`'s `classify_wrapper` checks server-side for a *top-level*
/// result)  -  in which case it is rendered as one leaf line via
/// [`render_derivation`] instead of walked further.
///
/// A real derivation's attrset generally cannot survive this deep as plain
/// JSON (it carries function-valued attrs like `overrideAttrs`, which is
/// exactly why the daemon classifies a *top-level* derivation specially
/// before ever forcing full JSON serialization - see
/// `v3_handlers::classify_wrapper`). This still handles a derivation-shaped
/// leaf showing up nested: a JSON-safe subset of one (e.g. after
/// `removeAttrs`), or a future daemon revision that pre-flattens nested
/// derivations the same way.
fn render_object(
  palette: Palette,
  map: &serde_json::Map<String, serde_json::Value>,
  level: usize,
) -> String {
  if let Some(leaf) = derivation_leaf(palette, map) {
    return leaf;
  }
  if map.is_empty() {
    return palette.inked(Role::Structural, "{ }");
  }

  let indent = "  ".repeat(level + 1);
  let close_indent = "  ".repeat(level);
  let mut out = format!("{}\n", palette.inked(Role::Structural, "{"));
  for (key, val) in map {
    let _ = writeln!(
      out,
      "{indent}{} {} {};",
      palette.inked(Role::Identifier, key),
      palette.inked(Role::Structural, "="),
      render_tree(palette, val, level + 1)
    );
  }
  let _ = write!(
    out,
    "{close_indent}{}",
    palette.inked(Role::Structural, "}")
  );
  out
}

/// Render a JSON array as a bracket-delimited tree, one element per line
/// (no separators between elements, matching Nix list syntax rather than
/// JSON's commas).
fn render_array(
  palette: Palette,
  items: &[serde_json::Value],
  level: usize,
) -> String {
  if items.is_empty() {
    return palette.inked(Role::Structural, "[ ]");
  }

  let indent = "  ".repeat(level + 1);
  let close_indent = "  ".repeat(level);
  let mut out = format!("{}\n", palette.inked(Role::Structural, "["));
  for item in items {
    let _ = writeln!(out, "{indent}{}", render_tree(palette, item, level + 1));
  }
  let _ = write!(
    out,
    "{close_indent}{}",
    palette.inked(Role::Structural, "]")
  );
  out
}

/// If `map` carries Nix's `type = "derivation"` marker, render it as one
/// leaf line via [`render_derivation`] (which defers to
/// [`xi_core::nix_value::render_name_version`])  -  `None` for every other
/// attrset, which [`render_object`] then walks normally.
fn derivation_leaf(
  palette: Palette,
  map: &serde_json::Map<String, serde_json::Value>,
) -> Option<String> {
  if map.get("type").and_then(serde_json::Value::as_str) != Some("derivation") {
    return None;
  }
  let name = map.get("name").and_then(serde_json::Value::as_str);
  let version = map.get("version").and_then(serde_json::Value::as_str);
  let description = map
    .get("meta")
    .and_then(serde_json::Value::as_object)
    .and_then(|meta| meta.get("description"))
    .and_then(serde_json::Value::as_str);
  Some(render_derivation(palette, name, version, description))
}

/// Strip ANSI escape sequences (CSI codes) out of a rendered string.
///
/// Not this renderer's own colour, which is what the doc comment here
/// used to claim. Since bead `xi-bi97` the preview pane asks [`render`]
/// for `Palette::plain`, which resolves every role and emits no escape
/// byte, so by the time [`crate::completion`] calls this there is nothing
/// of *ours* left to strip. The two tests that hold that are the braces
/// (`a_plain_palette_renders_the_same_text_with_no_escapes` below, and
/// `crate::theme`'s `a_plain_palette_emits_no_escape_byte`); this is the
/// belt.
///
/// What the belt is for is the escape this renderer did not write: one
/// carried by the *evaluated value*. A Nix string read off disk, or a
/// `meta.description` somebody coloured by hand, arrives here as content,
/// and a palette has nothing to say about content - no choice of ink
/// un-writes a byte that came from the expression the operator typed.
/// That text goes on to `reedline`'s `IdeMenu` description box, which
/// measures width with `unicode_width`, has no notion of ANSI escapes,
/// and would count their bytes as visible columns, corrupting the box's
/// wrapping and padding. So this is a sanitiser of untrusted text, and
/// dropping it would cost the one thing the palette cannot cover.
///
/// The `\u{1b}` below is one of this file's two bytes allowlisted under
/// `xtask`'s `formatting-outside-layers` gate (bead `xi-txm6.8.5`). It is
/// the `xi-nixlog` ANSI-reader shape: a *parser* of escapes somebody else
/// wrote, which a text scan cannot tell from a site that decided to emit
/// one. Whether a parser should be exempt is a spec question, not a port,
/// so the byte stays visible rather than hidden behind a `const`.
#[must_use]
pub(crate) fn strip_ansi(input: &str) -> String {
  let mut out = String::with_capacity(input.len());
  let mut chars = input.chars();
  while let Some(ch) = chars.next() {
    if ch != '\u{1b}' {
      out.push(ch);
      continue;
    }
    // Only a `CSI` sequence (`ESC` `[` ... final byte in 0x40..=0x7E, `m`
    // for the SGR codes a palette emits) is swallowed whole. A lone `ESC`
    // not followed by `[` is not a sequence this renderer ever produces,
    // but passes the following char through rather than dropping it.
    match chars.next() {
      Some('[') => {
        for c in chars.by_ref() {
          if ('\u{40}'..='\u{7e}').contains(&c) {
            break;
          }
        }
      },
      Some(other) => out.push(other),
      None => {},
    }
  }
  out
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::theme::ThemeName;

  /// The palette every test below renders with, named once so a failure
  /// says which theme it is talking about.
  fn palette() -> Palette {
    Palette::of(ThemeName::Default)
  }

  #[test]
  fn attrs_take_the_identifier_role_and_are_comma_joined() {
    let rendered = render(
      palette(),
      &ExprEvalResult::Attrs(vec!["a".into(), "b".into()]),
    );
    assert!(rendered.contains("a, b"));
    assert_eq!(
      rendered,
      palette().inked(Role::Identifier, "a, b"),
      "the shallow listing is attribute names, so it must paint like one"
    );
  }

  #[test]
  fn an_attribute_name_paints_the_same_whichever_path_printed_it() {
    // `pkgs` typed at the prompt returns `Attrs`; the same name nested in
    // a value arrives through `render_object`. Two code paths, one kind
    // of thing, one ink - the property that was false until bead
    // `xi-bi97`'s review, when the shallow listing was `Role::Structural`
    // and a tree key was `Role::Identifier`.
    let shallow = render(palette(), &ExprEvalResult::Attrs(vec!["a".into()]));
    let nested = render_tree(palette(), &serde_json::json!({ "a": 1 }), 0);
    let key = palette().inked(Role::Identifier, "a");
    assert_eq!(shallow, key);
    assert!(
      nested.contains(&key),
      "a tree key must carry the same ink: {nested:?}"
    );
  }

  #[test]
  fn derivation_falls_back_to_placeholder_name() {
    let rendered = render(palette(), &ExprEvalResult::Derivation {
      name:        None,
      version:     None,
      description: None,
    });
    assert!(rendered.contains("<unnamed derivation>"));
  }

  #[test]
  fn derivation_includes_description() {
    let rendered = render(palette(), &ExprEvalResult::Derivation {
      name:        Some("hello".into()),
      version:     Some("2.12".into()),
      description: Some("a friendly program".into()),
    });
    assert!(rendered.contains("hello"));
    assert!(rendered.contains("2.12"));
    assert!(rendered.contains("a friendly program"));
  }

  /// The whole derivation line, pinned, separator included.
  ///
  /// `derivation_includes_description` above asks only whether each piece
  /// is somewhere in the string, which is true of any separator at all.
  /// This names the one that is actually printed, so the day the
  /// qualifier rule becomes reachable from a consumer (see the comment in
  /// `render_derivation`) the port has exactly one assertion to change
  /// instead of a `contains` that would keep passing over the drift.
  #[test]
  fn the_description_separator_is_typed_here_and_nowhere_else() {
    let rendered = render(palette(), &ExprEvalResult::Derivation {
      name:        Some("hello".into()),
      version:     Some("2.12".into()),
      description: Some("a friendly program".into()),
    });
    assert_eq!(strip_ansi(&rendered), "hello (2.12)  -  a friendly program");
  }

  #[test]
  fn scalar_string_is_unquoted() {
    let rendered = render(
      palette(),
      &ExprEvalResult::Scalar(serde_json::json!("plain")),
    );
    assert!(rendered.contains("plain"));
    assert!(!rendered.contains('"'));
  }

  #[test]
  fn scalar_number_round_trips() {
    let rendered =
      render(palette(), &ExprEvalResult::Scalar(serde_json::json!(42)));
    assert!(rendered.contains('4'));
  }

  #[test]
  fn empty_attrset_is_a_one_liner() {
    let rendered =
      render(palette(), &ExprEvalResult::Scalar(serde_json::json!({})));
    assert_eq!(strip_ansi(&rendered), "{ }");
  }

  #[test]
  fn empty_list_is_a_one_liner() {
    let rendered =
      render(palette(), &ExprEvalResult::Scalar(serde_json::json!([])));
    assert_eq!(strip_ansi(&rendered), "[ ]");
  }

  #[test]
  fn nonempty_attrset_renders_as_an_indented_tree() {
    let rendered = render(
      palette(),
      &ExprEvalResult::Scalar(serde_json::json!({ "a": 1, "b": "two" })),
    );
    let stripped = strip_ansi(&rendered);
    assert_eq!(
      stripped, "{\n  a = 1;\n  b = \"two\";\n}",
      "keys print in sorted order (serde_json's default BTreeMap), one per \
       indented line, strings quoted unlike the flat top-level case"
    );
  }

  #[test]
  fn nested_attrset_indents_one_level_deeper_and_aligns_its_closing_brace() {
    let rendered = render(
      palette(),
      &ExprEvalResult::Scalar(serde_json::json!({
        "outer": { "inner": 1 },
      })),
    );
    let stripped = strip_ansi(&rendered);
    assert_eq!(
      stripped, "{\n  outer = {\n    inner = 1;\n  };\n}",
      "the nested closing brace should align under `outer`'s indent, not \
       under the root's"
    );
  }

  #[test]
  fn list_renders_one_element_per_line_with_no_separators() {
    let rendered = render(
      palette(),
      &ExprEvalResult::Scalar(serde_json::json!([1, 2, 3])),
    );
    let stripped = strip_ansi(&rendered);
    assert_eq!(stripped, "[\n  1\n  2\n  3\n]");
  }

  #[test]
  fn true_false_and_null_each_get_a_distinct_role_in_a_tree() {
    let nested = serde_json::json!([true, false, null]);
    let rendered = render(palette(), &ExprEvalResult::Scalar(nested));
    let stripped = strip_ansi(&rendered);
    assert_eq!(stripped, "[\n  true\n  false\n  null\n]");

    // Each of the three carries different ANSI styling - verified on
    // the *unstripped* string, since `true`/`false`/`null`'s shared
    // "plain bound identifier" status in Nix (see the match arm's doc
    // comment) does not mean they should look the same in the tree
    // view, which is exactly what was reported (null and the booleans
    // were both plain blue before, indistinguishable at a glance).
    let colored =
      |v: serde_json::Value| render(palette(), &ExprEvalResult::Scalar(v));
    let true_rendered = colored(serde_json::json!({ "x": true }));
    let false_rendered = colored(serde_json::json!({ "x": false }));
    let null_rendered = colored(serde_json::json!({ "x": null }));
    assert_ne!(true_rendered, false_rendered);
    assert_ne!(true_rendered, null_rendered);
    assert_ne!(false_rendered, null_rendered);
  }

  #[test]
  fn the_three_tree_roles_resolve_the_inks_their_intentions_claim() {
    // Not "they differ", which the test above already has: the actual
    // resolution, named. `true` wears the success glyph's intention,
    // `false` the failed one, and `null` the aside's recession - so a
    // change in `theme.rs`'s role table shows up here as a diff rather
    // than as a silently different colour on a terminal.
    let palette = palette();
    let rendered = render(
      palette,
      &ExprEvalResult::Scalar(serde_json::json!([true, false, null])),
    );
    for (role, text) in [
      (Role::BoolTrue, "true"),
      (Role::BoolFalse, "false"),
      (Role::Dim, "null"),
    ] {
      assert!(
        rendered.contains(&palette.inked(role, text)),
        "{text} should be painted as {}",
        role.name()
      );
    }
  }

  #[test]
  fn a_plain_palette_renders_the_same_text_with_no_escapes() {
    // The property `crate::completion`'s preview pane depends on: the
    // text is the text, and only the bytes around it change.
    let value = serde_json::json!({ "a": 1, "b": [true, null] });
    let colored = render(palette(), &ExprEvalResult::Scalar(value.clone()));
    let plain = render(Palette::plain(), &ExprEvalResult::Scalar(value));
    assert_eq!(strip_ansi(&colored), plain);
    assert!(!plain.contains('\u{1b}'));
  }

  #[test]
  fn two_palettes_do_not_leak_into_one_another() {
    // The regression the `OnceLock` this replaced could not have passed:
    // it resolved once per process, so the second theme asked for was
    // silently the first theme rendered.
    let dracula = Palette::of(ThemeName::Dracula);
    let nord = Palette::of(ThemeName::Nord);
    let result = ExprEvalResult::Error {
      message: "undefined variable 'foo'".into(),
    };

    let first = render(dracula, &result);
    let second = render(nord, &result);
    let first_again = render(dracula, &result);

    assert_ne!(first, second, "two themes must not render one set of bytes");
    assert_eq!(
      first, first_again,
      "and rendering with the second must not have changed the first"
    );
    assert_eq!(strip_ansi(&first), strip_ansi(&second));
  }

  #[test]
  fn derivation_shaped_leaf_within_a_tree_uses_the_shared_renderer() {
    let rendered = render(
      palette(),
      &ExprEvalResult::Scalar(serde_json::json!({
        "pkg": {
          "type": "derivation",
          "name": "hello",
          "version": "2.12",
          "meta": { "description": "a friendly program" },
        },
      })),
    );
    let stripped = strip_ansi(&rendered);
    assert!(stripped.contains("hello"));
    assert!(stripped.contains("2.12"));
    assert!(stripped.contains("a friendly program"));
    // Rendered via the shared renderer, not dumped as a raw attrset: the
    // JSON-only field names must not leak into the printed line.
    assert!(!stripped.contains("type"));
    assert!(!stripped.contains("derivation"));
  }

  #[test]
  fn derivation_shaped_value_at_the_top_level_also_uses_the_shared_renderer() {
    // Defensive: a `Scalar` whose JSON *is itself* derivation-shaped (not
    // nested) should not print as a raw attrset either, even though this
    // path is normally pre-emptied by the daemon's own `Derivation`
    // classification for a genuine top-level derivation.
    let rendered = render(
      palette(),
      &ExprEvalResult::Scalar(serde_json::json!({
        "type": "derivation",
        "name": "hello",
        "version": "2.12",
      })),
    );
    let stripped = strip_ansi(&rendered);
    assert!(stripped.contains("hello"));
    assert!(stripped.contains("2.12"));
    assert!(!stripped.contains('{'));
  }

  #[test]
  fn lambda_and_thunk_have_distinct_placeholders() {
    assert!(render(palette(), &ExprEvalResult::Lambda).contains("<lambda>"));
    assert!(render(palette(), &ExprEvalResult::Thunk).contains("<thunk>"));
  }

  #[test]
  fn error_message_is_preserved() {
    let rendered = render(palette(), &ExprEvalResult::Error {
      message: "undefined variable 'foo'".into(),
    });
    assert!(rendered.contains("undefined variable 'foo'"));
  }

  #[test]
  fn strip_ansi_removes_real_render_output_escapes() {
    let rendered = render(
      palette(),
      &ExprEvalResult::Attrs(vec!["a".into(), "b".into()]),
    );
    assert!(rendered.contains('\u{1b}'), "the fixture must be coloured");
    let stripped = strip_ansi(&rendered);
    assert_eq!(stripped, "a, b");
  }

  #[test]
  fn strip_ansi_is_a_no_op_on_plain_text() {
    assert_eq!(strip_ansi("plain text, no codes"), "plain text, no codes");
  }

  #[test]
  fn strip_ansi_handles_multiple_sgr_sequences_in_one_string() {
    let palette = palette();
    let colored = palette.inked(Role::Text, "hello")
      + " - "
      + &palette.inked(Role::Dim, "world");
    assert_eq!(strip_ansi(&colored), "hello - world");
  }
}
