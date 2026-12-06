# Tasks

No task here touches a crate, a `modules/` file, or a `nix/` check. If one turns
out to need that, stop and say so: it means `design.md`'s central finding ("xi
needs no new code for this") was wrong and the proposal has to be rewritten
before the fixture is.

## 0. De-risk the one remaining unknown first

The spike lives outside `tests/vm-lab/` and is thrown away. It is not allowed to
grow into the fixture: a spike that gets promoted is a spike that stopped
answering a yes/no question.

- [ ] 0.1 Does `nix copy --to s3://...` round-trip against `services.rustfs`?
      One NixOS VM, `services.rustfs` with a committed `environmentFile`
      (`RUSTFS_ACCESS_KEY`/`RUSTFS_SECRET_KEY`), one `aws s3api create-bucket`,
      then `nix copy --to 's3://xi-lab?endpoint=...&region=...'` of one trivial
      path and `nix copy --from` it back. Also assert the unit actually reaches
      `active`: `services.rustfs` generates `Type = "notify"` with
      `TimeoutStartSec = 30s`, so a server that does not `sd_notify` fails the
      unit while working fine.
- [x] 0.2 ~~Does `system-manager switch` work inside a nix-vm-test Debian 13
      guest?~~ Dropped: taken as given. A separate throwaway spike is not worth
      a boot for a question group 4's own check already answers - 4.3 activates
      by store path and reads `nix.conf` back, so if it does not work that check
      fails and names it. Group 4 is unblocked.
- [ ] 0.3 Record 0.1's answer on the bead. - 0.1 no -> switch `store` to
      `services.garage` and amend `design.md`'s `store` section: group 2 grows
      the layout/key/bucket first-boot script and `host.nix`'s credential file
      is written by the store VM instead of committed. Groups 3-5 unaffected.

## 1. Fixture skeleton

- [ ] 1.1 `tests/vm-lab/flake.nix`: `get-flake ../..` for xi (the pattern
      `tests/flake-module/flake.nix` uses), `nixpkgs`, `flake-parts`,
      `nix-vm-test`, `system-manager`. Carry over that file's comment on why
      these inputs are pinned here and not in xi's own `flake.nix`.
- [ ] 1.2 `tests/vm-lab/lab.nix`: the shared constants, one definition each - S3
      listen port, bucket name, region, the fixture public key, and the derived
      `pullUrl`/`endpoint`. Everything else reads from here so a pinned port and
      a baked URL cannot drift.
- [ ] 1.3 `tests/vm-lab/config.nix`: imports `xi.flakeModule`, declares the
      three `xi.vm.*` entries, and wires `config.lib.mkVmPackages` /
      `mkVmChecks` into `perSystem` (the two-line step
      `docs/guides/develop/vm.md` says is deliberately not automatic).
- [ ] 1.4 Assert the manifest evaluates before any VM is built:
      `nix eval ./tests/vm-lab#...` on the rendered manifest lists exactly
      `store`, `host`, `foreign` with the expected `kind` for each.

## 2. `store` - the cache VM

Shape SETTLED by 0.1: `services.rustfs`, answer YES, garage not needed. Four
things the spike learned that this group must carry, and one blocker:

