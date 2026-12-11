//! `xi <scope> sources status`, and the `xi home status` it backs,
//! ported across the facade.
//!
//! The second consumer port, after `xi develop status`, and it is split
//! the same three ways for the same reason:
//!
//! | part | knows | reads |
//! | ---- | ----- | ----- |
//! | [`Observed`] | what happened | the state dir, the git refs, the store, systemd |
//! | [`view`] | how the facts compose into a record | nothing at all |
//! | the caller | that bytes land somewhere | the [`Sink`](crate::sink::Sink) it was handed |
//!
//! # Why every row is present, even when the fact is not
//!
//! `xi-output-state`'s "A missing optional fact is rendered absent"
//! scenario says the row stays and is marked absent, "rather than the
//! row being omitted", because a dropped row and an unsupported one are
//! indistinguishable to a reader who does not know the schema. The
//! replaced code emitted the seven sources rows only in the `Ready` /
//! `Pending` / `Degraded` arms, so an unadopted scope printed four rows
//! and an adopted one printed eleven, and nothing said which of the
//! seven were missing versus unsupported. [`view`] emits the same
//! fifteen labels every time and fills the ones it has no fact for with
//! [`Value::Absent`], each carrying *why*.
//!
//! # Why the warning is a note and not a value
//!
//! The same spec's "A finding is not wrapped into a value" scenario
//! records the defect this port removes: `xi home status` emitted the
//! home-manager overlap warning as a single 138-column value hanging off
//! the `system deployment` row. A finding about the scope is not an
//! attribute of the scope, so it moves to [`Report::noting`], which every
//! renderer is free to wrap to the measure.
//!
//! # Why `sync: available (… `xi … sources sync` to apply)` is gone
//!
//! It was a remedy inside a value. "A remedy belongs to the finding, not
//! to the row" makes it a [`Remedy`], which also means
//! [`Remedies`](xi_view::Remedies) deduplicates it rather than this
//! module having to.

use xi_view::{
  Absence,
  Block,
  KeyVal,
  Note,
  Outcome,
  PathRef,
  Remedy,
  Report,
  Subject,
  SubjectKind,
  Value,
  View,
  ViewName,
};

/// Everything one `xi <scope> sources status` invocation found out.
///
/// A plain value with no behaviour, so a test can write down a situation
/// that would need an adopted remote, a populated state dir and a
/// running gitops daemon to occur for real.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observed {
  /// `xi`'s own version and revision, as one already-spelled string.
  pub version:            String,
  /// The scope's name, as the operator spells it on `--scope`.
  pub scope:              String,
  /// How far the scope reaches, in words.
  pub reach:              String,
  /// The detected system mechanism's label.
  pub deployment:         String,
  /// How configuration arrives.
  pub delivery:           Delivery,
  /// The remote, when it is a path xi reads straight off disk.
  pub local_path:         Option<String>,
  /// The operator's editable clone, when one is recorded.
  pub workdir:            Option<String>,
  /// The home-manager activation overlap, when this scope has one.
  pub overlap:            Option<String>,
  /// Whether a configured `require-signed = true` has no enforcing path.
  ///
  /// Decided by [`ResolvedSources::signing_unenforced`], not here: the
  /// view only says it, so the status report and `xi doctor` cannot
  /// disagree about what counts as unenforced.
  ///
  /// [`ResolvedSources::signing_unenforced`]: super::config::ResolvedSources::signing_unenforced
  pub signing_unenforced: bool,
  /// What the sources repo is doing.
  pub sources:            Sources,
}

/// How configuration reaches this scope.
///
/// Named for the fact rather than for the row it prints under:
/// `xi_core::sources::config::SyncMode` already owns that name for a
/// different concept - the sources-dir-to-working-dir conflict policy
/// (`prompt` / `auto-copy` / `never`), which is a public `.xi.toml` key.
/// Two types called `SyncMode` under `xi_core::sources` would be one
/// name for two vocabularies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Delivery {
  /// A gitops daemon is pulling.
  Pull,
  /// No daemon is pulling, and why there is none to ask about.
  Manual {
    /// The reason, in words.
    why: String,
  },
}

/// What the sources repo for this scope is doing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sources {
  /// A sources repo is adopted, in one of three states.
  Adopted(Box<Adopted>),
  /// None is adopted for this scope.
  Missing,
}

