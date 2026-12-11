//! The one place xi asks a human a question.
//!
//! Task 14.6 of `xi-output-design-system`. Seven crates each called
//! `inquire` at the point of decision, so seven crates each chose their
//! own glyphs, their own colours, their own default and - worse - their
//! own answer to "what happens when nobody is there". A prompt picks
//! glyphs, colours and a layout exactly as a report does, which makes it a
//! UI surface; a UI surface drawn at eleven call sites is eleven surfaces.
//!
//! The spec scenario this serves is "A prompt is a UI surface like any
//! other" in `specs/xi-output-architecture/spec.md`: the consumer asks for
//! a decision and receives an answer, rather than calling a prompt library
//! itself. The end state puts that request/answer pair behind `xi-view`.
//! It cannot live there yet - `xi-view` has zero dependencies in both
//! manifest tables, pinned by its own manifest-discipline test, and
//! `inquire` is a dependency - so the intermediate home is here, in the
//! crate all seven consumers already depend on. After this module exists,
//! `inquire` is named by exactly one manifest in the workspace, which is
//! what `crates/xi-core/tests/bdd_prompt_surface.rs` pins.
//!
//! # The policy, said once
//!
//! [`route`] is the whole decision, and it is a pure function of two bools
//! so that it can be tested without a terminal:
//!
//! | assumed yes | interactive | route                 |
//! |-------------|-------------|-----------------------|
//! | yes         | either      | [`Route::AssumedYes`] |
//! | no          | yes         | [`Route::Ask`]        |
//! | no          | no          | [`Route::NoOneToAsk`] |
//!
//! "assumed yes" is whatever flag the command already had: `--force`,
//! `--force-working-dir`, `XI_NO_CONFIRM`, or the inverse of `--ask` on
//! the commands that only prompt when asked to. The two failures this
//! table exists to prevent are prompting inside a script and assuming yes
//! in front of an operator, and the table has a cell for neither.
//!
//! [`Route::NoOneToAsk`] is never silently a yes. It comes back as
//! [`Answer::Unattended`], and every caller turns it into a refusal that
//! says the question could not be asked. The refusal deliberately does not
//! name a flag: at six of the ten call sites the question exists only
//! because `--ask` was passed, so the remedy there is to drop a flag
//! rather than to add one.
//!
//! # Who counts as "there"
//!
//! Not `io::stdin().is_terminal()`. The prompt is drawn by `inquire`,
//! whose backend (`crossterm`) reads the keyboard from stdin *when stdin
//! is a terminal* and from `/dev/tty` when it is not. An operator sitting
//! at a terminal who redirects stdin - a `while read host; do xi deploy
//! "$host"; done < hosts.txt` loop, a `just` recipe, `xargs`, `find
//! -exec` - can still answer, and was still asked before these call sites
//! were lifted here. [`attended`] samples the same two places the prompt
//! draws on, so moving the prompt did not take the question away from
//! them. [`someone_is_there`] is that rule as a pure function, so it can
//! be checked without either.
//!
//! # Why `interactive` is a parameter
//!
//! [`Confirmation::ask`] reads the terminal; [`Confirmation::ask_with`]
//! takes the answer to "is anyone there" as an argument. The split is not
//! ceremony: a test binary's stdin is a terminal under `cargo test` and is
//! not under `cargo nextest`, so a policy test that sampled the ambient
//! process would pass in one runner and draw a real prompt in the other.
//! The seam is what lets the non-interactive policy be tested at all.

use std::io::{self, IsTerminal};

use color_eyre::{Result, eyre::eyre};
use tracing::debug;

/// The reason [`Route::NoOneToAsk`] gives.
///
/// One string, so callers, messages and tests agree on it without copying
/// it between them.
pub const NO_TERMINAL: &str = "no terminal attached";

/// What a confirmation came back with.
///
/// Three outcomes, not two: "nobody was there to ask" is a distinct answer
/// from "they said no", because the remedies differ - one is a flag, the
/// other is a decision - and because a boolean would have to fold one into
/// the other, which is how a script ends up silently assuming yes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
  /// The operator said yes, or a flag said it for them.
  Yes,
  /// The operator said no.
  No,
  /// Nobody could be asked. The string says why: no terminal attached, or
  /// the prompt itself could not be drawn (a closed stdin, an interrupt).
  Unattended(String),
}

