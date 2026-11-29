//! The taxonomy, as Nix.
//!
//! `mirror.nix` holds one generated binding and nothing else generated.
//! This module is what fills it: it reads
//! [`nix_flake_output::FlakeOutput`] and writes the category list the
//! aggregate folds over.
//!
//! # Why this is generation and not a list in Nix
//!
//! `openspec/changes/xi-single-build-backend/design.md` names the tension
//! directly: the aggregate has to know which categories to depend on, and
//! it has to know that INSIDE Nix, because evaluating the list in Nix is
//! exactly what makes the whole thing one evaluation. But the taxonomy is
//! Rust. Of the three options it lists - generate the Nix from the Rust,
//! enumerate generically in Nix, or duplicate and test the agreement -
//! task 5.2 picks the first, and this file is it.
//!
//! # What the taxonomy supplies and what it does not
//!
//! It supplies the name ([`FlakeOutput::as_str`]) and per-system versus
//! flat ([`FlakeOutput::is_per_system`]). It does NOT know two things the
//! aggregate needs, and both are added here rather than pushed back into
//! `nix-flake-output`, for the reason task 5.1 recorded when
//! `FlakeOutputKind::into_view` had to leave the taxonomy: a mapping
//! belongs to whoever depends on both sides of it, and the taxonomy may
//! not grow a dependency on its consumers.
//!
//! - [`Depth`], because `formatter.<system>` IS a derivation while
//!   `packages.<system>` is an attrset OF them.
//! - the attribute path from an entry to a derivation, because a
//!   `nixosConfigurations` entry is not one until you reach
//!   `config.system.build.toplevel`.

use std::fmt::Write as _;

use nix_flake_output::FlakeOutput;

/// The consumer flake, minus its one generated binding.
///
/// `include_str!` over a plain text file at the crate root, which is the
/// pattern `crates/xi-search` already uses for `BACKEND_VERSION`. Cargo
/// packages it because it packages everything in the crate directory that
/// is not ignored, and Nix stages it because `nix/crane.nix`'s
/// `mkMemberSrc` stages whole member DIRECTORIES
/// (`memberPaths.${name}`) rather than a Rust-only filter - so there is
/// no source filter to teach about a new extension.
///
/// It is a `.nix` file rather than a `.nix.in` template so that nixfmt
/// and deadnix both run over it in CI. An embedded asset no test can
/// evaluate is the one place where a formatter that parses the language
/// is doing real work.
pub const SKELETON: &str = include_str!("../mirror.nix");

/// The line [`consumer_flake`] replaces, verbatim.
///
/// Spelled as nixfmt spells an empty attrset binding six spaces in.
/// [`splice_points`] is asserted over [`SKELETON`] at compile time, so a
/// reformat that respells it breaks the build rather than producing a
/// mirror that depends on nothing.
pub const SPLICE_POINT: &str = "      generated = { };\n";

/// The systems the mirror exposes `packages.<system>.default` for.
///
/// A literal, and it has to be. A flake's `outputs` cannot see
/// `builtins.currentSystem` under a pure evaluation, and the only
/// alternative is an input supplying a system list, which is an input
/// with a url: the one thing `mirror.nix` is built to avoid. See the
/// comment on its `inputs.flake`.
///
/// Four entries, which is the set xi's own `flake.nix` builds for.
pub const SYSTEMS: &[&str] = &[
  "aarch64-darwin",
  "aarch64-linux",
  "x86_64-darwin",
  "x86_64-linux",
];

/// Whether a category's per-system (or flat) level is one entry or a set
/// of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
  /// The level IS the entry. `formatter.<system>` is the only one.
  Entry,
  /// The level is an attrset of entries, keyed by name.
  Set,
}

impl Depth {
  /// How `mirror.nix`'s `entriesOf` spells this.
  #[must_use]
  pub const fn as_nix(self) -> &'static str {
    match self {
      Self::Entry => "entry",
      Self::Set => "set",
    }
  }
}

/// One buildable output category, as the aggregate needs to see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Category {
  /// The taxonomy entry this came from.
  pub output: FlakeOutput,
  /// Whether the level under the category is one entry or a set.
  pub depth:  Depth,
  /// The attribute path from an entry to something with build context.
  pub path:   &'static [&'static str],
}

