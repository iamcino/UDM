#!/usr/bin/env node
"use strict";
/*
 * Draws the store pictures from the real extension: it runs in Chromium
 * against a sample page and a stand-in for the app, in English and
 * Vietnamese. The picture of the app itself is the render of its handoff
 * window (docs/store/pictures/app, written by the GUI test
 * a_playlist_link_offers_its_qualities_and_starts_the_picked_one with
 * UDM_MEDIA_RENDER_DIR set).
 *
 * Needs Node, Playwright with Chromium, and Python 3 (Linux or macOS).
 * Run:  node tools/store-pictures.js
 */
const { chromium } = require("playwright");
const crypto = require("node:crypto");
const fs = require("node:fs");
const http = require("node:http");
const os = require("node:os");
const path = require("node:path");

const ROOT = path.join(__dirname, "..");
const OUT = path.join(ROOT, "docs", "store", "pictures");
const { version } = JSON.parse(fs.readFileSync(path.join(ROOT, "extension", "manifest.json"), "utf8"));
const listing = JSON.parse(fs.readFileSync(path.join(ROOT, "docs", "store", "listing", "listing.json"), "utf8"));
const icon = `data:image/png;base64,${fs.readFileSync(path.join(ROOT, "extension", "icons", "icon128.png"), "base64")}`;

const HOST = "pw.cino.udm.integration.chrome";
const HOST_SCRIPT = `#!/usr/bin/env python3
import json, struct, sys
while True:
    head = sys.stdin.buffer.read(4)
    if len(head) < 4:
        break
    ask = json.loads(sys.stdin.buffer.read(struct.unpack("<I", head)[0]))
    reply = {"v": ask.get("v"), "op": ask.get("op"), "tx": ask.get("tx"), "status": "ok",
             "caps": ["offer", "release", "return", "show", "media", "links"]}
    body = json.dumps(reply).encode()
    sys.stdout.buffer.write(struct.pack("<I", len(body)) + body)
    sys.stdout.buffer.flush()
`;

