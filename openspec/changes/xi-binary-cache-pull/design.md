# Design

## The two axes

The request names two flavours. There are really two independent axes, and
conflating them is what makes the problem look harder than it is.

**Axis 1, scope**: who the setting applies to. `Scope::System` means every user
on the box plus the daemon. `Scope::User` means one user's nix client. Already
modelled (`crates/xi-core/src/sources.rs:71`) and already resolved to concrete
paths by `ConfPaths::resolve_with` (`cache_prestage.rs:131`).

**Axis 2, ownership of `nix.conf`**: may xi write the file at all. Imperative
means yes, xi owns the write. Declarative means no, the file is a store symlink
and a write would take it out of management. Not modelled anywhere today; the
writer assumes imperative unconditionally.

The 2x2 is a genuine 2x2. Both scopes can be either flavour:

|                  | `nix.conf` imperative                             | `nix.conf` store-managed                                     |
| ---------------- | ------------------------------------------------- | ------------------------------------------------------------ |
| **System scope** | xi writes `xi.conf` + `!include`. **Needs root.** | xi MUST NOT write. NixOS / system-manager module renders it. |
| **User scope**   | xi writes `xi.conf` + `!include`. No root.        | xi MUST NOT write. **home-manager** module renders it.       |

The bottom-right cell is easy to miss and must not be. home-manager's own
`nix.settings` writes `~/.config/nix/nix.conf` through `xdg.configFile`, which
is a symlink into the store exactly like a NixOS `environment.etc` entry. So
"user scope" does not imply "xi may write". A standalone-home-manager user on a
non-NixOS host is the case that makes this concrete: `/etc/nix` is imperative
but root-owned, and `~/.config/nix` may be declaratively managed, so the only
workable non-root path for that user is the home-manager module, not a file xi
writes.

What saves the design is that **ownership is a property of a path, not of a
scope**. The detector in `xi-binary-cache-conf-owner` tests the path it is about
to write, so it answers correctly for all four cells without knowing which cell
it is in. The scope axis decides _which_ module option carries the settings when
the answer is declarative, and nothing else.

Consequence: three module heads, not two. The system-manager-safe head for the
top-right cell, and the home-manager head for the bottom-right.
`modules/home-manager/settings.nix` already is that head.

## Ownership is not specific to `nix.conf`

Generalising from the above: every file xi writes may be owned by a declarative
module, and `nix.conf` is only the instance that started this change.

xi's own home-manager module already store-symlinks two of them:
`xdg.configFile."xi/config.toml"` (`modules/home-manager/settings.nix:48`) and
`xdg.configFile."xi/sources.toml"` (`modules/home-manager/sources.nix:56`).

This has an immediate, concrete consequence for the key verb. `write_private`
(`crates/xi/src/config.rs:907`) opens with
`create(true).write(true).truncate(true)`, and opening a symlink for writing
_follows_ it. Pointed at a store path that is `EROFS`, and the following
`set_user_only_file` would fail the same way. So `ConfigStore::save` cannot work
at all when `config.toml` is home-manager-managed, and the failure surfaces as a
raw filesystem error from inside a write rather than as an explanation.

So the key verb MUST apply the same ownership test to `config.toml` that
prestage applies to `nix.conf`, and when the answer is declarative it MUST print
the `programs.xi.settings.cache.<name>.signing_key` assignment to add rather
than attempting a write. The key material itself is unaffected: it lives at a
path no module declares, so generating it is always permitted. Only recording
its path in `config.toml` is subject to ownership.

## Why detection, not configuration

A `flavour = "declarative"` config key would be a third place to get this wrong,
and it would be wrong exactly when the operator moved a machine between NixOS
and Debian, which is the moment the setting matters most.

The honest test is a property of the filesystem: `nix.conf` is store-managed iff
it is a symlink whose fully-resolved target lies under `/nix/store`. That covers
NixOS (`/etc/nix/nix.conf -> /etc/static/nix/nix.conf -> /nix/store/...`),
nix-darwin and system-manager with one predicate, and it does not probe for
`/etc/NIXOS` or ask which tool is in charge. It is also correct for the case
nobody plans for: an operator who hand-symlinked the file.

