# Browser build

The Bevy client compiled to WebAssembly, playable in a browser: against bots,
watching them, drafting, the lessons and the puzzles with nothing else running,
and online with a server. What needs files or many threads is native only:
hosting, Test Deck, going on with an unfinished game, sharing a replay,
importing from a link or a file, the rulings and choosing a card's art, and the
developer tools.

A browser has no threads for a match, so it is played in a Web Worker
(`match.js`): the same program, started a second time, which sees that it has
no window and plays the match it is given instead (`src/local_match/browser.rs`).
A bot thinks there while the table moves. The engine's match loop is the one a
thread runs, taken a step at a time (`server::steps`). The nets the bots play
with are fetched when a match needs them, from `nets/`.

## Build & run

```sh
rustup target add wasm32-unknown-unknown

# Says which wasm-bindgen-cli to install, if the right one isn't there.
web/build.sh                          # optimized bundle -> web/dist/  (--debug for fast iteration)
python3 web/serve.py                  # serve web/dist on :8000

CRAB_BIND=0.0.0.0:7777 cargo run -p crabomination_server   # WS listener on :7778 by default
```

Open http://localhost:8000, go to **Online** and press **Join Game**. The field
defaults to the page's host on port 7778 — the **WebSocket** port, not the TCP one — and takes
an invite too: that carries the TCP address, and a browser goes to the port
after it, so keep the two ports adjacent (`CRAB_BIND`, `CRAB_WS_BIND`). The
server opens the WebSocket listener only in lobby mode (the default;
`CRAB_BOT=1` turns it off). `ws://` is assumed; pages served over HTTPS
need `wss://host` via a TLS-terminating reverse proxy. A browser can't search
the local network for servers.

| | profile | cold build | client-only rebuild | wasm |
|---|---|---|---|---|
| `web/build.sh` | `wasm-release` | 21 min on GitHub, ~50 here, 4 cores each (2026-12-30) | ~5 min | 284 MB, 24.7 MB as a site packs it |
| `web/build.sh --debug` | `wasm-dev` | ~8.5 min on 24 cores (2026-10-05) | ~1.5 min | 317 MB |

`wasm-release` has no LTO, and the engine in 16 units: with either the other way
the build needs more memory than a 16 GB machine has. `--debug` is `dev` at
opt-level 1, not plain `dev`: at opt-level 0 serde's derived visitor for `Effect`
has more than 50,000 wasm locals, which wasm-bindgen and every browser refuse
(`[profile.wasm-dev]` in the workspace `Cargo.toml` has the detail).

`wasm-bindgen` takes far more memory than the file is long: 12.8 GB for the
optimized one (2026-12-30), and more than a 15 GB container had for the `--debug`
one. Swap will do.

`cargo check --target wasm32-unknown-unknown -p crabomination_client` is
the quick gate for wasm-only code (`#[cfg(target_arch = "wasm32")]`
branches never compile in a native check).

Tried in Chrome and in Firefox 162 (2026-12-30), whole Commander games included;
not in Safari.

## Phones and tablets

The page can be played with the fingers (`crabomination_client/src/systems/touch.rs`):

| | |
|---|---|
| Tap | Point and click. The first tap on a card in your hand lifts it to be read, the second plays it. |
| Drag | Play a card, attack someone, or scroll a list |
| Hold | See the card large |
| Two fingers | The right button: a card's other ways to be played |

It takes the whole screen on the first tap, and turns to landscape where the browser
allows that (`touch.js`). The phone's keyboard comes up over whatever is written in.
`app.webmanifest` is what "Add to Home Screen" makes an app of. The same gestures work
on a touch screen in the native client.

Tried in Chrome with a phone's size, density and touches simulated (2026-12-31), never
on a real one. It needs WebGL 2 and, as on a computer, a good deal of memory: the
program is 284 MB unpacked.

## Card art

The browser cannot download or keep art itself. A page can have it from two
places:

- **From Scryfall**, which lets any page show the pictures on its image host.
  The page needs a list of where each is, 1.5 MB:
  `cargo run -p crabomination_art --bin fill_art -- --links crabomination_client/assets`
  writes it (`cards/links.txt`, `crabomination_art/src/links.rs`). It takes one
  download of Scryfall's bulk card file and an API lookup for each token, at 2 a
  second. With a list there, the page's own `cards/` aren't asked for.
- **From its own host**, without one: it asks for `assets/cards/<name>.jpg`.
  `fill_art` without `--links` fetches them all, 3.7 GB in 8m20s (22,184 images,
  2026-10-07). A rerun skips what is on disk and what Scryfall has no art for
  (`cards/.unavailable.txt`), so run it again after a deploy that adds cards.

A card found in neither gets a placeholder with its name. `web/dist/assets` is a
symlink to `crabomination_client/assets`, where the native client keeps the art
it has shown.

## A public website: GitHub Pages

`.github/workflows/pages.yml` builds the site, tries it in Chrome and publishes
it. It needs one thing done by hand, once: the repository's **Settings → Pages →
Source: "GitHub Actions"**. From then on each release puts its version there; to
have it at once, start "Website" on the Actions page.

`web/build.sh --site` makes that site: everything in `web/dist`, with no links to
the outside, the wasm packed with zstd at a long window (24.7 MB, where gzip makes
66; the page unpacks it itself, with `web/unpack`, in a second or two), the
nets, Scryfall's addresses for the art, and the licenses. It has the
headings' font whose license lets it be handed out, as the downloads do.
`node web/try.mjs web/dist` opens it in Chrome and starts a match. It is 46 MB in
all; a first visit fetches 28 of them, then what a match's bots play with (none for
Commander, 3 MB for Modern, up to 19 for Reality Fracture) and the pictures of the
cards it shows.

A page that came over HTTPS may only connect to a server over `wss://`, so
playing with friends from there takes a server with a certificate; the page says
so, and where to get the game.

## Deploying to a VM

The game server and the static files are separate processes; neither needs
the other's machine, but one VM can run both:

```sh
cargo build --profile server -p crabomination_server -p crabomination_art
target/server/fill_art crabomination_client/assets      # ~10 min the first time
web/build.sh                                                   # or copy web/dist from a build machine
CRAB_BIND=0.0.0.0:7777 target/server/crabomination_server &
python3 web/serve.py 8000                                      # or nginx/caddy over web/dist
```

- Open **8000** (the page) and **7778** (the WebSocket browsers play over).
  7777 is only for native clients.
- `server` is `release-fast` with unwinding panics. **Don't deploy any other
  optimized profile**: they abort on a panic, so one engine bug would end every
  match on the server instead of the one it happened in.
  `release` also compiles the engine as one codegen unit with LTO, and rustc
  has been OOM-killed at ~6 GB building that in a container (CLAUDE.md);
  `release-fast` splits it into 16 units with no LTO.
- `CRAB_STATUS_BIND` (the server's health/metrics page) must not take 7778.

## Notes

- Config lives in localStorage (same TOML the native build writes to disk).
- WebGL2 drops what it cannot run: contrast-adaptive sharpening is off in the
  browser at every quality (its pipeline fails WebGL2 validation and the
  render error quits the app), and Bevy logs the plugins it disables
  (SSAO, OIT, GPU clustering, a second directional light).
- `serve.py` does not compress. The page looks for `crabomination_client_bg.wasm.zst`
  first (with `unpack.wasm` beside it), which is what `--site` makes; a
  deployment without those should serve the wasm gzipped or brotli'd.
  `wasm-opt -Os` and trimming Bevy default features are the known size wins.
- Nothing runs before `main` in a browser, so what the native programs set up by
  a constructor is set up there by a call (`crabomination::set_up`).
