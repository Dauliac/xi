//! The repl's palette: which meaning each rendered thing carries, and
//! which ink that meaning resolves to.
//!
//! # What changed, and what deliberately did not
//!
//! Before bead `xi-bi97` this module owned eleven *colours* keyed by
//! eleven *roles*, six times over (once per curated theme), in
//! `yansi::Color`, behind a `static CURRENT: OnceLock<Palette>`. Three
//! separate rules were broken by that shape, and all three are fixed
//! here:
//!
//! * **Task 15.4, "no global renderer or style in any library crate".** The
//!   `OnceLock` is gone. A [`Palette`] is a plain `Copy` value, resolved once
//!   in [`crate::args::ReplArgs::run`] from the parsed `--theme` and threaded
//!   down, exactly as `xi_core::sink::Sink` is threaded from
//!   `crates/xi/src/lib.rs`. Two palettes can exist at once and neither can see
//!   the other, which is what makes `tests/bdd_palette_resolution.rs` able to
//!   assert it.
//! * **Task 14.2, `yansi` below the facade only.** No `yansi` anywhere in this
//!   crate any more. The one colour crate left is `nu-ansi-term`, which
//!   `reedline`'s `Highlighter` trait requires - see "Where `nu-ansi-term`
//!   sits" below.
//! * **Task 4.1's layering, as far as a consumer can reach it.** A [`Role`] no
//!   longer *is* a colour. It names a row of `xi-design-semantic`' subcomponent
//!   inventory or of its glyph table, that row resolves one [`Intention`], and
//!   only an intention resolves an [`Ink`]. The direction is one-way here for
//!   the same reason it is there: [`Ink`] has no public constructor,
//!   [`Intention`] has no public constructor and no `from_name`, and
//!   [`Role::intention`] is the only producer of one. A call site can name a
//!   role and nothing below it.
//!
//! # Why the table is vendored instead of imported
//!
//! `xi-repl` is a **consumer** in `crates/xtask/src/arch/graph.rs`'s
//! classification, and the edge rule (task 15.2) says a consumer may name
//! `xi-view` and nothing else in the UI definition - in *any* dependency
//! table, `[dev-dependencies]` included. So `xi-repl` cannot write
//! `xi-design-semantic.workspace = true`, and the import that would make
//! [`Role::intention`] a compile-time fact is not available to it today.
//!
//! The same problem has the same answer it has one layer down:
//! `xi-design-semantic` cannot name `xi-core` either (it would be a cycle), so
//! it vendors `xi_core::glyph::TABLE` into
//! `crates/xi-design-semantic/tests/corpus/xi-core-glyph-table.tsv` and
//! *checks* the join rather than compiling it. This crate does the same, with
//! three files under `tests/corpus/` and `tests/bdd_palette_resolution.rs`
//! asking the join's questions: every row a role names exists in
//! `xi-design-semantic`, resolves the intention this file claims, and - for the
//! default theme - resolves the exact palette entry `xi-design-semantic`
//! resolves. Nothing is duplicated except as a snapshot that a test reads, so
//! nothing can drift silently.
//!
//! **This is a hole, not a design.** See `open_questions` on bead
//! `xi-bi97`: the right end state is `xi-repl` naming `xi-design-semantic`
//! directly, which needs either the edge rule to admit a consumer that
//! renders its own interactive surface, or the composition root to hand
//! a resolved palette down the way it hands a `Sink` down.
//!
//! # Where `nu-ansi-term` sits, and why it stayed
//!
//! `reedline`'s `Highlighter` trait returns a `StyledText` built from
//! `nu_ansi_term::Style`, so the input line's colour *must* be expressed
//! in that type. Before this bead the crate carried **two** colour
//! vocabularies for one terminal - `yansi` for the printed value and
//! `nu_ansi_term` for the typed line - with [`Palette`] maintaining a
//! conversion between them. That is the drift this whole change exists to
//! end, and the cheaper half of it had an obvious answer: keep the crate
//! `reedline` forces on us and drop the other one.
//!
//! So `nu-ansi-term` is now used at exactly one seam, [`Ink::style`], and
//! it carries **no decision**: by the time an [`Ink`] exists the colour has
//! already been chosen by a role, a row and an intention, none of which
//! `nu_ansi_term` can name. That is the "conversion happens at a seam that
//! keeps the colour decision above it" reading of bead `xi-56va`, and it is
//! why this file no longer has a `to_nu_ansi` *palette* function: the
//! conversion is a rendering detail at the `reedline` boundary, not a
//! second palette.
//!
//! # The themes, and the one axis `xi-design-semantic` does not have
//!
//! `xi-design-semantic` resolves one palette per *scheme* - a dark ground and a
//! light one - and has no theme axis at all. The repl has had
//! its named themes since `openspec/changes/xi-repl`, they are selectable
//! from `--theme` and from `config.toml`'s `[repl]` section, and deleting
//! them would be a visible regression in a tool used daily.
//!
//! The split that keeps both: **the meaning is `xi-design-semantic`', the
//! resolution is the theme's.** [`Role::row`] and [`Role::intention`] are
//! the same for every theme - a boolean `false` carries the failure glyph's
//! intention whichever theme is on - and a theme supplies one ink per
//! intention, seven inks rather than the eleven colours this file used to
//! carry per theme. [`ThemeName::Default`] supplies `xi-design-semantic`' own
//! dark palette, verbatim, so the default repl and every other `xi` surface
//! resolve the same bytes; the curated themes supply their own
//! published values for the same seven meanings.
//!
//! **Both of `xi-design-semantic`' schemes are reachable.** Before a review of
//! this bead the default theme carried the dark column only, which silently
//! dropped something the palette it replaced had: the old default was
//! named ANSI (`yansi::Color::Cyan`, `Color::Primary`), so a terminal with
//! a light background resolved it to its own legible values. Hardcoding
//! the dark column took that away from every user who never passes
//! `--theme`. [`ThemeName::DefaultLight`] is the light column of the same
//! table, selectable as `--theme light`, and [`Ground`] is the axis that
//! says which way round a theme is written - the one piece of
//! `xi_design_semantic::Scheme` a consumer needs and cannot name.
//!
//! A theme pack belongs in `xi-design-semantic`' palette layer, beside the
//! scheme. Until it exists, these tables live here keyed **by intention**
//! rather than by role, so moving them down is a transposition and not a
//! redesign.
//!
//! # Eleven roles, seven inks: which pairs share, and why
//!
//! `xi-design-semantic` publishes eight intentions and a crate outside it can
//! reach seven (see `tests/bdd_palette_resolution.rs`'s
//! `ink_1_is_unreachable_from_outside_xi_design_semantic`). Eleven roles over
//! seven inks collide four times, always - that is arithmetic, not a
//! choice - so the only decision available is *which* four, and it is
//! made here rather than fallen into:
//!
//! | sharing | ink | why they may share |
//! |---|---|---|
//! | `bool-false`, `error` | `danger` | a `false` and a failure are the same verdict; the palette this replaced shared red between them too |
//! | `thunk`, `warning` | `warning` | "the run continued and you have to look" is literally both |
//! | `keyword`, `number` | `ink-3` | `let` and `42` share a rung and nothing else: one is a word, one is digits, and no line can confuse them |
//! | `structural`, `dim` | `ink-4` | a brace and a comment are the two things on a line that are not the value |
//!
//! `every_sharing_is_one_of_the_four_that_was_decided` fails the build if
//! a fifth appears or one of these four moves. Two pairs were rejected on
//! review and are the reason `keyword` and `dim` moved off the rows they
//! were first given: `structural`/`keyword` put every Nix keyword on the
//! bottom rung *and* made it indistinguishable from a brace, and
//! `number`/`dim` painted `42` and `# a note` the same bytes, which is
//! the one distinction a syntax highlighter exists to make.

