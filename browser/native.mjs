// Browser services for the desktop BenUI scene. This file contains no view/layout code.
import { BrowserMedia } from "./benui/media.mjs";
export function register(runtime, renderer, options = {}) {
  renderer.options.hideNativeScrollbars = true;
  runtime.registerNative("Matinee", (node) => {
    node.visual = false;
    for (const name of ["asyncReply", "notify", "streamSyncDone"])
      node.event(name);
    const settingsKey = "matinee-desktop.settings";
    let settings = JSON.parse(localStorage.getItem(settingsKey) || "{}");
    const requests = new Set();
    node.disposers.push(() => {
      for (const controller of requests) controller.abort();
      requests.clear();
      if (node.wakeLock) node.wakeLock.release();
    });
    for (const [key, value] of Object.entries({
      server: location.origin,
      signedIn: false,
      starting: false,
      meJson: "{}",
      settingsJson: JSON.stringify(settings),
    }))
      node.values.set(key, value);
    const request = async (
      method,
      path,
      body = "",
      contentType = "application/json",
    ) => {
      const controller = new AbortController();
      requests.add(controller);
      try {
        const url = new URL(path, location.origin);
        if (url.origin !== location.origin)
          throw new Error("This web app connects to its own Matinee server.");
        const response = await fetch(url, {
          method,
          credentials: "same-origin",
          headers: body ? { "Content-Type": contentType } : {},
          body: body || undefined,
          signal: controller.signal,
        });
        const text = await response.text();
        let data = null;
        try {
          data = text ? JSON.parse(text) : null;
        } catch {
          data = text;
        }
        if (response.status === 401) node.set("signedIn", false);
        return {
          ok: response.ok,
          status: response.status,
          data,
          error: response.ok
            ? ""
            : data?.error || data?.message || text || response.statusText,
        };
      } catch (error) {
        return { ok: false, status: 0, data: null, error: error.message };
      } finally {
        requests.delete(controller);
      }
    };
    const reply = (key, promise) =>
      promise.then((result) => {
        if (node.alive) node.event("asyncReply")(key, JSON.stringify(result));
      });
    const session = (data) => {
      node.set("meJson", JSON.stringify(data));
      node.set("signedIn", true);
    };
    Object.assign(node.methods, {
      start: async () => {
        node.set("starting", true);
        const result = await request("GET", "/api/me");
        if (result.ok) session(result.data);
        node.set("starting", false);
      },
      probe: (key, server) =>
        reply(
          key,
          request("GET", new URL("/api/setup", server || location.origin)),
        ),
      signIn: (key, server, username, password, displayName) =>
        reply(
          key,
          (async () => {
            const setup = !!String(displayName || "").trim();
            const result = await request(
              "POST",
              setup ? "/api/setup" : "/api/login",
              JSON.stringify({
                username,
                password,
                ...(setup
                  ? { display_name: displayName }
                  : { device: "Matinee Web" }),
              }),
            );
            if (result.ok) session(result.data);
            return result;
          })(),
        ),
      signOut: async () => {
        await request("POST", "/api/logout");
        node.set("signedIn", false);
        node.set("meJson", "{}");
      },
      request: (key, method, path, body) =>
        reply(key, request(method, path, body)),
      postForm: (key, path, fields) =>
        reply(
          key,
          request(
            "POST",
            path,
            new URLSearchParams(JSON.parse(fields)).toString(),
            "application/x-www-form-urlencoded",
          ),
        ),
      setMe: (raw) => session(JSON.parse(raw)),
      url: (path) => new URL(path, location.origin).href,
      img: (src, width) =>
        src
          ? `/api/img?src=${encodeURIComponent(src)}&w=${Math.max(1, Number(width) || 300)}`
          : "",
      authHeader: () => "", // The browser attaches the existing HttpOnly session cookie.
      saveSettings: (raw) => {
        settings = JSON.parse(raw);
        localStorage.setItem(settingsKey, raw);
        node.set("settingsJson", raw);
      },
      env: (name) =>
        ({
          MATINEE_DEFAULT_SERVER: location.origin,
          MATINEE_DEFAULT_USER: "",
          ...options.env,
        })[name] || "",
      setIconTheme: (dark) => {
        document.documentElement.style.colorScheme = dark ? "dark" : "light";
      },
      hostName: () => location.hostname,
      inhibitIdle: async (active) => {
        if (active && navigator.wakeLock)
          node.wakeLock = await navigator.wakeLock.request("screen");
        else if (node.wakeLock) {
          await node.wakeLock.release();
          node.wakeLock = null;
        }
      },
      syncStreamSub: () => {
        throw new Error(
          "Streaming caption alignment requires the browser media adapter.",
        );
      },
    });
  });
  let player;
  runtime.registerNative("MpvPlayer", (node) => {
    node.visual = false;
    player = node;
    for (const name of ["mpvEvent", "propertyReply", "logMessage"])
      node.event(name);
    const media = document.createElement("video");
    node.media = media;
    media.playsInline = true;
    media.preload = "metadata";
    const playback = new BrowserMedia({
      element: media,
      allowCrossOrigin: true,
      onError: (error) => node.event("logMessage")("error", error.message),
    });
    Object.assign(media.style, {
      width: "100%",
      height: "100%",
      objectFit: "contain",
    });
    for (const [key, value] of Object.entries({
      handle: node.id,
      paused: true,
      position: 0,
      duration: 0,
      volume: 100,
      muted: false,
      speed: 1,
      eof: false,
      idle: true,
      seekable: false,
      buffering: false,
      title: "",
      path: "",
      videoWidth: 0,
      videoHeight: 0,
      hasVideo: false,
      albumArt: false,
      tracks: "[]",
      aid: 0,
      sid: 0,
      rotate: 0,
      chapters: "[]",
      audioDevices: "[]",
      audioDevice: "auto",
      info: "{}",
    }))
      node.values.set(key, value);
    const refresh = () => {
      node.set("paused", media.paused);
      node.set("position", media.currentTime || 0);
      node.set(
        "duration",
        Number.isFinite(media.duration) ? media.duration : 0,
      );
      node.set("videoWidth", media.videoWidth);
      node.set("videoHeight", media.videoHeight);
      node.set("hasVideo", media.videoWidth > 0);
      node.set("seekable", media.seekable.length > 0);
      node.set("idle", !media.currentSrc);
      node.set("eof", media.ended);
      node.set("volume", media.volume * 100);
      node.set("muted", media.muted);
    };
    for (const event of [
      "timeupdate",
      "durationchange",
      "loadedmetadata",
      "play",
      "pause",
      "volumechange",
      "ended",
      "seeked",
    ])
      media.addEventListener(event, refresh);
    media.addEventListener("loadeddata", () =>
      node.event("mpvEvent")("file-loaded", "{}"),
    );
    media.addEventListener("ended", () =>
      node.event("mpvEvent")("end-file", '{"reason":"eof"}'),
    );
    media.addEventListener("error", () =>
      node.event("logMessage")(
        "error",
        media.error?.message || "Video playback failed.",
      ),
    );
    const property = (name, value) => {
      if (name === "pause") {
        node.autoplay = !(value === "yes" || value === true);
        if (!node.autoplay) media.pause();
        else if (media.currentSrc)
          playback
            .play()
            .catch((e) => node.event("logMessage")("error", e.message));
      } else if (name === "volume")
        media.volume = Math.max(0, Math.min(1, Number(value) / 100));
      else if (name === "mute") media.muted = value === "yes" || value === true;
      else if (name === "speed") media.playbackRate = Number(value);
      else if (name === "start") node.startTime = Number(value) || 0;
      else if (name === "sid") {
        const selected = value === "no" ? -1 : Number(value) - 1;
        [...media.textTracks].forEach(
          (track, i) => (track.mode = i === selected ? "showing" : "disabled"),
        );
        node.set("sid", selected + 1);
      } else if (name === "sub-delay") node.subtitleDelay = Number(value) || 0;
      else if (name === "sub-scale")
        media.style.setProperty("--subtitle-scale", Number(value));
      else if (name === "sub-pos") {
        const position = Math.max(0, Math.min(100, Number(value)));
        for (const track of media.textTracks)
          for (const cue of track.cues ?? [])
            if ("line" in cue) {
              cue.snapToLines = false;
              cue.line = position;
            }
      } else if (name === "sub-margin-y")
        media.style.setProperty("--subtitle-margin", `${Number(value)}px`);
      else if (name === "http-header-fields") {
        if (value)
          throw new Error(
            "Browser video uses session cookies; arbitrary media headers are unavailable.",
          );
      } else if (
        [
          "display-fps-override",
          "hwdec",
          "interpolation",
          "video-sync",
          "vf",
          "tscale",
        ].includes(name)
      ) {
        node.event("logMessage")(
          "warn",
          `Native video option ${name} is unavailable in this browser.`,
        );
      } else throw new Error(`Unsupported browser video property: ${name}`);
      refresh();
    };
    node.methods.setProp = property;
    node.methods.command = (raw) => {
      const [command, ...args] = JSON.parse(raw);
      if (command === "loadfile") {
        node.set("path", args[0]);
        node.set("idle", false);
        playback
          .load(args[0], {
            start: node.startTime || 0,
            autoplay: node.autoplay !== false,
          })
          .catch((e) => node.event("logMessage")("error", e.message));
      } else if (command === "stop") playback.stop();
      else if (command === "seek")
        media.currentTime = Math.max(
          0,
          (args[1] === "relative" ? media.currentTime : 0) + Number(args[0]),
        );
      else if (command === "cycle" && args[0] === "pause")
        property("pause", media.paused ? "no" : "yes");
      else if (command === "sub-add") {
        const track = document.createElement("track");
        track.kind = "subtitles";
        track.src = args[0];
        track.label = args[2] || "Subtitles";
        track.srclang = args[3] || "en";
        track.default = args[1] === "select";
        media.append(track);
      } else throw new Error(`Unsupported browser video command: ${command}`);
      refresh();
    };
    node.methods.fetch = (key, name) =>
      node.event("propertyReply")(
        key,
        JSON.stringify({
          data:
            name === "track-list"
              ? JSON.parse(node.get("tracks"))
              : node.get(name),
        }),
      );
    node.methods.detectBars = (key) => {
      if (!media.videoWidth || !media.videoHeight || media.readyState < 2) {
        node.event("propertyReply")(key, "{}");
        return;
      }
      try {
        const scale = Math.min(1, 512 / media.videoWidth),
          w = Math.round(media.videoWidth * scale),
          h = Math.round(media.videoHeight * scale);
        const canvas = document.createElement("canvas");
        canvas.width = w;
        canvas.height = h;
        const context = canvas.getContext("2d", { willReadFrequently: true });
        context.drawImage(media, 0, 0, w, h);
        const pixels = context.getImageData(0, 0, w, h).data;
        const lit = (x, y) => {
          const p = (y * w + x) * 4;
          return Math.max(pixels[p], pixels[p + 1], pixels[p + 2]) > 24;
        };
        const row = (y) => {
          let count = 0;
          for (let x = 0; x < w; x++) if (lit(x, y)) count++;
          return count > w * 0.03;
        };
        const column = (x) => {
          let count = 0;
          for (let y = 0; y < h; y++) if (lit(x, y)) count++;
          return count > h * 0.03;
        };
        let x0 = 0,
          y0 = 0,
          x1 = w,
          y1 = h;
        while (y0 < h / 4 && !row(y0)) y0++;
        while (y1 > h * 0.75 && !row(y1 - 1)) y1--;
        while (x0 < w / 4 && !column(x0)) x0++;
        while (x1 > w * 0.75 && !column(x1 - 1)) x1--;
        const original = (value) => Math.round(value / scale);
        node.event("propertyReply")(
          key,
          JSON.stringify({
            "lavfi.cropdetect.x": original(x0),
            "lavfi.cropdetect.y": original(y0),
            "lavfi.cropdetect.w": original(x1 - x0),
            "lavfi.cropdetect.h": original(y1 - y0),
            frame_w: media.videoWidth,
            frame_h: media.videoHeight,
          }),
        );
      } catch (error) {
        node.event("logMessage")(
          "error",
          `Could not inspect the video frame: ${error.message}`,
        );
        node.event("propertyReply")(key, "{}");
      }
    };
    node.disposers.push(() => playback.dispose());
  });
  runtime.registerNative("MpvGlView", (node) => {
    node.values.set("ready", true);
    runtime.bind(node, "@video", () => {
      node.player =
        [...runtime.nodes].find(
          (n) => n.type === "MpvPlayer" && n.id === node.get("handle"),
        ) ?? player;
      return node.player;
    });
  });
  renderer.native.set("MpvGlView", (node) => {
    const container = document.createElement("div");
    const attach = () => {
      if (node.player?.media) container.replaceChildren(node.player.media);
    };
    attach();
    node.event("handleChanged").connect(attach);
    return container;
  });
}
