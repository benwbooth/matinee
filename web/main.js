import * as desktop from "./desktop.js";
import * as push from "./push.js";
import * as player from "./player.js";

const $ = (id) => document.getElementById(id);
const sheet = $("sheet"),
  content = $("content"),
  form = $("signin");
const owner = () => me?.role === "owner";
const adult = () => owner() || me?.role === "adult";
let app,
  me,
  setup,
  page,
  title,
  season,
  current,
  target,
  total,
  offset,
  revision = 0;
let nextEpisode,
  sourceRevision = 0;
let sort = "title",
  query = "",
  dates = 0,
  activeVideo;
const icons = {
  home: "M3 10 12 3 21 10V21H15V14H9V21H3Z",
  discover: "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M16 8l-3 6-5 2 3-6z",
  movies: "M3 4h18v16H3zM7 4v16M17 4v16M3 9h4m10 0h4M3 15h4m10 0h4",
  shows: "M2 5h20v13H2zM8 21h8",
  sports:
    "M7 3h10v6a5 5 0 0 1-10 0zM7 5H3q0 7 5 7m9-7h4q0 7-5 7M12 14v6m-5 1h10",
  calendar: "M3 5h18v16H3zM7 3v4m10-4v4M3 10h18",
  history: "M3 12a9 9 0 1 0 2-6L3 9m0-6v6h6m3-2v6l4 2",
  requests: "M3 4h18v13H9l-6 4zM7 9h10M7 13h6",
  downloads: "M12 3v12m-5-5 5 5 5-5M3 16v5h18v-5",
  server: "M3 7h5m4 0h9M3 17h10m4 0h4M8 4h4v6H8zM13 14h4v6h-4z",
  menu: "M3 5h18M3 12h18M3 19h18",
  back: "m15 5-7 7 7 7",
  refresh: "M20 10a8 8 0 1 0 0 5M20 4v6h-6",
  play: "M6 4v16l14-8z",
  restart: "M5 5v14M19 5v14L7 12z",
  find: "M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0M15 15l6 6",
  manage: "M5 12h.1m6.9 0h.1m6.9 0h.1",
  stream: "M2 8q10-8 20 0M5 12q7-6 14 0M8 16q4-3 8 0M12 20h.01",
  mark: "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0",
  checked: "M3 12l6 6L21 5",
  close: "M5 5l14 14M19 5 5 19",
};
function icon(b, key, tip, only = true) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS(svg.namespaceURI, "path");
  path.setAttribute("d", icons[key]);
  svg.append(path);
  if (only) {
    b.replaceChildren();
    b.setAttribute("aria-label", tip);
  }
  b.prepend(svg);
  b.title = tip;
  b.classList.add(key);
}
function add(parent, tag, cls = "", text = "") {
  const n = document.createElement(tag);
  n.className = cls;
  n.textContent = text ?? "";
  parent.append(n);
  return n;
}
function message(text) {
  const box = sheet.open ? sheet.querySelector(".notice") : $("status");
  box.textContent = text;
  box.hidden = !text;
}
function report(e) {
  if (e.name !== "AbortError") message(e.message);
}
function action(fn) {
  return async function () {
    if (this.disabled) return;
    this.disabled = true;
    try {
      await fn();
    } catch (e) {
      report(e);
    } finally {
      this.disabled = false;
    }
  };
}
function clone(parent, name) {
  const node = $("templates")
    .content.querySelector("." + name)
    .cloneNode(true);
  parent.append(node);
  return node;
}
function button(parent, text, fn, cls = "") {
  const b = clone(parent, cls === "poster" ? "poster" : "control");
  b.textContent = text;
  if (cls) b.className = "ben-btn " + cls;
  b.type = "button";
  b.onclick = action(fn);
  return b;
}
function picker(parent, options, value, change, label) {
  const el = add(parent, "select");
  el.setAttribute("aria-label", label);
  for (const [key, name] of options) el.add(new Option(name, key));
  el.value = value;
  el.onchange = () => change(el.value);
  return el;
}
function popup(name) {
  if (sheet.open) sheet.close();
  sheet.replaceChildren();
  const head = add(sheet, "header");
  add(head, "h2", "", name);
  icon(
    button(head, "", () => sheet.close()),
    "close",
    "Close",
  );
  add(sheet, "p", "notice").hidden = true;
  sheet.showModal();
}
async function api(
  path,
  body,
  method = body === undefined ? "GET" : "POST",
  keepalive = false,
) {
  const res = await fetch("/api/" + path, {
    method,
    keepalive,
    headers: body === undefined ? {} : { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
  const text = await res.text();
  if (!res.ok) {
    if (res.status === 401 && me && path !== "switch") login(false);
    if (res.status === 429)
      throw Error("Too many attempts. Wait a few minutes and try again.");
    if (res.status >= 500 || /^\s*</.test(text))
      throw Error(
        "Matinee is temporarily unavailable. Try again in a few seconds.",
      );
    throw Error(text || "Request failed (" + res.status + ")");
  }
  return text ? JSON.parse(text) : null;
}
function login(first) {
  revision++;
  me = null;
  setup = first;
  current = null;
  $("streams").replaceChildren();
  $("profile").textContent = "Profile";
  $("search").value = query = "";
  if (sheet.open) sheet.close();
  content.replaceChildren();
  $("workspace").hidden = true;
  form.hidden = false;
  for (const id of ["name", "confirm"]) {
    $(id + "Label").hidden = $(id).hidden = $(id).disabled = !first;
  }
  $("loginTitle").textContent = first ? "Set up Matinee" : "Sign in to Matinee";
  $("submit").textContent = first ? "Create Account" : "Sign In";
  $("password").autocomplete = first ? "new-password" : "current-password";
  $("password").value = $("confirm").value = "";
  message("");
}
form.onsubmit = async (event) => {
  event.preventDefault();
  if ($("submit").disabled) return;
  $("submit").disabled = true;
  try {
    const password = $("password").value,
      username = $("user").value.trim().toLowerCase();
    if (setup && password !== $("confirm").value)
      throw Error("The passwords do not match.");
    const user = await api(
      setup ? "setup" : "login",
      setup
        ? { username, password, display_name: $("name").value.trim() }
        : { username, password, device: "Matinee Web" },
    );
    form.reset();
    signedIn(user || (await api("me")));
  } catch (e) {
    report(e);
  } finally {
    $("submit").disabled = false;
  }
};
function signedIn(user) {
  me = user;
  form.hidden = true;
  $("workspace").hidden = false;
  $("profile").textContent =
    user.display_name + (user.private ? " · Private" : "");
  for (const [id, spec] of Object.entries(desktop.navigation))
    $("nav-" + id).hidden = spec.owner && !owner();
  navigate();
}
function go(to) {
  if (location.hash !== "#" + to)
    history.pushState({ matinee: true }, "", "#" + to);
  navigate();
}
function navigate() {
  if (!me) return;
  const [key, id] = location.hash.slice(1).split("/");
  page =
    Object.hasOwn(desktop.navigation, key) ||
    ["profile", "title", "search"].includes(key)
      ? key
      : "home";
  title = Number(id);
  season = null;
  dates = 0;
  sort = "title";
  offset = 0;
  if (page !== "search") query = $("search").value = "";
  $("workspace").classList.remove("open");
  if (sheet.open) sheet.close();
  for (const b of document.querySelectorAll("[data-action]"))
    b.classList.toggle("active", b.dataset.action === page);
  $("heading").textContent =
    $("nav-" + page)?.textContent ||
    { title: "Details", profile: "Profiles", search: "Search" }[page];
  $("back").hidden = page === "home";
  content.scrollTop = 0;
  load();
}
function load() {
  revision++;
  message("Loading…");
  content.replaceChildren();
  $("streams").replaceChildren();
  app.route();
}
function date(days) {
  const d = new Date();
  d.setDate(d.getDate() + days);
  return d.toLocaleDateString("sv-SE");
}
async function receive(path) {
  const rev = revision;
  if (page === "title") path += title;
  if (path.startsWith("/api/library?"))
    path += "&" + new URLSearchParams({ sort, offset, limit: 120, q: query });
  if (page === "calendar")
    path += "?start=" + date(dates - 7) + "&end=" + date(dates + 29);
  try {
    const data = await api(path.slice(5));
    if (rev !== revision || !me) return;
    current = data;
    message("");
    draw();
  } catch (e) {
    if (rev === revision) report(e);
  }
}
const handles = [null],
  put = (x) => handles.push(x) - 1;
const decoder = new TextDecoder();
const read = (p, len) =>
  decoder.decode(new Uint8Array(app.memory.buffer, p, Number(len)));
const env = {
  at_page: (p, n) => page === read(p, n),
  owner,
  adult,
  request: (p, n) => receive(read(p, n)),
  count: (i) => handles[i]?.length || 0,
  item: (i, k) => put(handles[i][k]),
  field: (i, p, n) => put(handles[i]?.[read(p, n)]),
  present: (i) => !!handles[i],
  downloaded: (i) => desktop.playable(handles[i]),
  selected: (i) => handles[i].season === season,
  show: (p, n, i) => show(read(p, n), handles[i]),
};
function draw() {
  content.replaceChildren();
  target = content;
  handles.length = 1;
  try {
    app.render(put(current));
  } finally {
    handles.length = 1;
  }
}
function picture(parent, src, width) {
  if (!src) return;
  const img = add(parent, "img");
  img.alt = "";
  img.loading = "lazy";
  img.onerror = () => img.remove();
  img.src = "/api/img?src=" + encodeURIComponent(src) + "&w=" + width;
}
function line(...xs) {
  return xs.filter(Boolean).join("  ·  ");
}
async function openCard(it) {
  let id = it.title_id || it.id;
  if (!id) {
    if (!adult()) {
      popup(it.name);
      button(sheet, "Request", async () => {
        const {
          kind,
          tmdb_id,
          tvdb_id,
          imdb_id,
          name,
          year,
          poster,
          overview,
        } = it;
        await api("requests", {
          kind,
          tmdb_id,
          tvdb_id,
          imdb_id,
          name,
          year,
          poster,
          overview,
        });
        sheet.close();
        message("Requested.");
      });
      return;
    }
    const { kind, tmdb_id, tvdb_id, imdb_id } = it;
    id = await api("discover/open", { kind, tmdb_id, tvdb_id, imdb_id });
  }
  go("title/" + id);
}
function hero(card, detail) {
  const h = add(content, "section", detail ? "hero detail" : "hero");
  picture(h, card.fanart || card.poster, 1280);
  if (detail && card.poster) picture(add(h, "div", "cover"), card.poster, 360);
  const block = add(h, "div", "heroText");
  add(
    block,
    "small",
    "",
    detail
      ? line(
          card.year,
          card.certification,
          desktop.duration(detail.runtime),
          ...(detail.genres || []),
        )
      : card.subtitle || "Featured",
  );
  add(block, "h1", "", card.title);
  if (detail) add(block, "p", "", detail.overview);
  const actions = add(block, "div", "actions");
  const series = card.kind === "series" || detail?.episodes?.length;
  const next = detail && desktop.upNextEpisode(detail, series);
  nextEpisode = next;
  const ep = next?.id || card.episode_id;
  const req = ep ? { episode_id: ep } : { title_id: card.id };
  if (
    !card.locked &&
    (next
      ? desktop.playable(next)
      : card.playable || (card.kind !== "series" && card.files > 0))
  ) {
    button(
      actions,
      (next?.position || card.position ? "Resume" : "Play") +
        (next ? " " + desktop.episodeCode(next.season, next.number) : ""),
      () => play(req),
      "primary",
    );
  }
  if (!detail) button(actions, "Details", () => openCard(card));
  else {
    if (!card.locked) {
      const watched = series
        ? detail.episodes.length > 0 && detail.episodes.every((e) => e.played)
        : card.watched >= 1;
      button(actions, watched ? "Mark unwatched" : "Mark watched", async () => {
        await api("watched", { title_id: card.id, played: !watched });
        load();
      });
      if (adult() && !series) button(actions, "Streams", () => streams(req));
    }
    if (series && !card.locked && (!detail.monitored || owner())) {
      button(actions, "Watch / Download ▾", () => {
        popup("Watch / Download");
        for (const [monitor, label] of Object.entries({
          all: "All seasons",
          latest: "Current season",
          future: "Upcoming episodes",
          none: "Stop monitoring",
        })) {
          if (!detail.monitored && monitor === "none") continue;
          button(sheet, label, async () => {
            if (detail.monitored)
              await api(
                "acquire/title/" + card.id,
                { monitor, search: monitor !== "none" },
                "PATCH",
              );
            else await api("requests", { title_id: card.id, monitor });
            sheet.close();
            load();
          });
        }
      });
    } else if (card.locked || !card.files)
      button(actions, "Request", async () => {
        await api("requests", { title_id: card.id });
        message("Requested.");
      });
    if (owner() && !series && card.files)
      button(actions, "Manage", () => manage(null));
  }
}
let controls, badge;
function show(kind, x) {
  switch (kind) {
    case "forbidden":
      message("This page is unavailable for your profile.");
      break;
    case "featured": {
      const it = desktop.featured(x);
      if (it) hero(it);
      break;
    }
    case "shelf":
      add(content, "h2", "", x.title);
      target = add(content, "div", "shelf");
      break;
    case "grid": {
      const bar = add(content, "div", "bar");
      total = x.total;
      add(bar, "small", "", total + " titles");
      picker(
        bar,
        [
          ["title", "Title"],
          ["added", "Recently added"],
          ["year", "Year"],
          ["rating", "Rating"],
        ],
        sort,
        (v) => {
          sort = v;
          offset = 0;
          load();
        },
        "Sort",
      );
      target = add(content, "div", "grid");
      break;
    }
    case "poster": {
      const card = button(target, "", () => openCard(x), "poster"),
        art = add(card, "div", "art");
      if (x.poster) picture(art, x.poster, 360);
      else art.textContent = x.title || x.name;
      if (x.watched > 0) {
        const bar = add(art, "progress");
        bar.value = x.watched;
        bar.max = 1;
      }
      add(card, "strong", "", x.title || x.name);
      add(card, "small", "", x.subtitle || line(x.year, x.status));
      break;
    }
    case "pagination": {
      const bar = add(content, "div", "bar");
      for (const step of [-120, 120])
        if (offset + step >= 0 && offset + step < total)
          button(bar, step < 0 ? "Previous" : "Next", () => {
            offset += step;
            content.scrollTop = 0;
            load();
          });
      break;
    }
    case "details":
      hero(x.card, x);
      break;
    case "sources": {
      if (!x.card.locked && matchMedia("(min-width:1150px)").matches) {
        const ep = nextEpisode || x.episodes?.[0];
        if (ep || x.card.kind !== "series")
          streams(ep ? { episode_id: ep.id } : { title_id: title }, true).catch(
            report,
          );
      }
      break;
    }
    case "seasons": {
      const seasons = [...new Set(x.map((e) => e.season))];
      season ??= desktop.upNextEpisode(current, true)?.season ?? seasons[0];
      const bar = add(content, "div", "bar");
      picker(
        bar,
        seasons.map((n) => [n, n ? "Season " + n : "Specials"]),
        season,
        (n) => {
          season = Number(n);
          draw();
        },
        "Season",
      );
      if (owner()) {
        const monitored = x.some((e) => e.season === season && e.monitored);
        button(
          bar,
          monitored ? "Stop monitoring" : "Monitor season",
          async () => {
            await api(
              "acquire/title/" + title + "/season/" + season,
              { monitored: !monitored, search: !monitored },
              "PATCH",
            );
            load();
          },
        );
      }
      if (!current.card.locked) {
        const played = x
          .filter((e) => e.season === season)
          .every((e) => e.played);
        button(
          bar,
          played ? "Mark season unwatched" : "Mark season watched",
          async () => {
            await api("watched", { title_id: title, season, played: !played });
            load();
          },
        );
      }
      break;
    }
    case "episode": {
      const row = clone(content, "episode"),
        copy = row.querySelector(".copy");
      badge = row.querySelector(".badge");
      badge.hidden = true;
      if (nextEpisode?.id === x.id) row.classList.add("next");
      if (adult() && !current.card.locked)
        row.onclick = (e) => {
          if (!e.target.closest("button"))
            streams(
              { episode_id: x.id },
              matchMedia("(min-width:1150px)").matches,
            ).catch(report);
        };
      row.querySelector(".episodeName").textContent =
        x.number + ". " + (x.name || "Episode " + x.number);
      row.querySelector(".overview").textContent = x.overview;
      if (x.runtime && x.position) {
        const bar = add(copy, "progress");
        bar.max = x.runtime * 60;
        bar.value = x.position;
      }
      row.querySelector(".aired").textContent = line(
        x.air_date,
        desktop.duration(x.runtime),
      );
      controls = row.querySelector(".controls");
      break;
    }
    case "badge":
      badge.hidden = false;
      break;
    case "mark":
    case "restart":
    case "play":
    case "manage":
    case "find":
    case "stream": {
      if (current.card.locked) break;
      const req = { episode_id: x.id };
      const fn = {
        mark: async () => {
          await api("watched", { ...req, played: !x.played });
          load();
        },
        restart: () => play({ ...req, start: 0 }),
        play: () => play(req),
        manage: () => manage(x),
        find: () => find(x),
        stream: () => streams(req),
      }[kind];
      icon(
        button(controls, "", fn),
        kind === "mark" && x.played ? "checked" : kind,
        kind === "mark"
          ? x.played
            ? "Mark unwatched"
            : "Mark watched"
          : desktop.episodeTips(x)[kind],
      );
      break;
    }
    case "speed": {
      const bar = add(content, "div", "bar");
      add(bar, "small", "", x.guard || x.speed?.reason || "Download speed");
      picker(
        bar,
        [
          ["auto", "Auto"],
          ["full", "Full"],
          ["slow", "Slow"],
        ],
        x.speed?.mode || "auto",
        (mode) => api("downloads/speed", { mode }).then(load).catch(report),
        "Speed",
      );
      break;
    }
    case "preferences":
      if (push.pushSupport() === "ok")
        button(content, "Enable notifications", async () => {
          const subscription = JSON.parse(
            await push.enablePush(await api("push/key")),
          );
          await api("push/subscribe", {
            ...subscription,
            label: push.deviceLabel(),
          });
          message("Notifications enabled.");
        });
      break;
    case "settings":
      settings(x);
      break;
    case "entry":
    case "download":
      entry(x);
      break;
    case "finish":
      if (page === "calendar") {
        const nav = add(content, "div", "bar");
        content.prepend(nav);
        button(nav, "Previous", () => {
          dates -= 36;
          load();
        });
        add(nav, "small", "", date(dates - 7) + " – " + date(dates + 28));
        button(nav, "Next", () => {
          dates += 36;
          load();
        });
      }
      if (page === "profile" && adult())
        button(
          content,
          me.private ? "Turn off private mode" : "Private mode",
          async () => signedIn(await api("me/private", { on: !me.private })),
        );
      if (!content.querySelector(".poster,.entry,.hero,.setting"))
        add(
          content,
          "p",
          "empty",
          page === "home"
            ? "Your library is empty. Open Discover to find something to watch."
            : "Nothing here yet.",
        );
  }
}
let edits, filter, advanced;
function settings() {
  edits = {};
  const bar = add(content, "div", "bar sticky");
  filter = add(bar, "input");
  filter.placeholder = "Filter settings";
  const label = add(bar, "label", "", "Advanced ");
  advanced = add(label, "input");
  advanced.type = "checkbox";
  button(
    bar,
    "Save",
    async () => {
      if (!Object.keys(edits).length) return;
      current = await api("settings", edits, "PATCH");
      draw();
      message("Saved.");
    },
    "primary",
  );
  filter.oninput = advanced.onchange = () => {
    for (const n of content.querySelectorAll(".setting"))
      n.hidden =
        (!advanced.checked && desktop.isAdvanced(n.dataset.key)) ||
        !(n.innerText + " " + n.dataset.key)
          .toLowerCase()
          .includes(filter.value.toLowerCase());
  };
}
function setting(s) {
  const row = add(content, "label", "setting"),
    copy = add(row, "div", "copy");
  row.dataset.key = s.key;
  row.hidden = desktop.isAdvanced(s.key);
  add(copy, "small", "", s.section);
  add(copy, "strong", "", s.label);
  add(copy, "p", "", s.help);
  const k = s.kind?.type;
  if (k === "choice") {
    picker(row, s.kind.options, s.value, (v) => (edits[s.key] = v), s.label);
    return;
  }
  const input = add(row, k === "list" ? "textarea" : "input");
  if (k === "toggle") {
    input.type = "checkbox";
    input.checked = s.value;
  } else if (k === "secret") {
    input.type = "password";
    input.autocomplete = "new-password";
    input.placeholder = s.value ? "Saved · Type to replace" : "Not set";
  } else {
    if (k === "number") {
      input.type = "number";
      input.min = s.kind.min;
      input.max = s.kind.max;
    }
    input.value = k === "list" ? s.value.join("\n") : s.value;
  }
  input.oninput = () => {
    if (k === "number" && !input.checkValidity()) {
      delete edits[s.key];
      input.reportValidity();
      return;
    }
    if ((k === "number" || k === "secret") && !input.value) {
      delete edits[s.key];
      return;
    }
    edits[s.key] =
      k === "toggle"
        ? input.checked
        : k === "list"
          ? input.value.split("\n").filter(Boolean)
          : k === "number"
            ? input.valueAsNumber
            : input.value;
  };
}
function entry(x) {
  if (page === "server") return setting(x);
  const row = add(content, "article", "entry"),
    copy = add(row, "div", "copy");
  if (page === "profile") {
    add(copy, "strong", "", x.display_name);
    add(copy, "small", "", x.role);
    if (x.id === me.id) add(row, "span", "badge", "Current");
    else
      button(row, "Switch", async () => {
        const change = async (secret) => {
          const user = await api("switch", { id: x.id, secret });
          sheet.close();
          signedIn(user);
          go("home");
        };
        if (!x.locked) return change("");
        popup(x.display_name);
        const input = add(sheet, "input");
        input.placeholder = "PIN or password";
        input.type = "password";
        input.focus();
        button(sheet, "Switch", () => change(input.value), "primary");
      });
    return;
  }
  const name = x.title || x.name;
  if (x.title_id) button(copy, name, () => go("title/" + x.title_id), "link");
  else add(copy, "strong", "", name);
  if (page === "downloads") {
    add(
      copy,
      "small",
      "",
      line(
        x.error || x.state,
        x.source,
        desktop.size(x.size),
        desktop.size(x.speed) + "/s",
      ),
    );
    const progress = add(copy, "progress");
    progress.max = 1;
    progress.value = x.progress;
    const paused = /pause|stop/i.test(x.state);
    button(row, paused ? "Resume" : "Pause", async () => {
      if (x.source === "qbittorrent") {
        const endpoint = paused ? "start" : "stop";
        const res = await fetch("/api/qbit/torrents/" + endpoint, {
          method: "POST",
          body: new URLSearchParams({
            hashes: String(x.id).replace(/^qbit:/, ""),
          }),
        });
        if (!res.ok) throw Error("Unable to update the torrent.");
      } else
        await api(
          "downloads/debrid/" +
            String(x.id).replace(/^\D+/, "") +
            "/" +
            (paused ? "resume" : "pause"),
          null,
        );
      load();
    });
  } else if (page === "requests") {
    add(copy, "small", "", line(x.user_name, x.status, x.reason));
    if (owner() && x.status === "pending")
      for (const label of ["Approve", "Deny"])
        button(row, label, async () => {
          await api("requests/" + x.id + "/" + label.toLowerCase(), {
            follow: true,
            reason: "",
          });
          load();
        });
  } else if (page === "calendar")
    add(copy, "small", "", line(x.start, x.subtitle, x.status));
  else {
    add(copy, "small", "", line(x.episode, x.device, x.last_seen));
    if (adult())
      button(row, "Remove", async () => {
        if (confirm("Remove this history entry?")) {
          await api("me/history/" + x.id, undefined, "DELETE");
          load();
        }
      });
  }
}
async function find(ep) {
  message("Searching indexers…");
  const r = await api("acquire/search-now", {
    title_id: title,
    episode_ids: ep ? [ep.id] : [],
  });
  message(r.took ? "Downloading " + r.took : r.message);
}
function manage(ep) {
  popup(ep ? desktop.episodeCode(ep.season, ep.number) : current.card.title);
  button(sheet, "Search for a better copy", () => find(ep));
  if (ep)
    button(sheet, "Mark watched up to here", async () => {
      await api("watched", { episode_id: ep.id, played: true, up_to: true });
      sheet.close();
      load();
    });
  for (const replace of [true, false]) {
    const text = replace ? "Delete and download another" : "Delete file";
    button(
      sheet,
      text,
      async () => {
        if (!confirm(text + "? The file will be removed from disk.")) return;
        await api("acquire/delete-file", {
          ...(ep ? { episode_id: ep.id } : { title_id: title }),
          blocklist: replace,
          search: replace,
        });
        sheet.close();
        load();
      },
      "danger",
    );
  }
}
async function streams(req, side = false) {
  const rev = ++sourceRevision;
  const parent = side ? $("streams") : sheet;
  if (side) {
    parent.replaceChildren();
    add(parent, "h2", "", "Streams");
  } else popup("Streams");
  const ep = current.episodes?.find((e) => e.id === req.episode_id);
  if (ep)
    add(
      parent,
      "small",
      "",
      line(desktop.episodeCode(ep.season, ep.number), ep.name),
    );
  if (ep ? desktop.playable(ep) : current.card.files) {
    const file = ep?.file || current.files?.find((f) => f.present);
    const disk = button(
      parent,
      "▶  On your drive",
      () => play(req),
      "source local",
    );
    if (file)
      add(
        disk,
        "small",
        "",
        line(
          file.resolution,
          file.video_codec,
          file.audio_codec,
          desktop.size(file.size),
        ),
      );
  }
  const note = add(parent, "p", "note"),
    list = add(parent, "div", "sources");
  const valid = () =>
    rev === sourceRevision && (side || sheet.open) && list.isConnected;
  do {
    note.textContent = "Looking for streams…";
    const r = await api(
      "sources?" + new URLSearchParams({ ...req, device: "computer" }),
    );
    if (!valid()) return;
    list.replaceChildren();
    for (const s of r.sources) {
      const row = add(list, "div", "release");
      const b = button(
        row,
        s.title,
        () => play({ ...req, source: desktop.ref(s) }),
        "source",
      );
      if (owner())
        icon(
          button(row, "", async () => {
            if (
              !confirm(
                "Download this release? This can replace the file on your drive.",
              )
            )
              return;
            const result = await api("acquire/grab", {
              title_id: title,
              episode_ids: ep ? [ep.id] : [],
              source: desktop.ref(s),
              size: s.size || 0,
              cached: !!s.cached,
            });
            message(result.message);
          }),
          "downloads",
          "Download this release",
        );
      add(
        b,
        "small",
        "",
        line(
          s.cached ? "Instant" : "",
          desktop.quality(s),
          desktop.size(s.size),
        ),
      );
    }
    if (r.done) {
      note.textContent = r.sources.length ? "" : "No streams available.";
      return;
    }
    await new Promise((resolve) => setTimeout(resolve, 1500));
  } while (valid());
}
async function play(req) {
  popup("Player");
  const video = add(sheet, "video");
  video.controls = true;
  video.playsInline = true;
  const alive = () => sheet.open && video.isConnected;
  let info;
  do {
    message("Preparing playback…");
    info = await api("play", {
      title_id: page === "title" ? title : undefined,
      ...req,
      vod_hls: true,
      caps: JSON.parse(player.clientCaps()),
    });
    if (!alive()) {
      if (info.session)
        await api(
          "play/" + encodeURIComponent(info.session),
          undefined,
          "DELETE",
        );
      return;
    }
    if (!info.fetching) break;
    message("Fetching this release…");
    await new Promise((resolve) => setTimeout(resolve, 4000));
  } while (alive());
  if (!alive()) return;
  if (!info.url) throw Error("No playable stream was returned.");
  message("");
  sheet.querySelector("h2").textContent = info.title;
  const start = info.hls ? info.start || 0 : 0;
  const progress = (ended = false) =>
    api(
      "progress",
      {
        file_id: info.file_id,
        position: start + video.currentTime,
        duration: info.duration || video.duration || 0,
        session: info.session,
        ended,
      },
      "POST",
      true,
    );
  const timer = setInterval(() => {
    if (video.readyState) progress().catch(report);
  }, 15000);
  let ended = false;
  const stop = () => {
    if (activeVideo !== video) return;
    activeVideo = null;
    clearInterval(timer);
    if (!ended && video.readyState) progress().catch(report);
    player.detach(video);
    if (info.session)
      api(
        "play/" + encodeURIComponent(info.session),
        undefined,
        "DELETE",
        true,
      ).catch(report);
    window.removeEventListener("pagehide", stop);
  };
  activeVideo = video;
  sheet.addEventListener("close", stop, { once: true });
  window.addEventListener("pagehide", stop);
  video.onended = () => {
    ended = true;
    progress(true).catch(report);
  };
  video.onerror = () =>
    message(player.playError(video) || "This browser cannot play the stream.");
  await player.attach(
    video,
    info.url,
    info.hls,
    Math.max(0, (req.start ?? info.resume ?? 0) - start),
  );
  if (!alive()) return;
  for (const track of info.subtitles || [])
    if (track.url) {
      const t = add(video, "track");
      t.kind = "subtitles";
      t.src = track.url;
      t.label = track.title || track.language;
      t.srclang = track.language || "und";
    }
  try {
    await video.play();
  } catch (e) {
    if (e.name !== "NotAllowedError") throw e;
  }
}
async function boot() {
  const response = await fetch("/matinee.ben.wasm");
  if (!response.ok) throw Error("Unable to load Matinee. Please reload.");
  app = (await WebAssembly.instantiate(await response.arrayBuffer(), { env }))
    .instance.exports;
  for (const [id, n] of Object.entries(desktop.navigation)) {
    const b = $("nav-" + id);
    icon(b, id, n.tip, false);
    b.onclick = () => go(id);
  }
  for (const id of ["menu", "back", "refresh"])
    icon($(id), id, $(id).textContent);
  $("menu").onclick = () => $("workspace").classList.toggle("open");
  $("back").onclick = () =>
    history.state?.matinee ? history.back() : go("home");
  $("refresh").onclick = load;
  $("logout").onclick = action(async () => {
    await api("logout", null);
    login(false);
    go("home");
  });
  $("profile").onclick = () => go("profile");
  let debounce;
  $("search").oninput = () => {
    clearTimeout(debounce);
    debounce = setTimeout(() => {
      query = $("search").value.trim();
      go(query ? "search" : "home");
    }, 280);
  };
  window.onhashchange = navigate;
  const state = await api("setup");
  if (state.needs_setup) return login(true);
  const user = await fetch("/api/me");
  if (user.status === 401) return login(false);
  if (!user.ok)
    throw Error("Matinee is temporarily unavailable. Reload in a few seconds.");
  signedIn(await user.json());
}
boot().catch(report);