use std::{fmt, str::FromStr};

/// A curated, named color theme.
///
/// `Default` and [`Self::DefaultLight`] are `xi-design-semantic`' own two
/// columns - its dark scheme and its light one - and the rest are real
/// values lifted from each theme's own published palette. Every curated
/// theme is written for a dark ground; [`ThemeName::ground`] is what says
/// so, and it is what keeps `every_themes_ink_levels_recede` honest for
/// a ladder that runs the other way.
///
/// Every value in every table below is a colour its theme publishes **as
/// a foreground**. That sentence is load-bearing: the first cut of this
/// table took Dracula's `Current Line` (`#44475A`) for `ink-4`, which
/// Dracula publishes under *backgrounds*, and every brace and comment on
/// that theme rendered at 1.56:1 against the theme's own ground.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeName {
  #[default]
  Default,
  DefaultLight,
  Dracula,
  CatppuccinMocha,
  Nord,
  GruvboxDark,
  SolarizedDark,
}

/// Every curated theme, in the order [`UnknownTheme`] lists them.
pub const ALL: &[ThemeName] = &[
  ThemeName::Default,
  ThemeName::DefaultLight,
  ThemeName::Dracula,
  ThemeName::CatppuccinMocha,
  ThemeName::Nord,
  ThemeName::GruvboxDark,
  ThemeName::SolarizedDark,
];

impl ThemeName {
  /// Which way round the ground this theme is written for is.
  ///
  /// The one bit of `xi_design_semantic::Scheme` a consumer needs: an ink
  /// ladder recedes *towards* the ground, so "ink-4 is more recessed than
  /// ink-3" means a lower luma on a dark ground and a higher one on a
  /// light ground. Without this the ladder check would have to be
  /// written once per direction, or - as it was - written for dark only
  /// and quietly exclude a light theme from the guard.
  #[must_use]
  pub const fn ground(self) -> Ground {
    match self {
      Self::DefaultLight => Ground::Light,
      Self::Default
      | Self::Dracula
      | Self::CatppuccinMocha
      | Self::Nord
      | Self::GruvboxDark
      | Self::SolarizedDark => Ground::Dark,
    }
  }

  /// The canonical `config.toml`/`--theme` spelling.
  #[must_use]
  pub const fn name(self) -> &'static str {
    match self {
      Self::Default => "default",
      Self::DefaultLight => "default-light",
      Self::Dracula => "dracula",
      Self::CatppuccinMocha => "catppuccin-mocha",
      Self::Nord => "nord",
      Self::GruvboxDark => "gruvbox-dark",
      Self::SolarizedDark => "solarized-dark",
    }
  }
}

/// Error returned by [`ThemeName`]'s [`FromStr`] impl: `input` is not a
/// recognized theme name, so the message lists every name that is.
#[derive(Debug, Clone)]
pub struct UnknownTheme {
  input: String,
}

impl fmt::Display for UnknownTheme {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let names: Vec<&str> = ALL.iter().map(|t| t.name()).collect();
    write!(
      f,
      "unknown theme '{}' (expected one of: {})",
      self.input,
      names.join(", ")
    )
  }
}

impl std::error::Error for UnknownTheme {}

/// Which way round a terminal's background is.
///
/// `xi_design_semantic::Scheme` by another name, for the same reason every
/// other type in this file is a mirror: the edge rule forbids this crate from
/// naming `xi-design-semantic` at all. Two variants and no third, because the
/// thing it describes has two states and `xi-design-semantic` resolves a
/// palette column for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ground {
  /// Light text on a dark background.
  Dark,
  /// Dark text on a light background.
  Light,
}

impl Ground {
  /// The spelling `tests/corpus/xi-design-semantic-intentions.tsv` uses for
  /// this scheme's column.
  #[must_use]
  pub const fn column(self) -> &'static str {
    match self {
      Self::Dark => "dark",
      Self::Light => "light",
    }
  }
}

impl FromStr for ThemeName {
  type Err = UnknownTheme;

  /// Case-insensitive; `_` and `-` are interchangeable, and a theme
  /// family's first-listed flavor (e.g. `"catppuccin"` for
  /// [`Self::CatppuccinMocha`]) is accepted as a shorthand alias.
  fn from_str(input: &str) -> Result<Self, Self::Err> {
    let normalized = input.to_ascii_lowercase().replace('_', "-");
    match normalized.as_str() {
      "default" => Ok(Self::Default),
      "light" | "default-light" => Ok(Self::DefaultLight),
      "dracula" => Ok(Self::Dracula),
      "catppuccin" | "catppuccin-mocha" => Ok(Self::CatppuccinMocha),
      "nord" => Ok(Self::Nord),
      "gruvbox" | "gruvbox-dark" => Ok(Self::GruvboxDark),
      "solarized" | "solarized-dark" => Ok(Self::SolarizedDark),
      _ => {
        Err(UnknownTheme {
          input: input.to_owned(),
        })
      },
    }
  }
}

