# Design: xi-vm-boot-latency

## The finding that shapes everything else

The guest reports its own boot breakdown, and it is lopsided in a way that
decides the whole design:

```
Startup finished in 3.304s (kernel) + 55.868s (initrd)
                  + 1min 48.511s (userspace) = 2min 47.684s
```

Every hypervisor-level lever (machine type, firmware, device model, PCI versus
mmio) acts inside the 3.304 s. That is 2% of the boot, and `directBoot = true`
has already removed the firmware share of it. So this change spends nothing on
the hypervisor and everything on the 98%: one vCPU in userspace, and a 9p store
mount in initrd.

## The seam

`mkNixosOutputs` (`modules/flake-parts/vm.nix:44-93`) is the only place that
holds both the manifest entry and the NixOS evaluation. It already does exactly
this kind of threading for the guest account: `devExtended` injects
`services.xiVmGuest` with values computed from `entry`. The resource options
follow the same path, as one more module in the same list.

The seam therefore is: **the manifest is the single source of VM resources, and
`mkNixosOutputs` is the only translator.** Nothing downstream reads
`virtualisation.*` directly, and the Rust side keeps knowing only about
`QEMU_NET_OPTS` and `QEMU_OPTS`.

## Decision 1: two spellings, deliberately, in one place

`system.build.vm` comes from `virtualisation.vmVariant`, and `qemu-vm.nix` is
not in the default NixOS module list. Measured: the attribute names of
`config.virtualisation` on a plain `lib.nixosSystem` are `appvm`, `containerd`,
`diskSize`, `docker`, ..., `vmVariant`, `vmware`, `xen`, with no `cores`, no
`memorySize` and no `graphics`.

So:

- the runner path takes
  `virtualisation.vmVariant.virtualisation.{cores,memorySize,diskSize}`
- the `runNixOSTest` node takes `virtualisation.{cores,memorySize,diskSize}`,
  because the framework imports `qemu-vm.nix` into the node directly

Both assignments live in `mkNixosOutputs`, adjacent, with the reason in a
comment. The alternative, one shared module used in both places, loses: the
un-nested spelling on a plain `nixosSystem` is an eval error on an undeclared
option, and the nested spelling inside a test node assigns an option nothing
reads. One of the two failure modes is silent, which is the worse one, and it is
the one this repo already hit.

## Decision 2: headless is a configuration, not a flag

Today `DisplayMode::Headless` appends `-nographic` to `QEMU_OPTS`
(`crates/xi-vm/src/runtime.rs:257-262`). The guest is still built with
`graphics = true`, so it still carries `-device virtio-keyboard`, `-usb`,
`-device usb-tablet,bus=usb-bus.0` and `console=tty0`. `-nographic` hides the
window; it does not remove the devices or the second console.

The fix sets `virtualisation.graphics = false` on the build. That makes the
display mode an input to evaluation rather than to the process launch.

**The consequence to accept:** a headless VM and a graphical VM become two
different store paths, so flipping `--headless` triggers a rebuild. That is the
correct trade here, because the devices are what cost boot time, and because it
is the only way the setting can reach the guest's kernel command line. The
`-nographic` append stays, because the runner still needs to not open a window.

`display`'s default was left `"graphical"` in this proposal and flipping it was
raised as an open question below. The operator answered on 2026-12-06: the
default is now `"headless"` (`modules/shared/types/vm.nix`), and `"graphical"`
is the explicit opt-in.

## Decision 3: attack initrd through existing options, measured, one at a time

The 55.9 s initrd is stage-1 mounting the host store over 9p with
`msize = 16384`. Two nixpkgs options address it and they are mutually exclusive
in practice:

| Option                            | What it does                        | What it costs                                                               |
| --------------------------------- | ----------------------------------- | --------------------------------------------------------------------------- |
| `virtualisation.msize`            | larger 9p transfer unit             | nothing at eval; guest RAM per request                                      |
| `virtualisation.useNixStoreImage` | replaces the 9p mount with an image | builds a store image per VM, so build time moves up as boot time moves down |

