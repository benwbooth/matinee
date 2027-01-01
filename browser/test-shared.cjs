// Real isolated Matinee HTTP/SQLite acceptance for the unchanged desktop BenUI scene.
// Run after build.py; requires Node SQLite, Playwright, Chromium and ffmpeg.
const assert = require("node:assert/strict"),
  { spawn, execFileSync } = require("node:child_process"),
  { randomUUID, randomBytes, createHash } = require("node:crypto"),
  fs = require("node:fs"),
  os = require("node:os"),
  path = require("node:path"),
  net = require("node:net"),
  { once } = require("node:events"),
  { setTimeout: delay } = require("node:timers/promises");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");
const root = path.resolve(__dirname, ".."),
  assets =
    process.env.MATINEE_SHARED_WEB || path.join(root, "web"),
  captures =
    process.env.MATINEE_CAPTURE_DIR ||
    path.join(os.tmpdir(), "matinee-shared-captures"),
  tmp = fs.mkdtempSync(path.join(os.tmpdir(), "matinee-shared-actual-"));
let child, browser;
fs.mkdirSync(captures, { recursive: true });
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
  const title =
    db.prepare(`INSERT INTO titles(id,kind,title,sort_title,year,overview,added_at,updated_at,source,source_id)
    VALUES(?,'series',?,?,2026,'An isolated scrolling fixture.',datetime('now'),datetime('now'),'fixture',?)`);
  for (let i = 2; i <= 24; i++) {
    const name =
      "Winter journey " +
      String(i).padStart(2, "0") +
      (i === 24
        ? " through the mountains with a very long descriptive title"
        : "");
    title.run(i, name, name, i);
  }
  const poster = "https://image.tmdb.org/t/p/original/night-crossing-local.jpg";
  const hash = createHash("sha256").update(poster).digest("hex");
  const cache = path.join(tmp, "images", hash.slice(0, 2));
  fs.mkdirSync(cache, {recursive:true});
  execFileSync("ffmpeg", ["-v","error","-i",movie,"-frames:v","1","-vf","scale=320:480",path.join(cache,hash+"-orig.jpg")]);
  fs.renameSync(path.join(cache,hash+"-orig.jpg"),path.join(cache,hash+"-orig"));
  db.prepare("UPDATE titles SET poster=? WHERE id=1").run(poster);
  db.exec("UPDATE episodes SET air_date=date('now','localtime'), monitored=1 WHERE id=1");
  db.close();
  return url;
}

async function checkLibrary(page) {
  const grid = page.locator('[data-component-id="LibraryView.grid"]:visible');
  await grid.waitFor();
  const initial = await grid.evaluate((el) => ({
    y: el.scrollTop,
    height: el.clientHeight,
    total: el.scrollHeight,
  }));
  assert.ok(initial.total > initial.height, "populated grid must overflow");
  await grid.hover();
  await page.mouse.wheel(0, 320);
  await delay(350);
  assert.ok(
    (await grid.evaluate((el) => el.scrollTop)) > initial.y,
    "mouse wheel must move content",
  );
  const before = await grid.evaluate((el) => el.scrollTop);
  await grid.dispatchEvent("wheel", {
    deltaY: -2.75,
    deltaX: 0,
    deltaMode: 0,
    bubbles: true,
    cancelable: true,
  });
  await delay(100);
  assert.ok(
    (await grid.evaluate((el) => el.scrollTop)) < before,
    "fractional trackpad input must move content " +
      JSON.stringify(
        await grid.evaluate(async (el) => {
          const { runtime } = await import("/entry.mjs");
          const n = [...runtime.nodes].find((n) => n.element === el),
            w = n.children.find((n) => n.type === "WheelHandler"),
            k = w?.children.find((n) => n.type === "QtObject");
          return {
            before: el.scrollTop,
            content: n.get("contentY"),
            total: n.get("contentHeight"),
            height: n.get("height"),
            handler: w?.domAttached,
            kinetic:
              k &&
              Object.fromEntries(
                ["target", "enabled", "lastPixelTime", "pixelVelocity"].map(
                  (key) => [
                    key,
                    key === "target" ? k.get(key)?.$node?.id : k.get(key),
                  ],
                ),
              ),
          };
        }),
      ),
  );
  await page.mouse.wheel(0, -2000);
  await delay(500);
  assert.equal(
    await grid.evaluate((el) => el.scrollTop),
    0,
    "reverse scrolling returns to first row",
  );
  await page
    .locator('[data-component-id="PosterCard.name"]:visible')
    .filter({ hasText: "Night Crossing" })
    .click();
  await page.getByText("The first snow", { exact: true }).first().waitFor();
  await page.mouse.move(1100, 780);
  await page.screenshot({ path: path.join(captures, "detail.png") });
  await page.getByRole("button", { name: /Play S01E01/ }).click();
  await page.waitForFunction(
    () => document.querySelector("video")?.currentTime > 0.5,
  );
  await page.keyboard.press("k");
  assert.ok(await page.locator("video").evaluate((v) => v.paused));
  await page.keyboard.press("ArrowRight");
  await page.waitForFunction(
    () => document.querySelector("video").currentTime >= 10,
  );
  await page.keyboard.press("m");
  assert.ok(await page.locator("video").evaluate((v) => v.muted));
  await page.keyboard.press("c");
  await page.waitForFunction(async () => {
    const { runtime } = await import("/entry.mjs");
    return [...runtime.nodes]
      .find((n) => n.componentIds?.includes("PlayerView.pv"))
      ?.get("cropped");
  });
  await page.mouse.move(600, 700);
  for (const width of [960, 1280]) {
    await page.setViewportSize({ width, height: 820 });
    await page.waitForFunction(async () => {
      const { runtime } = await import("/entry.mjs");
      const row = [...runtime.nodes].find(
        (n) =>
          n.type === "Row" &&
          n.parent?.componentIds?.includes("PlayerView.bottom") &&
          n.get("anchors.horizontalCenter"),
      );
      return (
        row &&
        Math.abs(
          row.get("x") + row.get("width") / 2 - row.parent.get("width") / 2,
        ) < 1
      );
    });
  }
  await page.screenshot({ path: path.join(captures, "player.png") });
  await page.keyboard.press("Escape");
}