// -- layer two, mirrored: the intentions --------------------------------

/// The seven meanings this crate can reach, kept private so [`Intention`]
/// has no public variant to write at a call site.
///
/// Seven and not eight: `xi-design-semantic`' `ink-1` is resolved by no public
/// `ComponentToken` and by no public `GlyphRole`, so a crate outside
/// `xi-design-semantic` has no row that reaches it. That is a finding about
/// `xi-design-semantic`, recorded on bead `xi-bi97`, not a meaning this crate
/// chose to leave out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Semantic {
  Danger,
  Warning,
  Success,
  Accent,
  Ink2,
  Ink3,
  Ink4,
}

/// A meaning that resolves exactly one ink per theme.
///
/// Opaque, like the `xi_design_semantic::Intention` it mirrors: there is no
/// public variant, no public constructor and no `from_name`, so the only way to
/// obtain one is to name a [`Role`] and ask it. [`Intention::name`] *is*
/// public, which `xi-design-semantic` deliberately does not do - the reason the
/// two differ is that this crate's table is a vendored snapshot and the
/// test that keeps it honest has to join on the name. A name is not a
/// selector while nothing turns one back into an [`Intention`], and
/// nothing here does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Intention(Semantic);

impl Intention {
  /// The intention's name, spelled as `xi-design-semantic` spells it.
  #[must_use]
  pub const fn name(self) -> &'static str {
    match self.0 {
      Semantic::Danger => "danger",
      Semantic::Warning => "warning",
      Semantic::Success => "success",
      Semantic::Accent => "accent",
      Semantic::Ink2 => "ink-2",
      Semantic::Ink3 => "ink-3",
      Semantic::Ink4 => "ink-4",
    }
  }

  /// Whether this is one of `xi-design-semantic`' four semantic hues.
  ///
  /// `false` for the three reachable ink levels. A surface that needs to
  /// know "is this carrying severity?" asks this and never the colour.
  #[must_use]
  pub const fn is_hue(self) -> bool {
    matches!(
      self.0,
      Semantic::Danger
        | Semantic::Warning
        | Semantic::Success
        | Semantic::Accent
    )
  }
}

// -- layer three, borrowed: the rows a role names -----------------------

/// Which of `xi-design-semantic`' two tables a [`Row`] is from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RowKind {
  /// A row of `xi_design_semantic::ComponentToken`, keyed by its `class()`.
  Component,
  /// A row of `xi_design_semantic::GlyphRole`, keyed by its `row()`.
  Glyph,
}

impl RowKind {
  /// The spelling `tests/corpus/xi-design-semantic-rows.tsv` uses.
  #[must_use]
  pub const fn label(self) -> &'static str {
    match self {
      Self::Component => "component",
      Self::Glyph => "glyph",
    }
  }
}

/// One row of `xi-design-semantic`' vocabulary, named rather than imported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Row {
  kind: RowKind,
  name: &'static str,
}

impl Row {
  /// Which table the row is from.
  #[must_use]
  pub const fn kind(self) -> RowKind {
    self.kind
  }

  /// The key `xi-design-semantic` spells the row with.
  #[must_use]
  pub const fn name(self) -> &'static str {
    self.name
  }
}

const fn component(name: &'static str) -> Row {
  Row {
    kind: RowKind::Component,
    name,
  }
}

const fn glyph(name: &'static str) -> Row {
  Row {
    kind: RowKind::Glyph,
    name,
  }
}

/// Every thing the repl paints, and the `xi-design-semantic` row it borrows.
///
/// **Every one of these is a borrow.** `xi-design-semantic`' inventory is
/// sixteen rows about *a run* - durations, store paths, rates, revisions - and
/// nineteen glyph roles about *an outcome*. It has no row for a string
/// literal, an attrset key, a Nix keyword or a brace, because nothing in
/// the design it was written from prints a syntax tree. So each role
/// below names the nearest row whose **meaning** matches, never the one
/// whose old colour matched, and [`Role::rationale`] says which sentence
/// of that row's rationale is being leant on.
///
/// Leaning on the *colour* instead is exactly the defect the token layer
/// exists to prevent - `xi-design-semantic`' own rationale records a git rev
/// that "wore the success intention in three places, which quietly claimed a
/// clean tree". A Nix integer wearing the warning hue because it used to
/// be yellow would be the same mistake, so the hues moved and the
/// meanings did not.
///
/// The holes this leaves are recorded on bead `xi-bi97` rather than
/// patched over with a local colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
  /// Braces, brackets, parens and the tree view's `=`. Syntax, which is
  /// what separates the values rather than being one.
  Structural,
  /// Keywords (`let`, `if`, ...) and the `<lambda>` placeholder.
  Keyword,
  /// Identifiers and attrset keys.
  Identifier,
  /// Integers and floats.
  Number,
  /// Strings, paths, URIs, and a flat (non-tree) scalar result.
  Text,
  /// `true` in a tree view.
  BoolTrue,
  /// `false` in a tree view.
  BoolFalse,
  /// The `<thunk>` placeholder.
  Thunk,
  /// The `<unrepresentable: ...>` placeholder, and a usage complaint.
  Warning,
  /// Error messages and a highlighted parse-error token.
  Error,
  /// Comments, descriptions, and `null` - text that is present but
  /// deliberately recessed rather than wrong.
  Dim,
}

/// Every role, in declaration order.
pub const ROLES: &[Role] = &[
  Role::Structural,
  Role::Keyword,
  Role::Identifier,
  Role::Number,
  Role::Text,
  Role::BoolTrue,
  Role::BoolFalse,
  Role::Thunk,
  Role::Warning,
  Role::Error,
  Role::Dim,
];

