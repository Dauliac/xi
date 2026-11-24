//! What xi reads out of `nix --version`, pinned before it is moved.
//!
//! Bead `xi-watm.2.6` set out to migrate the three `OnceLock`s in
//! `crates/xi-core/src/util.rs` onto `nix_facts::Facts::get`. It could
//! not, and this paragraph recorded why in the present tense: "
//! `crates/xi-fact-store/src/facts.rs` returns
//! `Error::NoAnswerObtained` unconditionally and `nix_facts::Question`
//! has no method that could produce an answer, so an accessor routed
//! through that door would fail for every xi command." The findings are
//! on the bead.
//!
//! HALF OF THAT IS NO LONGER TRUE, and the half that remains is the half
//! that matters here. Bead `xi-lyxl` gave `Question` an `ask` and a
//! `decode`, made `xi_fact_store::Facts::get` obtain, and deleted
//! `Error::NoAnswerObtained`. What has NOT changed is the deeper finding
//! on bead `xi-watm.2.6`: the `Installation` family's key contains its
//! own answer, so the version, the variant and the feature set are key
//! MATERIAL rather than facts to serve through `get`. This file's subject
//! is therefore still exactly where it was.
//!
//! What WAS missing and is in reach is this file. Nothing asserted the
//! value of [`NixVariant`] before it: the two proptests in
//! `crates/xi-core/src/checks.rs` that reach the decode
//! (`test_flake_features_always_returns_consistent_results` and
//! `test_repl_features_consistency_with_flake_flag`) call
//! `required_features()` twice and assert the two agree, which passes
//! for a decode hard-coded to any single variant. So the variant xi
//! acts on was unasserted while SIX branch points act on it:
//! `checks.rs:56`, `checks.rs:76-78`, `checks.rs:199`,
//! `checks.rs:244`, `checks.rs:252` and
//! `crates/xi-remote/src/remote.rs:875`. An earlier revision of this
//! file said four, which is the number of CALL sites
//! (`checks.rs:33`, `checks.rs:198`, `checks.rs:243`,
//! `remote.rs:873`) - two of them feed two branches each. Every line
//! cited in this file names the BRANCH and not the call that feeds it.
//!
//! That is why the decode is a named function now rather than a closure
//! inside `OnceLock::get_or_init`. The extraction changed no behaviour
//! and bought exactly one thing: the migration, when it is unblocked,
//! replaces ONE call and this file says what it may not change.
//!
//! # This round found a bug, so this file no longer only characterises
//!
//! Every earlier revision of this file pinned the decode as it stood,
//! and one of those pinned assertions was WRONG. Finding it took
//! measuring the one input nobody had: Lix 2.95.2 prints NINE lines,
//! five of them paths, and the decode searched the whole block. Line 9
//! of the capture in [`LIX_2_95_2`] carries `lix` inside a store path
//! and line 6 carries `$HOME`, so the answer could be decided by a
//! directory name - and on a Lix host whose home contains `determinate`
//! it was. The `..._does_not_make_...` scenarios are what the fix is
//! held to, and `a_path_in_the_output_outvotes_the_vendor_that_printed_it`,
//! which pinned that misreading as correct, is gone.

#![allow(clippy::expect_used)]

use xi_core::util::{NixVariant, nix_version_of, normalize_version_string};

/// The two `CppNix` releases reachable from this devshell.
///
/// Both VERBATIM and COMPLETE. `measurement-invalidation-key.md` lines
/// 51-52 recorded them through `head -1`, so an earlier revision of
/// this file could only call the first of them whole. Both have now
/// been re-measured by running each store path directly rather than
/// through xi's shim, piped through `cat -A` and counted with `wc -l`:
/// each prints exactly ONE line, with one trailing newline and no path
/// anywhere in it. `nix --version` in this devshell answers the first
/// of the two, because `XI_NIX_BIN` beats `PATH`
/// (`nix-command/src/lib.rs:306-313`).
///
/// That one-line shape is a measurement this file leans on twice: it is
/// why no `CppNix` scenario below is built from a capture, and it is
/// why the misclassification this round fixed could only bite the LIX
/// side on a real host.
const CPPNIX_2_34_7: &str = "nix (Nix) 2.34.7\n";
const CPPNIX_2_34_8: &str = "nix (Nix) 2.34.8\n";

/// Lix 2.95.2's `nix --version`, all NINE lines, verbatim.
///
/// Its vendor CONTAINS `Nix`, which is why this file exists. Line 9
/// contains `lix` in a STORE PATH rather than in a vendor, which is why
/// the `..._does_not_make_...` scenarios exist: Nix's base32 alphabet
/// includes l, i and x, so a path that reads like a vendor is ordinary
/// input rather than freak input, and Lix's own data directory is one.
///
/// # How this was obtained
///
/// MEASURED on this machine, because no artifact in this repo held it.
/// `scripts/measure-flake-identity.sh` pipes every probe through
/// `head -1` (`:283`, `:294`, `:301`, `:311`), so
/// `measurement-invalidation-key.md:53` holds line 1 and nothing else,
/// and the previous revision of this const was that single line with
/// the other eight named as input it could not represent.
///
/// `XI_NIX_BIN` beats `PATH` and the `nix` on `PATH` is xi's own shim,
/// so neither of those answers for Lix. The Lix install is the default
/// profile, located with `command -v nix-build`; prepending its `bin`
/// to `PATH` makes `nix --version` resolve to that install's own `nix`,
/// whose store path is the `lix-2.95.2` one line 9 names. Read through
/// `cat -A`: nine lines, every one ending `$`, no carriage return, no
/// trailing blank line, a single final newline, re-confirmed with
/// `od -c` and `wc -l`. `nix-build`, `nix-instantiate`, `nix-store` and
/// `nix-env` from the same install print these same eight trailing
/// lines and differ only in the program name on line 1.
///
/// Line 6 carries the measuring operator's home, kept verbatim because
/// a capture that has been tidied is not a capture. The repo already
/// holds that path in `design-system/component/tests/corpus`.
///
/// # Why it is one literal per line
///
/// `.rustfmt.toml` sets `format_strings = true`, and rustfmt does not
/// treat an escape sequence as atomic when it wraps a long literal, so
/// a long line ending in a newline escape can be split through that
/// escape. Every literal here is short enough that rustfmt has nothing
/// to wrap, and the two long lines are split by hand - at a space and
/// at a path separator - well away from any escape.
const LIX_2_95_2: &str = concat!(
  "nix (Lix, like Nix) 2.95.2\n",
  "System type: x86_64-linux\n",
  "Additional system types: i686-linux, x86_64-v1-linux, ",
  "x86_64-v2-linux, x86_64-v3-linux, x86_64-v4-linux\n",
  "Features: gc, signed-caches\n",
  "System configuration file: /etc/nix/nix.conf\n",
  "User configuration files: /home/juliendauliac/.config/nix/nix.conf",
  ":/etc/xdg/nix/nix.conf\n",
  "Store directory: /nix/store\n",
  "State directory: /nix/var/nix\n",
  "Data directory: /nix/store/",
  "wlpcwrjl0nk9c648fw267bafiwh9sllq-lix-2.95.2/share\n",
);

