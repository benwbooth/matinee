// Browser side of the player: what this browser can decode, attaching a
// stream (native HLS on Safari, hls.js elsewhere), auto crop, fullscreen.

const mse = (type) => {
  try { return !!(window.MediaSource && MediaSource.isTypeSupported(type)); } catch (_) { return false; }
};

// A browser that said it plays HEVC but then refused it (Chromium on Linux
// claims hvc1 Main 10 and fails to buffer it): never claimed again here.
const HEVC_BROKEN = "matinee.hevcBroken";
function hevcBroken() { try { return localStorage.getItem(HEVC_BROKEN) === "1"; } catch (_) { return false; } }
export function noteCodecFailure() { try { localStorage.setItem(HEVC_BROKEN, "1"); } catch (_) {} }
// Errors that mean "this browser can't decode what it was sent".
export function isCodecError(msg) {
  return /codec|incompatible|decode|not supported|SRC_NOT_SUPPORTED|media error [34]/i.test(msg || "");
}

export function clientCaps() {
  const v = document.createElement("video");
  const can = (t) => v.canPlayType(t) !== "" || mse(t);
  const h = Math.max(window.screen.height, window.screen.width * 9 / 16) * (window.devicePixelRatio || 1);
  return JSON.stringify({
    h264: can('video/mp4; codecs="avc1.640028"'),
    hevc: !hevcBroken() && can('video/mp4; codecs="hvc1.2.4.L153.B0"'),
    av1: can('video/mp4; codecs="av01.0.12M.10"'),
    vp9: can('video/webm; codecs="vp09.00.40.08"'),
    aac: true,
    ac3: can('audio/mp4; codecs="ac-3"'),
    eac3: can('audio/mp4; codecs="ec-3"'),
    opus: can('audio/webm; codecs="opus"'),
    flac: can('audio/flac'),
    hdr: !hevcBroken() && !!(window.matchMedia && matchMedia("(dynamic-range: high)").matches) && can('video/mp4; codecs="hvc1.2.4.L153.B0"'),
    mkv: false,
    max_height: Math.round(Math.min(2160, Math.max(720, h))),
    max_bitrate: 0,
  });
}

let hlsLoading = null;
function loadHls() {
  if (window.Hls) return Promise.resolve();
  if (!hlsLoading) {
    hlsLoading = new Promise((resolve, reject) => {
      const s = document.createElement("script");
      s.src = "/hls-1.7.4.min.js";
      s.onload = () => resolve();
      s.onerror = () => reject(new Error("couldn't load the HLS player"));
      document.head.appendChild(s);
    });
  }
  return hlsLoading;
}

const attached = new WeakMap();

// Play `url` in `video`; `hls` says whether it's an HLS playlist.
export async function attach(video, url, hls, startAt) {
  detach(video);
  delete video.dataset.playError;
  // hls.js wherever Media Source works: some Chromium builds claim native HLS
  // but can't parse fMP4 segments. Native only where there's no MSE (iPhone).
  const mse = "MediaSource" in window || "ManagedMediaSource" in window;
  if (!hls || !mse) {
    video.src = url;
    if (startAt > 0) {
      video.addEventListener("loadedmetadata", () => { video.currentTime = startAt; }, { once: true });
    }
    return;
  }
  await loadHls();
  const h = new window.Hls({ maxBufferLength: 60, backBufferLength: 90, enableWorker: true });
  let recoveries = 0;
  h.on(window.Hls.Events.ERROR, (_, data) => {
    if (!data.fatal) return;
    if (recoveries++ < 3 && data.type === window.Hls.ErrorTypes.NETWORK_ERROR) h.startLoad();
    else if (recoveries <= 3 && data.type === window.Hls.ErrorTypes.MEDIA_ERROR) h.recoverMediaError();
    else {
      // Give up: tell the player (it listens for "error" and reads dataset.playError).
      video.dataset.playError = `${data.type}: ${data.details}`;
      h.destroy();
      attached.delete(video);
      video.dispatchEvent(new Event("error"));
    }
  });
  h.on(window.Hls.Events.FRAG_BUFFERED, () => { recoveries = 0; });
  h.loadSource(url);
  h.attachMedia(video);
  attached.set(video, h);
}

// Why playback stopped, or "" when it hasn't.
export function playError(video) {
  if (video.dataset.playError) return video.dataset.playError;
  return video.error ? video.error.message || `media error ${video.error.code}` : "";
}

export function detach(video) {
  const h = attached.get(video);
  if (h) { h.destroy(); attached.delete(video); }
  video.removeAttribute("src");
  video.load();
}

// The end of what can be played without a new stream (seconds into this stream).
export function seekableEnd(video) {
  const s = video.seekable;
  return s && s.length ? s.end(s.length - 1) : 0;
}

