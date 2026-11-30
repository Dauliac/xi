//! Locate-and-run: comma-style execution via nix-index.
//!
//! Resolves a bare command name (e.g. `cowsay`) to a nixpkgs derivation
//! using `nix-locate`, builds it, then executes the
//! binary directly from the store path.

use std::{
  io::{BufRead, Write as _},
  os::unix::process::CommandExt,
  path::{Path, PathBuf},
  process::{Command, Stdio},
};

use color_eyre::{Result, eyre::bail};
use tracing::{debug, info};
use xi_core::sink::{Sink, Stream};
use xi_view::{Note, Outcome, Plain, Renderer as _, Report, View, ViewName};

// ---------------------------------------------------------------------------
// Source of packages (which nixpkgs to build against)
// ---------------------------------------------------------------------------

/// Where to resolve a located derivation from.
///
/// Locate mode always resolves attribute names via the system `nix-index`
/// database (there is only one), but the *build* can target different
/// nixpkgs sources:
/// - `SystemNixpkgs`: rolling registry entry (`nixpkgs#<attr>`).
/// - `FlakeNixpkgs`: a specific flake reference (e.g. the current flake's
///   locked `nixpkgs` input), giving a reproducible build.
#[derive(Debug, Clone)]
pub enum LocateSource {
  /// Build against the user's system flake-registry entry for `nixpkgs`.
  SystemNixpkgs,
  /// Build against a specific flake reference, e.g.
  /// `github:NixOS/nixpkgs/<rev>`. Typically the local flake's locked
  /// `nixpkgs` input.
  FlakeNixpkgs { flakeref: String },
}

impl LocateSource {
  /// The flake reference string (left side of `#`).
  #[must_use]
  pub fn flakeref(&self) -> &str {
    match self {
      Self::SystemNixpkgs => "nixpkgs",
      Self::FlakeNixpkgs { flakeref } => flakeref,
    }
  }

  /// A nix installable string like `nixpkgs#hello` or `github:.../rev#hello`.
  #[must_use]
  pub fn installable(&self, attr: &str) -> String {
    format!("{}#{}", self.flakeref(), attr)
  }

  /// Short human-readable label for status messages.
  #[must_use]
  pub const fn label(&self) -> &'static str {
    match self {
      Self::SystemNixpkgs => "system nixpkgs",
      Self::FlakeNixpkgs { .. } => "flake's nixpkgs",
    }
  }

  /// Stable id used to segment on-disk cache entries so paths cached against
  /// one source don't collide with another.
  fn cache_id(&self) -> String {
    match self {
      Self::SystemNixpkgs => "system".to_string(),
      Self::FlakeNixpkgs { flakeref } => {
        // Short hash of the flakeref (locked, so stable across runs).
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        flakeref.hash(&mut h);
        format!("flake-{:x}", h.finish())
      },
    }
  }
}

// ---------------------------------------------------------------------------
// Cache
// ---------------------------------------------------------------------------

/// Cache level for locate results.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CacheLevel {
  /// No caching — always re-query nix-locate and rebuild.
  Disabled,
  /// Cache the chosen derivation name (re-build each time).
  Choice,
  /// Cache both the derivation name and the resolved store path.
  #[default]
  Full,
}

impl CacheLevel {
  #[must_use]
  pub const fn from_u8(v: u8) -> Self {
    match v {
      0 => Self::Disabled,
      1 => Self::Choice,
      _ => Self::Full,
    }
  }
}

/// Simple JSON key-value cache stored in `~/.cache/xi/locate/`.
///
/// Choices (command → attr) are shared across sources — attribute
/// resolution comes from the single system nix-index database. Store paths
/// (attr → /nix/store/...) are segmented by source, since the same attr
/// against different nixpkgs revs produces different store paths.
pub struct LocateCache {
  dir:        PathBuf,
  level:      CacheLevel,
  paths_file: String,
}

