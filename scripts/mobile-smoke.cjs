// Run from the project root after npm run build. Requires Playwright with Chromium.
const assert = require("node:assert/strict");
const { chromium } = require(process.env.PLAYWRIGHT || "playwright");

async function main() {
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage({
      viewport: { width: 360, height: 756 },
      userAgent: "Mozilla/5.0 (Linux; Android 15)",
    });
    page.setDefaultTimeout(5000);
    const exceptions = [];
    page.on("pageerror", error => exceptions.push(error.message));
    await page.route("**/*", route => {
      const { pathname, host } = new URL(route.request().url());
      if (host !== "rustube.test") return route.abort();
      return route.fulfill({ path: "dist" + (pathname === "/" ? "/index.html" : pathname) });
    });
    await page.addInitScript(() => {
      window.jobs = [];
      window.actions = [];
      window.__TAURI_INTERNALS__ = {
        async invoke(command, payload) {
          if (command === "library") {
            window.actions.push(payload.action);
            if (payload.action === "list") return window.jobs;
            if (payload.action === "paste") return "https://example.org/flower.mp4";
            if (payload.action === "cancel") window.jobs = [];
            if (payload.action === "pause") window.jobs[0].status = "Paused";
            if (payload.action === "retry") window.jobs[0].status = "Downloading";
            return "";
          }
          if (command === "fetch_formats") {
            return {
              title: "Flower", author: "Example", id: "direct",
              items: payload.playlist ? ["First video", "Second video"] : [],
              formats: [
                {itag: 0, mime_type: "video/mp4", quality_label: "Original", content_length: 1227000, has_video: true, has_audio:true},
                {itag: 1, quality_label:"MP3", has_video:false, has_audio:true},
              ],
            };
          }
          if (command === "download_video" || command === "quick_save") {
            window.lastRequest = payload;
            window.jobs = [{managed:true, percent:10, id: 2, title: "Flower", detail: "MP4", bytes: 120000, total: 1227000, status: "Downloading"}];
            return {id: 2};
          }
          throw Error("Unexpected command " + command);
        },
      };
    });
    await page.goto("https://rustube.test/");
    await page.waitForSelector("h1");
    for (const [width, height] of [[320,640],[412,900],[900,412],[768,1024],[360,756]]) {
      await page.setViewportSize({width,height});
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), false);
    }
    const click = name => page.getByRole("button", {name, exact: true}).click();
    await click("About Rustube");
    await click("Got it");
    await click("Find formats");
    await page.getByRole("alert").waitFor();
    await click("Paste");
    await click("Find formats");
    await click("Download");
    await click("Pause download");
    await click("Resume download");
    await click("Cancel download");
    await page.getByText("No downloads yet").waitFor();
    await page.locator("input").fill("https://www.youtube.com/playlist?list=abc");
    await click("Find formats");
    await click("Clear link");
    await page.locator("input").fill("https://www.youtube.com/playlist?list=abc");
    await page.getByLabel("Choose playlist videos").check();
    await click("Find formats");
    await page.getByLabel("Second video").uncheck();
    await click("Audio");
    await page.getByText("Captions and thumbnail").click();
    await page.locator("select").selectOption("hi");
    await page.getByLabel("Save thumbnail").check();
    await click("Download (1)");
    const payload = await page.evaluate(()=>window.lastRequest);
    assert.deepEqual(payload.items,[0]);
    assert.equal(payload.itag,1);
    assert.equal(payload.captions,"hi");
    assert.equal(payload.thumbnail,true);
    await click("Cancel download");
    await click("Paste");
    await click("Find formats");
    await click("Download");
    await page.evaluate(() => window.jobs[0].status = "Saved");
    await click("Open Flower");
    await click("Share Flower");
    for (const [label, mode] of [["Save MP3", "mp3"], ["Save video", "video"]]) {
      await click("Paste");
      await click(label);
      assert.equal(await page.evaluate(() => window.lastRequest.mode), mode);
      await click("Cancel download");
    }
    const actions = await page.evaluate(() => window.actions);
    for (const action of ["open", "share", "cancel", "pause", "retry"]) assert.ok(actions.includes(action));
    assert.deepEqual(exceptions, []);
    console.log("Mobile UI smoke checks passed with simulated native commands.");
  } finally {
    await browser.close();
  }
}
main().catch(error => {console.error(error); process.exitCode = 1;});