/// Line 1 of [`LIX_2_95_2`], which is all the repo's own measurement
/// ever recorded.
///
/// Kept so the scenarios below can run the vendor line ALONE as a
/// control against the whole block.
/// `the_capture_begins_with_the_vendor_line` checks that it still is
/// the capture's first line rather than leaving that to the eye.
const LIX_2_95_2_VENDOR_LINE: &str = "nix (Lix, like Nix) 2.95.2\n";

/// A Determinate `--version` line, carrying TWO version numbers.
///
/// SYNTHETIC, and the only vendor line in this file that is. No
/// Determinate runtime is reachable from this machine and nothing in
/// this repo captures one. What makes it worth building scenarios on is
/// that the SHAPE is pinned in two other places written independently
/// of this file - `crates/xi-core/src/util.rs`' own doc for
/// [`NixVariant::of`], and
/// `an_unmeasured_runtime_reads_as_unknown_rather_than_as_a_guess` in
/// `crates/nix-facts/tests/bdd_installation.rs`, which feeds the same
/// line with a different trailing version - so it is the repo's agreed
/// shape rather than this file's invention. Replace it with a capture
/// if a Determinate host ever runs these tests.
///
/// Those are named by SYMBOL and not by line, which bead `xi-vuk9`
/// asked for: a sibling moved `Variant::of` by two hundred lines in
/// that same crate while this scenario was being written.
///
/// The two numbers are the whole point, and they are read off the line
/// by eye rather than computed: `3.11.2` is the PRODUCT version, inside
/// the parentheses, and `2.31.2` is the Nix the product ships, after
/// them. Every other vendor here prints ONE number, which is why bead
/// `xi-i9g0` could sit unseen behind `CppNix` and Lix scenarios.
const DETERMINATE_3_11_2: &str = "nix (Determinate Nix 3.11.2) 2.31.2\n";

/// The Nix version [`DETERMINATE_3_11_2`] reports, after the vendor.
const DETERMINATE_NIX_VERSION: &str = "2.31.2";

/// The PRODUCT version [`DETERMINATE_3_11_2`] reports, inside the
/// vendor, and the answer the version read used to give.
const DETERMINATE_PRODUCT_VERSION: &str = "3.11.2";

/// The home [`LIX_2_95_2`] was measured under.
const MEASURED_HOME: &str = "/home/juliendauliac";

/// A home that reads like a vendor.
///
/// Not exotic: it is what a host gets by naming a user, a container, a
/// CI runner or a build agent `determinate`.
const DETERMINATE_HOME: &str = "/home/determinate";

/// The word `NixVariant::of`'s `Determinate` arm matches, in the case
/// the decode compares in.
///
/// A const rather than an inline literal at each `contains` call
/// below, and that is not style. The doc of
/// `the_decode_exists_once_and_production_reads_it` records an `rg`
/// over every `.rs` file in the workspace, reporting that the two
/// arms' `contains` calls, spelled out, appear only inside
/// `NixVariant::of`. Spelling one out here would have landed in that
/// search as a third hit and made the sentence false while leaving it
/// in the file, which is the drift this file keeps correcting. Through
/// a const, these assertions ask the same question without answering
/// that one.
const DETERMINATE_VENDOR_WORD: &str = "determinate";

/// The word `NixVariant::of`'s `Lix` arm matches, a const for the
/// reason [`DETERMINATE_VENDOR_WORD`] gives.
const LIX_VENDOR_WORD: &str = "lix";

/// The capture with its home swapped, and nothing else touched.
fn lix_block_under_home(home: &str) -> String {
  LIX_2_95_2.replace(MEASURED_HOME, home)
}

/// The capture with LINE 1 swapped for another vendor's line.
///
/// A SHAPE and not a capture, and the doc of each scenario that uses it
/// says so. Derived from the capture rather than typed fresh so that
/// exactly one thing differs from measured bytes - the vendor - and the
/// eight path lines under it are the ones a real runtime printed.
fn block_with_vendor(vendor_line: &str) -> String {
  LIX_2_95_2.replacen(LIX_2_95_2_VENDOR_LINE, vendor_line, 1)
}

/// Scenario: the vendor-line const really is the capture's first line.
///
/// Not decode behaviour. It is here because two scenarios use the short
/// const as the CONTROL for the long one, and a control that has
/// drifted from the thing it controls for is worse than no control at
/// all. It also goes red if someone re-measures [`LIX_2_95_2`] on
/// another host and leaves this const behind.
#[test]
fn the_capture_begins_with_the_vendor_line() {
  assert!(LIX_2_95_2.starts_with(LIX_2_95_2_VENDOR_LINE));
  assert_eq!(LIX_2_95_2.lines().count(), 9);
}