- BLOCKED on xi-sfpi. The repo's own locked nixpkgs has no `rustfs` attribute at
  all (`flake.lock` pins a github node from 2026-02-03, while `nixpkgs#rustfs`
  resolves only on today's channel). Nothing here can import `services.rustfs`
  until that input is fixed.
- Endpoint must be a FULL URL: `endpoint=http://10.0.2.2:9000`, never
  `endpoint=10.0.2.2:9000&scheme=http`.
- Do NOT copy the spike's `wait_for_unit("rustfs.service", timeout=120)`. It
  shares its budget with boot, and a forced re-run of the spike failed on
  exactly that. Give the wait its own budget.
- Do NOT add a `Type = "simple"` override or a `serviceConfig` patch. rustfs
  genuinely sd_notifies, witnessed by `strings` on the binary and not only by
  the unit going active once.
- The spike ran with `require-sigs = false`, so the fixture signing keypair is
  UNPROVEN. 2.4 or group 3 has to exercise it, or the lab proves less than it
  appears to.

- [ ] 2.1 `tests/vm-lab/store.nix`: `services.rustfs` with `environmentFile`
      pointing at the committed fixture credentials, `settings.RUSTFS_VOLUMES`
      and the listen address from `lab.nix`, and the firewall open on that port.
      The module has no bucket option, so also a `systemd` oneshot ordered
      `after` the server that runs `aws s3api create-bucket` for `xi-lab`,
      idempotently (`|| true` on an existing bucket is fine; a _silent_ failure
      is not, so assert in 2.4 rather than in the unit).
- [ ] 2.2 Commit the fixture material under `tests/vm-lab/keys/`: the nix
      signing keypair, and an `environmentFile` holding `RUSTFS_ACCESS_KEY` /
      `RUSTFS_SECRET_KEY`. One-line header on each saying it is a lab test
      vector and must never be reused. `lab.nix` exports the same access key
      string so `host.nix` and `store.nix` cannot disagree.
- [ ] 2.3 Manifest entry: `ports = [ { guestPort = <s3>; hostPort = <s3>; } ]`
      reading the constant from `lab.nix`. No `--allow-port-fallback` in any
      documented invocation; a conflict must fail loudly.
- [ ] 2.4 `store-check.py`: boot, `wait_for_unit("rustfs.service")` (see 0.1's
      `Type = "notify"` note), `wait_for_open_port`, then one
      `aws s3api
      head-bucket` proving the bucket exists rather than that
      the server is merely listening.

## 3. `host` - the NixOS consumer VM

- [ ] 3.1 `tests/vm-lab/host.nix`: import `xi.nixosModules.default`,
      `programs.xi.enable = true`, and the pull half via
      `programs.xi.cache.targets.lab.{pullUrl,pullPublicKey}` from `lab.nix`.
- [ ] 3.2 The push half via `programs.xi.settings.cache.lab`:
      `provider =
      "generic"`, `endpoint`, `region`, `bucket`,
      `signing_key`, and `credentials.access-key-id-file` /
      `credentials.secret-access-key-file`. Mind the key spelling - that table
      is kebab-case while its siblings are snake_case
      (`crates/xi/src/config.rs:253`).
- [ ] 3.3 Mount the fixture secret files into the guest at the paths 3.1/3.2
      name, readable by the invoking user (`xi-vq0v` is the open bug for the
      unreadable-secret case; this fixture must not reproduce it accidentally
      and then be blamed for it).
- [ ] 3.4 Assert the rendered config before booting: `/etc/xi/config.toml`
      contains a `[cache.lab]` table and `nix.settings.extra-substituters`
      contains the lab URL - both readable from the built toplevel, no boot
      needed.
- [ ] 3.5 `host-check.py`, the round trip: `xi cache doctor` passes; build a
      trivial derivation; assert the narinfo landed in the bucket; drop the path
      locally; rebuild and assert it was substituted, not rebuilt.
- [ ] 3.6 Negative case in the same script: with the `store` VM's port closed, a
      build still succeeds (an unreachable substituter warns and falls back) and
      the push lands in the queue rather than failing the build. This is what
      makes the proposal's "no startup ordering needed" non-goal true rather
      than assumed.

## 4. `foreign` - the system-manager VM

Not blocked. system-manager activating in a Debian guest is taken as given (see
0.2); 4.3 is where that assumption gets checked rather than assumed.

- [ ] 4.1 `tests/vm-lab/foreign-config.nix`: a `system-manager` configuration
      importing `xi.nixosModules.sources`, with `nix.enable = true` (without it,
      `modules/nixos/cache.nix`'s own option doc says the cache settings are
      declared and inert) and one `programs.xi.cache.targets.lab`.
- [ ] 4.2 Manifest entry `kind = "distro"`, `distro = "debian"`,
      `version = "13"`, plus whatever `sharedDirs` the guest turns out to need
      to reach the nix store.
- [ ] 4.3 `foreign-check.py`: activate the configuration by store path, then
      assert `/etc/nix/nix.conf` contains the lab substituter and public key.
      This is the assertion `nix/cache-checks.nix`'s `surfaceStub` cannot make.
- [ ] 4.4 Second assertion: `xi system sources cache prestage` on that host
      refuses to write and names `programs.xi.cache` in its message, per the
      contract in `modules/nixos/cache.nix`'s option doc. First real test of
      that refusal on a store-managed `nix.conf` that is not NixOS.
- [ ] 4.5 Cross-reference from `nix/cache-checks.nix:371` and
      `nix/sources-checks.nix`'s clash check: a comment line each pointing at
      this VM as the thing that now covers activation, so the stubs are not
      later mistaken for the whole story. Comment only - do not weaken or delete
      either check, they are the fast eval-time gate and this lab is not.

## 5. Docs

- [ ] 5.1 `docs/guides/develop/vm-lab.md`: the three VMs, what each one proves,
      the `xi vm start --all` / `connect` / `check` / `stop --all` drive loop,
      the 10.0.2.2 hop in two sentences, and which constant to edit when the S3
      port collides.
- [ ] 5.2 One line in `docs/guides/develop/vm.md` pointing at the lab as the
      worked multi-VM example, since that page currently has none.
- [ ] 5.3 Say plainly in the lab doc that it is not a CI gate and is driven by
      hand, so nobody files its absence from a workflow as a bug.