/// Cached choice entry: command → derivation attribute.
#[derive(Debug, serde::Serialize, serde::Deserialize, Default)]
struct ChoicesMap(std::collections::HashMap<String, String>);

/// Cached path entry: derivation → store path.
#[derive(Debug, serde::Serialize, serde::Deserialize, Default)]
struct PathsMap(std::collections::HashMap<String, String>);

impl LocateCache {
  #[must_use]
  pub fn new(level: CacheLevel, source: &LocateSource) -> Self {
    let dir = xi_core::dirs::xdg_cache_dir().join("locate");
    let paths_file = format!("paths-{}.json", source.cache_id());
    Self {
      dir,
      level,
      paths_file,
    }
  }

  /// Look up a cached store path for a command (level 2 hit).
  pub fn get_path(&self, command: &str) -> Option<PathBuf> {
    if self.level != CacheLevel::Full {
      return None;
    }
    let choices = self.load_choices();
    let derivation = choices.0.get(command)?;
    let paths = self.load_paths();
    paths.0.get(derivation).map(PathBuf::from)
  }

  /// Look up a cached derivation choice for a command (level 1 hit).
  pub fn get_choice(&self, command: &str) -> Option<String> {
    if self.level == CacheLevel::Disabled {
      return None;
    }
    self.load_choices().0.get(command).cloned()
  }

  /// Save a command → derivation choice.
  pub fn save_choice(&self, command: &str, derivation: &str) {
    if self.level == CacheLevel::Disabled {
      return;
    }
    let mut choices = self.load_choices();
    choices
      .0
      .insert(command.to_string(), derivation.to_string());
    self.write_json("choices.json", &choices);
  }

  /// Save a derivation → store path mapping.
  pub fn save_path(&self, derivation: &str, store_path: &Path) {
    if self.level != CacheLevel::Full {
      return;
    }
    let mut paths = self.load_paths();
    paths.0.insert(
      derivation.to_string(),
      store_path.to_string_lossy().to_string(),
    );
    let filename = self.paths_file.clone();
    self.write_json(&filename, &paths);
  }

  fn load_choices(&self) -> ChoicesMap {
    self.read_json("choices.json").unwrap_or_default()
  }

  fn load_paths(&self) -> PathsMap {
    self.read_json(&self.paths_file).unwrap_or_default()
  }

  fn read_json<T: serde::de::DeserializeOwned>(
    &self,
    filename: &str,
  ) -> Option<T> {
    let path = self.dir.join(filename);
    let content = std::fs::read_to_string(&path).ok()?;
    serde_json::from_str(&content).ok()
  }

  fn write_json<T: serde::Serialize>(&self, filename: &str, value: &T) {
    if let Err(e) = std::fs::create_dir_all(&self.dir) {
      debug!("[locate] failed to create cache dir: {e}");
      return;
    }
    let path = self.dir.join(filename);
    match serde_json::to_string_pretty(value) {
      Ok(json) => {
        if let Err(e) = std::fs::write(&path, json) {
          debug!("[locate] failed to write {}: {e}", path.display());
        }
      },
      Err(e) => debug!("[locate] failed to serialize cache: {e}"),
    }
  }
}

// ---------------------------------------------------------------------------
// nix-locate
// ---------------------------------------------------------------------------

/// Output specifiers that `nix-locate` appends to attribute paths.
/// These need to be stripped to get a clean derivation name.
const NIX_OUTPUT_SUFFIXES: &[&str] = &[
  ".out", ".bin", ".dev", ".lib", ".man", ".doc", ".info", ".debug",
];

/// Strip a trailing nix output suffix (`.out`, `.bin`, ...) from an
/// attribute path. Returns the unchanged path if no known suffix is found.
fn strip_output_suffix(attr: &str) -> &str {
  for suffix in NIX_OUTPUT_SUFFIXES {
    if let Some(stripped) = attr.strip_suffix(suffix) {
      return stripped;
    }
  }
  attr
}

