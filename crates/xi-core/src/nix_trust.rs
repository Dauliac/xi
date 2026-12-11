//! The trust gate for `xi-binary-cache-privilege`: may the invoking user
//! select a substituter at all, before xi writes a file saying it should.
//!
//! `substituters` is a **trusted** Nix setting. When a client asks the
//! daemon to fetch from a cache the client itself named, the daemon
//! honours the request only if the connecting user is in `trusted-users`
//! or the cache is in `trusted-substituters`; otherwise it drops the
//! setting on the floor and says nothing. So writing
//! `~/.config/nix/xi.conf` for an untrusted user produces a file that
//! looks exactly like working configuration and changes nothing, which
//! is the precise failure
//! `openspec/changes/xi-binary-cache-pull/proposal.md` exists to
//! eliminate. The gate is therefore a precondition on the write, not a
//! diagnostic after it: [`gate_write`] refuses and names remedies, and
//! the caller writes nothing.
//!
//! # Why a trait, and why not `crate::util`
//!
//! [`NixSettingReader`] is a trait for the reason the module header of
//! [`crate::sources::cache_prestage`] gives for its `AttrReader`: a test
//! for "an untrusted user is refused" must not need a host with a
//! nix-daemon, a populated `trusted-users` and a cache to talk to.
//!
//! [`crate::util::get_nix_experimental_features`] already shells out to
//! `nix config show`, so reusing it was the first thing tried. It does
//! not fit, for three reasons worth recording so nobody re-tries it: its
//! `capture_nix_stdout` helper is private, it memoises into a
//! process-global `OnceLock` (correct for experimental features, which
//! cannot change mid-process, wrong for a gate a test wants to vary
//! between cases in the same process), and it has no seam a fixture can
//! take. This module is the narrow reader task 5.1 calls for instead.
//!
//! # What this reader is careful about
//!
//! `nix config show` reports the *invoking user's* effective settings,
//! and a trusted setting read back out of the invoking user's own
//! `nix.conf` is worthless: any user can write `trusted-users = me` into
//! `~/.config/nix/nix.conf`, and the daemon ignores that line just as
//! thoroughly as it ignores their substituters. A gate that believed the
//! file would be a gate that answers "yes" to everyone. [`NixConfigShow`]
//! therefore clears [`USER_CONF_FILES_ENV`] for the one command it runs,
//! so the answer comes from the configuration the daemon itself reads.

use std::{fmt, process::Command};

use serde::{Deserialize, Serialize};
use tracing::debug;
use xi_view::Remedy;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// The Nix setting listing users whose trusted settings the daemon
/// honours.
pub const TRUSTED_USERS_SETTING: &str = "trusted-users";

/// The Nix setting listing caches an *untrusted* user is nevertheless
/// allowed to select.
pub const TRUSTED_SUBSTITUTERS_SETTING: &str = "trusted-substituters";

/// The env var naming which per-user `nix.conf` files Nix reads.
///
/// Set to the empty string it tokenises to an empty list, which is how
/// [`NixConfigShow`] asks for the host's answer rather than the invoking
/// user's self-report. See the module header.
pub const USER_CONF_FILES_ENV: &str = "NIX_USER_CONF_FILES";

/// The `trusted-users` entry meaning "every user".
///
/// Nix honours a literal `*` here, so a host that set it has opted every
/// user into trusted settings and the gate must not second-guess it.
const TRUSTED_USERS_WILDCARD: &str = "*";

/// The prefix that makes a `trusted-users` entry a group name.
const GROUP_PREFIX: char = '@';

// ---------------------------------------------------------------------------
// The reader
// ---------------------------------------------------------------------------

/// Reads one effective Nix setting, as the string `nix config show`
/// prints for it.
pub trait NixSettingReader {
  /// `Ok(Some(value))` when `nix` knows `setting`, `Ok(None)` when it
  /// does not.
  ///
  /// The `None` arm is not pedantry: `trusted-substituters` was
  /// `trusted-binary-caches` on old Nix, and a reader that reported
  /// "unknown setting" as a hard failure would turn a merely old host
  /// into an unusable one.
  ///
  /// # Errors
  ///
  /// Returns a message for a failure that is *not* "no such setting":
  /// a missing `nix`, a daemon that will not answer, non-UTF-8 output.
  /// Those must not be mistaken for "this host trusts nobody", because
  /// that reading would refuse a write the host in fact permits.
  fn setting(&self, setting: &str) -> Result<Option<String>, String>;
}

