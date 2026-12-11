//! Class: a Nix fact has exactly one owner.
//!
//! Task **3.2** of `openspec/changes/xi-nix-fact-repository/tasks.md`, and
//! the scenario "A consumer that asks Nix directly fails the gate" under the
//! requirement "A Nix fact has exactly one owner" in
//! `specs/xi-nix-facts/spec.md`:
//!
//! > **GIVEN** a crate that is not the fact store
//! > **WHEN** it runs a Nix invocation that produces a fact
//! > **THEN** `cargo run -p xtask -- arch` reports a finding naming the file
//! > and the line
//! > **AND** the build fails unless an allowlist entry names a bead for it
//!
//! This class is checked **by manifest**, modelled on
//! [`super::presentation`]: the same banned-name-per-crate shape, the same
//! per-crate homes, the same dev-dependency filtering. Swapping that class's
//! banned set for `nix-command` and its homes for the fact store is the
//! whole of the difference, which is why the two modules sit beside each
//! other rather than one growing a mode flag.
//!
//! Note what the spec sentence asks for and this class does not deliver: it
//! says "a finding naming the file **and the line**". A manifest class names
//! `Cargo.toml` and the table, and it can never name the line of the
//! invocation, because it does not read one. The line is bead
//! `xi-watm.4.4`'s class, `nix-resolve-outside-facts`, which is a source
//! scan. Two thirds of the scenario therefore land here and one third does
//! not, and saying so is cheaper than letting a reader infer it from a
//! report that never prints a line number.
//!
//! # Why [`FACT_HOMES`] holds one name and not four
//!
//! `design.md` section 5 says to set the homes to "`nix-facts`, the
//! composition root, and the named act sites", naming `xi-darwin` and
//! `xi-nixos` as the act sites because they "run `nix-env --set-profile` and
//! `switch-to-configuration`"; those are ACTIONS, not questions, and the
//! fact store has no business in them. The distinction is right and it is
//! the reason this class can land with a worklist instead of a wall. The
//! LIST is wrong, measured at 6c98ef6, and the measurement is what decided
//! this:
//!
//! * **ASK and ACT are properties of a CALL SITE, and a manifest holds no call
//!   sites.** A home is per-crate. Of the thirteen crates declaring
//!   `nix-command` here, three are act-only - `xi` (the proxy passthrough, `nix
//!   build --profile`, garbage collection), `xi-darwin` and `xi-repl` - and the
//!   other ten mix asking with acting in one manifest. A per-crate permission
//!   cannot express a per-site distinction, so for ten of thirteen it would
//!   grant the wrong one.
//! * **`xi-nixos`, one of the two the design names, asks.**
//!   `crates/xi-nixos/src/generations.rs:128` and `:174` run `nix path-info -Sh
//!   --json` for a closure size, which is a fact in the plainest sense.
//!   Granting that crate a source-level home would make the class permanently
//!   green over the exact kind of invocation it exists to find.
//! * **Neither of the two runs `nix-env --set-profile`.** They run `nix build
//!   --no-link --profile` (`crates/xi-darwin/src/darwin.rs:235`,
//!   `crates/xi-nixos/src/nixos.rs:491`), and `switch-to-configuration` is a
//!   plain `Command` that never touches `nix-command`
//!   (`crates/xi-nixos/src/nixos.rs:498`). The only `nix-env --profile … --set`
//!   in the tree is a remote shell string in
//!   `crates/xi-deploy/src/backend/builtin.rs:152`, a third crate.
//!
//! So the homes stay at the one name the spec sentence grants - "every piece
//! of state xi learns from Nix MUST be obtained through the fact store" -
//! and the ASK/ACT distinction is carried where it can be read per crate and
//! argued in review: the `why` of each entry in
//! `crates/xtask/arch-allowlist.json`. An entry that says ACT is waiting on
//! a ruling, not on a port, which is the same shape the presentation class's
//! `xi-core -> inquire` entry already has. Promoting an act site into
//! [`FACT_HOMES`] is then a deliberate edit to a pinned list, and the
//! argument for it has to be written down.
//!
//! WHICH one name, corrected in bead `xi-yrrm`. It was `nix-facts`, because
//! that is the crate `design.md` named before the seam moved. The spec
//! sentence grants the permission to "the fact store", and the fact store
//! is `crates/xi-fact-store`: `Facts::get` must OBTAIN, `nix-facts`
//! performs no IO, and section 3's own correction moved `facts.rs` and
//! `memo.rs` out of it for exactly that reason. [`FACT_HOMES`] carries the
//! measurement. Note what the stale designation looked like from here - it
//! read PASS at 13 found / 13 known / 0 new, because the permission was
//! granted to a crate that happened to declare the edge and use it in two
//! doc comments. A permission on the wrong crate is invisible in a count.

