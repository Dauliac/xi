# Tasks

Section 1 is a prerequisite for every other section: without the baseline, the
"after" numbers mean nothing. **Sections 2, 3, 4 and 5 are independent of each
other** and can run in parallel. Section 6 depends on section 2. Section 7 is
last and depends on all of them.

Read `design.md`'s "Gates the implementation must not trip" before starting any
task. Each checkbox is a one-line imperative title; the detail is in the
sub-bullets, so a bead's title reads on its own.

## 1. Baseline

- [x] 1.1 Record the current boot breakdown
  - `nix build .#checks.x86_64-linux.xi-sources-nixos -- -L --no-link`, then
    grep for `Startup finished` and `finished: waiting`.
  - `nix` on PATH is xi's own wrapper and rejects `-L`; the `--` passthrough is
    required. See `design.md`, "How to reproduce the measurement".
  - Paste the kernel / initrd / userspace split into the bead.
- [x] 1.2 Record the current effective VM configuration
  - The `nix eval` snippet in `design.md` reads
    `config.virtualisation.vmVariant.virtualisation` without booting anything.
  - Expected today: `cores 1`, `memorySize 1024`, `graphics true`,
    `msize 16384`.
- [x] 1.3 Note the host conditions alongside both numbers
  - Free RAM, core count, and whether anything else was building.
  - The measurement that produced this proposal was taken on a contended host
    and its absolute seconds are inflated by a factor of several.

## 2. The manifest's resources reach the VM

- [x] 2.1 Thread cores, memorySize and diskSize into the nixos VM build
  - `mkNixosOutputs`, `modules/flake-parts/vm.nix:44-93`.
  - Spelling is `virtualisation.vmVariant.virtualisation.*`, because
    `system.build.vm` comes from the vmVariant and `qemu-vm.nix` is not in the
    default module list.
  - Must not change the `devExtended` module list in a way that affects
    `sshUserAlreadyDeclared`, computed against `base` at `:50-59`.
- [x] 2.2 Thread the same three values into the check derivation
  - `testDerivation`, `modules/flake-parts/vm.nix:75-81`.
  - Spelling here is the un-nested `virtualisation.*`, because `runNixOSTest`
    imports `qemu-vm.nix` into the node directly.
  - A comment must say why the two spellings differ, next to both.
- [x] 2.3 Leave the distro branch alone
  - `modules/flake-parts/vm.nix:131`, `:138`, `:147` already pass `cpus` and
    `memorySize` to the backend.
  - Confirm by reading, and record that it was checked.
- [x] 2.4 Verify the values arrive
  - Re-run the `nix eval` from 1.2 and show `cores` and `memorySize` now match
    the manifest defaults of 2 and 2048.
  - This is the task that proves the dead options are alive; do not close it on
    a successful build alone.

## 3. Headless is a configuration, not a flag

- [x] 3.1 Make the display mode an input to the VM build
  - `display` / `--headless` must set `virtualisation.graphics = false` on the
    built guest, per `design.md` Decision 2.
  - Accept that headless and graphical become different store paths.
- [x] 3.2 Keep the runner's window suppression
  - `crates/xi-vm/src/runtime.rs:197-200` still passes `-nographic` for a
    headless start.
  - Removing it is not part of this task; the two are complementary.
- [x] 3.3 Confirm the display devices are gone
  - The headless build's QEMU invocation must contain no `virtio-keyboard`, no
    `-usb` and no `usb-tablet`, and no `tty0` console on the kernel command
    line.
  - Accepted residue (verified after e679341): `-usb` and `usb-tablet` remain in
    the headless invocation. nixpkgs' qemu-vm.nix appends them through an
    unconditional `mkIf isx86` inside `virtualisation.qemu.options` with no
    gating option, and a `mkForce` clobber or a qemu-vm.nix fork stays
    forbidden. `virtio-keyboard` and `tty0` are confirmed gone. Upstream gating
    option tracked by bead xi-e0un.
  - Same ruling on aarch64, where the unconditional block is `mkIf isAarch`:
    `usb-ehci`, `usb-kbd` and `usb-tablet` survive a headless build there.
    Same bead, xi-e0un.
- [x] 3.4 Confirm connect still works on a headless dev VM
  - `xi vm start --headless` then `xi vm connect`, reaching a shell as
    `sshUser`.
  - Gate 4 in `design.md`.

## 4. The store mount stops being a third of the boot

- [x] 4.1 Raise the 9p transfer size and measure
  - `virtualisation.msize`, currently the nixpkgs default of 16384 bytes.
  - Re-run the 1.1 measurement and record the new initrd figure.
