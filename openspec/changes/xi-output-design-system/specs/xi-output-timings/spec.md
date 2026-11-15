# Capability: xi-output-timings

## ADDED Requirements

### Requirement: History is keyed by name, system and builder, never by derivation path

A `.drv` hash covers every input, so it changes on exactly the rebuilds worth
comparing. The key MUST be `(pname, system, builder)`.

#### Scenario: A store path is not a usable key

- **GIVEN** a derivation rebuilt after an edit to one of its inputs
- **WHEN** history is looked up by store path
- **THEN** there is no hit, which is why the store path is not the key: its
  hit rate equals the rate at which the comparison was not needed

#### Scenario: The builder is part of the key

- **GIVEN** the same derivation built locally and on a remote builder
- **WHEN** history is recorded
- **THEN** the two are separate entries, because comparing a laptop against a
  large remote builder produces a delta that is entirely about hardware

#### Scenario: The builder comes from the event

- **GIVEN** a build start activity
- **WHEN** the builder component of the key is determined
- **THEN** it is read from the activity's machine field, not inferred from
  flags

### Requirement: An invalid comparison is suppressed, not shown

The concurrency a run was given MUST be recorded alongside each sample. When
it differs from the current run's, the delta MUST be suppressed and the
previous duration shown bare.

#### Scenario: Core contention invalidates the comparison

- **GIVEN** a sample recorded at one job limit and a current run at a
  different one
- **WHEN** the delta would be computed
- **THEN** no delta is printed and the previous duration is shown bare,
  because a confident wrong delta is worse than an absent one

### Requirement: A delta clears two floors or is not printed

A delta MUST clear both a relative floor and an absolute floor before being
shown.

#### Scenario: A small relative change on a short build is noise

- **GIVEN** a derivation whose duration moved by 20% of 200ms
- **WHEN** the delta is considered
- **THEN** nothing is printed, because it clears the relative floor but not
  the absolute one

#### Scenario: A small absolute change on a long build is noise

- **GIVEN** a derivation whose duration moved by 2s out of eight hours
- **WHEN** the delta is considered
- **THEN** nothing is printed, because it clears the absolute floor but not
  the relative one

#### Scenario: A display that cries wolf is treated as a defect

- **GIVEN** repeated runs with ordinary variation
- **WHEN** they are rendered
- **THEN** no delta appears on any of them, because a display that flags
  every run is read as decoration within a week

### Requirement: The basis is a median over the last N samples

A single previous run may itself have been the outlier. The comparison basis
MUST be a median over the retained samples.

#### Scenario: One slow run does not become "the usual"

- **GIVEN** four typical samples and one outlier
- **WHEN** the expected duration is computed
- **THEN** it is the median, so the outlier does not move it materially

### Requirement: Measured, predicted and delta are distinguishable by spelling alone

A prediction rendered identically to a measurement is a lie by typography. The
three MUST differ without colour.

#### Scenario: Three spellings, no colour needed

- **GIVEN** a measured duration, a predicted duration and a delta
- **WHEN** all three are rendered at Tier 0
- **THEN** the measured one is bare, the predicted one carries a tilde, and
  the delta carries an arrow and a sign

### Requirement: History lives outside the store and never blocks a build

The history MUST be stored outside the nix store, which is immutable and
garbage collected, and MUST be failure-tolerant.

#### Scenario: A missing history degrades to silence

- **GIVEN** no history file, or a corrupt one
- **WHEN** a build runs
- **THEN** every prediction and delta is simply absent, and the build is
  unaffected

#### Scenario: History is never the reason a build fails

- **GIVEN** a history store that cannot be written
- **WHEN** a build completes
- **THEN** the build's own exit code is unchanged and the write failure is at
  most a debug-level note

### Requirement: The expected duration is what makes a live row legible

The history supplies the only denominator a running build has. Where it is
absent, the row MUST show elapsed time alone rather than a fabricated
proportion.

#### Scenario: No history means no estimate

- **GIVEN** a derivation with no comparable history
- **WHEN** its live row is rendered
- **THEN** the elapsed duration is shown with no prediction and no bar

#### Scenario: Past the expectation is a warning, not an overflow

- **GIVEN** a running derivation whose elapsed time exceeds its expectation
- **WHEN** its row is rendered
- **THEN** the overrun is stated in the warning intention, and no proportion
  is drawn beyond complete

### Requirement: Cache hit rate is reported against the previous run

A hit rate alone is not actionable. The comparison to the previous run MUST be
available, from the same history mechanism.

#### Scenario: A dropped hit rate is visible

- **GIVEN** a run whose hit rate fell substantially from the previous run
- **WHEN** the closing summary is rendered
- **THEN** both the current rate and the previous one are stated, because a
  percentage with nothing to compare against does not say whether something
  broke
