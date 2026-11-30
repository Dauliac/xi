use std::{path::Path, time::Instant};

use color_eyre::{Result, eyre::bail};
use nix_command::{CommandKind, NixCommand};
use tracing::{debug, info};
use xi_core::{
  sink::{Sink, Stream},
  steps::StepBoard,
};
use xi_view::{Plain, Renderer as _};

use crate::{
  args::{CiArgs, NixPassthroughArgs},
  build_all_for_flake_ref,
  discover_subflakes,
  ensure_flake_locked,
  execute_build_live,
  project_config,
  resolve_local_flake_dir,
  test,
};

// ---------------------------------------------------------------------------
// Step result tracking
// ---------------------------------------------------------------------------

struct StepResult {
  name:     &'static str,
  status:   StepStatus,
  duration: std::time::Duration,
  detail:   Option<String>,
}

#[allow(dead_code)]
enum StepStatus {
  Ok,
  Warn(String),
  Fail(String),
  Skipped,
}

impl StepResult {
  const fn is_failure(&self) -> bool {
    matches!(self.status, StepStatus::Fail(_))
  }
}

// ---------------------------------------------------------------------------
// Phase 1 steps (quiet — capture output, show spinner)
// ---------------------------------------------------------------------------

/// Step: verify flake.lock is in sync (quiet — captures output).
fn step_lock_check(flake_ref: &str) -> StepResult {
  let start = Instant::now();

  let cmd = NixCommand::new(CommandKind::Flake)
    .arg("lock")
    .arg("--no-update-lock-file")
    .arg(flake_ref);

  match cmd.output() {
    Ok(output) => {
      if output.status.success() {
        StepResult {
          name:     "Lock check",
          status:   StepStatus::Ok,
          duration: start.elapsed(),
          detail:   None,
        }
      } else {
        StepResult {
          name:     "Lock check",
          status:   StepStatus::Fail(
            "flake.lock is out of sync. Run `nix flake lock` to update."
              .to_string(),
          ),
          duration: start.elapsed(),
          detail:   None,
        }
      }
    },
    Err(e) => {
      StepResult {
        name:     "Lock check",
        status:   StepStatus::Fail(format!(
          "nix flake lock --no-update-lock-file failed: {e}"
        )),
        duration: start.elapsed(),
        detail:   None,
      }
    },
  }
}

/// Step: run flake health checks (input freshness, branch, source).
///
/// Health issues are reported as warnings, not failures, so they don't
/// block the CI pipeline by default.
fn step_health_check(
  flake_ref: &str,
  flake_dir: Option<&Path>,
  doctor_config: &project_config::ProjectDoctorConfig,
) -> StepResult {
  let start = Instant::now();

  let Some(dir) = flake_dir else {
    return StepResult {
      name:     "Health check",
      status:   StepStatus::Skipped,
      duration: start.elapsed(),
      detail:   Some("remote flake, skipping health check".to_string()),
    };
  };

  match crate::doctor::run_health_checks(dir, flake_ref, doctor_config) {
    Ok(checks) => {
      let warnings = checks.iter().filter(|c| c.is_warn()).count();
      let failures = checks.iter().filter(|c| c.is_fail()).count();

      if failures > 0 {
        StepResult {
          name:     "Health check",
          status:   StepStatus::Warn(format!(
            "{failures} issue(s), {warnings} warning(s). Run `xi doctor` for \
             details."
          )),
          duration: start.elapsed(),
          detail:   None,
        }
      } else if warnings > 0 {
        StepResult {
          name:     "Health check",
          status:   StepStatus::Warn(format!(
            "{warnings} warning(s). Run `xi doctor` for details."
          )),
          duration: start.elapsed(),
          detail:   None,
        }
      } else {
        StepResult {
          name:     "Health check",
          status:   StepStatus::Ok,
          duration: start.elapsed(),
          detail:   None,
        }
      }
    },
    Err(e) => {
      StepResult {
        name:     "Health check",
        status:   StepStatus::Warn(format!("Could not run health checks: {e}")),
        duration: start.elapsed(),
        detail:   None,
      }
    },
  }
}

