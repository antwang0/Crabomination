# FRA phase 4 — belief-aware value model

The experiment freezes the FRA V9 seed 43 net. A small neural network adds a correction to its win log odds. Two versions use the same architecture and training procedure. Both see V9's predicted win probability, turn and phase, active player, spell controller and cost, plus each seat's life, hand size, graveyard size, land count, untapped lands and creature count. Only the belief model sees seven additional forecasts.

## What a forecast means

For each view, the sampler pins known cards and draws eight plausible worlds from the FRA evidence posterior. The deck probabilities have a floor of eight effective decks, the best prior variant on the four interaction proxies. This choice is fixed across data generation and all three game arms. The hand-written evidence rules allocate cards to slots. Related candidate positions reuse deterministic salts.

The inputs are the fraction of samples with each of these properties.

* An unknown land in the opponent's hand
* An affordable unknown instant-speed card
* An affordable unknown instant-speed counter
* An affordable unknown instant-speed damage or destruction effect
* An affordable unknown combat trick
* A land available in the opponent's hand after one draw
* A creature costing at least four in the opponent's hand

The last two include known cards. The land forecast assumes no intervening changes and ignores colour requirements. Affordability checks mana and effects. It does not guarantee a legal target or that the pilot will respond. The event labels in the exports use the actual hand for diagnostics only. The first view of each exported game includes a fixed-seed check that replacing unseen cards leaves the input unchanged.

## Training and evaluation

Self-play uses the V9 evidence pilot on both sides. Per turn, collect at most one empty-stack main phase, one empty-stack combat step and one spell with priority held by the other seat. Main and combat views are from the active seat. The response view is from the caster. These snapshots sample opportunities, including cases where no response is available. They do not cover every simulated successor evaluated in play.

The target is the final game outcome for the viewing seat, with half credit for a draw. Unfinished games are excluded. Seeds are spaced by 16, with separate ranges and explicit overlap checks for training, validation, test and the client-built field. Training and validation use native and rated builders. Client decks test transfer to a different builder.

Each head averages three 16-unit tanh networks, with the training normalization folded into the weights. Each seed fits Bernoulli loss and selects its epoch on validation Brier score. The correction is capped at ±0.75 log odds during selection and deployment. The frozen net retains terminal handling. The Rust loader checks a prediction saved by Python before enabling the head. The candidate slot only receives the correction after installation, leaving the field pilot on the original V9 slot.

The primary offline statistic is mean per-position squared probability error (Brier score). Smaller is better. Paired 95% half-widths use game clusters. Comparing the belief model with the board-only control isolates the extra forecasts. Game evaluation uses the ten fixed FRA decks with a seat swap against 200 fresh opponents, then another 400 after reviewing the first field, for 12,000 games per arm. Overall win share equally weights control, splash, three-colour and graveyard groups, with paired intervals clustered by opponent. The fixed opposing pilot uses net67-fixes. The three tested pilots all use the evidence posterior.

## Reproduction

Run from the repo root with the V9 weights and local tournament decks. The commands replace the local phase 4 outputs.

```bash
set -eo pipefail
d=tournament_data/diagnostics/value
cargo build --offline --profile release-fast -p crabomination --no-default-features --example fra_value --bin fra_card_eval
bash scripts/fra_value_collect.sh "$d"
OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 python scripts/fra_value.py "$d" | tee "$d/training.log"
bash "$d/control.sh"
bash "$d/race.sh"
SEED=1907 FIELD=400 bash "$d/race.sh"
PYTHONPATH=scripts python "$d/pool.py"
python -m unittest discover -s scripts -p 'test_fra*.py'
```

Use `--pilot net67-value --value-head tournament_data/diagnostics/value/belief.json --field-pilot net67-fixes` with the FRA gauntlet, `CRAB_FRA_MIN_DECKS=8` and `CRAB_NET=nets/fra-v9-s43.safetensors`. Leave `CRAB_FRA_HAND_MODEL` unset. Both JSON files require the V9 base. The experiment changes neither the client nor the default recommendation profile.

## Outcome

On 48,951 held-out positions the belief model improved Brier scores over V9 on both fields. The extra improvement over the board-only head was uncertain. Live spell-response views contained only 15 affordable unknown counters in 8,046 windows by the effect classifier. Those positions cannot establish improved counterspell play.

Across the two gauntlets (36,000 games), board only gained 0.54 ±0.49 points against V9 and belief gained 0.15 ±0.61. Belief trailed board only by 0.39 ±0.52 points. These are approximate paired 95% half-widths. The same ten lists recur across both fields. Keep both challengers opt-in. Full results are in the local tournament directory under `diagnostics/value/README.md`.