/// The real reader: one `nix config show <setting>` per setting, with
/// the invoking user's own `nix.conf` excluded.
#[derive(Debug, Clone, Copy, Default)]
pub struct NixConfigShow;

impl NixSettingReader for NixConfigShow {
  fn setting(&self, setting: &str) -> Result<Option<String>, String> {
    // `std::process::Command` rather than `nix_command::NixCommand`,
    // the way `SystemctlReload` spawns `systemctl` directly: what
    // matters here is the *environment* this one command runs in, and
    // nothing else NixCommand adds (flake overrides, log format,
    // build-output plumbing) applies to `nix config show`.
    let output = Command::new(nix_command::find_real_nix_binary())
      .args(["config", "show", setting])
      .env(USER_CONF_FILES_ENV, "")
      .output()
      .map_err(|e| format!("could not run nix config show {setting}: {e}"))?;

    if output.status.success() {
      let value = String::from_utf8(output.stdout).map_err(|_| {
        format!("nix config show {setting} produced non-UTF-8 output")
      })?;
      return Ok(Some(value));
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    if is_unknown_setting(&stderr) {
      debug!("this nix does not know the setting {setting}");
      return Ok(None);
    }
    Err(format!(
      "nix config show {setting} failed: {}",
      stderr.trim()
    ))
  }
}

/// Whether `stderr` is Nix saying it has never heard of the setting.
///
/// Matched on the message rather than on the exit status, because
/// `nix config show` exits non-zero for both "unknown setting" and "the
/// daemon is unreachable". Conflating those is what would let a down
/// daemon read as an empty `trusted-users`, which is the one wrong
/// answer this module exists to avoid.
fn is_unknown_setting(stderr: &str) -> bool {
  let lower = stderr.to_lowercase();
  lower.contains("unknown setting") || lower.contains("not a known setting")
}

/// Split a space-separated Nix setting value into its entries.
fn split_entries(raw: &str) -> Vec<String> {
  raw.split_whitespace().map(str::to_owned).collect()
}

// ---------------------------------------------------------------------------
// What the host trusts
// ---------------------------------------------------------------------------

/// The two settings the gate reads, as the host effectively has them.
///
/// A plain value with no behaviour, so a test writes down a host in
/// three lines instead of arranging one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustSettings {
  /// Users, `@group` entries and possibly `*`, verbatim as Nix reports
  /// them. Group entries are not resolved here: membership is a
  /// property of the *user*, so it is matched against
  /// [`InvokingUser::groups`].
  pub trusted_users:        Vec<String>,
  /// Caches an untrusted user may select anyway.
  pub trusted_substituters: Vec<String>,
}

impl TrustSettings {
  /// Read both settings through `reader`.
  ///
  /// A setting `nix` does not know reads as empty rather than as a
  /// failure, and that direction is not merely safe but true: an old
  /// Nix with no `trusted-substituters` cannot have pre-approved
  /// anything through it. Reading `trusted-users` as empty is equally
  /// safe because `root` is trusted by identity rather than by listing
  /// (see [`InvokingUser::is_root`]).
  ///
  /// # Errors
  ///
  /// Propagates a reader failure that is not "no such setting". The
  /// caller must not treat that as an untrusting host: it is a host
  /// whose trust could not be determined, so the write it gates stops
  /// on the error rather than on a refusal that names remedies the
  /// operator may already have applied.
  pub fn read(reader: &dyn NixSettingReader) -> Result<Self, String> {
    let read_list = |setting: &str| -> Result<Vec<String>, String> {
      Ok(
        reader
          .setting(setting)?
          .as_deref()
          .map(split_entries)
          .unwrap_or_default(),
      )
    };
    Ok(Self {
      trusted_users:        read_list(TRUSTED_USERS_SETTING)?,
      trusted_substituters: read_list(TRUSTED_SUBSTITUTERS_SETTING)?,
    })
  }
}

/// Who is asking, with enough identity to resolve an `@group` entry.
///
/// The groups travel *with* the user rather than being looked up inside
/// the gate, so the gate itself touches nothing outside the process and
/// a test can state "alice, in wheel" as a value.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvokingUser {
  /// The login name, as `trusted-users` would spell it.
  pub name:   String,
  /// Every group the user belongs to, without the `@`.
  pub groups: Vec<String>,
}

