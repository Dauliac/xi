//! What a debug session was configured to do.
//!
//! One struct, one key per thing the session is allowed to decide
//! differently, and nothing in it is a colour, a glyph or a width: those
//! belong to a renderer, and this crate cannot name one.
//!
//! # The `[debug]` table of a `.xi.toml`
//!
//! Read the way `[sources]` is read, because that is the existing rule
//! this requirement says to follow: keys are kebab-case, the key list is
//! closed, an unknown key is a load-time error naming the key and the
//! line it is on, and a wrongly typed value is an error rather than a
//! coercion.
//!
//! Two lists, [`DEBUG_KEYS`] and [`DEBUG_TABLE_KEYS`], kept separate for
//! the reason `[sources]` keeps them separate and for one more:
//! [`written_order`] is scalars-then-sub-tables by construction, so a
//! writer following it cannot produce a document in which a scalar sits
//! below a sub-table header. TOML would read such a scalar as a key of
//! the sub-table, silently, and `tests/bdd_debug_config.rs` measures
//! that rather than asserting it.
//!
//! # What this does not yet have
//!
//! Flags. "Every flag has a config key and every key has a flag" is the
//! rule, and there is no `xi debug` subcommand in this change: section
//! 11 of `tasks.md` has five tasks and none of them wires one. So the
//! keys are declared and the flags arrive with the command that would
//! carry them. Writing `--recap-lines` into a remedy today would print a
//! flag that does not run, which is a defect this change exists to
//! remove.

use core::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use crate::inject::PathMode;

/// Every scalar key the `[debug]` table accepts, in written order.
///
/// Closed: anything else is a load-time error, so a typo surfaces at
/// config load instead of silently doing nothing. Spelled in kebab-case,
/// which is how a `.xi.toml` spells a key.
pub const DEBUG_KEYS: &[&str] =
  &["path-mode", "min-reference-chars", "recap-lines"];

/// Every sub-table the `[debug]` table accepts.
///
/// Empty today, and that is a fact rather than an omission: nothing the
/// session is configured with is a map of records. It exists anyway,
/// because [`written_order`] has to know which keys are sub-tables in
/// order to put them last, and a list that only comes into being on the
/// day it is needed is a list that is written in a hurry on that day.
pub const DEBUG_TABLE_KEYS: &[&str] = &[];

/// Every `[debug]` key, in the order a writer must emit them.
///
/// Scalars first, sub-tables last, by construction rather than by
/// convention: the chain is what produces the order, so there is no
/// ordering for a caller to get wrong.
///
/// TOML forbids adding a scalar to a table once a sub-table of it has
/// been opened. It does not report that as an error; it reads the
/// scalar as a key of the sub-table. So a writer that emitted
/// `[debug.secrets]` before `recap-lines` would produce a document in
/// which `recap-lines` is a secret, and both the writer and the reader
/// would be working correctly.
#[must_use]
pub fn written_order() -> Vec<&'static str> {
  DEBUG_KEYS.iter().chain(DEBUG_TABLE_KEYS).copied().collect()
}

/// Why a `[debug]` table could not be read.
///
/// The key is a field rather than a phrase inside the message, because
/// the requirement is that loading "fails naming the key": a field is
/// named whatever a renderer does with it, and a substring is named
/// only as long as nobody rewords the sentence around it. That is the
/// one deliberate difference from `xi_core::sources::ConfigError`,
/// which this is otherwise the same shape as.
///
/// Not shared with it, and the reason is a dependency rather than a
/// preference: `xi-core` is the largest consumer crate in the
/// workspace, and an edge from this one to it for the sake of a
/// four-field struct would cost every future reader the question of
/// what else came with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
  /// The file the table was read from.
  pub path:    PathBuf,
  /// The 1-based line the offending key is on.
  pub line:    usize,
  /// The key at fault.
  pub key:     String,
  /// What is wrong with it.
  pub message: String,
}

impl core::fmt::Display for ConfigError {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    write!(f, "{}:{}: {}", self.path.display(), self.line, self.message)
  }
}

