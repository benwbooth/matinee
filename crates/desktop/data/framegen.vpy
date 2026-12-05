# Matinee's "Frame generation" (mpv's vf=vapoursynth): RIFE, on the GPU over
# Vulkan, makes the frames in between, so a 24 fps film plays at ~60 fps (and
# 25/30 fps doubles to 50/60 fps). Measured on a 7900 XTX: 1080p keeps up at
# >65 fps with model v4.6, uhd=True, 4 GPU queues, and an exact rational factor
# (so original frames pass through without inference); 4K doesn't (~9 fps), so
# anything taller than 1080 is scaled to 1080 first (mpv scales it back up).
# 47 fps or more plays as it is.
#
# mpv hands in video_in, container_fps and display_fps; MATINEE_RIFE_DIR (set
# by the app's wrapper) is the plugin's folder, with its models beside it.
import os
import vapoursynth as vs

core = vs.core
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
    # Exact rational factors avoid running RIFE on original source frames
    # (2.5x for 24 -> 60 fps skips 1 in 5 frames; 2x for 25/30 -> 50/60 skips
    # half). mpv's display-resample handles the tiny 59.94 vs 60 Hz difference.
    ratio = target / src
    if ratio >= 2.25:
        f_num, f_den = 5, 2
    else:
        f_num, f_den = 2, 1

    # Don't call clip.get_frame(0) during init (mpv's vf_vapoursynth forbids it).
    # BT.2020 for UHD, BT.709 for HD, BT.601 for SD.
    matrix = 9 if clip.width > 1920 else 1 if clip.height > 576 else 6
    w, h = clip.width, clip.height
    if h > 1080:
        w, h = round(w * 1080 / h / 2) * 2, 1080
    rgb = core.resize.Bilinear(clip, w, h, format=vs.RGBS, matrix_in=matrix)

    # Scene cuts: RIFE would morph one shot into the next. A cut is where the
    # next frame's picture differs a lot (luma, at a small size); RIFE then
    # repeats the frame instead.
    small = core.resize.Bilinear(clip, 160, 90, format=vs.GRAYS, matrix_in=matrix)
    diff = core.std.PlaneStats(small, small[1:] + small[-1])

    def mark(n, f):
        out = f[0].copy()
        out.props["_SceneChangeNext"] = 1 if f[1].props["PlaneStatsDiff"] > 0.12 else 0
        return out

    rgb = core.std.ModifyFrame(rgb, [rgb, diff], mark)
    rgb = core.rife.RIFE(
        rgb,
        model_path=os.path.join(rife_dir, "models", "rife-v4.6_ensembleFalse"),
        factor_num=f_num,
        factor_den=f_den,
        gpu_id=0,
        gpu_thread=4,
        uhd=True,
        sc=True,
    )
    out = core.resize.Bilinear(rgb, format=vs.YUV420P10, matrix=matrix)
    out.set_output()
