# Capability: xi-package-verbs

## ADDED Requirements

### Requirement: xi never writes a Nix expression file

No `xi` verb MAY create or modify a `.nix` file on a production code path. When
the correct home for a package is a declarative option such as `home.packages`
or `environment.systemPackages`, the verb MUST name the file the operator would
edit and stop.

#### Scenario: Install declines to edit a declarative config

- **GIVEN** a package whose correct home is `home.packages`
- **WHEN** the operator runs `xi install <pkg>` and asks for the declarative
  destination
- **THEN** xi names the file and refuses to edit it, and no `.nix` file on disk
  is modified

#### Scenario: The only write path is the profile

- **GIVEN** any invocation of `xi install` or `xi remove`
- **WHEN** it mutates state
- **THEN** the only mutation is a `nix profile` operation on a profile

### Requirement: The installed set reconciles both origins

`xi` MUST report one installed set assembled from two origins: elements of the
imperative profile, and the contents of the declaratively deployed closure that
arrives in that profile as an opaque element. A package reachable from the
declarative side MUST NOT be reported as absent.

#### Scenario: A declaratively installed binary is reported as present

- **GIVEN** `rg` is provided by `home-manager-path` in the user profile and by
  no imperative element
- **WHEN** the operator runs `xi search ripgrep`
- **THEN** the hit is marked as installed, and the element it came from is named

#### Scenario: An element with no recorded provenance states why

- **GIVEN** a profile whose manifest is `manifest.nix`, so its elements carry no
  `originalUrl` and no `attrPath`
- **WHEN** the operator runs `xi list`
- **THEN** the source column is rendered as an absence carrying its reason,
  rather than as a blank cell or an omitted row

### Requirement: Operator-facing output never contains a Nix priority integer

No `xi` surface MAY print a Nix profile priority value to an operator. The
vocabulary for a name being taken over is "shadow". `--priority N` MAY exist as
documented nix passthrough and MUST NOT appear among the verb's own flags.

#### Scenario: A collision is reported in words

- **GIVEN** `fd` is already provided by another element of the target profile
- **WHEN** the operator runs `xi install fd`
- **THEN** the output states that `fd` is already on `PATH` and from which
  element, and contains no priority integer

#### Scenario: The resolved outcome names the binary, not the mechanism

- **GIVEN** an install that took over a name
- **WHEN** it completes
- **THEN** the closing output states what the name now resolves to and what it
  resolved to before

### Requirement: The shadow decision is a total pure function of the colliding set

Resolution MUST be computed by a pure function from the set of colliding
elements to a priority decision, with no profile, store or terminal required to
evaluate it. The default MUST be that the newly named package takes the name.

#### Scenario: No collision passes no priority

- **GIVEN** a candidate whose files collide with nothing in the profile
- **WHEN** the shadow decision is computed
- **THEN** no `--priority` argument is passed to nix

#### Scenario: A collision makes the new package win

- **GIVEN** a candidate colliding with elements whose minimum priority is `p`
- **WHEN** the shadow decision is computed with no flag
- **THEN** the decision is `p - 1`

#### Scenario: `--behind` keeps the existing package answering to the name

- **GIVEN** a candidate colliding with elements whose maximum priority is `q`
- **WHEN** the shadow decision is computed with `--behind`
- **THEN** the decision is `q + 1`

### Requirement: A collision is detected before evaluation

`xi install` MUST determine whether a candidate takes over a name before any Nix
evaluation or build is started, and MUST present that determination in the plan
it asks the operator to confirm.

#### Scenario: The conflict appears in the plan, not in a failure

- **GIVEN** a candidate that collides with an existing element
- **WHEN** the operator runs `xi install <pkg>`
- **THEN** the take-over is stated in the confirmation prompt, and no nix
  evaluation has run at that point

### Requirement: Shadows remain discoverable after the install

A resolved shadow MUST remain visible on at least two surfaces after the install
that created it: as a field of the element in `xi list`, and as a health finding
in `xi doctor`. The finding MUST report shadowing in both directions, including
an element that is itself permanently behind another.

#### Scenario: Doctor reports a name taken over

- **GIVEN** two elements of a profile providing the same binary name
- **WHEN** the operator runs `xi doctor`
- **THEN** a finding names the binary, which element answers to it, and which
  element does not, and carries one remedy

### Requirement: Every `nix profile` invocation goes through the typed runner

`xi` MUST NOT spawn the Nix binary directly for profile operations. Profile
calls MUST be issued through `nix-command`'s typed command surface, and MUST NOT
inherit the child's standard error.

