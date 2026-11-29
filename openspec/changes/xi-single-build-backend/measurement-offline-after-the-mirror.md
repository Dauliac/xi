# Measurement: `--offline` after the mirror replaced devour-flake

Task 1.3 of `xi-single-build-backend`, which asks for the before and the
after rather than an assurance.

## Method

Nix 2.34.7, not Lix. That matters: the design's mirror measurements were
taken on Lix 2.95.2, so this is the first evidence the generated mirror
works on the other implementation.

A probe flake with two leaf derivations and **no inputs**, built from
`~/.cache` so it sits outside any git work tree:

```nix
packages.x86_64-linux = { alpha = mk "alpha"; beta = mk "beta"; };
```

Driven through the real entry point rather than a hand-written `nix`
invocation, so the thing measured is the code path and not an
approximation of it:

```
xi build --all --backend devour-flake --offline path:$HOME/.cache/.../target
```

`--backend devour-flake` is needed only because this machine's config
carries `ci_backend = "nix-fast-build"`, which is `xi-6jes`: a plain
`xi build --all` printed `Using nix-fast-build backend` and then
`Failed to run nix-fast-build (is it installed?)`. The bug reproduced
on the way to this measurement; task 2.7 deletes the flag the workaround
uses.

## Before

Not re-run, and the reason is that it cannot be: the code is gone. The
claim is read off the deleted lines rather than measured, and it is
stated that way on purpose.

`build_all_for_flake_ref` opened with

```rust
let devour_installable =
  format!("github:srid/devour-flake/{DEVOUR_FLAKE_REV}#default");
```

so the first thing the submission named was a GitHub flake reference.
On a store that does not already hold it, `--offline` forbids the fetch
and the build cannot start. The flag was documented in
`docs/guides/develop/ci.md` the whole time.

## After

Two runs, the second the one that counts.

1. Both probe outputs already realised. Exit 0, build stage reached, no
   fetch attempted.
2. The probe's two derivations renamed (`gamma`, `delta`) and its
   `flake.lock` deleted, so nothing was cached and the lock had to be
   written from scratch. Still offline:

```
> Building all outputs through the flake mirror
> flake.lock not found in .../target, running nix flake lock
> flake.lock created successfully
these 3 derivations will be built:
  /nix/store/54adhbk94d1czqdsc07f517a0n56h93m-gamma.drv
  /nix/store/fa2xv3jx1afvk4fl23w7yj3gy4yhyljd-delta.drv
  /nix/store/47p0nw2kr8n0yxlb6rn1rd7i4xzln20y-flake-mirror.drv
```

Three derivations: one per leaf, plus the aggregate. That is the shape
`design.md` predicted under "The aggregate is permanent, not
scaffolding", confirmed here on a second Nix implementation.

## What this does not show

The packaged arm. `Mirror::prepare` resolved through materialisation
into `$XDG_CACHE_HOME`, because nothing sets `XI_FLAKE_MIRROR` yet:
`modules/` and `nix/` contain no reference to it. A Nix-built xi
therefore still materialises rather than reading a store path, which is
the remaining half of task 1.1 and is tracked there.

One incidental finding, recorded because it contradicts a design claim
on the other implementation. `design.md` states that `inputs.flake = { }`
makes nix write no lock. On Nix 2.34.7, asking it to lock the mirror
directly fails with `cannot find flake 'flake:flake' in the flake
registries`. It does not matter on the real path, where the input is
always supplied by `--override-input` before anything locks, and the
mirror directory is never the target of `ensure_flake_locked`. It would
matter to anyone who tries to lock the mirror on its own.
