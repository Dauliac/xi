//! BDD: contract for the `xi-sources-conflict` capability
//! (openspec/changes/xi-sources-conflict/specs/xi-sources-conflict/spec.md).
//!
//! One test per SC-X-* criterion in
//! `openspec/changes/xi-sources-conflict/proposal.md`, named after it, so
//! a failure here names exactly one broken requirement.
//!
//! These drive real git repositories in a temp dir rather than the pure
//! relation table the unit tests in `sources::conflict` cover: the
//! criteria are about what happens to files on disk, and a fake repo
//! cannot show that the sync left `.git` alone or that the state dir came
//! out byte-identical.

#![expect(clippy::expect_used, clippy::panic, reason = "Fine in tests")]

use std::{
  collections::BTreeMap,
  fs,
  os::unix::fs::symlink,
  path::{Path, PathBuf},
  process::Command,
};

use tempfile::TempDir;
use xi_core::sources::{
  GitopsHealth,
  SOURCES_SCHEMA_VERSION,
  Scope,
  SourcesContext,
  SourcesId,
  SourcesStatus,
  config::SyncMode,
  conflict::{
    AutoSync,
    ConflictError,
    DiffDisclosure,
    EvaluationInput,
    EvaluationSource,
    FORCE_DIRTY_FLAG,
    ObservedRefs,
    PostAdvance,
    SourcesDiffResponse,
    SyncOutcome,
    SyncRequest,
    VerbStatus,
    apply_auto_sync,
    check_working_dir_git,
    check_write_target,
    post_advance,
    resolve_evaluation_source,
    sync,
    three_way_diff,
  },
  secrets::{SecretSpec, UploadAt},
  write_state_file,
};

const REMOTE: &str = "https://git.example/config";

/// What `xi <scope> switch` would name in a refusal.
const WHAT: &str = "xi home switch";

// ---------------------------------------------------------------------------
// Fixture
// ---------------------------------------------------------------------------

fn git(at: &Path, args: &[&str]) -> String {
  let out = Command::new("git")
    .arg("-C")
    .arg(at)
    .args([
      "-c",
      "user.email=t@e",
      "-c",
      "user.name=t",
      "-c",
      "commit.gpgsign=false",
    ])
    .args(args)
    .output()
    .expect("run git");
  assert!(
    out.status.success(),
    "git {args:?} failed in {}: {}",
    at.display(),
    String::from_utf8_lossy(&out.stderr)
  );
  String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn head(at: &Path) -> String {
  git(at, &["rev-parse", "HEAD"])
}

/// Every file under `root`, `.git` excluded, as path to bytes.
///
/// The SC-X-012 comparison: a snapshot cheap enough to take before and
/// after a sync, and detailed enough that a single changed byte shows up.
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
  fn walk(dir: &Path, base: &Path, into: &mut BTreeMap<PathBuf, Vec<u8>>) {
    for entry in fs::read_dir(dir).expect("read dir") {
      let path = entry.expect("dir entry").path();
      if path.file_name().is_some_and(|name| name == ".git") {
        continue;
      }
      if path.is_dir() {
        walk(&path, base, into);
      } else {
        let rel = path.strip_prefix(base).expect("under base").to_path_buf();
        into.insert(rel, fs::read(&path).expect("read file"));
      }
    }
  }

  let mut out = BTreeMap::new();
  if root.is_dir() {
    walk(root, root, &mut out);
  }
  out
}

/// The three-clone world the capability reasons about: a remote, the
/// sources dir xi owns, and the operator's working dir.
struct World {
  _tmp:        TempDir,
  remote:      PathBuf,
  sources_dir: PathBuf,
  state_dir:   PathBuf,
  working_dir: PathBuf,
  /// A file outside every xi-managed tree, for SC-X-012.
  bystander:   PathBuf,
}

impl World {
  /// A remote with one commit, cloned twice, with the state dir
  /// recording all three heads as the daemon would have left them.
  fn new() -> Self {
    let tmp = TempDir::new().expect("tempdir");
    let root = tmp.path();

    let remote = root.join("remote");
    fs::create_dir_all(&remote).expect("mkdir remote");
    fs::write(remote.join("flake.nix"), "{ outputs = _: { }; }\n")
      .expect("write flake");
    fs::create_dir_all(remote.join("hosts")).expect("mkdir hosts");
    fs::write(remote.join("hosts/laptop.nix"), "{ }\n").expect("write host");
    git(&remote, &["init", "-q", "-b", "main"]);
    git(&remote, &["add", "-A"]);
    git(&remote, &["commit", "-q", "-m", "base"]);

    let sources_dir = root.join("sources");
    let working_dir = root.join("working");
    for dest in [&sources_dir, &working_dir] {
      let ok = Command::new("git")
        .args(["clone", "-q"])
        .arg(&remote)
        .arg(dest)
        .status()
        .expect("run git clone")
        .success();
      assert!(ok, "clone into {} failed", dest.display());
    }

    let state_dir = root.join("state");
    fs::create_dir_all(&state_dir).expect("mkdir state");

    let bystander = root.join("bystander.txt");
    fs::write(&bystander, b"untouched\n").expect("write bystander");

    let world = Self {
      _tmp: tmp,
      remote,
      sources_dir,
      state_dir,
      working_dir,
      bystander,
    };
    world.record_heads();
    world
  }

  /// What the daemon writes after a tick: the three refs as observed.
  fn record_heads(&self) {
    for (name, value) in [
      ("remote-head", head(&self.remote)),
      ("sources-head", head(&self.sources_dir)),
      ("working-head", head(&self.working_dir)),
    ] {
      write_state_file(&self.state_dir, name, &value).expect("write state");
    }
    write_state_file(
      &self.state_dir,
      "working-dir",
      &self.working_dir.display().to_string(),
    )
    .expect("write working-dir");
  }

  /// A commit on top of `repo`'s HEAD, touching `path`.
  fn commit(&self, repo: &Path, path: &str, body: &str, message: &str) {
    let full = repo.join(path);
    if let Some(parent) = full.parent() {
      fs::create_dir_all(parent).expect("mkdir commit parent");
    }
    fs::write(&full, body).expect("write commit file");
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-q", "-m", message]);
  }

  /// The gitops daemon's tick: fetch the remote into the sources dir and
  /// fast-forward it. Writes nothing outside the sources dir.
  fn advance_sources_dir(&self) {
    git(&self.sources_dir, &["fetch", "-q", "origin", "main"]);
    git(&self.sources_dir, &["reset", "-q", "--hard", "FETCH_HEAD"]);
    write_state_file(&self.state_dir, "sources-head", &head(&self.sources_dir))
      .expect("write sources-head");
    write_state_file(&self.state_dir, "remote-head", &head(&self.remote))
      .expect("write remote-head");
  }

  /// The operator fetching, which is theirs to run and is not on xi's
  /// code path (see `FORBIDDEN_WORKING_DIR_GIT`).
  ///
  /// This is the precondition for a sync to be *available* at all: the
  /// matrix asks `merge-base --is-ancestor` in the working dir, so a
  /// working dir that has never seen the sources dir's objects lands in
  /// `ConflictState::Unknown` rather than row 3, and the diff legs that
  /// span the two trees cannot be computed either. The fetch moves no
  /// ref the operator owns -- HEAD and the tree stay stale.
  fn operator_fetches(&self) {
    git(&self.working_dir, &["fetch", "-q", "origin"]);
  }

  fn context(&self) -> SourcesContext {
    SourcesContext::load(
      SourcesId::new(Scope::User, REMOTE),
      &self.sources_dir,
      &self.state_dir,
    )
    .expect("load context")
  }

  fn refs(&self) -> ObservedRefs {
    ObservedRefs::observe(
      &self.sources_dir,
      Some(&self.working_dir),
      &self.context().refs,
    )
  }

  /// `resolve_evaluation_source` for this world.
  ///
  /// `working` is `None` for the no-working-dir machine of SC-X-005.
  fn resolve(
    &self,
    working: Option<&Path>,
    force_dirty: bool,
  ) -> EvaluationSource {
    resolve_evaluation_source(&EvaluationInput {
      sources_dir: &self.sources_dir,
      working_dir: working,
      recorded: &self.context().refs,
      force_dirty,
      what: WHAT,
    })
  }

  fn sync(&self, force_dirty: bool) -> Result<SyncOutcome, ConflictError> {
    sync(&SyncRequest {
      sources_dir: &self.sources_dir,
      working_dir: &self.working_dir,
      state_dir: &self.state_dir,
      force_dirty,
      what: "xi home sources sync",
    })
  }
}

// ---------------------------------------------------------------------------
// SC-X-001 .. SC-X-005: the resolver
// ---------------------------------------------------------------------------

/// SC-X-001: a clean working dir ahead of the remote is evaluated, and
/// the resolver reaches no further than the three trees -- the recorded
/// `remote_head` is the only thing it knows about the remote, so there is
/// no in-line daemon tick to make.
#[test]
fn sc_x_001_a_clean_working_dir_ahead_of_remote_is_what_switch_evaluates() {
  let world = World::new();
  world.commit(
    &world.working_dir,
    "hosts/laptop.nix",
    "{ x = 1; }\n",
    "local",
  );

  // The remote moves on without the working dir being told, which is the
  // state a resolver that fetched in-line would report differently.
  world.commit(&world.remote, "hosts/server.nix", "{ }\n", "remote");

  match world.resolve(Some(&world.working_dir), false) {
    EvaluationSource::WorkingDir { path, dirty_source } => {
      assert_eq!(path, world.working_dir);
      assert!(!dirty_source, "a committed tree is not a dirty source");
    },
    other => panic!("expected the working dir, got {other:?}"),
  }

  // Nothing fetched: the sources dir is still on the base commit.
  assert_eq!(
    head(&world.sources_dir),
    world
      .context()
      .refs
      .sources_head
      .expect("recorded sources head"),
    "the resolver must not advance the sources dir in-line"
  );
}

