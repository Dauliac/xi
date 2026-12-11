//! Dispatch for the unified `xi deploy` verb (xi-fxgx.5.1).
//!
//! Resolves the decision tree's own inputs ([`Facts`]) from live host
//! state, then dispatches to the exact same code the verbs it replaces
//! call: `switch::prepare`/`record_activation_at`, via each scope's own
//! `Switch` subcommand, for a local activation; `push::orchestrate::execute`,
//! via [`push::orchestrate::run`], for a fleet rollout. The decision
//! tree itself ([`xi_deploy::decision`]) and the plan it resolves into
//! ([`xi_deploy::plan`]) are xi-fxgx.2's and xi-fxgx.3's own work; this
//! module is the glue between those pure functions and live state.

use std::{collections::BTreeSet, path::Path};

use color_eyre::{Result, eyre::bail};
use xi_core::{
  command::ElevationStrategy,
  flake_output::FlakeOutput,
  installable::InstallableArgs,
  nixlog::Monitor,
  sink::{Sink, Stream},
  sources::{Scope, deployment::SystemDeploymentKind},
};
use xi_deploy::{
  decision::{Decision, RefuseReason},
  fleet_digest,
  plan::{
    resolve_build_mode,
    resolve_plan,
    resolve_requested_targets,
    run_or_preview,
  },
  push,
  push::engine::Nix,
  scope::disambiguate_scope,
  unified_args::{DeployArgs, DeployMechanism, DeployScope},
};

/// Run `xi deploy`: resolve the scope(s) to govern, then dispatch each
/// one through [`run_for_scope`]. `--scope all` runs both in sequence.
///
/// `monitor` is the composition root's live region, and it is passed by
/// `&mut Option` because the region can only be spent once: `Driver`'s
/// `finish` takes the region out, after which it draws nothing and
/// writes nothing. So `--scope all` gives it to the first scope that
/// activates locally and `None` to the second, which then appends
/// through the sink - the fallback every one of these verbs already has
/// for a pipe. Handing a spent region to the second scope would lose its
/// build log to both surfaces.
///
/// # Errors
///
/// Propagates a scope-resolution, fact-gathering, or dispatch failure.
pub fn run(
  args: &DeployArgs,
  elevation: &ElevationStrategy,
  sink: &Sink,
  monitor: &mut Option<&mut dyn Monitor>,
) -> Result<()> {
  if maybe_bootstrap_adopt(args, elevation, sink, monitor)? {
    return Ok(());
  }

  for scope in resolve_scopes(args)? {
    run_for_scope(args, scope, elevation, sink, monitor)?;
  }
  Ok(())
}

/// `path`'s current git branch, read directly via `git symbolic-ref`
/// rather than relying on xi's own `main` default: the bootstrap
/// adoption below has no other way to know a checkout actually tracks
/// `master` (or anything else) instead, and guessing wrong fails the
/// clone with "the remote has no branch `main`" rather than adopting.
///
/// `None` for anything that is not a git checkout at all (a tarball
/// flake, a detached-HEAD checkout) - xi's own default/`.xi.toml`
/// resolution still applies in that case, unchanged.
fn detect_branch(path: &Path) -> Option<String> {
  let branch = xi_git::Git::resolve()?.current_branch(path)?;
  // The seam reads the branch with `rev-parse --abbrev-ref HEAD`, which
  // answers the literal "HEAD" on a detached checkout where the
  // `symbolic-ref` this used to call failed outright. The contract
  // above promises `None` there, and a bogus branch name would be
  // worse than no answer: it reaches the clone as
  // `--branch HEAD` and fails with "the remote has no branch HEAD".
  // So the filter is what keeps the promise after the move to the
  // seam (xi-git-one-seam GS-001, enforced by the xtask seam gate).
  (branch != "HEAD").then_some(branch)
}

