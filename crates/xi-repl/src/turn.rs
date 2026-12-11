//! A repl turn as a `session.repl` [`ReplTurn`].
//!
//! Task 12.2, first half. [`classify`] is pure: it maps what the daemon
//! answered into the view model, naming the kind of the value **as a
//! word**. No palette, no terminal, no tier.
//!
//! # The defect this removes
//!
//! `xi-output-reference` states it: "`session.repl` MUST state the kind of
//! each result in words, not only by colour, so the classification
//! survives at Tier 0", and its scenario names what is wrong today, that
//! "the classification the daemon returns is spent only on choosing a
//! colour, so Tier 0 loses it entirely".
//!
//! `render.rs` is that defect, by its own description: "one colored line
//! per [`ExprEvalResult`] kind". The sharpest case is
//! [`ExprEvalResult::Attrs`], which renders as nothing but the joined
//! attribute names in `Role::Identifier`. Strip the colour and `pkgs`
//! answering with three names is indistinguishable from a string
//! containing commas. Neither the kind nor the count survives.
//!
//! `Lambda`, `Thunk` and `Unrepresentable` already print a word today
//! (`<lambda>`, `<thunk>`, `<unrepresentable: contains a function>`), so
//! this module reuses those spellings rather than inventing new operator
//! facing vocabulary. `Attrs`, `Scalar` and `Derivation` had no word at
//! all and gain one.
//!
//! # Why this rests on seven observed shapes
//!
//! [`ExprEvalResult`] carries seven variants, and before task 13.3 only
//! two of them had ever been captured from a real daemon. The other five,
//! including `Unrepresentable`, were rendered by code nobody had seen
//! produce them. The corpus at
//! `crates/xi-develop/tests/corpus/expr-eval/` now holds one capture per
//! variant, taken through a genuine `nix eval`.
//!
//! [`kind_word`] is an exhaustive `match` with no wildcard arm, so an
//! eighth variant stops this file compiling until it is given a word.
//! That is deliberate: a `_ =>` arm here would silently classify a new
//! shape as whatever the fallback said, which is the same class of defect
//! as spending the classification on a colour.
//!
//! # Where this stops
//!
//! [`ExprEvalResult::Error`] maps to [`TurnResult::Failed`], which is a
//! one-line summary and is the honest model for it. RENDERING that failed
//! turn is not done here. Its scenario requires "a Headline and Remedies"
//! and that "the full failure report is not used", and the renderer that
//! produces a Headline is what section 8 owes and has not delivered on
//! any branch (bead `xi-27kt`). Building a second one beside it would be
//! two failure renderers, which is worse than none.
//!
//! # And where it stops in production, which is sooner than it reads
//!
//! MEASURED while sizing bead xi-oqbm, and recorded because the module
//! doc above reads as though this is what `xi repl` prints. It is not.
//! Nothing in `crates/` calls [`turn`] or [`classify`]: `lib.rs`'s
//! `pub mod turn;` is the only reference to the module, and
//! `session::evaluate` still writes `render::render(palette, &result)`.
//! So the Tier-0 classification this file exists to deliver reaches no
//! operator, and the defect it "removes" is still the one shipping.
//!
//! That bounds xi-oqbm, which wants `TurnResult::Value::rendered` to
//! stop being a pre-formatted `String`. Changing it would fix a spelling
//! nobody reads, and the spellings the bead compares are not symmetric:
//! `body_text` below is dead and `render::render_derivation` is live,
//! and the live one never builds a `ReplTurn` at all - it composes
//! bytes from a `Palette` and hands them to the sink. The facade is not
//! between `xi repl` and the screen yet, so re-typing a facade field
//! cannot be the fix. Closing the loop is `session` going through a
//! renderer; see `render.rs` for what is missing on that side.
//!
//! The bead also counts one spelling short, and the one it misses is
//! live. `doc::render_package_doc` is a THIRD join of the same three
//! facts - the name and version through
//! `xi_core::nix_value::render_name_version`, then the prose on its own
//! line in `Role::Dim` - and `session::evaluate` dispatches `:doc` to
//! it at `session.rs:476`. So the live joins are `render.rs` and
//! `doc.rs`, and the bead examined neither.

use xi_develop::daemon::protocol_v3::ExprEvalResult;
use xi_view::{ReplTurn, TurnResult};

/// The kind of a result, as a word.
///
/// Exhaustive on purpose. See the module docs: a wildcard arm would let a
/// new variant inherit a word that does not describe it.
#[must_use]
pub const fn kind_word(result: &ExprEvalResult) -> &'static str {
  match result {
    ExprEvalResult::Attrs(_) => "attribute set",
    ExprEvalResult::Derivation { .. } => "derivation",
    // A `Scalar` carries whatever JSON the evaluator produced, so its
    // kind is the JSON type's nix name rather than one fixed word.
    ExprEvalResult::Scalar(value) => scalar_kind(value),
    ExprEvalResult::Lambda => "lambda",
    ExprEvalResult::Thunk => "thunk",
    ExprEvalResult::Unrepresentable => "unrepresentable",
    ExprEvalResult::Error { .. } => "error",
  }
}