`msize` goes first because it is free and reversible. `useNixStoreImage` is
evaluated second, against the `msize` number rather than against today's
baseline, and is adopted only if it wins on total wall clock including the image
build. Both are recorded. Guessing which one wins is exactly the mistake this
change exists to stop repeating.

**Outcome (beads xi-j055.4.1 and xi-j055.4.2, measured 2026-12-06): `msize`
adopted at 524288; the image recorded as tried at ~62.3 s.** `msize` boots in
1 min 12.886 s (initrd 25.489 s). The image boots in 1 min 0.951 s (initrd
24.855 s) plus ~1.3 s of per-boot image creation, because in nixpkgs d407951
the start script rebuilds the erofs image into `TMPDIR` at every VM start;
total ~62.3 s. The image's raw lead does not survive scrutiny: initrd, the
phase this decision attacks, is a wash, and the entire 11 s gap sits in
userspace, which the baseline runs already showed is host-load dominated
(single runs, contended host, TCG fallback). Adopting it would also add a
`register-nix-paths.service` exiting status=1 on every boot, a red the current
checks cannot see, and ~1.1 GiB of transient tmpfs per concurrent VM start.
That is not a demonstrated win on total wall clock, so `msize` stays.

## Decision 4: drop the DHCP wait, keep the DHCP transport

Measured timeline, from the same run:

```
[157.320985] dhcpcd: eth0: waiting for carrier
[164.246970] dhcpcd: eth0: leased 10.0.2.15 for 86400 seconds
[167.440828] systemd[1]: Started DHCP Client.
[167.490376] systemd[1]: Reached target Network is Online.
[167.659459] systemd[1]: Reached target Multi-User System.
```

About 10 s, to learn an address that slirp hands out deterministically. The
change removes `multi-user.target`'s dependency on the lease for the test
fixtures. It does **not** replace slirp, and it does not give the VMs static
addressing as a transport change, because the dogfood lab's VM-to-VM
reachability is built on slirp's `10.0.2.2` host forward and must keep working.

## What was killed, and the test that killed it

### QEMU's `microvm` machine type

Killed by measurement, after two of the premises behind the first draft of this
design turned out to be wrong. Recording all four results, because the two
corrections are the useful part:

| Probe                                                      | Result                                                 |
| ---------------------------------------------------------- | ------------------------------------------------------ |
| `-machine accel=kvm:tcg -cpu max -machine microvm`         | ACCEPTED, and the appended type takes effect           |
| `-machine microvm -device virtio-rng-pci`                  | REJECTED: `No 'PCI' bus found`                         |
| `-machine microvm,pcie=on -device virtio-rng-pci`          | ACCEPTED                                               |
| `-machine microvm,pcie=on,acpi=off -device virtio-rng-pci` | REJECTED: `No 'PCI' bus found`                         |
| `-machine microvm -device virtio-serial`                   | REJECTED: `No 'PCI' bus found for 'virtio-serial-pci'` |

**Correction 1.** "You cannot swap the machine type from config" was wrong.
`-machine` options merge and an explicit type wins wherever it appears; nixpkgs'
baseline never names a type, so appending `-machine microvm` does switch it. The
first and second rows together prove it: the appended type is what makes the PCI
device stop attaching.

**Correction 2.** "microvm has no PCI and is capped at 8 devices" was wrong.
`hw/i386/microvm.c` registers a `pcie` property ("Enable PCIe") and an `ioapic2`
property that raises `virtio_num_transports` from 8 to `IOAPIC_NUM_PINS`. The
QEMU doc page that says otherwise is behind the source.

**What killed it anyway.** The fourth row. PCIe is gated on ACPI
(`x86_machine_is_acpi_enabled(x86ms) && mms->pcie == ON_OFF_AUTO_ON`), and the
same file selects firmware by ACPI state: SeaBIOS when ACPI is on, qboot when it
is off. Compatibility and the fast firmware are mutually exclusive by
construction, so the reachable configuration is SeaBIOS-plus-PCI microvm, which
is a slightly slimmer `pc`.