/// Scenario: the decoy inputs still carry the word the decode must not
/// read them by.
///
/// Not decode behaviour either, and here for its sibling's reason one
/// step further out. Every `..._does_not_make_...` scenario below
/// works by smuggling a vendor word into a place the decode must
/// ignore, and a decoy that has lost that word is worse than no decoy:
/// the scenario reading it stays green, and still reads like a guard.
///
/// MEASURED under bead `xi-3also`, which swept this file and `util.rs`
/// with a no-op control and four false-positive decoys - a trailing
/// comment in either file, a renamed local, and doc prose naming this
/// very fix - all five GREEN, so a no-op could not score as a kill.
/// Every mutant that survived was an input whose distinguishing word
/// or number nothing read. The counts below are over the EIGHTEEN
/// scenarios this file held before this one became the nineteenth. The
/// three it closes are the shared consts, each RED here now:
///
/// - `DETERMINATE_HOME` as `/home/plainuser` left two scenarios asserting that
///   a home naming no vendor does not name one;
/// - `MEASURED_HOME` as text the capture does not hold made
///   [`lix_block_under_home`] a no-op, so both its callers ran the capture
///   itself and the swap they are named for never happened;
/// - the `lix` in the capture's own store path, renamed `plainnix`, left
///   `a_lix_in_a_store_path_does_not_make_mainline_nix_lix` fed a block with no
///   vendor word below line 1.
///
/// WHAT THAT COSTS, measured by composing the defanged inputs with the
/// production mutants the decoys exist to catch. Defang those three
/// plus the `lix` suffix in
/// `a_vendor_name_outside_the_parentheses_does_not_decide` and the
/// PRE-FIX decode passed every one of those eighteen: searching the
/// whole output for a vendor again, and dropping the narrowing to the
/// parenthesised part, were both GREEN with no assertion edited. That
/// is the bug this file was written for, made invisible by four words.
///
/// THE WORD CONSTS ARE CHECKED FIRST, and against the DECODE rather
/// than against `util.rs`' source text, because they are the premise
/// the rest of this scenario rests on: weaken one and every decoy in
/// this file smuggles nothing while this scenario stays green, which
/// is the shape it was written to stop. Those two probes carry no
/// trailing newline - the decode reads line 1 either way, and a
/// literal with no escape in it cannot be split by a reformat, which
/// [`LIX_2_95_2`]'s own doc explains at more length.
#[test]
fn the_decoy_inputs_still_carry_the_word_they_smuggle() {
  assert_eq!(
    NixVariant::of(&format!("nix ({DETERMINATE_VENDOR_WORD})")),
    NixVariant::Determinate,
    "DETERMINATE_VENDOR_WORD is not the word the Determinate arm reads, so \
     the decoys built from it smuggle nothing"
  );
  assert_eq!(
    NixVariant::of(&format!("nix ({LIX_VENDOR_WORD})")),
    NixVariant::Lix,
    "LIX_VENDOR_WORD is not the word the Lix arm reads, so the decoys built \
     from it smuggle nothing"
  );

  assert!(
    LIX_2_95_2.contains(MEASURED_HOME),
    "the capture does not hold the home it was measured under, so \
     lix_block_under_home swaps nothing and its callers run the capture"
  );
  assert!(
    lix_block_under_home(DETERMINATE_HOME)
      .to_lowercase()
      .contains(DETERMINATE_VENDOR_WORD),
    "the swapped block names no vendor in its paths, so the scenario reading \
     it cannot tell a decode that ignores path lines from one that has \
     stopped reading anything"
  );

  assert!(
    LIX_2_95_2
      .lines()
      .skip(1)
      .any(|line| line.contains(LIX_VENDOR_WORD)),
    "no line below the capture's vendor reads like a vendor, so the \
     store-path scenarios feed a block with no decoy in it"
  );
}

/// Scenario: the runtime this devshell actually invokes is read as
/// mainline Nix.
///
/// Both measured `CppNix` releases, because a decode that keyed off the
/// patch number would pass with one and not the other.
#[test]
fn cppnix_is_read_as_mainline_nix() {
  assert_eq!(NixVariant::of(CPPNIX_2_34_7), NixVariant::Nix);
  assert_eq!(NixVariant::of(CPPNIX_2_34_8), NixVariant::Nix);
}

/// Scenario: Lix is not read as Nix, even though it says `Nix`.
///
/// The load-bearing one. `nix (Lix, like Nix) 2.95.2` contains the
/// substring `Nix`, so any decode that looks for `nix` before `lix`
/// calls Lix mainline - and Lix is the runtime `checks.rs:56` holds to a
/// different minimum version and `checks.rs:252` gives `repl-flake` to.
/// Two rounds of this effort were wrong about which runtime answers
/// here, so the mistake is not hypothetical.
///
/// Asserted on the vendor line alone AND on the whole nine-line
/// capture, because those are two different claims: the first says the
/// vendor is read, the second says the eight lines under it do not get
/// in the way. Until the capture existed only the first was ever run.
#[test]
fn lix_is_not_read_as_nix_even_though_its_vendor_says_nix() {
  assert_eq!(NixVariant::of(LIX_2_95_2_VENDOR_LINE), NixVariant::Lix);
  assert_eq!(NixVariant::of(LIX_2_95_2), NixVariant::Lix);
}

/// Scenario: a home that reads like a vendor does not change which Nix
/// is installed.
///
/// THE REACHABLE BUG, and the only scenario here whose input is a real
/// runtime's output with one real-world substitution. Lix prints
/// `User configuration files: $HOME/.config/nix/nix.conf` as line 6 of
/// [`LIX_2_95_2`], and the decode used to search the WHOLE block with
/// `determinate` tested before `lix`. So on any Lix host whose home,
/// user, container or CI runner is named `determinate`, the answer was
/// `Determinate`: a directory name outvoted the vendor that printed it.
///
/// What that costs an operator it reaches: `checks.rs:56` holds them to
/// `MIN_NIX_VERSION` instead of `MIN_LIX_VERSION`, `checks.rs:252`
/// withholds `repl-flake`, `checks.rs:76-78` picks the wrong binary
/// name, and `remote.rs:875` stops sending
/// `--extra-experimental-features` to a runtime that still wants them.
/// Four wrong answers out of one path component.
///
/// The CONTROL is the first assertion: the same capture under the home
/// it was measured under. Control green plus variant green is the
/// result; the variant alone could not say whether the decode had
/// stopped reading path lines or stopped reading anything.
#[test]
fn a_home_that_says_determinate_does_not_make_lix_determinate() {
  assert_eq!(
    NixVariant::of(&lix_block_under_home(MEASURED_HOME)),
    NixVariant::Lix,
    "the capture under its own home stopped decoding to Lix, so this \
     scenario's control is broken and its variant proves nothing"
  );

  assert_eq!(
    NixVariant::of(&lix_block_under_home(DETERMINATE_HOME)),
    NixVariant::Lix,
    "a path component outvoted the vendor: Lix printed this block and the \
     decode answered Determinate because the home said so"
  );
}