#### Scenario: No deprecated alias is sent to nix

- **GIVEN** any `xi` verb that adds a package to a profile
- **WHEN** it invokes nix
- **THEN** it names the `add` subcommand, not the deprecated `install` alias

#### Scenario: Build output is parsed rather than passed through

- **GIVEN** an install whose package is not already substituted
- **WHEN** nix emits build output
- **THEN** that output reaches the operator through xi's own log parsing, and
  not by inheriting the child process's stderr

### Requirement: Profile-scoped verbs operate on any profile

`xi list`, `xi history` and `xi rollback` MUST accept a profile selector and
MUST NOT be bound to a single hard-coded profile path. With no selector they
operate on the scope's default profile.

#### Scenario: A user-scope profile is readable without a NixOS system

- **GIVEN** a host with a user profile and no NixOS system profile
- **WHEN** the operator runs `xi list`
- **THEN** the user profile's elements are reported, and the absent system
  profile is not an error

#### Scenario: Every profile on the machine can be enumerated

- **GIVEN** a machine with more than one Nix profile
- **WHEN** the operator runs `xi list` with no selector and no scope
- **THEN** each profile is listed with its current generation and date

### Requirement: `xi update` requires a configured working directory

The flake half of `xi update` MUST resolve `working-dir` for the target scope.
When it is unset, or set to a path that is no longer a directory, `xi update`
MUST refuse and name the configuration key, and MUST NOT fall back to the
process working directory.

#### Scenario: No working dir is a named refusal

- **GIVEN** a scope with no `working-dir` configured
- **WHEN** the operator runs `xi update`
- **THEN** it refuses, names `working-dir`, and updates no flake

#### Scenario: A recorded working dir that no longer exists is not used

- **GIVEN** a `working-dir` recorded in the state dir whose path is gone
- **WHEN** the operator runs `xi update`
- **THEN** it refuses rather than updating the current directory's flake

#### Scenario: A successful update hands off to deploy

- **GIVEN** a configured, live `working-dir` and a clean clone
- **WHEN** the operator confirms an update
- **THEN** the lock delta is shown as a diff before the prompt, and the deploy
  runs after it

### Requirement: An element that cannot upgrade says so before the upgrade runs

`xi update` against a profile MUST classify each element as upgradable, pinned,
or current, and MUST report the pinned ones. An element added from a locked
flake reference MUST be reported as pinned rather than silently skipped.

#### Scenario: A pinned element is named, not skipped

- **GIVEN** a profile element added from a locked flake reference
- **WHEN** the operator runs an update against that profile
- **THEN** the element is reported as unable to upgrade, with the reason, and
  the operator is told how to re-add it unlocked

### Requirement: A capped result set states its own omission

Any `xi` surface that caps a list of results MUST carry the omission in the
value rather than dropping it, so the rendered output states how many were not
shown.

#### Scenario: A limited search says what it dropped

- **GIVEN** a search matching more results than the limit
- **WHEN** the results are rendered
- **THEN** the output states the number omitted

### Requirement: An interactive selection refuses when nobody is there

Any selection `xi` asks for MUST be routed through the single prompt surface and
MUST resolve to a refusal when the session is unattended. A selection MUST NOT
default to the first candidate.

#### Scenario: A selection in a script refuses

- **GIVEN** a non-interactive session with no assumed-yes flag
- **WHEN** a verb needs the operator to choose among candidates
- **THEN** it refuses and states that the question could not be asked

### Requirement: Search spends the package facts it already fetches

Package search results MUST render the provided program names, outputs and
licence identifiers that the search backend already returns, on the surfaces
where they answer the operator's question.

#### Scenario: Provided binaries are reachable from a package name

- **GIVEN** a package whose search result carries program names
- **WHEN** the operator runs `xi info <pkg>`
- **THEN** the provided program names are rendered

### Requirement: Removal reports what it freed without collecting it

`xi remove` MUST report what became collectable and MUST NOT run garbage
collection. It MUST refuse with an explanation when asked to remove a package
that is present only through the declarative closure.

#### Scenario: Removal points at the cleaning verb

- **GIVEN** a successful removal from a profile
- **WHEN** it completes
- **THEN** the output states what became collectable and names `xi clean`, and
  no store path has been deleted

#### Scenario: Removing a declarative package is a precise refusal

- **GIVEN** a package provided only by the declarative closure
- **WHEN** the operator runs `xi remove <pkg>`
- **THEN** xi states which element provides it and that xi does not edit the
  file that declares it