impl InvokingUser {
  /// A user with no supplementary groups, for callers and tests that
  /// only care about the name.
  #[must_use]
  pub fn named(name: impl Into<String>) -> Self {
    Self {
      name:   name.into(),
      groups: Vec::new(),
    }
  }

  /// Add the groups an `@group` entry could match.
  #[must_use]
  pub fn in_groups<I, S>(mut self, groups: I) -> Self
  where
    I: IntoIterator<Item = S>,
    S: Into<String>,
  {
    self.groups = groups.into_iter().map(Into::into).collect();
    self
  }

  /// Resolve the user running this process, name and groups.
  ///
  /// Kept apart from the gate on purpose: this is the only function
  /// here that reads process identity, so everything downstream of it
  /// stays a pure function of values. `nix::unistd` rather than
  /// `$USER`, because the daemon authenticates the peer's uid and an
  /// env var the caller can set is not that.
  ///
  /// # Errors
  ///
  /// Returns a message when the uid or its groups cannot be resolved.
  /// On a host with broken NSS that is a real possibility, and it must
  /// not be mistaken for an untrusted user.
  pub fn current() -> Result<Self, String> {
    let uid = nix::unistd::getuid();
    let name = nix::unistd::User::from_uid(uid)
      .map_err(|e| format!("could not resolve uid {uid}: {e}"))?
      .map(|user| user.name)
      .ok_or_else(|| format!("uid {uid} has no passwd entry"))?;

    let gids = nix::unistd::getgroups()
      .map_err(|e| format!("could not read the groups of uid {uid}: {e}"))?;
    let groups = gids
      .into_iter()
      .filter_map(|gid| {
        nix::unistd::Group::from_gid(gid)
          .ok()
          .flatten()
          .map(|group| group.name)
      })
      .collect();

    Ok(Self { name, groups })
  }

  /// Whether this is the root account.
  ///
  /// By name rather than by uid so the value stays a value a test can
  /// write down. The daemon trusts the root peer whether or not
  /// `trusted-users` lists it, so a host that narrowed `trusted-users`
  /// to one human has not thereby locked root out, and the gate must
  /// not pretend otherwise.
  #[must_use]
  pub fn is_root(&self) -> bool {
    self.name == "root"
  }

  /// Whether `settings` makes this user a trusted one.
  #[must_use]
  pub fn is_trusted(&self, settings: &TrustSettings) -> bool {
    if self.is_root() {
      return true;
    }
    settings.trusted_users.iter().any(|entry| {
      if entry == TRUSTED_USERS_WILDCARD {
        return true;
      }
      entry.strip_prefix(GROUP_PREFIX).map_or_else(
        || entry == &self.name,
        |group| self.groups.iter().any(|held| held == group),
      )
    })
  }
}

// ---------------------------------------------------------------------------
// The gate
// ---------------------------------------------------------------------------

/// Why a write is permitted, or the refusal that stops it.
///
/// Three variants rather than a `bool`, because the two permitting
/// answers are not interchangeable to a reader: "you are a trusted
/// user" holds for every cache this user will ever add, while "this one
/// cache is pre-approved" holds for exactly one and stops holding the
/// moment an administrator removes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrustVerdict {
  /// The user is in `trusted-users`, or is root, so any substituter
  /// they select is honoured.
  TrustedUser,
  /// The user is not trusted, but an administrator listed this
  /// substituter in `trusted-substituters`.
  PreApprovedSubstituter,
  /// Neither holds, so the daemon would ignore the setting and xi must
  /// not write it.
  Refused(TrustRefusal),
}

impl TrustVerdict {
  /// Whether the write this verdict gates may go ahead.
  #[must_use]
  pub const fn permits_write(&self) -> bool {
    matches!(self, Self::TrustedUser | Self::PreApprovedSubstituter)
  }

  /// The refusal, when there is one.
  #[must_use]
  pub const fn refusal(&self) -> Option<&TrustRefusal> {
    match self {
      Self::Refused(refusal) => Some(refusal),
      Self::TrustedUser | Self::PreApprovedSubstituter => None,
    }
  }
}

/// One substituter the invoking user may not select, with both ways out.
///
/// A value rather than a formatted sentence, so the two remedies stay
/// two remedies. They are different acts, by different people, with
/// very different blast radius, and folding them into one sentence is
/// how an operator ends up applying the broader one because it was
/// written first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustRefusal {
  /// The user whose config would have been written.
  pub user:        String,
  /// The cache that config would have selected.
  pub substituter: String,
}

