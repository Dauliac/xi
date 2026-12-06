# The bare-host bootstrap (xi-git-one-seam GS-005, task 11.1): a Debian
# guest with no git anywhere, where the adopt must obtain one from the
# nix store - after nix is usable, before the clone that needs it - and
# root it (GS-006) so the clone exists afterwards.
#
# What is UNDER TEST is `ensure_git_available` on the live adopt path:
# resolution misses (no git on PATH, no XI_TOOL_PATH because the test
# invokes the raw binary inside the wrapper package, no XI_GIT_BIN),
# so the adopt substitutes a store path, roots it, and clones with the
# obtained git.
#
# What is SCAFFOLDING: /opt/git creates the fixture repo (never on the
# tested invocation's PATH); /opt/reg's registration is loaded so the
# guest's storeless nix considers the shared closure valid, making the
# obtain's `nix copy` a no-op - `.sandboxed` has no network, so the
# STAMPED path cannot be substituted here, and XI_OBTAIN_GIT_PATH points
# the obtain at the registered gitMinimal instead. The override carries
# the same trust as the XI_GIT_BIN rung, so this bypasses only the
# stamp CONSTANT, not the obtain/root/thread machinery.
#
# The deploy is expected to FAIL after the adopt (a 9p-read-only store
# cannot build), so the assertions are on what GS-005 promises: the
# clone exists and the git root link survives.

vm.wait_for_unit("multi-user.target")

GIT = "/opt/git/bin/git"
# /opt/xi is finalPackage: the MODULE wrapper, whose bin/xi script
# exports XI_TOOL_PATH (gitMinimal included) before exec'ing the inner
# flake package. Invoking it would hand the adopt a declared git - the
# already-covered scenario, not this one. Extract the inner package's
# xi from the wrapper script instead; strict (succeed), so a layout
# change fails the test rather than silently testing the wrong rung.
raw_xi = vm.succeed(
    "grep -oE '/nix/store/[a-zA-Z0-9._+-]+/bin/xi' /opt/xi/bin/xi | tail -1"
).strip()
print(f"BARE raw xi: {raw_xi!r}")
assert raw_xi and raw_xi != "/opt/xi/bin/xi", "no inner xi found in the wrapper"

# Make the shared closure valid to the guest's nix, then resolve the
# gitMinimal path the obtain will be pointed at.
vm.succeed("PATH=/opt/nix/bin:$PATH nix-store --load-db < /opt/reg/registration")
obtain_path = vm.succeed("grep git-minimal /opt/reg/store-paths").strip()
print(f"BARE obtain path: {obtain_path}")

# Fixture repo to adopt, built with the scaffolding git.
vm.succeed(
    "mkdir -p /srv/cfg && cd /srv/cfg"
    f" && {GIT} init -q -b main"
    f" && {GIT} config user.email t@example.com && {GIT} config user.name T"
    " && printf '{ outputs = _: { }; }' > flake.nix"
    f" && {GIT} add -A && {GIT} -c commit.gpgsign=false commit -q -m fixture"
)

# The invocation under test: nix on PATH, NO git anywhere on it.
ENV = (
    "PATH=/opt/nix/bin:/usr/bin:/bin"
    " HOME=/root"
    f" XI_OBTAIN_GIT_PATH={obtain_path}"
    ' NIX_CONFIG="experimental-features = nix-command flakes"'
)
vm.succeed("! command -v git")
status, out = vm.execute(
    f"{ENV} {raw_xi} deploy --scope system --mechanism system-manager"
    " --adopt /srv/cfg > /tmp/bare 2>&1; cat /tmp/bare"
)
print(f"BARE deploy exit={status}")
print(f"BARE deploy out={out.strip()[:1200]!r}")

# GS-005's promise: the clone exists ...
vm.succeed("test -e /var/lib/xi/sources/.git || test -f /var/lib/xi/sources/HEAD")
# ... made with the obtained git, whose root (GS-006) survives.
root_link = vm.succeed(
    "find /var/lib/xi /etc/xi -name git-root 2>/dev/null | head -1"
).strip()
print(f"BARE git root: {root_link}")
assert root_link, "the obtained git left no git-root link"
vm.succeed(f"test -x {root_link}/bin/git")
