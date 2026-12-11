//! v3 CQRS request handlers.
//!
//! Owns the v3 request/response path: envelopes carrying a `"v":3`
//! discriminator route through here from `daemon::server::handle_connection`.
//!
//! Contracts:
//! - Queries never block on work. They read `ServerState` fields directly; no
//!   channel round-trip.
//! - Every command reply carries an existing or newly-allocated `JobId` via
//!   [`CommandReply::Accepted`]. `EvalDevshell` attaches through
//!   [`JobRegistry`] so N concurrent identical commands observe one job.
//! - Malformed dispatch produces [`Reply::Error`], never a panic.

use std::{
  collections::BTreeMap,
  sync::{Arc, OnceLock},
};

use nix_command::{CommandKind, NixCommand};
use serde_json::json;

use super::{
  job_registry::{
    Attached,
    IdempotencyKey as RegistryKey,
    JobEntry,
    JobId,
    JobKind,
    JobRegistry,
    JobStatus,
  },
  protocol::DaemonState,
  protocol_v3::{
    Availability,
    Command,
    CommandReply,
    DocResult,
    Envelope,
    ExprEvalResult,
    FLAKE_SCOPE_EXPR,
    IdempotencyKey,
    Payload,
    Query,
    QueryReply,
    Reply,
  },
  server::ServerState,
};

/// Process-wide job registry. One per daemon process; each daemon invocation
/// starts fresh (registry is intentionally in-memory per the design's Risks
/// section).
fn registry() -> &'static JobRegistry {
  static R: OnceLock<JobRegistry> = OnceLock::new();
  R.get_or_init(JobRegistry::new)
}

/// Handle a decoded v3 envelope end to end, returning the reply envelope the
/// caller should write back on the wire.
///
/// The `id` on the reply mirrors the request `id` so clients can multiplex.
#[must_use]
pub fn handle_envelope(
  request: Envelope,
  state: &Arc<ServerState>,
) -> Envelope {
  let reply_id = request.id.clone();
  let reply = match request.payload {
    Payload::Query(q) => Reply::Query(handle_query(q, state)),
    Payload::Command(c) => Reply::Command(handle_command(&c)),
    Payload::Subscribe(_) => Reply::SubscribeAck { from_seq: 0 },
    Payload::Reply(_) | Payload::Event(_) => {
      Reply::Error {
        message: "server received a reply/event envelope; ignoring".into(),
      }
    },
  };
  Envelope::new(reply_id, Payload::Reply(reply))
}

/// Sentinel job id returned by [`Query::Devshell`] when a fresh eval is in
/// flight. The registry-side id lands with the work-executor integration; for
/// now this is a stable placeholder any subscriber can `Query::GetJob` for
/// and get `Missing`, which is a legal `Availability`.
const CURRENT_EVAL_JOB_ID: &str = "current-eval";

/// Answer a v3 [`Query`] by reading directly from `ServerState`.
#[must_use]
fn handle_query(query: Query, state: &ServerState) -> QueryReply {
  match query {
    Query::Status => {
      QueryReply::Status(Availability::Ready {
        value: status_value(state),
      })
    },
    Query::HeartBeat => QueryReply::HeartBeat,
    Query::StateCatalog => {
      QueryReply::StateCatalog(Availability::Ready {
        value: catalog_value(),
      })
    },
    Query::Devshell => QueryReply::Devshell(devshell_availability(state)),
    Query::FlakeOutputs => QueryReply::FlakeOutputs(Availability::Missing),
    Query::GetJob { job_id } => QueryReply::GetJob(job_availability(&job_id)),
    Query::Snapshot { seq } => {
      QueryReply::Snapshot(Availability::Ready {
        value: json!({ "seq": seq }),
      })
    },
    Query::ExprEval { expr, shallow } => {
      QueryReply::ExprEval(handle_expr_eval(state, &expr, shallow))
    },
    Query::ExprDoc { expr } => {
      QueryReply::ExprDoc(Availability::Ready {
        value: run_expr_doc(&state.flake_root, &expr),
      })
    },
  }
}

/// Dispatch a v3 [`Command`], allocating (or attaching to) a job via the
/// authoritative job registry.
#[must_use]
fn handle_command(command: &Command) -> CommandReply {
  let kind = job_kind_for(command);
  let key = wire_key_to_registry(command_key(command));
  let (job_id, attached) = registry().attach_or_start(key, kind);
  CommandReply::Accepted {
    job_id:   job_id.as_str().to_owned(),
    attached: matches!(attached, Attached::Yes),
  }
}

fn job_kind_for(cmd: &Command) -> JobKind {
  match cmd {
    Command::EvalDevshell { target, .. } => {
      JobKind::EvalDevshell {
        target: target.clone(),
      }
    },
    Command::Restart { .. } => JobKind::Restart,
    Command::AbortJob { job_id, .. } => {
      JobKind::AbortJob {
        target: JobId(job_id.clone()),
      }
    },
    Command::InvalidateCache { scope, .. } => {
      JobKind::InvalidateCache {
        scope: scope.clone(),
      }
    },
  }
}

const fn command_key(cmd: &Command) -> IdempotencyKey {
  match cmd {
    Command::EvalDevshell { key, .. }
    | Command::Restart { key }
    | Command::AbortJob { key, .. }
    | Command::InvalidateCache { key, .. } => *key,
  }
}

const fn wire_key_to_registry(key: IdempotencyKey) -> RegistryKey {
  RegistryKey::from_bytes(key.0)
}

