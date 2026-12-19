{
  description = "Software for TI-Nspire calculators";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    # The desktop builds nspire-driver's crates by path until they come from crates.io.
    nspire-driver = {
      url = "github:MattFor/nspire-driver";
      flake = false;
    };
  };

  outputs =
    { self, nixpkgs, nspire-driver }:
    let
      forAllSystems = nixpkgs.lib.genAttrs [ "x86_64-linux" "aarch64-linux" ];
    in
    {
      packages = forAllSystems (system: rec {
        nspire-desktop = nixpkgs.legacyPackages.${system}.callPackage ./packaging/nix/package.nix {
          src = self;
          driverSrc = nspire-driver;
        };
        default = nspire-desktop;
      });
    };
}