/// Scenario: `lix` inside a store path does not make mainline Nix Lix.
///
/// A SHAPE, said plainly. Both reachable `CppNix` releases print exactly
/// ONE line and no path at all - measured through `cat -A` and `wc -l`,
/// not through `head -1` - so this is not output `CppNix` emits today,
/// and the bead that asked for this scenario was written before that
/// was known. It is pinned anyway, for two reasons.
///
/// First, the rule the fix states is that only the VENDOR decides, and
/// a rule asserted in one direction only is half asserted: without
/// this, a decode that went back to reading the whole block and merely
/// tested `nix` before `lix` would pass every other scenario here.
///
/// Second, the input is one substitution away from measured reality.
/// The eight lines under the swapped vendor are Lix's own, and line 9
/// of [`LIX_2_95_2`] carries `lix` in a `/nix/store` path. Nix's base32
/// alphabet includes l, i and x, so any runtime that prints a store
/// path can print one that reads like a vendor - and the one runtime
/// here that prints paths does.
#[test]
fn a_lix_in_a_store_path_does_not_make_mainline_nix_lix() {
  assert_eq!(NixVariant::of(CPPNIX_2_34_7), NixVariant::Nix);

  assert_eq!(
    NixVariant::of(&block_with_vendor(CPPNIX_2_34_7)),
    NixVariant::Nix,
    "a store path containing lix outvoted a vendor that says Nix"
  );
}

/// Scenario: `determinate` inside a config path does not make mainline
/// Nix Determinate.
///
/// The same SHAPE in the other arm: a mainline vendor, Lix's path lines
/// under it, and the home swapped for one that reads like a vendor. A
/// separate scenario rather than a third assertion above, because the
/// two arms are tried in order and a swap of that order must not be
/// able to hide behind a shared scenario.
///
/// Same caveat as its sibling, repeated rather than cross-referenced
/// because a reader who lands here should not have to go looking: no
/// `CppNix` release reachable from this machine prints any path in
/// `--version`, so this exact block is not a capture. What is pinned is
/// the rule, and the rule is what the next vendor inherits.
#[test]
fn a_determinate_in_a_config_path_does_not_make_nix_determinate() {
  assert_eq!(NixVariant::of(CPPNIX_2_34_8), NixVariant::Nix);

  let block =
    block_with_vendor(CPPNIX_2_34_8).replace(MEASURED_HOME, DETERMINATE_HOME);
  assert_eq!(
    NixVariant::of(&block),
    NixVariant::Nix,
    "a config path containing determinate outvoted a vendor that says Nix"
  );
}

/// Scenario: a vendor name OUTSIDE the parentheses does not decide.
///
/// SYNTHETIC, and here because it is the only input shape that can tell
/// the two halves of the fix apart. The decode narrowed twice at once:
/// from the whole output to the first line, and from the first line to
/// what that line put between parentheses. Every other scenario in this
/// file is satisfied by the first narrowing alone - no measured runtime
/// prints a vendor-looking word anywhere on line 1 except inside the
/// parentheses - so without this the second narrowing would be code
/// that no test can see.
///
/// A patched build advertising itself in the version suffix is the
/// cheapest shape that reaches it. No runtime here prints that, and it
/// is not called a capture; what is pinned is that the parentheses are
/// where the vendor is read from, which is also where
/// `nix_facts::Variant::of` reads it.
///
/// It would have been RED before the fix too, on the whole-output read:
/// the suffix carries `lix`.
///
/// That suffix is now asserted rather than assumed. Bead `xi-3also`
/// measured the alternative: with the `lix` dropped from it, this
/// scenario is green against a `vendor_of` that stops narrowing to the
/// parenthesised part at all, and so is every other scenario in this
/// file. The word in the suffix is the whole of what this scenario
/// tests, which is reason enough for it to be checked and not left to
/// the eye.
#[test]
fn a_vendor_name_outside_the_parentheses_does_not_decide() {
  assert_eq!(NixVariant::of(CPPNIX_2_34_7), NixVariant::Nix);

  let patched = "nix (Nix) 2.34.7-lix-patched\n";
  assert!(
    patched
      .rsplit_once(')')
      .is_some_and(|(_, suffix)| suffix.contains(LIX_VENDOR_WORD)),
    "nothing after the closing parenthesis names a vendor, so the assertion \
     below cannot see which side of it was read"
  );
  assert_eq!(
    NixVariant::of(patched),
    NixVariant::Nix,
    "a word after the closing parenthesis outvoted the vendor inside it"
  );
}

/// Scenario: when the VENDOR names both, `determinate` wins.
///
/// SYNTHETIC, and a characterisation of an arbitrary choice rather than
/// of anything measured: the arms are tried in source order with
/// `determinate` first, so a vendor naming both lands on it. No runtime
/// prints such a vendor.
///
/// It is here because the fix narrowed what the decode reads, and that
/// narrowing REMOVED the only input in this file that could see the
/// order at all. Before the fix, a `determinate` on a path line raced a
/// `lix` in the vendor and swapping the two arms went red; afterwards
/// nothing but a vendor can reach either arm, so without this scenario
/// the order would be unpinned again. Pinning the blind spot a
/// tightening creates is the point.
///
/// WHICH MAKES THE INPUT THE WHOLE SCENARIO, so bead `xi-3also`
/// asserted it: a vendor naming only `Determinate` stays green here
/// AND left a swap of the two arms green across every scenario this
/// file then held, because nothing else here feeds a vendor both arms
/// match.
/// The first assertion is what keeps the second from pinning an order
/// its input cannot reach.
#[test]
fn determinate_wins_when_the_vendor_names_both() {
  let both = "nix (Determinate Lix) 1.0.0\n";
  let named = both.to_lowercase();
  assert!(
    named.contains(DETERMINATE_VENDOR_WORD) && named.contains(LIX_VENDOR_WORD),
    "the input names one vendor rather than both, so the arm order this \
     scenario exists to pin is not reachable from it"
  );

  assert_eq!(NixVariant::of(both), NixVariant::Determinate);
}