fn status_value(state: &ServerState) -> serde_json::Value {
  let s = state
    .eval_state
    .read()
    .unwrap_or_else(std::sync::PoisonError::into_inner)
    .clone();
  let target = state
    .current_target
    .read()
    .unwrap_or_else(std::sync::PoisonError::into_inner)
    .clone();
  let pkg_count = state
    .current_env
    .read()
    .unwrap_or_else(std::sync::PoisonError::into_inner)
    .as_ref()
    .map_or(0u32, |e| {
      u32::try_from(e.packages.len()).unwrap_or(u32::MAX)
    });
  json!({
    "state": s,
    "uptime_secs": state.start_time.elapsed().as_secs(),
    "current_target": target,
    "package_count": pkg_count,
    "version": state.version,
  })
}

fn devshell_availability(
  state: &ServerState,
) -> Availability<serde_json::Value> {
  let s = state
    .eval_state
    .read()
    .unwrap_or_else(std::sync::PoisonError::into_inner);
  if matches!(*s, DaemonState::Evaluating) {
    return Availability::Pending {
      job_id: CURRENT_EVAL_JOB_ID.to_owned(),
    };
  }
  drop(s);

  let env = state
    .current_env
    .read()
    .unwrap_or_else(std::sync::PoisonError::into_inner);
  env.as_ref().map_or(Availability::Missing, |dev| {
    Availability::Ready {
      value: env_snapshot_value(dev),
    }
  })
}

fn env_snapshot_value(env: &crate::env_file::DevEnv) -> serde_json::Value {
  json!({
    "env_hash": env.env_hash,
    "packages": env.packages,
    "package_count": env.packages.len(),
  })
}

/// Sentinel expression meaning "the current devshell's top-level scope" -
/// the empty input a REPL sends to list what's in scope without the caller
/// having written any expression yet.
const CURRENT_SCOPE_EXPR: &str = "";

/// Answer a v3 [`Query::ExprEval`].
///
/// # Concurrency (design decision, not left implicit - see task 3.4)
///
/// `eval_in_progress` and `eval_input_hash` are owned exclusively by
/// `spawn_eval`'s background hook-eval loop in `server.rs`; this handler
/// never writes either field, from any branch below.
///
/// - The fast path below only *reads* `eval_input_hash` (a plain
///   `RwLock::read`, which never blocks behind a writer for longer than a
///   memcpy) to decide whether `ServerState::current_env` is fresh enough to
///   answer [`CURRENT_SCOPE_EXPR`] from already-known package names without
///   shelling out at all.
/// - Every other expression - and every non-shallow query, which needs a real
///   forced value the daemon has no cache for - launches its own `nix eval
///   --json --expr` **subprocess**. That subprocess is a separate OS process
///   with no shared Rust-level lock, so it runs unconditionally even while
///   `eval_in_progress` is `true` (a scheduled hook-eval is mid-flight): it
///   does not contend with the main loop's in-process state, and this handler
///   runs on its own per-connection thread (spawned in `server.rs`'s accept
///   loop), so it can't block that loop either. We deliberately do not check
///   `eval_in_progress` here - there is nothing correct to do with that
///   information.
#[must_use]
fn handle_expr_eval(
  state: &ServerState,
  expr: &str,
  shallow: bool,
) -> Availability<ExprEvalResult> {
  if shallow && expr.trim() == CURRENT_SCOPE_EXPR {
    let is_fresh = state
      .eval_input_hash
      .read()
      .unwrap_or_else(std::sync::PoisonError::into_inner)
      .is_some();
    if is_fresh {
      let env = state
        .current_env
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
      if let Some(ref dev) = *env {
        let names = dev.packages.iter().map(|p| p.name.clone()).collect();
        return Availability::Ready {
          value: ExprEvalResult::Attrs(names),
        };
      }
    }
  }

  Availability::Ready {
    value: run_expr_eval(
      &state.flake_root,
      expr,
      shallow,
      &state.override_input,
    ),
  }
}

/// Run `nix eval --json` against `flake_root`, classifying the result
/// into an [`ExprEvalResult`].
///
/// Builds one wrapper expression that does the shallow/function/derivation
/// classification inside nix itself (`builtins.isFunction`,
/// `.type or null == "derivation"`, `builtins.attrNames`) rather than
/// post-hoc sniffing the JSON or the raw `nix` error text - nix already has
/// to force the value to WHNF to answer those checks, so this is no more
/// expensive than the naive "just run --json" approach, and it never risks
/// a JSON-serialization failure on a derivation's function-valued attrs
/// (`override`, `overrideAttrs`, …) the way serializing the raw value
/// would.
///
/// When `flake_root` has a `flake.nix`, the flake's own outputs are bound
/// into scope via `with` (the same effect real `nix repl`'s `:lf .` has),
/// so `expr` can reference `packages`, `nixosConfigurations`, etc. as bare
/// names instead of every caller spelling out the flake itself. Those
/// outputs arrive as the argument of an `--apply` lambda over the flake
/// installable `<ref>#.` (see [`flake_ref_for`] for the ref string),
/// re-read on every call with no cross-call cache; see proposal Open
/// Question 3. When there is no `flake.nix` at `flake_root` (e.g. a
/// throwaway test fixture), this falls back to the plain, unbound
/// `--expr` wrapper - checked once in Rust rather than inside the nix
/// expression, since `builtins.tryEval` does not reliably catch a
/// missing-flake.nix error.
///
/// `override_input` is emitted as `--override-input <name> <ref>` pairs,
/// and is the reason the flake arrives as an installable instead of as a
/// `builtins.getFlake "..."` baked into `--expr`: `getFlake` resolves
/// inputs from the target flake's own `flake.lock` alone, so nix accepts
/// `--override-input` next to it and then silently ignores it (bead
/// xi-ulpm, reproduced on both Lix 2.95 and Nix 2.36).
fn run_expr_eval(
  flake_root: &std::path::Path,
  expr: &str,
  shallow: bool,
  override_input: &BTreeMap<String, String>,
) -> ExprEvalResult {
  let has_flake = flake_root.join("flake.nix").is_file();
  let wrapper = classify_wrapper(has_flake, expr, shallow);

  let mut builder = NixCommand::new(CommandKind::Eval).arg("--json");
  if has_flake {
    // `--no-write-lock-file` keeps this read-only: unlike `getFlake`, an
    // installable eval rewrites a stale `flake.lock` on disk, which a
    // repl keystroke must never do.
    // `--impure` because real `nix repl` is impure, and the repl's users
    // reach for `builtins.currentSystem` and `builtins.getEnv`; it costs
    // the installable nothing, `--override-input` still lands under it.
    builder = builder
      .arg(format!("{}#.", flake_ref_for(flake_root)))
      .arg("--apply")
      .arg(&wrapper)
      .arg("--no-write-lock-file")
      .impure(true);
    for (name, flake_ref) in override_input {
      builder = builder.arg("--override-input").arg(name).arg(flake_ref);
    }
  } else {
    builder = builder.arg("--expr").arg(&wrapper);
  }
  let mut cmd = builder.to_std_command();
  cmd.current_dir(flake_root);

  let output = match cmd.output() {
    Ok(o) => o,
    Err(e) => {
      return ExprEvalResult::Error {
        message: format!("failed to run nix eval: {e}"),
      };
    },
  };

  if !output.status.success() {
    return ExprEvalResult::Error {
      message: trim_nix_stderr(&String::from_utf8_lossy(&output.stderr)),
    };
  }

  let parsed: serde_json::Value = match serde_json::from_slice(&output.stdout) {
    Ok(v) => v,
    Err(e) => {
      return ExprEvalResult::Error {
        message: format!("could not parse nix eval output as JSON: {e}"),
      };
    },
  };

  decode_classified(&parsed)
}

