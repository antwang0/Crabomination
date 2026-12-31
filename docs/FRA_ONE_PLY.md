# FRA one-ply search

The opt-in `one-ply` pilot in `fra_card_eval` compares every move returned by the concrete decision menu. It runs in the two-player recommendation simulator. The regular recommender, the earlier instant model and the client keep their original defaults. Against the client's own search it lost by 6.75 +- 4.23 points on one field (74.5 % to 81.25 %, 400 games each, 2026-12-31; ML_NOTES x70b), so it is not for the client.

## Which decisions are covered?

Whenever the scored pilot submits an action, the search generates the seat's menu. It includes priority passes, casts and their target combinations, modes, X values, land plays, abilities, combat declarations and prompt answers. For counterspells it also tries spell IDs on the stack. It preserves distinct card IDs even when two cards have identical names and stats. The original pilot's move is restored if missing and scored first. There is no learned shortlist or four-action filter.

The first ply is exhaustive **within that menu**. The simulator uses automatic mana payment, so individual mana taps are outside this comparison. The existing generator bounds combat to eight eligible creatures per side, caps lists at 256 moves, tries up to 64 target combinations per generated action and normally tries X values from zero through 12. Loyalty X is bounded by eight. Some replay costs only probe the first 16 answers. Open-ended prompts use suggestions. Specialized cast permissions and combinations that only become legal together can be missed. An unflagged menu is not proof of completeness.

## How a decision is scored

1. Sample a hidden deal with the evidence model. Keep the same sampled world and starting random streams across all candidates. `--ply-samples N` repeats this N times, with one by default.
2. Apply each candidate to its own copy. For a forced move, evaluate that successor directly. For a choice, both seats use the frozen V9 evidence pilot through the rest of the current turn. This allows a spell to resolve, an opponent to respond or a block to affect combat damage. Only the first decision branches over the whole menu.
3. Score wins, draws and losses as 1, 0.5 and 0. Otherwise read the V9 win probability for the acting seat. Compare the sums over equal numbers of samples. If a branch fails, stalls or runs out of the 96-action budget, keep the baseline for the whole decision. Ties with the baseline also keep it.
4. Reapply the winner to the actual game. Sampled states never replace the live state. In `--ply-audit` mode only record what would change.

An empty attack set still counts as a declaration. The search respects the bot's declaration state and marks the declaration in each continuation. For blocks, choosing removal first leaves the bot free to declare later. On lengthy chains the pilot keeps scoring all candidates but stops overriding the base bot after 16 changes in a single step. The audit and live pilot both record proposed changes, while only the live pilot records actual switches.

The continuation uses the ordinary bot, so its play still affects these estimates. In particular a main-phase pass can lead to spending the mana in the second main phase. The first implementation does not impose the instant experiment's reservation policy. One sampled deal is deliberately cheap and noisy. A preference for one action in one sampled world can disappear with more samples.

## Matched pilot test

Run from the repository root with the local tournament workspace, the V9 seed 43 checkpoint and NumPy. The script chooses a separate `net67-evidence` opponent and tests both seats on the three tournament lists and the two interaction-heavy lists.

```bash
set -eu
cargo build --offline --profile release-fast -p crabomination --no-default-features --bin fra_card_eval
d=tournament_data/diagnostics/one_ply
for mode in base audit trial; do
  bash "$d/run.sh" "$mode" 20 2323
done
python scripts/fra_one_ply.py "$d/2323-20"
for mode in base trial; do
  bash "$d/run.sh" "$mode" 80 2371
done
python scripts/fra_one_ply.py "$d/2371-80" --live-only
cargo test --offline --profile release-fast -p crabomination --no-default-features --lib -- recommend::one_ply server::decision_menu
python -m unittest discover -s scripts -p 'test_fra*.py'
```

The audit must reproduce the baseline per-opponent scores byte for byte. The report separates decisions with multiple choices, total candidates, candidates scored in all requested worlds, flagged limits, missing baseline moves, failed comparisons and actual changes. The limit counter includes absent menus and conservatively flags X fan-out even when mana would make X above 12 impossible. The missing-baseline counter includes differences in action representation. Neither counter measures how many legal moves are absent. Game deltas are paired by opponent and include both seats.

## Follow-up experiments

The following commands use the same checkpoint and evidence settings as the first live trial. The three-sample test reuses the saved baseline and one-sample field. To regenerate those too, run the 2371 commands above.

```bash
set -eu
d=tournament_data/diagnostics/one_ply
bash "$d/run.sh" three 80 2371
python scripts/fra_ply_study.py samples "$d/2371-80"
for arm in base trial three; do
  bash "$d/run.sh" "$arm" 40 2579
done
python scripts/fra_ply_study.py samples "$d/2579-40"
python scripts/fra_ply_study.py samples "$d/2371-80" --extra-field "$d/2579-40"
bash "$d/ub.sh" 2539 120
python scripts/fra_ply_study.py ub "$d/ub-2539-120"
bash "$d/ub.sh" 2617 120 confirm
python scripts/fra_ply_study.py confirm "$d/ub-2617-120"
bash "$d/rate.sh"
python scripts/fra_instant_ratings.py "$d/ratings" --one-ply
python scripts/fra_ply_study.py ratings "$d/ratings"
```

### Which changes help U/B?

The optional `--ply-groups` argument takes comma-separated categories. A leading `!` selects their complement. Omitting it enables all groups. A category controls whether the search may replace the ordinary pilot's action. It never removes alternatives to make a different second choice win. For example, if the highest-scoring change is a land play and land overrides are off, the bot keeps the original move. The search can skip entire menus when the window cannot be enabled. Its decision counter still advances. The `--ply-trace` option logs each applied change with the step, turn, old and new actions, and card names.

| Group | Definition, applied in order |
|---|---|
| attack, block | Decisions in the attack or block declaration menu, including changes to or from another action. |
| prompt | A pending engine decision, including target prompts and mulligans. |
| stack | Any remaining decision with something on the stack, including passes and abilities. |
| land | Either action is a land play. |
| instant | Either action is an ordinary cast of an instant from hand. |
| main | Other decisions during the acting seat's main phases. |
| other | All remaining changes. |

The U/B study compares the base pilot with full search, each group separately (attack and block together), the union of instant and stack changes, and its complement. The union is a proxy for interaction. It includes some non-instant responses and excludes some instants, particularly when a land or declaration takes precedence. The group effects can interact because changing a decision changes later opportunities. They need not sum to the total. Trace counts describe changed actions, including equivalent orders of an attack or block. Only the game comparisons measure wins.

### Sampling and rankings

Sampling compares one and three shared deals against the same 80 opponents, with the first deal common at identical decision indices. Each difference is paired directly at the opponent level. Opponent labels, list order and complete pairs are checked before reporting. The fixed seed and field size in the launcher identify the actual opponents.

For card ratings the tested pilot plays both sides. The experiment uses 360 Sealed decks, a cap of 80 compatible decks per instant, one seat-swapped pair, seed 2411 and a common static swap selector. It verifies card coverage, swap counts and average predicted gains. Human GIH comes from the archived 23 October 2026 Premier Draft report. The paired bootstrap uses 5,000 resamples of matched cards with midranks recomputed for every resample. It describes sensitivity to which cards are included. It does not incorporate uncertainty in each simulated swap estimate or the human rating. Use the current matched baseline for this experiment.
