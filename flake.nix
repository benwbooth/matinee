{
  description = "Matinee: Stremio-style home media app with scheduled pre-downloads, accounts, requests and family mode";

  # Same nixpkgs as screentime (wasm-bindgen-cli 0.2.129, pinned in crates/web).
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  # The desktop client: the system's nixpkgs revision (/etc/nixos, NixOS 26.11),
  # so it uses the Qt build the desktop's style and platform plugins were made for.
  # (/etc/nixos makes it follow its own nixpkgs anyway.)
  inputs.nixpkgs-qt.url = "github:NixOS/nixpkgs/ddb397fda8b255035d717e1d2b9170f57a8edfc7";

  outputs =
    { self, nixpkgs, nixpkgs-qt, ... }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f (import nixpkgs { inherit system; }));
      qtPkgsFor = pkgs: nixpkgs-qt.legacyPackages.${pkgs.stdenv.hostPlatform.system};
      qtFor = q: with q.qt6; [ qtbase qtdeclarative qtsvg qtwayland qtimageformats ];
      qtEnvFor = q: q.qt6.env "qt-matinee-${q.qt6.qtbase.version}" ((builtins.tail (qtFor q)) ++ [ q.libGL ]);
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
            # The store vendor copy only changes with Cargo.lock; the per-build
            # copy gets new mtimes, which would rebuild every dependency.
            # A fixed path for the vendored crates (a symlink, set under the lock
            # below): cargo fingerprints each dependency by its path, so a new
            # vendor folder in the store (any Cargo.lock change) rebuilt them all.
            sed -i "s|^directory = .*|directory = \"$workDir/vendor\"|" "$NIX_BUILD_TOP/.cargo/config.toml"
            (
              # Writable by everyone: each build may run as a different nixbld
              # user. Kept to this subshell so the outputs get normal modes.
              umask 000
              mkdir -p "$workDir/src" "$workDir/target"
              touch "$workDir"
              # One build at a time in this directory: devloop's builds of the
              # working tree (home-services devloop/nix-dev-build) run these
              # same steps, and two syncs into src/ would mix their files.
              exec {lock}>>"$workDir/.lock"
              flock "$lock"
              ln -sfn ${cargoDeps} "$workDir/vendor.new" && mv -fT "$workDir/vendor.new" "$workDir/vendor"
              # Nix seeds GCC with the output's hash (-frandom-seed), which
              # differs per commit and in devloop's builds; bindgen reruns on
              # any change to its clang flags, and everything above it with
              # it. A fixed seed keeps builds deterministic and reusable.
              for v in $(env | sed -n 's/^\([A-Za-z_][A-Za-z0-9_]*\)=.*-frandom-seed=.*/\1/p'); do
                case ''${!v} in *-frandom-seed=*)
                  export "$v=$(sed 's/-frandom-seed=[^ ]*/-frandom-seed=${name}/g' <<<"''${!v}")" ;;
                esac
              done
              # Only rewrite files whose content changed (cargo checks mtimes).
              rsync -rc --no-times --no-perms --chmod=a+rwX --delete ./ "$workDir/src/"
              # mold links several times faster than the default linker.
              # (Not for the web app: wasm has its own linker.)
              case "${cargoArgs}" in *wasm32*) ;; *)
                export RUSTFLAGS="''${RUSTFLAGS:-} -C link-arg=-fuse-ld=mold" ;;
              esac
              # The linker wrapper rejects output paths outside the build dir.
              export NIX_ENFORCE_PURITY=0
              cd "$workDir/src"
              # cxx-qt copies its QML exports with fs::copy, which also
              # chmods the destination: that fails on a file left by another
              # nixbld user. The exports are regenerated every build anyway.
              rm -rf "$workDir/target/cxxqt"
              # Build scripts that copy files out of the read-only store
              # (fs::copy keeps the mode): libsqlite3-sys its bindings,
              # libssh2-sys and lzfse-sys their headers. A copy left by
              # another nixbld user is read-only to this one and the script
              # panics (lzfse.h, 2026-11-25). Any build-script run whose out/
              # holds a file this user can't write goes, fingerprint
              # included: with only out/ removed cargo still thinks the
              # script ran and the crate then fails to find its outputs.
              for d in "$workDir"/target/*/build/*; do
                [ -d "$d/out" ] || continue
                if [ -n "$(find "$d/out" -type f ! -writable -print -quit 2>/dev/null)" ]; then
                  rm -rf "$d" "$(dirname "$(dirname "$d")")/.fingerprint/$(basename "$d")"
                  continue
                fi
              done
              # fs::copy also chmods its destination, which only the owner
              # may: a writable file another nixbld user left in a build
              # script's out/ still fails (tree-sitter's stdlib-symbols.txt,
              # 2026-11-30). Copy such files over themselves (mode and times
              # kept) so this user owns them; cheaper than rerunning scripts.
              find "$workDir"/target -path '*/build/*/out/*' -type f ! -user "$(id -u)" -print0 2>/dev/null |
                while IFS= read -r -d "" f; do
                  cp -p "$f" "$f.own" 2>/dev/null && mv -f "$f.own" "$f" || rm -f "$f.own"
                done
              # A build script that copies a read-only file out of the store
              # (libsqlite3-sys's bindgen.rs) leaves a read-only copy, and its next
              # run can't copy over it: make such files writable first.
              find "$workDir"/target -path '*/build/*/out/*' -type f -user "$(id -u)" ! -perm -u+w \
                -exec chmod a+rwX {} + 2>/dev/null || true
              # The dev profile for incremental builds, but optimized as for
              # everyday use (it's the installed app): -O3, no debug info, no
              # debug assertions or overflow checks, whatever Cargo.toml's
              # dev profile says (it's for quick test builds).
              CARGO_PROFILE_DEV_OPT_LEVEL=3 CARGO_PROFILE_DEV_DEBUG=false \
              CARGO_PROFILE_DEV_DEBUG_ASSERTIONS=false CARGO_PROFILE_DEV_OVERFLOW_CHECKS=false \
              CARGO_HOME="$NIX_BUILD_TOP/.cargo" CARGO_TARGET_DIR="$workDir/target" \
                cargo build ${cargoArgs} --offline --locked -j "$NIX_BUILD_CORES"
              find "$workDir/target" -mindepth 1 -user "$(id -u)" ! -perm -o+w -exec chmod a+rwX {} + 2>/dev/null || true
            )
            ln -sfn "$workDir/target" target
            runHook postBuild
          '';
        in
        rec {
          # wasm-bindgen-cli at the version Cargo.lock's wasm-bindgen is (they must
          # match; the system's nixpkgs has an older one).
          wasmBindgenCli = pkgs.buildWasmBindgenCli rec {
            src = pkgs.fetchCrate { pname = "wasm-bindgen-cli"; version = "0.2.129"; hash = "sha256-pcecKQd7E8Opw6bkFoE569epUi7gh5qpQF1e5PJY6V8="; };
            cargoDeps = pkgs.rustPlatform.fetchCargoVendor { inherit src; inherit (src) pname version; hash = "sha256-vmUrWVU7kPJJxO5qIVeAkwQyWDELO1Z4Z5gitz2kco8="; };
          };
          web = pkgs.rustPlatform.buildRustPackage {
            pname = "matinee-web";
            version = "0.1.0";
            src = pkgs.lib.cleanSource ./.;
            inherit cargoDeps;
            nativeBuildInputs = [ wasmBindgenCli pkgs.lld pkgs.rsync pkgs.flock ];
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
            nativeBuildInputs = [ pkgs.mold pkgs.flock pkgs.rsync pkgs.pkg-config ];
            # NixOS 26.11's cargo hook links the system's SQLite instead of the
            # copy bundled with libsqlite3-sys.
            buildInputs = [ pkgs.sqlite ];
            CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS = "-C link-arg=-fuse-ld=mold";
            buildPhase = persistentCargo "matinee" "--profile dev -p matinee-server";
            installPhase = ''
              runHook preInstall
              install -Dm755 -t $out/bin target/debug/matinee-server
              mkdir -p $out/share/matinee
              ln -s ${web} $out/share/matinee/web
              runHook postInstall
            '';
            doCheck = false;
          };

          # The desktop client (crates/desktop): Qt Quick + libmpv, built
          # with the desktop's nixpkgs (its Qt), in the same persistent
          # target directory scheme.
          desktop =
            let
              q = qtPkgsFor pkgs;
              qtEnv = qtEnvFor q;
              mpv = q.mpv-unwrapped.override { vapoursynthSupport = true; };
              vsRife = q.callPackage ./nix/vs-rife.nix { };
            in
            q.rustPlatform.buildRustPackage {
              pname = "matinee-desktop";
              version = "0.1.0";
              src = pkgs.lib.cleanSource ./.;
              cargoDeps = q.rustPlatform.importCargoLock { lockFile = ./Cargo.lock; };
              nativeBuildInputs = [ q.pkg-config q.qt6.wrapQtAppsHook q.qt6.qtbase q.rsync q.flock q.makeWrapper q.mold ];
              buildInputs = qtFor q ++ [ qtEnv q.libGL mpv ];
              env.QMAKE = "${qtEnv}/bin/qmake";
              preBuild = ''
                # (Qt's setup hook sets QMAKE to qtbase's alone.)
                export QMAKE=${qtEnv}/bin/qmake
              '';
              buildPhase = persistentCargo "matinee-desktop" "--profile dev -p matinee-desktop";
              installPhase = ''
                runHook preInstall
                install -Dm755 target/debug/matinee-desktop $out/bin/matinee-desktop
                install -Dm644 crates/desktop/icons/matinee.svg $out/share/icons/hicolor/scalable/apps/matinee.svg
                install -Dm644 crates/desktop/data/matinee.desktop $out/share/applications/matinee.desktop
                install -Dm644 crates/desktop/data/framegen.vpy $out/share/matinee/framegen.vpy
                runHook postInstall
              '';
              doCheck = false;
              dontWrapQtApps = true;
              postFixup = ''
                wrapQtApp $out/bin/matinee-desktop \
                  --set-default MATINEE_FONT_DIR ${q.inter}/share/fonts/truetype \
                  --set-default MATINEE_RIFE_DIR ${vsRife}/lib/vapoursynth \
                  --set-default MATINEE_FRAMEGEN_SCRIPT $out/share/matinee/framegen.vpy \
                  --prefix LD_LIBRARY_PATH : ${mpv.vapoursynth}/lib \
                  --prefix PYTHONPATH : ${mpv.vapoursynth}/${mpv.vapoursynth.python3.sitePackages} \
                  --prefix PATH : ${mpv.vapoursynth.python3}/bin \
                  --suffix XDG_DATA_DIRS : ${q.whitesur-icon-theme}/share:/run/opengl-driver/share
              '';
              meta.mainProgram = "matinee-desktop";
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
                # Subtitle sync by the words spoken (and subtitles nobody made), on the GPU via Vulkan.
                "MATINEE_WHISPER=${pkgs.whisper-cpp-vulkan}/bin/whisper-cli"
                "VK_DRIVER_FILES=${pkgs.mesa}/share/vulkan/icd.d/radeon_icd.x86_64.json"
                "LIBVA_DRIVERS_PATH=${pkgs.mesa}/lib/dri"
                "LIBVA_DRIVER_NAME=radeonsi"
                "MESA_SHADER_CACHE_DIR=/data/cache/mesa"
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
        # `nix develop .#desktop`: Rust with the desktop's Qt and libmpv.
        desktop =
          let
            q = qtPkgsFor pkgs;
            qtEnv = qtEnvFor q;
            mpv = q.mpv-unwrapped.override { vapoursynthSupport = true; };
            vsRife = q.callPackage ./nix/vs-rife.nix { };
          in
          q.mkShell {
            packages = [ q.cargo q.rustc q.clippy q.rustfmt q.pkg-config qtEnv q.libGL q.xvfb-run q.imagemagick mpv.vapoursynth.python3 ];
            buildInputs = [ mpv ];
            QMAKE = "${qtEnv}/bin/qmake";
            # Link with this shell's compiler (a system clang links against the
            # system glibc and the binary can't load this nixpkgs' Qt).
            "CARGO_TARGET_${q.stdenv.hostPlatform.rust.cargoEnvVarTarget}_LINKER" = "cc";
            shellHook = ''
              export NIX_LDFLAGS="''${NIX_LDFLAGS//"-rpath $out/lib"/}"
              export MATINEE_FONT_DIR=''${MATINEE_FONT_DIR:-${q.inter}/share/fonts/truetype}
              export MATINEE_RIFE_DIR=''${MATINEE_RIFE_DIR:-${vsRife}/lib/vapoursynth}
              export MATINEE_FRAMEGEN_SCRIPT=''${MATINEE_FRAMEGEN_SCRIPT:-$PWD/crates/desktop/data/framegen.vpy}
              export LD_LIBRARY_PATH="${mpv.vapoursynth}/lib:''${LD_LIBRARY_PATH:-}"
              export PYTHONPATH="${mpv.vapoursynth}/${mpv.vapoursynth.python3.sitePackages}:''${PYTHONPATH:-}"
              export XDG_DATA_DIRS="${q.whitesur-icon-theme}/share:/run/opengl-driver/share:''${XDG_DATA_DIRS:-}"
            '';
          };
      });
    };
}