/// An adopted sources repo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adopted {
  /// Its state, spelled for an operator rather than as a variant name.
  pub state:           String,
  /// What that state means for the scope.
  pub outcome:         Outcome,
  /// The degradation reason, when the state is degraded.
  pub reason:          Option<String>,
  /// Where it is cloned from, when a remote URL has been recorded.
  ///
  /// `None` rather than an empty string: a scope can reach `Pending`
  /// with no `remote-url` state file yet, and rendering that as
  /// `remote: ` is the dangling separator "An absent description is not
  /// a dangling separator" forbids.
  pub remote:          Option<String>,
  /// HEAD of the sources dir.
  pub head:            Option<String>,
  /// The generation the last successful switch produced.
  pub generation:      Option<Generation>,
  /// The closure behind that generation.
  pub closure:         Option<Closure>,
  /// What triggered the last activation, local or remote.
  pub applied_via:     Option<String>,
  /// When it ran.
  pub applied_at:      Option<String>,
  /// Which trigger wrote it: local, daemon or push.
  pub applied_origin:  Option<String>,
  /// The role the inventory recorded for this host.
  pub inventory_role:  Option<String>,
  /// Whether `xi <scope> sources sync` has work to do.
  pub sync_available:  bool,
  /// The scope's name, for the sync remedy's command.
  pub sync_scope_verb: String,
}

/// The generation produced by the most recent successful switch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Generation {
  /// Its store path.
  pub path:  String,
  /// Whether it was built from a dirty source tree.
  pub dirty: bool,
}

/// The closure behind the active generation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Closure {
  /// Its size, in bytes.
  ///
  /// This was `size: String`, "already spelled for a human", and the
  /// speller was `ClosureStats::human_size` one module over: a 1024
  /// ladder in a consumer crate, one of three such ladders in three
  /// crates. Bytes cross the seam now and
  /// [`ByteSize::spelled`](xi_view::ByteSize::spelled) picks the rung,
  /// so this scope's closure and a generation's closure cannot be
  /// spelled two ways.
  pub size_bytes: u64,
  /// How many store paths it spans.
  pub paths:      u64,
}

/// The reason attached to every row an adopted sources repo would have
/// supplied.
const NO_SOURCES: &str = "no sources repo is adopted for this scope";

/// The reason attached to both closure rows when nothing has been
/// switched to.
///
/// A constant because there are two rows now and a sentence typed twice
/// is a sentence that gets corrected once.
const CLOSURE_UNMEASURED: &str =
  "nothing has been switched to yet, so no closure was measured";

/// Build the `status.report` view for `observed`.
///
/// Pure: same value in, same bytes out, on any machine, with no terminal
/// attached and no variable set.
#[must_use]
pub fn view(observed: &Observed) -> View {
  View::report(ViewName::StatusReport, report(observed))
}

/// The record for one scope.
fn report(observed: &Observed) -> Report {
  let mut report = Report::new()
    .about(Subject::new(SubjectKind::Scope, observed.scope.clone()))
    .with(Block::KeyVal(rows(observed)));

  // A finding about the scope is not an attribute of the scope. This is
  // the 138-column value the spec names, moved out of the value column.
  if let Some(overlap) = &observed.overlap {
    report = report.noting(Note::new(Outcome::Warn, overlap.clone()));
  }

  // SS-002 (xi-signed-sources): a security control that reports as
  // configured and gates nothing is worse than an absent one, because it
  // is budgeted for. This note sits by the `sync mode: manual` row that
  // causes it, which is where an operator wondering about it will look.
  if observed.signing_unenforced {
    report = report.noting(Note::new(
      Outcome::Warn,
      format!(
        "require-signed = true is not enforced: the gitops daemon is not \
         running, and a manual push or switch only warns about an \
         unverifiable tip during the migration window (xi {} makes it a \
         refusal)",
        super::signing_gate::SIGNED_SOURCES_ERROR_RELEASE
      ),
    ));
  }

  match &observed.sources {
    Sources::Missing => {
      report = report.remedying(Remedy::always(
        format!("xi deploy --scope {} --adopt <remote-url>", observed.scope),
        "adopt a config remote for this scope",
      ));
    },
    Sources::Adopted(adopted) => {
      if let Some(reason) = &adopted.reason {
        report = report.noting(Note::new(
          Outcome::Warn,
          format!("the sources repo is degraded: {reason}"),
        ));
      }
      if adopted.sync_available {
        report = report.remedying(Remedy::always(
          format!("xi {} sources sync", adopted.sync_scope_verb),
          "apply the commits the sources dir is ahead by",
        ));
      }
    },
  }
  report
}