/// Rank a candidate for command `cmd`: lower rank = better match.
/// - 0: exact match (e.g. `hello` for command `hello`)
/// - 1: last attribute segment matches (e.g. `haskellPackages.hello`)
/// - 2: attribute contains the command name
/// - 3: everything else (unrelated packages that happen to ship `/bin/<cmd>`)
fn rank_candidate(attr: &str, cmd: &str) -> u8 {
  if attr == cmd {
    return 0;
  }
  if let Some(last) = attr.rsplit('.').next()
    && last == cmd
  {
    return 1;
  }
  if attr.contains(cmd) {
    return 2;
  }
  3
}

/// Query `nix-locate` for packages providing `/bin/<command>`.
///
/// Returns a ranked list of derivation attribute names (e.g. `cowsay`,
/// `neo-cowsay`). Output suffixes (`.out`, `.bin`) are stripped, entries
/// under `tests.*` are filtered out, and exact matches are surfaced first.
pub fn nix_locate(command: &str) -> Result<Vec<String>> {
  let bin_pattern = format!("/bin/{command}");

  let output = Command::new("nix-locate")
    .args(["--minimal", "--at-root", "--whole-name", &bin_pattern])
    .stderr(Stdio::piped())
    .stdout(Stdio::piped())
    .output()
    .map_err(|e| {
      color_eyre::eyre::eyre!(
        "Failed to run nix-locate (is nix-index installed?): {e}\nInstall it \
         with: nix profile install nixpkgs#nix-index\nThen run: nix-index  \
         (or use nix-index-database for pre-built indexes)"
      )
    })?;

  if !output.status.success() {
    let stderr = String::from_utf8_lossy(&output.stderr);
    if stderr.contains("no database") || stderr.contains("No such file") {
      bail!(
        "nix-index database not found.\n\
         Run `nix-index` to build it, or use nix-index-database for \
         pre-built indexes:\n\
         https://github.com/nix-community/nix-index-database"
      );
    }
    bail!("nix-locate failed: {stderr}");
  }

  let stdout = String::from_utf8_lossy(&output.stdout);

  // Normalize each candidate (strip `nixpkgs.` prefix + output suffix)
  // and drop `tests.*` derivations which are internal nixpkgs test
  // fixtures, not user-installable packages.
  let mut seen = std::collections::HashSet::new();
  let mut results: Vec<String> = stdout
    .lines()
    .filter(|line| !line.is_empty())
    .map(|line| {
      let without_prefix = line.strip_prefix("nixpkgs.").unwrap_or(line);
      strip_output_suffix(without_prefix).to_string()
    })
    .filter(|attr| !attr.starts_with("tests."))
    .filter(|attr| seen.insert(attr.clone()))
    .collect();

  // Rank: exact match > last-segment match > substring > everything else.
  // Within the same rank, shorter attribute paths are preferred.
  results.sort_by(|a, b| {
    rank_candidate(a, command)
      .cmp(&rank_candidate(b, command))
      .then_with(|| a.len().cmp(&b.len()))
      .then_with(|| a.cmp(b))
  });

  Ok(results)
}

// ---------------------------------------------------------------------------
// Interactive picker
// ---------------------------------------------------------------------------

/// Pick one derivation from a list of candidates using an interactive picker.
///
/// Tries `fzy` first, then `fzf`, then falls back to a simple numbered menu.
pub fn pick(
  candidates: &[String],
  command: &str,
  sink: &Sink,
) -> Result<String> {
  if candidates.is_empty() {
    bail!(
      "command '{command}' not found in nix-index database.\nMake sure your \
       nix-index database is up to date."
    );
  }

  if candidates.len() == 1 {
    return Ok(candidates[0].clone());
  }

  // Try fzy, then fzf
  for picker_bin in &["fzy", "fzf"] {
    if which::which(picker_bin).is_ok()
      && let Ok(choice) = run_picker(picker_bin, candidates, command)
    {
      return Ok(choice);
    }
  }

  // Fallback: numbered menu on stderr
  pick_numbered_menu(candidates, command, sink)
}

