# Design: xi-vm-dogfood-lab

## The finding that shapes everything else

xi needs no new code for this. Four mechanisms it already ships compose into a
closed three-VM environment:

1. **`xi vm start --all` / `xi vm stop --all`** already exist
   (`crates/xi-vm/src/args.rs`). The docker-compose-like verb is not missing.
2. **A pinned `hostPort` is deterministic.** `modules/shared/types/vm.nix`'s
   `ports.*.hostPort` is "tried first, failing loudly on conflict unless
   `--allow-port-fallback` is passed". So a port pinned in the manifest is
   either the port in use or the start fails. That is what makes it safe to bake
   a URL containing that port into a _second_ VM's closure at eval time.
3. **QEMU slirp gives VM-to-VM reachability for free.**
   `crates/xi-vm/src/runtime.rs:107` builds `QEMU_NET_OPTS` as
   `hostfwd=<proto>::<host>-:<guest>` clauses. Each VM is on its own isolated
   10.0.2.0/24, and in every one of them `10.0.2.2` is the host. So guest A
   reaching `10.0.2.2:9000` lands on the host's forward for 9000, which slirp
   delivers into guest B. No bridge, no `virtualisation.vlans`, no new option.
4. **`flake.nixosModules.sources`** (`nix/modules.nix:39`) is already the
   narrowed head built for a system-manager host's reduced option surface. The
   `foreign` VM only has to import it.

That is the whole reason this change is a fixture directory and a doc page
rather than a capability.

## Topology

```
          host machine (where `xi vm start --all` runs)
          :9000 ----------------------+   pinned hostfwd
          :22xxx (ssh, dynamic) ---+  |
                                   |  |
   +---- xi.vm.store --------------+--+        +---- xi.vm.host ------------+
   |  services.rustfs :9000            |       |  xi.nixosModules.default   |
   |  bucket `xi-lab`                  |       |  programs.xi.cache.targets |
   |  fixture signing keypair          |       |  settings.cache.lab        |
   +-----------------------------------+       +--+-------------------------+
                   ^                              | push:  s3://xi-lab
                   +-------------------------------+ pull:  http://10.0.2.2:9000
                        via 10.0.2.2:9000

   +---- xi.vm.foreign (kind = "distro", debian 13) ----------------+
   |  system-manager activates xi.nixosModules.sources             |
   |  the nix store is the host's, mounted by nix-vm-test          |
   +---------------------------------------------------------------+
```

The port constant lives in one file (`tests/vm-lab/lab.nix`) that both the
`store` manifest entry and the `host` module read, so the pin and the baked URL
cannot drift.

## What each VM is for

### `store` - the cache

It has to be an S3 server, because xi's push transport is S3 and nothing else
(`CacheProvider::{CloudflareR2,AwsS3,Generic}`,
`crates/xi-core/src/args.rs:16`). `provider = "generic"` with an `endpoint` is
the preset that exists precisely for a self-hosted S3 target, and this is the
first thing in the repo to use it.

**`services.rustfs`, not minio and not garage.** minio is not a choice at all
any more: nixpkgs removed the package
(`error: 'minio' has been removed since it
was abandoned upstream. Use alternatives such as Garage, SeaweedFS, or Ceph`).
The `services.minio` _module_ still evaluates, which makes this a trap - the
failure surfaces at build time, not eval time.

Of the two Rust candidates nixpkgs ships, rustfs 1.0.7 wins on exactly one
criterion and it is the one that decides the lab's shape: **its credentials are
fixed and known at eval time.** `services.rustfs` has three options that matter
(`environmentFile`, `settings`, `enable`), `environmentFile` is _mandatory_ (it
has no default - an unset one is an eval error), and it carries
`RUSTFS_ACCESS_KEY` / `RUSTFS_SECRET_KEY` verbatim. So the access key the `host`
VM's closure is built against is a committed fixture file, the same string on
both sides, with no step in between.

garage 1.3.1 is the more mature server and the one nixpkgs' own removal message
names first, but standing it up means `garage layout assign` against a
runtime-discovered node id, `garage layout apply`, a key,
`garage bucket
create`, and `garage bucket allow` - five first-boot commands,
one of which mints the credential the _other_ VM needs. That is precisely the
boot-ordering dependency the proposal's non-goals rule out, and it would be
imported for a maturity the lab does not need from a component that is not under
test. garage is the fallback, not the default; see Risks.

Either way the signing keypair and the S3 root credentials are **committed
fixture material**, not generated at boot, for the same reason: a generated
value would have to be read back out of the running store VM and into the `host`
VM's closure. A committed key in a disposable lab is a test vector, and the lab
doc says so in one line next to it.

One first-boot step is unavoidable: no S3 server auto-creates a bucket, and
`nix copy --to s3://xi-lab` fails without one. That is a single
`aws s3api
create-bucket` oneshot (awscli2 2.36.31 is in the same nixpkgs),
ordered after the server unit and before nothing - the `host` VM does not wait
on it.

### `host` - the NixOS consumer

Imports `xi.nixosModules.default` and configures both halves of the cache
through options that already exist:

- `programs.xi.cache.targets.lab.{pullUrl,pullPublicKey}` - the declarative pull
  half (`modules/nixos/cache.nix`), rendering `nix.settings.extra-substituters`.
