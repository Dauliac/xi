# Proposal

## Why

`xi vm` and the two `runNixOSTest` checks boot their VMs on nixpkgs defaults,
because the manifest options that were written to configure them are never read.
The boot that results spends 98% of its time in phases that no QEMU tuning
reaches.

Measured on this tree, nixpkgs `d407951` (26.11.20260705).

**1. Three declared options are dead for `kind = "nixos"`.**
`modules/shared/types/vm.nix:95-113` declares `cores` (default 2), `memorySize`
(default 2048) and `diskSize` (default 4096). `mkNixosOutputs`
(`modules/flake-parts/vm.nix:44-93`) calls `evalNixos entry.modules` and reads
`base.config.system.build.vm` without threading any of the three through. Only
the `kind = "distro"` branch consumes them, at `modules/flake-parts/vm.nix:131`,
`:138` and `:147`. A grep for `virtualisation` across `modules/` and `nix/`
returns no option assignment at all.

**2. So the effective configuration is the nixpkgs default.** Read back with
`nix eval` on `config.virtualisation.vmVariant.virtualisation`:

```json
{
  "cores": 1,
  "memorySize": 1024,
  "diskSize": 1024,
  "graphics": true,
  "msize": 16384,
  "directBoot": true,
  "mountHostNixStore": true,
  "useNixStoreImage": false,
  "shares": ["nix-store", "shared", "xchg"],
  "guestAgent": true,
  "qemuOptions": [
    "-device virtio-keyboard",
    "-usb",
    "-device usb-tablet,bus=usb-bus.0",
    "-kernel ...",
    "-initrd ..."
  ]
}
```

One core, not the declared two. 1024 MiB, not 2048. `diskSize` 1024, not 4096.
`graphics = true`, which is what pulls in `virtio-keyboard`, `-usb`,
`usb-tablet` and a second console on `tty0`. `guestAgent = true` puts a
qemu-guest-agent unit in every guest's boot for no benefit in a test VM.

There is a spelling trap behind this. `qemu-vm.nix` is **not** in the default
NixOS module list: `builtins.attrNames config.virtualisation` on a plain
`lib.nixosSystem` contains no `cores`, no `memorySize`, no `graphics`. Those
options exist only under `virtualisation.vmVariant`, which is where
`system.build.vm` comes from. The `runNixOSTest` nodes take the un-nested
spelling, because the test framework imports `qemu-vm.nix` directly. Any fix
that uses one spelling in both places silently does nothing in one of them.

**3. Where the boot time actually is.** From running
`.#checks.x86_64-linux.xi-sources-nixos`, the guest's own report:

```
systemd[1]: Startup finished in 3.304s (kernel) + 55.868s (initrd)
            + 1min 48.511s (userspace) = 2min 47.684s
machine: (finished: waiting for the VM to finish booting, in 156.76 seconds)
machine: (finished: waiting for unit multi-user.target, in 172.52 seconds)
```

| Phase     | Time    | Share |
| --------- | ------- | ----- |
| kernel    | 3.3 s   | 2%    |
| initrd    | 55.9 s  | 33%   |
| userspace | 108.5 s | 65%   |

The absolute seconds are inflated: the host had roughly 4 GB of 38 GB free and
nix logged `SQLite database is busy` from a concurrent fetch. The proportions
are the load-bearing part, and they are what this change acts on.

**Outcome (bead xi-j055.7.1, final re-measure 2026-12-06, all five changes
landed: resource threading, headless config, DHCP wait removal, guard,
`msize = 524288`).** Same command, same grep:

```
systemd[1]: Startup finished in 3.285s (kernel) + 24.490s (initrd)
            + 43.285s (userspace) = 1min 11.061s
machine: (finished: waiting for the VM to finish booting, in 74.31 seconds)
machine: (finished: waiting for unit multi-user.target, in 76.90 seconds)
```

Against the re-measured baseline of the same day (4.023 s kernel + 58.927 s
initrd + 1 min 49.301 s userspace = 2 min 52.252 s, driver 164.68 s / 177.75 s):
kernel -18%, initrd -58%, userspace -60%, total -59%, a 2.4x faster boot on a
comparably loaded host (14 cores, 38 GiB, load ~6-7 at start both runs, run
alone). The check still exits 1 on the pre-existing post-boot `stat 700`
assertion (tasks.md 7.3), not on anything boot-related.

The initrd third is stage-1 mounting the host nix store over 9p with
`msize = 16384` bytes. The userspace two thirds runs on one vCPU, so systemd has
nothing to parallelise onto. About 10 s of it is a DHCP wait that the test does
not need: carrier at 157.3, lease at 164.2, `Started DHCP Client` at 167.4,
`Reached target Multi-User System` at 167.6, on a slirp VM whose address is
always `10.0.2.15`.

