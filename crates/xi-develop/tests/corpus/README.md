# `crates/xi-develop/tests/corpus`

Fixtures `xi-develop`'s tests read, vendored **into this crate** rather than
referenced from `lab/`.

`lab/` is untracked and excluded from `nix/crane.nix`'s fileset, which builds
from the git tree. A test that reads a fixture out of it passes on a developer's
machine and aborts inside `nix flake check`, where the directory does not exist.
So anything a test depends on lives here and is `git add`ed, and
`bdd_status_view.rs`'s `the_corpus_lives_inside_the_crate` asserts the path it
reads starts at `CARGO_MANIFEST_DIR` and climbs out of it nowhere.

| file                  | what it is                                                                                                                                                                                                                                                                                                                                    |
| --------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `develop-status.ansi` | A capture of `xi develop status`, ANSI intact, copied verbatim from `crates/xi-view/tests/corpus/develop-status.out`, which vendored it from `lab/nix-error-dx/logs/_cli/develop-status.out`. It is the evidence for `xi-output-state`'s "Labels share one column" scenario: five of its six labels align and `last eval:` is one column out. |

## `expr-eval/`, the seven `ExprEval` shapes

Task 13.3. One capture per `ExprEvalResult` variant, each the real reply from
`v3_handlers::handle_envelope` over a genuine `nix eval`, written by
`bdd_expr_eval_shapes.rs`. Re-capture with:

```sh
XI_BLESS_EXPR_EVAL=1 cargo test -p xi-develop --test bdd_expr_eval_shapes
```

They exist because `ReplTurn` (task 12.2) renders whatever `ExprEval` returns,
and the prior evidence base was two shapes: `bdd_expr_eval_protocol.rs` observes
`Attrs` and `Error`, because that is what its own scenario needed. The shapes a
renderer is most likely to get wrong are the ones nobody had seen.

| file                   | the shape, and what provokes it                                                                                                                                                                                                                                      |
| ---------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `attrs.json`           | A shallow query on an attrset. Names only, nothing forced.                                                                                                                                                                                                           |
| `derivation.json`      | A value carrying the `type = "derivation"` marker. Carries `name`, `version`, `description`, each nullable.                                                                                                                                                          |
| `scalar.json`          | A non-shallow query on a JSON-representable value.                                                                                                                                                                                                                   |
| `lambda.json`          | A function. Reachable under either query mode, since `builtins.isFunction` only needs WHNF.                                                                                                                                                                          |
| `thunk.json`           | A shallow query on anything that is neither function, derivation nor attrset. **Shallow only**: the same value answers `scalar` non-shallow.                                                                                                                         |
| `unrepresentable.json` | A non-shallow query on a value containing a function somewhere inside, such as a flake's `imports = [ { ... }: {...} ]`. `nix eval --json` crashes the process on this rather than raising a catchable error, so the classifier pre-checks it. **Non-shallow only.** |
| `error.json`           | A genuine evaluation failure.                                                                                                                                                                                                                                        |

Seven, not six. `Unrepresentable` is the one a reader misses when listing the
obvious shapes, and it is both the hardest to provoke and the one with the least
prior coverage.

`error.json` holds the daemon's message verbatim, which is why it quotes
`classify_wrapper`'s own generated source back at the reader. That noise is the
evidence: it is what `ReplTurn` would render. The suite asserts the captured
**shape**, never the message bytes, so a change to the wrapper does not make
this file a lie.

## What this capture is not

It is **not** a capture of the `status()` function task 15.6 deleted. That
function printed `session:  ✓ active (sync)` only when `IN_NIX_SHELL == impure`
and had no `not active` spelling at all, so the capture's
`session:  ▲ not active` row is one the deleted code could not emit; the file
predates it. The defect the scenario names is reproducible from the deleted code
regardless - `"  last eval: "` is one column wider than `"  flake id: "`, both
hand-typed - which is why the scenario and the port stand on it, and why
`bdd_status_view.rs::the_captured_record_aligns_five_of_six_labels` is named for
the capture rather than for the code it replaced.