/// The output key and candidate attribute name(s) that would name
/// *this* host under `scope`'s own flake output, tried in the same
/// priority order `xi system`/`xi home` already resolve a bare
/// hostname/user against
/// ([`xi_core::installable::resolve_toplevel`]'s `<output>.<hostname>`
/// for System; `xi_home::home`'s own `user@host` then bare `user`
/// fallback for Home). Empty when detection itself fails (no known
/// system mechanism, or `$USER`/hostname unavailable) - there is
/// nothing to match against, not a reason to guess.
fn host_output_candidates(scope: Scope) -> Vec<(FlakeOutput, String)> {
  match scope {
    Scope::System => {
      let Ok(hostname) = xi_core::util::get_hostname(None) else {
        return Vec::new();
      };
      let output = match SystemDeploymentKind::detect() {
        SystemDeploymentKind::NixOs => FlakeOutput::NixosConfigurations,
        SystemDeploymentKind::Darwin => FlakeOutput::DarwinConfigurations,
        SystemDeploymentKind::SystemManager => FlakeOutput::SystemConfigs,
        SystemDeploymentKind::None => return Vec::new(),
      };
      vec![(output, hostname)]
    },
    Scope::User => {
      let (Ok(user), Ok(hostname)) =
        (std::env::var("USER"), xi_core::util::get_hostname(None))
      else {
        return Vec::new();
      };
      vec![
        (
          FlakeOutput::HomeConfigurations,
          format!("{user}@{hostname}"),
        ),
        (FlakeOutput::HomeConfigurations, user),
      ]
    },
  }
}