/// Sentinel printed to the piped `nix repl`'s stdout right before `:doc`'s
/// own output, so [`parse_doc_output`] can find exactly where the real
/// response starts without guessing how many lines the banner or (when
/// `has_flake`) `:lf .`'s "Added N variables" listing printed - that count
/// varies with the flake, so counting lines would be fragile.
const DOC_MARKER: &str = "__xi_repl_doc_marker__";

/// Fetch documentation for `expr` by driving a real, non-interactive `nix
/// repl` subprocess - see [`Query::ExprDoc`]'s doc comment for why `nix
/// eval` cannot answer this at all (a primop's doc string lives in `nix`'s
/// own C++ primop registry, nowhere reachable from Nix language code).
///
/// Piped stdio, not inherited: `nix-command`'s `CommandKind::Repl` spec
/// marks the command `interactive: true`, which both of its own
/// `run_with_logs`/`output` helpers honor by forcing `Stdio::inherit()` -
/// appropriate for `xi_repl::raw`'s real interactive fallback, wrong here.
/// This builds the same argv/env via [`NixCommand::to_std_command`] and
/// then owns the child's stdio itself: write the whole command script,
/// close stdin (signalling EOF, which makes `nix repl` process `:quit` and
/// exit even though it was never told to via an explicit prompt), read
/// everything back. No terminal is involved at all, so none of `raw.rs`'s
/// "no pty to multiplex a shared terminal" limitation applies.
///
/// `nix repl` sends its banner, any `:lf .` status noise, and the real
/// `:doc` error (if any) to **stderr**; only `:doc`'s successful output (and
/// the `:p` marker ahead of it) goes to **stdout** - confirmed empirically
/// against a real `nix repl`, not assumed. [`parse_doc_output`] relies on
/// that split.
fn run_expr_doc(flake_root: &std::path::Path, expr: &str) -> DocResult {
  use std::{fmt::Write as _, io::Write as _};

  let has_flake = flake_root.join("flake.nix").is_file();

  let mut script = String::new();
  if has_flake {
    script.push_str(":lf .\n");
  }
  let _ = writeln!(script, ":p \"{DOC_MARKER}\"");
  let _ = writeln!(script, ":doc {expr}");
  script.push_str(":quit\n");

  let mut builder = NixCommand::new(CommandKind::Repl)
    .arg("--quiet")
    .with_required_env();
  if has_flake {
    // `:lf .` on an unlocked `path:`/`git+file:` ref needs this, same as
    // run_expr_eval's has_flake branch.
    builder = builder.impure(true);
  }
  let mut cmd = builder.to_std_command();
  cmd.current_dir(flake_root);
  cmd.stdin(std::process::Stdio::piped());
  cmd.stdout(std::process::Stdio::piped());
  cmd.stderr(std::process::Stdio::piped());

  let mut child = match cmd.spawn() {
    Ok(c) => c,
    Err(e) => {
      return DocResult::Error {
        message: format!("failed to run nix repl: {e}"),
      };
    },
  };

  let Some(mut stdin) = child.stdin.take() else {
    return DocResult::Error {
      message: "failed to open nix repl's stdin".to_owned(),
    };
  };
  if let Err(e) = stdin.write_all(script.as_bytes()) {
    return DocResult::Error {
      message: format!("failed to write to nix repl's stdin: {e}"),
    };
  }
  // Closes the pipe (EOF), which is what makes `nix repl` process the
  // script and exit rather than waiting for more input.
  drop(stdin);

  let output = match child.wait_with_output() {
    Ok(o) => o,
    Err(e) => {
      return DocResult::Error {
        message: format!("failed to wait on nix repl: {e}"),
      };
    },
  };

  parse_doc_output(
    &String::from_utf8_lossy(&output.stdout),
    &String::from_utf8_lossy(&output.stderr),
  )
}