/// Scenario: the vendor is matched without regard to case.
///
/// The decode lowercases the vendor before it compares, so this holds
/// by that construction rather than by a second rule. It is asserted
/// because the obvious next tidy - comparing the vendor EXACTLY, which
/// is what `nix_facts::Variant::of` does with `starts_with("Lix")` and
/// `== "Nix"` - would drop it, and this file is what that tidy has to
/// argue with.
///
/// THE SHOUTED VENDOR IS NOT ASSERTED, deliberately, and bead
/// `xi-3also` says why rather than leaving it as the one unexamined
/// input here. Replacing `LIX` with the real `nix (Lix, like Nix)`
/// line stays green, which looks like the defanged-decoy shape the
/// scenarios above now guard against - but composed with the
/// production mutant that drops the lowercasing it is still RED, from
/// inside this very scenario, because `Lix` does not match `lix`
/// either. So the mutant is equivalent and not a coverage gap: this
/// input is one substitution from a vendor that shouts, and the
/// assertion does not need it to shout.
#[test]
fn the_vendor_is_read_without_regard_to_case() {
  assert_eq!(
    NixVariant::of("nix (LIX, like Nix) 2.95.2\n"),
    NixVariant::Lix
  );
}

/// Scenario: Determinate Nix is its own variant and is not collapsed.
///
/// SYNTHETIC INPUT, said plainly because the other vendors in this file
/// were measured: see [`DETERMINATE_3_11_2`], which is now shared with
/// the version scenarios below because the same line is what bead
/// `xi-i9g0` turned out to be about.
///
/// It is pinned anyway because it is the variant with the most
/// behaviour hanging off it and the one most at risk from the
/// migration: `nix_facts::Variant` is `{CppNix, Lix, Unknown}` and
/// cannot express it at all. Four places name the `Determinate` path -
/// `checks.rs:77`, `checks.rs:199`, `checks.rs:244` and
/// `remote.rs:875` - and routing this decode through that enum as it
/// stands matches none of them.
///
/// AN EARLIER REVISION OF THIS COMMENT SAID THAT HAPPENS SILENTLY, and
/// said the operator-visible result would be xi passing
/// `--extra-experimental-features nix-command flakes` to Determinate
/// hosts. It cannot: the `match` at `remote.rs:874-879` has no
/// wildcard arm, so the arm at `:875` does not fall through, it stops
/// compiling. MEASURED by renaming this enum's `Determinate` to
/// `Unknown` and running `cargo check -p xi-core --all-targets`: three
/// `E0599`s at `checks.rs:77`, `checks.rs:199` and `checks.rs:244`,
/// with `remote.rs:875` a fourth that the run cannot reach because
/// xi-core fails first. The only wildcard over this enum is
/// `checks.rs:57` (`_ => MIN_NIX_VERSION`), where `Unknown` would land
/// on exactly the branch `Determinate` lands on today.
///
/// So what this scenario defends is not a silent wire change. It is
/// the rule itself: Determinate is a value xi decides things with, and
/// a reconciliation has to say out loud what `Unknown` means at each
/// of those four places instead of inheriting an answer.
#[test]
fn determinate_is_its_own_variant_and_not_mainline_nix() {
  assert_eq!(NixVariant::of(DETERMINATE_3_11_2), NixVariant::Determinate);
}

/// Scenario: an unmeasured fork is read as mainline Nix.
///
/// CHARACTERISATION, and the one assertion in this file that records a
/// behaviour the migration is expected to CHANGE rather than keep.
/// `util.rs`'s own `FIXME` says this decode "assumes the environment is
/// mainstream Nix", so the fallback is a decision rather than an
/// oversight - but `nix_facts::Variant` answers `Unknown` for the same
/// input and argues for it: "a fork nobody has probed gets no inherited
/// answer", because every runtime behaviour the fact store branches on
/// was measured per runtime and not per family.
///
/// Both cannot be true at once. This test exists so that whoever
/// reconciles them does it on purpose and has to edit this line, rather
/// than discovering afterwards that a fork started being held to
/// mainline Nix's minimum version.
#[test]
fn an_unmeasured_fork_is_read_as_mainline_nix_today() {
  assert_eq!(NixVariant::of("nix (SomeFork) 9.9.9\n"), NixVariant::Nix);
}

/// Scenario: output with no parenthesised vendor is read as mainline
/// Nix.
///
/// Three inputs, because the fix gave the fallback a second way in. The
/// decode now looks for a vendor between parentheses on the FIRST line;
/// where there is none it falls back to that first line, and where
/// there is no first line it falls back to nothing. All three land on
/// mainline Nix.
///
/// The empty case matters for a reason outside this file:
/// `get_nix_variant` already warns and returns `NixVariant::Nix` when
/// `nix --version` produced no output at all, so the empty decode
/// agreeing with that is what keeps the two paths from disagreeing
/// about a Nix that is not installed.
///
/// The third input is what makes the fallback a tested CHOICE rather
/// than a sentence in a doc comment: a paren-less first line over the
/// capture's own eight path lines, one of which carries `lix`. The
/// fallback is to the FIRST LINE, so the answer is mainline Nix.
/// Falling back to the whole output instead - which is what the decode
/// used to read unconditionally, and what the obvious one-character
/// version of this code would still read - answers Lix, and is exactly
/// the bug the scenarios above exist for. A choice with no test is the
/// next person's accident.
#[test]
fn output_with_no_parenthesised_vendor_is_read_as_mainline_nix() {
  assert_eq!(NixVariant::of(""), NixVariant::Nix);
  assert_eq!(NixVariant::of("nix 2.34.7\n"), NixVariant::Nix);

  assert_eq!(
    NixVariant::of(&block_with_vendor("nix 2.34.7\n")),
    NixVariant::Nix,
    "with no vendor to read, the decode fell back to the whole output and a \
     store path answered for it"
  );
}