impl Category {
  /// The Nix attribute name, straight from the taxonomy.
  #[must_use]
  pub const fn name(self) -> &'static str {
    self.output.as_str()
  }

  /// Whether entries are nested under a system key, straight from the
  /// taxonomy.
  #[must_use]
  pub const fn per_system(self) -> bool {
    self.output.is_per_system()
  }
}

/// How to reach derivations inside one taxonomy category, or `None` when
/// the category contributes nothing to an aggregate.
///
/// # The match is EXHAUSTIVE on purpose, and that is a correction
///
/// `specs/xi-flake-build/spec.md` scenario "A newly recognised category
/// needs no change here" reads as though this mapping should be derived
/// from [`nix_flake_output::FlakeOutputKind`] so that a category added to
/// the taxonomy flows through untouched. It cannot be, and
/// `legacyPackages` is the proof: its inferred kind is `Derivation`, so
/// any kind-driven rule includes it, and `legacyPackages.<system>` is
/// nixpkgs. An aggregate depending on every entry of it would submit a
/// hundred thousand derivations for a user who typed `xi ci`.
///
/// So a new category needs a DECISION here, and an exhaustive match is
/// how that decision gets demanded: adding a variant to `FlakeOutput`
/// fails to compile in this file until someone writes down which arm it
/// belongs in. That is the better failure. A silent default of "build it"
/// is the `legacyPackages` catastrophe; a silent default of "skip it" is
/// an output category xi claims to know about and never builds.
#[must_use]
#[expect(
  clippy::match_same_arms,
  reason = "three arms return None and each returns it for a DIFFERENT reason \
            - a trap, an absence of anything to build, and an unmeasured \
            shape. Merging them would delete the only place those three \
            reasons are written down, which is the whole value of spelling \
            the match out"
)]
pub const fn buildable(output: FlakeOutput) -> Option<Category> {
  let (depth, path): (Depth, &'static [&'static str]) = match output {
    // The entry is the derivation.
    //
    // `SystemConfigs` joins them on measurement, and the decisive
    // evidence was internal rather than external: xi ALREADY SHIPS this
    // answer in two places. `crates/xi-deploy/src/push/discover.rs`
    // builds `{flake_ref}#systemConfigs.{name}` under a comment saying
    // a `systemConfigs.<name>` entry "evaluates directly to the toplevel
    // derivation", and `crates/xi/src/system/mod.rs` passes an empty
    // `build_path` to `resolve_toplevel` for exactly this category. This
    // file called the same thing UNMEASURED while the rest of the
    // workspace treated it as settled.
    //
    // Confirmed against `github:numtide/system-manager` on Nix 2.34.7 by
    // two independent agents reproducing the same store hashes:
    // `systemConfigs.default` is itself a derivation. The NixOS-shaped
    // `config.system.build.toplevel` throws, because
    // `config.system.build` is an EMPTY attrset, and
    // `config.build.toplevel` resolves to the SAME `drvPath` via
    // passthru, so it is redundant. The bare path is preferred for a
    // reason beyond brevity: it does not depend on the module config
    // surviving in passthru, which was measured on one configuration
    // only.
    FlakeOutput::Packages
    | FlakeOutput::DevShells
    | FlakeOutput::Checks
    | FlakeOutput::SystemConfigs => (Depth::Set, &[]),
    // ... and here the LEVEL is the derivation, with no set in between.
    FlakeOutput::Formatter => (Depth::Entry, &[]),
    // `{ type = "app"; program = "${pkg}/bin/x"; }`. `program` is a
    // string, not a derivation, and that is enough: it is a string WITH
    // CONTEXT, and context is the dependency edge the aggregate wants.
    FlakeOutput::Apps => (Depth::Set, &["program"]),
    FlakeOutput::NixosConfigurations | FlakeOutput::DarwinConfigurations => {
      (Depth::Set, &["config", "system", "build", "toplevel"])
    },
    FlakeOutput::HomeConfigurations => (Depth::Set, &["activationPackage"]),

    // -- Not buildable, each for its own reason ----------------------

    // THE TRAP, and the reason this match is exhaustive. Inferred kind
    // `Derivation`, so every kind-driven rule includes it; in practice
    // it is nixpkgs. devour-flake reaches exactly one thing through it,
    // `legacyPackages.<system>.homeConfigurations`, and that is a path
    // into a category rather than the category - representable here only
    // by a second notion of nesting that nothing else would use. Left
    // out, and left out LOUDLY.
    FlakeOutput::LegacyPackages => return None,

    // Nothing to build: an overlay is a function, a module is an
    // attrset of options, a template is a directory, `lib` is values.
    // Their inferred kinds already say so; the arms are spelled out
    // because the match is exhaustive, not because they are in doubt.
    FlakeOutput::Overlays
    | FlakeOutput::NixosModules
    | FlakeOutput::HomeModules
    | FlakeOutput::DarwinModules
    | FlakeOutput::Templates
    | FlakeOutput::Lib
    // MEASURED into this group rather than left with the three below.
    // `diskoConfigurations.<name>` is a disko MODULE, not a
    // configuration carrying a toplevel: probed on Nix 2.34.7, the
    // attribute is an attrset whose keys are `[ "disko" ]`, and no
    // derivation-shaped rule finds anything beneath it. So it belongs
    // beside the overlays and modules, which is a different claim from
    // "not yet measured".
    | FlakeOutput::DiskoConfigurations => return None,

    // MEASURED against real third-party flakes on Nix 2.34.7, and
    // almost everything the previous version of this comment said was
    // wrong. The findings are recorded on bead `xi-9lgm`.
    //
    // THE STATED DANGER WAS WRONG. This comment used to say "a wrong
    // attribute path here does not skip an output, it throws inside the
    // aggregate and takes the whole build with it". `mirror.nix`'s own
    // `reach` is
    // `if isAttrs value && value ? ${attr} then [ value.${attr} ] else [ ]`,
    // so a wrong path yields the empty list. It SKIPS, silently. That is
    // milder than a throw and differently bad: a category could be
    // listed and contribute nothing, with no error anywhere.
    //
    // DISCOVERY CANNOT SEE ANY OF THEM, which is the finding that
    // matters most and which no brief asked for. `nix flake show --json`
    // reports all three as `{"type":"unknown"}` and never recurses,
    // because none is a standard flake output. So `xi-build-plan`'s
    // `Tree` walk cannot enumerate them either way, and they arrive as
    // `Unenumerated` rather than as expectations. An arm here would make
    // the aggregate BUILD them while `Plan::Aggregate`'s `expected` set
    // stayed silent about them.
    //
    // Per category, as measured:
    //
    // * `systemConfigs` - the premise's path is REDUNDANT, not required.
    //   `systemConfigs.<name>` is itself the derivation
    //   (`type == "derivation"`, concrete `drvPath`).
    //   `config.build.toplevel` resolves to the SAME derivation via
    //   passthru, and `config.system.build` exists but is EMPTY, so the
    //   NixOS-shaped path throws. This is the one category whose arm
    //   would be a one-liner: `(Depth::Set, &[])`.
    // * `deploy` - the `Category` model CANNOT EXPRESS IT. The path
    //   `nodes.<n>.profiles.<p>.path` needs two dynamic levels, node and
    //   then profile, and `Depth::Set` gives exactly one before applying
    //   a fixed path. So this is structural rather than unmeasured, and
    //   it is the correction of a claim I made in d92de65: a synthetic
    //   probe "proving the path resolves" proved nothing, because no
    //   shape this model can emit reaches it. `deploy.groups` is also a
    //   LIST sibling of `deploy.nodes`, and deploy-rs permits generic
    //   settings (`sshUser`, `magicRollback`, ...) directly under
    //   `deploy`, which a `Depth::Set` treatment would iterate as if
    //   they were nodes. Separately, deploy-rs's `interface.json`
    //   declares profile `path` as a plain string: the derivation seen
    //   in its examples is a convention of `deploy-rs.lib.*.activate.*`,
    //   not a contract, so an arm would have to tolerate a context-free
    //   string the way `apps.program` does.
    // * `colmenaHive` - "behind `colmenaHive`'s own evaluator" is WRONG
    //   as a reason. On a real consumer flake,
    //   `colmenaHive.nodes."<node>".config.system.build.toplevel`
    //   evaluates to a derivation in PURE mode; `makeHive` is ordinary
    //   Nix running nixpkgs' module system and the colmena binary is
    //   never invoked. Two real reasons remain: node names are arbitrary
    //   strings that already contain dots in the wild, so any generated
    //   path must quote them; and the nodes bake in their own
    //   `meta.nixpkgs`, so folding them into an aggregate on a darwin or
    //   aarch64 builder pulls x86_64-linux system closures regardless of
    //   the local system.
    //
    // No arms added. `systemConfigs` is ready and the other two are not,
    // and adding one category while discovery still cannot see it buys a
    // build nobody asked for plus an `expected` set that disagrees with
    // it. `xi-9lgm` carries the decision.
    FlakeOutput::Deploy | FlakeOutput::ColmenaHive => return None,
  };

  Some(Category {
    output,
    depth,
    path,
  })
}

