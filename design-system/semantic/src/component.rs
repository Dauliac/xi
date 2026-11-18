//! Layer three: the component tokens, which are what a displayable names.
//!
//! A [`ComponentToken`] is one row of the reference document's
//! subcomponent inventory: a class, what it is, an example, the one
//! intention it resolves, and why that one. The last column is not
//! decoration. `xi-output-tokens` requires that "the reader can look up
//! any class", and a table that lives only inside a checker fails that
//! requirement while passing every test.
//!
//! # The six levels
//!
//! > "Everything xi prints MUST sit at exactly one of six levels:
//! > primitive, intention, atom, molecule, component, view. A level MUST
//! > NOT name anything but the level directly below it."
//!
//! [`Level`] names all six so the rule is stateable; this crate owns the
//! bottom four. `Component` and `View` are `xi-design-component`'s and the
//! consumers', and they appear here only as the top of the ladder.
//!
//! # Why the inventory is small
//!
//! "A shape earns a row only where it appears in more than one
//! component, which is where drift can occur." Eleven atoms and five
//! molecules, and the things that are deliberately *not* rows - a
//! derivation name, a unit, a label - are owned by whatever places them,
//! because no pattern distinguishes `openssl-3.4.1` from any other word
//! and a checker that pretended otherwise would recolour prose.

use crate::intention::Intention;

/// Where something sits in the composition ladder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
  /// A raw value with no meaning. `xi-design-primitive`.
  Primitive,
  /// A meaning with one resolution. `xi-design-semantic`.
  Intention,
  /// One value a console prints. `xi-design-semantic`.
  Atom,
  /// Several atoms in a fixed order. `xi-design-semantic`.
  Molecule,
  /// A shape that owns alignment, wrapping or tier fallback.
  /// `xi-design-component`.
  Component,
  /// A named invocation's whole output. The consumer's.
  View,
}

impl Level {
  /// Which crate owns this level.
  ///
  /// Six levels, three crates, and [`View`](Level::View) answers `None`
  /// because a view is the consumer's and no design-system crate holds
  /// one. That asymmetry is the point: the ladder has a top that this
  /// system defines the vocabulary for and does not own.
  ///
  /// The mapping is worth stating as data rather than as prose because
  /// the two are now independently checkable. [`Level::below`] says which
  /// level a level may name; this says which crate it lives in; and a
  /// crate's manifest says which crates it may name. The three have to
  /// agree, and `tests/bdd_token_layers.rs` is where they are made to:
  /// if a level's crate could name a level two steps down, either this
  /// mapping is wrong or a manifest is.
  #[must_use]
  pub const fn owning_crate(self) -> Option<&'static str> {
    match self {
      Self::Primitive => Some("xi-design-primitive"),
      Self::Intention | Self::Atom | Self::Molecule => {
        Some("xi-design-semantic")
      },
      Self::Component => Some("xi-design-component"),
      Self::View => None,
    }
  }

  /// The level directly below this one, which is the only level it may
  /// name.
  #[must_use]
  pub const fn below(self) -> Option<Self> {
    match self {
      Self::Primitive => None,
      Self::Intention => Some(Self::Primitive),
      Self::Atom => Some(Self::Intention),
      Self::Molecule => Some(Self::Atom),
      Self::Component => Some(Self::Molecule),
      Self::View => Some(Self::Component),
    }
  }
}

/// Whether a token's shape can be found by a checker, or only declared.
///
/// "The inventory states which atoms are gated and which are declared, so
/// the limit of the gate is documented rather than discovered."
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Gating {
  /// A pattern finds it: a duration, a store path, a rev.
  Gated,
  /// No pattern distinguishes it from an ordinary word, so the molecule
  /// or component that places it owns it instead.
  Declared,
}

