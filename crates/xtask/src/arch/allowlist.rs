//! The committed allowlist, and the ratchet over it.
//!
//! # Why a gate that fails on the day it lands needs one
//!
//! Two of this gate's three classes are red today, and not by accident:
//! task 14.2 has stripped `yansi` from six of eight crates and not yet from
//! `xi` or `xi-repl`; task 14.6 settled `inquire` at `xi-core` rather than
//! inside the UI definition; `nu-ansi-term` was never in any banned list;
//! task 14.4's sink has absorbed most of the direct writes and not all. A
//! gate that goes red on the day it lands is a gate everyone learns to run
//! with `|| true`, and then the day a *new* violation arrives nothing
//! happens. The whole value of the rule is in that day.
//!
//! The inventory gate solved exactly this with a committed baseline plus a
//! `--bless` that refuses a rise (see
//! [`crate::inventory::baseline`]). This is the same shape, with two
//! deliberate differences, both of which make it stricter:
//!
//! * **An entry names the bead that owns it, and says why.** The baseline
//!   records numbers; this records *which piece of work removes this line*.
//!   An entry with an empty [`Entry::bead`] is itself a failure, so
//!   "allowlisted" can never decay into "forgotten" - and so is one with an
//!   empty [`Entry::why`], because a reviewer who cannot read the reason
//!   cannot judge the exception, and that field was declared required and
//!   then read by no code path for as long as it existed.
//! * **`--bless` can only ever remove.** The inventory's `--bless` records
//!   today's counts when they are at or below the ceiling. Here, a *new*
//!   violation can never be blessed at all: it has to be hand-written into the
//!   file, with its bead and its reason, which is what makes it visible in
//!   review. `--bless` prunes entries the tree no longer needs and lowers
//!   counts that fell. It is the ratchet handle and nothing else - and the
//!   gate FAILS until it has been turned, which is the next section.
//!
//! # Why an entry the tree has outgrown fails
//!
//! [`Allowlist::stale`] and [`Allowlist::lowered`] were computed, printed
//! under "ratchet down available" and left out of the verdict, and
//! `nix/checks.nix` runs the gate without `--bless`. So an allowance
//! larger than the violation it covers survived every CI run - and an
//! allowance is forward-looking. One hand-written at a real key with
//! `"count": 99` was accepted over a file holding a single violation, the
//! file was then grown to twenty-one, and the gate stayed green: the entry
//! had pre-authorised ninety-eight violations that did not exist when it
//! was reviewed. Both now fail. The cost is a `--bless` on the day a
//! violation shrinks; what it buys is a ceiling that can never be higher
//! than what somebody actually looked at.
//!
//! # The four states of a finding
//!
//! | live | allowlisted | verdict |
//! | ---- | ----------- | ------- |
//! | yes  | no          | **FAIL** - a new violation |
//! | yes  | over the entry's count | **FAIL** - a rise |
//! | yes  | at the entry's count | pass, disclosed with its bead |
//! | yes  | under it | **FAIL** - too generous, `--bless` lowers it |
//! | no   | yes         | **FAIL** - stale, `--bless` removes it |

use std::{
  fs,
  path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::Finding;

/// Where the allowlist lives, relative to the workspace root.
pub const RELATIVE_PATH: &str = "crates/xtask/arch-allowlist.json";

/// Absolute path of the allowlist for a workspace at `root`.
#[must_use]
pub fn path(root: &Path) -> PathBuf {
  root.join(RELATIVE_PATH)
}

/// One known violation, and the work that removes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
  /// Class key: which rule this is an exception to.
  pub class: String,
  /// The finding key this covers. See each class module for its shape.
  pub key:   String,
  /// How many occurrences are allowed at this key. One, except for the
  /// stream class, where a key is a file and this is its write count.
  pub count: usize,
  /// The bead that owns removing it. Required: an entry without one is a
  /// violation of this gate in its own right.
  pub bead:  String,
  /// Why it is still here, in one sentence, for a reader of the diff.
  /// Required, like [`Self::bead`]: see [`Allowlist::unexplained`].
  pub why:   String,
}

