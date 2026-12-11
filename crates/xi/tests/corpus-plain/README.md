# The plain baseline

Task 14.8 of `openspec/changes/xi-output-design-system`. Twenty-one read-only
`xi` invocations, captured by `lab/nix-error-dx/harness/cli_probe.sh` against
`target/debug/xi` **after** section 14's demolition and section 15's
architecture landed, and **before** any rendering section.

Its sibling, `../corpus/`, is the same twenty-one probes captured _before_ that
work. The pair is the measurement. Every later rendering task is a diff against
this directory, which the task calls "the only way to show the new layer
improved anything".

## What the pair already shows

|                                          | before (`../corpus/`)             | after (here)              |
| ---------------------------------------- | --------------------------------- | ------------------------- |
| invocations leaking `crates/<name>/src/` | **7**                             | **0**                     |
| capture files carrying ANSI escape bytes | **11**                            | **0**                     |
| `xi help`                                | exit 2, "unrecognized subcommand" | exit 0, 65 lines of usage |
| `xi develop list`                        | exit 1, nothing on stdout         | exit 0, 45 lines          |

The zero leaks is SC-ODS-015. The working `xi help` is SC-ODS-019. The zero
escape bytes is section 14 going monochrome on purpose: `Plain` is the renderer
specified first, so plain text is the baseline the later renderers are measured
against, not a regression.

## Why this is vendored and not read from `lab/`

`lab/` is untracked and excluded from `nix/crane.nix`'s fileset, which builds
from the git tree. A test that reads a fixture from `lab/` passes on a
developer's machine and aborts inside `nix flake check`, in the very build meant
to run it. That has already happened twice in this change, so every fixture a
test depends on lives inside the crate that tests it.

## What this is NOT

These captures are not an assertion of what the new layer _should_ print. They
record what xi printed at this commit. A rendering task that changes a capture
here is expected to; what it must not do is change one silently, or re-introduce
a leak or an escape byte.

## Still failing, deliberately

Seven invocations still exit non-zero. Those are real conditions, not output
defects: `xi vm list` in a VM-less flake exits 1, which SC-ODS-016 says should
become an empty inventory at exit 0, and that is task 2.3's job, not 14.8's.