fn run_picker(
  picker: &str,
  candidates: &[String],
  command: &str,
) -> Result<String> {
  let prompt = format!("Pick package for '{command}': ");

  let mut args: Vec<&str> = Vec::new();
  if picker == "fzy" {
    args.extend(["--prompt", &prompt]);
  } else if picker == "fzf" {
    args.extend(["--prompt", &prompt, "--height", "~40%", "--reverse"]);
  }

  let mut child = Command::new(picker)
    .args(&args)
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::inherit())
    .spawn()
    .map_err(|e| color_eyre::eyre::eyre!("Failed to start {picker}: {e}"))?;

  if let Some(ref mut stdin) = child.stdin {
    for candidate in candidates {
      let _ = writeln!(stdin, "{candidate}");
    }
  }
  drop(child.stdin.take());

  let output = child.wait_with_output()?;
  if !output.status.success() {
    bail!("picker cancelled");
  }

  let choice = String::from_utf8_lossy(&output.stdout).trim().to_string();
  if choice.is_empty() {
    bail!("no package selected");
  }
  Ok(choice)
}

fn pick_numbered_menu(
  candidates: &[String],
  command: &str,
  sink: &Sink,
) -> Result<String> {
  sink.line(
    Stream::Err,
    format_args!("Multiple packages provide '{command}':"),
  );
  for (i, candidate) in candidates.iter().enumerate() {
    sink.line(Stream::Err, format_args!("  [{}] {candidate}", i + 1));
  }
  sink.fragment(Stream::Err, format_args!("Pick [1-{}]: ", candidates.len()));
  // The prompt has to be on screen before the read blocks, and the sink's
  // line writers deliberately drop errors, so the flush goes through
  // `Sink::writer`, which reports them.
  sink.writer(Stream::Err).flush()?;

  let mut input = String::new();
  std::io::stdin().lock().read_line(&mut input)?;
  let input = input.trim();

  let index: usize = input
    .parse::<usize>()
    .map_err(|_| color_eyre::eyre::eyre!("invalid selection: {input}"))?;

  if index == 0 || index > candidates.len() {
    bail!("selection out of range: {index}");
  }

  Ok(candidates[index - 1].clone())
}

// ---------------------------------------------------------------------------
// Build + resolve store path
// ---------------------------------------------------------------------------

/// Build a nixpkgs derivation and return its store path.
///
/// Phase 1: build the package.
/// Phase 2: query `--print-out-paths` (instant, already cached in store).
pub fn build_and_resolve_path(
  source: &LocateSource,
  attr: &str,
  passthrough_args: &[String],
  sink: &Sink,
) -> Result<PathBuf> {
  let installable = source.installable(attr);

  info!("Building {installable}");

  // Phase 1: build
  let build_cmd = nix_command::NixCommand::new(nix_command::CommandKind::Build)
    .print_build_logs(false)
    .arg(&installable)
    .arg("--no-link")
    .args(passthrough_args);

  // `None`: bead xi-n8ci. `xi run` tiers 2 and 3 reach here, and no
  // caller on that path carries a monitor to hand down yet.
  crate::execute_build_live(&build_cmd, false, sink, None)?;

  // Phase 2: resolve store path (instant — derivation is cached)
  let path_cmd = nix_command::NixCommand::new(nix_command::CommandKind::Build)
    .print_build_logs(false)
    .arg(&installable)
    .arg("--no-link")
    .arg("--print-out-paths");

  let output = path_cmd.output().map_err(|e| {
    color_eyre::eyre::eyre!("Failed to resolve store path: {e}")
  })?;

  if !output.status.success() {
    let stderr = String::from_utf8_lossy(&output.stderr);
    bail!("nix build --print-out-paths failed:\n{stderr}");
  }

  let stdout = String::from_utf8_lossy(&output.stdout);
  let store_path = stdout
    .lines()
    .next()
    .ok_or_else(|| color_eyre::eyre::eyre!("nix build produced no output"))?
    .trim();

  if store_path.is_empty() {
    bail!("nix build --print-out-paths returned empty output");
  }

  Ok(PathBuf::from(store_path))
}

