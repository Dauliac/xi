# Measurement: what `nix flake check` actually does, and what the activity stream actually carries

Run 2026-11-22 against the runtime this repository is developed on:

```
nix (Lix, like Nix) 2.95.2
System type: x86_64-linux
max-jobs = 2      (14 cores available)
keep-going = false
sandbox = true
```

Four questions were put to the runtime rather than to memory. Two of them
overturned claims already published in the design artifact, and one of those was
a claim this file's author made up.

## Summary

| Question                                             | Answer                                                                                       | How                                           |
| ---------------------------------------------------- | -------------------------------------------------------------------------------------------- | --------------------------------------------- |
| Does `nix flake check` validate output types?        | **Yes**, for 6 categories plus 2 deep-eval categories                                        | runtime help text, plus a probe and a control |
| Does it validate the categories xi cares most about? | **No.** home-manager, darwin, formatter, lib, deploy and disko all pass with garbage in them | probe, EXIT=0 on 8 wrong-typed outputs        |
| Does it build its checks in parallel?                | **Yes**, one submission, bounded by `max-jobs`                                               | 4 concurrent `actBuild` measured              |
| Does the event stream carry a build hierarchy?       | **No.** It is flat. 1 nested event in 162                                                    | 43 committed captures plus 2 live runs        |

## 1. The evaluation checks are real, and the list is short

Lix 2.95.2's own `nix flake check --help` documents an "Evaluation checks"
section. Quoted from the runtime:

> The following flake output attributes must be derivations:
> `checks.system.name`, `defaultPackage.system`, `devShell.system`,
> `devShells.system.name`,
> `nixosConfigurations.name.config.system.build.toplevel`,
> `packages.system.name`

Plus "must be app definitions" (`apps.system.name`, `defaultApp.system`), "must
be template definitions" (`defaultTemplate`, `templates.name`), "must be Nixpkgs
overlays" (`overlay`, `overlays.name`), "must be NixOS modules" (`nixosModule`,
`nixosModules.name`), "must be bundlers" (`bundlers.name`, `defaultBundler`),
and in addition `hydraJobs` is evaluated like `hydra-eval-jobs` and
`legacyPackages.system` like `nix-env --query
--available`.

Its only two options are `--all-systems` and `--no-build`.

Note the spellings: Lix still lists the deprecated singular forms
(`defaultPackage`, `devShell`, `overlay`, `nixosModule`, `defaultApp`,
`defaultTemplate`, `defaultBundler`). Upstream Nix master has moved on and added
helpers this version does not have, including `checkHydraJobs`, so a claim about
"nix flake check" that is read off Nix master does not necessarily hold here.

Upstream reference for comparison:
<https://nix.dev/manual/nix/2.32/command-ref/new-cli/nix3-flake-check>

## 2. The categories xi exists to manage are NOT validated

This is the finding worth keeping, and it is the one that vindicates the
operator's instinct even though their literal claim was wrong.

A probe flake whose every output is an integer where a derivation, module or
configuration belongs:

```nix
{
  outputs = { self }: {
    homeConfigurations.alice     = 42;
    darwinConfigurations.laptop  = 42;
    homeManagerModules.default   = 42;
    darwinModules.default        = 42;
    formatter.x86_64-linux       = 42;
    lib                          = 42;
    deploy                       = 42;
    diskoConfigurations.disk     = 42;
  };
}
```

`nix flake check` on it: **EXIT=0**. All eight pass.

The warnings sort them into three tiers, which is more interesting than a pass
or fail:

| Tier                  | Behaviour                                          | Members in this probe                                                             |
| --------------------- | -------------------------------------------------- | --------------------------------------------------------------------------------- |
| Validated             | type-checked, fails on mismatch                    | none of the above                                                                 |
| Known but unvalidated | no warning, no check                               | `homeConfigurations`, `darwinConfigurations`, `darwinModules`, `formatter`, `lib` |
| Unknown               | `warning: unknown flake output '<name>'`, no check | `homeManagerModules`, `deploy`, `diskoConfigurations`                             |

The middle tier is the dangerous one: Nix recognises the name, says nothing, and
checks nothing.

### The control, without which the above proves nothing

A sibling flake with a wrong type in a category Lix _does_ validate:

```nix
{ outputs = { self }: { packages.x86_64-linux.bad = 42; }; }
```

`nix flake check` on it fails:

```
checking flake output 'packages'...
checking derivation packages.x86_64-linux.bad...
error:
       … while checking flake output 'packages'
```

So validation is real, and its absence in the eight probed categories is also
real.

### Why this matters for xi specifically

`crates/xi-core/src/flake_output.rs` enumerates 19 output categories. Measured
against Lix's list, `nix flake check` validates roughly 8 of them and ignores
`Formatter`, `HomeConfigurations`, `HomeModules`, `DarwinModules`,
`DarwinConfigurations`, `SystemConfigs`, `Lib`, `Deploy`, `ColmenaHive` and
`DiskoConfigurations`.

For a tool whose subject is home-manager, darwin and system-manager
configurations, `nix flake check` validates none of the three. That is the gap
`xi ci`'s own steps already fill, and it explains why they exist: the "Eval all
systems" and "Lib eval" steps are not duplicating flake check, they are covering
what flake check declines to look at.

## 3. Checks ARE built in parallel, bounded by `max-jobs`

Probe: a flake with four checks, each a derivation that spins in shell
arithmetic for a couple of seconds, with no inputs so nothing is fetched. The
sandbox provides a POSIX shell but no coreutils, so the delay is an arithmetic
loop rather than `sleep`, which is worth recording because a first attempt used
`sleep` and the builder reported `sh: sleep: not found`.

```
nix flake check path:./probe --max-jobs 4 --log-format internal-json
```