/// Step: run eval-time tests (runTests backend) if detected.
#[allow(clippy::option_if_let_else)]
fn step_eval_tests(flake_ref: &str, test_attr: &str) -> StepResult {
  let start = Instant::now();

  match test::run_ci_eval_tests(flake_ref, test_attr) {
    None => {
      StepResult {
        name:     "Eval tests",
        status:   StepStatus::Skipped,
        duration: start.elapsed(),
        detail:   Some("no runTests attribute detected".to_string()),
      }
    },
    Some(ci_result) => {
      let total = ci_result.passed + ci_result.failed + ci_result.errors;

      if ci_result.failed > 0 || ci_result.errors > 0 {
        StepResult {
          name:     "Eval tests",
          status:   StepStatus::Fail(format!(
            "{} passed, {} failed, {} errors ({total} total)",
            ci_result.passed, ci_result.failed, ci_result.errors
          )),
          duration: start.elapsed(),
          detail:   Some(
            "Run `xi test --backend run-tests` for details".to_string(),
          ),
        }
      } else {
        StepResult {
          name:     "Eval tests",
          status:   StepStatus::Ok,
          duration: start.elapsed(),
          detail:   Some(format!("{total} test(s) passed")),
        }
      }
    },
  }
}

/// Step: eval all systems via `nix flake show --all-systems --json`.
///
/// Returns the parsed JSON and a list of discovered extra derivation paths.
fn step_eval_all_systems(
  flake_ref: &str,
  all_systems: bool,
  no_ifd: bool,
  extra_output_names: &[String],
) -> (StepResult, Option<serde_json::Value>, Vec<String>) {
  let label = eval_step_name(all_systems);

  let start = Instant::now();

  let mut cmd = NixCommand::new(CommandKind::Flake)
    .arg("show")
    .arg("--json");

  if all_systems {
    cmd = cmd.arg("--all-systems");
  }

  if no_ifd {
    cmd = cmd
      .arg("--option")
      .arg("allow-import-from-derivation")
      .arg("false");
  }

  cmd = cmd.arg(flake_ref);

  debug!(argv = ?cmd.argv());

  let output = match cmd.output() {
    Ok(o) => o,
    Err(e) => {
      return (
        StepResult {
          name:     label,
          status:   StepStatus::Fail(format!(
            "Failed to run nix flake show: {e}"
          )),
          duration: start.elapsed(),
          detail:   None,
        },
        None,
        vec![],
      );
    },
  };

  if !output.status.success() {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let error_msg = stderr
      .lines()
      .rfind(|l| {
        let t = l.trim();
        !t.is_empty()
          && !t.starts_with("fetching ")
          && !t.starts_with("error (ignored)")
      })
      .unwrap_or("evaluation failed")
      .to_string();

    return (
      StepResult {
        name:     label,
        status:   StepStatus::Fail(error_msg),
        duration: start.elapsed(),
        detail:   None,
      },
      None,
      vec![],
    );
  }

  let json: serde_json::Value = match serde_json::from_slice(&output.stdout) {
    Ok(v) => v,
    Err(e) => {
      return (
        StepResult {
          name:     label,
          status:   StepStatus::Fail(format!(
            "Failed to parse flake show output: {e}"
          )),
          duration: start.elapsed(),
          detail:   None,
        },
        None,
        vec![],
      );
    },
  };

  let extra_paths = discover_extra_derivation_paths(&json, extra_output_names);

  let detail = if extra_paths.is_empty() {
    None
  } else {
    Some(format!(
      "Discovered {} extra output(s): {}",
      extra_paths.len(),
      extra_paths.join(", ")
    ))
  };

  (
    StepResult {
      name: label,
      status: StepStatus::Ok,
      duration: start.elapsed(),
      detail,
    },
    Some(json),
    extra_paths,
  )
}

// ---------------------------------------------------------------------------
// Extra output discovery
// ---------------------------------------------------------------------------

use xi_core::flake_output::FlakeOutput;

/// Walk the flake show JSON and find derivation outputs matching the
/// requested extra output names that aren't already handled by
/// devour-flake.
fn discover_extra_derivation_paths(
  json: &serde_json::Value,
  extra_output_names: &[String],
) -> Vec<String> {
  let Some(root) = json.as_object() else {
    return vec![];
  };

  let mut paths = Vec::new();

  for name in extra_output_names {
    if FlakeOutput::from_nix_name(name)
      .is_some_and(FlakeOutput::is_devour_handled)
    {
      continue;
    }

    let Some(value) = root.get(name.as_str()) else {
      continue;
    };

    collect_derivation_paths(value, &format!(".#{name}"), &mut paths);
  }

  paths
}

/// Recursively collect attribute paths that are derivations.
fn collect_derivation_paths(
  value: &serde_json::Value,
  prefix: &str,
  paths: &mut Vec<String>,
) {
  let Some(obj) = value.as_object() else {
    return;
  };

  // Check if this node itself is a derivation
  if obj
    .get("type")
    .and_then(serde_json::Value::as_str)
    .is_some_and(|t| t == "derivation")
  {
    paths.push(prefix.to_string());
    return;
  }

  // Recurse into children
  for (key, child) in obj {
    collect_derivation_paths(child, &format!("{prefix}.{key}"), paths);
  }
}