impl Answer {
  /// Whether this answer lets the caller proceed.
  ///
  /// [`Answer::Unattended`] is not a yes, which is the entire point of it
  /// being a separate variant rather than an error nobody handles.
  #[must_use]
  pub const fn is_yes(&self) -> bool {
    matches!(*self, Self::Yes)
  }
}

/// Where a confirmation goes before a single glyph is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
  /// A flag already answered it. Nothing is drawn.
  AssumedYes,
  /// There is an operator at a terminal. Draw the prompt.
  Ask,
  /// There is no terminal, so there is nobody to ask.
  NoOneToAsk,
}

/// The confirmation policy, as a pure function.
///
/// Separated from [`Confirmation::ask`] so the policy is testable with no
/// terminal, no `inquire` and no process state - which is most of the
/// reason for having one confirmation function at all.
#[must_use]
pub const fn route(assumed_yes: bool, interactive: bool) -> Route {
  if assumed_yes {
    Route::AssumedYes
  } else if interactive {
    Route::Ask
  } else {
    Route::NoOneToAsk
  }
}

/// A yes/no question, and the flag that may have answered it already.
///
/// Built by the consumer, answered here. The consumer never names a prompt
/// library, never picks a glyph and never picks a colour.
#[derive(Debug, Clone)]
pub struct Confirmation {
  question:    String,
  default_yes: bool,
  assumed_yes: bool,
}

impl Confirmation {
  /// A question whose highlighted default is no, and which is always
  /// asked unless a flag says otherwise.
  ///
  /// Defaulting to no is the convention every call site this module
  /// replaced already used: the dangerous answer is never the one a stray
  /// return key gives.
  #[must_use]
  pub fn new(question: impl Into<String>) -> Self {
    Self {
      question:    question.into(),
      default_yes: false,
      assumed_yes: false,
    }
  }

  /// Make the highlighted default yes rather than no.
  ///
  /// No current caller wants this. It exists so that a caller who does has
  /// no excuse to reach for `inquire` directly.
  #[must_use]
  pub const fn default_yes(mut self) -> Self {
    self.default_yes = true;
    self
  }

  /// Record that a flag has already answered this question with yes.
  ///
  /// Pass `--force`, `XI_NO_CONFIRM`, or `!args.ask` for the commands that
  /// only prompt on request. The naming is deliberate: the flag supplies
  /// the answer, it does not suppress the question.
  #[must_use]
  pub const fn assume_yes_when(mut self, assumed: bool) -> Self {
    self.assumed_yes = assumed;
    self
  }

  /// The question, as the operator would read it.
  #[must_use]
  pub fn question(&self) -> &str {
    &self.question
  }

  /// Ask, honouring [`route`], with the terminal read from the process.
  ///
  /// This is the one confirmation function: the only path in the
  /// workspace that reaches a yes/no prompt. "Is anyone there" is
  /// [`attended`], which is not `stdin().is_terminal()`; see the module
  /// header for why that difference is load-bearing.
  #[must_use]
  pub fn ask(&self) -> Answer {
    self.ask_with(attended())
  }

  /// Ask, told rather than sampling whether anyone is there.
  ///
  /// For callers that already know - and for the policy tests, which must
  /// not depend on how the test runner wires stdin.
  #[must_use]
  pub fn ask_with(&self, interactive: bool) -> Answer {
    match route(self.assumed_yes, interactive) {
      Route::AssumedYes => {
        debug!(question = %self.question, "confirmation answered by a flag");
        Answer::Yes
      },
      Route::NoOneToAsk => {
        debug!(question = %self.question, "no terminal to confirm on");
        Answer::Unattended(NO_TERMINAL.to_owned())
      },
      Route::Ask => draw(&self.question, self.default_yes),
    }
  }

  /// Ask, and turn anything but a yes into an error.
  ///
  /// `refusal` is what the caller wants said when the operator declines.
  /// The unattended case adds the fact that nobody was asked, because a
  /// run inside a script that reports "user rejected" is a lie.
  ///
  /// # Errors
  ///
  /// Returns `refusal` when the operator says no, and `refusal` plus the
  /// question and the reason when there was no terminal to ask on.
  pub fn ask_or_refuse(&self, refusal: &str) -> Result<()> {
    self.settle(self.ask(), refusal)
  }

