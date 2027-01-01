// Run with Node 24, Playwright and ffmpeg. Only the local, throwaway instance
// receives credentials or mutations. --live checks public assets and sign-in.
if (process.argv.includes("--shared")) {
  const result = require("node:child_process").spawnSync(
    process.execPath,
    [require("node:path").join(__dirname, "test-shared.cjs")],
    { stdio: "inherit", env: process.env },
  );
  if (result.error) throw result.error;
  process.exit(result.status ?? 1);
}
const assert = require("node:assert/strict");
const { spawn, execFileSync } = require("node:child_process");
const { randomUUID } = require("node:crypto");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const net = require("node:net");
const { once } = require("node:events");
const { setTimeout: delay } = require("node:timers/promises");
const { chromium } = require("playwright");
const root = path.resolve(__dirname, "..");
const assets = process.env.MATINEE_TEST_WEB || path.join(root, "web");
const live = process.argv.includes("--live");
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "matinee-browser-"));
let child, browser;

async function local() {
  const sock = net.createServer();
  sock.listen(0, "127.0.0.1");
  await once(sock, "listening");
  const address = "127.0.0.1:" + sock.address().port;
  sock.close();
  await once(sock, "close");
  for (const [name, n] of [
    ["definitions", 1],
    ["definitions-jackett", 10],
  ]) {
    fs.mkdirSync(path.join(tmp, name));
    for (let i = 0; i < n; i++)
      fs.writeFileSync(path.join(tmp, name, String(i)), "");
  }
  const dbFile = path.join(tmp, "test.db");
  child = spawn(
    process.env.MATINEE_SERVER_BIN ||
      path.join(os.homedir(), ".local/bin/matinee-server"),
    ["serve"],
    {
      cwd: tmp,
      stdio: "inherit",
      env: {
        PATH: process.env.PATH,
        HOME: tmp,
        MATINEE_LISTEN: address,
        MATINEE_DB: "sqlite://" + dbFile,
        MATINEE_NO_TASKS: "1",
        MATINEE_MIGRATIONS_DIR: path.join(root, "migrations"),
        MATINEE_WEB_DIR: assets,
        MATINEE_DATA_DIR: tmp,
        MATINEE_RAM_DIR: path.join(tmp, "ram"),
      },
    },
  );
  await once(child, "spawn");
  const url = "http://" + address;
  for (let t = 0; t < 100; t++) {
    if (child.exitCode !== null) throw Error("Test server exited");
    if (
      await fetch(url + "/healthz").then(
        (r) => r.ok,
        () => false,
      )
    )
      break;
    await delay(100);
  }
  const movie = path.join(tmp, "clip.mp4");
  const captions = path.join(tmp, "fixture.srt");
  fs.writeFileSync(
    captions,
    "1\n00:00:00,000 --> 00:00:25,000\nThe first snow\n\n",
  );
  execFileSync("ffmpeg", [
    "-v",
    "error",
    "-f",
    "lavfi",
    "-i",
    "testsrc2=s=320x144:r=24,pad=320:180:0:18:black",
    "-f",
    "lavfi",
    "-i",
    "anullsrc",
    "-i",
    captions,
    "-c:s",
    "mov_text",
    "-metadata:s:s:0",
    "language=eng",
    "-t",
    "28",
    "-c:v",
    "libx264",
    "-c:a",
    "aac",
    "-movflags",
    "+faststart",
    movie,
  ]);
  const { DatabaseSync } = require("node:sqlite");
  const db = new DatabaseSync(dbFile);
  db.exec(`INSERT INTO titles(id,kind,title,sort_title,year,overview,added_at,updated_at,source,source_id)
    VALUES(1,'series','Night Crossing','Night Crossing',2026,'Three winter journeys through the mountains.',datetime('now'),datetime('now'),'fixture',1)`);
  const episode =
    db.prepare(`INSERT INTO episodes(id,title_id,season,number,name,overview,air_date,runtime,source_id)
    VALUES(?,1,1,?,?,'The crew sets out for the pass.','2026-01-01',50,?)`);
  ["The first snow", "Rendezvous", "Signals in the valley"].forEach((name, i) =>
    episode.run(i + 1, i + 1, name, i + 1),
  );
  const file =
    db.prepare(`INSERT INTO media_files(title_id,episode_id,path,size,video_codec,audio_codec,added_at,present)
    VALUES(1,?,?,?,'h264','aac',datetime('now'),?)`);
  file.run(1, movie, fs.statSync(movie).size, 1);
  file.run(2, movie + ".missing", 0, 0);
  db.close();
  return url;
}
async function test() {
  const url = live
    ? "https://matinee.benwbooth-nixos.duckdns.org"
    : await local();
  browser = await chromium.launch({
    executablePath: process.env.CHROMIUM || undefined,
  });
  const page = await browser.newPage({
    viewport: { width: 1240, height: 780 },
  });
  page.setDefaultTimeout(10000);
  const errors = [],
    requests = [];
  page.on("pageerror", (e) => {
    console.error(e);
    errors.push(e.message);
  });
  page.on("request", (r) => requests.push(new URL(r.url()).pathname));
  await page.goto(url);
  await page.waitForSelector("#signin:visible");
  assert.equal(
    await page.locator("#password").getAttribute("type"),
    "password",
  );
  assert.deepEqual(
    requests.filter((p) => p.endsWith(".wasm")),
    ["/matinee.ben.wasm"],
  );
  assert.deepEqual(
    requests.filter((p) => p.endsWith(".js")),
    ["/benui.js"],
  );
  for (const file of ["benui.js", "benui.css", "matinee.ben.wasm"]) {
    const response = await page.request.get(url + "/" + file);
    assert.equal(response.status(), 200);
    assert.ok(
      (await response.body()).equals(fs.readFileSync(path.join(assets, file))),
      file + " differs",
    );
  }
  assert.deepEqual(errors, []);
  if (live) {
    assert.equal(
      await page.locator("#loginTitle").innerText(),
      "Sign in to Matinee",
    );
    console.log("Public HTTPS assets and BenUI sign-in passed");
    return;
  }
  const password = randomUUID();
  async function signIn() {
    await page.fill("#user", "testuser");
    await page.fill("#password", password);
    await page.click("#submit");
  }
  await page.fill("#name", "Example");
  await page.fill("#confirm", password);
  await signIn();
  await page.click("#logout");
  await page.waitForSelector("#signin:visible");
  await page.route(
    "**/api/login",
    (route) =>
      route.fulfill({
        status: 502,
        contentType: "text/html",
        body: "<html>Bad Gateway</html>",
      }),
    { times: 1 },
  );
  await signIn();
  await page.getByText(/temporarily unavailable/).waitFor();
  assert.equal(requests.filter((p) => p === "/api/login").length, 1);
  await signIn();
  await page.waitForSelector("#workspace:visible");
  await page.reload();
  await page.waitForSelector("#workspace:visible");
  for (const id of [
    "movies",
    "sports",
    "calendar",
    "requests",
    "history",
    "downloads",
    "server",
    "profile",
    "shows",
  ]) {
    const path =
      {
        movies: "library",
        sports: "library",
        history: "me/history",
        server: "settings",
        profile: "profiles",
        shows: "library",
      }[id] || id;
    const loaded = page.waitForResponse(
      (r) => new URL(r.url()).pathname === "/api/" + path,
    );
    await page.click(id === "profile" ? "#profile" : "#nav-" + id);
    assert.equal((await loaded).status(), 200, id);
    await page.waitForSelector("#status", { state: "hidden" });
    await page.waitForSelector("#content > *");
    assert.ok(await page.isHidden("#status"), id);
  }
  // Use the real watchlist storage with an isolated catalog and no provider traffic.
  const fixture = {
    title_id: 1,
    kind: "series",
    name: "Night Crossing",
    year: 2026,
    status: "available",
    rating: 8.4,
  };
  await page.route("**/api/discover**", async (route) => {
    const u = new URL(route.request().url());
    if (u.pathname.endsWith("/genres"))
      return route.fulfill({ json: ["Drama", "Action"] });
    const entries = await (
      await page.request.get(url + "/api/watchlist")
    ).json();
    const items = [
      { ...fixture, on_watchlist: entries.some((t) => t.title_id === 1) },
    ];
    await route.fulfill({
      json: u.pathname.endsWith("/discover")
        ? [{ key: "popular_series", title: "Popular", items }]
        : items,
    });
  });
  await page.click("#nav-discover");
  await page.getByTitle("Add to watchlist").click();
  await page.getByTitle("Remove from watchlist").click();
  await page.getByTitle("Add to watchlist").waitFor();
  assert.deepEqual(
    await (await page.request.get(url + "/api/watchlist")).json(),
    [],
  );
  await page.getByText("See all ›").click();
  await page.selectOption("#genres", "Drama");
  await page.getByText("Back to Discover").waitFor();
  await page.getByText("On video only").click();
  await page.waitForSelector(".discStream");
  await page.route("**/api/downloads", (r) =>
    r.fulfill({
      json: {
        items: [
          {
            id: "qbit:abc",
            source: "qbittorrent",
            name: "Example download",
            state: "Paused",
            class: "dl",
            category: "Matinee",
            progress: 0.35,
          },
          {
            id: "qbit:xyz",
            source: "qbittorrent",
            name: "Another download",
            class: "done",
          },
        ],
      },
    }),
  );
  await page.route("**/api/downloads/mine", (r) =>
    r.fulfill({ json: { categories: ["Matinee"], hashes: [] } }),
  );
  await page.route("**/api/health/vpn", (r) =>
    r.fulfill({ json: { headline: "Test connection", vpn_up: true } }),
  );
  await page.click("#nav-downloads");
  await page.getByText("Test connection").waitFor();
  await page.getByText("Another download").waitFor({ state: "hidden" });
  await page.getByText("Matinee's only").click();
  await page.getByText("Another download").waitFor();
  await page.selectOption('[aria-label="Download filter"]', "active");
  await page.getByText("Example download").waitFor();
  assert.equal(await page.locator("#downloadRows .entry").count(), 1);
  await page.getByText("Remove…").click();
  await page.getByText("Remove and keep files").waitFor();
  await page.click("dialog .close");
  await page.route("**/api/calendar?*", (r) =>
    r.fulfill({
      json: [
        {
          title: "Calendar fixture",
          title_id: 1,
          all_day: true,
          start: new URL(r.request().url()).searchParams.get("start"),
          status: "downloaded",
        },
      ],
    }),
  );
  await page.click("#nav-calendar");
  for (const [mode, n] of [
    ["week", 7],
    ["month", 42],
    ["day", 1],
    ["agenda", 1],
  ]) {
    await page.selectOption('[aria-label="Calendar view"]', mode);
    await page.locator(".calendarChip").waitFor();
    assert.equal(await page.locator(".calCell").count(), n);
  }
  await page.route("**/api/me/history", (r) =>
    r.fulfill({
      json: [
        {
          title: "Test history",
          id: 1,
          title_id: 1,
          last_seen: "2026-01-01T12:00:00Z",
          position: 120,
        },
      ],
    }),
  );
  await page.click("#nav-history");
  await page.locator(".historyRow .itemTitle").waitFor();
  await page.route("**/api/requests?*", (r) =>
    r.fulfill({
      json: [
        {
          name: "Test request",
          id: 1,
          user_name: "Sam",
          status: "pending",
          note: "Example note",
        },
      ],
    }),
  );
  await page.click("#nav-requests");
  await page.locator(".requestRow .approve").waitFor();
  await page.getByText("Example note").waitFor();
  await page.click("#nav-shows");
  await page.getByText("On the drive only").click();
  await page.waitForSelector("#content .poster");
  await page.selectOption('select[aria-label="Sort"]', "episode");
  await page.waitForSelector("#content .poster");
  await page
    .locator(".poster .openPoster")
    .first()
    .click({ position: { x: 6, y: 6 } });
  await page.waitForSelector(".episode");
  assert.equal(await page.locator(".episode .badge:visible").count(), 1);
  assert.equal(await page.locator(".episode .find").count(), 2);
  assert.equal(await page.locator(".episode .stream").count(), 3);
  for (const b of await page.locator(".controls button").all()) {
    assert.equal(await b.innerText(), "");
    assert.ok(await b.getAttribute("title"));
    assert.ok(await b.getAttribute("aria-label"));
  }
  await page.setViewportSize({ width: 375, height: 750 });
  assert.ok(
    await page
      .locator("#content")
      .evaluate((n) => n.scrollWidth <= n.clientWidth),
  );
  if (process.env.MATINEE_CAPTURE)
    await page.screenshot({
      path: path.join(process.env.MATINEE_CAPTURE, "episodes.png"),
    });
  await page.route("**/api/play", async (route) => {
    const response = await route.fetch();
    const info = await response.json();
    // The next fixture episode has no file. Exercise cancellation without starting it.
    await route.fulfill({ response, json: { ...info, next_episode: 2 } });
  });
  await page.route("**/api/sources?*", (r) =>
    r.fulfill({
      json: {
        done: true,
        sources: [
          {
            title: "Instant fixture",
            cached: true,
            size: 5000,
            seeders: 42,
            verdict: {
              quality: "HD",
              score: 90,
              formats: ["AVC"],
              rejections: [],
            },
          },
          { title: "Slow fixture", cached: false, size: 4200 },
        ],
      },
    }),
  );
  await page.locator(".episode .stream").first().click();
  const streams = page.locator("#sheet");
  await streams.getByText("Slow fixture").waitFor();
  await streams.getByText("Instant only").click();
  assert.equal(await streams.locator(".sources .release").count(), 1);
  await streams.getByText(/Score 90/).waitFor();
  await streams.getByText("Include oversized releases").click();
  await Promise.all([
    page.waitForRequest((r) => r.url().includes("fresh=true&all=true")),
    streams.getByText("Search Again").click(),
  ]);
  await page.click("dialog .close");
  await page.click(".episode .play");
  await page.waitForFunction(
    () => document.querySelector("video")?.currentTime > 0.5,
  );
  await page.keyboard.press("k");
  assert.ok(await page.locator("video").evaluate((v) => v.paused));
  await page.keyboard.press("c");
  await page.waitForFunction(() =>
    document.querySelector("video").style.objectViewBox.includes("10%"),
  );
  assert(
    Math.abs(
      parseFloat(
        await page.locator("video").evaluate((v) => v.style.aspectRatio),
      ) -
        320 / 144,
    ) < 0.001,
  );
  await page.click("#crop");
  assert.equal(
    await page.locator("video").evaluate((v) => v.style.objectViewBox),
    "",
  );
  await page.click("#volume");
  assert(await page.locator("video").evaluate((v) => v.muted));
  await page.click("#volume");
  await page.click("#subtitles");
  await page.route("**/api/subtitles/file/*/offers?*", (r) =>
    r.fulfill({
      json: [
        {
          key: "example",
          release: "Fixture subtitles",
          language: "eng",
          provider: "Test",
          score: 95,
          matches: ["year"],
        },
      ],
    }),
  );
  await page.selectOption("#subLanguage", "eng");
  await page.click("#subSearch");
  await page.getByText("Fixture subtitles").waitFor();
  await page.selectOption("#subTrack", "0");
  await page.waitForFunction(
    () => document.querySelector("video").textTracks[0]?.activeCues?.length > 0,
  );
  await page.getByTitle("A tenth of a second later").click();
  assert.equal(await page.innerText("#subtitleDelay"), "0.1 s");
  assert.equal(
    await page
      .locator("video")
      .evaluate((v) => v.textTracks[0].cues[0].startTime),
    0.1,
  );
  await page.keyboard.press("s");
  assert.equal(await page.inputValue("#subTrack"), "-1");
  await page.keyboard.press("s");
  assert.equal(await page.inputValue("#subTrack"), "0");
  await page.keyboard.press("]");
  assert.equal(await page.innerText("#subSize"), "110%");
  await page.keyboard.press("[");
  assert.equal(await page.innerText("#subSize"), "100%");
  await page.getByTitle("Higher up the screen").click();
  assert.equal(
    await page.locator("video").evaluate((v) => v.textTracks[0].cues[0].line),
    98,
  );
  await page.getByText("Reset Size and Height").click();
  if (process.env.MATINEE_CAPTURE)
    await page.screenshot({
      path: path.join(process.env.MATINEE_CAPTURE, "player.png"),
    });
  await page.click("#subExtract");
  await page.waitForFunction(() =>
    document
      .querySelector("#subNote")
      .textContent.includes("Saved and selected"),
  );
  await page.waitForFunction(
    () => document.querySelector("video").textTracks[1]?.cues?.length,
  );
  await page.getByTitle("Half a second later").click();
  await page.click("#subSave");
  await page.waitForFunction(() =>
    document.querySelector("#subNote").textContent.includes("Moved"),
  );
  await page.waitForFunction(
    () =>
      document.querySelector("video").textTracks[1]?.cues?.[0]?.startTime ===
      0.5,
  );
  await page.keyboard.press("5");
  await page.waitForFunction(
    () => Math.abs(document.querySelector("video").currentTime - 14) < 0.5,
  );
  await page.keyboard.press("j");
  await page.waitForFunction(
    () => Math.abs(document.querySelector("video").currentTime - 4) < 0.5,
  );
  await page.keyboard.press("0");
  await page.keyboard.press("k");
  await page.getByText("Retry with transcoding").click();
  await page.waitForFunction(
    () =>
      document.querySelector("video")?.currentTime > 1 &&
      document.querySelector("video").src.startsWith("blob:"),
  );
  assert.ok(requests.some((r) => r.endsWith(".m4s")));
  await page.locator("video").evaluate((v) => (v.currentTime = 11));
  await page.waitForFunction(() => {
    const v = document.querySelector("video");
    return v.currentTime > 11.5 && !v.seeking && !v.paused;
  });
  await page
    .locator("video")
    .evaluate((v) => v.dispatchEvent(new Event("ended")));
  await page.getByText("Up next in 9 s").waitFor();
  await page.keyboard.press("Escape");
  assert(await page.locator("#upNext").isHidden());
  assert(await page.locator("video").isVisible());
  await page.click("dialog .close");
  await page.waitForSelector("dialog", { state: "hidden" });
  assert.deepEqual(errors, []);
  console.log(
    "Setup, authentication, gateway error, session restore, navigation, episodes, mobile layout and playback passed",
  );
}
test()
  .catch((e) => {
    console.error(e);
    process.exitCode = 1;
  })
  .finally(async () => {
    if (browser) await browser.close();
    if (child?.pid && child.exitCode === null && child.signalCode === null) {
      const done = once(child, "exit");
      child.kill();
      await done;
    }
    fs.rmSync(tmp, { recursive: true, force: true });
  });