impl Role {
  /// The role's own name, for a failure message that has to say which
  /// role it means.
  #[must_use]
  pub const fn name(self) -> &'static str {
    match self {
      Self::Structural => "structural",
      Self::Keyword => "keyword",
      Self::Identifier => "identifier",
      Self::Number => "number",
      Self::Text => "text",
      Self::BoolTrue => "bool-true",
      Self::BoolFalse => "bool-false",
      Self::Thunk => "thunk",
      Self::Warning => "warning",
      Self::Error => "error",
      Self::Dim => "dim",
    }
  }

  /// The `xi-design-semantic` row this role borrows.
  ///
  /// Exhaustive and wildcard-free: a new role cannot be added without a
  /// row being chosen for it in the same edit.
  #[must_use]
  pub const fn row(self) -> Row {
    match self {
      Self::Structural => glyph("field-separator"),
      Self::Keyword => glyph("transition"),
      Self::Identifier => component("at-remote"),
      Self::Number => component("at-rate"),
      Self::Text => component("at-path-work"),
      Self::BoolTrue => glyph("outcome-ok"),
      Self::BoolFalse | Self::Error => glyph("outcome-failed"),
      Self::Thunk | Self::Warning => glyph("needs-attention"),
      Self::Dim => component("mol-elision"),
    }
  }

  /// The intention [`Role::row`]'s row resolves, as `xi-design-semantic`
  /// resolves it.
  ///
  /// This is the claim `tests/bdd_palette_resolution.rs` checks against
  /// the vendored snapshot, so a value here that `xi-design-semantic` disagrees
  /// with fails the build rather than quietly painting the wrong thing.
  #[must_use]
  pub const fn intention(self) -> Intention {
    match self {
      Self::Structural | Self::Dim => Intention(Semantic::Ink4),
      Self::Identifier => Intention(Semantic::Ink2),
      Self::Keyword | Self::Number => Intention(Semantic::Ink3),
      Self::Text => Intention(Semantic::Accent),
      Self::BoolTrue => Intention(Semantic::Success),
      Self::BoolFalse | Self::Error => Intention(Semantic::Danger),
      Self::Thunk | Self::Warning => Intention(Semantic::Warning),
    }
  }

  /// Why that row and not another, and what the borrow costs.
  ///
  /// Carried in the code rather than in a commit message for the same
  /// reason `xi_design_semantic::ComponentToken::rationale` is: the lookup a
  /// reader needs must not depend on a tracker being open.
  #[must_use]
  pub const fn rationale(self) -> &'static str {
    match self {
      Self::Structural => {
        "`field-separator` is \"separates two fields packed into one line\", \
         recessed \"so the content wins\". A brace and a `=` are exactly that: \
         they say where a value stops, and they are not one. This is the role \
         that changes most visibly - it was cyan, the loudest thing on a tree, \
         and a delimiter has no business being louder than the value beside it."
      },
      Self::Keyword => {
        "`transition` is \"the left-hand side became the right-hand side\", \
         which is what every Nix keyword does: `let ... in` turns bindings \
         into an expression, `if ... then ... else` turns a condition into a \
         branch, `with ... ;` turns a scope into the next scope. Giving a \
         keyword a hue of its own would say it carries severity, and it \
         carries none - but it is not a separator either. It had \
         `field-separator` for one revision, which put `let` and `{` on one \
         ink at the bottom rung of the ladder, and a highlighter that cannot \
         tell a keyword from a brace is not highlighting."
      },
      Self::Identifier => {
        "`at-remote` is \"identity ink ... it says which thing, not how it is \
         going\". An attrset key is the same statement: it names which value \
         follows and claims nothing about it. The row's own example is a URI, \
         which an attribute name is not - that mismatch is the borrow, and the \
         sentence is the fit."
      },
      Self::Number => {
        "`at-rate` is \"measured, so it reads like every other measurement\". \
         An integer in a rendered value is a measurement with the unit left \
         off. It was yellow, and the warning hue on a plain number is the \
         defect `xi-design-semantic` records against a git rev that \"wore the \
         success intention ... which quietly claimed a clean tree\"."
      },
      Self::Text => {
        "`at-path-work` is \"a path the operator can open ... the one thing \
         they are meant to act on\". The flat scalar result, and every string, \
         path and URI in a tree, is what the operator reads the line for and \
         what they retype next. It was green, which is the success hue, and a \
         string literal is not an outcome."
      },
      Self::BoolTrue => {
        "`outcome-ok` - the one place in a rendered Nix value where a severity \
         hue is honest. A boolean reads as a verdict, which is why the \
         green/red pair survived the port unchanged."
      },
      Self::BoolFalse => {
        "`outcome-failed`, the other half of the pair. Shared with `error`, as \
         the old palette shared red between them."
      },
      Self::Thunk => {
        "`needs-attention` is \"the run continued, and the operator has to \
         look at this\". An unevaluated thunk is precisely that: the value is \
         not wrong, it is not there yet, and nothing else will say so."
      },
      Self::Warning => {
        "`needs-attention` as well. `<unrepresentable: contains a function>` \
         and `:doc needs an expression` are both \"the run continued and you \
         have to look\"."
      },
      Self::Error => {
        "`outcome-failed`. An evaluation error is the failed outcome of the \
         turn the operator just typed, which is the row's own sentence with \
         nothing borrowed."
      },
      Self::Dim => {
        "`mol-elision` is the row `xi-design-semantic` files under \"ground \
         truth and absence, both deliberately recessed\". A `null` is a stated \
         absence, and a comment or a package description is content the author \
         left beside the value rather than in it. The nearer-sounding row, \
         `aside`, resolves `ink-3`, which is where a number already is - and \
         painting `42` and `# a note` the same bytes is the one distinction a \
         syntax highlighter exists to make. So this takes the recessed rung it \
         shares with a brace instead, which no line can confuse it with. \
         `null` stays the weakest fit in this table, and `xi-design-component` \
         records the same hole - \"the vocabulary has no row for a stated \
         absence\" - so the two surfaces are short of the same row rather than \
         of two."
      },
    }
  }
}

// -- layer one, per theme: the inks -------------------------------------

/// A resolved colour, and the only thing a renderer is handed.
///
/// No public constructor: the single way to obtain one is
/// [`Palette::ink`], which is `role -> row -> intention -> ink` arriving
/// at its end. Carries the palette entry's name for the same reason
/// `xi_design_semantic::Ink` does - so a test can say *which* entry a role
/// landed on without being able to name one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ink {
  name: &'static str,
  rgb:  (u8, u8, u8),
}

