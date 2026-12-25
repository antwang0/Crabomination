#!/bin/bash
# Fresh-seed dflt-mirror sweep on the debug-assertions build — the cheapest
# bug finder on the branch (2026-09-09: two defects in 154 k games, one a
# 6,001-action loop, one an assertion abort; `robustness_grid.sh`'s `gang`
# cells had walked past both).
#
# `dflt` is the pilot the training actors run, so its search reaches boards
# `gang` never builds. Each cell is one pool x one seed x `--games` per
# archetype, both orientations of every pair, on 3 threads.
# `CRAB_MAX_ACTIONS=6000` ends a looping game in under a minute instead of
# holding a thread to the 50,000 cap, and `CRAB_CAP_DIAG=4000` prints the
# board of any game past 4,000 actions (stack targets, linked exiles), so a
# cap names itself in the log. `stuck` is always a defect and `draw` never is
# (CR 104.4); a `cap` is one unless the 50,000-action re-run below clears it,
# or the board is a `MAX_BATTLEFIELD` runaway the re-run cannot say anything
# new about. The Beacon boards (`cube` 1018, 1069, 1076, `all` 1159 — both
# seats past `SCALE_CEILING * 1_000` life, the Beacon shuffling itself back)
# are DRAWS since `(-291)` and `(-292)`, and excuse nothing any more.
#
# ⚠ **A NOVEL CAP IS RE-RUN AT THE PRODUCTION ACTION CAP BEFORE IT IS
# REPORTED, and the script does that itself.** `CRAB_MAX_ACTIONS=6000` is a
# tenth of what production allows — set that low so a real loop ends in under a
# minute — which makes a legitimately LONG game read exactly like a stuck one,
# and the `[SATURATED LIFE]` label cannot tell them apart: that board is
# recognisable, a big slow board is not. `all` seed 1149 was the first: 2 caps
# at 6,000 actions, 41 triggers on the stack at turn 89 on a 40/41-permanent
# Lorehold board — and at `CRAB_MAX_ACTIONS=50000` the same cell reads
# **6,800 decided, 0 undecided**. Slow, not stuck.
#
# So EVERY cap is re-run at 50,000 automatically, labelled or not — `cube` 1204
# read `cap 8 / draw 12` at 6,000 and `cap 0 / draw 20` at 50,000, so excusing a
# labelled cap without the re-run reported 14 non-defects in one block. Caps
# that clear are counted `slow-not-stuck`.
#
# ⚠ **AND A CAP THAT SURVIVES THE RE-RUN IS A DEFECT, FULL STOP.** It used to
# read "unless it is saturated", for exactly one cell. `all` 1159 is the only
# cap ever to survive a re-run: a Beacon of Immortality board (both seats past
# `SCALE_CEILING * 1_000` life, each library holding the Beacon that shuffles
# itself back, so neither seat can be killed OR decked) with a Basilica
# Screecher on it, whose extort moves 1 life a turn between two saturated
# seats. CR 104.4's turn watch could not hold an anchor there — and the reason
# was not the board, it was the digest: it read which permanents were tapped,
# the bot took a 33rd land in bursts, and a 9-sample excursion is one past
# `NO_PROGRESS_MAX_PERIOD`, so every run of returns was thrown away one sample
# short of the draw. The turn digest stopped reading the tap (`b59b3fab`) and
# the cell is `cap 0 / draw 10`. **An unwinnable board has an ending now, so a
# survived cap says the watch has a NEW hole** — start at the
# `no-progress watch:` line of the dump, then `CRAB_PROGRESS_WATCH=<turn>`,
# which prints every field the digest reads so the moving one names itself.
#
# ⚠⚠ **`NO_PROGRESS_MAX_PERIOD` IS NOT THE PARAMETER, AND THE BUDGET IS NOT
# EITHER — measured 2026-09-13 by TWO SESSIONS INDEPENDENTLY, which is why
# both sets of numbers are kept.** Both dumps of `all` 1159 read `since 0/8`:
# the anchor is alive and matching at the moment the cap fires, so it is not
# the period bound that loses it. And more budget does not converge — the SAME
# cell at `CRAB_MAX_ACTIONS=200000` runs to turn **9,099** (4x the actions, 4x
# the turns) and reads **`repeats 6/12`, LOWER than the 10/12 it reached at
# 50,000**; at 400,000 it runs to turn **18,202** and reads **`0/12`**. The
# anchor is re-formed continuously and the count never crosses 12, because what
# moves the digest on that board is the TAPPED SET: both seats spend a varying
# amount of mana every turn (Underworld Connections, extort), and `tapped` was
# one bit per permanent in the fingerprint. **The watch is a periodicity
# detector and this board WAS aperiodic**; no value of its three constants
# closes that — a longer period or a lower repeat count only changes which
# aperiodic board survives. Do not re-price the constants; they have been.
#
# ⚠ **The conclusion one session drew from that — "the shape that would close
# it is a different predicate ('no seat can win or lose'), an adjudication
# change and not a tuning one" — is one step too pessimistic, and the third
# option is the one that landed.** Neither tune the detector nor replace it:
# ask whether the field making the stream aperiodic is PROGRESS. A tap the
# untap step takes back is not, so the turn digest stopped reading it
# (`b59b3fab`), the stream on that board is constant, and the cell is
# `cap 0 / draw 10` with 20,000 replayed games showing no other verdict moved.
#
# ⚠ **A RUNAWAY BOARD SKIPS THE RE-RUN, AND THAT IS THE THIRD THING THE `cap`
# BUCKET HELD.** `cube` 1215: 951 Scute Swarms on a 987-permanent board at turn
# 59, `cap 2 / board 2`, and the cell costs **1,588 s against ~40 s** for the
# seeds either side. The two action caps there are the same runaway a few
# actions short of the bound, so re-running them at 50,000 re-derives a bound
# that has already fired — 12 CPU-minutes in and still going when it was
# stopped. A dump with a seat past `BIG_BOARD` (500) permanents is counted with
# the board caps and the re-run is skipped, with the number printed.
#
# ⚠ **AND A `board` CAP IS NOT AN ACTION CAP AT ALL.** `StopReason::BoardCap`
# ends a game whose battlefield passes 1,024 permanents — a token-doubling
# runaway, bounded on purpose — and it used to be summed into the same `cap`
# counter, which made it the one undecided shape the 50,000-action re-run can
# NEVER clear: a Krenko board doubles past the bound in one activation whatever
# the budget. `cube` and `all` seed 1169 are the worked example (1,967 Goblins
# at turn 29, 1,535 at turn 46) and they read as ten defects until `SimCost`
# split the two. It has its own column now.
#
#   RUSTFLAGS="-C debug-assertions=yes" CARGO_TARGET_DIR=target-audit \
#     cargo build --profile overflow -p crabomination --bin bot_ladder
#   scripts/fresh_seed_sweep.sh "cube all sealed" "725 726 727 728"   # 400 games
#   scripts/fresh_seed_sweep.sh cube "738 739" 400 target-audit/overflow/bot_ladder
#
# Seeds used so far are in PERF's Baseline (search "fresh seeds"); take the
# next ones. A `FAIL` with rc 134 is a panic / assertion under
# `panic = "abort"` — the message is in the log. To replay one capped or
# aborted game, find its pair with a finder test over
# `cube_archetypes(seed, 8)` (see `golden_trace::the_two_hole_relic_warder_
# pair_decides` for the deck and pair-seed derivation) and pin it there.
set -u
POOLS=${1:?pools, e.g. "cube all sealed"}
SEEDS=${2:?seeds, e.g. "725 726"}
GAMES=${3:-400}
BIN=${4:-target-audit/overflow/bot_ladder}
# A seat's permanent count past this is the `MAX_BATTLEFIELD` runaway rather
# than a lead, and its 50,000-action re-run is guaranteed waste — see the block
# that reads it. Raise it only with a board that justifies the number.
BIG_BOARD=${BIG_BOARD:-500}
cd "$(dirname "$0")/.."
. scripts/undecided_by.sh
[ -x "$BIN" ] || { echo "no $BIN — build it (header)"; exit 1; }
cells=0 games=0 cap=0 board=0 stuck=0 draw=0 fail=0 sat=0 slow=0 known_board=0
for pool in $POOLS; do
  for seed in $SEEDS; do
    t0=$(date +%s)
    out=$(RUST_MIN_STACK=33554432 CRAB_CAP_DIAG=4000 CRAB_MAX_ACTIONS=6000 timeout 3600 "$BIN" \
      --a dflt --b dflt --games "$GAMES" --threads 3 --seed "$seed" --decks "$pool" 2>&1)
    rc=$?
    t1=$(date +%s)
    line=$(echo "$out" | grep -E "^[0-9]+ decided" | tail -1)
    by=$(echo "$out" | grep -E "^  undecided_by" | tail -1)
    if [ $rc -ne 0 ] || [ -z "$line" ]; then
      echo "FAIL pool=$pool seed=$seed rc=$rc ($((t1 - t0)) s)"; echo "$out" | tail -30; fail=$((fail + 1))
    else
      echo "ok pool=$pool seed=$seed  $line ${by:+ |$by} ($((t1 - t0)) s)"
      echo "$out" | grep -A6 "^cap: " | head -40
      games=$((games + $(echo "$line" | awk '{print $1 + $3}')))
      if [ -n "$by" ]; then
        capped=$(undecided_by "$by" cap)
        cap=$((cap + capped)) board=$((board + $(undecided_by "$by" board)))
        stuck=$((stuck + $(undecided_by "$by" stuck))) draw=$((draw + $(undecided_by "$by" draw)))
        # `sat` is DIAGNOSTIC ONLY — which board the cap was on, printed in the
        # closing line so a reader can tell the Beacon boards from the rest. It
        # decides nothing: the verdict is the re-run's, below. (`cube` 1018,
        # 1069, 1076 and `all` 1090 / 1159 are the seeds that carry it, i.e. a
        # pool property rather than a seed one.)
        known=$(echo "$out" | grep -c "SATURATED LIFE")
        if [ "$known" -gt 0 ]; then sat=$((sat + capped)); fi
        # A cap this cell cannot explain: RE-RUN IT AT THE PRODUCTION ACTION
        # CAP before reporting it. `CRAB_MAX_ACTIONS=6000` is a tenth of what
        # production allows and is set that low so a real loop ends in under a
        # minute — which makes a merely LONG game read exactly like a stuck
        # one (`all` 1149: 41 triggers on the stack at turn 89, and 6,800 /
        # 6,800 decided at 50,000). Only paid when a novel cap appears, so the
        # common case costs nothing, and the sweep's verdict stops needing a
        # second command to interpret.
        # ⚠ RE-RUN ANY CAP, LABELLED OR NOT. The `[SATURATED LIFE]` label used
        # to mean "an unwinnable board nobody will fix", and since `(-291)`'s
        # turn-granular no-progress watch it means "a board the watch DRAWS,
        # given the turns" — which 6,000 actions does not always allow. `cube`
        # 1204 reads `cap 8 / draw 12` here and `cap 0 / draw 20` at 50,000:
        # every one of the eight was the budget, not the board. Excusing a
        # labelled cap without the re-run reported 14 of them in one block.
        # ⚠ **A RUNAWAY BOARD IS NOT A LEAD AND ITS RE-RUN IS GUARANTEED
        # WASTE.** The re-run exists to tell a LONG game from a stuck one, and
        # a board in the hundreds of permanents is neither — it is the runaway
        # `MAX_BATTLEFIELD` exists for, and the action caps beside it are the
        # same runaway a few actions short of the bound. `cube` 1215 is the
        # worked example: 951 Scute Swarms on a 987-permanent board at turn 59,
        # `cap 2 / board 2`, and the cell itself already costs 1,588 s against
        # ~40 s for the seeds either side (PERF's candidates). Its 50,000-action
        # re-run was still going after 12 CPU-minutes and would have spent the
        # whole `timeout 7200` to re-derive a bound that had already fired.
        # So: a dump with a seat past `BIG_BOARD` permanents is counted as the
        # known runaway and the re-run is skipped, with the number printed.
        big=$(echo "$out" | grep -oE "^  p[0-9]: life -?[0-9]+ bf [0-9]+" \
              | grep -oE "bf [0-9]+" | grep -oE "[0-9]+" | sort -rn | head -1)
        if [ "$capped" -gt 0 ] && [ "${big:-0}" -ge "${BIG_BOARD:-500}" ]; then
          echo "  cap — NOT re-run: a runaway board (${big} permanents), which is what"
          echo "     MAX_BATTLEFIELD is for. Counted with the board caps, not as a defect."
          echo "$out" | grep -A7 "^cap: " | head -30
          known_board=$((known_board + capped))
        elif [ "$capped" -gt 0 ]; then
          echo "  cap — re-running this cell at CRAB_MAX_ACTIONS=50000 …"
          re=$(RUST_MIN_STACK=33554432 CRAB_CAP_DIAG=20000 CRAB_MAX_ACTIONS=50000 \
            timeout 7200 "$BIN" --a dflt --b dflt --games "$GAMES" --threads 3 \
            --seed "$seed" --decks "$pool" 2>&1)
          rerc=$?
          reby=$(echo "$re" | grep -E "^  undecided_by" | tail -1)
          redec=$(echo "$re" | grep -E "^[0-9]+ decided" | tail -1)
          recap=$(undecided_by "$reby" cap)
          # ⚠ AN ABSENT `undecided_by` MEANS TWO THINGS AND ONLY ONE OF THEM IS
          # GOOD. The line is absent when every game decided — the cleared case
          # — and also when the re-run never printed a summary at all: a
          # `timeout 7200`, an abort, an OOM. Reading the second as the first
          # scores a cell that HUNG as `slow-not-stuck`, which is the one way
          # this gate could pass a defect it was built to catch. So the clear
          # requires the `N decided` line and a zero exit; anything else is a
          # failure of the cell, reported as one.
          if [ $rerc -ne 0 ] || [ -z "$redec" ]; then
            echo "  -> RE-RUN ITSELF FAILED (rc $rerc) — NOT counted as cleared."
            echo "$re" | tail -20
          elif [ -z "$reby" ] || [ "${recap:-0}" -eq 0 ]; then
            echo "  -> the ACTION BUDGET, not the board: $(echo "$re" | grep -E '^[0-9]+ decided' | tail -1)"
            echo "     $reby"
            slow=$((slow + capped))
          else
            # ⚠ **A SURVIVED CAP IS A DEFECT, SATURATED OR NOT — and the
            # carve-out that used to stand here is gone with the board that
            # earned it.** `[SATURATED LIFE]` excused a survived cap for
            # exactly one cell, `all` 1159, because CR 104.4's turn watch could
            # not hold an anchor there. It can: the turn digest stopped reading
            # a permanent's tap (`b59b3fab`) and that cell is `cap 0 / draw 10`.
            # Leaving the excuse in would mean the NEXT board the watch cannot
            # draw reports as `known_board` and nobody looks — which is the
            # hole `cube` 1204 already cost fourteen false non-defects for, one
            # step further along. An unwinnable board has an ending now, so a
            # cap that survives 50,000 actions says the watch has a new hole,
            # and the `no-progress watch:` line of the dump is where it starts.
            echo "  -> STILL CAPPED at 50,000 actions — a defect. $reby"
            echo "     read the \`no-progress watch:\` line first: \`repeats N/12\` under 12 on"
            echo "     an unwinnable board means the digest is moving, and CRAB_PROGRESS_WATCH=<turn>"
            echo "     prints every field it reads so the moving one names itself."
            echo "$re" | grep -A7 "^cap: " | head -40
          fi
        fi
      fi
    fi
    cells=$((cells + 1))
  done
