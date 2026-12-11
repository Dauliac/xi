# CASE m06  -  the same typo as m01, but inside a REAL nixosSystem.
# This is the realistic form: the error arrives after nixpkgs' full module
# tree has been merged, so the trace is enormous and the one useful line is
# buried. Compare the m01 trace (tiny) against this one (huge)  -  same bug.
{ nixpkgs, system, ... }:
(nixpkgs.lib.nixosSystem {
  inherit system;
  modules = [
    {
      _file = "modules/hosts/alpha.nix";
      boot.loader.grub.enable = false;
      fileSystems."/" = {
        device = "/dev/disk/by-label/nixos";
        fsType = "ext4";
      };
      system.stateVersion = "25.05";

      # The typo: `enabled` instead of `enable`.
      services.openssh.enabled = true;
    }
  ];
}).config.system.build.toplevel.drvPath
