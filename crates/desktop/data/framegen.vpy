# Matinee's "Frame generation" (mpv's vf=vapoursynth): RIFE, on the GPU over
# Vulkan, doubles the frame rate (24 -> 48, 25 -> 50, 30 -> 60 fps).
#
# Measured on a 7900 XTX on 4K HEVC 10-bit input: 2x at 1080p runs at ~1.45x
# real-time with model v4.6, uhd=True, 4 GPU queues, YUV420P8 output, and
# buffered-frames=20:concurrent-frames=16 in mpv (no Python per-frame callback
# holding the GIL). Anything taller than 1080 is scaled to 1080 first; 47 fps
# or more plays as it is.
#
# mpv hands in video_in, container_fps and display_fps; MATINEE_RIFE_DIR (set
# by the app's wrapper) is the plugin's folder, with its models beside it.
import os
import vapoursynth as vs

core = vs.core
# VapourSynth's default cache scales with system RAM (up to ~16 GiB on a 64 GiB
# machine), which balloons matinee-desktop RSS with 32-bit float RGBS frames.
core.max_cache_size = 512
rife_dir = os.environ.get("MATINEE_RIFE_DIR", "")
# Vulkan finds the GPU's driver through XDG_DATA_DIRS (vulkan/icd.d); NixOS
# keeps it in /run/opengl-driver/share, missing from some environments.
dirs = os.environ.get("XDG_DATA_DIRS", "")
if "/run/opengl-driver/share" not in dirs.split(":"):
    os.environ["XDG_DATA_DIRS"] = ":".join(d for d in [dirs, "/run/opengl-driver/share"] if d)
if not hasattr(core, "rife"):
    core.std.LoadPlugin(os.path.join(rife_dir, "librife.so"))

clip = video_in
src = container_fps if container_fps and container_fps > 0 else 24000 / 1001
target = display_fps if display_fps and display_fps > 0 else 60.0
while target > 62:
    target /= 2

if src >= 47 or target <= src * 1.05:
    clip.set_output()
else:
    # Don't call clip.get_frame(0) during init (mpv's vf_vapoursynth forbids it).
    # BT.2020 for UHD, BT.709 for HD, BT.601 for SD.
    matrix = 9 if clip.width > 1920 else 1 if clip.height > 576 else 6
    w, h = clip.width, clip.height
    if h > 1080:
        w, h = round(w * 1080 / h / 2) * 2, 1080
    rgb = core.resize.Bilinear(clip, w, h, format=vs.RGBS, matrix_in=matrix)
    # 2x (factor 2/1) passes every original frame through untouched and runs
    # RIFE on only half the output frames, keeping ~45% GPU headroom at 1080p.
    rgb = core.rife.RIFE(
        rgb,
        model_path=os.path.join(rife_dir, "models", "rife-v4.6_ensembleFalse"),
        factor_num=2,
        factor_den=1,
        gpu_id=0,
        gpu_thread=4,
        uhd=True,
        sc=False,
    )
    out = core.resize.Bilinear(rgb, format=vs.YUV420P8, matrix=matrix)
    out.set_output()