/// SC-X-002: unstaged changes refuse, naming the files and the escape.
#[test]
fn sc_x_002_a_dirty_working_dir_refuses_and_names_the_files_and_the_escape() {
  let world = World::new();
  fs::write(world.working_dir.join("hosts/laptop.nix"), "{ y = 2; }\n")
    .expect("dirty the tree");

  let EvaluationSource::Error { reason } =
    world.resolve(Some(&world.working_dir), false)
  else {
    panic!("a dirty working dir must refuse");
  };
  assert!(
    reason.contains("hosts/laptop.nix"),
    "the refusal must name the dirty file: {reason}"
  );
  assert!(
    reason.contains(FORCE_DIRTY_FLAG),
    "the refusal must name the escape hatch: {reason}"
  );

  // 2.3: the escape hatch works, and says the generation is not
  // reproducible from any sha.
  match world.resolve(Some(&world.working_dir), true) {
    EvaluationSource::WorkingDir { dirty_source, .. } => {
      assert!(
        dirty_source,
        "{FORCE_DIRTY_FLAG} must mark the source dirty"
      );
    },
    other => panic!("expected a forced working dir, got {other:?}"),
  }
}

/// SC-X-003: the daemon's fetch never mutates the working dir, even when
/// the working dir lags behind.
#[test]
fn sc_x_003_a_daemon_tick_never_mutates_the_working_dir() {
  let world = World::new();
  world.commit(&world.remote, "hosts/server.nix", "{ }\n", "remote moved");

  let before = snapshot(&world.working_dir);
  let working_head_before = head(&world.working_dir);

  world.advance_sources_dir();

  assert_eq!(
    snapshot(&world.working_dir),
    before,
    "a tick that advanced the sources dir rewrote the working dir"
  );
  assert_eq!(
    head(&world.working_dir),
    working_head_before,
    "a tick moved the working dir's HEAD"
  );

  // The invariant behind it: the daemon's write guard is rooted at the
  // sources dir, so a path in the working dir is not writable at all.
  let escape = world.working_dir.join("hosts/laptop.nix");
  assert!(
    check_write_target(&world.sources_dir, &escape).is_err(),
    "the daemon's write guard must reject a working-dir path"
  );
}

/// SC-X-004: a force-pushed remote is rejected, the reason is
/// machine-readable, and the sources dir stays on the sha it had.
#[test]
fn sc_x_004_a_force_pushed_remote_is_rejected_and_sources_stays_put() {
  let world = World::new();
  let sources_head_before = head(&world.sources_dir);

  // Rewrite the remote's history: a new root commit, so the recorded
  // sources head is not an ancestor of it.
  git(&world.remote, &["checkout", "-q", "--orphan", "rewritten"]);
  world.commit(
    &world.remote,
    "flake.nix",
    "{ outputs = _: { }; }\n",
    "rewrite",
  );
  let rewritten = head(&world.remote);

  // The daemon fetched the objects but has not moved the sources dir.
  git(&world.sources_dir, &["fetch", "-q", "origin", "rewritten"]);
  write_state_file(&world.state_dir, "remote-head", &rewritten)
    .expect("record the rewritten remote head");

  let EvaluationSource::Error { reason } =
    world.resolve(Some(&world.working_dir), false)
  else {
    panic!("a force-pushed remote must refuse");
  };
  assert!(
    reason.contains("remote-force-push"),
    "the refusal must carry the machine-readable reason: {reason}"
  );
  assert!(
    reason.contains("Degraded"),
    "the refusal must report the Degraded status: {reason}"
  );
  assert_eq!(
    head(&world.sources_dir),
    sources_head_before,
    "the sources dir must be left on the previous sha"
  );
}

/// SC-X-005: with no working dir the sources dir is the only authority.
#[test]
fn sc_x_005_with_no_working_dir_the_sources_dir_is_the_authority() {
  let world = World::new();
  // Even a state that would be a refusal with a working dir: the
  // working dir is what diverges, and there isn't one.
  world.commit(
    &world.working_dir,
    "hosts/laptop.nix",
    "{ x = 1; }\n",
    "local",
  );

  assert_eq!(world.resolve(None, false), EvaluationSource::SourcesDir {
    path: world.sources_dir.clone(),
  });
}

// ---------------------------------------------------------------------------
// SC-X-006: `xi <scope> sources diff`
// ---------------------------------------------------------------------------

/// SC-X-006: three legs, in the spec's order, inside the house envelope.
#[test]
fn sc_x_006_diff_reports_three_legs_in_the_house_envelope() {
  let world = World::new();
  world.commit(&world.remote, "hosts/server.nix", "{ }\n", "remote moved");
  world.advance_sources_dir();
  world.operator_fetches();
  world.commit(
    &world.working_dir,
    "hosts/laptop.nix",
    "{ x = 1; }\n",
    "local",
  );

  let declared = no_secrets();
  let report = three_way_diff(
    &world.sources_dir,
    Some(&world.working_dir),
    &world.refs(),
    DiffDisclosure {
      declared:   &declared,
      config_dir: &world.sources_dir,
    },
  );
  let labels: Vec<&str> =
    report.sections.iter().map(|s| s.label.as_str()).collect();
  assert_eq!(
    labels,
    ["remote → sources", "sources → working", "remote → working"],
    "the legs must be the spec's three, in its order"
  );

  let response = SourcesDiffResponse::new(report);
  assert_eq!(response.schema_version, SOURCES_SCHEMA_VERSION);
  assert_eq!(
    response.status,
    VerbStatus::Ready,
    "every leg was computable, so the verb is Ready"
  );

  // `sources → working` is the leg the operator reads before a sync, so
  // it has to carry the actual change rather than an empty body.
  let working_leg = response
    .sections
    .iter()
    .find(|s| s.label == "sources → working")
    .expect("the sources → working leg");
  assert!(
    working_leg.body.contains("hosts/laptop.nix"),
    "the leg must show the file that differs: {}",
    working_leg.body
  );
}

/// SC-X-006, two-way half (task 5.2): no working dir, one meaningful leg.
#[test]
fn sc_x_006_with_no_working_dir_the_diff_reduces_to_the_remote_leg() {
  let world = World::new();
  let refs =
    ObservedRefs::observe(&world.sources_dir, None, &world.context().refs);

  let declared = no_secrets();
  let report =
    three_way_diff(&world.sources_dir, None, &refs, DiffDisclosure {
      declared:   &declared,
      config_dir: &world.sources_dir,
    });
  let labels: Vec<&str> =
    report.sections.iter().map(|s| s.label.as_str()).collect();
  assert_eq!(labels, ["remote → sources"]);
}

// ---------------------------------------------------------------------------
// xi-sk15: a diff leg prints file bodies, and one of them can be a secret
// ---------------------------------------------------------------------------

/// A body no renderer may print, distinctive enough that searching a
/// whole rendered leg or envelope for it is a sound test.
const PLAINTEXT: &str = "PLAINTEXT-NEVER-PRINT-7f3a\n";

/// One secret spelled the documented way: a `source` relative to the
/// config, which puts it inside the very repo this verb diffs.
fn declaring(source: &str) -> BTreeMap<String, SecretSpec> {
  BTreeMap::from([("deploy".to_owned(), SecretSpec {
    name:        "deploy".to_owned(),
    source:      PathBuf::from(source),
    destination: PathBuf::from("/run/xi/deploy"),
    owner:       "root".to_owned(),
    group:       None,
    mode:        "0600".to_owned(),
    upload_at:   UploadAt::default(),
  })])
}

/// A scope that declares no secret, which is what the report-shape
/// criteria above are about.
const fn no_secrets() -> BTreeMap<String, SecretSpec> {
  BTreeMap::new()
}

/// The two-way leg of `world`'s sources dir, with no working dir.
fn sources_leg(
  world: &World,
  declared: &BTreeMap<String, SecretSpec>,
) -> String {
  let refs =
    ObservedRefs::observe(&world.sources_dir, None, &world.context().refs);
  three_way_diff(&world.sources_dir, None, &refs, DiffDisclosure {
    declared,
    config_dir: &world.sources_dir,
  })
  .render()
}

/// xi-sk15: the human path at `sources::args`, which renders the leg
/// bodies verbatim.
///
/// The secret is committed in the working *clone* while the stanza
/// anchors `./key` at the sources dir: one secret, two absolute
/// spellings, and classifying only the spelling of the clone being
/// diffed would print it.
#[test]
fn sk15_the_human_diff_withholds_the_body_of_a_declared_secret() {
  let world = World::new();
  world.commit(&world.working_dir, "key", PLAINTEXT, "the secret");
  world.commit(
    &world.working_dir,
    "hosts/laptop.nix",
    "{ y = 2; }\n",
    "and a host",
  );

  let declared = declaring("./key");
  let report = three_way_diff(
    &world.sources_dir,
    Some(&world.working_dir),
    &world.refs(),
    DiffDisclosure {
      declared:   &declared,
      config_dir: &world.sources_dir,
    },
  );
  let rendered = report.render();

  assert!(
    !rendered.contains(PLAINTEXT.trim()),
    "the body of a declared secret reached the terminal:\n{rendered}"
  );
  assert!(
    rendered.contains("key: body withheld"),
    "the operator has to be told which path was withheld:\n{rendered}"
  );
  assert!(
    rendered.contains("y = 2"),
    "the decision is per path: the rest of the config still shows:\n{rendered}"
  );
}

