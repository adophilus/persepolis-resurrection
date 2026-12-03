{
  description = "Persepolis resurrection - Rust (gpui) dev environment";

  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs?ref=nixos-26.05";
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
      supportedSystems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];
      forEachSupportedSystem =
        f:
        nixpkgs.lib.genAttrs supportedSystems (
          system:
          f {
            pkgs = import nixpkgs {
              inherit system;
              overlays = [
                rust-overlay.overlays.default
                self.overlays.default
              ];
            };
          }
        );
    in
    {
      overlays.default = final: prev: {
        rustToolchain =
          let
            rust = prev.rust-bin;
          in
          if builtins.pathExists ./rust-toolchain.toml then
            rust.fromRustupToolchainFile ./rust-toolchain.toml
          else if builtins.pathExists ./rust-toolchain then
            rust.fromRustupToolchainFile ./rust-toolchain
          else
            rust.stable.latest.default.override {
              extensions = [
                "rust-src"
                "rustfmt"
                "clippy"
              ];
            };
      };

      devShells = forEachSupportedSystem (
        { pkgs }:
        {
          default = pkgs.mkShell {
            packages = with pkgs; [
              rustToolchain
              openssl
              pkg-config
              cargo-deny
              cargo-edit
              cargo-watch
              rust-analyzer

              just

              # the resurrected engine + its video scout
              aria2
              yt-dlp
            ];

            # gpui X11/Wayland system dependencies (build inputs make headers + libs available)
            # Linux-only: gpui links native frameworks on macOS, and wayland/mesa
            # refuse darwin during eval.
            buildInputs = [ pkgs.openssl ] ++ pkgs.lib.optionals pkgs.stdenv.isLinux (with pkgs; [
              xorg.libxcb
              xorg.libX11
              xorg.libXcursor
              xorg.libXrandr
              xorg.libXi
              xorg.libXinerama
              libxkbcommon
              wayland
              vulkan-loader
              mesa
              libGL
            ]);

            nativeBuildInputs = with pkgs; [
              pkg-config
            ];

            env = {
              # Required by rust-analyzer
              RUST_SRC_PATH = "${pkgs.rustToolchain}/lib/rustlib/src/rust/library";
            }
            # GPU/X11 runtime libs are Linux-only (gpui uses native frameworks
            # on macOS); wayland/mesa refuse darwin during eval.
            // pkgs.lib.optionalAttrs pkgs.stdenv.isLinux {
              # Help the dynamic linker find GPU/X11 libs at runtime
              LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath [
                pkgs.xorg.libxcb
                pkgs.xorg.libX11
                pkgs.xorg.libXcursor
                pkgs.xorg.libXrandr
                pkgs.xorg.libXi
                pkgs.xorg.libXinerama
                pkgs.libxkbcommon
                pkgs.wayland
                pkgs.vulkan-loader
                pkgs.mesa
                pkgs.libGL
              ];
            };
          };
        }
      );
    };
}