// ---------------------------------------------------------------------------
// Orchestrator
// ---------------------------------------------------------------------------

/// Locate a command via nix-index and run it from the given source.
///
/// This is the main entry point for `xi run --locate` and for the fallback
/// tiers in `xi run`.
#[allow(clippy::too_many_arguments)]
pub fn locate_and_run(
  source: &LocateSource,
  command: &str,
  extra_args: &[String],
  passthrough_args: &[String],
  cache_level: CacheLevel,
  shell_mode: bool,
  install_mode: bool,
  sink: &Sink,
) -> Result<()> {
  let cache = LocateCache::new(cache_level, source);

  // --- Cache level 2: direct store path exec ---
  if let Some(cached_path) = cache.get_path(command) {
    let bin_path = cached_path.join("bin").join(command);
    if bin_path.exists() {
      debug!("[locate] cache hit (path): {}", cached_path.display());
      if shell_mode {
        return open_shell_from_cache(&cached_path, passthrough_args);
      }
      if install_mode {
        let derivation = cache
          .get_choice(command)
          .unwrap_or_else(|| command.to_string());
        return install_package(&derivation, sink);
      }
      return exec_from_store(&bin_path, command, extra_args);
    }
    debug!("[locate] cached path is stale, rebuilding");
  }

  // --- Resolve derivation (cache level 1 or nix-locate) ---
  let attr = if let Some(cached_choice) = cache.get_choice(command) {
    debug!("[locate] cache hit (choice): {cached_choice}");
    cached_choice
  } else {
    say(
      sink,
      Outcome::Info,
      format!("searching {} for {command}", source.label()),
    );

    let candidates = nix_locate(command)?;

    if candidates.is_empty() {
      bail!(
        "command '{command}' not found in nix-index database.\nMake sure your \
         nix-index database is up to date."
      );
    }

    let chosen = pick(&candidates, command, sink)?;
    cache.save_choice(command, &chosen);
    say(
      sink,
      Outcome::Ok,
      format!("found {}", source.installable(&chosen)),
    );
    chosen
  };

  // --- Install mode: nix profile install ---
  // Only meaningful against system nixpkgs — flake-input builds don't
  // belong in the user's profile.
  if install_mode {
    return install_package(&source.installable(&attr), sink);
  }

  // --- Build + resolve store path ---
  let store_path =
    build_and_resolve_path(source, &attr, passthrough_args, sink)?;
  cache.save_path(&attr, &store_path);

  // --- Shell mode: open nix shell ---
  if shell_mode {
    let installable = source.installable(&attr);
    info!("Opening shell with {installable}");
    let cmd = nix_command::NixCommand::new(nix_command::CommandKind::Shell)
      .arg(&installable)
      .args(passthrough_args);
    return crate::run_interactive(&cmd);
  }

  // --- Execute ---
  let bin_path = store_path.join("bin").join(command);
  if !bin_path.exists() {
    if let Some(found) = find_binary_in_store(&store_path, command) {
      return exec_from_store(&found, command, extra_args);
    }
    bail!(
      "Package {} was built but /bin/{command} not found in {}.\nThe package \
       may provide a different binary name.",
      source.installable(&attr),
      store_path.display()
    );
  }

  exec_from_store(&bin_path, command, extra_args)
}