/// One row of the subcomponent inventory.
///
/// Every variant resolves exactly one [`Intention`], and the resolution
/// is a `match` with no wildcard arm, so a new row cannot be added
/// without a decision being made about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ComponentToken {
  /// A duration observed on this run. `1m04s`.
  AtDur,
  /// A duration estimated from history. `~2m10s`.
  AtDurPred,
  /// A measured throughput. `18 MiB/s`.
  AtRate,
  /// A git revision. `7551caf`.
  AtRev,
  /// Work that ran on this machine. `local`.
  AtOriginLocal,
  /// Work that ran somewhere else. `@builder-01`.
  AtOriginRemote,
  /// A path in the operator's working tree. `./modules/base.nix`.
  AtPathWork,
  /// A path contributed by a flake input. `nixpkgs:/lib/modules.nix`.
  AtPathInput,
  /// A path in the nix store.
  AtPathStore,
  /// What the operator asked for. `.#packages.x86_64-linux.myapp`.
  AtInstallable,
  /// A cache or a host, named as a URI. `s3://xi-cache`.
  AtRemote,
  /// What was left out, and how much. `⋮ 19 derivations elided`.
  MolElision,
  /// Work not started. `⏸ 24 deps remain`.
  MolRemain,
  /// Work moving right now. `↓ 23 pulling`.
  MolInflight,
  /// Slower than its usual. `▲ +22s`.
  MolDeltaOver,
  /// Faster than its usual. `▼ -18s`.
  MolDeltaUnder,
  /// What KIND of thing an output is. `nixos-module`, `nix-shell`.
  ///
  /// The row `xi-output-tokens` declined, and the reason it gave was
  /// sound about a checker and false about a type: "no pattern
  /// distinguishes `openssl-3.4.1` from any other word". True, and
  /// irrelevant. A kind is not discovered by scanning output; it is
  /// known by the consumer that resolved the flake, and it arrives in
  /// a typed field whose type is the closed kind set.
  AtKind,
  /// The output a bare invocation would pick. `default`.
  AtFlagDefault,
  /// The tree the build came from had uncommitted changes. `dirty`.
  AtFlagDirty,
  /// Bytes arriving from somewhere else. `369`.
  AtTransferPull,
  /// Bytes leaving for somewhere else. `12`.
  AtTransferPush,
  /// A flag with its delimiters, drawn as `label-open default label-close`.
  MolFlagLabel,
  /// A name and the target it resolves to. `default :: nix-shell`.
  MolQualifier,
  /// A name a whole view answers to. `Dependency Graph`.
  ///
  /// Two heading rows rather than one with a level argument, for the
  /// reason this layer exists: the failure it prevents is six callers
  /// rounding one threshold six ways. A caller names WHICH KIND of
  /// heading it has, and the level follows from that.
  AtTitleH1,
  /// A group inside a view. `packages`, `devShells`, `checks`.
  AtTitleH2,
  /// A sentence a reader reads rather than scans.
  AtProse,
  /// A fact that is not there. The trailing dash on a row with no
  /// description.
  AtEmpty,
}

