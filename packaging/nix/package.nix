# Nix derivation of Nspire Desktop; flake.nix passes this repo and nspire-driver as src and driverSrc.
{
  lib,
  stdenv,
  rustPlatform,
  fetchurl,
  runCommand,
  pkg-config,
  glib,
  gtk4,
  python3,
  wrapGAppsHook4,
  src,
  driverSrc,
}:
let
  # buildRustPackage builds for an explicit target; its own releaseDir is local to the install hook.
  releaseDir = "target/${stdenv.hostPlatform.rust.cargoShortTarget}/release";
  micropython = fetchurl {
    url = "https://github.com/micropython/micropython/archive/refs/tags/v1.29.0.tar.gz";
    sha256 = "8072f6ad42c0e3bbfca88ed09bf8f1106ce207a39129af920f70081b8f2fe286";
  };
  # Both trees side by side, as the path dependencies expect.
  sources = runCommand "nspire-sources" { } ''
    mkdir $out
    cp -r ${src} $out/nspire-desktop
    cp -r ${driverSrc} $out/nspire-driver
  '';
in
rustPlatform.buildRustPackage {
  pname = "nspire-desktop";
  version = (lib.importTOML "${src}/Cargo.toml").workspace.package.version;
  src = sources;
  sourceRoot = "nspire-sources/nspire-desktop";
  cargoLock.lockFile = "${src}/Cargo.lock";
  cargoBuildFlags = [
    "-p"
    "nspire-desktop"
    "-p"
    "nspire-lua"
  ];
  nativeBuildInputs = [
    pkg-config
    glib
    python3
    wrapGAppsHook4
  ];
  buildInputs = [ gtk4 ];
  # Only the app needs GTK's environment; the helpers run sandboxed with an empty one.
  dontWrapGApps = true;
  postFixup = ''
    wrapGApp "$out/bin/nspire-desktop"
  '';
  # The tests need an X server and the simulator; CI runs them.
  doCheck = false;

  postBuild = ''
    install -Dm644 ${micropython} crates/nspire-python/micropython/dl/micropython-1.29.0.tar.gz
    patchShebangs crates/nspire-python/micropython/build.sh
    JOBS=$NIX_BUILD_CORES crates/nspire-python/micropython/build.sh --offline --install ${releaseDir}
  '';

  installPhase = ''
    runHook preInstall
    patchShebangs install packaging/licenses
    ./install --prefix "$out" --destdir / --bin-dir ${releaseDir}
    runHook postInstall
  '';

  meta = {
    description = "Software for TI-Nspire calculators";
    homepage = "https://github.com/MattFor/nspire-desktop";
    license = lib.licenses.mit;
    mainProgram = "nspire-desktop";
    platforms = lib.platforms.linux;
  };
}