done
# `sat` is diagnostic only (which BOARD the cap was on) and decides nothing —
# subtracting it as well as `slow` double-counted a cap that is labelled AND
# cleared, and scored `cube` 1204 at `failures=-8`. What clears a cap is the
# RE-RUN: `slow` if it decided the games. `known_board` is now the RUNAWAY
# skip only (a seat past `BIG_BOARD` permanents, where the re-run would
# re-derive a bound that has already fired) — the saturated-life arm that used
# to feed it is gone with `all` 1159, the one cell it was written for.
# A cap is a defect unless the re-run CLEARED it (`slow`) or it was never
# re-run because the board is a `MAX_BATTLEFIELD` runaway (`known_board`). The
# `[SATURATED LIFE]` label excuses NOTHING — it did not before the re-run
# (that is what `cube` 1204 cost) and it does not after one either, because
# since `b59b3fab` the watch draws those boards.
novel=$((cap - slow - known_board))
[ $((novel + stuck + fail)) -eq 0 ] || fail=$((fail + novel + stuck))
echo "SWEEP DONE cells=$cells games=$games failures=$fail   undecided cap $cap (of which $slow slow-not-stuck, $known_board a MAX_BATTLEFIELD runaway not re-run; $sat carried the saturated label, which decides nothing) / board $board / stuck $stuck / draw $draw"
echo "  stuck and ANY cap that SURVIVES the re-run ($novel) are defects;"
echo "  a draw is CR 104.4 and a BOARD cap is the 1,024-permanent bound doing its job"
[ "$fail" -eq 0 ]