/// Scenario: a paren-less first line can still name a vendor.
///
/// CHARACTERISATION of the FALLBACK itself, and the only scenario that
/// can see which fallback was chosen. Its siblings above all feed the
/// paren-less path a first line with no vendor word in it, so falling
/// back to the first LINE and falling back to an EMPTY STRING answer
/// `Nix` for every one of them, and the choice `util.rs` documents is
/// invisible.
///
/// Added when `vendor_of` stopped finding its own parentheses and
/// started sharing `parenthesised` with the version read. That refactor
/// moves the fallback into the `map_or` default, which is a place a
/// wrong value is easy to leave and nothing noticed: MEASURED by
/// changing that default to `""`, where the twelve scenarios above
/// stayed green. A surviving mutant in code being refactored is the
/// reason to write the scenario, not a reason to trust the refactor.
///
/// SYNTHETIC: no runtime here prints a paren-less vendor. Like its
/// siblings it pins behaviour `nix_facts::Variant` disagrees with - it
/// answers `Unknown` for any line with no `(...)` at all - so a
/// reconciliation has to edit this line on purpose.
#[test]
fn a_paren_less_first_line_can_still_name_a_vendor() {
  assert_eq!(NixVariant::of("nix 2.34.7\n"), NixVariant::Nix);

  assert_eq!(
    NixVariant::of("lix 2.95.2\n"),
    NixVariant::Lix,
    "the paren-less fallback stopped being the first line, so what the decode \
     reads when there is no vendor is no longer pinned"
  );
}

/// Scenario: the version xi compares is NIX's, not the product's.
///
/// THE REACHABLE BUG of bead `xi-i9g0`, and the second one this file
/// has found by taking an input nobody had run. `get_nix_version`
/// returned the whole first line and `checks.rs:35` handed that blob to
/// `normalize_version_string`, whose `VERSION_REGEX` takes the FIRST
/// digit group anywhere in it. Only Determinate prints two numbers, so
/// no `CppNix` or Lix scenario could see it.
///
/// MEASURED before the fix, through the public pair exactly as
/// `checks.rs:34-35` calls it:
/// `normalize_version_string("nix (Determinate Nix 3.11.2) 2.31.2")`
/// returned `3.11.2`, while the same call on `nix (Nix) 2.34.7`
/// returned `2.34.7`. Control green and variant red is the result; the
/// variant alone could not have told a broken harness from a real
/// defect.
///
/// What that cost an operator it reached: `checks.rs:60` compares that
/// number against `MIN_NIX_VERSION`, so a Determinate host was checked
/// on a product version numerically far above any Nix release and the
/// minimum-version check was satisfied for ANY Nix underneath. The
/// direction is "always satisfied", which is why it was never reported.
///
/// The CONTROLS come first and are the single-number vendors: they
/// read the same before and after, which is the measurement behind the
/// claim that this fix changes nothing for `CppNix` or Lix. The Lix one
/// is load-bearing for the OTHER caller - `checks.rs:253` reads the
/// version only when the variant is already Lix, so it was never
/// affected and must stay unaffected.
///
/// `DETERMINATE_NIX_VERSION` happens to equal `MIN_NIX_VERSION` at
/// `checks.rs:27` today, so this exact host now passes the check rather
/// than failing it. That is a coincidence of two literals and not
/// something this scenario asserts: what it asserts is which number is
/// read.
///
/// THERE ARE THREE CONTROLS, and that sentence said TWO until bead
/// `xi-3also` added the second `CppNix` release. The release that const
/// is NAMED for was unasserted: a sweep rewrote `CPPNIX_2_34_8`'s
/// digits as `9.9.9` and every scenario then here stayed green, because
/// the variant scenarios that feed it read only its vendor. Pinning the
/// version read on it is what ties that const's name to its bytes, and
/// the two `CppNix` consts differ in this field alone.
///
/// AND THE PRODUCT VERSION IS NOW PRODUCED rather than only named. An
/// `assert_ne!` against a constant holds for every value that constant
/// could take, so the same sweep set `DETERMINATE_PRODUCT_VERSION` to
/// `0.0.0` and they all stayed green too: the number this scenario
/// rejects was one nothing had to answer. The last assertion closes
/// that the way the scenario below closes its own, with the
/// COUNTERFACTUAL: handing the whole line to the version regex is what
/// `checks.rs` did before the fix, and `3.11.2` is what it answered.
#[test]
fn the_version_read_is_nixs_own_and_not_the_products() {
  assert_eq!(nix_version_of(CPPNIX_2_34_7), Some("2.34.7"));
  assert_eq!(nix_version_of(CPPNIX_2_34_8), Some("2.34.8"));
  assert_eq!(nix_version_of(LIX_2_95_2), Some("2.95.2"));

  assert_eq!(
    nix_version_of(DETERMINATE_3_11_2),
    Some(DETERMINATE_NIX_VERSION),
    "the version read is not the Nix version the vendor shipped"
  );
  assert_ne!(
    nix_version_of(DETERMINATE_3_11_2),
    Some(DETERMINATE_PRODUCT_VERSION),
    "the product version inside the parentheses answered for Nix, so the \
     minimum-version check is satisfied by a number that is not Nix's"
  );

  let compared = normalize_version_string(
    nix_version_of(DETERMINATE_3_11_2).expect("the line has a first line"),
  );
  assert_eq!(
    compared, DETERMINATE_NIX_VERSION,
    "this is the value checks.rs compares against MIN_NIX_VERSION"
  );

  assert_eq!(
    normalize_version_string(DETERMINATE_3_11_2),
    DETERMINATE_PRODUCT_VERSION,
    "the counterfactual moved: handing the whole line to the version regex no \
     longer answers the product version, so the assert_ne above rejects a \
     number nothing produces"
  );
}