/// The nix name for a JSON value's type.
const fn scalar_kind(value: &serde_json::Value) -> &'static str {
  match value {
    serde_json::Value::Object(_) => "attribute set",
    serde_json::Value::Array(_) => "list",
    serde_json::Value::String(_) => "string",
    serde_json::Value::Number(_) => "number",
    serde_json::Value::Bool(_) => "boolean",
    serde_json::Value::Null => "null",
  }
}

/// How many members a result has, when that is a meaningful question.
///
/// `None` for a value with no membership. A count is part of what has to
/// survive Tier 0 for an attribute set, per the scenario.
#[must_use]
pub fn member_count(result: &ExprEvalResult) -> Option<usize> {
  match result {
    ExprEvalResult::Attrs(names) => Some(names.len()),
    ExprEvalResult::Scalar(serde_json::Value::Object(map)) => Some(map.len()),
    ExprEvalResult::Scalar(serde_json::Value::Array(items)) => {
      Some(items.len())
    },
    _ => None,
  }
}

/// What a result turns into, with its kind stated in words.
///
/// Pure. `rendered` carries the value's own text, prefixed by the member
/// count where there is one, so both the kind and the count are in the
/// characters rather than in the colour.
#[must_use]
pub fn classify(result: &ExprEvalResult) -> TurnResult {
  if let ExprEvalResult::Error { message } = result {
    return TurnResult::Failed {
      summary: message.lines().next().unwrap_or(message).to_owned(),
    };
  }

  let rendered = match (member_count(result), body_text(result)) {
    (Some(1), Some(body)) => format!("1 member: {body}"),
    (Some(n), Some(body)) => format!("{n} members: {body}"),
    (Some(1), None) => "1 member".to_owned(),
    (Some(n), None) => format!("{n} members"),
    (None, Some(body)) => body,
    (None, None) => String::new(),
  };

  TurnResult::Value {
    type_name: kind_word(result).to_owned(),
    rendered,
  }
}

/// The value's own text, where it has one worth printing.
fn body_text(result: &ExprEvalResult) -> Option<String> {
  match result {
    ExprEvalResult::Attrs(names) if names.is_empty() => None,
    ExprEvalResult::Attrs(names) => Some(names.join(", ")),
    ExprEvalResult::Derivation {
      name,
      version,
      description,
    } => {
      let mut text = name.clone().unwrap_or_else(|| "<unnamed>".to_owned());
      if let Some(version) = version {
        text.push('-');
        text.push_str(version);
      }
      if let Some(description) = description {
        text.push_str(" (");
        text.push_str(description);
        text.push(')');
      }
      Some(text)
    },
    ExprEvalResult::Scalar(value) => Some(value.to_string()),
    // Fully described by their kind word; repeating it in the body would
    // print `lambda lambda`. `Error` never reaches here, because
    // `classify` returns a `Failed` before calling this, but the match
    // stays exhaustive so a new variant cannot default silently.
    ExprEvalResult::Lambda
    | ExprEvalResult::Thunk
    | ExprEvalResult::Unrepresentable
    | ExprEvalResult::Error { .. } => None,
  }
}

/// One turn: what was typed, and what came back.
#[must_use]
pub fn turn(input: impl Into<String>, result: &ExprEvalResult) -> ReplTurn {
  ReplTurn {
    input:  input.into(),
    result: classify(result),
  }
}

#[cfg(test)]
#[allow(
  clippy::unwrap_used,
  clippy::expect_used,
  clippy::panic,
  clippy::missing_panics_doc
)]
mod tests {
  use serde_json::json;

  use super::*;

  /// Every shape the daemon can answer with, one per variant.
  ///
  /// The same seven the corpus at
  /// `crates/xi-develop/tests/corpus/expr-eval/` captured from a real
  /// `nix eval`. Constructed here rather than read from there, because a
  /// fixture belongs to the crate that tests it; the corpus is the
  /// evidence that these shapes occur, and [`kind_word`]'s exhaustive
  /// match is what keeps this list complete.
  fn every_shape() -> Vec<ExprEvalResult> {
    vec![
      ExprEvalResult::Attrs(vec![
        "a".to_owned(),
        "b".to_owned(),
        "c".to_owned(),
      ]),
      ExprEvalResult::Derivation {
        name:        Some("demo".to_owned()),
        version:     Some("1.2.3".to_owned()),
        description: Some("A demo derivation".to_owned()),
      },
      ExprEvalResult::Scalar(json!({ "a": 1 })),
      ExprEvalResult::Lambda,
      ExprEvalResult::Thunk,
      ExprEvalResult::Unrepresentable,
      ExprEvalResult::Error {
        message: "error: attribute 'nope' missing\n  at «string»:1:1"
          .to_owned(),
      },
    ]
  }

  /// The text a Tier 0 reader actually sees: no colour, nothing else.
  fn tier_zero_text(result: &ExprEvalResult) -> String {
    match classify(result) {
      TurnResult::Value {
        type_name,
        rendered,
      } => format!("{type_name} {rendered}"),
      TurnResult::Failed { summary } => summary,
    }
  }