Detection is a read, so it is safe on every path including `xi build`.

`XI_NIX_SYSROOT` (`cache_prestage.rs:84`) already re-roots system paths for
tests and offline images, so the predicate must resolve relative to that root
rather than hardcoding `/nix/store`. A fixture under a temp sysroot must be able
to present both flavours.

## The `ConfOwner` seam

The codebase already puts every outside effect behind a trait: `AttrReader` for
`nix eval`, `KeyAdvertiser` for the HTTPS key check, `DaemonReload` for
`systemctl`. The module header says why, and it is the same reason here: a test
for "refuses to write a store-managed `nix.conf`" must not need a store-managed
`nix.conf`.

So: a `ConfOwner` trait with `Imperative` and `Declarative` implementations.
`Imperative` is today's `write_atomic` + `amend_nix_conf` + receipt path, moved
behind the trait with no behaviour change. `Declarative` never writes; it
returns the settings it would have written so the caller can render them.

What `Declarative` must NOT do is fail. "This host manages `nix.conf`
declaratively" is an answer, not a malfunction, in the same way
`cache_prestage.rs:852` already says "never prestaged is an answer, not a
malfunction". It reports `Superseded` and names the module option to set.

## Double declaration

Once both flavours exist, a host can have the cache twice: once from the module
and once from a stale imperative `xi.conf` written before the host went
declarative. The result is a duplicated substituter and, worse, possibly a stale
`pull_public_key` that no longer matches the signing key.

`cache_posthook` already solved the same class of problem the right way: it
refuses outright when a _different_ program holds `post-build-hook`
(`AmendError::ExistingHook`) rather than overwriting. Prestage's `!include` line
could coexist peacefully, which is why it did not need that guard, but a
duplicated substituter is not peaceful coexistence.

For the user-scope case there is a closer precedent still. `HomeActivationMode`
(`crates/xi-core/src/sources/deployment.rs:286`) already models exactly this
shape for home-manager: `Embedded` / `Standalone` / `Both` / `None`, with `Both`
carrying an overlap warning surfaced by `status` _before_ an activation decision
rather than only after one, through shared wording so the two surfaces cannot
drift. The cache overlap should follow it: same four-way resolution over "module
declares it" and "an imperative `xi.conf` declares it", same shared warning
text, same surfacing in `status` ahead of the decision.

So: `status` MUST detect and name the overlap, and `prestage` MUST refuse to add
an imperative entry for a substituter the module already declares, with a remedy
naming `unstage`.

## The root / non-root tension

Stated plainly: `xi build` runs unprivileged and needs the substituter in
effect. Writing `/etc/nix` needs root. If pull config only lives at system
scope, every build transitively depends on a root-only action having happened,
and the tempting fix is for the build to elevate on demand.

That fix is wrong, and the resolution has four parts.

### 1. A build does not need `/etc/nix`

It needs the setting in effect for _its_ nix client. For a trusted user, the
daemon honours `substituters` from the invoking user's `~/.config/nix/nix.conf`.
So user scope is sufficient for build-time pull, needs no root, and works
unchanged on a declaratively-managed host. **User scope is the default for the
pull config `xi build` depends on.** System scope becomes what it should be: an
explicit, occasional, machine-wide act for the benefit of other users, the
daemon's own substitution, and tools that are not xi.

### 2. A trust gate, because the no-root path has a real precondition

`substituters` is a trusted setting. For a user absent from `trusted-users`,
user-scope config is **silently ignored by the daemon**. Writing it anyway
produces exactly the failure this change exists to eliminate: a file that looks
like configuration and does nothing.

So the capability MUST read the effective `trusted-users` and branch on the
answer _before_ writing:

- Invoking user is trusted: user scope works, write it, done, no root.
- Invoking user is not trusted: user scope cannot work. Say so, and name the two
  real options (add the user to `trusted-users`, which is itself a privileged
  system edit, or use `trusted-substituters` so the untrusted user may select a
  cache the admin pre-approved). Do not write a file that will be ignored.