/// Scenario: the version comes off the FIRST line, never from a path
/// below it.
///
/// The same hazard as `a_home_that_says_determinate...` one field over,
/// and it is the reason the fallback is the first LINE rather than the
/// output. A SHAPE: the first line is a wrapper that printed its name
/// and no version at all, over the eight path lines
/// [`LIX_2_95_2`] really printed. BOTH halves of that first line are
/// constructed, and this comment used to claim one of them was not:
/// it asserted that xi ships a wrapper whose first line carries no
/// parenthesised vendor.
///
/// MEASURED under bead `xi-rglz` by running the `nix` that `PATH`
/// resolves to in this devshell: the shim `exec`s `xi nix "$@"` with
/// `XI_NIX_BIN` exported, and it prints `nix (Nix) 2.34.7` - vendor
/// parenthesised, version present - because it execs THROUGH a real
/// `CppNix` and prints no version line of its own. So no runtime
/// measured here produces a paren-less first line. The input below
/// exercises a fallback `util.rs` documents as defensive with no known
/// producer; it is not replaying a capture.
///
/// The second assertion is the COUNTERFACTUAL and not production's
/// path: it measures what the obvious one-character version of this
/// code - scanning the whole output - would answer for this input, and
/// the answer is `2.95.2`, read out of the base32 of a store path on
/// line 9. The digits a store path can carry are not freak input;
/// Lix's own data directory supplies them.
#[test]
fn the_version_is_read_from_the_first_line_and_not_from_a_path_below_it() {
  assert_eq!(
    nix_version_of(LIX_2_95_2),
    Some("2.95.2"),
    "the capture's own version stopped being read, so this scenario's control \
     is broken and its variant proves nothing"
  );

  let shim = block_with_vendor("nix\n");

  assert_eq!(
    normalize_version_string(&shim),
    "2.95.2",
    "the counterfactual moved: reading the whole output no longer finds a \
     version in a store path, so this scenario guards nothing"
  );
  assert_eq!(
    nix_version_of(&shim),
    Some("nix"),
    "a store path below the first line answered for the Nix version"
  );
}

/// Scenario: only EMPTY output has no version field at all.
///
/// One input per answer the read can give, because each is a choice
/// `util.rs` documents and a documented choice with no test is the next
/// person's accident.
///
/// Empty output is `None`, which is the one case `get_nix_version` has
/// always reported as an error. A vendor with nothing after it is
/// `Some("")` rather than `None`, so a host whose Nix merely prints
/// oddly keeps `checks.rs`' warn-and-skip instead of getting a hard
/// error - `nix (Nix) ` is the input `nix-facts` dropped from its own
/// list for the neighbouring reason. And a paren-less line falls back
/// to that LINE whole, which is why the regex downstream still finds
/// the version in it.
///
/// The last input was added after a SURVIVING mutant. `parenthesised`
/// documents that an UNCLOSED `(` is not a vendor, and making it return
/// everything after that `(` instead left EVERY scenario in this file
/// green: none of them had an unterminated parenthesis in it, and the
/// variant decode cannot see the difference anyway, because its
/// fallback and the mutant's answer carry the same vendor word. The
/// version read can see it - the field becomes the empty text after a
/// parenthesis that never closes - so this is where the claim gets
/// held, and the mutant is killed here now.
#[test]
fn only_empty_output_has_no_version_field_at_all() {
  assert_eq!(nix_version_of(""), None);
  assert_eq!(nix_version_of("nix (Nix) \n"), Some(""));

  assert_eq!(nix_version_of("nix 2.34.7\n"), Some("nix 2.34.7"));
  assert_eq!(normalize_version_string("nix 2.34.7"), "2.34.7");

  assert_eq!(
    nix_version_of("nix (Nix 2.34.7\n"),
    Some("nix (Nix 2.34.7"),
    "an unclosed ( was taken for a vendor, so the version became the empty \
     text after a parenthesis that never closed"
  );
}

/// The `determinate` arm's literal, quotes included, in its own const.
///
/// Its own const because rustfmt does not treat an escape sequence as
/// atomic when it wraps a long string, so an escape-bearing literal kept
/// short cannot be split by a later reformat. Quoted rather than bare
/// because that is what makes the scan below ignore prose: clippy's
/// `doc_markdown` requires an identifier in a doc comment to be
/// backticked, so documentation spells it `determinate` and only code
/// spells it with quotes.
const DETERMINATE_ARM: &str = "\"determinate\"";

/// Where `util.rs` stops being production code.
///
/// The scan below cuts here before it counts anything, and the cut is
/// the whole reason this const exists. Reading the file WHOLE - which is
/// what the scan did for one commit - includes `util.rs`' own
/// `#[cfg(test)] mod tests`, and that admitted a MEASURED bypass:
/// hard-code the production call in `get_nix_variant` to
/// `NixVariant::Nix`, bind the captured output as `_output_str`, and add
/// one `NixVariant::of` call inside that test module. Result on this
/// machine: 7 tests run, 7 passed, exit 0, with production no longer
/// reading the pinned decode at all. It failed the other way too - a
/// bare `determinate` literal added to the same test module took the
/// first count to 2, so the guard went red and blamed a production copy
/// that did not exist.
///
/// This is the repo's standing rule for any test that reads its own
/// crate's source: split the `cfg(test)` half off FIRST. The rule was
/// written down after this bit the effort once already.
///
/// The cut takes the FIRST occurrence, so spelling this attribute in
/// full anywhere in `util.rs` above the production call cuts too early
/// and the second assertion below goes red. That is not hypothetical:
/// it happened while writing the comment that now warns about it. It is
/// the behaviour we want - early cuts are loud, see the assertions -
/// but `util.rs` says `cfg(test)` without brackets on purpose.
const CFG_TEST: &str = "#[cfg(test)]";

/// Everything in `util.rs` above [`CFG_TEST`]: the production half.
///
/// One function because TWO scenarios scan this file now, and a cut
/// written twice is a cut that can disagree with itself. When the
/// marker is absent there is no test half, so the whole file is the
/// production half.
fn production_half_of_util() -> String {
  let util = std::fs::read_to_string(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/util.rs"
  ))
  .expect("xi-core owns src/util.rs");

  util
    .split_once(CFG_TEST)
    .map_or(util.as_str(), |(before_tests, _)| before_tests)
    .to_owned()
}