/// Classify a piped `nix repl` session's captured stdout/stderr into a
/// [`DocResult`]. See [`run_expr_doc`]'s doc comment for the stdout/stderr
/// split this relies on.
fn parse_doc_output(stdout: &str, stderr: &str) -> DocResult {
  if stderr.lines().any(|l| l.trim().starts_with("error:")) {
    let message = trim_nix_stderr(stderr);
    return if message == "error: value does not have documentation" {
      DocResult::NotFound
    } else {
      DocResult::Error { message }
    };
  }

  let Some(marker_pos) = stdout.find(DOC_MARKER) else {
    return DocResult::Error {
      message: "nix repl produced no recognizable output".to_owned(),
    };
  };
  let body = stdout[marker_pos + DOC_MARKER.len()..].trim();
  if body.is_empty() {
    return DocResult::Error {
      message: "nix repl's :doc produced no output".to_owned(),
    };
  }

  DocResult::Found {
    doc: body.to_owned(),
  }
}

/// Build the classifying wrapper expression fed to `nix eval`.
///
/// `expr` is pasted verbatim as nix source (not a shell string - there is
/// no shell involved, we invoke the `nix` binary directly), wrapped in an
/// extra pair of parens so any syntactically valid top-level expression
/// (including a bare `let … in …`) binds cleanly to `v`.
///
/// When `has_flake` is set the result is a *lambda* for `--apply`, not a
/// standalone `--expr` expression: its argument is the flake's own
/// outputs attrset, put into scope with `with …;` so `expr` can reach
/// `packages`, `nixosConfigurations`, … as bare names - this is what the
/// user is asking for when they type e.g. `packages.x86_64-linux.hello`
/// without naming the flake themselves. Which flake that is lives in
/// [`run_expr_eval`], which builds the installable the lambda is applied
/// to; this function only has to know whether there is one.
fn classify_wrapper(has_flake: bool, expr: &str, shallow: bool) -> String {
  // Both shapes share the lambda/derivation checks (cheap: WHNF-only).
  // They diverge only on what happens to a plain (non-derivation) attrset
  // and to every other value shape (scalars, lists, ints, …):
  // - shallow lists attribute names without forcing any of them, and declines
  //   (reports `thunk`) rather than serializing anything else.
  // - non-shallow serializes the forced value as-is (`scalar`), covering plain
  //   attrsets, lists, and primitives alike - after first walking it through
  //   `sanitize` (defined below), which replaces every *nested* derivation with
  //   a small JSON-safe stub and turns any other stray function (e.g. a
  //   flake-parts/NixOS module's `imports = [ { ... }: {...} ... ]`) into a
  //   catchable `throw`, reported as `unrepresentable`.
  //
  //   Two distinct problems made this necessary, both only visible once a
  //   *nested* derivation is involved (a bare top-level one is already
  //   handled by the `kind = "derivation"` branch below and never reaches
  //   `sanitize` at all):
  //
  //   1. `builtins.toJSON`'s "cannot convert a function to JSON" is NOT a
  //      catchable Nix evaluation error - confirmed empirically,
  //      `builtins.tryEval (builtins.toJSON v)` still throws it straight
  //      through. A real derivation's own attrset always carries several
  //      function-valued attrs (`override`, `overrideAttrs`, …), so serializing
  //      one verbatim via the CLI's own `--json` flag (which runs *after* this
  //      expression already evaluated successfully) crashes the whole `nix
  //      eval` process - `run_expr_eval` then reports a plain `Error`,
  //      indistinguishable from a genuine eval failure.
  //   2. A naive recursive function-finder (an earlier version of this
  //      pre-scan, before nested derivations were stubbed out) walks every
  //      attrset/list it finds with no notion of "this is a derivation, stop
  //      here" - and a real derivation's attribute graph (buildInputs pulling
  //      in stdenv, which pulls in more derivations, …) is deep and wide enough
  //      that evaluating e.g. a flake's `packages.<system>` overflows Nix's own
  //      call-stack limit before it ever finds (or fails to find) a function.
  //      `sanitize` sidesteps this the same way it sidesteps problem 1: it
  //      never recurses *into* a derivation, only replaces it wholesale.
  let tail = if shallow {
    r#"else if builtins.isAttrs v then { kind = "attrs"; names = builtins.attrNames v; }
  else { kind = "thunk"; }"#
  } else {
    r#"else
    let
      sanitized = builtins.tryEval (
        let s = sanitize v; in builtins.deepSeq s s
      );
    in
    if sanitized.success then { kind = "scalar"; value = sanitized.value; }
    else { kind = "unrepresentable"; }"#
  };

  // `FLAKE_SCOPE_EXPR` is not Nix source to parse - it asks for the
  // flake's own top-level outputs directly, which only has an answer when
  // the lambda argument is actually bound below (`has_flake`). That
  // argument is already the `outputs = inputs: {...}` result on its own,
  // which is exactly what real `nix repl <flakeref>` scopes to. Binding
  // `v` to a syntax error string in the no-flake case still produces a
  // sensible "no such variable" class of ExprEvalResult::Error rather
  // than silently returning something wrong.
  let v_binding = if expr == FLAKE_SCOPE_EXPR && has_flake {
    FLAKE_OUTPUTS_ARG.to_owned()
  } else {
    format!("({expr})")
  };

  let body = format!(
    r#"let
  v = {v_binding};
  # Replace a *nested* derivation with a small JSON-safe stub (the shape
  # `xi_repl::render::derivation_leaf` looks for) instead of recursing into
  # it - see the long comment above `tail` for why. Any other function
  # found along the way throws, which `tail`'s `tryEval` turns into
  # `unrepresentable` - but only because `tail` forces the result with
  # `deepSeq` *inside* that `tryEval` first. `sanitize v` on its own is
  # lazy (a `throw` inside e.g. `map sanitize x`'s first element does not
  # fire just by returning the list), so without `deepSeq` the throw would
  # only surface later, while `nix eval --json` is serializing the
  # already-"successful" result - outside any `tryEval`, uncaught, the
  # exact failure mode this whole pre-scan exists to avoid.
  sanitize = x:
    if builtins.isFunction x then throw "xi-repl: unrepresentable function"
    else if builtins.isAttrs x && (x.type or null) == "derivation" then
      {{ type = "derivation";
         name = x.name or null;
         version = x.version or null;
         meta = {{ description = x.meta.description or null; }}; }}
    else if builtins.isList x then map sanitize x
    else if builtins.isAttrs x then builtins.mapAttrs (_: sanitize) x
    else x;
in
  if builtins.isFunction v then {{ kind = "lambda"; }}
  else if builtins.isAttrs v && (v.type or null) == "derivation" then
    {{ kind = "derivation";
       name = v.name or null;
       version = v.version or null;
       description = v.meta.description or null; }}
  {tail}
"#
  );

  if has_flake {
    format!("{FLAKE_OUTPUTS_ARG}:\nwith {FLAKE_OUTPUTS_ARG};\n{body}")
  } else {
    body
  }
}

