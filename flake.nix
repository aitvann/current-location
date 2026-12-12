{
  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs/nixos-unstable";
    flake-parts.url = "github:hercules-ci/flake-parts";
    rust-overlay.url = "github:oxalica/rust-overlay";
    rust-overlay.inputs.nixpkgs.follows = "nixpkgs";
  };

  outputs = inputs:
    inputs.flake-parts.lib.mkFlake {inherit inputs;} {
      systems = ["x86_64-linux"];
      perSystem = {
        self',
        pkgs,
        lib,
        system,
        ...
      }: let
        runtimeDeps = with pkgs; [];
        buildDeps = with pkgs; [installShellFiles];
        devDeps = with pkgs; [
          # Tools
          cargo-flamegraph
          heaptrack
          cargo-nextest

          # Editor tools
          tombi

          codebook

          efm-langserver
          prettier

          marksman
          efm-langserver
          pandoc
          markdownlint-cli2

          bash-language-server
          shellcheck
          shfmt

          nixd
          alejandra
        ];

        cargoToml = fromTOML (builtins.readFile ./Cargo.toml);
        msrv = cargoToml.package.rust-version;

        toolchainFilePath = ./rust-toolchain.toml;
        # Legacy variant
        # toolchainFilePath = ./rust-toolchain;
        pinnedToolchain = pkgs.rust-bin.fromRustupToolchainFile toolchainFilePath;

        rustPackage = features:
          (pkgs.makeRustPlatform {
            cargo = pkgs.rust-bin.nightly.latest.minimal;
            rustc = pkgs.rust-bin.nightly.latest.minimal;
          }).buildRustPackage rec {
            inherit (cargoToml.package) name version;
            src = ./.;
            cargoLock.lockFile = ./Cargo.lock;
            buildFeatures = features;
            buildInputs = runtimeDeps;
            nativeBuildInputs = buildDeps;
            # Uncomment if your cargo tests require networking or otherwise
            # don't play nicely with the Nix build sandbox:
            # doCheck = false;

            postInstall = lib.optionalString (pkgs.stdenv.buildPlatform.canExecute pkgs.stdenv.hostPlatform) ''
              installShellCompletion --cmd ${name} \
                --bash <($out/bin/${name} --generate bash) \
                --zsh  <($out/bin/${name} --generate zsh) \
                --fish <($out/bin/${name} --generate fish)
            '';
          };

        mkToolchain = toolchain: (toolchain.override {
          extensions = [
            "rust-src"
            "rustfmt"
            "rust-analyzer"
            "clippy"
            # "miri"
          ];
        });

        mkToolchainNightly = toolchain: (toolchain.override {
          extensions = [
            "rust-src"
            "rustfmt"
            "rust-analyzer"
            "clippy"
            "miri"
          ];
        });

        mkDevShell = toolchain:
          pkgs.mkShell {
            RUST_SRC_PATH = "${toolchain}/lib/rustlib/src/rust/library";
            buildInputs = runtimeDeps;
            nativeBuildInputs =
              buildDeps
              ++ devDeps
              ++ [
                (mkToolchain toolchain)
                # Wants to rebuild the project a little too often
                # Thus disabled
                # self'.packages.default
              ];

            # Only works with `nix develop` and not `nix-direnv`
            # shellHook = ''
            #   . <(${cargoToml.package.name} --generate $(basename $SHELL))
            # '';

            OPENAI_API_BASE = "http://localhost:11434/v1";
            OPENAI_API_KEY = "none";
            DOCS_MCP_EMBEDDING_MODEL = "EmbeddingGemma-2-VRAM-IGPU";
          };
      in {
        _module.args.pkgs = import inputs.nixpkgs {
          inherit system;
          overlays = [(import inputs.rust-overlay)];
        };

        packages."${cargoToml.package.name}" = rustPackage "";

        devShells.nightly-latest =
          mkDevShell (pkgs.rust-bin.selectLatestNightlyWith (toolchain: mkToolchainNightly toolchain.default));
        devShells.stable-latest = mkDevShell pkgs.rust-bin.stable.latest.default;
        devShells.msrv = mkDevShell pkgs.rust-bin.stable.${msrv}.default;
        devShells.pinned = mkDevShell pinnedToolchain;

        packages.default = self'.packages."${cargoToml.package.name}";
        devShells.default = self'.devShells.pinned;
      };
    };
}
