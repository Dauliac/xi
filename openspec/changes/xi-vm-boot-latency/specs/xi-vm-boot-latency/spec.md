# Capability: xi-vm-boot-latency

## ADDED Requirements

### Requirement: A declared VM runs with the resources its manifest names

Every resource option declared on an `xi.vm.<name>` entry MUST reach the VM that
entry builds, for both `kind = "nixos"` and `kind = "distro"`. A declared option
that no build consumes MUST NOT exist.

#### Scenario: The core count reaches a nixos VM

- **GIVEN** an `xi.vm.demo` entry of `kind = "nixos"` with `cores = 4`
- **WHEN** `xi-vm-demo-vm` is built
- **THEN** the VM is configured with 4 virtual cores
- **AND** the value comes from the manifest entry, not from a nixpkgs default

#### Scenario: Memory and disk reach a nixos VM

- **GIVEN** an `xi.vm.demo` entry with `memorySize = 2048` and `diskSize = 4096`
- **WHEN** `xi-vm-demo-vm` is built
- **THEN** the VM is configured with 2048 MiB of guest RAM
- **AND** with a 4096 MiB disk

#### Scenario: The check derivation gets the same resources as the runner

- **GIVEN** an `xi.vm.demo` entry of `kind = "nixos"` with `cores = 4` and at
  least one `checks` fragment
- **WHEN** `xi-vm-demo-test` is built
- **THEN** its node is configured with 4 virtual cores
- **AND** the runner and the check node resolve to the same core count

#### Scenario: A distro VM keeps its existing path

- **GIVEN** an `xi.vm.foreign` entry of `kind = "distro"` with `cpus = 2` and
  `memorySize = 2048`
- **WHEN** its outputs are built
- **THEN** those two values are passed to the `nix-vm-test` backend as they are
  today
- **AND** no nixos-only resource module is applied to it

#### Scenario: No resource option is declared without a consumer

- **GIVEN** the `xi.vm` option tree
- **WHEN** each resource option is traced to the build that reads it
- **THEN** every one of `cores`, `memorySize`, `diskSize` and `cpus` has a
  consumer
- **AND** a resource option with no consumer fails review

### Requirement: Headless is decided when the VM is evaluated

The manifest's `display` value MUST decide whether the guest is built with
display hardware; `display = "headless"` produces a VM built without it, not a
VM whose window is suppressed at launch. The `--graphical`/`--headless` runner
flags MUST only control the launch window: `--headless` on a graphical build
hides the window (and logs that the guest still carries display hardware), while
`--graphical` on a headless build MUST fail with an error naming the manifest
edit required, because the built guest has no display hardware to show.

#### Scenario: A headless VM carries no display devices

- **GIVEN** an `xi.vm.demo` entry resolved to headless
- **WHEN** its `--dev` artifact is built
- **THEN** the guest is configured with graphics disabled
- **AND** the QEMU invocation contains no `virtio-keyboard`
- **AND** the accepted residue is the USB hardware nixpkgs' `qemu-vm.nix`
  appends per arch through unconditional `mkIf` blocks with no gating option:
  `-usb` and `usb-tablet` on x86, `usb-ehci`, `usb-kbd` and `usb-tablet` on
  aarch64. An upstream gating option is tracked by bead xi-e0un
- **AND** the guest kernel's primary console is the arch's serial device
  (`ttyS0` on x86, `ttyAMA0` on aarch64), with `tty0` demoted to a secondary
  console rather than removed

#### Scenario: A graphical VM is the explicit opt-in

- **GIVEN** an `xi.vm.demo` entry with `display = "graphical"` set, the explicit
  opt-in now that the default is headless
- **WHEN** its `--dev` artifact is built
- **THEN** the guest is configured exactly as a graphical VM was before this
  change, display hardware included

#### Scenario: The runner still suppresses the window

- **GIVEN** a headless start
- **WHEN** the runner script is launched
- **THEN** `QEMU_OPTS` still carries `-nographic`
- **AND** no window is opened

#### Scenario: A window cannot be requested from a headless build

- **GIVEN** an `xi.vm.demo` entry whose `display` resolves to headless
- **WHEN** `xi vm start demo --graphical` runs
- **THEN** it fails before launching the runner
- **AND** the error says the build is headless and names setting
  `display = "graphical"` on the `xi.vm.demo` entry as the fix

#### Scenario: Connecting to a headless dev VM still works

- **GIVEN** a headless `--dev` VM built from an entry with `sshUser = "xi"`
- **WHEN** `xi vm connect demo` runs
- **THEN** it reaches a shell as that user
- **AND** the guest account and its authorized key are present

### Requirement: The nix store mount is configured for throughput

A VM that mounts the host nix store MUST NOT do so with the nixpkgs default
transfer size, and the choice between enlarging the mount and replacing it with
a store image MUST be backed by a recorded measurement of both.

#### Scenario: The 9p transfer size is above the default

- **GIVEN** a VM that mounts the host nix store over 9p
- **WHEN** its configuration is evaluated
- **THEN** the rendered `msize` is greater than the nixpkgs default of 16384

#### Scenario: The store-image alternative is decided on evidence

- **GIVEN** a candidate switch to a nix store image instead of the 9p mount
- **WHEN** the decision is taken
- **THEN** a boot measurement exists for the enlarged 9p mount
- **AND** a boot measurement exists for the store image, including the time to
  build that image
- **AND** the adopted option is the one that wins on total wall clock

### Requirement: A test VM does not wait for a network lease to finish booting

A VM whose only network is the host forward MUST NOT make `multi-user.target`
wait on a DHCP lease.

#### Scenario: Multi-user does not depend on the lease

- **GIVEN** a `runNixOSTest` node with the default slirp network
- **WHEN** its unit graph is evaluated
- **THEN** `networking.dhcpcd.wait = "background"` keeps `network-online.target`
  in the unit graph but lets it resolve immediately, before any lease is granted
- **AND** reaching `multi-user.target` therefore does not wait on a DHCP lease
- **AND** the test script's `wait_for_unit("multi-user.target")` returns without
  a lease having been granted

#### Scenario: The host forward still works

- **GIVEN** a VM with a declared app port forward
- **WHEN** it is started and the forwarded port is used
- **THEN** traffic reaches the guest as it does today
- **AND** the slirp transport is unchanged

### Requirement: The resource wiring cannot silently regress

The repository MUST carry an automated check that fails when a manifest resource
option stops reaching the VM it configures.

#### Scenario: Removing the wiring fails the check

- **GIVEN** the resource module in `mkNixosOutputs`
- **WHEN** it is removed or its values are replaced by constants
- **THEN** the check fails
- **AND** its failure message names the option that stopped being read

#### Scenario: The check reads the rendered configuration, not the source

- **GIVEN** the regression check
- **WHEN** it runs
- **THEN** it asserts against the evaluated VM configuration
- **AND** it does not pass merely because the option text appears in a file