  /// Phrase an [`Answer`] as a result. Pure, so the wording is testable.
  fn settle(&self, answer: Answer, refusal: &str) -> Result<()> {
    match answer {
      Answer::Yes => Ok(()),
      Answer::No => Err(eyre!("{refusal}")),
      Answer::Unattended(why) => {
        Err(eyre!(
          "{refusal}: \"{}\" could not be asked ({why}); rerun on a terminal, \
           or re-invoke it with the question already answered",
          self.question
        ))
      },
    }
  }
}

/// Whether a human could answer, sampled where the prompt draws.
///
/// Two places, because the prompt backend reads from two: stdin when it is
/// a terminal, and the controlling terminal when it is not. Sampling only
/// the first refuses an operator who is sitting at a terminal with stdin
/// redirected, and refuses them with a message saying no terminal is
/// attached - which they can see is false.
#[must_use]
pub fn attended() -> bool {
  someone_is_there(stdin_is_terminal(), controlling_terminal())
}

/// Is this process's stdin a terminal?
///
/// A named function rather than an inline `io::stdin().is_terminal()` so
/// that the one sample is greppable: a second one anywhere in this module
/// is a call site deciding for itself again, which is what
/// `bdd_prompt_surface.rs` fails the build over.
fn stdin_is_terminal() -> bool {
  io::stdin().is_terminal()
}

/// The "is anyone there" rule, as a pure function.
///
/// Separated from [`attended`] for the reason [`route`] is separated from
/// [`Confirmation::ask`]: the rule is then checkable without a process.
#[must_use]
pub const fn someone_is_there(
  stdin_is_terminal: bool,
  controlling_terminal: bool,
) -> bool {
  stdin_is_terminal || controlling_terminal
}

/// Can this process open its controlling terminal?
///
/// `/dev/tty` is the terminal the process is attached to whatever stdin
/// points at, and opening it fails (`ENXIO`) when there is none - inside a
/// systemd unit, a CI runner, a `setsid` child. This is the question
/// `crossterm` asks when it falls back off a redirected stdin, asked the
/// same way it asks it.
#[cfg(unix)]
fn controlling_terminal() -> bool {
  std::fs::File::open("/dev/tty").is_ok()
}

/// Nothing to fall back to off unix, so stdin is the only place to look.
#[cfg(not(unix))]
const fn controlling_terminal() -> bool {
  false
}

/// Draw the prompt. The only `inquire::Confirm` in the workspace.
fn draw(question: &str, default_yes: bool) -> Answer {
  match inquire::Confirm::new(question)
    .with_default(default_yes)
    .prompt()
  {
    Ok(true) => Answer::Yes,
    Ok(false) => Answer::No,
    Err(err) => Answer::Unattended(err.to_string()),
  }
}

/// Read a secret the operator types, with no echo.
///
/// Not a confirmation: a password and a token cannot be squeezed through a
/// boolean, so they get their own entry point rather than a lie. They live
/// beside it for the same reason - a masked field is a UI surface too, and
/// keeping it here is what lets `inquire` appear in exactly one manifest.
///
/// Callers with a non-interactive route to the same secret (an environment
/// variable, a token file, a password cache) must still check it first:
/// this refuses rather than blocking when there is no terminal, but the
/// better message is the one that names the variable.
///
/// # Errors
///
/// Returns an error when there is no terminal attached, and when the
/// prompt cannot be drawn or is interrupted.
pub fn secret(question: &str) -> Result<String> {
  secret_with(question, attended())
}

/// [`secret`], told rather than sampling whether anyone is there.
fn secret_with(question: &str, interactive: bool) -> Result<String> {
  if !interactive {
    return Err(eyre!("{NO_TERMINAL} to read \"{question}\" from"));
  }

  inquire::Password::new(question)
    .without_confirmation()
    .prompt()
    .map_err(|err| eyre!("failed to read \"{question}\": {err}"))
}

#[cfg(test)]
#[expect(clippy::unwrap_used, clippy::panic, reason = "Fine in tests")]
mod tests {
  use super::*;

  // -- Requirement: the policy is one table, checked without a terminal --

  /// Scenario: a flag that answers the question is never second-guessed.
  #[test]
  fn an_assumed_yes_is_taken_whether_or_not_a_terminal_is_attached() {
    // GIVEN a confirmation a flag has already answered
    // WHEN it is routed, both interactively and not
    // THEN neither draws a prompt
    assert_eq!(route(true, true), Route::AssumedYes);
    assert_eq!(route(true, false), Route::AssumedYes);
  }

