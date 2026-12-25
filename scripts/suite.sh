#!/usr/bin/env bash
#
# The suite, all but the client's tests.
#
#   scripts/suite.sh            # both halves, one after the other
#   scripts/suite.sh rules      # the cards, `core_rules`, the small crates
#   scripts/suite.sh engine     # the engine's own tests, a sample of the
#                               # Commander precons played out among them
#
# CI runs the halves side by side. `CARGO=scripts/fast.sh` in front builds with
# nightly's parallel frontend, as that script does. To run one test:
#
#   cargo nextest run -p crabomination_tests --test recent_b -E 'test(NAME)'
#
# WHY NOT ONE `cargo nextest run --workspace`
#
# nextest starts a process for each test, about 20 ms of it. The card tests are
# 28,000 tests of a few milliseconds each, so most of their time was that: 214 s
# on four cores against 25 with a process a program (2026-12-25). So they are
# `cargo test`'s. `core_rules` and the engine have the long tests; nextest runs
# them beside each other, and they gain little from sharing a process.
#
# The engine's own tests play whole games. Against an engine at opt-level 1 they
# take 104 s rather than 470, and the precons 7 minutes rather than 40; it is
# a build of its own, about 12 minutes from nothing (PERF "the test programs
# evened out").
#
# A card test that aborts (a stack overflow) ends its program's run, and the
# tests after it go unreported. The message names the thread, which is the test.

set -uo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

cargo="${CARGO:-cargo}"
failed=0

# The engine is strict by itself under nextest (`answer_log_level`), and has to
# be told to be under `cargo test`.
export CRAB_ANSWER_LOG="${CRAB_ANSWER_LOG-strict}"

rules() {
    local suite=(--workspace --exclude crabomination_client --exclude crabomination --no-fail-fast)
    # Every program of crabomination_tests but `core_rules`.
    local cards=() dir name
    for dir in crabomination_tests/tests/*/; do
        name=$(basename "$dir")
        [ "$name" = core_rules ] || cards+=(--test "$name")
    done
    "$cargo" test "${suite[@]}" "${cards[@]}" -- --format=terse || failed=1
    # `--tests` leaves out the example programs, which CI builds.
    "$cargo" nextest run "${suite[@]}" --tests \
        -E 'not (package(crabomination_tests) and not binary(core_rules))' || failed=1
}

engine() {
    # Only the engine: with the catalog optimized too the precons took 230 s
    # rather than 276, and the build 844 s rather than 575 (2026-12-25).
    "$cargo" nextest run -p crabomination --lib --no-fail-fast \
        --config profile.dev.package.crabomination.opt-level=1 \
        --config profile.dev.package.crabomination_base.opt-level=1 || failed=1
}

case "${1-all}" in
    rules | engine) "$1" ;;
    all) rules; engine ;;
    *) sed -n '3,14p' "$0" >&2; exit 2 ;;
esac
exit $failed
