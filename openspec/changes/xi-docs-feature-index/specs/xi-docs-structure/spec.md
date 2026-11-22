# Capability: xi-docs-structure

## ADDED Requirements

### Requirement: [DS-001] Diataxis owns the directories, features own an index

The documentation tree MUST be partitioned at the top level by Diataxis type
and MUST NOT be partitioned at the top level by feature.

A reader's type is mutually exclusive and a page's feature membership is not,
so the filesystem's one-parent-per-file constraint is spent on the axis that
has that property anyway. Feature membership is recorded in an index that
permits a page to appear under several leaves.

#### Scenario: A page belonging to several features keeps one home

- **GIVEN** a how-to that serves more than one feature leaf
- **WHEN** it is filed in the tree
- **THEN** it has exactly one path, under the bucket matching its reader type
- **AND** it is listed once per feature leaf it serves in the feature index
- **AND** no copy of it exists at a second path

#### Scenario: Feature subdivision is confined to the how-to bucket

- **GIVEN** the four Diataxis buckets
- **WHEN** feature subdirectories are introduced
- **THEN** only the how-to bucket contains them
- **AND** the reference bucket mirrors the product's own command structure
  instead
- **AND** a cross-cutting explanation is not filed under a single feature

### Requirement: [DS-002] Every feature leaf has a row, and an undocumented one says so

A feature index MUST carry one row per leaf of the product's feature
taxonomy, naming where that leaf is documented or stating that nothing
documents it.

An absent page MUST appear as a row with an explicit state, never as an
absent row. A row whose coverage is incomplete MUST carry the reason in
prose, because an unqualified "partial" cannot be acted on.

#### Scenario: A feature with no page is visible

- **GIVEN** a feature leaf that no page documents
- **WHEN** a reader opens the feature index
- **THEN** a row names that leaf
- **AND** its state reads that no page covers it
- **AND** the reader does not have to infer the gap from a silence

#### Scenario: Partial coverage names its own shortfall

- **GIVEN** a feature documented only incidentally, inside a page about
  something else
- **WHEN** its row is written
- **THEN** the row links the page that mentions it
- **AND** the row states what is missing, in prose, rather than the bare word
  "partial"

### Requirement: [DS-003] The feature index reports pages, never implementation

The feature index MUST describe whether documentation exists. It MUST NOT
assert whether the feature is implemented, and its state vocabulary MUST NOT
include the word "implemented" or a synonym.

These are independent facts and a documented feature can be unimplemented,
an implemented feature undocumented, and an implemented and documented
feature unused by the project that ships it. Collapsing them into one column
is the mechanism by which documentation comes to over-promise.

#### Scenario: A documented but unshipped feature is not called implemented

- **GIVEN** a feature with an accurate page and no working implementation
- **WHEN** its row is written
- **THEN** the row reports that the page exists
- **AND** the row makes no claim about whether the feature works
- **AND** the index links to the implementation-status report for that
  question

### Requirement: [DS-004] The navigation is authored, and its completeness is checked

The published navigation MUST be a committed file rather than synthesised at
build time from a hardcoded list of directories.

The build MUST fail when the set of markdown files in the documentation tree
and the set of paths the navigation links are not equal, in either direction.

A synthesised navigation cannot report a directory it was never told about,
which is a silent failure mode. An authored one cannot report an omission
either unless something compares the two sets, so the comparison is explicit
rather than inherited from the renderer.

#### Scenario: A page on disk and absent from the nav fails the build

- **GIVEN** a markdown page committed under the documentation tree
- **WHEN** the navigation does not link it
- **THEN** the documentation build fails
- **AND** the failure names the unlinked path

#### Scenario: A nav entry whose file moved fails the build

- **GIVEN** a navigation entry pointing at a path that no longer exists
- **WHEN** the documentation is built
- **THEN** the build fails
- **AND** the failure names the dangling entry

#### Scenario: A whole directory omitted from the nav is caught

- **GIVEN** a documentation subdirectory that the navigation omits entirely
- **WHEN** the documentation is built
- **THEN** the build fails for each page in it
- **AND** the outcome does not depend on the directory's name being present
  in any list inside the build definition

### Requirement: [DS-005] A documentation path cited from code is a build dependency

A documentation path referenced from source, from a manifest, or from a test
assertion MUST be treated as an interface. Moving it MUST include updating
every citing site in the same change.

A path printed to an operator in a diagnostic has no compiler and no test
holding it true, so its correctness after a move MUST be verified by an
explicit search rather than assumed from a passing build.

#### Scenario: A path inside a diagnostic survives the move

- **GIVEN** a documentation path embedded in a message an operator reads
- **WHEN** that page is moved
- **THEN** the message names the new path
- **AND** a search over the source tree for the old path returns nothing
- **AND** the search is performed rather than inferred from the suite passing

#### Scenario: A path asserted on by a test is identified before the move

- **GIVEN** a test whose assertion message contains a documentation path
- **WHEN** a move is planned
- **THEN** that path is enumerated with its citing sites before any file moves
- **AND** a page whose citations cannot all be updated in the same change
  keeps its path instead
