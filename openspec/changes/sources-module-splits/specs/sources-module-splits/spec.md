# Capability: sources-module-splits

## ADDED Requirements

### Requirement: An outgrown capability file splits as file-plus-directory along its banners

A capability file whose logic half (lines before the first `#[cfg(test)]`)
outgrows roughly 2000 lines MAY become a file-plus-directory module split along
its existing banner sections. When it does, it MUST use the `<name>.rs` +
`<name>/` form (never `mod.rs`), and the capability root MUST re-export the
previous public surface so no consumer import changes.

#### Scenario: Consumers compile unchanged across a split

- **GIVEN** a capability file split into a file-plus-directory module
- **WHEN** the workspace is built
- **THEN** every consumer file outside the split module is byte-identical to
  before the split
- **AND** the public symbols resolve at their previous paths

#### Scenario: Each split file keeps its tests at its own bottom

- **GIVEN** a leaf file produced by a split, containing tests
- **WHEN** `sources::conflict::lint` walks the sources directory
- **THEN** each file's tests sit below its logic, after the file's first
  `#[cfg(test)]`
- **AND** the lint passes without a new exemption

#### Scenario: Machine-level tests stay with the orchestrator

- **GIVEN** a test module that drives the capability's orchestrator through
  fakes spanning several sections
- **WHEN** the capability is split
- **THEN** that test module remains in the capability root with the orchestrator
- **AND** only section-local test modules move into leaf files

### Requirement: A split adds no abstraction

A module split under this convention MUST NOT introduce new traits, wrapper
types, or indirection; it relocates code along existing seams only. Visibility
MAY widen from private to `pub(super)` or `pub(crate)` where a former
file-private helper crosses the new file boundary.

#### Scenario: A split that needs a new trait is drift

- **GIVEN** an implementation bead that finds a split impossible without a new
  abstraction
- **WHEN** the implementer notices
- **THEN** the work stops and the bead is annotated instead of silently
  diverging from the design
