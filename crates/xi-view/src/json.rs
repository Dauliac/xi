//! A tiny, ordered JSON value.
//!
//! This exists so [`Envelope`](crate::Envelope) can carry a machine
//! payload without the facade taking a serialisation dependency, and so
//! that payload renders byte-identically every time: object members are a
//! `Vec` of pairs in insertion order, not a hash map, and there is no
//! floating-point variant whose formatting could vary.
//!
//! A renderer that wants `serde` is free to use it; it lives below the
//! facade, where dependencies are allowed.

use core::fmt::{self, Write as _};

/// A JSON value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Json {
  /// `null`.
  Null,
  /// `true` or `false`.
  Bool(bool),
  /// A signed integer.
  Int(i64),
  /// An unsigned integer.
  Uint(u64),
  /// A string.
  Str(String),
  /// An array.
  Arr(Vec<Self>),
  /// An object, in insertion order.
  Obj(Vec<(String, Self)>),
}

impl Json {
  /// A string value.
  #[must_use]
  pub fn str(s: impl Into<String>) -> Self {
    Self::Str(s.into())
  }

  /// An object from pairs.
  #[must_use]
  pub fn obj<K: Into<String>>(
    pairs: impl IntoIterator<Item = (K, Self)>,
  ) -> Self {
    Self::Obj(pairs.into_iter().map(|(k, v)| (k.into(), v)).collect())
  }
}

impl fmt::Display for Json {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Null => f.write_str("null"),
      Self::Bool(b) => write!(f, "{b}"),
      Self::Int(n) => write!(f, "{n}"),
      Self::Uint(n) => write!(f, "{n}"),
      Self::Str(s) => write_json_string(f, s),
      Self::Arr(items) => {
        f.write_str("[")?;
        for (i, item) in items.iter().enumerate() {
          if i > 0 {
            f.write_str(",")?;
          }
          write!(f, "{item}")?;
        }
        f.write_str("]")
      },
      Self::Obj(pairs) => {
        f.write_str("{")?;
        for (i, (key, value)) in pairs.iter().enumerate() {
          if i > 0 {
            f.write_str(",")?;
          }
          write_json_string(f, key)?;
          f.write_str(":")?;
          write!(f, "{value}")?;
        }
        f.write_str("}")
      },
    }
  }
}

fn write_json_string(f: &mut fmt::Formatter<'_>, s: &str) -> fmt::Result {
  f.write_str("\"")?;
  for ch in s.chars() {
    match ch {
      '"' => f.write_str("\\\"")?,
      '\\' => f.write_str("\\\\")?,
      '\n' => f.write_str("\\n")?,
      '\r' => f.write_str("\\r")?,
      '\t' => f.write_str("\\t")?,
      c if (c as u32) < 0x20 => write!(f, "\\u{:04x}", c as u32)?,
      c => f.write_char(c)?,
    }
  }
  f.write_str("\"")
}
