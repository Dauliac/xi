//! The runtime's own identity, taken as given and digested.

use std::{
  fmt,
  path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};

/// Which Nix answered, in enough detail that a different one keys
/// differently.
///
/// This is the output of [`crate::Recipe::Installation`], which
/// `openspec/changes/xi-nix-fact-repository/design.md` section 2 mixes
/// into every OTHER key. So a Nix upgrade invalidates everything, which
/// trades an unbounded correctness risk - Nix changing what an answer
/// MEANS - for a bounded cold-start cost.
///
/// # Taken, never sampled
///
/// Every input is handed in. Nothing here resolves a binary, runs
/// `--version` or reads a `nix.conf`, because all three are IO and this
/// crate performs none. See [`crate::Env`] for the argument, which is
/// the same one.
///
/// The resolving the caller must do is not incidental. It walks `PATH`
/// skipping anything whose first two bytes are `#!`, the way
/// `nix_command::find_real_nix_binary` does, AND it honours `XI_NIX_BIN`
/// first, because `crates/nix-command/src/lib.rs:306-313` checks that
/// variable BEFORE walking `PATH` and xi's own devshell sets it. A
/// resolver that implemented only the `PATH` half measures a runtime xi
/// is not using: `measurement-invalidation-key.md` records that exact
/// mistake, made by the script written to avoid it.
///
/// # What this identity cannot see
///
/// Declared here rather than left for a reader to find, in the manner
/// the architecture gate declares its own blind spots.
///
/// * **A path that is not valid UTF-8.** Paths reach the digest through
///   `to_string_lossy`, so two paths differing only in invalid bytes collide.
///   Accepted rather than worked around: a store path is `/nix/store/` plus a
///   base-32 hash plus a derivation name, all ASCII, and avoiding it would mean
///   either a `#[cfg(unix)]` byte path in a crate that is meant to be
///   publishable or a lossless encoding nothing here needs.
/// * **Anything the caller did not look up.** This is a digest over what it was
///   told, so a `nix.conf` the caller never read is not a `nix.conf` that does
///   not exist - it is a file this key is blind to. The recipe cannot detect
///   that, and no key can; it is a property of the sampling, which lives one
///   crate out with the rest of the IO.
/// * **A setting changed through any mechanism not listed here.** The inputs
///   are the six design.md section 2 names. A `nix.conf` that `include`s
///   another file, for instance, is covered only if the caller lists the
///   included file too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installation {
  binary:                PathBuf,
  version:               String,
  /// Sorted and deduplicated on the way in, so the field holds a set
  /// and the key cannot depend on the order Nix happened to print.
  experimental_features: Vec<String>,
  /// In the order Nix reads them, because that order is precedence and
  /// therefore part of the answer rather than bookkeeping.
  config_files:          Vec<ConfigFile>,
  nix_config:            Option<String>,
  user_conf_files:       Option<String>,
}

impl Installation {
  /// The installation at `binary` that answers `--version` with
  /// `version`.
  ///
  /// Both are required because an installation missing either is not
  /// identifiable, and an unidentifiable installation that still
  /// produced a key would hand out a key that does not move on an
  /// upgrade.
  #[must_use]
  pub fn new(binary: impl Into<PathBuf>, version: impl Into<String>) -> Self {
    Self {
      binary:                binary.into(),
      version:               version.into(),
      experimental_features: Vec::new(),
      config_files:          Vec::new(),
      nix_config:            None,
      user_conf_files:       None,
    }
  }

  /// The `nix.conf` files in play, in the order Nix reads them.
  ///
  /// A SEQUENCE and not a set, which is the opposite of
  /// [`Self::experimental_features`] and deliberately so: Nix's config
  /// files have precedence, so a later file overriding an earlier one
  /// makes the order part of what the installation answers.
  /// `/etc/nix/nix.conf` is the host's word and
  /// `~/.config/nix/nix.conf` is the invoking user's, which is the
  /// distinction `crates/xi-core/src/nix_trust.rs` exists to keep.
  #[must_use]
  pub fn config_files<I>(mut self, files: I) -> Self
  where
    I: IntoIterator<Item = ConfigFile>,
  {
    self.config_files = files.into_iter().collect();
    self
  }

