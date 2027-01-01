#!/usr/bin/env bash
# Build the browser bundle into web/dist/.
#
# Usage:
#   web/build.sh            # wasm-release profile (small + optimized)
#   web/build.sh --debug    # wasm-dev profile (fast rebuilds, huge wasm)
#   web/build.sh --site     # wasm-release, and everything a website needs with
#                           # it, nothing from outside web/dist and nothing
#                           # that may not be handed out (`pages.yml` does it)
#
# Output layout (web/dist/):
#   index.html, icon.ico, icon.png
#   match.js                        a match against bots, in a worker
#   touch.js, app.webmanifest       for phones and tablets
#   crabomination_client.js         wasm-bindgen glue
#   crabomination_client_bg.wasm    the game; for a site .wasm.zst, and
#                                   unpack.wasm, which undoes that
#   assets/                         symlink to crabomination_client/assets
#   nets/                           symlink to nets, what the bots play with
#
# Serve web/dist over HTTP (see web/serve.py) — browsers won't run wasm
# modules from file:// URLs. The game connects to the lobby server's
# WebSocket port (CRAB_WS_BIND, default 7778).

set -euo pipefail
cd "$(dirname "$0")/.."

PROFILE=wasm-release
SITE=
FEATURES=()
case "${1:-}" in
    "") ;;
    # Not plain `dev`: see `[profile.wasm-dev]` in the workspace Cargo.toml.
    --debug) PROFILE=wasm-dev ;;
    --site) SITE=yes FEATURES=(--features site) ;;
    *) echo "usage: web/build.sh [--debug | --site]" >&2; exit 2 ;;
esac

if [[ -n $SITE ]] && ! command -v zstd >/dev/null; then
    echo "web/build.sh --site needs zstd (apt-get install zstd)" >&2
    exit 1
fi

# The CLI refuses a wasm made with any other version of the crate, after the
# whole build.
WANT=$(grep -A1 '^name = "wasm-bindgen"$' Cargo.lock | sed -n 's/^version = "\(.*\)"$/\1/p')
HAVE=$(wasm-bindgen --version 2>/dev/null | cut -d' ' -f2 || true)
if [[ "$HAVE" != "$WANT" ]]; then
    echo "web/build.sh needs wasm-bindgen $WANT (found: ${HAVE:-none}). Install it with:" >&2
    echo "    cargo install wasm-bindgen-cli --version $WANT --locked" >&2
    exit 1
fi

echo "==> cargo build (--profile $PROFILE)"
cargo build --target wasm32-unknown-unknown --profile "$PROFILE" -p crabomination_client "${FEATURES[@]}"

echo "==> wasm-bindgen"
DIST=web/dist
# The two that are links here are directories there, and the other way around.
for dir in assets nets; do
    if [[ -L $DIST/$dir || -n $SITE ]]; then rm -rf "${DIST:?}/$dir"; fi
done
mkdir -p $DIST
rm -f $DIST/*.wasm $DIST/*.wasm.zst
wasm-bindgen --target web --no-typescript --out-dir $DIST \
    "target/wasm32-unknown-unknown/$PROFILE/crabomination_client.wasm"
cp web/{index.html,match.js,touch.js,app.webmanifest} packaging/icon.{ico,png} $DIST/

if [[ -n $SITE ]]; then
    echo "==> what goes with it"
    # The fonts, and where Scryfall has each card's picture.
    cargo run -p crabomination_art --features download --bin fill_art -- --links $DIST/assets
    cp crabomination_client/assets/fonts/*OFL.txt $DIST/assets/fonts/
    mkdir $DIST/nets
    # As `local_match::nets` asks for them.
    cp nets/champion.safetensors nets/policy-champion.safetensors nets/fra-v9-*.safetensors $DIST/nets/
    python3 packaging/licenses.py $DIST/LICENSES.txt
    # Every host packs a file on the way differently, or not one so large.
    # `web/unpack` takes no longer window.
    zstd -19 --long=26 -T0 --no-check --rm $DIST/crabomination_client_bg.wasm
    cargo build --target wasm32-unknown-unknown --profile "$PROFILE" -p crabomination_unpack
    cp "target/wasm32-unknown-unknown/$PROFILE/crabomination_unpack.wasm" $DIST/unpack.wasm
else
    # Symlinks instead of copying the multi-GB card cache.
    [[ -e $DIST/assets ]] || ln -s ../../crabomination_client/assets $DIST/assets
    ln -s ../../nets $DIST/nets
fi

echo "==> done: $DIST ($(du -chL $DIST/*.wasm* | tail -1 | cut -f1) wasm). Serve it with: python3 web/serve.py"
