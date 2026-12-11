# THROWAWAY SPIKE (bead xi-20jo.1.3). Not lab fixture. Answers exactly two
# questions and is meant to be deleted:
#   1. does `nix copy --to s3://` / `--from` round-trip against services.rustfs?
#   2. does the Type=notify / TimeoutStartSec=30s unit it generates reach active?
#
# Run: nix-build ./vm-test.nix   (real nix, not the devshell `nix` alias)
let
  pkgs = import (import ./nixpkgs-channel.nix) { };

  accessKey = "xispikeaccesskey";
  secretKey = "xispikesecretkey";
  bucket = "xi-lab";
  port = 9000;

  # In the real lab this is a committed fixture file; a store path is the same
  # thing for the question under test.
  envFile = pkgs.writeText "rustfs.env" ''
    RUSTFS_ACCESS_KEY=${accessKey}
    RUSTFS_SECRET_KEY=${secretKey}
  '';
in
pkgs.testers.runNixOSTest {
  name = "spike-rustfs-nix-copy";

  nodes.machine = {
    services.rustfs = {
      enable = true;
      environmentFile = "${envFile}";
    };

    environment.systemPackages = [ pkgs.awscli2 ];

    nix.settings = {
      experimental-features = [
        "nix-command"
        "flakes"
      ];
      # The spike tests the S3 API surface, not signing: an unsigned path pulled
      # back from the cache would otherwise be refused by the daemon.
      require-sigs = false;
    };

    virtualisation = {
      memorySize = 3072;
      diskSize = 8192;
      cores = 2;
    };
  };

  testScript = ''
    s3url = "s3://${bucket}?endpoint=http://127.0.0.1:${toString port}&region=us-east-1"
    creds = (
      "AWS_ACCESS_KEY_ID=${accessKey} "
      "AWS_SECRET_ACCESS_KEY=${secretKey} "
      "AWS_DEFAULT_REGION=us-east-1 "
      "AWS_REGION=us-east-1 "
    )
    aws = creds + "aws --endpoint-url http://127.0.0.1:${toString port} "

    start_all()

    # Question 2: a server that does not sd_notify fails this at 30s even though
    # the socket works, so record both facts separately.
    with subtest("rustfs.service reaches active (Type=notify, TimeoutStartSec=30s)"):
        try:
            machine.wait_for_unit("rustfs.service", timeout=120)
            print("UNIT_ACTIVE=yes")
        except Exception as e:
            print("UNIT_ACTIVE=no")
            print(machine.execute("systemctl status rustfs.service")[1])
            print(machine.execute("journalctl -u rustfs.service --no-pager")[1])
            raise e
        machine.wait_for_open_port(${toString port})

    with subtest("bucket create"):
        print(machine.succeed(aws + "s3api create-bucket --bucket ${bucket}"))

    with subtest("nix copy --to s3://"):
        machine.succeed("echo xi-spike-payload > /tmp/payload.txt")
        path = machine.succeed("nix-store --add /tmp/payload.txt").strip()
        print("PATH=" + path)
        print(machine.succeed(f"{creds} nix copy --to '{s3url}' {path} 2>&1"))
        print(machine.succeed(aws + "s3 ls --recursive s3://${bucket}"))

    with subtest("nix copy --from s3:// after dropping the path"):
        machine.succeed(f"nix-store --delete {path}")
        machine.fail(f"test -e {path}")
        print(machine.succeed(f"{creds} nix copy --from '{s3url}' {path} 2>&1"))
        machine.succeed(f"test -e {path}")
        machine.succeed(f"grep -q xi-spike-payload {path}")
        print("ROUND_TRIP=yes")
  '';
}