(async () => {
  let page;
  try {
    const url = await local();
    browser = await chromium.launch({
      executablePath: process.env.CHROMIUM,
      args: ["--no-sandbox"],
      headless: true,
    });
    page = await browser.newPage({ viewport: { width: 1280, height: 820 } });
    page.setDefaultTimeout(10000);
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.stack));
    page.on("console",message=>{if(message.text().startsWith("BenUI "))console.error(message.text().slice(0,200));});
    let calendarRequests = 0;
    page.on("request",request=>{
      if(new URL(request.url()).pathname==="/api/calendar")calendarRequests++;
    });
    await page.goto(url);
    await page
      .getByRole("button", { name: "Create Account", exact: true })
      .waitFor();
    await page.screenshot({ path: path.join(captures, "setup.png") });
    await page
      .locator('[data-component-id="SignInSheet.name"] input')
      .fill("Test Owner");
    await page
      .locator('[data-component-id="SignInSheet.user"] input')
      .fill("test_" + randomBytes(5).toString("hex"));
    const password = randomBytes(24).toString("base64url");
    await page
      .locator('[data-component-id="SignInSheet.password"] input')
      .fill(password);
    await page
      .locator('[data-component-id="SignInSheet.confirm"] input')
      .fill(password);
    await page
      .getByRole("button", { name: "Create Account", exact: true })
      .click();
    await page.getByRole("button", { name: "Skip", exact: true }).click();
    await page.getByRole("button", { name: "Shows", exact: true }).click();
    await page
      .locator('[data-component-id="PosterCard.name"]:visible')
      .filter({ hasText: "Night Crossing" })
      .waitFor();
    await page.mouse.move(1100, 780);
    await page.screenshot({ path: path.join(captures, "library.png") });
    await page.getByRole("button",{name:"Calendar",exact:true}).click();
    for(const mode of ["Week","Month","Day","Agenda"]){
      await page.getByText(mode,{exact:true}).filter({visible:true}).first().click();
      await page.waitForFunction(async expected=>{
        const {runtime}=await import('/entry.mjs');
        const calendar=[...runtime.nodes].find(n=>n.componentIds?.includes('CalendarView.cv'));
        if(calendar?.get('mode')!==expected)return false;
        const images=[...calendar.element.querySelectorAll('img')].filter(img=>
          img.src.includes('night-crossing-local.jpg')&&img.checkVisibility()&&img.width>0&&img.height>0);
        return images.length===1 && images[0].naturalWidth>0;
      },mode.toLowerCase());
      assert.ok(calendarRequests<=4,'Calendar replies must not trigger another request');
      await page.mouse.move(1100,780);
      await page.evaluate(()=>Promise.all([...document.images].filter(img=>img.src.includes('night-crossing-local.jpg')&&img.checkVisibility()).map(img=>img.decode())));
      await page.screenshot({path:path.join(captures,"calendar-"+mode+".png")});
    }
    await page.getByRole("button",{name:"Shows",exact:true}).click();
    await checkLibrary(page);
    assert.deepEqual(
      await page.evaluate(
        async () => (await import("/entry.mjs")).runtime.diagnostics,
      ),
      [],
    );
    await page.reload();
    await page.getByRole("button", { name: "Shows", exact: true }).click();
    await page
      .locator('[data-component-id="PosterCard.name"]:visible')
      .filter({ hasText: "Night Crossing" })
      .waitFor();
    assert.equal(
      await page
        .locator('[data-component-id="SignInSheet.password"] input:visible')
        .count(),
      0,
    );
    assert.deepEqual(errors, []);
    console.log(
      "Matinee setup, session restore, 24-title library, wheel, trackpad, details and silent playback: passed",
    );
  } catch (error) {
    console.error(error.message);
    if (page) {
      console.error(
        await page.evaluate(async () => {
          const { runtime } = await import("/entry.mjs");
          return {
            diagnostics: runtime.diagnostics.map((d) => d.message),
            wheel: [...runtime.nodes]
              .filter((n) =>
                ["WheelHandler", "FrameAnimation"].includes(n.type),
              )
              .map((n) => ({
                type: n.type,
                parent: n.parent?.type,
                enabled: n.get("enabled"),
                running: n.get("running"),
              })),
            kinetic: [...runtime.nodes]
              .filter((n) => n.componentIds?.includes("Kinetic.k"))
              .map((n) => ({
                target: n.get("target")?.$node?.id,
                velocity: n.get("velocity"),
              })),
          };
        }),
      );
      console.error((await page.locator("body").innerText()).slice(-4000));
      await page.screenshot({
        path: path.join(captures, "actual-failure.png"),
      });
    }
    process.exitCode = 1;
  } finally {
    if (browser) await browser.close();
    if (child) {
      child.kill("SIGTERM");
      await Promise.race([once(child, "exit"), delay(5000)]);
      if (child.exitCode === null) {
        child.kill("SIGKILL");
        await once(child, "exit");
      }
    }
    fs.rmSync(tmp, { recursive: true, force: true });
  }
})();