  /// The experimental features this installation has enabled.
  ///
  /// Taken as a SET: the argument is sorted and deduplicated here, so
  /// the order `nix config show experimental-features` printed them in
  /// cannot reach the key. That order is not a promise, and a key that
  /// depended on it would go cold on a Nix release that reordered a
  /// list while nothing an answer depends on had changed.
  ///
  /// Replaces rather than extends, because an installation has one
  /// feature set and a second reading of it is a correction, not an
  /// addition.
  #[must_use]
  pub fn experimental_features<I, S>(mut self, features: I) -> Self
  where
    I: IntoIterator<Item = S>,
    S: Into<String>,
  {
    let mut features: Vec<String> =
      features.into_iter().map(Into::into).collect();
    features.sort_unstable();
    features.dedup();
    self.experimental_features = features;
    self
  }

  /// `NIX_CONFIG`, as the process that will invoke Nix has it.
  ///
  /// Absent by default, which means NOT SET rather than empty - the two
  /// are different questions and key differently.
  #[must_use]
  pub fn nix_config(mut self, value: impl Into<String>) -> Self {
    self.nix_config = Some(value.into());
    self
  }

  /// `NIX_USER_CONF_FILES`, which decides which per-user `nix.conf`
  /// files Nix reads at all.
  ///
  /// Part of the QUESTION rather than of the invocation, which is the
  /// subtlety design.md section 2 names as the one a migration must not
  /// flatten. See [`Self::without_user_conf_files`] for the case that
  /// exists in this tree today.
  #[must_use]
  pub fn user_conf_files(mut self, value: impl Into<String>) -> Self {
    self.user_conf_files = Some(value.into());
    self
  }

  /// Ask the host what it is configured to do, not the invoking user.
  ///
  /// Spells `NIX_USER_CONF_FILES=""`, which tokenises to an empty list
  /// and so excludes the invoking user's own `nix.conf`. That is exactly
  /// what `crates/xi-core/src/nix_trust.rs:114` does and why: a trusted
  /// setting read back out of the user's own file is worthless, because
  /// any user can write `trusted-users = me` into it and the daemon
  /// ignores that line just as thoroughly as it ignores their
  /// substituters. A gate that believed the file would answer "yes" to
  /// everyone.
  ///
  /// It exists as its own method rather than leaving every caller to
  /// write `user_conf_files("")` because the empty string is the whole
  /// content of the decision, and an empty-string argument is the kind
  /// of thing a later reader tidies into an `Option::unwrap_or_default`.
  /// Named, it cannot be tidied by accident.
  #[must_use]
  pub fn without_user_conf_files(self) -> Self {
    self.user_conf_files("")
  }

  /// Which Nix this is, read out of the version it printed.
  ///
  /// DECODED rather than taken as a seventh input, which is a departure
  /// from design.md section 2's list and the reason is worth stating.
  /// The variant is a function of the version string, so accepting it
  /// separately would make it possible to build an `Installation`
  /// claiming Lix out of a `CppNix` version - a disagreement between two
  /// inputs that no key can detect, because both would be digested and
  /// both would be wrong together.
  ///
  /// It is therefore NOT fed to [`Self::key`] either. The version string
  /// is digested whole, so a variant cannot change without the key
  /// moving, and digesting the derived value as well would add a claim
  /// to the key that no test could hold up. If this reading itself
  /// changes - a fork learns a name, say - what moved is xi's DECODE and
  /// not what Nix answered, and design.md section 2 gives a composed key
  /// its own `schema` component for exactly that.
  #[must_use]
  pub fn variant(&self) -> Variant {
    Variant::of(&self.version)
  }