impl core::error::Error for ConfigError {}

/// The 1-based line `offset` falls on in `raw`.
fn line_of(raw: &str, offset: usize) -> usize {
  raw
    .get(..offset)
    .map_or(1, |head| head.matches('\n').count().saturating_add(1))
}

/// A non-zero literal, as a value rather than as an unwrap.
///
/// `NonZeroUsize::new(12).unwrap()` costs a `clippy::unwrap_used`, which
/// this workspace denies, and `expect` costs the same argument one word
/// further on. A literal that is not zero cannot be `None`, so the
/// fallback is unreachable rather than wrong.
const fn non_zero(n: usize) -> NonZeroUsize {
  match NonZeroUsize::new(n) {
    Some(value) => value,
    None => NonZeroUsize::MIN,
  }
}

/// How a debug session behaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DebugConfig {
  /// Where the session's `PATH` comes from.
  ///
  /// A named mode rather than a boolean, because a third one is
  /// plausible and a boolean would have to be replaced rather than
  /// extended. See [`PathMode`].
  pub path_mode:           PathMode,
  /// The shortest store-hash prefix the session will resolve.
  ///
  /// A [`NonZeroUsize`], because a minimum of zero accepts the empty
  /// prefix, and the empty prefix matches every derivation there is.
  pub min_reference_chars: NonZeroUsize,
  /// How many log lines the recap reproduces above the first prompt.
  ///
  /// A [`NonZeroUsize`], so "recap nothing" is not a value: a prompt
  /// with no context above it is the defect the recap exists to remove,
  /// and a key that could be set to zero is a key that could restore it.
  /// Turning the recap off is not a budget of zero; it would be a
  /// different key, and there is deliberately not one.
  pub recap_lines:         NonZeroUsize,
}

impl DebugConfig {
  /// The default recap budget.
  ///
  /// Twelve, and the number is argued rather than inherited. Nix's own
  /// `log-lines = 25` is a budget against the *log*; this one is a
  /// budget against the *screen*, because what sits below it is a
  /// prompt. Twelve leaves the session's own state block and the prompt
  /// visible on a twenty-four row terminal, and the full log is one
  /// command away in every case.
  pub const RECAP_LINES: NonZeroUsize = non_zero(12);

  /// The default minimum store-hash prefix: eight characters.
  ///
  /// Argued rather than copied from git. A nix store hash is 32
  /// characters of base32, so eight of them are 40 bits. The catalogue
  /// a session resolves against is one build's derivations, a few
  /// thousand at the outside, and the chance that any two of three
  /// thousand share an eight-character prefix is about two in a
  /// million. The resolver still refuses when two do, so this number
  /// is not what prevents a collision; it is what stops the session
  /// teaching an operator that four characters were enough, in a
  /// session where they happened to be.
  ///
  /// Thirty-two would make a prefix useless, and a complete store path
  /// already serves the operator who wants to be exact.
  pub const MIN_REFERENCE_CHARS: NonZeroUsize = non_zero(8);