impl TrustRefusal {
  /// Both remedies, narrower one last.
  ///
  /// Ordered deliberately: `trusted-substituters` is the smaller grant
  /// and the one an administrator should reach for, so it comes last
  /// where its condition can say why. Both are [`Remedy::when`] rather
  /// than `Remedy::always`, because neither is something the refused
  /// user can do. A remedy printed without the condition "an
  /// administrator applies it" reads as one they can run, and they
  /// cannot.
  #[must_use]
  pub fn remedies(&self) -> Vec<Remedy> {
    vec![
      Remedy::when(
        format!(
          "nix.settings.{TRUSTED_USERS_SETTING} = [ \"{}\" ];",
          self.user
        ),
        format!(
          "let {} select any substituter, by making them a trusted user",
          self.user
        ),
        "an administrator applies it, in the module that renders the system \
         nix.conf or in that file directly, followed by a nix-daemon reload; \
         it grants this user every trusted Nix setting, not only substituters",
      ),
      Remedy::when(
        format!(
          "nix.settings.{TRUSTED_SUBSTITUTERS_SETTING} = [ \"{}\" ];",
          self.substituter
        ),
        format!(
          "pre-approve {} so an untrusted user may select it",
          self.substituter
        ),
        "an administrator applies it; prefer this one, because it approves a \
         single cache rather than every trusted setting for a whole user",
      ),
    ]
  }
}

impl fmt::Display for TrustRefusal {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(
      f,
      "the nix daemon would ignore {}: {} is absent from {} and {} is absent \
       from {}, so pull config written for this user would look like \
       configuration and do nothing",
      self.substituter,
      self.user,
      TRUSTED_USERS_SETTING,
      self.substituter,
      TRUSTED_SUBSTITUTERS_SETTING,
    )
  }
}

impl std::error::Error for TrustRefusal {}

/// Strip what makes two spellings of one cache URL look like two caches.
///
/// `https://cache.example` and `https://cache.example/` are the same
/// substituter to Nix, and an operator who typed the trailing slash in
/// one file and not the other must not be refused over it.
fn normalise(substituter: &str) -> &str {
  substituter.trim_end_matches('/')
}

/// Whether `user` may select `substituter` on a host with `settings`.
///
/// The whole gate, as one pure function of three values: yes when the
/// user is in `trusted-users`, or when the substituter is in
/// `trusted-substituters`. Those are the only two ways the daemon
/// honours a client-selected cache, so they are the only two ways this
/// answers yes.
#[must_use]
pub fn may_select(
  user: &InvokingUser,
  substituter: &str,
  settings: &TrustSettings,
) -> TrustVerdict {
  if user.is_trusted(settings) {
    return TrustVerdict::TrustedUser;
  }
  let wanted = normalise(substituter);
  if settings
    .trusted_substituters
    .iter()
    .any(|approved| normalise(approved) == wanted)
  {
    return TrustVerdict::PreApprovedSubstituter;
  }
  TrustVerdict::Refused(TrustRefusal {
    user:        user.name.clone(),
    substituter: substituter.to_owned(),
  })
}

/// Gate a whole pull-config write.
///
/// The shape a write site wants: one call for the list it is about to
/// put in `xi.conf`, and nothing written unless every entry would take
/// effect. All-or-nothing on purpose. A partial write is the worst of
/// the available outcomes, because the file then lists caches the daemon
/// honours *and* caches it drops, with nothing in the file saying which
/// is which.
///
/// An empty list is permitted: there is nothing for the daemon to
/// ignore, so there is nothing to gate. A caller that treats an empty
/// resolved substituter list as its own problem reports it as one (task
/// 9.4); it is not a trust failure.
///
/// # Errors
///
/// Returns one [`TrustRefusal`] per substituter that would be ignored,
/// so the report can name every affected cache rather than only the
/// first.
pub fn gate_write(
  user: &InvokingUser,
  substituters: &[String],
  settings: &TrustSettings,
) -> Result<(), Vec<TrustRefusal>> {
  let refusals: Vec<TrustRefusal> = substituters
    .iter()
    .filter_map(|substituter| {
      may_select(user, substituter, settings).refusal().cloned()
    })
    .collect();

  if refusals.is_empty() {
    Ok(())
  } else {
    Err(refusals)
  }
}

#[cfg(test)]
#[expect(clippy::unwrap_used, reason = "Fine in tests")]
mod tests {
  use std::collections::BTreeMap;