- [x] 4.2 Measure the store-image alternative against it
  - `virtualisation.useNixStoreImage = true` replaces the 9p mount entirely.
  - The comparison must include the time to build the image, not just the boot,
    per `design.md` Decision 3.
- [x] 4.3 Adopt whichever won and write down the loser's number
  - If the image loses, the proposal keeps `msize` and the image is recorded as
    tried.
  - Do not adopt both.
  - Adopted (xi-j055.4.3): `msize = 524288`, already landed as 4ec0ecc. The
    image was tried and lost at ~62.3 s total (60.951 s boot + ~1.3 s per-boot
    erofs image creation) vs 72.886 s for `msize`: the whole 11 s gap sits in
    host-load-dominated userspace, measured once on a contended TCG host, while
    initrd, the phase the store mount owns, is a wash (24.855 s vs 25.489 s).
    `useNixStoreImage` also adds a `register-nix-paths.service` that exits
    status=1 on every boot (invisible to the checks' assertions) and re-creates
    a ~1.1 GiB image in TMPDIR at every VM start. Rationale in `design.md`
    Decision 3.

## 5. No DHCP wait in the test fixtures

- [x] 5.1 Stop multi-user.target depending on the network lease
  - Measured cost: carrier at 157.3 s, lease at 164.2 s, multi-user at 167.6 s,
    for an address slirp always hands out as `10.0.2.15`.
  - Applies to the `runNixOSTest` nodes in `nix/sources-checks.nix:596` and
    `:674`.
- [x] 5.2 Keep the slirp transport exactly as it is
  - The dogfood lab's VM-to-VM reachability rides on the host forward
    (`openspec/changes/xi-vm-dogfood-lab/design.md`). This task removes a
    _wait_, not a _transport_.
- [x] 5.3 Confirm a declared port forward still reaches the guest
  - Any VM entry with a `ports` forward, started and exercised.

## 6. Regression guard

- [x] 6.1 Add a check that the rendered VM config carries the manifest's values
  - Must assert against the evaluated configuration, not against file text.
  - Must fail if the section 2 module is deleted or its values replaced by
    constants, and must name the option in the failure.
- [x] 6.2 Prove the guard fails when the wiring is removed
  - Delete the module locally, show the check red, restore it, show it green.
  - Paste both outcomes into the bead. A guard never seen failing is not a
    guard.

## 7. Close out

- [x] 7.1 Re-measure and record the before and after
  - Same command, same grep, same host conditions noted.
  - The kernel / initrd / userspace split, not just the total.
- [x] 7.2 Confirm the two existing VM checks still pass on their own assertions
  - `nix/sources-checks.nix:596` and `:674`, with nothing weakened to
    accommodate a faster boot. Gate 3 in `design.md`.
  - Accepted 2026-12-06 (bead xi-j055.7.2), per 7.3's scope ruling: both
    fixtures reach their assertions and go red only on the pre-existing xi-i89h
    stat-700 failure, which stays tracked there. For `xi-sources-nixos` that red
    is byte-for-byte the bead 1.1 baseline; for
    `xi-sources-nixos-sources-module` this run was the fixture's first-ever boot
    (it could not even evaluate before the xi-ytru fix), so no green baseline
    ever existed. Nothing weakened: the only testScript change on the branch is
    the added dhcpcd guard, which passed in both fixtures.
- [x] 7.3 File the unit-failure gap as its own bead
  - `xi-sources-daemon.service` exits 1 on every boot of the `xi-sources-nixos`
    fixture and neither check notices, because both only grep `ExecStart`
    (`nix/sources-checks.nix:660-665` and `:738-743`).
  - Correctness, not latency. Out of scope here; do not fix it in this change.
- [x] 7.4 Answer the open question on the display default
  - `design.md`, "Open question for the operator": whether `display`'s default
    flips from `"graphical"` to `"headless"`.
  - Operator decision. Do not flip it unprompted.
  - Answered 2026-12-06: the operator chose to flip the default to
    `"headless"`. Implemented in `modules/shared/types/vm.nix` (default now
    `"headless"`); `"graphical"` is the explicit opt-in. Doc example updated
    in `docs/guides/develop/vm.md`.
  - Review escalations landed with the flip: the headless consoles override
    hardcoded `ttyS0` and left an aarch64 guest (serial device `ttyAMA0`)
    without a working console, so the override is dropped in favour of
    qemu-vm.nix's own graphics-derived consoles default (serial primary,
    `tty0` demoted, not removed); the vmVariant threading now uses
    `lib.mkDefault` so a guest module's own value overrides the manifest
    instead of a conflicting-definition error; spec.md and design.md updated
    to match, and the type's description no longer claims the
    `--graphical`/`--headless` flags change the build.
