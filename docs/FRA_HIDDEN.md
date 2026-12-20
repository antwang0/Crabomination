# FRA hidden information audit

## Which information reaches a decision?

| Path | What the pilot sees or samples | Implication |
|---|---|---|
| Value inputs in `server/encode.rs` | Own hand, remaining own library counts by name, public board and graves, opponent hand and library sizes | The net has no explicit forecast of opponent interaction. The own library is grouped without draw order. |
| Self-play in `selfplay_train.rs` and `selfplay.rs` | The standard FRA leaf script uses default scored actors. Their simulation profile inherits one redeal from `round55_default`. Recording encodes each seat separately. | A simulation can know the opponent's unseen card multiset. Training a seat-relative encoder alone does not remove that advantage from generated actions. The learned allocator here is a separate model. |
| Client and lobby search | The evidence profile observes public and known cards, pins known slots, samples a compatible list and fills unknown slots. MCTS uses this in `mcts.rs`, scoped decision bases in `policy_pilot.rs`, and the mulligan path in `bot.rs`. | This is the baseline for improving hidden predictions. The generic sampler can fall back to the true list if no deck can be sampled. Check the fallback counter. Format autodetection can inspect hidden zones. The FRA tests explicitly select the format. |
| FRA gauntlet | `net67-fixes` uses the scored default with the selected V9 weights and FRA fixes. Its simulations shuffle the actual remaining list. | Use the new `net67-evidence` for the same net and fixes with a pinned FRA posterior. It is still a scored pilot, distinct from the client MCTS configuration. |
| Counterfactual training in `recommend/graveyard_audit.rs` | Historical land, graveyard and Theorix branches pin known cards and shuffle the actual unseen list once per paired continuation. | Set `CRAB_BRANCH_HIDDEN=evidence` to use the FRA posterior, or `posterior` for uniform slot allocation within the sampled deck. The default `list` reproduces prior data. Use the evidence pilot for continuation decisions as well. |

The actual unseen list is appropriate when that decklist is public. In closed-list sealed play it conveys information about colours, copies and potential answers that public observations need not establish. A list shuffle still randomizes the hand and draw order.

## Experiment

Run from the repository root with the FRA assets installed.

```bash
cargo build --offline --profile release-fast -p crabomination --no-default-features --example fra_hidden --bin fra_card_eval
bash scripts/fra_hidden.sh
python -m unittest discover -s scripts -p 'test_fra*.py'
```

The experiment uses a 300-deck heuristic and rated bank. Training uses 240 heuristic and 240 rated games. The two evaluation fields use 80 new games each, one with the native builder and one with the client builder. Seeds are spaced by 16 to avoid neighbouring XOR pool seeds. The standard census bots play the games independently of the observational sampling. Each turn contributes at most one precombat main-phase snapshot from both perspectives. Empty unknown hands are excluded.

In every training choice the positive is the held card and the alternatives are all remaining unknown cards of that player, with copies counted separately. This uses hidden identities for supervision. At inference the candidates come from the public-evidence deck posterior. A regularized conditional logit assigns each remaining card a weight for the next slot. The score uses card type, cost, visible lands, turn, missed land drops and mana left open while holding that slot. It does not see the true unseen list. All estimates describe simulated behaviour. Human bluffing and play patterns could differ.

Six variants use matched states and 32 samples per view.

* **Evidence** uses the existing hand-written likelihood factors.
* **Posterior** assigns hand slots uniformly from a sampled list.
* **Board** learns card and board features with all held-action features disabled.
* **Learned** includes the held-action features.
* **Tempered** uses the learned model and reduces the concentration of the deck probabilities when the effective deck count would fall below eight. Effective count is the inverse sum of squared normalized probabilities. This is a sensitivity test, with eight chosen before scoring.
* **Floor** uses the same concentration adjustment with the hand-written evidence factors. This exploratory control was added after looking at the native results to isolate the source of the gain.

The example replaces unknown opponent hand identities and unknown library identities below the top for one sample per view. It checks that a fixed seed gives identical dealt zones for both seats. It also checks unknown hand size and rejects sampler fallbacks. The Python scorer rejects repeated views, unpaired labels and overlapping game seeds. The checks cover the deal, not every downstream policy decision.

## Reading the reports

The default output is the local directory `tournament_data/diagnostics/hidden`. The primary hand metric is the sum of squared errors for card-name presence, including predicted cards missing from the actual hand. The primary capability metric is mean Brier score across five events. Both are lower-is-better. Multiset overlap counts duplicate copies and is higher-is-better. True-card negative log probability uses half-count smoothing on presence and omits absent cards, so it is a secondary diagnostic. Differences in `results.tsv` use the hand-written evidence baseline with approximate 95% half-widths clustered by game. The calibration table groups forecast probabilities by tenths.

Capabilities are any unknown land, affordable instant-speed card, affordable instant-speed counter, affordable instant-speed damage or destruction effect, and the engine's affordable combat trick. These are mana and effect proxies. A legal target, beneficial effect, or live spell to counter is not required. Precombat snapshots do not evaluate the attack-triggered trick adjustment or unobserved human responses.

For opt-in FRA inference, set `CRAB_FRA_HAND_MODEL` to the resulting `learned.json` before process startup and use the evidence sampler. Set `CRAB_FRA_MIN_DECKS=8` only to repeat the concentration experiment. Both settings are process-wide and cached. Keep the opposing pilot fixed when comparing runs. The client defaults and V9 checkpoint remain unchanged.

## Phase 3 findings

Across 6,351 held-out views the existing distribution had fewer than three effective decks in over 36% of positions on each field. Softening concentrated distributions to eight effective decks and learning hand allocation reduced mean five-event Brier error from 0.06949 to 0.06620 on native decks and 0.07165 to 0.06631 on client decks. Sampled card overlap declined on both fields. The exploratory four-event score excluding land was best with the existing hand rules and the deck floor alone. The learned model's biggest improvement was land prediction.

In 19,200 matched gauntlet games the changes against the V9 scored evidence pilot were 0.00 ±0.53 percentage points for the learned hand model, +0.14 ±0.54 for the deck floor and −0.10 ±0.67 for both. These approximate 95% intervals cluster by opponent. Keep the defaults. For a follow-up, evaluate the floor on actual response windows with a spell on the stack, then test the client search. Local results and reproduction scripts are in `tournament_data/diagnostics/hidden/`.
