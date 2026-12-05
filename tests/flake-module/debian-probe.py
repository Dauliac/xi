# Probe, not an assertion. Establishes what a `kind = "distro"` guest
# actually has before anything is written against it, because the deploy
# bugs worth testing here (bead xi-q8ba) are about a host where NO Nix
# module activation has run, and that only means something if the guest
# really is bare.
#
# Every line uses `execute` rather than `succeed`: a probe that fails the
# build on its first surprise tells you one fact instead of all of them.
#
# Round 1 established: Debian 13 trixie, script runs as root, /var/lib/xi
# and /etc/xi both absent, /var/lib is root-owned 0755, the host store is
# mounted read-only at /nix/.ro-store over 9p, and neither nix nor xi is
# on PATH. Round 2 below asks what an end-to-end `xi system switch`
# additionally needs: a usable nix, a writable store, and a non-root user
# with a home.

vm.wait_for_unit("multi-user.target")


def report(label, cmd):
    status, out = vm.execute(cmd)
    print(f"PROBE {label}: exit={status} out={out.strip()[:300]}")


# Is the store writable, or only the 9p read-only mount?
report("store mounts", "mount | grep -E '/nix' || echo NONE")
report("store writable", "touch /nix/store/.probe 2>&1 && echo WRITABLE || echo READONLY")

# Is there a nix anywhere in the mounted store we could put on PATH?
report("nix in store", "ls -d /nix/store/*-nix-2*/bin/nix 2>/dev/null | head -2 || echo ABSENT")
report("xi in store", "ls -d /nix/store/*-xi-*/bin/xi 2>/dev/null | head -2 || echo ABSENT")

# Does a shared dir arrive where config.nix asks for it?
report("opt xi", "ls /opt/xi/bin 2>&1 | head -3 || echo ABSENT")
report("opt nix", "ls /opt/nix/bin 2>&1 | head -3 || echo ABSENT")

# A non-root user is the whole point of xi-q8ba: xi refuses to run as
# root and then mkdirs under /var/lib as the invoking user.
report("make a user", "useradd -m -s /bin/bash tester 2>&1 | head -2; id tester")
report("tester can mkdir under var lib", "su tester -c 'mkdir /var/lib/xi' 2>&1 | head -2")
report("var lib xi after that", "ls -ld /var/lib/xi 2>&1")

# Does nix actually run in here, single-user, no daemon?
report(
    "nix runs",
    "NIX=$(ls -d /nix/store/*-nix-2*/bin/nix 2>/dev/null | head -1); "
    "test -n \"$NIX\" && $NIX --version 2>&1 | head -1 || echo NO_NIX",
)
report("nix daemon unit", "systemctl is-active nix-daemon 2>&1 | head -1")