/// xi-sk15: the `--json` path, which matters at least as much - a
/// redacted terminal next to a leaking envelope only looks safe.
#[test]
fn sk15_the_json_envelope_withholds_it_too() {
  let world = World::new();
  world.commit(&world.sources_dir, "key", PLAINTEXT, "the secret");

  let declared = declaring("./key");
  let refs =
    ObservedRefs::observe(&world.sources_dir, None, &world.context().refs);
  let report =
    three_way_diff(&world.sources_dir, None, &refs, DiffDisclosure {
      declared:   &declared,
      config_dir: &world.sources_dir,
    });

  let json = serde_json::to_string_pretty(&SourcesDiffResponse::new(report))
    .expect("serialise the envelope");
  assert!(
    !json.contains(PLAINTEXT.trim()),
    "the body of a declared secret reached the envelope:\n{json}"
  );
  assert!(
    json.contains("key: body withheld"),
    "the envelope has to carry the same withholding the terminal does:\n{json}"
  );
}

/// xi-sk15: a second *name* for a declared secret is still the secret,
/// so comparing spellings is not enough.
#[test]
fn sk15_a_symlink_alias_of_a_declared_secret_is_withheld() {
  let world = World::new();
  world.commit(&world.sources_dir, "key", PLAINTEXT, "the secret");
  symlink("key", world.sources_dir.join("alias")).expect("link the alias");
  git(&world.sources_dir, &["add", "-A"]);
  git(&world.sources_dir, &["commit", "-q", "-m", "an alias"]);

  let rendered = sources_leg(&world, &declaring("./key"));
  assert!(
    rendered.contains("alias: body withheld"),
    "a path that resolves onto a declared secret is that secret:\n{rendered}"
  );
}

/// xi-sk15: when resolution itself fails, the answer is secret. A
/// symlink loop is the cheap case that needs no permission games: it
/// resolves to neither a file nor nothing.
#[test]
fn sk15_a_path_that_cannot_be_resolved_is_withheld() {
  let world = World::new();
  symlink("pong", world.sources_dir.join("ping")).expect("link ping");
  symlink("ping", world.sources_dir.join("pong")).expect("link pong");
  git(&world.sources_dir, &["add", "-A"]);
  git(&world.sources_dir, &["commit", "-q", "-m", "a loop"]);

  // Nothing is declared here on purpose: an unresolvable path is secret
  // on a machine that declares no secret at all.
  let rendered = sources_leg(&world, &no_secrets());
  assert!(
    rendered.contains("ping: body withheld"),
    "a path this process cannot resolve may not print:\n{rendered}"
  );
}

/// Pin the older end of the two-way leg at the sources dir's current
/// HEAD.
///
/// `World::new` records the base commit, which holds no secret, so a
/// move or a deletion of one would arrive on the leg as a plain
/// addition. The four criteria below are about what a *second* commit
/// does to a file the first one already had.
fn leg_starts_at_head(world: &World) {
  write_state_file(&world.state_dir, "remote-head", &head(&world.sources_dir))
    .expect("write remote-head");
}

/// `git mv key vault/key` in the sources dir, committed.
fn move_the_secret_into_vault(world: &World) {
  fs::create_dir_all(world.sources_dir.join("vault")).expect("mkdir vault");
  git(&world.sources_dir, &["mv", "key", "vault/key"]);
  git(&world.sources_dir, &[
    "commit",
    "-q",
    "-m",
    "move the secret",
  ]);
}

/// xi-sk15: the secret moved and the stanza updated to its new spelling.
///
/// One ordinary operator action, and the one that classifying each
/// changed path on its own gets wrong: the older commit's name for the
/// file matches no stanza and no longer exists on disk, so it reads as
/// an ordinary deletion whose body happens to be the whole plaintext.
#[test]
fn sk15_a_renamed_declared_secret_is_withheld_under_its_old_name_too() {
  let world = World::new();
  world.commit(&world.sources_dir, "key", PLAINTEXT, "the secret");
  leg_starts_at_head(&world);
  move_the_secret_into_vault(&world);

  let rendered = sources_leg(&world, &declaring("./vault/key"));
  assert!(
    !rendered.contains(PLAINTEXT.trim()),
    "the secret printed under the name the older commit had for \
     it:\n{rendered}"
  );
  for name in ["key: body withheld", "vault/key: body withheld"] {
    assert!(
      rendered.contains(name),
      "both names of one file are that file: no '{name}' in:\n{rendered}"
    );
  }
}

/// xi-sk15: the mirror, which is the same arm from the other side. The
/// secret moved and the stanza has *not* caught up, so it is the new
/// name that no stanza spells, and the addition carries the plaintext.
#[test]
fn sk15_a_secret_added_at_a_path_no_stanza_names_yet_is_withheld() {
  let world = World::new();
  world.commit(&world.sources_dir, "key", PLAINTEXT, "the secret");
  leg_starts_at_head(&world);
  move_the_secret_into_vault(&world);

  let rendered = sources_leg(&world, &declaring("./key"));
  assert!(
    !rendered.contains(PLAINTEXT.trim()),
    "the secret printed under the name the stanza has not caught up \
     with:\n{rendered}"
  );
  assert!(
    rendered.contains("vault/key: body withheld"),
    "the new name inherits the old name's classification:\n{rendered}"
  );
}

/// xi-sk15: the declared secret deleted. Its body is the whole of the
/// deletion hunk, and it is gone from disk, so nothing but the stanza's
/// own spelling can recognise it.
#[test]
fn sk15_a_deleted_declared_secret_is_withheld() {
  let world = World::new();
  world.commit(&world.sources_dir, "key", PLAINTEXT, "the secret");
  leg_starts_at_head(&world);
  git(&world.sources_dir, &["rm", "-q", "key"]);
  git(&world.sources_dir, &[
    "commit",
    "-q",
    "-m",
    "drop the secret",
  ]);

  let rendered = sources_leg(&world, &declaring("./key"));
  assert!(
    !rendered.contains(PLAINTEXT.trim()),
    "a deleted secret's body is still its body:\n{rendered}"
  );
  assert!(
    rendered.contains("key: body withheld"),
    "the operator has to be told which path was withheld:\n{rendered}"
  );
}

/// xi-sk15: a second copy of the declared secret, the original left
/// alone. `-C` on its own does not see this one: it only offers a file
/// as the source of a copy when that file was modified in the same
/// commit, so `cp` with no edit reports a bare addition.
#[test]
fn sk15_a_copy_of_a_declared_secret_is_withheld() {
  let world = World::new();
  world.commit(&world.sources_dir, "key", PLAINTEXT, "the secret");
  leg_starts_at_head(&world);
  world.commit(&world.sources_dir, "vault/key", PLAINTEXT, "and a copy");

  let rendered = sources_leg(&world, &declaring("./key"));
  assert!(
    !rendered.contains(PLAINTEXT.trim()),
    "the same bytes under a second name are the same secret:\n{rendered}"
  );
  assert!(
    rendered.contains("vault/key: body withheld"),
    "the copy inherits the original's classification:\n{rendered}"
  );
}

/// xi-sk15: one name in two records, which is why withholding is not a
/// partition. A file both modified and copied comes back as `C100 key
/// vault/key` *and* `M key`, so `key` is in a withheld group and a
/// printable one at once, and the printable one must not win.
#[test]
fn sk15_a_name_in_two_records_is_withheld_if_either_record_is() {
  let world = World::new();
  world.commit(&world.sources_dir, "key", PLAINTEXT, "the secret");
  leg_starts_at_head(&world);
  fs::create_dir_all(world.sources_dir.join("vault")).expect("mkdir vault");
  fs::copy(
    world.sources_dir.join("key"),
    world.sources_dir.join("vault/key"),
  )
  .expect("copy the secret");
  world.commit(
    &world.sources_dir,
    "key",
    &format!("{PLAINTEXT}rotated = false\n"),
    "copy it and edit the original",
  );

  // The stanza spells the *copy*, so `key` is printable on its own and
  // only the copy record withholds it.
  let rendered = sources_leg(&world, &declaring("./vault/key"));
  assert!(
    !rendered.contains(PLAINTEXT.trim()),
    "a name withheld by one record printed through another:\n{rendered}"
  );
}

/// xi-sk15: a dangling symlink, which `canonicalize` reports as
/// `NotFound` exactly like an absent path - and absent has to mean
/// "nothing to print", or every deletion would redact the whole repo.
/// A dangling link is not absent: it is there, and what it would have
/// named is undeterminable, which means secret.
#[test]
fn sk15_a_dangling_symlink_is_withheld() {
  let world = World::new();
  symlink("gone", world.sources_dir.join("alias")).expect("link the alias");
  git(&world.sources_dir, &["add", "-A"]);
  git(&world.sources_dir, &[
    "commit",
    "-q",
    "-m",
    "a dangling alias",
  ]);

  // Nothing declared, as in the symlink-loop criterion above: the arm
  // being proven is the resolution failure, not a stanza match.
  let rendered = sources_leg(&world, &no_secrets());
  assert!(
    rendered.contains("alias: body withheld"),
    "a path whose resolution fails may not print:\n{rendered}"
  );
}

