# Capability: xi-output-live

## ADDED Requirements

### Requirement: The pinned block is redrawn by erase-and-rewrite, not a scroll region

Each frame, inside one synchronised-update transaction, the renderer erases
the block upward line by line, writes the complete pending log lines so they
scroll naturally, then redraws the block at the bottom. A DECSTBM scroll
region MUST NOT be used.

#### Scenario: One transaction per frame

- **GIVEN** a frame to commit
- **WHEN** it is written
- **THEN** the cursor is hidden, the block erased, the log lines written, the
  block redrawn and the cursor shown, all between the synchronised-update
  begin and end markers

#### Scenario: A terminal without synchronised output still works

- **GIVEN** a terminal that ignores the synchronised-update markers
- **WHEN** a frame is committed
- **THEN** the content is still correct, with flicker as the only degradation

#### Scenario: Producer bytes pass through unchanged

- **GIVEN** a build whose output contains terminal control codes
- **WHEN** its lines are written to the stream
- **THEN** they are passed through byte-exact, because xi never reinterprets
  another program's control codes

### Requirement: Only complete lines are committed

An unterminated line MUST NOT be written into a frame. If it outlives
`partial.grace`, the region clears and falls back.

#### Scenario: A half-written line forces a fallback

- **GIVEN** a producer that has emitted a line with no terminator
- **WHEN** `partial.grace` elapses
- **THEN** the region clears and reverts to append-only, because writing a
  frame into a half-written line corrupts both

### Requirement: A frame is composed, re-checked against the terminal size, and retried

A resize between composing and writing leaves the block mispositioned. The
renderer MUST re-check the size and retry, up to three times.

#### Scenario: A resize mid-transaction is survived

- **GIVEN** a frame composed at one width
- **WHEN** the terminal is resized before the write completes
- **THEN** the frame is recomposed at the new width and rewritten, up to
  three attempts

### Requirement: The reserved height is held until freed rows are consumed

Shrinking the block immediately lets it drift off the bottom of the screen.
The height MUST be held until new log lines consume the freed rows.

#### Scenario: The block does not drift

- **GIVEN** a block that has lost rows because a lane collapsed
- **WHEN** the next frame is committed
- **THEN** the reserved height is unchanged until log output has consumed the
  freed rows

### Requirement: A region too large for the terminal retires permanently

When the terminal is narrower than the block's minimum, the region MUST
retire for the remainder of the run rather than wrap into nonsense.

#### Scenario: Retirement is permanent, not per frame

- **GIVEN** a terminal narrower than the block's minimum
- **WHEN** the region retires
- **THEN** it does not reappear later in the same run, because a block that
  flickers in and out is worse than one that is absent

#### Scenario: Ambiguous-width doubling triggers the same path

- **GIVEN** a terminal configured for double-width ambiguity
- **WHEN** it is detected
- **THEN** the aligned surfaces retire by the same mechanism, because every
  box-drawing character doubles at once and no per-glyph substitution helps

### Requirement: The region opens when the plan is known and freezes on failure

The region MUST NOT open before the plan is known, MUST open at its final
height so nothing below it jumps, and on failure MUST freeze its last frame
into scrollback rather than erasing it.

#### Scenario: Nothing jumps on open

- **GIVEN** a run whose plan has just been resolved
- **WHEN** the region opens
- **THEN** it opens at its final height

#### Scenario: The crash frame is evidence

- **GIVEN** a run that fails
- **WHEN** the region closes
- **THEN** its last frame is left in scrollback, because the state at the
  moment of the crash is evidence an operator will scroll back to

### Requirement: Repaint is floored so a fast build cannot thrash the terminal

Frames MUST NOT be committed more often than `frame.interval`.

#### Scenario: A fast producer does not drive the frame rate

- **GIVEN** a build emitting thousands of lines per second
- **WHEN** frames are committed
- **THEN** no more than one frame per `frame.interval` is written

### Requirement: Silence is reported, never rendered as progress

After `stall.hint` with no output, a stall marker MUST appear naming the last
thing seen. A stall is a warning and MUST NOT change the exit code.

#### Scenario: A quiet build says so

- **GIVEN** a running derivation with no output for longer than `stall.hint`
- **WHEN** its row is rendered
- **THEN** a stall marker appears with the elapsed silence and the last line
  seen

#### Scenario: A stall is not a failure

- **GIVEN** a run that stalled but eventually succeeded
- **WHEN** it exits
- **THEN** the exit code is success, because the build may simply have been
  slow

### Requirement: The cache band separates free from fetched

Substituted paths MUST be grouped into one band distinguishing paths already
in the local store, paths currently being fetched, and paths fetched during
this run with their byte cost.

#### Scenario: A high hit rate does not hide a long download

- **GIVEN** a run where most of the closure was substituted but a gigabyte
  was downloaded
- **WHEN** the band is rendered
- **THEN** the free and fetched counts are separate and the fetched bytes are
  stated

#### Scenario: The cache is named from the event, not guessed

- **GIVEN** a substitution
- **WHEN** the band names the cache
- **THEN** the name comes from the copy-path event's source-store field

#### Scenario: The band degrades where there is no transfer channel

- **GIVEN** substitution from a `file://` cache, which emits no
  file-transfer activity
- **WHEN** the band is rendered
- **THEN** it shows the counts without a transfer row, rather than waiting
  for a channel that will never report