  /// Read the `[debug]` table out of a `.xi.toml`.
  ///
  /// A document with no `[debug]` table is not an error: it yields the
  /// defaults, so a `.xi.toml` that predates this capability keeps
  /// working. A `[debug]` table with some of the keys set is not an
  /// error either; the rest keep their defaults.
  ///
  /// # Errors
  ///
  /// [`ConfigError`] naming the key and its line for a TOML syntax
  /// error, an unknown key, a wrongly typed value, or a value no
  /// setting answers to.
  pub fn from_toml_str(path: &Path, raw: &str) -> Result<Self, ConfigError> {
    // `Document`, not `DocumentMut`: only the immutable parse retains
    // source spans, and without spans every error would report line 1.
    let doc = toml_edit::Document::parse(raw).map_err(|e| {
      ConfigError {
        path:    path.to_path_buf(),
        line:    e.span().map_or(1, |span| line_of(raw, span.start)),
        key:     String::new(),
        message: e.message().to_owned(),
      }
    })?;

    let Some(table) = doc.get("debug").and_then(toml_edit::Item::as_table)
    else {
      return Ok(Self::default());
    };

    let line_for = |key: &str| -> usize {
      table
        .key(key)
        .and_then(toml_edit::Key::span)
        .or_else(|| table.span())
        .map_or(1, |span| line_of(raw, span.start))
    };
    let fail = |key: &str, message: String| {
      ConfigError {
        path: path.to_path_buf(),
        line: line_for(key),
        key: key.to_owned(),
        message,
      }
    };

    for (key, _) in table {
      if !DEBUG_KEYS.contains(&key) && !DEBUG_TABLE_KEYS.contains(&key) {
        return Err(fail(key, format!("unknown key `{key}` in [debug]")));
      }
    }

    let mut config = Self::default();

    if let Some(item) = table.get("path-mode") {
      // A string rather than a boolean, and the type check is where
      // that stops being a preference: `path-mode = true` is refused
      // rather than read as "augment, yes".
      let spelled = item.as_str().ok_or_else(|| {
        fail(
          "path-mode",
          "`path-mode` must be a string naming a mode, not a boolean: a third \
           mode is plausible and a boolean would have to be replaced rather \
           than extended"
            .to_owned(),
        )
      })?;
      config.path_mode = PathMode::of_key(spelled)
        .map_err(|e| fail("path-mode", e.to_string()))?;
    }
    if let Some(item) = table.get("min-reference-chars") {
      config.min_reference_chars = positive(item, "min-reference-chars")
        .map_err(|m| fail("min-reference-chars", m))?;
    }
    if let Some(item) = table.get("recap-lines") {
      config.recap_lines =
        positive(item, "recap-lines").map_err(|m| fail("recap-lines", m))?;
    }

    Ok(config)
  }

  /// Write this configuration into `table`, in [`written_order`].
  ///
  /// Every key is written, including the ones left at their default:
  /// a configuration file that shows only what was changed cannot be
  /// read as an answer to "what is this session doing".
  pub fn write_into(&self, table: &mut toml_edit::Table) {
    for key in written_order() {
      match key {
        "path-mode" => {
          table.insert(key, toml_edit::value(self.path_mode.key()));
        },
        "min-reference-chars" => {
          table.insert(key, toml_edit::value(as_i64(self.min_reference_chars)));
        },
        "recap-lines" => {
          table.insert(key, toml_edit::value(as_i64(self.recap_lines)));
        },
        // Unreachable while `DEBUG_TABLE_KEYS` is empty, and the arm
        // exists so the day it is not, the compiler is not the only
        // thing that notices.
        _ => {},
      }
    }
  }

  /// This configuration as the `[debug]` table of a document.
  #[must_use]
  pub fn to_toml(&self) -> String {
    let mut doc = toml_edit::DocumentMut::new();
    let mut table = toml_edit::Table::new();
    table.set_implicit(false);
    self.write_into(&mut table);
    doc.insert("debug", toml_edit::Item::Table(table));
    doc.to_string()
  }
}

/// A positive integer key, or why it is not one.
fn positive(item: &toml_edit::Item, key: &str) -> Result<NonZeroUsize, String> {
  let n = item
    .as_integer()
    .ok_or_else(|| format!("`{key}` must be an integer"))?;
  usize::try_from(n)
    .ok()
    .and_then(NonZeroUsize::new)
    .ok_or_else(|| format!("`{key}` must be greater than zero, not {n}"))
}

/// A count as TOML writes it.
fn as_i64(n: NonZeroUsize) -> i64 {
  i64::try_from(n.get()).unwrap_or(i64::MAX)
}

impl Default for DebugConfig {
  fn default() -> Self {
    Self {
      path_mode:           PathMode::default(),
      min_reference_chars: Self::MIN_REFERENCE_CHARS,
      recap_lines:         Self::RECAP_LINES,
    }
  }
}