/// xi-sk15, the adversary's fixture that outlived three per-path fixes:
/// the credential is rotated AND relocated in one commit, so git reports
/// an unrelated `D cred` plus `A vault/cred` that no pairing ties
/// together - the content changed, so `-M`/`-C` have nothing to match.
/// What makes it unreachable now is the default-deny rule, not pairing:
/// while a secret is declared, no deletion or addition body prints.
#[test]
fn sk15_a_secret_rotated_and_relocated_in_one_commit_is_withheld() {
  let world = World::new();
  world.commit(&world.sources_dir, "cred", PLAINTEXT, "the secret");
  leg_starts_at_head(&world);
  git(&world.sources_dir, &["rm", "-q", "cred"]);
  world.commit(
    &world.sources_dir,
    "vault/cred",
    "ROTATED-NEVER-PRINT-9c1b\n",
    "rotate and relocate",
  );

  let rendered = sources_leg(&world, &declaring("./vault/cred"));
  assert!(
    !rendered.contains("PLAINTEXT-NEVER-PRINT"),
    "the old plaintext printed under the old name:\n{rendered}"
  );
  assert!(
    !rendered.contains("ROTATED-NEVER-PRINT"),
    "the new plaintext printed under the new name:\n{rendered}"
  );
  for name in ["cred: body withheld", "vault/cred: body withheld"] {
    assert!(rendered.contains(name), "no '{name}' in:\n{rendered}");
  }
}

/// xi-sk15: the secret leaves the repo and the stanza is repointed to an
/// absolute path outside it. The deletion's body is the plaintext, and
/// no spelling in the stanza can name it any more.
#[test]
fn sk15_a_secret_deleted_while_the_stanza_points_outside_is_withheld() {
  let world = World::new();
  world.commit(&world.sources_dir, "key", PLAINTEXT, "the secret");
  leg_starts_at_head(&world);
  git(&world.sources_dir, &["rm", "-q", "key"]);
  git(&world.sources_dir, &[
    "commit",
    "-q",
    "-m",
    "secret moved off-repo",
  ]);

  let rendered = sources_leg(&world, &declaring("/srv/vault/key"));
  assert!(
    !rendered.contains(PLAINTEXT.trim()),
    "the deleted secret's body printed with no notice at all:\n{rendered}"
  );
  assert!(
    rendered.contains("key: body withheld"),
    "the operator has to be told which path was withheld:\n{rendered}"
  );
}

/// The control for the default-deny rule: with no secret declared there
/// is nothing to protect, and a deletion still shows its body. This is
/// what keeps the rule from being a redact-everything patch.
#[test]
fn sk15_with_no_secret_declared_a_deletion_still_prints() {
  let world = World::new();
  world.commit(&world.sources_dir, "notes.txt", "ordinary notes\n", "notes");
  leg_starts_at_head(&world);
  git(&world.sources_dir, &["rm", "-q", "notes.txt"]);
  git(&world.sources_dir, &["commit", "-q", "-m", "drop notes"]);

  let rendered = sources_leg(&world, &no_secrets());
  assert!(
    rendered.contains("ordinary notes"),
    "with nothing declared, the diff must stay a full diff:\n{rendered}"
  );
}

/// The over-redaction regression the previous pass introduced: a
/// dangling symlink at a declared `destination` is the ROUTINE state of
/// a stow- or nix-managed home, and it made `resolves_under` answer
/// "may be this file" for every resolved path, withholding the whole
/// leg. A modification of an ordinary file must still print next to it.
#[test]
fn sk15_a_dangling_declared_destination_does_not_withhold_everything() {
  let world = World::new();
  world.commit(&world.sources_dir, "key", PLAINTEXT, "the secret");
  leg_starts_at_head(&world);
  world.commit(
    &world.sources_dir,
    "hosts/laptop.nix",
    "{ y = 2; }\n",
    "an ordinary edit",
  );

  // A declared destination that exists as a symlink whose target does
  // not: deployed-by-symlink ahead of the first deploy.
  let dangling = world.sources_dir.join("deploy-target");
  symlink("not-deployed-yet", &dangling).expect("dangling destination");
  let mut declared = declaring("./key");
  declared
    .get_mut("deploy")
    .expect("the declared stanza")
    .destination = dangling;

  let rendered = sources_leg(&world, &declared);
  assert!(
    rendered.contains("y = 2"),
    "a dangling declared destination must not withhold every \
     modification:\n{rendered}"
  );
  assert!(
    !rendered.contains(PLAINTEXT.trim()),
    "the declared secret still never prints:\n{rendered}"
  );
}

// ---------------------------------------------------------------------------
// SC-X-007 / SC-X-010 / SC-X-011: `sync_mode`
// ---------------------------------------------------------------------------

/// SC-X-007: `prompt` announces the sync through status and writes
/// nothing.
#[test]
fn sc_x_007_prompt_announces_the_sync_and_leaves_the_working_dir_alone() {
  let world = World::new();
  world.commit(&world.remote, "hosts/server.nix", "{ }\n", "remote moved");

  let stale_working = head(&world.working_dir);
  let before = snapshot(&world.working_dir);

  world.advance_sources_dir();
  assert_eq!(post_advance(SyncMode::Prompt), PostAdvance::Announce);

  let status = world.context().status(&GitopsHealth::Disabled);
  let snap = match &status {
    SourcesStatus::Ready { snapshot } | SourcesStatus::Pending { snapshot } => {
      snapshot
    },
    other => panic!("expected a described status, got {other:?}"),
  };
  assert!(snap.sync_available, "status must report the available sync");
  assert_eq!(
    snap.pending_sources_sha.as_deref(),
    Some(head(&world.sources_dir).as_str()),
    "status must name the new sources sha"
  );
  assert_eq!(
    snap.refs.working_head.as_deref(),
    Some(stale_working.as_str()),
    "status must name the stale working sha"
  );
  assert_eq!(
    snapshot(&world.working_dir),
    before,
    "`prompt` must not write to the working dir"
  );

  // The announcement is a statement about refs, not an action: nothing
  // ran, so the mode's hook is all that changed.
  assert_eq!(
    apply_auto_sync(
      SyncMode::Prompt,
      &world.sources_dir,
      &world.state_dir,
      Some(&world.working_dir),
      WHAT,
    )
    .expect("auto sync"),
    AutoSync::NotRequested
  );
}

/// SC-X-010: `auto-copy` syncs a clean tree on the next command, and
/// declines a dirty one without failing that command.
#[test]
fn sc_x_010_auto_copy_syncs_a_clean_tree_and_defers_a_dirty_one() {
  let world = World::new();
  world.commit(&world.remote, "hosts/server.nix", "{ }\n", "remote moved");
  world.advance_sources_dir();
  world.operator_fetches();
  assert_eq!(post_advance(SyncMode::AutoCopy), PostAdvance::QueueSync);

  // Dirty first: the deferral must not consume the pending sync.
  fs::write(world.working_dir.join("hosts/laptop.nix"), "{ y = 2; }\n")
    .expect("dirty the tree");
  assert_eq!(
    apply_auto_sync(
      SyncMode::AutoCopy,
      &world.sources_dir,
      &world.state_dir,
      Some(&world.working_dir),
      WHAT,
    )
    .expect("auto sync"),
    AutoSync::DeferredDirty
  );
  assert!(
    !world.working_dir.join("hosts/server.nix").exists(),
    "a deferred sync must not have copied anything"
  );

  // Clean the tree; the same call now applies.
  git(&world.working_dir, &["checkout", "-q", "--", "."]);
  let applied = apply_auto_sync(
    SyncMode::AutoCopy,
    &world.sources_dir,
    &world.state_dir,
    Some(&world.working_dir),
    WHAT,
  )
  .expect("auto sync");
  match applied {
    AutoSync::Applied(outcome) => {
      assert_eq!(outcome.sources_head, head(&world.sources_dir));
      assert!(!outcome.forced, "a clean tree is not a forced sync");
    },
    other => panic!("expected the sync to run, got {other:?}"),
  }
  assert!(
    world.working_dir.join("hosts/server.nix").exists(),
    "auto-copy must have written the new file"
  );

  // Idempotent: a second pass has nothing to do.
  assert_eq!(
    apply_auto_sync(
      SyncMode::AutoCopy,
      &world.sources_dir,
      &world.state_dir,
      Some(&world.working_dir),
      WHAT,
    )
    .expect("auto sync"),
    AutoSync::UpToDate
  );
}

/// SC-X-011: `never` still reports the sync, and never writes.
#[test]
fn sc_x_011_never_reports_the_sync_but_never_writes() {
  let world = World::new();
  world.commit(&world.remote, "hosts/server.nix", "{ }\n", "remote moved");
  world.advance_sources_dir();
  assert_eq!(post_advance(SyncMode::Never), PostAdvance::LogOnly);

  for dirty in [false, true] {
    if dirty {
      fs::write(world.working_dir.join("hosts/laptop.nix"), "{ y = 2; }\n")
        .expect("dirty the tree");
    }
    let before = snapshot(&world.working_dir);

    let status = world.context().status(&GitopsHealth::Disabled);
    let snap = match &status {
      SourcesStatus::Ready { snapshot }
      | SourcesStatus::Pending { snapshot } => snapshot,
      other => panic!("expected a described status, got {other:?}"),
    };
    assert!(
      snap.sync_available,
      "`never` governs who acts, not what status reports (dirty={dirty})"
    );

    assert_eq!(
      apply_auto_sync(
        SyncMode::Never,
        &world.sources_dir,
        &world.state_dir,
        Some(&world.working_dir),
        WHAT,
      )
      .expect("auto sync"),
      AutoSync::NotRequested
    );
    assert_eq!(
      snapshot(&world.working_dir),
      before,
      "`never` must not write to the working dir (dirty={dirty})"
    );
  }
}