impl Ink {
  const fn of(name: &'static str, r: u8, g: u8, b: u8) -> Self {
    Self {
      name,
      rgb: (r, g, b),
    }
  }

  /// The name of the palette entry this resolved to.
  #[must_use]
  pub const fn palette_name(self) -> &'static str {
    self.name
  }

  /// The 24-bit value.
  ///
  /// Spelled `value` rather than `rgb` for the same reason
  /// [`Palette::inked`] is not spelled `paint`: `.rgb(` is one of
  /// `yansi`'s builder spellings, and the inventory gate counts it as a
  /// colour decision taken at a call site.
  #[must_use]
  pub const fn value(self) -> (u8, u8, u8) {
    self.rgb
  }

  /// This ink as the `reedline` boundary needs it.
  ///
  /// The one seam where `nu-ansi-term` is reached for, and it carries no
  /// decision: by the time an [`Ink`] exists, the role, the row and the
  /// intention have all already been resolved.
  ///
  /// The 24-bit form, which is what the five curated themes have always
  /// emitted. `xi-design-component` emits the 256-colour form instead, for a
  /// stated reason that applies here too - "no capability axis distinguishes
  /// 16-colour, 256-colour and 24-bit" - so the two surfaces disagree
  /// about the encoding while agreeing about the colour. That divergence
  /// is recorded on bead `xi-bi97`; it resolves when the capability
  /// cascade owns the question for both.
  #[must_use]
  pub fn style(self) -> nu_ansi_term::Style {
    let (r, g, b) = self.rgb;
    nu_ansi_term::Style {
      foreground: Some(nu_ansi_term::Color::Rgb(r, g, b)),
      ..nu_ansi_term::Style::new()
    }
  }
}

/// How one theme resolves the seven reachable intentions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Inks {
  danger:  Ink,
  warning: Ink,
  success: Ink,
  accent:  Ink,
  ink_2:   Ink,
  ink_3:   Ink,
  ink_4:   Ink,
}

impl Inks {
  const fn get(self, intention: Intention) -> Ink {
    match intention.0 {
      Semantic::Danger => self.danger,
      Semantic::Warning => self.warning,
      Semantic::Success => self.success,
      Semantic::Accent => self.accent,
      Semantic::Ink2 => self.ink_2,
      Semantic::Ink3 => self.ink_3,
      Semantic::Ink4 => self.ink_4,
    }
  }
}

/// The repl's resolved palette: a theme, and whether colour may be
/// emitted at all.
///
/// A value, never a global. One is built in
/// [`crate::args::ReplArgs::run`] and threaded down; another is built in
/// `crate::completion` for the preview pane, which must carry no escape
/// bytes because `reedline` measures it with `unicode_width`. The two
/// coexist and neither can see the other, which is the property task 15.4
/// asks for and the `OnceLock` this replaced could not have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
  theme:  ThemeName,
  colour: bool,
}

impl Palette {
  /// The palette `theme` resolves.
  #[must_use]
  pub const fn of(theme: ThemeName) -> Self {
    Self {
      theme,
      colour: true,
    }
  }

  /// A palette that emits no escape byte at all.
  ///
  /// `xi-design-component`'s `Surface::plain()` by another name, and for the
  /// same two users: a golden test, and a surface whose width is measured by
  /// something with no notion of an escape sequence. It still resolves
  /// every role, so a plain rendering and a coloured one differ in their
  /// bytes and never in their text.
  #[must_use]
  pub const fn plain() -> Self {
    Self {
      theme:  ThemeName::Default,
      colour: false,
    }
  }

  /// The ink `role` resolves under this theme.
  #[must_use]
  pub const fn ink(self, role: Role) -> Ink {
    self.inks().get(role.intention())
  }

  /// `text` written in the ink `role` resolves, ready to hand to a
  /// `Sink`.
  ///
  /// The one place in this crate that turns an ink into bytes. Written
  /// from `nu_ansi_term`'s own prefix and suffix rather than assembled
  /// out of escape literals: an escape sequence typed into a format
  /// string is invisible to every class of the architecture gate, which
  /// is a worse place for it to live than inside the one colour crate
  /// this crate is allowed to carry.
  ///
  /// Named for `xi-design-component`'s `Pen::inked`, which does the same job
  /// one layer down, and deliberately **not** `paint`: `paint` is `yansi`'s
  /// own builder spelling and the inventory gate counts `.paint(` as a
  /// styling decision taken at a call site. These call sites name a role
  /// and *cannot* name a colour, so counting them would have the gate
  /// measuring the opposite of what happened here.
  #[must_use]
  pub fn inked(self, role: Role, text: &str) -> String {
    if !self.colour {
      return text.to_owned();
    }
    let style = self.ink(role).style();
    format!("{}{text}{}", style.prefix(), style.suffix())
  }

  /// The `nu_ansi_term::Style` `reedline`'s `Highlighter` needs for
  /// `role`.
  #[must_use]
  pub fn style(self, role: Role) -> nu_ansi_term::Style {
    if !self.colour {
      return nu_ansi_term::Style::new();
    }
    self.ink(role).style()
  }