/// Step: deeply evaluate `lib` outputs with `builtins.deepSeq`.
fn step_eval_lib(flake_ref: &str) -> StepResult {
  let start = Instant::now();

  // Quick check: does this flake even have a lib output?
  if !crate::flake_lib::has_lib_output(flake_ref) {
    return StepResult {
      name:     "Eval lib",
      status:   StepStatus::Skipped,
      duration: start.elapsed(),
      detail:   None,
    };
  }

  match crate::flake_lib::eval_lib(flake_ref, false) {
    Ok(duration) => {
      StepResult {
        name: "Eval lib",
        status: StepStatus::Ok,
        duration,
        detail: None,
      }
    },
    Err(e) => {
      StepResult {
        name:     "Eval lib",
        status:   StepStatus::Fail(format!("{e}")),
        duration: start.elapsed(),
        detail:   None,
      }
    },
  }
}

// ---------------------------------------------------------------------------
// Phase 2: build
// ---------------------------------------------------------------------------

/// Build extra outputs discovered from `nix flake show`.
fn build_extra_outputs(
  extra_paths: &[String],
  passthrough_args: &[String],
  dry: bool,
  sink: &Sink,
) -> StepResult {
  if extra_paths.is_empty() {
    return StepResult {
      name:     "Extra outputs",
      status:   StepStatus::Skipped,
      duration: std::time::Duration::ZERO,
      detail:   None,
    };
  }

  let start = Instant::now();

  let mut cmd = NixCommand::new(CommandKind::Build).print_build_logs(false);

  for path in extra_paths {
    cmd = cmd.arg(path.as_str());
  }

  cmd = cmd.arg("--no-link").args(passthrough_args);

  if dry {
    cmd = cmd.arg("--dry-run");
  }

  // `None`: bead xi-pnjf, the same reason as the `monitor: None` further
  // down this file. A board row says "Extra outputs: ok"; a region drawn
  // underneath it is the design question that bead owns.
  match execute_build_live(&cmd, dry, sink, None) {
    Ok(()) => {
      StepResult {
        name:     "Extra outputs",
        status:   StepStatus::Ok,
        duration: start.elapsed(),
        detail:   Some(format!("Built {} output(s)", extra_paths.len())),
      }
    },
    Err(e) => {
      StepResult {
        name:     "Extra outputs",
        status:   StepStatus::Fail(format!("{e}")),
        duration: start.elapsed(),
        detail:   None,
      }
    },
  }
}

// ---------------------------------------------------------------------------
// Pipeline orchestration
// ---------------------------------------------------------------------------

impl CiArgs {
  /// Run the CI pipeline.
  ///
  /// # Errors
  ///
  /// Returns an error if any step fails (unless `--continue-on-error`).
  /// Run the pipeline, appending to the sink.
  ///
  /// The surface for a pipe, a file or a CI log, which is what
  /// `StepDriver::open` answers `None` for.
  pub fn run(self, sink: &Sink) -> Result<()> {
    self.run_live(sink, None)
  }