use serde::Serialize;

use super::{
  Finding,
  graph::{CrateNode, Graph, Table},
};

/// The class key, stable across the report, the JSON and the allowlist.
pub const CLASS: &str = "nix-command-outside-facts";

/// One line naming what the class forbids.
pub const TITLE: &str = "only the fact store names the nix runner";

/// The banned set: the crates that know how to invoke Nix.
///
/// One name today. It is a slice rather than a `&str` compared with `==`
/// because the thing being banned is membership of a *category* - a crate
/// whose job is to spawn `nix` - and a second one is a thing this workspace
/// can grow. A name added here can only ever make the class stricter, which
/// is the opposite of [`FACT_HOMES`], where a name grants a permission.
pub const BANNED: &[&str] = &["nix-command"];

/// The crates that may name a crate in [`BANNED`].
///
/// One name, and the module documentation does the arithmetic on why it is
/// not the four `design.md` asks for. A name added here is a PERMISSION,
/// which is the opposite direction from [`BANNED`] and the reason
/// `the_home_list_cannot_shrink_or_grow_quietly` pins it: removing a needle
/// lowers a count the ratchet can see, while granting a home removes
/// findings and no ratchet anywhere can tell that from work completed.
///
/// It was `["nix-facts"]` until bead `xi-yrrm`, and what moved it is that
/// the permission was sitting on a crate that cannot use it. The seam
/// moved to `crates/xi-fact-store` in bead `xi-c39m` because `Facts::get`
/// must OBTAIN and `nix-facts` performs no IO (design.md section 3's
/// correction), so the crate that will run `nix` is this one and the crate
/// that may name the runner was the other. MEASURED at that point:
/// `nix-facts` declared `nix-command` and used it in nothing but two doc
/// comments, `env.rs:68` and `recipe/installation.rs:28`, and dropping the
/// dependency left `cargo check -p nix-facts --all-targets` at exit 0. So
/// the move is one edit, not two: the home follows the invocation, and the
/// unused edge goes with it.
///
/// The finding set does not change, which is the point of saying the
/// numbers out loud. Fourteen manifests declared `nix-command` and one was
/// the home, so the class read 13; afterwards thirteen declare it and the
/// home is the fourteenth, so it still reads 13. The same thirteen keys
/// are already in `crates/xtask/arch-allowlist.json`, and no entry was
/// added or removed for this change.
pub const FACT_HOMES: &[&str] = &["xi-fact-store"];

