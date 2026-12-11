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
//! component, which is where drift can occur." Twenty-three atoms and
//! seven molecules.
//!
//! The paragraph here used to end "and the things that are deliberately
//! *not* rows - a derivation name, a unit, a label - are owned by
//! whatever places them, because no pattern distinguishes
//! `openssl-3.4.1` from any other word and a checker that pretended
//! otherwise would recolour prose."
//!
//! A name is a row as of bead xi-hxja, and the sentence above is what
//! was wrong with the old one rather than what was right about it: it
//! answers "can a checker FIND this" and then draws a conclusion about
//! whether the thing may EXIST. Those are different questions, and
//! [`Gating`] is the type that holds them apart. `at-kind` made the same
//! trip for the same reason. What is still true is the half about
//! ownership - the component that places a name owns it - and that is
//! now stated as `Gating::Declared` instead of as an absence.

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
  /// A measured size. `2.1 GiB`.
  ///
  /// Beside [`AtRate`](Self::AtRate) because the two are one kind of
  /// claim read at two speeds, and the pair is what makes the row
  /// recognisable: `18 MiB/s` is how fast, `2.1 GiB` is how much.
  ///
  /// The row exists because three crates were spelling one quantity
  /// three ways and all three were consumers. `bytes_to_gb_string` in
  /// `xi-nixos` divided by 1024^3 and called it `GB`; `human_size` in
  /// `xi-core` walked a 1024 ladder and called it `GiB`; `gib` in
  /// `xi-deploy` could only ever say `GiB`. None of them could pick an
  /// ink either, because none of them is allowed to - so a size reached
  /// a dark terminal wearing whatever foreground it happened to be set
  /// to, which is the `at-name` defect with a different value in it.
  AtSize,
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
  /// What a thing is called. `devshell`, `vendor-cargo-deps`.
  ///
  /// The row the module documentation above declined twice, in the same
  /// sentence it declined [`AtKind`](Self::AtKind) with: "no pattern
  /// distinguishes `openssl-3.4.1` from any other word". That remains
  /// true, and it is an argument about a *gate*, not about a row - so
  /// this one answers [`Gating::Declared`] rather than not existing. A
  /// name arrives in `InventoryItem::name`, a typed field, and the
  /// component that places it knows exactly what it is holding.
  ///
  /// Until bead xi-hxja it was the one run of bytes on an inventory row
  /// with no token at all: `pen.plain(&name)`, which takes whatever
  /// foreground the operator's terminal happens to be set to. That is
  /// not "no ink" - on most dark themes it is the loudest ink on the
  /// surface - so the name's prominence was both unmanaged and
  /// scheme-blind.
  AtName,
  /// Which build of the thing. `1.2.3`.
  ///
  /// A fact *about* an identity rather than the identity, which is what
  /// decides its intention. See [`rationale`](Self::rationale).
  ///
  /// The example is bare on purpose, and the row draws more than it:
  /// where a version is appended to a name it arrives wrapped in
  /// [`Annotation`](crate::atoms::Annotation), and the pair is inked
  /// through THIS row rather than through one of its own. The rule that
  /// decides which pairs get a row is on that type; what matters here is
  /// that the pair is not part of what `at-version` *is*, so widening
  /// the example to `(1.2.3)` would claim a version is never printed
  /// without one.
  AtVersion,
  /// How many members a group has, and of what. `11 outputs`.
  ///
  /// A count with its noun, which is the half of a group heading that is
  /// not the heading. Earned by the rule the module documentation sets -
  /// "a shape earns a row only where it appears in more than one
  /// component" - and it clears it: `xi-design-component` builds this
  /// exact shape at two sites, an inventory's group header and
  /// `write_value`'s `Value::Count`, and `mol-elision` carries the same
  /// count-and-noun a third time with a glyph in front of it. The step
  /// board's `done of total steps` is NOT one of them and is not waiting
  /// on this row: a ratio is two counts, and which of them a reader is
  /// being told is the whole of what it says.
  ///
  /// Those two sites differ in exactly the way that settles where a
  /// delimiter lives. A group header APPENDS its tally, so the count
  /// arrives wrapped in [`Annotation`](crate::atoms::Annotation) and
  /// this row inks the two marks along with it; `write_value`'s count is
  /// bare. Had the pair been folded into the row - or into
  /// [`crate::atoms::Tally::spelled`] - the bare site would have grown
  /// parentheses it has no reason for, which is why the pair is a
  /// separate spelling that a caller applies and cannot vary.
  AtTally,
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
  /// A name this element does not answer to. `fd`.
  ///
  /// The row that makes "no operator-facing output contains a Nix
  /// priority integer" structural rather than conventional. A priority is
  /// an integer answering "which symlink wins inside the union"; nobody
  /// has that question, and the question they do have is "when I type
  /// `fd`, what runs". So the value drawn here is a NAME, and
  /// [`Shadow`](crate::atoms::Shadow) has one field with nowhere to put a
  /// number.
  ///
  /// # Why this is a row and `at-flag-default` is not enough
  ///
  /// `openspec/changes/xi-package-verbs`'s design calls
  /// `InventoryItem::default` - "whether a bare invocation would pick
  /// this one" - "the shadow flag under another name", and it is: the
  /// POSITIVE side of a taken-over name is already
  /// [`AtFlagDefault`](Self::AtFlagDefault). What had no row is the
  /// negative side, and the two are not one fact with a sign. An element
  /// that answers to its names is unremarkable, which is why the flag
  /// takes the identity ink; an element that does not is the fact most
  /// likely to explain a surprise, which is why this takes the warning.
  ///
  /// That split is not invented here. It is exactly the one between
  /// `at-flag-default` and [`AtFlagDirty`](Self::AtFlagDirty), and the
  /// paragraph on that row - "the fact most likely to explain a surprise
  /// in its own surface, so neither is ever recessed" - is the argument
  /// with a different surprise in it. The surprise here is an operator
  /// wondering why `fd --version` answers 10.2.0 when they installed
  /// 10.4.2, and this row is the answer.
  AtShadow,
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
    Self::AtSize,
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
    Self::AtName,
    Self::AtVersion,
    Self::AtTally,
    Self::AtKind,
    Self::AtFlagDefault,
    Self::AtFlagDirty,
    Self::AtShadow,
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
      Self::AtSize => "at-size",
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
      Self::AtName => "at-name",
      Self::AtVersion => "at-version",
      Self::AtTally => "at-tally",
      Self::AtKind => "at-kind",
      Self::AtFlagDefault => "at-flag-default",
      Self::AtFlagDirty => "at-flag-dirty",
      Self::AtShadow => "at-shadow",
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
      //
      // A NAME is the same answer reached from the other end: not one
      // word that happens to be ordinary, but an open set with no shape
      // at all. The module documentation gives the reason in full -
      // "no pattern distinguishes `openssl-3.4.1` from any other word" -
      // and that sentence is why the inventory declined the row. It is
      // an argument about what a checker can find, so it settles the
      // gating and not the existence: the component that places a name
      // owns it, exactly as the same paragraph says.
      //
      // A SHADOW is the same answer for the same reason, one step
      // further on. What it draws is a name, so no pattern can find it
      // either; what makes it declared rather than merely unfindable is
      // that the component placing it knows the relation. An element
      // holding a `Shadow` is one the reconciliation already decided does
      // not answer to that name, so the knowledge arrives with the value
      // rather than being recovered from bytes.
      Self::AtOriginLocal | Self::AtName | Self::AtShadow => Gating::Declared,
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
      | Self::AtSize
      | Self::AtRev
      | Self::AtOriginLocal
      | Self::MolFlagLabel
      | Self::MolQualifier
      | Self::AtVersion
      | Self::AtTally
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
      //
      // `AtName` joins them rather than taking the louder rung above,
      // and that was measured rather than argued. See
      // [`rationale`](Self::rationale) for the numbers.
      Self::AtTitleH1 => Intention::INK_1,
      Self::AtRemote
      | Self::AtKind
      | Self::AtName
      | Self::AtFlagDefault
      | Self::AtTitleH2 => Intention::INK_2,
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
      // `at-shadow` joins them on the same sentence read against a third
      // surprise: a name that does not resolve to the thing the operator
      // most recently installed. It is the one fact on a `xi list` row
      // that explains why `fd --version` disagrees with what they typed,
      // and a recessed answer to that question is an answer they will not
      // find. The POSITIVE side of the same fact stays on the identity
      // ink as `at-flag-default`, which is the same split this arm
      // already makes between the two flags.
      Self::MolDeltaOver | Self::AtFlagDirty | Self::AtShadow => {
        Intention::WARNING
      },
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
      Self::AtSize => "2.1 GiB",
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
      Self::AtName => "vendor-cargo-deps",
      Self::AtVersion => "1.2.3",
      Self::AtTally => "11 outputs",
      Self::AtKind => "nixos-module",
      Self::AtFlagDefault => "default",
      Self::AtFlagDirty => "dirty",
      // A name, and deliberately an ordinary one. The example is what a
      // reader recognises the row by, and the thing to recognise here is
      // that a shadow is spelled as the name that was taken over rather
      // than as a number. An example of `4` would have been the defect.
      Self::AtShadow => "fd",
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
      Self::AtSize => {
        "Measured, so it reads like every other measurement - and that \
         sentence is the whole of why this row did NOT take an intention of \
         its own. The change that asked for it asked for a measured-size \
         INTENTION, and the reason it did not get one is meaning rather than \
         separation: no colour was proposed, so no separation was measured, \
         and `just measure-hues` is what would have to say otherwise. An \
         inventory row reads `25.05 :: kernel 6.12 :: 2.1 GiB` - three facts \
         about one generation - and a size at its own loudness would claim the \
         size matters more, or less, than the kernel beside it. The ink levels \
         are a recession ladder and not a category axis, which is why \
         `at-dur`, `at-rate`, `at-rev`, `at-version` and `at-tally` are \
         already on this rung and why a size belongs on it with them."
      },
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
      Self::AtName => {
        "Identity, and the SAME ink as a kind rather than a louder one. The \
         louder one was tried first and does not exist: `ink-1` is the only \
         non-hue above `ink-2`, and `sgr.rs` emits `38;5;{ansi_256}` and \
         nothing else, so what an operator receives for `ink-1` against \
         `ink-2` is xterm 255 against xterm 252 - CIEDE2000 6.7 dark and 9.3 \
         light, under normal vision and all three dichromacies alike, since \
         both are greys. At 24-bit the same pair reads 11.4 and 10.0, which is \
         exactly how bead xi-t1kr's collision read as 0.7 while shipping 0.0. \
         There is no headroom either: xterm 255 is 3.5 from pure white and \
         xterm 233 is 3.2 from black. A name at `ink-1` would have bought a \
         distinction the wire cannot carry, and spent the view title's own ink \
         to do it - thirty member names at the loudness `at-title-h1` reserves \
         for the one thing a reader looks for first. What separates a name \
         from the facts beside it is therefore layout and not colour: a \
         measured column, a column gap, then the qualifier rule. \
         `at-flag-default` and `at-kind` already sit side by side on this same \
         row sharing this same ink, held apart the same way."
      },
      Self::AtVersion => {
        "A fact about an identity, not the identity, so it recedes behind the \
         name the way prose does - and for the same reason `at-prose` gives: a \
         version at the name's strength competes with the name it qualifies, \
         which is the wrong way round. This is the separation the palette can \
         actually deliver: `ink-2` against `ink-3` measures 20.0 on the wire \
         and 17.0 at 24-bit dark, 15.8 and 17.7 light, clearing 10 in every \
         scheme-by-simulation cell. The counter-argument is real and is \
         recorded rather than hidden: `openssl-3.4.1` and `openssl-3.5.0` \
         differ ONLY by version, so a version can be the identity. It is not \
         here, because `InventoryItem` carries the two as separate fields and \
         no surface in this workspace lists two members that differ only by \
         version."
      },
      Self::AtTally => {
        "How many, of what. Recessed with the other facts, because a group \
         heading's content is its name: `packages` says what the next eleven \
         rows are and `(11 outputs)` says how far to scroll. Shares `ink-3` \
         with the durations and the rules for one reason - structure and \
         measurement both recede so the identity wins - and it is separable \
         from the heading it follows at 20.0 on the wire."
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
      Self::AtShadow => {
        "A name this element does not answer to, and the row that makes \
         \"no operator-facing output contains a Nix priority integer\" a \
         property of the types rather than a convention: what is drawn here \
         is a NAME, because the question is \"when I type fd, what runs\" and \
         never \"which symlink wins inside the union\". The warning \
         intention, on `at-flag-dirty`'s argument with a different surprise \
         in it - an operator wondering why `fd --version` answers 10.2.0 \
         when they installed 10.4.2 is reading a `xi list` row for exactly \
         this, and a recessed answer is one they will not find. The POSITIVE \
         side of the same fact stays informational as `at-flag-default`, \
         which is the same split this layer already makes between the two \
         flags. No new hue was proposed and none was measured; this shares \
         `p-violet-d` with the two rows already on it, declared with its \
         reason in `bdd_corpus_atoms.rs`."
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