  use super::*;

  /// A host's trust settings as a fixture table, so no test needs a
  /// nix-daemon. Same shape as the `AttrReader` fixture in
  /// `cache_prestage`'s own tests.
  ///
  /// A setting the table does not mention at all is a reader *failure*,
  /// not a `None`: `None` means "nix does not know this setting", and
  /// the two must stay distinguishable here or the test for the
  /// distinction could not exist.
  struct TableReader(BTreeMap<&'static str, Option<&'static str>>);

  impl TableReader {
    fn new(
      entries: impl IntoIterator<Item = (&'static str, Option<&'static str>)>,
    ) -> Self {
      Self(entries.into_iter().collect())
    }
  }

  impl NixSettingReader for TableReader {
    fn setting(&self, setting: &str) -> Result<Option<String>, String> {
      self
        .0
        .get(setting)
        .ok_or_else(|| format!("the fixture does not describe {setting}"))
        .map(|value| value.map(str::to_owned))
    }
  }

  const CACHE: &str = "https://cache.example";

  /// The table task 5.4 asks for: the three cases that decide whether a
  /// pull-config write may happen at all.
  #[test]
  fn the_gate_permits_exactly_the_two_cases_the_daemon_honours() {
    struct Case {
      name:     &'static str,
      user:     &'static str,
      settings: TrustSettings,
      permits:  bool,
      verdict:  Option<TrustVerdict>,
    }

    let cases = vec![
      Case {
        name:     "a trusted user may select any cache",
        user:     "alice",
        settings: TrustSettings {
          trusted_users:        vec!["root".to_owned(), "alice".to_owned()],
          trusted_substituters: Vec::new(),
        },
        permits:  true,
        verdict:  Some(TrustVerdict::TrustedUser),
      },
      Case {
        name:     "an untrusted user may select a pre-approved cache",
        user:     "bob",
        settings: TrustSettings {
          trusted_users:        vec!["root".to_owned()],
          trusted_substituters: vec![CACHE.to_owned()],
        },
        permits:  true,
        verdict:  Some(TrustVerdict::PreApprovedSubstituter),
      },
      Case {
        name:     "an untrusted user with neither is refused",
        user:     "bob",
        settings: TrustSettings {
          trusted_users:        vec!["root".to_owned()],
          trusted_substituters: Vec::new(),
        },
        permits:  false,
        verdict:  None,
      },
    ];

    for case in cases {
      let user = InvokingUser::named(case.user);
      let verdict = may_select(&user, CACHE, &case.settings);
      assert_eq!(
        verdict.permits_write(),
        case.permits,
        "{}: verdict was {verdict:?}",
        case.name
      );
      if let Some(expected) = case.verdict {
        assert_eq!(verdict, expected, "{}", case.name);
      }

      // The write site calls the plural form, so the table has to hold
      // for it too or the two could disagree.
      let gated = gate_write(&user, &[CACHE.to_owned()], &case.settings);
      assert_eq!(gated.is_ok(), case.permits, "{}", case.name);
    }
  }

  #[test]
  fn the_refusal_names_both_remedies() {
    let settings = TrustSettings {
      trusted_users:        vec!["root".to_owned()],
      trusted_substituters: Vec::new(),
    };
    let refusals =
      gate_write(&InvokingUser::named("bob"), &[CACHE.to_owned()], &settings)
        .unwrap_err();

    assert_eq!(refusals.len(), 1);
    let refusal = &refusals[0];
    assert_eq!(refusal.user, "bob");
    assert_eq!(refusal.substituter, CACHE);

    let remedies = refusal.remedies();
    assert_eq!(remedies.len(), 2);
    assert!(
      remedies[0].command.contains(TRUSTED_USERS_SETTING)
        && remedies[0].command.contains("bob"),
      "the first remedy must name adding the user to trusted-users: {:?}",
      remedies[0]
    );
    assert!(
      remedies[1].command.contains(TRUSTED_SUBSTITUTERS_SETTING)
        && remedies[1].command.contains(CACHE),
      "the second remedy must name pre-approving the cache: {:?}",
      remedies[1]
    );
    // Neither is something the refused user can run, so neither may be
    // printed without the condition that says who can.
    for remedy in &remedies {
      assert!(
        matches!(remedy.applicability, xi_view::Applicability::When(_)),
        "a remedy only an administrator can apply must say so: {remedy:?}"
      );
    }
    assert!(refusal.to_string().contains(CACHE));
  }