/// The committed exceptions.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Allowlist {
  /// Human-readable preamble, carried in the file so a reader who opens it
  /// without this module to hand still knows what the entries mean.
  pub note:    Vec<String>,
  /// The exceptions, in `(class, key)` order.
  pub entries: Vec<Entry>,
}

/// One finding the allowlist does not cover, or does not cover enough of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rise {
  /// Class key.
  pub class:    String,
  /// Finding key.
  pub key:      String,
  /// What the tree has today.
  pub live:     usize,
  /// What the allowlist permits; zero when there is no entry at all.
  pub allowed:  usize,
  /// Where to look.
  pub origin:   String,
  /// Is there an entry for this key at all?
  pub is_entry: bool,
}

impl Allowlist {
  /// An allowlist with no entries, and the preamble a fresh file carries.
  #[must_use]
  pub fn empty() -> Self {
    Self {
      note:    NOTE.iter().map(|line| (*line).to_owned()).collect(),
      entries: Vec::new(),
    }
  }

  /// Read the allowlist at `path`, or an empty one when there is no file.
  ///
  /// A missing file is **not** an error, which is the opposite of the
  /// inventory gate's missing baseline. The asymmetry is deliberate: an
  /// empty baseline would set every ceiling to zero and fail everything,
  /// so the inventory has to insist on one. An empty allowlist can only
  /// make this gate *stricter*, so a missing file can never be the reason
  /// something passed.
  ///
  /// # Errors
  ///
  /// Fails if the file exists but cannot be read or is not valid JSON.
  pub fn read(path: &Path) -> Result<Self, String> {
    if !path.is_file() {
      return Ok(Self::empty());
    }
    let text = fs::read_to_string(path)
      .map_err(|e| format!("read {}: {e}", path.display()))?;
    serde_json::from_str(&text)
      .map_err(|e| format!("parse {}: {e}", path.display()))
  }

  /// Write the allowlist to `path`, with a trailing newline.
  ///
  /// # Errors
  ///
  /// Fails if the file cannot be written.
  pub fn write(&self, path: &Path) -> Result<(), String> {
    let mut text = serde_json::to_string_pretty(self)
      .map_err(|e| format!("render allowlist: {e}"))?;
    text.push('\n');
    fs::write(path, text).map_err(|e| format!("write {}: {e}", path.display()))
  }

  /// The entry covering `(class, key)`, when there is one.
  #[must_use]
  pub fn entry(&self, class: &str, key: &str) -> Option<&Entry> {
    self
      .entries
      .iter()
      .find(|entry| entry.class == class && entry.key == key)
  }

  /// Entries that name no bead. Each is a failure in its own right.
  #[must_use]
  pub fn beadless(&self) -> Vec<&Entry> {
    self
      .entries
      .iter()
      .filter(|entry| entry.bead.trim().is_empty())
      .collect()
  }

  /// Entries that give no reason. Each is a failure in its own right.
  ///
  /// Separate from [`Self::beadless`] rather than folded into it, because
  /// the two are different kinds of nobody: a missing bead is work nobody
  /// owns, a missing reason is a judgement nobody can review.
  #[must_use]
  pub fn unexplained(&self) -> Vec<&Entry> {
    self
      .entries
      .iter()
      .filter(|entry| entry.why.trim().is_empty())
      .collect()
  }

  /// Findings the allowlist does not cover, or covers too little of.
  ///
  /// These are the ones that fail the build.
  #[must_use]
  pub fn rises(&self, findings: &[Finding]) -> Vec<Rise> {
    findings
      .iter()
      .filter_map(|found| {
        let entry = self.entry(found.class, &found.key);
        let allowed = entry.map_or(0, |entry| entry.count);
        (found.count > allowed).then(|| {
          Rise {
            class: found.class.to_owned(),
            key: found.key.clone(),
            live: found.count,
            allowed,
            origin: found.origin.clone(),
            is_entry: entry.is_some(),
          }
        })
      })
      .collect()
  }

  /// Entries the tree no longer needs, in file order. Each fails the gate
  /// until `--bless` drops it.
  #[must_use]
  pub fn stale(&self, findings: &[Finding]) -> Vec<&Entry> {
    self
      .entries
      .iter()
      .filter(|entry| {
        !findings
          .iter()
          .any(|found| found.class == entry.class && found.key == entry.key)
      })
      .collect()
  }