And for the checks specifically it is not configurable at all. The test driver
appends `-device virtio-rng-pci` and
`-device virtio-serial -device
virtconsole,chardev=shell` unconditionally, and
`block()`/`unblock()` send `set_link virtio-net-pci.1 off`. Those are literals
in `nixos/lib/test-driver/src/test_driver/machine/__init__.py`, and the virtio
serial one is the shell backdoor behind every `machine.succeed()`.

Against a 2% kernel phase, none of that is worth a fork.

### `microvm.nix` as the VM backend

Not killed, deferred, and the distinction matters. It brings things this stack
cannot reach today: virtiofs ("Expect virtiofs to yield better performance over
9p", where `qemu-vm.nix` has zero occurrences of virtiofs at all), a 512 MB
default guest, sharing the store to shrink the stage1 squashfs, and eight
hypervisors. It is also positioned by its own documentation as "a more isolated
alternative to `nixos-container`", it has no `nixosTest` integration, and
`xi vm start` would not find its runner: it installs `bin/microvm-run`, and
`find_runner_script` globs `run-*-vm` (`crates/xi-vm/src/runtime.rs:66`) while
`find_driver_script` wants a lone entry or one named `*driver*` (`:101`).

That is a `kind = "microvm"` backend, which is a feature with its own proposal,
not a latency fix. Writing it here would have produced a new flake input and a
root-requiring TAP bridge in exchange for 2% of the measured boot.

### A CI boot-time budget

Killed by the same run that produced the numbers. The host had 4 GB of 38 GB
free and nix logged `SQLite database is busy` throughout, and the absolute
figures moved by a factor of several as a result. A threshold calibrated on this
would flap. The proportions are stable; the seconds are not.

## Gates the implementation must not trip

1. **`kind = "distro"` behaviour is unchanged.** It already consumes `cpus` and
   `memorySize` (`modules/flake-parts/vm.nix:131`, `:138`, `:147`). Do not route
   it through the new module.
2. **`services.xiVmGuest`'s `sshUserAlreadyDeclared` computation still sees the
   pre-extension config.** The comment at `modules/flake-parts/vm.nix:50-59`
   explains why it is computed against `base`. A new module added to the wrong
   list changes what that check can observe.
3. **The two existing `runNixOSTest` checks still pass**
   (`nix/sources-checks.nix:596`, `:650`), on their existing assertions, with no
   assertion weakened to accommodate a faster boot.
4. **`xi vm connect` still works after the headless change.** The guest account
   and its authorized key come from `vm-guest.nix`, which is in the
   `devExtended` list, and `graphics = false` must not be applied in a way that
   drops it.
5. **No new flake input.** This change adds none.

## How to reproduce the measurement

Two environment traps cost real time here, so they are written down.

```bash
# `nix` on PATH is xi's own wrapper (two store paths resolve to it), and it
# rejects `-L`. Pass nix flags through xi's own passthrough instead:
nix build .#checks.x86_64-linux.xi-sources-nixos -- -L --no-link > vmcheck.log 2>&1

grep -E "Startup finished|finished: waiting" vmcheck.log
```

The guest's `Startup finished` line is the measurement. The driver's
`waiting for unit multi-user.target` line is the number a developer feels, and
it includes the boot wait.

Read back the effective configuration without booting anything:

```bash
nix eval --impure --json --expr '
  let np = (builtins.getFlake (toString ./.)).inputs.nixpkgs;
      sys = np.lib.nixosSystem { system = "x86_64-linux"; modules = [ { system.stateVersion = "25.05"; } ]; };
      v = sys.config.virtualisation.vmVariant.virtualisation;
  in { inherit (v) cores memorySize graphics msize; }'
```

Run both before the first task and after the last one, and put both in the bead.

## Open question for the operator

`display`'s default is `"graphical"` (`modules/shared/types/vm.nix:114-123`), so
`xi vm start <name>` opens a QEMU window unless `--headless` is passed. After
Decision 2 the graphical build is also the slower build. Flipping the default to
`"headless"` would make the fast path the default and the window opt-in, at the
cost of a behaviour change for anyone relying on the window appearing. Left
unchanged in this proposal; say so if it should flip, and it becomes one line in
the type plus a doc update.

Answered 2026-12-06: default flips to headless, operator decision.