  /// Run the pipeline, reporting step transitions to a pinned board.
  ///
  /// `board` is `None` on every surface that cannot redraw, and that
  /// path is byte-for-byte what [`CiArgs::run`] did before. The board,
  /// when there is one, is the composition root's and is reached only
  /// through `StepBoard`: this function reports what happened to a step
  /// and never asks for a frame.
  ///
  /// # Errors
  ///
  /// Returns an error when any blocking step failed, naming the count,
  /// or when the flake could not be locked or resolved before the run
  /// started.
  pub fn run_live(
    self,
    sink: &Sink,
    mut board: Option<&mut dyn StepBoard>,
  ) -> Result<()> {
    crate::warn_removed_backend(self.backend.as_deref(), sink);

    let flake_ref_owned =
      self.flake_ref.clone().unwrap_or_else(|| ".".to_string());
    let flake_ref = flake_ref_owned.as_str();
    let local_dir = resolve_local_flake_dir(Some(flake_ref));
    let all_systems = !self.current_system_only;
    let passthrough_args = self.passthrough.to_nix_args();

    // Auto-create flake.lock if missing
    ensure_flake_locked(local_dir.clone())?;

    // Load .xi.toml project config
    let project_config =
      project_config::load_project_config(local_dir.as_deref());

    if self.recursive {
      return self.run_recursive(flake_ref, sink);
    }

    // Task 12.1: the board, before anything starts.
    //
    // `print_step_result` below still reports each step as it settles,
    // which is the right shape for an append-only surface. What it cannot
    // do is show a step that has not started, because a step that has not
    // started has no result to hand it. So the plan is stated once, up
    // front, and every declared step has a row from that moment:
    // xi-output-views, "omitting a waiting step would understate the
    // work".
    //
    // Excluded rather than listed: the declared set is per invocation.
    // Each `--no-*` flag means `ci.rs` never spawns that step, so a row
    // for it would overstate the work instead.
    {
      let mut excluded: Vec<&str> = Vec::new();
      if self.no_lock_check {
        excluded.push("Lock check");
      }
      if self.no_health_check {
        excluded.push("Health check");
      }
      if self.no_eval {
        excluded.push(eval_step_name(all_systems));
      }
      if self.no_test {
        excluded.push("Eval tests");
      }
      if self.no_lib_eval {
        excluded.push("Eval lib");
      }
      if project_config.ci.extra_outputs.is_empty() {
        excluded.push("Extra outputs");
      }

      // Built from the same expressions the StepResults use, so a
      // declared row and the row that settles it cannot carry different
      // names. Two of them are decided at runtime: the eval label by the
      // flag, the build label by the resolved backend.
      if self.no_build {
        excluded.push(BUILD_STEP_NAME);
      }
      let declared: Vec<&str> = [
        "Lock check",
        "Health check",
        eval_step_name(all_systems),
        "Eval tests",
        "Eval lib",
        BUILD_STEP_NAME,
        "Extra outputs",
      ]
      .into_iter()
      .filter(|name| !excluded.contains(name))
      .collect();

      if let Some(board) = board.as_deref_mut() {
        // The pinned surface. The board is held still for the run and
        // every declared step has a row from this moment.
        board.declared(&declared);
      } else {
        // The append-only surface. The plan is stated once, because a
        // pipe cannot hold anything still and restating it per step
        // would be noise.
        let view = crate::pipeline_view::view(
          crate::pipeline_view::declared(&declared),
          crate::pipeline_view::Surface::Ci,
        );
        for line in Plain::bare().render_to_string(&view).lines() {
          sink.line(Stream::Out, line);
        }
      }
    }

    sink.blank(Stream::Out);
    sink.line(Stream::Out, "  Validate");

    // Task 14.3 deleted the `indicatif` spinner that used to animate here.
    // The phase still has to announce itself, and it announces itself on
    // the sink this crate already reports progress on - `info!` is what
    // "Using nix-fast-build backend" and "All N subflake(s) passed CI"
    // go out through. Re-emitting the spinner's caption as a print macro
    // would have added an ad-hoc stream write in the middle of the task
    // that removes them.
    info!("Running checks");

    // Phase 1: validation steps in parallel
    let phase1_results = {
      let flake_ref_owned = flake_ref.to_string();
      let no_lock = self.no_lock_check;
      let no_eval = self.no_eval;
      let no_health = self.no_health_check;
      let no_test = self.no_test;
      let no_lib = self.no_lib_eval;
      let no_ifd = self.no_ifd;
      let extra_names = project_config.ci.extra_outputs.clone();
      let doctor_config = project_config.doctor;
      // Moved rather than cloned: with the backend resolution gone,
      // nothing reads `project_config` after this line.
      let test_attr = project_config.test.run_tests_attr;

      std::thread::scope(|s| {
        // Lock check
        let lock_handle = if no_lock {
          None
        } else {
          let ref_clone = flake_ref_owned.clone();
          Some(s.spawn(move || step_lock_check(&ref_clone)))
        };

        // Eval all systems
        let eval_handle = if no_eval {
          None
        } else {
          let ref_clone = flake_ref_owned.clone();
          Some(s.spawn(move || {
            step_eval_all_systems(&ref_clone, all_systems, no_ifd, &extra_names)
          }))
        };

        // Health check
        let health_handle = if no_health {
          None
        } else {
          let ref_clone = flake_ref_owned.clone();
          let local_clone = local_dir.clone();
          Some(s.spawn(move || {
            step_health_check(
              &ref_clone,
              local_clone.as_deref(),
              &doctor_config,
            )
          }))
        };

        // Eval-time tests (runTests)
        let test_handle = if no_test {
          None
        } else {
          let ref_clone = flake_ref_owned.clone();
          let attr_clone = test_attr;
          Some(s.spawn(move || step_eval_tests(&ref_clone, &attr_clone)))
        };

        // Eval lib (deepSeq)
        let lib_handle = if no_lib {
          None
        } else {
          let ref_clone = flake_ref_owned.clone();
          Some(s.spawn(move || step_eval_lib(&ref_clone)))
        };

        // Collect results
        let lock_result = lock_handle.map(|h| {
          h.join().unwrap_or_else(|_| {
            StepResult {
              name:     "Lock check",
              status:   StepStatus::Fail("Thread panicked".to_string()),
              duration: std::time::Duration::ZERO,
              detail:   None,
            }
          })
        });

        #[allow(clippy::option_if_let_else)]
        let (eval_result, eval_json, extra_paths) = if let Some(h) = eval_handle
        {
          match h.join() {
            Ok((result, json, paths)) => (Some(result), json, paths),
            Err(_) => {
              (
                Some(StepResult {
                  name:     "Eval all systems",
                  status:   StepStatus::Fail("Thread panicked".to_string()),
                  duration: std::time::Duration::ZERO,
                  detail:   None,
                }),
                None,
                vec![],
              )
            },
          }
        } else {
          (None, None, vec![])
        };

        let health_result = health_handle.map(|h| {
          h.join().unwrap_or_else(|_| {
            StepResult {
              name:     "Health check",
              status:   StepStatus::Fail("Thread panicked".to_string()),
              duration: std::time::Duration::ZERO,
              detail:   None,
            }
          })
        });

        let test_result = test_handle.map(|h| {
          h.join().unwrap_or_else(|_| {
            StepResult {
              name:     "Eval tests",
              status:   StepStatus::Fail("Thread panicked".to_string()),
              duration: std::time::Duration::ZERO,
              detail:   None,
            }
          })
        });

        let lib_result = lib_handle.map(|h| {
          h.join().unwrap_or_else(|_| {
            StepResult {
              name:     "Eval lib",
              status:   StepStatus::Fail("Thread panicked".to_string()),
              duration: std::time::Duration::ZERO,
              detail:   None,
            }
          })
        });

        (
          lock_result,
          eval_result,
          // Task 2.2. The flake output tree `step_eval_all_systems`
          // already produced, carried out of the scope instead of dying
          // in the closure. The build stage below plans from it, so the
          // aggregate can say what it expected to realise without a
          // second `nix flake show`.
          eval_json,
          extra_paths,
          health_result,
          test_result,
          lib_result,
        )
      })
    };

    let (
      lock_result,
      eval_result,
      eval_json,
      extra_paths,
      health_result,
      test_result,
      lib_result,
    ) = phase1_results;

    // Print results sequentially.
    let mut all_results: Vec<StepResult> = Vec::new();

    if let Some(r) = lock_result {
      settle_on_board(&mut board, &r);
      print_step_result(&r, sink);
      all_results.push(r);
    }
    if let Some(r) = eval_result {
      settle_on_board(&mut board, &r);
      print_step_result(&r, sink);
      all_results.push(r);
    }
    if let Some(r) = health_result {
      settle_on_board(&mut board, &r);
      print_step_result(&r, sink);
      all_results.push(r);
    }
    if let Some(r) = test_result {
      settle_on_board(&mut board, &r);
      print_step_result(&r, sink);
      all_results.push(r);
    }
    if let Some(r) = lib_result {
      settle_on_board(&mut board, &r);
      print_step_result(&r, sink);
      all_results.push(r);
    }

    // Check for phase 1 failures
    let phase1_failures = all_results.iter().filter(|r| r.is_failure()).count();
    if phase1_failures > 0 && !self.continue_on_error {
      sink.blank(Stream::Out);
      sink.line(
        Stream::Out,
        format_args!(
          "  Validation failed ({phase1_failures} step(s)). Skipping build."
        ),
      );
      bail!("{phase1_failures} validation step(s) failed");
    }

    // Phase 2: build
    sink.blank(Stream::Out);
    if self.no_build {
      sink.line(Stream::Out, "  Build skipped (--no-build)");
    } else {
      sink.line(Stream::Out, "  Build");

      let build_start = Instant::now();

      // Task 2.13. The aggregate's argv does NOT carry this: it
      // enumerates inside Nix, which is what makes it one evaluation.
      // What the plan is for is `Plan::Aggregate`'s `expected`, because
      // `[BB-005]` cannot report "the others succeeded" without knowing
      // who the others were, and nix only opens a build row for
      // derivations it actually starts - a substituted output never
      // appears in the stream at all.
      //
      // Only `xi ci` can do this, and that asymmetry is measured rather
      // than assumed. `xi ci` already ran `nix flake show --json` for
      // its eval step, so the tree is free here. `xi build --all` runs
      // no flake show, and `measurement-eval-vs-build-split.md` puts a
      // second evaluation at 6 to 13 seconds on a clean source and
      // nineteen to twenty MINUTES on a dirty worktree. Buying
      // `expected` for that on the common developer path is not a
      // trade worth making, so `build --all` keeps the direct path and
      // reports no expectation.
      let expected = expected_outputs(eval_json.as_ref(), all_systems);

      let (step_name, build_result) = (
        BUILD_STEP_NAME,
        build_all_for_flake_ref(
          flake_ref,
          &passthrough_args,
          &self.extra_args,
          self.dry,
          crate::submit::Run {
            sink,
            submit: &crate::submit::Spawn,
            cache_root: &xi_core::dirs::xdg_cache_dir(),
            // `xi ci` has no `Monitor` to pass. Its live surface is a
            // `StepBoard`, which settles one row per CI step, and the
            // two are different abstractions: a board row says
            // "Build all: ok", a monitor draws the per-derivation graph
            // underneath it. Giving the build stage a region as well is
            // a design question about what `xi ci` should look like
            // while building, not plumbing, so it is not answered here.
            monitor: None,
          },
        ),
      );

      let build_step = match build_result {
        Ok(()) => {
          StepResult {
            name:     step_name,
            status:   StepStatus::Ok,
            duration: build_start.elapsed(),
            // Moved, not cloned: the two arms are exclusive, so only
            // one of them ever takes it.
            detail:   expected,
          }
        },
        Err(e) => {
          StepResult {
            name:     step_name,
            status:   StepStatus::Fail(format!("{e}")),
            duration: build_start.elapsed(),
            // Carried on the failure path too. "17 outputs expected" is
            // worth more beside a failure than beside a success: it is
            // the denominator for however many the stream named.
            detail:   expected,
          }
        },
      };

      settle_on_board(&mut board, &build_step);
      print_step_result(&build_step, sink);
      let build_failed = build_step.is_failure();
      all_results.push(build_step);

      if build_failed && !self.continue_on_error {
        bail!("Build failed");
      }

      // Extra outputs — only needed for devour-flake (nix-fast-build
      // already discovers and builds all outputs)
      // Unconditional now. The guard here was `!using_nfb`, because
      // nix-fast-build discovered and built every output itself; the
      // aggregate covers the categories the taxonomy knows, and
      // `[ci] extra_outputs` is exactly the list of things it does not.
      if !extra_paths.is_empty() {
        let extra_step =
          build_extra_outputs(&extra_paths, &passthrough_args, self.dry, sink);
        settle_on_board(&mut board, &extra_step);
        print_step_result(&extra_step, sink);
        let extra_failed = extra_step.is_failure();
        all_results.push(extra_step);

        if extra_failed && !self.continue_on_error {
          bail!("Extra outputs build failed");
        }
      }
    }

    // Summary
    let total_failures = all_results.iter().filter(|r| r.is_failure()).count();
    let total_passed = all_results
      .iter()
      .filter(|r| matches!(r.status, StepStatus::Ok))
      .count();
    let total_duration: std::time::Duration =
      all_results.iter().map(|r| r.duration).sum();

    sink.blank(Stream::Out);
    if total_failures == 0 {
      sink.line(
        Stream::Out,
        format_args!(
          "  All {total_passed} step(s) passed ({:.1}s)",
          total_duration.as_secs_f64()
        ),
      );
    } else {
      sink.line(
        Stream::Out,
        format_args!(
          "  {total_failures} of {} step(s) failed ({:.1}s)",
          all_results.len(),
          total_duration.as_secs_f64()
        ),
      );
      if let Some(board) = board {
        board.finish(true);
      }
      bail!("{total_failures} CI step(s) failed");
    }

    if let Some(board) = board {
      board.finish(false);
    }
    sink.blank(Stream::Out);
    Ok(())
  }

