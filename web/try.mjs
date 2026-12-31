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

// Where "Play vs Bots" is: the widest green bar in what is on the screen, wherever
// the rows above have pushed it to.
async function play_button() {
    const png = (await page.screenshot({ timeout: 300_000 })).toString("base64");
    const blank = await browser.newPage();
    const bar = await blank.evaluate(async (png) => {
        const picture = await createImageBitmap(await (await fetch(`data:image/png;base64,${png}`)).blob());
        const { width, height } = picture;
        const canvas = new OffscreenCanvas(width, height).getContext("2d");
        canvas.drawImage(picture, 0, 0);
        const { data } = canvas.getImageData(0, 0, width, height);
        const green = (i) => data[i + 1] > 90 && data[i + 1] > 1.5 * data[i] && data[i + 1] > 1.5 * data[i + 2];
        // [width, left, top, bottom]
        let best = [0, 0, 0, 0];
        for (let y = 0; y < height; y++) {
            for (let x = 0, run = 0; x <= width; x++) {
                if (x < width && green(4 * (y * width + x))) {
                    run++;
                    continue;
                }
                if (run > best[0]) best = [run, x - run, y, y];
                else if (run === best[0] && run && x - run === best[1]) best[3] = y;
                run = 0;
            }
        }
        return best;
    }, png);
    await blank.close();
    const [wide, left, top, bottom] = bar;
    if (wide < 300) throw new Error("there is no Play button to be seen");
    console.log(`Play vs Bots is at ${left}..${left + wide}, ${top}..${bottom}`);
    return [left + wide / 2, (top + bottom) / 2];
}

async function check() {
    await page.goto(page_at);
    await page.waitForFunction(() => !document.getElementById("loading"), null, { timeout: 600_000 });
    await page.waitForSelector("canvas");
    await wait(30);
    await look("menu");
    const [x, y] = await play_button();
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
