#!/usr/bin/env bash
# Leaves only the libraries' builds in `target/`, for CI to keep for the next
# run (`.github/workflows/tests.yml`). This workspace's own crates go: a fresh
# checkout's files are all newer than any build, so cargo rebuilds them anyway,
# and they are most of the size.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ -d target ]] || exit 0
for kind in "" "--profile release-fast" "--target wasm32-unknown-unknown"; do
  # shellcheck disable=SC2086
  cargo clean --workspace $kind
done
rm -rf target/debug/incremental target/nextest target/tmp
du -sh target