Measured from the stream, counting `actBuild` (type 105) start and stop events:

```
PEAK CONCURRENT actBuild = 4

  start id=...139 open=1  probe-c.drv
  start id=...140 open=2  probe-a.drv
  start id=...141 open=3  probe-b.drv
  start id=...142 open=4  probe-d.drv
  stop  id=...142 open=3
  stop  id=...141 open=2
  stop  id=...140 open=1
  stop  id=...139 open=0
```

All four opened before any closed, under a single `actRealise` and a single
`actBuilds` aggregate. That is one submission to the builder, not one per check.
Total wall clock was 5s for four builds that each spin for roughly that long.

**The default makes it look serial.** `max-jobs` is `2` on this machine against
14 cores, so a stock `nix flake check` here runs two checks at a time whatever
the command submits. An operator concluding "flake check is not parallel" from
observation is reading the `max-jobs` default, not the command.

`nix build` with four installables behaves identically: peak concurrent
`actBuild` = 4 under the same single `actRealise` and `actBuilds`. So the two
surfaces are already the same shape on the wire, which is the premise the
shared-pipeline design rests on.

## 4. The activity stream is FLAT, and the design artifact said otherwise

This overturns a diagram, and the diagram was invented rather than measured.

Nix's internal-json carries a `parent` field on every activity start, and the
published architecture page drew the tree as
`actRealise -> actBuilds -> actBuild x N` nesting by that field. Measured, it is
almost never populated.

Across the 43 captures committed under
`crates/xi-nixlog/tests/corpus/*/internal.jsonl`:

```
corpus captures: 43
total start events: 162   with a non-zero parent: 1
captures that contain any nesting:
   s02-substitute-remote      1/8 nested
```

**One nested event in 162.** And in both live runs above, the only non-zero
parent was `actFileTransfer` under `actQueryPathInfo`, 4 of 24 start events, all
of them narinfo fetches. `actRealise`, `actBuilds`, `actCopyPaths` and every
`actBuild` reported `parent = 0`.

### The code was already right; the drawing was wrong

`crates/xi-nixlog/src/graph_view.rs:69` projects with `graph.in_stream_order()`,
filters by kind, and never walks a parent or child edge. Its doc describes
folding settled rows away and capping the remainder, and it talks about
`max-jobs` bounding the running rows and nothing bounding the `actBuildWaiting`
queue behind them.

So what xi renders is a **bounded live list in stream order with a summary tally
and an explicit elision**, not a dependency tree. `DependencyGraph` is the
type's name, not a description of its shape.

### Consequence for the architecture

Any indentation in the rendered build view has to be **synthesised**, not read
off the wire. Two honest options:

1. Group by activity kind: treat `actBuilds` as the aggregate and `actBuild` as
   its leaves by type, which is a projection rule this repository can state and
   test.
2. Get the real dependency shape from the derivation graph with a separate
   query, because the log says what is happening and the drv graph says what
   depends on what. These are different questions and only the second has a tree
   in it.

`ActivityGraph`'s `orphans` map and `roots` list remain correct defensive
machinery, but they are not what produces the visual hierarchy, because the wire
does not carry one.

## 5. Evaluation is where the time goes, and it emits nothing

The activity types observed on `start` across both live runs:

```
0   actUnknown        8
101 actFileTransfer   4
102 actRealise        1
103 actCopyPaths      1
104 actBuilds         1
105 actBuild          4
109 actQueryPathInfo  4
```

No evaluation kind appears, because there is none. The `actUnknown` entries
carry the human strings `evaluating flake`, `checking flake output 'checks'`,
`checking derivation checks.x86_64-linux.a` and `running 4 flake checks`, so the
eval phase is visible as unstructured text only.

That confirms the earlier conclusion by measurement rather than inference: a
parallel evaluator adds **zero rows** to the build view. What it changes is how
long the view sits empty.

Supporting evidence that stock evaluation is serial:

- Upstream `CmdFlakeCheck` in `src/nix/flake.cc` has no threading in its
  evaluation loop; it iterates outputs and attributes sequentially and calls the
  builder once at the end.
  <https://github.com/NixOS/nix/blob/master/src/nix/flake.cc>
- `nix-fast-build` exists for exactly this and says so: "It leverages the output
  from `nix-eval-jobs` to evaluate flake attributes in parallel" and "As soon as
  attributes complete evaluation, `nix-fast-build` initiates their build, even
  if the overall evaluation is ongoing." Its default target is `.#checks`, which
  makes it a faster `nix flake check` rather than a different kind of tool.
  <https://github.com/Mic92/nix-fast-build>
- Parallel evaluation is a vendor feature elsewhere, not stock behaviour.
  Determinate reports `nix flake check --no-build --no-eval-cache` on hydra
  going from 20s to under 5.5s, a 3.7x speedup, described as a developer preview
  rolled out "per-operation basis over the coming weeks and months".
  Vendor-reported number, not reproduced here.
  <https://determinate.systems/blog/changelog-determinate-nix-3111/>

**Not verified:** whether Lix 2.95.2 has any multithreaded evaluation of its
own. Searching surfaced claims about in-progress Lix work but nothing traceable
to a Lix primary source, so it is recorded here as unknown rather than repeated.
Everything measured above is consistent with serial evaluation.

## Reproducing

The probe flakes lived in `report-flakecheck-probe/`, `report-schema-probe/` and
`report-schema-control/`, which `report*` in `.gitignore` excludes, and were
deleted after the run. Their full source is quoted above. The analysis was a
short script over the captured `internal-json`, counting concurrent `actBuild`
ids and non-zero `parent` fields.

One caveat on the probes: they use a shell arithmetic loop as a timer, so the
absolute durations depend on the machine. The concurrency conclusion does not,
because it is read from the ordering of start and stop events rather than from
elapsed time.