/// What a manifest cannot reveal about where a Nix fact comes from.
///
/// Printed by [`super::run`], not left here, because the limit of a check is
/// the part a reader needs at the moment they trust the PASS.
pub const BLIND_SPOTS: &[&str] = &[
  "- whether the crate ASKS or ACTS. A manifest holds no call site, so",
  "  this class cannot tell `nix path-info --json` (a fact) from `nix",
  "  build --profile` (an action). Measured at 6c98ef6: three of the",
  "  thirteen declaring crates are act-only and ten mix the two in one",
  "  manifest, which is why the distinction lives in each allowlist",
  "  entry's `why` and not in FACT_HOMES.",
  "- a fact reached through a RE-EXPORT. Seventeen crates name `xi-core`,",
  "  so one `pub use nix_command::NixCommand` there would let every one of",
  "  them invoke Nix while this class read green for all seventeen. The",
  "  re-export is deleted today - crates/xi-core/src/command.rs:17 keeps",
  "  it commented out, bead xi-watm.4.1 - so the hole is closed by an",
  "  absence rather than by a check. The check is bead xi-watm.4.3's",
  "  class, `nix-command-reexport-leak`.",
  "- an invocation that names `nix-command` NOWHERE. A",
  "  `std::process::Command::new(\"nix\")`, or a binary resolved by hand off",
  "  `XI_NIX_BIN` or `PATH`, leaves no manifest edge at all;",
  "  crates/xi-core/src/complete.rs:28 and :173 do exactly that. Bead",
  "  xi-watm.4.4's class, `nix-resolve-outside-facts`, is the source scan",
  "  that sees it.",
  "- nix state read from the FILESYSTEM rather than asked for. `fs::",
  "  read_link(\"/run/current-system\")` at crates/xi-nixos/src/",
  "  generations.rs:315 learns which generation is live without invoking",
  "  nix once. This class bans the door, not the question.",
  "- a TRANSITIVE path to the runner. Only direct edges are read and",
  "  Cargo.lock is not, so a crate naming `xi-flake` links `nix-command`",
  "  too. Same limit the other two manifest classes state for",
  "  `inquire`->`crossterm` and for the composition root.",
  "- [dev-dependencies]. A test that shells out to Nix learns nothing the",
  "  program then trusts, and the requirement is about state xi learns.",
  "  The count is disclosed under `reported, never gated` instead. No",
  "  member exercises this branch today; the fixture in",
  "  tests/bdd_architecture_classes.rs is the only proof the filter works.",
];

/// Everything this class found.
#[derive(Debug, Clone, Serialize)]
pub struct Found {
  /// One per (crate, banned dependency) pair in a shipped table.
  pub findings: Vec<Finding>,
  /// `crate -> dep` pairs that appear **only** in `[dev-dependencies]`.
  /// Reported, never gated.
  pub dev_only: Vec<String>,
}

/// Check every crate's manifest against [`BANNED`].
///
/// A dependency counts when it appears in `[dependencies]`,
/// `[build-dependencies]` or a `[target.'cfg(…)'.…]` form of either - the
/// tables that ship. `[dev-dependencies]` is collected separately into
/// [`Found::dev_only`], because the requirement is about state xi *learns*
/// from Nix and a test that shells out learns nothing the program trusts.
/// [`super::presentation`] draws the line in the same place.
#[must_use]
pub fn check(graph: &Graph) -> Found {
  let mut findings = Vec::new();
  let mut dev_only = Vec::new();

  for node in &graph.crates {
    if FACT_HOMES.contains(&node.name.as_str()) {
      continue;
    }
    for dep in BANNED {
      let tables = node.tables_naming(dep);
      if tables.is_empty() {
        continue;
      }
      let shipped: Vec<Table> = tables
        .iter()
        .copied()
        .filter(|table| *table != Table::Dev)
        .collect();
      if shipped.is_empty() {
        dev_only.push(format!("{} -> {dep}", node.name));
        continue;
      }
      findings.push(finding(node, dep, &shipped));
    }
  }

  Found { findings, dev_only }
}

