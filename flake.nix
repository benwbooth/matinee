{
  description = "Matinee: Stremio-style home media app with scheduled pre-downloads, accounts, requests and family mode";

  # Same nixpkgs as screentime (wasm-bindgen-cli 0.2.129, pinned in crates/web).
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs, ... }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f (import nixpkgs { inherit system; }));
    in
    {
      packages = forAllSystems (
        pkgs:
        let
          cargoDeps = pkgs.rustPlatform.importCargoLock { lockFile = ./Cargo.lock; };

          # Build in the persistent /var/tmp/cargo-nix target directory (exposed to
          # the sandbox by the system flake) so rebuilds only compile what changed.
          persistentCargo = name: cargoArgs: ''
            runHook preBuild
            workDir=$TMPDIR/cargo-nix
            if [ -w /var/tmp/cargo-nix ]; then
              workDir=/var/tmp/cargo-nix/${name}
            fi
            sed -i "s|^directory = .*|directory = \"${cargoDeps}\"|" "$NIX_BUILD_TOP/.cargo/config.toml"
            (
              # Writable by every nixbld user; kept to this subshell.
              umask 000
              mkdir -p "$workDir/src" "$workDir/target"
              touch "$workDir"
              rsync -rc --no-times --no-perms --chmod=a+rwX --delete ./ "$workDir/src/"
              export NIX_ENFORCE_PURITY=0
              cd "$workDir/src"
              CARGO_HOME="$NIX_BUILD_TOP/.cargo" CARGO_TARGET_DIR="$workDir/target" \
                cargo build ${cargoArgs} --offline --locked -j "$NIX_BUILD_CORES"
              find "$workDir/target" -mindepth 1 -user "$(id -u)" ! -perm -o+w -exec chmod a+rwX {} + 2>/dev/null || true
            )
            ln -sfn "$workDir/target" target
            runHook postBuild
          '';
        in
        rec {
          web = pkgs.rustPlatform.buildRustPackage {
            pname = "matinee-web";
            version = "0.1.0";
            src = pkgs.lib.cleanSource ./.;
            inherit cargoDeps;
            nativeBuildInputs = [ pkgs.wasm-bindgen-cli pkgs.lld pkgs.rsync ];
            buildPhase = persistentCargo "matinee-web"
              "--profile wasm-release --target wasm32-unknown-unknown -p matinee-web";
            installPhase = ''
              runHook preInstall
              mkdir -p $out
              wasm-bindgen --target web --no-typescript --out-dir $out \
                target/wasm32-unknown-unknown/wasm-release/matinee_web.wasm
              cp crates/web/static/* $out/
              runHook postInstall
            '';
            doCheck = false;
          };

          default = pkgs.rustPlatform.buildRustPackage {
            pname = "matinee";
            version = "0.1.0";
            src = pkgs.lib.cleanSource ./.;
            inherit cargoDeps;
            nativeBuildInputs = [ pkgs.mold pkgs.rsync ];
            CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS = "-C link-arg=-fuse-ld=mold";
            buildPhase = persistentCargo "matinee" "--release -p matinee-server";
            installPhase = ''
              runHook preInstall
              install -Dm755 -t $out/bin target/release/matinee-server
              mkdir -p $out/share/matinee
              ln -s ${web} $out/share/matinee/web
              runHook postInstall
            '';
            doCheck = false;
          };

          # The server as a container image: nix build .#docker && docker load < result
          docker = pkgs.dockerTools.buildLayeredImage {
            name = "matinee";
            tag = "latest";
            contents = [ pkgs.cacert pkgs.tzdata ];
            extraCommands = ''
              mkdir -p data tmp usr/share etc && chmod 1777 tmp
              ln -s ${pkgs.tzdata}/share/zoneinfo usr/share/zoneinfo
            '';
            config = {
              Cmd = [ "${default}/bin/matinee-server" "serve" ];
              Env = [
                "MATINEE_LISTEN=0.0.0.0:8797"
                "MATINEE_DB=sqlite:///data/matinee.db"
                "SSL_CERT_FILE=${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt"
                "TZDIR=${pkgs.tzdata}/share/zoneinfo"
                # Playback: Jellyfin's ffmpeg and Mesa's AMD drivers (pass /dev/dri in).
                "MATINEE_FFMPEG=${pkgs.jellyfin-ffmpeg}/bin/ffmpeg"
                "MATINEE_FFPROBE=${pkgs.jellyfin-ffmpeg}/bin/ffprobe"
                "VK_DRIVER_FILES=${pkgs.mesa}/share/vulkan/icd.d/radeon_icd.x86_64.json"
                "LIBVA_DRIVERS_PATH=${pkgs.mesa}/lib/dri"
                "LIBVA_DRIVER_NAME=radeonsi"
                "MESA_SHADER_CACHE_DIR=/data/cache/mesa"
                "MATINEE_JELLYFIN_WEB_DIR=${pkgs.jellyfin-web}/share/jellyfin-web"
              ];
              ExposedPorts."8797/tcp" = { };
              Volumes."/data" = { };
            };
          };
        }
      );

      devShells = forAllSystems (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [ rustc cargo clippy rustfmt rust-analyzer wasm-bindgen-cli lld ];
        };
      });
    };
}