## What Changes

- **The manifest's `cores`, `memorySize` and `diskSize` reach the VM** for
  `kind = "nixos"`, through `virtualisation.vmVariant.virtualisation` for the
  runner and the un-nested spelling for the `runNixOSTest` nodes.
- **`display = "headless"` sets `virtualisation.graphics = false`** instead of
  only appending `-nographic` through `QEMU_OPTS`
  (`crates/xi-vm/src/runtime.rs:197-200`). That removes `virtio-keyboard` and
  demotes the `tty0` console to secondary, rather than hiding the window they
  feed. Accepted residue: nixpkgs' `qemu-vm.nix` appends `-usb` and
  `usb-tablet` on x86, and `usb-ehci`, `usb-kbd` and `usb-tablet` on aarch64,
  through unconditional per-arch `mkIf` blocks with no gating option; those
  survive a headless build. An upstream gating option is tracked by bead
  xi-e0un.
- **The store mount stops being a third of the boot.** Raise `msize` from the
  16384-byte default, and evaluate `useNixStoreImage` against it. Both are
  existing nixpkgs options.
- **A test VM no longer blocks `multi-user.target` on a DHCP lease.**
- **A regression guard** asserts the rendered VM configuration carries the
  manifest's values, so these three options cannot go dead again.
- **The measurement is recorded** in the change, before and after, with the
  command that produced it.

## Non-Goals

Written down because the next phase will otherwise build them.

- **No QEMU `microvm` machine type.** It is reachable: appending
  `-machine microvm` through `virtualisation.qemu.options` does take effect,
  measured by the PCI device that then stops attaching. It is also pointless
  here. It acts on the 3.3 s kernel phase, which is 2% of this boot, and
  `directBoot = true` already removed the firmware part of that. See `design.md`
  for the measurements that killed it.
- **No `microvm.nix` input.** Its stated purpose is "a more isolated alternative
  to `nixos-container`", meaning long-lived service VMs. Nothing in its
  documentation mentions `nixosTest`, `runNixOSTest` or `system.build.vm`, and
  its runner installs `bin/microvm-run`, which `find_runner_script`'s
  `run-*-vm` glob (`crates/xi-vm/src/runtime.rs:83`) does not match. It may
  become a `kind = "microvm"`
  backend later; it is not how this boot gets faster.
- **No fork of `qemu-vm.nix` or `test-instrumentation.nix`.** Maintaining two
  nixpkgs modules is the price of the machine-type swap, and the swap does not
  pay.
- **No virtiofs.** nixpkgs' `qemu-vm.nix` contains zero occurrences of
  `virtiofs`, `virtiofsd` or `vhost-user-fs`, so it is not reachable from this
  stack at all.
- **No change to the dogfood lab's networking.** The slirp forward in
  `openspec/changes/xi-vm-dogfood-lab/design.md` exists to avoid needing root
  for a bridge. Dropping the DHCP _wait_ does not touch the _transport_.
- **No change to xi-vm's Rust runtime shape.** The registry, the port resolver
  and the detach path are not in scope. The only Rust touched is
  `DisplayMode::resolve`'s flag handling (725aeff); `display` becomes
  configuration on the nix side.
- **No boot-time budget enforced in CI.** The host variance measured here is a
  factor of several from load alone, which would make that gate flap. The
  measurement is recorded in the bead, not asserted in a check.

## Impact

- `modules/shared/types/vm.nix` - option docs, if the `vmVariant` nesting needs
  stating next to `cores`.
- `modules/flake-parts/vm.nix` - `mkNixosOutputs` (`:44-93`) gains the
  virtualisation module; `testDerivation` (`:75-81`) gains the un-nested
  spelling.
- `crates/xi-vm/src/runtime.rs` - the headless build input needed no runtime
  change; what landed instead (725aeff) is the flag honesty in
  `DisplayMode::resolve` (`:36-63`): `--graphical` on a headless build fails
  with an error naming the `display = "graphical"` manifest edit, and
  `--headless` on a graphical build warns that only the window is hidden.
  The `-nographic` window suppression (`:197-200`) is unchanged.
- `nix/sources-checks.nix:596` and `:674` - the two `runNixOSTest` nodes.
- A new nix-level check for the regression guard.

## Found while measuring, filed separately

`xi-sources-daemon.service` fails on every boot of the `xi-sources-nixos`
fixture, with an error saying the sources directory is not a git clone yet, and
the check does not notice, because it only greps `ExecStart`
(`nix/sources-checks.nix:660-665` and `:738-743`). A unit that exits 1 at boot is currently
invisible to both VM checks. That is a correctness gap, not a latency one, and
it belongs in its own bead.

## Spec delta note

Stated as ADDED. No capability under `openspec/specs/` describes how a declared
VM gets its resources, so there is nothing to supersede.