This is the `xi-2ffs` lesson generalised: never report success for a write that
cannot take effect.

### 3. No read-path verb may elevate

This is the rule that resolves the tension rather than papering over it. A
password prompt appearing in the middle of `xi build` is worse than a slow
build: it is unexpected, it blocks a pipeline, and in a non-interactive context
it hangs or fails for a reason unrelated to the build. `Build::run`
(`crates/xi-core/src/command.rs:1254`) does have an elevated path, but it is
reached only when the operator asked for it explicitly.

So: `xi build`, `xi cache doctor` and `xi ... sources cache status` are read
paths. They detect, they report, they emit remedies naming the privileged verb.
They never elevate and never write system paths. The privileged write lives in
`prestage` / `unstage` only.

### 4. Plan and apply, with elevation threaded where it belongs

`bootstrap.rs` already has the shape: `Action::describe()` renders one line per
phase for the operator to confirm, `apply()` performs it, and `Reversal` records
how to undo. The privileged cache write should reuse it, so that running
`prestage --scope system` unprivileged prints the plan and the exact elevated
command instead of failing with `EACCES` from inside a `write_atomic`.

And the one-line fix that makes the advertised flag real:
`crates/xi-nixos/src/nixos.rs:108` currently drops `elevation` for the `Sources`
arm while every sibling receives it. Thread it. The same drop exists on the
darwin, home and system heads and must be checked on each; for the home head the
correct scope is User, so the fix there is to confirm no system write is
reachable rather than to add elevation.

### Summary of the contract

| Verb                                                    | Scope                  | Writes                    | Elevates                            |
| ------------------------------------------------------- | ---------------------- | ------------------------- | ----------------------------------- |
| `xi build`                                              | reads effective config | never                     | never                               |
| `xi cache doctor`                                       | both, read-only        | never                     | never                               |
| `... sources cache status`                              | both, read-only        | never                     | never                               |
| `... cache prestage --scope user`                       | User                   | `~/.config/nix/`          | never                               |
| `... cache prestage --scope system`                     | System                 | `/etc/nix/` if imperative | yes, via `ElevationStrategy`        |
| `... cache prestage --scope system` on declarative host | System                 | never                     | never, refuses with a module remedy |

## Where the key fits

The key is upstream of all of it: prestaging a `pull_url` is pointless while
nothing signs the pushed paths, because `require-sigs = true` rejects unsigned
narinfos regardless of how the substituter got configured. Hence
`xi-binary-cache-key` first in the task order.

Open question for the key, resolved here rather than left to implementation:
**explicit verb, not implicit generation on first push.** Silent creation of
long-lived signing material during an unrelated command is unauditable, and the
operator cannot tell a freshly-minted key from a restored one. The frictionless
property is bought instead with a doctor remedy that names the exact verb, plus
a default path so the verb takes no arguments. Note that `ConfigStore::save`
(`crates/xi/src/config.rs:692`) exists but has no production caller today, so xi
writing back its own `config.toml` is new behaviour either way, and is worth
doing once, deliberately, rather than as a side effect of a push.

## Rejected alternatives

**Fall back from `push_url` to `pull_url`.** For `s3://bucket?endpoint=...` the
pull URL is a different scheme on a different host, so a derived value would be
wrong for exactly the R2 and S3 setups that motivated this. Rejected: a wrong
default is worse than an absent one, and the doctor can name the gap instead.

**Keep pull as per-invocation flags only.** Already the status quo. It cannot
help a plain `nix build`, cannot help another user, cannot help the daemon's own
substitution during a switch, and leaves nothing inspectable on the machine.

**Branch on flavour inside `write_atomic`.** Puts a policy decision inside a
byte-level helper shared with `cache_posthook`, which would inherit the branch
without having asked for it. The seam belongs one tier up.

**A `flavour` config key.** See "Why detection, not configuration".