/// Whether `flake_ref`'s flake declares an output matching `scope`'s
/// own host-identifying attribute - the signal that this flake is
/// actually meant for *this* machine, not just any flake that happens
/// to have a `flake.nix`. Checked the same way `xi home`'s own
/// auto-detection does (`x: x ? "name"` against the output category's
/// attrset), which also sidesteps `@` in `user@host` being awkward to
/// spell as a literal flake attribute path.
///
/// Returns the matched attribute path for the confirmation prompt, or
/// `None` when detection failed or nothing matched.
fn matching_host_output(flake_ref: &str, scope: Scope) -> Option<String> {
  let nix = push::engine::CliNix;
  host_output_candidates(scope)
    .into_iter()
    .find_map(|(output, name)| {
      let key = output.as_str();
      let apply = format!(r#"x: x ? "{name}""#);
      let matched = nix
        .eval_json(&format!("{flake_ref}#{key}"), Some(&apply))
        .ok()?
        == Some(serde_json::Value::Bool(true));
      matched.then(|| format!("{key}.{name}"))
    })
}

/// The bare, no-flag `xi deploy` with nothing adopted anywhere: rather
/// than immediately refusing and naming `--adopt` (the ordinary
/// behaviour, still exactly what happens once any flag below makes
/// this not match, or neither scope's flake output matches this
/// host), adopt `cwd` - System first, then User, each only when
/// [`matching_host_output`] actually finds this host under its own
/// output - exactly as `--adopt <cwd>` would, then dispatch through
/// the normal path.
///
/// No confirmation prompt: the operator already ran this command
/// deliberately, and [`matching_host_output`] matching this host's
/// own hostname/user is already the actual safety check - a stray
/// `xi deploy` in some unrelated flake checkout never matches at all,
/// so there is nothing left for a prompt to catch. System still goes
/// through its own sudo/pkexec prompt before anything privileged
/// runs, which is the real confirmation that matters.
///
/// Returns `true` once this has fully handled the run (adopted one
/// scope and dispatched it), in which case the caller must not also
/// run its own resolution. Returns `false` when the invocation does
/// not match this bootstrap shape at all - any explicit `--scope`,
/// `--adopt`, `--no-adopt`, or positional, a scope already adopted,
/// or `cwd`'s flake naming neither host - leaving every other
/// existing codepath untouched.
///
/// # Errors
///
/// Propagates the adopted scope's own dispatch failure.
fn maybe_bootstrap_adopt(
  args: &DeployArgs,
  elevation: &ElevationStrategy,
  sink: &Sink,
  monitor: &mut Option<&mut dyn Monitor>,
) -> Result<bool> {
  let bootstrap_shape = args.scope.is_none()
    && !args.sources.adopt
    && !args.sources.no_adopt
    && args.targets.is_empty()
    && args.target.is_empty();

  if !bootstrap_shape || is_adopted(Scope::System) || is_adopted(Scope::User) {
    return Ok(false);
  }

  let cwd = std::env::current_dir()?;
  let cwd_display = cwd.display().to_string();
  let branch = detect_branch(&cwd);

  // Prose, not a bracketed badge: a delimiter is the design system's
  // decision and `xtask arch` scores one typed here as a presentation
  // byte outside the layers. The sentence needs no bracket to read.
  for (scope, sudo_note) in [
    (Scope::System, " Root is required, so this re-execs."),
    (Scope::User, ""),
  ] {
    let Some(matched_attr) = matching_host_output(&cwd_display, scope) else {
      continue;
    };

    sink.line(
      Stream::Out,
      format!(
        "> Nothing is adopted yet. {cwd_display}#{matched_attr} names this \
         host - adopting it as the {scope} source and deploying.{sudo_note}"
      ),
    );

    // System needs root for the build step at least (xi-8e2q); re-exec
    // the whole process now, spelling the confirmed decision out
    // explicitly on the re-exec's own argv. `SystemRebuildArgs::rebuild`
    // would otherwise self-elevate on its own, later, re-running
    // whatever the human actually typed (a bare `xi deploy`) - which
    // has no memory of this function's in-memory `adopting` value, so
    // the re-exec would silently lose the adoption and refuse instead.
    if scope == Scope::System
      && !nix::unistd::Uid::effective().is_root()
      && !matches!(elevation, ElevationStrategy::None)
    {
      // `targets` is a `trailing_var_arg`: once clap sees the first
      // positional, every later token - including `--branch master` -
      // is swallowed into it literally instead of being parsed as a
      // flag. Every flag has to precede `cwd_display`, the positional.
      let mut adopt_args = vec!["deploy".to_owned(), "--adopt".to_owned()];
      if let Some(branch) = &branch {
        adopt_args.push("--branch".to_owned());
        adopt_args.push(branch.clone());
      }
      adopt_args.push(cwd_display);
      xi_core::util::self_elevate_once_with_args(elevation.clone(), adopt_args);
    }

    let mut adopting = args.clone();
    adopting.sources.adopt = true;
    adopting.sources.branch = branch;
    adopting.targets = vec![cwd_display];
    run_for_scope(&adopting, scope, elevation, sink, monitor)?;
    return Ok(true);
  }

  Ok(false)
}

/// Which scope(s) `xi deploy` governs for this invocation.
///
/// An explicit `--scope` always wins. Otherwise System wins whenever
/// it is adopted, full stop, ahead of `cwd` disambiguation: on a host
/// where system-manager/NixOS embeds this user's home-manager (the
/// common case `--scope system`'s own activation already covers both
/// halves of), a bare `xi deploy` run from inside the dotfiles
/// checkout used to silently resolve to the *smaller* half - user
/// scope alone - purely because `cwd` happened to match its recorded
/// `working_dir`. Wiring the embedding is the operator's job (as
/// system-manager/NixOS's own module composition already does here);
/// once it is done, System activating is the one command that also
/// activates the embedded home-manager as part of it, so it is the
/// answer "which scope did I mean" should give by default. `cwd`
/// disambiguation (`xi-deploy-unified-verb/spec.md`'s "`cwd`
/// disambiguates scope, not destination" requirement) still answers
/// for a host where System is not adopted at all - a pure
/// home-manager machine, or mid-`--adopt` for System specifically.
/// Failing both, whichever scope is actually adopted; failing that
/// (neither adopted, with no `cwd` match), `System` - the decision
/// tree's own refusal naming `--adopt` is a clearer answer for an
/// unadopted scope than silently guessing which one the operator
/// meant.
fn resolve_scopes(args: &DeployArgs) -> Result<Vec<Scope>> {
  Ok(match args.scope {
    Some(DeployScope::System) => vec![Scope::System],
    Some(DeployScope::User) => vec![Scope::User],
    Some(DeployScope::All) => vec![Scope::System, Scope::User],
    None if is_adopted(Scope::System) => vec![Scope::System],
    None => {
      let cwd = std::env::current_dir()?;
      disambiguate_scope(&cwd)?.map_or_else(
        || {
          let adopted: Vec<Scope> = [Scope::System, Scope::User]
            .into_iter()
            .filter(|&scope| is_adopted(scope))
            .collect();
          match adopted.as_slice() {
            [one] => vec![*one],
            _ => vec![Scope::System],
          }
        },
        |scope| vec![scope],
      )
    },
  })
}

/// Whether `scope` has a source configured at all, per
/// [`push::context::resolve_context`] - the same check a push already
/// refuses on with no sources configured.
fn is_adopted(scope: Scope) -> bool {
  push::context::resolve_context(scope).is_ok()
}

/// Resolve the decision tree's inputs for `scope` from live host state,
/// resolve the plan, and either dispatch it or - under `--dry` - print
/// it instead.
///
/// With `--reattach` set, bypasses all of that and dispatches straight
/// to [`push::reattach::run`], mirroring [`push::orchestrate::run`]'s
/// own precedent exactly: a reattach is about a push already in
/// flight, not a new activation decision, so neither fact-gathering
/// nor the decision tree's local-vs-fleet resolution has any reason to
/// run for it.
///
/// # Errors
///
/// With `--reattach` set, propagates [`push::reattach::run`]'s error
/// instead of anything below. Otherwise propagates a fact-gathering or
/// dispatch failure.
fn run_for_scope(
  args: &DeployArgs,
  scope: Scope,
  elevation: &ElevationStrategy,
  sink: &Sink,
  monitor: &mut Option<&mut dyn Monitor>,
) -> Result<()> {
  if let Some(id) = &args.reattach {
    // A reattach's receipts live under the scope's state dir regardless
    // of whether that scope currently has sources configured, so this
    // reads `ScopePaths` directly rather than going through
    // `gather_facts`/`resolve_plan`, which would run fact-gathering and
    // decision-tree resolution a reattach has no reason to need.
    let state_dir =
      xi_core::sources::config::ScopePaths::resolve(scope).state_dir;
    return push::reattach::run(
      id,
      &state_dir,
      &push::engine::SshTransport,
      sink,
    );
  }

  let deploy_scope = match scope {
    Scope::System => DeployScope::System,
    Scope::User => DeployScope::User,
  };

  let (facts, known_targets) = gather_facts(args, scope);
  let plan = resolve_plan(args, &facts, &known_targets, deploy_scope);
  let requested = resolve_requested_targets(args, &known_targets);

  run_or_preview(args, &plan, sink, || {
    match &plan.decision {
      Decision::Refuse(RefuseReason::NotAdopted) => {
        bail!(
          "{scope} has no adopted source; run `xi deploy --adopt <remote>` \
           for this scope first"
        )
      },
      Decision::ActivateLocal(_) => {
        dispatch_local(
          args,
          scope,
          plan.mechanism,
          &requested,
          elevation.clone(),
          sink,
          monitor.take(),
        )
      },
      // The region stops here, and the path it stops on is
      // `push::orchestrate::execute`: a rollout is N remote builds whose
      // logs arrive over ssh, while the region models one local
      // dependency graph over one set of reserved rows. What that should
      // draw for a fleet is its own question, and bead xi-u3kj records
      // it rather than having this call site invent an answer.
      Decision::RolloutFleet { targets, .. } => {
        warn_fleet_drops_override_input(args);
        push::orchestrate::run(&push_args(args, scope, targets.clone()), sink)
      },
    }
  })
}

/// Take back the override-input report when the rollout turns out to be
/// a fleet one.
///
/// [`push::args::PushArgs`] carries no nix passthrough at all, so the
/// fleet build path forwards neither `--override-input` nor any other
/// passthrough flag: those targets build from `flake.lock`. The
/// per-invocation override report is printed while config is loaded,
/// long before the local-versus-fleet decision exists, so without this
/// the report would claim a substitution that this path never makes.
///
/// Dropping the passthrough on the fleet path is a pre-existing gap, not
/// something this warning creates; the warning only stops the report
/// lying about it.
fn warn_fleet_drops_override_input(args: &DeployArgs) {
  let overrides = args.passthrough.effective_override_input();

  if overrides.is_empty() {
    return;
  }

  let names = overrides
    .iter()
    .map(|(name, _)| name.as_str())
    .collect::<Vec<_>>()
    .join(", ");

  tracing::warn!(
    "not applying override_input ({names}) to a fleet rollout: the fleet \
     build path forwards no nix passthrough flags, so these targets build \
     from flake.lock"
  );
}

/// Gather [`xi_deploy::decision::Facts`] for `scope` from live state:
/// adoption via [`push::context::resolve_context`], dirtiness via
/// [`xi_core::sources::conflict::inspect_working_tree`], the fleet
/// inventory and discovered flake-deploy outputs via the same
/// [`push::config`]/[`push::discover`] modules `xi push` already
/// reads, and `fleet-digest` freshness via [`fleet_digest`]. Also
/// returns the known target name set (inventory hosts plus discovered
/// targets) [`resolve_requested_targets`] checks a bare positional
/// against.
///
/// A scope with no recorded source at all is not fatal: with an
/// explicit `--adopt` and a positional remote, the scope is treated as
/// adopted here so the tree can resolve a first-time bootstrap to a
/// local activation (`switch::prepare`'s own case 1 does the actual
/// adopting once [`dispatch_local`] reaches it); otherwise the tree
/// refuses, naming `--adopt`, exactly as the spec requires. A flake
/// evaluation failure during discovery degrades to "no flake-deploy
/// outputs" rather than failing `xi deploy` outright - discovery here
/// feeds a routing decision, not a build.
fn gather_facts(
  args: &DeployArgs,
  scope: Scope,
) -> (xi_deploy::decision::Facts, BTreeSet<String>) {
  use xi_deploy::decision::Facts;

  let Ok(context) = push::context::resolve_context(scope) else {
    let adopting_now = args.sources.adopt && !args.targets.is_empty();
    return (
      Facts {
        scope_adopted: adopting_now,
        ..Facts::default()
      },
      BTreeSet::new(),
    );
  };

  let flake_ref = context.sources_dir.display().to_string();
  let nix = push::engine::CliNix;

  let tree_dirty = context.working_dir.as_deref().is_some_and(|working_dir| {
    xi_core::sources::conflict::inspect_working_tree(working_dir)
      .is_ok_and(|tree| tree.is_dirty())
  });

  let xi_toml_path = Path::new(".xi.toml");
  let inventory =
    push::config::PushConfig::from_toml_file(xi_toml_path).unwrap_or_default();
  let inventory_configured = !inventory.hosts.is_empty();

  let discovered =
    push::discover::discover(&nix, &flake_ref).unwrap_or_default();
  let colmena_hive_present =
    push::discover::has_colmena_hive(&nix, &flake_ref).unwrap_or(false);

  let my_hostname = xi_core::util::get_hostname(None).ok();
  let host_is_fleet_member = resolve_host_is_fleet_member(
    my_hostname.as_deref(),
    &inventory,
    &discovered,
  );
  let flake_deploy_outputs_present =
    !discovered.is_empty() || colmena_hive_present;

  let mut known_targets: BTreeSet<String> = inventory
    .hosts
    .iter()
    .map(|host| host.name.clone())
    .collect();
  known_targets
    .extend(discovered.iter().map(|target| target.addr.name.clone()));

  let fleet_digest_unchanged = fleet_digest::resolve_fleet_digest_unchanged(
    xi_toml_path,
    &known_targets.iter().cloned().collect::<Vec<_>>(),
    args.backend.as_str(),
    &format!("{:?}", resolve_build_mode(args)),
  );

  (
    Facts {
      requested_targets: Vec::new(), // overwritten by resolve_plan
      host_is_fleet_member,
      scope_adopted: true,
      tree_dirty,
      inventory_configured,
      flake_deploy_outputs_present,
      fleet_digest_unchanged,
    },
    known_targets,
  )
}

/// Whether `hostname` identifies this host as a fleet member: either a
/// `.xi.toml` inventory entry (push's own remote-destination list), or
/// the name of a flake-discovered target (`nixosConfigurations.<name>`
/// and friends) - the common dotfiles pattern of one flake declaring a
/// config per machine, with no separate push inventory at all. Either
/// match means this host has its own config to activate locally rather
/// than being lumped into a fleet rollout that also targets every
/// *other* discovered name. A `None` hostname (hostname lookup failed)
/// resolves to `false`.
fn resolve_host_is_fleet_member(
  hostname: Option<&str>,
  inventory: &push::config::PushConfig,
  discovered: &[push::discover::PushTarget],
) -> bool {
  let Some(hostname) = hostname else {
    return false;
  };
  inventory
    .hosts
    .iter()
    .any(|host| host.name == hostname || host.ssh == hostname)
    || discovered.iter().any(|target| target.addr.name == hostname)
}

/// Dispatch a local activation for `scope`: resolve the installable
/// positional (when the decision tree left `requested` empty - a
/// non-empty `requested` means `--local` forced a local activation
/// despite a resolved fleet-target list, which has nothing to build
/// locally from, so the recorded source is used instead), then
/// dispatch to the exact same `Switch` subcommand - and therefore the
/// same `switch::prepare`/`record_activation_at` code path - the
/// standalone verb it replaces already calls. `monitor` is the live
/// region the composition root opened, handed on for the same reason:
/// one code path that draws or does not draw depending on which verb
/// reached it is a difference in spelling, not in behaviour.
///
/// # Errors
///
/// Propagates whatever the dispatched verb's own `run` returns, or an
/// error naming `--mechanism` when `scope` is `System` and no
/// mechanism could be detected.
fn dispatch_local(
  args: &DeployArgs,
  scope: Scope,
  mechanism: Option<DeployMechanism>,
  requested: &[String],
  elevation: ElevationStrategy,
  sink: &Sink,
  monitor: Option<&mut dyn Monitor>,
) -> Result<()> {
  let installable = if requested.is_empty() {
    match args.targets.as_slice() {
      [one] => InstallableArgs::from_positional(one),
      _ => InstallableArgs::Unspecified,
    }
  } else {
    InstallableArgs::Unspecified
  };

  match scope {
    Scope::User => home_args(args, installable).run(sink, monitor),
    Scope::System => {
      match mechanism {
        // The renderer is the second caller of `OsArgs::run` paying
        // for the first. `xi deploy` always builds `OsSubcommand::Switch`,
        // which streams a build and renders no view, so this argument is
        // never read on this path. It is passed rather than faked because
        // `crate::live::renderer()` is the one answer this process has to
        // "how should output look", and a second spelling here would be a
        // second answer.
        //
        // The monitor arrives the same way, from the region
        // `interface.rs` opened for this verb. It has to: `Switch` is
        // hidden behind `__deploy_internal_switch`, so `xi deploy` is
        // the only spelling of an activation left, and a `None` here
        // would mean `xi os test` draws a graph while
        // `xi deploy --local` does not, over the same `nix build` of the
        // same toplevel through the same `execute_build`.
        Some(DeployMechanism::Nixos) => {
          os_args(args, installable).run(
            elevation,
            sink,
            &crate::live::renderer(),
            monitor,
          )
        },
        Some(DeployMechanism::Darwin) => {
          darwin_args(args, installable).run(elevation, sink, monitor)
        },
        Some(DeployMechanism::SystemManager) => {
          system_args(args, installable).run(elevation, sink)
        },
        None => {
          bail!(
            "could not detect a system activation mechanism for this host; \
             pass --mechanism explicitly"
          )
        },
      }
    },
  }
}

const fn update_args_default() -> xi_core::update::UpdateArgs {
  xi_core::update::UpdateArgs {
    update_all:   false,
    update_input: None,
  }
}

fn os_args(
  args: &DeployArgs,
  installable: InstallableArgs,
) -> xi_nixos::args::OsArgs {
  xi_nixos::args::OsArgs {
    subcommand: xi_nixos::args::OsSubcommand::Switch(
      xi_nixos::args::OsRebuildActivateArgs {
        rebuild:              xi_nixos::args::OsRebuildArgs {
          common:             xi_core::args::CommonRebuildArgs {
            dry: false,
            ask: args.ask,
            installable,
            sources: args.sources.clone(),
            out_link: args.out_link.clone(),
            diff: args.diff.clone(),
            passthrough: args.passthrough.clone(),
            cache: args.cache.clone(),
          },
          update_args:        update_args_default(),
          hostname:           None,
          specialisation:     None,
          no_specialisation:  false,
          install_bootloader: false,
          extra_args:         Vec::new(),
          bypass_root_check:  false,
          target_host:        None,
          build_host:         None,
          no_validate:        false,
        },
        show_activation_logs: args.show_activation_logs,
      },
    ),
  }
}

fn darwin_args(
  args: &DeployArgs,
  installable: InstallableArgs,
) -> xi_darwin::args::DarwinArgs {
  xi_darwin::args::DarwinArgs {
    subcommand: xi_darwin::args::DarwinSubcommand::Switch(
      xi_darwin::args::DarwinRebuildArgs {
        common:               xi_core::args::CommonRebuildArgs {
          dry: false,
          ask: args.ask,
          installable,
          sources: args.sources.clone(),
          out_link: args.out_link.clone(),
          diff: args.diff.clone(),
          passthrough: args.passthrough.clone(),
          cache: args.cache.clone(),
        },
        update_args:          update_args_default(),
        hostname:             None,
        extra_args:           Vec::new(),
        bypass_root_check:    false,
        show_activation_logs: args.show_activation_logs,
        build_host:           None,
      },
    ),
  }
}

fn home_args(
  args: &DeployArgs,
  installable: InstallableArgs,
) -> xi_home::args::HomeArgs {
  xi_home::args::HomeArgs {
    subcommand: xi_home::args::HomeSubcommand::Switch(
      xi_home::args::HomeRebuildArgs {
        common:               xi_core::args::CommonRebuildArgs {
          dry: false,
          ask: args.ask,
          installable,
          sources: args.sources.clone(),
          out_link: args.out_link.clone(),
          diff: args.diff.clone(),
          passthrough: args.passthrough.clone(),
          cache: args.cache.clone(),
        },
        update_args:          update_args_default(),
        configuration:        None,
        specialisation:       None,
        no_specialisation:    false,
        extra_args:           Vec::new(),
        backup_extension:     None,
        show_activation_logs: args.show_activation_logs,
        build_host:           None,
      },
    ),
  }
}

fn system_args(
  args: &DeployArgs,
  installable: InstallableArgs,
) -> crate::system::args::SystemArgs {
  crate::system::args::SystemArgs {
    subcommand: crate::system::args::SystemSubcommand::Switch(
      crate::system::args::SystemRebuildArgs {
        common:               xi_core::args::CommonRebuildArgs {
          dry: false,
          ask: args.ask,
          installable,
          sources: args.sources.clone(),
          out_link: args.out_link.clone(),
          diff: args.diff.clone(),
          passthrough: args.passthrough.clone(),
          cache: args.cache.clone(),
        },
        update_args:          update_args_default(),
        hostname:             None,
        extra_args:           Vec::new(),
        bypass_root_check:    false,
        show_activation_logs: args.show_activation_logs,
      },
    ),
  }
}

/// Build the [`push::args::PushArgs`] a fleet-rollout decision
/// dispatches to, from the subset of `args`' flags `DeployArgs`
/// unions in from `push`'s own surface.
fn push_args(
  args: &DeployArgs,
  scope: Scope,
  targets: Vec<String>,
) -> push::args::PushArgs {
  push::args::PushArgs {
    targets,
    on: args.on.clone(),
    backend: args.backend,
    phase: args.phase.clone(),
    mode: args.mode,
    remote_build: args.remote_build,
    sources_transport: args.sources_transport,
    retry: args.retry,
    magic_rollback: args.magic_rollback,
    parallel: args.parallel,
    interactive_sudo: args.interactive_sudo,
    copy_via: args.copy_via,
    fail_fast: args.fail_fast,
    force_dirty: args.sources.force_dirty,
    build_strategy: args.build_strategy,
    build_only: args.build_only,
    from_manifest: args.from_manifest.clone(),
    scope: match scope {
      Scope::System => push::args::PushScope::System,
      Scope::User => push::args::PushScope::User,
    },
    reattach: args.reattach.clone(),
    notify: args.notify.clone(),
  }
}

#[cfg(test)]
mod tests {
  use clap::Parser;

  use super::*;

  #[derive(Debug, Parser)]
  struct TestCli {
    #[command(flatten)]
    args: DeployArgs,
  }

  /// Answers only a `nixosConfigurations` output, mirroring the common
  /// dotfiles pattern this fixture regression-tests: one flake, one
  /// `nixosConfigurations.<name>` per machine, no push inventory at
  /// all (`crates/xi-deploy/src/push/discover.rs`'s own
  /// `SystemConfigsFixtureNix` test fixture, adapted).
  struct NixosConfigurationsFixtureNix;

  impl push::engine::Nix for NixosConfigurationsFixtureNix {
    fn eval_json(
      &self,
      installable: &str,
      _apply: Option<&str>,
    ) -> Result<Option<serde_json::Value>> {
      if installable == ".#nixosConfigurations" {
        Ok(Some(serde_json::json!(["gary", "spongebob"])))
      } else {
        Ok(None)
      }
    }

    fn build(&self, _installable: &str) -> Result<String> {
      Ok(String::new())
    }
  }

  /// Regression for the bug report behind this change: a dotfiles
  /// flake declaring `nixosConfigurations.gary` and
  /// `.spongebob`, with no `.xi.toml` inventory, must recognize the
  /// local hostname as a fleet member when it matches one of the
  /// *discovered* names, not only an inventory entry - otherwise `xi
  /// deploy` on host `gary` rolls out to both hosts instead of
  /// activating `gary` alone.
  #[test]
  fn a_hostname_matching_a_discovered_target_name_is_a_fleet_member() {
    let discovered =
      push::discover::discover(&NixosConfigurationsFixtureNix, ".")
        .expect("discovers");
    let inventory = push::config::PushConfig::default();

    assert!(resolve_host_is_fleet_member(
      Some("gary"),
      &inventory,
      &discovered
    ));
    assert!(resolve_host_is_fleet_member(
      Some("spongebob"),
      &inventory,
      &discovered
    ));
    assert!(!resolve_host_is_fleet_member(
      Some("elsewhere"),
      &inventory,
      &discovered
    ));
  }

  /// Existing behavior preserved: an inventory entry still counts, even
  /// with nothing discovered from the flake.
  #[test]
  fn a_hostname_matching_an_inventory_host_is_still_a_fleet_member() {
    let inventory = push::config::PushConfig {
      hosts: vec![push::config::PushHost {
        name:              "web1".to_owned(),
        ssh:               "web1.example.com".to_owned(),
        remote_build:      None,
        backend:           None,
        retry_attempts:    None,
        sources_transport: None,
      }],
      ..push::config::PushConfig::default()
    };

    assert!(resolve_host_is_fleet_member(Some("web1"), &inventory, &[]));
    assert!(!resolve_host_is_fleet_member(
      Some("elsewhere"),
      &inventory,
      &[]
    ));
  }

  /// No hostname at all (lookup failed) never claims fleet membership.
  #[test]
  fn no_hostname_is_never_a_fleet_member() {
    let inventory = push::config::PushConfig::default();
    assert!(!resolve_host_is_fleet_member(None, &inventory, &[]));
  }

  // Task xi-6mf6.2.1: push_args() passes the seven push-only flags
  // through from DeployArgs instead of hardcoding placeholders.
  #[test]
  fn push_args_carries_the_seven_push_only_flags_unchanged() {
    let cli = TestCli::try_parse_from([
      "xi",
      "--sources-transport",
      "target-pull",
      "--retry",
      "5",
      "--build-strategy",
      "batched",
      "--build-only",
      "--from-manifest",
      "/tmp/push-manifest.json",
      "--reattach",
      "push-123",
      "--notify",
      "echo done",
    ])
    .expect("parses");

    let built = push_args(&cli.args, Scope::System, Vec::new());

    assert_eq!(built.sources_transport, cli.args.sources_transport);
    assert_eq!(built.retry, cli.args.retry);
    assert_eq!(built.build_strategy, cli.args.build_strategy);
    assert_eq!(built.build_only, cli.args.build_only);
    assert_eq!(built.from_manifest, cli.args.from_manifest);
    assert_eq!(built.reattach, cli.args.reattach);
    assert_eq!(built.notify, cli.args.notify);
  }
}
