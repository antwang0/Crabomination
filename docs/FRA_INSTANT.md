# FRA instant timing benchmark

The instant challenger runs inside the two-seat recommendation simulator. It uses the frozen V9 seed 43 net with evidence sampling and a minimum of eight effective decks. The default pilot, deck builder and client are unchanged. The same observation can yield several plausible actions. The experiment compares them on shared hidden deals, then learns which comparisons warrant search.

## Decisions

| Window | Choices |
|---|---|
| Main-phase instant | Keep the cast, pass while preserving the card, or change the target or mode. |
| Mana reservation | When the proposed spell would leave an instant unaffordable, compare the spell with passing and, where available, an alternative spell that keeps the instant affordable. |
| Opponent spell | Consider responding, passing, or changing the response. Explicit counter targets include spells below the base pilot's threat threshold. |
| Combat | Consider an instant or pass at priority, leaving attacker and blocker declarations to the pilot. |
| Opponent end step | Consider spending mana before untapping or keeping the card. |

An explicit hold keeps the selected instant and its mana through subsequent ordinary empty-stack main-phase casts that turn. It permits land drops, combat, responses and spells that leave enough mana. Activated abilities and taxes that appear later can still consume mana. Each comparison focuses on one instant and up to four actions, including the base pilot's choice. The experiment covers ordinary hand casts. Flash creatures, unusual cast permissions and all combinations of several instants are outside that scope.

## Training

The exporter runs continuations on cloned states. The evidence sampler observes public and known cards, pins known slots, and samples the other hidden cards. Alternative actions in one sample share the same deal and initial random streams. After the initial choice the base evidence pilots continue the game, with the reservation enforced where applicable. Invalid or unfinished branches exclude the full comparison. The dataset records action strings, outcomes, features and how many continuations cast the selected card, including later use. A card used after a hold may be cast on a later turn.

For each action class we record at most one position per pilot per game. Combat has separate slots after attackers and after blockers are declared, both requiring attackers. Training uses 40 opponents and four continuations per arm. Validation uses 20 separate opponents and eight continuations per arm. On both fields we use one seat-swapped pair on each of five decks. Three are the tournament lists and two are synthetic test lists with extra interaction. The blue deck emphasizes counters and bounce. The green deck emphasizes protection and tricks. The synthetic lists are not tournament builds. Validation replays must reproduce the unmodified field results.

The ridge model predicts the mean change in game win share relative to the current pilot. Inputs include timing, life, hand and board counts, spell and target properties, role indicators and identities with at least six training examples. Roles include movement, sacrifice, exile and base power/toughness changes. The model does not change the earlier belief network's inputs. Each position has equal total weight. A cutoff per class allocates search to roughly the highest-scoring quarter of training choices with a predicted loss no worse than three points. The cutoff is folded into the corresponding class coefficient. The held-out proposal score estimates using those choices directly. Live search tests them again.

## Live evaluation

The bot considers at most one window of each class per turn, with separate slots for the two combat windows. For a shortlisted alternative, it compares that alternative with the base action in three new shared worlds. It simulates through the following turn or 120 actions, whichever comes first. Terminal outcomes count directly. Otherwise V9 estimates the remaining win probability. A switch needs a mean gain above 0.025 and a successful engine dry run. A failed simulation or tie keeps the base choice.

The head-to-head comparison uses the same 200 fresh opponents and both seats with an unchanged field pilot. The rating experiment instead uses each pilot on both seats, comparing the original and swapped deck against the same opponent. The 17Lands reference is the archived 2026-10-23 FRA Premier Draft games-in-hand snapshot. It is an external diagnostic for these Sealed swaps. Player skill, deck choice and card context all affect the human metric.

## Reproduction

The tournament workspace stores the model, deck lists, launchers, raw rows, logs and reports in `tournament_data/diagnostics/instants`. Run from the repository root with NumPy, the V9 checkpoint and the FRA pool report available. The commands below assume an empty output directory with the launchers and input decks in place. Archive earlier outputs first. The collector refuses to overwrite either replay file.

```bash
set -eu
cargo build --offline --profile release-fast -p crabomination --no-default-features --bin fra_card_eval
d=tournament_data/diagnostics/instants
bash "$d/play.sh" base
bash "$d/play.sh" train
python scripts/fra_instant.py "$d" train
bash "$d/play.sh" check
bash "$d/play.sh" valid
python scripts/fra_instant.py "$d" eval
bash "$d/play.sh" trial
python scripts/fra_instant.py "$d" games
bash "$d/swaps.sh"
for arm in base trial; do
  bash "$d/rate.sh" "$arm"
  bash "$d/rate.sh" "$arm" focus
  bash "$d/rate.sh" "$arm" rare
done
python scripts/fra_instant_ratings.py "$d"
python -m unittest discover -s scripts -p 'test_fra*.py'
```

To try a different deck, reuse the environment in `play.sh`. Pass `--pilot instant --instant-model "$d/model.json" --instant-samples 3 --field-pilot net67-evidence` to the gauntlet. To gather training data, substitute `--instant-data NEW.jsonl` for the model option. The evaluator logs opportunities, searched positions, changed actions and failed comparisons per category. Training and evaluation profiles use seeds 2011 and 2029. The five-list gauntlet uses 2063. The three single-card swaps use 2111 and a separate 400-opponent field. Game comparisons cluster paired differences by opponent, including both seats. The swap report also measures how much each pilot changes the appeal of each swap.

The set comparison uses seed 2003 and 640 decks with a cap of 48 eligible decks per nonland. It repeats the instants with a cap of 160. Vraska, Soul of Stone needs a wider pool of 1,600 decks. The report keeps the larger sample where runs overlap, checks card coverage, counts and predicted gains, and gives tie-aware Spearman correlations with approximate individual intervals. Counts below the cap reflect limited compatible mana bases. The intervals on the two ratings are separate and do not measure the uncertainty in their difference.