// ---------------------------------------------------------------------------
// SC-X-008 / SC-X-009 / SC-X-012 / SC-X-013: `xi <scope> sources sync`
// ---------------------------------------------------------------------------

/// SC-X-008: copy-with-erase, `.git` untouched, HEAD advanced.
#[test]
fn sc_x_008_sync_copies_with_erase_and_advances_head() {
  let world = World::new();

  // The remote adds one file, rewrites another, and deletes a third.
  world.commit(
    &world.remote,
    "hosts/server.nix",
    "{ new = true; }\n",
    "add",
  );
  world.commit(
    &world.remote,
    "flake.nix",
    "{ outputs = _: { v = 2; }; }\n",
    "edit",
  );
  git(&world.remote, &["rm", "-q", "hosts/laptop.nix"]);
  git(&world.remote, &["commit", "-q", "-m", "delete"]);
  world.advance_sources_dir();
  world.operator_fetches();

  let git_config_before =
    fs::read(world.working_dir.join(".git/config")).expect("read git config");
  let outcome = world.sync(false).expect("sync a clean tree");

  assert!(
    world.working_dir.join("hosts/server.nix").exists(),
    "the added file must be written"
  );
  assert_eq!(
    fs::read_to_string(world.working_dir.join("flake.nix"))
      .expect("read flake"),
    "{ outputs = _: { v = 2; }; }\n",
    "the edited file must be replaced, not merged"
  );
  assert!(
    !world.working_dir.join("hosts/laptop.nix").exists(),
    "a file absent from the sources tree must be erased"
  );
  assert_eq!(
    head(&world.working_dir),
    outcome.sources_head,
    "HEAD must be advanced to the sources head"
  );
  assert_eq!(head(&world.working_dir), head(&world.sources_dir));
  assert!(!outcome.forced, "a clean tree is not a forced sync");
  assert!(
    outcome.written.iter().any(|p| p == "hosts/server.nix"),
    "the outcome must list what it wrote: {:?}",
    outcome.written
  );
  assert_eq!(
    outcome.deleted,
    ["hosts/laptop.nix"],
    "the outcome must list what it erased"
  );

  // `.git` is not part of the tracked set, so the repository's own
  // configuration -- its remote above all -- comes out untouched.
  assert_eq!(
    fs::read(world.working_dir.join(".git/config")).expect("read git config"),
    git_config_before,
    "the sync must not rewrite the working dir's .git"
  );
  assert_eq!(
    git(&world.working_dir, &["remote", "get-url", "origin"]),
    world.remote.display().to_string(),
    "the working dir must still point at its own remote"
  );

  // `--soft`, by task 5a.2: HEAD moved and the index did not, which is
  // what leaves the operator a reviewable diff instead of a silent
  // overwrite. The consequence is that the tree reads *dirty* right
  // after a sync -- see xi-5ytq for what that costs the next `switch`.
  let porcelain = git(&world.working_dir, &["status", "--porcelain"]);
  assert!(
    porcelain.contains("hosts/laptop.nix"),
    "the erase must be reviewable in the index: {porcelain}"
  );
  assert!(
    porcelain.contains("hosts/server.nix"),
    "the write must be reviewable in the index: {porcelain}"
  );
}

/// SC-X-009: a dirty tree refuses, naming the files.
#[test]
fn sc_x_009_sync_refuses_a_dirty_tree_without_the_escape() {
  let world = World::new();
  world.commit(&world.remote, "hosts/server.nix", "{ }\n", "remote moved");
  world.advance_sources_dir();
  world.operator_fetches();
  fs::write(world.working_dir.join("hosts/laptop.nix"), "{ y = 2; }\n")
    .expect("dirty the tree");

  let err = world.sync(false).expect_err("a dirty tree must refuse");
  let ConflictError::Dirty(reason) = &err else {
    panic!("expected a Dirty refusal, got {err:?}");
  };
  assert!(
    reason.contains("hosts/laptop.nix"),
    "the refusal must name the dirty file: {reason}"
  );
  assert!(
    reason.contains(FORCE_DIRTY_FLAG),
    "the refusal must name the escape hatch: {reason}"
  );
  assert!(
    !world.working_dir.join("hosts/server.nix").exists(),
    "a refused sync must not have written anything"
  );

  // The escape hatch runs, and reports that it destroyed work.
  let outcome = world.sync(true).expect("a forced sync runs");
  assert!(outcome.forced, "a forced sync must say so");
}

/// xi-5ytq: a sync's own `reset --soft` residue must not read as dirty
/// to the next `switch`.
///
/// `sc_x_008` above asserts the raw git index still shows the inverse
/// delta after a sync - that is `--soft`'s whole point, a reviewable
/// diff. This test is the other half of the bead: despite that index
/// state, the *resolver* must see a clean tree and evaluate the working
/// dir, not refuse it the way `SC-X-002` refuses a genuinely dirty one.
#[test]
fn xi_5ytq_a_synced_tree_is_not_dirty_to_the_next_switch() {
  let world = World::new();
  world.commit(
    &world.remote,
    "hosts/server.nix",
    "{ new = true; }\n",
    "add",
  );
  world.advance_sources_dir();
  world.operator_fetches();

  world.sync(false).expect("sync a clean tree");

  // The raw git state is exactly what sc_x_008 documents: not clean.
  let porcelain = git(&world.working_dir, &["status", "--porcelain"]);
  assert!(
    !porcelain.trim().is_empty(),
    "the sync's index-only delta must still be there for review"
  );

  // The resolver must disagree with raw `git status` here and evaluate
  // the working dir.
  match world.resolve(Some(&world.working_dir), false) {
    EvaluationSource::WorkingDir { path, dirty_source } => {
      assert_eq!(path, world.working_dir);
      assert!(
        !dirty_source,
        "a sync's own residue is not operator dirt, so this switch is \
         reproducible from sources_head and must not be marked dirty-source"
      );
    },
    other => {
      panic!(
        "a synced working dir must evaluate clean, got {other:?} (raw git \
         status: {porcelain:?})"
      )
    },
  }
}

/// xi-5ytq, the `auto-copy` path: the sync that runs unprompted at the
/// top of an interactive command must not leave the command it ran
/// ahead of refusing itself.
#[test]
fn xi_5ytq_auto_copy_sync_does_not_make_the_next_switch_refuse_itself() {
  let world = World::new();
  world.commit(&world.remote, "hosts/server.nix", "{ }\n", "remote moved");
  world.advance_sources_dir();
  world.operator_fetches();

  match apply_auto_sync(
    SyncMode::AutoCopy,
    &world.sources_dir,
    &world.state_dir,
    Some(&world.working_dir),
    WHAT,
  )
  .expect("auto sync")
  {
    AutoSync::Applied(_) => {},
    other => panic!("expected the sync to run, got {other:?}"),
  }

  match world.resolve(Some(&world.working_dir), false) {
    EvaluationSource::WorkingDir { dirty_source, .. } => {
      assert!(
        !dirty_source,
        "sync_mode = auto-copy must not refuse the very command that \
         triggered it"
      );
    },
    other => {
      panic!(
        "the switch right after an auto-copy sync must not refuse, got \
         {other:?}"
      )
    },
  }
}

/// SC-X-012: nothing outside the working dir is touched.
#[test]
fn sc_x_012_sync_touches_nothing_outside_the_working_dir() {
  let world = World::new();
  world.commit(&world.remote, "hosts/server.nix", "{ }\n", "remote moved");
  git(&world.remote, &["rm", "-q", "hosts/laptop.nix"]);
  git(&world.remote, &["commit", "-q", "-m", "delete"]);
  world.advance_sources_dir();
  world.operator_fetches();

  let sources_before = snapshot(&world.sources_dir);
  let sources_head_before = head(&world.sources_dir);
  let state_before = snapshot(&world.state_dir);
  let bystander_before = fs::read(&world.bystander).expect("read bystander");

  world.sync(false).expect("sync a clean tree");

  assert_eq!(
    snapshot(&world.sources_dir),
    sources_before,
    "the sources dir must be read-only for the whole operation"
  );
  assert_eq!(head(&world.sources_dir), sources_head_before);
  assert_eq!(
    snapshot(&world.state_dir),
    state_before,
    "the sync must not write the state dir"
  );
  assert_eq!(
    fs::read(&world.bystander).expect("read bystander"),
    bystander_before,
    "a file outside every managed tree must be byte-identical"
  );
}

/// SC-X-013: there is no reverse direction. The sync only ever writes
/// the working dir, and the daemon's own code path may not reach for a
/// merging git subcommand to fake one.
#[test]
fn sc_x_013_there_is_no_working_dir_to_sources_dir_direction() {
  let world = World::new();

  // A write guard rooted at the working dir rejects the sources dir, so
  // a reverse copy cannot be expressed with the same primitive.
  assert!(
    check_write_target(
      &world.working_dir,
      &world.sources_dir.join("flake.nix")
    )
    .is_err(),
    "the sync's guard must reject a sources-dir path"
  );

  // And the sanctioned reverse path is git push plus the daemon's next
  // fetch, so the merging subcommands stay refused in the working dir.
  for subcommand in ["pull", "merge", "rebase", "fetch"] {
    assert!(
      check_working_dir_git(&world.working_dir, &[subcommand]).is_err(),
      "`git {subcommand}` must stay refused in the working dir"
    );
  }
  assert!(
    check_working_dir_git(&world.working_dir, &["push"]).is_ok(),
    "`git push` is the sanctioned reverse path"
  );
}