/// Name of the `--apply` lambda's argument: the flake's outputs attrset.
///
/// Prefixed and underscored like the binding it replaced, so it cannot
/// shadow an output attribute the pasted `expr` means to reach.
const FLAKE_OUTPUTS_ARG: &str = "__xiReplOutputs";

/// Build the flake ref string for `flake_root`.
///
/// `git+file://<path>` when `flake_root` is itself a git working tree root
/// (has a `.git` entry, directory or worktree-pointer file alike) - nix's
/// git fetcher reads the tree through git's own index/object store, which
/// for a dirty working tree is dramatically cheaper than the plain `path:`
/// fetcher's naive recursive copy+hash of every file on *every* call (measured
/// in the tens of seconds to minutes on a real multi-crate repo, vs ~2s via
/// git - see the xi-repl latency follow-up). Falls back to `path:<path>`
/// (the original, always-correct-but-slow behaviour) when `flake_root` isn't
/// a git root itself, e.g. a bare test fixture directory with no `.git`.
fn flake_ref_for(flake_root: &std::path::Path) -> String {
  let escaped = nix_string_literal(&flake_root.to_string_lossy());
  if flake_root.join(".git").exists() {
    format!("git+file://{escaped}")
  } else {
    format!("path:{escaped}")
  }
}

/// Escape a raw string for use inside a Nix double-quoted string literal.
fn nix_string_literal(raw: &str) -> String {
  raw
    .replace('\\', "\\\\")
    .replace('"', "\\\"")
    .replace("${", "\\${")
}

/// Decode the `{ kind = …; … }` JSON object the [`classify_wrapper`]
/// expression evaluates to.
fn decode_classified(value: &serde_json::Value) -> ExprEvalResult {
  let kind = value.get("kind").and_then(serde_json::Value::as_str);
  match kind {
    Some("lambda") => ExprEvalResult::Lambda,
    Some("thunk") => ExprEvalResult::Thunk,
    Some("derivation") => {
      ExprEvalResult::Derivation {
        name:        value
          .get("name")
          .and_then(|v| v.as_str().map(str::to_owned)),
        version:     value
          .get("version")
          .and_then(|v| v.as_str().map(str::to_owned)),
        description: value
          .get("description")
          .and_then(|v| v.as_str().map(str::to_owned)),
      }
    },
    Some("attrs") => {
      let names = value
        .get("names")
        .and_then(|v| v.as_array())
        .map(|arr| {
          arr
            .iter()
            .filter_map(|n| n.as_str().map(str::to_owned))
            .collect()
        })
        .unwrap_or_default();
      ExprEvalResult::Attrs(names)
    },
    Some("scalar") => {
      ExprEvalResult::Scalar(value.get("value").cloned().unwrap_or_default())
    },
    Some("unrepresentable") => ExprEvalResult::Unrepresentable,
    _ => {
      ExprEvalResult::Error {
        message: format!("daemon could not classify eval result: {value}"),
      }
    },
  }
}

/// Trim `nix eval` stderr down to the `error:`-prefixed summary (noise like
/// `warning:` / `evaluating ` lines above it is dropped).
fn trim_nix_stderr(stderr: &str) -> String {
  let lines: Vec<&str> = stderr.lines().collect();
  let start = lines.iter().position(|l| l.trim().starts_with("error:"));
  start.map_or_else(|| stderr.trim().to_owned(), |i| lines[i..].join("\n"))
}

fn job_availability(job_id: &str) -> Availability<serde_json::Value> {
  registry().get(&JobId(job_id.to_owned())).map_or(
    Availability::Missing,
    |entry| {
      Availability::Ready {
        value: job_entry_value(&entry),
      }
    },
  )
}

fn job_entry_value(entry: &JobEntry) -> serde_json::Value {
  json!({
    "id": entry.id.as_str(),
    "kind": job_kind_str(&entry.kind),
    "status": job_status_str(&entry.status),
  })
}

const fn job_kind_str(kind: &JobKind) -> &'static str {
  match kind {
    JobKind::EvalDevshell { .. } => "eval_devshell",
    JobKind::Restart => "restart",
    JobKind::AbortJob { .. } => "abort_job",
    JobKind::InvalidateCache { .. } => "invalidate_cache",
  }
}

const fn job_status_str(status: &JobStatus) -> &'static str {
  match status {
    JobStatus::Running => "running",
    JobStatus::Succeeded => "succeeded",
    JobStatus::Failed { .. } => "failed",
    JobStatus::Aborted => "aborted",
    JobStatus::Stuck { .. } => "stuck",
  }
}

fn catalog_value() -> serde_json::Value {
  use super::state_meta::CATALOG;
  let entries: Vec<_> = CATALOG
    .iter()
    .map(|(kind, meta)| {
      json!({
        "name": format!("{kind:?}"),
        "display": meta.display,
        "color": meta.color,
        "category": format!("{:?}", meta.category),
        "phase": format!("{:?}", meta.phase),
        "terminal": meta.terminal,
      })
    })
    .collect();
  serde_json::Value::Array(entries)
}

#[cfg(test)]
#[expect(clippy::expect_used, reason = "Fine in tests")]
mod tests {
  use super::*;

