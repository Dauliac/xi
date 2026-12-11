# Reproduction attempt for bead xi-q8ba, on the only host shape where it
# is reachable: a bare non-NixOS machine where no Nix module activation
# has ever run, so /var/lib/xi does not exist and the invoking user
# cannot create it.
#
# STATUS: NOT YET A VALID REPRODUCTION. Read this before trusting it.
#
# The first attempt asserted "either the sources directory exists or the
# error names a remedy", drove `xi deploy ... --adopt /srv/cfg`, and
# fired. But it fired for the WRONG REASON: Debian's image ships no git,
# so /srv/cfg was never created, and the deploy exited 1 printing
# NOTHING. `bare_errno` was False, meaning the Permission denied this
# bead is about was never reached. An assertion satisfied by an unrelated
# silent failure is worse than no assertion, so this file is now a
# DIAGNOSTIC that reports every candidate invocation instead of asserting
# one.
#
# Two things it is trying to establish:
#   1. Which invocation actually reaches create_private_dir at
#      crates/xi-core/src/sources/switch.rs:920 under Scope::System.
#      `--adopt` may not be required at all.
#   2. Why the earlier run printed nothing. Empty output from a non-zero
#      exit is itself suspicious: xi may be writing to a tty it does not
#      have under `su -c`, or exiting before its reporter installs.

vm.wait_for_unit("multi-user.target")

ENV = "PATH=/opt/xi/bin:/opt/nix/bin:/usr/bin:/bin HOME=/home/tester"
FEAT = 'NIX_CONFIG="experimental-features = nix-command flakes"'

vm.succeed("useradd -m -s /bin/bash tester")

# Preconditions, restated so the transcript is self-contained.
for path in ("/var/lib/xi", "/etc/xi"):
    status, out = vm.execute(f"ls -ld {path} 2>&1")
    print(f"PRE {path}: exit={status} {out.strip()[:120]}")
status, out = vm.execute("su tester -c 'mkdir /var/lib/xi' 2>&1")
print(f"PRE tester mkdir: exit={status} {out.strip()[:160]}")

# Is the empty output a `su` artefact or an xi one? Compare the same
# trivial command three ways.
for label, cmd in (
    ("root direct", f"{ENV} xi --version 2>&1"),
    ("su tester", f"su tester -c '{ENV} xi --version' 2>&1"),
    ("su tester, redirected", f"su tester -c '{ENV} xi --version > /tmp/v 2>&1'; cat /tmp/v"),
):
    status, out = vm.execute(cmd)
    print(f"ECHO {label}: exit={status} out={out.strip()[:120]!r}")

# Candidate invocations. Each one reports rather than asserts, so a
# single early failure does not hide the rest.
CANDIDATES = (
    ("deploy scope system", "xi deploy --scope system --mechanism system-manager"),
    ("deploy dry", "xi deploy --scope system --mechanism system-manager -n"),
    ("deploy adopt cwd", "cd /home/tester && xi deploy --scope system --mechanism system-manager --adopt ."),
    ("system sources help", "xi system sources --help"),
    ("system status", "xi system status"),
    ("system build", "xi system build"),
)

for label, cmd in CANDIDATES:
    status, out = vm.execute(f"su tester -c '{ENV} {FEAT} {cmd} > /tmp/o 2>&1'; cat /tmp/o")
    body = out.strip()
    lowered = body.lower()
    flags = []
    if "os error 13" in lowered or "permission denied" in lowered:
        flags.append("BARE_ERRNO")
    if "/var/lib/xi" in body:
        flags.append("NAMES_PATH")
    if not body:
        flags.append("NO_OUTPUT")
    print(f"TRY {label}: exit={status} flags={flags or ['-']}")
    print(f"    out={body[:500]!r}")
    print(f"    var_lib_xi_now={vm.execute('test -d /var/lib/xi')[0] == 0}")