  /// Scenario: an operator at a terminal is asked.
  #[test]
  fn an_unanswered_question_at_a_terminal_is_drawn() {
    // GIVEN no flag, and a terminal
    // WHEN it is routed
    // THEN the prompt is drawn
    assert_eq!(route(false, true), Route::Ask);
  }

  /// Scenario: a script is never prompted at, and never assumed yes.
  ///
  /// This is the regression that matters most, and both ways of getting
  /// it wrong are serious: blocking on a prompt inside a script hangs a
  /// pipeline, and assuming yes applies a config nobody approved.
  #[test]
  fn an_unanswered_question_with_no_terminal_is_neither_asked_nor_assumed() {
    // GIVEN no flag, and no terminal
    // WHEN it is routed
    // THEN there is nobody to ask, which is neither a prompt nor a yes
    assert_eq!(route(false, false), Route::NoOneToAsk);
    assert_ne!(route(false, false), Route::AssumedYes);
    assert_ne!(route(false, false), Route::Ask);
  }

  /// Scenario: the unattended answer does not let the caller proceed.
  #[test]
  fn an_unattended_answer_is_not_a_yes() {
    // GIVEN each answer
    // WHEN the caller asks whether it may proceed
    // THEN only an explicit yes says so
    assert!(Answer::Yes.is_yes());
    assert!(!Answer::No.is_yes());
    assert!(!Answer::Unattended(NO_TERMINAL.to_owned()).is_yes());
  }

  /// Scenario: a flagged confirmation never reaches the terminal.
  ///
  /// Goes through [`Confirmation::ask_with`] rather than [`route`], so it
  /// covers the wiring as well as the table - including the interactive
  /// case, where a flag still answers without anything being drawn.
  #[test]
  fn a_flagged_confirmation_answers_yes_without_drawing() {
    // GIVEN a confirmation a flag has answered
    let confirmation =
      Confirmation::new("Apply the config?").assume_yes_when(true);

    // WHEN it is asked, with and without a terminal
    // THEN the answer is yes both times, and nothing was drawn
    assert_eq!(confirmation.ask_with(true), Answer::Yes);
    assert_eq!(confirmation.ask_with(false), Answer::Yes);
  }

  /// Scenario: an unflagged confirmation with no terminal is unattended.
  #[test]
  fn an_unflagged_confirmation_with_no_terminal_answers_unattended() {
    // GIVEN a confirmation no flag has answered
    let confirmation = Confirmation::new("Apply the config?");

    // WHEN it is asked with nobody there
    let answer = confirmation.ask_with(false);

    // THEN it says so, rather than yes or no
    assert_eq!(answer, Answer::Unattended(NO_TERMINAL.to_owned()));
    assert!(!answer.is_yes());
  }

  /// Scenario: a flagged confirmation proceeds without a refusal.
  #[test]
  fn ask_or_refuse_lets_a_flagged_confirmation_through() {
    // GIVEN a confirmation a flag has answered
    let allowed = Confirmation::new("Proceed?").assume_yes_when(true);

    // WHEN it is asked with a refusal to hand
    // THEN it proceeds and the refusal is never raised
    assert!(allowed.ask_or_refuse("User rejected the plan").is_ok());
  }

  /// Scenario: a decline carries the caller's own words, unadorned.
  #[test]
  fn a_decline_is_reported_in_the_callers_words() {
    // GIVEN a confirmation and the caller's refusal
    let confirmation = Confirmation::new("Apply the config?");

    // WHEN the operator says no
    let outcome = confirmation
      .settle(Answer::No, "User rejected the new config")
      .unwrap_err()
      .to_string();

    // THEN that is the whole message
    assert_eq!(outcome, "User rejected the new config");
  }

  /// Scenario: an empty room is not reported as a rejection.
  ///
  /// "User rejected the new config" inside a CI job names a user who was
  /// never there. The unattended wording has to name the absence and the
  /// way out of it.
  #[test]
  fn an_unattended_confirmation_says_nobody_was_asked() {
    // GIVEN a confirmation nobody could answer
    let confirmation = Confirmation::new("Apply the config?");
    let answer = confirmation.ask_with(false);

    // WHEN it is phrased for the operator
    let message = confirmation
      .settle(answer, "User rejected the new config")
      .unwrap_err()
      .to_string();

    // THEN it names the refusal, the question, and the absence
    assert!(
      message.contains("User rejected the new config"),
      "the caller's refusal is kept: {message}"
    );
    assert!(
      message.contains(NO_TERMINAL),
      "the message says nobody was asked: {message}"
    );
    assert!(
      message.contains("Apply the config?"),
      "the message names the question: {message}"
    );
  }