/// Say one thing about the locate run, with its severity, through the
/// design system.
///
/// The three call sites wrote `style::labeled_status(icon, "locate", msg)`,
/// which renders `"{glyph} [locate] {msg}"`: two decisions no call site may
/// take, a glyph chosen as ink and the bracketed label section 8.1 removed
/// from `xi show`.
///
/// The label is dropped rather than redrawn, and that is the finding.
/// `"locate"` was a constant at all three sites, so it was neither a
/// subject nor arbitrary text - it named this module, and each of the three
/// sentences already says what the module just did. A delimited tag over
/// arbitrary prose is the one thing `xi-view` has no row for; nothing here
/// needed one.
///
/// A [`Note`] and not a status row in [`xi_view::RowState::Running`], which
/// is what `xi_core::style`'s own table maps `Icon::Loading` to.
/// `xi-develop`'s `ui::loading` settled that for this exact shape and
/// recorded why: an append-only line cannot be revised when the work it
/// announces finishes, so a line that says `running` on a stderr that
/// scrolls says it forever. [`Outcome::Info`] is the honest severity for a
/// statement about work in flight, and the words carry the rest.
///
/// `Plain::bare()` because `locate_and_run` is reached through `run` and
/// `run_locate_via`, neither of which is handed a `&dyn Renderer`; it is
/// what this crate's five other render sites do, and bead xi-dqc4 is the
/// one that converts them together. Threading the composition root's
/// renderer down to here crosses crates this change does not own.
fn say(sink: &Sink, outcome: Outcome, text: impl Into<String>) {
  let view = View::report(
    ViewName::StatusReport,
    Report::new().noting(Note::new(outcome, text)),
  );
  for line in Plain::bare().render_to_string(&view).lines() {
    sink.line(Stream::Err, line);
  }
}

/// Execute a binary directly from the nix store.
fn exec_from_store(
  bin_path: &Path,
  command: &str,
  extra_args: &[String],
) -> Result<()> {
  debug!(
    "[locate] exec {} {}",
    bin_path.display(),
    extra_args.join(" ")
  );

  // Use std::process::Command with exec() for direct replacement on Unix
  let err = Command::new(bin_path).args(extra_args).exec();

  // exec() only returns on error
  bail!("failed to exec '{command}': {err}");
}

/// Open a nix shell with a cached store path in `$PATH`.
fn open_shell_from_cache(
  store_path: &Path,
  passthrough_args: &[String],
) -> Result<()> {
  // Use nix shell with the store path directly
  let cmd = nix_command::NixCommand::new(nix_command::CommandKind::Shell)
    .arg(store_path.to_string_lossy().as_ref())
    .args(passthrough_args);
  crate::run_interactive(&cmd)
}

/// Install a package via `nix profile install`.
fn install_package(installable: &str, sink: &Sink) -> Result<()> {
  info!("Installing {installable}");

  let status = Command::new(nix_command::find_real_nix_binary())
    .args(["profile", "install", installable])
    .stdin(Stdio::inherit())
    .stdout(Stdio::inherit())
    .stderr(Stdio::inherit())
    .status()
    .map_err(|e| {
      color_eyre::eyre::eyre!("Failed to run nix profile install: {e}")
    })?;

  if !status.success() {
    bail!("nix profile install exited with status {status}");
  }

  say(sink, Outcome::Ok, format!("installed {installable}"));

  Ok(())
}