/// xi-sk15, found probing the status alphabet after wave 6: a
/// typechange. The secret is rotated into the vault and its old path is
/// left holding a symlink, so git reports `T key` - neither an addition
/// nor a deletion - and the typechange's diff body is the OLD blob,
/// while the classifier inspects the NEW link and finds an ordinary
/// resolvable path. The deny rule has to cover `T` for the same reason
/// it covers `D`: the printed body is disk state that no longer exists.
#[test]
fn sk15_a_secret_replaced_by_a_symlink_is_withheld() {
  let world = World::new();
  world.commit(&world.sources_dir, "key", PLAINTEXT, "the secret");
  leg_starts_at_head(&world);
  fs::create_dir_all(world.sources_dir.join("vault")).expect("mkdir vault");
  world.commit(
    &world.sources_dir,
    "vault/key",
    "ROTATED-NEVER-PRINT-4e2d\n",
    "rotate into the vault",
  );
  fs::remove_file(world.sources_dir.join("key")).expect("drop the old file");
  symlink("flake.nix", world.sources_dir.join("key")).expect("leave a link");
  git(&world.sources_dir, &["add", "-A"]);
  git(&world.sources_dir, &[
    "commit",
    "-q",
    "-m",
    "a link in its place",
  ]);

  let rendered = sources_leg(&world, &declaring("./vault/key"));
  assert!(
    !rendered.contains(PLAINTEXT.trim()),
    "the old blob printed through the typechange:\n{rendered}"
  );
  assert!(
    rendered.contains("key: body withheld"),
    "the operator has to be told which path was withheld:\n{rendered}"
  );
}

/// Wave 6's adversary, attack B (the realistic shape): a monolithic
/// `vault` file split into a directory holding the declared secret.
/// The listing withholds `A vault/cred` and shows the old file's name -
/// and `:(top,literal)vault` is a pathspec that matches every path
/// UNDER vault, because `literal` suppresses globbing, not git's
/// leading-directory semantics. The shown prefix must join the
/// withheld set instead of re-admitting the body it stands over.
#[test]
fn sk15_a_shown_path_cannot_readmit_a_withheld_body_beneath_it() {
  let world = World::new();
  world.commit(
    &world.sources_dir,
    "vault",
    "registry = \"ghcr\"\n",
    "a monolithic vault file",
  );
  leg_starts_at_head(&world);
  fs::remove_file(world.sources_dir.join("vault")).expect("drop the file");
  fs::create_dir_all(world.sources_dir.join("vault")).expect("mkdir vault");
  fs::write(
    world.sources_dir.join("vault/settings.toml"),
    "registry = \"ghcr\"\n",
  )
  .expect("write settings");
  fs::write(world.sources_dir.join("vault/cred"), PLAINTEXT)
    .expect("write the secret");
  git(&world.sources_dir, &["add", "-A"]);
  git(&world.sources_dir, &[
    "commit",
    "-q",
    "-m",
    "split into a dir",
  ]);

  let rendered = sources_leg(&world, &declaring("./vault/cred"));
  assert!(
    !rendered.contains(PLAINTEXT.trim()),
    "the shown directory-name pathspec re-admitted the withheld \
     body:\n{rendered}"
  );
  assert!(
    rendered.contains("vault/cred: body withheld"),
    "the secret's own notice:\n{rendered}"
  );
}

/// Wave 6's adversary, weakness 3: a copy's destination is a newly
/// added file that `A`-denial never sees, because the record says
/// `C100`. Under the only-modifications rule every two-name record is
/// withheld while a secret is declared, so the copy cannot carry the
/// mirror leak (a secret at a path the stanza has not caught up with)
/// back in through the C door.
#[test]
fn sk15_a_copy_record_is_not_an_escape_from_the_added_body_rule() {
  let world = World::new();
  world.commit(&world.sources_dir, "notes.txt", PLAINTEXT, "will be copied");
  leg_starts_at_head(&world);
  world.commit(
    &world.sources_dir,
    "vault/copied",
    PLAINTEXT,
    "a byte-identical copy",
  );

  // The declared secret is elsewhere entirely; what must hold is the
  // structural rule, not a stanza match.
  let rendered = sources_leg(&world, &declaring("./some/other/secret"));
  assert!(
    !rendered.contains(PLAINTEXT.trim()),
    "a copy destination is an added body and may not print:\n{rendered}"
  );
}

