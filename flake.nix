{
  description = "A rusty terminal pager";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    # the crate needs a newer Rust than nixpkgs is guaranteed to have
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      rust-overlay,
    }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems =
        f:
        nixpkgs.lib.genAttrs systems (
          system:
          f (
            import nixpkgs {
              inherit system;
              overlays = [ rust-overlay.overlays.default ];
            }
          )
        );
      manifest = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).package;
    in
    {
      packages = forAllSystems (
        pkgs:
        let
          toolchain = pkgs.rust-bin.stable.latest.minimal;
          rustPlatform = pkgs.makeRustPlatform {
            cargo = toolchain;
            rustc = toolchain;
          };
        in
        {
          default = rustPlatform.buildRustPackage {
            pname = manifest.name;
            inherit (manifest) version;
            src = self;
            cargoLock.lockFile = ./Cargo.lock;

            nativeBuildInputs = [ pkgs.installShellFiles ];
            postInstall = ''
              $out/bin/page --manpage > page.1
              installManPage page.1
              installShellCompletion --cmd page \
                --bash <($out/bin/page --completions bash) \
                --zsh <($out/bin/page --completions zsh) \
                --fish <($out/bin/page --completions fish)
            '';

            meta = {
              inherit (manifest) description;
              homepage = manifest.repository;
              license = pkgs.lib.licenses.mit;
              mainProgram = "page";
              platforms = systems;
            };
          };
        }
      );
    };
}
