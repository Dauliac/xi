#! /usr/bin/env -S just --justfile

# Recipes to check correctness
check: cargo-check clippy-check fmt-check taplo-check deno-check
cargo-check:
    RUSTFLAGS="-Dwarnings" cargo check

# Release profile (so cfg(debug_assertions)-gated code compiles the same
# branches CI sees) and --deny warnings (so findings fail the gate instead
# of just printing), same as CI. Do NOT add --all-targets: the workspace
# does not currently pass clippy on its test code at --release, and the
# flake check doesn't ask for it either.
# Mirrors nix/checks.nix's xi-clippy check.
clippy-check:
    cargo clippy --release --locked --workspace -- --deny warnings

fmt-check:
    cargo fmt --check

taplo-check:
    taplo fmt --check

deno-check:
    deno fmt --check

# Automatic fixup recipes
fix: cargo-fix clippy-fix fmt-fix taplo-fmt deno-fmt
cargo-fix:
    cargo fix --allow-dirty

clippy-fix:
    cargo clippy --fix --allow-dirty -- -W clippy::pedantic -W clippy::correctness -W clippy::suspicious -W clippy::cargo

fmt-fix:
    cargo fmt

taplo-fmt:
    taplo fmt

deno-fmt:
    deno fmt .

test:
    cargo nextest run

# Measure CIEDE2000 separation between the palette's hues, normally and
# under simulated deuteranopia, protanopia and tritanopia. With no
# arguments it reads design-system/primitive/src/palette.rs and reports
# both schemes at all three tiers, which is how the figures in
# openspec/changes/xi-ui-design-system-layers/measurement-*.md are
# reproduced. Pass colours (`red=FF6B6B cyan=@37`) to measure a candidate
# that is not in the palette yet.
#
# Deliberately NOT in `check`: it needs python3, which the devShell does
# not ship, and it is a report rather than a gate (the incumbent palette
# has collisions it has always had, filed as beads). The gate that does
# run is design-system/semantic/tests/bdd_hue_separation.rs, which pins
# this tool's inputs so a repaint cannot land without a re-measurement.
measure-hues *ARGS:
    python3 scripts/measure_hue_separation.py {{ ARGS }}

# Regenerate .github/workflows/*.yml from the Nix definitions in
# nix/github-actions.nix. Run after editing that module; commit the
# resulting YAML. Each generated file has a "Do not edit directly" banner.
workflows-sync:
    #!/usr/bin/env bash
    set -euo pipefail
    out=$(nix build --no-link --print-out-paths .#legacyPackages.x86_64-linux.github-workflows)
    for f in "$out"/*.yml; do
      install -m 0644 "$f" ".github/workflows/$(basename "$f")"
    done
    echo "Synced $(ls "$out"/*.yml | wc -l) workflow(s) into .github/workflows/"