  #[test]
  fn root_is_trusted_without_being_listed() {
    // A host that narrowed trusted-users to one human has not locked
    // root out, and a gate that thought otherwise would refuse the one
    // account that can always write /etc/nix.
    let settings = TrustSettings {
      trusted_users:        vec!["alice".to_owned()],
      trusted_substituters: Vec::new(),
    };
    assert!(InvokingUser::named("root").is_trusted(&settings));
  }

  #[test]
  fn a_group_entry_matches_a_member() {
    let settings = TrustSettings {
      trusted_users:        vec!["@wheel".to_owned()],
      trusted_substituters: Vec::new(),
    };
    let member = InvokingUser::named("alice").in_groups(["users", "wheel"]);
    assert!(member.is_trusted(&settings));
    assert!(!InvokingUser::named("bob").is_trusted(&settings));
  }

  #[test]
  fn the_wildcard_trusts_everyone() {
    let settings = TrustSettings {
      trusted_users:        vec!["*".to_owned()],
      trusted_substituters: Vec::new(),
    };
    assert!(InvokingUser::named("nobody").is_trusted(&settings));
  }

  #[test]
  fn a_trailing_slash_is_not_a_different_cache() {
    let settings = TrustSettings {
      trusted_users:        Vec::new(),
      trusted_substituters: vec!["https://cache.example/".to_owned()],
    };
    assert_eq!(
      may_select(&InvokingUser::named("bob"), CACHE, &settings),
      TrustVerdict::PreApprovedSubstituter
    );
  }

  #[test]
  fn nothing_to_write_is_nothing_to_gate() {
    // An empty substituter list is task 9.4's report, not a refusal.
    let settings = TrustSettings::default();
    assert!(gate_write(&InvokingUser::named("bob"), &[], &settings).is_ok());
  }

  #[test]
  fn every_refused_cache_is_named_not_only_the_first() {
    let settings = TrustSettings {
      trusted_users:        Vec::new(),
      trusted_substituters: vec!["https://ok.example".to_owned()],
    };
    let refusals = gate_write(
      &InvokingUser::named("bob"),
      &[
        "https://ok.example".to_owned(),
        "https://a.example".to_owned(),
        "https://b.example".to_owned(),
      ],
      &settings,
    )
    .unwrap_err();
    let named: Vec<&str> =
      refusals.iter().map(|r| r.substituter.as_str()).collect();
    assert_eq!(named, vec!["https://a.example", "https://b.example"]);
  }

  #[test]
  fn the_reader_parses_both_settings() {
    let reader = TableReader::new([
      (TRUSTED_USERS_SETTING, Some("root  @wheel alice\n")),
      (
        TRUSTED_SUBSTITUTERS_SETTING,
        Some("https://cache.example\n"),
      ),
    ]);
    let settings = TrustSettings::read(&reader).unwrap();
    assert_eq!(settings.trusted_users, vec!["root", "@wheel", "alice"]);
    assert_eq!(settings.trusted_substituters, vec![CACHE]);
  }

  #[test]
  fn a_setting_this_nix_does_not_know_reads_as_empty() {
    // Old Nix called it trusted-binary-caches. A host that cannot name
    // the setting cannot have pre-approved anything through it, so
    // empty is true here rather than merely safe.
    let reader = TableReader::new([
      (TRUSTED_USERS_SETTING, Some("root")),
      (TRUSTED_SUBSTITUTERS_SETTING, None),
    ]);
    let settings = TrustSettings::read(&reader).unwrap();
    assert_eq!(settings.trusted_users, vec!["root"]);
    assert!(settings.trusted_substituters.is_empty());
  }

  #[test]
  fn a_reader_failure_is_not_an_untrusting_host() {
    // The fixture describes no settings at all, standing in for a
    // missing nix or an unreachable daemon. That must surface as an
    // error, because reading it as "trusts nobody" would refuse writes
    // the host in fact permits.
    let reader = TableReader::new([]);
    assert!(TrustSettings::read(&reader).is_err());
  }

  #[test]
  fn an_unknown_setting_is_told_apart_from_a_down_daemon() {
    assert!(is_unknown_setting("error: unknown setting 'trusted-foo'"));
    assert!(is_unknown_setting("warning: 'x' is not a known setting"));
    assert!(!is_unknown_setting(
      "error: cannot connect to socket at '/nix/var/nix/daemon-socket/socket'"
    ));
  }
}