  /// Run CI pipeline recursively on all discovered subflakes.
  fn run_recursive(self, root_ref: &str, sink: &Sink) -> Result<()> {
    let local_dir = resolve_local_flake_dir(Some(root_ref));
    let Some(ref base_dir) = local_dir else {
      bail!(
        "--recursive requires a local flake reference, got remote ref: \
         {root_ref}"
      );
    };

    let subflake_dirs = discover_subflakes(base_dir)?;
    if subflake_dirs.is_empty() {
      bail!("No flake.nix files found under {}", base_dir.display());
    }

    info!(
      "Found {} flake(s) under {}",
      subflake_dirs.len(),
      base_dir.display()
    );

    let mut errors = Vec::new();

    for dir in &subflake_dirs {
      let flake_ref = if dir == Path::new(".") || dir == base_dir {
        root_ref.to_string()
      } else {
        let relative =
          dir.strip_prefix(base_dir).unwrap_or(dir).to_string_lossy();
        format!("path:{root_ref}?dir={relative}")
      };

      sink.blank(Stream::Out);
      sink.line(Stream::Out, format_args!("  Subflake: {flake_ref}"));

      let sub_args = Self {
        flake_ref:           Some(flake_ref.clone()),
        no_lock_check:       self.no_lock_check,
        no_eval:             self.no_eval,
        no_build:            self.no_build,
        no_ifd:              self.no_ifd,
        no_health_check:     self.no_health_check,
        no_test:             self.no_test,
        no_lib_eval:         self.no_lib_eval,
        current_system_only: self.current_system_only,
        recursive:           false,
        dry:                 self.dry,
        continue_on_error:   self.continue_on_error,
        backend:             self.backend.clone(),
        passthrough:         NixPassthroughArgs::default(),
        extra_args:          self.extra_args.clone(),
      };

      if let Err(e) = sub_args.run(sink) {
        if !self.continue_on_error {
          return Err(e);
        }
        errors.push((flake_ref, e));
      }
    }

    if errors.is_empty() {
      info!("All {} subflake(s) passed CI", subflake_dirs.len());
      Ok(())
    } else {
      for (ref_name, err) in &errors {
        tracing::error!("CI failed for {ref_name}: {err}");
      }
      bail!(
        "{} of {} subflake(s) failed CI",
        errors.len(),
        subflake_dirs.len()
      );
    }
  }
}

