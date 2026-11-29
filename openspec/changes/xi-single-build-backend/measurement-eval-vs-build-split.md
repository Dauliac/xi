# Measurement: the evaluation / realisation split

Tasks 0.1 and 0.2. This is the input phase 3's decision rule consumes, and the
rule is stated there rather than here: "if evaluation is a small fraction of
total wall-clock in both states, do **not** reintroduce `nix-eval-jobs`".

## What was measured, and the denominator

Task 0.2 exists because a split measured on a three-output flake does not
generalise, and a number without its denominator gets quoted as if it did. So:

| Fact | Value |
| ---- | ----- |
| Flake | xi's own, at `impl/xi-single-build-backend` |
| Working tree | **dirty** (4 files from unrelated in-flight efforts) |
| Derivations the aggregate would realise | **4,559** |
| Nix | 2.34.7, not Lix |
| Cores | 14 |
| Invocation | `xi build --all -n --offline path:<repo>` |
| xi binary | debug build (the timing measured is nix's, not xi's) |

4,559 is the full closure the aggregate pulls in, not the count of xi's own
output attributes. That is the right number for this question, because it is
what one `xi ci` has to realise.

## The numbers

Two consecutive, identical eval-only passes. `-n` evaluates and queries and
realises nothing, so this is the evaluation half on its own.

| Run | Elapsed | Exit |
| --- | ------- | ---- |
| first | **1,134,074 ms** (18m 54s) | 0 |
| second, immediately after | **1,197,249 ms** (19m 57s) | 0 |

The second run is **not faster**. It is 5.6% slower, which is noise on one
sample, but it is emphatically not the order-of-magnitude drop an effective
evaluation cache would produce.

## What that means, stated carefully

**Evaluation of this flake costs about twenty minutes and repeating it saves
nothing.** On a dirty tree there is no evaluation cache benefit, and a dirty
tree is the normal state of a working checkout. So a developer running `xi ci`
twice pays it twice.

For the warm case the rule asks about, the consequence is arithmetic rather than
measured: when every output is already realised, realisation approaches a store
query and total wall-clock approaches evaluation. **In the warm case evaluation
does not merely dominate, it is very nearly all of it.** That is phase 3's
trigger condition, so phase 3 is live rather than a formality.

## What this does NOT measure, and why each matters

Stated plainly, because the gaps change what phase 3 may conclude.

- **The cold realisation total.** Realising 4,559 derivations, including Rust
  builds, VM tests and docs, is hours. It was not run. So the "evaluation as a
  fraction of a cold total" half of the rule is unanswered, and the honest
  reading is that evaluation is probably a small fraction of a cold run and
  nearly the whole of a warm one. The rule's two branches therefore disagree,
  and 3.2 has to say which state it is deciding for.
- **A clean tree.** Both runs were dirty, which is exactly the state that defeats
  nix's flake evaluation cache. A clean checkout at a committed revision may
  cache and be dramatically faster, and that is the single most useful number
  still missing. It is a cheap measurement and it belongs to 3.1.
- **Lix.** Nix 2.34.7 only. Lix and Nix have already disagreed twice inside this
  change, over lock-file writing and over `raw_msg` on aggregate build failures.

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

Task 3.1 asks for the split to be re-measured against phase 2's shape, which is
this document. Task 3.3's precondition is satisfied on the warm case. Neither
means `nix-eval-jobs` wins, and the measurement above is not evidence that it
does.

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