export function bufferedEnd(video) {
  const b = video.buffered;
  for (let i = 0; i < b.length; i++) {
    if (b.start(i) <= video.currentTime + 0.5 && b.end(i) >= video.currentTime) return b.end(i);
  }
  return video.currentTime;
}

// Auto crop, like mpv's cropdetect=limit=16/255: sample a few frames ~350 ms
// apart, find rows/columns that are black, keep the smallest bars seen.
// Returns [top, bottom, left, right] as fractions, or "" when there's nothing
// to crop or the crop would keep less than half of either dimension.
export async function detectCrop(video) {
  const w = 320, h = Math.max(1, Math.round(320 * (video.videoHeight || 9) / (video.videoWidth || 16)));
  const c = document.createElement("canvas");
  c.width = w; c.height = h;
  const g = c.getContext("2d", { willReadFrequently: true });
  let best = null;
  for (let attempt = 0; attempt < 3; attempt++) {
    if (attempt) await new Promise((r) => setTimeout(r, 350));
    try { g.drawImage(video, 0, 0, w, h); } catch (_) { return ""; }
    const d = g.getImageData(0, 0, w, h).data;
    const luma = (x, y) => { const i = (y * w + x) * 4; return 0.2126 * d[i] + 0.7152 * d[i + 1] + 0.0722 * d[i + 2]; };
    // A line is black when at most 2% of its pixels are brighter than 16.
    const blackRow = (y) => { let n = 0; for (let x = 0; x < w; x++) if (luma(x, y) > 16) n++; return n <= w * 0.02; };
    const blackCol = (x) => { let n = 0; for (let y = 0; y < h; y++) if (luma(x, y) > 16) n++; return n <= h * 0.02; };
    let top = 0; while (top < h / 2 && blackRow(top)) top++;
    let bottom = 0; while (bottom < h / 2 && blackRow(h - 1 - bottom)) bottom++;
    let left = 0; while (left < w / 2 && blackCol(left)) left++;
    let right = 0; while (right < w / 2 && blackCol(w - 1 - right)) right++;
    // An all-black frame tells us nothing.
    if (top >= h / 2 || left >= w / 2) continue;
    const f = [top / h, bottom / h, left / w, right / w];
    best = best ? best.map((v, i) => Math.min(v, f[i])) : f;
  }
  if (!best) return "";
  // Encoded bars are centred: a one-sided "bar" is dark picture (a night
  // scene's floor), so a pair that differs by more than 1% keeps the smaller.
  for (const [a, b] of [[0, 1], [2, 3]]) {
    if (Math.abs(best[a] - best[b]) > 0.01) best[a] = best[b] = Math.min(best[a], best[b]);
  }
  // Round in a little so a soft edge doesn't stay visible.
  const crop = best.map((v) => (v > 0.005 ? v + 1 / 320 : 0));
  if (1 - crop[0] - crop[1] < 0.5 || 1 - crop[2] - crop[3] < 0.5) return "";
  if (crop.every((v) => v === 0)) return "";
  return JSON.stringify(crop);
}

// Scale and move the video so the cropped area fills its box.
export function applyCrop(video, cropJson) {
  if (!cropJson) { video.style.transform = ""; return; }
  const [t, b, l, r] = JSON.parse(cropJson);
  const box = video.parentElement.getBoundingClientRect();
  const vw = video.videoWidth || 16, vh = video.videoHeight || 9;
  // Size of the picture as shown with object-fit: contain.
  const s0 = Math.min(box.width / vw, box.height / vh);
  const dw = vw * s0, dh = vh * s0;
  const cw = dw * (1 - l - r), ch = dh * (1 - t - b);
  const s = Math.min(box.width / cw, box.height / ch);
  const dx = ((l - r) / 2) * dw, dy = ((t - b) / 2) * dh;
  video.style.transform = `scale(${s}) translate(${-dx}px, ${-dy}px)`;
}

export function toggleFullscreen(el) {
  if (document.fullscreenElement) document.exitFullscreen();
  else if (el.requestFullscreen) el.requestFullscreen();
  else if (el.webkitEnterFullscreen) el.webkitEnterFullscreen();
}

export function togglePip(video) {
  if (document.pictureInPictureElement) document.exitPictureInPicture();
  else if (video.requestPictureInPicture) video.requestPictureInPicture();
}

// Show the text track with this id (or none when id is "").
// Moves every line of a subtitle track (the timing control).
export function shiftTextTrack(video, id, seconds) {
  const el = [...video.querySelectorAll('track')].find((e) => e.id === id);
  if (!el || !el.track || !el.track.cues) return;
  for (const c of [...el.track.cues]) {
    c.startTime = Math.max(0, c.startTime + seconds);
    c.endTime = Math.max(0, c.endTime + seconds);
  }
}

export function showTextTrack(video, id) {
  for (const t of video.textTracks) {
    const el = [...video.querySelectorAll('track')].find((e) => e.track === t);
    t.mode = el && el.id === id && id !== '' ? 'showing' : 'disabled';
  }
}