/// Print a step result.
///
/// Monochrome since task 14.2: the verdict was carried by both an ink and
/// the words `ok` / `warn` / `FAIL` / `skipped`, and only the words
/// survive a pipe, a log file or a terminal with no colour.
/// The eval step's name, which depends on the flag.
///
/// One of the two step names `xi ci` decides at runtime. Both the board's
/// declaration and the `StepResult` must use this, or the board declares
/// a row the run never settles. `the_board_declares_the_names_it_settles`
/// is the control for that.
const fn eval_step_name(all_systems: bool) -> &'static str {
  if all_systems {
    "Eval all systems"
  } else {
    "Eval current system"
  }
}

/// The build step's name.
///
/// A constant now rather than `build_step_name(&resolved)`. It used to
/// be the second of two runtime-decided row labels, computed from a
/// backend resolution so that the declared row and the row that settles
/// it could not disagree. With one build path there is nothing left to
/// resolve, and the two sites read the same constant instead.
///
/// It no longer names a tool. `devour-flake` was in the old label and
/// the mirror is xi's own, so naming the mechanism here would be the
/// kind of detail the operator cannot act on.
const BUILD_STEP_NAME: &str = "Build all";

/// What the aggregate expects to realise, as the build step's detail.
///
/// Task 2.13, and this is `Plan::Aggregate`'s `expected` reaching a
/// reader. `xi-build-plan` does the deciding; this only asks it and
/// renders the count.
///
/// `None` whenever there is no tree, which is `--no-eval` and an
/// evaluation that failed. An absent expectation is reported as absent
/// rather than as zero: "0 outputs" would be a claim about the flake,
/// and the honest statement is that nobody looked.
///
/// The count rather than the list. A flake with hundreds of outputs
/// would push the whole run off the screen, and the list is already
/// available to anyone who runs `xi show`.
fn expected_outputs(
  eval_json: Option<&serde_json::Value>,
  all_systems: bool,
) -> Option<String> {
  let tree = xi_build_plan::Tree::read(eval_json?)?;
  let systems = if all_systems {
    xi_build_plan::Systems::All
  } else {
    xi_build_plan::Systems::Only(vec![crate::current_nix_system()])
  };

  let request = xi_build_plan::Request {
    flake_ref: String::new(),
    shape: xi_build_plan::Shape::Everything {
      // The argv is built by `build_all_for_flake_ref` through
      // `flake-mirror`, so the planner is asked only for its
      // expectation and never for its words. An empty fragment is
      // honest about that: this plan's argv is not the one submitted.
      aggregate: xi_build_plan::Aggregate::new(Vec::new()),
    },
    systems,
    flags: xi_build_plan::Flags::submission(),
  };

  match xi_build_plan::plan(&request, &tree) {
    xi_build_plan::Plan::Aggregate {
      expected,
      unenumerated,
      ..
    } => {
      let n = expected.len();
      // The unenumerated count travels with it, because `expected` is
      // an incomplete list by construction: nix declines to descend
      // into `legacyPackages` and cannot force every attribute, and a
      // bare "17 outputs" would read as a census.
      if unenumerated.is_empty() {
        Some(format!("{n} output(s) expected"))
      } else {
        Some(format!(
          "{n} output(s) expected, {} subtree(s) not enumerated",
          unenumerated.len()
        ))
      }
    },
    _ => None,
  }
}

