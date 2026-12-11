//! Expanding an element into the names it puts on `PATH`.
//!
//! # The one fact that made this task exist
//!
//! A profile element is a store path, and a *declaratively deployed*
//! element is a store path built by `buildEnv` - a union of every package
//! the operator declared, with one `bin` directory of symlinks into them.
//! xi saw the union and never looked inside it, so `xi search ripgrep`
//! answered "not installed" while `rg` was on `PATH`.
//!
//! MEASURED on the host this change was designed against, and the
//! numbers are the argument:
//!
//! | directory | entries |
//! | --------- | ------- |
//! | `home-manager-path/bin` | 350 |
//! | `home-manager-path/sbin` | 9 |
//!
//! and `bin/rg` is a symlink to
//! `/nix/store/jmxrpp9mj5l669s0y4f4rfdh10ln51xj-ripgrep-15.1.0/bin/rg`.
//! One element, three hundred and fifty answers to "is this already on my
//! machine", none of them previously reachable.
//!
//! # Why the link target is read as well as the name
//!
//! Because it is free and it answers a different question. The name
//! answers "when I type `rg`, is something there"; the target answers
//! "which package put it there", and inside a union those are not the
//! same - the element is called `home-manager-path` and the package is
//! called `ripgrep-15.1.0`. The specification asks for both: "the hit is
//! marked as installed, **and the element it came from is named**".
//!
//! A [`Provided`] whose `package` is `None` is the other case and is
//! meaningful rather than a failure: an element installed by
//! `nix profile add nixpkgs#ripgrep` has `bin/rg` as a real file inside
//! ripgrep's own store path, so there is no inner package to name because
//! the element *is* the package.
//!
//! # Why a trait
//!
//! So that the expansion - which is the part with a decision in it - runs
//! with no store. [`Store`] is one method wide and does nothing but list
//! a directory and read a symlink; everything that turns those into an
//! answer is in [`expand`], and `tests/bdd_provides.rs` exercises it
//! against a table.

use std::{fs, path::Path};

use crate::{element::Element, manifest::store_path_name};

/// The directories of a store path whose contents reach `PATH`.
///
/// Both, and in this order. MEASURED: the home-manager union has nine
/// entries in `sbin`, of which `accessdb` and `apropos` are also in
/// `bin`. A reader of `bin` alone would answer "no" for `mandb`, and a
/// reader that did not deduplicate would report `apropos` twice.
pub const EXECUTABLE_DIRS: &[&str] = &["bin", "sbin"];

/// One entry of an element's executable directory, as the filesystem has
/// it.
///
/// Deliberately not [`Provided`]: this is what a directory read answers,
/// and [`Provided`] is what xi concluded from it. Keeping them apart is
/// what lets the conclusion be tested without a store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Executable {
  /// The file name, which is the word an operator would type.
  pub name:     String,
  /// Where the name points, when it is a symlink.
  pub links_to: Option<String>,
}

impl Executable {
  /// An entry that is a real file rather than a link.
  #[must_use]
  pub fn file(name: impl Into<String>) -> Self {
    Self {
      name:     name.into(),
      links_to: None,
    }
  }

  /// An entry that links somewhere.
  #[must_use]
  pub fn linking(name: impl Into<String>, target: impl Into<String>) -> Self {
    Self {
      name:     name.into(),
      links_to: Some(target.into()),
    }
  }
}

/// One name an element puts on `PATH`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Provided {
  /// The name an operator would type.
  pub name:    String,
  /// The package inside the element that the name resolves into, where
  /// the element is a union and the link says which.
  ///
  /// `None` where the element *is* the package, which is every element
  /// installed by `nix profile add`.
  pub package: Option<String>,
}

impl Provided {
  /// A name whose package is the element's own.
  #[must_use]
  pub fn plain(name: impl Into<String>) -> Self {
    Self {
      name:    name.into(),
      package: None,
    }
  }

  /// A name resolving into `package` inside a union.
  #[must_use]
  pub fn from_package(
    name: impl Into<String>,
    package: impl Into<String>,
  ) -> Self {
    Self {
      name:    name.into(),
      package: Some(package.into()),
    }
  }
}

/// What a store path puts on `PATH`.
///
/// One method, because one method is all the expansion needs from a
/// store, and because a wider trait is a wider test double.
pub trait Store {
  /// Every entry of `store_path`'s executable directories.
  ///
  /// A store path that is not there, or that has no executable
  /// directory, answers with nothing. That is an answer and not a
  /// failure: a profile holds fonts, man pages and shell completions,
  /// and an element that ships no executables is a normal element.
  fn executables(&self, store_path: &str) -> Vec<Executable>;
}

/// The store as it is on this machine.
#[derive(Debug, Clone, Copy, Default)]
pub struct OnDisk;

impl Store for OnDisk {
  fn executables(&self, store_path: &str) -> Vec<Executable> {
    let root = Path::new(store_path);
    let mut out = Vec::new();
    for dir in EXECUTABLE_DIRS {
      let Ok(entries) = fs::read_dir(root.join(dir)) else {
        // No such directory, or no permission. Both mean "nothing of
        // this element reaches PATH through here", and neither is worth
        // refusing a whole profile read over.
        continue;
      };
      for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
          // A file name that is not UTF-8 is not a name an operator
          // typed, and xi has nothing to say about it.
          continue;
        };
        let links_to = fs::read_link(entry.path())
          .ok()
          .map(|target| target.to_string_lossy().into_owned());
        out.push(Executable { name, links_to });
      }
    }
    out
  }
}

