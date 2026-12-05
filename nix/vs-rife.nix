# VapourSynth-RIFE-ncnn-Vulkan: RIFE frame interpolation on the GPU (Vulkan),
# for the desktop player's "Frame generation". Built from the files it needs
# and two models (v4.6: fast; v4.26: best) instead of the 1.3 GB repository
# with every model; nixpkgs' ncnn (Vulkan on) stands in for its submodule.
{ lib, stdenv, fetchurl, meson, ninja, pkg-config, cmake, vapoursynth, ncnn, glslang, vulkan-headers, vulkan-loader }:
let
  rev = "c3ec6aabc07c8fa37a4f58d7fed9e2ad1fc1b13f"; # r9_mod_v33
  base = "https://raw.githubusercontent.com/styler00dollar/VapourSynth-RIFE-ncnn-Vulkan/${rev}";
  files = {
    "meson.build" = "sha256-76Drk1VC/6Leo2/VPDHA8qDSKBUwJpOTaRMrTjorcOQ=";
    "meson_options.txt" = "sha256-krADpi2Lle39EKmesm8oNAWQkp/ZLljv5lzLqaQ+iZ0=";
    "RIFE/VSHelper4.h" = "sha256-m8I/R3YbSJa3OSO3WbgByErJ8U345eIpoBDkqyb/VqA=";
    "RIFE/VapourSynth4.h" = "sha256-/CmgEoFrPJbBsHIEnPCQRCzExOEFk83clHdjfsjkYDw=";
    "RIFE/plugin.cpp" = "sha256-CwoR13l/KaUG+KfxsvwbIgCF0bzxBfe9MzM9PTsasKs=";
    "RIFE/rife.cpp" = "sha256-jq3eROq93yFrzoPXEXIXmbqXar74gttuVwAXyvNWKfk=";
    "RIFE/rife.h" = "sha256-TTfbzq0fCGth6i0oTYbceEhlZTyDhS9ZtfgsuGRamdk=";
    "RIFE/rife_flow_tta_avg.comp.hex.h" = "sha256-eBPthb3d/LhhhpyKEQ692Llj7It1gqWFxwyyVoAevmI=";
    "RIFE/rife_flow_tta_temporal_avg.comp.hex.h" = "sha256-oDuoCLVFgBpfTBuiCUxYmRHYczhHNp00mDBY6+QEnS0=";
    "RIFE/rife_ops.h" = "sha256-si7VQA+LbwmEkHJRI9ydIHjoOEoFHUSHrszysOZeXII=";
    "RIFE/rife_out_tta_temporal_avg.comp.hex.h" = "sha256-HH2L1MddibA/KFv8BIYqBS+EEcKVDPXSpvyoJPAd3ik=";
    "RIFE/rife_postproc.comp.hex.h" = "sha256-g49QsyRZEn4cgKjhh7vALEnHrESa8xzu4q2/skDYOLg=";
    "RIFE/rife_postproc_tta.comp.hex.h" = "sha256-9soA3CXAarcazGo3nGOY2Ta0QQWaM/+/uy8fZxC3Yoc=";
    "RIFE/rife_preproc.comp.hex.h" = "sha256-+DUbyz+UAInanx7zqyFGFp7ygG6cmb8v6P8S43hncAM=";
    "RIFE/rife_preproc_tta.comp.hex.h" = "sha256-wlvHIzt1OG4DTlif6xUgFlQZ6d/Zs9iiER+gPZtV/5o=";
    "RIFE/rife_v2_flow_tta_avg.comp.hex.h" = "sha256-61VLCIOHQREtvwxNYzBN8sH2aTldMf8ZbSU8MuBkyDo=";
    "RIFE/rife_v2_flow_tta_temporal_avg.comp.hex.h" = "sha256-lkUtvS9jop2ucfflUi9zL9t7CG94lyjKwkuDs5JD3MA=";
    "RIFE/rife_v4_timestep.comp.hex.h" = "sha256-ti3MwfoUuzt2oi3dYcoAQuiAkSucX7rr+190aqmgy0M=";
    "RIFE/warp.comp.hex.h" = "sha256-UygsLV3b3Oi84VpNLXKJIeZXoGzh9TyOW5dAqUwpyr4=";
    "RIFE/warp.cpp" = "sha256-syZegqrDn/22l7wloJgOf1LFsLkR0rMsU3/ED3vNjQI=";
    "RIFE/warp_pack4.comp.hex.h" = "sha256-DSeE7pD8pPmv9lPtAT9vLXfY1LeFKDYhHih4lLkJ/5w=";
    "RIFE/warp_pack8.comp.hex.h" = "sha256-LXYvpnxDIpxxfJtewHrQVdtZAy827YszIdDK0cHutK8=";
    "models/rife-v4.6_ensembleFalse/flownet.bin" = "sha256-Azk88U/m0K8BXSTZO64eWSXygoyztlVTAKEyZDxheqU=";
    "models/rife-v4.6_ensembleFalse/flownet.param" = "sha256-rpsIr0P7qX4nqixAwEw1sadfY3stKwGpQfqUNhqyXL0=";
    "models/rife-v4.26_ensembleFalse/flownet.bin" = "sha256-lNWOMLddfHYJz6bzva1STe3dFPX3XoXDbS+CfvXGRzE=";
    "models/rife-v4.26_ensembleFalse/flownet.param" = "sha256-efFsKJA/k/gwjwxMlH+MfgwX2ZpXuFRz5fKY3VeNE3s=";
  };
in
stdenv.mkDerivation {
  pname = "vapoursynth-rife-ncnn-vulkan";
  version = "9-mod-33";
  dontUnpack = true;
  nativeBuildInputs = [ meson ninja pkg-config cmake ];
  buildInputs = [ vapoursynth ncnn glslang vulkan-headers vulkan-loader ];
  dontUseCmakeConfigure = true;
  configurePhase = ''
    runHook preConfigure
    mkdir -p src
    ${lib.concatStringsSep "\n" (lib.mapAttrsToList (f: hash: ''
      mkdir -p "src/$(dirname ${f})"
      cp ${fetchurl { url = "${base}/${f}"; inherit hash; }} "src/${f}"
    '') files)}
    cd src
    # Into this package, not vapoursynth's own (read-only) libdir.
    substituteInPlace meson.build \
      --replace-fail "install_dir = vapoursynth_dep.get_variable(pkgconfig: 'libdir') / 'vapoursynth'" "install_dir = get_option('libdir') / 'vapoursynth'"
    meson setup build --prefix=$out --libdir=lib -Duse_system_ncnn=true -Db_lto=false --buildtype=release
    runHook postConfigure
  '';
  buildPhase = "ninja -C build";
  installPhase = "ninja -C build install";
  # ncnn dlopens libvulkan.so.1 at runtime rather than linking it; add it as
  # NEEDED with vulkan-loader in RUNPATH so it works in any environment.
  postFixup = ''
    patchelf --add-rpath ${vulkan-loader}/lib --add-needed libvulkan.so.1 \
      $out/lib/vapoursynth/librife.so
  '';
  meta = {
    description = "RIFE frame interpolation for VapourSynth (ncnn, Vulkan)";
    homepage = "https://github.com/styler00dollar/VapourSynth-RIFE-ncnn-Vulkan";
    license = lib.licenses.mit;
    platforms = lib.platforms.linux;
  };
}