/// The row state a step result settles into.
///
/// `Skipped` becomes `SkipCause::NotApplicable` carrying the step's own
/// detail where it has one, because that is where `ci.rs` already puts
/// its reason ("remote flake, skipping health check"). A skip with no
/// stated reason would be a row that says it did not run and cannot say
/// why, which is the shape `SkipCause` exists to prevent.
fn row_state_of(result: &StepResult) -> xi_view::RowState {
  match &result.status {
    StepStatus::Ok => xi_view::RowState::Settled(xi_view::Outcome::Ok),
    StepStatus::Warn(_) => xi_view::RowState::Settled(xi_view::Outcome::Warn),
    StepStatus::Fail(_) => xi_view::RowState::Settled(xi_view::Outcome::Fail),
    StepStatus::Skipped => {
      xi_view::RowState::Skipped(xi_view::SkipCause::NotApplicable {
        because: result
          .detail
          .clone()
          .unwrap_or_else(|| "not applicable to this run".to_owned()),
      })
    },
  }
}

/// Report one settled step to the pinned board, when there is one.
fn settle_on_board(
  board: &mut Option<&mut dyn StepBoard>,
  result: &StepResult,
) {
  if let Some(board) = board.as_deref_mut() {
    board.settled(result.name, row_state_of(result));
  }
}