/// Every buildable category, in the taxonomy's own display order.
///
/// Order comes from [`FlakeOutput::DISPLAY_ORDER`] rather than from a
/// list here, so the generated text cannot drift from the order the rest
/// of xi shows outputs in, and so this function has nothing to update
/// when the taxonomy gains an entry.
#[must_use]
pub fn categories() -> Vec<Category> {
  FlakeOutput::DISPLAY_ORDER
    .iter()
    .copied()
    .filter_map(buildable)
    .collect()
}

/// How many times [`SPLICE_POINT`] occurs in `text`.
///
/// `const` so that the count over [`SKELETON`] is a build error rather
/// than a test, because the failure it guards is silent: an un-spliced
/// mirror evaluates, builds, and depends on nothing at all.
#[must_use]
pub const fn splice_points(text: &str) -> usize {
  let hay = text.as_bytes();
  let needle = SPLICE_POINT.as_bytes();
  let mut found = 0;
  let mut at = 0;

  while at + needle.len() <= hay.len() {
    let mut i = 0;
    while i < needle.len() && hay[at + i] == needle[i] {
      i += 1;
    }
    if i == needle.len() {
      found += 1;
      at += needle.len();
    } else {
      at += 1;
    }
  }

  found
}

const _: () = assert!(
  splice_points(SKELETON) == 1,
  "mirror.nix must hold the splice point exactly once, spelled exactly as \
   SPLICE_POINT spells it - a reformat that respells it would otherwise \
   generate a mirror that depends on nothing"
);