  /// Scenario: a secret is never read from a process with no terminal.
  #[test]
  fn a_secret_refuses_when_there_is_no_terminal_to_type_into() {
    // GIVEN no terminal
    // WHEN a secret is requested
    let outcome = secret_with("[sudo] password for example:", false);

    // THEN it refuses instead of blocking on a prompt nobody can answer
    let Err(report) = outcome else {
      panic!("a secret must not be readable without a terminal")
    };
    let message = report.to_string();
    assert!(message.contains(NO_TERMINAL), "{message}");
    assert!(
      message.contains("[sudo] password for example:"),
      "{message}"
    );
  }

  /// Scenario: a confirmation keeps the question it was given.
  #[test]
  fn a_confirmation_carries_its_question_verbatim() {
    // GIVEN a question with interpolated state
    let confirmation = Confirmation::new("Roll back to generation 42?");

    // WHEN it is read back
    // THEN it is unchanged
    assert_eq!(confirmation.question(), "Roll back to generation 42?");
  }

  //- Requirement: "is anyone there" is asked where the prompt draws --

  /// Scenario: an operator at a terminal who redirected stdin is asked.
  ///
  /// The regression this pins: `inquire`'s backend falls back to
  /// `/dev/tty` when stdin is not a terminal, so every one of these call
  /// sites drew a prompt for an operator running `xi` inside a `while
  /// read` loop, a recipe or `xargs`. Sampling stdin alone turns that
  /// into a refusal that tells them no terminal is attached while they
  /// are looking at one.
  #[test]
  fn stdin_redirected_in_front_of_a_terminal_is_still_somebody() {
    // GIVEN stdin is not a terminal, but a controlling terminal is open
    // WHEN the rule is applied
    // THEN somebody is there, and the question is asked rather than refused
    assert!(someone_is_there(false, true));
    assert_eq!(route(false, someone_is_there(false, true)), Route::Ask);
  }

  /// Scenario: a terminal on stdin is enough on its own.
  #[test]
  fn a_terminal_on_stdin_is_enough_on_its_own() {
    // GIVEN a terminal on stdin
    // WHEN the rule is applied
    // THEN somebody is there, whether or not /dev/tty could be opened
    assert!(someone_is_there(true, false));
    assert!(someone_is_there(true, true));
  }

  /// Scenario: neither place means nobody, which is the unattended route.
  #[test]
  fn neither_stdin_nor_a_controlling_terminal_is_nobody() {
    // GIVEN a systemd unit or a CI runner: no terminal in either place
    // WHEN the rule is applied
    // THEN there is nobody, and the route is neither a prompt nor a yes
    assert!(!someone_is_there(false, false));
    assert_eq!(
      route(false, someone_is_there(false, false)),
      Route::NoOneToAsk
    );
  }

  /// Scenario: the sampler is the rule applied to both real sources.
  ///
  /// Pins the wiring rather than the environment: the assertion holds in
  /// a terminal, in a pipeline and inside a unit, and it is false for any
  /// sampler that consults only one of the two places.
  #[test]
  fn the_sampler_is_the_rule_over_both_sources() {
    // GIVEN whatever terminal this test process has, or has not
    let on_a_terminal = stdin_is_terminal();
    let has_controlling_terminal = controlling_terminal();

    // WHEN the ambient sampler runs
    // THEN it agrees with the rule over both sources
    assert_eq!(
      attended(),
      someone_is_there(on_a_terminal, has_controlling_terminal)
    );
  }

  /// Scenario: the highlighted default is no unless asked otherwise.
  #[test]
  fn the_highlighted_default_is_no_by_default() {
    // GIVEN a plain confirmation
    let plain = Confirmation::new("Apply the config?");

    // WHEN its default is read
    // THEN it is no
    assert!(!plain.default_yes);

    // WHEN a caller opts into a yes default
    // THEN that is what it carries
    assert!(
      Confirmation::new("Apply the config?")
        .default_yes()
        .default_yes
    );
  }
}
