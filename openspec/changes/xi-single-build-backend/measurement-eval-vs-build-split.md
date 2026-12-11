# Measurement: the evaluation / realisation split

Tasks 0.1 and 0.2. This is the input phase 3's decision rule consumes, and the
rule is stated there rather than here: "if evaluation is a small fraction of
total wall-clock in both states, do **not** reintroduce `nix-eval-jobs`".

## What was measured, and the denominator

Task 0.2 exists because a split measured on a three-output flake does not
generalise, and a number without its denominator gets quoted as if it did. So:

| Fact                                    | Value                                                |
| --------------------------------------- | ---------------------------------------------------- |
| Flake                                   | xi's own, at `impl/xi-single-build-backend`          |
| Working tree                            | **dirty** (4 files from unrelated in-flight efforts) |
| Derivations the aggregate would realise | **4,559**                                            |
| Nix                                     | 2.34.7, not Lix                                      |
| Cores                                   | 14                                                   |
| Invocation                              | `xi build --all -n --offline path:<repo>`            |
| xi binary                               | debug build (the timing measured is nix's, not xi's) |

4,559 is the full closure the aggregate pulls in, not the count of xi's own
output attributes. That is the right number for this question, because it is
what one `xi ci` has to realise.

## The numbers

Two consecutive, identical eval-only passes. `-n` evaluates and queries and
realises nothing, so this is the evaluation half on its own.

| Run                       | Elapsed                    | Exit |
| ------------------------- | -------------------------- | ---- |
| first                     | **1,134,074 ms** (18m 54s) | 0    |
| second, immediately after | **1,197,249 ms** (19m 57s) | 0    |

The second run is **not faster**. It is 5.6% slower, which is noise on one
sample, but it is emphatically not the order-of-magnitude drop an effective
evaluation cache would produce.

## What that means, stated carefully

**Evaluation of this flake costs about twenty minutes and repeating it saves
nothing.** On a dirty tree there is no evaluation cache benefit, and a dirty
tree is the normal state of a working checkout. So a developer running `xi ci`
twice pays it twice.

On this evidence alone the warm case looked like phase 3's trigger: when every
output is already realised, realisation approaches a store query and total
wall-clock approaches evaluation, so evaluation would be very nearly all of it.

**That inference was wrong, and task 3.1's measurement below is what refuted
it.** It held only because both samples here are a dirty tree. On a clean
committed source the same step costs six seconds. The paragraph is kept rather
than deleted because the wrong inference is the one a reader makes from these
two numbers on their own, and the correction is the whole value of 3.1.

## What this does NOT measure, and why each matters

Stated plainly, because the gaps change what phase 3 may conclude.

- **The cold realisation total.** Realising 4,559 derivations, including Rust
  builds, VM tests and docs, is hours. It was not run. So the "evaluation as a
  fraction of a cold total" half of the rule is unanswered, and the honest
  reading is that evaluation is probably a small fraction of a cold run and
  nearly the whole of a warm one. The rule's two branches therefore disagree,
  and 3.2 has to say which state it is deciding for.
- **A clean tree.** Both runs were dirty, which is exactly the state that
  defeats nix's flake evaluation cache. ANSWERED by task 3.1 below: it is about
  180x faster, and it reverses the conclusion this section was heading towards.
- **Lix.** Nix 2.34.7 only. Lix and Nix have already disagreed twice inside this
  change, over lock-file writing and over `raw_msg` on aggregate build failures.

## Task 3.1: the clean-tree number, and it changes the answer

Phase 0 named the missing number and 3.1 asks for it. Taken by pointing nix at
the committed revision with `git+file://...?rev=dbc180c`, so the source is clean
and cacheable without disturbing the working tree, which still carries four
files from unrelated efforts.

| Source                 | Run    | Elapsed       | Derivations left to build |
| ---------------------- | ------ | ------------- | ------------------------- |
| `path:` dirty worktree | first  | 1,134,074 ms  | 4,559                     |
| `path:` dirty worktree | repeat | 1,197,249 ms  | 4,559                     |
| `git+file:` clean rev  | first  | **12,772 ms** | 848                       |
| `git+file:` clean rev  | repeat | **6,346 ms**  | 848                       |