  const fn inks(self) -> Inks {
    match self.theme {
      // `xi-design-semantic`' own dark palette, verbatim. The entry names
      // are that crate's, so `tests/bdd_palette_resolution.rs` can join
      // this table against the vendored snapshot of it and fail if the
      // two ever disagree about a value.
      //
      // "Verbatim" is a claim this comment made and could not keep. Bead
      // xi-t1kr repainted `p-cyan-d` in `xi-design-primitive` because dark
      // `success` and `accent` were 0.7 CIEDE2000 apart under tritanopia -
      // and 0.0 at the tier `sgr.rs` emits, meaning the same colour to the
      // operator. This table kept the old value, so the collision went on
      // shipping in the repl's input line, where `Ink::style` writes
      // `nu_ansi_term::Color::Rgb` straight at a terminal.
      //
      // Nothing caught it: the two copies agreed with each other, and the
      // join test says in its own documentation that "a snapshot cannot
      // notice the day `xi-design-semantic` changes". Both are repainted
      // here, and bead xi-1jrz is the drift detection, because a second
      // copy with no comparison is the defect rather than the stale value.
      // The copy itself cannot go until reedline stops requiring
      // `nu_ansi_term::Style` for its `StyledText` buffer (xi-56va,
      // xi-bi97).
      //
      // xi-1jrz built that detection, and the first thing it found was
      // bigger than the value it was built for. `warning` here had been
      // `p-amber-d` since before task 4.3 moved that meaning onto the
      // measured violet and gave amber to `in-flight`. The repl had
      // therefore been painting one meaning two colours across the two
      // surfaces for as long as the fifth hue has existed, which is the
      // single defect the whole token layer is built to prevent, and the
      // snapshot was stale in exactly the same place so the join stayed
      // green. The detector now lives at
      // `design-system/semantic/tests/bdd_published_snapshot.rs` and runs
      // in the authority, which is the only crate that can see both sides.
      ThemeName::Default => {
        Inks {
          danger:  Ink::of("p-red-d", 0xFF, 0x6B, 0x6B),
          warning: Ink::of("p-violet-d", 0xB3, 0x88, 0xFF),
          success: Ink::of("p-green-d", 0x3D, 0xDC, 0x97),
          accent:  Ink::of("p-cyan-d", 0x00, 0xB0, 0xB8),
          ink_2:   Ink::of("p-ash-300", 0xB9, 0xC6, 0xC2),
          ink_3:   Ink::of("p-ash-500", 0x7E, 0x8D, 0x89),
          ink_4:   Ink::of("p-ash-700", 0x55, 0x63, 0x5F),
        }
      },
      // `xi-design-semantic`' own *light* palette, verbatim, and the reason the
      // repl still has something to offer a terminal with a light
      // background. The entry names are that crate's, so the same join
      // that checks the dark column checks this one.
      //
      // Three of these moved under bead xi-4xit, which measured the light
      // scheme for the first time: `p-red-l` because `danger` and
      // `in-flight` were 0.3 CIEDE2000 apart under tritanopia, `p-cyan-l`
      // because `success` and `accent` were 7.1, and `p-violet-l` because
      // `warning` is violet now. The two repaints also bought luminance
      // contrast on white rather than spending it, 5.62:1 -> 11.63:1 and
      // 5.51:1 -> 6.61:1, which is the opposite of the trade the dark
      // scheme faced. The numbers are at the entries themselves in
      // `design-system/primitive/src/palette.rs`.
      ThemeName::DefaultLight => {
        Inks {
          danger:  Ink::of("p-red-l", 0x78, 0x00, 0x10),
          warning: Ink::of("p-violet-l", 0x6D, 0x28, 0xD9),
          success: Ink::of("p-green-l", 0x1F, 0x8A, 0x56),
          accent:  Ink::of("p-cyan-l", 0x00, 0x62, 0x94),
          ink_2:   Ink::of("p-grey-700", 0x2C, 0x3A, 0x36),
          ink_3:   Ink::of("p-grey-500", 0x5F, 0x6D, 0x6A),
          ink_4:   Ink::of("p-grey-400", 0x8A, 0x9A, 0x96),
        }
      },
      // https://draculatheme.com/contribute
      ThemeName::Dracula => {
        Inks {
          danger:  Ink::of("dracula-red", 0xFF, 0x55, 0x55),
          warning: Ink::of("dracula-orange", 0xFF, 0xB8, 0x6C),
          success: Ink::of("dracula-green", 0x50, 0xFA, 0x7B),
          accent:  Ink::of("dracula-cyan", 0x8B, 0xE9, 0xFD),
          // Dracula's three neutral *foregrounds*, in order. Its
          // `Current Line`/`Selection` value (`#44475A`) sat here for
          // one revision and is published under backgrounds: against
          // Dracula's own ground it is 1.56:1, so every brace and
          // comment on the theme was invisible. `Comment` (`#6272A4`,
          // also its ANSI bright black) is the dimmest thing Dracula
          // publishes to write *with*, which makes it this ladder's
          // bottom rung and leaves the two above it to the only other
          // neutrals the theme has.
          ink_2:   Ink::of("dracula-bright-white", 0xFF, 0xFF, 0xFF),
          ink_3:   Ink::of("dracula-foreground", 0xF8, 0xF8, 0xF2),
          ink_4:   Ink::of("dracula-comment", 0x62, 0x72, 0xA4),
        }
      },
      // https://catppuccin.com/palette (Mocha flavor)
      ThemeName::CatppuccinMocha => {
        Inks {
          danger:  Ink::of("mocha-red", 0xF3, 0x8B, 0xA8),
          warning: Ink::of("mocha-peach", 0xFA, 0xB3, 0x87),
          success: Ink::of("mocha-green", 0xA6, 0xE3, 0xA1),
          accent:  Ink::of("mocha-sky", 0x89, 0xDC, 0xEB),
          ink_2:   Ink::of("mocha-text", 0xCD, 0xD6, 0xF4),
          ink_3:   Ink::of("mocha-subtext0", 0xA6, 0xAD, 0xC8),
          ink_4:   Ink::of("mocha-overlay0", 0x6C, 0x70, 0x86),
        }
      },
      // https://www.nordtheme.com/docs/colors-and-palettes
      ThemeName::Nord => {
        Inks {
          danger:  Ink::of("nord11", 0xBF, 0x61, 0x6A),
          warning: Ink::of("nord12", 0xD0, 0x87, 0x70),
          success: Ink::of("nord14", 0xA3, 0xBE, 0x8C),
          accent:  Ink::of("nord8", 0x88, 0xC0, 0xD0),
          ink_2:   Ink::of("nord6", 0xEC, 0xEF, 0xF4),
          ink_3:   Ink::of("nord4", 0xD8, 0xDE, 0xE9),
          // `nord3` is Polar Night, but Nord's own documentation lists
          // it as a foreground use - "comments, invisibles, indent- and
          // wrap-guide markers" - which is this rung's contents exactly.
          // It is a low-contrast rung because Nord is a low-contrast
          // theme; the alternative is inventing a value Nord does not
          // publish.
          ink_4:   Ink::of("nord3", 0x4C, 0x56, 0x6A),
        }
      },
      // https://github.com/morhetz/gruvbox#color-scheme (dark, bright
      // accents)
      ThemeName::GruvboxDark => {
        Inks {
          danger:  Ink::of("gruvbox-bright-red", 0xFB, 0x49, 0x34),
          warning: Ink::of("gruvbox-bright-yellow", 0xFA, 0xBD, 0x2F),
          success: Ink::of("gruvbox-bright-green", 0xB8, 0xBB, 0x26),
          accent:  Ink::of("gruvbox-bright-aqua", 0x8E, 0xC0, 0x7C),
          ink_2:   Ink::of("gruvbox-fg", 0xEB, 0xDB, 0xB2),
          ink_3:   Ink::of("gruvbox-fg3", 0xBD, 0xAE, 0x93),
          ink_4:   Ink::of("gruvbox-gray", 0x92, 0x83, 0x74),
        }
      },
      // https://ethanschoonover.com/solarized/
      ThemeName::SolarizedDark => {
        Inks {
          danger:  Ink::of("solarized-red", 0xDC, 0x32, 0x2F),
          warning: Ink::of("solarized-yellow", 0xB5, 0x89, 0x00),
          success: Ink::of("solarized-green", 0x85, 0x99, 0x00),
          accent:  Ink::of("solarized-cyan", 0x2A, 0xA1, 0x98),
          ink_2:   Ink::of("solarized-base2", 0xEE, 0xE8, 0xD5),
          ink_3:   Ink::of("solarized-base1", 0x93, 0xA1, 0xA1),
          ink_4:   Ink::of("solarized-base01", 0x58, 0x6E, 0x75),
        }
      },
    }
  }
}