fn print_step_result(result: &StepResult, sink: &Sink) {
  let duration = format!("({:.1}s)", result.duration.as_secs_f64());
  let name = result.name;

  match &result.status {
    StepStatus::Ok => {
      sink.line(Stream::Out, format_args!("    {name} ok {duration}"));
    },
    StepStatus::Warn(msg) => {
      sink.line(Stream::Out, format_args!("    {name} warn {duration}"));
      sink.line(Stream::Out, format_args!("      {msg}"));
    },
    StepStatus::Fail(msg) => {
      sink.line(Stream::Out, format_args!("    {name} FAIL {duration}"));
      sink.line(Stream::Out, format_args!("      {msg}"));
    },
    StepStatus::Skipped => {
      sink.line(Stream::Out, format_args!("    {name} skipped"));
    },
  }

  if let Some(ref detail) = result.detail {
    sink.line(Stream::Out, format_args!("      {detail}"));
  }
}

#[cfg(test)]
mod tests {
  use super::expected_outputs;

  /// A minimal `nix flake show --json` shape, hand-written on purpose.
  ///
  /// `xi-build-plan` already tests `plan()` against a committed capture
  /// of a real tree, so the walk itself is covered there. What is
  /// covered HERE is only this wrapper: which branch it takes and what
  /// it renders. A real capture would test the same walk twice and
  /// couple this crate to the other one's fixture.
  fn tree() -> serde_json::Value {
    serde_json::json!({
      "packages": {
        "x86_64-linux": {
          "default": { "type": "derivation", "name": "a" },
          "other":   { "type": "derivation", "name": "b" }
        }
      }
    })
  }

  /// Scenario: with a tree, the step reports how many outputs the
  /// aggregate expects.
  #[test]
  fn a_tree_yields_a_count() {
    let detail = expected_outputs(Some(&tree()), false)
      .expect("a tree produces an expectation");

    assert!(detail.contains('2'), "{detail}");
    assert!(detail.contains("expected"), "{detail}");
  }

  /// Scenario: no tree reports NOTHING, not zero.
  ///
  /// This is the branch that matters. `--no-eval` and a failed
  /// evaluation both leave the JSON absent, and "0 output(s) expected"
  /// would be a claim about the flake rather than about what was
  /// looked at. An operator reading zero beside a successful build
  /// would reasonably think their flake declares nothing.
  #[test]
  fn an_absent_tree_reports_nothing_rather_than_zero() {
    assert_eq!(expected_outputs(None, false), None);
  }

  /// Scenario: a subtree nix declined to enumerate is counted beside
  /// the outputs, so the number cannot be read as a census.
  ///
  /// `legacyPackages` is the real case: nix returns an empty map
  /// because descending is too expensive, and `xi-build-plan` reports
  /// it as unenumerated rather than as zero outputs.
  #[test]
  fn an_unenumerated_subtree_is_reported_with_the_count() {
    let mut value = tree();
    value["legacyPackages"] = serde_json::json!({ "x86_64-linux": {} });

    let detail = expected_outputs(Some(&value), false)
      .expect("a tree produces an expectation");

    assert!(
      detail.contains("not enumerated"),
      "an incomplete list must not read as a census: {detail}"
    );
  }
}