  /// This installation's contribution to every key.
  ///
  /// Every input reaches it, and the framing is what makes the digest a
  /// function of the inputs rather than of the bytes they happen to
  /// concatenate to - see [`tagged`]. The one value that does NOT reach
  /// it is [`Self::variant`], which is derived from the version and
  /// therefore adds no information; that is argued where it is defined.
  ///
  /// The digest carries no format number of its own. It does not need
  /// one: a change to this encoding changes every digest it produces, so
  /// the old keys stop matching and the facts behind them go cold, which
  /// is the safe direction. design.md section 2 puts `format` and
  /// `schema` in the COMPOSED key, where they answer a different
  /// question - whether xi's own decode of an answer changed.
  #[must_use]
  pub fn key(&self) -> InstallationKey {
    let mut digest = Sha256::new();
    tagged(
      &mut digest,
      "binary",
      self.binary.to_string_lossy().as_bytes(),
    );
    tagged(&mut digest, "version", self.version.as_bytes());
    for feature in &self.experimental_features {
      tagged(&mut digest, "experimental-feature", feature.as_bytes());
    }
    for file in &self.config_files {
      tagged(
        &mut digest,
        "config-file-path",
        file.path.to_string_lossy().as_bytes(),
      );
      tagged_option(
        &mut digest,
        "config-file-contents",
        file.contents.as_deref(),
      );
    }
    tagged_option(&mut digest, "NIX_CONFIG", self.nix_config.as_deref());
    tagged_option(
      &mut digest,
      "NIX_USER_CONF_FILES",
      self.user_conf_files.as_deref(),
    );
    InstallationKey(format!("{:x}", digest.finalize()))
  }
}

/// Which Nix is installed, as far as its own `--version` line says.
///
/// It matters because the runtimes disagree about things the fact store
/// branches on. `measurement-invalidation-key.md` probed all sixteen
/// measured flake states on each of the three runtimes reachable from
/// this one devshell: `fingerprint` is present in all sixteen on both
/// `CppNix` releases and absent in all sixteen on Lix. Which one a
/// consumer gets is decided by THEIR overlay order -
/// `nix/overlays.nix:38-46` wraps `prev.nix`, and its own comment
/// documents the Lix route - so this is a property of the host and not
/// of xi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Variant {
  /// Upstream Nix, which prints `nix (Nix) <version>`.
  CppNix,
  /// Lix, which prints `nix (Lix, like Nix) <version>`.
  Lix,
  /// Something that has not been measured by this effort.
  ///
  /// Not a failure and not a fallback to `CppNix`. Every behaviour the
  /// fact store branches on was measured per RUNTIME rather than per
  /// family, so a fork nobody has probed gets no inherited answer. A
  /// caller that needs more has the version string, kept verbatim.
  Unknown,
}

impl Variant {
  /// Read the variant out of what `nix --version` printed.
  ///
  /// Matches on the parenthesised vendor, because that is where both
  /// known runtimes put their name: `nix (Nix) 2.34.7` and
  /// `nix (Lix, like Nix) 2.95.2`.
  ///
  /// Lix is tested FIRST and that order is load-bearing: Lix's vendor
  /// CONTAINS `Nix`, so a reading that looked for `Nix` first would
  /// call Lix `CppNix` - and be wrong about precisely the runtime whose
  /// `fingerprint` behaviour differs from the other two. That is the
  /// mistake two rounds of this effort made about this very tree, and
  /// `tests/bdd_installation.rs` has been seen to go red when the two
  /// branches are swapped.
  ///
  /// An earlier revision took `version.lines().next()` and trimmed the
  /// vendor, on the stated grounds that a captured `--version` carries
  /// its newline. Both were removed: the newline falls after the `)`,
  /// so the parens already delimit the vendor, and no test could be
  /// written that either step made pass. They were defensive against
  /// nothing and read as if they were defending something.
  #[must_use]
  pub fn of(version: &str) -> Self {
    let Some(vendor) = version
      .split_once('(')
      .and_then(|(_, rest)| rest.split_once(')'))
      .map(|(vendor, _)| vendor)
    else {
      return Self::Unknown;
    };
    if vendor.starts_with("Lix") {
      Self::Lix
    } else if vendor == "Nix" {
      Self::CppNix
    } else {
      Self::Unknown
    }
  }

  /// The name this variant is spelled with in a message.
  #[must_use]
  pub const fn as_str(self) -> &'static str {
    match self {
      Self::CppNix => "cppnix",
      Self::Lix => "lix",
      Self::Unknown => "unknown",
    }
  }
}

impl fmt::Display for Variant {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(self.as_str())
  }
}