  #[test]
  fn heartbeat_query_returns_heartbeat_reply() {
    // A HeartBeat query never touches state; we can invoke handle_query
    // with a throwaway ServerState by asserting the branch alone.
    assert!(matches!(
      handle_query_pure(Query::HeartBeat),
      QueryReply::HeartBeat
    ));
  }

  #[test]
  fn state_catalog_query_returns_catalog_array() {
    let reply = handle_query_pure(Query::StateCatalog);
    let QueryReply::StateCatalog(Availability::Ready { value }) = reply else {
      unreachable!("expected StateCatalog Ready")
    };
    let arr = value.as_array().expect("catalog is JSON array");
    assert!(!arr.is_empty(), "catalog must not be empty");
  }

  #[test]
  fn snapshot_query_echoes_seq() {
    let QueryReply::Snapshot(Availability::Ready { value }) =
      handle_query_pure(Query::Snapshot { seq: 42 })
    else {
      unreachable!("expected Snapshot Ready")
    };
    assert_eq!(value["seq"], 42);
  }

  #[test]
  fn eval_devshell_command_returns_job_id_fresh() {
    let cmd = Command::EvalDevshell {
      target: "default".into(),
      key:    IdempotencyKey::from_bytes([1u8; 32]),
    };
    let CommandReply::Accepted { job_id, attached } = handle_command(&cmd)
    else {
      unreachable!("EvalDevshell must be accepted")
    };
    assert!(!job_id.is_empty(), "job id must be non-empty");
    assert!(!attached, "first request is a fresh allocation");
  }

  #[test]
  fn identical_commands_attach_to_same_job() {
    let key = IdempotencyKey::from_bytes([2u8; 32]);
    let cmd_a = Command::EvalDevshell {
      target: "identical".into(),
      key,
    };
    let cmd_b = Command::EvalDevshell {
      target: "identical".into(),
      key,
    };
    let first = must_accept(handle_command(&cmd_a));
    let second = must_accept(handle_command(&cmd_b));
    assert_eq!(first.0, second.0, "same key must return same job id");
    assert!(second.1, "second request must report attached=true");
  }

  fn must_accept(reply: CommandReply) -> (String, bool) {
    let CommandReply::Accepted { job_id, attached } = reply else {
      unreachable!("command must be accepted")
    };
    (job_id, attached)
  }

  /// What every production daemon passes today: no `--override-input`.
  fn no_overrides() -> BTreeMap<String, String> {
    BTreeMap::new()
  }

  /// Pure-query dispatch for tests that never touch `ServerState`.
  fn handle_query_pure(q: Query) -> QueryReply {
    match q {
      Query::HeartBeat => QueryReply::HeartBeat,
      Query::StateCatalog => {
        QueryReply::StateCatalog(Availability::Ready {
          value: catalog_value(),
        })
      },
      Query::Snapshot { seq } => {
        QueryReply::Snapshot(Availability::Ready {
          value: json!({ "seq": seq }),
        })
      },
      _ => unreachable!("test helper only handles pure queries"),
    }
  }

  #[test]
  fn classify_wrapper_without_flake_is_unchanged() {
    let wrapper = classify_wrapper(false, "1 + 1", false);
    assert!(
      !wrapper.contains(FLAKE_OUTPUTS_ARG),
      "no flake.nix present must not introduce a flake-outputs binding"
    );
    assert!(wrapper.contains("v = (1 + 1);"));
  }

  #[test]
  fn classify_wrapper_with_flake_binds_outputs_via_with() {
    let wrapper = classify_wrapper(true, "packages.x86_64-linux.hello", true);
    assert!(
      !wrapper.contains("getFlake"),
      "a getFlake baked into the expression cannot see --override-input"
    );
    assert!(wrapper.starts_with(&format!("{FLAKE_OUTPUTS_ARG}:")));
    assert!(wrapper.contains(&format!("with {FLAKE_OUTPUTS_ARG};")));
    assert!(wrapper.contains("v = (packages.x86_64-linux.hello);"));
  }

  #[test]
  fn classify_wrapper_flake_scope_sentinel_binds_v_to_the_flake_outputs() {
    let wrapper = classify_wrapper(true, FLAKE_SCOPE_EXPR, true);
    assert!(wrapper.contains(&format!("with {FLAKE_OUTPUTS_ARG};")));
    assert!(wrapper.contains(&format!("v = {FLAKE_OUTPUTS_ARG};")));
    assert!(
      !wrapper.contains(&format!("({FLAKE_SCOPE_EXPR})")),
      "the sentinel must never be pasted as if it were Nix source"
    );
  }

  #[test]
  fn classify_wrapper_flake_scope_sentinel_without_flake_is_an_undefined_variable()
   {
    let wrapper = classify_wrapper(false, FLAKE_SCOPE_EXPR, true);
    assert!(wrapper.contains(&format!("v = ({FLAKE_SCOPE_EXPR});")));
  }

  #[test]
  fn flake_ref_for_prefers_git_file_when_dot_git_exists() {
    let tmp = tempfile::tempdir().expect("mktemp");
    std::fs::create_dir(tmp.path().join(".git")).expect("mkdir .git");
    assert_eq!(
      flake_ref_for(tmp.path()),
      format!("git+file://{}", tmp.path().display())
    );
  }

  #[test]
  fn flake_ref_for_falls_back_to_path_without_dot_git() {
    let tmp = tempfile::tempdir().expect("mktemp");
    assert_eq!(
      flake_ref_for(tmp.path()),
      format!("path:{}", tmp.path().display())
    );
  }

