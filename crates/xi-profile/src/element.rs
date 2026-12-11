//! One member of a profile, and the provenance it may or may not carry.
//!
//! The model both adapters produce. A reader of this module should be
//! able to tell what came out of a `manifest.json` from what came out of
//! a `manifest.nix` without being told which adapter ran, because the
//! difference is in the values rather than in the types: a
//! [`Provenance::Recorded`] is a profile that wrote the flake reference
//! down, and a [`Provenance::Unrecorded`] is one whose manifest has no
//! field for it.

use xi_view::{Absence, Value};

use crate::provides::Provided;

/// A Nix profile priority, and the one place the integer is allowed to be.
///
/// # Why a newtype over a plain `i64`
///
/// The hard constraint this type enforces is "no operator-facing output
/// contains a Nix priority integer", and a `i64` field cannot enforce
/// anything: every integer in Rust is one `{}` away from a screen. So the
/// integer is wrapped, the wrapper implements neither
/// [`core::fmt::Display`] nor `ToString`, and the only way back to a
/// number is [`Self::as_nix_argument`] - whose name says where the number
/// is allowed to go.
///
/// That the wrapper is `Ord` is the other half. The shadow rule is
/// arithmetic over the colliding set's minimum and maximum, so comparing
/// two priorities has to stay cheap and total; what must not be cheap is
/// *printing* one.
///
/// # The default is nix's, measured rather than assumed
///
/// [`Self::NIX_DEFAULT`] is `5`. That is nix's own default for an element
/// with no `meta.priority`, and it is what both profiles on the host this
/// change was measured against report: the user profile's single
/// `home-manager-path` element and the root profile's `lix` and
/// `nss-cacert` all answer `"priority": 5`. The constant matters because
/// a `manifest.nix` records no priority at all for an element whose
/// `meta` is empty, and a reader that guessed `0` there would compute a
/// shadow decision that disagrees with the one nix would make.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Priority(i64);

impl Priority {
  /// What nix gives an element whose `meta` names no priority.
  pub const NIX_DEFAULT: Self = Self(5);

  /// Name a priority a manifest recorded, or that a rule computed.
  #[must_use]
  pub const fn of(value: i64) -> Self {
    Self(value)
  }

  /// The integer, on its way into an argv and nowhere else.
  ///
  /// Spelled as what it is for. A method called `get` or `value` would be
  /// reached for by a surface that wanted to print the number, and the
  /// whole point of the newtype is that such a surface has to type a name
  /// that reads wrong in a rendering path.
  #[must_use]
  pub const fn as_nix_argument(self) -> i64 {
    self.0
  }

  /// One step in front of this priority, which is how a package takes a
  /// name.
  ///
  /// Saturating, because the alternative at `i64::MIN` is a panic in a
  /// pure function the specification requires to be total. A profile
  /// holding an element at `i64::MIN` is already beyond anything nix
  /// writes, and the honest answer there is "as far in front as there
  /// is".
  #[must_use]
  pub const fn in_front_of(self) -> Self {
    Self(self.0.saturating_sub(1))
  }

  /// One step behind this priority, which is how a package declines a
  /// name.
  #[must_use]
  pub const fn behind(self) -> Self {
    Self(self.0.saturating_add(1))
  }
}

/// Why a profile recorded no flake reference for an element.
///
/// A closed set, and that is the point: the sentence an operator reads is
/// written once, here, beside the condition that produces it. A `String`
/// in [`Provenance::Unrecorded`] would have let each adapter word its own
/// absence, and two adapters wording one absence two ways is the defect
/// the facade's [`Absence`] exists to prevent one layer up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Unrecorded {
  /// The profile's manifest is `manifest.nix`, written by `nix-env` or by
  /// a home-manager activation, and that format has no field for a flake
  /// reference at all.
  ///
  /// The measured case, and the common one: on the host this change was
  /// designed against, both the user profile and the root profile are
  /// `user-environment` builds carrying `manifest.nix`.
  NixEnvManifest,
  /// The manifest is a `manifest.json` whose `version` predates the
  /// fields.
  ///
  /// Version 1 carried neither `originalUrl` nor `attrPath`. An element
  /// read out of one is present and installed; what is missing is only
  /// where it came from.
  ManifestPredatesTheFields,
  /// The manifest is current and the element's entry simply has no
  /// `originalUrl`.
  ///
  /// nix writes an element with no flake reference when the installable
  /// was a store path rather than a flake output. The element is as real
  /// as any other; there is no upstream to name.
  InstalledFromAStorePath,
  /// The entry records half of a flake reference.
  ///
  /// nix writes `originalUrl` and `attrPath` out of one flake reference
  /// and its fragment, so one without the other is a manifest xi did not
  /// write and cannot complete. The element is installed; what is not
  /// trustworthy enough to print is where it came from.
  ///
  /// A variant and not a [`Provenance::Recorded`] with an empty half,
  /// which was the other shape available. Half a reference rendered as
  /// `flake:nixpkgs#` is worse than an absence: it reads as a value, so a
  /// reader retypes it, and nix refuses it.
  HalfRecorded,
}

impl Unrecorded {
  /// Why the fact is not there, in words an operator reads.
  ///
  /// Returns a `&'static str` rather than building a sentence, so the
  /// wording is a constant a test can pin and not a format string a
  /// caller can vary.
  #[must_use]
  pub const fn because(self) -> &'static str {
    match self {
      Self::NixEnvManifest => {
        "this profile's manifest is manifest.nix, which records no flake \
         reference"
      },
      Self::ManifestPredatesTheFields => {
        "this profile's manifest predates the field that records a flake \
         reference"
      },
      Self::InstalledFromAStorePath => {
        "installed from a store path, so there is no flake reference to record"
      },
      Self::HalfRecorded => {
        "this element's entry records half a flake reference, which nix would \
         not accept back"
      },
    }
  }
}

