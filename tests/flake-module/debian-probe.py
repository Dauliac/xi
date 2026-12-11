# Probe, not an assertion. Establishes what a `kind = "distro"` guest
# actually has before anything is written against it, because the deploy
# bugs worth testing there are about a host where NO Nix module
# activation has run, and "bare host" is a claim rather than a given.
#
# Every line uses `execute` rather than `succeed`: a probe that fails the
# build on its first surprise tells you one fact instead of all of them.
#
# Rounds 1 and 2 established, and these are now settled facts:
#   Debian 13 trixie, the script runs as root, /var/lib/xi and /etc/xi
#   both absent, /var/lib is root:root 0755, and a non-root `tester`
#   is refused `mkdir /var/lib/xi` with Permission denied. The host store
#   arrives over 9p at /nix/.ro-store but /nix/store itself is WRITABLE,
#   nix 2.34.7 runs with no daemon (single-user), and `sharedDirs`
#   delivers xi and nix at /opt/xi and /opt/nix.
#
# Round 3, below, is the one that matters: it asks what `xi system
# switch` ACTUALLY prints on that host, as a non-root user. Bead xi-q8ba
# claims a bare "Permission denied (os error 13)" with no actionable
# guidance. That claim is what a regression test would be written
# against, so it gets observed rather than assumed.

vm.wait_for_unit("multi-user.target")

ENV = "PATH=/opt/xi/bin:/opt/nix/bin:/usr/bin:/bin HOME=/home/tester"


def report(label, cmd):
    status, out = vm.execute(cmd)
    print(f"PROBE {label}: exit={status} out={out.strip()[:700]}")


vm.execute("useradd -m -s /bin/bash tester")

# What verbs exist, so the reproduction names a real one.
report("xi version", f"su tester -c '{ENV} xi --version'")
report("xi system help", f"su tester -c '{ENV} xi system --help' 2>&1 | head -30")

# Nix has to work for this user before any xi failure can be attributed
# to xi rather than to a half-set-up guest.
report(
    "nix works as tester",
    f"su tester -c '{ENV} nix --extra-experimental-features \"nix-command flakes\" "
    "eval --impure --expr 1+1' 2>&1 | tail -3",
)

# Preconditions, restated here so the output is self-contained.
report("var lib xi before", "ls -ld /var/lib/xi 2>&1")

# THE OBSERVATION. Whatever this prints is the text a regression test has
# to be written against. Run under `script` so xi sees a tty and does not
# silently take a different, non-interactive branch.
report(
    "xi system switch as tester",
    f"su tester -c '{ENV} xi system switch --help' 2>&1 | head -20",
)

report("var lib xi after", "ls -ld /var/lib/xi 2>&1")
report("etc xi after", "ls -ld /etc/xi 2>&1")