impl ComponentToken {
  /// The whole inventory, in the order the reference document lists it.
  pub const ALL: &'static [Self] = &[
    Self::AtDur,
    Self::AtDurPred,
    Self::AtRate,
    Self::AtRev,
    Self::AtOriginLocal,
    Self::AtOriginRemote,
    Self::AtPathWork,
    Self::AtPathInput,
    Self::AtPathStore,
    Self::AtInstallable,
    Self::AtRemote,
    Self::MolElision,
    Self::MolRemain,
    Self::MolInflight,
    Self::MolDeltaOver,
    Self::MolDeltaUnder,
    Self::AtKind,
    Self::AtFlagDefault,
    Self::AtFlagDirty,
    Self::AtTransferPull,
    Self::AtTransferPush,
    Self::MolFlagLabel,
    Self::MolQualifier,
    Self::AtTitleH1,
    Self::AtTitleH2,
    Self::AtProse,
    Self::AtEmpty,
  ];

  /// The class the reference document marks this token with.
  #[must_use]
  pub const fn class(self) -> &'static str {
    match self {
      Self::AtDur => "at-dur",
      Self::AtDurPred => "at-dur-pred",
      Self::AtRate => "at-rate",
      Self::AtRev => "at-rev",
      Self::AtOriginLocal => "at-origin-local",
      Self::AtOriginRemote => "at-origin-remote",
      Self::AtPathWork => "at-path-work",
      Self::AtPathInput => "at-path-input",
      Self::AtPathStore => "at-path-store",
      Self::AtInstallable => "at-installable",
      Self::AtRemote => "at-remote",
      Self::MolElision => "mol-elision",
      Self::MolRemain => "mol-remain",
      Self::MolInflight => "mol-inflight",
      Self::MolDeltaOver => "mol-delta-over",
      Self::MolDeltaUnder => "mol-delta-under",
      Self::AtKind => "at-kind",
      Self::AtFlagDefault => "at-flag-default",
      Self::AtFlagDirty => "at-flag-dirty",
      Self::AtTransferPull => "at-transfer-pull",
      Self::AtTransferPush => "at-transfer-push",
      Self::MolFlagLabel => "mol-flag-label",
      Self::MolQualifier => "mol-qualifier",
      Self::AtTitleH1 => "at-title-h1",
      Self::AtTitleH2 => "at-title-h2",
      Self::AtProse => "at-prose",
      Self::AtEmpty => "at-empty",
    }
  }

  /// The row whose class is exactly `class`.
  #[must_use]
  pub fn from_class(class: &str) -> Option<Self> {
    Self::ALL
      .iter()
      .copied()
      .find(|token| token.class() == class)
  }

  /// Which level this token sits at.
  #[must_use]
  pub const fn level(self) -> Level {
    match self {
      Self::MolElision
      | Self::MolRemain
      | Self::MolInflight
      | Self::MolDeltaOver
      | Self::MolDeltaUnder
      | Self::MolFlagLabel
      | Self::MolQualifier => Level::Molecule,
      _ => Level::Atom,
    }
  }

  /// Whether a checker can find this token's shape in output.
  #[must_use]
  pub const fn gating(self) -> Gating {
    match self {
      // `local` is an ordinary English word, which is why it is only
      // ever matched as a whole field and never inside running prose.
      // The same sentence is what stops the rule recolouring `--local`.
      Self::AtOriginLocal => Gating::Declared,
      _ => Gating::Gated,
    }
  }

  /// The one intention this token resolves.
  ///
  /// Exhaustive, with no wildcard: a new row must state its intention
  /// to compile, which is the point of the whole layer.
  #[must_use]
  pub const fn intention(self) -> Intention {
    match self {
      // A fact about the run, not a verdict on it. Delimiters and
      // separators join them: structure recedes so the content wins,
      // and a label's own CONTENT is not this arm's business - it
      // comes from the flag atom inside, which is how one molecule
      // carries a recessed `default` and a warning `dirty`.
      Self::AtDur
      | Self::AtDurPred
      | Self::AtRate
      | Self::AtRev
      | Self::AtOriginLocal
      | Self::MolFlagLabel
      | Self::MolQualifier
      | Self::AtProse => Intention::INK_3,
      // What the operator acts on, retypes, or must notice, plus the
      // two transfer counts.
      //
      // `MolInflight` stays here, on the accent, and that is deliberate
      // rather than an oversight now that `in-flight` is its own hue.
      // The molecule is `|v 23 pulling`: its glyph is `TransferPull`,
      // which keeps the accent, and "a glyph and its ink always agree"
      // is a rule of this layer. Moving the molecule without its glyph
      // would put the two channels in disagreement, which is the defect
      // the glyph-to-intention table exists to prevent. The transfer
      // ATOMS are here for the same reason: they are drawn beside those
      // same glyphs.
      //
      // The hue that moved is the BUILD marker, `OutcomeInFlight`. A
      // node compiling and bytes arriving are two different facts and
      // the surface this change is measured against shows both in one
      // frame.
      Self::AtOriginRemote
      | Self::AtPathWork
      | Self::AtPathInput
      | Self::AtInstallable
      | Self::MolInflight
      | Self::AtTransferPull
      | Self::AtTransferPush => Intention::ACCENT,
      // Identity: which thing, not how it is going. A kind and a
      // default flag are identity too - a reader scanning a column of
      // outputs wants the NAME, and the kind beside it is how they tell
      // two same-named things apart rather than a verdict on either.
      //
      // One ink for every kind, which is the whole request: a
      // `nixos-module` must look the same in `xi show` as in a doctor
      // report or the reader learns it twice.
      Self::AtTitleH1 => Intention::INK_1,
      Self::AtRemote | Self::AtKind | Self::AtFlagDefault | Self::AtTitleH2 => {
        Intention::INK_2
      },
      // Ground truth and absence, both deliberately recessed.
      Self::AtPathStore
      | Self::MolElision
      | Self::MolRemain
      | Self::AtEmpty => Intention::INK_4,
      // The one split in the delta family that is meaning, not drift.
      // Slower than usual, and a dirty tree. Both are warnings: one
      // says the run took longer than its history predicts, the other
      // says the artefact corresponds to no commit. Each is the fact
      // most likely to explain a surprise in its own surface, so
      // neither is ever recessed.
      //
      // `at-flag-dirty` being here rather than beside `at-flag-default`
      // is the reason the two flags are separate rows at all. One list
      // of flags with one ink would have made this distinction
      // unstateable.
      Self::MolDeltaOver | Self::AtFlagDirty => Intention::WARNING,
      Self::MolDeltaUnder => Intention::SUCCESS,
    }
  }

  /// An example a reader can recognise the token by.
  #[must_use]
  pub const fn example(self) -> &'static str {
    match self {
      Self::AtDur => "1m04s",
      Self::AtDurPred => "~2m10s",
      Self::AtRate => "18 MiB/s",
      Self::AtRev => "7551caf",
      Self::AtOriginLocal => "local",
      Self::AtOriginRemote => "@builder-01",
      Self::AtPathWork => "./modules/base.nix",
      Self::AtPathInput => "nixpkgs:/lib/modules.nix",
      Self::AtPathStore => "/nix/store/0rw4gdh428ad-source/modules/base.nix",
      Self::AtInstallable => ".#packages.x86_64-linux.myapp",
      Self::AtRemote => "s3://xi-cache",
      Self::MolElision => "19 derivations elided",
      Self::MolRemain => "24 deps remain",
      Self::MolInflight => "23 pulling",
      Self::MolDeltaOver => "+22s",
      Self::MolDeltaUnder => "-18s",
      Self::AtKind => "nixos-module",
      Self::AtFlagDefault => "default",
      Self::AtFlagDirty => "dirty",
      Self::AtTransferPull => "369",
      Self::AtTransferPush => "12",
      Self::MolFlagLabel => "default, delimited",
      Self::MolQualifier => "default :: nix-shell",
      Self::AtTitleH1 => "Dependency Graph",
      Self::AtTitleH2 => "packages",
      Self::AtProse => "Yet another nix cli helper",
      Self::AtEmpty => "-",
    }
  }

  /// Why that intention and not another.
  ///
  /// The reference document's "Why that one" column, carried into the
  /// code so the lookup a reader needs does not depend on a rendered
  /// HTML file surviving.
  #[must_use]
  pub const fn rationale(self) -> &'static str {
    match self {
      Self::AtDur => {
        "A fact about the run, not a verdict on it. Bare spelling, so it \
         cannot be read as a prediction. It wore seven different inks across \
         145 occurrences before this row existed."
      },
      Self::AtDurPred => {
        "The same ink as a measurement, deliberately. The `~` already carries \
         the distinction, and encoding it twice is the error the glyph rule \
         forbids: a second channel that repeats the first buys nothing and \
         breaks when one of them is stripped."
      },
      Self::AtRate => "Measured, so it reads like every other measurement.",
      Self::AtRev => {
        "A fact, not a verdict. It wore the success intention in three places, \
         which quietly claimed a clean tree."
      },
      Self::AtOriginLocal => {
        "The unremarkable case, so it must not draw the eye. The one atom \
         whose shape is an ordinary English word, which is why it is only \
         matched as a whole field and never inside running prose."
      },
      Self::AtOriginRemote => {
        "The notable case: the machine in front of you is not the one doing \
         the work."
      },
      Self::AtPathWork => {
        "A path the operator can open. Accent, because on a failure screen it \
         is the one thing they are meant to act on."
      },
      Self::AtPathInput => {
        "A path inside a flake input. Prefixed by the input and never by `./`, \
         which would claim it is the local tree."
      },
      Self::AtPathStore => {
        "Ground truth, and deliberately recessed. It survives a rebuild, which \
         is why it is always printed; it cannot be opened, which is why it \
         never competes with the path above it. It was wearing three different \
         inks across 28 occurrences, one of them brighter than the openable \
         path."
      },
      Self::AtInstallable => {
        "What the operator asked for, and what they would type to ask again. \
         Accent for the same reason a working-tree path is."
      },
      Self::AtRemote => {
        "A cache or a host, named as a URI. Identity ink, the same as a \
         derivation name: it says which thing, not how it is going."
      },
      Self::MolElision => {
        "What was left out, how much, and why. A silent cap is forbidden, so \
         neither the count nor the reason is optional; the reason is carried \
         on the molecule for the component to place, because the design's row \
         for this token is glyph, count, unit, label. Recessed because the \
         content is what matters and this is the note about its absence."
      },
      Self::MolRemain => {
        "Work not started. Recessed, because nothing is happening to it yet. \
         Carries the waiting glyph, so it survives with no colour."
      },
      Self::MolInflight => {
        "Work moving right now. The accent marks what is live; the direction \
         glyph says which way."
      },
      Self::MolDeltaOver => {
        "Slower than its usual. Something to look at. The sign and the glyph \
         carry it without colour."
      },
      Self::AtTitleH1 => {
        "The loudest ink, and the only row that uses it. A view's own name is \
         the one thing a reader looks for when they do not yet know what they \
         are looking at. A heading that competed with its own content would be \
         a heading nobody needs; one that did not stand out at all is a line \
         of prose that happens to come first."
      },
      Self::AtTitleH2 => {
        "The same ink as a kind, deliberately. A group name IS the identity of \
         what follows it: `packages` says what the next eleven rows are, \
         exactly as `nixos-module` says what one row is. Two heading rows \
         rather than one with a level argument, because a level a caller picks \
         is a level six callers round six ways."
      },
      Self::AtProse => {
        "Recessed, because prose is read and the rows around it are scanned. A \
         description at full strength competes with the name it describes, \
         which is the wrong way round: the reader finds the name first and \
         reads the sentence only if the name was the one they wanted."
      },
      Self::AtEmpty => {
        "The most recessed ink there is, for the one thing on a surface that \
         carries no information. A row with no description still needs the \
         column to line up, so something has to be drawn, and whatever is \
         drawn must not read as content. This is the row that stops that mark \
         being a hyphen somebody typed."
      },
      Self::AtKind => {
        "Identity, not severity. Every kind wears one ink, so a `nixos-module` \
         reads the same in `xi show` as in a doctor report and the reader \
         learns it once. The inventory declined this row because no pattern \
         distinguishes a kind from a word; true of a checker and false of a \
         type, since the kind arrives in a typed field rather than being \
         recovered from bytes."
      },
      Self::AtFlagDefault => {
        "Informational, and recessed on purpose: knowing which output a bare \
         invocation picks matters when you are choosing, and is noise when you \
         are reading a list of twelve."
      },
      Self::AtFlagDirty => {
        "The one flag that is not informational. It says the artefact \
         corresponds to no commit, which is the fact most likely to explain a \
         surprise, so it carries the warning intention and is never recessed. \
         Separate row from `at-flag-default` precisely because they resolve \
         differently: one list of flags with one ink would have made the \
         distinction unstateable."
      },
      Self::AtTransferPull => {
        "The same intention `transfer-pull`'s glyph resolves. The arrow and \
         the count are one statement, and a molecule whose ink disagreed with \
         its own glyph is the defect the glyph table exists to stop."
      },
      Self::AtTransferPush => {
        "As `at-transfer-pull`. Direction is carried by the glyph, which \
         already differs; a second channel repeating it breaks when either is \
         stripped."
      },
      Self::MolFlagLabel => {
        "The DELIMITERS' ink, not the flag's. A label is two inks - the \
         brackets recede, the word does not - and this row owns only the \
         first. The second comes from the atom inside, which is how one \
         molecule carries a recessed `default` and a warning `dirty` without \
         branching."
      },
      Self::MolQualifier => {
        "Structure recedes so content wins. The rule between a name and its \
         target is scaffolding: a reader scanning `xi show` wants the names, \
         and `::` at full strength would make the column look like a list of \
         separators."
      },
      Self::MolDeltaUnder => {
        "Faster than its usual. Good news, so not the warning intention. The \
         one split in the delta family that is meaning, not drift."
      },
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn every_class_round_trips() {
    for token in ComponentToken::ALL {
      assert_eq!(ComponentToken::from_class(token.class()), Some(*token));
    }
  }

  #[test]
  fn a_level_names_only_the_level_below_it() {
    assert_eq!(Level::Atom.below(), Some(Level::Intention));
    assert_eq!(Level::Molecule.below(), Some(Level::Atom));
    assert_eq!(Level::Primitive.below(), None);
  }
}