  #[test]
  fn nix_string_literal_escapes_quotes_backslashes_and_interpolation() {
    assert_eq!(nix_string_literal("plain"), "plain");
    assert_eq!(nix_string_literal(r#"has"quote"#), r#"has\"quote"#);
    assert_eq!(nix_string_literal(r"has\backslash"), r"has\\backslash");
    assert_eq!(nix_string_literal("has${interp}"), r"has\${interp}");
  }

  #[test]
  fn run_expr_eval_binds_flake_outputs_when_flake_nix_present() {
    let fixture = std::path::Path::new(concat!(
      env!("CARGO_MANIFEST_DIR"),
      "/../xi-repl/tests/fixtures/mini-flake"
    ));
    if !fixture.join("flake.nix").is_file() {
      // xi-repl's fixture may not exist yet in an isolated checkout of
      // just this crate; skip rather than fail spuriously.
      return;
    }
    let result = run_expr_eval(
      fixture,
      "builtins.attrNames packages",
      false,
      &no_overrides(),
    );
    let ExprEvalResult::Scalar(value) = result else {
      panic!("expected Scalar, got {result:?}");
    };
    assert_eq!(value, json!(["x86_64-linux"]));
  }

  #[test]
  fn run_expr_eval_reports_unrepresentable_for_a_list_containing_a_function() {
    // `nix eval --json` crashes the whole process on this (confirmed
    // empirically - `builtins.tryEval (builtins.toJSON v)` does not catch
    // it either) rather than raising a catchable evaluation error, which
    // is exactly the scenario `hasFunction` in `classify_wrapper` guards
    // against. A real flake's `imports = [ { ... }: {...} ]` hits this
    // same shape.
    let fixture = std::path::Path::new(concat!(
      env!("CARGO_MANIFEST_DIR"),
      "/../xi-repl/tests/fixtures/mini-flake"
    ));
    if !fixture.join("flake.nix").is_file() {
      return;
    }
    let result =
      run_expr_eval(fixture, "[ (x: x) 1 2 ]", false, &no_overrides());
    assert!(
      matches!(result, ExprEvalResult::Unrepresentable),
      "got {result:?}"
    );
  }

  #[test]
  fn run_expr_eval_stubs_a_nested_derivations_function_attrs_without_crashing()
  {
    // A real derivation's own attrset always carries function-valued attrs
    // (`overrideAttrs` here) - `nix eval --json` crashes uncatchably on
    // serializing one of those verbatim. `classify_wrapper`'s `sanitize`
    // must replace the whole nested derivation with a JSON-safe stub
    // instead, dropping `overrideAttrs` rather than trying to serialize it.
    let fixture = std::path::Path::new(concat!(
      env!("CARGO_MANIFEST_DIR"),
      "/../xi-repl/tests/fixtures/mini-flake"
    ));
    if !fixture.join("flake.nix").is_file() {
      return;
    }
    let result = run_expr_eval(
      fixture,
      r#"{ pkg = { type = "derivation"; name = "hello-2.12";
         version = "2.12"; meta.description = "a friendly program";
         overrideAttrs = f: f; }; }"#,
      false,
      &no_overrides(),
    );
    let ExprEvalResult::Scalar(value) = result else {
      panic!("expected Scalar, got {result:?}");
    };
    assert_eq!(
      value,
      json!({
        "pkg": {
          "type": "derivation",
          "name": "hello-2.12",
          "version": "2.12",
          "meta": { "description": "a friendly program" },
        },
      })
    );
  }