/// The fifteen rows, in a fixed order, in one block.
///
/// One `KeyVal` rather than a record block plus an indented sources
/// block: a `KeyVal` computes its column from *its own* rows, so two
/// blocks is the only way to end up with two label columns again.
fn rows(observed: &Observed) -> KeyVal {
  let adopted = match &observed.sources {
    Sources::Adopted(adopted) => Some(adopted.as_ref()),
    Sources::Missing => None,
  };

  KeyVal::new()
    .with("version", Value::text(observed.version.clone()))
    .with(
      "scope",
      Value::text(format!("{} ({})", observed.scope, observed.reach)),
    )
    .with(
      "system deployment",
      Value::text(observed.deployment.clone()),
    )
    .with("sync mode", delivery(&observed.delivery))
    .with(
      "sources origin",
      optional(
        observed
          .local_path
          .clone()
          .map(|p| Value::Path(PathRef::worktree(p))),
        "this scope's remote is not a local path",
      ),
    )
    .with(
      "working dir",
      optional(
        observed
          .workdir
          .clone()
          .map(|p| Value::Path(PathRef::worktree(p))),
        "no editable checkout is recorded for this scope",
      ),
    )
    .with("sources", sources_state(&observed.sources))
    .with(
      "remote",
      optional(
        adopted.and_then(|a| a.remote.clone()).map(Value::text),
        "no remote URL has been recorded for this scope",
      ),
    )
    .with(
      "sources head",
      optional(
        adopted.and_then(|a| a.head.clone()).map(Value::text),
        NO_SOURCES,
      ),
    )
    .with(
      "active generation",
      optional(
        adopted.and_then(|a| a.generation.as_ref()).map(generation),
        NO_SOURCES,
      ),
    )
    // Two rows and not one, which is what retiring the third byte
    // formatter cost and is worth the cost. It was ONE row reading
    // `21.6 GiB across 8431 paths`, composed here with `format!` out of
    // a pre-spelled size and a count - so this file owned the word
    // "across", and the module that handed it the size owned the rung.
    // A size is `Value::Size` and a count is `Value::Count`, each of
    // which has a row of its own that inks it, and neither fits in the
    // other's.
    //
    // The absence reason repeats across the pair, which is the right
    // answer rather than a compromise: both facts are missing, both for
    // the same reason, and every other row here already states its own
    // reason rather than sharing one.
    .with(
      "closure",
      optional(
        adopted
          .and_then(|a| a.closure.as_ref())
          .map(|c| Value::Size(c.size_bytes)),
        CLOSURE_UNMEASURED,
      ),
    )
    .with(
      "closure paths",
      optional(
        adopted.and_then(|a| a.closure.as_ref()).map(|c| {
          Value::Count {
            n:    c.paths,
            unit: "paths".to_owned(),
          }
        }),
        CLOSURE_UNMEASURED,
      ),
    )
    .with(
      "applied via",
      optional(adopted.and_then(applied_via), NO_SOURCES),
    )
    .with(
      "applied origin",
      optional(
        adopted
          .and_then(|a| a.applied_origin.clone())
          .map(Value::text),
        NO_SOURCES,
      ),
    )
    .with(
      "inventory role",
      optional(
        adopted
          .and_then(|a| a.inventory_role.clone())
          .map(Value::text),
        "this host has no recorded inventory role",
      ),
    )
    .with(
      "sync",
      adopted.map_or_else(
        || absent(NO_SOURCES),
        |a| {
          if a.sync_available {
            // The *fact*, with its severity. The command that acts on it
            // is a remedy, printed once, not spliced in here.
            Value::State {
              outcome: Outcome::Warn,
              text:    "available; the sources dir is ahead".to_owned(),
            }
          } else {
            Value::text("up to date")
          }
        },
      ),
    )
}

/// How configuration arrives, as a severity-carrying value.
fn delivery(delivery: &Delivery) -> Value {
  match delivery {
    Delivery::Pull => {
      Value::State {
        outcome: Outcome::Ok,
        text:    "pull (the gitops daemon is active)".to_owned(),
      }
    },
    Delivery::Manual { why } => Value::text(format!("manual ({why})")),
  }
}

/// The sources state as a severity-carrying value, or a stated absence.
fn sources_state(sources: &Sources) -> Value {
  match sources {
    Sources::Missing => absent("not configured for this scope"),
    Sources::Adopted(adopted) => {
      Value::State {
        outcome: adopted.outcome,
        text:    adopted.state.clone(),
      }
    },
  }
}

/// The active generation, carrying the dirty marker as a severity rather
/// than as a parenthesised suffix a reader has to know to look for.
fn generation(generation: &Generation) -> Value {
  if generation.dirty {
    return Value::State {
      outcome: Outcome::Warn,
      text:    format!("{} (built from a dirty source tree)", generation.path),
    };
  }
  Value::Path(PathRef::store(generation.path.clone()))
}

/// `applied via`, with its timestamp when there is one.
fn applied_via(adopted: &Adopted) -> Option<Value> {
  let via = adopted.applied_via.as_ref()?;
  Some(Value::text(
    adopted
      .applied_at
      .as_ref()
      .map_or_else(|| via.clone(), |at| format!("{via} ({at})")),
  ))
}

/// A stated absence.
fn absent(because: &str) -> Value {
  Value::Absent(Absence::new(because))
}

/// `value`, or an absence carrying `because`.
fn optional(value: Option<Value>, because: &str) -> Value {
  value.unwrap_or_else(|| absent(because))
}