  /// Scenario: Kind survives without colour.
  ///
  /// GIVEN a repl turn evaluating to an attribute set of three members
  /// WHEN it is rendered at Tier 0
  /// THEN the kind and the member count are still stated
  #[test]
  fn kind_survives_without_colour() {
    let three = ExprEvalResult::Attrs(vec![
      "hello".to_owned(),
      "world".to_owned(),
      "jq".to_owned(),
    ]);

    let text = tier_zero_text(&three);

    assert!(
      text.contains("attribute set"),
      "the kind is stated as a word: {text}"
    );
    assert!(text.contains('3'), "the member count is stated: {text}");
    assert!(
      text.contains("hello"),
      "and the names are still there: {text}"
    );

    // The point of the scenario: none of that came from a colour. There
    // is no palette in this module, so the characters above are all a
    // Tier 0 reader gets, and they carry the classification.
    assert_eq!(text, "attribute set 3 members: hello, world, jq");
  }

  /// The control for the scenario above.
  ///
  /// Without it, `contains("3")` could pass on an unrelated digit and
  /// `contains("attribute set")` on a hardcoded prefix. A one-member set
  /// and a differently-sized one must disagree, and the count must track
  /// the input rather than being decoration.
  #[test]
  fn the_member_count_tracks_the_value() {
    let one = ExprEvalResult::Attrs(vec!["only".to_owned()]);
    let five = ExprEvalResult::Attrs(
      (0..5).map(|i| format!("n{i}")).collect::<Vec<_>>(),
    );

    assert_eq!(member_count(&one), Some(1));
    assert_eq!(member_count(&five), Some(5));
    assert!(tier_zero_text(&one).contains("1 member:"));
    assert!(tier_zero_text(&five).contains("5 members:"));
    assert!(
      !tier_zero_text(&one).contains("1 members"),
      "one member is singular"
    );
  }

  /// Every one of the seven shapes states a kind, and the words are
  /// distinct enough to tell the shapes apart without colour.
  #[test]
  fn every_shape_states_its_kind_in_words() {
    for shape in every_shape() {
      let word = kind_word(&shape);
      assert!(!word.is_empty(), "every shape has a word: {shape:?}");

      let text = tier_zero_text(&shape);
      assert!(!text.trim().is_empty(), "and prints something: {shape:?}");

      // An Error becomes a Failed summary, which carries the evaluator's
      // own words rather than the kind word, so it is exempt from the
      // containment check below.
      if !matches!(shape, ExprEvalResult::Error { .. }) {
        assert!(
          text.contains(word),
          "the kind word appears in the text for {shape:?}: {text}"
        );
      }
    }
  }

  /// `Unrepresentable` is the shape nothing had ever observed before the
  /// corpus existed, so it gets its own assertion rather than being
  /// covered only by the loop.
  #[test]
  fn unrepresentable_is_named_rather_than_blank() {
    let text = tier_zero_text(&ExprEvalResult::Unrepresentable);
    assert_eq!(text.trim(), "unrepresentable");
    assert_eq!(
      classify(&ExprEvalResult::Unrepresentable),
      TurnResult::Value {
        type_name: "unrepresentable".to_owned(),
        rendered:  String::new(),
      },
      "no body, because the kind word is the whole description"
    );
  }

  /// A scalar's kind is its JSON type's nix name, not one fixed word.
  #[test]
  fn a_scalar_reports_the_type_it_actually_holds() {
    let cases = [
      (json!("text"), "string"),
      (json!(42), "number"),
      (json!(true), "boolean"),
      (json!(null), "null"),
      (json!([1, 2]), "list"),
      (json!({ "a": 1, "b": 2 }), "attribute set"),
    ];
    for (value, expected) in cases {
      let shape = ExprEvalResult::Scalar(value.clone());
      assert_eq!(kind_word(&shape), expected, "for {value}");
    }
  }

  /// An error becomes a one-line summary, not a full report.
  ///
  /// The model half of the failed-turn scenario. The RENDERING half, at
  /// one indent with a Headline and Remedies, is section 8's failure
  /// renderer and is deliberately not built here.
  #[test]
  fn an_error_becomes_a_one_line_summary() {
    let multi = ExprEvalResult::Error {
      message: "error: attribute 'nope' missing\n  at «string»:1:1\n  more"
        .to_owned(),
    };
    let TurnResult::Failed { summary } = classify(&multi) else {
      panic!("an error is a failed turn");
    };
    assert_eq!(summary, "error: attribute 'nope' missing");
    assert!(!summary.contains('\n'), "one line, not a report");
  }

  /// A turn pairs what was typed with what came back.
  #[test]
  fn a_turn_keeps_the_input_beside_the_result() {
    let t = turn("pkgs.hello", &ExprEvalResult::Lambda);
    assert_eq!(t.input, "pkgs.hello");
    assert_eq!(t.result, TurnResult::Value {
      type_name: "lambda".to_owned(),
      rendered:  String::new(),
    });
  }
}