Roughly **180x**, and the repeat halves again.

### The confound, stated before the conclusion

The two sources do not only differ in cacheability: the clean revision has 848
derivations left to build where the dirty tree has 4,559. A dirty tree changes
the source hash of everything downstream of it, so nothing already in the store
matches and every Rust crate, doc and check has to be re-derived. The clean
revision had been built before, so most of its closure is already present.

So this pair conflates **source cacheability** with **store warmth**, and
isolating them would need the clean revision measured against an empty store,
which is hours and was not run. The 180x is therefore an upper bound on the
eval-cache effect, not a measurement of it alone.

What survives the confound is the number that matters: **on a clean, committed
source the whole evaluate-and-plan step costs 6 to 13 seconds.**

## Task 3.2: applying the rule

The rule, from the task: "if evaluation is a small fraction of total wall-clock
in both states, do **not** reintroduce `nix-eval-jobs`: pipelining would
optimise a rounding error at the cost of a dependency, and recording that
conclusion is a complete and successful outcome for this phase."

Applied, not re-argued:

- **Clean source, warm store.** Evaluation is 6 seconds. There is no rounding
  error large enough to pipeline. `nix-eval-jobs` is not justified.
- **Clean source, cold store.** Realising 848 derivations is minutes to hours,
  against 13 seconds of evaluation. Evaluation is a small fraction.
  `nix-eval-jobs` is not justified.
- **Dirty worktree.** Twenty minutes, and this is the one state where evaluation
  genuinely dominates. But the cause is not the evaluation strategy: it is that
  a dirty source is uncacheable, and `nix-eval-jobs` does not make it cacheable.
  Forking a worker per attribute would at best divide that cost across cores
  while giving up the shared-ancestry saving the aggregate exists for. The
  honest fix for this state is to commit, or for xi to stop handing nix a dirty
  `path:` when a revision would do, and neither is phase 3's subject.

**Decision: `nix-eval-jobs` is not reintroduced.** Task 3.3's precondition
("only if evaluation dominates the warm case") is not met, so 3.3 does not land,
and 3.4 is conditional on 3.3 and therefore moot.

### The one thing this decision is not

It is not a finding that evaluation is cheap. Twenty minutes on a dirty tree is
a real cost that a developer pays on every `xi ci` of uncommitted work, and it
is worth its own change. It is simply not a cost `nix-eval-jobs` addresses, and
filing it as a streaming-evaluation problem would have optimised the wrong
thing.

## The tension phase 3 inherits, recorded so it is not re-derived

`nix-eval-jobs` parallelises evaluation by forking a worker per attribute. The
aggregate's entire reason for existing, argued in
`measurement-eval-sharing-and-the-aggregate.md` and in task 2.8's reversal, is
that one evaluation of shared ancestry costs 240 ms where ten installables cost
1,255 ms. Per-attribute workers reintroduce exactly that duplication.

So the two mechanisms are in direct opposition: the aggregate makes evaluation
O(1) in the number of outputs by sharing it, and `nix-eval-jobs` makes it
parallel by not sharing it. Whether forking across 14 cores beats sharing across
one depends on the duplication factor, and nothing here measures that.

This tension is now moot rather than unresolved, and it is worth saying which.
It would have had to be settled if evaluation dominated the warm case, because
then the two mechanisms would be competing for the same win. Measured, the warm
clean case is six seconds, so there is no win to compete for and the question
never has to be answered.

It is recorded anyway, because the next person to read "the aggregate makes
evaluation O(1)" beside "`nix-eval-jobs` makes evaluation parallel" will assume
they compose. They do not.

## Method, so it can be repeated

```sh
# from the worktree root, with the debug binary built
start=$(date +%s%N)
./target/debug/xi build --all -n --offline "path:$PWD" > out.txt 2>&1
end=$(date +%s%N)
echo $(( (end - start) / 1000000 ))   # elapsed ms

grep -c '\.drv$' out.txt              # the denominator
```

One sample per state. Two samples of the same state agreeing within 6% is the
only repeatability evidence here, and it is thin: treat the twenty minutes as an
order of magnitude, not a benchmark.