/// Wave 6's adversary, weakness 2: a stanza whose source resolves to
/// nothing matched no changed path and the diff printed IN FULL with
/// zero signal. The content stays unrecognisable (that is attack D's
/// nature), but the misconfiguration is now visible.
#[test]
fn sk15_a_dangling_stanza_is_announced_in_the_leg() {
  let world = World::new();
  world.commit(
    &world.sources_dir,
    "hosts/laptop.nix",
    "{ y = 2; }\n",
    "edit",
  );
  leg_starts_at_head(&world);
  world.commit(
    &world.sources_dir,
    "hosts/laptop.nix",
    "{ y = 3; }\n",
    "edit again",
  );

  let rendered = sources_leg(&world, &declaring("./moved-away/cred"));
  assert!(
    rendered.contains(r#"declared secret "deploy""#)
      && rendered.contains("resolves to nothing"),
    "a stanza matching nothing must be announced:\n{rendered}"
  );
}

/// Wave 7's adversary, fixture a2-undeclared-m: the range spans the
/// commit that REMOVES cred's stanza, so today's config no longer
/// declares it - and the secret's modification printed under classifier
/// rules against a map describing a different commit than the one being
/// diffed. The leg's declared set is now the union with both commits'
/// own `.xi.toml` stanzas, so the FROM commit's stanza still withholds.
#[test]
fn sk15_a_stanza_removed_in_the_spanned_range_still_withholds() {
  let world = World::new();
  world.commit(&world.sources_dir, "cred", PLAINTEXT, "the secret");
  world.commit(
    &world.sources_dir,
    ".xi.toml",
    "[sources.secrets.deploy]\nsource = \"./cred\"\ndestination = \
     \"/run/xi/deploy\"\n",
    "declare it",
  );
  leg_starts_at_head(&world);
  world.commit(
    &world.sources_dir,
    "cred",
    "ROTATED-NEVER-PRINT-77aa\n",
    "rotate",
  );
  fs::remove_file(world.sources_dir.join(".xi.toml")).expect("drop stanza");
  git(&world.sources_dir, &["add", "-A"]);
  git(&world.sources_dir, &[
    "commit",
    "-q",
    "-m",
    "stanza removed",
  ]);

  // Today's machine declares NOTHING - that is the leak's whole shape.
  let rendered = sources_leg(&world, &no_secrets());
  assert!(
    !rendered.contains(PLAINTEXT.trim())
      && !rendered.contains("ROTATED-NEVER-PRINT"),
    "a secret the FROM commit declares printed because today's config forgot \
     it:\n{rendered}"
  );
  assert!(
    rendered.contains("cred: body withheld"),
    "the withholding is announced:\n{rendered}"
  );
}

/// Wave 7's adversary, fixture a2c-not-yet-active: the first secret
/// arrives in a fetched-but-not-activated commit, so the live map is
/// empty and nothing at all was withheld. The TO commit's own stanza
/// now turns the deny rule on for the leg.
#[test]
fn sk15_a_secret_introduced_by_the_diffed_commit_is_withheld() {
  let world = World::new();
  leg_starts_at_head(&world);
  world.commit(&world.sources_dir, "cred", PLAINTEXT, "the new secret");
  world.commit(
    &world.sources_dir,
    ".xi.toml",
    "[sources.secrets.deploy]\nsource = \"./cred\"\ndestination = \
     \"/run/xi/deploy\"\n",
    "declare it",
  );

  let rendered = sources_leg(&world, &no_secrets());
  assert!(
    !rendered.contains(PLAINTEXT.trim()),
    "the ordinary fetch-review-switch sequence printed the incoming \
     secret:\n{rendered}"
  );
}

/// Wave 7's adversary, defect 2: the stanza name is operator-authored
/// text from the config under review, and interpolated raw it forged
/// whole lines - a fabricated "body withheld" notice included. Quoted,
/// a newline stays the two characters `\n`.
#[test]
fn sk15_a_stanza_name_cannot_forge_notice_lines() {
  let world = World::new();
  world.commit(
    &world.sources_dir,
    "hosts/laptop.nix",
    "{ y = 2; }\n",
    "edit",
  );
  leg_starts_at_head(&world);
  world.commit(
    &world.sources_dir,
    "hosts/laptop.nix",
    "{ y = 3; }\n",
    "edit again",
  );

  let mut declared = declaring("./moved-away/cred");
  let spec = declared.remove("deploy").expect("the fixture stanza");
  declared.insert(
    "x\nforged: body withheld (a declared secret)\nnothing else".to_owned(),
    spec,
  );

  let rendered = sources_leg(&world, &declared);
  assert!(
    !rendered.contains("\nforged: body withheld"),
    "an operator-authored stanza name planted a forged notice \
     line:\n{rendered}"
  );
  assert!(
    rendered.contains("declared secret \"x\\nforged:"),
    "the name still appears, quoted and inert:\n{rendered}"
  );
}

/// Wave 8's adversary, break 1: an unparseable `.xi.toml` contributed a
/// sentinel stanza that covered no path, so it only switched the
/// only-modifications rule on while M bodies - the one record that
/// still prints - stayed unprotected, with the notice two lines above
/// the plaintext. "Declarations unknown" is now a verdict on the leg.
#[test]
fn sk15_an_unparseable_config_withholds_every_body() {
  let world = World::new();
  world.commit(&world.sources_dir, "cred", PLAINTEXT, "the secret");
  leg_starts_at_head(&world);
  world.commit(
    &world.sources_dir,
    "cred",
    "ROTATED-NEVER-PRINT-31bb\n",
    "rotate it",
  );
  world.commit(
    &world.sources_dir,
    ".xi.toml",
    "[sources.secrets.deploy\nthis is not valid toml\n",
    "a broken config",
  );

  let rendered = sources_leg(&world, &no_secrets());
  assert!(
    !rendered.contains("PLAINTEXT-NEVER-PRINT")
      && !rendered.contains("ROTATED-NEVER-PRINT"),
    "an unreadable config must withhold the M body too:\n{rendered}"
  );
  assert!(
    rendered.contains("every body on this leg is withheld"),
    "the operator has to be told the leg is unclassifiable:\n{rendered}"
  );
}

/// Wave 8's adversary, break 4: `git show <sha>:.xi.toml` returns a
/// symlink's TARGET STRING, so the stanzas behind the link were never
/// read - and a target that happened to parse as TOML would have
/// declared nothing, silently.
#[test]
fn sk15_a_symlinked_config_withholds_every_body() {
  let world = World::new();
  world.commit(&world.sources_dir, "cred", PLAINTEXT, "the secret");
  world.commit(
    &world.sources_dir,
    "real.toml",
    "[sources.secrets.deploy]\nsource = \"./cred\"\ndestination = \
     \"/run/xi/deploy\"\n",
    "the real config",
  );
  leg_starts_at_head(&world);
  world.commit(
    &world.sources_dir,
    "cred",
    "ROTATED-NEVER-PRINT-42cc\n",
    "rotate it",
  );
  symlink("real.toml", world.sources_dir.join(".xi.toml"))
    .expect("link the config");
  git(&world.sources_dir, &["add", "-A"]);
  git(&world.sources_dir, &[
    "commit",
    "-q",
    "-m",
    "link the config",
  ]);

  let rendered = sources_leg(&world, &no_secrets());
  assert!(
    !rendered.contains("PLAINTEXT-NEVER-PRINT")
      && !rendered.contains("ROTATED-NEVER-PRINT"),
    "declarations behind a symlink are unreadable, so nothing may \
     print:\n{rendered}"
  );
  assert!(
    rendered.contains("symlink"),
    "the reason names the symlink:\n{rendered}"
  );
}

/// Wave 8's adversary, break 3: the union read the two endpoints, so a
/// stanza added AND removed strictly inside the span was invisible at
/// both - which a daemon fetching a range hits routinely. The union now
/// covers every commit that touches `.xi.toml`.
#[test]
fn sk15_a_stanza_living_only_inside_the_range_still_withholds() {
  let world = World::new();
  world.commit(&world.sources_dir, "cred", PLAINTEXT, "the secret");
  leg_starts_at_head(&world);
  world.commit(
    &world.sources_dir,
    ".xi.toml",
    "[sources.secrets.deploy]\nsource = \"./cred\"\ndestination = \
     \"/run/xi/deploy\"\n",
    "declare it",
  );
  world.commit(
    &world.sources_dir,
    "cred",
    "ROTATED-NEVER-PRINT-53dd\n",
    "rotate it",
  );
  fs::remove_file(world.sources_dir.join(".xi.toml")).expect("drop stanza");
  git(&world.sources_dir, &["add", "-A"]);
  git(&world.sources_dir, &["commit", "-q", "-m", "undeclare it"]);

  // Neither endpoint declares it and today's machine does not either.
  let rendered = sources_leg(&world, &no_secrets());
  assert!(
    !rendered.contains("PLAINTEXT-NEVER-PRINT")
      && !rendered.contains("ROTATED-NEVER-PRINT"),
    "an interior-only stanza still governs the range it lived in:\n{rendered}"
  );
  assert!(
    rendered.contains("cred: body withheld"),
    "and the withholding is announced:\n{rendered}"
  );
}

/// Wave 8's adversary, break 2: the Nix-module spelling renders its
/// config outside the repo, so a tree using it has declarations no
/// commit read can reach. Unreadable means withheld, not absent.
#[test]
fn sk15_the_nix_module_spelling_withholds_every_body() {
  let world = World::new();
  world.commit(&world.sources_dir, "cred", PLAINTEXT, "the secret");
  leg_starts_at_head(&world);
  world.commit(
    &world.sources_dir,
    "cred",
    "ROTATED-NEVER-PRINT-64ee\n",
    "rotate it",
  );
  world.commit(
    &world.sources_dir,
    "hosts/laptop.nix",
    "{\n  xi.sources.secrets.deploy = {\n    source = ./cred;\n    \
     destination = \"/run/xi/deploy\";\n  };\n}\n",
    "declare through the module",
  );

  let rendered = sources_leg(&world, &no_secrets());
  assert!(
    !rendered.contains("PLAINTEXT-NEVER-PRINT")
      && !rendered.contains("ROTATED-NEVER-PRINT"),
    "a module-declared secret is still a declared secret:\n{rendered}"
  );
  assert!(
    rendered.contains("Nix module"),
    "the reason names the spelling it cannot read:\n{rendered}"
  );
}

/// The control for all four: a leg whose configs are readable and whose
/// commits declare nothing still prints its modification bodies. Without
/// it, "fail closed" could be satisfied by withholding everything
/// always, which is the outcome the parent commit argued against.
#[test]
fn sk15_a_readable_leg_declaring_nothing_still_prints() {
  let world = World::new();
  world.commit(&world.sources_dir, "notes.txt", "first\n", "notes");
  world.commit(
    &world.sources_dir,
    ".xi.toml",
    "[sources]\npoll-interval = \"60s\"\n",
    "a valid config with no secrets",
  );
  leg_starts_at_head(&world);
  world.commit(&world.sources_dir, "notes.txt", "second\n", "edit notes");

  let rendered = sources_leg(&world, &no_secrets());
  assert!(
    rendered.contains("second"),
    "a readable leg with nothing declared stays a full diff:\n{rendered}"
  );
  assert!(
    !rendered.contains("every body on this leg is withheld"),
    "and must not claim it cannot classify:\n{rendered}"
  );
}

/// The leg endpoints are not an ordered pair: `sources -> working` runs
/// backwards whenever the working dir is behind, which is the ordinary
/// state of a pending sync. A two-dot `from..to` returns nothing in
/// that direction, silently narrowing the range union back to the
/// endpoints; the symmetric difference covers both.
#[test]
fn sk15_an_interior_stanza_is_found_with_the_endpoints_reversed() {
  let world = World::new();
  world.commit(&world.sources_dir, "cred", PLAINTEXT, "the secret");
  let newer_first = head(&world.sources_dir);
  world.commit(
    &world.sources_dir,
    ".xi.toml",
    "[sources.secrets.deploy]\nsource = \"./cred\"\ndestination = \
     \"/run/xi/deploy\"\n",
    "declare it",
  );
  world.commit(
    &world.sources_dir,
    "cred",
    "ROTATED-NEVER-PRINT-75ff\n",
    "rotate it",
  );
  fs::remove_file(world.sources_dir.join(".xi.toml")).expect("drop stanza");
  git(&world.sources_dir, &["add", "-A"]);
  git(&world.sources_dir, &["commit", "-q", "-m", "undeclare it"]);
  let newer_last = head(&world.sources_dir);

  // Deliberately reversed: the leg runs from the LATER commit to the
  // earlier one, as a `sources -> working` leg does whenever the
  // working dir is behind - the ordinary state of a pending sync.
  // Built literally rather than through `ObservedRefs::observe`, which
  // reads `sources_head` off the live HEAD and would make both ends
  // the same sha, and the scenario vacuous.
  let declared = no_secrets();
  let rendered = three_way_diff(
    &world.sources_dir,
    None,
    &ObservedRefs {
      remote_head:  Some(newer_last.clone()),
      working_head: None,
      sources_head: Some(newer_first.clone()),
    },
    DiffDisclosure {
      declared:   &declared,
      config_dir: &world.sources_dir,
    },
  )
  .render();

  assert!(
    rendered.contains("cred"),
    "sanity: the reversed leg really diffs cred, or this scenario is \
     vacuous:\n{rendered}"
  );
  assert!(
    !rendered.contains("PLAINTEXT-NEVER-PRINT")
      && !rendered.contains("ROTATED-NEVER-PRINT"),
    "a backwards leg missed the interior stanza:\n{rendered}"
  );
}

/// Wave 9's adversary: the same module option, idiomatically nested -
/// `xi.sources = { secrets.deploy = ...; }` - in which the substring
/// `xi.sources.secrets` never appears. The detector matches the
/// attribute path through any nesting, so this is still a declaration
/// the diff cannot read, and an unreadable declaration withholds.
#[test]
fn sk15_a_nested_module_attrset_still_withholds() {
  let world = World::new();
  world.commit(&world.sources_dir, "cred", PLAINTEXT, "the secret");
  leg_starts_at_head(&world);
  world.commit(
    &world.sources_dir,
    "cred",
    "ROTATED-NEVER-PRINT-86aa\n",
    "rotate it",
  );
  world.commit(
    &world.sources_dir,
    "hosts/laptop.nix",
    "{\n  xi.sources = {\n    secrets.deploy = {\n      source = ./cred;\n \
     destination = \"/run/xi/deploy\";\n    };\n  };\n}\n",
    "declare it, nested",
  );

  let rendered = sources_leg(&world, &no_secrets());
  assert!(
    !rendered.contains("PLAINTEXT-NEVER-PRINT")
      && !rendered.contains("ROTATED-NEVER-PRINT"),
    "a nested module declaration is still a declaration:\n{rendered}"
  );
}

/// The control that keeps the detector from being a word search: a Nix
/// file mentioning some OTHER project's secrets option, with the word
/// `sources` elsewhere, declares nothing of xi's and must not withhold
/// the leg. Without this, "fail closed" could be satisfied by matching
/// the word `secrets` anywhere.
#[test]
fn sk15_another_projects_secrets_option_does_not_withhold() {
  let world = World::new();
  world.commit(&world.sources_dir, "notes.txt", "first\n", "notes");
  leg_starts_at_head(&world);
  world.commit(&world.sources_dir, "notes.txt", "second\n", "edit");
  world.commit(
    &world.sources_dir,
    "hosts/laptop.nix",
    "{\n  age.secrets.other.file = ./other.age;\n  nix.settings.substituters \
     = [ ];\n  # sources are elsewhere\n}\n",
    "someone else's secrets",
  );

  let rendered = sources_leg(&world, &no_secrets());
  assert!(
    rendered.contains("second"),
    "another project's secrets option must not withhold this leg:\n{rendered}"
  );
}

/// A `.xi.toml` that is a SUBMODULE entry rather than a file: `git
/// show` fails the same way it does for an absent path, and "absent"
/// means "declares nothing" - the wrong answer for an entry that
/// plainly exists. Only the two regular blob modes are readable.
#[test]
fn sk15_a_gitlink_config_withholds_every_body() {
  let world = World::new();
  world.commit(&world.sources_dir, "cred", PLAINTEXT, "the secret");
  leg_starts_at_head(&world);
  world.commit(
    &world.sources_dir,
    "cred",
    "ROTATED-NEVER-PRINT-97bb\n",
    "rotate it",
  );
  // A gitlink needs no real submodule: the index entry is the shape
  // under test, and any commit sha is a valid gitlink target.
  let some_commit = head(&world.sources_dir);
  git(&world.sources_dir, &[
    "update-index",
    "--add",
    "--cacheinfo",
    &format!("160000,{some_commit},.xi.toml"),
  ]);
  git(&world.sources_dir, &[
    "commit",
    "-q",
    "-m",
    "a submodule where the config should be",
  ]);

  let rendered = sources_leg(&world, &no_secrets());
  assert!(
    !rendered.contains("PLAINTEXT-NEVER-PRINT")
      && !rendered.contains("ROTATED-NEVER-PRINT"),
    "a config entry that is not a file is unreadable, not absent:\n{rendered}"
  );
  assert!(
    rendered.contains("submodule"),
    "the reason names the entry kind:\n{rendered}"
  );
}

/// Wave 9's adversary, the wrapper-function break: gating a block on
/// an enable flag is ordinary NixOS, and `lib.mkIf cfg.enable` sits
/// between `sources` and `secrets` where a glue-character rule expected
/// only dots and braces. `mkMerge`, `mkDefault`, `mkForce` and
/// `optionalAttrs` read the same way.
#[test]
fn sk15_a_wrapper_function_cannot_hide_the_module_declaration() {
  for (label, module) in [
    (
      "mkIf",
      "{ config, lib, ... }:\nlet cfg = config.xi; in\n{\n  xi.sources = \
       lib.mkIf cfg.enable {\n    secrets.deploy = {\n      source = \
       ./cred;\n    };\n  };\n}\n",
    ),
    (
      "mkMerge",
      "{ lib, ... }:\n{\n  xi = lib.mkMerge [\n    { sources.secrets.deploy = \
       { source = ./cred; }; }\n  ];\n}\n",
    ),
    (
      "optionalAttrs",
      "{ lib, ... }:\n{\n  xi.sources = lib.optionalAttrs true {\n    \
       secrets.deploy.source = ./cred;\n  };\n}\n",
    ),
    (
      "deeply nested",
      "{\n  xi = {\n    sources = {\n      secrets = {\n        deploy = {\n \
       source = ./cred;\n        };\n      };\n    };\n  };\n}\n",
    ),
  ] {
    let world = World::new();
    world.commit(&world.sources_dir, "cred", PLAINTEXT, "the secret");
    leg_starts_at_head(&world);
    world.commit(
      &world.sources_dir,
      "cred",
      "ROTATED-NEVER-PRINT-a8bb\n",
      "rotate it",
    );
    world.commit(&world.sources_dir, "hosts/laptop.nix", module, "declare it");

    let rendered = sources_leg(&world, &no_secrets());
    assert!(
      !rendered.contains("PLAINTEXT-NEVER-PRINT")
        && !rendered.contains("ROTATED-NEVER-PRINT"),
      "the {label} spelling hid the declaration:\n{rendered}"
    );
  }
}

/// The negative control for the widened rule, modelled on the one wave
/// 9's adversary wrote independently: another project's secrets option,
/// the word `sources` in a comment, and `xi.enable` in the same file.
/// Two unrelated options always have a `;` between them, which is what
/// keeps "no terminator in between" from being a word search - and the
/// comment is stripped before matching, so prose cannot withhold a leg.
#[test]
fn sk15_unrelated_options_and_prose_do_not_withhold() {
  let world = World::new();
  world.commit(&world.sources_dir, "notes.txt", "first\n", "notes");
  leg_starts_at_head(&world);
  world.commit(&world.sources_dir, "notes.txt", "second\n", "edit");
  world.commit(
    &world.sources_dir,
    "hosts/laptop.nix",
    "{\n  age.secrets.wifi.file = ./wifi.age;\n  nix.settings.substituters = \
     [ ];\n  # xi reads its sources to find secrets, says this comment\n  \
     xi.enable = true;\n}\n",
    "unrelated options and prose",
  );

  let rendered = sources_leg(&world, &no_secrets());
  assert!(
    rendered.contains("second"),
    "unrelated options and a prose comment must not withhold the \
     leg:\n{rendered}"
  );
}

/// Wave 11's adversary, the three spellings that beat a
/// shape-of-the-text rule. Each is ordinary Nix, none is contrived.
#[test]
fn sk15_the_module_declaration_survives_real_nix_syntax() {
  for (label, module) in [
    // A sibling attribute puts a `;` INSIDE the option path, which is
    // simply how one writes two settings in the same attrset.
    (
      "sibling attribute",
      "{\n  xi.sources = {\n    sync-mode = \"auto\";\n    secrets.deploy = \
       {\n      source = ./cred;\n    };\n  };\n}\n",
    ),
    // A flake ref carries a `#` fragment, and a `#` inside a string is
    // not a comment - cutting the line there took the declaration
    // that followed with it.
    (
      "hash inside a string",
      "{ config, lib, ... }:\n{\n  xi.sources = lib.mkIf (config.xi.flake == \
       \"github:me/cfg#laptop\") {\n    secrets.deploy = { source = ./cred; \
       };\n  };\n}\n",
    ),
    // An unterminated block comment ate to end of file. The file does
    // not lex, so what it declares has no answer, which withholds.
    (
      "unterminated comment",
      "{\n  /* a note someone forgot to close\n  xi.sources.secrets.deploy = \
       {\n    source = ./cred;\n  };\n}\n",
    ),
  ] {
    let world = World::new();
    world.commit(&world.sources_dir, "cred", PLAINTEXT, "the secret");
    leg_starts_at_head(&world);
    world.commit(
      &world.sources_dir,
      "cred",
      "ROTATED-NEVER-PRINT-b9cc\n",
      "rotate it",
    );
    world.commit(&world.sources_dir, "hosts/laptop.nix", module, "declare it");

    let rendered = sources_leg(&world, &no_secrets());
    assert!(
      !rendered.contains("PLAINTEXT-NEVER-PRINT")
        && !rendered.contains("ROTATED-NEVER-PRINT"),
      "the {label} spelling hid the declaration:\n{rendered}"
    );
  }
}

/// The false-positive control wave 11's adversary wrote independently,
/// kept here because the order-only rule is looser than what it
/// replaced and this is what stops it becoming a word search: `xi` in
/// a package list and another project's `secrets` option, with no
/// `sources` between them, still prints.
#[test]
fn sk15_a_package_list_and_another_projects_secrets_still_print() {
  let world = World::new();
  world.commit(&world.sources_dir, "notes.txt", "first\n", "notes");
  leg_starts_at_head(&world);
  world.commit(&world.sources_dir, "notes.txt", "second\n", "edit");
  world.commit(
    &world.sources_dir,
    "hosts/laptop.nix",
    "{ pkgs, ... }:\n{\n  environment.systemPackages = with pkgs; [ xi \
     nix-output-monitor ];\n  age.secrets.wifi.file = ./wifi.age;\n}\n",
    "unrelated options",
  );

  let rendered = sources_leg(&world, &no_secrets());
  assert!(
    rendered.contains("second"),
    "a package list naming xi must not withhold the leg:\n{rendered}"
  );
}