/// Where an element came from, when the profile wrote it down.
///
/// # Why this is not `Option<String>`
///
/// Because `None` and "not applicable" render the same and mean
/// different things, and the specification asks for the difference by
/// name: an element with no recorded provenance "MUST be rendered as an
/// absence carrying its reason, rather than as a blank cell or an omitted
/// row". An `Option` has nowhere to put the reason, so the reason would
/// have been chosen by whichever surface drew the blank - which is the
/// consumer-formats-the-value defect, with a missing value in it instead
/// of a byte count.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Provenance {
  /// The profile recorded the flake reference and the attribute path.
  Recorded {
    /// The flake reference as the operator typed it, for example
    /// `flake:nixpkgs`.
    original_url: String,
    /// The attribute inside it, for example
    /// `legacyPackages.x86_64-linux.ripgrep`.
    attr_path:    String,
  },
  /// The profile recorded nothing, and says why.
  Unrecorded(Unrecorded),
}

impl Provenance {
  /// The provenance as a value a renderer can draw.
  ///
  /// The one conversion in this crate, and it is here rather than at a
  /// call site for the reason every other spelling rule in this
  /// workspace is: `xi list`, `xi info` and `xi search` all show this
  /// column, and three call sites building the [`Absence`] themselves
  /// would be three chances to word it differently.
  ///
  /// [`Value::Text`] and not a flake-reference variant, because the
  /// facade has no such variant and this change does not add one:
  /// `original_url#attr_path` is the spelling nix itself accepts back,
  /// which is what makes it the useful thing to show rather than merely
  /// the fields joined.
  #[must_use]
  pub fn value(&self) -> Value {
    match self {
      Self::Recorded {
        original_url,
        attr_path,
      } => Value::text(format!("{original_url}#{attr_path}")),
      Self::Unrecorded(why) => Value::Absent(Absence::new(why.because())),
    }
  }
}

/// One member of a profile.
///
/// # Why `provides` is a field and not a method
///
/// Expanding a store path into the names it puts on `PATH` is a
/// directory read, and a method that did it on every call would turn
/// "which of these forty elements provides `fd`" into forty directory
/// reads per question. It is read once, when the profile is opened, and
/// held - so the type a caller gets back is already reconciled, which is
/// the whole of what `open` promises.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
  /// The name the profile knows it by, for example `ripgrep` or
  /// `home-manager-path`.
  ///
  /// Not the package name and not the binary name: it is the element's
  /// key in the profile, which for a declaratively deployed closure is
  /// the name of the whole closure and for an imperative install is
  /// usually the attribute's last component.
  pub name:        String,
  /// Where it came from, or why that is not recorded.
  pub provenance:  Provenance,
  /// The store paths the element installs.
  pub store_paths: Vec<String>,
  /// Which symlink wins inside the union, as nix records it.
  pub priority:    Priority,
  /// Whether nix considers the element active in the profile.
  pub active:      bool,
  /// The names it puts on `PATH`, read out of its store paths' `bin` and
  /// `sbin` directories.
  ///
  /// Empty for an element that ships no executables, which is an answer
  /// and not a failure: a profile holds fonts and man pages too.
  ///
  /// [`Provided`] and not `String`, because a union element answers two
  /// questions at once. MEASURED: the home-manager closure is one
  /// element called `home-manager-path` whose `bin/rg` links into
  /// `ripgrep-15.1.0`, so "what runs when I type rg" and "which package
  /// put it there" have different answers and the second is the one the
  /// specification asks to be named.
  pub provides:    Vec<Provided>,
}

impl Element {
  /// An element with no provenance recorded, at nix's default priority.
  ///
  /// The shape a `manifest.nix` profile produces, and the shape a test
  /// reaches for most, which is why it is the terse constructor.
  #[must_use]
  pub fn unrecorded(name: impl Into<String>, why: Unrecorded) -> Self {
    Self {
      name:        name.into(),
      provenance:  Provenance::Unrecorded(why),
      store_paths: Vec::new(),
      priority:    Priority::NIX_DEFAULT,
      active:      true,
      provides:    Vec::new(),
    }
  }

  /// The same element, installed from `original_url#attr_path`.
  #[must_use]
  pub fn from_flake(
    mut self,
    original_url: impl Into<String>,
    attr_path: impl Into<String>,
  ) -> Self {
    self.provenance = Provenance::Recorded {
      original_url: original_url.into(),
      attr_path:    attr_path.into(),
    };
    self
  }

  /// The same element, at `priority`.
  #[must_use]
  pub const fn at_priority(mut self, priority: Priority) -> Self {
    self.priority = priority;
    self
  }

  /// The same element, installing `paths`.
  #[must_use]
  pub fn installing(mut self, paths: Vec<String>) -> Self {
    self.store_paths = paths;
    self
  }

  /// The same element, known to provide `names` on `PATH`.
  #[must_use]
  pub fn providing(mut self, names: Vec<Provided>) -> Self {
    self.provides = names;
    self
  }

  /// What it puts on `PATH` under `name`, when it puts anything there.
  ///
  /// Returns the [`Provided`] rather than a `bool`, because every caller
  /// that asks whether an element provides a name goes on to ask which
  /// package inside it does, and a `bool` makes that a second lookup over
  /// the same list.
  #[must_use]
  pub fn provided(&self, name: &str) -> Option<&Provided> {
    self.provides.iter().find(|provided| provided.name == name)
  }

  /// Whether it puts `name` on `PATH`.
  #[must_use]
  pub fn provides_binary(&self, name: &str) -> bool {
    self.provided(name).is_some()
  }
}