  #[test]
  fn run_expr_eval_never_recurses_into_a_nested_derivations_own_attrs() {
    // A real derivation's attribute graph (buildInputs pulling in stdenv,
    // which pulls in more derivations, …) is deep/wide enough to overflow
    // Nix's own call-stack limit if walked - this is exactly what made
    // evaluating a real flake's `packages.<system>` crash before `sanitize`
    // learned to stop at derivation boundaries rather than recursing into
    // them. A directly self-referential attr (`recur = self`) stands in
    // for that: if `sanitize` ever looked past the `type = "derivation"`
    // check, forcing it would hang/stack-overflow instead of returning.
    let fixture = std::path::Path::new(concat!(
      env!("CARGO_MANIFEST_DIR"),
      "/../xi-repl/tests/fixtures/mini-flake"
    ));
    if !fixture.join("flake.nix").is_file() {
      return;
    }
    let result = run_expr_eval(
      fixture,
      r#"{ pkg = let self = { type = "derivation"; name = "x";
         recur = self; }; in self; }"#,
      false,
      &no_overrides(),
    );
    let ExprEvalResult::Scalar(value) = result else {
      panic!("expected Scalar, got {result:?}");
    };
    assert_eq!(
      value,
      json!({ "pkg": { "type": "derivation", "name": "x", "version": null, "meta": { "description": null } } })
    );
  }

  #[test]
  fn run_expr_eval_still_handles_a_plain_list_as_a_normal_scalar() {
    let fixture = std::path::Path::new(concat!(
      env!("CARGO_MANIFEST_DIR"),
      "/../xi-repl/tests/fixtures/mini-flake"
    ));
    if !fixture.join("flake.nix").is_file() {
      return;
    }
    let result = run_expr_eval(fixture, "[ 1 2 3 ]", false, &no_overrides());
    let ExprEvalResult::Scalar(value) = result else {
      panic!("expected Scalar, got {result:?}");
    };
    assert_eq!(value, json!([1, 2, 3]));
  }

  #[test]
  fn run_expr_doc_finds_a_real_primop_synopsis() {
    let fixture = std::path::Path::new(concat!(
      env!("CARGO_MANIFEST_DIR"),
      "/../xi-repl/tests/fixtures/mini-flake"
    ));
    if !fixture.join("flake.nix").is_file() {
      return;
    }
    let result = run_expr_doc(fixture, "builtins.add");
    let DocResult::Found { doc } = result else {
      panic!("expected Found, got {result:?}");
    };
    assert!(doc.contains("Synopsis: builtins.add"));
    assert!(doc.contains("sum"));
  }

  #[test]
  fn run_expr_doc_reports_not_found_for_a_doc_less_value() {
    let fixture = std::path::Path::new(concat!(
      env!("CARGO_MANIFEST_DIR"),
      "/../xi-repl/tests/fixtures/mini-flake"
    ));
    if !fixture.join("flake.nix").is_file() {
      return;
    }
    let result = run_expr_doc(fixture, "(1 + 1)");
    assert!(matches!(result, DocResult::NotFound), "got {result:?}");
  }

  #[test]
  fn run_expr_doc_reports_error_for_an_undefined_name() {
    let fixture = std::path::Path::new(concat!(
      env!("CARGO_MANIFEST_DIR"),
      "/../xi-repl/tests/fixtures/mini-flake"
    ));
    if !fixture.join("flake.nix").is_file() {
      return;
    }
    let result = run_expr_doc(fixture, "builtins.notARealFunction");
    let DocResult::Error { message } = result else {
      panic!("expected Error, got {result:?}");
    };
    assert!(message.contains("missing"));
  }

  #[test]
  fn parse_doc_output_extracts_the_body_after_the_marker_on_success() {
    let stdout = format!(
      "\n{DOC_MARKER}\n\nSynopsis: builtins.add e1 e2\n\nReturn the sum.\n\n"
    );
    let stderr = "Nix 2.34.7\nType :? for help.\n";
    let result = parse_doc_output(&stdout, stderr);
    let DocResult::Found { doc } = result else {
      panic!("expected Found, got {result:?}");
    };
    assert_eq!(doc, "Synopsis: builtins.add e1 e2\n\nReturn the sum.");
  }

  #[test]
  fn parse_doc_output_reports_not_found_for_the_exact_nix_repl_message() {
    let stdout = format!("\n{DOC_MARKER}\n\n\n");
    let stderr =
      "Nix 2.34.7\nType :? for help.\nerror: value does not have documentation";
    assert!(matches!(
      parse_doc_output(&stdout, stderr),
      DocResult::NotFound
    ));
  }

  #[test]
  fn parse_doc_output_skips_arbitrary_lf_noise_before_the_real_error() {
    // The ":lf ." variable-count listing varies with the flake, so the
    // parser must not assume a fixed number of stderr lines before a real
    // error - only that an "error:"-prefixed line exists somewhere.
    let stdout = format!("\n{DOC_MARKER}\n\n\n");
    let stderr = "Nix 2.34.7\nType :? for help.\nAdded 24 variables.\n_type, \
                  apps, checks\n... and 4 more; view with :ll\nerror: \
                  attribute 'notAFunction' missing\n       at «string»:1:1:";
    let DocResult::Error { message } = parse_doc_output(&stdout, stderr) else {
      panic!("expected Error");
    };
    assert!(message.starts_with("error: attribute 'notAFunction' missing"));
  }

  #[test]
  fn parse_doc_output_errors_when_the_marker_never_appears() {
    let result = parse_doc_output("", "Nix 2.34.7\nType :? for help.\n");
    assert!(matches!(result, DocResult::Error { .. }));
  }

  /// `--override-input` must change what the expression sees, without
  /// costing the repl its impure builtins.
  ///
  /// Asserting on the evaluated *value*, through a real `nix eval`, and
  /// not on the generated argv: the shape this replaced (`--expr` with
  /// `builtins.getFlake "<ref>"` baked in) accepted the flag and ignored
  /// it, because `getFlake` resolves inputs from the target flake's own
  /// lock alone. An argv assertion would have passed for that shape too,
  /// which is exactly how the bug (bead xi-ulpm) survived.
  ///
  /// Three throwaway flakes, no lock file and no network: the root flake
  /// re-exports its `dep` input's marker, and the override swaps `dep`
  /// from the "old" flake to the "new" one.
  #[test]
  fn run_expr_eval_applies_override_input() {
    let tmp = tempfile::tempdir().expect("mktemp");
    let old = tmp.path().join("old");
    let new = tmp.path().join("new");
    let root = tmp.path().join("root");
    for (dir, marker) in [(&old, "OLD"), (&new, "NEW")] {
      std::fs::create_dir(dir).expect("mkdir dep");
      std::fs::write(
        dir.join("flake.nix"),
        format!("{{ outputs = _: {{ marker = \"{marker}\"; }}; }}\n"),
      )
      .expect("write dep flake");
    }
    std::fs::create_dir(&root).expect("mkdir root");
    std::fs::write(
      root.join("flake.nix"),
      format!(
        "{{\n  inputs.dep.url = \"path:{}\";\n  outputs = {{ dep, ... }}: \
         {{ marker = dep.marker; }};\n}}\n",
        old.display()
      ),
    )
    .expect("write root flake");

    let eval = |expr: &str, overrides: &BTreeMap<String, String>| {
      match run_expr_eval(&root, expr, false, overrides) {
        ExprEvalResult::Scalar(value) => value,
        other => panic!("expected a scalar from `{expr}`, got {other:?}"),
      }
    };

    assert_eq!(eval("marker", &BTreeMap::new()), json!("OLD"), "baseline");
    let overridden =
      BTreeMap::from([("dep".to_owned(), format!("path:{}", new.display()))]);
    assert_eq!(
      eval("marker", &overridden),
      json!("NEW"),
      "override ignored"
    );

    // Both properties at once, because the first cut of this fix paid for
    // the override by dropping `--impure`: the override kept working, so
    // an override-only assertion stayed green while
    // `builtins.currentSystem` started answering
    // `attribute 'currentSystem' missing`.
    let system = eval("builtins.currentSystem", &overridden);
    assert!(
      system.as_str().is_some_and(|s| s.contains('-')),
      "the repl must stay impure, the way real `nix repl` is; \
       builtins.currentSystem answered {system:?}"
    );

    assert!(
      !root.join("flake.lock").exists(),
      "an expression eval must not write the user's flake.lock"
    );
  }
}
