# Capability: xi-spec-status

## ADDED Requirements

### Requirement: [SS-001] A requirement carries a hand-assigned identity

A requirement MAY carry an identity in its heading, unique within its
capability. An identity MUST NOT be derived from the requirement's title text
nor from its position in the file.

A derived identity costs nothing to adopt and breaks every reference to it the
first time the requirement is retitled or reordered, silently in the reordering
case. The identities in this tree are therefore typed by hand and reviewed like
any other interface.

#### Scenario: Retitling a requirement does not move its identity

- **GIVEN** a requirement with an assigned identity, referenced from source
- **WHEN** its title is rewritten
- **THEN** the identity is unchanged
- **AND** every reference to it still resolves

#### Scenario: Reordering requirements does not move their identities

- **GIVEN** a capability whose requirements are reordered within the file
- **WHEN** the report runs
- **THEN** each requirement reports under the same identity as before
- **AND** no reference is reported as unresolved

#### Scenario: An unidentified requirement is reported, not skipped

- **GIVEN** a requirement with no assigned identity
- **WHEN** the report runs
- **THEN** it appears with a state meaning nothing can reference it
- **AND** it is counted against a recorded ceiling that may only fall

### Requirement: [SS-002] A satisfying site names the requirement, keyed by file

A file MAY declare that it satisfies a requirement by naming the capability and
identity in a comment. The unit of reference MUST be the file, never a line
number.

Keying by line number was tried in this workspace by the architecture gate and
abandoned: an entry had to be re-pinned by hand when a doc comment grew and
pushed an unchanged declaration thirty-three lines down the file. A reference
that needs re-pinning whenever nearby prose is edited teaches a reader to update
it without rereading what it asserts.

#### Scenario: Moving a declaration within its file changes nothing

- **GIVEN** a file declaring that it satisfies a requirement
- **WHEN** unrelated edits move that declaration to a different line
- **THEN** the report is unchanged

#### Scenario: Any text file may declare satisfaction

- **GIVEN** a requirement satisfied by a pipeline definition rather than by
  program source
- **WHEN** the declaration is written as a comment in that definition
- **THEN** the report resolves it
- **AND** no requirement is unreportable merely because what satisfies it is not
  program source

### Requirement: [SS-003] An author's assertion and a falsifiable one are different states

The report MUST distinguish a requirement whose only declarations sit in files
that no run can contradict from one with at least one declaration in a test.

A declaration in program source is worth the author's attention on the day they
typed it. A declaration on a test means something fails when the requirement
stops holding. Reporting both as satisfied makes the satisfied count an
aggregate of two incomparable things.

#### Scenario: Declarations only in program source do not read as verified

- **GIVEN** a requirement declared satisfied by two source files and no test
- **WHEN** the report runs
- **THEN** its state distinguishes it from a requirement a test covers
- **AND** the report does not describe it with the same word

#### Scenario: One test declaration is enough to change the state

- **GIVEN** that same requirement
- **WHEN** a test file declares it satisfied
- **THEN** its state becomes the one reserved for test-covered requirements

### Requirement: [SS-004] The report never claims the code satisfies the requirement

The report MUST describe where a requirement is declared satisfied and MUST NOT
state or imply that the declared code meets the requirement's prose.

Nothing in the mechanism reads a requirement and checks an implementation
against it. A test declaration narrows the claim to "something fails if this
stops holding", which is still weaker than satisfaction, because the test may
assert the wrong thing.

#### Scenario: Wording survives a reader who only reads the summary line

- **GIVEN** the report's summary output
- **WHEN** a reader takes the strongest reading of its wording
- **THEN** that reading is still only a claim about where declarations are
- **AND** no count is labelled with a word meaning the requirement holds

### Requirement: [SS-005] A reference to an undefined requirement fails the build

A declaration naming a capability or identity that no specification defines MUST
fail the build, and the failure MUST name the file and the unresolved reference.

This is the one unconditional failure. Every other number in the report is
untrustworthy while a dangling reference exists, because a reference that
resolves to nothing is indistinguishable, in a count, from one that was never
written.

#### Scenario: A renamed capability is caught at the references

- **GIVEN** files declaring satisfaction of requirements in a capability
- **WHEN** that capability is renamed without updating them
- **THEN** the build fails
- **AND** each unresolved reference is named with its file

#### Scenario: A deleted requirement is caught at the references

- **GIVEN** a requirement that files declare they satisfy
- **WHEN** the requirement is removed from its specification
- **THEN** the build fails naming those files
- **AND** the removal cannot land while any reference to it remains

### Requirement: [SS-006] An unmet requirement is reported and does not fail the build

A requirement that nothing declares satisfied MUST be reported and MUST NOT fail
the build on that basis alone.

Most requirements in this repository describe work not started. A gate failing
on them lands red across the tree, and a gate that lands red with mostly false
positives is the gate that gets ignored. That outcome has been paid for once
here already and the report is not worth re-buying it.

#### Scenario: A tree of unstarted proposals still passes

- **GIVEN** a repository where most requirements have no declaration
- **WHEN** the check runs
- **THEN** it passes
- **AND** the report states how many are unmet

#### Scenario: Losing evidence is a failure even when nothing was added

- **GIVEN** a requirement previously reported as test-covered
- **WHEN** the last test declaration naming it is deleted
- **THEN** the check fails
- **AND** the failure identifies the requirement that lost its coverage

### Requirement: [SS-007] Merged and proposed requirements are reported apart

The report MUST read requirements from both the merged specifications and the
pending change deltas, and MUST label each with which tree it came from.

An unmet merged requirement is a finding: nothing is pending and the capability
is current. An unmet proposed requirement is the ordinary state of a proposal.
Reporting them in one list buries the first in the second, and the second
outnumbers the first by more than ten to one in this tree.

#### Scenario: An unmet merged requirement is distinguishable

- **GIVEN** one unmet requirement in a merged specification and three hundred in
  pending deltas
- **WHEN** the report runs
- **THEN** the merged one is identifiable without reading the other three
  hundred

#### Scenario: Merging a change moves its requirements between groups

- **GIVEN** a pending change whose requirements report as proposed
- **WHEN** that change is archived into the merged specifications
- **THEN** the same requirements report as merged
- **AND** their identities are unchanged by the merge

#### Scenario: A specification with no parseable requirements is a finding

- **GIVEN** a merged capability file written as prose, with no requirement
  headings
- **WHEN** the report runs
- **THEN** it reports that the file yielded no requirements
- **AND** that outcome is distinguishable from a capability whose requirements
  are all satisfied
