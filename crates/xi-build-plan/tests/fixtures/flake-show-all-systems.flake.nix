{
  description = "shape probe for xi-build-plan's committed tree fixture";

  # No inputs on purpose: no nixpkgs, no lock, no fetch. One evaluation.
  outputs = { self }:
    let
      systems = [ "x86_64-linux" "aarch64-darwin" ];
      forAll = f: builtins.listToAttrs (map (s: { name = s; value = f s; }) systems);
      drv = system: name: derivation {
        inherit name system;
        builder = "/bin/sh";
        args = [ "-c" "echo hi > $out" ];
      };
      described = system: name: desc: derivation {
        inherit name system;
        builder = "/bin/sh";
        args = [ "-c" "echo hi > $out" ];
        meta.description = desc;
      };
    in {
      packages = forAll (s: {
        default = described s "xi-0.1.0" "the thing itself";
        docs = drv s "xi-docs";
      });
      devShells = forAll (s: { default = drv s "xi-shell"; });
      checks = forAll (s: {
        fmt = drv s "check-fmt";
        clippy = drv s "check-clippy";
      });
      formatter = forAll (s: drv s "treefmt");
      legacyPackages = forAll (s: { hello = drv s "hello"; });
      apps = forAll (s: { default = { type = "app"; program = "/bin/true"; }; });
      overlays.default = final: prev: { };
      nixosModules.default = { };
      nixosConfigurations.gary = {
        config.system.build.toplevel = drv "x86_64-linux" "nixos-system-gary";
      };
      darwinConfigurations.spongebob = {
        config.system.build.toplevel = drv "aarch64-darwin" "darwin-system";
      };
      homeConfigurations."me@host" = {
        activationPackage = drv "x86_64-linux" "home-manager-generation";
      };
      templates.default = { path = ./.; description = "a template"; };
      lib = { f = x: x; };
      deploy.nodes.web.profiles.system.path = drv "x86_64-linux" "deploy-profile";
      diskoConfigurations.plain = { };
      debug = { internal = true; };
    };
}