- `programs.xi.settings.cache.lab` - the push half.
  `modules/nixos/settings.nix:51` renders `programs.xi.settings` to
  `/etc/xi/config.toml` and bakes it into the wrapper's `XI_CONFIG`, so the
  `[cache.lab]` table xi's own loader reads (`crates/xi/src/config.rs:253`'s
  `CACHE_TARGET`) needs no hand-written TOML. Keys: `provider = "generic"`,
  `endpoint`, `region`, `bucket`, `signing_key`,
  `credentials.access-key-id-file`, `credentials.secret-access-key-file`.

Its check script is the round-trip: build a trivial derivation, assert the
narinfo appears in the store VM's bucket, drop the path locally, rebuild and
assert it was substituted rather than rebuilt.

### `foreign` - the system-manager host

The one VM that exists to retire a stub rather than to add coverage.
`nix/cache-checks.nix:371` and `nix/sources-checks.nix`'s
`xi-sources-nixos-module-system-manager-clash` both reproduce system-manager's
option surface by hand and say why: no real system-manager host is an input of
this flake. Those checks prove the option _paths_ `modules/nixos/cache.nix` and
`modules/nixos/sources.nix` assign into are declared. They cannot prove
activation runs, that `nix.enable = true` actually renders `/etc/nix/nix.conf`
on such a host (the exact caveat `modules/nixos/cache.nix`'s option doc warns
about), or that the prestage verb correctly refuses to write there.

`kind = "distro"` is the right backend because the point is a host that is not
NixOS. nix-vm-test mounts the host's nix store into the guest, so a
system-manager closure built on the host is reachable inside it and the check
script activates it by store path.

## Risks

- **"MinIO-API compatible" at 1.0.7 is a claim, not a fact.** Nix's S3 client
  wants a specific slice of the API (bucket listing, `GetObject`, multipart
  `PutObject`) and is unforgiving about the parts it uses. If
  `nix copy --to
  s3://...` does not round-trip against rustfs, the entire
  `store`/`host` pair is dead, so this is de-risked first and outside the
  fixture, exactly like the system-manager question below. It is also a
  _shallow_ failure: the fallback is garage, which costs the five first-boot
  commands above and a `host.nix` whose credential file is written by the store
  VM rather than committed. Nothing else in the design moves.
- **`systemd` `Type = "notify"` with `TimeoutStartSec = 30s`.** That is what
  `services.rustfs` generates. If rustfs does not `sd_notify`, the unit fails
  after 30s regardless of the server being up, and `wait_for_unit` in the check
  script reports a server problem that is really a packaging problem. Check it
  in the same spike.
- **system-manager inside nix-vm-test is taken as given.** It needs a working
  systemd, a reachable nix store, and `system-manager switch` to run against a
  pre-built configuration rather than evaluating in-guest. This was going to be
  a spike; it is not, by decision - the question is cheap to answer from
  `foreign`'s own check (4.3 activates by store path and reads `nix.conf` back),
  and a dedicated throwaway VM boot to learn the same thing first is a boot
  spent twice. The residual risk is scheduling, not correctness: if it does not
  hold, it is discovered in group 4 rather than group 0, and `store` and `host`
  still do not depend on it.
- **TCG, not KVM.** `xi-vm-lifecycle`'s own notes record its e2e boots running
  under QEMU TCG. A three-VM lab is an interactive tool on a machine with
  `/dev/kvm`; without it, `xi vm check` on one VM at a time is the usable mode.
- **Port 9000 collides with a lot of software.** The pin fails loudly, which is
  correct, but the lab doc has to say which constant to change and that both VMs
  read it.

## Alternatives rejected

- **`harmonia` (3.3.0, also Rust, also packaged) instead of an S3 server.** Much
  simpler to stand up and it is the obvious "Rust nix cache" answer, but it only
  _serves_ pulls. xi's push side would have no target, and push is the half with
  no test at all today. Rejected for being half the lab.
- **`attic` for both halves.** Nix-native, Rust, and it would exercise
  `push_command = [...]` - but that is the external-command push path, not the
  `provider`/`bucket`/`credentials` S3 path that `xi cache doctor` and
  `resolved_s3_uri` implement and that no test touches. Also not in this nixpkgs
  (`nix eval nixpkgs#attic` does not resolve). Rejected.
- **`garage` as the default.** See the `store` section: more mature, but five
  first-boot commands and a minted credential. Kept as the named fallback.
- **Extending `tests/flake-module/`.** It already has the `nix-vm-test` input
  wired. Rejected because the lab needs a second third-party input
  (`system-manager`) that the module-integration fixture has no use for, and
  because `xi vm list` in the lab should show three lab VMs rather than five
  entries from two unrelated purposes.
- **A multi-node `runNixOSTest` with `nodes.store` / `nodes.host`.** This is the
  idiomatic way to write the _check_, and it would get real VM-to-VM networking
  via `virtualisation.vlans`. Rejected as the primary shape because
  `xi.vm.<name>` renders exactly one `nodes.machine` per entry
  (`modules/flake-parts/vm.nix:74`), so a multi-node test cannot be declared
  through the manifest at all, and the manifest is the thing being dogfooded. A
  lab you cannot `xi vm connect` into also fails the "help to debug, explore"
  half of the ask.
