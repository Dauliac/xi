let
  nixpkgs = import ./nixpkgs-channel.nix;
  pkgs = import nixpkgs { };
  modRel = "/nixos/modules/services/web-servers/rustfs.nix";
in
{
  nixpkgsVersion = pkgs.lib.version;
  rustfs = pkgs.rustfs.version;
  garage = pkgs.garage.version;
  awscli2 = pkgs.awscli2.version;
  nix = pkgs.nix.version;
  rustfsModule = builtins.pathExists (nixpkgs + modRel);
}