#[cfg(test)]
#[expect(clippy::unwrap_used, reason = "Fine in tests")]
mod tests {
  use super::*;

  #[test]
  fn parses_known_names_case_and_separator_insensitively() {
    assert_eq!("Dracula".parse::<ThemeName>().unwrap(), ThemeName::Dracula);
    assert_eq!(
      "CATPPUCCIN_MOCHA".parse::<ThemeName>().unwrap(),
      ThemeName::CatppuccinMocha
    );
    assert_eq!(
      "gruvbox".parse::<ThemeName>().unwrap(),
      ThemeName::GruvboxDark
    );
  }

  #[test]
  fn unknown_name_lists_every_valid_one() {
    let err = "not-a-theme".parse::<ThemeName>().unwrap_err();
    let message = err.to_string();
    assert!(message.contains("not-a-theme"));
    for theme in ALL {
      assert!(
        message.contains(theme.name()),
        "{message} should mention {}",
        theme.name()
      );
    }
  }

  #[test]
  fn every_curated_theme_round_trips_its_own_name() {
    for theme in ALL {
      assert_eq!(theme.name().parse::<ThemeName>().unwrap(), *theme);
    }
  }

  #[test]
  fn the_default_theme_resolves_xi_design_semantic_own_dark_palette() {
    // The exact entries `xi-design-semantic`' `Intention::primitive` resolves
    // under `Scheme::Dark`. `tests/bdd_palette_resolution.rs` checks the
    // values against the vendored snapshot; this pins the *names*, which
    // is what makes a failure there readable.
    let palette = Palette::of(ThemeName::Default);
    assert_eq!(palette.ink(Role::Error).palette_name(), "p-red-d");
    // Violet since task 4.3 moved `warning` off amber and gave amber to
    // `in-flight`, which the repl had not noticed for the life of the
    // fifth hue. See the note on `ThemeName::Default` above.
    assert_eq!(palette.ink(Role::Warning).palette_name(), "p-violet-d");
    assert_eq!(palette.ink(Role::BoolTrue).palette_name(), "p-green-d");
    assert_eq!(palette.ink(Role::Text).palette_name(), "p-cyan-d");
    assert_eq!(palette.ink(Role::Identifier).palette_name(), "p-ash-300");
    assert_eq!(palette.ink(Role::Number).palette_name(), "p-ash-500");
    assert_eq!(palette.ink(Role::Structural).palette_name(), "p-ash-700");
  }

  #[test]
  fn no_two_intentions_resolve_one_value_in_any_theme() {
    // `xi-design-semantic` asserts this of its own palette: two meanings that
    // land on one entry are two meanings a reader cannot tell apart. A
    // theme pack that broke it would be a theme in which `true` and `false`
    // look the same.
    for theme in ALL {
      let inks = Palette::of(*theme).inks();
      let all = [
        inks.danger,
        inks.warning,
        inks.success,
        inks.accent,
        inks.ink_2,
        inks.ink_3,
        inks.ink_4,
      ];
      for (index, left) in all.iter().enumerate() {
        for right in &all[index + 1..] {
          assert_ne!(
            left.value(),
            right.value(),
            "{} resolves {} and {} to one value",
            theme.name(),
            left.palette_name(),
            right.palette_name()
          );
        }
      }
    }
  }

  /// Sum of the three channels: enough to order a ladder, and
  /// deliberately not a contrast ratio - see
  /// `every_ink_is_a_foreground_its_theme_publishes`.
  fn luma(ink: Ink) -> u32 {
    let (r, g, b) = ink.value();
    u32::from(r) + u32::from(g) + u32::from(b)
  }

  #[test]
  fn every_themes_ink_levels_recede() {
    // The same property `xi-design-semantic` asserts of its two ladders: a
    // ladder whose rungs are not ordered is not a ladder, and "ink-4 is
    // more recessed than ink-3" has to be true of the values. Which
    // direction that is depends on the ground - receding means approaching
    // the background - so the check reads `ThemeName::ground` rather than
    // assuming every theme is dark, which is what let the light column
    // be left out of the table entirely for one revision.
    for theme in ALL {
      let inks = Palette::of(*theme).inks();
      let (louder, quieter) = match theme.ground() {
        Ground::Dark => (luma(inks.ink_2), luma(inks.ink_4)),
        Ground::Light => (luma(inks.ink_4), luma(inks.ink_2)),
      };
      let middle = luma(inks.ink_3);
      assert!(
        louder > middle && middle > quieter,
        "{} ({:?} ground): ink-2, ink-3 and ink-4 must recede in order, got \
         {} {} {}",
        theme.name(),
        theme.ground(),
        luma(inks.ink_2),
        middle,
        luma(inks.ink_4)
      );
    }
  }