/// Fill in what every element of `elements` provides.
///
/// Mutates in place rather than returning a new list, because the
/// expansion is the second half of reading a profile and not a separate
/// view of it: an `Element` whose `provides` is empty because nobody
/// expanded it is indistinguishable from one that ships no executables,
/// and that is exactly the confusion this crate removes.
pub fn expand(elements: &mut [Element], store: &impl Store) {
  for element in elements {
    let mut found: Vec<Provided> = Vec::new();
    for store_path in &element.store_paths {
      for executable in store.executables(store_path) {
        if is_wrapper_internal(&executable.name) {
          continue;
        }
        // `bin` before `sbin`, and the first spelling of a name wins.
        // MEASURED: the home-manager union carries `apropos` in both.
        if found.iter().any(|held| held.name == executable.name) {
          continue;
        }
        found.push(conclude(&executable, store_path));
      }
    }
    // A directory read has no order, and `xi list` over one unchanged
    // profile must not reshuffle between two invocations.
    found.sort();
    element.provides = found;
  }
}

/// Whether a name is `makeWrapper`'s own rather than one an operator
/// types.
///
/// MEASURED, and the reason this function exists at all. The first run of
/// the expansion against the host's real profile answered **425** names
/// for `home-manager-path`, against the 350 in `bin` and 9 in `sbin` that
/// `ls` shows. The difference is dotfiles, which `ls` hides and
/// `read_dir` does not: nix's `makeWrapper` writes the real executable as
/// `.rg-wrapped` beside a shell script called `rg`, and 77 of the 427
/// entries in that one directory are those.
///
/// They are excluded, and the reason is the question rather than
/// tidiness. "When I type `rg`, what runs" is answered by `rg`;
/// `.rg-wrapped` is how `rg` is implemented. Counting both gives two
/// answers for one command, inflates "what does this element provide" by
/// a fifth, and would put `..blueman-applet-wrapped-wrapped` - a real
/// entry in that directory, double-wrapped and double-dotted - in front
/// of an operator.
///
/// The test is the leading dot and not the `-wrapped` suffix, because the
/// suffix is one convention of several (`.name-wrapped`,
/// `..name-wrapped-wrapped`, and whatever the next wrapper generation
/// writes) while the dot is what every one of them has and what keeps the
/// name out of a shell's completion.
fn is_wrapper_internal(name: &str) -> bool {
  name.starts_with('.')
}

/// What xi concludes about one entry of one store path.
///
/// Split out and named because this is the whole decision: a link whose
/// target leaves the element's own store path names an inner package, and
/// anything else does not.
fn conclude(executable: &Executable, store_path: &str) -> Provided {
  let package = executable
    .links_to
    .as_deref()
    .and_then(package_of_link)
    .filter(|package| *package != store_path_name(store_path));

  package.map_or_else(
    || Provided::plain(&executable.name),
    |package| Provided::from_package(&executable.name, package),
  )
}

/// The package name a symlink target points into, when it points into
/// the store.
///
/// `/nix/store/jmxr...-ripgrep-15.1.0/bin/rg` is `ripgrep-15.1.0`. A
/// relative target, or one outside the store, names nothing: a union's
/// links are absolute store paths, and a link that is not one is a link
/// xi did not expect and will not guess about.
fn package_of_link(target: &str) -> Option<&str> {
  let inside = target.strip_prefix("/nix/store/")?;
  let entry = inside.split('/').next()?;
  let name = store_path_name(entry);
  (!name.is_empty() && name != entry).then_some(name)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_link_into_the_store_names_the_package_it_points_into() {
    assert_eq!(
      package_of_link(
        "/nix/store/jmxrpp9mj5l669s0y4f4rfdh10ln51xj-ripgrep-15.1.0/bin/rg"
      ),
      Some("ripgrep-15.1.0")
    );
  }

  #[test]
  fn a_relative_link_names_nothing() {
    assert_eq!(package_of_link("../ripgrep/bin/rg"), None);
  }

  #[test]
  fn a_link_outside_the_store_names_nothing() {
    assert_eq!(package_of_link("/usr/bin/rg"), None);
  }

  #[test]
  fn a_store_entry_with_no_hyphen_names_nothing() {
    // `store_path_name` falls back to the whole basename, which here
    // would be the hash. A hash is not a package name.
    assert_eq!(package_of_link("/nix/store/plainhash/bin/rg"), None);
  }

  #[test]
  fn a_wrapper_internal_is_recognised_by_its_dot() {
    assert!(is_wrapper_internal(".rg-wrapped"));
    assert!(is_wrapper_internal("..blueman-applet-wrapped-wrapped"));
    assert!(!is_wrapper_internal("rg"));
    assert!(!is_wrapper_internal("man-recode"));
  }

  #[test]
  fn a_link_inside_the_element_s_own_path_names_no_inner_package() {
    // What a plain `nix profile add nixpkgs#ripgrep` element looks like
    // when its `bin/rg` happens to be a link rather than a file: the
    // element IS the package, so there is nothing further to name.
    let executable = Executable::linking(
      "rg",
      "/nix/store/jmxrpp9mj5l669s0y4f4rfdh10ln51xj-ripgrep-15.1.0/bin/rg",
    );
    let concluded = conclude(
      &executable,
      "/nix/store/jmxrpp9mj5l669s0y4f4rfdh10ln51xj-ripgrep-15.1.0",
    );
    assert_eq!(concluded, Provided::plain("rg"));
  }
}
