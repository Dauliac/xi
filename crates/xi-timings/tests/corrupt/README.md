# The corrupt-history corpus

Thirteen files a reader might find where a duration history should be, and
the two of them that are not corrupt.

They live **inside this crate**, not under `lab/` or any other sibling.
`nix flake check` builds each workspace member from a per-member source
fileset taken from the git tree, so a fixture read from outside the crate
passes on the machine it was written on and aborts in the flake check.
`the_corpus_lives_inside_the_crate` in `../bdd_history_tolerance.rs` is
the assertion that keeps it that way.

| File | What a reader finds |
| --- | --- |
| `well-formed.timings` | Five samples at one job limit. **The control**: without it every other row here would pass against a reader that always returns nothing. |
| `header-only.timings` | A filed key with no samples yet. Not corrupt, and the same answer as corrupt either way. |
| `truncated-mid-line.timings` | A write cut off mid-line, leaving `6400000000 1`. That line **parses**: it is 6.4s at a job limit of 1, an order of magnitude out of the 64s at 16 that was being written. The trailing newline is the only thing that catches it, which is why it is required rather than tolerated. A first draft of this fixture stopped after `6400000000`, so `split_once(' ')` refused the line and the newline rule was never reached; mutation testing is what found that. |
| `truncated-mid-number.timings` | The same write cut one column earlier, leaving a line with no job limit. The remnant is refused by its shape rather than by the newline rule, and both paths are worth holding. |
| `one-bad-line.timings` | Two good lines around one bad one. The file is discarded whole: salvage is how a corrupt file becomes a wrong number. |
| `blank-line.timings` | A blank line between samples. |
| `missing-column.timings` | A line with a duration and no job limit. |
| `leading-plus.timings` | A duration spelled `+62000000000`, which `u64::from_str` accepts and the writer never writes. A format with two spellings for one value is one whose round trip can pass while the bytes differ. |
| `negative.timings` | A duration the format has no spelling for. |
| `later-format.timings` | A format this reader does not know, which is a wrong number rather than an unknown one. |
| `not-a-history.timings` | Another program's file, under this crate's name. |
| `not-utf8.timings` | A NUL and bytes that are not UTF-8. |
| `empty.timings` | Zero bytes. |

An oversized file is not here. It is generated in the test rather than
committed, because the point of it is its length.