/// One finding, keyed so the allowlist can name it without a line number.
///
/// The key is `<crate> -> <dep>`, the same shape [`super::presentation`]
/// uses and for the same reason: it survives moving the entry between
/// tables, renaming the directory and reformatting the manifest, and only
/// removing the dependency makes it disappear.
fn finding(node: &CrateNode, dep: &str, tables: &[Table]) -> Finding {
  let labels: Vec<&str> = tables.iter().map(|t| t.label()).collect();
  Finding {
    class:  CLASS,
    key:    format!("{} -> {dep}", node.name),
    origin: format!("{}/Cargo.toml", node.dir),
    detail: format!(
      "[{}] names `{dep}`, the crate that invokes Nix; a fact-producing \
       invocation may only be made by {}",
      labels.join("], ["),
      FACT_HOMES.join(", ")
    ),
    count:  1,
    bead:   None,
  }
}

#[cfg(test)]
mod tests {
  use std::path::Path;

  use super::*;

  #[test]
  fn the_banned_set_cannot_shrink_quietly() {
    // Why a one-element list gets a test: emptying `BANNED` turns this
    // class into a loop over nothing that reports `found 0` and PASS,
    // which is indistinguishable in the report from thirteen crates
    // having been ported. The ratchet in `arch-allowlist.json` cannot
    // see it either - a count falling is what the ratchet is FOR.
    //
    // `nix-command` is the name the spec sentence's "the fact store" is
    // defined against, and the one `crates/xi-fact-store/Cargo.toml`
    // names. That used to read `crates/nix-facts/Cargo.toml`, and bead
    // xi-yrrm moved it: `nix-facts` declared the edge and used it in two
    // doc comments, while the crate that obtains a fact is the store.
    assert_eq!(BANNED, ["nix-command"]);
  }

  #[test]
  fn the_home_list_cannot_shrink_or_grow_quietly() {
    // Both directions, which is one more than `super::presentation`'s
    // equivalent needed. Shrinking removes a permission and can only
    // raise findings, which the ratchet refuses loudly. GROWING removes
    // findings, and nothing anywhere can tell that from work completed:
    // adding `xi-flake` here would delete a finding and a report line
    // and leave every number looking better.
    //
    // The module documentation argues the measurement behind the one
    // name. This is what makes promoting an act site cost an edit to a
    // test rather than a word in a list.
    //
    // It read `["nix-facts"]` until bead xi-yrrm, and this line going red
    // is what that edit was supposed to cost. The permission belongs on
    // whichever crate RUNS the invocation, and that became
    // `xi-fact-store` when the seam moved there in bead xi-c39m, because
    // `Facts::get` obtains and `nix-facts` performs no IO. The class still
    // reads 13 findings either way, which is exactly why this assertion
    // has to be the thing that notices: nothing in the report would have.
    assert_eq!(FACT_HOMES, ["xi-fact-store"]);
  }

  #[test]
  fn every_home_is_a_crate_this_workspace_actually_has() {
    // A home that does not exist is a permission granted to nobody, and
    // a typo is worse than useless: `nix-fact` for `nix-facts` would
    // leave the real fact store matching no home, so the only crate the
    // spec allows to invoke Nix would be the only one this class
    // reported. `super::presentation`'s home test says outright that it
    // is NOT an existence check and that proving a home exists "means
    // reading the manifest table, which is a different test". This is
    // that test.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
      .ancestors()
      .nth(2)
      .expect("the workspace root, two above crates/xtask");
    let graph = super::super::graph::read(root).expect("read the workspace");
    for home in FACT_HOMES {
      assert!(
        graph.crates.iter().any(|node| node.name == *home),
        "{home} is named a home but is not a crate of this workspace"
      );
    }
  }

  #[test]
  fn no_crate_is_both_the_door_and_a_home() {
    // `crates/nix-command` is a workspace member, so the graph hands it
    // to `check` like any other crate. It names itself nowhere in a
    // dependency table, which is why it reports nothing today - but if
    // it ever appeared in `FACT_HOMES`, the class would be exempting the
    // runner from a rule about who may name the runner, which reads as a
    // sentence and means nothing.
    for name in BANNED {
      assert!(
        !FACT_HOMES.contains(name),
        "{name} is both the banned door and a home for it"
      );
    }
  }
}
