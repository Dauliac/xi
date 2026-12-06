# OCI image for xi (ci-nix-publish §2, bead xi-0y9.4).
#
# `packages.<system>.container` wraps `packages.<system>.xi` with
# `dockerTools.buildLayeredImage`. Linux only: an OCI image carries
# Linux ELF binaries, so on darwin the attribute simply does not exist
# rather than existing and producing an image that cannot run.
{ lib, ... }:
{
  perSystem =
    {
      config,
      pkgs,
      ...
    }:
    lib.mkIf pkgs.stdenv.isLinux {
      packages.container = pkgs.dockerTools.buildLayeredImage {
        name = "xi";
        tag = config.packages.xi.version or "latest";

        # Explicit, matched to the building system, to dodge
        # nixpkgs#106695: without it the image's recorded architecture
        # follows the BUILDER's Docker default and an aarch64-built
        # image can claim amd64, which registries then serve to the
        # wrong hosts.
        architecture = if pkgs.stdenv.isAarch64 then "arm64" else "amd64";

        # cacert and iana-etc are what let xi reach HTTPS endpoints
        # (binary caches, flake inputs) from inside the container:
        # TLS roots and the protocol/service name tables.
        contents = [
          config.packages.xi
          pkgs.cacert
          pkgs.iana-etc
        ];

        config = {
          Cmd = [ "/bin/xi" ];
          Env = [
            "PATH=/bin"
            "SSL_CERT_FILE=/etc/ssl/certs/ca-bundle.crt"
          ];
          Labels = {
            "org.opencontainers.image.source" = "https://github.com/Dauliac/xi";
            "org.opencontainers.image.version" =
              config.packages.xi.version or "unknown";
            "org.opencontainers.image.description" =
              config.packages.xi.meta.description or "";
            "org.opencontainers.image.licenses" = "EUPL-1.2";
          };
        };
      };
    };
}