/// One `nix.conf` Nix reads, identified by WHERE it is and WHAT it says.
///
/// The contents arrive as bytes and are digested here, which is the
/// division of labour this crate exists for: the fact store opens the
/// file, because that is IO, and this side turns the bytes into a value
/// that can be compared. Keeping the digest on this side also means the
/// bytes never have to be held or written anywhere, which matters
/// because a `nix.conf` can hold a `netrc-file` path or an access-token
/// line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigFile {
  path:     PathBuf,
  /// `None` means the path was looked for and was not there, which is a
  /// different reading of the host from a file that exists and is
  /// empty. Both contribute no settings, so keeping them apart costs at
  /// most one cold start - against a key that fails to move, which
  /// costs a wrong answer.
  contents: Option<String>,
}

impl ConfigFile {
  /// A file that exists, holding `contents`.
  ///
  /// The bytes are digested immediately and not retained.
  #[must_use]
  pub fn present(path: impl Into<PathBuf>, contents: &[u8]) -> Self {
    let mut digest = Sha256::new();
    digest.update(contents);
    Self {
      path:     path.into(),
      contents: Some(format!("{:x}", digest.finalize())),
    }
  }

  /// A file Nix would have read at `path`, which is not there.
  #[must_use]
  pub fn absent(path: impl Into<PathBuf>) -> Self {
    Self {
      path:     path.into(),
      contents: None,
    }
  }

  /// Where Nix would have read it.
  #[must_use]
  pub fn path(&self) -> &Path {
    &self.path
  }
}

/// What [`Installation::key`] produces, and the only way to produce it.
///
/// A newtype rather than a `String` so that a key composed elsewhere has
/// to be handed this value rather than any string that looks like one.
/// The installation is mixed into every other key by design, and a
/// composer that could pass a placeholder would silently opt its family
/// out of upgrade invalidation.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InstallationKey(String);

impl InstallationKey {
  /// The key as it is spelled in a composed key.
  #[must_use]
  pub fn as_str(&self) -> &str {
    &self.0
  }
}

/// Feed one named record to `digest`: its tag and its value, each
/// length-prefixed.
///
/// This framing is the whole reason the helper exists rather than a
/// `format!`. Fed end to end, `NIX_CONFIG=a` with `NIX_USER_CONF_FILES=b`
/// and `NIX_CONFIG=ab` with `NIX_USER_CONF_FILES` empty produce the same
/// bytes, so two installations that differ share a key - which is the
/// wrong-build failure this recipe exists to prevent. The scenario
/// `the_digest_cannot_be_fooled_by_moving_bytes_between_fields` in
/// `tests/bdd_installation.rs` holds that shut, and it has been seen to
/// fail with this framing removed.
///
/// Because every record carries its own TAG as well as both lengths, the
/// stream is an unambiguous encoding of a sequence of records, and a
/// sequence-valued field needs no separate count: one more feature is
/// one more record and nothing can absorb it. An earlier revision wrote
/// such a count anyway, with a comment claiming the framing was
/// otherwise insufficient. That claim was false, no test could be
/// written that the count made pass, and it was deleted rather than
/// kept as an untestable reassurance.
fn tagged(digest: &mut Sha256, tag: &str, value: &[u8]) {
  digest.update(u64::try_from(tag.len()).unwrap_or(u64::MAX).to_be_bytes());
  digest.update(tag.as_bytes());
  digest.update(u64::try_from(value.len()).unwrap_or(u64::MAX).to_be_bytes());
  digest.update(value);
}

/// Feed one named value that may be absent, distinguishing absent from
/// empty.
///
/// `None` and `Some("")` MUST key differently, and not as a nicety:
/// `crates/xi-core/src/nix_trust.rs:114` sets `NIX_USER_CONF_FILES` to
/// the EMPTY STRING deliberately, to ask for the host's answer instead
/// of the invoking user's self-report. Collapsing that into "unset"
/// would give the two questions one key and break trust detection, which
/// design.md section 2 names as the subtlety a migration must not lose.
fn tagged_option(digest: &mut Sha256, tag: &str, value: Option<&str>) {
  let mut framed = Vec::new();
  match value {
    None => framed.push(b'0'),
    Some(set) => {
      framed.push(b'1');
      framed.extend_from_slice(set.as_bytes());
    },
  }
  tagged(digest, tag, &framed);
}
