{
  lib,
  rustPlatform,
  fetchFromGitHub,
}:
rustPlatform.buildRustPackage {
  pname = "deslop-please";
  version = "0.2.0-unstable-2026-12-03";

  src = fetchFromGitHub {
    owner = "LukeTandjung";
    repo = "deslop-please";
    rev = "65b8aa36253d287ede121de450cbc38389313f2e";
    hash = "sha256-G7jckP48Tqgta7WMFOlWw8BOULIe/mAeV+VMjVLid24=";
  };

  cargoHash = "sha256-206qYWENTTruE9VySyB8RUlffHMW1s5IMh7x5SgnYzo=";

  # Upstream gated fixture test assumes a Linux host target when `--target` is omitted.
  doCheck = false;

  doInstallCheck = true;
  installCheckPhase = ''
    runHook preInstallCheck
    "$out/bin/deslop-please" --version | grep -q "deslop-please"
    runHook postInstallCheck
  '';

  meta = {
    description = "Architectural linter for deep modules, narrow interfaces, and Effect/hexagonal workspaces";
    homepage = "https://github.com/LukeTandjung/deslop-please";
    license = lib.licenses.mit;
    mainProgram = "deslop-please";
    platforms = lib.platforms.unix;
  };
}
