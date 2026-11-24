# Measurement: are the two long pages mixing Diataxis types?

Task 5 of this change. The proposal flagged two pages as suspicious **on length
alone** and said so explicitly, because length is not evidence of mixing. This
is the audit, and it moves nothing: a reclassification across buckets has a
different inbound-link cost and belongs in its own change.

Method: count the shapes each type produces, then read the headings. A how-to
produces imperative task headings and runnable commands. A reference produces
noun headings mirroring the product's own structure, and tables that enumerate
exhaustively.

## Verdict table

| Page                                       | Lines | Headings | Tables | Code fences | Numbered steps | Verdict                                                                |
| ------------------------------------------ | ----- | -------- | ------ | ----------- | -------------- | ---------------------------------------------------------------------- |
| `guides/develop/formatting-and-testing.md` | 251   | 24       | 2      | 48          | 0              | how-to, with two reference tables embedded, **and a different defect** |
| `reference/cli.md`                         | 694   | 36       | 44     | 56          | 4              | reference. Correctly typed. Long because xi has many commands          |

## `reference/cli.md`: not mixing. The suspicion was wrong

The page has 44 tables against 56 code fences, zero second-person instructional
prose, and its eleven `##` groups mirror the command tree
(`Configuration management`, `Flake operations`, `Deployment`, `Development`,
`Agentic`, `Maintenance`, then three option groups). That is exactly what
Diataxis asks of reference: structure mirroring the product, description rather
than instruction.

The four numbered-list items are the only how-to-shaped construct in 694 lines,
which is not enough to call it mixed.

**So length was a false signal here, and saying so is the useful result.**
Splitting this page would cost eight intra-docs links plus a pending citation at
`reference/cli.md:537` from `xi-override-input-config`, and would buy nothing: a
complete command reference is supposed to be long. No bead.

## `guides/develop/formatting-and-testing.md`: mixed, but that is the smaller problem

Two of its headings own tables that are exhaustive enumerations, which is
reference material by Diataxis's own test:

- `### Available backends` (line 60): `Backend | What it runs`, a complete list
  of test backends.
- `### Recognised categories` (line 191): `Pattern | Rendered as`, a complete
  list of output categories.

Both are facts a working reader looks up, not steps a reader follows. Either
belongs in `reference/configuration.md` or `reference/cli.md`, with the how-to
linking to it. This is real and it is minor.

### The larger finding, which length pointed at by accident

The page is **five how-to guides in one file**. Its `##` sections are:

| Section                 | Task        |
| ----------------------- | ----------- |
| `Format the tree`       | formatting  |
| `Run tests`             | testing     |
| `Diagnose the flake`    | `xi doctor` |
| `Inspect flake outputs` | `xi show`   |
| `Inspect lib outputs`   | `xi lib`    |

Diataxis holds that a how-to serves one goal, and that the title should name it:
"How to [accomplish X]". This page's title is a list, "How to format, test, and
inspect flakes", which is the page reporting the defect in its own first line.

Two consequences visible elsewhere in this change:

1. It is why `doctor` reads `documented` in `by-feature.md` while being hard to
   find. The `doctor` how-to exists, as the third of five sections in a page
   whose title does not mention diagnosis. Coverage and discoverability came
   apart, and only the coverage half is measurable from a file listing.
2. It is why the `Debug` feature group looks emptier than it is. `doctor` is the
   one Debug leaf with a how-to, and that how-to lives under `develop/` because
   that is where the page it is buried in belongs.

### Recommended split, filed and not performed

Five pages, by task, placed by feature group:

- `guides/develop/format.md`
- `guides/develop/test.md`
- `guides/debug/doctor.md` (which creates `guides/debug/`, currently absent
  because every Debug leaf was uncovered)
- `guides/explore/show-outputs.md`
- `guides/develop/lib.md`

Cost measured before recommending, and the first attempt at this paragraph had
it backwards. It said `reference/cli.md` and `reference/configuration.md` cite
this page in their See also sections. They do not: the link runs the other way,
from `formatting-and-testing.md:250` out to the reference. A reference page does
not send readers to a how-to, which is the boundary working as intended, and
asserting otherwise was a guess dressed as a measurement.

Measured, the inbound links are five:

| Citing site                              | Kind                |
| ---------------------------------------- | ------------------- |
| `docs/README.md:105`                     | index row           |
| `docs/SUMMARY.md:31`                     | nav entry           |
| `docs/by-feature.md:119`, `:141`, `:142` | three coverage rows |

No code cites it and no pending openspec change cites it. So a split costs one
index row, one nav entry, and three coverage rows that would each gain a more
precise target than they have now. That is cheap, which is the argument for
doing it properly in its own change rather than opportunistically here.

## What this audit did not look at

The other 31 pages. Two were audited because two were flagged, and one of the
two flags was wrong, which is itself a reason to distrust a length heuristic
applied to the remaining 31. A full boundary audit of every page is worth doing
and is not what task 5 asked for.

One thing noticed in passing and not pursued: `guides/develop/vm.md` is titled
`VM lifecycle`, a noun phrase, where every other how-to in the tree is titled
`How to ...`. That is a naming inconsistency rather than a type error, and the
page's body is task-shaped. Recorded here so it is not re-discovered.
