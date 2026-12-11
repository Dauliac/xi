# Measurement: obtaining git from the store (tasks 1.1 to 1.5)

Measured 2026-12-06 on test/vm-distro-probe at fe442bd, host nix 2.34.7, network
to cache.nixos.org. Verdict first: design.md §2.2 option (a),
`nix copy --from https://cache.nixos.org <pinned path>`, works and is the
mechanism to stamp. The fallback (b) was not needed.

## 1.1 Does the copy work with defaults and no evaluation?

Yes. Into a pristine store root, with the substituter and trust key pinned to
the stock defaults so the host's enriched nix.conf could not help:

    nix copy --from https://cache.nixos.org \
      --to "local?root=$fresh" \
      --option substituters "https://cache.nixos.org" \
      --option trusted-public-keys \
        "cache.nixos.org-1:6NCHdD59X431o0gWypbMrAURkbJ16ZPMQFGspcDShjY=" \
      /nix/store/ipwndaag56mm8g8gn8j98z0jvn8x4mk1-git-2.52.0

Exit 0 in 17s, 84 store paths, `bin/git` present (4.6 MB), closure complete per
`nix path-info --store "local?root=$fresh" --recursive`. No evaluation happened:
the path was stamped beforehand from the pinned nixpkgs (one eval at release
time, zero at bootstrap time).

Honesty note: the host runs CppNix 2.34.7, not a freshly installed Lix. The
store root was pristine and the options were stock, so the protocol, signature
and trust behaviour are measured; what is not measured is Lix's own `nix copy`
CLI surface. The e2e-debian guest can close that gap now that a
`kind = "distro"` check actually boots (bead xi-laj7, fixed in fe442bd), and the
bare-host acceptance test (GS-005) should do so.

## 1.2 Stability across a nixpkgs bump

Two pins out of this repository's own flake.lock history:

| nixpkgs rev                    | git outPath (x86_64-linux) | substitutes today             |
| ------------------------------ | -------------------------- | ----------------------------- |
| 4533d929 (pin at tip, 2026-02) | `ipwndaag...-git-2.52.0`   | yes, fully copied             |
| b5aa0fbd (pin bumped 2026-06)  | `k3wl6cg7...-git-2.54.0`   | yes, narinfo + closure served |

The stamped path changes across a bump, and a roughly ten-month-old pinned path
still substitutes, so a stale xi release keeps working. cache.nixos.org retains
hydra-built paths; the risk left is hydra never having built the pinned rev,
which stamping from a channel-advanced rev (as the release pipeline does for
nixos-unstable) avoids.

## 1.3 One path per supported system

Three systems, not four: commit 2bf7e84 gated the list to `x86_64-linux`,
`aarch64-linux`, `aarch64-darwin` (x86_64-darwin support was removed in 4.4.0).
At pin 4533d929, both `git` and `gitMinimal` have a narinfo on cache.nixos.org
for all three.

## 1.4 Closure size

At pin 4533d929, x86_64-linux, measured off the cache without downloading
(`nix path-info -S` and summed `downloadSize`):

| package      | closure (NAR)    | paths | compressed download |
| ------------ | ---------------- | ----- | ------------------- |
| `git`        | 357 MB (341 MiB) | 84    | 88 MB               |
| `gitMinimal` | 155 MB (147 MiB) | 34    | 29 MB               |

`gitMinimal` is a third of the download and is what a bootstrap needs: the delta
in full `git` is perl, gui and send-email plumbing. One caveat before the seam
commits to it: `git verify-commit` on SSH signatures shells out to `ssh-keygen`
(gpg.ssh.program), which is not part of either git closure. xi-signed-sources'
adopt-time verification therefore needs ssh-keygen resolvable too; decide that
in section 2 rather than discovering it on a bare host.

## 1.5 Failures and incidents along the way

- Option (a) did not fail; (b) `nix build github:NixOS/nixpkgs/<rev>#git`
  remains the fallback and was not exercised beyond evaluation.
- The `github:` fetcher on this host failed with a corrupted libgit2 cache
  ("object not found", libgit2 error 9) for every system until the ref was
  spelled `tarball+https://github.com/NixOS/nixpkgs/
  archive/<rev>.tar.gz`.
  Bootstrap is unaffected (it copies a stamped path and never resolves a flake
  ref), but the release-time stamping step should prefer the tarball spelling
  for the same reason.
