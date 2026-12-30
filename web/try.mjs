// Try a built site in a real browser: does the game open, and does a match
// against a bot begin?
//
//     node web/try.mjs DIST [PICTURES]
//
// DIST is what `web/build.sh` made. It wants `playwright-core` (or
// `playwright`), and a Chrome, or CHROME=/path/to/one. What it saw goes to
// PICTURES.
import { createReadStream, existsSync, mkdirSync, statSync } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { extname, join, normalize, resolve } from "node:path";

const require = createRequire(import.meta.url);
let playwright;
try {
    playwright = require("playwright-core");
} catch {
    playwright = require("playwright");
}

const [dist, pictures = "pictures"] = process.argv.slice(2);
if (!dist) {
    console.error("usage: node web/try.mjs DIST [PICTURES]");
    process.exit(2);
}
mkdirSync(pictures, { recursive: true });

const types = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm", ".txt": "text/plain" };
// Under a folder of the host, as GitHub Pages has it.
const at = "/crabomination/";
const missing = [];
const server = createServer((request, reply) => {
    const path = decodeURIComponent(new URL(request.url, "http://x").pathname);
    const file = join(resolve(dist), normalize(path.replace(at, "/").replace(/\/$/, "/index.html")));
    if (!path.startsWith(at) || !existsSync(file) || !statSync(file).isFile()) {
        missing.push(path);
        reply.writeHead(404).end();
        return;
    }
    reply.writeHead(200, {
        "content-type": types[extname(file)] ?? "application/octet-stream",
        "content-length": statSync(file).size,
    });
    createReadStream(file).pipe(reply);
});
await new Promise((done) => server.listen(0, "127.0.0.1", done));
const page_at = `http://127.0.0.1:${server.address().port}${at}`;

const chrome = process.env.CHROME;
const browser = await playwright.chromium.launch({
    ...(chrome ? { executablePath: chrome } : process.env.CI ? { channel: "chrome" } : {}),
    // Drawn by the processor: there is no graphics card here.
    args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"],
});
const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
const said = [];
const note = (line) => {
    said.push(line);
    console.log(line);
};
page.on("console", (m) => note(`${m.type()}: ${m.text()}`));
page.on("pageerror", (e) => note(`error: ${e.message}`));
const workers = [];
page.on("worker", (worker) => {
    workers.push(worker);
    note(`a worker: ${worker.url()}`);
});

const began = Date.now();
const since = () => `${((Date.now() - began) / 1000).toFixed(0)} s`;
const look = async (name) => {
    await page.screenshot({ path: join(pictures, `${name}.png`), timeout: 300_000 });
    console.log(`${since()}: ${name}.png`);
};
const wait = (seconds) => new Promise((done) => setTimeout(done, seconds * 1000));

async function check() {
    await page.goto(page_at);
    await page.waitForFunction(() => !document.getElementById("loading"), null, { timeout: 600_000 });
    await page.waitForSelector("canvas");
    await wait(30);
    await look("menu");
    // "Play vs Bots", as it lies at this size.
    const [x, y] = (process.env.PLAY ?? "565,521").split(",").map(Number);
    await page.mouse.move(x, y);
    await wait(2);
    await page.mouse.down();
    await wait(2);
    await page.mouse.up();
    for (let i = 0; i < 60 && !workers.length; i++) await wait(1);
    if (!workers.length) throw new Error("no match began");
    await wait(60);
    await look("match");
    const broke = said.filter((line) => /panicked|unreachable|RuntimeError/.test(line));
    if (broke.length) throw new Error(broke[0]);
}

let failed = null;
try {
    await check();
} catch (e) {
    failed = e;
    await look("failed").catch(() => {});
}
console.log(`not there: ${[...new Set(missing)].join(" ") || "nothing"}`);
await browser.close();
server.close();
if (failed) {
    console.error(`It doesn't work: ${failed.message}`);
    process.exit(1);
}
console.log("It works.");