/// Scenario: the decode exists once, and the production path reads it.
///
/// A SOURCE SCAN, in the manner of `bdd_no_progress_bars.rs`, because
/// nothing behavioural can reach the production path from here:
/// `get_nix_variant` needs a `nix` binary to answer, and its `OnceLock`
/// fixes the value for the whole process on the first ask, so a second
/// scenario could not disagree with the first even if it wanted to.
///
/// It is here because extracting [`NixVariant::of`] left the original
/// decode in place inside `OnceLock::get_or_init`. For one commit this
/// file asserted a function with NO production caller, while the variant
/// six branch points act on came from a copy nothing tested - and every
/// scenario above was green throughout. That is the failure mode the
/// scan closes: the pinned decode and the used decode have to be the
/// same code, and a copy is how they stop being.
///
/// # What this scan cannot see, stated rather than closed
///
/// It reads ONE file, `xi-core/src/util.rs`, so a decode copy landing in
/// another file is invisible to it. Measured today across the workspace:
/// `rg 'contains("determinate")|contains("lix")'` over every `.rs` file
/// returns the two arms inside `NixVariant::of` and ONE more hit, which
/// is this sentence quoting its own pattern. Re-run under bead
/// `xi-3also`: three hits, two arms, no copy. It said "exactly the two
/// arms" until then, and the extra hit was already there when it was
/// written, so a recount would have read a drift into a sentence that
/// was only imprecise about itself. Nothing weaker than this scan
/// would be needed to find a copy. Declared in the manner of the
/// architecture gate's own stated blind spots - a bound a reader can
/// rely on, not a hole left open quietly. Widening the read to the
/// whole crate would also widen what counts as a false positive, and
/// the cheap version of that is what the `CFG_TEST` cut above had to
/// undo.
#[test]
fn the_decode_exists_once_and_production_reads_it() {
  // BOTH assertions read the PRODUCTION half and neither reads the file
  // whole. See `CFG_TEST` for the bypass the unsplit read admitted, and
  // `production_half_of_util` for the cut itself. An over-eager cut
  // cannot pass quietly either: the count below is exactly 1 and not
  // at-most-1, so a cut landing above the decode takes it to 0 and the
  // assertion that follows loses the call site.
  let production = production_half_of_util();

  assert_eq!(
    production.matches(DETERMINATE_ARM).count(),
    1,
    "the variant decode is written twice in util.rs; the copy outside \
     NixVariant::of is the one no scenario above can see"
  );
  assert!(
    production.contains("NixVariant::of("),
    "util.rs no longer reaches NixVariant::of, so the decode the scenarios \
     above pin is not the decode xi runs"
  );
}

/// The version read, spelled as a CALL rather than as a name.
///
/// With the parenthesis, because that is what tells a call from a
/// rustdoc link: clippy's `doc_markdown` makes documentation spell the
/// function in backticks, and neither that nor a rustdoc link carries a
/// `(`.
const VERSION_READ_CALL: &str = "nix_version_of(";

/// The version read's DEFINITION, which is also a `VERSION_READ_CALL`.
const VERSION_READ_DEFINITION: &str = "pub fn nix_version_of(";

/// Scenario: the version read exists once, and production reads it.
///
/// A SOURCE SCAN for the same reason as its sibling above, and with the
/// same bound: it reads one file. `get_nix_version` cannot be asserted
/// behaviourally - it needs a `nix` binary and its `OnceLock` fixes one
/// answer per process - so the scenarios above assert the pure half,
/// and this is what keeps the IO half pointed at it.
///
/// Not hypothetical here. The sibling scan exists because an earlier
/// extraction in this same file left the original decode in place, and
/// every scenario stayed green while production read the copy. Bead
/// `xi-i9g0` is the same shape one field over: the version read is now
/// a pure function the scenarios above pin, and if `get_nix_version`
/// goes back to parsing the line itself, nothing above would notice
/// while `checks.rs` quietly compared the wrong number again.
///
/// The count is TWO and not one, and that is the part worth reading:
/// the definition itself spells [`VERSION_READ_CALL`], so an
/// `assert!(contains)` here would pass with no caller at all - which is
/// exactly the false green the sibling scan was written after. One
/// definition plus at least one call is the weakest claim the
/// definition alone cannot satisfy. A second legitimate caller takes
/// this over the bound and should raise it deliberately.
///
/// # What the exactly-one count can and cannot see, measured
///
/// Bead `xi-voza` arrived believing that count near-vacuous, on the
/// ground that a second `pub fn nix_version_of` is a compile error so
/// it can never reach 2. It is NOT vacuous, and the reason is that the
/// scan's unit is the FILE while that argument is about one MODULE: a
/// file holds more than one module. Planted one at a time into
/// `util.rs` under bead `xi-rglz`, each run alone against this file,
/// then restored with the restore checked by `sha256sum -c`:
///
/// - the same name again inside a nested `mod` in `util.rs` COMPILES and takes
///   this count to 2, so it is RED here. It is also the realistic shape: the
///   sibling scan exists because an extraction left its original behind.
/// - the same name again at the file's TOP level is `E0428`, so the compiler
///   refuses it before any assertion runs. That is the route the bead had in
///   mind, and it is indeed unreachable from here.
/// - renaming the DEFINITION is `E0432` on this file's own `use`, so the
///   compiler takes that one too.
/// - a copy under ANOTHER name that production switches to is RED on the SECOND
///   assertion rather than the first: the call count falls to 1.
/// - a DEAD copy under another name SURVIVES. That is this scan's blind spot,
///   declared in the manner of the sibling's own bound.
///
/// Three no-ops ran in the same harness - a planted comment, a blank
/// line, and a renamed local binding inside `get_nix_version` - and all
/// three stayed GREEN, which is what keeps the five results above from
/// being a scan that reds on any edit at all.
#[test]
fn the_version_read_exists_once_and_production_reads_it() {
  let production = production_half_of_util();

  assert_eq!(
    production.matches(VERSION_READ_DEFINITION).count(),
    1,
    "the version read is defined other than once in util.rs; a second \
     definition in a nested mod compiles, and it is one no scenario above can \
     see"
  );
  assert!(
    production.matches(VERSION_READ_CALL).count() >= 2,
    "util.rs defines the version read and never calls it, so get_nix_version \
     parses the line some other way and the scenarios above pin nothing xi \
     runs"
  );
}