/// Try to find a binary in a store path's bin directory.
fn find_binary_in_store(store_path: &Path, _command: &str) -> Option<PathBuf> {
  let bin_dir = store_path.join("bin");
  if !bin_dir.is_dir() {
    return None;
  }

  // Return the first executable found
  let entries = std::fs::read_dir(&bin_dir).ok()?;
  for entry in entries.flatten() {
    let path = entry.path();
    if path.is_file() {
      return Some(path);
    }
  }

  None
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn cache_level_from_u8() {
    assert_eq!(CacheLevel::from_u8(0), CacheLevel::Disabled);
    assert_eq!(CacheLevel::from_u8(1), CacheLevel::Choice);
    assert_eq!(CacheLevel::from_u8(2), CacheLevel::Full);
    assert_eq!(CacheLevel::from_u8(42), CacheLevel::Full);
  }

  #[test]
  fn cache_level_default_is_full() {
    assert_eq!(CacheLevel::default(), CacheLevel::Full);
  }

  #[test]
  fn cache_roundtrip_in_tempdir() {
    let dir = tempfile::tempdir().expect("tempdir");
    let cache = LocateCache {
      dir:        dir.path().to_path_buf(),
      level:      CacheLevel::Full,
      paths_file: "paths-test.json".to_string(),
    };

    // Initially empty
    assert!(cache.get_choice("cowsay").is_none());
    assert!(cache.get_path("cowsay").is_none());

    // Save choice
    cache.save_choice("cowsay", "cowsay");
    assert_eq!(cache.get_choice("cowsay").as_deref(), Some("cowsay"));

    // Save path
    let fake_path = PathBuf::from("/nix/store/abc-cowsay-3.04");
    cache.save_path("cowsay", &fake_path);
    assert_eq!(cache.get_path("cowsay"), Some(fake_path));
  }

  #[test]
  fn cache_disabled_returns_none() {
    let dir = tempfile::tempdir().expect("tempdir");
    let cache = LocateCache {
      dir:        dir.path().to_path_buf(),
      level:      CacheLevel::Disabled,
      paths_file: "paths-test.json".to_string(),
    };

    cache.save_choice("cowsay", "cowsay");
    assert!(cache.get_choice("cowsay").is_none());
  }

  #[test]
  fn strip_output_suffix_strips_known_outputs() {
    assert_eq!(strip_output_suffix("hello.out"), "hello");
    assert_eq!(strip_output_suffix("foo.bin"), "foo");
    assert_eq!(strip_output_suffix("pkg.dev"), "pkg");
    assert_eq!(
      strip_output_suffix("haskellPackages.hello.out"),
      "haskellPackages.hello"
    );
  }

  #[test]
  fn strip_output_suffix_leaves_unknown_suffix_intact() {
    // `.hello` is not an output specifier — leave alone
    assert_eq!(strip_output_suffix("pkg.hello"), "pkg.hello");
    assert_eq!(strip_output_suffix("cowsay"), "cowsay");
  }

  #[test]
  fn locate_source_installable_shape() {
    assert_eq!(
      LocateSource::SystemNixpkgs.installable("hello"),
      "nixpkgs#hello"
    );
    assert_eq!(
      LocateSource::FlakeNixpkgs {
        flakeref: "github:NixOS/nixpkgs/abc123".to_string(),
      }
      .installable("hello"),
      "github:NixOS/nixpkgs/abc123#hello"
    );
  }

  #[test]
  fn locate_source_cache_ids_disjoint_across_sources() {
    let sys = LocateSource::SystemNixpkgs.cache_id();
    let flake_a = LocateSource::FlakeNixpkgs {
      flakeref: "github:NixOS/nixpkgs/aaa".to_string(),
    }
    .cache_id();
    let flake_b = LocateSource::FlakeNixpkgs {
      flakeref: "github:NixOS/nixpkgs/bbb".to_string(),
    }
    .cache_id();

    assert_eq!(sys, "system");
    assert!(flake_a.starts_with("flake-"));
    assert_ne!(flake_a, flake_b);
    assert_ne!(sys, flake_a);
  }

  #[test]
  fn rank_prefers_exact_then_last_segment_then_substring() {
    assert_eq!(rank_candidate("hello", "hello"), 0);
    assert_eq!(rank_candidate("haskellPackages.hello", "hello"), 1);
    assert_eq!(rank_candidate("helloFromCabalSdist", "hello"), 2);
    assert_eq!(rank_candidate("mbedtls", "hello"), 3);
  }

  #[test]
  fn cache_choice_level_does_not_cache_path() {
    let dir = tempfile::tempdir().expect("tempdir");
    let cache = LocateCache {
      dir:        dir.path().to_path_buf(),
      level:      CacheLevel::Choice,
      paths_file: "paths-test.json".to_string(),
    };

    cache.save_choice("cowsay", "cowsay");
    assert_eq!(cache.get_choice("cowsay").as_deref(), Some("cowsay"));

    cache.save_path("cowsay", Path::new("/nix/store/abc"));
    assert!(cache.get_path("cowsay").is_none());
  }
}