  /// Entries whose count the tree has fallen below, as `(entry, live)`.
  /// Each fails the gate until `--bless` lowers it: a ceiling above the
  /// measured value allows violations nobody has reviewed.
  #[must_use]
  pub fn lowered(&self, findings: &[Finding]) -> Vec<(&Entry, usize)> {
    self
      .entries
      .iter()
      .filter_map(|entry| {
        findings
          .iter()
          .find(|found| found.class == entry.class && found.key == entry.key)
          .filter(|found| found.count < entry.count)
          .map(|found| (entry, found.count))
      })
      .collect()
  }

  /// The allowlist this tree would carry after a `--bless`: stale entries
  /// dropped, fallen counts lowered, every `bead` and `why` preserved.
  ///
  /// Nothing is ever *added* here. A finding with no entry is a rise, and
  /// [`Self::rises`] has already refused the bless by the time this runs.
  #[must_use]
  pub fn pruned(&self, findings: &[Finding]) -> Self {
    let entries = self
      .entries
      .iter()
      .filter_map(|entry| {
        let live = findings
          .iter()
          .find(|found| found.class == entry.class && found.key == entry.key)?;
        Some(Entry {
          count: live.count.min(entry.count),
          ..entry.clone()
        })
      })
      .collect();
    Self {
      // Regenerated rather than carried over. The note is the gate's own
      // explanation of its file and belongs to this module; the entries,
      // with their beads and their reasons, are the hand-written part. A
      // note that could be hand-edited would drift away from the code that
      // decides what the entries mean.
      note: NOTE.iter().map(|line| (*line).to_owned()).collect(),
      entries,
    }
  }
}