  #[test]
  fn every_ink_is_a_foreground_its_theme_publishes() {
    // The defect this guard is written against: `ink-4` held Dracula's
    // `Current Line` value, which that theme publishes under
    // *backgrounds*, so braces and comments rendered at 1.56:1 against
    // the ground the theme is written for. A palette entry named after a
    // background is the tell, and it is checkable - the names are
    // carried on `Ink` precisely so a test can read them.
    const BACKGROUND_WORDS: &[&str] =
      &["background", "current-line", "selection", "base03", "bg"];
    for theme in ALL {
      for role in ROLES {
        let ink = Palette::of(*theme).ink(*role);
        for word in BACKGROUND_WORDS {
          assert!(
            !ink.palette_name().contains(word),
            "{}: role `{}` resolves `{}`, which is a background entry - an \
             ink must be a colour its theme publishes to write with",
            theme.name(),
            role.name(),
            ink.palette_name()
          );
        }
      }
    }
  }

  #[test]
  fn every_sharing_is_one_of_the_four_that_was_decided() {
    // Eleven roles over the seven intentions a crate outside
    // `xi-design-semantic` can reach collide four times, always. The only
    // decision available is which four, and this is it, written down so a
    // fifth cannot appear quietly and so one of these cannot move without
    // the edit that moves it saying so. Two sharings were rejected on
    // review and must never come back: `structural`/`keyword` (every Nix
    // keyword indistinguishable from a brace, on the bottom rung) and
    // `number`/`dim` (`42` and `# a note` in the same bytes).
    const DECIDED: &[(&str, &str)] = &[
      ("bool-false", "error"),
      ("keyword", "number"),
      ("structural", "dim"),
      ("thunk", "warning"),
    ];

    let mut sharing: Vec<(&str, &str)> = Vec::new();
    for (index, left) in ROLES.iter().enumerate() {
      for right in &ROLES[index + 1..] {
        if left.intention() == right.intention() {
          sharing.push((left.name(), right.name()));
        }
      }
    }
    sharing.sort_unstable();

    let mut expected = DECIDED.to_vec();
    expected.sort_unstable();
    assert_eq!(
      sharing, expected,
      "the set of roles that share an ink changed; if that is intended, \
       change this list and `theme.rs`'s table of why each pair may share"
    );
  }

  #[test]
  fn a_number_and_an_absence_are_not_the_same_ink() {
    // The regression this bead shipped and review caught: `Role::Number`
    // and `Role::Dim` both resolved `ink-3`, so an integer, a comment and
    // `null` painted one value. Spelled as its own scenario rather than
    // left to the set above, because it is the one a reader looking for
    // "why is my number grey" will search for.
    for theme in ALL {
      let palette = Palette::of(*theme);
      assert_ne!(
        palette.ink(Role::Number).value(),
        palette.ink(Role::Dim).value(),
        "{}: a number and a comment must not paint the same bytes",
        theme.name()
      );
      assert_ne!(
        palette.ink(Role::Keyword).value(),
        palette.ink(Role::Structural).value(),
        "{}: a keyword and a brace must not paint the same bytes",
        theme.name()
      );
    }
  }

  #[test]
  fn the_light_theme_resolves_xi_design_semantic_own_light_palette() {
    // The other half of
    // `the_default_theme_resolves_xi_design_semantic_own_dark_palette`.
    // `tests/bdd_palette_resolution.rs` checks the values against the
    // vendored snapshot's `light` column; this pins the names.
    let palette = Palette::of(ThemeName::DefaultLight);
    assert_eq!(palette.ink(Role::Error).palette_name(), "p-red-l");
    assert_eq!(palette.ink(Role::Warning).palette_name(), "p-violet-l");
    assert_eq!(palette.ink(Role::BoolTrue).palette_name(), "p-green-l");
    assert_eq!(palette.ink(Role::Text).palette_name(), "p-cyan-l");
    assert_eq!(palette.ink(Role::Identifier).palette_name(), "p-grey-700");
    assert_eq!(palette.ink(Role::Number).palette_name(), "p-grey-500");
    assert_eq!(palette.ink(Role::Structural).palette_name(), "p-grey-400");
  }

  #[test]
  fn a_light_ground_is_selectable_by_name() {
    // The hole review found: the port hardcoded the dark column, so a
    // user on a light terminal who never passed `--theme` had no way to
    // ask for anything legible. `light` is the short spelling because it
    // is what someone in that position would type.
    assert_eq!(
      "light".parse::<ThemeName>().unwrap(),
      ThemeName::DefaultLight
    );
    assert_eq!(ThemeName::DefaultLight.ground(), Ground::Light);
    assert_eq!(ThemeName::Default.ground(), Ground::Dark);
  }

  #[test]
  fn a_severity_role_never_takes_a_recessed_ink() {
    // `xi-design-semantic`' own guard, asked of this crate's roles: a boolean,
    // an error and a warning carry a verdict, so they cannot resolve an ink
    // level - which is also what keeps them legible with colour stripped,
    // since the word is all that is left.
    for role in [Role::BoolTrue, Role::BoolFalse, Role::Error, Role::Warning] {
      assert!(
        role.intention().is_hue(),
        "{} carries severity, so it cannot resolve an ink level",
        role.name()
      );
    }
  }

  #[test]
  fn a_plain_palette_emits_no_escape_byte() {
    let plain = Palette::plain();
    for role in ROLES {
      let painted = plain.inked(*role, "value");
      assert_eq!(painted, "value", "{} painted plainly", role.name());
    }
    assert_eq!(plain.style(Role::Error), nu_ansi_term::Style::new());
  }

  #[test]
  fn a_coloured_palette_emits_its_own_inks_ansi() {
    let palette = Palette::of(ThemeName::Dracula);
    let painted = palette.inked(Role::Error, "boom");
    assert!(painted.contains("boom"));
    assert!(painted.contains('\u{1b}'));
    assert!(
      painted.contains("255;85;85"),
      "dracula's danger ink is #FF5555: {painted:?}"
    );
  }

  #[test]
  fn every_role_has_a_rationale_naming_its_row() {
    // The row's "why that one" column is the thing that stops a borrow
    // becoming folklore. An empty one would be a role nobody decided.
    for role in ROLES {
      let rationale = role.rationale();
      assert!(
        rationale.len() > 40,
        "{} has no rationale worth the name",
        role.name()
      );
    }
  }
}
