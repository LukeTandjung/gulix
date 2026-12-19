{ config, lib, pkgs, ... }:
let
  verus = pkgs.callPackage ./nix/verus.nix {};
  linuxLibraries = with pkgs; lib.optionals stdenv.isLinux [
    fontconfig
    libx11
    libxcb
    libxkbcommon
    vulkan-loader
    wayland
  ];
in {
  packages = (with pkgs; [
    ast-grep
    clang
    git
    lld
    openssl
    pkg-config
    pre-commit
    (pkgs.callPackage ./nix/deslop-please.nix {})
    (python3.withPackages (ps: [ps.numpy]))
    jetbrains-mono
    rustup
  ]) ++ [ verus ] ++ linuxLibraries;

  languages.rust = {
    enable = true;
    channel = "stable";
    version = (builtins.fromTOML (builtins.readFile ./rust-toolchain.toml)).toolchain.channel;
  };

  env = {
    HELIX_DISABLE_AUTO_GRAMMAR_BUILD = "1";
    HELIX_RUNTIME = "${config.devenv.root}/runtime";
    FONTCONFIG_FILE = pkgs.makeFontsConf { fontDirectories = [ pkgs.jetbrains-mono ]; };
    LIBCLANG_PATH = "${pkgs.libclang.lib}/lib";
    LD_LIBRARY_PATH = lib.makeLibraryPath linuxLibraries;
    RUST_BACKTRACE = "1";
  };

  tasks."project:check".exec = "cargo check --workspace --all-targets --locked && deslop-please --allow deslop-allow.txt";
  tasks."project:check:architecture".exec = "deslop-please --allow deslop-allow.txt";
  tasks."project:test".exec = "cargo test --workspace --locked";
  tasks."project:run".exec = "cargo run -p helix-typst --bin hx";
  tasks."verus:setup".exec = "rustup toolchain install ${verus.requiredRustToolchain} --profile minimal";
  tasks."project:verify".exec = ''
    cargo verus focus -p helix-typst --locked --lib -- --verify-module core::context --verify-module core::requirements --verify-module core::state --verify-module core::layout --verify-module ports::renderer --verify-module ports::svg
  '';
}