/// The preamble a fresh allowlist carries.
const NOTE: &[&str] = &[
  "Known violations of `xtask arch`, the architecture gate of \
   openspec/changes/xi-output-design-system task 15.5.",
  "Every entry is a violation that EXISTS TODAY and that some bead is going \
   to remove. It is not a permanent exception and it is not an exemption: an \
   exemption is a statement that a rule does not apply, and those live in the \
   source, named, in each class module.",
  "A finding with no entry here fails the build. So does a finding whose \
   count exceeds its entry's. There is no command that adds an entry: a new \
   one is a hand edit, with its bead and its reason, which is exactly what \
   makes it visible in review.",
  "`cargo run -p xtask -- arch --bless` only ever REMOVES. It drops entries \
   the tree no longer needs and lowers counts that fell, and it refuses \
   outright while any finding is unallowed.",
  "AN ENTRY THE TREE HAS OUTGROWN FAILS, so the ratchet is not advisory. A \
   stale entry, or one whose count is above what the tree holds, fails this \
   gate until somebody runs --bless. It did not, and nix/checks.nix runs the \
   gate without --bless, so a count of 99 at a real key was accepted and the \
   file then grown from one violation to twenty-one with exit 0. A ceiling \
   above the measured value pre-authorises violations nobody reviewed.",
  "`why` is required too, and for the same reason as `bead`: no code path \
   read it for as long as it existed, so an entry with an empty one passed \
   silently, and a reviewer who cannot read the reason cannot judge the \
   exception.",
  "`bead` is required. An entry without one is a failure in its own right, so \
   an allowlisted violation can never decay into a forgotten one.",
  "IT IS NOT CHECKED THAT THE BEAD EXISTS OR IS OPEN. Nothing in \
   crates/xtask consults bd, so a typo, \"TODO\" and a closed id all pass. \
   Six of these entries named a CLOSED bead while their violations were \
   live, and the report printed them under \"each owned by a bead\" \
   (bd:xi-f1rn); they were re-pointed by hand at bd:xi-21dt, bd:xi-4tkn and \
   bd:xi-um7w. Automating it where this gate RUNS is not available: \
   nix/checks.nix builds xi-arch in a sandbox over the git-tracked source, \
   .beads/ is gitignored and bd is in no closure, so a bead-status check \
   would have to be a separate unsandboxed job rather than a line in this \
   file.",
  "What each class checks, by what method, and what it cannot see: \
   crates/xtask/src/arch/{edges,presentation,facts,streams,layers,formatting,\
   submission}.rs. This line named three of them while five were running, \
   which is the drift that teaches a reader to stop opening the modules at \
   all.",
  "THE THIRTEEN `nix-command-outside-facts` ENTRIES ARE NOT THIRTEEN PIECES \
   OF PORTING WORK. That class landed with every current declaration written \
   down (bead xi-watm.4.2), and each entry's reason opens with ASK, ACT or \
   MIXED because the two are removed by different things. An ASK is a port: \
   crates/xi-search names the runner at one site, src/render/common.rs:131, \
   and porting it deletes the dependency. An ACT is a ruling: \
   crates/xi-repl's only use is an interactive `nix repl` session, and no \
   port can remove that, so its entry stands until somebody decides whether \
   an act site belongs in FACT_HOMES. Ten of the thirteen are MIXED, which is \
   why the class has one home and not the four design.md section 5 asks for - \
   a home is per-crate and the distinction is per-call-site. \
   crates/xtask/src/arch/facts.rs carries the measurement, including the two \
   sites in crates/xi-nixos that make a crate the design calls an act site \
   ask a question.",
  "Two classes landed in task 2.1 and 2.2. `layer-reexport-leak` found \
   NOTHING at first, which was a real result and not a broken scan: section 1 \
   built the tier boundary correctly. It has one live finding now, the \
   transitional re-export in crates/xi-core/src/glyph.rs, and the unit tests \
   in `arch/layers.rs` still carry the proof for the shapes this tree does \
   not contain. `formatting-outside-layers` found 382 bytes in 54 files and \
   now finds 12 in 5, narrowed by FOUR measured refinements: only a literal \
   that IS a bracketed token counts; `#[cfg(test)]` fixtures are skipped; an \
   ESC counts only before the CSI introducer, in either of its two spellings; \
   and a bracket pair that is empty after trimming is not a label. A gate \
   that lands red with mostly false positives is the gate that gets ignored.",
  "A KEY IS NEVER A LINE NUMBER. `layer-reexport-leak` keyed by `path:line` \
   until an entry had to be re-pinned by hand for a violation that had not \
   moved - a module doc grew and pushed the unchanged `pub use` thirty-three \
   lines down the file. It keys by path now and carries the lines in its \
   detail, like the other two source-scan classes. The cost is that two leaks \
   in one file are one entry with a count of two, so an entry can no longer \
   allow one line and refuse its neighbour; the ratchet on the count is what \
   still catches the third. An entry that needs re-pinning whenever the prose \
   above it is edited trains a reader to edit this file without re-reading \
   the violation, which is the one habit a ratchet cannot survive.",
  "Every class now reports the LINE it counted, in the finding's detail. It \
   did not, and the cost was measured: a brief handing \
   crates/xi-nixlog/src/ansi.rs to somebody quoted line 12, a doc comment, \
   while the byte the gate counted was the `const ESC` at line 88. A grep \
   reads raw bytes and these classes read the lexer's code and literal views, \
   so the two can disagree about which lines they are discussing and neither \
   can tell.",
  "THE EIGHT `build-submission-without-monitor` ENTRIES ARE EIGHT FILES, NOT \
   EIGHT VERBS. Bead xi-amyk landed that class with every mute build site \
   written down, and five of the eight belong to one bead (xi-n8ci: xi vm, xi \
   run, and xi-deploy's own three submissions), two to xi-pnjf (xi ci and xi \
   test, whose builds are leaves of a step tree somebody has to design a \
   region for) and one to xi-yghl, which that class's measurement is what \
   found: crates/xi-remote/src/remote.rs submits a remote build whose log is \
   drained off-thread, and no bead had ever scoped it. The class is keyed on \
   the FILE because binding a monitor argument to its call needs a parser; \
   crates/xtask/src/arch/submission.rs carries that measurement and names the \
   three live mute sites the file key cannot see.",
  "This array is REGENERATED on every `--bless`, so it is the one part of \
   this file a hand edit does not survive. It was one: the sentence above \
   lived only in the JSON for a while, and the first bless after that \
   silently deleted it. Anything worth keeping goes in `NOTE` in \
   crates/xtask/src/arch/allowlist.rs.",
];