/// A Nix list literal of strings, nixfmt's spelling.
fn nix_strings(items: &[&str]) -> String {
  if items.is_empty() {
    return "[ ]".to_owned();
  }

  let inner = items
    .iter()
    .map(|item| format!("\"{item}\""))
    .collect::<Vec<_>>()
    .join(" ");

  format!("[ {inner} ]")
}

/// The text that replaces [`SPLICE_POINT`].
#[must_use]
pub fn generated_block() -> String {
  let mut out = String::from("      generated = {\n");

  out.push_str("        systems = ");
  out.push_str(&nix_strings(SYSTEMS));
  out.push_str(";\n");

  out.push_str("        categories = [\n");
  for category in categories() {
    // `let _ =` because writing into a `String` cannot fail, and the
    // alternative spellings both lose: `expect` trips `clippy::expect_used`
    // and `push_str(&format!(…))` trips `clippy::format_push_string`.
    // `crates/xi-core/src/nix_value.rs:85` is the same idiom.
    out.push_str("          {\n");
    let _ = writeln!(out, "            name = \"{}\";", category.name());
    let _ = writeln!(out, "            perSystem = {};", category.per_system());
    let _ =
      writeln!(out, "            depth = \"{}\";", category.depth.as_nix());
    let _ = writeln!(out, "            path = {};", nix_strings(category.path));
    out.push_str("          }\n");
  }
  out.push_str("        ];\n");

  out.push_str("      };\n");
  out
}

/// The whole consumer flake: [`SKELETON`] with its one binding filled.
#[must_use]
pub fn consumer_flake() -> String {
  SKELETON.replacen(SPLICE_POINT, &generated_block(), 1)
}