const AURORA = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 960 540" preserveAspectRatio="xMidYMid slice">
<defs><linearGradient id="s" x2="0" y2="1"><stop stop-color="#071226"/><stop offset=".62" stop-color="#123a56"/><stop offset="1" stop-color="#1d5a6c"/></linearGradient>
<linearGradient id="a" x2="0" y2="1"><stop stop-color="#7cf5c4" stop-opacity="0"/><stop offset=".6" stop-color="#4ee6a8" stop-opacity=".75"/><stop offset="1" stop-color="#4ee6a8" stop-opacity="0"/></linearGradient>
<linearGradient id="b" x2="0" y2="1"><stop stop-color="#b38cff" stop-opacity="0"/><stop offset=".6" stop-color="#8f7bff" stop-opacity=".6"/><stop offset="1" stop-color="#8f7bff" stop-opacity="0"/></linearGradient>
<filter id="f"><feGaussianBlur stdDeviation="14"/></filter></defs>
<rect width="960" height="540" fill="url(#s)"/>
<g fill="#fff" opacity=".8"><circle cx="90" cy="60" r="1.6"/><circle cx="210" cy="120" r="1.2"/><circle cx="330" cy="46" r="1.8"/><circle cx="470" cy="90" r="1.2"/><circle cx="620" cy="40" r="1.6"/><circle cx="740" cy="110" r="1.3"/><circle cx="880" cy="70" r="1.8"/></g>
<g filter="url(#f)"><path d="M-40 90C160 10 300 190 480 110S820 40 1000 130V330C820 250 660 330 480 300S160 230-40 320Z" fill="url(#a)"/>
<path d="M-40 40C200 130 340 20 560 70S860 150 1000 60V240C860 300 700 190 540 220S200 290-40 210Z" fill="url(#b)"/></g>
<path d="M0 400 150 290 260 370 400 250 560 385 690 300 820 380 960 280V540H0Z" fill="#0b2233"/><path d="M0 440H960V540H0Z" fill="#0e3042"/>
<path d="M0 440H960V446H0Z" fill="#5fe0b4" opacity=".35"/></svg>`;

const PAGE = {
  en: { title: "Aurora over the fjord", by: "Free to download · 12:30", note: "Filmed over one night in the far north. The author lets everyone download this film." },
  vi: { title: "Cực quang trên vịnh", by: "Cho phép tải · 12:30", note: "Quay trong một đêm ở vùng cực bắc. Tác giả cho phép mọi người tải phim này." },
};

const samplePage = (lang) => `<!doctype html><html lang="${lang}"><meta charset="utf-8"><title>${PAGE[lang].title}</title>
<style>body{margin:0;background:#f6f7f9;color:#17181c;font:16px/1.5 "Segoe UI",system-ui,sans-serif}main{width:880px;margin:22px auto}
video{display:block;width:880px;height:495px;border-radius:12px;object-fit:cover;background:#071226}h1{margin:16px 0 2px;font-size:24px}p{margin:0;color:#5b5f68}</style>
<main><video src="/aurora.mp4" poster="/aurora.svg" preload="auto"></video><h1>${PAGE[lang].title}</h1><p>${PAGE[lang].by}</p><p>${PAGE[lang].note}</p></main></html>`;

/** A page of files, for the list of links. */
const FILES = {
  en: ["Annual-report-2026.pdf", "Photos-from-the-fjord.zip", "Aurora-timelapse.mp4", "Field-recording.flac", "Map-of-the-north.png", "Travel-notes.docx", "Star-chart.pdf"],
  vi: ["Bao-cao-nam-2026.pdf", "Anh-vinh-cuc-bac.zip", "Cuc-quang-tua-nhanh.mp4", "Thu-am-ngoai-troi.flac", "Ban-do-phuong-bac.png", "Ghi-chep-chuyen-di.docx", "Ban-do-sao.pdf"],
};

const filesPage = (lang) => `<!doctype html><html lang="${lang}"><meta charset="utf-8"><title>${lang === "vi" ? "Thư viện chuyến đi" : "Travel library"}</title>
${FILES[lang].map((file) => `<p><a href="/files/${file}">${file}</a></p>`).join("")}<a href="/about">About</a>`;

const FRAME = `*{box-sizing:border-box}html{background:#15171c}body{margin:0;min-height:100vh;overflow:hidden;color:#fff;font-family:"Segoe UI Variable Display","Segoe UI",system-ui,sans-serif;
background:radial-gradient(900px 600px at 82% 8%,#7a3410 0,transparent 70%),radial-gradient(800px 600px at 8% 100%,#3d2013 0,transparent 70%),#15171c}
img{display:block}.shot{border-radius:14px;box-shadow:0 24px 70px rgba(0,0,0,.5),0 0 0 1px rgba(255,255,255,.12)}`;

/** One 1280x800 picture: the caption on top or beside, the shot below. */
function scene(caption, shot, { width, beside }) {
  const image = `data:image/png;base64,${shot.toString("base64")}`;
  const brand = `<div style="display:flex;align-items:center;gap:14px;font-size:22px;font-weight:600"><img src="${icon}" width="44" height="44">UDM</div>`;
  const body = beside
    ? `<div style="display:flex;align-items:center;height:800px;padding:0 90px;gap:80px"><div style="flex:1">${brand}<h1 style="margin:28px 0 0;font-size:46px;line-height:1.18;text-wrap:balance">${caption}</h1></div><img class="shot" src="${image}" width="${width}"></div>`
    : `<div style="display:flex;align-items:center;justify-content:space-between;padding:30px 60px 0"><h1 style="margin:0;font-size:36px;line-height:1.2">${caption}</h1>${brand}</div><img class="shot" src="${image}" width="${width}" style="margin:28px auto 0">`;
  return `<!doctype html><meta charset="utf-8"><style>${FRAME}</style>${body}`;
}

const tile = (size, name, line) => `<!doctype html><meta charset="utf-8"><style>${FRAME}</style>
<div style="display:flex;align-items:center;justify-content:center;gap:${size * 0.32}px;height:100vh"><img src="${icon}" width="${size}" height="${size}">
<div><div style="font-size:${name}px;font-weight:700;line-height:1.1">UDM</div><div style="font-size:${line}px;opacity:.82;margin-top:${line * 0.35}px;max-width:${line * 13}px;line-height:1.3">Universal Download Manager</div></div></div>`;

async function draw(browser, html, viewport, file) {
  const page = await browser.newPage({ viewport });
  await page.setContent(html);
  await page.waitForTimeout(100);
  await page.screenshot({ path: file });
  await page.close();
}

/** The extension's own screens in one language, at twice the size. */
async function capture(lang, port, temp) {
  const profile = path.join(temp, lang);
  const extension = path.join(temp, "extension");
  const id = [...crypto.createHash("sha256").update(extension).digest("hex").slice(0, 32)]
    .map((c) => String.fromCharCode(97 + parseInt(c, 16)))
    .join("");
  fs.mkdirSync(path.join(profile, "NativeMessagingHosts"), { recursive: true });
  fs.writeFileSync(
    path.join(profile, "NativeMessagingHosts", `${HOST}.json`),
    JSON.stringify({ name: HOST, description: "sample", path: path.join(temp, "host.py"), type: "stdio", allowed_origins: [`chrome-extension://${id}/`] }),
  );
  const context = await chromium.launchPersistentContext(profile, {
    headless: false,
    args: [
      "--headless=new",
      `--disable-extensions-except=${extension}`,
      `--load-extension=${extension}`,
      `--host-resolver-rules=MAP video.example 127.0.0.1:${port}`,
      "--no-proxy-server",
    ],
    locale: lang === "vi" ? "vi-VN" : "en-US",
    viewport: { width: 1000, height: 660 },
    deviceScaleFactor: 2,
  });
  const worker = context.serviceWorkers()[0] || (await context.waitForEvent("serviceworker"));
  await worker.evaluate(() =>
    chrome.storage.local.set({ udmSettings: { exclusions: ["*.example.org", ".iso"] } }),
  );
  await new Promise((resolve) => setTimeout(resolve, 1500));
  const page = await context.newPage();
  await page.goto(`http://video.example/${lang}`);
  await page.waitForTimeout(1200);
  await page.mouse.move(500, 300);
  await page.waitForTimeout(300);
  const shots = { "1-button": await page.screenshot() };
  const tabId = await worker.evaluate(async () => (await chrome.tabs.query({ url: "http://video.example/*" }))[0].id);
  for (const [name, file, viewport] of [
    ["3-popup", "popup.html", { width: 340, height: 100 }],
    ["4-options", "options.html", { width: 700, height: 660 }],
  ]) {
    const screen = await context.newPage();
    await screen.setViewportSize(viewport);
    // The popup asks for the tab under it; here it is a tab itself.
    await screen.addInitScript((id) => (chrome.tabs.query = async () => [await chrome.tabs.get(id)]), tabId);
    await screen.goto(`chrome-extension://${id}/${file}`);
    await screen.addStyleTag({ content: "::-webkit-scrollbar{display:none}" });
    await screen.waitForTimeout(600);
    shots[name] = await screen.screenshot({ fullPage: name === "3-popup" });
    await screen.close();
  }
  const library = await context.newPage();
  await library.goto(`http://video.example/files-${lang}`);
  const from = await worker.evaluate(async () => (await chrome.tabs.query({ url: "http://video.example/files-*" }))[0].id);
  const list = await context.newPage();
  await list.setViewportSize({ width: 760, height: 640 });
  await list.goto(`chrome-extension://${id}/links.html?tab=${from}`);
  await list.addStyleTag({ content: "::-webkit-scrollbar{display:none}" });
  for (const row of [0, 1, 2]) await list.locator("#links .check").nth(row).click();
  await list.mouse.move(2, 2);
  await list.waitForTimeout(600);
  shots["5-links"] = await list.screenshot();
  await context.close();
  return shots;
}

async function main() {
  const temp = fs.mkdtempSync(path.join(os.tmpdir(), "udm-pictures-"));
  fs.cpSync(path.join(ROOT, "extension"), path.join(temp, "extension"), { recursive: true });
  fs.writeFileSync(path.join(temp, "host.py"), HOST_SCRIPT, { mode: 0o755 });
  const server = http.createServer((request, response) => {
    if (request.url === "/aurora.svg") return response.writeHead(200, { "content-type": "image/svg+xml" }).end(AURORA);
    if (request.url === "/aurora.mp4") return response.writeHead(200, { "content-type": "video/mp4", "content-length": 536870912 }).write(Buffer.alloc(1024));
    if (request.url.startsWith("/files-")) return response.writeHead(200, { "content-type": "text/html; charset=utf-8" }).end(filesPage(request.url.slice(7)));
    response.writeHead(200, { "content-type": "text/html; charset=utf-8" }).end(samplePage(request.url === "/vi" ? "vi" : "en"));
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const browser = await chromium.launch();
  try {
    for (const lang of ["en", "vi"]) {
      const shots = await capture(lang, server.address().port, temp);
      shots["2-quality"] = fs.readFileSync(path.join(OUT, "app", `handoff-${lang}.png`));
      fs.mkdirSync(path.join(OUT, lang), { recursive: true });
      const layout = {
        "1-button": { width: 1000 },
        "2-quality": { width: 500, beside: true },
        "3-popup": { width: 460, beside: true },
        "4-options": { width: 660, beside: true },
        "5-links": { width: 700, beside: true },
      };
      for (const item of listing.pictures) {
        const html = scene(item[lang], shots[item.name], layout[item.name]);
        await draw(browser, html, { width: 1280, height: 800 }, path.join(OUT, lang, `${item.name}.png`));
      }
    }
    await draw(browser, tile(104, 54, 20), { width: 440, height: 280 }, path.join(OUT, "tile-440x280.png"));
    await draw(browser, tile(230, 124, 46), { width: 1400, height: 560 }, path.join(OUT, "tile-1400x560.png"));
    fs.writeFileSync(path.join(OUT, "version.txt"), `${version}\n`);
  } finally {
    await browser.close();
    server.closeAllConnections();
    server.close();
    fs.rmSync(temp, { recursive: true, force: true });
  }
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
