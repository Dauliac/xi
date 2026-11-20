//! Bead xi-unv7: a list of names crosses the facade as a list, and the
//! renderer decides what goes between two of them.
//!
//! `crates/xi-search/src/offline.rs` wrote `rec.packages.join(", ")`
//! with a comment admitting it: everything else in that crate stopped
//! formatting bytes when `textwrap` came out, and this one site could
//! not, because `Value` had `Text`, `Count`, `Absent`, `State`, `Path`
//! and `Origin` and nowhere to put a list. `Value::List` closes it.
//!
//! # Why these scenarios are about `Plain` and not only about `Line`
//!
//! Because `Plain` is the renderer the operator actually gets here.
//! `xi search` is dispatched as `args.run(&sink)`, no `&dyn Renderer`
//! reaches `xi-search`, and `render::common::print_block` draws through
//! `Plain::bare()`. So a facade variant that only `Line` knew how to
//! draw would have DELETED the package column from the one output that
//! exists, which is the mistake bd:xi-xoz7 records twice: `Plain` keeps
//! `description` and drops version, kind, default and dirty, and two
//! ports were correctly declined on exactly that measurement.
//!
//! The first scenario is therefore the load-bearing one. It is not
//! "the list renders"; it is "the list renders *through this renderer*,
//! with every name still in it".

#![cfg(feature = "plain")]
#![allow(
  clippy::expect_used,
  clippy::missing_panics_doc,
  clippy::panic,
  clippy::unwrap_used
)]

use xi_view::{
  Block,
  KeyVal,
  Plain,
  Renderer as _,
  Report,
  Value,
  View,
  ViewName,
};

/// The three package names `xi search` reports for one nixpkgs file,
/// shaped like the real record: a common stem and two suffixed
/// siblings, so a join that lost one would still look plausible.
const PACKAGES: &[&str] = &["firefox", "firefox-esr", "firefox-devedition"];

fn names() -> Vec<String> {
  PACKAGES.iter().map(|name| (*name).to_owned()).collect()
}

fn render(value: Value) -> String {
  let fields = KeyVal::new()
    .with("Source", Value::text("/nix/store/db/packages.db"))
    .with("Packages", value);
  Plain::bare().render_to_string(&View::report(
    ViewName::StatusReport,
    Report::new().with(Block::KeyVal(fields)),
  ))
}

/// Scenario: the renderer an operator reaches keeps every name.
#[test]
fn plain_draws_every_name_in_a_list() {
  let drawn = render(Value::list(names()));
  for name in PACKAGES {
    assert!(
      drawn.contains(name),
      "`{name}` left the only output `xi search` produces:\n{drawn}"
    );
  }
}

/// Scenario: moving the separator did not move the bytes.
///
/// The point of the bead was never that `", "` was the wrong character.
/// It was that a consumer was choosing it. So the port is only honest if
/// what the operator sees is unchanged, and this is the assertion that
/// says so - the old call site's exact expression against the new one.
#[test]
fn the_separator_moved_without_the_output_moving() {
  assert_eq!(
    render(Value::list(names())),
    render(Value::text(names().join(", "))),
    "the consumer's join and the renderer's must agree, or this port changed \
     what an operator reads while claiming not to"
  );
}

/// Scenario: a single name needs no separator at all.
///
/// The case a hand-written join gets right by accident and a renderer
/// has to be told: `Packages: firefox`, with nothing trailing it.
#[test]
fn a_one_name_list_draws_no_separator() {
  let drawn = render(Value::list(["firefox"]));
  assert!(
    drawn.contains("Packages: firefox\n"),
    "a list of one must not carry a separator:\n{drawn}"
  );
}

/// Scenario: an empty list draws an empty value rather than a
/// separator, and the facade does not pretend it is absent.
///
/// `Value::Absent` is the row for a fact that is not there, and it
/// carries a reason. An empty list is a different claim - the producer
/// looked and found none - so this asserts only that nothing is
/// invented, not that an empty list is a good thing to pass.
#[test]
fn an_empty_list_invents_nothing() {
  let drawn = render(Value::list(Vec::<String>::new()));
  assert!(
    drawn.contains("Packages: \n"),
    "an empty list must draw nothing, not a separator:\n{drawn}"
  );
}

/// Scenario: `Value::list` accepts what a consumer is holding.
///
/// The constructor exists so the consumer never reaches for `.join`
/// while it works out a conversion, so the shapes it accepts are part
/// of what is being pinned: a borrowed `Vec`, an array of `&str`, and
/// an iterator all land on the same value.
#[test]
fn the_constructor_takes_whatever_the_consumer_has() {
  let owned = names();
  let from_borrow = Value::list(&owned);
  let from_array =
    Value::list(["firefox", "firefox-esr", "firefox-devedition"]);
  let from_iter = Value::list(owned.iter().cloned());
  assert_eq!(from_borrow, from_array);
  assert_eq!(from_borrow, from_iter);
  assert_eq!(from_borrow, Value::List(owned));
}
