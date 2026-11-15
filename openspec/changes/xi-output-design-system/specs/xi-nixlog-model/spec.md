# Capability: xi-nixlog-model

## ADDED Requirements

### Requirement: `type` is interpreted within its action's numbering space

`internal-json` numbers `type` in two independent spaces: activity kinds on
`action: "start"`, result kinds on `action: "result"`. A parser MUST key on
the pair, never on `type` alone.

#### Scenario: The same integer means two different things

- **GIVEN** the corpus capture `logs/b08-check-phase/internal.jsonl`
- **WHEN** every event is parsed
- **THEN** `type=105` yields 10 build-start activities and 106 progress
  results, and no event is classified as both

#### Scenario: Aggregate activities are not builds

- **GIVEN** a `start` event with `type` in {102, 103, 104} and empty `text`
- **WHEN** it is parsed
- **THEN** it is recorded as an aggregate whose id may parent other
  activities, and NOT as a derivation build

### Requirement: A build's machine is read, never inferred

`fields[1]` of a build-start activity carries the machine the build was
delegated to, and is the empty string for a local build. The origin shown to
an operator MUST come from this field.

#### Scenario: Local build reports an empty machine

- **GIVEN** every build-start activity in the 39-case failure corpus
- **WHEN** `fields[1]` is read
- **THEN** all 10 report the empty string, and the rendered origin is `local`

#### Scenario: Remote build names its machine

- **GIVEN** a build-start activity whose `fields[1]` is `builder-01`
- **WHEN** the origin is rendered
- **THEN** it reads `@builder-01`, and is never derived from the presence of
  a `--builders` flag

### Requirement: Progress is tracked per activity id, never merged across ids

One substitution reports three progress streams on three activity ids in
three different units simultaneously. A consumer MUST bind a proportion to a
single activity id.

#### Scenario: Three denominators in three units

- **GIVEN** the capture `logs/s02-substitute-remote/internal.jsonl`
- **WHEN** progress results are grouped by activity id
- **THEN** one id reports compressed wire bytes reaching 1 189 356, another
  reports uncompressed store bytes reaching 1 189 320, and a third reports a
  path count reaching 1

#### Scenario: Merging ids fabricates an overflow

- **GIVEN** the same capture
- **WHEN** `done` and `expected` are compared **within** each activity id
- **THEN** `done` never exceeds `expected` on any id
- **AND** when the same values are merged across ids, `done` appears to
  exceed `expected`, which is the defect this requirement exists to prevent

### Requirement: An expectation attaches to the activity that reports it

`resSetExpected` carries an activity kind in its payload but arrives on the
id of the **aggregate** reporting it, not on the activity of that kind. A
consumer MUST NOT attach the total to "the activity whose kind this is".

#### Scenario: The expectation for copy-path arrives on the aggregate

- **GIVEN** either cache-layer capture
- **WHEN** the expectation naming activity kind 100 is located
- **THEN** it arrives on an activity whose own kind is 103

#### Scenario: The copy-path expectation is a byte count

- **GIVEN** `logs/s01-substitute-local` (a 288-byte payload) and
  `logs/s02-substitute-remote` (a 1.1 MiB payload)
- **WHEN** the expectation for kind 100 is read
- **THEN** it is 288 and 1 189 320 respectively, and is interpreted as bytes
  rather than a path count

### Requirement: A local cache and a remote cache do not emit the same events

Substitution from a `file://` store emits copy-path activity and **no**
file-transfer activity. A renderer MUST tolerate the absence of the transfer
channel rather than assuming a transfer accompanies every substitution.

#### Scenario: file:// substitution has no transfer activity

- **GIVEN** `logs/s01-substitute-local`, a genuine substitution from a
  `file://` cache
- **WHEN** activities are counted by kind
- **THEN** there is one copy-path activity and zero file-transfer activities

#### Scenario: https:// substitution has both

- **GIVEN** `logs/s02-substitute-remote`
- **WHEN** activities are counted by kind
- **THEN** there is one copy-path activity and one file-transfer activity
  naming the narinfo URL

### Requirement: A substitution is distinguished from a local copy by its source store

A copy-path activity's `fields[1]` is the source store. A consumer MUST read
it to classify the event: a source store naming the local daemon is a local
copy, not a substitution, and the two are otherwise near-identical in their
events.

#### Scenario: The source store names the cache

- **GIVEN** a copy-path activity from a genuine substitution
- **WHEN** `fields[1]` is read
- **THEN** it names the cache (`https://cache.nixos.org` or a `file://` URL),
  and `harness/subcheck.py` reports the capture as a real substitution

#### Scenario: A missing --from produces a local copy that looks like one

- **GIVEN** a `nix copy --to <store> <path>` where `<path>` is already in the
  local store
- **WHEN** the events are parsed
- **THEN** the source store is the local daemon, and the capture MUST be
  reported as a local copy rather than counted as a substitution

### Requirement: Error text is parsed, not trusted as structured

Only 8 of the 39 failing corpus cases populate `file`/`line`/`column`. `msg`
is the fully rendered terminal block including ANSI escapes inside a JSON
string, and `raw_msg` contains escapes in 23 of 39 cases. A consumer MUST
treat both as text to be parsed, and MUST NOT assume either is free of
terminal styling.

#### Scenario: ANSI inside a field that promises not to have it

- **GIVEN** the 39 failing captures
- **WHEN** `raw_msg` is read
- **THEN** 23 of them contain terminal escape sequences, which MUST be
  stripped by interpreting them rather than by deleting escape bytes

#### Scenario: Trace frames exist only inside the rendered block

- **GIVEN** a capture with a multi-frame trace
- **WHEN** the event is parsed
- **THEN** no structured frame list is present, and the frames are recovered
  from `msg` by parsing, with the parse failure path producing the verbatim
  block rather than a partial reconstruction
