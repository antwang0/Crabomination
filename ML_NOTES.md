# ML notes — bot/net experiment history

Long experiment narratives: what was gated, what was adopted, and the dead
ends. Moved here verbatim from `FEATURE_ROADMAP.md` "Tier 13 — AI" so nobody
re-derives a refuted hypothesis. Never summarize an entry away — a dead end
only stays dead while the reasoning that killed it is readable.

## Tier 13 — AI

> ⚠ **Round 88 (2026-11-24) — read before citing any attention, `--blocks`,
> TableNet-blocks or "unknown card" result below.** candle 0.11's
> `ops::softmax_last_dim` and fused `ops::layer_norm` (taken by
> `LayerNorm::forward` on contiguous input) have no backward pass, so every
> `--attn` net trained before round 88 has q / k at their random init (the
> champion's and the policy champion's `attn.q`/`attn.k` are bit-identical),
> and every `--blocks` / TableNet block had frozen ln1 / ln2 and q / k with
> the residual branches detached — the "blocks collapse" of TableNet runs
> 3-4. Attention results measured V / O mixing over a fixed random mixer;
> blocks results measured a broken block. Also: a card row a net never
> trained on is its N(0, 1) init, not "unknown" (row 0 is a trained vector),
> and padded rows were zeros, a third encoding — so "reads them as unknown"
> below is wrong for every net trained after the vocab append. Fixed in
> round 88 (`ln_with_grad`, composed softmax, `pad_rows_with_row0`,
> `--reset-unseen`); see the Round 88 entry at the end.

- 🟢 **Deck-net re-gate (2026-08-24) — the fifth and sixth gates land on
  the historical band, and the committed-artifact defect closes without a
  retrain.** All seven committed `deck-latest` checkpoints were vocab 153
  against a live 164 (TODO "ML — defects found 2026-08-24"), which killed
  `--use-deck-best` and every deck-net consumer. But the deck stream rides
  along in every `selfplay_train` run, so the r41/r45 directories already
  held current-vocab deck nets. Two were gated, pre-registered in
  `.ladder/run_deck_regate.sh` (800 games × 12 pools per cell, ladder
  seeds 43/97, static judge as control — the round-11 re-gate shape):

  | artifact | seed 43 | seed 97 | pooled |
  |---|---|---|---|
  | nets_r45_ctrl_s43/deck-latest | 59.6 [58.6, 60.5] | 61.1 [60.2, 62.1] | 60.3 |
  | nets_r41_v7_s43/deck-latest | 59.7 [58.7, 60.7] | 61.5 [60.6, 62.5] | 60.6 |

  Six independent gates now (61.7 / 60.7 / 60.0 / 61.8 / 60.3 / 60.6):
  the deck net remains the program's one stable result, and the band
  survives training eras it was never re-measured under. The two
  artifacts are a statistical tie (0.3 pooled apart against ±1 cells), so
  the pick is by provenance, not by number: the r45 net — the newest
  champion-class run — is committed as **`nets/deck-champion.safetensors`**,
  reviving `--use-deck-best`, `--gate-builder-hc` and `--distill-gen`.
  Worth noting: the ladder-seed split (both nets ≈59.6 on seed 43, ≈61.3
  on seed 97) tracks the seed's pool field, not the net — pool-level
  clustering, the builder-v3 lesson restated. The structural hazard was
  closed separately by the fifty-fourth pass's `VOCAB_SNAPSHOT` freeze
  (see "The deck-net vocabulary freeze" below): names own frozen indices
  and the table only grows at the end, so a card addition no longer
  retires nets. This artifact is at the frozen size (164) and loads under
  `vocab_fit`.

- ⚪ **Round 51 (2026-08-23) — the fetch as searched arms is +0.35 and
  UNRESOLVED; the demand-aware ranking under it is a precise ZERO. The
  round's lesson is that a search-level flag cannot inherit the paired
  precision a heuristic-level flag gets.** Pre-registered in
  `.ladder/run_r51_fetch.sh`.

  | part | cells | pooled | widths | pairs that diverged |
  |---|---|---|---|---|
  | A `fetch_arms` | 50.3 [49.7, 50.9] / 50.4 [49.8, 51.0] | 50.35 | ±0.59 / ±0.60 | 4682 / 6000 |
  | B demand ranking | 49.9 [49.8, 50.0] / 50.0 [49.8, 50.1] | 49.95 | ±0.11 / ±0.15 | 46 / 6000 |

  **The hole was real and bigger than pitched.** `Decision::SearchLibrary`
  had never reached the MCTS menu at all: `MctsBot::next_action` falls
  through to the heuristic on *any* pending decision, so every tutor and
  every fetchland in this program's history was answered by
  `decide_library_search`'s fixed ranking — and inside rollouts by
  `AutoDecider`, which takes the **first eligible hit**. The rollouts were
  scoring fetches worse than the bot that plays them.

  **Part A does not adopt.** Both cells sit above 50 and both intervals
  *include* it. Under the round-50 rule (adopt a sub-0.5 effect only when
  both cells clear 50) that is not a result. Direction is consistent
  across two seeds and the flag is left in, off by default, as
  `mcts-net-fetcharms`.

  **Why Part A is imprecise and Part B is not — this is the transferable
  part.** Round 50 established that near-mirror antithetic pairs
  contribute no variance, so a rare flag gets measured unusually tightly.
  Part B inherits exactly that: 46 of 6000 pairs diverge, rho −0.985,
  ±0.11. Part A cannot. Adding arms perturbs the search's own random
  stream, so **4682 of 6000 pairs diverge** and the pairing collapses back
  to the program's usual ±0.6 — the *same* underlying decision density
  (~0.25 fetches/game), measured 5× less precisely, purely because the
  intervention is inside the search. A flag that changes what the search
  *does* buys precision only by running more games; a flag that changes a
  fixed answer gets it free. Budget accordingly: sub-0.5 search-level
  effects need ~4× the cells that a heuristic-level one does.

  **Part B is a genuine zero, not an underpowered one.** At ±0.11 and
  ±0.15 this is one of the tightest cells the program has ever run, and it
  says the demand-aware read is worth nothing: ranking basics by unmet
  pips in hand rather than by supply alone, and tutor hits by castability
  before mana value, changes 46 games in 6000 and wins none of them net.
  The supply-only heuristic was already picking the same card almost
  always — the two reads only differ when the hand's colour demand points
  away from the scarcest source, which sealed pools rarely produce.

  **What is kept, and the honest justification.** The demand-aware ranking
  stays on by default with `legacyfetch` as the control, and it is *not*
  justified by measurement — it bought nothing. It is kept as a
  consistency change: `ChooseColor` has counted pips in hand since it was
  written and this is its sibling decision reading the same signal, plus
  `rank_library_search` is the seam `fetch_arms` needs. Recorded here so
  nobody later cites round 51 as evidence that it helped.

  **Do not re-open the fetch on a valuation theory.** Two mechanisms tried
  at once, and the *menu* half is the only one with a pulse. That matches
  item 1b (menu holes pay, valuation refinements do not) — but this is the
  first menu hole to come back unresolved rather than positive, and the
  likely reason is the one the pre-registration named: a fetch's payoff
  usually lands past the 3-turn horizon, so the sims price it on noise.
  The same horizon limit killed the simulated mulligan (r49, 47.45).

- 🟢 **Round 50 (2026-08-23) — the planeswalker cash-out fix is +0.25,
  replicated, and the round's real lesson is that a *rare* effect is not
  an unmeasurable one.** Pre-registered in `.ladder/run_r50_walker.sh`.

  | cells | pooled | interval widths |
  |---|---|---|
  | 50.3 [50.1, 50.5] / 50.2 [50.1, 50.3] | **50.25** | **±0.21 / ±0.12** |

  **The fix.** `pick_loyalty_ability`'s guard restricted the bot to
  loyalty-SPENDING abilities whenever total enemy creature power met
  *current* loyalty. That fired essentially always past the opening
  turns, so the bot dumped loyalty the turn a walker landed and let it
  die: **zero plus activations against eight minuses** across every
  recorded human game, including Ral Zarek spending its last point to
  strip one card and die with a `+1` available. The read now counts only
  creatures that could actually attack, subtracts our untapped blockers,
  and compares against the loyalty the walker would have *after* its
  best plus.

  **My pre-registered reading of this band was wrong, and the error is
  worth more than the result.** The script called 50.0–50.5
  "underpowered by the deck field, not evidence against", assuming a
  rare class could not be resolved. Both cells' intervals *exclude* 50,
  so it is resolved: small, real, replicated. The reason is a property
  of the paired design nobody here had exploited: **when most antithetic
  pairs are exact mirrors they contribute no variance, so the few games
  that differ are measured with unusual precision.** ±0.21 and ±0.12
  against this program's usual ±0.57. The zero-incidence games are not
  wasted — they are perfect controls.

  **This splits a class the program had lumped together.** The five
  earlier "zero incidence" flags (buff2for1, convlands, walkerchip,
  impulse, …) returned **exactly 50.0 at ±0.00** — the flag never
  changed a single game. This one returned 50.25 with tight bounds: it
  fires rarely and helps when it does. Those are different findings and
  the ladder distinguishes them cleanly. **Do not write off a
  rare-card-class flag as unmeasurable before running it** — if it fires
  at all, the paired ladder will resolve it; if it returns a hard 50.0
  ±0.00, that is a genuine statement that the field never reached the
  situation.

  The fix is unflagged and on by default (it is a correctness-class
  repair of a guard that was wrong three ways at once); `walkerlegacy`
  stays as the reproduction control, and the two regression tests —
  `defended_walker_banks_the_plus` and the pre-existing
  `doomed_walker_cashes_out` — pin both sides of the read.

- 🔴 **Round 49 (2026-08-23) — simulating the mulligan is 2.5 points
  WORSE than the predicate it replaces, and it is not the horizon, not
  the sample count and not the cost.** The second mechanism to fail on
  this decision, and the first to fail *downward*. Pre-registered in
  `.ladder/run_r49_mullsim.sh` at +0.5 to +1.5.

  | cells | pooled | cost |
  |---|---|---|
  | 47.2 / 47.7 | **47.45** | 0.2 s/game both sides |

  **Why it was tried.** `bot_probe --deck sos` over 300 games: Mulligan
  is 358 of 1424 decisions — **25.1 %, more than double the next kind**
  — and it sets up the whole game. It was also the only high-volume
  decision still answered by a predicate that never looks past the
  opening hand, while modes, optional triggers and sacrifice-for-value
  are all judged by playing the state forward. `mull_sim` plays keep and
  mulligan forward four turns over six determinised samples each and
  takes the better, so the cost of going down a card is measured rather
  than priced by a threshold.

  **What was ruled out, in order.**
  - *Cost*: 0.2 s/game for both profiles. Not a latency trade.
  - *"It mulligans too eagerly"* — the first hypothesis, and wrong.
    Mulligan decisions per game are **1.245 (gang) vs 1.28 (mullsim)**,
    i.e. the same rate. Same volume with a worse win rate means the sim
    is a worse *discriminator*, not a more aggressive one.
  - *Sample noise*: verdicts were compared at 6 and 24 samples over 12
    hands — **zero flips**, with a stable ~5.8-point branch gap. The
    6-sample estimate is not the problem.
  - *A rigged comparison*: both branches reach the same turn with a
    pending-free state, so the mulligan branch is not being scored at an
    earlier, less-developed point.

  **What is left, stated as the hypothesis it is.** A four-turn horizon
  scored with `eval_material` measures *board development*, and that is
  a poor proxy for whether an opening hand wins games. The shipped
  predicate — 2–5 lands plus a castable early play, with colour-screw
  awareness — encodes real knowledge about the whole game that a short
  material rollout does not recover. This rhymes with round 44: the
  evaluator is unreliable on state shapes it was not built for, and
  "turn-5 material" is not what a mulligan decision is about.

  **The pair of results is the finding.** `mull_quality` (a better
  predicate) was 50.2 % [49.6, 50.8] over 28 800 games; `mull_sim` (a
  different mechanism entirely) is 47.45 %. Two independent attacks on
  the highest-volume decision in the game, one null and one clearly
  negative. **The opening-hand decision is not where this bot is losing
  games, and the shipped predicate is better than it looks.** Both
  flags stay default-off with their tests as documentation.

  Method note: `mull_sim`'s first test passed *vacuously* —
  `mulligan_branch_value` answers a pending decision with
  `perform_action` and returns `None` when none is pending, and the
  hand-built state had no mulligan pending, so both branches returned
  nothing and the comparison was empty. The shipped test builds through
  `start_mulligan_phase` and asserts both branches simulated before
  comparing them. A green test is not evidence until you have checked it
  can fail.

- 🟡 **Round 48 (2026-08-22) — target arms re-confirm at +1.05, but
  fixing their ranking flaw was worth ~+0.1 and this design cannot
  resolve it; the champion's real level is 55.2 / 53.65, not the ~52.7
  / ~51.2 that has been quoted since round 26.** Pre-registered in
  `.ladder/run_r48_rearm.sh`.

  | part | cells | pooled |
  |---|---|---|
  | A `mcts-net-deep` vs `mcts-net-noarms` | 51.1 / 51.0 | **51.05** |
  | B `net` vs `atk-sim` (reference) | 55.9 / 54.5 | **55.20** |
  | B `net` vs `gang` (reference) | 54.1 / 53.2 | **53.65** |

  **A: the adoption replicates tightly, the fix inside it does not
  measure.** Round 46 adopted target arms at 50.95 with a flawed
  alternate ranking — alternates ordered "opposite side from whatever
  the auto-targeter chose", which spends an arm on a self-target
  whenever the baked-in pick is already correct. Filtering alternates to
  the side the slot wants reads **51.05** against the same control:
  **+0.1 over r46, against a ±0.57 cell.** Pre-registered at +1.0 to
  +2.0; landed at the floor of that band.

  The mechanism explains the null and is worth keeping: with `max = 2`
  alternates the flawed ranking still surfaced the *correct* target — as
  the second arm rather than the first. So the flaw never removed the
  right option from the menu, it only added a junk one beside it, and a
  junk arm costs one arm of rollout budget rather than a decision. The
  fix is still right (a wasted arm is a wasted arm, and at `max = 1` the
  flaw would have been fatal), but "wasting the first arm on a
  self-target" was a worse-sounding description than the ladder
  supports. The two cells agree to 0.1, which is the tightest
  replication in the program's piloting history and says the +1.05 is
  real even though the delta inside it is not.

  **B is a reference measurement, not a gate, and it restates the
  program's headline number.** Round 47 found the net profiles had been
  missing both adopted blocking layers; this is the first clean read of
  the champion since. **`net` vs `atk-sim` 55.20 (was ~52.7) and vs
  `gang` 53.65 (was ~51.2)** — about +2.5 on both, consistent with r47's
  +3.2 head-to-head once win-rate compression away from 50 is allowed
  for (the two are not the same quantity). Consequence for how this
  program describes itself: the learned evaluator has been ~2.5 points
  stronger than the "roughly at parity with the heuristic" framing
  carried since round 26, and that framing was partly an artifact of the
  handicap rather than a finding. Nothing needs re-deciding — every
  adoption compared like with like — but **quote 55.20 / 53.65, not the
  old band.**

  **Not gated, deliberately, and the cost is recorded:** the
  hostile-value ranking ("prefer the biggest threat") lives in the
  engine's auto-targeter, which every profile shares, so an in-process
  A/B would need a weights flag threaded through ~10 bot call sites or a
  thread-local that flips engine behaviour mid-game. Justified by the
  replay and by `hostile_auto_target_prefers_the_biggest_threat`.

- 🟢 **Round 47 (2026-08-22) — the net profiles were missing both
  adopted blocking layers, and it was worth +3.2 pilot-side / +2.5 in
  the search. Every net-vs-heuristic level from round 26 to 46 is
  understated.** `net_eval` branched off `attack_search_sim`, which
  predates both blocking adoptions, so the ladder's `net`, the champion
  `mcts-net-deep` and the client's `local_bot` all piloted with
  `block_gang=false`, `block_search=0`, `chump_blocks=false`. Value
  gang-blocks was adopted at 51.3 % over 28 800 games and desperation
  chump blocks at 51.0/50.8 over 24 000; neither ever reached the code
  the net plays with. Found by *printing the flags per profile* rather
  than reading the constructor chain — the chain reads plausibly and is
  wrong. Pre-registered in `.ladder/run_r47_netblocks.sh`.

  | part | cells | pooled |
  |---|---|---|
  | A `net` vs `net-preblocks` (pilot) | 53.7 / 52.7 | **53.20** |
  | B `mcts-net-deep` vs `mcts-net-preblocks` (search) | 53.0 / 51.9 | **52.45** |

  **Both far above the pre-registered +1 to +2**, and larger than the
  two layers measured separately on the heuristic (+1.3 and +0.9).
  Working hypothesis, not established here: the net evaluator judges
  post-block boards better than the hand-written evaluator the layers
  were fitted against, so they are worth more to it than to the profile
  that adopted them. The search gains less than the pilot (+2.45 vs
  +3.2), which is the pre-registered direction — rollouts already play
  some of these blocks out — though it was NOT visible on seed 43 alone
  (53.0, level with the pilot) and only appears pooled. A one-cell read
  of this round would have got its own headline finding backwards.

  **The consequence for the program's history is the larger result.**
  Every `net` vs `gang` / `net` vs `atk-sim` gate from round 26 through
  46 differed in *two* ways rather than one — evaluator AND blocking —
  with the net side handicapped by ~2.5–3.2 points. Rankings *within*
  each round are unaffected, because both arms of every net-vs-net cell
  shared the deficit, which is exactly why nothing ever looked wrong.
  What is wrong is the *levels*: the champion's ~52.7 / ~51.2 band, the
  replacement-vs-blend spread, v7's +0.4 and r45's capacity null were
  all measured on a handicapped net. Nothing needs re-deciding — every
  adoption compared like with like — but no net-vs-heuristic number
  from that era should be quoted as the net's standing strength.

  **Method note worth keeping.** This was invisible for twenty rounds
  because the constructor chain is readable and wrong: `net_eval` looks
  like it derives from the adopted profile and does not. Print the
  resolved flags of a profile before trusting what it inherits.

- 🟢 **Round 46 (2026-08-22) — target arms replicate at +0.95 and are
  adopted; the abilarms rehabilitation hypothesis is refuted on its own
  pre-registered terms.** Pre-registered in
  `.ladder/run_r46_targeting.sh`; 1000 games/archetype × 12 sealed × 2
  ladder seeds per cell (±0.57 paired), same r41 net as r42–r45.

  | part | cells | pooled | disposition |
  |---|---|---|---|
  | A `mcts-net-targetarms` vs `mcts-net-deep` | 50.7 / 51.2 | **50.95** | **ADOPTED** |
  | B `impulse` vs `gang` | 50.0 / 50.0 | 50.00 | zero incidence |
  | C `abilarms` vs `gang` (re-run) | 47.7 / 50.1 | 48.90 | negative, replicates |

  **A: the search could not reject a mis-aimed spell because the right
  aim was never on the menu.** Every cast candidate calls
  `auto_targets_for_effect_all_slots` once and bakes that assignment
  into the arm, so a mis-targeted spell was accept-or-reject on the
  whole package and the correct targeting was *absent* — unreachable at
  any valuation, net capacity or search depth. Offering up to two
  alternative slot-0 targetings (opposite-side first) is worth **+0.95
  over two seeds, both intervals clear of 50** — the same magnitude and
  the same replication standard as the chump-block adoption (51.0 /
  50.8, r43), and the second confirmation that this program's piloting
  wins are *menu* holes rather than valuation errors. Both are
  candidates the bot could not previously express; every valuation
  refinement tried since round 29 has been a null.

  **C refutes a hypothesis this session proposed, and the refutation is
  the point of having pre-registered it.** Round 43 read abilarms at
  48.0 / 50.5 and concluded "auto-aimed activations can harm". That
  cell ran while the filtered auto-target walk had no side preference
  at all, so it measured ability enumeration *plus* a targeting bug,
  and the r46 script said outright that a repeat would mean the class
  is genuinely harmful. It repeats: **48.9 against r43's 48.25, same
  seed-split shape** (one strongly negative cell, one at parity) on a
  fixed targeter. The r43 conclusion stands and now rests on better
  evidence; the "it was really the targeting bug" story is dead.

  **The asymmetry between A and C is the round's lesson.** Both add
  candidates to the same capped menu, and they land 2 points apart. A
  varies a decision the search had already judged worth making — a
  *sibling* of a vetted arm, at the cost of one arm. C adds whole new
  action types that displace vetted casts under a six-arm cap, on a
  class the heuristic has no scoring competence for. Adding a line the
  bot could not express pays when the line is a *variant of a good
  play*; it loses when it is an unvetted new play competing for the
  scarcest resource the search has (r42: iterations are the only lever
  that reliably pays).

  **B measured nothing, and says so.** Zero incidence on both seeds —
  the flag never changed a game, so sealed mirrors never reached a
  board where an impulse-draw activation was available and the hand-size
  gate fired. Fifth zero-incidence flag in three rounds (buff2for1,
  convlands, walkerchip, and now impulse): bot-vs-bot mirrors are
  structurally blind to card classes the mirror decks do not contain.
  Ark of Hunger's five idle turns are in a recorded human game, which
  remains the only instrument that sees this class. Stays default-off,
  justified by the replay rather than by the ladder.

- 🔴 **Round 45 (2026-08-20) — capacity, finally fed, is a dead null:
  2× widths under the r41 recipe move the pilot +0.01 ± 0.3.** The
  last round-4 lever run under conditions that could answer it.
  Round 4's "5× capacity" verdict was recorded as untested (CPU
  learner, 0.4 visits/row); this round ran ctrl (emb 32 / obj 64 /
  trunk 512×256, `--attn`) against cap (all doubled, ~4× params) at
  the r41 measurement floor — four training seeds, paired within
  seed, 250 k games each on the CUDA learner with feeding asserted
  per run (`learner device: cuda`, ~85 % train duty, ~21 M rows
  consumed per run; the double-width smoke held 74 % duty).
  Pre-registered in `.ladder/run_r45_capacity.sh`.

  **Pilot gates** (net vs atk-sim / gang, 1000 games/archetype × 2
  ladder seeds per net, pooled per pair):

  | opp | per-seed diffs (cap − ctrl) | mean paired diff |
  |---|---|---|
  | atk-sim | +0.20 / +0.15 / −0.20 / −0.10 | **+0.013 ± 0.307** |
  | gang | −0.10 / +0.30 / −0.30 / +0.15 | **+0.012 ± 0.423** |

  Every cell in the r38 band; AUC pairs net to zero (+0.0035 /
  +0.0028 / −0.0068 / +0.0008). **This is the null round 4 could not
  produce: with the learner demonstrably fed, parameter count is not
  the binding constraint at 2× under this recipe.** With r27/36/38/39
  (labels/targets closed at three scales) the account is now: neither
  the value target nor capacity binds — what has moved the program is
  representation (v7 +0.4, the r39 aux-head AUC record) and search
  budget (r27/42), which is where the queued leaf-distribution round
  aims.

  Two screen-level observations, recorded not claimed: `val_policy`
  favored cap in **all four pairs** (0.85/0.83/0.80/0.86 vs
  0.82/0.70/0.72/0.76) — the ranking metric's fifth dissociation from
  strength, now with a capacity flavor; and the one-seed search cells
  read ctrl 53.1 vs cap 51.8 (±0.64 each) — suggestive that the wide
  net is *worse* as a search leaf, unresolved at one cell and worth a
  paired cell only if capacity ever re-opens.

  Infrastructure that fell out: the batch eval server and the frozen
  pilot scorer now derive their full architecture from the checkpoint
  file (`PlayNet::arch()`) — the first cap run aborted on a shape
  mismatch because widths followed the run's flags, a latent bug every
  champion-width run had been walking past.

- 🔴 **Round 44 (2026-08-20) — the rollout is not replaceable by a
  shallower-but-wider search: horizon carries *bias* correction, and
  iterations only buy variance.** The value-equivalence question
  (MuZero's lesson inverted), made worth asking by the forty-first
  perf pass: with the net's forward vectorized, the 3-turn rollout is
  88 % of search wall, so a 1-turn rollout at matched cost affords 3×
  the iterations — and iterations are the only search lever that pays
  (r27/29/42). Pre-registered in `.ladder/run_r44_horizon.sh`; run at
  1000 games/archetype × 12 × 2 ladder seeds per gated cell (±0.65
  paired); same net as r42/r43 (`nets_r41_v7_s151`).

  **Costs (Part C, serial, r42 convention):** h0 3.3 s/game, h1 6.2,
  h1@192 16.8, h3@64 16.3 — the cost match for Part B is exact to 3 %.

  | part | cells | pooled |
  |---|---|---|
  | A: h1@64 vs h3@64 | 42.5 / 43.3 | **42.9** |
  | B: h1@192 vs h3@64 (cost-matched) | 43.1 / 43.3 | **43.2** |
  | D: h0@64 vs h3@64 (anchor) | 15.0 | **15.0** |

  **A: the two extra turns are worth ~+7** — more than double the
  pre-registered 1–3 band. **B is the round's finding: tripling the
  iterations bought back +0.3 of the 7.1-point gap.** If the h1 leaf
  were an unbiased-but-noisy estimate, 192 iterations would climb the
  r27 curve (~+2 for 1.58 doublings); it climbed nothing, so the h1
  evaluation is systematically *biased* — the net misjudges
  states one turn after an action in a way more samples cannot fix,
  and the rollout's remaining turns are doing bias correction, not
  noise reduction. r42's iteration gains live at h3 because the deep
  leaf is nearly unbiased; iterations and horizon are not
  interchangeable currencies.

  **D is the mechanism, exposed:** h0 was pre-registered as "should
  approximate the 1-ply `net` pilot, ≈45 %" and instead lost by 35
  points. The 1-ply pilot's sims *settle* the state before the net
  scores it; h0 scores the raw successor — spell still on the stack,
  cost paid, benefit invisible — and the net reads that as pure loss,
  so the h0 bot is punished for ever acting. Settlement is
  load-bearing for every net consumer, which both explains the h1
  bias (one turn settles the stack but not the exchange it started)
  and independently corroborates the leaf-census diagnosis: the net
  is only trustworthy on the state shapes it was trained on, and
  moving the leaf distribution toward the training distribution (or
  `head_leaf` toward the leaves) is the live lever, not shortening
  the path to the leaf.

  **Disposition:** value-equivalence / short-horizon direction
  CLOSED with a replicated mechanism. `mcts-net-h0/h1/h1-192`
  profiles stay as controls. Search cost work continues on the
  engine action loop (PERF.md (-12)) and ladder-gated rollout
  early-adjudication, not on horizon.

- 🟢 **Round 43 (2026-08-19) — the first instrument-driven piloting
  round: chump blocks measured +0.9 and adopted, early-stop closed as a
  null with its mechanism, and three zero-incidence lessons about what
  mirror ladders can and cannot see.** Pre-registered in
  `.ladder/run_r43_piloting.sh` / `run_r43b_gates.sh`.

  **The instruments came first and set the agenda.** `CRAB_DECISION_LOG`
  (every human action logged beside what the bot would have done from
  the same position) and the v2 replay recorder + `replay_view` narrator
  turned four recorded human games into a defect list the ladder never
  surfaces: the bot at 5 life taking 4 to the face holding a chump, a
  planeswalker ultimating after ten unpressured turns, two banked
  prepared Ancestral Recalls never cast, zero non-mana activations
  across all games. The same recordings caught three interactive-play
  bugs bot measurement is structurally blind to (the Forum of Amity
  tap-cost soft-lock, the modal-castability affordance hiding Quandrix
  Charm, decision-log noise classes) — fixed alongside, each with a
  regression test from the recorded position.

  **Part A — early stop alone, the untested half of round 29's adaptive
  arm.** Serial cost 27.6 / 99.3 / **102.4** s per game
  (64 / 256 / 256+stop): the stop saves *nothing*. Parity 50.1 / 50.2
  (±0.4) vs fixed-256 and margin +2.1 / +2.5 vs 64 (reproducing round
  42) complete the picture: the confidence-bound condition simply never
  fires at 256 iterations' per-arm visit counts — strength identical
  because behavior is near-identical. Closed with mechanism; the client
  latency path remains leaf-eval batching (`PERF.md` candidate 11).

  **Part B — six piloting flags, each A vs its control (same weights
  minus the flag), mirror sealed decks:**

  | flag | vs | l43 | l97 | verdict |
  |---|---|---|---|---|
  | chumpblocks | gang | **51.0** [50.9, 51.1] | **50.8** [50.7, 50.9] | **ADOPTED** |
  | buff2for1 | gang | 50.0 ±0.00 | 50.0 ±0.00 | zero incidence |
  | convlands | gang | 50.0 ±0.02 | 50.0 ±0.02 | zero incidence |
  | walkerchip | atk-sim | 50.0 ±0.00 | 50.0 ±0.00 | zero incidence |
  | abilarms | gang | 48.0 [47.8, 48.2] | 50.5 [50.4, 50.7] | seed-split, null-to-negative |
  | mcts-net-prep | mcts-net-deep | 49.9 ±0.49 | 49.9 ±0.49 | null |

  **Chump blocks: +0.9 replicated, and the mechanism is structural, not
  a weight.** The block menu was built from *profitable* blocks only —
  a greedy pass that found none returned a bare "no blocks" and the
  simulations never ran, so no valuation could ever choose a chump.
  The flag adds desperation candidates (unblocked damage lethal within
  two swings) and lets the existing sims judge them. The tiny ±0.08
  bars are the signature of a targeted fix: nearly every pair splits
  identically and only chump-relevant games diverge. Adopted into
  `EvalWeights::default()` (measured on the `gang` base; determinize
  rides on top as with every earlier layer). Golden-trace seed 2
  re-blessed: same winner, same turn and action counts, one changed
  block. Largest adopted piloting layer since gang-blocks — and it
  came from reading two recorded games, not from a 12 000-game sweep.

  **The zero-incidence trio is a lesson, not a failure.** buff2for1
  (kill the creature under the opponent's own pump), convlands
  (converge-aware land drops) and walkerchip (chip an unfinishable
  walker) all measured *exactly* 50.0 with near-zero pair divergence:
  the triggering situations do not occur in heuristic sealed mirrors —
  these pilots make ~one instant-speed cast per 60 games (round 39's
  probe), two-color builds rarely diversify basics, and the gate pools
  contain no walkers. All three stay in-tree, default off, as
  human-facing behaviors the mirror instrument cannot price. A gate
  that cannot refute is not a gate; the decision log is the instrument
  of record for this class.

  **abilarms is the honest failure: enumeration without judgment can be
  worse than neither.** Generic activated-ability candidates split the
  seeds hard (−2.0 / +0.5, both "significant" alone — the pool-level
  clustering lesson again, twelve decks per ladder seed). Auto-aimed
  activations firing on the sims' say-so are evidently harmful in some
  pools. Not adopted; retry wants per-pool attribution of *which*
  abilities fired before another cell is spent.

  **mcts-net-prep: the menu-reservation theory of the banked Recalls is
  dead** (49.9 both seeds). The probe had already killed the
  eval-can't-see-card-advantage theory (the eval prices a hand card at
  4 and the heuristic casts the banked Recall correctly — the recorded
  passivity remains unexplained, now bounded to the net-pilot side).

  **What was built.** The decision shadow log with noise equivalences
  (pass ≡ empty declarations, mana taps skipped, payment retries
  deduped); replay v2 (first-appearance card-name tables) +
  `replay_view`; `EvalWeights` flags `chump_blocks` (adopted),
  `buff_2for1`, `converge_lands`, `walker_chip`, `ability_arms`,
  `prepare_arm` (default off) with ladder profiles; the Forum of Amity
  tap-cost rollback on `ManualTapRequired`; every-mode castability
  probing in the affordance sweep; `mcts-net-256es` kept as the
  measured early-stop control.

- 🟢 **Builder v3 (2026-08-17) — quality-and-curve-aware shape ranking
  is worth ~+3 points of deck strength, replicated on both harness
  seeds; best-of-N selection on top adds nothing measurable; and the
  first gate run is a kept lesson in what the unit of measurement is.**
  Pre-registered in `.ladder/run_builder_v3_gate.sh`.

  **Motivation.** `builder_v2` repaired the per-card picks
  (`score_card_quality`) but left the *shape ranker* body-blind:
  `static_build_score` ranks candidate color shapes with the legacy
  pip/type/curve-bucket scorer, so a pair of individually-worse colors
  could outrank the pair holding the bombs. And nothing anywhere
  enforced a curve — the only signal was the flat CMC bucket bonus.
  `static_build_score_v3` scores shapes with `score_card_quality` and a
  soft `curve_penalty` (4/point below five early spells, 3/point above
  six five-plus spells), behind `SimConfig::builder_v3`, default
  **off** — the score feeds the gauntlet's shape softmax, so flipping
  it changes every generated field including the ladder's sealed gate
  decks (see adoption below). Separately, the client's sealed opponent
  was one noisy sample from the builder distribution; it is now
  `best_build_v3` — best-of-16 samples under the v3 static judge.

  **The first run measured its own design instead of the builder.** At
  the v2-gate shape (800 games × 12 pools) the two harness seeds
  contradicted each other in *both* races — v3 single 47.4/51.8, b16
  55.4/48.6 — each side "significant" by its own Wilson interval.
  Games are not independent units here: each pool is one deck-pair
  matchup and one *draw* per side from a builder distribution, and the
  pool-level sd is ~15 points, so 12 pools carry ±6.5 no matter how
  many games each gets. The same 9,600 games per race respent wide and
  flat (50 games × 192 pools) resolve it; the gate binary now prints
  the pool-level *t*-interval itself and bases its verdict on that,
  not Wilson (`t95`, exact table — the ±2·se habit at small n is the
  round-41 lesson restated on a new axis). Narrow-run artifacts kept
  as `.ladder/builder_v3_gate_s{43,97}.narrow.txt`.

  **Results (50 games × 192 pools per cell, pool-level 95% t):**

  | race | seed 43 | seed 97 |
  |---|---|---|
  | v3 single vs v2 single | **52.53** [50.55, 54.51] | **53.96** [52.08, 55.84] |
  | best-of-16 v3 vs v2 single | **53.61** [51.64, 55.59] | **52.44** [50.42, 54.45] |

  All four intervals clear 50%. Pooled: the scoring change alone is
  **+3.2** (53.24 over 384 pools), the client recipe **+3.0** (53.03).

  **Selection is worth ~nothing once the scoring is right.** b16 sits
  on top of v3-single (53.0 vs 53.2 pooled), so picking the best of
  sixteen mild-jitter samples by the same score that built them adds
  no strength the argmax build didn't already have — consistent with
  round 16, where static-judged best-of-32 was the control a *learned*
  judge beat by 10 points. If the client opponent should climb
  further, the lever is a better judge (the deck net, or the round-16
  trust-region climb), not more samples under this one. Best-of-16
  stays in the client anyway: milliseconds, and it hedges the jitter
  tail.

  **Adopted:** `static_build_score_v3` + `curve_penalty` as the
  client's sealed-opponent builder (`random_sealed_opponent_packs` →
  `best_build_v3(pool, 16, seed)`), deterministic in the seed as
  before. **Not adopted (yet): `builder_v3` as the default**, although
  +3 replicated is a real adoption case — flipping it changes the
  training field and the ladder's `sealed_archetypes` mirror decks, so
  every recorded gate reference (champion 52.7/51.2 included) stops
  being comparable. That flip is its own pre-registered round:
  re-baseline the champion and gate opponents on v3 fields first, then
  ask whether a pilot *trained* on v3 fields differs (untried; the
  training-deck-quality question in `TODO.md`).

  **What was built.** `SimConfig::builder_v3` (default off);
  `static_build_score_v3` / `curve_penalty` (`recommend.rs`, unit
  tests pin the composition and the penalty values);
  `heuristic_sealed_build_v3`, `build_candidates_cfg`,
  `static_deck_score_v3` (the v2 judge stays pinned as the control),
  `best_build_v3` (`selfplay.rs`); `--gate-builder-v3` with
  `CRAB_GATE_POOLS` and the pool-level verdict (`selfplay_train`).
  Training-path outputs are byte-identical by construction —
  `heuristic_sealed_build` and `build_candidates` are untouched.

- 🟢 **Round 42 — the search is still the biggest lever by a factor of
  six, and the client has been running at a quarter of the measured
  best. Part B killed deliberately.** `.ladder/run_r42_search_scaling.sh`.

  **The framing.** Round 41 put the best net change in the program at
  +0.4 paired. Round 26 put the search at +4 to +5 over the same net as
  a 1-ply pilot, and round 29 found raw iterations to be the only MCTS
  lever that pays. Yet everything adopted — the client's `local_bot`,
  every default profile — runs 64 iterations, while round 27 measured
  256 at +2.0 over it. That gap was never closed, and fifteen rounds
  went after the net instead.

  **Correction to round 27, found while designing this.** That curve
  (24→64→128→256 = 49.4→53.0→54.35→55.0 % vs the champion) used 1200
  games per cell, which is **±2.8**. Its 128→256 step of +0.65 was well
  inside its own noise, so "still climbing at 256" was never
  established. Same small-n optimism round 41 caught in the r38 band;
  two independent instances now, and the lesson is the same one.

  **Part A — 256 vs 64, head to head, 48 000 games.** Head-to-head
  rather than each-vs-pilot: it measures the difference directly
  instead of subtracting two noisy numbers, and the antithetic seat
  pairing applies to it.

  | ladder seed | 256 vs 64 |
  |---|---|
  | 43 | 52.1 % [51.6, 52.5] |
  | 97 | 52.7 % [52.3, 53.1] |
  | **pooled** | **52.4 %** |

  **+2.4 points for 4× the search**, at ±0.41 per cell — fifteen times
  round 27's precision, and it confirms that round's implied +2.0. Six
  times the entire encoder program's replicated yield, from a config
  constant, with no training run.

  **Cost, and the distinction that decides adoption.** Single-threaded
  seconds per game: 64 → **33.0**, 128 → **56.8**, 256 → **121.9**,
  512 → **249.4**. Linear in iterations (≈ 2.1 + 0.48·iters), so the
  strength curve is logarithmic against a linear cost.

  The ladder gets ~22 CPU-seconds per game at 256 because 23 concurrent
  games batch their net evaluations together. **The client cannot do
  that** — one game, one decision at a time — so 121.9 s/game is the
  client-facing figure, not 22. At the tens of searched decisions in a
  game that is ~2–3 s per decision at 256 against ~0.5–0.8 s at 64. The
  win is real and so is the cost; this is a trade, not a free lunch.

  **Part B — 512 vs 256 — started and killed at 3 h 19 m of a ~15 h
  two-cell run.** Pre-registered as underpowered, and the cost estimate
  turned out worse than scoped (368 s/game head-to-head). Twelve more
  hours to produce a ±1.4 estimate of a step that is probably +0.5–1.0
  is a bad trade, and the pre-registration said so before the machine
  was spent. **The curve above 256 is unresolved and unaffordable at
  this program's current precision** — resolving a +0.5 step at 512
  would cost ~35 h per cell. Recorded as a live unknown, not as a flat
  curve.

  **What should happen next, and did not happen here.** The client
  should not stay at 64. 128 is the unmeasured middle (~1–1.5 s per
  decision) and is the obvious default candidate; measuring 128 vs 64
  head-to-head costs ~2 h per cell against Part B's 7.6. Better still,
  iterations are a natural *difficulty dial* rather than a constant —
  the opponent already has a pack-count handicap axis, and search depth
  is the second one.

- 🟢 **Round 41 — encoder v7 replicates. Eight of eight paired
  differences positive, and the effect is real; the champion still does
  not move, for a reason the round only exposed by running four seeds.**
  Design pre-registered in `.ladder/run_r41_v7_replication.sh`: four
  training seeds (43, 97, 151, 199), paired within seed, control =
  `--ablate hist,exp,ctr` (byte-identical to v6), control cells gated
  under `CRAB_ABLATE` so its never-trained columns are not fed live
  features.

  **Paired differences (v7 − control), 24 k games per cell:**

  | seed | atk-sim | gang |
  |---|---|---|
  | 43 | +0.10 | +0.30 |
  | 97 | +0.45 | +0.30 |
  | 151 | +0.75 | +0.70 |
  | 199 | +0.15 | +0.45 |
  | **mean** | **+0.36** | **+0.44** |
  | 95 % (t, n=4) | [−0.12, +0.84] | **[+0.14, +0.74]** |

  **All eight are positive.** Treating the four seeds as the independent
  units (both gates share a net, so they are not two independent tests),
  four-for-four in the same direction on both gates is p ≈ 0.004 under
  the null. `gang`'s interval excludes zero on its own; `atk-sim`'s does
  not, and the *t* interval is the honest one — the script originally
  printed ±2·se, which at four seeds is badly optimistic (t(3) = 3.18),
  and has been fixed to use *t* and to print the positive count.

  So the round-40 reading survives: **encoder v7 is worth roughly +0.4
  against its own parity control.** After round 12, round 28f and four
  other flat rounds, that is the first representation change in the
  program with a replicated effect — and the leaf census supplied its
  mechanism in advance rather than after the fact (the `hist` block is
  1.8–3.6× denser in the positions the search evaluates than in the rows
  the trainer fits).

  **And yet the champion stays, which is the part four seeds bought.**
  Absolute pooled levels:

  | | atk-sim | gang |
  |---|---|---|
  | r41 control (v6 parity, 4 seeds) | 52.45 | 50.90 |
  | r41 v7 (4 seeds) | 52.81 | 51.34 |
  | champion | 52.7 | 51.2 |
  | r38 band (2 seeds) | 52.5–52.85 | 51.1–51.35 |

  **The control ran below the r38 band on both gates.** r38 and this
  control are the same recipe, so the four-seed mean is simply a better
  estimate of that recipe's level than r38's two-seed band was — the
  band was a lucky pair. Round 40 therefore measured a real +0.3 against
  an optimistic reference, and got the right answer for partly the wrong
  reason.

  The consequence is unglamorous: v7 lifts a slightly weak cohort back
  to roughly champion level. **+0.11 / +0.14 over the champion in
  absolute terms is not an adoption case**, however clean the paired
  effect is. What replicates is the *treatment*, not a champion-beating
  net. To move the champion, v7 needs to be stacked on something else
  that is also worth a few tenths, or run in a regime that starts higher
  than this one did.

  **Adopted:** encoder v7's quality claim, at +0.4 against parity, with
  the format already in-tree. **Not adopted:** any champion change.

  **Method notes, both of which outlive this round.** Pairing is what
  made a +0.4 effect legible at all: the control arm alone spans 52.20
  to 52.60 on atk-sim across seeds, so an unpaired four-seed comparison
  would still have been swamped. And the round-38 fleet made 95-minute
  runs possible three rounds before any experiment design used the
  slack — two-seed arms were leaving power on the table from r38 onward.
  Four paired seeds is the new floor for anything claiming under a point.

- 🟢 **Round 40 — the first encoder change since round 12 that isn't
  flat, a mechanically-explained retraction of round 28f's combat
  verdict, and a clean negative: combat rows cost the search 3 points.**
  Pre-registered in `.ladder/run_r40_encoder_v7.sh`.

  **The instrument came first, and it reshaped the round.**
  `selfplay_train --feature-census N` (new; no net, no GPU, one
  self-play pass) reports how often each encoder feature is non-zero in
  recorded positions. Run before any arm was launched, on 300 games /
  29 696 positions / 1.04 M objects under the v6 encoder and the
  round-39 recorder:

  | block | slots | non-zero rate |
  |---|---|---|
  | `hist` (new) | globals 43..=54 | 3.6–51.7 % of positions |
  | `exp` (new) | object feats 45..=47 | 0.13–0.16 % of objects |
  | `ctr` (new) | object feats 48..=52 | 0–1.6 % of objects |
  | round-28 combat | globals 36..=40, feats 37..=39 | **0.00 %** |
  | coarse combat phase / attackers | globals 11, 19; feat 10 | **0.00 %** |
  | blocking / blocked | feats 28, 29 | **0.00 %** |

  **Thirteen features are identically zero in every training row the
  program has ever recorded.** The recorder snapshots at each new turn,
  at post-combat main, and at end step: combat is over by the first and
  hasn't begun by the second, so no training row has ever been a combat
  row. Consequences, in order of importance:

  1. **Round 28f's combat arm could not have measured anything** — it
     trained the block against an all-zero column while its "v5-parity"
     control ablated a block that was already blank. The two arms were
     the same experiment. That entry now carries the caveat; its
     keyword/exile half is unaffected and its null stands.
  2. The columns are **live at inference** (the attack and block sims
     evaluate mid-combat positions), so the search fed real values into
     weights that never received a gradient.
  3. `exp` and `ctr` did not earn their own cells at 0.16 % occupancy.
     Two arms, not three.

  **Arms.** E = full v7 (`hist`+`exp`+`ctr`), recorder unchanged.
  C = full v7 + `--record-combat` (snapshots at declare-attackers,
  declare-blockers, first-strike/combat damage, end-of-combat), which
  brought every dead feature live (g36 19.0 %, g37 7.3 %, g38 18.7 %,
  g39/40 5.5 %, g11 45.0 %). Two training seeds each, r38 cells as the
  control, r38 recipe plus one flag.

  **Pilot gates** (1000 games/archetype × sealed × 2 ladder seeds; each
  pooled number is 4 cells / 48 k games):

  | arm | vs atk-sim | vs gang | cells (atk-sim / gang) |
  |---|---|---|---|
  | r40 E | **53.0** | **51.5** | 53.2 52.8 53.2 52.8 / 51.6 51.2 51.7 51.5 |
  | r40 C | **53.0** | **51.5** | 52.9 52.9 53.4 52.7 / 51.3 51.4 51.9 51.4 |
  | r38 control | 52.5–52.85 | 51.1–51.35 | |
  | champion | 52.7 | 51.2 | |

  **Arm E is +0.3 on both gates, sign-consistent in all eight cells and
  reproducing across training seeds (53.0/53.0, 51.4/51.6).** After
  round 12, round 28f and four other rounds of flat inputs, that is the
  first encoder change to move a gate at all. It is *not* an adoption
  case: r38's own two seeds spread 0.35 / 0.25, the same size as the
  effect, so two seeds cannot separate "+0.3" from "a good pair of
  seeds". The honest statement is a positive that needs replication —
  and the cheap replication is more seeds on arm E, not another block.

  (Round 41 ran that replication and the effect held at +0.36 / +0.44
  paired over four seeds. It also showed the r38 band used as the
  reference here was a lucky two-seed pair sitting above the recipe's
  real level, so this +0.3 was measured against an optimistic control —
  right answer, partly wrong reason. See round 41.)

  **Arm C adds exactly nothing to the pilot** (identical to E on both
  gates, to 0.05). One nuance kept for the record: C matched E while its
  500 k-row window covered ~55 % as many games, because it records
  ~82 % more rows per game (43.9 M vs 24.1 M rows over 250 k games — the
  census predicted +82 % and the runs delivered it). So the combat rows
  at least repaid the coverage they cost. Not separable from both
  effects being zero.

  **Arm C's search gate is a clean negative, and the control that
  proves it was missing from the pre-registration** — the script gated
  only arm C here, which would have left the narrowing attributable to
  encoder v7 as readily as to combat rows. The arm-E cells were run
  afterwards to close that. `mcts-net-deep` vs `net`, same weights both
  sides:

  | net | pooled | cells |
  |---|---|---|
  | r40 C (combat rows) | **51.9** | 51.2 / 52.1 / 51.0 / 53.2 |
  | r40 E (encoder only) | **54.75** | 55.4 / 54.7 / 53.2 / 55.7 |
  | r38 / r39 references | 54.85 / 53.95 | |

  The round-40 script only gated arm C here, which would have left "the
  search narrowed" attributable to encoder v7 as easily as to combat
  rows. Running the arm-E cells afterwards settles it: **arm E pools
  54.75, landing on the r38 reference of 54.85, while arm C pools
  51.9** — a 2.9-point loss that tracks the recorder flag and not the
  encoder, with the two arms' pooled intervals disjoint (±~1.0 each on
  four cells of 100 games). Since the
  two arms are *equal as 1-ply pilots*, a narrower gap cannot mean the
  pilot learned what the search knew — the searched player got worse.
  Mechanism: the value head is the rollout leaf evaluator, and arm C
  fit it to a distribution ~45 % of which is mid-combat, moving its
  calibration on exactly the states the rollouts reach.

  **Verdict.** `--record-combat` is a **negative**: it buys nothing as a
  pilot and costs 3 points as a search evaluator. It stays in-tree,
  default off, as the instrument that makes the combat features
  trainable at all — and as the measured control for anyone who
  re-proposes them. Encoder v7 is adopted as the format (information
  superset, per-block ablation, legacy checkpoints zero-pad in *both*
  net implementations now, 44.2 games/s against r38's 43.5–44.3, so no
  encode cost) with a **provisional** quality claim at +0.3 that the
  next round should try to replicate before the champion moves.

  **Cross-metric lesson, worth more than the result.** Arm C posted
  val_auc 0.8563 and val_policy 0.8855, both program records, and both
  were noise of different kinds. The AUC is measured on the arm's *own*
  holdout, which is ~45 % combat rows for C and 0 % for E — different
  validation distributions, not a better net (combat positions are
  closer to resolution and easier to call). The val_policy record was a
  seed: arm means are 0.829 (E) vs 0.846 (C) against within-arm spreads
  of 0.064 and 0.079. Third time a headline metric has failed to
  convert (r33 ranking, r39 SV, now this). **Holdout AUC is not
  comparable across arms that change what gets recorded.**

  **What was built.** `--feature-census` (occupancy per feature, block
  labelled, reads the live ablation so it also verifies a control is
  blanking what it claims); encoder v7 — `hist` globals 43..=54,
  `exp` feats 45..=47, `ctr` feats 48..=52, `OBJ_FEATS` 45→53,
  `GLOBAL_FEATS` 43→55, `SHARD_VERSION` 8; the ablation API replaced
  by a name table (`ABLATION_BLOCKS`) shared by the trainer and the
  ladder, with unknown names an error rather than a silent no-op —
  a typo'd control is a second copy of the arm; `--record-combat`;
  and `Trainer::load` now zero-pads older-generation checkpoints the
  way `PlayNet::load` always has. That last one was a latent bug the
  bump exposed: candle's `VarMap::load` is exact-shape, so any
  `--use-best` pilot from before an encoder bump loaded fine on the
  ladder and killed the trainer at startup. Both loaders now pad from
  one shared table, parity-tested.

  **Follow-up: the leaf-side census, and it explains arm E.** The census
  now reports two columns — `train` (the recorder's rows, what the
  weights are fit to) and `leaf` (the simulated positions the attack and
  cast searches evaluate, via the existing `leaf_capture` hooks). 200
  games: 19 688 training positions against 3 648 leaves.

  Never-trained and live at inference:

  | feature | train | leaf |
  |---|---|---|
  | g11 coarse combat phase | 0.00 % | **69.3 %** |
  | g38 damage / end-combat one-hot | 0.00 % | **69.3 %** |
  | g19 attackers | 0.00 % | 1.2 % |

  **Roughly two-thirds of everything the search evaluates is a
  post-combat-damage settled state, and the feature that says so has
  never once been non-zero in training.** The net cannot tell a combat
  leaf from a main-phase board; every position it ranks looks like the
  latter. Note g36/g37 (declare-attackers/blockers) are 0 % on *both*
  sides — `simulate_attack_outcome` runs combat to completion, so the
  leaf is the settled state, not the mid-combat one.

  The trained-but-skewed half is the more useful half. Ranked by
  leaf/train ratio over features present in ≥5 % of leaves, **the top
  ten are the round-40 `hist` block entire**, plus exile counts:

  | feature | ratio | train → leaf |
  |---|---|---|
  | g49/50 creatures died | 3.6× / 3.0× | 10.5 → 37.4 % |
  | g51/52 left graveyard | 2.7× / 1.8× | 3.5 → 9.4 % |
  | g53 cards exiled | 2.5× | 7.5 → 19.1 % |
  | g43/44 life gained | 2.2× / 2.0× | 6.9 → 15.0 % |
  | g45 instants cast | 2.2× | 17.4 → 37.4 % |
  | g47 spells cast | 1.8× | 51.9 → **95.1 %** |

  **This is a mechanism for arm E's +0.3, arrived at independently.**
  The block the recorder-side census picked as "the only one with real
  occupancy" is also the block the search meets 2–3.6× more often than
  the trainer does — the features aren't merely present, they are
  present disproportionately in the states the net is actually asked to
  rank. Consistent with the gate result rather than proof of it, but it
  is the first mechanistic story any encoder change has had.

  The whole mismatch is **one axis**: the leaves are uniformly *later in
  the turn and after combat* than the training rows. Creatures have
  died, spells have been cast, damage is marked, combat is over. Nothing
  scattered about it.

  **What this does not say is "close the gap".** Arm C closed the g38
  gap and cost 3 points of search strength, and round 13 measured the
  net's leaf AUC as *higher* than its snapshot AUC (0.84–0.85), so the
  mismatch is not obviously hurting prediction at all. A narrower
  experiment than arm C exists — record only the settled end-of-combat
  state, the shape that is actually 69 % of leaves, instead of all four
  combat steps (arm C's rows were only ~19 % that shape while diluting
  the window by 82 %) — but it inherits arm C's warning and should not
  be run on the strength of this table alone.

- 🔴 **Round 39 — both levers are nulls, and the belief redeal's null
  is the cleanest measurement in the program.** Arms SV
  (`--search-value-weight 0.25`) and OPP (`--opp-head`), each the r38
  recipe plus one flag, two seeds, r38 cells as controls.

  **Pilot gates** (1000 games/archetype × sealed × 2 ladder seeds, 4
  cells pooled per number):

  | arm | vs atk-sim | vs gang |
  |---|---|---|
  | r39 SV | 52.58 | 51.08 |
  | r39 OPP | 52.65 | 51.12 |
  | r38 control | 52.5–52.85 | 51.1–51.35 |
  | champion | 52.7 | 51.2 |

  Both arms land inside the r38 band and on the champion. Fourth
  consecutive round in which a real capability gain fails to convert:
  the champion is unmoved since round 22.

  **SV: the value head absorbs the search's values and it changes
  nothing.** The fit converges (`policy_sv` 0.016/0.017 weighted MSE)
  and `val_policy` is the best on record — **0.854/0.846, spread
  0.009**, against the r38 controls' 0.831/0.691 (spread 0.140). So
  the term does something real and *stabilising*: the ranking metric's
  seed lottery collapses. But `mcts-net-deep` vs `net` on these nets
  pools **53.95**, statistically the r38 figure (54.85) — search's
  edge over its own 1-ply pilot is untouched. Training the value head
  on search values does not teach the pilot what the search knows.
  Reading it against r27 (labels null at 50 k) and r38: the value
  target is not the binding constraint at any provenance, variance, or
  scale tried.

  **OPP: the belief head learns and the redeal is worth nothing.**
  `loss_opp` 0.098 → 0.080 (plateaued by step 14 k; a constant
  base-rate predictor scores ≈0.135) and s43 posted **AUC 0.8308**, the
  program record — an aux-target trunk gain, the first thing to beat
  r38's 0.8236. The payoff gates, identical weights both sides:

  | path | pooled | cells |
  |---|---|---|
  | sims (`bdet1` vs `det1`) | **50.10** | 50.2 / 49.9 / 50.3 / 50.0 |
  | rollouts (`bdeep` vs `deep`) | 51.15 | 50.3 / 52.1 / 50.9 / 51.3 |

  The sim path is the sharpest null the program has: four cells at
  ±0.4 over 12 k games each, all within 0.3 of parity. The rollout
  path's +1.15 is four cells at ±1.9 — sign-consistent, magnitude
  unresolved, and not separable from noise at this width.

  **Why the ceiling is low, and it is structural.**
  `determinize_hidden` already redeals from the opponent's *true*
  unseen cards — it knows their deck and only mis-sorts hand vs
  library, so the head's entire job is picking which ~5 of ~35 known
  cards are held. And a belief head can only learn tells its data
  contains: these pilots make almost none (the SoS probe measured 42
  cleanup discards per 60 games against **one** instant-timing cast;
  `atk-hold` gated 49.4 %). "They left two Islands untapped" carries
  little in a distribution where nobody holds up mana on purpose.
  Whether that generalises to a human opponent who does is a question
  a mirror ladder structurally cannot answer.

  **Not adopted; both stay in-tree, default off** (`--search-value-weight`
  0, `--opp-head` off, `mcts-net-bdeep`/`net-bdet1` as measured
  controls). `val_policy`'s variance collapse under SV is the one
  result worth re-using: it is cheap, and the ranking metric's seed
  spread has been a recurring nuisance since round 33. Open, and now
  in `TODO.md`: BCE cannot distinguish "belief is weak" from "belief
  does not matter" — a top-k recall diagnostic against the
  uniform-over-unseen baseline decides which, and the two answers want
  opposite follow-ups.

  **What was built** (all default off, `.ladder/run_r39_sv_belief.sh`).
  SV: captures carry per-arm rollout counts, and the policy step gains
  a visit-weighted MSE of the win head against the search's per-arm
  means on the same successor batch it already forwards — one trunk
  pass, both objectives. It *refuses Gumbel captures by construction*:
  those values are improved-policy logits, and regressing a sigmoid
  onto logits is a category error. OPP: shard v7 carries the
  opponent's true held names (recorder-only — the encoder still cannot
  see them), `head_opp.*` fits them with multi-label BCE at the
  auxiliary weight in both net implementations (parity-tested), and
  `determinize_hidden_belief` redeals by Efraimidis–Spirakis sampling
  over hold-odds. The uniform redeal stays a separate untouched
  function, so golden traces are byte-identical. A belief profile on a
  headless net is *inert* — the ladder prints which redeal is running
  and the run script aborts on INERT, because a cell that silently
  gates a no-op is worse than no cell.

- 🟡 **Round 38 — champion-scale distillation lands in the champion
  band, not above it; the champion survives; the mixed fleet is a 29×
  generation win.** The r36 live next step on the r37 footing: 250 k
  games/seed, mixed fleet (128 MCTS-64 + 128 value actors, 256
  threads), separate policy head, pilot = `nets_r28f_full_s43`
  (v6 champion-class), seeds 43/97, best-on-AUC artifacts, gates
  pre-registered in `.ladder/run_r38_champion_distill.sh`.

  **The fleet, first measured at release scale: 43.5/44.3 games/s
  cum** against the all-MCTS r35/r37 recipe's 1.5 — 29× — with the
  learner fully fed (~91 k steps in ~95 min per seed; champion-era
  runs got 70 k) and ~10.3 k searched games riding along per seed
  (~200 k decisions, the deque cap). 250 k games + 90 k steps now
  costs 1.6 h, which changes what is affordable to ask.

  **Part B, adoption (1000 games/archetype × sealed × 2 ladder seeds,
  pooled per net) — no clear, champion stays:**

  | vs champion's | atk-sim 52.7 | gang 51.2 |
  |---|---|---|
  | r38 s43 | 52.85 | 51.35 |
  | r38 s97 | 52.50 | 51.10 |

  Both candidates land *on* the champion to within ±0.2 — inside the
  ~±0.55 that a difference of pooled cells carries (r36) — at the top
  of the r30 fresh-draw band (50.9–52.1 / 52.7–53.7). The
  pre-registered r30 rule reads this as champion-band draws, not an
  improvement: **champion-scale distillation with the separate head
  does not push a pilot beyond the champion distribution.** With r27
  (MCTS labels null at 50 k), r36 (+0.40/+0.48 at 20 k vs weak
  controls), and this, the label/target-side account now spans three
  scales and keeps landing in the same place: distillation is real but
  small, and it does not compound into a stronger pilot at any scale
  tried. Screen note along the way: s97 posted **val_auc 0.8236**
  (above r18's 0.8204 own-distribution record, same caveat) while its
  `val_policy` was the *weak* seed (0.69 vs s43's 0.83, spread 0.14
  against r37's 0.025) — the AUC/ranking dissociation, fourth
  appearance.

  **Part C, the search question at scale — r36 replicates:**
  `mcts-net-deep` vs `net`, same weights both sides: s43 55.5 pooled
  (54.8/56.2), s97 54.2 (53.6/54.8). Search's margin over its own
  1-ply pilot on these 250 k-game nets is as large as it was on the
  20 k r35 distil nets (55.0) and larger than on the champion (52.15).
  Sixty-four iterations remain not-removable, and the r36 coupling
  survives the head: the pilot the gate races does not consume the
  policy head, so nothing about a stronger trunk shrinks the search's
  edge.

  **Part D, exploratory (2 cells): gumbel vs deep with the s43 scale
  head pools 49.3** (48.8/49.8) — the r37 null does not move with a
  champion-scale head. Consistent with the prior being distilled from
  UCB1's own conclusions; the genuinely different bet (gen-1: a head
  trained on completed-Q targets from Gumbel actors) remains untried.

  **Round verdict.** The program's strongest system is unchanged —
  champion(-class) net + mcts-net-deep at inference — and the
  distillation-for-pilot-strength thread is now bounded at three
  scales. What the round actually bought: the mixed fleet (a 29×
  measured generation win that makes 250 k-game experiments a
  ~90-minute question), two more champion-class spares
  (nets_r38_head_*), the first scale-trained policy heads, and the
  sharpest statement yet of where the remaining headroom is — inside
  the search, or in what the search consumes, not in the pilot's
  weights.

- 🟡 **Round 37 — the separate policy head works (ranking without the
  value tax); the Gumbel search that consumes it is a null at 64
  iterations.** Round 36 ended
  with a prescription, not just a negative: distillation into the win
  head makes the search *stronger* because the search eats the same
  scalar as its UCB1 leaf reward, and any future attempt must break
  that coupling — "a separate policy head the search does not consume,
  or a search whose leaf value is frozen." This round builds the first,
  and pairs it with the allocator that was designed for this exact
  budget shape.

  **The head.** `head_policy.*` (h2 → 1, ~257 params) over the shared
  trunk, in both implementations: candle trains it, the engine loads it
  all-or-nothing (like `attn.*`, because unlike the life/length heads
  it is *consumed at inference*) and serves it through a new
  `NetEvaluator::eval_policy` — the batched GPU collator carries it in
  the same forward for one extra `[B,h2]×[h2,1]` matmul. Round 35's
  distillation loss now trains this head when `--policy-head` built it;
  the win head receives no policy gradient, which is asserted directly
  (`policy_steps_do_not_touch_the_win_head`: `head_win.weight`
  bit-identical across policy steps). That is the mechanism that should
  cancel round 33's tax — the −0.010/−0.020 AUC the shared-head version
  paid was two objectives fighting over one scalar. The shared-head
  path stays bit-reachable as the control (no `--policy-head`), and a
  candle↔engine parity test pins the head's logit at 1e-4.

  **The search.** `MctsConfig::gumbel` (off by default; profile
  `mcts-net-gumbel`, 64/h3, the `mcts-net-deep` shape): Sequential
  Halving over Gumbel-perturbed prior logits, arms scored
  `g + logit + σ(q̂)`, σ(q̂) = (c_visit + max_visits)·c_scale·q̂ at the
  reference constants (50, 0.1) — Danihelka et al., ICLR 2022. Priors
  are the policy head over each arm's *successor state* (what the head
  was trained on); on a headless net the profile falls back to
  log-softmax candidate scores and *says which one it is running* at
  startup, because the fallback is a legitimate control arm (allocator
  alone) but a different experiment. This is not round 29 re-run: that
  negative fed the same scores in as a P-UCT visit bonus at temp 4,
  which starves the arms search exists to rescue; SH visits every
  survivor equally and halves on observed reward, with a
  policy-improvement guarantee at small budgets. The halving plan is a
  pure function (`sequential_halving_plan`, exact-spend at the 8×64
  profile shape: (8,2)→(4,6)→(2,12)) with property tests; the plan is
  the budget policy, so gumbel ignores `exploration`/`prior_weight`/
  `early_stop`/`extend_close`.

  **The target.** Gumbel roots capture *improved-policy logits*
  (`logit + σ(q̂)`, no noise — noise is exploration, not belief;
  unvisited arms completed by their prior), marked
  `values_are_logits` and softmaxed at temperature 1 downstream — the
  completed-Q construction, replacing round 35's
  `softmax(means / 0.1)` hand-picked temperature for these rows. UCB1
  captures are unchanged.

  **Two latent defects fixed on the way, both on this exact path.**
  (1) A truncated candidate set (`chosen ≥ POLICY_MAX_CANDIDATES`)
  trained on the *tail window* of successors while reading `values[0..n]`
  from the head of the array — every state paired with another arm's
  value. Latent (main-phase menus cap at 8), live the moment
  `--search-combat`'s uncapped block menus record; now sliced by the
  same window, with a regression test. (2) The decision holdout hashed
  the *game index* while row holdout hashes `traj` — two independent
  keys, so a game's positions could train while its decisions
  validated, and the comment claimed otherwise. Decisions now split by
  the same `(seed << 1) | seat` hash as the rows. Consequence:
  `val_policy` membership differs from rounds 33–35's draws — same
  distribution, different sample; cross-round comparisons carry that
  caveat. Also new: `--best-metric policy` publishes `best.safetensors`
  on held-out policy agreement instead of AUC, because round 34
  measured the two moving in *opposite directions* on one seed — a
  distillation run selected on AUC can publish its worst ranking
  checkpoint while reporting success.

  **Pre-registered design.** Part 1: gen-0 training, r35 recipe
  verbatim (20 k games, MCTS-64 actors over the headless
  `nets_r33_control_s43` pilot, `--policy-every 4`) plus
  `--policy-head --best-metric policy`, seeds 43/97 — the existing r35
  cells are the controls (same pilot, seeds, budget). Readouts:
  `val_policy` vs r35 distil's 0.726/0.814 (the head should match or
  beat the shared head), `val_auc` vs r35 control's 0.7815/0.7826 (and
  should NOT pay the shared-head tax; AUC seed spread is 0.023, read
  the pair). Part 2: `mcts-net-gumbel` vs `mcts-net-deep`, identical
  weights both sides (the r36 design), 100 games/archetype × sealed ×
  two ladder seeds, on both head nets plus the headless champion (the
  allocator-alone control). At ±2 per cell, one cell of a pair is not
  a reading. Not queued yet, pending Part 1+2 signal: gen-1 (Gumbel
  actors piloted by a head net, `--mcts-gumbel` — the full
  expert-iteration loop), and a champion-scale (250 k) run.

  **Part 1 result: the head carries the ranking and pays no value
  tax.** 20 k games per seed, ~47 k steps, `best` published on
  `val_policy`:

  | | val_policy | chance | pilot_policy | val_auc |
  |---|---|---|---|---|
  | r37 head s43 | **0.816** | 0.452 | 0.265 | 0.7964 |
  | r37 head s97 | **0.791** | 0.454 | 0.274 | 0.7680 |
  | r35 shared s43 | 0.726 | 0.390 | 0.376 | 0.7945 |
  | r35 shared s97 | 0.814 | 0.453 | 0.397 | 0.7685 |
  | r35 control s43/s97 | 0.296 / 0.330 | — | — | 0.7815 / 0.7826 |

  The separate head reaches 0.80 mean agreement with the search
  (shared head: 0.77 — mixed per seed, higher on the mean, with the
  holdout-redraw caveat above), while the value metrics sit exactly on
  the control (AUC mean 0.7822 vs 0.7821; the r33 shared-head tax does
  not appear). `pilot_policy` lands below chance in both cells — the
  third independent replication of round 34's "the evaluator
  contradicts its own search". The capability claim is clean: the
  ranking objective can be carried by its own 257 parameters without
  touching the win head.

  **Part 2, first gate: a large NEGATIVE with a found mechanism — the
  σ transform was unnormalized.** All six cells (both head nets, the
  champion fallback, two ladder seeds each) lost hard: 29.5/28.2/29.9/
  29.4 % for the head nets, 36.2/34.5 % for the champion control. The
  magnitude said implementation, not method, and the reference
  (mctx `qtransform_completed_by_mix_value`) confirmed it: completed
  Q-values are **min-max normalized across the decision's arms to
  [0, 1]** before the `(c_visit + max_visits)·c_scale` scaling. Ours
  fed raw win probabilities in, and two candidate lines in one position
  differ by a few *points* of win probability — σ gaps of ~0.3 logits
  against Gumbel noise of stddev ~1.28. The final argmax was a noise
  lottery over noise-selected survivors; 15–20 points down is what a
  lottery scores. Fixed (`completed_sigma`: per-decision min-max over
  visited arms, pinned by
  `completed_sigma_normalizes_rewards_across_arms`), applied to both
  the selection score and the captured improved-policy logits. The
  first-gate numbers stand in this entry as what an unnormalized σ
  costs, not as a verdict on Sequential Halving.

  **Part 2, re-gate with the normalized σ: the fix recovers the whole
  20 points, and lands on a null.**

  | cell (gumbel vs deep) | ladder 43 | ladder 97 |
  |---|---|---|
  | head s43 | 49.1 % [47.1, 51.1] | 48.5 % [46.6, 50.4] |
  | head s97 | 49.4 % [47.4, 51.4] | 48.0 % [46.1, 49.9] |
  | champion (heuristic priors) | 49.9 % [47.9, 51.9] | 48.2 % [46.2, 50.1] |

  Head nets pool to **48.75 %**, the champion control to 49.05 — all
  six point estimates a hair under 50, no interval clearly below.
  Sequential Halving with a learned prior neither beats nor
  measurably loses to UCB1 at this budget: round 29's conclusion
  ("only iterations pay; selection policy is at a local optimum the
  defaults already occupy") survives its strongest challenger yet,
  now with a prior that demonstrably matches the search's own ranking
  at 0.80. **Not adopted**; `mcts-net-gumbel` stays in-tree as a
  measured control alongside the r29 knobs, and `mcts-net-deep`
  remains the reference searcher. Caveats that keep a door open, not
  a claim: the head nets are 20 k-game gen-0 artifacts (a
  champion-scale head is untrained), and a prior distilled *from*
  UCB1's conclusions may be exactly the prior that cannot beat UCB1 —
  a gen-1 head trained on completed-Q targets from Gumbel actors is
  the version of this bet that is actually different, and is cheap to
  arm now that the infra exists.

  **Round verdict.** The head is the result: ranking capability at
  0.80 with the value head untouched — the precondition round 36
  demanded — plus the leak fix, the target-alignment fix, the
  best-metric selection, and the mixed-fleet infra. The consumer that
  converts it into play strength is still unfound: not as a search
  prior at 64 iterations (this round), previously not as a shared
  head (r33/35/36). The standing live next step is unchanged from
  round 36 but now properly equipped: champion-scale distillation
  (250 k games, mixed fleet, separate head, best-metric policy),
  gated as a pilot and as MCTS's leaf evaluator.

  **Infra found and fixed while the run was in flight: the MCTS-actor
  recipe has been under-provisioned since round 34.** The r34/r35/r37
  cells all ran the default `--actors` = cores − 2 = 22 against a
  256-state eval batch, and 22 blocked threads cannot fill a 256 batch
  — the `--gpu-eval` doc has warned exactly this since round 12's
  batched-eval work ("pair with a large `--actors` (hundreds)"), and
  round 27 measured MCTS generation at 256 threads, not 22. Symptom:
  ~9 busy cores of 24, a mostly-idle GPU flushing near-empty batches on
  the 1 ms timer, the learner asleep 85–86 % on the reuse throttle.
  The in-flight r37 cells were left as-is (pre-registered, and
  comparable to r35 only on the same recipe); the lever is recorded
  here so the next MCTS-actor run picks it up.

  Landed for that next run: **the mixed actor fleet**
  (`--mcts-fleet N` — the KataGo playout-cap-randomization idea
  translated to this loop). Only the first N actor threads pilot with
  MCTS and feed the decision stream; the rest play the plain net pilot
  for value-row volume and are excluded from capture by a thread-scoped
  override (`decision_capture::set_thread_enabled` — a value actor's
  picks are one-hot imitation targets that would bury the distillation
  targets at ~50–100× the searched games rate). `stats.jsonl` now
  carries `games_mcts` next to `games` so the mix is legible per
  checkpoint. Default 0 = all-MCTS, the historical behaviour;
  wiring smoke-tested (2-of-6 fleet: 11/120 games searched, decisions
  from the search fleet only). No throughput claim yet — that number
  comes release-built, at scale, with the actor count raised, per the
  house perf rule.

- 🔴 **Round 36 — MCTS is not removable, and distillation makes search
  *more* valuable rather than less.** Round 35 established the
  precondition: the net can absorb what the search concluded, going from
  below-chance agreement to 0.73/0.81. The proposal this round gates is
  the obvious consequence — if the net ranks candidates the way MCTS
  does, then scoring each successor directly should reach the search's
  strength at one eval per candidate, and 64-iteration rollouts (~50-100x
  the per-game cost) could be retired at inference.

  **Design.** The ladder has one net slot, so `mcts-net-deep` vs `net`
  puts identical weights on both sides and each cell asks exactly one
  question: does 64 iterations of search still add anything on top of
  *this* net? Five conditions — champion as the era anchor, the two r35
  controls (without which a narrowed gap could be "v6-era nets differ
  from the champion" rather than "distillation worked"), the two r35
  distil nets. Part 2 re-gates every net against atk-sim and gang,
  because both Part 1 sides share the weights and MCTS consumes them as
  the UCB1 leaf reward: a distilled net whose win head had *degraded*
  would handicap the search side too and narrow the gap for the wrong
  reason. 100 games/archetype for Part 1 (~480 s/cell), 1000 for Part 2
  (~1 s/120 games, so an order of magnitude more resolution for a
  fraction of the wall clock). 30 cells, ~252 k games.

  | net | mcts-deep vs net, s43 | s97 | pooled |
  |---|---|---|---|
  | champion | 50.3 | 54.0 | 52.15 |
  | ctrl43 | 53.6 | 54.1 | 53.85 |
  | ctrl97 | 53.6 | 54.4 | 54.0 |
  | dist43 | 55.6 | 55.2 | **55.4** |
  | dist97 | 53.4 | 55.8 | **54.6** |

  **All ten cells have MCTS ahead**, five net conditions × two ladder
  seeds, lowest reading 50.3. There is no configuration here in which
  scoring successors directly catches the search.

  **The bet inverted.** Distillation was supposed to make search
  redundant; the distilled nets are instead where search helps *most* —
  distil arm 55.0 pooled against the control arm's 53.9. The mechanism is
  the one Part 2 was built to expose: both sides share the weights, so a
  better net is also a better leaf evaluator, and MCTS converts the
  improvement more efficiently than direct ranking does. **You cannot
  distil your way out of a search that eats the same net you improved.**
  Any future attempt at this has to break that coupling — a separate
  policy head the search does not consume, or a search whose leaf value
  is frozen — or it will keep measuring this.

  Part 2, pooled over both ladder seeds (12 k games/cell):

  | net | vs atk-sim | vs gang |
  |---|---|---|
  | champion (250 k games) | **52.7** | **51.2** |
  | control (pooled) | 50.8 | 49.6 |
  | distil (pooled) | 51.2 | 50.0 |

  Distillation *is* a real pilot gain — **+0.40 atk-sim / +0.48 gang**,
  same sign in all four net×opponent comparisons — and it does not come
  from wrecking the value head, which is what Part 2 rules out. Pilot and
  search improved together. The split by training seed is the usual one
  (+0.75 on s43, +0.13 on s97), and the difference between two
  independent pooled cells carries ~±0.55, so only the s43 arm separates
  cleanly: sign-consistent, magnitude-unreliable.

  **What this does NOT close.** Every r35 net is a 20 k-game run against
  the champion's 250 k, and all four are weaker pilots than the champion
  — so this bounds the current artifact, not the direction. A
  champion-scale distillation is untested and is the live next step. Do
  not re-propose "distil the search away" at 20 k games; do not treat
  this as having refuted it at 250 k.

  **Cross-era warning, now concrete.** The round-26/27/29/31 MCTS numbers
  predate two commits that both change what the search does: `a24b2b7c0`
  (fixed hasher — container iteration order, hence tie-breaks and RNG
  consumption, shift globally) and `e1788ef65` (`determinize_hidden`
  sorts each zone by card id before shuffling, so the redeal is a
  function of the information set; the commit says outright it is not
  behaviour-preserving). The champion anchor pools to 52.15 today against
  round 26's 52.95, so those *verdicts* stand — but the individual
  figures are not comparable and should not be quoted against new runs.

  **Methodological note, learned the hard way this round.** The champion
  anchor's seed-43 cell read 50.3 against round 26's 53.4, and that was
  read live as evidence that the determinization fix had erased the
  search's advantage — a tidy mechanism, since the pre-fix redeal really
  did permute a hidden arrangement. Seed 97 then came in at 54.0 and the
  pair pooled to 52.15, reproducing. At ±2 per cell, **one cell of a pair
  is not a reading**, and a plausible mechanism makes it easier, not
  harder, to over-read one. Same lesson as round 32's AUC seed spread,
  now restated on the ladder.

- 🟢 **Round 35 — policy distillation from MCTS: the capability
  replicates on both seeds, the value metrics are a wash.** Round 33
  taught the win head to rank successors toward the *heuristic's* pick,
  which caps at the heuristic. This trains it toward what a 64-iteration
  search concluded, using each arm's mean reward (`2dd3ad240` records the
  search's root decision with per-arm means; one-hot would be imitation,
  and per-candidate values carry *how much* better each option looked).
  Arms: `--policy-every 4` vs a `--policy-every 0` control that records
  and scores the same decisions while training on none. 20 k games/cell
  — MCTS actors run ~2 games/s against heuristic actors' ~235, so the
  budget is decisions (~400 k/cell), not games.

  | | val_policy | chance | pilot_policy | val_auc |
  |---|---|---|---|---|
  | control s43 | 0.296 | 0.438 | 0.359 | 0.7815 |
  | distil s43 | **0.726** | 0.390 | 0.376 | 0.7945 |
  | control s97 | 0.330 | 0.433 | 0.413 | 0.7826 |
  | distil s97 | **0.814** | 0.453 | 0.397 | 0.7685 |

  **The policy result is unambiguous**: below chance → 0.73/0.81, both
  seeds, against a metric whose seed spread is 0.005 (round 33). The net
  can represent and learn the search's ranking.

  **`pilot_policy` closes round 34's stated limitation.** Round 34
  measured a *training* net against decisions made by a different
  (pilot) net, so some of the below-chance agreement could have been
  two-nets-disagreeing rather than search-vs-its-own-evaluator. This
  column scores the loaded pilot — the very net MCTS rolled out on — on
  the same holdout, and it lands **below chance in all four arms**
  (0.359/0.376/0.413/0.397 against 0.390–0.453). The round-34 finding is
  real and confounder-free: a net's immediate ranking contradicts the
  conclusions of a search built on that same net.

  **The value metrics are a null.** AUC +0.013 on s43, −0.015 on s97,
  mean −0.001 — inside the 0.023 seed spread round 32 measured. Reading
  either seed alone gives a confident and opposite answer, again.
  (`best` and `final` AUC agree to ~0.001 in all four runs; cosine decay
  left nothing to overfit into, so the standing "score `best` not
  `latest`" rule does not bite here.)

  **Not adopted on this evidence.** A ranking gain with flat value
  metrics is a screen result; round 36 gates it on play strength, and
  finds it a small real pilot gain that nonetheless makes search *more*
  valuable rather than less.

- 🟢 **Round 34 step 1 — the value net ranks immediate successors
  *worse than random* against what MCTS concludes, and improving it does
  not help.** Headroom probe for distillation: MCTS actors (64 iters over
  a v6 net, batched GPU eval), `--record-decisions --policy-every 0` so
  the net is measured and never trained on the decisions.

  | seed | final val_policy | chance | lift | AUC over the run |
  |---|---|---|---|---|
  | 43 | 0.3546 | 0.4475 | **0.79×** | 0.691 → 0.767 |
  | 97 | 0.2953 | 0.4435 | **0.67×** | 0.643 → 0.735 |

  All ten checkpoints across both seeds land below chance (lift
  0.66–0.91×, never 1.0). At n ≈ 4 050 holdout decisions the binomial SE
  is ~0.008, putting the finals 12 and 19 SE under — far outside noise
  even discounting within-game correlation.

  **The trend is the finding.** AUC rises steadily in both runs while
  agreement stays flat (seed 43) or falls (seed 97, 0.404 → 0.295).
  Getting better at predicting *who wins from here* does not make the
  net better at ranking *which move to make*, and the two may trade off.
  That is the sharpest evidence yet for the round-33 observation that
  AUC and ranking are only loosely coupled — here they move in opposite
  directions.

  Below chance is a stronger claim than weak agreement, and needs a
  mechanism. The plausible one: the net scores a successor by how good
  the board looks *immediately*, so it prefers casting now, while the
  rollouts often conclude that holding mana, declining a trade, or not
  overextending is better. That is a systematic disagreement in a
  consistent direction, which is what below-chance requires — random
  disagreement would sit at chance.

  **Two limitations, both real.** The measured net is undertrained
  (4 000 games, AUC 0.74–0.77 against the champion's ~0.81), though the
  cross-checkpoint trend partly answers that by showing improvement does
  not close the gap. And MCTS's rollouts run on the *pilot* net, not the
  training net, so some of the disagreement is two-different-nets rather
  than search-vs-evaluator. Scoring the loaded pilot itself against the
  same holdout would separate those and is the obvious next addition.

  **What it means for step 2.** Distillation has a large, consistent,
  and apparently learnable target: the search reaches conclusions its own
  evaluator's immediate ranking actively contradicts. Round 33 showed
  the net can absorb a policy target (0.35 → 0.81 on the heuristic's
  picks); this shows the MCTS target is very different from what the
  value objective produces on its own.

  Also found: `--gpu-eval --use-best nets/champion.safetensors` has been
  broken since encoder v6. The champion is a v5 checkpoint (trunk1
  [512, 1060] vs [512, 1067]); `PlayNet::load` zero-pads legacy files but
  candle's `VarMap::load` is a strict shape set and panics. The probe
  uses a v6-native net.

- 🟢 **Round 33 — the first policy training run, and the first number
  that measures *choosing*.** The net has only ever been taught to
  predict who wins from a position. `--record-decisions` captures the
  pilot's candidate set (as successor states) and the pick;
  `train_policy_step` teaches the existing win head to rank them —
  a softmax over its logits for the successors, target = the index
  played. No new head, no new parameters. `val_policy` is held-out top-1
  agreement, and the control arm (`--policy-every 0`) records and scores
  the same decisions while training on none of them.

  | | val_policy | val_auc | val_win |
  |---|---|---|---|
  | control s43 | 0.4292 | 0.7735 | 0.19102 |
  | policy s43 | **0.8144** | 0.7630 | 0.20386 |
  | control s97 | 0.4338 | 0.7919 | 0.18440 |
  | policy s97 | **0.8042** | 0.7718 | 0.19352 |

  **The value net agrees with the pilot's pick about 43 % of the time,
  against a measured chance rate of 0.354.** Both control seeds land
  within 0.005 of each other, so this is a stable property and not a
  seed accident. The candidate-count distribution was *measured* rather
  than assumed (87.5 % three-candidate, 12.5 % two — see
  `print_candidate_count_distribution`), because the first write-up of
  this entry said "chance is between 0.33 and 0.5" while the observed
  value sat inside that band, which settles nothing.

  Two things this does **not** show, both of which the first version of
  this entry got wrong:

  * The pilot here is `EvalWeights::default()` — the plain heuristic, no
    net in the loop (the run passes no `--use-best`). So this is
    net-vs-*heuristic* disagreement, and the heuristic's pick is not
    ground truth. It is a different, roughly equal-strength, also
    imperfect player. Calling the value net "close to coin-flipping"
    smuggled in the assumption that the heuristic is right.
  * +0.075 over chance is weak agreement, not none. The value net does
    carry some signal about which candidate the heuristic prefers.

  What it *does* show: two roughly equal players disagree on most
  decisions, and nothing in the program had ever measured that. AUC
  scores predictions over positions nobody chose; a search consumes
  rankings over candidates it must choose between. The two are only
  loosely coupled, which is why AUC 0.77–0.79 coexists with 0.43
  agreement.

  Policy training takes agreement to **0.80–0.81**, replicated on both
  seeds. The cost is a small, consistent regression in the value
  metrics: −0.010/−0.020 AUC and +0.013/+0.009 val_win. That trade is
  what two objectives on one head look like, and whether it is worth it
  is a ladder question this screen cannot answer.

  The clean claim is a **capability** one: the encoder and head can
  represent a policy over candidate successors, learning it from 0.35 to
  0.81. That is what had to be true before any of this direction was
  worth pursuing, and it was not previously known. But the target here
  is the heuristic's pick, so imitation caps out *at* the heuristic —
  which is exactly why the next step is distilling search rather than
  scaling this up.

  Methodological note worth as much as the result: `val_policy` has a
  seed spread of **0.005** against AUC's 0.023 (round 32). It is a far
  better-powered metric, because it measures the thing the search
  consumes rather than an average over positions no one chose.

  **Not adopted.** A ranking gain that costs value calibration has to be
  gated on play strength before it goes anywhere near the champion. Next:
  ladder the policy-trained net as a pilot, and — the reason this was
  built — distil MCTS visit counts instead of the heuristic's pick,
  which is the policy-improvement operator the stacking failure has been
  missing since round 14.

- 🟡 **Round 32 — cross-entropy on the win head: a two-seed NULL, and
  the screen says why it could not have been anything else.** The
  argument is mechanistic and still stands: MSE through a sigmoid has
  gradient proportional to `(p − y)·p·(1 − p)`, so rows where the net is
  confidently wrong produce the weakest updates, while BCE's gradient at
  the logit is `(p − y)`. A unit test confirms the gradient behaviour
  directly — from identical weights driven to a confidently wrong
  opinion, one BCE step moves the prediction further back than one MSE
  step. What does not follow is an end-to-end win.

  Screen scale (60 k games/cell, λ = 0.7, lr 1e-4, window 500 k, two
  seeds, det0 actors on both arms):

  | | val_auc | val_win | val_logloss |
  |---|---|---|---|
  | mse s43 | 0.8032 | 0.17969 | 0.53082 |
  | bce s43 | **0.8090** | **0.17807** | **0.52615** |
  | mse s97 | **0.7799** | **0.18931** | **0.55210** |
  | bce s97 | 0.7774 | 0.19060 | 0.55433 |

  Seed 43 favours BCE on every metric including MSE itself (the fair
  comparison, and the one MSE is directly optimising); seed 97 reverses
  it. Mean AUC 0.7916 vs 0.7932, **+0.0017**.

  **The measurement lesson is the durable part.** Within the MSE arm
  alone, seed variance is 0.8032 → 0.7799 = **0.023 AUC**, an order of
  magnitude larger than the effect. No amount of *longer* running fixes
  that; a two-cell-per-arm design cannot resolve an effect one tenth the
  size of its own noise, and reading either seed alone would have
  produced a confident and opposite conclusion. Resolving effects of
  this size needs more seeds or a variance-reduction design — the same
  lesson the antithetic paired ladder taught for win rates, now
  restated for AUC.

  `--bce` stays in-tree, default off. It costs nothing, the mechanism is
  real, and it is the natural arm to re-run if a future change makes the
  win head's gradient the binding constraint. Not adopted: no measured
  win means no adoption, and one seed is not a measurement.

- 🟢 **Instrumentation — the overfit readout has been unreadable since
  round 27, and fixing it explains why λ < 1 works.** `loss_win` is the
  training EMA against whatever the learner *fit* — the λ-return at
  λ < 1 — while `val_win` scores the holdout against the raw 0/1
  result. The checkpoint comment asserted they were "directly
  comparable (same MSE, different rows)", which holds only at λ = 1;
  every champion-class run since round 27 is λ = 0.7. So the champion's
  headline "`loss_win` 0.00926 vs `val_win` 0.18746" compared two
  different quantities and the +0.178 was not an overfit measurement.

  Each side is now scored against both labels: `train_raw` / `val_win`
  against the result, `train_tgt` / `val_tgt` against the λ-return
  (`lambda_targets`, factored out of the window's two relabel paths so
  the holdout — which is never relabelled — computes exactly what the
  window would have written). Two short verification runs, 3 000 games,
  50 k window, ~1 000 steps:

  | | train_raw | train_tgt | val_win | val_auc | honest gap |
  |---|---|---|---|---|---|
  | λ = 1.0 | 0.03557 | 0.03557 | 0.27251 | 0.7044 | **+0.237** |
  | λ = 0.7 | 0.14300 | 0.01331 | 0.20113 | 0.7569 | **+0.058** |

  λ = 1 collapses the two labels to the decimal, as the identity
  requires — the control that says the wiring is right. The λ = 0.7 row
  is the new information, and it says two things. First, **λ < 1 is
  acting as a regulariser**: at λ = 1 the net drives training error to
  0.036 against a holdout of 0.273 (it is memorising a 50 k window),
  and λ = 0.7 cuts that gap four-fold while scoring the better AUC. The
  program adopted λ = 0.7 in round 27 on gate results without a
  mechanism; this is the mechanism. Second, **the objective is nearly
  saturated by self-consistency**: `train_tgt` 0.013 against
  `train_raw` 0.143 means ~91 % of what the optimiser is minimising is
  "be smooth along a trajectory", not "predict who wins". That is how
  TD is supposed to work, but it is also exactly the quantity that a
  λ *schedule* toward small λ would push further, so round 34 gates
  λ-schedule × relabel-mode as a 2×2 rather than moving one knob.

  Caveat on magnitudes: 3 000-game runs at the default lr 1e-3 with a
  50 k window overfit far harder than a 250 k-game champion run at
  1e-4 / 500 k. The *identity* at λ = 1 and the *sign* of the λ = 0.7
  separation are what these runs establish; the champion-scale numbers
  come from the next full run.

- 🔴 **Round 31 — MCTS combat coverage: a large, clean NEGATIVE. Combat
  declarations need the sims' precision, not the rollouts' breadth.**
  The hypothesis was coverage: the round-26/27 wins searched only
  main-phase plays, so searching attack/block declarations too (same
  candidate menus the sim searches score, rollouts + net rewards in
  place of the one-turn sims) should extend the win to the decisions
  that decide limited games. Gate: `mcts-net-combat` vs `mcts-net-deep`,
  identical 64-iteration budgets, 100-game paired cells:

  | seed 43 | seed 97 |
  |---|---|
  | **39.4 %** [37.3, 41.5] | **38.4 %** [36.4, 40.4] |

  Eleven points down, both seeds, CIs nowhere near 50 — and +26 %
  wall clock on top. Why this direction reverses the main-phase result:
  a combat declaration's candidates differ by *fine margins* (hold one
  blocker back, chump or don't) that the sims resolve with exact
  engine damage math over one structured turn cycle, while ~9 noisy
  rollouts per arm resolve them with the variance of three turns of
  semi-random continuations. Main-phase candidates differ grossly
  (cast the bomb or don't), which is what rollout averaging can rank.
  Search breadth beats sim precision exactly where outcomes diverge
  coarsely, and loses where the decision hinges on arithmetic the
  engine already does perfectly. `search_combat` stays in-tree,
  default off; the adopted pilots are untouched (they never enabled
  it). Raising iterations was considered and not queued: at −11 the
  gap is not a budget artifact.

- 🟡 **Round 30 — champion re-baseline: the healthy regime reproduces
  champion-class nets; det0 data is a null at full training; the
  incumbent survives.** The 2×2 grid (actor data × training seed, all
  GPU learner, champion regime, encoder v6, gates = 2×100-game paired
  cells per opponent):

  | arm | steps | calib AUC | gang pooled | atk-sim pooled |
  |---|---|---|---|---|
  | det1 s43 (r28f) | 64k | 0.8115 | 52.1 % | 53.7 % |
  | det1 s97 (r28f) | 68k | 0.8182 | 51.2 % | 52.7 % |
  | det0 s43 | 56k | 0.8088 | 50.9 % | 52.7 % |
  | det0 s97 | 64k | 0.8062 | 51.2 % | 53.4 % |
  | champion (incumbent) | 70k | — | 51.7 % | 54.5 % |

  1. **The det0 +1pt reading from the crippled CPU runs does not
     replicate**: at full training the arms are indistinguishable (det1
     pooled 51.6/53.2 vs det0 51.1/53.0). The honest-sims default
     (`determinize: 1`) costs the training data nothing measurable —
     keep it; `--actor-det` stays as a control knob only.
  2. **No cell clears the incumbent** (pre-registered adoption rule):
     the four fresh draws cluster gang 50.9–52.1 / atk-sim 52.7–53.7,
     and the champion's 54.5 atk-sim sits at the top edge. Consistent
     with the champion being a good draw from this distribution, not a
     different distribution. Champion stays; four spare
     champion-class nets now exist (nets_r28f_full_*, nets_r30_det0_*).
  3. The repaired pipeline is trustworthy again: 4/4 healthy runs land
     in the champion band on the first attempt.

- 🔴 **Round 29 — MCTS internals: every knob is null-to-negative; only
  iterations pay.** Three tunings of the round-26/27 search, each gated
  head-to-head against the `mcts-net-deep` control (64 iters / h3 /
  c 1.0 / no priors / fixed budget), 100-game paired cells × seeds
  43/97, champion net both sides:

  | knob | profile(s) | vs deep, pooled | verdict |
  |---|---|---|---|
  | exploration c 0.5 / 1.4 / 2.0 | mcts-net-c05/c14/c20 | 49.8 / 49.3 / 49.4 % | flat — c 1.0 already fine |
  | P-UCT root priors (w 1.5, temp 4 units) | mcts-net-prior | **46.3 %** | NEGATIVE — candidate scores misallocate the budget |
  | adaptive budget (early-stop + 4× close-call extension) | mcts-net-adapt | 51.2 % | see below |

  The adaptive arm's 51.2 % is not a win: its measured wall clock ran
  ~1.6× the control cell — the close-call extension dominates the
  early-stop savings, so it *spends* ~2×, and the pre-registered claim
  was cost, not strength. The budget-matched cell settles it:
  **adapt vs fixed-128 = 49.7 % pooled** (50.1/49.2) — adaptive
  allocation is exactly worth its average spend, no more. The prior
  result is the interesting negative: at 64 iterations, seeding visits
  from `score_candidate` is worse than uniform UCB1 exploration —
  plausibly the softmax (temp 4 units) is too sharp and starves arms
  the heuristic underrates, which is the very case search exists for.
  A gentler dose is untested; the first dose is clearly harmful.

  Conclusion, sharpening round 27: **the only MCTS lever that pays is
  raw iterations** (24→256 = 49.4→55.0 % vs champion). Selection
  policy, exploration constant, and allocation shape are all at a
  local optimum the defaults already occupy. Client stays MctsBot-64;
  mcts-net-256 stays the strength reference. Infra stays (priors,
  adaptive budget, and the c profiles are config, defaults off/1.0,
  pure-function unit tests in `mcts.rs`).

- 🔴 **Round 28 — encoder v6, and the training regression it uncovered
  (arc open: champion-era reproduction run pending).** The plan was a
  representation round: encoder v6 (combat-structure block — counterpart
  P/T sums across block edges, fine combat-phase one-hots, unblocked
  incoming power, attack-target kind; keyword-class block — haste /
  hard-to-target / indestructible / hard-to-block / defender + exile
  counts; `OBJ_FEATS` 45, `GLOBAL_FEATS` 43, `SHARD_VERSION` 6, legacy
  checkpoints zero-padded at load so the champion and golden traces are
  untouched), trained under the champion regime, control = round 20.
  What it found instead is that **the champion regime no longer
  reproduces at all**, and five controlled probes later the cause is
  still not a training flag:

  | run (seed 43 unless noted) | encoder | actors | learner steps | calib AUC | gang | atk-sim |
  |---|---|---|---|---|---|---|
  | champion re-gate (today's binary) | — | — | — | — | **51.7 %** | **54.5 %** |
  | r28 (2 seeds) | v6 | det1 | ~8k | 0.775/0.778 | 48.3 | 50.1 |
  | r28b ablated control (2 seeds) | v5-parity | det1 | ~8k | 0.775/0.775 | 48.7 | 50.5 |
  | r28c-P (stale 48) | v6 | det1 | ~8k | 0.785 | 48.5 | 50.2 |
  | r28c-D (`--actor-det 0`) | v6 | det0 | ~8k | 0.790 | 49.4 | 51.0 |
  | r28d (`--tail-reuse 12`) | v6 | det1 | ~26k | 0.787 | 47.3 | 48.7 |
  | r28e (det0 + tail 12) | v6 | det0 | ~26k | 0.776 | 48.4 | 49.7 |

  What is established:

  1. **Encoder v6 is innocent and unmeasurable at this run shape**:
     r28 ≡ r28b to the third decimal. The representation verdict is
     *open, not null* — it cannot be read until training is healthy.
  2. **The measurement pipeline is stable**: the committed champion
     re-gated on today's binary reproduces its original 51.8/54.4 to
     within 0.1 pts. The regression lives in the trained nets.
  3. **The binding stop was a silent one**: the post-generation tail
     allowance (reuse/2 window-passes, hardcoded) became the stop on
     this ~40 %-faster container — every run died at ~8.4k steps while
     checkpoints were still setting AUC bests, and `--stop-after-stale`
     never fired. `--tail-reuse` makes it a knob. But repairing it
     (26k steps) did *not* repair the gates — tail-heavy training on a
     static window scored better holdout AUC and worse play, the
     calibration-vs-strength divergence again.
  4. **Determinize-era training data costs ~1 pt** (28c-D) — the r25
     honest-sims adoption silently swept the training generator along
     with the play default; `--actor-det 0` restores it. Real, small,
     not the missing 3-4.
  5. **No tested combination recovers the champion.** det0 × full
     length (28e) — the closest flag-level reconstruction of the r20
     recipe — lands at 48.4/49.7.
  6. Cross-era calib AUC comparisons are apples-to-oranges: `--calibrate`
     plays the *current default* pilots, which changed at r25. Gates
     are the only stable cross-era instrument.

  **ROOT CAUSE (found by the champion-era reproduction): the trainer
  was built without `--features cuda` all week.** The worktree repro
  (r19-21 commit `4f81029a7`, champion recipe and seed verbatim) also
  landed in the 50/51 band — same code, same flags, still short — and
  its stats.jsonl against the original run's told the whole story:

  | | learner steps/s | total steps | gen games/s | best AUC |
  |---|---|---|---|---|
  | original r20-s97 | 42–53 | **70,124** | 162.8 | 0.8090 @ step 54k |
  | worktree repro | 3.1–4.8 | 10,135 | 70.6 | 0.7803 @ step 10k |

  The original learner ran on the RTX 4090 (round 12: "GPU learner
  confirmed"); every binary built this session used
  `cargo build --release --bin selfplay_train` — no cuda feature — so
  the learner fell to CPU at a tenth the speed and every run since
  round 28 was silently undertrained (~8–10k steps where the champion
  got 70k, cosine never annealed, best checkpoints at step ~2k). The
  GPU was present and idle the whole time (`nvidia-smi` clean); the
  container was never the problem, and neither was the encoder. The
  build doc in crabomination_ml/Cargo.toml says the right command; the
  lesson is the learner-device line in the first log paragraph is a
  *gate*, not a detail — a CPU learner on this workload is a
  misconfiguration, and nothing downstream of it is measurable.

  Findings that survive the dissolution: `--tail-reuse` (the fixed
  tail allowance really was the binding stop for a slow learner, and
  remains a correctness knob), `CRAB_ABLATE` (gating ablated-trained
  nets under the full encoder feeds live features into never-trained
  random columns — always match), the champion re-gate (measurement
  pipeline stable across ~100 commits), and the traps: cross-era calib
  AUC is apples-to-oranges, and holdout-AUC improvement ≠ gate
  strength (r28d: tail-heavy CPU training raised AUC and lowered
  gates). The det0 +1pt reading (28c-D) was measured on crippled runs
  and needs re-verification before anyone acts on it.

  **Round 28f — the real experiment, and the final verdict: encoder v6
  is a NULL.** GPU learner restored (62–68k steps per run, cosine
  annealed, AUC back in the champion band; the run script hard-aborts
  unless the learner logs cuda), v6 vs v5-parity, two training seeds,
  800 paired games per arm per gate:

  | arm | calib AUC (s43/s97) | gang pooled | atk-sim pooled |
  |---|---|---|---|
  | v6 full | 0.8115 / 0.8182 | 51.6 % | 53.2 % |
  | v5-parity (`--ablate combat,kw`) | 0.8184 / 0.8166 | 51.6 % | 53.2 % |
  | champion re-gate (control) | — | 51.7 % | 54.5 % |

  Identical to the decimal on both gates. The combat-structure and
  keyword/exile blocks move nothing a healthy champion-regime net can
  use — the round-12 conclusion (representation additions beyond
  library + castability are null) survives a far stronger test, and
  the round-17b theme holds: regime and data dominate, inputs don't.
  The v6 format stays in-tree on the round-12 precedent — information
  superset, per-block ablation controls, zero measured encode cost,
  legacy checkpoints load padded — but no quality claim attaches to
  it. The champion stays champion (r28f arms match it on gang and
  trail ~1 pt on atk-sim — inside noise, no adoption case). Round 28
  closed.

  **Caveat added in round 40, and it is a large one: the combat half of
  this experiment could not have measured anything.** The feature
  census showed globals 36..=40 and object feats 37..=39 are non-zero
  in *zero* recorded training rows — the recorder never snapshots a
  combat step — so the "v6 full" arm above trained the combat block
  against an all-zero column and the v5-parity arm ablated a block that
  was already blank. The two arms were the same experiment. The
  keyword/exile half is unaffected (feats 40..=44 run 0–8 %, globals
  41..=42 18.6 %) and its null stands. See round 40.

- 🟡 **Smarter combat** — `server/bot.rs` blocking is heuristic (value trades,
  first-strike/deathtouch/trample/**indestructible** awareness — an
  indestructible body walls the biggest attacker for free and an indestructible
  attacker can't be cleanly traded — gang-block-to-survive, **and
  chump-blocking to save a planeswalker we control when its attackers are
  lethal to its loyalty — the life-threat calc counts only player-bound
  damage**); attacking has a suicide filter + evasion awareness + planeswalker
  redirection. Value-ping removal also aims an "any target" ping at an opponent's
  face when that hit is exactly lethal (reach for the win). The bot crews
  Vehicles (`pick_crew`) **and now saddles Mounts** (`pick_saddle`) before
  combat so attacks-while-saddled riders fire. **Attacking into open mana is
  now respected**: the adopted default (`attack_search_sim`) lets both seats
  cast spells inside the attack/block simulations, so the crack-back removal
  and the defender's tricks are visible at declaration time — adopted at
  54.4 % [53.0, 55.8] over 4 794 fixed+cube games with dimir control (the
  blind search's documented −5.2 archetype) the biggest winner at 61.3 %.
  Race math (`atk-race`: an attack sim that ends inside burn range, any
  life ≤ 10, extends one turn cycle) is measured and **not adopted**:
  the pre-registered 4× decision run read 50.2 % [49.5 %, 51.0 %] over
  19 200 fixed+cube games — the first decider's +1.2 (with mono-red at
  54.8 %/400) collapsed to +0.2, mono-red back at 49.9 %, the
  block-search replication failure reproduced on a fresh hypothesis.
  Kept as a documented profile (`attack_search_race` doc).
  **Multi-blocker math landed and is adopted**: value gang-blocks
  (`gang` / `block_gang`, now `EvalWeights::default`). The greedy pass
  gangs only under lethal threat and `block_search` could only ever
  *remove* blockers, so "two 2/2s eat a 4/4 at 20 life" was in no search
  space the bot had; gangs are now candidates the block sim prices (dead
  blockers against dead attacker). Two independent 28 800-game sealed
  runs: 51.3 % [50.7, 51.9] and 51.1 % [50.5, 51.7], after a 9 600-game
  screening at 51.0 % — the only one of five play-side profiles tried in
  this push whose edge did not shrink at 3× the sample. Adopting it also
  switches on `block_search`, which measured null alone: the search had
  nothing to find while its only candidates were "block with one fewer
  creature".
- 🟡 **Planeswalker piloting** — emblem values are priced by what the
  emblem actually does (draw/damage/drain/token/lifegain shapes, static
  buffs, clamped 20–60) instead of a near-flat constant, and a doomed
  walker cashes out: when enemy board power covers its loyalty, the
  ability pick keeps only loyalty-spending finalists, so the bot takes
  the removal/ultimate now rather than plussing into a free kill.
- 🟡 **Per-card attribution is now within-archetype**
  (`CardAttribution::stratified_delta`). The raw in-minus-out delta is a
  *cross-archetype marginal*, not a card grade: a black card is played by
  the black builds and benched by every white, blue and red one, so its
  "out" group is a different deck rather than the same deck without it.
  That is what made Professor Dellian Fel read −2.4. Attribution is now
  pooled across colour-identity strata by inverse variance, and a card no
  stratum both plays and benches reports **no** within-archetype number
  rather than passing the marginal off as one. `recommend_pool` prints
  `within` first and labels `raw` as the confound.
- 🟡 **Round 27 loop verdict (2026-08-10) — the flywheel does not turn
  at this scale: MCTS-quality labels are a null.** 50 k MCTS-64-piloted
  games vs a 50 k net-piloted same-budget control, identical regime,
  seed 43: AUC 0.8180 vs 0.8130 (sub-threshold), gates 50.1/51.4 %
  pooled vs 49.75/52.1 % — indistinguishable (both below the 250 k-game
  champion, as the budget predicts). No signal → no seed-97 replication
  per the pre-registered rule. Third strike for label-source levers
  (rounds 14, 18, 27), and this one had a generator that was *provably*
  ~3 points stronger. Coherent picture: **search amplifies at
  inference, not through training** — the net's ceiling is set by
  representation/data diversity, not label quality. The strongest
  system remains champion net + MCTS at inference (256 iters for
  strength, 64 for latency). A 250 k-game MCTS arm (~130 h) is not
  worth queueing on a zero-signal 50 k result.
- 🟢 **Round 27 (2026-08-10) — the scaling curve climbs; MCTS-net ships
  to the client; the training loop is armed.** Three tracks on the
  round-26 result:

  *Scaling* (vs the `net` champion, 1 200 games/cell, two ladder
  seeds): 24 iters 49.4 % → 64 **53.0 %** → 128 **54.35 %** → 256
  **55.0 %** pooled — each doubling buys ~+1.4 then ~+0.7, still
  climbing at 256. Horizon 4 ≈ horizon 3 (53.0 %): three turns of
  rollout captures what these positions need; iterations are the axis.
  `mcts-net-256` is the strongest known pilot (~58–59 % vs gang
  implied).

  *Client adoption*: the server boots `nets/champion.safetensors` into
  SLOT_BEST when present (CRAB_NET overrides; bad file = boot error,
  not silent degradation) and lobby bot seats play `MctsBot` at the
  round-26 shape (64 iters, 3-turn, honest determinized rollouts) —
  the strongest adopted pilot, falling back to the heuristic on a bare
  checkout.

  *Training loop*: `play_recorded_game_mcts` + `selfplay_train
  --mcts-actors N`; rollout rewards route through SLOT_BEST, so
  `--gpu-eval` batches them on the collator with no extra plumbing.
  Measured generation: **2.6 games/s** (MCTS-64, 256 threads, batched
  eval, learner parked) — ~50× heuristic actors, as the round-26 cost
  ratio predicted. First pass armed: 50 k MCTS-piloted games vs a 50 k
  net-piloted same-budget control, seed 43, gates on both
  (`run_r27_loop.sh`) — the design isolates label quality from volume.
- 🟢 **Round 26 (2026-08-09) — MCTS-net: search amplification is real,
  and it's the new strongest pilot.** The rematch the heuristic-era
  verdict deserved: the champion net's win probability as a *native*
  UCB1 reward (calibrated [0,1], no logistic squash) with honest
  rollouts (hands redealt under determinize — the old library shuffle
  never covered held cards).

  | matchup (paired, 1 200 games/cell) | seed 43 | seed 97 |
  |---|---|---|
  | mcts-net (24 iters) vs net | 49.6 % | 49.2 % |
  | **mcts-net-deep (64 iters, 3-turn) vs net** | **53.4 % [50.6, 56.2]** | **52.5 % [49.7, 55.3]** |
  | mcts-net-deep vs gang | **56.1 % [53.3, 58.9]** | **54.4 % [51.6, 57.2]** |
  | mcts-net-deep vs atk-sim | **55.8 % [52.9, 58.5]** | **55.8 % [53.0, 58.6]** |

  **First profile ever to beat the adopted net pilot, using the same
  net** — and the best absolute numbers in program history (the gang
  gate jumped 51.8 → ~55.3 pooled). At 24 iterations the bandit only
  ties the decomposed searcher; at 64/3-turn it wins, so the scaling
  curve is live and unexplored upward. Cost: ~8–10 min per 1 200-game
  matchup (~50–100× the champion's per-game cost) — fine for client
  play (per-decision latency, human-paced), prohibitive for training
  generation without routing rollout evals through the batched
  inference server (they are exactly the batchable shape). Open next:
  the iteration/horizon scaling curve (128+), adoption as the ladder's
  strongest profile, and MCTS-net-generated training data.
- 🟢 **Determinized search priced (2026-08-09, task #25) — the
  information cheat was worth ~1–1.5 points and nothing rested on it.**
  Coverage fix first: the cast planner's dry-runs now redeal hidden
  zones under `determinize` too (one turn-keyed redeal shared by all
  finalists of a decision; the sequence recursion does NOT re-redeal —
  it continues a line through cards already drawn). New `net-det1`/
  `net-det3` profiles. The asymmetric gates (mirrors are blind — both
  seats cheat identically): `det1` vs `gang` 49.3/48.0 (the peek buys
  the heuristic ~1.4 pts); **`net-det1` vs `net` 48.9/50.0 — the
  champion barely uses the peek**; honest champion 50.4/50.7 vs gang,
  52.2/52.2 vs atk-sim. All these cells face *still-cheating*
  opponents, so they lower-bound the honest bot's standing vs humans.
  Consequences: the program's ladder conclusions survive un-asterisked;
  determinized deeper search (MCTS-net) is well-founded; and the client
  default should flip to `determinize: 1` — the honest bot is ~equal
  and it stops reading the human's hand (recommended, not yet flipped:
  it changes shipped gameplay).
- 🔴 **Round 24 (2026-08-09) — capacity is null-to-negative even under
  the regime that works.** The fair retest round 12 couldn't run: 2×
  representation width (emb 64, obj_hidden 128) on the champion config,
  heuristic actors (training throughput unchanged). AUC 0.8075/0.7871
  (below control, s97 notably weak), pooled gates **50.2 % gang /
  52.0 % atk-sim vs the r20 control's 51.8/54.4** — the atk-sim delta
  is marginally significant *negative*. Caveat: hyperparameters
  (lr, cosine horizon, patience) were tuned on the small model and were
  not re-searched for the wide one; "capacity at champion
  hyperparameters" is the claim. Within that claim the small-model
  story is now properly settled: 64-wide/32-emb is right-sized for
  this data distribution, and the round-11 "widening cannot recover
  discarded information" lesson holds from the other side too — width
  adds fitting surface, not knowledge. Next lever by elimination:
  **search amplification** (net-evaluated deeper/determinized search —
  the evaluator is now the best component; multiply it).
- 🔴 **Deck_duel rematch (2026-08-09) — the distilled judge's top pick
  is WORSE than the old net's.** The round-16 loop's final judge
  (`nets_distill7/deck-distilled.safetensors`, vs-static 61.0 %,
  exploit gate ~40 %) picked its best of 512 builds from
  `decks/sealed_pool.txt`; against the simulation judge's pick it lost
  **38.1 % [36.6, 39.6] / 39.2 % [37.7, 40.7]** (2 000 antithetic pairs
  × seeds 11/12) — below the pre-distillation net pick's 43.9/44.2 on
  the same protocol. The pick traded the sim build's four bodies for
  reactive spells + an 18th source (`decks/sealed_wb_distill.txt`).
  Reading: the vs-static gate scores *ranking over the whole candidate
  set against a weak judge*; a top pick is an argmax under judge error
  — winner's curse — and distillation fixed the exploit gate without
  fixing top-of-ranking value. The deck net's honest role is unchanged
  and now precisely bounded: fast surrogate ranker, never the pick.
  The sim judge sleeves the deck.
- 🟡 **Round 23 (2026-08-09) — actor-side softmax action sampling:
  null at the first dose.** Infrastructure landed and stays (thread-
  local `set_action_sampling` over the three live scored pickers,
  `--sample-temp`/`--sample-turns`, gates/sims argmax by construction,
  golden traces unchanged): temp 120 through turn 6 on the champion
  config gated **51.7 % gang / 53.7 % atk-sim pooled vs the r20
  control's 51.8/54.4** — null, atk-sim trending slightly down.
  Saturation improved a touch (8.0–8.5 % vs ~10 %). Untried: hotter/
  longer sampling doses, and sampling paired with net-piloted
  generation (where the argmax fixed point is the net's own). Note the
  sampled runs' holdout AUCs are not comparable to argmax rounds — the
  validation games contain exploration moves.
- 🟢 **Round 22 (2026-08-09) — blend is dead weight; data scaling is
  flat at 250 k; the round-20 net is the committed champion.** Two
  follow-ups to round 20, plus the adoption:

  *22a blend gates* (no training): with the r20 nets, `net-blend300`
  pools 52.1 % gang / 53.9 % atk-sim — indistinguishable from plain
  replacement (51.8/54.4) — and the quieter `net-blend` is *worse*
  (51.4/52.9). The historical ordering (blend > replacement, quieter >
  louder) has fully inverted: every unit of `eval_material` mixed in now
  dilutes a better evaluator. The heuristic crutch era is over;
  replacement is the pilot.

  *22b longer horizon + more games* (400 k games, cosine 90 k, two
  seeds): AUC 0.8189/0.8059 (s43 is the champion-line record), pooled
  gates 52.2 % gang / 54.0 % atk-sim — **null vs round 20** at 1.6× the
  compute. The games curve has flattened at 250 k under this
  architecture and window.

  *Adoption:* `nets/champion.safetensors` = the round-20 seed-97 net
  (AUC 0.8090; replacement gates 52.2/51.2 gang, 55.1/53.9 atk-sim),
  committed, and `bot_ladder` now falls back to it when `CRAB_NET` is
  unset — `--a net` works out of the box; CRAB_NET still overrides.
- 🟢 **Rounds 19–21 (2026-08-09) — cosine decay adopted; Muon and a 1M
  window are nulls.** Three regime-side levers on the champion config
  (attn + 500 k window + lr 1e-4 + 250 k games + patience 12), each
  implemented, unit-tested, and two-seeded against the r17b arm-A
  control (AUC 0.8126/0.8069, pooled gates 51.4 % gang / 52.9 %
  atk-sim):

  | round | change | AUC (s43/s97) | pooled gang | pooled atk-sim | verdict |
  |---|---|---|---|---|---|
  | 19 | Muon (muon-lr 0.02, adamw 3e-4) | 0.8140/0.7968 | 50.0 % | 51.1 % | ❌ null-to-negative |
  | 20 | cosine lr →10 % floor over 60 k | 0.8070/0.8090 | 51.8 % | **54.4 %** | ✅ **adopted** |
  | 21 | window 1M (on r20) | 0.8077/0.8084 | 52.3 % | 54.1 % | ➖ null-leaning-positive |

  **Round 20 is the win: best atk-sim gates in the program** (all four
  cells 53.3–55.1 %, both training seeds improved independently), with
  AUC flat — a pilot gain, not a predictor gain; the decayed tail
  fine-tunes instead of thrashing. Muon details: `--muon` hybrid
  (Newton-Schulz on hidden matrices, AdamW for emb/heads/biases/norms;
  routing + spectral-flattening + learning tests) — the lr probes
  showed muon-lr flat across 10× while the AdamW side starved at 1e-4
  (0.789 → 0.804 at 3e-4), and the full runs still landed below
  control with worse saturation (11.3/8.4 %). Window 1M: gang cells
  were the most consistent ever (all ≥51.7 %) but +0.5 pooled is
  inside noise — not adopted; harmless if RAM permits. **Champion
  config after this sweep: `--attn --window 500000 --lr 1e-4
  --lr-cosine 60000 --relabel-mode new --stop-after-stale 12`,
  250 k games** (`nets_r20_*`, pooled 51.8/54.4).
- 🟢 **Rounds 18 + 17b (2026-08-09) — the regime did it, not the
  blocks; self-play labels don't stack.** The two follow-ups to round
  17's sweep, both two-seeded:

  **17b attribution ablation.** Arm A (old `--attn` single-attention
  architecture under the NEW regime — 500 k window, lr 1e-4, 250 k
  games, patience 12): **all eight gates ≥ 50.7 %**, pooled **51.4 %
  vs gang / 52.9 % vs atk-sim**, AUC 0.8126/0.8069 — matches or beats
  round 17's blocks (50.8/52.5, AUC 0.8049/0.8025). Arm B (`--blocks 2`
  under the OLD regime — 250 k window, lr 1e-3, 90 k games, patience
  5): pooled 49.2 % / 51.1 %, AUC 0.7847/0.7776 — the historical
  pattern. **Verdict: the optimization regime is the entire effect; the
  transformer blocks add nothing measurable** (echoes round 11's
  "the ceiling was overfitting" — more data at lower lr with a patient
  stop was the binding constraint all along). By parsimony the champion
  config is `--attn` + new regime: simpler, cheaper for actors, and the
  best AUC on record for its class. Widening/deepening stays closed
  unless a capacity signal appears under the new regime.

  **Round 18 self-play promotion (r17 nets as pilots, own seed each,
  r17 regime).** Pooled gates **49.5 % vs gang / 51.5 % vs atk-sim** —
  within noise of round 17, trending a point down. The round-14
  "no compounding" result replicates at the new capability level;
  self-play labeling is closed as a stacking mechanism (two levels, two
  nulls). The seed-97 run posted **AUC 0.8204, the program record**, on
  identical gates — the predictor/pilot dissociation again (caveat: its
  holdout is its own pilot's distribution). Also the first production
  run of the batched eval: **95.7 games/s** net-piloted (vs 50.7 for
  the CPU-eval seed), 231 k games in 40 min, 0 stalls.
- 🟢 **Batched actor inference (2026-08-08) — 2.2× net-piloted
  generation.** User-designed game-pool architecture: hundreds of game
  threads block inside `NetEvaluator::eval` (a new engine seam —
  `net_eval` slots now hold `Arc<dyn NetEvaluator>`, `PlayNet` unchanged
  as the local impl); a collator (`BatchEvalServer`, `selfplay_train
  --gpu-eval --eval-batch N --eval-flush-us N`) batches their states and
  scores each batch in one candle forward on the GPU. Thread-per-game
  with blocking evals, not resumable searches — the OS scheduler does the
  game multiplexing, and the search code kept its shape. An 8-thread
  parity test holds the collator to the engine forward at 1e-4.
  Measured (3 000 net-piloted games, r17-s43 pilot, 2 blocks):
  **112.0 games/s (512 threads, batch 256, flush 200 µs) vs 51.5
  (22-thread CPU eval)** with the learner parked. Two findings around
  it: (1) collator knobs are flat (26.8–27.8 games/s across
  256–768 threads, flush 100–1000 µs) when the learner is active,
  because (2) **a training learner costs the actors ~4× in either arm**
  (batched 112→27.8, CPU 51.5→23.6) — GPU kernel contention plus the
  learner's CPU-side packing. This retro-explains round 18's 50.7
  games/s average (slow while the learner trained, fast after its early
  stop) and makes learner/actor scheduling the next infra lever if
  net-piloted generation stays the bottleneck. Strategic point: batch
  throughput is nearly flat in model size, so this is what makes
  wider/deeper nets affordable for actors at all.
- 🟢 **Round 17 (2026-08-08) — transformer blocks + longer/lower-lr
  training: first sweep of the replacement gates.** Proper pre-LN
  transformer blocks (`tblocks.*`: `x += attn(ln1(x));
  x += ffn2(relu(ffn1(ln2(x))))`, 4 heads, 2× FFN, group tag into the
  stream at stack entry) landed as a third tensor-presence-selected
  architecture with a 1e-4 parity test, and trained under a changed
  regime: **2 blocks, 500 k window (2×), lr 1e-4 (10×↓), 250 k games
  (~2.8×), stale patience 12**. Two training seeds; learner on the 4090
  (~27 steps/s, actors 123–137 games/s, 0 stalls, ~30–34 min/seed).
  Holdout AUC 0.8049 (s43) / 0.8025 (s97) — both above every prior run
  (r12 control 0.7973), replicated. The gates are the result:

  | replacement gate (paired, 1 200 games) | s43 net | s97 net |
  |---|---|---|
  | vs gang, ladder seed 43 | 51.0 % [48.2, 53.8] | 50.2 % [47.4, 53.1] |
  | vs gang, ladder seed 97 | 50.8 % [48.0, 53.7] | 51.1 % [48.3, 53.9] |
  | vs atk-sim, ladder seed 43 | 53.5 % [50.7, 56.3] | 52.2 % [49.3, 55.0] |
  | vs atk-sim, ladder seed 97 | 51.9 % [49.1, 54.7] | 52.4 % [49.6, 55.2] |

  **All eight point estimates ≥ 50 % — the first time the net as
  replacement pilot has swept both opponents on both training seeds.**
  Pooled: 52.5 % vs atk-sim (4 800 games, clearly above parity), 50.8 %
  vs gang (parity-to-slightly-above; every prior round lost this gate at
  47–49 %). Caveats: blocks, window, lr, and run length changed
  *together* per the round's design, so attribution among them is open —
  a `--blocks 2` run at the old regime (or `--attn` at the new one)
  would separate architecture from optimization; and vs-gang is parity,
  not dominance. Calibration saturation 9.2 %/7.5 % outside
  [0.05, 0.95], in line with prior nets. Next: promote a round-17 net as
  the self-play pilot (round-14 loop, gen 1 was the only prior
  above-50), and the attribution ablation if the levers matter for the
  next scale-up.
- 🟡 **Round 16 — sim-judge distillation closes the exploit, two
  iterations in.** The fix round 15 demanded: retrain the deck net on
  *gauntlet win rates* (240 games vs a fixed 20-deck field per label)
  over a deck mix that covers search-visited space — builder picks,
  best-of-32 picks, 3/8/15-swap mutants, and climb trajectories under
  the current judge (`--distill-gen` / `--distill-train`,
  `deck_labels.bin`, `DECK_SHARD` format). DAgger-shaped: each iteration
  labels the previous judge's own climb endpoints.

  | climb-vs-pick gate (the exploit test) | result |
  |---|---|
  | original net (round 15) | 11.6 % / 14.3 % |
  | distilled, iteration 1 (400 labels, holdout pair-order 93 %) | 30.0 % |
  | distilled, iteration 2 (+200 labels under iter-1 judge) | 34.5 % [33.2, 35.9] |

  The within-distribution gate holds at 58.1 % / 57.0 % vs static — no
  regression — and the label spread (0.00–0.76 win rate) is what gave
  the judge its missing "bad deck" gradient. Not converged: the climb is
  still net-positive-scored and real-negative, but each ~10-minute
  iteration buys ground and the loop's stopping rule is explicit — stop
  when climbed-vs-pick stops losing. **Iterations 3–7 (2026-08-08):
  39.0 → 42.3 → 39.3 → 39.1 → 43.0 % — the curve plateaus around 40 %**
  at the 200-labels-per-iteration budget: the catastrophic exploit is
  patched (12 % → ~40 %) but the climb still finds mild off-distribution
  optimism, and marginal iterations stopped buying ground. The final
  judge's vs-static gate is the best yet: **61.0 % [59.6, 62.4]**. Open
  ends, in order: bigger label batches and rotated gauntlet fields per
  iteration (the plateau may be a label-budget ceiling, not a method
  ceiling); a trust region on the climb (≤3 swaps) which at ~40 %
  exploit-severity is likely already net-positive; and the deck_duel
  rematch of the final judge's pick against the simulation pick on
  decks/sealed_pool.txt. Also this round: the three builder
  gates run pools in parallel (~12× faster; statistically equivalent,
  not bit-identical — game jitter is thread-RNG by design).
- 🔴 **Round 15 — hill-climbing the deck net is adversarial, not
  optimizing.** `hill_climb_build_by` (greedy single-spell swaps from the
  net's best-of-32 pick, same judge) gated against the pick it started
  from: the climbed builds won **11.6 % [10.7, 12.5] and 14.3 %
  [13.4, 15.4]** of 4 800 games per seed — catastrophically worse — while
  the net's own score of them rose from ~0.70 to ~0.95 across ~20 of 23
  spell slots changed. Textbook off-distribution exploitation: the net
  was trained to rank *noisy-greedy builder outputs*, and unconstrained
  search maximizes its errors, not its knowledge. Best-of-32 works
  precisely because all candidates come from the distribution the judge
  is calibrated on. This also sharpens the deck-duel reading: best-of-512
  is a mild dose of the same tail-walking. Rules of engagement from here:
  the deck net is a **within-distribution surrogate**, never an
  objective; any search under it needs either a tight trust region
  (≤2–3 swaps from a builder-generated start) or a judge trained on
  search-visited builds (sim-judge distillation with climb states in the
  training set). Both are open; the unconstrained form is closed.
- 🟡 **Round 14 — the self-play loop runs end to end; the gains don't
  compound.** The label self-consistency candidate got its test: train a
  fresh net on games piloted *by the net* (`--use-best`), gate the
  result, promote, repeat. Replacement-pilot gates, 1 200 paired
  sealed-mirror games per cell:

  | vs `atk-sim` | seed 43 | seed 97 |
  |---|---|---|
  | control (heuristic-labelled, r12) | 47.6 % | 48.5 % |
  | gen 1 (labels from r12-net play) | **51.4 % [49.5, 53.3]** | **50.4 % [48.6, 52.2]** |
  | gen 2 (labels from gen-1 play) | 48.7 % [46.7, 50.6] | 49.8 % [48.0, 51.6] |

  Generation 1 produced the first above-50 point estimates in fourteen
  rounds — +3.8/+1.9 over control, exactly the direction self-consistency
  predicts. Generation 2 gave it back. So the loop does not compound at
  this scale, and the hypothesis in its strong form (each generation's
  labels make the next generation stronger) is not supported. What
  remains defensible: one generation of training on net-piloted games is
  worth roughly the historical deficit — the gen-1 net is the first
  replacement pilot at genuine parity with the heuristic search — but at
  ±1.9 pts per cell against a ~2-pt effect, distinguishing "small real
  one-off gain" from "the good half of noise" needs bigger gates than
  the effect justifies. Two structural notes for whoever reopens this:
  the loop promotes unconditionally (a gatekeeper that only promotes a
  candidate beating the incumbent is the standard refinement), and
  net-piloted generation runs at 70 games/s — the full
  generate/train/gate cycle is ~10 minutes, so a many-generation run is
  affordable if a reason to believe in it appears.
- 🔴 **Round 13 — both survivors fall, and the paradox is now fully
  unexplained.** Two measurements, two seeds each.

  **The sim-leaf mismatch hypothesis is REFUTED.** `--calibrate-leaves`
  (via `server::leaf_capture`, hooks at all four search leaf sites)
  scores net and heuristic on the *simulated* positions the searches
  actually rank, labelled by the real game's winner — the direct test of
  explanation 3, the last one standing. The edge does not shrink
  off-distribution; it holds or grows:

  | net − heur AUC | snapshots | sim leaves |
  |---|---|---|
  | seed 43 | +0.0202 | +0.0211 |
  | seed 97 | +0.0452 | +0.0519 |

  (~5 600 leaves and ~30 000 snapshots per seed from the same 300 games;
  the net's absolute AUC on leaves is 0.84–0.85, *better* than on
  snapshots.) Every mechanistic explanation proposed for "strictly better
  predictor, strictly worse pilot" has now been tested and refuted:
  local discrimination (net is better), manufactured noise (quantisation
  moved nothing), memorised checkpoints (~4 pts, not the gap),
  saturation (collapsed 4×, still loses), late-game-carried AUC
  (inverted), and distribution mismatch (this entry). What remains is
  not a measurement artifact but something structural — the leading
  candidate being label self-consistency: both evaluators are judged at
  predicting outcomes of games *played by heuristic-maximising pilots*,
  a fixed point the heuristic is definitionally consistent with and the
  net can only approximate from outside. If that is the mechanism, no
  calibration can see it, and the test is training on net-piloted games
  (`--use-best` self-play) so the net's labels come from its own play.

  **The ply-scheduled blend is a null.** The one design
  three rounds of stratified calibration pointed at: the net's predictive
  edge peaks at ply 8–11 and vanishes by ply 32+, so `netb-ply`
  (`net_eval_blend_ply`) scales the blend-300 bias by turn — full through
  turn 5, linear to zero at turn 12 — spending the net's voice only where
  it measurably knows more. Gated 1 200 paired sealed-mirror games per
  cell, two seeds: **47.9 % [46.3, 49.6] / 49.1 % [47.6, 50.6] vs `gang`**
  and **49.0 % [47.5, 50.5] / 49.4 % [48.0, 50.8] vs constant
  `net-blend300`** — the taper is at best neutral against the constant
  blend it modifies, and the pair loses to the default outright on one
  seed. A predictive edge concentrated in the contested phase still does
  not convert to wins through a value-bias blend; whatever the bias tilts
  in the opening is not the thing the search needed help with. The
  profile stays as a measured control (`netb-ply`), not a live candidate.
- 🟡 **Round 12 — the fast loop is real; the quality levers were not.**
  Two halves, one replicated, one refuted by its own replication.

  **The training loop got 3–6× faster, and the speedup replicated.**
  Three changes (`--stop-after-stale N`: stop generation once the holdout
  AUC goes N checkpoints without a new best; `--relabel-mode new`:
  λ-relabel only rows pushed since the last pass, instead of the whole
  250 k window; a learner wall-clock decomposition in `stats.jsonl`).
  Measured against round 11's `ab_full` (90 k games, 1 539 s, learner at
  1.56× of its 6× reuse cap because 66 M relabel forward-rows dwarfed
  13.5 M trained): complete measured runs now take 417–712 s, relabel
  drops to 6–7 % of learner time — and generation jumped 58.5 → 81–85
  games/s, because the full-window relabel's CPU-side batch packing had
  been stealing actor cores all along. Quality is no worse: the control's
  calibration AUC is 0.7835 (seed 43) / 0.7973 (seed 97) against round
  11's 0.7798. An experiment cycle is now ~7 minutes, seeds included.

  **Representation, aux heads, and capacity: all null at this run
  length.** One change per run, seed 43 then seed 97, scored by
  `--calibrate 500` on `best.safetensors`:

  | calib AUC | control (`--ablate rel`) | +relations/stack | +aux head | +2× width |
  |---|---|---|---|---|
  | seed 43 | 0.7835 | 0.7830 | 0.7784 | 0.7834 |
  | seed 97 | **0.7973** | 0.7717 | — | 0.7686 |

  Every seed-43 signal — the relation block's early-ply gains, the wide
  net's saturation collapse to 1.1 % — reversed or vanished on seed 97,
  where the *control* was the best run of the round. The load-bearing
  observation: identical config across seeds moves calibration AUC by
  ~0.014, which is as large as every treatment effect measured. **At
  this run length, single-seed calibration deltas below ~0.015 AUC are
  unreadable — treatments need multi-seed means, which the fast loop now
  makes affordable (~7 min/seed).** The v5 format itself stays: it is an
  information superset with an `--ablate rel` control, the relation
  features cost nothing measurable at encode time, and a Pacified
  creature no longer encodes identically to a free one — but no quality
  claim attaches to it yet.

  Infrastructure that landed: encoder v5 (relation flags, special
  counters, stack zone groups; `OBJ_FEATS` 37, `NUM_GROUPS` 8,
  `SHARD_VERSION` 5), the `--aux` short-horizon head (next-snapshot
  life/power/creature deltas + opp hand, labelled from the trajectory),
  width flags (`--emb-dim/--obj-hidden/--h1/--h2` — the engine reads
  shapes, so capacity is a flag), and `[profile.release-fast]` for
  iteration builds. Old checkpoints are shape-incompatible with v5
  binaries and fail loudly at load.
- 🟡 **Round 11 — what the net was never told.** Ten rounds varied the
  model, the targets and the data volume; none of them varied *what is in
  the input*. Four changes, one shard-format bump (`SHARD_VERSION` 4):

  1. **The seat's own library is encoded** (`G_LIB_SELF`, a sixth zone
     group) as a multiset deduplicated by card name, each entry carrying
     its remaining count. Before this the library was a single scalar,
     `library.len() / 40`: "22 cards left, three of them removal and one a
     bomb" and "22 lands" encoded identically — though a seat's own
     decklist is information it plainly has. Entries are emitted in
     vocabulary-index order so the shuffle cannot leak, whatever pooling
     or attention does downstream (`library_order_does_not_reach_the_encoding`).
     It is also the one zone where bag-of-cards is unambiguously the right
     prior, which is the same argument that makes the deck net work.
  2. **Castability** (`OBJ_FEATS` 20 → 28, `GLOBAL_FEATS` 24 → 36).
     Coloured pips on every object; castable-now and
     castable-after-one-more-land flags on hand cards; untapped mana by
     colour as globals for *both* seats. `cmc / 8` said a card cost four
     and could not say the four was `{2}{G}{G}` against three Forests —
     nor that the opponent is holding two untapped blue, which is the
     shape of every instant-speed decision. Affordability is Hall's
     condition over the 32 colour subsets against
     `GameState::untapped_mana_colors`: exact for the one-mana-per-source
     model it assumes, and explicitly a feature rather than a legality
     check (multi-mana sources, cost reduction and `{X}` fall outside it).
  3. **Embedding transfer** (`selfplay_train --seed-emb DECK.safetensors`).
     The play net's card embeddings start from a trained *deck* net's
     instead of from noise. Nothing is frozen — the claim is only that it
     is a better starting point, and the control that tests it is the same
     run without the flag. The deck net is the only learned component that
     has ever cleared the house bar, and it learns what a card is worth
     from a signal the play net never receives: one label per decklist,
     tens of thousands of decklists, no board state in the way.
  4. **Ply-stratified calibration** — `--calibrate` now breaks its
     net-vs-heuristic comparison out by position-in-game. See explanation
     4 below; this is the instrument for it.

  Every trained checkpoint was already stale before these landed: the
  upstream SOS additions moved the vocabulary 153 → 164, which invalidates
  embedding tables by design.

  **Results (2 × 90 k games, λ 0.7, attention, seed 43, paired):**

  - **The runs overfit hard, and the checkpoint being scored was the worst
    one.** Held-out AUC peaks at step 4–6 k (0.740 control, 0.759 seeded)
    and falls to 0.675 by step 53 k while the training win-loss goes to
    0.0011. `latest.safetensors` is whatever the run ended on, so *every
    gate and calibration in this program so far was scored on a memorised
    net.* Fixed: the learner now also publishes `best.safetensors`, keyed
    on held-out AUC.
  - **Embedding transfer helps where it can be seen.** Seeded leads the
    control at 10 of the first 12 checkpoints (up to +0.046 AUC at step
    16 k), and peaks +0.019 higher. On the *final* checkpoints the
    ordering reverses (0.7009 vs 0.7071) — but that comparison is between
    two overfit nets and measures which memorised differently, not which
    learned more. One seed pair; not adopted, not refuted.
  - Cost was not the problem: 58–69 games/s against the prior 44–45,
    despite roughly twice the objects per state.

  **Ablation (`--ablate lib,cast`, `.ladder/run_ablate.sh`) — four matched
  90 k-game runs, each scored on its own `best.safetensors` over 500 fresh
  games. `neither` is the old encoder on the new vocabulary, which is the
  control the vocab change destroyed.**

  | arm | net AUC | log-loss | Brier | heur AUC | outside [.05,.95] |
  |---|---|---|---|---|---|
  | **full** (lib + cast) | 0.7798 | **0.5575** | **0.1902** | 0.7377 | **3.3 %** |
  | `nolib` (cast only) | **0.7809** | 0.5720 | 0.1947 | 0.7329 | 11.6 % |
  | `nocast` (lib only) | 0.7748 | 0.5680 | 0.1942 | 0.7341 | 4.8 % |
  | `neither` (old encoder) | 0.7599 | 0.6033 | 0.2058 | 0.7404 | 12.8 % |

  1. **Both blocks earn their place: +0.020 AUC, −0.046 log-loss, −0.0156
     Brier over the old encoder.** Keep `full`.
  2. **The library group buys calibration, not ranking.** Its AUC effect is
     nil (`nolib` is +0.001, inside noise), but it collapses saturation
     **12.8 % → 3.3 %** and takes log-loss with it. That matters more than
     the AUC here: a flat, saturated output band is the *mechanism* by
     which a better predictor was made a worse player, so this is the
     first change to attack that mechanism directly.
  3. **Castability buys ranking**, consistently in both conditions:
     `full − nocast` = +0.005 AUC, `nolib − neither` = +0.021.
  4. **The earlier "the new encoder regressed to 0.707" reading was an
     artefact of scoring `latest`.** Same config, same seed, same games:
     `latest` 0.7071 / 0.792, `best` 0.7798 / 0.558. **Checkpoint
     selection was worth +0.073 AUC — more than every feature in this
     round combined.**

- 🔴 **Play net as an evaluator: documented dead end.** Ten gate rounds
  across every lever available, and it has never won. Recorded here so
  the next person does not re-derive it.

  The strange part is that it is now the *better predictor* and still the
  worse player. On identical fresh positions the attention net scores AUC
  0.798 / log-loss 0.551 against `eval_material`'s 0.760 / 0.574, and it
  replicates on a second seed (0.761 vs 0.747). Then:

  | profile | win rate vs `gang` |
  |---|---|
  | `net` (replacement) | 44.8 % [43.7, 45.9] |
  | `net-blend` | 48.8 % [47.8, 49.8] |
  | `net-q10` / `net-q20` | 44.4 % / 44.4 % |
  | `netb-q10` / `netb-q20` | 48.0 % / 48.9 % |

  **Re-gated on a clean checkpoint (round 11) — the dead end survives it.**
  Every number in the table above piloted `latest.safetensors`, which
  round 11 showed is a memorised checkpoint; that made the closure itself
  suspect. Rerun with `nets_ab_full/best.safetensors` (peak-holdout-AUC
  selection, 0.7798 AUC, 3.3 % saturated), 1 200 paired sealed-mirror
  games per cell, two seeds:

  | profile | vs `gang` s43 | vs `gang` s97 | vs `atk-sim` s43 | vs `atk-sim` s97 |
  |---|---|---|---|---|
  | `net` (replacement) | 48.1 % [46.0, 50.2] | 48.8 % [46.7, 51.0] | 47.6 % [45.5, 49.7] | 48.5 % [46.5, 50.5] |
  | `net-blend` | 47.8 % [45.7, 49.8] | 49.3 % [47.4, 51.3] | 50.7 % [48.8, 52.5] | 50.2 % [48.5, 52.0] |

  Two things at once: the contamination was *material* — the clean
  checkpoint recovers ~4 points of the replacement's deficit (44.8 →
  48.1/48.8 vs `gang`) — and it was *not the cause*: no cell clears 50 %.
  The saturation account also falls with it: saturation dropped 12.8 % →
  3.3 % between the two checkpoints and the replacement still loses, so a
  flat output landscape was not what was losing the gates either.
  Explanation 3 below (sim-leaf distribution mismatch) is now the only
  proposed cause left standing, and the ply table further down still
  points at a phase-dependent evaluator as the one untried design.

  **Three explanations proposed, two tested, both refuted:**

  1. *"AUC is global, the search needs local discrimination, so the net
     must be worse locally."* `--pairwise` says no — on adjacent same-game
     snapshots the net orders 54.3 % of separated pairs correctly against
     the heuristic's 51.7 %. It is slightly **better** locally.
  2. *"The net manufactures differences: it separates 100 % of adjacent
     pairs where `eval_material` ties on 46.9 %, so an argmax search
     follows its noise."* Quantising the output onto a 0.1 / 0.05 grid
     makes it tie exactly like the heuristic — and moves the win rate by
     less than a point in either direction. Refuted.
  3. *"Distribution mismatch: the search evaluates simulated leaves the
     net is neither trained on nor measured at."* **REFUTED, round 13**
     — `--calibrate-leaves` captured the leaves the searches rank and
     the net's edge held or grew there on both seeds (+0.021 vs +0.020
     and +0.052 vs +0.045 net-minus-heuristic AUC, leaves vs snapshots).
     The net predicts *better* on the search's own distribution.
  4. **REFUTED, and inverted — the most useful thing round 11 found.**
     The proposal was: AUC pools every snapshot, late positions are
     already decided and numerous, so a net that is better late and worse
     early would post a better aggregate and play worse — winning the
     pooled comparison on exactly the positions where being right is free.
     `--calibrate` now prints the breakdown by ply. The data says the
     opposite. Net minus heuristic AUC, round-11 `full` on
     `best.safetensors`:

     | ply | n | net AUC | heur | delta |
     |---|---|---|---|---|
     | 0–3 | 4000 | 0.6404 | 0.5832 | +0.0572 |
     | 4–7 | 4000 | 0.6640 | 0.5841 | +0.0798 |
     | 8–11 | 4000 | 0.6749 | 0.5785 | **+0.0964** |
     | 12–19 | 8000 | 0.6947 | 0.6055 | +0.0891 |
     | 20–31 | 11956 | 0.7887 | 0.7362 | +0.0525 |
     | 32+ | 19688 | 0.8565 | 0.8404 | +0.0161 |

     The margin **peaks in the contested early-mid game and decays to
     nearly nothing by ply 32+**: both evaluations converge once the board
     is developed enough that counting settles it. Since 61 % of snapshots
     are ply 20+, the pooled figure is dominated by the phase where the
     net adds least, and therefore **understates** it where the search's
     choices still matter.

     *Careful with the checkpoint here.* On `latest` (i.e. memorised) the
     same config reads +0.038/+0.051/+0.039/+0.019 then **−0.044/−0.041**
     — the net apparently *losing* late. That version of this finding was
     an artefact, and the old-encoder `neither` arm still shows it (−0.011
     at ply 32+), so it is what overfitting and a thin input look like, not
     a property of value nets. Score `best.safetensors`.

     Read against explanation 3, this still argues for a
     **phase-dependent** evaluator — the net's marginal value over the
     heuristic is concentrated before ply 20 — rather than the
     replacement/blend pair that has been gated eight times. It is the
     first concrete design the diagnostics have pointed at rather than
     away from.

     Base rates are exactly 0.5 in every stratum — both seats are
     snapshotted at the same instants and carry the same `ply` — so the
     buckets are directly comparable to each other.

  Levers already exhausted: data volume, window reuse, capacity (round 4),
  snapshot coverage, target shape (MC → TD(λ)), architecture (pooling →
  attention), output shaping (quantisation), and checkpoint selection
  (`best` over `latest` — worth ~4 points, not the gap). Making the net a
  strictly better predictor did not make it a better player at any point.

  **Where the evidence points instead:** the *deck* net, which clears the
  house bar (61.7 %, 60.7 %) and is under-exploited. A decklist genuinely
  is an unordered set, so bag-of-cards is the right prior; a board state
  is a set of matchups, so it is the wrong one. Same architecture,
  opposite verdicts — see [`selfplay_train --use-deck-best`] and
  `CRAB_DECKNET=… recommend_pool`.
- 🟢 **Value net finally beats the heuristic as a predictor** — and the
  reason six gate rounds failed was **overfitting, not architecture**.

  `selfplay_train --calibrate N` scores the net and `eval_material` as
  *predictors of the winner* on identical fresh positions (log-loss /
  Brier / AUC, plus an output histogram). It answered in minutes what
  thousands of gate games never did:

  | | pooled λ0.7 3.7M rows | pooled λ0.7 9.1M rows | **attention** 9.1M rows | `eval_material` |
  |---|---|---|---|---|
  | AUC | 0.7369 | 0.7805 | **0.7978** | ~0.753–0.761 |
  | log-loss | 0.7473 | 0.5912 | **0.5505** | ~0.571–0.574 |
  | Brier | 0.2384 | 0.2007 | **0.1859** | ~0.196–0.197 |
  | outside [.05,.95] | — | 16.1 % | **9.8 %** | — |

  Decomposed: **data volume + lower window reuse is worth +0.044 AUC**
  (2.5× more fresh games at 1.68× reuse instead of 4.16×), and
  **attention adds +0.017 on top**. Overfitting was the dominant effect
  and the architecture the smaller half — the reverse of the working
  hypothesis.

  This retro-invalidates the earlier gates: all six trained a ~481 k-param
  net on a memorised 250 k window at 4.2× reuse, so the 42–45 %
  replacement results measured an overfit net, and round 4's "capacity is
  the bottleneck" conclusion came from a run that could not have shown a
  capacity effect. **Training MSE is not progress here** — 0.017 at λ=1
  was memorisation, and out-of-sample log-loss was *worse than predicting
  0.5 every time* (1.1210 vs 0.6933).

  Two failures, separately fixed. *Calibration*: MSE on hard 0/1 targets
  rewards large logits, pinning 70 % of positions in the extreme bins and
  handing the search a flat landscape where every candidate line scores
  the same — a better ranker made into a worse player by the shape of its
  output. Soft TD(λ) targets plus more data cut that to 9.8 %.
  *Knowledge*: fixed by data volume first, attention second.

  Caveats before anyone invests: single seed (replication running), and
  AUC is not win rate — better prediction still has to survive the ladder.
- 🟡 **Value-net rework** — three changes, none yet gate-measured:
  bootstrapped **λ-returns** (`SampleWindow::relabel_lambda`, shard v3
  carries trajectory + ply; λ = 1 reproduces the historical Monte Carlo
  target exactly, so every prior gate round stays reachable), because
  labelling a turn-2 state with the winner of a twenty-turn game is
  mostly labelling noise; **opening-move exploration** in
  `play_recorded_game`, because both seats played the same deterministic
  policy and the net only ever saw the band of positions that policy
  reaches; and `--calibrate`, which scores the net and `eval_material` as
  *predictors* (log-loss / Brier / AUC, plus an output histogram) on
  identical positions. Four gate rounds answered "is the net-piloted bot
  stronger" expensively without ever answering "does the net know more
  than the heuristic does" — and those have different fixes. A saturated
  sigmoid would make a better predictor into a worse player by handing
  the search a flat landscape, which the histogram is there to catch.
- 🟡 **Build net has a consumer** (`selfplay_train --use-deck-best`). The
  deck net cleared the house bar twice (61.7 %, 60.7 %) and nothing read
  the result back: every training game was still played with heuristic
  builds. Actors can now judge best-of-32 candidates with it. **Unusable
  until a deck net is retrained**, and the reason is worth keeping: the
  embedding index used to be a card's position in the *sorted SOS pool*, so
  the eleven cards added since those nets were trained shifted every later
  row and retired all seven of them. Frozen at the fifty-fourth pass
  (`server::vocab_snapshot`) so it cannot recur, but a net from before the
  freeze cannot be recovered — nothing can say which card its rows meant.
  Judged builds also became affordable at the fifty-third and fifty-fourth
  passes (1.2 -> 83.2 games/s, and deck construction -68.8 % on top), so the
  retrain is the only thing left in the way.
- 🟡 **Sealed builder repaired** (`SimConfig::builder_v2`, the previous
  builder kept as the control) — three defects found together while
  investigating why a pool's bomb never appeared in a build: the card
  scorer had **no body, keyword or ability terms at all** (it ranked a
  {3}{U}{U} 5/5 flier with ward 2 *below* a vanilla {U}{U} two-drop),
  splash candidates weren't pip-limited (so a double-pip bomb got
  "splashed" off three sources), and basics were split by linear pip
  demand (so double costs were under-served). Now: `draft::card_quality`
  (body, evasion/deathtouch/lifelink/ward, and a `prepare_spell` bonus —
  a preparation card is two cards in one slot), single-pip splashes, and
  squared pip demand in the mana split. **Adopted**: 56.9 %
  [54.1, 59.7] and 58.5 % [55.7, 61.3] on independent seeds over 1 200
  head-to-head games each vs the builder it replaces, same pools and
  pilots (`selfplay_train --gate-builder-v2`).
- 🟢 **Paired ladder sampling** (`bot_ladder --paired`, the default;
  `--unpaired` is the control). Each shuffle is played twice with the
  seats swapped, so deal luck *cancels within the pair* instead of being
  averaged away across thousands of games. Under a true null 2 032 of
  2 400 sealed pairs split — a direct measurement that only ~13 % of this
  ladder's games were ever decided by anything a profile could influence.
  Realized within-pair correlation −0.63 … −0.74, so 14 400 paired games
  carry the precision of ~35 000–40 000 unpaired ones; the efficiency is
  measured and printed, not assumed. Also seeds the bot's tie-break
  jitter (`bot::set_jitter_seed`) — `--seed` never made a run
  reproducible before, and under a null that jitter was the only thing
  that could break a pair (rho −0.694 → −0.735). The residual is
  engine-level randomness inside card effects.

  Re-measured at ~4× resolution against the current default, 14 400
  games each (seed 43): `landseq2` 50.4 % [49.9, 50.9], `mull2` 49.8 %
  [49.3, 50.3], `look1` 50.4 % [49.9, 50.9] — three nulls **confirmed**
  rather than overturned, which is the useful outcome: those rejections
  were correct, not underpowered. `race2` 49.3 % [48.8, 49.9] is the one
  reversal, mildly *harmful* where the unpaired run read 50.2 %.
  `look2` (two plies of sequence lookahead) read 50.6 % [50.1, 51.1] on
  seed 43 and **did not replicate**: 50.1 % [49.6, 50.7] on seed 97,
  pooling to 50.4 % [50.0, 50.7] over 28 800 games. Not adopted. Note
  what the paired ladder bought even here — the first seed's edge was
  identified as unreplicated at 14 400 games rather than 60 000.
- 🟡 **Castability-aware mana payment** (`Player::smart_tap` /
  `GameState::source_redundancy`, `EvalWeights::legacy_tap` as the
  control) — auto-tap paid generic pips by activation-cost rank with
  *battlefield order* as the tiebreak, so casting `{2}{B}` off 8 Swamp /
  6 Forest / 3 Island would tap an Island and strand the blue cards the
  splash exists to cast. Generic pips now spend the most replaceable
  source (a Swamp with 7 backups before an Island with 2) and coloured
  pips the narrowest one (a basic before a dual). It never changes
  whether the *current* cost can be paid, only which of several
  interchangeable sources pays it.

  **Measured null.** 50.9 % [50.4, 51.4] on seed 43 did *not* replicate:
  49.7 % [49.2, 50.3] on seed 97, pooling to 50.3 % [49.95, 50.68] over
  28 800 paired games. The fifth "obvious" improvement in this series to
  evaporate on replication.

  The field is not the excuse. The natural defence — "generated sealed
  builds don't run thin splashes, so the case never comes up" — was
  checked and is false: 3 of 12 decks on seed 43 and 4 of 12 on seed 97
  run a colour on ≤4 sources. The failure mode is present roughly a
  third of the time and still doesn't move the win rate.

  **Off by default** (`smarttap` opts in). It was briefly left on for
  the reasoning — the change cannot make a cost unpayable, the order it
  replaces was an accident of `battlefield` iteration rather than a
  decision, and the client's human-facing auto-tap is the case that
  motivated it — and then turned off to match how every other null in
  this tier was handled. The code and the profile stay so it can be
  re-measured, ideally on a field built to stress thin splashes.

  It also carried a **quadratic regression**: the selection called
  `effective_mana_abilities` per candidate per colour *inside the
  per-pip loop*, invisible in a two-player 40-card game and fatal in
  4-player Commander (`bot_vs_bot_commander_demo_terminates` went from
  seconds to past its 600 s timeout). Fixed by building the source
  table once per auto-tap — 600 s → 0.78 s. Worth remembering as the
  cost side of shipping a null on reasoning.

  The flag exists purely for measurement: the behaviour lives in the
  engine, so without a per-player switch both seats of a mirror would
  get it and the ladder would be structurally unable to show anything —
  the same blindness as the point below.
- 🟡 **Determinized combat search** (`EvalWeights::determinize`,
  `det1`/`det3`) — `simulate_attack_outcome` and `simulate_block_outcome`
  clone the true `GameState`, so the rollout opponent casts the cards
  they are actually holding and both seats draw the real top of library.
  The bot has been searching with perfect information. Redealing the
  hidden zones first costs **48.9 % [48.4, 49.4]** at one redeal and
  **49.4 % [48.9, 49.9]** averaged over three.

  Read that as the price of honesty, not a verdict on the idea. Both
  arms are mirror bots and the *control cheats*; taking information away
  from one side and not the other is expected to cost win rate. The
  mirror ladder cannot measure this fairly — it never could, which is
  why nothing before now had caught it. Against a human in the client
  the cheating is indefensible whatever the number says, so the open
  question is which default the client ships, not whether the search
  should be able to read a hand.
- 🟡 **Land-drop sequencing** (`landseq` / `EvalWeights::land_urgency`) —
  missing colors weighted by how cheap the cards demanding them are, and
  a per-land check for whether *that* land turns on a cast this turn (so
  a tapland is nearly free with no play and expensive otherwise).
  **Measured and not adopted**: 50.3 % [49.6, 51.0] over 19 200 sealed
  games. Two methodology notes worth more than the result: measured on
  `--decks both` first it read 49.4 % and *could not have read anything
  else* (those archetypes play basics, so tapland timing never fires),
  and the sealed +1.4 at 4 800 games collapsed to +0.3 at 19 200 — the
  third such evaporation after `blk` and `atk-race`.
- 🟡 **Better sequencing** (hold-up, when to cast) — reactive
  deployment landed: the stack-response value bar drops 10 → 5 with 6+
  cards in hand so answers get spent instead of rotting in a clogged
  hand; instant-speed removal fires at a declared attacker during
  DeclareBlockers when the attacker is worth it
  (`pick_defensive_removal`, ward- and outcome-gated); and
  sacrifice-for-value abilities are cracked when the settled outcome
  beats staying pat (`pick_sacrifice_value`). Self-cost optional
  triggers are likewise judged by settled outcome
  (`decide_optional_by_outcome`). Remaining: land-drop choice, deliberate
  hold-up planning.
- 🟡 **Mulligan decisions** — `HeuristicBot` ships flood/screw mulligans with
  color-screw awareness. A quality-aware rule (`mull` — card-quality sum,
  a redundancy requirement at two lands, on-the-draw allowance) is
  **measured and not adopted**: 50.2 % [49.6, 50.8] over 28 800 sealed
  games. Its tests stay as documentation of two hands the shipped rule
  reads backwards (a two-lander living off one two-drop is kept; six
  lands and a bomb is shipped). Remaining: transitive fetch/dual
  sources.
- 🟡 **Targeting / mode / X-value choices** — mid-resolution modals are picked
  by settled-outcome eval (`decide_mode_by_outcome`), scry/surveil/rearrange
  order for real (`decide_scry` — flood to the bottom, bricks off the top,
  wants first), and targeting/affordability is ward-aware (CR 702.21:
  a tax the bot can't pay after the spell's own cost drops the candidate,
  a payable one is priced into the score; `bot_wont_cast_removal_into_*`
  tests). SOS college mirrors run on the ladder (`bot_ladder --decks sos`)
  and probe (`bot_probe --deck sos`). X sizing now splits spare mana across
  multi-X pips ({X}{X} paid 2X but was sized as one) and covers
  prepare-casts (`max_affordable_x_for_def`). **Simulations answer
  decisions with the bot's own policy table** (`decide_pending_policy` in
  every lookahead/combat sim — they used to assume an AutoDecider future:
  bad scries, declined tutors, mode 0). Remaining: X chosen by outcome
  eval rather than max-dump.
- 🟡 **SOS mechanic play** — Prepare: inset-spell candidates, response casts
  when removal targets the prepared body (`pick_prepare_response`, plus the
  own-main response-timing dispatch fix that also revived counterspells
  there), a re-prepare mana sink, and a Prepared-counter term in
  `permanent_value`. Paradigm: the free-copy prompt is a real suspension
  now, and the bot declines life-draining copies at a low total
  (`self_life_loss`). On-cast payoff steering: Opus (prefer 5+-mana casts)
  and Infusion (lifegain first) score nudges; Repartee offers a
  creature-aimed sibling candidate the outcome eval judges; Increment
  nudges casts that clear the smallest body's threshold
  (`increment_threshold`); Converge casts pre-float one source per missing
  college color so the payment drains distinct colors
  (`pick_converge_prefloat` — bot-side, the engine payment funnel is
  untouched). Prepare-cast X is sized like a hand cast. The Prismari /
  Quandrix ≈ 49 % split was probed per college (`bot_probe --deck
  sos:<college> --vs baseline`): the losing pattern is over-attacking on
  small boards (82 % of eligible, 78 % all-in in Prismari; 41-42 % of
  creatures tapped at DeclareBlockers vs 27 % in healthy Witherbloom) plus
  reactive spells rotting in hand (42 cleanup discards / 60 games; ONE
  instant-timing cast). Two hypotheses measured and killed on 1000-game
  SOS ladders each: `atk-hold` (hold_instants — 49.4 %, Prismari *worse*
  at 46.0) and `blk` (block search — 50.1 %, tapped blockers are the
  cause, not assignment). Open lead: attack restraint that respects the
  defender's open mana / lets the attack sim cast spells for both sides
  (the sim casts nothing today, `simulate_attack_outcome` doc). A real
  `ChooseColor` policy (hand-pip demand) also landed off the Quandrix
  probe (11 % of its decisions were first-legal-White).
- 🟡 **Learned evaluation (SOS sealed)** — the ML stack's Phase A shipped:
  `crabomination_nn` (dependency-free inference + shard format, opt-3 in
  debug via a per-package override; wasm-safe, no framework in the engine
  or client path), `crabomination_ml` (candle trainer: deep-sets value
  net over card embeddings + zone-pooled objects, auxiliary life-diff /
  game-length heads per the KataGo credit-assignment result), and
  `server/encode.rs` (observable-info-only encoder, SOS sealed vocab).
  A parity test pins the candle model and the engine forward pass to the
  same numbers. Phase B shipped too: the concurrent `selfplay_train`
  loop (actor threads + throttled learner + atomic checkpoints, ~10.6
  sealed games/s on 22 debug-build actors), the `net_eval` slot registry,
  the `net`/`net-blend` bot profiles, and `bot_ladder --decks sealed`
  (same-deck sealed mirrors — build quality cancels, rows measure
  piloting). Release builds approved for the ML tooling (~82 games/s
  generation, 7.7× debug; gates cost ~15 s). Gates so far, 1 200
  sealed-mirror games each vs `atk-sim`: full net replacement 43.6 / 42.3
  / 43.4 % across round 1 (25k games), round 2 (100k), and round 2's
  over-reused tail — **flat across a 4× data jump**, so data volume is
  not the constraint; heuristic+net blend 49.3 / 49.2 / 50.7 % — stable
  parity. The tail experiment also priced window over-reuse (loss 0.30 →
  0.14, zero strength change → the trainer now caps the tail). Round 3
  measured (mid-turn snapshot cadence, 10.5 M rows, per-head loss
  logging, capped tail): replacement 44.7 % [41.9, 47.5] — best yet but
  within noise; blend 49.3 % — parity unchanged; **blend at 3× loudness
  45.9 %** — amplifying the net hurts, i.e. where it disagrees with the
  heuristic it is more often wrong. Standing diagnosis: `eval_material`
  scores outcomes of resolved sims (a one-ply search with a perfect
  model), so the net must carry long-horizon signal to add value, and
  ~125 k params of pooled encoder doesn't yet. Round 4 (5× capacity
  ~600 k params, keyword object features, CUDA-ready `cuda` feature
  flag): 43.8 / 48.8 / 47.1 % — same bands, **but the CPU learner only
  managed 0.4 visits/row before the tail cap**, so capacity remains
  untested until the learner moves to the GPU (`pacman -S cuda`, then
  `--features cuda`). Next levers: GPU-scale training, search-improved
  targets. **Phase C's build net passed its gate — the first learned
  component to clear the house bar**: `DeckNet` (D(decklist)→win prob,
  ~30 k params, trained free off the self-play stream's decklist
  labels) judging best-of-32 builds beat the heuristic static judge
  over the same candidate sets 61.7 % [58.9, 64.4] and 60.7 %
  [57.9, 63.4] on independent seeds (1 200 games each,
  `selfplay_train --gate-builder`). **Re-gated after the 153 → 164 vocab
  change on a round-11 net at 8× the sample: 60.0 % [59.1, 61.0] (seed 43)
  and 61.8 % [60.8, 62.7] (seed 97), 9 600 games each, winning 11 of 12
  pools on both.** Four independent gates now, all in the 60–62 % band —
  this is the one stable result in the program. Remaining Phase C wiring:
  use the net-judged builder for training-run decks and as
  `recommend_pool`'s instant surrogate. Play-net replacement/blend still
  not adopted.

  What the gate does *not* say: it compares the net judge against the
  **static score**, not against `recommend_pool`'s simulated ranking,
  which plays games and is the stronger judge of the two. "Net beats
  static" and "net beats simulation" are different claims — and the
  second is now measured, in the direction expected. On the
  `decks/sealed_pool.txt` W/B builds, `deck_duel` played the simulation
  judge's top pick against the deck net's top pick (they differ by three
  spells and a land) with identical pilots: the simulated pick won
  **56.1 % [54.6, 57.6]** and **55.8 % [54.3, 57.2]** on independent
  seeds (2 000 antithetic pairs = 4 000 games each, seeds 11/12). One
  pool, top-pick-vs-top-pick — not a refutation of the gate, but a clean
  bound: the net is a fast surrogate for the simulation judge, not a
  replacement, and when the two disagree about a build the simulation is
  the one to trust.
- ⏳ **Difficulty levels**; optional **search-based AI** (MCTS over snapshots).

---

## Encoder and net follow-ups (moved from TODO.md, 2026-08-23)

Moved verbatim out of `TODO.md`'s Bot / AI section to keep that file under
its size line. Nothing here is edited; the "Next-round candidates" list at
the end is still the prioritized ML backlog.

### Belief-head recall diagnostic (round 39 follow-up)
The opponent-hand belief head (`head_opp`, round 39) trains and its
redeal gates flat: sims (`bdet1` vs `det1`) 50.2 / 49.9 at ±0.4 over
12 k games, rollouts (`bdeep` vs `deep`) 50.3 / 52.1 / 50.9 at ±1.9.
The null is **ambiguous between two stories that want opposite
follow-ups**, and `loss_opp` cannot tell them apart — at ~5 held names
in a 164-name vocabulary it is dominated by the easy zeros (0.080
against a ~0.135 constant-base-rate floor, plateaued by step 14 k).

*Measure recall, not BCE*: on held-out snapshots, how often is a card
the opponent actually holds inside the head's top-5, against the
uniform-over-unseen baseline the determinizer already samples? The
machinery `val_policy` uses scores exactly these rows; this is a
diagnostic mode, not a training change, and it runs in minutes.

- **Head is weak** (barely beats uniform) → the belief is the problem.
- **Head is strong and the gate is still flat** → *consumption* is the
  problem: more redeals per decision, or a rollout policy that uses the
  hand at all (rollouts currently play the redealt hand with
  `uniform_baseline()`, i.e. at random).

Two structural facts to keep in view before spending another round.
(a) The uniform baseline is stronger than it sounds — `determinize_hidden`
redeals from the opponent's *true* unseen cards, so it already knows
their deck and only gets hand-vs-library wrong; the head's whole job is
sorting ~5 of ~35 known cards. (b) A belief head can only learn tells its
training data contains, and these pilots barely make any: the SoS probe
measured 42 cleanup discards per 60 games against **one** instant-timing
cast, and `atk-hold` gated 49.4 %. "They left two Islands untapped"
carries little information in a distribution where nobody holds up mana
on purpose — which also means this direction may be capped in *this*
format while still mattering against a human who does.

### Encoder gaps — implemented as encoder v7 (round 40)
All three are in `server/encode.rs` behind their own ablation bits
(`hist`, `exp`, `ctr`; see `ABLATION_BLOCKS`), `SHARD_VERSION` is 8, and
older checkpoints zero-pad at load in *both* net implementations. The
gate is `.ladder/run_r40_encoder_v7.sh`; the verdict lives in
`ML_NOTES.md`, not here.

- **(a) Turn-scoped history** — globals 43..=54, six counters per seat
  (life gained, instants/sorceries cast, spells cast, creatures died,
  cards that left the graveyard, cards exiled). The block the census
  says is real: non-zero in 3.6–51.7 % of positions.
- **(b) Expiry** — object feats 45..=47: marked damage, and the P/T
  delta that expires at cleanup. Occupancy 0.13–0.16 % of objects under
  the default recorder, which is why it did not earn its own arm.
- **(c) Counter types** — object feats 48..=52: +1/+1, −1/−1, stun,
  Page, Growth, splitting the single scalar at feat 34. Occupancy
  0–1.6 %.

Not a gap, recorded so it is not re-proposed: **the prepared spell is
already covered.** `prepare_spell: Option<Box<CardDefinition>>` is a
field on `CardDefinition`, fixed per card, so the embedding carries
which spell is inset exactly as it carries a card's other abilities;
`f[9]` supplies the live "is prepared" state on top.

### Static-anthem P/T is invisible to the encoder
`encode_battlefield_object` reads `CardInstance::power()`, which sums
the printed base, `power_bonus` (until-end-of-turn pumps),
`perm_power_bonus` and the P/T counters — but *not* continuous effects
resolved through the layer system. So an anthem's or an aura's +2/+2
does not reach the net; the creature encodes at its unbuffed stats. The
relation flags (feats 31/32, own/opposing attachment) say an aura is
there, not what it does.

Deliberately not fixed: the correct value needs
`GameState::compute_battlefield`, whose effect gather is ~10 % of
simulator instructions, and `encode_state` runs once per net eval
inside the search. The SoS pool has five P/T-affecting statics in the
whole set (2 `PumpTeamIf`, 2 `PumpSelfIf`, 1 `PumpPT`), so the trade is
bad *for this format*. Revisit if the pool ever changes: a format with
real lords would make this the largest remaining encoder hole, well
ahead of anything in the v7 blocks.

2026-08-17: the `claude/modern_decks` branch is exactly such a pool
change. If modern decks enter the training or gating pool, this becomes
the priority encoder item ahead of everything in "Next-round candidates"
below except search throughput — and the ~10 % gather cost should be
re-measured (cached per-eval `compute_battlefield`, or an encode-time
approximation), not assumed from the SoS-era profile.

### Feature occupancy is a precondition, not an afterthought
`selfplay_train --feature-census N` reports how often each encoder
feature is non-zero in recorded self-play positions. It costs no GPU
and one self-play pass, and it found that thirteen features — the whole
round-28 combat block plus the attacking/blocking flags — are
identically zero in every training row, because the recorder never
snapshots a combat step. **Run it before proposing or gating any
feature block.** A block with 0 % occupancy cannot move a gate, and a
gate that ran anyway (round 28f) produced a null that means nothing.

Open follow-ups it raises:
- Global 36 (declare-attackers one-hot) is 0 % on *both* sides of the
  census and several object feats sit under 0.1 %. Worth a pass to
  decide which dead columns should be removed rather than carried.

**The leaf column is done** (`--feature-census` reports train vs leaf
side by side, plus the features the search meets most
disproportionately). Result in `ML_NOTES.md` round 40: two-thirds of
what the search evaluates is a settled post-combat state whose phase
flag has never been trained, and the whole `hist` block is 1.8–3.6×
denser at the leaves than in training. One remaining experiment it
suggests, with its own warning attached: record *only* the settled
end-of-combat state rather than all four combat steps, since arm C's
rows were only ~19 % that shape. Do not run it on the strength of the
table alone — arm C closed this exact gap and lost 3 points of search
strength.

### Next-round candidates (2026-08-17 analysis; post-r41, r42 in flight)

A prioritized reading of `ML_NOTES.md` rounds 26–41 plus round 42's cost
data. The through-line: pilot-weight interventions are nulls at every
scale tried, and the headroom is inside the search or in what the search
consumes (r38's verdict). House rules apply to every item — four
training seeds paired within seed, *t* intervals, `--feature-census`
before any feature block, pre-registered scripts in `.ladder/`.

1. **Iterations are the lever; make them affordable.** r42 Part A's
   first ladder seed has `mcts-net-256` over `mcts-net-deep` (64) at
   **+2.1 ±0.4 head-to-head** — ~5× the entire v7 effect, and the
   largest resolvable strength effect since round 27. Cost is linear in
   iterations (33.0 → 121.9 s/game serial at 64 → 256, r42 Part C), so
   adoption is latency-gated, and the highest-leverage work is
   search-eval throughput, not modeling — see the `PERF.md` candidate
   ("MCTS leaf-evaluation throughput"). Every 2× there is a rung on the
   only curve that climbs. **Part 1 landed 2026-08-19 (PERF.md
   forty-first pass): vectorized matvec, 64-iter 33.0 → 18.4 s/game,
   256-iter 121.9 → 73.0.** The remaining 88 % of search wall is the
   rollout sim (~63 engine actions/rollout), so the next rung is
   rollout-side and ladder-gated, or the engine's own action loop.
   **Round 44 closed the horizon shortcut: h1 loses 7 points to h3
   and cost-matched 3× iterations buy back +0.3 — the shallow leaf
   is biased, not noisy, and h0's −35 shows the net cannot score
   unsettled states at all. Do not respend here; the census/`head_leaf`
   direction (item 2) inherits the evidence.**
1a-bis. **A rare effect is not an unmeasurable one (round 50).** The
   walker cash-out fix reads +0.25 with both cells' intervals clearing
   50, at **±0.21 / ±0.12** against the usual ±0.57 — when most
   antithetic pairs are exact mirrors they add no variance, so the few
   differing games are measured precisely. The zero-incidence games are
   perfect controls, not waste. This splits a class we had lumped
   together: the five earlier "zero incidence" flags returned *exactly*
   50.0 ±0.00 (never fired at all), which is a different finding from
   "fires rarely and helps". **Run the rare-class flag before declaring
   it unmeasurable.**

1a-ter. **A search-level flag does not inherit round 50's free precision
   (round 51).** Same decision density (~0.25 fetches/game), two flags:
   the heuristic-level one measured at ±0.11 (46 of 6000 pairs diverged),
   the search-level one at ±0.60 (4682 diverged). Adding arms perturbs
   the search's own random stream, so the antithetic mirrors break and
   the pairing collapses. Budget ~4× the cells for a sub-0.5 effect
   inside the search. `fetch_arms` came back +0.35 unresolved on two
   seeds and is left in, off by default; the demand-aware ranking under
   it is a precise **zero** and is kept only as a consistency change.

1a. **The mulligan is closed for now — two mechanisms, both failed.**
   `mull_quality` (a better predicate) 50.2 % over 28 800 games;
   `mull_sim` (play both branches forward) **47.45 %**, i.e. actively
   worse, with cost, mulligan rate, sample noise and comparison
   fairness all ruled out (round 49). Mulligan is 25 % of all
   decisions, so the volume argument for attacking it is real and was
   not enough. Do not re-open without a *different* scoring signal —
   a short-horizon material eval is the thing that failed, not the
   idea of simulating.

1b. **Menu holes are the piloting lever; valuation refinements are not.**
   Round 46 adopted `target_arms` (+0.95, two seeds) — the second
   adoption in four rounds and the second whose mechanism was a
   *missing candidate* rather than a bad score, after chump blocks
   (+0.9, r43). Both let the search express a line it previously
   could not. The same round's abilarms re-run went the other way
   (48.9, replicating r43 on a fixed targeter), and the contrast is
   the design rule: a *variant of a play the search already likes*
   pays for its arm; an unvetted new action type displacing vetted
   casts under the six-arm cap does not. Look for menus that cannot
   express a line, not for weights that score one wrongly.

2. **A separate leaf-value head the search consumes and the pilot
   doesn't.** The census says ~two-thirds of what the search evaluates
   is a settled post-combat state whose phase flag has never been
   non-zero in training, and the `hist` block is 1.8–3.6× denser at the
   leaves (that skew is v7's confirmed mechanism). Arm C proved the
   in-place fix fails: retraining the *shared* win head on combat rows
   moved the pilot's calibration and cost the search 2.9 points. The
   untried cell splits the roles r37-style: recorder and `head_win`
   untouched, a `head_leaf` trained only on settled end-of-combat rows
   (or a leaf-matched mix), `mcts-net-deep` reads `head_leaf` while the
   1-ply pilot keeps `head_win`. Gate: `mcts-net-deep(head_leaf)` vs
   `mcts-net-deep(head_win)`, same trunk both sides. This *subsumes* the
   "record only the settled state" experiment above — do not run that
   one into the shared head. **Evidence upgraded twice since written:
   r44's h0/h1 cells showed the net's error on off-distribution state
   shapes is *bias* (iterations can't fix it, settlement is
   load-bearing), and r45 closed capacity (+0.01 ± 0.3 at 2× fed) —
   representation/distribution is the only training-side axis left
   open. This is the next training round to run; a Go-Exploit-style
   arm (seed some self-play starts from mid/post-combat snapshots) is
   the data-side twin and belongs in the same round.**
3. **Distill deep search into the leaf head — amortized iterations.**
   256-iteration search conclusions as `head_leaf` targets, consumed by
   a 64-iteration search. r36's coupling warning ("you cannot distil
   your way out of a search that eats the same net you improved") is
   about the pilot-vs-search gap; a separate leaf head is its own
   prescription. The mixed fleet makes the data nearly free (~10 k
   searched games rode along per seed in r38). Composes with item 2:
   same head, deeper-search targets instead of game outcome.
4. **v7 × 256 iterations, the cheap stack.** v7 replicates at +0.4 but
   needs a partner or a higher-starting regime. Its mechanism is
   leaf-side density, so it should express more, not less, at higher
   iteration counts — and the r41 v7 nets already exist, so the gate is
   ladder-only: `mcts-net-256` + v7 net vs `mcts-net-256` + champion,
   paired ladder seeds. This is the system-adoption question r42 sets
   up.

5. **Builder v3 default flip + training-deck-quality question.** The
   quality/curve shape ranker measured **+3.2 replicated** over v2
   (`ML_NOTES.md` "Builder v3", 2026-08-17) — adopted in the client's
   sealed opponent, still default-off in `SimConfig` because flipping
   it changes the training field *and* the ladder's sealed gate decks,
   ending comparability with every recorded reference. The follow-up
   round: re-baseline champion and gate opponents on v3 fields, then
   the untried ML question — does a pilot trained on stronger (v3)
   fields play better, or is builder noise useful curriculum? Pin the
   gate builder while the training builder varies, or the comparison
   confounds.

Not worth new rounds, per the accumulated record: pilot-weight
interventions (capacity, labels, value targets — three scales of
evidence), MCTS knobs other than iterations (r29), opponent modeling in
this format (run the recall diagnostic above, then likely park the
thread), gen-1 Gumbel completed-Q targets (the one untried Gumbel
variant; two nulls and the prior-starvation negative make it a worse bet
than anything above — on the list, not in the next round).

## The deck-net vocabulary freeze (moved from TODO.md at the fifty-seventh pass)

Verbatim from `TODO.md`'s "ML — defects" section; the index entry there
points here. Nothing is summarized away — the point of the record is that
nobody re-derives the half that is deliberately *not* fixed.

### Every committed deck net fails to load — FIXED for the future, not for those nets

**What it was.** `Vocab::sos_sealed()` derived its embedding indices from
`draft::sos_draft_pool()` in *sorted-name* order, so adding one card to the
SOS set shifted the index of every card sorting after it and silently
retired every net trained before it. It surfaced as
`deck net vocab != encoder vocab — left: 153 right: 164`: all seven
committed `*/deck-latest.safetensors` are eleven cards behind.

**The fix (fifty-fourth pass).** `server::vocab_snapshot::VOCAB_SNAPSHOT`
freezes the assignment — a name owns `position + 1` whether or not it is
still in the pool, and a pool name outside the snapshot is appended after it
in sorted order. So a card addition *or removal* grows the table at the end
and never moves an index a net depends on. `PlayNet` / `DeckNet::pad_vocab`
zero-extend a shorter table (and the vocabulary-sized opponent head), and
`vocab_fit` decides whether that is allowed.

**Verified end to end at the fifty-fourth pass.** A throwaway deck net
trained at the current vocabulary (`selfplay_train --actors 3 --games 4000
--steps 30`, 30 steps, val AUC 0.62 — not committed, it is far too
undertrained to be a judge) loads, pads and drives `--use-deck-best`: ~7,600
judged actor games, 0 stalls. So the loader path is not the thing standing
in the way; a *good* deck net is. The judged path now runs at **91.7 %** of
the unjudged rate (148.9 vs 162.3 games/s, best of four alternated), against
83.4 % at the fifty-third pass — best-of-32 building is where the deck-builder
work compounds thirty-two-fold.

**What is deliberately *not* fixed, and it is the interesting half.** A net
whose vocabulary is smaller than `FROZEN_VOCAB_SIZE` (164) predates the
freeze, so nothing can say which card each of its rows meant — padding it
would load cleanly and mean the wrong cards, which is worse than the loud
failure. `vocab_fit` refuses those by name. **The seven committed deck nets
are in that bucket and still need retraining**; `--use-deck-best` stays dead
until one is trained. The snapshot was seeded from the then-current sorted
order, so `nets/champion.safetensors` (164) is unaffected and **no net needs
retraining because of this change**.

**Also fixed while there:** both forward passes clamped an out-of-range card
index with `.min(emb.rows - 1)`, mapping an unknown card to *the last card's*
embedding rather than to index 0, the reserved unknown slot. Unreachable
before only because the hard size check rejected the net first; reachable the
moment padding exists.

## Representation correctness fixes (2026-08-30, from the state/decision audit)

Four defects where the encoding or the search's imagined future diverged
from engine truth. Landed as correctness changes (the house rule's
re-justification clause), not measured wins — what each invalidates or
confounds is the point of this entry.

- **MCTS rollouts now answer pending decisions with
  `decide_pending_policy`** (`server/mcts.rs`; heuristic rollouts only —
  the uniform-rollout control keeps `AutoDecider`, since its actions are
  random anyway). The rollout was the one lookahead still scoring every
  line under an AutoDecider future: no-op scries, first-candidate tutors,
  head-of-hand discards, declined optional triggers, amounts of zero.
  That is the exact divergence `decide_pending_policy`'s doc says it was
  extracted to close, applied to the seven heuristic sim loops and never
  to this one. Consequence for the record: mcts ladder numbers from
  before this date were measured under the weaker rollout policy; quote
  them as such next to any new mcts reading.
- **Combat encoding honours CR 509.1b** (`server/encode.rs`): feat 29
  and globals 39/40 read `blocked_attackers` (unioned with `block_map`
  so synthetic states still work), so an attacker whose blockers died to
  first strike or removal no longer feeds its full power into "incoming
  unblocked power" when the damage step will deal zero. Globals 39/40
  also now carry trample-through: the excess over live blockers'
  effective toughness (the default lethal-to-each assignment), which is
  everything once every blocker is gone. This corrects the signal at
  settled post-combat states — the exact leaf shape the round-40 census
  said the search evaluates most.
- **Dead trigger sources encode from LKI / the graveyard**
  (`encode_stack`): a dies-trigger — the most common trigger class on
  the stack — encoded as an all-zero object, including feature 27 at 0.0
  where every real object carries 0.25. The truly-unknown fallback now
  keeps that baseline too. Exile is deliberately not searched (face-down
  cards mix into it; see the audit's leak note).
- **Feature 34 no longer rides `rel`'s ablation bit.** The counter sum
  is battlefield state, not a relation; gating it under `rel` meant
  every `--ablate rel` arm ever run measured "relations plus counters"
  and its result is not attributable to either. Standing caveat on the
  round-12 rel attribution. Also: feat 42 now reads
  `CounterType::Indestructible` (CR 122.1), which the keyword walk
  cannot see.

Distribution note before the next gate: the champion and every committed
net trained on rows carrying the old combat/trigger signals. The encoder
now tells the truth, but a net trained on the lie will be consuming a
distribution it never saw at exactly the settled-combat leaves; a ladder
arm that mixes old nets with the new encoder measures the fix *and* that
mismatch together. Re-gate the mcts profiles (and re-run
`--feature-census` if sizing anything against occupancy) before quoting
new numbers against pre-fix baselines. The heuristic-pilot ladder is
unaffected (it never encodes).

## Round 52 — value-ordered combat damage (CR 510.1c): ADOPTED

The first cash-out of the state/decision representation audit's menu-hole
list. `Decision::CombatDamageOrder` had no policy arm anywhere — not in
`decide_pending_policy`, not in the search — so every multi-blocked
attacker in the program's history dealt lethal in declaration (CardId)
order, and the 510.1e mirror divided a multi-blocker's damage the same
way. The same missing-candidate shape as chump blocks (r43, +0.9), one
step later in the same combat.

**The change** (`EvalWeights::damage_order`, profile `dmgorder`):
`decide_combat_damage_order` simulates the engine's own
`default_damage_split` per candidate order — exhaustive to five victims,
one greedy order past that — and answers with the best signed
`permanent_value` outcome for the deciding seat. Signed, because banding
and Defensive Formation hand the decision to the victims' controller,
whose best order is the reverse; one policy serves both chairs.
Deathtouch prices lethal at one (CR 702.2c), as `combat_assignment_plan`
does. Strict improvement only: an order that merely ties the default
answers empty, so a game where the choice cannot matter plays — and
antithetically pairs — exactly as before the flag. The
`AssignCombatDamage` sibling deliberately keeps the engine default
(lethal-to-each-then-trample is the assigner's optimum outside the
banding deny-trample corner; the pool has no banding).

**Incidence first (r50 discipline)**: 181 asks / 1500 SOS probe games =
~0.12/game, 2.5 % of decisions (`.ladder/r52_probe.txt`) — rarer than
r51's fetch (0.25/game), same class as r50's walker (~0.18/game).

**The gate** (`.ladder/run_r52_dmgorder.sh`, pre-registered): `dmgorder`
vs `gang`, sealed mirrors, seeds 43 and 97, 12 000 games each.
**50.4 % [50.2, 50.6] and 50.3 % [50.1, 50.5]** — both cells' intervals
clear 50, replicated, pooled 50.35. The measurement behaved exactly as
the rare class predicts: 5 817 of 6 000 pairs split as exact mirrors
(within-pair rho −0.939, 12 000 games carrying the precision of
~197 000 independent ones), and the sweep asymmetry ran 115 A to 68 B.
Adopted per the pre-registered r50 rule; `EvalWeights::default()` now
carries `damage_order: true` with the dated comment, and the exact gate
remains re-runnable because neither `dmgorder` nor `gang` carries the
default's determinize/chump layers.

Worth keeping for the next menu-hole round: the two heuristic-level
levers this audit priced cheaply (this and the MCTS rollout-policy fix)
both landed inside a week of the audit; the remaining list
(mid-resolution ChooseTarget arms, ChooseModes, X-as-a-branch, Serum
Powder) is in the audit memory and the ranked shortlist stands.

## Round 53 — outcome-judged mid-resolution targets: measured, NOT adopted

The second menu item off the representation audit, and the honest null
to round 52's adoption. `Decision::ChooseTarget` on the suspending path
(trigger target picks, cast-slot / off-board picks) is answered by
`decide_choose_target` — a polarity guess: opponent's biggest, else our
cheapest, else lowest-life opponent. Wrong in three documented ways: a
beneficial trigger whose legal set spans both sides buffs THEIR biggest
creature; undersized removal marks the 3/3 instead of killing the 2/2;
an optional "up to one" target can never be declined. `target_eval`
(profile `targeteval`) settles the corner candidates through
`settle_answer` and replaces the guess on strict improvement only, at
real decisions only. Both failure modes are pinned by unit tests
through the real `drain_trigger_queue` suspend path
(`target_eval_tests` in bot.rs).

**Incidence**: 0.65 asks/game, 13.2 % of all decisions — the densest
family gated yet (`.ladder/r53_probe.txt`).

**The gate** (`.ladder/run_r53_targeteval.sh`, pre-registered):
`targeteval` vs `gang`, sealed, seeds 43/97, 12 000 games each.
**50.1 % on both seeds, intervals straddling 50** (the ladder's own
verdict line) — pooled +0.10, sweep asymmetry same-signed on both
(37/24 and 43/32). Per the pre-registered r50 rule this does **not**
adopt: flag stays off by default, code, tests and profile stay for
re-measurement — the `fetch_arms` disposition.

**The diagnostic worth keeping**: despite 5× round 52's decision
density, divergence was *rarer* — 5 939 and 5 925 of 6 000 pairs exact
mirrors (rho −0.975/−0.980; 12 000 games carrying ~500 000 games'
precision). The strict-improvement rule turns the flag into a
measurement of its own premise, and the answer is that in SOS sealed
the polarity guess is almost always already right: this pool's
mid-resolution targets are overwhelmingly removal-shaped, and
beneficial-span-both-sides triggers are a thin slice of the 0.65. That
is a pool property, not a mechanism failure — the same read as the
static-anthem deferral. **Re-run when modern/cube decks (denser
triggers, equipment, counters-matter) enter a pool**; it rides the
existing script unchanged.

Also recorded during implementation, for the next targeting round: the
seven INLINE `self.decider.decide` ChooseTarget sites in
`effects/mod.rs` (council votes, copy retargeting, "change the target",
effects/mod.rs:759/1335/1403/11736/14913/16436/16476) never reach any
policy at any flag setting — AutoDecider first-legal for every seat,
bots, sims and humans' opponents alike. The `Decider` trait has no
`&GameState` access, so these need per-site suspend plumbing
(`ResumeContext`), not a policy change. That is the remaining
ChooseTarget hole, and it is invisible to this round's gate.

## The vocabulary grows to the cube pool (2026-08-30) — modern precondition 1 of 3

The first precondition of the modern-pool track, landed while the pools
still train on SOS sealed so nothing depends on it yet. `VOCAB_SNAPSHOT`
grew from 163 to 2,272 names: the modern cube pool enumerated by the new
`cube::cube_pool_all()` (union of `colorless_pool` + `color_pool` over
all ten pairs — **2,109 distinct names, not the ~309 the stale cube.rs
comment claims**; the catalog expansion poured straight into the pools)
appended after the SOS seed in `Vocab::sos_sealed()` order, exactly the
append-only contract the freeze was built for. No SOS index moved.

**The one landmine, defused**: `FROZEN_VOCAB_SIZE` was derived as
`VOCAB_SNAPSHOT.len() + 1`, so the append would have jumped the
pre-freeze refusal floor from 164 to 2,273 and refused every committed
net — champion first. It is now a pinned literal (164, the freeze
*date's* size) with a compile-time guard, and
`the_freeze_boundary_is_pinned` holds position 162 ("Zimone's
Experiment") so a mid-seed insertion fails loudly.
`vocab_covers_the_cube_pool` mirrors the SOS coverage test for the new
segment.

**Verified live**: `nets/champion.safetensors` (164 rows) loads,
`vocab_fit(164, 2273)` passes, `pad_vocab` zero-extends, and the padded
net plays (7-1 vs baseline over a smoke run). A pre-append net reads
every cube card as unknown — exactly what it did before, via zero rows
instead of index 0.

What this does NOT do: cube cards still reach a pre-append net as
unknowns, and no training run has fed the new rows. The next
preconditions stand as written: (2) layer-aware encoding
(`compute_battlefield` — keywords/types/colors, not just P/T; five raw
`power()` sites), (3) the v8 feature block (artifact/enchantment type
bits, Lore/Charge/Shield/Finality counters, land-drop global) under one
ablation bit with SHARD_VERSION 9. Then a `--decks cube` leg and a
training-pool flag, at which point the r53 `targeteval` re-run and the
zero-incidence flags (walkerchip, buff2for1, convlands, impulse) all
become live again.

## Layer-aware encoding (2026-08-30) — modern precondition 2 of 3

The documented #1 encoder gap for a modern pool, closed. Battlefield
objects now encode layer-resolved truth: `encode_state` opens one
`with_frozen_layers` scope (nested scopes reuse it — the castability
block already opened one) and every battlefield read goes through
`computed_permanent_on`, memoized per permanent inside the scope. What
changed, site by site:

- **Feats 4/5 (effective P/T)**: computed power / toughness − damage.
  An anthem's +1/+1 finally reaches the net — 258 `PumpPT` statics in
  the catalog against the 5 the SOS deferral was priced on.
- **Feats 1/2/3 (type flags)**: computed card types — an animated
  manland reads as the creature it currently is.
- **Every keyword-derived feature (12..=19, 40..=44)**: rebuilt from
  `ComputedPermanent.keywords()`, the final word after static grants,
  EOT grants, CR 122.1b counters (all folded by the gather), removals
  and lose-all. Static grants never touched the instance fields the old
  walk read; granted ward now reaches feat 41. One deliberate contract
  change rode along: a keyword *counter* now reaches the class flags
  too (a hexproof-countered creature IS hard to target) — the old
  exclusion was `any_keyword`'s resolution limit, not a ruling; the
  test was updated with the reasoning.
- **The other contaminated sites**: `eff_pt` (combat feats 37/38 and
  the blocker sums), the lands/creatures/power totals (globals 14..=23),
  and the gl 39/40 through-power loop (computed power AND computed
  trample — a sword-granted trample was invisible to the raw walk).

Off-battlefield objects (hand, graveyards, library, stack) keep the
printed+instance walk — no layers apply off the battlefield.

**The cost, re-measured as prescribed** (not assumed from the SoS-era
~10 % gather profile): release `bot_ladder`, net-vs-net pilot (encodes
every eval), 1 600 games per cell, same seed —
fixed 3.0 s → 2.9 s, cube 3.4 s → 3.3 s (pre-layer → layer-aware).
**Within run-to-run noise on both pools, cube included** — the frozen
scope pays one gather per encode and one memoized layer pass per
permanent, and the branch's perf passes had already crushed the gather.
Single runs each side, so this is "no measurable cost at 3-second
resolution", not a speedup claim.

Distribution note, same as the combat fixes: nets trained on unbuffed
rows now see buffed ones wherever statics exist. In SOS sealed that is
five cards' worth of drift (the original deferral's own count), so the
champion is effectively unaffected there; on a cube pool the drift is
the whole point and only newly trained nets will have seen it.

Remaining precondition (3): the v8 feature block — artifact/enchantment
type bits, Lore/Charge/Shield/Finality counters, land-drop-remaining
global — under one ablation bit with SHARD_VERSION 9. Then the pool
flags, and the r53 re-run.

## The v8 feature block (2026-08-30) — modern precondition 3 of 3

SHARD_VERSION 9. OBJ_FEATS 53 → 59, GLOBAL_FEATS 55 → 57, one ablation
bit (`v8`), and `LEGACY_FEATS` gains the v7 pair (53, 55) so every
existing checkpoint zero-pads at load — verified live: the champion
loads through the pad and plays bit-identically to its pre-v8 smoke run
(same seed, same 8-game line), which is the pad computing exactly what
the old binary computed.

- **Object feats 53/54 — artifact / enchantment type bits**, printed in
  every zone, layer-computed on the battlefield. The round-4 flags left
  "not a creature, not a land, not a planeswalker" as one class, and
  with the embedding dead for off-vocab cards that class held most of a
  modern board's non-creature permanents: Chalice, a Signet and a Saga
  encoded identically.
- **Object feats 55..=58 — Lore /3, Charge /4, Shield /2, Finality /2.**
  The modern counter kinds the v7 split has no slot for; all previously
  folded into feature 34's undifferentiated sum (a saga on chapter III
  and a stunned creature read the same). Feature 34 still sums
  everything, the same deliberate double-encoding as +1/+1.
- **Globals 55/56 — land drops remaining**, self then opponent, /2.
  `can_player_play_land` gates locks and the count (not the turn, so
  the off-turn seat reads its standing drop); feature 26's next-turn
  castability assumed the drop was there, and now the net can see it.

Census note, recorded so the occupancy rule is not mis-applied: this
block is FOR the cube pool, and its sealed-row occupancy is expected
low-to-zero for the counter kinds (SOS has artifacts and enchantments,
no sagas or chalices). That is the vocab-extension situation again —
infrastructure ahead of the pool switch, adoption decided by training
rounds on the pool that exercises it, not by a sealed census. Run
`--feature-census` on cube rows when a cube training pool exists.

**The modern-pool preconditions are now all three landed** (vocabulary
2,272 frozen names; layer-aware encoding at noise-level cost; this
block). What remains before modern decks can enter ML pools is wiring,
not representation: a `--decks cube` ladder leg and a `selfplay_train`
pool flag — and that flip ends comparability with every recorded SOS
reference, so it is a program decision, not a code one. On the flip:
re-run `.ladder/run_r53_targeteval.sh` (parked on a pool property),
re-run the zero-incidence flags (walkerchip, buff2for1, convlands,
impulse), and run `--feature-census` before sizing anything new.

## Replay diagnostic: the client bot's combat judgment (2026-08-31)

Fifteen human-vs-bot client games from 2026-08-30 (`replays/replay-17881*.jsonl`,
with the shadow decision logs in `replays/decisions.jsonl/` — local, not
committed), reconstructed board-by-board with the decision logs' bot
counterfactuals. Both reported failure modes are real, reproducible, and
mechanically distinct. The client pilot under test:
`MctsBot { iterations: 64, weights: net_eval_det1, ..default }`
(`server/lobby.rs:44`) — and `search_combat` is off in that default, so
every attack declaration fell through to the heuristic's one-turn sims
with their settled leaves scored by the CHAMPION NET, not the material
eval.

**Under-attack, the smoking gun.** Game 5 (replay-1788118995-5), turns
18 and 20: the bot held two Campus Composers (3/4) and a FLYING Emeritus
of Ideation (5/5) against a defending board with no flyer and no reach —
five unblockable damage a turn, declined twice, at 3–8 life against
17–23, where racing was its only line. Tap-state verified from the event
stream: everything untapped at declare-attackers, spells sequenced
post-combat. It lost at −2. Game 14 shows the chronic form: five parity
turns holding the bigger board, then an attack with exactly the wrong
subset (a 1/2 and a 4/2 into five blockers; both died for a 2/2).

**Over-attack, convicted by the shadow log.** In game 3 the bot's
counterfactual in the HUMAN's seat would have rammed Shopkeeper's Bane
(4/2 trample) into two-then-three 2/2s on three separate turns — the
trade-down the human declined all game while winning. The old SOS probe's
82 %-of-eligible over-attack pattern, still alive: the one-turn sim
prices "even trade plus chip damage" positive, sees no tempo, and casts
nothing for the defender (the standing open lead).

**Three apparent errors that are not** (recorded so the next reader
doesn't re-flag them): Moseo attacking into bigger ground creatures
flies; the 0-power Pensive Professor attacks are Increment payoffs —
both seats make them; Rancorous Archaic reads 2/2 printed but enters
with converge counters, so the human attacks the bot declined were with
a much larger trampler than a naive replay read shows.

**Mechanism.** The r40 census finding, observed in the wild: the sims'
settled post-combat leaves are a state shape the v5-era champion never
trained on (two-thirds of what gets scored; r44 proved the error is
bias). Compounding it at lopsided life: the calibrated win head
SATURATES — the documented histogram failure ("a flat landscape in which
every candidate line scores the same... turns a better predictor into a
worse player"). At 3-vs-23, "attack with the unblockable flyer" and
"hold everything" both score ≈0 and the tie goes to passivity. That is
the game-5 hold, exactly.

**Remedies, in the order to try them:**
1. *Saturation fallback* (small, heuristic-level): when the net's win
   probability is in the saturated tails, hand the decision's scoring
   back to the material eval, which stays discriminative there. The
   ply-taper blend (`ply_blend_factor`) is the existing precedent for
   muting the net's voice where it is known-bad. Flag + r52-style gate;
   note the ladder may under-read it (both mirror seats saturate
   together, and saturated positions are often already decided) — the
   client-facing quality argument stands independent of the ladder
   number, the same shape as the determinized-search adoption.
2. *head_leaf* (queued, the real fix): a leaf head trained on
   settled/leaf-matched rows, consumed by sims and search only. These
   replays are its first client-visible evidence.
3. The over-attack half stays with the standing open lead (sims that
   respect the defender's open mana / cast for both sides).

## Round 54 — the saturation fallback: outcome-neutral, adopted for the client

The replay diagnostic's first remedy, built and measured same-day.
`net_tail_guard` (profile `net-guard`): the scored combat pickers
(`pick_attacks_scored` / `pick_blocks_scored`) evaluate the PRE-DECISION
state once and, on a net read outside the calibrate histogram's own
rankable band [0.05, 0.95], silence the net for that one decision — all
candidates score on the material eval, which stays discriminative where
the sigmoid's p·(1−p) sensitivity has collapsed below the tie-break
jitter. Keyed per decision, never per leaf (one argmax, one currency);
mid-band untouched; the decided-game clamp extended from "decided" to
"effectively decided". Contract pinned by `tail_guard_tests` with a
constant-probability stub net, including the game-5 shape: under a
saturated net the guarded picker declares the attack the material
weights find.

**The gate** (`.ladder/run_r54_tailguard.sh`, pre-registered):
`net-guard` vs `net-det1`, champion loaded, sealed, seeds 43/97.
**49.9 % [49.9, 50.0] and 50.0 % [49.9, 50.0]** — the most precise null
the ladder has produced: 5,977 and 5,985 of 6,000 pairs exact mirrors
(rho −0.992/−0.995; 12,000 games carrying the precision of 1.5–2.4
MILLION). The flag fires and changes play, and virtually never changes
who wins — exactly the pre-registered mechanism: saturated positions
are mostly already decided, so the ladder is structurally blind to
playing them better. The ~15–23 divergent pairs per seed lean 14 A / 23
B pooled — ~1.5σ, unresolved at even this precision, recorded rather
than chased.

**Adopted for the client, not the ladder** — the pre-registered clause,
decided on the determinized-search precedent (a client default the
ladder cannot price): `lobby.rs`'s pilot is now `net_tail_guard_on()`;
`net-det1` and every ladder control stay flagless so recorded
references remain comparable. The regression evidence is the 2026-08-30
game 5 (replay-1788118995-5, turns 18/20): a flying 5/5 the human could
not block, held at 3–8 life for two turns of a lost race, everything
untapped. The threshold stays anchored to the calibrate band —
pre-registered as not-a-knob.

The mid-band leaf bias stays head_leaf's job (this is a consumption
guard, not a model fix), and the over-attack half stays with the
open-mana sim lead.

## Round 55 — the attack chain: ADOPTED (2026-09-04)

The attack search's menu could only *drop* attackers: greedy, nobody, and
greedy-minus-one holdbacks (`attack_candidates_for_mcts`). A declaration
smaller than greedy-minus-one, or one carrying a creature the greedy
filters refused, was unreachable at any valuation — the missing-candidate
shape behind gang blocks (+1.3) and chump blocks (+0.9), one decision
earlier. `EvalWeights::attack_chain` (`attack_chain_candidate`, profiles
`atk-chain` on the gang base and `net-chain` on the net pilot) grows a
declaration from the repaired "nobody" one creature at a time. Each step
simulates "the set so far plus one more eligible creature" for every
remaining creature through the existing one-turn-cycle attack sim, with
"finalize" (the set so far, at its known score) as candidate 0 so a tie
stops the chain; a strict improvement is kept and the chain stops at six
additions. The pool is every creature `may_declare_attacker` accepts, not
the greedy set, so a greedy-refused body is on offer and priced by the sim
rather than by the rule that refused it. The finished set then joins the
menu for the picker's ONE argmax, where greedy holds index 0 and every
tie — so the chain only changes a declaration by strictly out-scoring the
whole menu on the same sim, and forward growth's blind spot (two attackers
that only pay together are each bad alone, so the chain stops at nobody)
is covered by greedy's alpha strike still being on the menu. Pinned by
`attack_chain_stops_at_nobody_where_only_the_pair_is_lethal`; legality by
`attack_chain_declaration_is_legal_and_keeps_the_obliged_attacker` (CR
508.1d repair at every step, factored into `repair_attack_subsets`).

**Incidence** (`.ladder/r55_census.txt`, `CRAB_ATTACK_CENSUS=1`, 600
sealed games, chain on seat A only): 6 334 searched declarations across
both seats, 3.79 menu candidates per search; the chain proposed a set the
menu lacked in 616 (9.7 % of all searched, so ~19 % of the chain seat's)
and that set won the argmax in 377 (6.0 % / ~12 %). Not rare-class: every
searched declaration runs it.

**The gate** (`.ladder/run_r55_atkchain.sh`, pre-registered, four seeds on
the gang leg per the r51 budget rule, 1 000 games × 12 sealed decks per
cell, paired):

| leg | seed | A win % | interval | pairs split | rho |
|---|---|---|---|---|---|
| `atk-chain` vs `gang` | 43 | **53.1** | [52.7, 53.5] | 5 373 / 6 000 | −0.80 |
| | 97 | **51.7** | [51.4, 52.0] | 5 579 | −0.86 |
| | 151 | **52.1** | [51.7, 52.4] | | |
| | 199 | **52.3** | [51.9, 52.7] | | |
| `net-chain` vs `net-det1` | 43 | **51.2** | [50.8, 51.6] | 5 456 | −0.82 |
| | 97 | **51.0** | [50.7, 51.4] | | |

Pooled **+2.3 on the gang base, +1.1 under the net** — every one of six
cells clears 50.7 at its low end, and the gang leg is the largest
menu-hole reading on record. The mirrors break more than dmgorder's (rho
−0.80 vs −0.94, 498 A-sweeps vs 129 B-sweeps on seed 43) because the flag
fires every combat, which is also why the cells are ±0.33–0.40 rather than
±0.22. The net leg reading half the gang leg is the r43/r46 pattern
(search-level changes read smaller under the net) and replicates.

**Cost.** Sealed mirror, 12 000 games on 23 threads: `gang` vs `gang`
4.7 s, `atk-chain` vs `atk-chain` 6.6 s — **+40 % wall-clock** with the
chain on both seats; the `--bench` profile (`gang` = `block_gang_search`)
is untouched, so PERF's committed baseline stands. A self-play actor on
the default will generate ~30 % fewer games per hour; that is the price
of the lever and belongs in the next run's `--games` sizing.

**Adopted**: `EvalWeights::default()` carries `attack_chain: 6` (r52
style — measured on the `gang` base, stacked onto the default); the net
ladder references (`net`, `net-det1`, `net-guard`) stay flagless so every
recorded net number keeps its control, and the lobby pilot composes
`EvalWeights::client_pilot()` = det1 + tail guard (r54) + chain. The
client crate's local bot (`crabomination_client/src/menu.rs`) still
constructs `net_eval_det1()` directly — it did not take r54 either and
does not build in this container; point it at `client_pilot()` when it
is next built. Golden digest seed 3 re-blessed (same winner, same 21
turns, 484 → 483 actions — one declaration differs); the full committed
trace and the other four seeds are untouched.

**Caveats, recorded.** (1) The sim's standing blindness — it casts
nothing for the defender — is unchanged, and the chain gives that bias
more room: a greedy-refused attacker priced as free by a sim that ignores
the defender's open mana can now be declared. The ladder says the net
effect is strongly positive against both pilots, but the over-attack half
of the replay diagnostic (2026-08-31) should be re-read on the next batch
of client replays with the chain live. (2) Both legs measure against the
same heuristic blocking; a win that partly exploits `gang`'s block picker
is still a win against the only opponent the program has, but the human
replays are the check. (3) Actor-side sampling (`set_action_sampling`)
routes through `choose_scored`, which the chain's finalize/add step also
uses — so `--sample-temp` now samples at every micro-step, not only at
the final argmax. Deliberate (it is the micro-step exploration the chain
was proposed with), but a re-run of the round-23 sampling arm on the new
default is a different experiment from the recorded one.

**Next in this shape, in order.** (1) The block chain: the block space is
(blocker, attacker) pairs, and a chain of "assign this blocker to that
attacker" reaches gang, double and chump blocks with one mechanism where
today three hand-written generators do; gate as `blk-chain` vs the new
default. (2) A backward chain from greedy (beyond minus-one) for the
boards where the answer is "hold two". (3) The r23 sampling re-run with
the chain as the exploration mechanism — the training-side half of the
proposal, unmeasured here. (4) PERF: where the +40 % goes (candidates
per search under the chain, and whether the finalize-score reuse is
firing); the attack search was already ~60 % of a cube game.

## Round 56 — the block chain and the wide attack chain: BOTH ADOPTED (2026-09-05)

The two chains round 55 left on the table, measured the same day on the
same protocol (`.ladder/run_r56_chains.sh`, pre-registered; base `dflt55`
= the default as it stood after round 55, frozen so adoption does not
consume its own control).

**The block chain** (`EvalWeights::block_chain`, `block_chain_candidate`,
profiles `blk-chain` / `net-bchain`) grows a block plan from "no blocks"
one move at a time: per step, one (blocker, attacker) pair for every free
blocker and every attacker it may legally block (the engine's
`blocker_can_block_attacker_pair`, resolved once), plus a per-attacker
*gang move* — the cheapest free blockers that together kill it, the
pair-level step single growth cannot take because each gang member is a
chump alone — each priced by the block sim, "finalize" as candidate 0,
strict improvement kept, four moves max. The finished plan joins the block
menu's argmax, greedy keeping index 0 and every tie.

The hole it closes is bigger than expected. `block_candidates_for_mcts`
returned bare "no blocks" whenever greedy found no profitable single block
and no chump was warranted, **and never generated gang candidates there**
— the gang generator only ever ran on a menu greedy had already seeded.
So the double block that trades a bear for a 3/3 was unreachable on
exactly the board where it is the only good play, and the r43 gang
adoption (+1.3) was measured with that hole in place. Pinned by
`block_chain_finds_the_gang_block_the_bare_menu_cannot` (menu = `[[]]`,
chain = both bears on the giant) and
`block_chain_reaches_a_double_gang_the_menu_cannot` (two giants into four
bears: the generator emits one gang per candidate, never both).

| leg | seed | A win % | interval | rho |
|---|---|---|---|---|
| `blk-chain` vs `dflt55` | 43 | **56.8** | [56.3, 57.3] | −0.69 |
| | 97 | **55.0** | [54.6, 55.5] | −0.74 |
| | 151 | **55.6** | [55.1, 56.0] | |
| | 199 | **55.7** | [55.3, 56.2] | |
| `net-bchain` vs `net-chain` | 43 | **57.7** | [57.2, 58.2] | −0.63 |
| | 97 | **55.7** | [55.2, 56.2] | |

**Pooled +5.8 on the heuristic base, +6.7 under the net** — two and a
half times the attack chain and the largest reading in the program's
record. Cross-checked because of the size: 59.0 vs `gang`, 60.3 vs
`atk-sim` (seed 43), and **54.5 / 54.5 on `--decks cube`** (seeds 43/97,
±0.9), so it is not a sealed-pool or a same-opponent artefact. Census
(`.ladder/r56_census_blk-chain.txt`): the chain proposed a plan the menu
lacked in 17.2 % of block searches and that plan won in 16.3 % — 95 % of
its proposals win, which is what "the menu had nothing" looks like.

**The wide attack chain** (`EvalWeights::attack_chain_wide`, profile
`atk-chain-wide` / `net-chain-wide`): the r55 chain never ran when greedy
declared *nobody* (a one-candidate menu returned before any sim), and
forward growth is blind to the overload (two attackers into one blocker
connect where each alone is blocked and traded, so the first step ties).
On, the chain runs from an empty greedy and its first step offers every
pair. Pinned by
`attack_chain_wide_overloads_the_lone_blocker_greedy_holds_against`.
Census: 30 % of searched declarations are now empty-greedy boards
(2 664 of 8 971) — the r55 chain was skipping a third of its decisions.

| leg | cells | pooled |
|---|---|---|
| `atk-chain-wide` vs `dflt55` (43/97/151/199) | 50.4 [50.1, 50.7] / 50.7 [50.4, 51.0] / 50.4 [50.1, 50.6] / 50.4 [50.1, 50.7] | **+0.48** |
| `net-chain-wide` vs `net-chain` (43/97) | 50.2 [49.9, 50.6] / 50.7 [50.4, 51.0] | +0.45 |

Small and replicated: every heuristic cell's interval clears 50 (the r50
rule), the net leg straddles on one seed. **Adopted on the default, not
on the client pilot** (pre-registered: the net leg decides the client).
Why so much smaller than the block chain when it fires on a third of
declarations: on those boards greedy's refusal is usually right, and the
sim agrees — the pair move's wins are the overload boards, which are a
sliver.

**Adopted**: `EvalWeights::default()` = `round55_default()` +
`block_chain: 4` + `attack_chain_wide: true`; `client_pilot()` = det1 +
tail guard + attack chain + block chain. Net ladder references stay
flagless. The r55 default reads 53.2 vs `gang` (seed 43); the new default
has not been re-read against the flagless controls yet — **every
reference before 2026-09-05 predates both chains.** Golden traces
re-blessed: the full committed trace moved at one line (a turn-7 block
declaration); digest seeds 3 and 4 flip winner and run 21 → 32 and 13 →
24 turns — the aggro deck's early swings are blocked instead of raced.

**Caveats.** (1) The block sim's horizon ends at end of combat; a block
plan is priced on who dies and life saved, never on the crack-back. Blocks
carry no tempo cost, so that is mostly right, but a gang that leaves the
best blocker dead before the opponent's second wave is invisible. (2) The
block chain runs on every trivial block menu at (free blockers ×
attackers) sims a step — the cost line below. (3) The size of the win
says the greedy trade table was the weakest hand-written policy in the
bot; the same shape (a sim-priced chain on a bare menu) should be looked
for in every other picker that returns a bare default: combat tricks,
defensive removal, the mulligan.

**Cost** (uncontended, sealed mirror, 12 000 games on 23 threads, the
same binary): `gang` 4.6 s, `dflt55` 6.8 s, `dflt55` + block chain 7.9 s,
`dflt55` + wide chain 8.7 s, the new default 9.8 s. So the block chain is
+16 % for +5.8 and the wide chain +28 % for +0.5 — the wide chain's pair
move (`C(n, 2)` full-turn-cycle sims at every chain's first step, not only
the empty-greedy ones it was built for) is the expensive half, and the
first perf candidate: pairs only when the chain starts from nobody, gated
for no loss. Census under the new default (both seats): the attack chain
runs 3.25 sims per searched declaration and 45 % of searched declarations
are now empty-greedy boards; the block chain runs 2.88 sims per block
search, proposes a new plan in 24 % and wins in 23 %, and reuses the
menu's start score 65 % of the time (why not ~100 % on a bare menu is the
second candidate). The whole default is now 2.1× `gang`'s wall-clock; a
self-play actor on it generates roughly half the games per hour the
round-54 default did, which is the price of the two largest levers the
program has found and belongs in every `--games` sizing from here.

**Next in this shape.** (1) The r57 sampling re-run (`.ladder/run_r57_sampling.sh`,
launched this session) — the training-side half. (2) Re-read the standing
references (champion + mcts-net-deep vs `atk-sim` / `gang`) on the new
default. (3) A backward chain from greedy beyond minus-one, and the
block-side release chain. (4) The client replays with both chains live.

## Round 57 — softmax sampling re-run with micro-step exploration: NULL again (2026-09-05)

The training-side half of the round-55 proposal. Round 23 measured
actor-side softmax sampling (`--sample-temp 120 --sample-turns 6`) as a
null (51.7 / 53.7 vs the control's 51.8 / 54.4) when the flag only ever
perturbed a decision's final argmax. Since rounds 55–56 the default pilot
grows its attack declaration and its block plan through chains whose
finalize-or-add step goes through the same `choose_scored`, so the same
flag now samples at every micro-step of both declarations — the coverage
argument round 23 lacked (partial declarations the argmax pilot never
visits get rows; a pair that only pays together can be found by the
outcome label). `.ladder/run_r57_sampling.sh`, pre-registered.

**Recipe**: round 23's, verbatim, on the round-56 default (heuristic
actors, no net pilot): `--attn --lambda 0.7 --games 250000 --steps 200000
--window 500000 --lr 1e-4 --lr-cosine 60000 --relabel-mode new
--stop-after-stale 12`; the arm adds `--sample-temp 120 --sample-turns 6`.
Four training seeds, paired within seed. **Regime**: the verbatim flags
generate at 1 245 games/s on this machine (7× round 23's 182, first
attempt killed at 86 k games), so actors were throttled to 3 and the seed
halves ran as two concurrent drivers, each with its own GPU learner:
217–240 games/s, 23–25 k learner steps, 5.9–6.5 M of ~24 M rows consumed
(a 0.25 pass; round 23's was 0.58 at 55 k steps — two learners sharing
one 4090 halve each one's rate). Both arms share it exactly; the
comparison is within seed. One asymmetry recorded: driver B's first two
gate cells ran on 23 threads while driver A was still training seed
151's control; B was stopped and its gates re-run after all training.

**Gate**: each net pilots `net-bchain` (det1 + attack chain + block chain,
the scored pilot the client's shape reduces to) vs `dflt` (the round-56
default), ladder seeds 43/97, 1 000 games × 12 sealed decks, paired.

| training seed | ctrl AUC | samp AUC | ctrl (g43 / g97) | samp (g43 / g97) | samp − ctrl |
|---|---|---|---|---|---|
| 43 | 0.8209 | 0.8178 | 50.0 / 50.2 | 50.6 / 49.8 | **+0.10** |
| 97 | 0.8116 | 0.8215 | 49.6 / 49.9 | 50.0 / 50.4 | **+0.45** |
| 151 | 0.7758 | 0.7996 | 50.1 / 50.0 | 49.6 / 49.3 | **−0.60** |
| 199 | 0.8434 | 0.8327 | 49.6 / 49.9 | 49.5 / 49.8 | **−0.10** |

**Pooled −0.04 over four seeds (sd 0.38), every cell ±0.6.** The
pre-registered reading: null again — sampling at the chains' micro-steps
is not the missing exploration, and the recorded remaining arm is
sampling under a NET-piloted generator, where the argmax fixed point is
the net's own. The AUC column is not comparable across arms (round 23's
caveat: the sampled arm's validation games contain exploration moves)
and swings 0.78–0.84 across seeds within an arm, the [[auc-seed-variance]]
band.

**Two things the run says beyond its own question.** (1) A net trained
on the round-56 default's self-play pilots the round-56 heuristic to
**exactly 50** as a scored pilot with both chains (eight control cells
49.6–50.2) — the standing "better predictor, not a better pilot" result,
now on a much stronger heuristic; the chains raised the floor the net has
to beat by ~8 points in two days without moving what the net adds on
top. The mcts-net-deep system reference (55.2 / 53.65) has still not been
re-read on this default. (2) Eight 250 k-game runs cost 2.5 hours
wall-clock on this machine with the machine mostly idle; the learner, not
generation, is the budget here, which inverts ML_PIPELINE's "generation
is the bottleneck by design" and is worth knowing before the next
training round is sized.

## Round 58 — the wide chain's pair move restricted: NO LOSS at −14.9 % wall clock, ADOPTED (2026-09-05)

The first perf candidate round 56 filed: the wide attack chain's pair
move priced `C(n, 2)` full-turn-cycle sims at *every* chain's first
step, though it was built for the empty-greedy overload, and cost +28 %
of the default's wall clock for its +0.5. Two restrictions as flags,
each keeping the overload board `attack_chain_wide_overloads_the_lone_
blocker_greedy_holds_against` pins (pre-registered in
`.ladder/run_r58_pairs.sh`; base `dflt56` = `round56_default()`,
frozen):

* `attack_pairs_empty_only` (`pairs-empty`): pairs only when greedy
  declared nobody.
* `attack_pairs_lazy` (`pairs-lazy`): singles first, pairs only when
  every single tied "finalize" — the overload's own definition; a single
  that wins grows the set and the second attacker is a single addition
  at the next step.
* both (`pairs-both`).

**Cost first** (step 0, one binary, sealed 200-game mirrors, arms
alternated, median of 5 per-rep ratios against `dflt56`): `pairs-empty`
0.872, `pairs-lazy` 0.893, `pairs-both` **0.851**. Chain sims per
searched declaration 3.20 → 2.19 / 2.48 / 2.18.

| leg (vs `dflt56`, sealed, 12 000 games a cell) | 43 | 97 | 151 | 199 | pooled |
|---|---|---|---|---|---|
| `pairs-empty` | 50.0 [49.9, 50.2] | 50.1 [49.9, 50.2] | 50.0 [49.9, 50.2] | 50.2 [50.1, 50.3] | +0.08 |
| `pairs-lazy` | 50.0 [50.0, 50.1] | 50.0 [49.9, 50.1] | 50.0 [49.9, 50.1] | 50.0 [49.9, 50.1] | 0.00 |
| `pairs-both` | 50.1 [49.9, 50.2] | 50.1 [49.9, 50.2] | 50.0 [49.9, 50.2] | 50.2 [50.1, 50.3] | **+0.10** |

Every cell's interval touches 50 and none sits below it: the
pre-registered "no loss — adopt the cheapest" reading, and `pairs-both`
is the cheapest. **Adopted**: `EvalWeights::default()` =
`round56_default()` + both flags. The client pilot does not carry the
wide chain and is unchanged; the net references are flagless.

What the cells say beyond the verdict: `pairs-lazy` is a strength no-op
to ±0.1 — when a single wins the first step, the pair it might have
preferred is reached by growth anyway — and `pairs-empty` leans
positive, i.e. the pairs beside a non-empty greedy declaration were, if
anything, buying an over-attack. The whole wide chain is therefore
worth its round-56 +0.5 at roughly half its round-56 cost.

**Cost, updated.** Sealed mirror per 12 000 games on this container's 4
cores (the r56 numbers were on 23 threads and are not comparable): the
new default runs at 0.851 of the round-56 default; against `gang` the
round-56 default was 2.1×, so the adopted default is ~1.8× `gang`.
`(-254)` (PERF) takes another 0.2 % off the same path.

**Next in this shape.** The chains' remaining cost is the attack chain
proper (3.17 sims a searched declaration, 45 % of searches on
empty-greedy boards where greedy's refusal is usually right): a cheap
pre-filter for the empty-greedy chain — skip it when no remaining
creature can connect or trade (the sim says "tie" on those) — is the next
candidate, gated the same way; then `attack_skip_open` re-read on this
default.

## Round 59 — the empty-greedy blocker gate: strength-neutral, cost-flat, NOT adopted; the census found the real waste (2026-09-05)

The candidate round 58 left at the top: the wide chain runs from an
empty greedy on 44 % of searched declarations and greedy's refusal is
usually right there. `attack_empty_gate` (profile `empty-gate`,
`.ladder/run_r59_emptygate.sh`, pre-registered) skips that chain when
the defender's untapped creatures that may block are at least as many as
this seat's untapped creatures — one blocker per attacker, nothing to
overload.

**Step 0 refuted it before the cells ran, twice.** Census on the r58
default (sealed, 2 400 games): 22 192 empty-greedy searches, the chain
proposed a set the menu lacked on 886 of them and won all 886; the gate
covers 3 316 of the searches — and **752 of the 886 wins**. It skips 15 %
of the chain's work and 85 % of what the chain finds. Paired wall clock
(5 reps, 200 × 12): **1.000 median**. The cells then read

| `empty-gate` vs `dflt` | 43 | 97 | 151 | 199 | pooled |
|---|---|---|---|---|---|
| | 49.9 [49.7, 50.2] | 50.0 [49.8, 50.3] | 50.2 [50.0, 50.5] | 50.4 [50.1, 50.6] | +0.12 |

— strength-neutral (so "the chain's argmax wins" on those boards are
not ladder wins; the sim's preference there is noise-level), and a
throughput device that buys no throughput is not adopted. The flag
stays off as the `empty-gate` control.

**What the census actually said.** `start reused` counts chains that
reached their start, and it was 32 014 against 50 768 searches: the
other 18 754 searches never built a chain at all, because the chain's
pool — every creature `may_declare_attacker` accepts — was **empty**.
An empty greedy under the wide flag is a one-candidate menu that the
r56 code sends to the sim before the chain says it has nothing to add,
and on 84 % of those boards every creature is summoning-sick, tapped or
barred. Each paid one full turn-cycle sim of "nobody" to feed an argmax
of one. Fixed as PERF `(-255)`: the pool is resolved ahead of the sims
(`attack_chain_pool`) and the empty case returns the menu as it stands.
Sealed, 1 200 games: searched declarations 25 384 → 16 060, outcomes
identical; callgrind −2.17 % Ir on the default, paired wall clock
0.984 median over 7 reps. The empty-greedy chain that remains runs on
1 876 searches per 1 200 games and wins 452 of them — the most
productive search in the bot per sim spent, which is the opposite of
what this round set out to prune.

**Rule that fell out.** Read a chain's `start reused` against its
`searched` before gating what the chain *decides*: the gap is the
searches that never reached a decision, and that is where the sims were
going.

## Round 60 — the open-board shortcut re-read on the round-58 default: NO LOSS at −4.1 % wall clock, ADOPTED on the default (2026-09-05)

`attack_skip_open` (`board_open_for_attack`: no opposing creature,
planeswalker or battle, so the greedy declaration is taken without a
sim) was read at `e725e5c2` on the `gang` base: −1.3 / −1.8 % wall clock
and −0.1 pt on 96 000 sealed games, filed as the opt-in `atk-open`.
Re-read here as `dflt-open` (the round-58 default + the flag,
`.ladder/run_r60_open.sh`, pre-registered) because the search it skips
has since grown to 3.3 menu sims plus 3.4 chain sims a declaration and
the creatureless board is 11.4 % of searched declarations (1 824 of
16 060 at 100 × 12, greedy winning 1 814 of them).

**Cost** (step 0, one binary, sealed 200 × 12 mirrors, 5 paired reps):
`dflt-open` **0.959** of the r58 default's wall clock.

| `dflt-open` vs `dflt58` | 43 | 97 | 151 | 199 | pooled |
|---|---|---|---|---|---|
| | 50.0 [49.9, 50.0] | 50.0 [49.9, 50.0] | 50.0 [49.9, 50.1] | 49.9 [49.8, 50.0] | −0.02 |

Every cell within ±0.08 and touching 50: the shortcut changes 10
declarations in 1 824, and the ladder cannot tell them from noise.
Cross-checked on the pools that carry attack-trigger creatures, because
the golden-trace decks (four Goblin Guides) moved three of five seeds:
`--decks cube` 50.2 [50.0, 50.3] / 50.0 [49.9, 50.2] (seeds 43/97,
3 200 games each) and `--decks fixed` 50.2 [49.8, 50.7] / 50.1
[49.6, 50.6] (1 600 each) — no loss there either.
**Adopted on the default only**: `EvalWeights::default()` =
`round58_default()` + `attack_skip_open`. The client pilot is built on
`block_gang_search` and keeps the sim's hold-backs (the Goblin Guide
case the r50-era reading found); the net references are flagless.

**Why the r50-era −0.1 did not reproduce.** That reading was on a
search a third the size, so the sim's rare correct hold-back weighed
more against a smaller saving; here the saving is 4 % and the cells are
the tightest in the program's record (the paired design's mirror
property again — 11 990 of 12 000 pairs play identically).

**Cost, cumulative for the run.** Against the round-56 default the
adopted default now runs at 0.851 (r58) × 0.984 (`(-255)`) × 0.959
(r60) ≈ **0.80** of its sealed wall clock, i.e. ~1.7× `gang` where it
was 2.1×, with both chains intact and no strength given up on any gate.
On `--decks cube` the same three read 0.750 × 0.977 × 0.939 ≈ **0.69**
— the cube boards are wider, so the pair move and the open board were
a larger share there. A fresh-seed sweep on the adopted default (8
primes × {all, cube}, 24 000 games) is clean, and the actor scaling
probe reads 96 % linear at 4 threads.

## Round 61 — the holdback menu capped at three: strength-neutral, cost-flat, NOT adopted (2026-09-05)

`attack_search` is 6 on the default: greedy, all-home, then greedy-minus-
one for the six lowest-toughness attackers. With the attack chain
growing declarations from nobody since round 55, the deep holdbacks
looked redundant. A census by menu index first (`CRAB_ATTACK_CENSUS`,
sealed, 2 400 games; "won" is the argmax, "offered" the searches with
that index on the menu):

| holdback | #1 | #2 | #3 | #4 | #5 | #6+ |
|---|---|---|---|---|---|---|
| won / offered | 2 060 / 14 470 | 1 262 / 14 470 | 282 / 7 384 | 48 / 3 402 | 18 / 1 540 | 10 / 698 |

Capping at three (`dflt-as3`, `.ladder/run_r61_holdbacks.sh`) drops 76
argmax wins in 28 940 searches and 5 640 of ~196 000 attack sims.
Paired wall clock **0.991 median / 1.000 mean** (5 reps) — inside the
noise; cells 49.9 / 50.0 / 50.0 / 50.0 vs `dflt` (pooled 49.98, every
cell within ±0.07). A device that buys no measurable throughput is not
adopted whatever the cells say (the round-59 precedent). The instrument
stays: the table above is the first per-index reading of the holdback
menu and it says the menu's cost is its first two holdbacks (offered on
every multi-attacker board, 3.3 candidates a search), which are also
where 90 % of its wins are — there is no cheap cut in this menu.

## Round 62 — the net system re-read on the round-56 heuristic: the net adds nothing in either role; the search alone is +2.5 (2026-09-05)

A reference measurement, not a gate (`.ladder/run_r62_system_reread.sh`,
pre-registered, one arm added after the first reading). Rounds 55–56
raised the heuristic default ~8 points, and every recorded net-vs-
heuristic level was read against controls that predate the chains: the
r48 line everyone quotes (55.2 vs `atk-sim` / 53.65 vs `gang`) is the
champion as the SCORED `net` pilot (r48 part B), and the lobby system
(64-iteration determinized search on the net leaf) had never been read
against a heuristic carrying the chains. Round 57's side finding — fresh
nets pilot the new default to exactly 50 — made the question urgent.

All cells vs `dflt` (the round-56 default) unless stated; sealed, paired;
search cells 500 games × 12 decks (±0.95), scored cells 1 000 (±0.6).

| arm | pilot | seed 43 | seed 97 | pooled |
|---|---|---|---|---|
| A | `mcts-client` — the lobby: 64/h3 search, net leaf, det1 + guard + both chains | 53.9 [52.9, 54.8] | 51.3 [50.3, 52.2] | **52.6** |
| F | `mcts-dflt` — the same search on the default's weights, MATERIAL leaf, no net | 53.6 [52.7, 54.6] | 51.1 [50.2, 52.0] | **52.35** |
| C | `net-bchain` — the champion as a scored pilot with both chains | 50.1 | 50.0 | **50.05** |
| B | `mcts-net-deep` — the recorded system, no chains | 47.6 | 49.6 | 48.6 |
| D | `mcts-client` vs `gang` / vs `atk-sim` (seed 43) | 59.3 / 61.4 | | |
| E | `net-bchain` vs `gang` / vs `atk-sim` (seed 43) | 59.7 / 61.8 | | |
| — | `dflt` vs `gang` / vs `atk-sim` (seed 43) | 59.2 / 60.5 | | |

**Reading.** (1) The search still adds on top of the chained heuristic:
+2.6 pooled, and the seeds disagree by 2.6 with disjoint intervals —
the same split in arm F, so it is the deck field, not noise. (2) **The
net's leaf is worth +0.25 of that** (A − F: +0.3 / +0.2, inside every
cell's ±0.95): the material eval at the leaves of a determinized
64-rollout search reads what the champion reads. (3) **The net as a
scored pilot is worth +0.05** on top of the chained heuristic (C), on
two seeds, matching the four fresh r57 nets. (4) The recorded system
without the chains now *loses* to the heuristic (B, 48.6): the r48
references are ~8 points stale, and against the old controls the
heuristic, the scored net and the search all read within a point of
each other (D, E, last row) — those controls are too weak to separate
anything any more; `dflt` is the only control that means something.

**So**: on the round-56 heuristic, the champion value net contributes
nothing measurable in either role it plays. The +2.5 the lobby pilot
holds over the client's heuristic is the search — determinized rollouts
with the material eval — not the net inside it. Two days of menu holes
(+8) did what fifty rounds of training could not, and the thing the net
was for (ranking near-identical lines the sims settle) is now done by
the sims themselves.

**Consequences, recorded rather than adopted.** (a) The lobby could
pilot `mcts-dflt` (search, material leaf) at no measured loss and lose
the net dependency, the safetensors load, the vocab freeze coupling and
the saturation fallback with it — a program decision, since the net is
also the client's belief redeal and the ladder's `net-*` reference
family. (b) `head_leaf` was queued as "the real fix" for the leaf bias;
arm F says the bias it would fix costs ≤ 0.25 today. Its premise needs
re-arguing before its training runs are spent. (c) The search's own
lever (iterations: r42 read 256 vs 64 = +2.4) is now cheaper to buy
with the material leaf — no net forward pass per rollout — and is the
next system-level gate. (d) The training program's remaining
representational claim is the deck net (60–62 % gates), untouched by
any of this.

**Corrections.** The memory/notes line "system = champion +
mcts-net-deep, 55.2 / 53.65" conflated two things: those numbers are
the scored `net` pilot; the search system's recorded level was the r26
adoption (56.1 / 54.4 vs `gang`, pre-blocking-fix). Both are replaced by
this table.

## Round 63 — the combat-window pickers: the shape filters were the hole; sim-priced removal ADOPTED (+0.25), sim-priced tricks null (2026-09-05)

The two instant-speed pickers in the combat window were still rule tables
after rounds 55–56: `pick_combat_trick` (post-blocks, both chairs: the
first pure pump that flips a fight, one (blocker, attacker) pair at a
time) and `pick_defensive_removal` (the defender, pre-blocks: the first
first-leaf destroy/damage that answers an attacker worth six units). Both
were given the r55/r56 treatment — every candidate priced by a walk to
the end of combat (`run_combat_window`), candidate 0 the status quo, a
strict improvement taken — as `trick_sim` and `removal_sim`
(`.ladder/run_r63_combat_spells.sh`, base `dflt56`).

**First reading: exactly 50.0 on every removal cell, 5 sims in 600 games
on the trick side.** Neither picker had anything to price. The window
census (new, on `CRAB_ATTACK_CENSUS`) ruled out the obvious cause: at the
post-block window the seat had an untapped mana source 80 % of the time
and an instant in hand 29 %; pre-blocks, 70 % and 29 %. A pool probe gave
the real one: **the sealed pools' instants do not have the pickers'
shapes.** Seed 43's 17 instants hold one pure pump and two first-leaf
removal spells; seed 97's 22 hold none and three. The rest are exile
(`Wander Off`), modal charms, +1/+1-counter pumps (`Efflorescence`),
pumps with riders (`Interjection`, `Masterful Flourish`), tap effects
(`Rapier Wit`), conditional damage (`Wilt in the Heat`: exile-if-dies
first, damage second) and mass pumps. The rule pickers had been dead for
the same reason — the rule trick acted **once** in 600 games, the rule
removal **never** — so the sim-priced versions, built on the same
generators, inherited a hole that was never in the pricing.

**Second reading, with `combat_instant_candidates`** — every affordable
instant in hand at every creature in the combat, plus the main-phase
enumerator's modal / X / untargeted shapes; the sim, not a filter, decides
(`cast_candidates` skips pure pumps by design, so the direct
creature-targeted casts are what carry Giant Growth):

| leg | acts / 600 games | sims | seed 43 | 97 | 151 | 199 | pooled |
|---|---|---|---|---|---|---|---|
| `removal-sim` vs `dflt56` | 26 | 288 | 50.3 [50.2, 50.5] | 50.3 [50.1, 50.5] | 50.2 [50.1, 50.3] | 50.2 [50.1, 50.3] | **+0.25** |
| `trick-sim` vs `dflt56` | 89 | 562 | 50.3 [50.1, 50.6] | 49.4 [49.0, 49.7] | 50.2 [49.9, 50.5] | 50.3 [50.0, 50.5] | +0.05 |

**Removal adopted** (the r50 replicated-small rule: every cell's interval
clears 50 at ~0.04 casts a game — the rare class the mirrors resolve),
into the default and `client_pilot()`. **Tricks null** and off: the
picker fires three times as often and nets nothing, with one seed
negative. The pre-registered reading for that: a walk that ends at end of
combat prices the fight but not the card — a trick spent on a marginal
exchange is a trick not held for the one that decides the game — and
that is a horizon problem, not a candidate problem. The removal window
escapes it because a removal spell answering an attacker is the exchange
it was held for.

**The lesson, filed above the result.** Round 56's +5.8 was "a sim-priced
chain on a bare menu"; this round says *check the candidate generator
before the pricing*: both rule pickers had zero incidence in this pool
and nobody knew, because incidence was never read. The other two
instant-speed rules — `pick_stack_response` (58 acts / 600 games) and
`pick_ability_counter_response` (0) — are counted now too; the
counterspell decision is the remaining rule-shaped window, at 0.1 casts a
game.

**Also in the census** (both pools, `dflt56` mirror): trick windows have
an instant in hand 29 % / 47 % (sealed / cube) and mana up 80 % / 85 %;
removal windows 29 % / 45 % and 70 % / 77 %. The old "the bot taps out on
its own turn, so instant-speed play is dead" story (`main_phase_action_with`'s
1 366-window count) is no longer true of the default; the mana is there,
the shapes were not.


## Round 64 — search depth on the material leaf: 64 / 128 / 256 = 52.35 / 54.75 / 55.25 and the lobby goes net-free at 256; the lean wide chain no loss at −16 % (a replication of the concurrent round 58, folded into it); sim-priced counterspells null (2026-09-05)

Three cells from the round-62/63 findings, one build
(`.ladder/run_r64_depth_lean_counter.sh`, base `dflt63` = the frozen
round-63 default).

**B. The lean wide chain** (`attack_chain_lean`, profile `atk-lean`; read
at tip `51a29c3f8`, before the rebase onto the concurrent rounds 58–61).
The wide chain's pair move (r56, +0.5) fired at every chain's first step
— `C(n, 2)` full-turn-cycle sims — while it was built for the
empty-greedy overload; the wide chain was a fifth of the default's
wall-clock. Lean restricted the pair move to chains whose greedy declared
nobody. Gated for no loss: **50.0 / 50.1 / 50.0 / 50.2** vs `dflt63` on
seeds 43/97/151/199, every cell inside ±0.3 (5 700+ of 6 000 pairs exact
mirrors), and the uncontended sealed mirror **9.2 s → 7.7 s** per 12 000
games. The same restriction had landed concurrently as round 58's
`attack_pairs_empty_only` (`pairs-empty`: 50.08 pooled on the same four
seeds; −14.9 % together with `pairs-lazy`). This reading replicates it,
and the flag was folded into round 58's at the rebase: the default
carries `attack_pairs_empty_only` + `attack_pairs_lazy`, not
`attack_chain_lean`, and the pre-rebase re-bless of golden seed 3 went
with the flag. Two sessions built the same restriction from the same
census line within a day — the reason the branch's rule is to fetch and
rebase before starting, and to push the hour a round lands.

**C. Sim-priced counterspells** (`counter_sim`, profile `counter-sim`):
"let it resolve" against each affordable counter, both priced by the
main-phase outcome walk (`evaluate_action_sequence`, combat-aware), cast
on a strict improvement. Census: the rule cast 58 counters per 600 games,
the sim 48 (91 sims) — it holds more. **50.3 [50.1, 50.5] / 50.0 [49.9,
50.2] / 50.0 [50.0, 50.1] / 50.2 [50.0, 50.3]**, pooled +0.12, two cells
straddling — null, off. The last rule-shaped instant-speed window; at
0.1 casts a game it could never have been worth more than removal's
quarter point, and it is not.

**A. Search depth on the material leaf** (`mcts-dflt-128` /
`mcts-dflt-256` vs `dflt`, 500 games × 12 decks a cell, ±0.95; the
64-iteration reference is round 62's `mcts-dflt`):

| iterations | seed 43 | seed 97 | pooled | over 64 | cell wall-clock |
|---|---|---|---|---|---|
| 64 (r62) | 53.6 | 51.1 | 52.35 | — | ~700 s |
| 128 | 55.5 [54.6, 56.5] | 54.0 [53.1, 55.0] | **54.75** | +2.4 | 1 345 / 989 s |
| 256 | 56.2 [55.2, 57.1] | 54.3 [53.4, 55.3] | **55.25** | +2.9 | 2 700 / 1 964 s |

Doubling 64 → 128 buys +2.4, the same figure round 42 read on the net
leaf; 128 → 256 buys +0.5 more, consistent on both seeds but inside each
cell's interval — the budget is flattening at horizon 3. Per searched
decision, single-threaded, 256 is roughly half a second (2 700 s × 23
threads over 6 000 games, ~15 searched main-phase decisions a game).

**The lobby pilot (item 3): net-free search at 256.** `lobby.rs` now
builds `MctsBot { iterations: 256, horizon_turns: 3, weights: default }`
unconditionally — the pre-registered "256 clearly above 64" reading —
and stops reading the net. Against the round-63 default that is 55.25
where the round-54 lobby (`mcts-net-deep` on the net, no chains) reads
48.6 (r62 arm B): about +6.5 for the lobby in two days, all of it the
chains and the depth, none of it the net. The server still loads the
champion for the `net-*` ladder family and the belief redeal; `mcts-client`
keeps the old shape on the ladder. What is left on the search side is
horizon (3 turns) and the r29 knobs, all measured null on the net leaf and
never re-read on the material one.

## Round 65 — the greedy attack filter's holes: the client's suicide attacks, a guard for greedy, and the client moved to the lobby pilot (2026-09-06)

**The report.** From client games: the bot "doesn't calculate flying vs
trample correctly during attacking" and "suicides attackers for no
reason, even outside flying vs trample cases". Both true, three
mechanisms.

**The evidence** (forty client games of 2026-09-01,
`replays/replay-17882*.jsonl`, scanned by attack outcome). Bot: 106
unblocked, 5 bounced, 3 kills, 9 trades, **7 died for nothing**; human:
106 / 1 / 6 / 19 / 3. Three games hold the seven. Game 7 turn 20: six
attackers into six untapped blockers, four dead for two — Strife Scholar,
two Spirit Mascots and a Spirit token into a 7/7 Rancorous Archaic, a 5/3
Shopkeeper's Bane, a 4/5 Blech and a countered Pensive Professor, an
all-in that read as lethal on raw power. Game 5 turn 26: a 2/1 Inkling
into an untapped 5/5 Emeritus of Ideation, both fliers. Game 7 turn 12: a
2/2 Aziza into a countered Professor. Game 25 turn 14: a 4/4 Startled
Relic Sloth into a Professor pumped by Quandrix Charm — the trick blind
spot, unchanged by anything here. "Flying vs trample" is Rancorous
Archaic, which has reach as well as trample, and the bot's fliers went
into it.

**The client was two generations behind the lobby.**
`crabomination_client/src/menu.rs::local_bot` built
`MctsBot { 64, net_eval_det1 }` behind the champion net — no chains, no
saturation fallback, and the net leaf the r40/r44 census showed biased on
settled combats — while the lobby moved to the net-free 256-iteration
search in round 64. (An earlier statement in this session that the client
carried the chains was wrong: `net_eval_det1` is flagless.)

**The holes in greedy** (`pick_attacks_inner`). (1) The suicide filter
reads `max_ground_blocker_power` — non-flying blockers only — and skips
fliers outright (`!flying && …`): a flier is never held from a bigger
flier or a reach creature, and a ground attacker is never held from an
opposing flier that can block it. (2) Trample and lifelink return "safe"
before the filter runs. (3) `lethal_swing = total_raw_power >= opp_life`
subtracts no blocker, and `racing` (our clock strictly faster, inside
five turns) sends everything.

**The probe** (hand-built boards; the greedy declaration, the default's
scored pick on the material leaf, and the client's net-leaf pick with the
champion loaded):

| board | greedy | `dflt` | client (det1, net) |
|---|---|---|---|
| 2/1 flier vs untapped 5/5 flier | attacks | holds | holds |
| 1/1 flier vs 7/7 reach trampler | attacks | holds | holds |
| 4/4 trample vs 6/6 | attacks | holds | holds |
| 2/2 lifelink vs 5/5 | attacks | holds | **attacks** |
| four 2/2 vs four 3/3 at 8 life | all four | holds | holds |
| 2/2 + 4/4 vs one 3/3 at 10 life, racing | both | 4/4 only | **both** |
| 2/2 vs 3/3 (control) | holds | holds | holds |

The material-leaf sims correct every board — the holdback menu and the
chain do the work greedy fails to do. The net leaf leaks two on clean
boards and more on real ones (the r40 bias; saturation at lopsided life),
and the holdback menu (greedy, greedy-minus-one, none) cannot express
"hold four, send two", which is the game-7 shape.

**Fixes.** (a) `local_bot` now builds the lobby's
`MctsBot { 256, h3, EvalWeights::default() }`; the client's net loader and
its `CRAB_NET` path are gone; README updated. (b)
`EvalWeights::attack_blocker_guard` (profiles `atk-guard`,
`mcts-guard-256`): `attack_is_safe_guarded` judges each attacker against
the blockers that can legally block it (`blocker_can_block_attacker`); a
blocker that kills it and survives it holds it back, racing or not; a
trade is held unless racing or the attacker outmuscles the biggest
eligible blocker (the flagless rule's shape); lethal is the damage
through every untapped blocker chumping the biggest attacker it can;
trample and lifelink earn nothing; deathtouch, menace, indestructible and
a shield counter keep their exemptions; first strike on either side is
counted. Threaded as `pick_attacks_w(state, seat, w)` through the menu's
start, both combat sims and the rollouts (`HeuristicBot::with_weights`),
so a gate reads the whole effect — greedy is also the declaration both
seats take inside every sim. Anything the guard holds, the chain can
re-add on a priced sim. Pinned by
`attack_blocker_guard_holds_the_replay_suicides` (seven hold shapes, four
keep shapes; the flagless greedy's recorded behaviour pinned beside it).

**Gate** (`.ladder/run_r65_attack_guard.sh`, pre-registered: stage 1
`atk-guard` vs `dflt` on four seeds, no-loss to adopt on the default;
stage 2 `mcts-guard-256` vs `dflt` on seeds 43/97 against round 64's
56.2 / 54.3, ±1 = neutral for the search): **Stage 1 (heuristic level, sealed, 12 000 paired games a cell):** `atk-guard` vs `dflt` **50.4** [50.0, 50.9] / **50.8** [50.4, 51.2] / **50.6** [50.1, 51.0] / **50.5** [50.0, 50.9] on seeds 43/97/151/199, pooled +0.58, every cell's interval at or above 50 (two touching, two clear) — the pre-registered adopt reading. Cost: the paired sealed mirror at **0.739×** the default's wall clock (−26 %). The attack census says why both: under the guard greedy wins 71.2 % of searched declarations (50.6 % on `dflt`), "nobody" wins 9.0 % (22.9 %) and a holdback 7.4 % (13.0 %), at 2.72 candidates a search (3.35) — the sims had been spending most of their corrections undoing greedy's suicides, and every such correction cost a one-turn-cycle sim per holdback. The intervals are ±0.45 rather than the ±0.1 a heuristic-level flag usually gets: the guard changes greedy on BOTH seats inside every sim, so fewer pairs stay exact mirrors.

**Stage 2 (the client's shape, sealed, 500 games × 12 decks a cell):**
`mcts-guard-256` vs `dflt` **55.2** [54.2, 56.1] / **53.0** [52.1, 54.0]
on seeds 43/97, against round 64's `mcts-dflt-256` vs `dflt` of 56.2 /
54.3 — **−1.0 / −1.3**, both at or past the pre-registered −1 line, so
the guard is **PARKED off the default**: the lobby and the client run
`EvalWeights::default()` under the search, which is exactly where it
reads down. The flag stays as `atk-guard` / `mcts-guard-256`.

Two caveats on that read, recorded rather than argued around. The
reference is stale: round 64's cells were taken on the round-63 default
plus the lean chain and an engine six perf passes older, and each side of
the comparison is a ±0.95 cell, so a −1.0 / −1.3 pair is suggestive, not
proven — the clean instrument is a paired `mcts-guard-256` vs
`mcts-dflt-256` A/B, twice the cost of these cells. And the two stages
disagree in a way that has a mechanism: the scored pilot's search
corrects greedy with one-turn sims, so a better greedy saves it sims and
suicides; the 256-iteration search plays out three turns under
`HeuristicBot::with_weights` on BOTH seats, and a rollout opponent who
never suicides makes every line look harder than the real one, the same
lesson as r44's settlement bias — the search was calibrated against
greedy's holes.

**What the user gets.** The client now faces the lobby pilot, which the
probe table shows correcting every suicide shape on its own sims, and
which round 64 put 55.25 over the heuristic. The seven-in-130 replay
suicides were the old pilot's: net leaf, no chains, a holdback menu that
cannot hold four and send two. The trick blind spot (game 25) is the
standing open lead. Next in shape, in order: the paired search-level A/B
above; then a rollout-policy read on its own (the guard in the rollouts
only, greedy unchanged at the root) to separate the two mechanisms.


## Round 66 — deck-work by-products: `converge_lands` −3.5 on its own deck, a stun-counter X hold −1.4, an own-graveyard pick that never fired, and a gauntlet for one list vs deep-pool bots (2026-09-06)

Not a bot round by design: the user asked for their SOS converge sealed
list to be improved against 9-20 pack bot opponents, with the bot fixed
where the replays showed it wrong. The deck side is in
`.ladder/deckwork/REPORT.md` (pre-registration `PLAN.md`, run `JOURNAL.md`,
every cell `results.txt`): the 46-card list went 40.8 → 66.7 on a fixed
24-deck field (`deck_gauntlet`, 24,000 games a cell) and 35.4 → 63.2 under
the lobby's 256 search, 72 % head to head, 65 vs 38 on a held-out field.
The bot side, measured the house way (deck seat on the gauntlet at
24,000 games x 2 seeds; sealed-ladder mirror `--a FLAG --b dflt`, 500 x 12,
seeds 43/97):

- **`converge_lands` (off since it was written) reads −3.5 on the converge
  deck itself** (36.85 / 37.60 vs 40.55 / 41.00). Colour-diversifying land
  drops lose to pip coverage even here. Stays off; now a measured negative.
- **`stun_x_hold`** (new, off): skip an X creature's cast while it would
  enter with stun counters — Slumbering Trudge was cast for X=0 on turn 2-3
  in 44 % of its casts (1,200 replays). **−1.4** (59.44 / 60.19 vs 60.83 /
  61.39); ladder mirrors 50.0 (zero incidence) and 49.7 ±0.26. The early
  tapped 6/6 is right as the bot plays both sides. Parked.
- **`own_graveyard_picks`** (new, off): `decide_choose_cards`'s graveyard
  branch was the hostile-exile reading (opponents' cards only), so an
  optional "choose up to N" over the bot's OWN graveyard — Divergent
  Equation returned 0 cards in 221 of 221 casts; Bind to Life's "put a
  creature from among them" — moved nothing. Fixed and unit-tested;
  **zero incidence** on every gating pool (gauntlet identical to the
  hundredth, both ladder mirrors 50.0 with every pair split). A
  correctness change with no measured win: left off per the
  pre-registration, recommended for adoption as a correctness change.
- Confirmed, not new: converge payment maximises colours (X 3-4 with the
  deck's 4-5 colours); suicide attacks are 10-12 % of attacks on both
  seats under the 256 search (round 65's hole).
- **The converge trio (later the same day, the user's "build the fixes").**
  Three more flags, same gate (deck seat on the gauntlet at 24,000 games x
  2 seeds; sealed mirrors 500 x 12 x 2 seeds), results in
  `.ladder/deckwork/results6.txt`:
  - **`trick_modes_combat_only` — ADOPTED, +3.6** (60.87 / 60.70 vs 57.25 /
    57.14) on the list that plays Quandrix and Witherbloom Charm; identical
    to the hundredth on a list with no such instant; mirrors 50.0 (zero
    incidence) and 50.2 ±0.30. An instant's until-end-of-turn stat mode
    leaves the main-phase and end-step enumeration and `pick_combat_trick`
    learns modal instants and the base-P/T shape. 1,200 replays had the
    charm's 5/5 mode cast precombat 126 of 163 times and 86 times at the
    opponent's end step. Control `trick-modes-off`.
  - `converge_rarest` (seat flag like `smart_tap`): the diverse auto-tap
    gives a dual the fresh colour with the fewest other untapped sources.
    18 % of the deck's converge casts paid a colour short under the
    W-U-B-R-G-first rule; the fix pays it (unit test: 4 colours off Paradox
    Gardens + Island + Swamp + Swamp + Shattered Sanctum, not 3) and reads
    **+0.05**. Correctness, kept as an opt-in.
  - `converge_fetch`: a new colour outranks a covered one in
    `rank_library_search` once every pip in hand is covered. **+0.06** with
    the seeds disagreeing in sign; off.
  - Lesson: the replay counts were right about all three (a colour short
    in 18 % of casts, Forest in 86 % of fetches, the pump at end step) and
    only one of them was worth win rate. Payment and fetch colours move X
    by one on a fifth of casts; the charm's window moved a whole card.
- Instrument: `deck_gauntlet` (one list vs `random_sealed_opponent_packs`
  decks, paired, pooled; `--replays` uses the server path and tags each
  replay to its game) and `scripts/replay_scan.py`. The scored pilot is a
  faithful screen for the search pilot here: the first +16.4 step read
  +16.3 under search, the total +26.0 read +27.8.

## Round 67 — the auto-target picker aimed hostile player slots at the caster; four flags adopted (2026-09-06, evening)

Found while answering "why does the gauntlet rate Arcane Omens, Divergent
Equation and Traumatic Critique badly": `auto_targets_for_effect_all_slots_kicked`
(and the triggers' `auto_extra_distinct_slot_targets`) tried the **caster
first for every player slot**. Right for "target player draws" (Mathemagics,
Cost of Brilliance, Homesickness), wrong for discard and damage. Both pilots
build their candidate list through that picker, so the search never saw the
other player: in 1,200 converge3 search-pilot games Arcane Omens made the
caster discard in 98 of 113 casts (0 opponent discards), Traumatic Critique
and Together as One dealt their X to the caster's face on every cast (455 /
616 damage), while the 24 opponent decks self-targeted 12 times in total.
The scored pilot did the same (192-game probe: 18/24 Omens, 151 damage / 46
Critique). Divergent Equation was cast at X=0 in 286 of 439 casts and its
pick returned nothing (`own_graveyard_picks` off — a flag that had only ever
been gated on lists that never fire it).

Built, gated, adopted (`.ladder/deckwork/r3/`, gauntlet = deck seat vs the
24 deep-pool builds, 500 pairs x 24 x seeds 43 / 97, opponents `dflt`):

| flag | converge3 (46 cards) | converge4 | sealed mirrors 43 / 97 |
|---|---|---|---|
| default before | 43.20 / 43.95 | 66.36 / 67.10 | — |
| `hostile_player_targets` (seat flag, both pickers, pushed to search seats too) | 51.26 / 51.79 (**+8.0**) | 68.58 / 68.95 (**+2.0**) | 50.4 / 50.5 (24:0, 37:8 sweeps) |
| `player_target_arms` (the other player as a cast-time arm) | 47.99 / 48.68 (+4.8) | 66.02 / 66.75 (−0.3) | **51.7 / 51.7** (129:28) |
| both | 50.99 / 51.47 | 68.24 / 68.84 | 51.7 / 51.7 |
| `own_graveyard_picks` alone | 44.00 / 44.91 (+0.9) | identical | 50.0 (zero incidence) |
| + `skip_noop_x0` | 44.28 / 45.14 (+1.1) | identical | 50.0 |
| all four (**the round-67 default**) | **52.14 / 52.65** | **68.24 / 68.84** | 51.7 / 51.7 |

The arm's first cut cost −0.5 beside the seat flag because `score_candidate`
priced "the opponent" at 4 units and "the caster" at 1 for every player slot,
so the "they draw X" arm of Together as One outranked the right one in a
third of casts (82 of 227 cards in a converge4 probe); the arm's term now
reads the slot's polarity (4 of 233 cards after). Beside the seat flag the
arm is −0.3 on the converge lists (noise) and +1.2 on the sealed mirrors —
it finds what the hostile-shape classifier cannot express (a loot pointed at
a low opponent, among others). Control: `round67_off` (`r67-off`,
`r67off`, `mcts256-r67off`). Tests: `hostile_player_slots_aim_at_the_opponent`,
`player_target_arm_offers_the_other_player`,
`player_target_arm_keeps_a_gift_on_the_caster`, `x_zero_no_op_casts_are_pruned`.

Search pilot (mcts256 both seats, converge3, 1,200 games with replays):
**48.42 ±1.47 with all four vs 39.17 ±1.45** without (+9.3, the scored
pilot's +8.8). In those replays Arcane Omens made the opponent discard 526
cards over 179 casts (self in 10), Traumatic Critique dealt 901 to the
opponent's face and 101 to its own, Together as One 887 across with 83 % of
its draws kept — the residual self-picks are the search taking the offered
arm in some states, not the picker, and are the next thing to read.

Deck rerun under the new default: converge4 stands (screen 68.21 / 68.76,
held-out 66.24 / 66.62, search pilot 66.58 ±1.40, duel vs the 46-card list
60.3 %); Together as One is now the deck's best card by WR-when-seen.

Not verified: the same slot shape sits on 129 STX cards and 88 of the modern
deck set (Electrolyze, Forked Bolt, Crackle with Power …). If the cube ladder
pools carry them, the round ≤66 ladders had bots bolting their own faces;
the seat flag now covers every pool, but no cube reading was taken here.

## Round 68 — the attack sim's main-phase casts capped at one: NO LOSS at −14 / −16 % wall clock, ADOPTED on the default (2026-09-07)

The `(-275)` context read of the cube default (PERF candidates, "THE
NEW CUBE DEFAULT") left one lever and filed it as bot-side: the sim's
own casts were 17.2 % of the run, and 33 sim passes a sim against
sealed's 13.2. `simulate_attack_outcome_once` plays a turn cycle with
both seats' spell layer live (`attack_sim_spells`), and from a main
phase that layer casts the best static-ranked candidate, resolves it,
re-enumerates and casts the next — 2.35 main-phase casts a sim on cube,
1.74 on sealed (`accept_on` under `sim_spell_action_inner`, six-game
dumps at the round-67 tip). `sim_main_cast_cap` caps those casts per
sim; tricks, removal and stack responses stay uncapped — they are the
combat information the sim exists for, where the main-phase casts stand
in for "that mana will be spent on something". Three arms
(`.ladder/run_r68_simcast.sh`, pre-registered, base `dflt` = the
uncapped round-67 default), one `profiling-fast` binary.

**Cost** (step 0, 200 × 12 mirrors, 5 paired reps, median wall/`dflt`):

| arm | sealed | cube | sim main casts (cube six-game dump) |
|---|---|---|---|
| `sim-cast0` | 0.730 | 0.753 | 0 |
| `sim-cast1` | **0.864** | **0.837** | 4,928 (was 11,030) |
| `sim-cast2` | 0.926 | 0.940 | 8,126 |

**Strength** (sealed mirror `--a ARM --b dflt`, 1,000 × 12 = 12,000 games a cell):

| arm | 43 | 97 | 151 | 199 | pooled | verdict |
|---|---|---|---|---|---|---|
| `sim-cast0` | 49.0 [48.5, 49.5] | 48.9 [48.5, 49.4] | 49.3 [48.9, 49.8] | 49.1 [48.7, 49.6] | 49.08 | **loss** — every cell wholly below 50; parked |
| `sim-cast1` | 50.0 [49.6, 50.3] | 50.1 [49.7, 50.4] | 50.2 [49.8, 50.6] | 50.1 [49.7, 50.4] | 50.10 | no loss |
| `sim-cast2` | 50.0 [49.7, 50.2] | 50.0 [49.8, 50.2] | 50.3 [50.1, 50.5] | 50.1 [49.9, 50.3] | 50.10 | no loss |

Cross-checks for `sim-cast1`: `--decks cube` 50.6 [50.1, 51.1] / 50.2
[49.6, 50.8] (seeds 43 / 97, 3,200 games each), `--decks fixed` 50.4
[49.3, 51.5] / 50.1 [49.1, 51.1] (1,600 each). `sim-cast2` on cube 50.1
/ 49.8.

**Adopted: `Some(1)`, the cheapest cap with no loss** — the
pre-registration said "the cheapest cap that passes", which is the
throughput gate's purpose (round 58 took the cheapest no-loss arm the
same way). The first cast is the information: with it the sim still
sees the opponent deploy their best card and our own post-combat play;
what the second and third casts add is a re-enumeration and a
resolution each, and the ladder cannot tell the boards they produce
from the ones they don't. Zero casts loses a point: the sim then never
sees the crack-back creature or the removal cast from a main phase, and
every hold-back is priced against an empty hand. `EvalWeights::default()`
= the round-67 default + `sim_main_cast_cap: Some(1)`. Control
`sim-cast-off` (`sim_main_cast_off()`); `sim-cast0` / `sim-cast2` stay as
arms. The client pilot is built on `net_tail_guard_on` and is untouched;
the training actors run the default and pay the ratio above.

**Cost, cumulative.** Against the round-56 default the adopted default
now runs at ≈ 0.80 (rounds 58–60, `(-255)`) × 0.864 ≈ **0.69** of its
sealed wall clock; on cube the round-66 `trick_modes_combat_only`
adoption had raised the six-game Ir 38.5 % (different games), and this
round takes 0.837 of that. Golden traces re-blessed (the default's
declarations move, the round-58 precedent); `--bench` (`gang`, `fixed`)
untouched. Ir, the tip dumps and the actor reading are in PERF's Log
under round 68.
## Round 69 — the value net retrained on post-round-67 self-play: the null is the idea, not the data; on a fair pilot the old nets read +1 scored and +4 to +5 as the search leaf (2026-09-07)

(Numbered 69 at push time: the concurrent perf session landed its round 68 —
the attack-sim cast cap — while this round ran. Every cell below ran on the
**round-67 default**, i.e. without that cap; `dflt` / `mcts-dflt-256` here
mean the pre-cap default.)

`.ladder/run_r68_retrain.sh` (pre-registered). Two things had never been
true of any training run: the actors' picker aimed hostile player slots at
the caster (round 67), and `play_recorded_game_mcts` never pushed the engine
seat flags onto the players at all — so even a post-fix actor would have
kept the caster-first picker. Both fixed; the actor now pushes `smart_tap`,
`converge_rarest` and `hostile_player_targets` from its pilot weights, as
`recommend` and `deck_gauntlet` do. Four seeds on the round-23 recipe
(`--actors 3`, 250 000 games, ~18 min a seed on the 4090).

The gate pilot is new too: **`net67` = `dflt` + the net leaf, nothing
else.** Every earlier `net*` profile chains from `block_gang_search`, four
adoptions behind the default (pair moves, sim-priced removal, the trick
window, round 67), so a net gated as `net-bchain` always played a weaker
heuristic than its control in every way but the leaf — round 62's "+0.05"
was read on that profile. Search twin: `mcts-net67-256` vs `mcts-dflt-256`.

| training seed | fresh AUC | old (r57 ctrl) AUC | fresh `net67` vs `dflt` (g43 / g97) | old `net67` vs `dflt` | fresh − old |
|---|---|---|---|---|---|
| 43 | 0.808 | 0.821 | 50.3 / 50.5 | 50.3 / 51.4 | −0.45 |
| 97 | 0.803 | 0.812 | 50.0 / 51.3 | 51.0 / 51.4 | −0.55 |
| 151 | 0.788 | 0.776 | 50.3 / 51.1 | 50.9 / 51.3 | −0.40 |
| 199 | 0.824 | 0.843 | 50.0 / 51.2 | 50.7 / 51.6 | −0.55 |
| pooled | | | **50.59** | **51.08** | **−0.49 ±0.10** (t, 4 seeds) |

1 000 games x 12 sealed decks per cell (±0.6), paired within training seed.

**Readings.** (1) Fresh − old is −0.49 ±0.10, every seed the same sign:
retraining on clean data did not help and cost half a point — by the
pre-registration, the null is the idea. Whatever the leaf is worth, it was
not the self-targeting rows that hid it. (2) The by-product the round did
not pre-register but eight cells agree on: on the fair pilot the OLD nets
read **+1.1** over the default (50.3–51.6, seven of eight intervals clear
of 50), and the fresh ones +0.6. Round 62's "+0.05" measured the net on a
profile that spotted the control four adoptions, and understated it by
about a point. Not adopted — a scored pilot is not the lobby — but it
replaces the round-62 number as the standing scored reading. (3) Why fresh
< old is open: AUCs are not comparable across regimes (three of four old
nets are higher, the r23 caveat cuts both ways), and the fresh actors play a
different game (arms on, hostile slots across). A run of the OLD recipe on
the NEW actors minus the seat-flag push would split "regime" from "data".

**Search cells** — the net as the leaf of the 256-iteration search on the
default's weights (`mcts-net67-256`) vs the same search on the material
leaf (`mcts-dflt-256`, the lobby pilot since round 64); 500 games x 12
sealed decks, ±0.95, ~64 min a cell on 22 threads:

| leaf | seed 43 | seed 97 | pooled |
|---|---|---|---|
| fresh net, training seed 151 (the best scored fresh) | 52.5 [51.6, 53.4] | 55.1 [54.2, 56.0] | **+3.8** |
| old net, r57 ctrl training seed 97 (the best scored old) | 53.0 [52.1, 53.9] | 56.2 [55.3, 57.1] | **+4.6** |

**Reading (4).** Inside the search the leaf is worth **four to five
points**, on both seeds, with either net — the largest system-level
reading since the chains, and fifteen times round 62's +0.25. Round 62
read the leaf at 64 iterations on a profile that lacked four adoptions,
and rounds 62/64 sent the lobby net-free on that number. The difference
is the fair profile and the depth: a deeper search leans harder on its
leaf, and the material eval is what the sims already price, so the net
only separates lines the sims tie. Old ≥ fresh again (+0.8, inside ±0.9),
so the data question is closed the same way at the search level.
**Recorded, not adopted**: the lobby's pilot is a program decision (the
net dependency, the safetensors load, the vocab freeze coupling come
back). The recommendation is `mcts-net67-256` on the committed champion: read on
the same two cells, `nets/champion.safetensors` (the round-20 net) is
**53.0 [52.1, 54.0] / 55.5 [54.6, 56.4]**, pooled +4.25, between the fresh
net's +3.8 and the best old net's +4.6 — all three inside one another's
±0.65, so no champion swap is needed and the adoption is one line in
`lobby.rs`. Timing: a 256-search cell of 6 000 games is ~64 min on 22
threads, the champion's the same, so the leaf costs no measurable wall
clock at this depth (the forward pass was vectorized in perf pass 41).

## Round 70 — the attack chain skipped when the menu alone picked greedy: NO LOSS at −16 / −13 % wall clock, ADOPTED on the default (2026-09-08)

The search census at the run's tip (PERF candidates, "THE ATTACK / BLOCK
SEARCH CENSUS"; `CRAB_ATTACK_CENSUS=1`, sealed dflt mirror, 1,200 games,
seed 43) said the attack chain had come to out-sim the menu — 52,224 chain
sims against 49,464 menu candidates over 14,572 searches, 3.58 a search —
and a one-line extension of the census (chain wins split by what the menu
alone would have chosen) said where its wins were: of the 2,616 searches
where the chain proposed a novel set, the menu alone had picked greedy on
1,218 and the chain won 642 of those (4.4 % of all searches), nobody on
992 and the chain won all 992, a holdback on 406 and it won 238. So the
gate `attack_chain_skip_greedy`: run the chain only when the menu's own
argmax (greedy winning ties, `choose_scored`'s deterministic branch, read
inline so a sampling actor draws nothing extra) is not a **non-empty**
greedy — the empty-greedy board stays the wide chain's (round 56), which
the first cut of the arm had wrongly skipped and
`attack_chain_wide_overloads_the_lone_blocker_greedy_holds_against` caught.
One arm (`.ladder/run_r70_chainskip.sh`, pre-registered, base `dflt` = the
round-68 default), one `profiling-fast` binary.

**Cost** (step 0, 200 × 12 mirrors, 5 paired reps, median wall/`dflt`):

| arm | sealed | cube |
|---|---|---|
| `chain-skipg` | **0.841** (per-rep 0.841 / 0.860 / 0.828 / 0.865 / 0.835) | **0.870** (0.833 / 0.870 / 0.929 / 0.909 / 0.833) |

**Strength** (sealed mirror `--a chain-skipg --b dflt`, 1,000 × 12 = 12,000 games a cell):

| arm | 43 | 97 | 151 | 199 | pooled | verdict |
|---|---|---|---|---|---|---|
| `chain-skipg` | 49.9 [49.6, 50.1] | 50.0 [49.8, 50.2] | 50.1 [49.8, 50.3] | 50.3 [50.1, 50.5] | 50.08 | no loss |

Cross-checks: `--decks cube` 49.8 [49.5, 50.2] / 50.0 [49.6, 50.4] (seeds
43 / 97, 3,200 games each), `--decks fixed` 49.9 [49.4, 50.3] / 50.1 [49.7,
50.4] (1,600 each). (The first cut, which also skipped the empty-greedy
chain, read 0.866 / 0.907 and 50.35 pooled — every cell at or above 50.2 —
but broke the round-56 board; the corrected arm is what was adopted.)

**Adopted.** `EvalWeights::default_const()` carries
`attack_chain_skip_greedy: true`; control `chain-skipg-off`
(`attack_chain_skip_greedy_off()`, the round-68 default); `chain-skipg`
stays as the arm name. What the gate removes is the chain on the ~half of
searches where the menu already settled on attacking with greedy's set —
the chain's proposals there won the sim's own metric 53 % of the time they
were offered, and the ladder cannot tell those declarations from greedy's.
The training actors run the default and get the ratio above; the client
pilot is untouched. Golden traces unmoved on all seven seeds — none of the
seeded games reaches a search the gate changes (the suite read 19,285 /
0 / 5 with no re-bless); `--bench` (`gang`, `fixed`) untouched.

**Cost, cumulative.** Against the round-56 default the adopted default now
runs at ≈ 0.69 (rounds 58–60, `(-255)`, round 68) × 0.841 ≈ **0.58** of
its sealed wall clock. Six-game Ir and the tip dumps are in PERF's Log
under round 70.

## Round 71 — the block chain gated on the menu's outcome: LOSS on all three arms (48.5 / 47.7 / 48.3 pooled), PARKED (2026-09-08)

The round-70 device on the block side. The block census's split (PERF
candidates, "THE BLOCK CHAIN SPLIT"; `CRAB_ATTACK_CENSUS=1`, sealed dflt
mirror, 14,400 games, seed 43) said the block chain runs on 98.8 % of block
searches at 4.77 sims each, and by what the menu alone would have chosen:
on a non-empty greedy board it spends 46.6 % of its sims (5.88 a search)
to win 24.9 % of the time, on the no-blocks board 27.6 % (2.62) to win
48.7 %, on a chump / gang / greedy-minus-one board 25.8 % (11.25) to win
40.1 %. Round 70's reading was that the attack chain's greedy-board wins
were not ladder wins; the question was whether the block chain's are.
Three one-flag arms on the default (`.ladder/run_r71_blockchain.sh`,
pre-registered, base `dflt` = the round-70 default), one `profiling-fast`
binary:

* `bchain-skipg` (`block_chain_skip_greedy`) — no chain when the menu
  alone picked a non-empty greedy plan.
* `bchain-empty` (`block_chain_empty_only`) — the chain only from the
  no-blocks board, round 56's own case.
* `bchain-seed` (`block_chain_from_menu`) — the chain grows from the
  menu's winner when that plan is non-empty, instead of re-deriving it
  from "no blocks" one pair at a time; it can extend greedy but no longer
  reassign a blocker greedy used.

**Cost** (step 0, 200 × 12 mirrors, 5 paired reps, median wall/`dflt`):

| arm | sealed | cube |
|---|---|---|
| `bchain-skipg` | 0.886 (1.057 / 0.985 / 0.886 / 0.868 / 0.883) | 0.921 |
| `bchain-empty` | 0.900 (0.900 / 0.956 / 0.900 / 0.803 / 0.896) | 0.895 |
| `bchain-seed` | 0.900 (0.900 / 1.015 / 0.957 / 0.855 / 0.870) | 1.000 |

**Strength** (sealed mirror `--a <arm> --b dflt`, 1,000 × 12 = 12,000
games a cell):

| arm | 43 | 97 | 151 | 199 | pooled | verdict |
|---|---|---|---|---|---|---|
| `bchain-skipg` | 48.5 [48.3, 48.8] | 48.5 [48.2, 48.8] | 48.4 [48.1, 48.7] | 48.6 [48.3, 48.8] | 48.50 | LOSS |
| `bchain-empty` | 47.6 [47.2, 47.9] | 47.9 [47.6, 48.2] | 47.6 [47.3, 48.0] | 47.6 [47.3, 47.9] | 47.67 | LOSS |
| `bchain-seed` | 48.3 [48.0, 48.6] | 48.4 [48.2, 48.7] | 48.3 [47.9, 48.6] | 48.2 [47.9, 48.5] | 48.30 | LOSS |

**Readings.** (1) The block chain's wins are ladder wins on every board
class: the greedy board alone is worth 1.5 points, greedy plus "other"
2.3. The attack chain's greedy-board proposals won the sim's metric and
not the ladder; the block chain's win both. (2) `bchain-seed` is the
sharper finding — the chain still runs and still extends, and it loses
1.7 points, so what the chain is worth on the greedy board is the
**reassignment** of a blocker greedy already placed (greedy blocks A with
X; the better plan is X and Y on B), which no plan grown from greedy can
reach. (3) The ~10 % of the sealed wall clock the arms buy is the block
chain's price for ~2 points, well past the round's adopt rule; parked, all
three, the flags kept as measured arms (round 59 / 61 precedent). The
next cut at the block search's cost is a cheaper sim body, not a cheaper
search; the "other" board's 11 sims a search (several free blockers, every
pair a candidate at every step) is the one census row with a size left,
and it wins 40 % of the time.

**Not adopted.** `EvalWeights::default_const()` is unchanged; golden
traces and `--bench` untouched.

## The actors' jitter stream is pinned per game (2026-09-11) — TODO item 7's open question, ANSWERED

`HeuristicBot`'s tie-break nudge (`jitter_below`) and the actors' live
softmax sampling (`sample_scored_index`) both draw from one thread-local
stream. Two callers install a seed on it: the ladder's antithetic pairs (salted
by seat, which is why `--bench` is byte-identical run to run) and
`selfplay_train --feature-census`. **The training actors installed nothing**, so
they drew from the unseeded thread RNG and a recorded game was not a replay of
itself — two runs of `--feature-census 8 --seed 5` disagreed by 12 positions and
515 encoded objects out of 820 / 29,143 before the census pinned its own games
(2026-08-29). `selfplay.rs`'s own module header called that "by design … the
training loop doesn't need [replayability]", and TODO item 7 carried it as
"open, not unilateral".

It is decided by the goal it sits under, not by preference: **cross-process
determinism under a fixed seed is a standing requirement, and "a panic at game
400 k kills a training run" is only actionable if that game can be re-run.**
Before this, it could not be — not even with the seed in hand. And the
mechanism was already there and already documented as the hook:
`sample_scored_index`'s doc says "drawing from the jitter stream (seeded ⇒
reproducible)". The actor path was the one that never installed one.

So `play_recorded_game_mcts` pins `seed ^ 0x11_7737_5EED_0001` for the length of
the game and clears it after, **only when the thread has no stream installed** —
a caller whose whole point is sharing one stream across two games (the
antithetic pairs, the census) keeps its own. Per game, from the per-game seed,
so nothing narrows: game `n`'s salt is unchanged, every game still gets its own
noise, and the exploration temperature works exactly as before.

⚠ **A training run started after this generates different games than one
started before it** — same distribution, different draws. No encoding, pool or
`TrainRow` change, so **no net needs a retrain** and no in-flight comparison is
invalidated on the label side; but an A/B whose two arms straddle this commit is
comparing different game streams and should be re-run on one side of it.

What is still NOT reproducible is a whole net-in-the-loop run: `n` comes off a
shared atomic, so which actor thread plays game `n` — and therefore which
learner weights it sees — varies between runs. One *game* replays from
(template, seed, weights); a whole run does not, and that is a different
problem (a per-game weight snapshot) than this one.

Test: `selfplay::tests::the_same_seed_records_the_same_game` plays one sealed
game twice and compares every recorded row.

## Round 72 — an off-policy policy gradient on the decision stream, head-only: BUILT and pre-registered, NOT YET RUN (2026-09-13)

**The question.** No round has ever optimised a policy for *return*. Every
pilot-weight round trained the value head — label-source nulls (r14 / r18 /
r27), capacity closed (r45) — and the one policy-target round (r35 / 36,
distillation of MCTS root means into the net) read a small real pilot gain.
The net's policy head scores a successor state, so the policy over a decision
is the softmax over its candidates' head logits: the only parameterised policy
this pipeline can express, and only over the shortlist the heuristic hands it.
Round 72 asks whether training that head on the game result, corrected for the
behaviour that generated the decisions, beats the win head's own ranking as a
scored pilot.

**Why this and not PPO / TRPO / eligibility traces.** PPO needs on-policy data
and the learner never republishes weights to the actors (the `net_eval::set_slot`
seam exists, generation-safe, but nothing in the loop calls it); that is the
next round if this one moves. TRPO is out on this stack — candle's autograd
does not build the graph of the backprop itself, so Hessian-vector products
are unavailable; PPO-clip is the substitute. Eligibility traces are already
here in the only form a batch learner over complete episodes needs — the
λ-return (`SampleWindow::relabel_lambda`) is the forward view and produces the
same update as backward-view traces; the trace idea shows up on the policy side
as `--pg-lambda` (G = λ·result + (1−λ)·V(succ_chosen)).

**What was built** (all off by default; every prior path bit-reachable):

- *Capture* (`decision_capture.rs`): the behaviour record per decision —
  the picker's i32 scores and the sampling temperature (`Provenance`,
  `maybe_full`), so π_b(chosen) = softmax(scores/temp)[chosen] is exact; a
  `net_scored` tag; the seat's snapshot `ply` (a thread cell the recorder
  bumps in its snapshot block — the join key to the value stream); the 1 024
  cap now counted (`dropped()`) instead of silent; the hook re-applies with
  `perform_action_inner` (no transaction checkpoint clone). The attack and
  block declaration pickers now reach the recorder (`choose_scored_recorded`,
  candidates wrapped as `DeclareAttackers` / `DeclareBlockers`; the chain
  micro-steps are NOT hooked — the recorded decision is the final menu and
  π_b(chosen | menu) is exact whatever grew it).
- *Pilot* (`EvalWeights::policy_rank`, profile `net67-pol`): the three live
  pickers rank by `net_eval::policy_logit` on each candidate's ONE-ACTION
  successor — the state the recorder trained the head on, not the sim-settled
  leaf `evaluate_action_outcome` / the combat sims score (a cast still on the
  stack, a declaration unresolved; the encoder carries the stack). The chain's
  finished set is re-scored in the same currency; the tail guard is bypassed
  (a logit ranker does not saturate, and zeroing `net_slot` would drop the
  head). The ladder refuses a `-pol` profile on a headless file — a fallback
  would silently measure `net67`, and the head swap is the whole cell.
- *Trainer* (`Trainer::train_pg_step`, `PgConfig`): ratio ρ = π_θ/π_b
  truncated at `rho_max` (unit weight for argmax behaviour); baseline
  b = Σ_j π_θ(j)·V(succ_j) from the detached win head — counterfactual over
  the stored menu, no extra encode, independent of the chosen index, and it
  removes the menu-level variance a twenty-turn result cannot; loss
  −mean(ρ̄·(G−b)·log π_θ(chosen)) − β·H. Rows wider than
  `POLICY_MAX_CANDIDATES` are skipped, not truncated (a truncated window would
  put π_θ and π_b over different sets). `trunk: false` detaches the trunk:
  only `head_policy.*` moves (asserted: `head_win`, `trunk1`, `emb`
  bit-identical). Warm start `init_policy_head_from_win` + `load_missing_ok`
  (a headless pilot into a headed config; `load` still refuses).
- *Learner* (`selfplay_train --pg / --pg-only --pg-batch --pg-entropy
  --pg-rho-max --pg-lambda --pg-trunk --pilot net67`): the net config follows
  the pilot's file; `--pg-only` runs no value step and throttles on decisions
  pushed; the return is stamped at drain; a one-shot sanity aborts the run if
  mean π_b(chosen) over the first batch leaves [0.5, 0.9]; stats
  `pg_loss / pg_adv_mean / pg_adv_std / pg_entropy / pg_rho_mean /
  pg_clip_frac / pg_det_frac / pg_wide_skipped / decisions_dropped /
  val_pg_*`. `--use-best` actors pilot `net_eval_det1` unless `--pilot net67`
  — a fact worth knowing on its own: every net-piloted training run to date
  played a profile four adoptions behind the gate's.

**Pre-registered design** — `.ladder/run_r72_pg.sh` (probe | train | gate).
Head-only PG on the four round-57 control nets, `--pilot net67`,
`--sample-temp 300 --sample-turns 99`, 100 k games and 40 k steps a seed at
lr 3e-4 cosine; the gated artifact is `latest.safetensors` after the fixed
step count (NOT `best`: `val_policy` is imitation of the behaviour, AUC is the
frozen head, and the max of a holdout PG statistic over checkpoints is
winner's-curse optimistic). Gate: `net67-pol` vs `dflt` against `net67` on
the same file vs `dflt`, sealed, paired, seeds 43 / 97, 1 000 games × 12 decks,
pooled over four training seeds with a t interval. The control is re-run, not
read from `.ladder/r68/old_*` (those cells ran on the round-67 default; rounds
68 and 70 have moved `dflt`). Readings: `pol − ctrl > +0.5` → the head swap
pays, queue `--pg-trunk` and the on-policy PPO round; within ±0.5 → a linear
re-ranker over the frozen trunk cannot beat the win head's ranking, queue
`--pg-trunk` with value steps as the last PG arm; `< −0.5` → the signal hurt,
read `pg_clip_frac` / `pg_det_frac` / the sanity line first.

**What the record says about the payoff, recorded before the run.** The policy
can only re-rank a shortlist the heuristic chose; a policy gradient cannot
create a menu entry, and menu entries are the only proven lever (+8 in two
days, r55–r67). The paired ladder says most games are decided by nothing a
profile influences, so the per-game PG signal is small and the counterfactual
baseline is the minimum. Against that: this is a new axis, not a fourth
label-source strike, with r35/36 as a weak positive prior. Beyond the scored
pilot, a trained head could be consumed as the Gumbel prior (null with a
distilled head at 64, r37) or as the MCTS rollout policy (uniform today, and
"the rollout policy is the estimator" per `mcts.rs`; cost-gated).

**Tests** (all green): `decision_capture::tests::{behaviour_scores_and_temperature_are_stored,
scores_follow_the_reject_remap, misaligned_scores_are_dropped_not_misattributed,
ply_is_stamped_from_the_thread_cell, the_cap_is_counted_not_silent}`,
`bot::tail_guard_tests::{policy_rank_ranks_attacks_by_the_head,
policy_rank_without_a_head_falls_back_to_the_win_head,
the_attack_picker_records_its_menu_with_scores_and_temperature}`,
`selfplay::tests::decision_ply_joins_to_the_seat_rows`, and in
`crabomination_ml`: `pg_step_moves_probability_toward_positive_advantage,
pg_head_only_leaves_trunk_and_win_head_untouched,
pg_rho_is_clipped_and_deterministic_rows_get_unit_weight,
behaviour_policy_matches_the_pickers_two_branches,
pg_entropy_bonus_flattens_the_policy, pg_skips_unlabelled_and_wide_rows,
init_policy_head_from_win_reproduces_the_win_ranking,
load_missing_ok_tolerates_an_absent_policy_head,
pad_decisions_keeps_the_chosen_candidate_in_the_window`.

**Before the budget is spent**: `MODE=probe` (2 k games, 200 steps) for the
sanity line, `actor_games_per_s` with capture on (the combat hooks add a clone
+ declare + encode per candidate, actor path only), `decisions_dropped`, a
24-game `net67-pol` vs `net67` ladder smoke, and the headless refusal.

**Probe (2026-09-13, 17:45, before the budget — a design amendment.** Sanity
0.638 (in band), **417 games/s with capture on** at 22 actors (the combat
hooks are not a cost worth measuring further), 0 dropped, 0.15 % wide rows
skipped, `pg_clip_frac` 0.04, `pg_det_frac` 0. The 24-game smoke read
`net67-pol` at **24.0 %** vs `net67` after 200 steps — and the *untrained*
warm-start file (`head_policy := head_win` bit for bit,
`.ladder/r72/make_init_head.py`) at **23.6 %**. That is the consumption, not
the gradient: the policy-rank pilot scores the one-action successor, a state
the frozen trunk never trained on (the value stream is turn boundaries,
post-combat and end step), and round 44 already recorded that the net cannot
score unsettled states (h0 −35). `val_policy` 0.47 at init says the same
thing: the win head's ranking of one-action successors barely agrees with the
behaviour's ranking of sim-settled outcomes. The two-arm gate would have read
a ~−26 hole and nothing about the policy gradient. **Amended, pre-registered
before training**: a third arm `init` (`net67-pol` on the untrained file);
PRIMARY reading `pol − init` (the gradient), SECONDARY `init − ctrl` (the
hole, recorded). Actors paced to the learner (`ACTORS=3`, round 69's regime)
because the 200 k-decision deque would otherwise leave the tail training on
8 % of the data. Follow-ups this opens regardless of the reading: a
`--pg-trunk` arm cannot run PG-only (the win head's *outputs* would drift under
a moving trunk even with its weights frozen — the sims under `net67-pol` still
read it), so it needs value steps; and a settled-successor consumption (score
the state the sims settle, and train the head on that) would close the hole
at the source but needs the recorder to see the settled state.

**Round 72 RESULT (2026-09-13, 19:15): the head-only policy gradient is REAL —
`pol − init` +6.80 ±3.07 over four training seeds, every seed positive; the
consumption hole `init − ctrl` −26.4 ±3.1; the trained pilot still 20 points
below `dflt`.** Four seeds × 40 000 steps × 256 (10.24 M samples, ~74 k games
a seed, ~17 min a seed at 3 actors; the step cap arrived before the game cap),
gated as pre-registered (`.ladder/r72/`, 24 cells, 1 000 games × 12 sealed
decks each, ±0.65):

| training seed | pol (g43 / g97) | init (g43 / g97) | ctrl (g43 / g97) | pol − init | init − ctrl |
|---|---|---|---|---|---|
| 43 | 28.4 / 32.3 | 23.9 / 26.2 | 50.7 / 51.1 | **+5.30** | −25.85 |
| 97 | 29.0 / 34.8 | 25.4 / 29.2 | 50.5 / 51.3 | **+4.60** | −23.60 |
| 151 | 29.5 / 34.2 | 22.3 / 25.3 | 50.8 / 51.2 | **+8.05** | −27.20 |
| 199 | 29.0 / 33.7 | 20.8 / 23.4 | 50.7 / 51.4 | **+9.25** | −28.95 |
| pooled | 31.4 | 24.6 | 50.96 | **+6.80 ±3.07** | **−26.40 ±3.13** |

**Readings.** (1) PRIMARY: a 257-parameter linear head over the FROZEN trunk,
trained only on the game result through a truncated importance ratio, moved
the scored pilot +6.8 points against the same head untrained — ten times the
pre-registered +0.5 bar, all four seeds the same sign, both ladder seeds each
time. The signal the record said would be small (most games decided by
nothing a profile influences) is large enough to learn from at 10 M samples.
(2) The consumption hole is measured at −26.4: ranking one-action successors
by the win head is that far behind the sims' settled outcomes, and the
policy gradient recovered a quarter of it without touching the trunk.
(3) `ctrl` re-read the round-69 scored reference on the current default:
`net67` with the r57 control nets **+0.96** pooled (50.5–51.4, seven of eight
intervals clear of 50), matching r69's +1.1. (4) Training diagnostics were
flat: `pg_entropy` 1.00 → 0.92, `pg_adv_mean` +0.03 to +0.04 (seed 151
−0.002), `pg_clip_frac` 0.044, `val_policy` 0.46 throughout (agreement with
the *sampled* behaviour pick, which the head is not trying to match) — none
of them predicted a +6.8, so the ladder remains the only instrument.

**NOT adopted** — `net67-pol` at 31 % is not a pilot — but the direction is
now the strongest training-side signal the program has recorded (every prior
pilot-weight round was a null or +1). What it argues for, in order:
1. **`--pg-trunk` with value steps** (the trunk learns to represent the
   unsettled one-action successor; the value steps keep the win head the
   sims read calibrated). The head-only arm recovered 6.8 of 26.4 with the
   representation fixed; the rest is representation.
2. **Settled-successor consumption**: score the state the sims settle and
   train the head on that — closes the hole at the source, needs the
   recorder to see the settled state.
3. The on-policy loop (PPO): actors that reload `latest` every N games
   through `net_eval::set_slot`; the truncated-IS off-policy step is the
   bridge, not the destination.
4. Throughput first: the learner step is launch-bound (16.6 ms at batch 256,
   GPU 81 % busy on tiny kernels); batch 1024 at 1/4 the steps + the
   prefetch worker is the measured-next-A/B (`MODE=throughput`).

**Round 72 throughput (2026-09-13, evening): prefetch worker +19 %, batch 1024
+25 % on top, both ADOPTED for the PG recipe; the first two readings were
taken with a game on the GPU and are void.** The learner step at batch 256
was 16.6 ms and the GPU read 81 % busy on tiny kernels, so the box's 24 cores
sat idle by design (`ACTORS=3` paces generation to the learner because the
200 k-decision deque is 12 GB). Two changes, measured separately:

- *Prefetch worker* (`selfplay_train`, PG-only, `--pg-no-prefetch` is the
  control): a thread samples and packs the next batch while the learner runs
  the step. **The first implementation packed CPU tensors and moved them
  (`Batch::to_device`) — a measured LOSS at batch 256 (arm C, 26 vs 37
  steps/s mid-run): 24 small device copies cost ~6 ms a step, more than the
  packing they hid.** Replaced by host buffers (`PackedHost`, the
  `pack_states` loop minus the upload) uploaded on the learner with the
  inline path's own direct `from_vec` — so a prefetched batch costs the step
  nothing the inline one did not.
- *Batch 1024, steps ÷ 4, lr × √4*: the same 10.24 M samples in fewer
  launches.

Interleaved ABCABC at 4 000 steps a seed-43 arm on a quiet box (cs2 off, GPU
< 15 % for 60 s first; `.ladder/r72/abc_when_idle.sh`), mid-run checkpoint:

| arm | recipe | steps/s | decisions/s | t_step | packing wait |
|---|---|---|---|---|---|
| A1 / A2 | 256, inline | 34.4 / 36.1 | 8 818 / 9 242 | 14.6 / 14.1 ms | 5.7 / 4.6 ms |
| B1 / B2 | 256, prefetch | 41.8 / 42.6 | 10 706 / 10 918 | 14.8 / 14.5 ms | 0.0 / 0.0 ms |
| C1 / C2 | 1024, prefetch | 13.2 / 13.3 | 13 494 / 13 574 | 66.3 / 65.3 ms | 0.4 / 0.9 ms |

**Readings.** (1) The prefetch hides exactly the ~5 ms of packing: +19 %
decisions/s at fixed batch, both reps. (2) Batch 1024 buys +25 % more, and
+50 % over the historical step — but NOT by amortising the GPU: `t_step` is
4.5× at 4× the rows (padding to the batch's widest group grows with it). The
gain is a ~9 ms/step cost that sits *outside* every learner timer (B: 23.8 ms
a step against 14.8 accounted; C: 75.8 against 66.7) and is batch-independent
— unattributed; the next throughput lever if anyone wants one. (3) At batch
1024 the same 10.24 M samples on the gate's seed 43 read 28.4 / 32.6 vs the
gate recipe's 28.4 / 32.3 with the same entropy trajectory (0.917 / 0.917):
strength-neutral on one seed. **Adopted as the script's default
(`PG_BATCH=1024 LR=6e-4 STEPS=10000`); the gate itself ran at 256.** (4) A
learner at 13.5 k decisions/s is generation-bound at 3 actors (the reuse cap
allows ~2.2 k pushed/s ≈ 90 games/s): the practical wall-clock win is
`ACTORS=4..5`, not the learner. (5) The confound is worth its own line: arms
measured 19:34–20:38 read progressively slower (26, then 20 steps/s) and a
final interval with 62 ms a step unaccounted — Counter-Strike on the GPU
(98 %, 8 GB, five cores). A timing arm on this box has to check
`pgrep -x cs2` and `nvidia-smi` first; the ABC script does.

## Round 73 — the policy gradient on the SETTLED successor: pre-registered (2026-09-13, late)

Round 72's gradient was real and its pilot was unusable for one reason: the
head ranked the one-action successor, a state the trunk never saw (−26.4).
Round 73 trains and consumes the head on the state each picker's score was
actually read from. `settle_to_quiescence` + `settle_through_combat` +
`settled_successor` are `evaluate_action_outcome`'s path with the state handed
back instead of scored (the quiescence loop is now shared, a
behaviour-preserving refactor; lookahead follow-ups are not applied — the
state of *this* line); `simulate_attack_leaf` / `simulate_block_leaf` are the
two combat sims split at the point they score, redeal `k = 0` as the sims
use. The recorder's `set_settled(true)` (`--capture-settled`) makes the three
capture sites hand it those states (`maybe_states`; a failed settle drops the
candidate with the remap, like a rejected action); `EvalWeights::policy_settled`
(profile `net67-pols`) makes the pickers rank on them. Tests:
`policy_settled_ranks_attacks_on_the_sim_leaf` (a head that wants the
opponent's life low attacks under settled and cannot tell the candidates
apart under one-action — the r72 hole in one assertion),
`settled_capture_records_the_leaf_not_the_declaration`,
`supplied_successors_are_recorded_and_a_failed_settle_is_dropped`.

Design, gates and readings: `.ladder/run_r73_settled.sh`. Same recipe as r72
except the measured throughput recipe (batch 1024 / lr 6e-4 / 10 k steps, the
same 10.24 M samples) and `ACTORS=4` (settled capture is one extra sim per
candidate on the actor path). Three arms: `pol` (trained), `init` (the
untrained copy of the win head on the settled successor), `ctrl` (`net67`,
r72's cells re-used — same binary date, same default). Pre-registered:
CHECK `init − ctrl` within ±1.0 (the consumption is the sims' own state);
PRIMARY `pol − init > +0.5`; HEADLINE `pol − ctrl` (the first training-side
adoption candidate since the deck net if > +0.5, and PPO next).

**Round 73 RESULT (2026-09-14): the settled consumption closes the hole
(`init − ctrl` +0.28 ±0.12) and the policy gradient on those states is a NULL
(`pol − init` +0.05 ±1.20; headline `pol − ctrl` +0.32 ±1.26). Round 72's +6.8
was the head re-learning what the sims already knew about unsettled states — a
representation gap, not a policy gap. Head-only PG is CLOSED.** Four seeds at
batch 512 / lr 4.2e-4 / 20 000 steps (10.24 M samples; the first attempt at
batch 1024 died at seed 97 step 8 000 with `CUDA_ERROR_OUT_OF_MEMORY` in the
PG step — seed 43 had survived it; allocator fragmentation over varying padded
shapes is the likely cause, the GPU held only the desktop's 3 GB at relaunch),
`--capture-settled`, `--pilot net67`, ~78 k games a seed, ~13 min a seed at 4
actors. Probe first: the untrained settled head vs `net67` on the same file
read **50.0 %** [48.3, 51.7] where round 72's one-action head read 23.6 —
the consumption is the sims' own state.

| training seed | pol (g43 / g97) | init (g43 / g97) | ctrl (g43 / g97) | pol − init | init − ctrl | pol − ctrl |
|---|---|---|---|---|---|---|
| 43 | 51.2 / 52.0 | 51.0 / 51.6 | 50.7 / 51.1 | +0.30 | +0.40 | +0.70 |
| 97 | 51.9 / 52.0 | 50.7 / 51.6 | 50.5 / 51.3 | +0.80 | +0.25 | +1.05 |
| 151 | 49.3 / 50.7 | 51.0 / 51.4 | 50.8 / 51.2 | **−1.20** | +0.20 | −1.00 |
| 199 | 51.3 / 51.9 | 51.0 / 51.6 | 50.7 / 51.4 | +0.30 | +0.25 | +0.55 |
| pooled | 51.2 | 51.2 | 50.96 | **+0.05 ±1.20** | **+0.28 ±0.12** | +0.32 ±1.26 |

**Readings, against the pre-registration.** (1) CHECK passes, and tightly:
the win head over the settled successor is `net67`'s own ranking plus a
quarter point (all four seeds +0.2 to +0.4, ±0.12 pooled — the residual is the
lookahead follow-ups and the decided-game clamp the pilot has and the head
does not). The r72 hole was entirely the state, never the head. (2) PRIMARY is
the "within ±0.5" branch: three seeds +0.3 / +0.8 / +0.3, one −1.2, pooled
+0.05. On the states the sims score, 10 M off-policy samples through a
truncated ratio teach a 257-parameter head nothing the win head's ranking did
not already carry. Seed 151 is the one whose head barely moved in training
(`pg_entropy` 0.95 against 0.64–0.79, `pg_adv_mean` −0.005) and whose pilot
lost 1.2 — a head that drifted rather than learned. (3) HEADLINE +0.32 ±1.26:
`net67-pols` is not an adoption candidate, and a scored pilot is not the lobby
in any case.

**What round 72's +6.8 was.** A frozen-trunk head, trained on the game
result, recovered a quarter of the 26-point gap between "the win head on a
declaration" and "the win head on the board that declaration leads to" — i.e.
it learned a crude combat model from returns. Round 73 hands it that board
directly and the gradient has nothing left to add. The signal was real; its
content was the sims'.

**Consequences.** Head-only PG is closed on both consumptions. The two arms
left standing both need the representation to move: `--pg-trunk` with value
steps (the trunk learns from returns; the value steps keep the win head the
sims read calibrated), and the on-policy loop (PPO — actors reloading
`latest`, compounding across generations). Their prior just dropped: with the
consumption fixed, the win head already ranks the sims' states as well as
10 M samples of return could teach a linear head. Recorded, not queued. What
this round leaves behind that is worth keeping: the settled consumption
(`policy_settled`, `--capture-settled`), which turns any future head into a
drop-in for the sims' leaf; the split sims (`simulate_attack_leaf` /
`simulate_block_leaf`, `settle_to_quiescence`, `settle_through_combat`); the
OOM note (batch 512 is the ceiling for a settled-state PG batch on the 4090).

## Round 74 — the net leaf inside the 256-search, re-read on the current default and ADOPTED in the lobby and the client (2026-09-15)

Round 69's search cells (`mcts-net67-256` vs `mcts-dflt-256`, the committed
champion: 53.0 / 55.5, pooled +4.25) were "recorded, not adopted" — a
program decision on the lobby's net dependency — and were taken on the
round-67 default; rounds 68, 70 and 71 have moved `dflt` since. Re-read
(`.ladder/r74/search_reread.sh`, pre-registered: pooled > +2.0 → adopt),
sealed, paired, 500 games × 12 decks a cell, ±0.95:

| seed | round 69 | round 74 |
|---|---|---|
| 43 | 53.0 [52.1, 54.0] | **53.3** [52.4, 54.3] |
| 97 | 55.5 [54.6, 56.4] | **55.2** [54.3, 56.2] |
| pooled | +4.25 | **+4.25** |

Identical to the tenth. **Adopted**: `lobby::default_bot` and the client's
`local_bot` now search on `EvalWeights::net_on_default()` (ladder
`mcts-net67-256`); the client loads `CRAB_NET` / `nets/champion.safetensors`
once on first use and falls back to the material leaf (the round-64 pilot)
with a stderr line when the file is missing or bad — the server already
booted the champion into `SLOT_BEST`. The largest measured unclaimed gain
in the record, one line of profile each side. What it does NOT change: the
ladder's `mcts-dflt-256` reference, `EvalWeights::default()`, golden traces,
`--bench`. The dependency it re-introduces: the vocabulary freeze coupling
(`server::vocab_snapshot`) is now load-bearing for the lobby again — a
vocabulary move without a champion retrain would degrade the lobby to the
material leaf on a load refusal, which the boot check makes loud.

## Round 75 — the attack blocker guard under the 256-search, PAIRED: 48.5 / 48.8, the park is confirmed and the lead is closed (2026-09-15)

Round 65 parked `attack_blocker_guard` off the default on two unpaired cells
against round 64's stale reference (−1.0 / −1.3, ±0.95 a side) and named the
clean instrument: a paired `mcts-guard-256` vs `mcts-dflt-256`. Run as
pre-registered (`.ladder/run_r75_guard_search.sh`; sealed, paired, 500 games
× 12 decks a cell):

| seed | guard vs default, both at 256 |
|---|---|
| 43 | **48.5** [47.6, 49.4] |
| 97 | **48.8** [47.9, 49.7] |

Both cells at or below the 49.0 park line, intervals disjoint from 50. The
guard that is strength-neutral as a scored pilot (r65 stage 1, +0.0 on four
seeds) costs the search 1.2–1.5 points — and now the mechanism round 65
argued is measured rather than inferred: the guard is threaded through the
rollouts' greedy (`pick_attacks_w` on both seats), and a rollout opponent that
never suicides makes every line look harder than the real one, so the search
under-values its own attacks. **Closed**: the flag stays as `atk-guard` /
`mcts-guard-256` for the record; the client-quality case (the seven replay
suicides) is already covered by the search's own sims, which the round-65
probe table showed correcting every suicide shape.

The standing-open-lead list after rounds 72–75, for the next menu-hole
round: the puzzle corpus certifies one item (`save_the_removal`: hold
removal for the lethal threat), failed by the default — the
reactive-deployment family, one item; the audit shortlist's `ChooseModes`
(always the card default) and X-as-a-branch (always max affordable) still
have no census; the block chain's "other" board (11 sims a search for a 40 %
win) is a cost lead, not a strength one; the trick blind spot's two sims were
nulls at their incidence (r63/r64).

## Round 76 — the modal / X census on the sealed pool: modes CLOSED, the "X branch" is two pay-X-life cards whose X is a threshold (2026-09-17)

The audit shortlist's two uncensused holes, "`ChooseModes` always the card
default" and "X always the max affordable", read on the sealed pool before
any round was pre-registered. Instrument: `CRAB_MENU_CENSUS=1|2` (bot.rs
`menu_census`; `.ladder/run_r76_menu_census.sh`, outputs `.ladder/r76/`),
a per-pick counter inside `pick_by_outcome` that prices every smaller X of
every X finalist, and every mode of the chosen modal card the shortlist
never showed the outcome eval, with the pick's own evaluator
(`evaluate_action_outcome`). `dflt` mirror, 1 000 games × 12 decks, seeds
43 / 97. The static half first: the 163-card SOS pool has **9 X cards**
and **8 modal cards** (seven `ChooseMode` Charms/Techniques, one Spree).

**What the code already did, read before pricing.** The cast enumerator
offers one candidate per mode of a `ChooseMode` spell (and per mode plus
the every-mode set of a Spree / Tiered / Season spell), and the
resolution-time `Decision::ChooseMode` is outcome-judged
(`decide_mode_by_outcome`). "Always the default" was stale at the menu
already; the live question was whether the alternate modes survive the
`EVAL_TOP = 3` shortlist. X really is one value: `max_affordable_x`, capped
only for creature-only damage, never a branch.

| | seed 43 | seed 97 |
|---|---|---|
| scored picks / game | 31.7 | 25.3 |
| modal wins / game | 1.18 | 0.64 |
| … at a non-default mode | 59.1 % | 49.3 % |
| … with a sibling mode also a finalist | 87.1 % | 73.9 % |
| mode-candidates cut by the shortlist | 72.8 % | 45.8 % |
| **an unseen mode scored strictly higher** | **2.1 %** of modal wins | **4.6 %** |
| X wins / game (mean X) | 0.50 (2.76) | 0.75 (3.19) |
| **a smaller X scored strictly higher** | **39.1 %** of X wins | **0.9 %** |
| a losing X finalist's smaller X beat the winner | 162 | 40 |
| resolution-time mode decisions | 0 | 0 |

**Modes: CLOSED.** The shortlist's cut rate looks alarming (a 3-mode Charm
offers three candidates and at most three survive, so 45–73 % "cut" is
partly arithmetic) but the direct measure is 2.1 / 4.6 % of modal wins,
pooled 2.9 %, under the pre-registered 3 % close line. Per card the only
one above the line is Artistic Process (5.3 / 7.4 % of its wins, a
graveyard-or-hand mode pair where the shortlist ranks the two the same),
a card note, not a round. 59 % / 49 % of modal wins are already at a
non-default mode: the enumerator's per-mode candidates work.

**X: the aggregate is a split (39 % vs 0.9 %) and the per-card table
resolves it.** Seven of the nine X cards are monotone in X (Slumbering
Trudge, Procrastinate, Traumatic Critique, Wild Hypothesis, Fractalize,
Molten Note at 4 %) and the max-X rule is right on them (0.3–2.5 % of
casts have a better smaller X, margins of a few units). The whole signal
is two cards seed 43's decks carry and seed 97's do not:

| card | X wins | smaller X strictly higher | mean better X | margin (eval units) |
|---|---|---|---|---|
| Fix What's Broken ({2}{W}{B}, pay X life: return each creature/artifact card with mana value **= X** from your graveyard) | 2 488 (0.21/game) | **70.0 %** | 0.25 | 3 907 |
| Vicious Rivalry ({2}{B}{G}, pay X life: destroy each artifact/creature with mana value **≤ X**) | 710 (0.06/game) | **72.7 %** | 0.77 | 11 266 |

Both have `additional_cost_pay_x_life` and no X mana pip, so
`max_affordable_x` sizes X off the *mana pool* (pool − 4), which is
neither the life bound the engine enforces (CR 119.4, down to 0) nor
anything to do with the card: for Fix What's Broken X is an equality
selector — the mana value of the card you want back — and pool − 4 almost
never equals it (70 % of casts return nothing for X life; the better X
is 0 or the one MV in the yard); for Vicious Rivalry X is a symmetric
sweep threshold — max X clears the caster's own board and pays the life.
This is the r67 shape (a sizing rule right for the class, wrong for a
subclass) rather than a search hole.

**The round this buys, pre-registered as 76b.** Not "X as a branch" in
general (seven cards say the rule is right, and the branch costs sims on
every X cast): **X by outcome** — under a flag, `pick_by_outcome` prices
the X candidates of every X finalist with its own evaluator and swaps in
the best (strict improvement only, ties keep the sized X). The candidate
set is the smaller values for a mana-X spell and, for a pay-X-life spell,
the distinct mana values on the battlefield and in the caster's graveyard
up to life − 1 (X is a threshold there, so those are the only values that
change anything). Paired sealed cells, seeds 43 (the cards present) and
97 (no-loss), 1 000 games × 12 decks; adopt at ≥ +0.5 on seed 43 with
seed 97 ≥ 49.5. Under the flag the census's "smaller X scored higher"
should read ~0 by construction — the check that the mechanism fires.

## Round 76b — X by outcome: 51.0 [50.8, 51.2] paired on seed 43, an exact 50.0 on seed 97, ADOPTED on the default (2026-09-17)

The round the census bought (`.ladder/run_r76b_x_by_outcome.sh`, outputs
`.ladder/r76/xout_*`). `EvalWeights::x_by_outcome` (profile `xout`,
control `xout-off`): `pick_by_outcome` prices the X candidates of every X
finalist with its own rule — the temporary pin, else the settled outcome
— and swaps in the best on strict improvement only, ties keeping the sized
X. Candidates: for a pay-X-life spell (X a mana-value threshold, CR 119.4
lets it go to the whole life total; the bot stops at life − 1) the
distinct mana values on the table and in the caster's graveyard plus 0;
for a mana-X spell the smaller values (all of them below eight, a spread
above). A lone X finalist, which the pick used to return without an
outcome sim, goes through the pick under the flag — its X is the
decision. The search's root menu (`main_phase_candidates_for_mcts`)
re-sizes its X arms the same way, one sim for the sized X plus one per
candidate, on X arms only: the rollouts already re-size through the
scored pick, but the census's mis-sized casts were root decisions.

| seed | `xout` vs `dflt`, sealed, 1 000 × 12, paired |
|---|---|
| 43 (Fix What's Broken and Vicious Rivalry in the decks) | **51.0** [50.8, 51.2] (±0.22) |
| 97 (neither) | **50.0** [50.0, 50.0] (±0.03) |

Seed 97 is an exact null, not a small one: the flag fires only where an X
finalist exists and only swaps on strict improvement, so where the sizing
rule is right the games are the same games. Seed 43's ±0.22 is the same
mechanism — most pairs are identical and the interval is carried by the
0.27 casts/game the flag changes. Pre-registered adopt rule (seed 43
≥ +0.5, seed 97 ≥ 49.5) met. **The mechanism check**: the census under the
flag (`xout` mirror, seed 43) reads "a smaller X scored higher" **2 of
5 888 X wins (0.0 %)** against 2 360 (39.1 %) on the default; Fix What's
Broken's mean X went 1.89 → 3.30 (it returns something now) and Vicious
Rivalry's 3.21 → 3.65 (a bigger sweep when the board is the opponent's).
Wall clock: sealed mirror ABBA 4.7 / 4.9 / 4.9 / 4.7 s, **+4 %**, ordered
2 of 2 — the alternative sims land on ~0.5 X finalists a game.

ADOPTED: `x_by_outcome: true` in `default_const`, so `dflt`, the actors and
the lobby's search (`net_on_default` builds on the default) all carry it.
The search-level transfer read (`.ladder/r76/search_transfer.sh`,
`mcts-dflt-256` with the flag vs `mcts-xoutoff-256`, seed 43, 500 games ×
12, paired): **50.6** [49.8, 51.5] (±0.86). No loss under the search, and
the point sits where the scored +1.0 would land after the search's own
sims correct part of the same mistake; a search cell cannot resolve +0.5
at 500 games (r64: ±0.95 a side) and the round does not need it to — the
flag is adopted on the scored read, the search inherits it, and the
lobby's rollouts and root arms both carry the re-size.

Closing the round-76 ledger: **modes CLOSED** (2.1 / 4.6 % of modal wins
had a better unseen mode; Artistic Process is the one card above 5 %),
**the generic X branch CLOSED** (seven of nine X cards are monotone and
correctly sized), and the two threshold cards fixed by the general
mechanism rather than a card rule. The audit shortlist's remaining item
is the trick blind spot (nulls at incidence, r63/r64); the puzzle corpus
still certifies one item (`save_the_removal`). (2026-09-29: the puzzle
runner `bot_puzzles` and `server/puzzle{,_corpus}.rs` were removed — unrun
since 2026-08-13, one certified position of eleven. The position and the
solver are at `dc7143057` if this lead is picked up.)

## Round 77 — the shortlist census: a cut candidate beats the winner on 23 % of the picks that run past `EVAL_TOP`, two thirds of them under the magecraft spell-first rule (2026-09-17)

Round 76's instrument generalised (`.ladder/run_r77_shortlist_census.sh`,
outputs `.ladder/r77/`; `menu_census::shortlist_*`): the scored pick judges
only the top three heuristic candidates by outcome; the census keeps the
next five in rank order and prices each with the pick's own rule against
the winner's score. `dflt` mirror (X by outcome on), sealed, 1 000 × 12,
seeds 43 / 97.

| | seed 43 | seed 97 |
|---|---|---|
| picks whose pool ran past the shortlist | 31.0 % of picks, 9.83/game | 30.4 %, 7.69/game |
| pool size on those picks (mean) | 3.87 | 3.81 |
| **a cut candidate scored strictly above the winner** | **23.0 %** of them, 2.26/game | **23.6 %**, 1.81/game |
| margin (eval units, mean) | 1 684 | 3 866 |
| best cut at rank 4 / 5 / 6+ | 79 / 16 / 5 % | 82 / 14 / 5 % |
| … the winner was a LONE finalist | **68 %** of the beats | **67 %** |
| the better line a land / ability | 2 % | 6 % |
| first cut tied the third finalist's static score | 20.3 % | 18.8 % |

Both pre-registered bars cleared (≥ 10 %, ≥ 5 picks/game) → a round. Two
findings, not one:

1. **The magecraft rule cuts, and the cut is most of the signal.** A
   "lone finalist with a cut" can only come from one place: with a
   magecraft permanent on the caster's side the ranking puts instants and
   sorceries first and the shortlist loop **stops** at the first non-spell
   once a finalist exists — so a creature never gets outcome-compared with
   the spell line. 68 / 67 % of the beats are that shape (the per-card
   table is the pool's creatures: Grave Researcher, Strife Scholar, Eager
   Glyphmage, Campus Composer …). The rule was written as the lazy
   equivalent of the old spells-only pool under magecraft; the census
   says the outcome eval would rather see both.
2. **The plain top-three cut** is the other third, ~0.7 / 0.6 beats a
   game, 79–82 % of them at rank 4 — so the pre-registered N is 4, and
   one in five cuts is decided by the static score's jitter (the tie
   rate), which is a reason to widen regardless.

Round 77b, pre-registered in `.ladder/run_r77b_shortlist.sh`: arms
`top4` (`eval_top: 4`), `top5`, `mc-nocut` (the magecraft rule sorts but
no longer truncates), `top4-nocut` (both), each paired vs the default,
seeds 43 / 97, with the wall clock ABBA'd. Adopt at ≥ +0.5 pooled, no
cell ≤ 49.5, wall clock ≤ +10 %; between two qualifying arms the larger
wins only if it adds ≥ +0.3 pooled over the smaller.

## Round 77b — the magecraft stop removed and the shortlist at four: 52.4 / 53.0 paired, ADOPTED on the default (2026-09-18)

The four arms of `.ladder/run_r77b_shortlist.sh` (outputs `.ladder/r77/`),
each paired vs the round-76b default, sealed, 1 000 games × 12 decks:

| arm | seed 43 | seed 97 | pooled | mirror wall clock (ABBA) |
|---|---|---|---|---|
| `top4` (shortlist at four) | 50.3 [50.1, 50.5] | 50.0 [49.9, 50.2] | +0.15 | +1 % |
| `top5` | 50.3 [50.1, 50.5] | 50.0 [49.8, 50.2] | +0.15 | +1 % |
| `mc-nocut` (the magecraft stop off) | **52.0** [51.5, 52.4] | **52.7** [52.3, 53.2] | **+2.35** | +0–2 % |
| `top4-nocut` (both) | **52.4** [52.0, 52.9] | **53.0** [52.6, 53.5] | **+2.70** | +4–6 % |

The census's split reads exactly on the ladder. The plain top-three cut
is worth +0.15 pooled — the static score's top three hold the outcome
winner nearly always, and the 23 % "beats" outside the magecraft shape
were the small-margin ones (the per-card margins of 11–12 units are the
jitter). The magecraft stop is worth +2.35 on its own: with a magecraft
permanent out the bot was never allowed to outcome-compare a creature
against the instant/sorcery line, and the SOS pool is full of both. The
pair adds +0.35 pooled over the stop alone, over the pre-registered +0.3
bar for the larger arm, inside the wall-clock cap. **ADOPTED:
`eval_top: 4, magecraft_cut: false`** in `default_const` (control
`round77_off`, profile `r77-off`). Confirmation, the new default vs
`r77-off`: **52.4** [52.0, 52.9] / **53.0** [52.6, 53.5] — the arm's
numbers to the decimal, as a paired mirror of identical code must. The
one test that pinned the stop (`bot_prefers_is_spell_when_magecraft_in_play`,
Bolt vs Bears with a magecraft permanent out) now asserts both sides: the
control casts the bolt, the default outcome-compares and casts the bear. The largest adopted gain since the net
leaf under the search (r69/r74, +4.25) and the largest scored-bot gain
since the block chain (r56); it came from a census that cost ten seconds
of ladder time and a rule nobody had measured since it was written.

Lesson for the shortlist family: a heuristic-level *ordering* rule is
cheap and safe; a heuristic-level *stop* is a filter the outcome eval
never gets to overrule, and every one of those is worth pricing with the
census before anything else on the menu-hole list. The remaining stops
in `main_phase_action_with`: the summon-sick hold (applied to the winner
only, by design) and the `EVAL_TOP` cap itself (now four, priced +0.15
for the next step).

## Round 78 — the default's main-phase holds, ablated: all four are right, the summon-sick hold pays +0.75 and its runner-up refinement LOSES 2.65 (2026-09-18)

Round 77's lesson applied to the stops that remain in the scored
main-phase pick (`.ladder/run_r78_holds.sh`, outputs `.ladder/r78/`). A
temporal hold is "the same value later", which a one-tick outcome sim
cannot price, so the instrument is the paired off-arm — five seconds a
cell — with the census (`holds_census`) for the denominators. Each arm is
the default with one hold changed, sealed, paired, 1 000 games × 12 decks:

| arm | seed 43 | seed 97 | pooled | census, fires / game (43 / 97) |
|---|---|---|---|---|
| `hold-off` (no summon-sick hold) | 49.4 [48.9, 49.9] | 49.1 [48.6, 49.6] | **−0.75** | the hold passes the tick 11.8 / 9.5 |
| `hold-next` (play the runner-up that improves this turn instead of passing) | **48.1** [47.6, 48.6] | **46.6** [46.1, 47.2] | **−2.65** | a qualifying runner-up on the menu 18.4 / 20.2 % of the time |
| `trick-modes-off` (pump instants back on the main-phase menu) | 50.0 exact | 49.6 [49.4, 49.8] | −0.2 | 7.0 / 13.2 candidates suppressed |
| `x0-skip-off` | 50.0 exact | 50.0 exact | 0 | fired 0 times in 24 000 games |

**No hold costs; the lead is closed.** The summon-sick hold's first
paired read on the current default is +0.75 for the hold. The refinement
the census suggested — one tick in five has a runner-up above the baseline
that improves this turn — is the round's informative loss: playing it
costs 2.65, the largest paired loss the program has recorded from a
change that looked free. The comment that has sat above the gate since
the hold was written ("screening every candidate this way would have the
bot pick some lesser line now and then have no mana left for the creature
it actually wanted in the second main") is now a measurement: the pass is
not idleness, it is the mana for the body. The combat-only trick hold is
neutral-to-right (on seed 43 the re-offered pumps are pinned to the
baseline by the temporary rule and never win, so the games are
identical). The X=0 skip has zero incidence on these seeds' decks.

The contrast with round 77b is the finding. The magecraft stop removed
candidates from the *comparison* and cost 2.35; the summon-sick hold
defers the *winner of* the comparison and pays. A stop that narrows what
the outcome eval sees is suspect; a hold applied to what it chose is
sequencing, and the evaluator's one-tick horizon is exactly why it needs
the help. `hold_sick_next` stays as a flag for the record (profile
`hold-next`), off.

**The round-77b search-transfer read** (`mcts-dflt-256` on the adopted
default vs `mcts-r77off-256`, paired, 500 × 12): seed 97 **49.6**
[48.7, 50.4], seed 43 **50.0** [49.2, 50.9]. The scored +2.7 does not
transfer to the search and costs nothing there. The mechanism is where
the stop lived: the search's root menu (`main_phase_candidates_for_mcts`)
never applied the magecraft stop — it takes the six best-scored
candidates and lets the rollouts judge — so the root decision the scored
bot got wrong was one the search was already making by simulation. What
77b changed under the search is only the rollouts' greedy pick on both
seats, and a rollout policy improved symmetrically reads as a null (the
r75 shape in the other direction). So the ledger reads: the actors and
the scored `dflt` carry 77b's +2.7; the lobby and the client, which
search, carry it in the rollouts and gain nothing measurable. The same
split as r76b's search read (50.6 [49.8, 51.5]) and a standing rule for
the menu-hole track: **a scored-pick fix pays under the search only when
the search's root menu had the same hole** — check the root enumerator
before pre-registering a transfer read.

## Round 79 — the search's depth curve on the net leaf: 512 vs 256 reads 50.2 / 51.0, flattening as on the material leaf; recorded, NOT adopted (2026-09-18)

`.ladder/run_r79_depth_net.sh` (outputs `.ladder/r79/`): the lobby's and
the client's search (`mcts-net67-256`, r74) against the same search at
512 iterations, sealed, paired, 500 games × 12 decks.

| seed | `mcts-net67-512` vs `mcts-net67-256` | wall clock |
|---|---|---|
| 43 | **50.2** [49.4, 51.1] (±0.82) | 5 373 s |
| 97 | **51.0** [50.2, 51.8] (±0.83) | 4 198 s |

Pooled **+0.6**, the pre-registered middle band: the net leaf's curve
flattens where the material leaf's did (r64: 128 → 256 = +0.5, here
256 → 512 = +0.6) — doubling the budget buys half a point at twice the
latency. The search at horizon 3 is judgement-limited, not budget-limited,
on both leaves. Not adopted: the lobby's ~0.5 s a searched decision would
become ~1 s for a gain a human cannot feel. The iteration count stays a
ladder profile, not a client setting; 1024 is not worth reading.

Where that leaves the client-facing bot after rounds 74–79: its search
gains came from the leaf (r74, +4.25) and its root menu is not a hole
(r77 census by proxy); the scored-pick rounds (76b, 77b) improved the
actors and the rollouts without moving the search. The next lever for
what the human faces is the leaf's judgement — the value net's
representation (the r45 capacity closure and r69's retrain null stand,
so it is the *inputs*, not the training, that would have to change) —
or the horizon (3 turns; a horizon read at fixed budget has not been
taken on the net leaf either).

## Commander — what an N-seat observation encoding would have to change (2026-09-18, design note only, nothing built)

> **Superseded 2026-09-28** by "One net for every mode" (below): a separate
> table net with its own layout, rather than the appended block this note
> recommends. The analysis here still stands and is what that plan built on.

Written because the Commander run kept bumping into the encoder and the right
answer every time was "don't touch it". Recorded so the next run doesn't
re-derive it, and so nobody widens it by accident.

**The encoder is two-seat by type, not by convention.** `encode_state_inner`
opens with `let opp = 1 - seat;` and takes `sources: &[Vec<[bool; 5]>; 2]`, so
a four-seat state does not produce a bad encoding — it indexes out of bounds.
`bot_ladder --commander` refuses a search/net pilot above two seats for exactly
that reason; the refusal is the fix, not a workaround.

**Widening it retrains everything.** `Vocab`, `TrainRow` and `EncodedState`'s
layout are what a checkpoint's first layer is shaped by, so any of the changes
below invalidates every committed net and every in-flight comparison. That is
the cost to weigh against "the bot plays pods better", and it is not a cost a
Commander run should pay as a side effect.

**What Commander state a net would actually want, in rough value order:**

1. **Per-opponent blocks instead of one.** Everything the encoder says about
   "the opponent" — board, life, hand size, mana sources — becomes a set. The
   cheap version is a *pooled* opponent block (sum/max over opponents) plus
   one block for the single opponent closest to losing; the faithful version
   is three blocks with a seat-order rotation so the encoding is
   permutation-equivariant. The pooled version costs one layout change and
   keeps the duel encoding as its N=2 special case, which is the only version
   worth trying first.
2. **Commander damage, per (commander, victim).** A 21-point clock the board
   does not otherwise show. In a pod this is the single most decision-relevant
   number the current encoder cannot see at all.
3. **The command zone as a zone.** Whether each seat's commander is castable
   and at what tax — `commander_cast_count` is one small integer per commander
   and is the difference between "can rebuild" and "cannot".
4. **Threat asymmetry.** Who is being attacked, who is ahead on board; a duel
   encoder gets this for free from the two-seat difference and a pod does not.

**The order to do it in, if it is ever done:** an additive, versioned block
appended after the current layout, so an old checkpoint still reads its own
prefix; then a retrain; then the pooled-opponent change, which is the one that
moves existing fields. Batch them — two layout changes are two retrains.

**What is already true and needs nothing:** the scored (heuristic) pilots run
pods today with no encoder involvement, which is what `bot_ladder --commander`
uses, and what the 400-game smoke test measures.

## Throughput — the net leaf's forward pass, 3.4x; and the learner's open leads (2026-09-25)

**Round 69's "the leaf costs no measurable wall clock" is stale.** At the
2026-09-25 tip, `CRAB_MCTS_TIMING` on `mcts-net67-256` mirrors put the value
net's forward at **37.5 % of search time** (188 us a rollout against 304 us of
simulation): the engine's rollouts got ~4x cheaper since, and the champion
carries the attention layer. PERF `(-371)` rewrote `crabomination_nn`'s
forward (transposed weights, blocked kernels, attention as two matmuls per
head, a vectorised softmax, zero-skipping in the trunk): 3.4x on the forward
in the search (55-57 us a rollout), **-28 % thread time per net-leaf searched
decision**, outputs within 1.1e-6 of the old code (0 adjacent order flips;
the candle parity tests hold at 1e-4). A cell with the net on both sides
runs ~28 % shorter. `bot_ladder --bench-net` is the instrument.

Open learner-side leads, found in the same survey and **not** acted on
(each is a code reading, not a measurement, unless it says otherwise):

- **Relabel under the window lock.** `selfplay_train.rs` runs the λ-relabel's
  forward pass while holding `shared.window`'s mutex, which every actor
  needs to push rows; at the default cadence that is a ~4-5 s hold (round
  69's stats: relabel 40-52 s of every ~105 s of learner time). Snapshot the
  new rows, run the net outside the lock, write the targets back.
- **Generation outruns consumption ~5x.** Round 69 trained on 22.5-24 % of
  the 25 M rows it generated (sleep 0), and under `--relabel-mode new` every
  generated row costs one forward pass — the unused rows tax the learner
  directly. Fewer actors, or keeping one snapshot in N, cuts relabel time in
  proportion.
- **The value path has no prefetch.** Round 72 measured prefetch +19 % and
  batch 1024 +25 % on the PG path only (batch 1024 later OOMed; 512 is the
  safe ceiling).
- Minor: `play_recorded_game` evaluates `eval_material_public` for both seats
  at every snapshot (`RecordedGame.heur`), read only by `--calibrate` /
  `--pairwise`, never by `actor_loop` — part of a ~6 % snapshot block. Only
  worth taking if the actors ever become the bottleneck.

## Commander — the pod A/B, and what the heuristic's pod play is (not) limited by (2026-09-26)

**Instrument.** `bot_ladder --commander --a A --b B` (`pod::run_pod_hero_games`):
A in one seat, B in the other N-1, each deal played N times with A in each
seat, so seat order and the deal cancel inside a deal group — the pod
version of the duel ladder's seat-swapped pairs. Read: A's share of wins
against 1/N, standard error over deal groups. The mirror null is exact (the
same pilot everywhere plays one game N times; A wins it once): 25.0 % ± 0.0.
Release-fast, 24 threads: a 4,000-game four-seat run is 5-25 s.

**Readings** (four seats; field = `pod_field(4)` unless named):

| A in a B field | share | x its seat's due |
|---|---|---|
| `dflt` in `baseline` (2,000) | 36.8 % ± 0.8 | 1.47x |
| `baseline` in `dflt` (2,000) | 15.8 % ± 0.6 | 0.63x |
| `mcts-dflt-256` (material leaf) in `dflt` (92) | 21.7 % ± 3.9 | 0.87x [0.56, 1.18], ~52 CPU-s a game |
| board power in the defender ranking, five fields (4,000 each) | — | 1.02 / 0.99 / 1.03 / 1.02 / 0.99x |
| kill-first defender (over an opposing monarch) (4,000 x 2) | 24.9 % ± 0.1 | 1.00x, near-zero incidence |
| chump a commander about to deal its 21st point, four fields | 25.0 % ± 0.0-0.1 | 1.00x, zero incidence — adopted as the rules fix |

The other fields were precon seats 53/55/64/89, 100/116/121/140 and
150/163/170/181. **Which opponent the heuristic attacks is not what limits
it in a pod** — the survey's "it gangs up on the weakest seat" is true and
costs nothing measurable against a field of itself, and precon pods almost
never end by commander damage. The survey's other pod leads, unmeasured:
the attack/block sims see one opponent's crack-back (their horizon is the
next seat's turn), every vote is `AutoDecider`'s option 0, the commander
always goes home (`CommanderRedirect` is never the bot's choice), and the
recast ignores tax. Each is now one flag and one A/B away from a reading.

**Votes — adopted (`EvalWeights::option_eval`, 2026-09-26).**
`Decision::ChooseOption` had no arm in `decide_pending_policy`, so every
ballot and every other "choose one of these" a bot answered was option 0 —
facing Tyrant's Choice it voted to sacrifice its best creature rather than
lose 4 life. The arm settles each option on a clone (`settle_answer_with`)
with the rest of the same source's asks answering alike, so a majority
ballot is priced as "this option wins" rather than against everyone else
voting option 0.

- *Incidence* (an uncommitted census, every seat on the flag, all 183
  decks in 46 four-deck groups x 20 games): 482 asks in 920 games, 138
  (29 %) answered other than 0. Galadriel, Elven-Queen's per-combat vote is
  95 of them and one group (Y'shtola / Galadriel / Daxos / Ixhel) 199;
  Círdan, Elrond, Vault 11, Tivit, Lieutenants of the Guard and the
  Planechase / Selvala / Fame-or-Fortune ballots the rest. **Two-player
  pools: zero** (cube / sealed / SoS / fixed, 400 games each) — the flag
  cannot move the duel ladder or `--bench`.
- *Pod A/B* on the eleven groups with the most asks (the Galadriel group
  8,000 games at seed 7300, ten more 4,000 each from 7400): 12,052 of
  48,000, **25.11 % vs 25.00 % due, +52 wins at ~2.5 SE**; eight groups
  1.00-1.01x up, three exact, none down. Tiny — votes are rare and most
  are low-stakes — but one-signed and free (games/s unchanged). Control
  `optvote-off`.

**The crack-back horizon — adopted (`EvalWeights::pod_horizon`,
2026-09-27).** The attack sim stopped once the *next* turn's combat had
resolved: a duel's whole crack-back, one opponent of three in a four-seat
pod. Under the flag it runs through every live opponent's turn before ours,
and every defender in a sim combat declares its own blocks (the loop let the
lowest seat that could block declare and no one else). Duels are untouched
by construction. Pod A/B, `podhorizon` in one seat vs `dflt`:

| seats | groups x games | hero wins / games | x due |
|---|---|---|---|
| 4 | 12 x 2,000 (seeds 8100+) | 6,102 / 24,000 | 1.017x |
| 4 | 12 x 2,000 (seeds 8200+) | 6,189 / 24,000 | 1.032x |
| 6 | 8 x 1,800 (seeds 8300+) | 2,572 / 14,400 | 1.072x |
| 4, final build | 12 x 2,000 (seeds 8500+) | 6,114 / 24,000 | 1.019x |
| 6, final build | 8 x 1,800 (seeds 8600+) | 2,558 / 14,400 | 1.066x |

The effect grows with the seats the old horizon missed. Groups: 26 of 36
four-seat up, 14 of 16 six-seat. Costs: pods run 1.37x / 1.60x / 2.34x longer
at 4 / 6 / 8 seats with every seat on it (PERF candidates), and the default
pilot's pods last ~10 % more turns (four seats 56.9 → 62.9 at seed 9991) —
fewer alpha strikes. The first cut of the flag also skipped one trick window
after sim blocks in duels; the final build keeps the duel path exact, and
the final-build rows reproduce the first. Control `podhorizon-off`.

**Why a few decks win half their pods — open (2026-09-27).** A six-seat
census of every deck (4 shuffles x 31 groups x 120 games, `dflt`) has a win
rate spread of 11.2 points around the 16.7 % due: Gisela, the Broken Blade
64 %, Y'shtola 58 %, Giada 54 %, Valgavoth 45 %, Trostani 44 %, the bottom
five 1-3 %. Mostly lifegain decks. What it is NOT:

- *A Y'shtola card bug.* Her text and her deck's payoffs (Reaper's Scythe,
  Papalymo, Emet-Selch, the Wizard tokens, Champions from Beyond) read as
  printed; her drain fires only from the battlefield (an uncommitted probe
  tagged every damage event with the source's zone). Her edge is noncombat:
  ~37 damage a game from her own trigger at six seats, ~117 dealt in all
  against ~24 for an average seat; her combat output (63) is Nahiri's (61,
  26 %).
- *Being ignored by attackers.* The other seats aim 20 % of attackers at her
  — exactly 1 of 5 — and each hits her as hard as anyone.
- *The defender rule.* `EvalWeights::leader_target` aims attacks at the seat
  with the most material instead of the weakest. One seat on it among `dflt`
  wins 1.17x at four seats / 1.12x at six (`leader0`, any lead; eight groups
  each, seeds 10100+/10200+) and 1.10x / 1.08x with a 25 % margin — but
  with every seat on it the census barely moves (Gisela 64 / 65 / 68 %,
  Y'shtola 58 / 58 / 57 %, spread 11.2 / 10.5 / 10.4 for old / leader25 /
  leader0) and pods run 40-57 % longer (`leader0`) or 20-22 % (`leader25`).
  Left off.

- *The value of creature keywords.* The default prices every creature
  without its keywords (`keyword_pct` 0, a two-player result), so Gisela
  (flying, first strike, lifelink) reads as a vanilla 4/3 — and her pods are
  won in the air: a probe of her six-seat games has her deal 157 combat
  damage a game (Adriana 48), Angels and Gisela nearly all of it, and gain
  93 life. `EvalWeights::pod_keyword_pct` turns the term on at pod tables
  only: one seat on it 0.99-1.01x at 25 / 50 / 100 %, every seat on it
  (census) Gisela 67 → 64 %, Y'shtola 59 → 64 %, spread 11.7 → 11.8. Null.
- *Life on a curve.* It is not: the default counts life linearly
  (`concave_life` off), so a seat at 60 life is the material leader — the
  leader rule above aimed at it and it still won.

Gisela's engine cards read as printed (Angelic Accord and Valkyrie
Harbinger make a 4/4 at EACH end step after 4 life gained that turn; Serra
Ascendant is a 6/6 flying lifelinker for {W} at Commander life), so the
standing explanation is real deck strength against tables that rarely field
flying blockers. Not a card bug and not any one of these bot terms.

**Found on the way: two pod hangs** (the census's per-group timeout caught
them; `ptrace` is denied here, so the stacks came from `timeout -s ABRT` +
`coredumpctl debug`). A token chain past the board bound (two Redoubled
Stormsingers under two Harmonic Prodigies) and the attack search on a
token-swarm board (399 s for one declaration at 897 permanents). Fixed by
`e666ac0b1`; the rerun census (six and eight seats, 16,720 games) finished
every group.



## One net for every mode — the plan (2026-09-28)

The user's goal: one model that plays every game mode, Commander pods
included. This section is the plan as agreed; the step-1 subsection below
records what was built. It supersedes the 2026-09-18 design note's
*order* ("append a block, retrain, then pool the opponents") but not its
analysis — see "Why one layout break" below.

**Where the program stood when this was written.**

- The value net only runs in two-seat games. `encode_state` is two-seat by
  type (`let opp = 1 - seat`), and `net_eval::net_for_state` answers `None`
  at any other seat count, so every pod bot is the heuristic.
- The champion is a v5 net with a **164-row** name embedding, trained only
  on SoS sealed. The 183 pod precons use **~6,750 distinct cards**; the
  frozen snapshot has 874 of them and the champion's table 23 — every
  other card reaches the net as index 0 plus its 59 generic features.
- Nothing Commander-specific reaches the encoder: commander damage, tax,
  the command zone, monarch, initiative, poison. Life is scaled by 20 and
  library by 40.
- Where the net pays: as the 256-search's leaf, +4.25 in duels (r74); as a
  scored pilot +1.1, not adopted (r69). In pods the material-leaf search
  reads 0.87x its due share at ~52 CPU-s a game (2026-09-26) — so a pod net
  needs a consumer that pays, or it is round 62 again.
- The client's two-seat Commander game already searches on the sealed net,
  which cannot see commander damage.
- Pod self-play is cheap: `dflt` runs ~160 four-seat games/s.

**The model: one set of weights for 2..8 seats, the duel as the N = 2 case.**

1. *Seat-relative table encoding.* Slot 0 is the encoded seat, then every
   living seat in turn order. One shared object encoder; objects are
   grouped by (slot, zone) — battlefield, graveyard, stack, command zone,
   and for slot 0 only hand and library. Opponents' hidden zones are
   counts. A slot tag (turn-order distance) and a zone tag let attention
   tell whose object is whose; a duel is exactly one opponent slot.
2. *Per-seat features scaled by the format*: life over starting life (and
   over 20), library, poison, commander damage taken / dealt, commander
   tax, commanders at home / on the battlefield, monarch, initiative,
   teammate, deck size (40 / 60 / 100 names the format without a flag).
   Game globals: seats alive, turn and round, step, commander game.
3. *Cards by description as well as by name.* A per-card bag of
   descriptor tokens derived from the definition, embedded and averaged,
   beside the name embedding: the ~5,900 unnamed precon cards get an
   identity, and a new set no longer waits on the vocabulary freeze.
4. *Value head per seat*: one logit per living seat, softmax = each seat's
   chance to win. At two seats that is exactly a sigmoid of the logit
   difference, i.e. today's head. Target: the winner (a draw splits).

**Why one layout break, not the 2026-09-18 note's appended block.** That
note kept old checkpoints readable by appending. But the description
embedding changes the object layer's input anyway, the champion only knows
164 names, and two layout changes are two retrains. So the new format is a
separate net (`TableNet`, its own tensor names and shard magic) beside the
old one; the v5 champion keeps the duel leaf until the new net beats it.

**Steps.**

1. The encoder and the model in both crates (`crabomination_nn` inference,
   the candle trainer) with parity tests. **Built — see below.**
2. Data: an any-seat recorder (a pilot per seat, snapshots from every
   living seat's view, λ-returns per seat trajectory); a mode mixer balanced
   by *rows*, not games (a four-seat pod makes ~5x a duel's rows), roughly
   40 % duels (sealed, cube, SoS colleges, modern) and 60 % Commander
   (2 / 3 / 4 / 6 seats, decks dealt by power tier); ~20 precons held out
   entirely to read unseen decks; the name vocabulary grown to the pod pool
   (appended the frozen way); actors on `dflt`. First fix the two recorded
   learner leads (relabel under the window lock, 5x overgeneration).
3. Train four seeds; gates G1 and G2.
4. Gate G3. If it passes, pods get net-aware scored bots.
5. The pod search on the per-seat value (reward = my win chance at the
   leaf, horizon in laps of the table), and gate G4.
6. Wiring: `net_for_state`, the lobby, the client and `bot_ladder
   --commander` accept table nets at any seat count; v5 nets keep refusing.

**Gates** (pre-registered, four training seeds, paired, house rules):

- **G1, duels don't get worse**: `mcts-<table>-256` vs `mcts-net67-256` on
  sealed, 500 x 12, seeds 43 / 97. Pass at pooled >= -0.5; above +1 the new
  net replaces the champion. Also read cube and modern, which the champion
  never trained on.
- **G2, two-seat Commander**: the same comparison at two seats.
- **G3, pods with the heuristic**: `dflt` + the table leaf in one seat vs a
  `dflt` field (`run_pod_hero_games`), 4 and 6 seats. The net's "my chance
  to win" replaces the material-vs-all-opponents score. Minutes a cell, so
  it is the early warning.
- **G4, pods with the search**: >= 1.05x its due share at 4 and 6 seats, at
  a decision latency the client can accept.

**Risks named up front.** Retraining cost ~0.5 in the duel in r69; a mixed
net might too — G1's floor catches it, and the fallback is a duel-tuned
checkpoint of the same architecture, not giving up on N seats. If G3 and G4
both read flat, pods have no consumer yet (rounds 62 / 69's shape). The deck
net stays separate: Commander decks are fixed lists.

### Step 1 — built (2026-09-28): the table net, its encoder, and parity

Nothing here trains, loads a net at play time, or changes a duel: the v5
champion, `encode_state`, every pilot and every golden trace are untouched.
The duel encoder's refactor is code motion, and measured as such: 4,310
`encode_state` outputs (both seats, every action of four seeded two-seat
pods) hash identically before and after (FNV over the `Debug` text). Files:

- `crabomination_nn/src/table.rs` — `TableState` (slots x six zones, seat
  rows, a per-state descriptor table), `TableRow` and the `CRTB` shard
  (version 1, its own magic so a play-net shard can never decode as one),
  and `TableNet`: load (shape-checked, stack all-or-nothing, training-only
  heads ignored) and forward (per-slot probabilities; `win_prob` = slot 0).
- `crabomination_ml/src/table.rs` — the candle mirror: `TableConfig`,
  `TableModel`, `make_table_batch` (a batch mixes seat counts, padded with a
  seat mask), `TableTrainer` (AdamW; value loss = cross-entropy of the
  per-slot softmax against the result share, plus 0.25 x per-slot life MSE
  and game-length MSE).
- `crabomination/src/server/encode_table.rs` — `encode_table(g, seat,
  vocab)` and `table_slots`; the seat and global feature tables are in its
  module doc.
- `crabomination/src/server/card_tokens.rs` — descriptor tokens.
- Shared, not duplicated: the transformer blocks (`run_tblocks` /
  `load_tblocks` in the nn crate, `TBlockLayer::{build, forward}` in the
  trainer), and the duel encoder's board object (`BoardContext`,
  `encode_board_object_into`), stack item and library helpers.

**The layout.** Slot 0 = the encoded seat, then living seats in turn order
(reversed turn order honoured, departed seats absent). Zones per slot:
battlefield, graveyard, stack (items the seat controls), command zone, and
for slot 0 only hand and library. Objects: the duel encoder's 59 features
verbatim, plus 59 is-a-commander, 60 command-zone tax, 61 attacking the
encoded seat (or its planeswalker), 62 goaded — `TABLE_OBJ_FEATS` 63.
`SEAT_FEATS` 38, `TABLE_GLOBAL_FEATS` 16. Standard sizes: emb 32, obj 64,
seat 128, trunk 512 / 256, value 64, `DESC_BUCKETS` 16,384, 8 slot tags
(slots past the eighth share the last).

**Architecture.** `relu(obj · [name ⊕ mean(desc tokens) ⊕ feats])`;
optional pre-LN blocks over every object at the table with zone + slot tags
added at entry; mean/max pool per (slot, zone); a shared seat layer plus a
per-slot row; trunk over `[me ⊕ mean(opps) ⊕ max(opps) ⊕ globals]`; per-slot
logit `value2 · relu(value1 · [trunk ⊕ seat])`, softmax over the living
slots. Two slots = `sigmoid(l0 − l1)` (a test holds it).

**Descriptors.** The definition's `Debug` text lexed into capitalised
identifiers (bare and qualified by their field: `keywords.Flying`,
`effect.DealDamage`), non-zero integers under their field (bucketed 0-10,
11-20, 21+), and `field=true`; `None`, zeroes and the three wrapper structs
every card prints are dropped. FNV-1a into 16,383 buckets, sorted set,
memoized per thread by (name literal, P/T, ability counts). Sample: Sigarda,
Host of Herons is 39 words before the noise cut (`keywords.Hexproof`,
`supertypes.Legendary`, `effect.OpponentsCantMakeYouSacrifice`, ...).
Caveats, both documented in the module: an engine rename moves a word's
bucket (a trained net then reads an untrained row), and two different
tokens with the same name, stats and ability counts share the first-seen
descriptor on a thread.

**A hidden-information fix the duel encoder does not have.** An opponent's
face-down permanent (or face-down spell) encodes as card 0 with no
descriptor, mana value and pips zeroed — the nameless 2/2 CR 708.5 says it
is. `encode_state` still reads a face-down card's printed identity; left
alone because it moves the champion's inputs, and morph is ~absent from the
SoS pool it was trained on.

**The library groups by name, not by vocabulary index.** The duel
encoder's `library_counts` folds every off-vocabulary card into one entry
(index 0); in a Commander library that is most of the deck.

**Tests.** nn: hand-computed forward (descriptor mean, the softmax), two
slots = sigmoid of the gap, opponents are a set under equal slot tags,
shard round trip, partial stacks and cross-format files rejected, vocab
padding. Trainer: parity at 1e-4 on random tables of 2-6 seats *in one
batch* (with and without blocks) and on **engine-encoded** four-seat pod
states; padded slots take no probability; one trainer learns "highest seat
feature 0 wins" across 2-6 seats (373 / 400 fresh winners, chance ~116;
768 training tables reached only 272 — 37 noise features a seat overfit a
small set). Engine: slot order (reversed, eliminated), a duel's table
objects equal `encode_state`'s objects, face-down hiding, Commander state
(tax, damage both ways, monarch, 40-life scales), and a real four-seat pod
at turn 6 encoding deterministically from every seat through two random
table nets. Descriptors: deterministic sorted sets, Bolt ~ Shock closer
than Bolt ~ Bears, numbers bucketed, noise dropped.

**Deliberately not in step 1**: a policy or belief head (the play net's
optional heads; the search and the determinizer consume them, so they come
with step 5), the AVX2 wrapper the play net's forward has, any cost reading
of the forward (unmeasured), the name vocabulary's growth to the pod pool
(step 2), and any wiring into `net_eval` / pilots (step 6).

### Steps 2-6 — where each lands in the code, and what is still open (2026-09-29)

Written so the next session starts from the code, not from this plan's
one-liners. Function names, not line numbers — the branch moves daily.

**Step 2 — data.**

- *Recorder.* `selfplay::play_recorded_game` / `play_recorded_game_mcts`
  are two-seat by type (`[EvalWeights; 2]`, `sealed_game_template`,
  `players[1 - seat]`, `traj = seed << 1 | seat`). The any-seat recorder is
  a new function beside them, not a widening: build the state from a mode
  (sealed / cube / SoS / modern templates, or `pod::build_pod_template` over
  dealt decks), drive it the way `pod::play_pod_game` does (one bot per
  seat, `next_action_settled`), and at each snapshot `encode_table` every
  living seat. A seat's trajectory ends when it leaves the game — its last
  row is labelled then, not at game end.
- *Labels* (`TableRow`): `win` = one-hot on the winner in the row's slot
  order; a draw or a stall splits the share across the seats still in
  (today's recorder drops draws — pods must not, or long stalled pods
  vanish from the data); `life` = final life / starting life, clamped
  [0, 1.5], 0 for a seat that lost; `game_len` as the play net's.
- *λ-returns are scalar today* (`SampleWindow::relabel_lambda`,
  `lambda_targets`, both over `TrainRow`). The table version bootstraps on
  the net's per-slot softmax of the *successor row of the same trajectory*
  — whose slots can differ (a seat left), so map by seat id, not by slot
  index, and renormalise over the seats still in. Needs the seat ids on the
  row: add them to `TableRow` (a shard version bump) before the first
  shard is written, not after.
- *Mixer.* Sample a mode per game, weight by the rows it will produce
  (a four-seat pod ~5x a duel). Decks: the ladder's sources for duels;
  `pod::target_decks()` dealt by `pod::power` tier (as the client's
  `resolve_pod_decks` does) for pods. Hold ~20 precons out by *deck index*,
  fixed and listed in the pre-registration, never dealt to actors.
- *Vocabulary.* Append the pod pool's names to `VOCAB_SNAPSHOT` the frozen
  way (end of the array, a coverage test like `vocab_covers_the_sos_pool`),
  so `Vocab::sos_sealed` covers them. That grows the v5 champion's padded
  table too — harmless (zero rows = unknown, as today) but it moves
  `vocab_fit`'s upper bound, so run its tests.
- *Trainer loop.* `selfplay_train` is `TrainRow`-only; the table run is a
  second loop (or binary) on `TableTrainer`. Fix the two learner leads
  first (ML_NOTES "Throughput", 2026-09-25): relabel outside the window lock,
  and generation ~5x consumption.

**Step 3 — G1 / G2 need a table pilot in the ladder.** A `bot_ladder`
profile whose leaf is a `TableNet` (its own registry slot beside
`SLOT_BEST`, loaded from a file named on the command line — the v5
`nets/champion.safetensors` stays where it is). Scored and search variants,
so G3 reuses the scored one.

**Step 5 — the pod search.** Today, in `server/mcts.rs`: `MctsBot::reward`
is material for the searching seat against every hostile seat summed and
squashed (a paranoid reward — the table as one opponent); the horizon is
`horizon_turns` (3), less than one lap at four seats; rollouts run one
`HeuristicBot` per seat. In `server/bot.rs`: `determinize_hidden` redeals
every other seat uniformly, and `determinize_hidden_belief` applies ONE
belief vector to every opponent. The step: reward = the table net's slot-0
probability at the leaf; horizon counted in laps (`turns x living seats`);
a per-opponent belief — the belief head, when it is added, predicts a hand
per slot — and the policy head for priors. Budget read first: at ~52
CPU-s a game (material leaf, 256 iterations), a client pod decision needs
the latency number before any iteration count is chosen.

**Step 6 — the refusals to lift, for table nets only.**
`net_eval::net_for_state` (answers `None` unless two seats),
`lobby::default_bot` and the client's `menu::local_bot` (heuristic above
two seats), and `bot_ladder --commander`'s refusal of any `net_slot != 0`
profile above two seats. v5 nets keep all four refusals — they cannot read
a pod.

**Open decisions, none taken yet:**

- Duel lobby: if G1 passes but reads under +1, the lobby keeps the v5
  champion for duels and the table net serves pods only — two nets loaded.
  Acceptable, or wait for a table net that clears +1?
- Whether 2HG gets training rows: no driver seats it today (engine-only),
  so it has no data source until one exists.
- The exile zone: face-up exile (impulse draw, adventures, foretell counts)
  is a count per seat, not objects. Add a zone only if a census says the
  bots trade on it.
- `encode_state`'s face-down leak (step-1 note): fix when the v5 champion
  retires, not before.

## Round 80 — the pod evaluation as a share of the table: the heuristic's ADOPTED at T = 60 (1.070x / 1.035x); the search's leaf +1.76, under its bar; the pod search was never weak (1.25x) (2026-10-02)

Pre-registration: `.ladder/run_r80_pod_share.sh` (every stage's rule is in
its header, each written before that stage's first cell).

**The defect, from a code reading.** `eval_material` scores a seat as its
material less the **sum** of every hostile seat's, and the search's leaf
squashes that as `sigmoid(m/30)` (`0.5 + 0.5·tanh(m/60)`). A duel starts at
m = 0. A four-seat pod starts at m = −136 (40 life and 7 cards a seat),
leaf 0.011, the squash's slope 1/24 of a duel's; six seats −272, leaf
0.0001, slope ~1/2000. UCB1's exploration term (1.0) then dwarfs every gap
between arms, and a rollout that knocks out *any* seat removes a whole
seat from the sum (~9x the leaf, whoever it was). The heuristic's own
comparisons don't saturate (they compare raw integers), but they price
hurting any one opponent as much as developing oneself, and a knockout of
the weakest seat as a whole seat's material.

**The change.** `pod_soft_material` (bot.rs): with two or more living
hostile seats, `T·logit(share)`, `share = exp(m_me/T) / Σ exp(m_s/T)` over
the seat and the living hostile seats, `m` each seat's own material
(`seat_material`'s terms, one battlefield walk) — the seat's material less
a soft maximum of the opponents'. `None` otherwise, so a duel (or a pod's
last two) runs the old difference exactly. Three opt-ins:
`EvalWeights::pod_share_leaf` (the search's leaf only, as the share itself),
`EvalWeights::pod_share_eval` (the heuristic's evaluation, rounded to the
unit grid, so also the leaf through `eval_material_for_mcts`), and
`MctsConfig::pod_lap_horizon` (horizon `max(horizon_turns, living seats)`,
fuel in proportion). Tests: duel exactness to the bit for both, an even
three-seat table at `−T·ln 2`, a leader's Giant worth more than a
trailer's where the sum prices both the same, and the four-seat turn-0
leaf at 0.25 (share) vs < 0.02 (sum).

**The flatness, measured** (`CRAB_MCTS_TIMING`, new lines: leaf mean, best
− worst arm mean a decision, how rollouts ended), a 48-game probe on a
field outside the pre-registered list: best − worst arm mean **0.021**
(sum) vs **0.051** (share) a decision; leaf mean 0.091 vs 0.251; no
rollout ended on fuel (95 % on the horizon, 5 % game over). Cost 14.3 vs
16.9 CPU-s a four-seat game with the search in one seat.

**Stage scored: one seat among `dflt`** (12 four-deck fields, precons
1+4j / 47+4j / 93+4j / 139+4j, 2,000 games each, seeds 11000+; 12 six-deck
fields, 1,800 games, seeds 12000+):

| hero | 4 seats (24,000) | 6 seats (21,600) |
|---|---|---|
| `podshare15` | 1.057x [1.040, 1.073] | 1.028x [1.004, 1.052] |
| `podshare30` | 1.063x [1.047, 1.080] | 1.031x [1.007, 1.054] |
| `podshare60` | 1.070x [1.054, 1.087] | 1.035x [1.011, 1.059] |

The temperatures do not separate (paired differences within ±0.4
points); the point estimates rise with T. Every one a candidate.

**Stage census: every seat on it** (same fields and seeds), against every
seat on `dflt`: `podshare60` turns −1.4 % / +0.0 % at four / six seats,
undecided +0.00 / +0.01 points; `podshare30` +0.6 % / +2.1 %. The rule
(adopt at the first of 60 / 30 / 15 within +15 % turns and +0.5 points
undecided) **ADOPTED `pod_share_eval: 60` on the default**, control
`podshare-off`. Unlike `leader0` (1.17x as one seat, 40-57 % longer pods
with every seat on it), the share does not slow the table. `--bench`
counters byte-identical; the seeded pod table re-blessed (the adoption
alone moves it; same winners).

**What the adoption also changes.** `mcts-dflt-256`'s pod leaf now squashes
the soft material: an even four-seat table reads `sigmoid(−60·ln 3 / 30)` =
0.10, not 0.011 — ~8.6x the old slope there, still not the share itself
(`pod_share_leaf`). The search stage below ran on the pre-adoption binary,
so its control is the old sum.

**Stage search — READ (2026-10-03).** Hero in a pre-adoption `dflt` field,
the twelve four-seat fields, 384 games each (1,152 deal groups, 4,608
games an arm), every arm on the same deals:

| hero | share | x due | leaf mean | best − worst arm |
|---|---|---|---|---|
| `mcts-dflt-256` (the sum) | 31.27 % ± 0.59 | 1.251x [1.205, 1.297] | 0.124 | 0.032 |
| `mcts-share-256` | 33.03 % ± 0.58 | 1.321x [1.276, 1.367] | 0.340 | 0.084 |
| `mcts-sharelap-256` | 33.64 % ± 0.58 | 1.345x [1.300, 1.391] | 0.301 | 0.083 |

Group-paired: share − control **+1.76 points ± 0.75, 95 % [+0.28, +3.23]**
(9 of 12 fields up); sharelap − share +0.61 ± 0.74 [−0.84, +2.06] (7 of
12); sharelap − control +2.37 [+0.90, +3.83] (not a pre-registered
contrast).

- **`pod_share_leaf` NOT adopted.** The effect is real (the interval clears
  0) and runs through the predicted mechanism (the arms separate 2.6x
  wider), but it is under the pre-registered +2.0. The rule had a gap — a
  positive interval below the bar was neither "adopt" nor "close" — and it
  is read as not adopted rather than moved after the fact.
- **The lap horizon NOT adopted** (under +1.5, the interval spans 0).
- **The pod search was never weak.** The material-leaf search reads
  **1.251x** its due share in a `dflt` field over 4,608 games; the
  2026-09-26 reading of 0.87x was 92 games ([0.56, 1.18]) on an older
  engine. So it already clears the plan's G4 strength bar (>= 1.05x, the
  interval above 1.00x) without any net, and the lobby's "pods get the
  heuristic" is a latency choice now, not a strength one — the next pod
  lever is a latency read for `mcts-dflt-256` at four and six seats
  (~15 CPU-s a four-seat game at 256 iterations, one searching seat), not
  its leaf.
- **The adoption above already moved the default search's leaf** (0.10 at
  an even four-seat table, not 0.011), so the leaf question is now
  `pod_share_leaf` against *that* default, not against the sum this stage
  read. Not run.
- **A stuck-rollout lead.** In one field (precons 41 / 87 / 133 / 179),
  41-48 % of every arm's rollouts end on `STALE_ROUNDS` (eight policy
  rounds with no action) — or on a rejected decision answer, which the
  `CRAB_MCTS_TIMING` "stale" bucket also counts — and are scored before
  the horizon. Every other field reads 0.0 %. A deck-specific stall of the
  rollout policy; unread.

**Not yet read.** The heuristic's cost per decision with the share on
(one battlefield walk plus an `exp` per hostile seat per evaluation; the
census ran beside the search stage, so its wall clock is not a reading).
The search stage's wall clock is contaminated the same way (the census,
two suites and three builds ran beside it), so no per-arm cost is
recorded.

## Round 81 — the value net retrained on today's actors: +1.36 as a scored pilot and +1.05 as the search leaf over the champion, both over their bars; a champion swap is PROPOSED, not made (2026-10-20)

Pre-registration: `.ladder/run_r81_retrain.sh` (the `gate` header was written
before its first cell). Round 69's recipe verbatim (`--attn --lambda 0.7
--games 250000 --steps 200000 --window 500000 --lr 1e-4 --lr-cosine 60000
--relabel-mode new --stop-after-stale 12 --actors 3`), four training seeds,
CUDA learner on the 4090, ~23 min a seed. Holdout AUC 0.8237 / 0.8239 /
0.8116 / 0.7965 (s43 / s97 / s151 / s199; not comparable across regimes).
The reference is the committed `nets/champion.safetensors` — round 69's
round-57 control nets are not on this box, so this is "fresh vs champion",
not "fresh vs old data".

**Scored** — `net67` vs `dflt`, sealed, 1 000 games x 12 decks, ladder
seeds 43 / 97:

| net | seed 43 | seed 97 | − champion |
|---|---|---|---|
| champion | 49.9 | 49.6 | — |
| r81 s43 | 52.1 | 52.0 | +2.30 |
| r81 s97 | 50.8 | 50.9 | +1.10 |
| r81 s151 | 51.0 | 50.6 | +1.05 |
| r81 s199 | 50.8 | 50.7 | +1.00 |

Pooled **+1.36 [+0.37, +2.36]** (t, four training seeds) — over the +0.5
bar on the point estimate, every seed positive. The champion still reads
~50 on this pilot (round 62 / 69's "the leaf adds nothing scored"); the
fresh nets don't.

**Search** — the best fresh net (s43) and the champion as the leaf of
`mcts-net67-256` vs `mcts-dflt-256`, 500 games x 12 decks:

| leaf | seed 43 | seed 97 | mean |
|---|---|---|---|
| r81 s43 | 53.6 [52.6, 54.5] | 56.2 [55.3, 57.1] | 54.90 |
| champion | 52.9 [51.9, 53.8] | 54.8 [53.8, 55.7] | 53.85 |

Fresh − champion **+1.05** (+0.7 / +1.4 by ladder seed), over the +0.5
bar — one training seed, so it is the best-of-four's reading, not the
pool's. 5h54m wall clock for the gate on 22 threads.

**Reading.** Unlike round 69 (fresh − old −0.49), retraining paid on both
pilots: the actors have moved through rounds 70-80's adoptions and the
engine fixes since, and the champion was trained on neither. Per the
pre-registration the lobby is NOT flipped — swapping `nets/champion.safetensors`
for `nets_r81_s43/best.safetensors` is the user's call, and the honest
caveat is that the search reading is one training seed's.

## Round 82 — Reality Fracture: card values measured by play make a +12-point sealed builder; an FRA-trained value net (gate pending) (2026-10-23)

**Why.** The user wants the model's help building FRA sealed decks, and asked
whether its card rankings match Draftsim's. "The model" had no FRA opinion:
277 of FRA's 280 names were off the vocabulary (the champion trained on SOS),
so the net saw every FRA card through its generic object features, and the
builder ranked cards by `base_score + quality`, a hand-written proxy.

**Card ratings (`fra_card_eval`).** 4,000 FRA sealed pools, v3 builder, 30
random pairings x 2 seat-swapped pairs = 240k games per pilot. Each card's
value is a ridge coefficient: the match margin regressed on (copies in deck A
− copies in deck B), λ by 5-fold CV. Rank agreement (Spearman):

| engine rating | Draftsim | Draftsim, commons | 17lands GIH |
|---|---|---|---|
| builder static score | 0.06 | **−0.46** | −0.10 |
| builder maindeck rate | 0.09 | −0.36 | −0.06 |
| sim value (`dflt`) | 0.28 | 0.15 | 0.28 |

Draftsim itself agrees with 17lands' early GIH data at 0.31, so the sim value
predicts human results about as well as Draftsim does. The values' split-half
reliability is 0.95; the `net67` and `dflt` values agree at 0.96, which is the
off-vocab net adding nothing. The static score's failure is specific:
- Colourless cards get +5, so the builder played colourless artifact
  creatures in about 75 % of decks.
- Noncreature spells get no quality, so it played removal rarely (Memory
  Trap 3 %, Last Gasp 8 %).
- It never played the common dual lands.

**The rated builder — ADOPTED for FRA sealed construction.**
`card_ratings::FRA_SIM_VALUE` (223 nonland cards in 30+ decks) is mapped
onto the static score's scale: mean and spread matched, `6.31 + 1.24 x
value`. Under `SimConfig::rated_cards` it replaces a rated card's
colour-independent score in both the picks and the v3 shape ranker. The race
(`fra_card_eval --ab`) builds both decks from the same pool and plays them
seat-swapped. Pools are fresh seeds, not the seed-7 pools the values came
from, and the interval is pool-level:

| pilot | seed | rated vs v3 |
|---|---|---|
| `dflt` | 43 | **62.24 %** [61.57, 62.92], 2 000 pools x 16 games |
| `dflt` | 97 | **62.49 %** [61.82, 63.15] |
| `net67` | 43 | **60.61 %** [59.93, 61.28] |
| `mcts-dflt-256` | 97 | **61.62 %** [58.41, 64.84], 400 pools x 2 |

That is +12 points, against builder v3's +3. It holds under a pilot other
than the one whose games produced the values, so it isn't the scored bot
agreeing with itself. `rated_cards` stays **off** by default: only FRA cards
are rated, and the training field and every gate deck keep their builder.
It is used by `fra_card_eval --build POOL.txt`, the sealed helper. That mode
prints the best of 64 rated builds of a player's pool and the pool ranked by
value.
- **Open:** re-measure the values under the rated builder (its decks select
  differently).
- **Open:** whether the colourless +5 also costs SOS builds.

**Also this round:**
- Five FRA prepare creatures were missing from the catalog, found by name
  resolution. They are added, and SHIPPED's "280 / 280" is corrected.
- `fra_mode` adds an FRA booster sheet with Scryfall rarities: 14-card
  packs of 1 R/M (mythic 1 in 8), 3 U and 10 C. `CRAB_SEALED_SET=fra`
  switches every `selfplay::sealed_pool` caller.
- The FRA names are appended to `VOCAB_SNAPSHOT`, with a coverage test.
- The FRA puzzle set (`bot_puzzles --set fra`) is up;
  `.ladder/fra_puzzles/PUZZLES.md` has its scores.

**The FRA value net — scored gate CLEARED (+4.40); the search cells
are running.** Pre-registration: `.ladder/run_r82_fra.sh`. Round 81's recipe
verbatim on FRA sealed actors, four training seeds. Holdout AUC by seed:
0.8153 (s43), 0.8243 (s97), 0.7919 (s151), 0.7774 (s199). That is the
FRA regime's own holdout, not comparable with SOS. s43 and s97 took ~57 min
each, because the builder races shared the CPU; s151 and s199 took ~37 min.
The gate is FRA sealed: `net67` vs `dflt`, 1 000 games x 12 decks, ladder
seeds 43 / 97.

| net | seed 43 | seed 97 | mean | − champion |
|---|---|---|---|---|
| champion (SOS) | 48.2 | 48.5 | 48.35 | — |
| FRA s43 | 51.8 | 52.8 | 52.30 | +3.95 |
| FRA s97 | 53.4 | 54.7 | 54.05 | +5.70 |
| FRA s151 | 51.7 | 53.9 | 52.80 | +4.45 |
| FRA s199 | 50.8 | 52.9 | 51.85 | +3.50 |

Pooled fresh − champion is **+4.40 [+2.89, +5.91]** (t, 4 seeds), far over
the +0.5 bar. Two readings:
- **The champion is a net *loss* on FRA**: 48.35 against plain `dflt`. Its
  SOS-trained leaf misprices an off-vocab board.
- **Every FRA net is a net *gain*.** Playing the set taught the net what
  the generic features alone could not.

Per the pre-registration, the FRA nets are **proposed for FRA play**.
`nets/champion.safetensors` stays the SOS net and is not swapped; whether
to ship `nets_r82_fra_s97/best.safetensors` as an FRA net is the user's
call.

On the puzzles, the s97 net under `net67` solves 11/16 (it adds FP14,
flashback); the champion solves 10/16. Search scores 8/16 with either net.
The search cells (s97 and the champion as the leaf of `mcts-net67-256` vs
`mcts-dflt-256`, 500 x 12, seeds 43 / 97) started 2026-10-23 10:27, at
about 1h45m a cell.

**Search gate — CLEARED (2026-10-25).** `mcts-net67-256` vs `mcts-dflt-256`,
FRA sealed, 500 x 12:

| leaf | seed 43 | seed 97 | mean |
|---|---|---|---|
| r82 FRA net (s97) | 53.0 | **54.8** | 53.9 |
| champion (SOS) | 50.3 | **50.0** | 50.15 |

Fresh − champion **+2.7 / +4.8, mean +3.75**, over the +0.5 bar: the FRA net
is an FRA lobby candidate (recorded; nothing is swapped). The seed-97 pair is
both cells re-run on one binary (`.ladder/r82/run_g97_v2.sh`): the 2026-10-23
champion cell was interrupted, and its fresh partner (54.2) ran on an older
binary. On FRA the champion leaf adds nothing over the material leaf (50.0 /
50.3) — the off-vocabulary net is pure noise there — while the FRA net makes
the search +3.9.

Found while reading the r82 replays (`CRAB_DUMP_TRACES`, 2026-10-25), both
behind flags pending their ladder reads: the MCTS main phase skipped 646 of
4,226 land drops (`mcts_land_first`; the land arm ties "pass" because the
rollout plays the land later; 31 % of the misses at 6+ lands, 5 % at <= 3;
the A/B read 49.5 ±2.2, so the misses are mostly flood), and Icy Reception's
counter mode was invisible to the counter pickers (`modal_counters`).

**The card values re-rated under `fra-fixes` (2026-10-25, ADOPTED).** The
seed-7 run's exact pools and schedule (4,000 pools, 30 rounds x 2 pairs,
240k games, 4 minutes), only the pilot changed: `fra-fixes` (every FRA
flag, including `tap_timing`, `no_empty_attacks`, `modal_counters`). Draftsim
agreement 0.32 overall (`dflt` 0.28), 0.67 on rares (0.57); 17lands 0.29.
The moves are the misplays the flags fixed: Icy Reception −1.34 → −0.71,
Living Library −0.92 → −0.25, Academic Ascent 0.95 → 2.93, the burn
+2.7..+3.4 (Charge the Sanctum, Essence Burn, Terminal Criticism). The
rated builder against v3 under `fra-fixes`, 2,000 pools x 16: old table
62.25 / 61.90, new **63.34 / 62.57** (seeds 43 / 97). Ratings in
`.ladder/fra_card_eval/ratings_fra_fixes.tsv`; SCALE / OFFSET re-matched
(1.295 / 6.444).

**`fra_card_eval --build --by-play`.** The builder chooses colours by summed
card score, and on the user's pool that choice was 12 points off: W/U at
50.1 % against a 400-deck field while its own W/G build in the same pool won
62.7 % (`--gauntlet`). `--by-play` builds every two-colour pair plus the
builder's pick and races them on one field (under a minute); on that pool it
takes W/G (58.5; the builder's pick 47.5, W/R 43.9).

**Recommender and net audit (2026-10-25).** The user: "audit for more
net/recommender shortcomings". New instrument: `fra_card_eval
--audit-builder` builds each random FRA pool's pick plus variants of it and
races every list on two independent 60-opponent fields, so a choice made on
field A is judged on field B (no winner's curse). Work dir
`.ladder/fra_builder_audit/` (`an.py`, `flat.py`, `v5.py`).

| finding | reading |
|---|---|
| colour choice by play, over the builder's pick | +2.92 ±0.59 / +3.48 ±0.69 / +2.97 ±0.70 (seeds 43 / 97 / 151) |
| every pick has 16 lands (the judge sums spell scores) | a proper 17-land build +0.08 ±0.52, 18 lands −0.53: not the defect |
| pick's lowest-value spell → best unplayed spell | +1.97 ±0.35; → any basic +1.73; a light basic → heavy basic −1.40 |

The swap readings name the defect: the builder plays cards its own values
rank last. **The rated scorer kept the static +6 an on-colour pip**, about
4.6 rating points a pip against a table whose spread is ±2.4, so a
double-pip card outranked a better single-pip one and the shape sums leaned
pip-heavy. Without it (`score_brief_rated`, ADOPTED): +1.44 ±0.81 / +1.77
±0.67 (seeds 199 / 211), and the colours change in 58 % of pools. Two more on
top, ADOPTED together: a two-colour hybrid `{G/U}` counted as both colours,
which kept Tam's Resistance out of every G/x deck but G/U
(`CardBrief::fits` / `off_pips`, rated path only), and unrated cards kept the
pip bonus the rated ones lost: hybrids +0.49 / +0.96, unrated +1.47 / +2.23,
both **+2.99 ±0.63 / +3.19 ±0.62** (seeds 307 / 401, 300 pools).

The unrated rule exposed thin ratings: on the user's pool it cut Guiding
Hydra, rated by play at +5.75 but from 25 decks, under the 30-deck cut. The
v3 builder that makes the rating run's decks seldom plays some cards. Re-rated
on 16,000 pools (Hydra 91 decks, +6.66), then with `--explore 3` (three of
each deck's spells swapped for left-out on-colour pool cards; Way of the
Wildspeaker 17 → 241 decks, +4.45; 12 cards left under the cut, Draftsim
agreement 0.29). `scripts/fra_card_table.py` emits the table. Rated builder
vs v3 (`--ab`, 2,000 pools x 16): **66.55 / 65.58 %** (seeds 43 / 97),
against 63.34 / 62.57 before this round; the unexplored 16,000-pool table
66.19 / 66.02 (a tie; the explored one is kept for coverage).

`--build` now races by play by default (`--static` is the old build). On
the user's pool it picks W/G with Hydra, still −2.84 ±1.93 behind the
user's hand-tuned W/G list on a field neither was tuned on (seed 97). The
cards in question rate +0.1..+0.9 apiece, inside what additive per-card
values can separate. The list plays two more cheap creatures, and one of the
builder's picks (Flourishing Grapple) needs creatures. A swap-by-play polish
after the build is the open lead.

**The FRA net, `--calibrate` on FRA (3,000 games).** AUC 0.801 against the
heuristic's 0.708, log-loss 0.536 / 0.616, 8.1 % of outputs outside
[0.05, 0.95]. `--calibrate` now prints per-card residuals (result − net,
clustered by game seat) and residual by own hand size. The net predicts
0.528 for both seats on average, a uniform optimism that does not move with
hand size (−0.01..−0.05 at every size), so it cannot reorder a seat's
choices. No card's residual beyond that offset clears chance: the largest
|z| is ~3 over ~600 card x zone cells. No per-card blind spot to train out.

**`--build` polishes by play (2026-10-25, ADOPTED for the helper).** The open
lead above, built. After the colour race, each round makes every swap of the
deck's six lowest-valued spells for the six best unplayed spells in its
colours, plus spell ↔ basic swaps (48 a round). It screens them on 200
opponents x 2 pairs, re-races the top three against the current deck on a
fresh 400 x 4 field, and keeps the best only if it wins there. The kept deck
is then judged against the unpolished one on a third field neither choice
saw. On the user's pool, three rounds brought back exactly the cards the
hand-tuned list plays (Vigorbloom Charm +1.11, Emergency Phytomedic +1.03,
Sureshot Sower +0.53). Polished vs unpolished: **+3.62 ±1.47** on the unseen
field. Against the user's own list (seed 97, a field neither was tuned on):
**+0.56 ±1.77**, a tie where the unpolished build was −2.84. Cost: about 4.5
minutes a pool on 22 threads. It is not measured across random pools (one
pool takes minutes), but each run prints its own unseen-field reading.

**Round 81's champion swap — MADE (2026-10-25, the user's call).**
`nets/champion.safetensors` is now `nets_r81_s43/best.safetensors` (sha256
966f436c…; the round-69 champion it replaces was 597184b8…, recoverable from
git). Its gate (round 81 above): +1.36 [+0.37, +2.36] as a scored pilot over
four training seeds, +1.05 as the search leaf on one. Every non-FRA game's
net leaf (client, lobby, server, `net67` profiles) reads it by default; FRA
games keep `nets/fra-champion.safetensors`. Any later "vs champion" reading
is against this net.

**FRA round two: the fixes on by default in the client, five more flags,
round 83 (2026-10-26).** The user asked for the remaining items. Work dir
`.ladder/fra_next/`.

- **The `fra-fixes` bundle is the client's FRA default (ADOPTED).** It was
  measured on the client's own pilot for the first time: MCTS 256 on the FRA
  net leaf, with the bundle vs without (`mcts-net67-fixes` vs
  `mcts-net67-256`, CRAB_NET=fra-champion, FRA sealed 200 x 12):
  **56.0 [54.4, 57.5] / 55.9 [54.3, 57.4]** (seeds 43 / 97). `local_bot`
  turns it on in FRA games; `CRAB_FRA_FIXES=0` turns it off. The lobby has
  no FRA format, so the client is the only FRA bot.
- **Five flags**, each on top of `fra-fixes`. Scored cells on 48 seeded FRA
  decks x 125 (`CRAB_SEALED_DECKS=48`, new; 6,000 games a seed), seeds 43 / 97:

| flag | what | reading | |
|---|---|---|---|
| `duel_pumps` | lethal pump in duels, spare-mana pump, stop at 1 toughness (Undulating Witness) | 50.1 / 50.2 | in `fra-fixes` |
| `hand_abilities` | discard-self kill from hand when uncastable (Proft, Sinister Mastermind) | 49.9 / 50.0 | in `fra-fixes` (rare; a visible misplay) |
| `trade_pressure` | send trade-at-worst attackers once the defender is within two swings | 49.9 / 50.0 | in `fra-fixes` (the user's ask, no measured cost) |
| `counter_reserve` | skip sorcery-speed casts that leave less than a held counter's cost (4+ mana) | **49.3 / 49.4** | NOT adopted |
| `mcts_cast_ties` | MCTS post-combat: cast a creature within 0.02 of "pass" | **48.7 / 48.9** (client pilot, 200 x 12) | NOT adopted |

  The MCTS idle turns were not noise: casting the creature on a near-tie
  costs ~1.2 points, so the search's pass carries information (a blocker
  held back, a trick's mana). The 2.2 % idle rate stands as play, not a bug.
  Holding counter mana loses more development than the counters win back,
  at least in this simple form. A version keyed to the opponent's likely
  plays is the open lead. Also fixed under `trick_riders`: Charge the
  Sanctum's untargeted mode carried the fight's creature as a stray target.
  Karn, Gilded Guardian needs no rule: the re-rated builder plays it in
  0 of 176 pools that hold it (the v3 builder: 87 %).
- **Round 83 — the FRA net retrained on `fra-fixes` actors.**
  `selfplay_train --actor-fra-fixes`, and the recorder now pushes the
  `duel_sinks` / `tap_timing` seat flags. Round 82's recipe otherwise.
  Pre-registration: `.ladder/run_r83_fra.sh`. Holdout AUC 0.8028 / 0.7753 /
  0.7719 / 0.7793 (s43 / s97 / s151 / s199; three stopped stale). **Gate:
  worse.** Scored (`net67-fixes` vs `fra-fixes`, 1,000 x 12, seeds 43 / 97):
  the r82 net 51.0 / 53.8, the fresh nets 51.45 / 50.65 / 49.95 / 48.70 a
  seed (means), **fresh − r82 −2.21 [−4.07, −0.36]** (t, 4 seeds), every seed
  negative. The joint bar (scored and search both > +0.5) cannot be met, so
  the search cells were stopped unrun. The r82 net stays the FRA net. The
  stale stops cut three seeds' data (133k–212k games against r82's 250k),
  but the one full-length seed (s199) is the worst, so data volume is not
  the explanation. Training on the pilot the net serves did not help it
  serve that pilot. An open question, not a lead, without a second recipe.

## Round 84 — rated opponents for FRA (+19.7) and SOS (+10.7); round 83's loss is not the pilot; deck shape +0.5 at 64 candidates; counter reads null; the round-84 net ties round 82, and the gate is a point harder than it reads (2026-10-26)

The six leads from the round-83 report, all queued at once. Work dir
`.ladder/r84/`; each run's script there carries its pre-registered reading.

- **#1 — the client's FRA opponent builds with the rated builder. ADOPTED.**
  The client's sealed opponent (`selfplay::sealed_opponent_build`) was the
  v3 builder's best-of-16 with the curve, on every set. A pool the ratings
  cover (`card_ratings::rates_pool`: half its nonland cards listed) now goes
  to `rated_sealed_build_in_colors`. `fra_card_eval --ab --best 16`
  (new: the two client recipes, best-of-16 each), 2,000 FRA pools x 8
  pairs, `fra-fixes` pilot: **69.73 % [69.12, 70.34] / 69.96 % [69.35,
  70.57]** (seeds 43 / 97, pool-level). The single-sample `--ab` read 66.6;
  best-of-N widens the gap, the rated judge picks better among its
  candidates than v3's does among its own.
- **#2 — SOS card values by play. ADOPTED (the SOS opponent goes rated).**
  `fra_card_eval --set sos` (new: SOS pools from `draft::SosPacks`, no
  ratings file) ran the FRA method: 16,000 pools, `--explore 3`, 30 rounds x
  2 pairs, seed 7, `dflt` pilot (the SOS client plays default weights), 960k
  games, 13 min. 151 of the sheet's 152 nonland cards over the 30-deck cut
  (Sylvan Library 26); ridge λ 300 (FRA 30: flatter values, ±1.61 against
  FRA's ±2.37); SCALE 1.975 OFFSET 7.524. `card_ratings::SOS_SIM_VALUE`.
  `scripts/fra_card_eval.py RUN` now runs without a Draftsim file. Gate:
  `--ab --set sos --best 16` **60.88 % [60.18, 61.58] / 60.58 % [59.89,
  61.26]**, single samples 59.06 / 58.66 (seeds 43 / 97, `dflt`). With the
  table, `rates_pool` is true on SOS pools, so the client's SOS opponent and
  any `--actor-rated-decks` actor on SOS build rated.
- **#3 — a deck-shape term for the rated judge. ADOPTED (small; pays only with many candidates).**
  Linear deck counts are exactly collinear with the per-card values (a
  deck's creature count is the sum of its cards' creature indicators), so
  only curvature can be learned. On the FRA 16kx rating data the per-deck
  residual of the card fit is an inverted U in creatures (flat 16–19; −0.7 /
  −1.6 / −2.3 points at 14 / 13 / 12, −1.0 / −2.4 at 22 / 23), in spells of
  mana value ≤ 2 (flat 8–11) and of ≥ 5 (flat 2–5)
  (`scripts/deck_shape_fit.py`). `card_ratings::shape_penalty`
  prices it (`k·d²` outside the flat range) and the judge can add it
  (`selfplay::RATED_SHAPE_JUDGE`). Best-of-16 with against without:
  **50.12 % [49.83, 50.40] / 50.17 % [49.88, 50.46]**; 1,509 / 1,470 of 2,000
  pools built the same deck. The best-of-N candidates rarely differ in shape:
  a judge cannot choose a shape the generator does not offer. A follow-up
  (run after the pre-registered cells, so read it as such): best of 64,
  `--build`'s candidate count, **50.43 % [50.10, 50.76] / 50.53 % [50.21,
  50.85]**, 1,237 / 1,246 pools identical. Turned on: about +0.5 where the
  judge has choices, a null at 16. The bigger lever is the generator —
  putting the shape into the picks, not the judge — and is the open lead.
- **#4 — why round 83 lost: not the pilot.** The r83 nets on the DEFAULT
  pilot (`net67` vs `dflt`, the pilot r82's actors played; 1,000 x
  12, seeds 43 / 97): r82 53.3 / 55.0, fresh − r82 **−3.01 [−5.20, −0.83]**
  (the fixes pilot read −2.21). Every seed lost on both, in the same order
  (s43 best, s199 worst). Training on `fra-fixes` actors made a worse net,
  not a net for a different pilot. Two facts for the next look: the r83
  learner took 0.31–0.34 steps a game against r82's 0.27 (each sample
  reused more), and three of four seeds peaked early (best checkpoint at
  57k–124k of their games) and stopped stale.
- **#6 — counter mana keyed to a read of the opponent. NOT adopted.**
  `counter_read`: the reserve rule only when the opponent holds two or more
  cards and has four or more lands, our creatures' power is at least theirs
  and theirs is under our life; `counter_read_board` also wants two
  creatures of ours out. On top of `fra-fixes`, 48 FRA decks x 125, seeds 43
  / 97: `counter_read` **49.9 / 49.8**, `counter_read_board` **49.9 / 49.8**
  (the plain reserve: 49.3 / 49.4). The read removes most of the reserve's
  cost and none of it turns into a gain: FRA's counters are few and the
  development lost is still the larger term.
- **#5 — round 84: the FRA net on rated-built decks. NOT adopted (ties
  round 82).** Round 82's recipe plus `--actor-rated-decks` (new: actors
  build with `heuristic_sealed_build_rated` on a pool the ratings cover),
  `--actor-fra-fixes` dropped. Holdout AUC 0.808 / 0.800 / 0.803 / 0.806.
  Pre-registered gate (`.ladder/run_r84_fra.sh`): `net67-fixes` vs
  `fra-fixes`, 1,000 x 12, ladder seeds 43 / 97, on the RATED field
  (`bot_ladder` `CRAB_SEALED_BUILDER=rated`, new) and the default one. Fresh
  − r82: rated **−0.85 [−2.23, +0.53]**, default **−2.15 [−3.48, −0.82]**;
  bar (rated > +0.5) not met, search cells not run, the r82 net stays.

  **The gate reads a point low.** The reference, `nets/fra-champion`, is
  round 82's seed 97, chosen as the best of four on these same ladder seeds.
  Round 82's other three seeds in the same cells put the champion **+0.77
  (rated) / +1.14 (default)** above its own round's seed mean, so "fresh −
  champion" over four fresh seeds starts a round about a point behind (the
  winner's curse). Against round 82's seed mean, round 84 is **−0.07
  [−1.45, +1.30]** (rated) and **−1.01 [−2.40, +0.37]** (default): a tie on
  the decks it trained on. Round 83's −2.21 overstates its loss by about
  the same point. A later gate should race the best fresh seed against the
  champion on ladder seeds neither was chosen on, or seed mean against seed
  mean (`.ladder/r84/train/seed_means.txt`).

  **Seed order is learner pacing.** Steps per game, set by how loaded the
  CPU was when each driver ran (the GPU learner keeps stepping while
  contended actors slow down), lines up with play strength in both rounds:
  round 82 at 0.274 steps a game 50.70 / 51.05 (rated field, seeds 43 /
  97), at 0.175 49.80 / 49.55; round 84 at 0.19 51.35 / 50.20, at 0.159
  50.00 / 49.25. Every round so far has paired seeds 43 / 97 first, under
  whatever else ran. The ratio is uncontrolled and moves the result about
  as much as any recipe change measured here. The next recipe change
  should pin it (round 83's 0.31–0.34 lost, but that is confounded with its
  `fra-fixes` actors).

## Round 85 — the FRA fixes on SOS and cube under the search: SOS sealed +3.7 (cube unresolved: a stalled game); deck shape in the generator: no; a CR 614.5 redirect loop found by the ladder (2026-10-26)

Two of the round-84 report's leads (`.ladder/r85/`, readings pre-registered
in each script).

- **The `fra-fixes` bundle on the client's pilot outside FRA.**
  `mcts-net67-fixes` vs `mcts-net67-256`, `CRAB_NET=nets/champion` (the
  non-FRA leaf), 200 games x 12 decks, seeds 43 / 97. SOS sealed **53.5 %
  [52.2, 54.9] / 53.9 % [52.6, 55.2]**; cube seed 97 **53.3 % [51.7, 54.9]**; cube seed 43 crashed
  twice (the loops below), and on the fixed binary one game ran on a single
  thread for over two hours, searching normally (a core dump of it shows
  MCTS rollouts, no recursion) — a stalled game grinding toward the step
  cap, since each step is a 256-iteration search. Cube is unresolved. The scored pilot had
  read +0.7 / +1.2 on SOS (round "FRA bot audit"): the search leans on the
  bundle's fixes harder than the scored pilot does, as on FRA (+2.4..+5.1
  scored, +6 searched). By the pre-registered bar only SOS sealed
  qualifies: the client's Sealed format now plays with the bundle
  (`local_bot`'s `sealed`, also on the game-over rematch). The lobby has no
  sealed format and cube is unresolved, so the lobby is unchanged; Modern
  and the college decks were not measured. Open: which cube game stalls,
  and whether the ladder wants a wall-clock cap per game.
- **Cube seed 43 crashed: a CR 614.5 redirect loop.** The cell aborted with a
  stack overflow; the core dump's backtrace is
  `apply_prevention_shields_with` ↔ `deal_damage_to_from` without end. A
  turn-long redirect shield (`PreventAllDamageThisTurn { redirect_to }`)
  re-dealt its soaked damage as a new event, and every shield ran again on
  it, itself included: two shields pointing at each other (or one whose
  target covers its destination) recursed until the stack ran out. CR
  614.5 gives a replacement effect one opportunity at an event and the
  events that replace it; `movement.rs` now keeps the redirecting shields
  of the current chain thread-locally and skips them on the redirected
  damage. Regression test
  `cr_614_5_a_redirect_shield_does_not_reapply_to_its_own_redirected_damage`
  (overflows without the fix). The seed-43 cell was re-run on the fixed
  binary.
- **Deck shape in the generator. NOT adopted.** `SimConfig::shape_slots`
  (`recommend::ShapeSlots`: 16–19 creatures, 8–11 at mana value ≤ 2, 2–5 at
  ≥ 5, refused picks to the unconstrained second pass); half the rated
  builder's candidates built under it (`selfplay::build_candidates_shaped`),
  the judge with its shape term chooses. `fra_card_eval --ab --best N
  --slots` against unshaped candidates: FRA best of 16 **50.27 / 49.93**,
  best of 64 **49.50 [49.12, 49.88] / 49.89**; SOS best of 16 50.26 / 50.18.
  Offered shaped decks, the judge takes them and they play no better, worse
  at 64: the residual curve `shape_penalty` fits is partly the pool (a
  pool short of creatures is short of other things too), not a shape a
  build can choose. `RATED_SHAPE_SLOTS` off. The judge term itself holds
  on SOS (it was turned on from FRA readings): best of 16 **50.83 % [50.56,
  51.09] / 50.53 % [50.27, 50.80]**.
- **Cube, resolved: the bundle ON in cube too (2026-10-27).** The seed-43
  cell finished after 10,069 s (seed 97: 1,229 s): **54.1 % [52.6, 55.7]**
  paired, 3 games undecided at the 50,000-action cap. With seed 97's 53.3
  both cube seeds clear the bar, so the client's Cube format
  (`MatchFormat::is_limited`) and the lobby's Cube duels (`default_bot`'s
  format) now play with the bundle; Modern and the college decks stay
  unmeasured and off.
- **The stall: a target prompt whose every answer fails.** `bot_ladder`'s
  new `CRAB_LADDER_ONLY=<i>` (one archetype, its job seeds unchanged) and
  `CRAB_MAX_ACTIONS=<n>` replayed the seed-43 "cube RW" pairing in 17
  minutes: the same three games capped, each repeating one Arc Lightning
  cast (or one answer to its target prompt) with nothing changing. The
  scored pilots on the same decks never stalled (0 of 1,600). The loop
  finder `recommend`'s `CRAB_SETTLE_CHECK` (new) named it: Arc Lightning's
  extra-target prompt (`pose_extra_cast_target`, posed to `wants_ui`
  seats, which bot seats are) listed creatures with **protection from
  red** — its filter ran `check_target_legality` (hexproof / shroud,
  caster-based) but not the source-based checks the cast enforces. The
  answer failed with `TargetHasProtection`, `perform_action` dropped the
  answered decision and rolled back to before the cast, and the bot cast
  again into the same prompt. The prompt now filters protection from the
  spell's colour (CR 702.16b), hexproof from its colour (CR 702.11e) and a
  player's protection from its type (CR 702.16j). Regression test
  `cr_702_16b_extra_target_prompt_skips_protected_creatures` (fails
  without the fix). The RW pairing at the full cap: **200 decided, 0
  undecided, 129 s** (twice), no rejected answers.

## Round 86 — no other answer-rejecting prompt in a million; a race term in `fra-fixes` (+1.3 scored, free under the search); the learner's ratio pinned, and rated-deck training +1.8 once it is (2026-10-28)

Three of the round-85 report's leads (`.ladder/r86/`; each script carries
its pre-registered reading).

- **The offer census: clean.** `recommend`'s new `CRAB_OFFER_CHECK=1`
  answers every option of every pending prompt (targets, modes, colours,
  library searches, options) on a clone and reports the ones the engine
  rejects — the cube stall's class, which a bot only reveals if it happens
  to pick the bad option. Ladder seats are `wants_ui`, so every prompt the
  bots meet is posed. `offer-probed: N` lines prove coverage. Five seeds
  each of cube (1 500 games x 8), `--decks all` (600), FRA and SOS sealed
  (600 x 36 decks), plus four search cells (`mcts-net67-fixes` vs
  `mcts-net67-256`, cube and FRA): **more than a million prompts probed,
  zero rejected options.** The two resolution-time `ChooseTarget` prompts in
  `effects/mod.rs` that round 85 left unread are sacrifice choices, which
  do not target.
- **The race term, `EvalWeights::clock_eval`: ADOPTED at 4, in
  `fra-fixes`.** The trades round's open "cause 2": the material eval prices
  a 4/2-for-2/2 trade as a loss with the defender at 5, because it never
  asks how soon either side dies. `clock_points` reads each side's
  next-swing clock — the power that gets past the defender's best
  one-on-one blocks (biggest attackers blocked first, flying / reach,
  shadow, menace, unblockable; tapped state ignored) — as 10 / 6 / 3 / 1
  points for lethal in one to four swings, and the eval adds
  `clock_eval * unit` per point of (ours − theirs), duels only. On top of
  `fra-fixes`, paired, FRA sealed 1 000 x 12 (seeds 43 / 97 means): weight
  1 / 2 / **4** / 8 = 50.70 / 51.15 / **51.35** / 51.10. Weight 4 on fresh
  seed 211 **51.3 %**, SOS 50.8 / 50.6, cube 50.3 / 50.1. Under the client's
  search (net leaf; the material eval only in its heuristic paths)
  `mcts-net67-fixes+mat4` vs `mcts-net67-fixes`, FRA 200 x 12: **49.75 /
  50.48**, mean +0.12, over its −0.5 bar. So the scored pilot gains a point
  and the client pays nothing.
- **The same term on the net leaf, `clock_net`: NOT adopted.** Scored net
  leaf 50 / **150** / 400 basis points a point: 50.30 / **50.45** / 50.25,
  150 on seed 211 50.6; under the search 50.50 / 50.46, mean +0.48, under
  its +0.5 bar. The net already prices most of the race.
- **The learner's steps per game, pinned.** `selfplay_train
  --steps-per-game F`: the learner waits when it is ahead of the actors and
  the actors wait (before claiming a game) when they are ahead of it,
  within `max(actors, 8)` games, so the ratio is the recipe's and not the
  box's. Round 84 had found it set by contention (0.27 / 0.27 / 0.18 / 0.17
  across one recipe's four seeds). Round 86 trained 2 arms x 4 seeds at the
  champion's own 0.274: A = round 82's recipe (heuristic decks), B = the
  same + `--actor-rated-decks`. Instrument check: **all eight 0.274** over
  generation (the tail after the actors finish adds its usual ~6 k steps).
  Gate on ladder seeds 211 / 307, which no champion was chosen on,
  `net67-fixes` vs `fra-fixes`, 1 000 x 12:

  | field | champion | r82 (4 seeds) | A heur | B rated | B − A (t, 4 seeds) |
  |---|---|---|---|---|---|
  | rated | 50.95 | 49.66 | 48.85 | **50.62** | **+1.78 [+0.07, +3.48]** |
  | default | 52.20 | 51.20 | 50.29 | 51.02 | +0.74 [−1.14, +2.62] |

  Q1 passes: **rated-deck training helps** once the ratio is equal (round
  84's tie was the ratio: its rated runs got 0.16–0.19). Q2, pinned A vs
  unpinned r82 (no bar): −0.81 / −0.91, inside the noise; three of A's four
  seeds stopped on stale early (131 k–226 k games), all four of B's ran to
  250 k. The champion sits **+1.3 over its own recipe's seed mean** on seeds
  it was not chosen on — round 84's winner's-curse estimate, confirmed.
- **Q3, the candidate: `nets_r86_rated_s43`** (best on the rated field,
  51.0). Fresh seed 401, rated field: **52.4 % vs the champion's 50.6 %**
  (+1.8, over +0.5).
  Under the client's search (`mcts-net67-fixes` vs `mcts-fixes-256`, 300
  x 12, rated field), each net as the leaf: seed 401 **51.88 vs 50.86**,
  seed 503 **52.36 vs 51.61**, mean **+0.90** (over +0.5). Both halves of
  the bar clear on seeds no net was chosen on: **PROPOSED** as
  `nets/fra-champion.safetensors` — the user's call; the r82 champion stays
  until then. The pinned recipe for the next round: `--steps-per-game
  0.274 --actor-rated-decks`, gated seed mean vs seed mean on fresh seeds.

## Round 87 — at a pinned ratio, fixes actors still do not help and 0.274 is the best of three ratios; card values re-rated under the fixes pilot: no gain where the client builds (2026-10-29)

Three of round 86's leads (`.ladder/run_r87_fra.sh`, `.ladder/r87/`; each
reading pre-registered).

- **Training at a pinned ratio, four arms x four seeds** (rated decks, FRA,
  round 86's recipe otherwise): R274 = round 86's rated arm (the reference),
  F274 = + `--actor-fra-fixes` (the client's bundle, `clock_eval` 4
  included), R40 / R18 = 0.40 / 0.18 steps a game. Instrument check: all
  sixteen at their target over generation. Gate on fresh ladder seeds 601 /
  701, `net67-fixes` vs `fra-fixes`, 1 000 x 12, means over the two seeds,
  t intervals over the four training seeds, paired by seed:

  | arm − R274 | rated field | default field |
  |---|---|---|
  | F274 (fixes actors) | −0.46 [−2.08, +1.15] | −1.11 [−3.26, +1.03] |
  | R40 | −0.63 [−1.45, +0.20] | −0.55 [−1.27, +0.17] |
  | R18 | −0.68 [−1.35, −0.00] | −1.29 [−2.95, +0.37] |

  **Q1: fixes actors do not help** (bar: rated > +0.5). Round 83's −2.2
  was partly its ratio, but at an equal ratio the sign is still negative:
  training on the pilot the client plays makes no better a leaf for it.
  **Q2: 0.274 stays the recipe's ratio** — both neighbours read lower on
  both fields, so it sits near an interior optimum (no bar was wholly above
  zero). Arm means on the rated field: R274 50.64, F274 50.17, R40 50.01,
  R18 49.96.
- **Q3: the champion stays.** The best new net by the 601 / 701 cells
  (F274 s199, 51.0) read **50.5 % against the champion's 51.2 %** on fresh
  seed 809 (rated field). That fails the scored half of the bar, so the
  four search cells (≈ 4 h) were stopped unrun (`gate.stopped`). The
  champion (round 86's R274 s43) reads 51.35 on 601 / 701 against its arm's
  50.64: +0.7 of selection, half round 82's.
- **Card values re-rated under `fra-fixes`: NOT adopted.** FRA's table was
  rated on the bundle before the race term, SOS's on `dflt`; both re-rated
  under today's `fra-fixes` (16 000 pools, `--explore 3`, seed 7, cut 30;
  FRA SCALE 1.460 OFFSET 5.947, SOS 1.969 / 7.795). New gate, paired on the
  same pools: `fra_card_eval --ab --table FILE` (rated builder on the
  re-rated table vs on the compiled one; `card_ratings::with_table`,
  `fra_card_table.py --tsv`), 2 000 pools x 8 pairs, seeds 43 / 97:

  | | FRA best-of-16 | FRA single | SOS best-of-16 | SOS single |
  |---|---|---|---|---|
  | new − compiled | 50.16 / 50.04 | 50.57 / 50.90 | 50.03 / 50.25 | 50.54 / 50.94 |

  Bar (best-of-16, the client opponent's recipe): both > 50 and mean >
  +0.3 — FRA +0.10, SOS +0.14, neither. The single-sample builder gains
  ~+0.7 (both sets), but best-of-16's judge evens the difference out and
  only the training actors build single samples. The compiled tables stay.
- **A bug the null control could not catch.** The first race read 2 000 of
  2 000 identical decks under a table that moved 114 cards: `CardBrief`
  caches each card's rating once per process, so the override reached
  `rated_score` but never the builder. `score_brief_rated` now reads
  `card_ratings::brief_rated`, behind a flag no ordinary process sets. A
  null control (the shipped table's own ratings, 200 / 200 identical) passes
  both with and without the bug; the positive control (the re-rated table,
  135 / 200 decks changed) is the one that tells them apart. Any override
  gate needs both.

## Spot check — the client bot against itself, read by eye: six engine/builder bugs, `target_eval` into `fra-fixes` (+1.15 under the search), the search's missing ability arm measured and left off (2026-10-29)

The user asked for a spot check of decks and self-play games. `bot_ladder`
gained `CRAB_SEALED_BUILDER=client` (the client opponent's best-of-16
recipe) and `CRAB_SEALED_PRINT=1` (each pool and its deck on stderr);
`mcts.rs` gained `CRAB_MCTS_ROOT=1` (every root decision's arms, visits and
means on stderr). The client pilot (`mcts-net67-fixes`, FRA champion leaf
on FRA) played itself: 40 FRA sealed games on 20 client-built decks, 24 SOS
on 12, 16 cube on 8, every game dumped (`CRAB_DUMP_TRACES`) and condensed
(`.ladder/spot/condense.py`: decks, then each non-pass action under the
board it was made on). Five readers (one for the 32 decks against their
pools, four for the games) and a mechanical census.

**Bugs found and fixed (each with a regression test that fails without the
fix):**
- **Seven of FRA's ten duals were invisible to the builder.**
  `land_produced_colors` read `ManaPayload::Colors` and `AnyOneColor` only;
  the five Annexes and Innovative / Transformative Commons tap through
  `OfColors`. 119 pool copies made 0 of 20 decks. Measured with the new
  `fra_card_eval --ab --old-duals` (rated best-of-16 vs itself blind to
  them; positive control 63 / 200 decks changed): **50.01 / 49.97** (2 000
  pools x 8 pairs, seeds 43 / 97, about a third of decks changed) — the
  duals enter tapped without a planeswalker, so they are a wash for a
  two-colour deck. Kept as the correctness fix (the user's own `--build`
  now sees them).
- **Hybrid pip beside a fixed pip of its colour** (`auto_tap_for_cost_inner`):
  the hybrid pass counted the fixed pip's source as still free, so
  {B}{B/G}{G} off a Swamp and two Forests reserved the Swamp twice and
  failed. Essenceknit Scholar sat uncastable for nine turns.
- **Repartee off a graveyard card** (CR 109.2): `cast_spell_targets_matching`
  ran the `Creature` test on a graveyard card; Glorious Decay's exile mode
  pumped Inkshape Demonstrator.
- **Free casts declined at 5 life or less even when free of life**
  (`K::CastFree`); the rule was for Decorum Dissertation's drain.
- **The generic sink took until-end-of-turn activations after combat**
  (`action_outcome_is_temporary` only reads spells): Shivan Dragon
  firebreathed 119 times post-combat or at an end step in 80 games,
  manlands animated with nothing to attack. Skipped now; it moved the pod
  digests (bisected to that hunk alone, re-blessed with the reason).
- A reader's "Tooth and Nail costs {7}{G}{G}" was wrong — the printed-cost
  test caught the "fix" (it is {5}{G}{G}; 9 is with entwine). Reverted.

**`target_eval` re-run on FRA — ADOPTED into `fra-fixes`.** Round 53
measured it on SOS, where mid-resolution targets are removal-shaped and it
had no incidence. FRA is full of beneficial ETB targets: Rampart Hunter's
"+2/+2 and deathtouch" went to the opponent's creature in all 7 casts the
readers checked. FRA sealed, rated field:

| pilot | seed 43 | seed 97 |
|---|---|---|
| `fra-fixes+targeteval` vs `fra-fixes` (1 000 x 12) | 50.5 [50.3, 50.8] | 50.4 [50.2, 50.6] |
| `mcts-net67-fixes+targeteval` vs `mcts-net67-fixes` (200 x 12) | 50.5 [49.2, 51.9] | **51.8** [50.5, 53.2] |

Bar (pre-registered): mean > +0.5 with neither seed under 49.5 — the
client pilot +1.15.

**The search has no ability arm.** `main_phase_candidates_for_mcts` offers
casts, a land and pass; loyalty abilities, equip, crew and every ability
sink live in the tail of `main_phase_action_with`, which the heuristic
reaches only once nothing is castable — and the search reaches only when
its candidate list is empty. So a held castable card cost the turn's
walker activation and equip: 8 Equipment casts made 0 equips in 16 cube
games. Two fixes, both off:

| flag | FRA s43 | FRA s97 | cube s43 |
|---|---|---|---|
| `mcts_pass_sinks` (take the sink pass's pick when the search passes) | 49.0 | 49.8 | 49.1 |
| `mcts_sink_arm` (the sink pass's pick as one more searched arm) | 51.6 | 49.2 | 50.6 |

The unsearched pick fires the heuristic's trades the search would price
(Edgar, Ancient Bloodlord sacrificing another creature for a counter); the
searched arm leans positive (+0.4 on FRA, +0.6 on cube) with one seed
under the bar — an open lead for more seeds, not adopted.

**Other findings, not fixed** (readers' reports, the clear ones):
- Trigger / later-slot targets: fixed by `target_eval` above where the
  outcome sees it; Perfected Theory's 1/1 mode on its own Ghalta and
  end-of-combat pumps on the opponent's creature are cast-path gaps the
  polarity guard misses.
- Combat: blockers' damage read off printed power (Ghalta the Immovable's
  toughness damage is invisible to `block_outcomes`); a facing-lethal block
  that died at 9 when a split survived; low-life swings that left no
  blockers (SOS, FRA).
- Cast affordability misses granted land types (Yavimaya, Cradle of
  Growth): an R/W cube deck's green cards stayed uncast for 20 turns while
  `could_pay_cost` said payable.
- Builder: best-of-16 keeps swaps its own judge prefers (Murmuring Volume,
  the lowest-rated card in any deck, made 5 of 20 FRA decks); the land split
  weights pips by (7 − mana value), so a BB six-drop barely counts; SOS
  ratings build green in 10 of 12 pools, blue in none.
- SOS: Tragedy Feaster's end-step sacrifice ate four lands; Paradigm copies
  re-register their delayed trigger each time.

## Builder: the judge polishes its own pick (FRA +2.65, SOS +0.78); a double-pip land floor is real but small (2026-10-29)

From the spot check's deck review: best-of-16 only *chooses* among noisy
candidates, so the pick kept 1-for-1 swaps its own judge prefers (Murmuring
Volume, the lowest-rated card in any deck, in 5 of 20 FRA decks); and
`basic_split` weights a pip by (7 − mana value), so a colour whose double
pips sit on expensive cards can get five sources.

- **`RATED_JUDGE_POLISH` (selfplay.rs) — ON.** After the best-of-`n` pick,
  `hill_climb_build_by` (3 passes) under the same judge, over the pool cards
  the deck's lands can cast (`CardBrief::fits` of the lands' colours; lands
  untouched). 0.3 ms a build.
- **`RATED_PIP_FLOOR` (recommend.rs) — off.** A main colour with a
  double-pip spell gets 7 sources (basics + duals), basics moved from the
  colour with the most that can spare one.

`fra_card_eval --ab --best 16 --trial polish|floor|both` (the trial arm
against the same builder with both off; positive control: 193 / 200 and
22 / 200 decks changed), 2 000 pools x 8 pairs, `--pilot fra-fixes`,
pool-level:

| trial | FRA s43 | FRA s97 | SOS s43 | SOS s97 |
|---|---|---|---|---|
| polish | **52.64** [52.23, 53.05] | **52.66** [52.23, 53.09] | **50.84** [50.56, 51.12] | **50.72** [50.44, 51.00] |
| floor | 50.19 [50.07, 50.31] | 50.15 [50.03, 50.26] | 50.03 | 50.02 |
| both | 52.79 | 52.84 | 50.90 | 50.75 |

Bar (set before the run, as round 87's): both seeds > 50 and mean > +0.3.
The polish clears it on both sets; the floor is positive on FRA (one deck
in seven changes) but +0.17 — off, a candidate if a later round wants the
last +0.15. The user's own pool builds the same deck either way (its
64-candidate static build was already the judge's local optimum). Training
actors (`heuristic_sealed_build_rated`, one sample, no judge) are
untouched; the client opponent (FRA, SOS) and `--build` get the polish.

## Blunder benchmark and the legal-action gap: where the bad plays come from (2026-10-30)

The user's report: the bot "does obviously bad things" and "isn't really
considering all legal actions". Two instruments, both in `bot_puzzles`.

**What decides what.** The client's pilot (`mcts-net67-256-fixes`) runs the
search only in its own main phase with an empty stack, over at most six
casts, the land drop and pass (`mcts.rs` `next_action`). Attacks, blocks,
activated abilities (sinks, after nothing is castable), every play on the
opponent's turn and in combat steps, and most targets are the heuristic's.
The value net is consulted only as the leaf of those main-phase rollouts
(and by the scored pickers on `net67` profiles).

### 1. The blunder set (`server/blunder.rs`, `bot_puzzles --blunders`)

22 positions, each scored on what seat 0 does (attacks / blocks / casts /
activations, and what is dead or alive when the window closes) rather than
on a certified line. A "never do X" item has a **twin** where X is right
(the 0/4 gains an attack trigger, the deathtoucher is tapped, the seat is
at 4 instead of 20); a pair scores only when both pass. Test
`the_null_pilot_fails_every_pair_and_every_solo_item` keeps the set honest.
Deterministic for the heuristic, a rate for the search (`--reps 5`); the
whole set runs in 12 s release-fast for four profiles.

| profile | items / 22 | pairs / 6 | fails |
|---|---|---|---|
| `pass` (null) | 4 | 0 | — |
| `dflt` | 19 | 5 | zero-power attack, kill-the-flier, flash blocker |
| `fixes` | 20 | 6 | kill-the-flier, flash blocker |
| `net67` | 18 | 4 | attacks into deathtouch, won't attack past a tapped first striker, kill-the-flier, flash blocker |
| `net67-fixes` | 19 | 5 | attacks into deathtouch, kill-the-flier, flash blocker |
| `mcts-dflt-256` | 20 | 5 | zero-power attack, flash blocker |
| `mcts-net67-256` | 19 | 4 | attacks into deathtouch, tapped first striker, flash blocker |
| **`mcts-net67-256-fixes`** (client) | 20 | 5 | **attacks a 4/4 into untapped Typhoid Rats; never flashes in Ambush Viper to block** |

Read by eye (`--show-lines`), every failure is the pilot's: `dflt` swings a
vanilla 0/4 into a 2/2; the scored pickers Murder the walled 3/3 (the
biggest body) and die to the 2/2 flier — the search fixes that one, its
main-phase menu carries the other target; every pilot passes the block
window with Ambush Viper in hand and flashes it in at end of turn. The two
`net67` attack failures are net-only: the default's attack picker on the
net leaf attacks a 4/4 into a 1/1 deathtoucher, and keeps a 2/2 home past a
*tapped* first striker.

### 2. The legal-action gap (`server/action_gap.rs`, `bot_puzzles --action-gap`)

Sealed games between client-built decks, the client pilot on both seats.
At a quarter of decision points (pending prompts aside) every
engine-validated legal action (`puzzle::legal_actions`, deduped by play:
an untargeted spell's ignored target, two Swamps) is scored by
`MctsBot::probe_actions` — the search's own rollouts and leaf, 24 per
action — **twice, independently**: pass A picks the best, pass B prices it
and the pilot's move, so the winner's curse can't read as a gap (expected
regret is zero when all actions are equal). Positive control:
`the_probe_prices_the_flier_kill_above_the_ogre_kill`.

60 games, seed 43, unscored (the search's) rollouts:

| context | SOS points | SOS mean regret | SOS > 0.10 | FRA points | FRA mean regret | FRA > 0.10 |
|---|---|---|---|---|---|---|
| own main (searched) | 659 | +0.018 ±0.003 | 7 % | 786 | +0.009 ±0.002 | 4 % |
| attack | 439 | +0.010 ±0.003 | 5 % | 484 | +0.008 ±0.002 | 4 % |
| block | 140 | +0.018 ±0.004 | 6 % | 146 | +0.007 ±0.004 | 4 % |
| own other (combat steps, upkeep, draw) | 698 | +0.021 ±0.003 | 8 % | 629 | +0.017 ±0.002 | 7 % |
| their turn | 371 | +0.010 ±0.003 | 6 % | 293 | +0.003 ±0.002 | 1 % |

Own main: the probe's best was **off the search's menu** at 24 % (SOS) /
37 % (FRA) of points, 32 / 21 of them by more than 0.10. The better move
in the > 0.10 tail is overwhelmingly a **cast** (instants and tricks in
combat steps, removal held past the window it was needed in) or an
**activated ability** — SOS 97 casts and 30 abilities of 157, attacks 14,
blocks 7.

**Caveat, and its control.** The probe's continuation is the search's
unscored rollout policy, which may never make a play the pilot would make a
step later — "pass in the draw step" against "cast the removal now" then
reads the rollout policy's weakness as the pilot's regret. The same bias is
inside the search's own judgement, but it inflates the "own other" row
especially. The control re-runs the probe on the scored heuristic
(`--scored-rollouts`):

| context | SOS mean regret (scored) | SOS > 0.10 | FRA mean regret (scored) | FRA > 0.10 |
|---|---|---|---|---|
| own main | +0.014 ±0.002 | 5 % | +0.017 ±0.002 | 6 % |
| attack | +0.011 ±0.003 | 4 % | +0.007 ±0.002 | 3 % |
| block | +0.009 ±0.004 | 5 % | +0.004 ±0.003 | 3 % |
| own other | +0.017 ±0.003 | 7 % | +0.009 ±0.002 | 4 % |
| their turn | +0.016 ±0.003 | 7 % | +0.007 ±0.003 | 4 % |

Off-menu at own main: 23 % (SOS) / 36 % (FRA). The gap survives the
control at about the same size, so it is not the rollout policy's. The
± are per-point and understate: one game's held card is sampled at several
windows (Burrog Barrage, an instant bite, tops the SOS list at nine
windows of two games — never cast).

**Readings.** (1) The bad plays are spread over every window, not
concentrated where the search runs — the heuristic-only windows (combat
steps, the opponent's turn, attacks, blocks) carry regret as large as the
searched main phase. (2) The missing class is instant-speed casts and
activated abilities, in every window; attack and block declarations are a
smaller share. (3) A third of the searched window's better moves are off
its menu on FRA. (4) None of this is the value net's training: the net is
not asked about these choices. Next (the plan's step 3): fix the blunder
set's failures where they live (the attack picker on the net leaf, the
flash-blocker window, the bite that is never cast), then widen the
search's menu to abilities and instant-speed casts, gated by both
instruments and the paired ladder.

## The net makes every decision — the plan, and phase 1: every legal move (2026-10-31)

The user asked for the net to make every decision. Today it judges the
search's main-phase casts (playout leaf) and the end positions of a few
heuristic sims (attacks, blocks, combat removal, X, mid-resolution targets,
optional triggers); mulligans, abilities, all instant-speed play outside
those, nearly every prompt and every playout move are rules. The plan (in
chat): **(1)** a complete move list at every decision; **(2)** one policy
head scoring each move by the position it leads to plus a decision-kind
token, combat built one creature at a time; **(3)** the net alone, by
imitation of the client's pilot (plumbing, not strength — gate: beats
`dflt`); **(4)** search at every decision on the net's prior, value and
playouts, run only where the policy is unsure (gate: beats the client
pilot, paired); **(5)** expert iteration over generations with completed-Q
targets, read against a fixed anchor, the blunder set and the gap audit,
stop after two flat generations; **(6)** per-kind client switches.

### Phase 1 — `server/decision_menu.rs`, `bot_puzzles --menu-census`

`menu(g, seat, w)` → the moves at any decision: priority (the brute force,
the bot's cast generator for alternative casts, the main-phase sink, the
search's own arms, hand activations, lands from other zones, equip; each
cast and activation fanned out over every target slot — second targets in
`additional_targets` — X and mode, no-mode included), attack and block
sets (planeswalkers and battles as attack targets; a blocker may join a
block only legal in company — menace), and all 25 prompt kinds from the
decision's own fields (permutations and subsets up to 256; the type and
card-name prompts are their suggestions and say truncated). Every priority
and combat move is engine-validated; a move that pauses on its own cost
prompt (landcycling) counts if some answer completes it, which
`would_accept` refuses for bots. Moves are deduped by a key: debug text with
card ids named, unordered answers sorted, a target dropped where the spell
takes none.

**Census** (every decision of the client pilot, both seats, 100 games each,
seed 43; misses = the pilot's move not on its list):

| | SOS | FRA |
|---|---|---|
| decisions | 45,067 | 59,975 |
| covered | **99.99 %** | **99.99 %** |
| priority | 100.00 % (mean 1.9 moves, max 54) | 100.00 % (2.5, max 119) |
| attack | 100.00 % (5.1, max 245) | 99.91 % (8.0, cap 256) |
| block | 99.53 % (10.3, cap 256) | 99.65 % (9.6, cap 256) |
| prompts | 100 % in every kind seen (14 kinds) | 100 % (16 kinds) |
| prompt answers the engine refused | 0 | 0 |

The four rounds it took, each a class the first census named: attacks at
planeswalkers (the brute force swung at the player only); unordered
declarations compared in order; passing as the "none" declaration and the
pass dropped by the brute force's own truncation; the generator's pick lost
when its fan-out replaced it; landcycling (pauses on a pick); a modal spell
cast with no mode (the engine asks on resolution); menace blocks.
The 7 + 4 misses left are wide combats past the 256-set cap — the
case phase 2's one-creature-at-a-time combat replaces.

**Price** (release-fast, 40 games, under the pilot's load): the list
**91 µs** a decision on SOS and **150 µs** on FRA; building and encoding
every move's successor 17 / 22 µs more. The first version spent 231 /
307 µs — `puzzle::legal_actions` probes every card against every
permanent — and now seeds one untargeted move per card and fans out over
the targets its effect takes (coverage unchanged, 99.99 %). The search's
own arms (`main_phase_candidates_for_mcts`, +80 µs) were dropped for the
same coverage; `CRAB_MENU_SEARCH_ARMS=1` restores them.

### Phase 2 — one policy head for every decision (2026-10-31)

- **The kind table** (`head_policy_kind.*`, `POLICY_KINDS` = 32 rows ×
  h2 + 32, zero-initialised): a kind-`k` decision scores its candidates by
  the shared policy head plus row `k` (`PlayNet::forward_policy_kind`,
  `NetEvaluator::eval_policy_kind`; candle `forward_win_policy_kinds`,
  `NetConfig::policy_kinds`, `--policy-kinds`). Loads all-or-nothing and
  only beside `head_policy.*`; a net without it reads the shared head for
  every kind, so every older checkpoint is unchanged. Tests: candle ↔
  engine parity for every kind at 1e-4 (random table), and a fit only the
  table can make (same two successors, kind 3 picks the first and kind 9
  the second: top-1 1.0 with the table, < 0.75 without).
- **The policy pilot** (`server/policy_pilot.rs`, `PolicyBot`; profiles
  `bot_ladder policy-net` / `policy-net-fixes`, `bot_puzzles policy`):
  every decision is the move list scored by the policy head over each
  move's successor state plus the kind row; argmax or a softmax sample.
  No picker, no sim, no search. **Combat one member at a time**: from the
  set so far, "declare it" or "add one more" (an attacker at a target; a
  blocker on an attacker, or a pair where only a pair is legal), every
  successor the real engine state of declaring that set — so there is no
  set cap and no hypothetical encoding. A per-step latch stops an empty
  declaration being re-offered. Test: plays a sealed game on a hash
  policy with every move accepted and combats declared.
- **The imitation stream** (`policy_pilot::record`, `selfplay_train
  --menu-decisions`, `decision_capture::set_menu_only`): every decision of
  the actors' pilot after the opening plies becomes rows over the move
  list (sampled to 8 with the pick kept, kind attached), a declaration one
  row per step with a uniform soft target over the members still to add
  and "stop" last; the pickers' own capture sites are muted so nothing is
  recorded twice.
- **Smoke run** (300 games, 8 actors, CPU learner, `--menu-decisions
  --policy-kinds --policy-every 1`): held-out policy top-1 **0.71 against
  0.36 chance** after 373 steps; the exported net loads with its table and
  drives the policy pilot through 480 ladder games and the blunder set —
  at **0.2 %** against `dflt` and 5 / 22 items (the null pilot's 4). That
  is plumbing, not a reading: 373 steps, and most recorded decisions are
  passes the pilot was right to make, so a barely trained head passes.
  Phase 3 owns the training (and the imbalance — weight real choices, or
  sample passes down).
- **Not built in phase 2:** the GPU collator's `eval_policy_kind` (the
  default trait method serves the kind-free logit, exact for a net without
  the table; batched actors need it before they search on the kind head),
  and encoder features for the prompt's source and question (the
  successor plus the kind row carry them for now; a layout break waits
  for evidence it is needed).

### Phase 3 — the net alone, by imitation (2026-10-31, in progress)

Teacher: the scored heuristic with the fixes bundle (`--actor-fra-fixes`,
no net — cheap, ~45 games/s on 4 actors). Learner: CPU (the GPU was the
user's all day), warm-started from `nets/champion.safetensors`
(`--init-from`: every tensor it has, the policy head seeded from the win
head, the kind table at zero), `--menu-decisions --policy-kinds
--policy-every 1`; ~1.5–1.9 steps/s, which binds everything below.
Instruments: `bot_puzzles --policy-agree` (the pilot's pick against the
teacher's at every decision of the teacher's games, by kind and by
whether the teacher acted) and `CRAB_POLICY_DELEGATE=kind,...` (those
kinds to the heuristic — what each kind costs, off the ladder).
Ladder reads: `policy-net-fixes` vs `dflt`, sealed, 100 × 12, seed 43,
±2.2.

| net | inference | vs `dflt` |
|---|---|---|
| A step 3000 (raw successors) | raw | 15.5 % |
| A step 3000 | determinized + settled combat | 18.3 % |
| A step 5000 | determinized + settled combat | 25.8 % |
| B step 3000 (trained on determinized + settled combat) | same | 24.8 % |
| B step 6000 | same | 25.0 % (plateau; held-out top-1 0.76 from step 3000) |
| B step 6000 | + casts settled | 28.5 % |

What the instruments found, in order:

1. **A successor leaked hidden information.** Candidates were scored on
   the real state, so "take a mulligan" showed the real next seven and
   "may draw" the card. Now every decision's candidates are scored from
   one determinized copy (`hidden_safe`: both libraries and the
   opponent's hand redealt, the engine stream reseeded), shared by its
   candidates. A mulligan is a fixed stand-in (the hand put back); the
   A-step-3000 pilot was at chance on keep/mulligan, and delegating
   mulligans was worth +5.6.
2. **Combat was scored before anything happened.** A block's successor
   is now settled through damage (both passing), an attack's through the
   defender's blocks (the unscored heuristic — the playouts' opponent
   model) and damage. Delegating attacks / blocks was worth +7.8 / +10.1
   on A; on B, +3.7 / +3.9.
3. **Casts were scored on the stack.** On B the biggest loss was
   priority play (delegating it: 25.0 → 41.6): the pilot acted on ~26 %
   of the decisions its teacher passed on and agreed 69 % when the
   teacher acted. A cast or activation is now settled until it resolves
   (the opponent passing; stopping at any prompt it raises) — +3.5 at
   inference alone on B's net, retrained in run C.

**Run C** (fixes teacher, casts settled too, warm-started from B): step
2000 30.9 %, 4000 33.3 %, 6000 33.2 % (plateau, held-out top-1 0.76).
**Full gate on C's final net** (`.ladder/p3/gate.sh`, `policy-net-fixes`
vs `dflt`, 200 × 12 sealed, paired): **34.6 % [33.0, 36.2] (seed 43) /
35.3 % [33.7, 37.0] (seed 97)**; blunder set **14 / 22**, 2 / 6 pairs —
and it passes `flash_in_the_blocker`, which every heuristic and search
pilot fails. Its misses: attacks into deathtouch and first strike, won't
attack past a tapped first striker or into an empty board, the hold-back
pair, kill-the-flier, chumps at 20, never activates Jayemdae Tome.
Delegation on C (base 33.2): attack 37.0, block 41.8, priority 45.2, all
prompts + combat 43.8 — combat (attack agreement 48 % when the teacher
attacks, the pilot declaring nothing 43 % of those times) and priority
play remain the losses.

**Run D** (the client's pilot as the teacher: `--use-best
nets/champion.safetensors --pilot net67 --actor-fra-fixes --mcts-actors
256`, warm-started from C; GPU learner once the user's job ended, 4.0–4.4
steps/s against the CPU's 1.5–2.0; 12 search actors ~1.8 games/s):
step 2000 31.8 %, 4000 33.8 %, 6000 31.3 % (±2.2) — flat at C's level on
2,600 games. A stronger teacher has not moved the imitator so far, which
points at what the policy can represent (each move scored as its
successor's pooled summary) rather than at the teacher.

**D's final net** (step 16,000, 7,067 search games; stopped there — the
learner sleeping 89 % on the reuse cap, the value head memorising its
small window: train win MSE 0.03 against 0.28 held out): **34.5 %
[32.9, 36.1] / 36.6 % [35.0, 38.2]**, blunder set 14 / 22 (1 / 6 pairs).
Against C's 34.6 / 35.3, +0.6 pooled — inside the noise. Agreement with
its own teacher: priority 64 % when the search acts (8 % passing), attack
64 % (C on its teacher: 48 %), block 40 %.

**Phase 3 verdict.** The net now makes every decision of a game on its
own and reaches **~35 % against `dflt`** (from 0.2 % at the smoke run);
the pre-set gate (beats `dflt`) is **not met**. Two teachers a long way
apart in strength produce the same plateau, and each of B and C
plateaued within ~3,000 steps of its start, so the binding constraint is
what the policy can represent — every move scored by a linear head over
its successor's pooled summary — not the data or the teacher. Two ways
on: (1) phase 4, the search at every decision on this net's prior and the
champion's value, where the lookahead covers the policy's misses; (2) an
action-conditioned policy (score the move's objects against the state's
per-object embeddings rather than a pooled successor), which raises the
imitation ceiling and is what a phase-5 distillation would need.

### Phase 4 — the search over the complete move list, window by window (2026-10-31)

`MctsConfig::menu_windows` (`096c2b281`): in a chosen window the client's
search takes the decision over the whole move list, its arms the phase-3
policy's top 8 (`policy_pilot::ranked_arms` — kind-aware logits over the
same candidate states the policy pilot reads, combat as whole
declarations, settled), the 256 rollouts spent by Gumbel sequential
halving on those logits; each rollout redeals hidden zones before the arm
is applied. Priors from run D's net (`.ladder/p3/mcts_s43_final`, in the
candidate slot); the value net is the champion, as in the client. Each
window alone on the client's pilot (`mcts-net67-menu-<w>`) vs the
client's pilot (`mcts-net67-fixes`), SOS sealed, 120 × 12, paired:

| window | seed 43 | seed 97 | pooled |
|---|---|---|---|
| main (own main phase, empty stack: the whole list, abilities included, on policy priors — replaces the six-cast menu) | **53.0** [51.1, 54.8] | **52.3** [50.5, 54.1] | **+2.65** |
| combat (attack and block declarations — the heuristic's sims before) | **52.4** [50.6, 54.1] | **53.0** [51.3, 54.7] | **+2.7** |
| prompts | 50.2 [48.2, 52.2] | 50.7 [48.5, 52.9] | +0.45 (null) |
| instant (every other priority window) | 48.2 [46.5, 49.9] | 49.7 [47.8, 51.5] | **−1.05** |

**Readings.** (1) Searching combat on rollouts is now worth +2.7 — round
31's −11 reversed. What changed is the arms (the policy's top 8
declarations over settled states, not the sims' menu at 64 iterations)
and the leaf (the champion net, not material). (2) The main window gains
over the six-cast menu with abilities and the alternative targets in it
— the off-menu share the gap audit measured. (3) Instant-speed search
loses a point: three turns of unscored-heuristic rollouts are a poor
judge of "cast it now or hold it", and the window is searched hundreds of
times a game. (4) Prompts are a null at this budget.

**Main + combat together** (`mcts-net67-menu-mc`): **57.1 % [55.2, 59.0]
(seed 43) / 54.1 % [52.3, 55.9] (seed 97), pooled +5.6** over the
client's pilot — more than the two windows apart (+2.65, +2.7). **Phase
4's gate (beat the client's pilot, paired) is passed** by this
configuration. Wall clock per 1,440-game cell on 20 threads (both seats,
the client's pilot on one): main 1,367 s, combat 1,240 s, prompts
1,519 s, main + combat 1,996 s; no client-vs-client cell was timed, so
the search's own premium is not separated here.
Not adopted in the client yet — it needs a policy-headed net shipped
beside the champion, and an FRA read (these cells are SOS).

**Option 2 — the policy pilot plays the rollouts** (`MctsConfig::
policy_rollouts`, `PolicyBot::for_rollout`: both seats, prompts
included, sampling at temperature 1, no per-decision redeal inside a
rollout; profile suffix `-np<N>`; `-it<N>` is the budget-matched
heuristic control). Main + combat, run D's policy, vs the client's
pilot, 120 × 12 paired:

| rollouts | horizon | seed 43 | seed 97 | cell s (43 / 97) |
|---|---|---|---|---|
| 256 unscored-heuristic (`mc`) | 3 | **57.1** | **54.1** | 1,996 / 1,517 |
| 32 policy | 1 | 44.7 [42.7, 46.7] | 43.9 [42.0, 45.9] | 940 / 810 |
| 32 policy | 2 | 48.4 [46.5, 50.3] | 43.8 [41.9, 45.6] | 1,880 / 1,937 |
| 32 unscored-heuristic (control) | 1 | 44.9 [43.0, 46.7] | 44.3 [42.5, 46.1] | 675 / 659 |

**Reading.** At an equal budget and horizon the policy's rollouts are
worth exactly the heuristic's (44.7 / 43.9 vs 44.9 / 44.3) and cost more
(cell time +31 % at horizon 1, with the client's own search in it); the
loss against the client is the budget (32 vs 256), not who plays. That
is what phase 3 predicted: a ~35 %-vs-`dflt` policy is no better a
rollout player than the unscored heuristic. Net-played rollouts wait for
a stronger policy (phase 5's loop, or the action-conditioned policy);
until then the adopted shape is `mc` with the heuristic's 256 rollouts.

### Phase 5 — expert iteration: the search teaches the policy (2026-11-01/02): one real step, then flat; gen 3 +2.3 over gen 0, +6.9 over the client

**The loop.** A generation is one `selfplay_train` run. Its actors are
the phase-4 search (`--mcts-actors 256 --menu-search mc`: main + combat
over the complete move list, the client's pilot weights, the champion's
value leaf) on the previous generation's policy priors (`--use-policy`,
the candidate slot), and each searched decision records the search's
**improved policy** as its policy target (`mcts::record_search_target`):
`logit + σ(q̂)` over the arms' candidate states, at temperature 1, with
the rollouts behind each arm and the decision's kind. q̂ is the raw mean
reward, not the min-max scaling the search selects with: over eight arms
of tens of rollouts the scaling would stretch a noise-sized gap to the
full σ range (≈12 logits) and make every target one-hot. Arms are drawn
by Gumbel-top-k over the policy's logits (`MctsConfig::menu_sample`, the
noise reused by the halving), so an underrated move is searched now and
then. Decisions the search leaves to the heuristic (instant speed,
prompts) are imitation rows as in phase 3. The learner warm-starts from
the previous generation (`--init-from`) and trains policy and value; the
policy it ends with is the next generation's prior. Gen 0 is run D's net
(`.ladder/p3/mcts_s43_final`).

**Pre-registered reads, per generation k** (SOS sealed, paired, seeds 43
and 97):

1. *Progress* (the one the stop rule reads): `mcts-net67-menu-mc` on
   P_k against `mcts-net67-menu-mc-pb` on P_{k-1}, the champion leaf on
   both, 120 × 12 per seed. **Moved** = pooled ≥ +1.0 with both seeds
   above 50.
2. *The policy alone*: `policy-net-fixes` vs `dflt`, 200 × 12 (D: 34.5 /
   36.6); blunder set (D: 14 / 22); agreement with the search teacher.
3. *The value head* (a by-product): P_k's search on P_k's leaf (`-vb`)
   against the champion's leaf. It replaces the actors' leaf only if it
   would itself count as moved.
4. After the last generation, the best P_k against the client's pilot,
   120 × 12 (gen 0 = run D's prior: 57.1 / 54.1).

**Stop:** two consecutive generations that do not move (read 1) end the
loop, as does generation 4. No tuning between generations beyond what is
written here.

**What ran** (2026-11-01/02). Four generations, 6,000 games each, 18
actors (22 for gen 4), 256 rollouts per searched decision; ~670 k
trained-side policy rows a generation, 55 % of them searched (the rest
imitation rows for the windows the search leaves to the heuristic);
learner on the CPU for gens 1–3 and the GPU for gen 4, reuse cap 3,
~7,000 steps a generation. A game costs ~30 actor-seconds; the rollouts'
heuristic play is 94.7 % of the search's time and the leaf net 5.2 %
(`CRAB_MCTS_TIMING`), so a GPU leaf would buy at most 5 %. Gens 2 and 3
shared the machine with a gate and ran at 0.3 games/s against 0.6 alone;
from gen 3 on the driver ran gates and training in turn.

| gen | progress vs gen k−1 (43 / 97) | pooled | verdict | alone vs `dflt` | blunders | own leaf vs champion |
|---|---|---|---|---|---|---|
| 0 (run D) | — | — | — | 34.5 / 36.6 | 14 / 22 | — |
| 1 | **52.2** [50.4, 53.9] / 50.3 [48.4, 52.2] | +1.25 | moved | **38.3 / 40.2** | **18** / 22 | 40.6 / 37.6 |
| 2 | 49.7 [48.0, 51.3] / 50.6 [48.8, 52.3] | +0.15 | flat | 38.5 / 37.8 | 16 / 22 | 39.5 / 37.1 |
| 3 | **52.2** [50.4, 54.0] / 50.3 [48.5, 52.1] | +1.25 | moved | 38.6 / 38.0 | 18 / 22 | 37.7 / 38.7 |
| 4 | 47.8 [46.0, 49.7] / **52.2** [50.4, 53.9] | 0.0 | flat (cap) | 37.8 / 36.4 | 17 / 22 | 41.1 / 38.5 |

**Closing reads, on gen 3** (the last generation that moved):

- against the client's pilot (read 4): **58.0 % [56.0, 59.9] / 55.8 %
  [53.9, 57.8], pooled +6.9** — gen 0's prior on the same cells was
  57.1 / 54.1 (+5.6);
- against gen 0 head-to-head (an extra read, not pre-registered — the
  gates only compare neighbours): **52.4 % [50.5, 54.2] / 52.2 % [50.3,
  54.0], pooled +2.3**, both seeds clear of 50.

**Readings.** (1) **The loop is real but short.** Training on the
search's improved policy lifted the policy past imitation's plateau in
one generation (alone +3.7, blunders +4), and the search on gen 3's
priors is +2.3 over gen 0's head-to-head and +1.3 more against the fixed
anchor. After gen 1 the policy alone is flat (~38 %), and the in-search
gain comes in steps the size of the noise. (2) **Seed-to-seed spread
exceeds a cell's interval**: gen 4's two seeds disagree by 4.4 points
(47.8 / 52.2), so the two "moved" verdicts (52.2 / 50.3 each) are each
weaker than their intervals say; the direct gen 3 vs gen 0 read is the
one to trust. (3) **The value head is not a by-product worth keeping**:
every generation's leaf lost ~11 points to the champion's — it fits
6,000 games and the train/held-out gap (train MSE ~0.03 vs 0.27 held
out) is run D's. (4) The blunder set moves item by item between
generations (kill-the-flier passes in gen 1, fails in 2–3; the Tome
activation passes only in gen 3) — 22 items is a coarse instrument for
differences this size. (5) **The binding limit is the representation**,
as phase 3 concluded: two very different teachers, then better targets,
then three more generations of data all leave the policy alone at
35–38 %, with a train/held-out top-1 gap (0.80 / 0.65) that says more
capacity of the same shape would memorize, not generalize. The next
lever is the action-conditioned policy (score a move by its own objects
against the state's per-object embeddings), not more generations,
width, or tuning.

**Not adopted.** Gen 3's policy (`.ladder/p5/gen3_final.safetensors`) is
the strongest menu-search prior measured: `mcts-net67-menu-mc` on it
beats the client's pilot by +6.9 on SOS. Shipping it means a policy net
beside the champion in the client and an FRA read first — a proposal,
not done. Scripts: `.ladder/p5/{gen,gate,driver2,final}.sh`.

### Adopted: the client searches main phases and combat on gen 3's policy (2026-11-02)

The user approved adoption after an FRA read. `menu.rs::local_bot` now
turns `menu_windows = MENU_MAIN | MENU_COMBAT` on for the games that play
the fixes bundle (`fra || limited`: FRA, Sealed, Cube), priors from
`nets/policy-champion.safetensors` (gen 3) in the candidate slot;
`CRAB_MENU_SEARCH=0/1` and `CRAB_POLICY_NET` override. The lobby is
unchanged. Against the client's pilot without it, paired 120 × 12:

| pool (leaf) | seed 43 | seed 97 | pooled |
|---|---|---|---|
| SOS sealed (champion) | 58.0 [56.0, 59.9] | 55.8 [53.9, 57.8] | +6.9 |
| FRA sealed (FRA net) | 57.5 [55.3, 59.7] | 57.6 [55.5, 59.7] | +7.55 |
| cube (champion) | 54.0 [51.7, 56.2] | 54.1 [51.7, 56.5] | +4.05 |

FRA gains as much as SOS though the policy never trained on an FRA game.
Two engine changes came with it: the halving's rollouts within a round are
independent, so `search_threads` now splits them (`MctsBot::arm_rollouts`;
the client's 256 rollouts take the same wall clock as before — a decision
is ~0.53 s of serial rollouts, ~0.15 s on its 4 workers), and the menu
search's noise and redeals draw from the pinned decision stream
(`draw_rng`), so the live server's take-back guarantee — the same position
gets the same reply — holds for it (test
`a_pinned_menu_search_replays_its_pick_serial_and_split`).

**A correction to the phase-5 readings.** `Trainer::policy_top1` (the
held-out `val_policy`) scored the shared head without the kind table and
against the played move, while the training top-1 used the kind table
and the target's argmax — so the 0.80 / 0.65 train / held-out gap cited
above as over-fitting was mostly the metric. It now scores through the
training step's path (`Trainer::policy_logits`). Measured that way, on a
phase-3-style imitation run from gen 3, held-out and training top-1
agree within ~0.01 (0.80 / 0.82): the policy is not over-fitting.

### Step 2 — the action head: score a move by the objects it involves (2026-11-02/03: built, adds nothing, default off)

Phase 3 and phase 5 both ended at the policy's representation: each move
scored as its successor's pooled summary through one linear head, so
which object did what is averaged away before the score is read. The
**action head** (`head_action.*`, `crabomination_nn::PlayNet::
forward_action_terms`, candle `PlayModel::forward_action_terms`) adds a
term to the policy logit from the *decision* state's per-object
embeddings (after the interaction layers, before pooling): each move's
references — `(role, object)` pairs from `policy_pilot::action_refs`
(the card cast / played / activated, targets, a target player by side,
attackers and what they attack, blockers and what they block, a prompt's
chosen cards, the mode) — are projected and summed, joined with the
trunk's output and the decision kind, and read by a 32-wide layer. Its
output layer starts at zero, so a warm start scores exactly as before.
The object ↔ card map is `encode::encode_state_with_ids` (the encoder's
own order); captures carry the decision state and each candidate's
references (`CapturedDecision::{root, refs}`), and the training step and
the holdout both score through `Trainer::policy_logits`. Tests: engine ↔
candle parity (`action_head_matches_engine_inference`), every reference
naming the right card over a heuristic game
(`action_refs_name_the_objects_each_move_involves`), and two moves with
the *same* successor told apart by the object they act with — 0.5 without
the head, >0.95 with (`the_action_head_separates_moves_the_successors_cannot`).
`selfplay_train --policy-action`; `--init-from` a headless policy net
loads every tensor and starts the head fresh.

**First read: does it raise imitation's ceiling?** Two runs from gen 3,
identical but for the head — phase 3's recipe (the fixes heuristic as
teacher, 4 actors, GPU learner, 6,000 steps, seed 43):

| run | held-out top-1 (teacher) | alone vs `dflt` (43 / 97) | blunders |
|---|---|---|---|
| A: gen 3's head | 0.805 | 34.7 [33.1, 36.3] / 36.0 [34.5, 37.6] | 16 / 22 |
| B: + action head | **0.832** | **38.4** [36.7, 40.1] / **40.5** [38.8, 42.1] | 18 / 22 |

**+2.7 points of held-out agreement and +4.1 alone** at equal steps. A
drifts from gen 3's 38.6 / 38.0 back to imitation's plateau; B does not.
One confound: B's learner (an extra root pass per row) ran slower, so its
actors played 59 k games to A's 18.6 k in the same 6,000 steps — both saw
each row less than once, so the fresher window should matter little
against a fixed teacher. (First attempt: two learners side by side OOM'd
at 31.8 GB — the decision deque now carries a root state per row; and a
`--steps` run without `--games` leaves its actors playing after the
learner stops, so the script ends it at "learner done".)

**Second read: one search-played generation with the head** (`gen5h`:
gen 4's recipe — 6,000 games of the menu search on gen 3's priors, the
learner from gen 3 — plus `--policy-action`; gen 4 is the control):

| | vs gen 3 in the search (43 / 97) | alone vs `dflt` | blunders |
|---|---|---|---|
| gen 4 (no head) | 47.8 / 52.2 (0.0) | 37.8 / 36.4 | 17 / 22 |
| gen 5h (head) | 48.9 [47.0, 50.7] / 50.7 [49.0, 52.4] (−0.2) | 36.9 / 38.2 | 17 / 22 |

**Null.** Held-out top-1 against the search's targets 0.82. Read with the
imitation result: most of the head's imitation gain was A *losing* gen 3's
level (38.6 / 38.0 → 34.7 / 36.0) while B kept it (+1.15 over gen 3);
under the search's targets nothing is lost, and the head adds nothing
measurable. So the ~38 % alone is not only the pooled-successor
representation either. Policy work stops here; the head stays in-tree,
default off (no adopted net carries it). Next: fewer arms on gen 3's
sharper prior, then the value net — the one component every phase-5
generation failed to improve.

**Arms around the adopted 8** (`-a<N>`, gen 3's priors, main + combat,
256 rollouts, SOS sealed, paired 120 × 12, vs the adopted `-a8`):
4 arms **48.3 [46.5, 50.0] / 48.7 [46.8, 50.5]** (−1.5), 12 arms **48.1
[46.4, 49.8] / 49.9 [48.3, 51.6]** (−1.0). Eight stays: fewer starves the
policy's 5th–8th picks, which still win often enough to pay, and more
thins every arm's rollouts.

**Where this leaves the program.** The adopted bot is the menu search on
gen 3's policy (+4 to +7.5 over the old client pilot by pool, lobby Cube
included). The policy is flat at ~38 % alone under every lever tried
since — more generations, the action head, arm counts — and every value
head trained in the loop lost ~11 points as the leaf, so the judge is the
untouched lever. It is data-bound: a generation's 6,000 search games are
too few for the value net, and the trainer keeps no rows between runs
(a game's labelled rows are ~1 MB unencoded, so pooling 25 k search
games wants compressed shards on a disk with ~50 GB free).
*(Superseded 2026-11-10: "data-bound" was confounded by the recipe — the
re-read, "Holdout fix + the value re-read" below, shows phase 5's learner
collapsing to a constant and the champion recipe holding level on the same
games.)*

## One model for every mode — the user's 2026-11-02 additions, and step 2 begins (2026-11-03)

The user asked for this line again, with two additions; it resumes the
2026-09-28 plan at step 2 (step 1, the table net, encoder and parity, was
built then and never trained).

1. **The legal card pool is an input, arbitrary per game.** Every
   `TableState` carries the game's pool — the cards that can appear in it:
   the set for sealed, the cube list, the decklists' union for constructed
   and Commander — each as its name index plus its descriptor tokens (so a
   card the vocabulary has never seen still has an identity). The model
   encodes each pool card with the object layer (features zero), and the
   trunk reads a mean/max pool summary beside the globals. A cube is then
   just another pool, not a retrain.
2. **Hidden information is predicted, over the pool.** A belief head scores
   every pool card for every opponent slot — `q_slot · e_card` from a
   per-slot query (trunk ⊕ seat row) against the pool card's embedding —
   giving P(card in that seat's hand) (BCE against the recorder's truth)
   and the seat's library composition (softmax over the pool, cross-entropy
   against the true remaining counts). Scoring against the pool rather than
   a vocabulary-wide output row is what makes it work for any pool. Round
   39's vocabulary-wide belief head learned (AUC-style gains) but paid
   nothing as a redeal, because duel determinization already knows the
   opponent's exact list; this head is aimed where the list is unknown
   (cube, pods, an unseen deck, a human), and it is read first as a
   predictor (top-k recall against the uniform-over-pool baseline, the
   round-39 open question), then as a determinizer.

**Step 2, as built in this order** (each piece tested before the next):
(a) `TableRow` v2 — seat ids per slot (the λ-bootstrap's mapping, as the
2026-09-29 note required before the first shard), the pool, and the hidden
truth (each opponent's hand and library as pool indices); shard version 2.
(b) The any-seat recorder over a mode mixer (sealed SOS / FRA, cube,
modern, SoS colleges, Commander pods 2–6). **Re-registered:**
`pod::target_decks()` now holds 6,188 decks (the EDHREC average decks
joined the 183 precons), so the held-out set is every 31st by index —
~200 decks, 3 % — not "~20 precons"; the Commander pool, every deck's cards,
is 22,907 distinct cards (stored once per shard, embedded once per game). (c) The table trainer loop with the pool encoder and the belief
head. Gates G1–G4 stand as pre-registered on 2026-09-28; the belief head
adds **B1**: hand top-5 recall over the pool above the uniform baseline by
≥ 10 points on held-out games in cube and pods.

**What step 2 built (2026-11-03).**

- `TableRow` v2 / shard version 2 (`crabomination_nn::table`): the game's
  `TablePool` (name index + descriptor tokens per card; one `Arc` per game,
  each distinct pool once per shard), `seat_ids` per slot, and each
  opponent slot's hidden hand and library as pool indices.
- The recorder (`crabomination::table_selfplay`): `Mode` (SOS / FRA sealed,
  cube, Commander pods 2–6), `mode_pool` / `mode_template` / `draw_mode`,
  and `record_table_game`, which drives the pod driver
  (`pod::play_pod_game_observed`, a snapshot hook the plain driver passes
  `None` to) and labels every living seat's rows. Modern and the SoS
  colleges are not in the mixer yet. Pools: SOS 300-odd, FRA ~300, cube
  ~540, Commander **22,907** cards (every deck's), stored once per game.
- The model (`crabomination_ml::table`, mirrored in the engine's
  `TableNet` with a parity test): `pool` (each pool card through the object
  layer, features zero; mean ⊕ max beside the trunk's input) and `belief`
  (per opponent slot, hand and library logits over the pool as
  `q · key(h_card)`; sparse softmax cross-entropy against the truth). The
  engine encodes a pool once per (net, game) and caches it per thread.
  A synthetic test: an opponent's shown "archetype" predicts its hand —
  held-out top-5 recall 0.51 against the uniform pool's 0.25 (≈ the
  ceiling).
- `table_train` (new bin): mixed-mode heuristic actors, GPU learner,
  per-family held-out reads (value cross-entropy, slot-0 Brier, B1 against
  the uniform pool and a base-rate ranking).

**Learner speed — a candle pitfall worth knowing.** The first build ran
~1.8 s a mixed step with the GPU "100 %" busy. Cause: candle 0.11's CUDA
`index_add` (the backward of every `index_select` / embedding lookup)
launches one thread per embedding *lane* and loops serially over every
id — 32 threads for a 32-wide table, ~100 k object lookups plus the
descriptors' tokens a pod batch. Fixed without changing a number (parity
tests): lookups go through `fast_embed` (a gather along dim 1 of the table
broadcast 256-fold, whose backward is a `scatter_add` over 256 × 32
threads), descriptors are deduplicated per batch and averaged by a padded
sum, the pool's name rows and descriptor means are read off the weights on
the host without gradient, and the belief loss is read sparsely at the true
cards. **Mixed step 1.8 s → ~150 ms; sealed-only 165 → 25 ms.** The play
net's learner (`selfplay_train`, ~4 steps/s) embeds through the same
`index_select` and probably pays the same tax — unmeasured.

**Smoke read** (300 steps, 4 actors, pre-fix speed): held-out value
cross-entropy sealed 0.65 / cube 0.74 / pod2 0.75 / pods 1.28 (chance ≈
0.69 / 0.69 / 0.69 / ≈1.4); B1 hand top-5 recall 0.14–0.19, equal to the
base-rate ranking and far above the uniform pool (0.0002–0.027) — at 300
steps the head knows card popularity and nothing yet about the opponent.

**Run 1 → run 2: the value head memorised recent games.** Run 1 (lr 1e-3,
every recorded row trained, a held-out set of the first 20 k rows): by step
16 k training win cross-entropy was 0.34 while held-out swung between
checkpoints and went *above chance* on pods (2.5 against ≈1.4) —
overconfident on games it had not seen. Two causes, both in the harness:
a game's hundreds of rows share one outcome, so the learner fit recent
games from near-duplicates; and the held-out set filled within a minute,
so it held a dozen pod games and one confidently-wrong game moved it.
Run 2 keeps a quarter of the training rows (`--row-keep 0.25`), keeps at
most 4 rows per held-out game reservoir-sampled over the whole run, and
uses lr 3e-4: at step 4 k training win CE 0.76, held-out 0.57 sealed /
0.55 cube / 0.61 pod2 / 1.22 pods (chance ≈ 0.69 / 0.69 / 0.69 / 1.35),
all improving.

**First gates, on run 2's step 10 000** (the checkpoint with the lowest
mean held-out value CE, 0.703; later steps overfit pods — held-out pod CE
1.14 at 10 k, 1.59 at 36 k, its Brier flat, i.e. overconfidence):

- **G1 screen** (not the pre-registered 500 × 12 gate): `mcts-table-256`
  (the 256-search on the table net's leaf, SOS pool) vs `mcts-net67-256`
  (the champion's), SOS sealed, paired 120 × 12: **44.6 [42.7, 46.5] /
  41.2 [39.3, 43.2], pooled −7.1** — far under G1's −0.5 floor, so the
  full gate was not run.
- **G3** (`bot_ladder --commander --a table --b dflt`; the pod runner's
  two-seat refusal is lifted for the table net only): the scored pilot
  judging by the table net in one seat of a `dflt` pod — **0.95x its due
  share at 4 seats [0.88, 1.01] (2,000 games), 0.94x at 6 [0.88, 0.99]
  (3,000)**: slightly under the heuristic's round-80 pod share.
- **B1** (step 40 k): hand top-5 recall over the pool 0.293 sealed / 0.194
  cube / 0.141 pod2 / 0.160 pods against the base-rate ranking's 0.172 /
  0.192 / 0.105 / 0.122 (uniform 0.027 / 0.002 / 0.0002 / 0.0002) — the
  pre-registered B1 (≥ 10 points over the uniform pool in cube and pods)
  passes trivially; against popularity the head gains in sealed (+12) and
  pods (+3.5 / +3.8), not in cube.

**Reading.** The pipeline works end to end — any seat count, any pool, the
leaf, the pod runner — and the first net is what 176 k heuristic games and
40 minutes buy: below the duel specialist and level with the pod heuristic.
Next for this line, the user's call: a training run at the scale the
champion had (millions of games), the blocks on, and the pod overconfidence
addressed (weight decay / label smoothing), before G1 / G3 again.

**Run 3 (2026-11-18): 13x the games, the gap more than halved, still
under G1.** `table_train --actors 12 --steps 200000 --window 400000
--lr 3e-4 --row-keep 0.25 --blocks 0 --seed 43` (`.ladder/table2/`):
2.35 M heuristic games, 9.1 h. `--blocks 2` is OOM at batch 256 on the
24 GB card beside the user's jobs; `--window 1000000` reached 52 GB RSS,
400 k sits at ~26 GB. Held-out value CE (sealed / cube / pod2 / pods):

| step | games | CE | B1 hand top-5 |
|---|---|---|---|
| 5 k | 78 k | 0.570 / 0.543 / 0.560 / 1.063 | 0.267 / 0.189 / 0.119 / 0.151 |
| 40 k | 552 k | 0.523 / 0.508 / 0.495 / 1.057 | 0.308 / 0.190 / 0.151 / 0.160 |
| 130 k (best) | 1.65 M | 0.500 / 0.491 / 0.479 / 1.004 | 0.303 / 0.189 / 0.156 / 0.163 |
| 200 k | 2.35 M | 0.507 / 0.493 / 0.471 / 1.449 | 0.310 / 0.196 / 0.153 / 0.164 |

The pod overconfidence comes back late (pods CE 1.00 → 1.45 in the last
70 k steps, other pools flat), so step 130 k is the gated one. B1 has
been flat since ~40 k: the belief head learnt popularity-plus-sealed-colours
early and more games add nothing.

- **G1 screen** (same cells as run 2): **47.9 [46.1, 49.7] / 46.0 [44.1,
  47.9], pooled −3.05** (run 2: −7.1). Still under the −0.5 floor; full
  G1 not run.
- **G3**: **1.00x at 4 seats [0.94, 1.07] (2,000), 1.02x at 6 [0.97,
  1.08] (3,000)** (run 2: 0.95x / 0.94x) — level with `dflt`, i.e. still
  under round 80's adopted heuristic share (1.070x / 1.035x).

**Reading.** Data scale was most of run 2's gap (−7.1 → −3.05 on 13x
the games), and the curve says the plain net is now near its ceiling:
held-out CE moved < 0.01 over the last 90 k steps. The remaining −3 is
the duel specialist's architecture/target advantage, not games. Next
for this line: the blocks (needs the GPU to itself, or batch 128), pod
regularisation (weight decay / label smoothing), or the champion's
recipe as an initialisation for the duel pools. Run 3's 130 k checkpoint
is the belief net the honest-redeal read uses.

**Run 4 (2026-11-21): the blocks collapse; not adopted.**
`.ladder/table4/run4.sh`: run 3's recipe plus `--blocks 2`, weight decay
0.1 (candle's default 0.01), win-target label smoothing 0.05 (new
`--weight-decay` / `--smooth`; held-out CE still reads the true targets).
- **Memory.** The blocks attend over every object at the table, libraries
  included, so a step costs `b * n^2` (n = padded objects, ~1,300 in a big
  pod batch): OOM at batch 256 and 128 on the free card, and at batch 64
  after ~7 k steps on a rare batch. New `--attn-budget` splits a batch over
  the budget in half, each half its own step; 40 M keeps a step well inside
  the card (155 splits in 95 k steps, ~0.2 %).
- **Collapse.** The first full launch (lr 3e-4) learnt for ~5 k steps and
  then drove the value head to uniform (held-out CE 0.693 = ln 2 on every
  duel pool by 30 k, pods 1.31) while the belief losses kept falling.
  Ablations, held-out sealed CE at 5 k / 10 k / 20 k (`abl_*`):

| arm | 5 k | 10 k | 20 k |
|---|---|---|---|
| A: blocks, lr 3e-4, no reg | 0.629 | 0.669 | 0.691 (collapsed) |
| B: no blocks, lr 3e-4, reg | 0.575 | 0.573 | 0.553 |
| C: blocks, lr 3e-4, no belief head | 0.586 | 0.602 | |
| D: blocks, lr 1e-4, belief on | 0.640 | 0.595 | |

  The blocks at 3e-4 are unstable; the regularisation is harmless. Run 4
  relaunched at lr 1e-4 with a guard (`guard.sh`: stop if sealed CE > 0.66
  at >= 30 k steps). At 10 k the blocks still trail the plain net (0.595
  vs 0.573), so the long run is the test of whether they ever pass it.
- **RESULT: the blocks line fails as built.** At lr 1e-4 the run learnt
  to a best at 40 k steps (sealed / cube / pod2 / pods held-out CE 0.568 /
  0.554 / 0.536 / 1.081; run 3 was 0.523 / 0.508 / 0.495 / 1.057 at 40 k),
  then slid (0.606 at 70 k) and collapsed again (0.664 / 0.658 / 0.679 /
  1.264 at 80 k, the guard stopped it). The training win loss rose with it,
  so this is optimisation instability in the attention trunk, not
  overfitting. Lowering the lr only delayed it. Not gated (worse than run 3
  at every checkpoint). Untried fixes: gradient clipping, lr warmup, QK
  normalisation, a larger effective batch (accumulation); each is a GPU
  night and none is pre-justified by a measurement here.

### The phase-5 loop on FRA (2026-11-03: stopped on two flat generations)

The user's "3": the loop on FRA sealed (rated decks, the FRA net as the
leaf), priors from gen 3, same reads and stop rule (`.ladder/fra5/`).
**F1: 50.1 [48.0, 52.3] / 49.1 [47.0, 51.2] against gen 3 — flat**; alone
vs `dflt` on FRA 33.6 / 23.9. F2 was OOM-killed at 23:00 after 1,401 games
(the trainer at 17.8 GB, the user's own job at 25 GB); resumed from its
step-2000 checkpoint for the remaining games with the decision deque
halved (`selfplay_train --decision-cap 100000`, new).

**FRA loop result — stopped on two flat generations.**

| gen | vs the previous (43 / 97) | alone vs `dflt` on FRA (43 / 97) |
|---|---|---|
| F1 (priors gen 3) | 50.1 [48.0, 52.3] / 49.1 [47.0, 51.2] | 33.6 / 23.9 |
| F2 (priors F1) | 50.0 [47.8, 52.2] / 49.9 [47.7, 52.1] | 29.2 / 22.1 |

FRA's own search-played games teach gen 3's policy nothing it can use:
the search on gen 3's priors already gains +7.55 on FRA over the client's
pilot without having seen an FRA card, and nothing here moves it. Gen 3
stays the FRA policy. (The policy *alone* on FRA is far below its SOS
level — 33.6 / 23.9 and falling — and the two seeds disagree by ~10
points: on FRA the policy is only ever a proposer, never a pilot.) FRA
cells ran ~3 h each beside the user's jobs; the loop took 26 h of wall
clock including the OOM restart.

### The honest redeal: hidden cards from the pool, not the real deck (2026-11-04, built, unmeasured)

Every redeal in the program (`determinize_hidden`, round 39's
`determinize_hidden_belief`) deals the opponent's hand from their *true*
unseen cards: it never reads the hand, but it knows the decklist, in every
mode — against a human in the client, the human's own sealed or cube build.
Round 39's belief redeal measured 50.10 because, given the list, there is
almost nothing left to guess. The table net's belief head predicts over the
game's **pool** instead (B1 0.29 vs 0.17 popularity on sealed, 0.16 vs 0.12
on pods at run 2), which is what an honest redeal needs.

**Built (`server/honest.rs`, all default off):**

* `EvalWeights::honest_redeal` (builder `honest()`, which also sets
  `determinize ≥ 1`); one dispatcher `bot::redeal_hidden` now serves the
  MCTS / menu-search rollouts and the scored sims, and the mulligan sim
  checks the flag. Flag off, every path calls exactly what it called
  before.
* The redeal keeps the public zones and the zones' sizes; deals each
  opponent's hand from the belief's hand distribution and library from
  its library one; applies the deck rules a player knows — Commander
  identity (CR 903.4) and singleton, else ≤ 4 of a non-basic, basics
  free, public copies counted against the cap; reuses the hidden ids
  (shuffled); marks library cards as already there (no CR 400.7 arrival).
  Without a table net carrying the belief head it falls back to the old
  redeal and counts it (`honest::stats`, printed by the ladder).
* One belief forward per decision per thread (a thread-local cache keyed
  by the encoded view); the belief head's pool keys now ride the pool's
  encoding cache (they read the pool alone — 22,907 × 64 per call for
  Commander before).
* `PoolIx` carries each entry's factory (definitions built on first deal),
  color identity and basic flag; the table pool pin moved out of the slot
  (`net_eval::pin_table_pool`) so a client can pin per match.
* Ladder: `<profile>+honest` on any profile (loads `CRAB_TABLE_NET`,
  refuses a net without the belief head; `--decks cube` pins the cube pool,
  since `pool_for` cannot tell cube from sealed). Client: `CRAB_HONEST=1`
  with `CRAB_TABLE_NET`, Sealed and Cube only, off by default.
* Tests: two tables differing only in the opponent's real hidden cards
  redeal identically (and nothing public moves); a Commander deal stays in
  identity and singleton; a belief sure of one card stops at the copy
  limit.

**Smoke (debug, run-2 net):** cube `dflt+honest` vs `dflt`, 870 redeals,
0 fallbacks, 0 public cards off the pool; a 4-seat pod, 310 redeals, 0 / 0
(after mapping a transformed DFC to its front face — 59 off-pool before).
Under the search (release-fast, cube, `mcts-dflt-256+honest` vs
`mcts-dflt-256`, 16 games): 106,829 redeals, 0 / 0; the cell took 68 s
against 58 s for the plain mirror on a box at load ~21 — roughly +35 % on
the honest seat's own time, a contended reading, not a PERF number.

**Owed, not run (the user: "don't train it yet"):** the price of honesty —
`X+honest` vs `X` on the client's search, cube and SOS, two seeds — and the
same with a popularity sampler in place of the belief, which is the read
that says whether the head earns its place. Expected negative against
bots that still read the list; a mirror cannot price what it saves
against a human.

## A deck net that builds decks — the plan, and step 1 pre-registered (2026-11-04)

The user's ask: a deck net that *builds* decks, incrementally from the pool,
and (their correction to my descriptor-token proposal) on the card embedding
the play net already learned. Today's `DeckNet` only judges: it reads a
40-card list, never the pool, scores the builder's 32 noisy candidates, and
hill-climbing it is adversarial (round 15: the climbed decks won 11.6 /
14.3 %). It was trained on win/loss labels against an unseen field, and its
gates were all against the old static judge.

**The end state** (steps 2–3, not pre-registered yet): a policy that adds one
pool card at a time (plus "stop"; lands by the existing land builder at
first), with a value head on the partial deck, warm-started by imitating the
rated builder and improved by expert iteration with *played games* as the
judge — never the net's own score.

**Step 1 — does a context-aware deck value, on the play net's card encoder,
predict matches better than the additive rating table?** A correction to my
own pitch first: a deck's value depends on its cards, not on the pool cards
it left out — the pool matters for *choosing*, which is step 2's policy. So
step 1 is a deck value, and the question it answers is whether anything
beyond "sum of per-card ratings" is learnable from the data we have.

*Data* (both kept under `.ladder/deckval/`): the two rating runs behind the
adopted tables — FRA `fra_eval_16kx` (16,000 pools, v3 builds with three
spells swapped for left-out pool cards, 240,000 four-game matches under
`fra-fixes`) and SOS `r84/sos_rate` (same shape, `dflt`). Split by deck
(hash, 80 / 20): train on matches between two training decks, test on
matches between two held-out decks (~9,600 matches, ~38 k games), the mixed
matches for early stopping and the L2 grid.

*Model*: `f(deck) = Σ_cards v(x_c, ctx) + w·feats`, `ctx` = the deck's mean
card vector ⊕ its 16 deck features (`encode_deck`); per match, each game is
won by A with `σ(f(A) − f(B))`, binomial likelihood over its four games.
`x_c` is the arm:

| arm | card vector `x_c` |
|---|---|
| A0 additive | none — one scalar per card name (the rating table's model, refit on the training split) |
| A1 frozen | the play net's object layer on the card as a hand object (FRA: `fra-champion`, SOS: `champion`), frozen |
| A2 fine-tuned | A1's layer, trained (encoder learning rate ×0.1) |
| A3 fresh | the same layer shape, random init, trained |
| A4 no context | A1 with `ctx` removed — splits "the encoder" from "the context" |

*Read*: held-out per-game log-loss and pairwise accuracy, three training
seeds per arm. **Bar to proceed**: the best of A1–A3 beats A0's test
log-loss on both FRA and SOS by more than the arms' seed spread. Failing
that, step 2 starts on the additive table, and the encoder question is
closed for decklist data at this size.

*Play gate, only if the read passes*: the rated builder's best-of-16 pick,
then polished under the learned value with at most three swaps (the
distance the training decks sit from a builder deck — the round-15 trust
region), against the current rated builder with its rating polish
(`fra_card_eval --ab` shape, 2,000 pools × 8 pairs, seeds 43 / 97, FRA and
SOS). Bar: pooled ≥ +1 and both seeds > 50.

**Step 1 result (2026-11-05): context pays on both sets; the play gate
passes on SOS and fails on FRA; the pretrained encoder buys nothing.**

Held-out test nats per game (three seeds at each arm's val-chosen λ; spread
in brackets; `.ladder/deckval/{fra,sos}/runs.jsonl`):

| arm | FRA | vs A0 | SOS | vs A0 |
|---|---|---|---|---|
| A0 additive | 0.65721 [0] | — | 0.66014 [0] | — |
| A0f + deck-feature MLP (diag.) | 0.65450 [.0011] | −0.0027 | 0.65601 [.0007] | −0.0041 |
| A1 frozen play-net encoder | 0.65317 [.0004] | −0.0040 | 0.65375 [.0001] | −0.0064 |
| A2 fine-tuned | 0.65246 [.0002] | **−0.0048** | 0.65354 [.0002] | −0.0066 |
| A3 fresh | 0.65255 [.0009] | −0.0047 | 0.65333 [.0004] | **−0.0068** |
| A4 frozen, no context | 0.65721 [0] | 0.0000 | 0.66016 [0] | 0.0000 |

* **The bar passes**: the best context arm beats the table by 5–15× the
  seed spread on both sets (pairwise accuracy on decisive test matches
  65.5 → 66.8 % FRA, 64.3 → 66.3 % SOS). A0 is converged (train = val;
  lower learning rates read the same), so the gap is not a weak baseline.
  Test-sample noise was not measured beyond the registered seed spread.
* **The gain is all context.** A4 — the play net's encoder with no context —
  reproduces A0 exactly: per card, the encoder adds nothing a per-name
  scalar does not. About half the gain is deck shape (A0f's MLP over curve,
  lands, creatures, pips); the card × deck interaction is the rest.
* **The encoder question closes against the user's idea, at this data
  size:** frozen, fine-tuned and fresh are within 0.0007 of each other, and
  fresh is best on SOS. With ~270 cards and 16,000 decks a name embedding
  learns itself; the play net's knowledge would have to show on cards the
  data never built, which this split does not test.

**Play gate** (the val-best arm per set exported — FRA A2 λ 100, SOS A3 λ
100, engine parity checked on export; rated best-of-16 pick unpolished,
then ≤ 3 best-improvement swaps under the value, against the rated builder
with its own polish; 2,000 pools × 8 pairs; `.ladder/deckval/gate_*.txt`):

| set | seed 43 | seed 97 | pooled | bar |
|---|---|---|---|---|
| FRA (`fra-fixes`) | 49.45 [49.01, 49.89] | 49.66 [49.22, 50.09] | −0.45 | **fails** |
| SOS (`dflt`) | 51.82 [51.46, 52.18] | 51.91 [51.55, 52.27] | **+1.87** | **passes** |

The arm replaces the rating polish rather than adding to it, and the two
sets' rating polishes are not the same size: +2.65 on FRA, +0.78 on SOS
(2026-10-29). Against SOS's weak polish the learned one wins by ~1.9; against
FRA's strong one it gives back ~0.5. Not read: the learned polish *after* the
rating polish (the obvious next cell), and a larger swap budget. Nothing is
adopted — the SOS opponent builder is a default change and the user's call.

**Step 1b, pre-registered (2026-11-05): the learned polish *after* the
rating polish.** Same cells and bar as the step-1 gate (2,000 pools × 8
pairs, seeds 43 / 97, FRA `fra-fixes` / SOS `dflt`; pooled ≥ +1 and both
seeds > 50), but the arm keeps the rated builder's own polish and adds ≤ 3
learned swaps on top (`--trial deckvalue-after`), so it can only differ
from the control where the value disagrees with the polished deck.

**Step 2, pre-registered (2026-11-05): the add-one-card builder, by
imitation.** A policy that builds a deck's spells one pool card at a time,
then hands the spells to the rated builder's own land step
(`recommend::lands_for_spells`: the spells' colours, on-colour duals from
the pool, basics split by pips).

*Model* (`deck_policy_train`, exported to `crabomination::deck_policy`):
each card a fresh name embedding ⊕ its 59 hand-object features through one
layer (step 1: the pretrained encoder bought nothing); the state is the
pool's mean card vector ⊕ the partial deck's ⊕ its 16 `encode_deck`
features and its size; each available pool card scored from its vector,
the state, its copies in the deck and its copies left; one "stop" score
from the state. Stop is masked below 20 spells and forced at 25 (the
rated builder plays 22–24).

*Teacher*: the rated builder as it builds the bot's opponent decks today
(`rated_sealed_build`, best of 16, polished), on 40,000 training pools per
set (FRA and SOS boosters, seeds disjoint from the gate's), 5 % held out.
Its deck is a set, so each training state is a random-order prefix of the
target spells, and the loss counts any remaining target card (or stop,
when complete) as correct.

*Offline read* (held-out pools): next-step accuracy (the argmax is a card
still in the target, or stop when complete) and the greedy build's spell
overlap with the teacher's.

*Gates* (FRA `fra-fixes`, SOS `dflt`, 2,000 pools × 8 pairs, seeds 43 / 97,
against the rated builder):

* **G2a — greedy policy alone.** A pipeline check, not an adoption
  candidate: it works if pooled ≥ 48.5 (within 1.5 of its teacher).
* **G2b — policy proposes, value chooses.** 16 sampled builds (temperature
  1) plus the greedy one, the step-1 value (FRA A2, SOS A3) picks.
  Adoption-candidate bar: pooled ≥ +1 and both seeds > 50.

**Step 1b result: no change — the learned value overrides the polish
either way.** FRA 49.79 [49.38, 50.20] / 49.57 [49.18, 49.97] (fails), SOS
51.78 [51.45, 52.12] / 52.04 [51.72, 52.37] (passes, pooled +1.91) — within
0.3 of step 1's cells on every one: given three swaps, the value reaches
its own deck from the polished pick as from the unpolished one. The FRA
deficit is the value's, not the missing polish's.

**Step 2 result (2026-11-05): the add-one-card builder works on SOS and
falls short on FRA; the miss is colour choice, and it compounds.**
Trained on 76,000 teacher decks (both sets; 80,000 rated builds in 2 s),
30,000 steps, best held-out loss 0.0196 at 25,000; engine parity 1.3e-5.

| read | FRA | SOS |
|---|---|---|
| held-out next-step accuracy | 99.2 % (both sets) | |
| greedy spell overlap with the teacher | 0.680 | 0.777 |
| overlap < 0.5 / 0.5–0.8 / 0.8–0.95 / ≥ 0.95 (of 2,000) | 237 / 1079 / 342 / 342 | 233 / 534 / 200 / 1033 |
| plays the teacher's colours (≥ 3 pips each) | 0.322 | 0.617 |
| spells vs the teacher | −0.47 | −0.43 |
| **G2a** greedy vs rated (43 / 97) | 46.02 / 46.07 — **fails** the 48.5 bar | 50.45 / 50.12 — passes |
| **G2b** policy + value vs rated (43 / 97) | 48.17 / 48.31 — **fails** | 51.34 / 51.39 — **passes** (pooled +1.37) |

* 99 % per-step and 68 % per-deck is compounding error: training states
  are prefixes of the *teacher's* deck, so the first pick off its colours
  puts the policy where it never trained. On FRA two builds in three end
  in other colours — a different second colour or a third — and build a
  coherent deck there, which is why the decks lose 4 points rather than 20.
* On SOS the greedy policy already ties its teacher, and with the value
  choosing among 17 builds it beats it — though by less than step 1's
  value polish (+1.87), so it adds no adoption candidate beyond that one.
* The land step is exact against the teacher's *unpolished* builds (100 %,
  both sets): the 47 % / 74 % agreement on the final decks is the
  teacher's polish swapping spells after its lands were built — the policy's
  decks get lands built for the spells they play.

Next for this line (not run): train on the policy's own states (DAgger —
roll the policy, label each state with the teacher's cards it has not
taken), which is the standard fix for exactly this failure, then re-gate
G2a / G2b on FRA.

**Step 2b, pre-registered (2026-11-05): DAgger.** Same model, teacher and
pools as step 2. After 5,000 steps on teacher prefixes, every 5,000 steps
the current policy builds each of 20,000 training pools twice (greedy and
at temperature 1), and every state it passes through is labelled with the
teacher's cards it has not taken (or stop, once it holds as many spells as
the teacher); batches are half teacher prefixes, half the aggregated
policy states. 30,000 steps in all. The checkpoint is chosen by greedy
whole-deck overlap on 500 held-out pools per set (not by per-step loss on
the teacher's path — the metric that hid step 2's compounding). Gates as
step 2 (G2a pipeline ≥ 48.5; G2b pooled ≥ +1 and both seeds > 50), FRA the
registered read, SOS re-run alongside as a regression check.

**Step 2b result (2026-11-05): DAgger fixes most of the compounding; FRA
now passes the pipeline bar, barely, and is still below its teacher.**
Five rounds of ~990 k policy states each (4.95 M aggregated); the checkpoint
by held-out greedy overlap is step 26,000 (0.859 over 1,000 pools).

| read | FRA step 2 → 2b | SOS step 2 → 2b |
|---|---|---|
| greedy spell overlap with the teacher | 0.680 → **0.832** | 0.777 → **0.888** |
| overlap < 0.5 / 0.5–0.8 / 0.8–0.95 / ≥ 0.95 | 237/1079/342/342 → 28/632/608/732 | 233/534/200/1033 → 59/350/268/1323 |
| plays the teacher's colours | 0.322 → **0.581** | 0.617 → **0.762** |
| spells vs the teacher | −0.47 → +0.05 | −0.43 → +0.06 |
| **G2a** greedy vs rated (43 / 97) | 46.02 / 46.07 → **48.32 / 48.86** (pooled 48.59, passes 48.5) | 50.45 / 50.12 → 50.11 / 49.72 |
| **G2b** policy + value (43 / 97) | 48.17 / 48.31 → 48.33 / 48.52 (**fails**) | 51.34 / 51.39 → 51.19 / 51.48 (passes, +1.33) |

* The registered read: FRA G2a moved +2.5 points and now clears the 48.5
  pipeline bar by 0.09 — a working builder, 1.4 below the deck it imitates.
  G2b still fails on FRA: the step-1 FRA value, which already failed its
  own gate, picks no better than the greedy build.
* SOS holds its step-2 standing (G2a level, G2b +1.33): no regression.
* What is left on FRA is still colour: 42 % of greedy builds play other
  colours than the teacher. Imitation can at most tie the teacher; beating
  it is step 3's job — expert iteration with played games as the judge.

**Adopted (2026-11-05, the user's call): SOS sealed opponents get the
learned polish.** `selfplay::sealed_opponent_build` — the client's Sealed
opponent, `CRAB_SEALED_BUILDER=client` fields, `bot_puzzles` — now gives an
SOS pool (`card_ratings::sos_pool`) the rated build plus ≤ 3 swaps under
the step-1 SOS value (`SOS_VALUE_POLISH`, the gated step-1b arm: 51.78 /
52.04). The export is compiled in (`nets/deck-value-sos.json`,
`include_str!`), as the rating tables are. FRA pools keep the rated build;
the default ladder fields do not use this builder. One fix on the way:
`DeckValue::value` summed over a `HashMap`, so its rounding — and the
polish's choice between equal swaps — varied between two calls on one
deck; it sums in card order now (the gate's decks differ from today's only
in which slot an equal swap took).

**Step 3, pre-registered (2026-11-05): expert iteration, games as the
judge.** `deck_policy_train --dagger --expert-iter 3`: the step-2b recipe,
its best checkpoint restored, then three generations. Each generation:
12,000 FRA and 3,000 SOS training pools; on each, the policy's greedy build
and seven sampled ones (temperature 1 ×4, 1.5 ×2, 2 ×2), deduplicated, race
the pool's current best deck (the rated build until replaced) — 4 pairs
each, then 16 fresh pairs for the top two under the gate's pilot
(`fra-fixes` FRA, `dflt` SOS) — and the confirmed leader replaces it at
≥ 55 %. Then 10,000 steps at 0.3x the learning rate: half prefixes of the
current best decks (half of those from replaced pools), half policy states
rolled twice per generation and labelled by the current best. Each
generation reads greedy vs rated in games on 1,000 held-out training pools
per set (4 pairs; not the gate seeds). The generation with the best FRA read
goes to the gates as step 2: **G3a** greedy vs rated, both seeds > 50 and
pooled ≥ 50.5 on FRA to count as beating the teacher; G2b's policy + value
re-run alongside; SOS as a regression check. Stop rule: if the FRA read is
flat (< +0.5) for two generations, the loop is done.

**Step 3 result (2026-11-06): flat — the loop trained mostly on noise; not
adopted.** Held-out play read (greedy vs rated, 1,000 pools x 4 pairs):
FRA 49.35 → 49.37 → 49.41 → 49.57, SOS 49.09 → 49.91 → 49.65 → 49.38 over
generations 0–3 — the stop rule's flat case. The replacement rate never
fell (FRA 36.4 / 36.6 / 37.5 %, confirmed share 60.6 each time): a 16-pair
confirmation has a ~9-point SD, so an equal deck clears 55 % about a
quarter of the time and the better of two about 40 % — most "improvements"
were ties that drew well. Gates on generation 3: **G3a** FRA 48.89 / 49.46
(pooled 49.18, bar 50.5: fails; +0.6 over step 2b), SOS 49.42 / 49.49;
policy + value FRA 49.07 / 48.98 (fails), SOS 50.90 / 50.85 (pooled +0.88,
fails the +1 bar). A redo needs a confirmation that an equal deck passes
rarely: ≥ 64 pairs, or a second independent confirmation.

**The user's FRA pool as a case study (2026-11-06,
`fra_card_eval --analyze`, `.ladder/userpool/`).** `fra_sealed.txt` has a
typo (`Extended Absencem`), so October's builds saw 81 cards; the corrected
copy has Extended Absence ({3}{B}) back, and the rated builder's seed-0x5EA1
pick turns W/B. Gauntlet: one field of 600 rated FRA decks x 8 pairs,
`fra-fixes`, seed 43:

| deck | colours | share | vs rated |
|---|---|---|---|
| user's W/G list (`fra_sealed_deck.txt`) | WG | **53.96 ± 1.15** | +1.12 ± 1.19 |
| rated + FRA value polish | WB | 53.71 ± 1.07 | +0.87 ± 0.76 |
| rated (best of 16, seed 0x5EA1) | WB | 52.84 ± 1.11 | — |
| rated, seeds 1–4 | WG / WG / WUG / WG | 51.68 / 53.58 / 51.10 / 52.55 | −1.7 … +0.7 |
| policy gen 0 greedy | WG | 51.86 ± 1.14 | −0.98 ± 1.20 |
| policy gen 3 greedy (= gen 3 + value) | **WG + 2 black** | 49.33 ± 1.16 | **−3.51 ± 1.27** |
| policy gen 0 + value | **WG + 2 black** | 47.15 ± 1.06 | **−5.69 ± 1.19** |
| user's W/R list | WRG | 47.34 ± 1.06 | −5.50 ± 1.22 |

What it shows about the deck net:
1. **The builder splashes on one source.** Both bad builder decks are the
   W/G deck plus Extended Absence and Break Under Pressure ({2}{B}) over
   9 Plains / 5 Forest / 1 Swamp / Vigorbloom Annex. The policy picks
   spells blind to sources, and the land step allots basics by pips, so a
   two-card splash gets one Swamp. The step-1 value rates the splash deck
   *higher* (2.218 vs 2.152) — it does not see castability either — and
   step 3 made it worse: WBG went from 26 % of sampled builds (gen 0) to
   42.5 % (gen 3), and gen 3's greedy deck splashes. The rated builder
   only splashes through its explicit "X/Y + z" shapes, which fix for it.
2. **Race noise** (above) is what the splash rode in on.
3. **The teacher is noisy on this pool.** Five seeds of the rated builder
   give W/B or W/G at 51.1–53.6, so imitation copies a choice that is
   itself a coin flip between near-equal decks.
4. **Pick order is certainty, not strength.** The first pick is Keeper of
   the Quiet Hour (colourless 3/2, rated 1.25) at 0.53 in gen 0 and 0.91
   in gen 3, ahead of Guiding Hydra (6.49): any card the expert will end up
   playing counts as right at every step, so the sure colourless playable
   goes first. Harmless to the deck; it means colour is settled by a
   near-deterministic chain later, which is why sampling explores little.
5. **The stop is a count.** Stop is < 3 % at 21–23 spells and 99–100 %
   at 24, and it sets the land count (16) the rated builder chose from its
   curve (17 on the original pool).
6. The user's own ordering holds: W/G ≫ W/R (+6.6 here; +9.9 against
   October's field).

**Step 3b, pre-registered (2026-11-06): the two fixes the user pool
pointed at.**
1. *Splash rule* (`DeckPolicy::build`, ML_NOTES case study item 1): the two
   colours with the most pips are main; off-colour cards stay only as one
   splash colour, ≤ 3 cards of one off pip each (the rated builder's
   `splash_cards` rule), and then get ≥ 3 sources
   (`recommend::ensure_sources`); otherwise they are dropped and the policy
   keeps choosing among main-colour and colourless cards. Gate on the step-2b
   policy, `fra_card_eval --trial policy-castable` (rule vs no rule, 2,000
   pools x 8, seeds 43 / 97), both sets: kept if FRA pools > 50 and neither
   set's pooled interval sits below 50; G2a re-read with it.
2. *A final confirmation* (`--final-pairs 96 --final-accept 56`): a race
   leader that clears the 16-pair stage must also win ≥ 56 % over 96 fresh
   pairs (SD ≈ 3.6, so a tie passes ≈ 5 % of the time there and ≈ 2 %
   overall). The finalists' mean final share is logged: the measure of what
   the old two stages passed. A smoke (22 finalists) averaged 48.5.
Then step 3 again from the step-2b recipe (raw weights saved this time,
`*_gen0.safetensors`), 3 generations of 8,000 FRA / 2,000 SOS pools, the
splash rule in every candidate build; gates and bar as step 3.

**Step 3b part 1 result: the splash rule passes, kept.** Rule vs no rule
on the step-2b policy: FRA **50.27 [50.08, 50.46] / 50.22 [50.03, 50.41]**,
SOS 49.90 [49.69, 50.12] / 49.96 [49.76, 50.15]. 81 % of decks are
identical (the rule only touches builds that splash), so on the FRA builds
it changes it is worth about +1.3. G2a with it: FRA 48.73 / 49.16 (was
48.32 / 48.86), SOS 50.15 / 49.84.

**Step 3b part 2 result (2026-11-06): the loop now learns, but slowly; FRA
G3a fails its bar again; not adopted.** The 96-pair final did what it was
for: replacement fell from 36–37 % of FRA pools to 6.8–7.0 % (SOS 9–11 %),
and the finalists' mean final share is 51.0–51.1 FRA / 51.8–52.3 SOS
(the smoke's 48.5 was the old stages passing noise). Held-out play read
(greedy vs rated, 1,000 pools x 4 pairs, ±1.0):

| gen | 0 | 1 | 2 | 3 |
|---|---|---|---|---|
| FRA | 48.73 | 49.56 | 49.97 | **50.40** |
| SOS | 48.90 | 49.80 | 50.06 | 49.25 |

Gates on generation 3 (chosen by that FRA read, so its 50.40 is the
winner's pick; the gate seeds are fresh):

| cell (43 / 97) | FRA | SOS |
|---|---|---|
| **G3a** greedy vs rated | 49.53 / 49.45 (pooled 49.49; bar 50.5: **fails**) | 49.10 / 49.53 (pooled 49.32) |
| step-2b policy + splash rule, same read (part 1) | 48.73 / 49.16 (48.95) | 50.15 / 49.84 (50.00) |
| policy + value vs rated | 49.59 / 49.96 (49.78, fails) | 51.34 / 50.75 (+1.05) |

* FRA gained +0.54 over the step-2b policy; the first step 3 gained +0.6
  with noise labels and a splash, so this is a cleaner gain of the same
  size, not a bigger one. SOS gave back 0.7 on the greedy read.
* Why it is slow: 93 % of the pools' labels are still the rated build, so
  the policy is pulled back to its teacher (overlap 0.837 FRA / 0.877 SOS,
  unchanged from step 2b). Each generation replaces only ~550 FRA pools
  (7 %) with decks that won ≥ 56 % over 96 pairs; a label change that
  small fits the read's slope of ~+0.4 a generation.
* SOS policy + value (51.05) does not beat the adopted SOS polish (rated +
  value, 51.78 / 52.04), so there is no new candidate on either set.
* The user's pool, re-built by generation 3 with the splash rule
  (`.ladder/userpool/gen3b/`, same gauntlet as the case study): greedy is
  W/G again, 51.50 (−1.34 vs rated; was WG+B at −3.51); policy + value is a
  legal W/G + black splash with 3 Swamps, 53.59 (+0.75; was −5.69 on one
  Swamp); the user's list stays best at 53.96.

Where the line stands: imitation plus game-judged relabels gets a learned
builder to within ~0.5 of the rated builder on FRA and to parity on SOS.
More generations would continue at ~+0.4 each at ~40 min of racing each.
Racing more candidates per pool would find more improvements, and those
improvements could be the training target directly.

**Step 3c, pre-registered (2026-11-06, the user's pick of "race more
candidates per pool"): colour-pair candidates.** Part 2's loop replaced
7 % of FRA pools a generation, and the candidates explore little: the
policy's samples share its colours (case study item 4), while the rated
builder's own seeds on the user's pool differ mostly by colour pair. So
each race adds the policy's greedy build held to each of the ten colour
pairs (`DeckPolicy::build_in`; no splash; skipped when the pair cannot
reach 20 spells) to the eight builds part 2 raced, and the top **three**
screen leaders (was two) go to the 16-pair stage; the 96-pair ≥ 56 final
is unchanged. Everything else is part 2's run: the same start (part 2's
`ei_gen0.safetensors`, `--init-vars`), pools, seeds and 3 generations, so
the comparison is the candidates alone. Logged: replacement rate, the
finalists' mean final share, and how many replacements were pair builds.
Reads: the replacement rate should rise well above 7 % (the lever this
step pulls); the gates and bar are step 3's (G3a FRA pooled ≥ 50.5, both
seeds > 50; policy + value alongside; SOS as a regression check), on the
generation with the best held-out FRA read, compared with part 2's
49.53 / 49.45.
Smoke (250 pools, 1 generation): generation 0 reads match part 2 exactly
(48.73 / 48.90, so the start reproduces), and pair builds were 4 of 23
replacements. A generation costs ~2.8x part 2's (~110 min). Not the same
run in every bit: the optimizer state starts fresh, and the race pools are
drawn after a different number of draws.

**Step 3c result (2026-11-07): more replacements, no better builder; FRA
G3a fails; not adopted.** The colour-pair candidates did what they were
for, by less than hoped: FRA replacements 9.3 / 8.5 / 9.7 % a generation
(part 2: 6.8–7.0), SOS 14.2 / 15.2 / 15.2 % (9–11); pair builds were 24–30 %
of FRA replacements and a third of SOS's; finalists' mean final share as
part 2 (FRA 51.0–51.3, SOS 52.5–52.7). Held-out read FRA 48.73 → 49.19 →
49.18 → 50.42, SOS 48.90 → 49.73 → 49.90 → 49.49.

| cell (43 / 97), generation 3 | FRA | SOS |
|---|---|---|
| **G3a** greedy vs rated | 49.30 / 49.59 (pooled 49.45; bar 50.5: **fails**) | 49.88 / 50.17 (50.02) |
| part 2's generation 3, same read | 49.53 / 49.45 (49.49) | 49.10 / 49.53 (49.32) |
| policy + value vs rated | 49.84 / 49.87 (49.85, fails) | 51.61 / 51.51 (+1.56) |

* FRA is unchanged from part 2 (−0.04). SOS greedy is +0.7, back to
  step 2b's parity. SOS policy + value (51.56) is still below the adopted
  SOS polish (51.78 / 52.04), so there is no new candidate.
* 35 % more relabelled pools moved nothing on FRA: the held-out overlap with
  the teacher stays 0.85–0.86, so the policy still mostly copies the rated
  build. The limit is no longer how many winners the race finds.
* Both runs' generation 3 read 50.4 on the held-out pools and 49.5 at the
  gates. Picking the best of four noisy reads (±1.0) overstates by ~0.9.

**Where the deck-building line stops.** Imitation, DAgger, the splash rule
and two rounds of game-judged expert iteration give a learned builder
~0.5 below the rated builder on FRA and level with it on SOS. Neither more
generations (~+0.4 each, part 2) nor more candidates (step 3c) reaches the
50.5 bar. The production builders stay as they are: rated on FRA, rated +
the step-1b value polish on SOS.

**Step 4, pre-registered (2026-11-07, the user's question "are you sure we
don't just need a larger model?"): capacity was never tested.** The policy
is small: a 32-wide learned embedding joined to 59 hand features, encoded
to 64, and everything after (pool and deck means, state, scoring) 64 wide.
The user's guess is that 32 is far too small; since the encoder squeezes
any embedding to the hidden width, the sweep scales both together.
1. *Fit read* (`fit_read`): one generation of step 3c's run (same start,
   width 64), logging on up to 1,000 relabelled train pools the greedy
   build's overlap with their new best deck and with the teacher's, before
   and after the generation's training. If it stays near the teacher's,
   the policy does not absorb its own labels (capacity or training budget);
   if it moves to the new best, the labels are learned and the held-out
   flatness is generalisation. The labels are saved (`--dump-best`,
   `.ladder/deck4/best_gen1.tsv`) for reuse without racing.
2. *Size sweep* on the step-2b recipe (imitation + DAgger, 30,000 steps,
   lr 1e-3): embedding = hidden = **1024**, then **256** (the stop head
   half the hidden width). Read: held-out greedy overlap and same-colour
   rate against step 2b's 0.832 / 0.581 FRA, 0.888 / 0.762 SOS, and G2a
   (greedy vs rated, 2,000 pools x 8, seeds 43 / 97) against step 2b's
   with the splash rule, FRA 48.73 / 49.16, SOS 50.15 / 49.84. Bigger is
   "better" on FRA if pooled G2a gains ≥ +0.5 (the size of step 3's whole
   gain) with both seeds up.
3. *Training budget for the relabelled pools* (longer generations, full
   learning rate, heavier weight on relabelled pools), on the saved labels,
   at the best size: run if 1 shows the labels are not absorbed or 2 finds
   a size that helps.
To make 1024 affordable, `cand1` is split by its input blocks in the
trainer and the engine (`DeckPolicy::step` caches each card's block;
exact, test `the_split_candidate_layer_matches_the_full_product`): the
full product per candidate costs `K` (~80) times more. Probe: 0.21 s a
step at 256, 0.87 s at 1024 (7+ hours for 30,000 steps); at step 500 the
held-out loss is 0.337 (64), 0.191 (256), 0.133 (1024), greedy overlap
0.628 / 0.633 / 0.601.

**Step 4 part 1 result (2026-11-07): the policy does not absorb its own
labels.** One generation of step 3c's run (race identical to 3c's gen 1:
748 FRA / 285 SOS replacements, 1,033 relabelled train pools, saved to
`.ladder/deck4/best_gen1.tsv`). On those pools the greedy build's overlap
with the new best deck went **0.7852 → 0.7857** over the generation's
training, and with the teacher's 0.7727 → 0.7667: no movement, although a
quarter of each batch's prefixes came from them (~600 states per
relabelled pool over 10,000 steps). The winners differ from the teacher's
deck by a few cards, and the width-64 policy does not separate those pools
from the many similar ones where the teacher's deck stands. Capacity or
training budget is the bottleneck, so parts 2 and 3 run (part 2 started
03:50).

**Step 4 part 2, width 1024 (2026-11-07): no better at imitation.**
Embedding = hidden = 1024, the step-2b recipe (0.76 s a step, 6.3 h);
checkpoint at step 28,000 (held-out overlap 0.8648, width 64's best
0.8594).

| read | width 64 (step 2b) | width 1024 |
|---|---|---|
| FRA held-out overlap / same colours | 0.832 / 0.581 | 0.843 / 0.613 |
| SOS held-out overlap / same colours | 0.888 / 0.762 | 0.892 / 0.784 |
| **G2a** FRA (43 / 97), with the splash rule | 48.73 / 49.16 (48.95) | 49.06 / 49.12 (**49.09**, +0.14) |
| **G2a** SOS | 50.15 / 49.84 (50.00) | 49.07 / 49.58 (49.33, −0.67) |

FRA +0.14 is under the +0.5 bar; SOS loses 0.7. Imitation is already at
99 % a step at width 64, so 16x the width has little left to fit there.
Width 256 is running. Part 3 (queued, `.ladder/deck4b/`) asks the
question part 1 raised: on the saved labels, one generation from the
width-1024 export at part 1's budget (capacity alone), and one at width
64 with 3x the steps, full learning rate and half of each batch from the
relabelled pools (budget alone); fit read and G2a for each. New trainer
options: `--init-json` (start from an export, exactly), `--gen-lr`,
`--relabel-share`; non-iteration runs now save their weights.

**Step 4 part 2, width 256: meets the bar, just.** Same recipe (0.13 s a
step); checkpoint at step 28,000 (overlap 0.8643). Held-out overlap /
same colours FRA 0.849 / 0.622, SOS 0.890 / 0.788. **G2a** FRA 49.29 /
49.61 (pooled **49.45**, +0.50 over width 64, both seeds up: the bar,
exactly); SOS 49.96 / 50.66 (50.31, +0.31). Width 256 beats both 64 and
1024. The likely reason 1024 falls short is the recipe: the same
learning rate and 30,000 steps for 16x the parameters. Still under the
rated builder (49.45 < 50), so not a candidate. Part 3 adds width 256 at
part 1's budget (`run256.sh`, queued after the other two).

**Step 4 part 3 result (2026-11-07): the labels can be learned. Width and
budget both do it, and one generation on them gives the best learned
builder so far, still under the rated builder.** One generation on the
saved labels (1,033 relabelled train pools), no new races:

| run | fit: overlap with the winner / with the teacher | G2a FRA (43 / 97, pooled) | G2a SOS (pooled) |
|---|---|---|---|
| width 64, part 1's budget (part 1) | 0.785 → 0.786 / 0.773 → 0.767 | (48.87 play read) | — |
| width 64, 3x steps, lr 1.0, half the batch relabelled | 0.785 → 0.801 / 0.773 → 0.735 | 49.21 / 49.21 (49.21; start 48.95) | 50.02 / 50.46 (50.24; start 50.00) |
| width 256, part 1's budget | 0.771 → 0.786 / 0.767 → 0.760 | 49.50 / 49.84 (49.67; start 49.45) | 49.93 / 50.37 (50.15; start 50.31) |
| width 1024, part 1's budget | 0.757 → 0.790 / 0.778 → 0.748 | 49.61 / 49.96 (**49.79**; start 49.09) | 49.90 / 50.24 (50.07; start 49.33) |

* Part 1's null was the budget as much as the width: width 64 moves to
  its labels when trained harder, and the wider models move at the old
  budget. The fit moves are 1.5–3.3 points of overlap.
* The gate gain per generation is +0.2 to +0.7 on FRA. The largest is
  width 1024's, but its imitation start was undertrained, so part of that
  is training it more, not the labels.
* Best FRA so far: 49.79 (width 1024, one generation); step 3b's three
  generations at width 64 reached 49.49. All are under 50, so none is a
  candidate. G3a's bar (50.5) needs about +0.7 more.
Next if continued: expert iteration at width 256 or 1024 with part 3's
budget (gen-lr 1.0, relabel share 0.5), new races each generation.

**Step 5, pre-registered (2026-11-07): a same-pool value from race
outcomes, as the selector.** The user asked which experiment is highest
value; the case: the rated builder's edge on FRA is its judge (its polish
is worth +2.65 there, +0.78 on SOS); the step-1 value was trained on
matches between decks of *different* pools (absolute strength) and
failed on FRA (−0.45); the builder's question is which build of *this*
pool is better; and the race plays that comparison a million times a
generation and logs none of it.
1. *Collect* (`deck_policy_train --log-races`): one race generation with
   the width-256 label-trained policy (`cap256_gen1`), 8,000 FRA and 4,000
   SOS train pools, references the rated builds, 3c's candidates (8
   samples + colour pairs), every comparison at every stage written in
   `deck_value_train`'s format (`a` the candidate, `b` the reference).
2. *Train* (`deck_value_train`, split **by pool** via `deck_pool.tsv`:
   one pool in ten val, one in ten test): arms A0 (table), A3 (fresh
   encoder) and A2 (play-net encoder, tuned), λ grids as step 1, seed 1;
   export the best non-table arm by val NLL. The step-1 value is scored on
   the same test pairs (`--eval-json`) — the offline read of whether it
   ever answered the same-pool question.
3. *Gate* (`fra_card_eval --trial policy-value`, 2,000 pools × 8, seeds
   43 / 97): the width-256 policy plus the new value against the same
   policy plus the step-1 value. `DeckPolicy::build_valued` now also
   offers the ten colour-pair builds (step 3c's candidates), so the control
   is re-run rather than taken from step 4. Registered read: FRA, new
   value better if pooled ≥ +0.5 over the control with both seeds up.
   Adoption-relevant bar unchanged (G3a: pooled ≥ 50.5, both > 50). SOS
   alongside: the adopted polish reads 51.78 / 52.04, so a pooled read
   above ~52 would be a candidate to replace it (the user's call).

**Step 5 result (2026-11-07): the same-pool value is the selector FRA
needed — the first learned builder over the rated builder.** Unit
`crab-deck5`, everything under `.ladder/deck5/`; 3.5 h end to end
(collection 1.5 h, value grids 1.9 h, the eight gate cells 5 min).

*Collection.* 8,000 FRA pools gave 132,655 decks and 152,973 same-pool
comparisons (2.59 M games); 4,000 SOS pools 59,890 / 70,126 (1.26 M).
Candidates per pool 10–19 (median 17 FRA, 15 SOS). By matches the log is
81 % screens (8 games), 16 % confirmations (32), 3 % finals (192); by
games roughly a third each. Replacements 10.2 % FRA / 14.5 % SOS (225 /
188 of them colour-pair builds); the finalists' mean 96-pair share 51.42 /
52.59.

*What the labels contain.* At the screen the rated reference wins 59.2 %
of games on FRA (60.5 % SOS) against the policy's samples — the
temperature samples are mostly worse decks; at the confirmation 51.9 %,
in the final 48.6 % (the finalists are the pool's best and the selection
is real). Match accuracy is therefore the wrong offline metric: the
constant "the reference wins" scores 0.678 on the FRA test split's
decisive matches (0.694 SOS), above every model, because four matches in
five are 8-game screens that are individually near coin flips. Per-game
NLL weights the three stages about evenly and is the read.

*Offline, test split* (one pool in ten, both decks from it; FRA 15,496
matches / 267 k games, SOS 7,283 / 128 k; λ chosen on val):

| predictor | FRA NLL | acc | SOS NLL | acc |
|---|---|---|---|---|
| best constant | 0.6909 | 0.678 | 0.6904 | 0.694 |
| step-1 value (trained cross-pool) | 0.6801 | 0.609 | 0.6770 | 0.634 |
| A0 card table | 0.6773 | 0.617 | 0.6716 | 0.653 |
| A3 fresh encoder | 0.6759 | 0.624 | 0.6708 | 0.652 |
| A2 play-net encoder | 0.6758 | 0.623 | 0.6707 | 0.666 |

The step-1 value is *worse than a plain card table* at the same-pool
question on both sets: trained on cross-pool matches, it learned which
pool is stronger and never this. The new arms explain 0.015 nats/game of
the constant's 0.6909 on FRA against the old value's 0.011 — small
absolute numbers because the labels are mostly noise by construction.
Exported by val NLL: FRA A2 λ 100 (val 0.67579; A3 λ 10 is 0.67583, a
tie), SOS A3 λ 10 (0.67079; A2 λ 100 0.67081, a tie). The play-net
encoder again buys nothing measurable over a fresh one.

*Gates* (`--trial policy-value`, the `cap256_gen1` policy, candidates =
greedy + 16 samples + 10 colour-pair builds, 2,000 pools × 8 pairs, seeds
43 / 97, against the rated builder on the same pool; step 4's greedy read
of the same policy alongside):

| set | greedy (step 4) | step-1 value (control) | same-pool value |
|---|---|---|---|
| FRA | 49.50 / 49.84 (49.67) | 50.37 / 50.67 (50.52) | **51.41 / 51.84 (51.63)** |
| SOS | 49.93 / 50.37 (50.15) | 51.68 / 51.98 (51.83) | **52.78 / 52.75 (52.77)** |

FRA pool-level CIs: new [50.86, 51.96] / [51.30, 52.39]; control [49.82,
50.93] / [50.12, 51.21]. Registered read: new − control pooled **+1.11**,
both seeds up (+1.04, +1.17) — passes the +0.5 bar. Adoption bar G3a
(pooled ≥ 50.5, both > 50): **51.63, both above 50 — passes**; every
earlier learned FRA builder read 46.0–49.8. SOS: +0.94 over the control
(+1.10, +0.77); pooled 52.77 clears the ~52 named for replacing the
adopted polish (51.78 / 52.04). Each cell's half-width is 0.55, so the
seed-pooled difference has SE ≈ 0.28 and +1.11 is about 4 SE; the two
seeds agree to 0.13.

*Decomposition.* Choosing among the 27 candidates with the OLD value is
already worth +0.85 on FRA over greedy — step 3c's colour-pair candidates
pay once something picks among them — and the new value adds +1.11 on
top. It also copies the rated build's exact deck less often (28 / 56
identical of 2,000 against the control's 51 / 60).

*Caveats.* One value seed per arm (the A2/A3 tie says the arm does not
matter). The value was trained on comparisons between the rated build and
this policy's candidates — exactly the distribution the gate samples from —
so it is a selector for these candidates, not an absolute strength. The
FRA read sits inside the earlier headroom estimate (+1 to +1.5 over
rated): one generation of candidates may be close to spent, and more gain
needs better candidates (the loop) or more of them (cheap — the value is a
forward pass).

**Not adopted — the user's call.** Adoption means FRA sealed opponents
build with `DeckPolicy::build_valued` (the `cap256_gen1` policy, 4.2 MB,
plus `value_fra.json`, 0.26 MB) in place of the rated builder, and SOS
the same in place of `SOS_VALUE_POLISH` (precedent: df0ef815d compiled the
SOS value in). Proposed next, in order: (a) confirmation at fresh seeds and
the width-1024 policy under the same value (five minutes per eight cells);
(b) more samples per pool at the same value (the selector's gain is bounded
by its candidate set); (c) the loop at width 256 with the value screening
the race, so the budget goes to the top candidates; (d) the features-only
ablation of the value.

**Step 5 confirmation and adoption (2026-11-07).** Fresh seeds 11 / 29,
the same `--trial policy-value` cells, the new values under the width-256
and the width-1024 policy (unit `crab-deck5c`, 13 min for eight cells):

| set | policy | seed 11 | seed 29 | pooled |
|---|---|---|---|---|
| FRA | 256 | 51.61 [51.07, 52.15] | 51.03 [50.49, 51.57] | 51.32 |
| FRA | 1024 | 51.50 [50.96, 52.05] | 51.25 [50.72, 51.79] | 51.38 |
| SOS | 256 | 52.50 [51.95, 53.06] | 52.85 [52.30, 53.41] | 52.67 |
| SOS | 1024 | 52.80 [52.23, 53.36] | 52.77 [52.23, 53.32] | 52.78 |

Over four seeds the width-256 builder reads **FRA 51.47** (51.41 / 51.84 /
51.61 / 51.03, every interval above 50) and **SOS 52.72**. The width-1024
policy under the same value is equal (+0.06 / +0.11): the selector is the
lever, not the policy's width, so 256 stays.

**ADOPTED (the user's call, 2026-11-07).** `sealed_opponent_build` builds a
rated pool the policy covers with `DeckPolicy::build_valued` — the greedy
build, 16 temperature-1 samples and the ten colour-pair builds, the set's
same-pool value choosing — compiled in from `nets/deck-policy.json`
(step 4's `cap256_gen1`, 4.2 MB) and `nets/deck-value-fra.json` /
`nets/deck-value-sos.json` (A2 λ 100 / A3 λ 10). It replaces the rated
build on FRA and the step-1b polish on SOS (`SOS_VALUE_POLISH` retired;
the SOS value file is now the step-5 one). A colour-restricted request
(the client's opponent-colour handicap) keeps the rated build in those
colours, and a pool with a card the policy never saw keeps the rated
build; `LEARNED_SEALED_BUILDER` is the switch. The A/B harness's rated
control is `rated_sealed_build` directly, so every gate "against rated"
measures what it did. Test
`the_sealed_opponent_is_the_gated_policy_and_value_build` pins the
production deck to the gated arm. The ladder's `CRAB_SEALED_BUILDER=client`
now gives this build; default fields are unchanged.

**Step 6, pre-registered (2026-11-07): the loop with the value as the
screen.** The race's cheapest and noisiest stage — four pairs per
candidate, 81 % of step 5's comparisons and 38 % of its games, the
reference winning 59 % of those games — is replaced by the adopted
same-pool value: every candidate is scored, the top 3 by value go to the
16-pair confirmation (≥ 55), the winner to the 96-pair final (≥ 56), as
before. The games saved buy candidates, which the value scores for free:
24 samples (12 at temperature 1, 6 at 1.5, 6 at 2) plus the greedy build
and the ten colour-pair builds, up to 35 a pool (was 18).
*Hypothesis:* the value picks a better top 3 than eight games do — read:
the confirmed candidates' mean 16-pair share, **48.1 %** for the 4-pair
screen in step 5's logs — so more replacements are real, and a policy
trained on them proposes better candidates for the same selector: the
adopted builder's gain compounds through the loop.
*Run* (unit `crab-deck6`, `.ladder/deck6/`): `deck_policy_train
--init-json cap256_gen1 --load-best .ladder/deck4/best_gen1.tsv
--expert-iter 3 --race-fra 8000 --race-sos 4000 --race-samples 24
--race-value-fra nets/deck-value-fra.json --race-value-sos
nets/deck-value-sos.json --value-top 3 --pair-cands --confirm-top 3
--final-pairs 96 --final-accept 56 --gen-steps 10000 --gen-lr 1.0
--relabel-share 0.5 --log-races --dump-best`; width 256 from the export;
each generation saved as `loop_gen{g}.json`.
*Gate:* `--trial policy-value` under the adopted values, seeds 43 / 97,
against the rated builder — the adopted builder's own cells (FRA 51.41 /
51.84, SOS 52.78 / 52.75). Primary read: **gen 3's policy, FRA pooled
≥ +0.5 over the adopted builder (≥ 52.13) with both seeds above its
same-seed read.** Gens 1 and 2 are gated too, as secondary reads (reported,
not the bar). Replacing `nets/deck-policy.json` would be the user's call.
Recorded per generation: replacement rate, finalists' mean final share,
the confirmed candidates' mean share (the value screen against 48.1), the
fit read, and the race logs with `values.tsv` — step 6b would retrain the
value on them if the policy's candidate distribution moves.

**Step 6 result (2026-11-08): the loop is flat under the value screen too.
Not adopted.** Unit `crab-deck6`, outputs in `.ladder/deck6/` (`loop.txt`,
`loop_gen{1,2,3}.json`, `races/gen{1,2,3}/{fra,sos}/` with `values.tsv`,
twelve gate cells `g{1,2,3}_{fra,sos}_{43,97}.txt`, and
`race_read.py` / `race_read_gen{1,2,3}.txt`, the race-log reads below).
*Gate* (`--trial policy-value` under the adopted values, 2000 pools × 8
pairs, cell half-width ≈ 0.55, seed-pooled difference SE ≈ 0.28):

| policy | FRA 43 | FRA 97 | pooled | SOS 43 | SOS 97 | pooled |
|---|---|---|---|---|---|---|
| adopted (step 5, gen 0) | 51.41 | 51.84 | 51.63 | 52.78 | 52.75 | 52.77 |
| gen 1 | 51.68 | 51.58 | 51.63 | 52.64 | 52.82 | 52.73 |
| gen 2 | 51.65 | 51.89 | 51.77 | 52.45 | 52.45 | 52.45 |
| gen 3 (primary) | 51.53 | 51.33 | **51.43** | 52.91 | 53.06 | 52.99 |

The bar was FRA gen 3 pooled ≥ 52.13 with both seeds above the adopted
same-seed read: gen 3 is −0.20 ± 0.28 against the adopted builder, seed 97
below its read. Gens 1 and 2 are 0.00 and +0.14. SOS spans 52.45..52.99
around the adopted 52.77. Every cell is inside one SE of the step-5
builder: three generations of value-screened expert iteration did not move
what the selector hands back.
*The screen half of the hypothesis held.* The value's top 3 averaged
**51.05 / 50.66 / 50.73** at 16 pairs on FRA across gens 1–3 (SOS 52.00 /
51.88 / 51.72) against 48.1 for the 8-game screen's survivors in step 5's
logs; replacement rates **14.9 / 13.8 / 13.2 %** FRA and **21.6 / 21.1 /
19.2 %** SOS (9 % / 15 % in 3c under the same 96-pair ≥ 56 final), the
replacements' final share 64.2–64.5 FRA, 65.2–65.8 SOS. The race logs
(`race_read.py`) show the value is informative inside its own top 3 and
honest about it: rank 1 / 2 / 3 by value averaged 51.65 / 51.00 / 50.50 at
16 pairs in gen 1 (51.18 / 50.68 / 50.33 in gen 3) and reached the 96-pair
final 2124 / 1677 / 1318 times (2040 / 1607 / 1380); the Bradley-Terry
prediction from the candidate−reference margin is within 1 point of the
actual 16-pair share at margin 0 (50.7 vs 49.9) and 2–4 points high at
+0.5 (61.1 vs 58.9 / 58.6 / 57.5) — the winner's curse of picking the top 3
by a noisy score, not miscalibration. Only 24 % of FRA candidates (28 % SOS)
score above their pool's reference; 26.7 distinct candidates a pool on FRA,
21.5 on SOS, out of 35 built. Finalists' 61.9 at 16 pairs regresses to 52.5
at 96: the 32-game confirmation (binomial SD 8.8) is the noisy stage now,
and the 96-pair final is doing the filtering (1184 / 1092 / 1052 of ~5050
FRA finalists accepted; 863 / 842 / 769 of ~2700 SOS).
*The compounding half did not.* The policy barely absorbs its labels: on
the replaced train pools, greedy overlap with the best deck moved
0.808→0.815, 0.819→0.826, 0.831→0.824 per generation, with the teacher
0.772→0.754, 0.771→0.756, 0.768→0.750; held-out greedy overlap with the
teacher 0.855 / 0.858 / 0.846; 3069 → 4969 → 6741 train pools carry a
replaced deck. Held-out greedy play reads (±1.0): FRA 50.98 → 49.37 →
50.45 → 50.39, SOS 50.23 → 50.51 → 50.38 → 51.36 — flat. The value's
correlation with the 16-pair outcome among its top 3 drifts down slowly
(Pearson r FRA 0.294 / 0.268 / 0.236, SOS 0.393 / 0.384 / 0.351): the
policy's samples move a little off the distribution the value was trained
on, while the policy itself stays near the teacher (final FRA greedy spell
overlap 0.852, same colours 0.645).
*Timing:* race 4852 s (gen 1, box shared with a workspace test run),
11226 s (gen 2, includes a 2 h 9 min user-requested freeze of the unit —
`systemctl --user freeze/thaw`; ~5300 s of work), 2885 s (gen 3, quiet
box); training plus held-out reads ~30 min a generation; the twelve gate
cells 9 min in all.
*Reading.* This is the fourth configuration in which expert iteration on
the policy is flat (3, 3b, 3c, 6), now with labels that are demonstrably
real (64 % final share, 13–15 % of pools) and a 256-wide policy at lr 1.0
that step 4 showed does move to its labels. The selector is where the
gain is (step 5: +0.85 for selection with the old value, +1.11 more for
the same-pool value) and the policy is a candidate generator whose
distribution the loop does not improve at this budget. `nets/deck-policy.json`
stays the step-5 export.
*Open, for the user's call:* (6b) retrain the same-pool value on the three
generations' logs — 87k FRA / 44k SOS comparisons, every one a 16- or
96-pair match between candidates the production policy actually proposes,
against step 5's 8-game-dominated 153k / 70k — and gate it as the selector
over the adopted policy (the drift in r above is the case for it); (6c) more
candidates at build time for the same value (`build_valued` samples 16 →
48), a four-cell gate with no training; or stop the policy loop here.

## Research sweep: where the playing and building models can still improve (2026-11-08)

Asked: "find ways to improve the playing and deck construction models". Four
read-only audits (this file end to end; the value-net pipeline; the sealed
builder; the literature) plus one measured lead. Everything below is
**default off or unbuilt**; nothing adopted.

### Measured: the menu search compares arms on independent deals — common random numbers are worth ~2.7x the rollouts in main phases

`prior_search` (the client's main + combat search) gives every rollout its
own `draw_rng()` redeal, library order and rollout jitter, so two arms in a
halving round are compared on *different* deals. The first cut (8 arms → 4)
is made on 10 rollouts an arm. The heuristic sims already pair candidates on
one redeal per `k` (`sim_start_state`); the search never did, and this file
has no CRN entry before today.

*Census* (`bot_puzzles --crn-census`, `action_gap::crn_game`,
`MctsBot::probe_actions_crn`): sealed SOS games with the client's limited
pilot; at 12 % of own-main / attack / block decisions, up to 8 distinct legal
moves × 80 rollouts, rollout k of every move under one `PinnedStreams` seed.
Per arm pair, `(var_i + var_j) / var(x_i,k − x_j,k)` = how many independent
rollouts one paired rollout is worth. "top" = how often the leader on
80/arms rollouts an arm (disjoint seeds per arm vs shared) is the leader on
all 80. `.ladder/crn/census_s{43,97}.txt`, 48 games a seed:

| window | points (43 / 97) | pooled ratio | median ratio | top, independent | top, paired |
|---|---|---|---|---|---|
| own main | 182 / 206 | **2.68 / 2.74** | 2.88 / 2.95 | 63 / 64 % | **91 / 89 %** |
| attack | 152 / 152 | 1.50 / 1.42 | 1.05 / 1.08 | 71 / 74 % | 74 / 74 % |
| block | 41 / 47 | 2.92 / 2.77 | 2.99 / 3.43 | 76 / 70 % | 95 / 94 % |
| all | 375 / 405 | 2.01 / 2.01 | 1.55 / 1.72 | 67 / 68 % | 85 / 84 % |

The literature's number for the same trick in a shuffle-driven game
(Veness, Lanctot & Bowling, NeurIPS 2011, Dominion: CRN + control variates ≈
25–40 % more simulations) is smaller than this; MTG's 3-turn rollouts are
dominated by the draw, which is what pairing cancels. Attacks gain least:
the declared combat diverges the boards at once.

*Built for the gate:* `MctsConfig::menu_crn` (ladder suffix `-crn`): one base
seed per decision off `draw_rng()` (so a pinned decision still replays), the
arm's k-th rollout over the whole search under `crn_seed(base, k)`; every
live arm of a round reads the same deals. Test
`crn_probes_pair_every_arm_on_the_same_deals`. Off by default — golden traces
untouched.

*Gate (pre-registered, `.ladder/crn/gate.sh`):* `mcts-net67-menu-mc-crn` vs
`mcts-net67-menu-mc`, gen-3 priors, champion leaf, SOS sealed, paired
120 × 12, seeds 43 / 97. Moved = pooled ≥ +1.0 with both seeds above 50.
**Result: did not move — not adopted.** Seed 43 **50.5 %** [48.7, 52.3],
seed 97 **50.6 %** [48.8, 52.4] (720 pairs each, ρ −0.51; `gate_s{43,97}.txt`);
a third seed from the AIVAT read below (60 × 12, seed 11) **48.8 %**
[46.4, 51.1]. Pooled over 1,800 pairs ≈ 50.2. The sharper comparison is
real (census) and buys no strength at 256 rollouts — the same answer as r79's
depth 512 vs 256: the menu search is judgement-limited, not noise-limited, so
the "re-spend the variance as arms 12" follow-up is not worth a cell either.
What CRN could still buy is wall clock (paired 128 ≈ unpaired 256?), owed
only if search latency ever matters; the code stays, default off.

### Found: the "value net is data-bound" reading of phase 5 is confounded

Phase 5's "every generation's value head lost ~11 to the champion" was read
as data-bound (6,000 games too few). The generation script
(`.ladder/p5/gen.sh`) passes no `--lambda`, `--lr`, `--window`, cosine or
stale-stop flag, so the in-loop heads trained on the trainer's defaults —
λ = 1.0 (pure Monte Carlo), lr 1e-3 (10× the champion's 1e-4), window 250 k,
no schedule, `latest` exported — warm-started from the champion through runs
C, D and four generations, with `--policy-every 1` putting a cross-entropy
step on the shared trunk after every value step. That is the recipe this
file showed overfits in Tier 13 (λ = 1: train 0.036 vs held-out 0.273 — the
same signature as phase 5's 0.03 / 0.27). So the −11 may be recipe drift,
not data. **Owed before the "data-bound" conclusion is used:** one
generation's games re-trained (i) on the champion recipe (`--lambda 0.7
--lr 1e-4 --lr-cosine --stop-after-stale 12`, `best`), (ii) the same with the
policy step every 4 or the trunk detached for it; `--calibrate` against the
champion, then the leaf ladder.

**Holdout split leaks across seats.** `is_holdout(r.traj)` hashes
`traj = (seed << 1) | seat` (`selfplay.rs:1165`, `selfplay_train.rs:1146`),
so a game's two seats land on either side of the split independently: about
95 % of holdout trajectories have their mirror (the same positions, the
opposite label) in training. It inflates `val_*` and biases `best` /
stale-stop toward memorising checkpoints, most in small-window loops; the
comment at `:1143` claims game-level consistency. Fix = hash `traj >> 1`
(changes every future split, so AUCs across the fix aren't comparable).
Also: `--calibrate` / `--calibrate-leaves` / `--pairwise` build the model
from CLI flags, and `Trainer::load` ignores tensors the model lacks, so
omitting `--attn` on the champion silently scores a net without its
attention layer — `file_net_config` exists for this.

### Found: the same-pool deck value cannot see the mana base

`DeckValue` is an additive card table + rank-16 card × deck interaction +
a deck-shape MLP over the 16 `encode_deck` features (curve, land *count*,
creatures, spell pips by colour, colours, average MV). Nothing counts
sources per colour, and every training deck's lands came from the same
deterministic `lands_for_spells`, so source variation never reached the
data. Re-implemented in numpy from the exported JSON (matches `values.tsv`
to 5e-6 on 300 decks), on deck5's decks:

- moving all but one of the second colour's basics to the main colour
  changes the value by −0.060 on FRA (*higher* in 28 % of decks) and −0.011
  on SOS (higher in **51 %**); no second-colour sources at all: −0.065 /
  −0.014. Within a pool the top-1 / top-2 gap is 0.028.
- a 17th basic of a colour the deck does not play gains +0.029 (positive in
  71 %): the value prices land count, not land colour.
- hybrid pips are read three ways (`encode_deck` first colour,
  `card_brief.pips` both, `hybrid_aware_colors` for lands); 27.5 % of FRA
  race decks carry an off-read hybrid. `PhyrexianHybrid` is absent from
  `add_pip_counts`.
- in 1,030 / 8,000 deck6 FRA pools (12.9 %) the value rated the reference
  (mostly the rated build) at least as high as all 35 candidates — the rated
  deck is not among `build_valued`'s candidates.
- nothing runs after selection; ≤ 3 value-guided swaps improve 96 % of top
  picks by +0.135 predicted (discount heavily: winner's curse, round 15's
  climb).

### Ranked leads

Play:
1. **CRN in the menu search** — the gate above. Cheap follow-ups if it
   moves: give the bought variance back as fewer rollouts (wall clock) or a
   wider first round (more arms at equal budget — arms 12 lost −1.0 to
   thinning, which CRN directly offsets); a control variate (value-net change
   across each rollout's draws, expectation ~0) on top.
2. **The value re-read** above, then the cheap value levers: persist rows to
   shards (`write_shard` exists, unused) so arms train on identical data;
   keep raw per-arm Q / root value in `record_search_target` and train a
   z / Q mix on searched positions (KataGo, Lc0 practice; r39's SV null was a
   UCB1 1-ply read); `AUX_WEIGHT` (0.25, never varied; the MC life / length
   terms are ~73 % of the r81 loss) over {0, 0.05, 0.25}; λ per turn rather
   than per snapshot (0.7 per snapshot ≈ 0.12 per round).
3. **Information-set holes in the redeal**: `determinize_hidden` returns the
   opponent's whole hand to the pool, so a bounced / regrown / revealed card
   (public) is forgotten; every rollout reshuffles libraries, erasing the
   owner's known top (scry, surveil, put-on-top) — which may be part of why
   the prompt window read null; the engine tracks no known-card state and
   the encoder sees none. Needs a per-card "known to seat" record.
4. **Policy-likelihood redeal weights** (Rebstock et al. CoG 2019: +0.6..+2.3
   TP/G in Skat over table inference): weight each redeal by
   ∏ π(observed opponent action | world) with the policy net already in the
   slot; relevant once redeals are honest (`honest_redeal`, unmeasured).
5. **AIVAT for the ladder** (Burch et al. AAAI 2018: −68..−85 % sd): the
   champion value before/after each chance event as a control variate on
   ladder outcomes; stacks with seat pairing and would cut every search
   gate's cost.
6. **The ExIt plateau is the evaluator's**: root search over heuristic
   rollouts + a heuristic-trained value is one policy-improvement step over
   the heuristic (Tesauro & Galperin 1996); distilling it into the policy
   leaves Q unchanged, so generation 2 cannot compound. The rollouts and the
   value's games must come from the improved policy for the loop to move —
   which waits on a policy that rolls out better than the heuristic (phase 4
   option 2) or a value trained on search games (lead 2).

Build:
1. **Add the rated build(s) to `build_valued`'s candidates** (12.9 % of pools
   switch; the value is best calibrated on them; no training). Four-cell gate.
2. **Land-count variants** (16 / 17 / 18, on-plan basics only) per top-k
   candidate; separately rated at 17 vs 16 (`rated_sealed_build_lands`).
3. **Value-guided ≤ 1–3-swap polish after selection**, lands re-derived after
   each swap; log predicted vs realised gain.
4. **Mana-base features in the value** (sources per colour vs pip demand, a
   hypergeometric on-curve castability summary; hybrid read by the deck's
   colours) — needs perturbed-mana candidates in the race first, since the
   logs carry no source variation; offline bar = starvation test negative in
   > 95 % of decks.
5. 6b / 6c as recorded above; dedupe candidates, drop pair builds under 22
   spells (18 % FRA / 34 % SOS of candidates play 19–20 lands).

### Results (2026-11-08, same day): the three cheap levers, read

**Build levers** (`DeckPolicy::build_valued_with` + `ValuedOpts`,
`fra_card_eval --ab --trial policy-value+rated|lands|polishN`,
`.ladder/crn/deck_gate.sh` / `polish_confirm.sh`, results
`.ladder/crn/deck/*.txt`). Each against the adopted builder (`build_valued`,
16 samples) on the same pool and seed, 2,000 pools × 8 pairs, pool-level 95 %;
FRA under the fra-fixes pilot, SOS under dflt. Bar (pre-registered, per set):
pooled ≥ 50.5 with both seeds above 50.

| lever | FRA s43 / s97 | SOS s43 / s97 | identical decks FRA / SOS | verdict |
|---|---|---|---|---|
| rated build as an extra candidate | 50.23 / 50.21 | 50.07 / 49.94 | 87 / 93 % | under the bar both sets (FRA a real +0.2) |
| more-land variants to 18, top 3 | 50.07 / 49.78 | 50.28 / 50.50 | 18 / 21 % | no |
| polish, ≤ 1 swap | 50.07 / 50.31 | **51.23 / 50.99** | 2 / 10 % | SOS passes |
| polish, ≤ 3 swaps | 50.06 / 49.65 | **51.84 / 51.47** | 2 / 10 % | **SOS passes; FRA no** |
| polish, ≤ 6 swaps | 50.12 / — | 51.79 / 51.52 | 2 / 10 % | saturated at 3 |

Polish-3 on SOS **confirmed at fresh seeds 11 / 29: 51.76 % [51.41, 52.12] /
51.58 % [51.21, 51.94]** — four seeds, mean +1.66, every one with its
interval above 51. That is the largest single build gain since the value was
adopted as the selector (+2.78 over rated), from one function that runs after
the pick and needs no training. FRA's polish is null at every swap count
though it changes 98 % of decks: the FRA value's swap preferences don't
survive play (the SOS value's do). Why the two values differ is open; it is not simply
"SOS is mana-blind and the post-swap reland repairs it", since the FRA value
is the one with the stronger second-colour penalty (−0.060 vs −0.011 above).
**Adoption is the user's call:** SOS opponents (`sealed_opponent_build`)
would call `build_valued_with(.., &ValuedOpts { polish: 3, .. })` for SOS
pools only; cell wall time is unchanged (57–71 s per 2,000-pool cell).

**AIVAT** (`server::aivat`, `CRAB_AIVAT=1` on `bot_ladder` /
`fra_card_eval`; the game logs `(state, seat)` before every library draw
only while `game::draw_log_start` is on; the driver then plays every move
through `perform_action` so no draw hides inside a bot's settled probe; luck
by the champion value in `SLOT_BEST`, `CRAB_AIVAT_NET` to override). Per
pair, corrected = raw − (seat-0 luck summed over both games) / 2.

| read | raw | corrected | variance × | mean correction |
|---|---|---|---|---|
| heuristic net67 vs dflt, SOS sealed 400 × 12, s43 | 51.5 ±1.00 | 51.4 ±0.99 | 0.97 | +0.14 ±0.34 |
| same, s97 | 52.0 ±0.96 | 51.8 ±0.96 | 0.99 | +0.20 ±0.30 |
| deck A/B smoke (rated, FRA, 300 pools) | | | 0.90 | −0.15 ±0.16 |
| search, menu-mc-crn vs menu-mc, 60 × 12, s11 | 48.8 ±2.33 | 50.1 ±2.45 | **1.11** | −1.36 ±0.86 |

**Not adopted; closed.** The literature's −68..−85 % sd is for poker, where
the cards are the whole of the luck and nothing pairs the deals. Here seat
swapping already gives both pilots the same libraries, so the draw luck a
value can see cancels inside the pair before AIVAT reaches it; what remains
is play divergence, which no chance-node correction touches. Under search
the correction *adds* variance (the value's noise on 300+ draws a pair) and
costs 2.3× the wall clock (2,709 s for 360 pairs vs 2,384 s for 720). The
search read's −1.36 correction is 1.6 σ — chance or the scry / surveil bias
the module documents; not chased. The instrument stays (off by default, one
thread-local check per draw) so the next "would a control variate help"
question is one env var, not a rebuild.

**Net of the sweep:** of five levers acted on today, one moved — SOS polish-3,
+1.66 over four seeds, waiting on adoption. CRN and AIVAT are measured nulls
on strength and on ladder cost respectively; the rated-candidate and
land-variant levers sit under their bar. Still unacted and unapproved: the
value re-read (needs training) and the holdout fix; the mana-base value
features (lead build-4) now have one more reason — FRA polish says the FRA
value's fine preferences are noise.


### Adopted (2026-11-09, the user's call): SOS sealed opponents polish 3 swaps

`selfplay::SOS_SEALED_POLISH = 3`: `sealed_opponent_build` on an SOS pool
calls `build_valued_with(.., ValuedOpts { polish: 3, .. })`; FRA pools keep
the unpolished pick. Gate above (51.84 / 51.47 / 51.76 / 51.58 at seeds
43 / 97 / 11 / 29). This moves every SOS `--decks sealed` ladder deck (and
`bot_puzzles`' sealed games), so SOS sealed ladder numbers from before and
after are on different decks; both sides of a cell always share them.
Test `the_sealed_opponent_is_the_gated_policy_and_value_build` pins it.

### Holdout fix + the value re-read (2026-11-09, user-approved; read 2026-11-10: the −11 was the recipe)

*Holdout fix:* `selfplay_train::is_holdout` hashes `traj >> 1` and
`table_train::is_holdout` `traj >> 3` (their seat bits), so a game's seats
share a side of the split. Every `val_*` from here on is on a different,
leak-free split — not comparable with earlier runs.

*The re-read* (`.ladder/vr/run.sh`, pre-registered in its header): three
`selfplay_train` runs with phase 5's actors (menu search 256 on gen 3's
priors, champion leaf, 6,000 games, one `--seed` for all three so the
actors start from the same deals), the learner warm-started from the **champion** in
each:

| arm | learner |
|---|---|
| C | phase 5's as run: λ 1.0, lr 1e-3, window 250 k, no schedule, policy step every value step, `latest` |
| R1 | champion recipe: λ 0.7, lr 1e-4, cosine over 7,000 steps, window 500 k, relabel new, policy every step, `best` |
| R0 | R1 with `--policy-every 0` (the value alone) |

Read: each export as the menu search's leaf (`mcts-net67-menu-mc-vb`)
against the champion's, gen-3 priors, SOS sealed, paired 120 × 12, seeds
43 / 97 (phase 5's read 3: gens 1–4 scored 37–41 %). C ≈ −11 with R0 / R1
within ~2 of 50 → the −11 was the recipe; R0 or R1 moved (pooled ≥ +1.0,
both seeds above 50) → a value trained on search games beats the champion
(lead 2 opens; adoption the user's); all ~−11 → data-bound stands.
Result: **NOT READ — the unit was OOM-killed at 04:32 on 2026-11-09**
(`crab-vr.service`: 34.5 GB peak with the three trainers side by side,
2 h 45 min in, ~1,270 of 6,000 games an arm; no export, no leaf cell). What
the partial logs hold is the holdout only (the same games in every arm,
by-game split, n ≈ 6,000 rows at step 1,500), not the pre-registered read:

| arm | held-out AUC at steps 500 / 1,000 / 1,500 | held-out log-loss |
|---|---|---|
| C (phase 5's recipe) | 0.643 / 0.610 / 0.686 | 0.729 / 0.812 / 0.745 (a constant scores 0.693) |
| R1 (champion recipe + policy step) | 0.714 / 0.758 / 0.753 | 0.653 / 0.585 / 0.585 |
| R0 (champion recipe, value alone) | 0.822 / 0.798 / 0.811 | 0.520 / 0.544 / 0.535 |

Consistent with "the −11 was the recipe" (C is worse than a constant on
games it has not seen) and with the policy step on the shared trunk costing
the value ~0.06 AUC at this data size; R0 is no better than where it
started. To re-run: the arms in turn (18 actors each) with
`--decision-cap 100000`, not side by side.

**Result (re-run 2026-11-10, arms in turn, 16 actors, decision cap 100 k;
`.ladder/vr/summary.txt`): the −11 was the recipe; a value trained on
search games does not beat the champion.** Leaf cells, each export as the
menu search's leaf against the champion's:

| arm | final held-out AUC / log-loss | leaf s43 | leaf s97 | pooled |
|---|---|---|---|---|
| C (phase 5's recipe) | **0.500 / 0.693** (collapsed) | 34.9 [33.0, 36.8] | 35.7 [33.8, 37.6] | 35.3 (−14.7) |
| R1 (champion recipe + policy step) | 0.730 / 0.597 | 48.7 [46.9, 50.5] | 47.2 [45.4, 49.0] | 47.95 (−2.05) |
| R0 (champion recipe, value alone) | 0.786 / 0.543 | 49.2 [47.5, 51.0] | 50.6 [48.9, 52.4] | 49.9 (−0.1) |

C's learner collapsed to a constant between steps 5,500 and 6,000 (train
win loss 0.2500 = a 0.5 prediction, held-out AUC exactly 0.5000 from
step 6,000 on; best 0.710 at step 2,500); its `latest` export is that
constant, which is phase 5's 37–41 % read reproduced. R0 holds the
champion and does not move it (0.786 vs the champion's 0.797 on its own
calibration); R1 sits at the edge of the "within ~2" band, the policy step
on the shared trunk costing the value both AUC and ~2 leaf points. By the
pre-registered reads: the recipe, not the data, made phase 5's value nets
lose; lead 2 (a value trained on search games) does not open at 6,000
games. Nothing adopted.

## Shortcomings review (2026-11-10): the adopted client bot on the blunder set, and the champion's calibration

Asked: "analyze the shortcomings of the model and come up with what to do
next". Two fresh reads, nothing adopted here. *(What followed: the combat
fix adopted 2026-11-10, the value re-read read, the 0.442 explained — the
sections below.)*

**The adopted client bot had never been on the blunder set** — `bot_puzzles`
had no profile for the menu search. Added `mcts-net67-menu-mc-fixes`
(`local_bot`'s configuration: main + combat windows on `CRAB_POLICY_NET`'s
priors, 256 / 3, the fixes bundle). `--blunders --reps 20`, gen 3's priors:

| profile | items / 22 | pairs / 6 |
|---|---|---|
| `mcts-net67-256-fixes` (the client before 2026-11-02) | 20.0 | 5 |
| `mcts-net67-menu-mc-fixes` (the client since) | **15.9** | **2** |

New failures, all in the windows the menu search took over from the
heuristic's sims: `zero_power_with_an_attack_trigger`,
`control_keeps_its_blockers_home`, `no_chump_at_high_life` /
`chump_at_low_life` (both twins), `take_the_free_trade`,
`deathtouch_blocks_the_biggest` (part of the reps); `no_attack_into_deathtouch`
and `flash_in_the_blocker` fail as before. The ladder reads the same change
+6.9 SOS / +7.55 FRA / +4.05 cube, so the two instruments disagree. Not
diagnosed: whether the right declaration is among the policy's eight arms,
and how much is the positions' plain `body(..)` cards (the policy trained on
SOS games only). Owed before anything else on the play side.

**The champion on fresh heuristic games** (`--calibrate 1500 --attn`, seed 7,
159,290 positions): AUC **0.797** against `eval_material`'s 0.730 (log-loss
0.549 / 0.602); by ply 0.64 (0–3), 0.66, 0.69, 0.72, 0.80, 0.87 (32+), the
edge over material +0.06 to +0.10 throughout. **Mean prediction 0.442 on a
0.500 base rate** — both seats read low, residual +0.045 to +0.063 at every
hand size; unexplained (the calibration's decks and pilot are the plain
heuristic's, the champion's actors were round 81's). No Bayes ceiling for
this target has ever been measured, so "capacity is null" (r4 / r24 / r45)
cannot tell a net at its ceiling from one that cannot use its inputs.

### The combat window of the menu search: what the regression is, a fix, and its gate (2026-11-10; `-df-anm10` ADOPTED, see "Gate amended" below)

The user's "do 1": diagnose the blunder-set regression above, fix it, and
make blunder parity a condition of adoption. `CRAB_MCTS_ROOT=1` now prints a
menu search's arms (prior logit, Gumbel draw, rollouts, mean reward, the
anchor and the pick); `bot_puzzles --blunders --only ID,ID` reads one item;
the puzzle tool takes the ladder's `mcts-net67-menu-*` names
(`server::mcts::menu_profile`, shared with `bot_ladder`).

**What the traces showed — four defects and one limit.** The right
declaration was among the arms in all but one item; the search priced or
picked it wrongly.

1. **A `PassPriority` arm beside the declarations, whose rollout is not the
   move the game makes.** `decision_menu::menu` opens a block window on
   `may_declare_blocks`, not on priority, and adds a pass whenever the
   engine would take one — but the engine applies an action to whoever holds
   priority, and the defender is asked before priority reaches it. So the
   arm's rollout passed the *attacker's* priority and then let the rollout's
   heuristic block: its mean is the heuristic's block's, to the digit (0.594
   / 0.594 on `take_the_free_trade`, 0.167 / 0.167 on
   `deathtouch_blocks_the_biggest`). Picked in the game, the same pass
   latched the window shut (`menu_declared`) and nothing was declared. It
   also took a third of the budget at every two-declaration decision.
2. **The latch closed the window on any pick**, so a spell cast before
   blocks (a flash blocker, removal on an attacker) could never be followed
   by a block — `flash_in_the_blocker`, which no pilot had ever passed.
3. **Block declarations were deduplicated by card names.** "The 1/4 and the
   2/2 each block a different Raider" and "both block one Raider" are the
   same string once ids become names, and the list kept the first the
   generator made — the double block. `control_keeps_its_blockers_home`
   (three same-named 2/2s attack a seat at 4) had no surviving block on its
   list. Token swarms are this shape. Phase 1's 99.99 % coverage census
   compared by the same key, so it could not see it.
4. **Ties, and picks no better than the heuristic's.** The final pick is
   `argmax(g + logit + σ(q))` with the Gumbel draw `g` on at play time. A
   puzzle's rollouts are deterministic, so arms tie exactly and the draw
   decides; where every line loses inside the horizon (4 life, a 1/1
   against a 5/5: all arms 0.000) the prior decides, and it says don't
   block. In real games (census below) the search's pick had a mean reward
   *no higher than the heuristic's own declaration* in 7 % of attack and
   10 % of block decisions, and within 0.05 of it — under one standard
   error of the difference at ~100 rollouts an arm — in another 20 %.
5. *The limit, not fixed:* three items are the rollouts' judgement. Chump
   at 20 life: block 0.153 against no block 0.075 (three turns of taking 5
   read worse than the 1/1's later chump, which the horizon never reaches).
   The 0/4 with an attack trigger: attack 0.329 against 0.348. The 4/4 into
   untapped Typhoid Rats: attack 0.369 against 0.270 — and the heuristic on
   the net leaf attacks there too (the old client pilot fails this item).

**The fix** (`MctsConfig`, both off by default; nothing adopted moved):

- `menu_declare_fix` (ladder `-df`): in a combat window that still waits
  for its declaration the pass is dropped wherever a declaration is on the
  list (kept only as "let my spell resolve": the seat's priority, a
  non-empty stack); only a declaration closes the window, with a cap of six
  other picks before the list narrows to declarations; an arm that casts or
  activates in the window is resolved before its rollout hands over to the
  heuristic (which declares at once, the spell still on the stack); and the
  move list is built with `decision_menu::key_with(.., structural = true)`,
  where a block declaration is keyed by which blockers share an attacker
  (same-named attackers stay interchangeable). `menu()` / `key()` are
  unchanged for the policy pilot, the recorder and the training actors.
- `menu_anchor` (ladder `-an<hundredths>`): the heuristic's own move in the
  window (a fresh `HeuristicBot` on the pilot's weights; for a defender
  asked before its priority, `bot::heuristic_block_declaration`) is always
  an arm — it takes the eighth slot when the policy ranks it out — stays
  live through every halving round (99–101 rollouts on it in the census),
  and the search's pick replaces it only when its mean reward is more than
  the margin above the anchor's. At 0 a tie goes to the heuristic.

Tests: `structural_block_keys_keep_which_blockers_share_an_attacker`,
`menu_profile_reads_the_declaration_fix_and_the_anchor`,
`the_anchored_combat_search_chumps_when_every_line_loses`,
`the_search_with_the_combat_fix_plays_a_legal_game`.

**Blunder set**, 20 reps, gen 3's priors, champion leaf:

| profile | items / 22 | pairs / 6 | fails |
|---|---|---|---|
| `mcts-net67-256-fixes` (client before 2026-11-02) | 20.0 | 5 | deathtouch attack, flash blocker |
| `mcts-net67-menu-mc` (client since) | 15.8 | 2.0 | the eight above |
| `-df` | 17.9 | 2.9 | zero-power trigger, deathtouch attack, blockers home (17 / 20), both chump twins |
| `-df-an0` | 19.0 | 3.0 | zero-power trigger, deathtouch attack, chump at high life |
| `-df-an5` | 20.0 | 4.0 | deathtouch attack, chump at high life |
| **`-df-an10`** | **21.0** | **5.0** | deathtouch attack |

`-df` alone is the first pilot to pass `flash_in_the_blocker`. `-df-an10`
is over the bar the menu search's adoption skipped (20 items, 5 pairs).

**Census: how often the search overrules the heuristic's declaration**
(`bot_ladder --a mcts-net67-menu-mc-df-an10 --b` the same, 24 SOS sealed
games, seed 43, `CRAB_MCTS_ROOT=1`, `.ladder/cf/census.py`). Of 1,833
searched decisions 366 are attacks and 173 blocks; the anchor was found in
all of them.

| | attacks (366) | blocks (173) |
|---|---|---|
| search's pick is the heuristic's declaration | 52 % | 51 % |
| differs, q(search) − q(heuristic) ≤ 0 | 6.6 % | 9.8 % |
| differs, in (0, 0.02] | 11.5 % | 9.8 % |
| differs, in (0.02, 0.05] | 8.7 % | 9.8 % |
| differs, in (0.05, 0.10] | 7.9 % | 12.1 % |
| differs, in (0.10, 0.20] | 7.7 % | 3.5 % |
| differs, > 0.20 | 6.0 % | 4.0 % |
| anchor ranked out of the policy's top eight (or eighth) | 29 | 9 |

So half the menu search's combat is already the heuristic's, a quarter to
a third is a difference its rollouts cannot resolve, and 14 % of attacks /
7.5 % of blocks are a deviation of more than 0.10. A margin of 0.10 is
about two standard errors of the difference; it returns 35 % of attack and
42 % of block decisions to the heuristic and keeps the large ones.

**Gate, pre-registered** (`.ladder/cf/gate.sh`, header written before the
first cell; unit `crab-cf`, started 00:57 beside the value re-read):
`mcts-net67-menu-mc-df-an10` and `mcts-net67-menu-mc-df`, each against the
adopted `mcts-net67-menu-mc`, SOS sealed, paired 120 × 12, seeds 43 / 97.
NO LOSS = pooled ≥ 49.5 %; a gain = pooled ≥ +1.0 with both seeds above 50.
`-df-an10` is adopted in the client's and the lobby's menu search if it
reads no loss (it meets the blunder bar); if it loses and `-df` does not,
`-df` alone, the margin left to the user; if both lose, nothing.
**From here on a change to the client's pilot is read on the blunder set
before it is adopted** (≥ the adopted pilot's items and pairs, 20 reps).
Result: see "Gate amended" below — `-df-anm10` ADOPTED.

Not done, recorded: the Gumbel draw at play time (mctx evaluates with
`gumbel_scale = 0`; here it still breaks near-ties among non-anchor arms and
in the main-phase window, which has no anchor); `key()` still merges
same-named permanents in different states (a token with a counter, a
target among two same-named creatures); the rollouts' opponent does not
make the deathtouch block.

### Why the search attacks a 4/4 into deathtouch, and a wider blunder set (2026-11-10, later)

The user's "do 1 and 2" after the combat diagnosis: find why the rollouts
price the attack into an untapped deathtoucher above staying home (0.369
against 0.270), and widen the blunder set with the shapes that diagnosis
found and with real cards. (The gate was read later the same day: `-df-anm10` adopted, see "Gate amended".)

**It is the leaf, not the rollout.** The guess recorded above — "the
rollouts' opponent does not make the deathtouch block" — is wrong. Replayed
by hand, the rollout's defender (the uniform baseline, as `dflt` and the
fixes pilot) blocks the 4/4 with the Rats every time; both die and the
rollout ends on an empty table. The value net then rates that empty table
above the board the attack gave up. `bot_puzzles --leaf-pairs`
(`blunder::leaf_pairs`): two turn-six boards that differ in one thing, the
first better for seat 0, read by the value net and by `eval_material`:

| pair (better / worse) | champion | Δ | FRA net | Δ | material |
|---|---|---|---|---|---|
| my 4/4 / an empty table | 0.495 / 0.299 | +0.196 | 0.675 / 0.431 | +0.244 | 24 / 0 |
| an empty table / their 4/4 | 0.299 / 0.194 | +0.105 | 0.431 / 0.134 | +0.297 | 0 / −24 |
| my 4/4 vs their vanilla 1/1 / both gone | 0.434 / 0.299 | +0.135 | 0.367 / 0.431 | **−0.063** | 18 / 0 |
| **my 4/4 vs their Typhoid Rats / both gone** | 0.282 / 0.299 | **−0.018** | 0.438 / 0.431 | +0.008 | 15 / 0 |
| my Pestbrood Sloth / an empty table | 0.536 / 0.299 | +0.237 | 0.714 / 0.431 | +0.283 | 36 / 0 |
| my Pestbrood Sloth vs their Burrog Banemaker / both gone | 0.358 / 0.299 | +0.059 | 0.446 / 0.431 | +0.016 | 27 / 0 |
| two 2/2s vs their 2/2 / one | 0.432 / 0.313 | +0.119 | 0.398 / 0.301 | +0.097 | 12 / 0 |
| a 2/2 each at 20 life / at 6 | 0.313 / 0.137 | +0.176 | 0.301 / 0.148 | +0.153 | 0 / −14 |
| my 0/4 vs their 2/2 / vs their 2/2 flier | 0.261 / 0.232 | +0.029 | 0.277 / 0.228 | +0.048 | 0 / 0 (tie) |
| 15 life and my 1/1 vs their 5/5 / 20 life, no 1/1 | 0.144 / 0.175 | **−0.031** | 0.177 / 0.119 | +0.058 | −29 / −30 |
| a 2/2 each + Stand Up for Yourself in hand / empty hand | 0.642 / 0.313 | +0.329 | 0.359 / 0.301 | +0.058 | 4 / 0 |

Readings. (1) The champion prices a 1/1 deathtoucher across from a 4/4 at
the whole 4/4 (0.495 → 0.282, below the empty table), so the trade the
attack buys reads as free and the search has no reason to refuse it; on
real SOS cards the order is right by 0.06. The same inversion behind the
other judgement item: the champion prefers the chump already made at 20
life (−0.031). (2) A symmetric empty table with seat 0 to move reads 0.299
on the champion and 0.431 on the FRA net — the pessimism the calibration
found (mean 0.442), larger on a sparse board. (3) On made-up bodies the
FRA net charges −0.30 for *any* opposing creature, a 1/1 as much as a 4/4,
and rates my 4/4 against their vanilla 1/1 below an empty table: with the
card's identity unknown its size is nearly unread. That bears on cube and
on the one-model line. Material orders 10 of 11 (it ties the flier pair);
the champion 9, the FRA net 10.

**The blunder set, 22 → 35 items and 6 → 9 pairs** (`Blunder::{cards,
since}`; `--cards plain|sos|fra`; the report keeps a line for the original
22, the numbers every earlier note quotes). Added, all failed by the null
pilot (`the_null_pilot_fails_every_pair_and_every_solo_item`):

- *same-named permanents:* `split_blocks_across_same_named_attackers`
  (three 2/2s of one name attack; one blocker each), `the_grown_twin_blocks`
  and `murder_the_grown_twin` (two creatures of one name, one carrying
  +1/+1 counters);
- *removal before blocks:* `kill_one_attacker_then_block_the_other`;
- *real SOS cards* (Zealous Lorecaster, Burrog Banemaker, Studious
  First-Year, Eager Glyphmage, Stand Up for Yourself): the deathtouch pair,
  the chump pair, the free trade, kill-then-block;
- *real FRA cards* (Wrecking Gecko, Arcane Amphisbaena, Keeper of the Quiet
  Hour): the deathtouch pair and the free trade — read on the FRA leaf.

20 reps for the search pilots, gen 3's priors, champion leaf:

| profile | items / 35 | pairs / 9 | original 22 | SOS / 6 | FRA / 3 (FRA leaf) |
|---|---|---|---|---|---|
| `fixes` (the heuristic, material leaf) | 33.0 | 9.0 | 20, 6 | 6.0 | 3.0 |
| `net67-fixes` (the heuristic, net leaf) | 31.0 | 7.0 | 19, 5 | 5.0 | 2.0 |
| `mcts-net67-256-fixes` (client before 11-02) | 32.0 | 7.0 | 20, 5 | 5.0 | 2.0 |
| `mcts-net67-menu-mc` (client since) | 23.6 | 2.1 | 16.0, 2.1 | 2.9 | 2.9 |
| `-df` | 26.6 | 2.8 | 17.9, 2.8 | 3.0 | — |
| `-df-an10` (in the gate) | 33.0 | 7.0 | 21, 5 | 5.0 | 3.0 |
| `-df-anm5` | 31.0 | 5.0 | 20, 4 | 5.0 | — |
| **`-df-anm10`** | **35.0** | **9.0** | **22, 6** | 6.0 | 3.0 |
| `-df-anm15` | 35.0 | 9.0 | 22, 6 | 6.0 | — |

(1) The regression is not the made-up cards: the adopted pilot fails the
same shapes on real SOS cards (2.9 of 6). (2) The deathtouch attack fails
on real SOS cards for every pilot that reads the net at a leaf, and passes
for the one that does not — `fixes` on material is the cleanest plain pilot
on the set. (3) `-an10`'s anchor is the heuristic *on the net leaf*, which
makes the deathtouch attack itself. **`menu_anchor_material`** (`-anm<N>`:
the anchor read with the net slot cleared) is the first pilot with every
item, original 22 included — though the deathtouch items clear the 0.10
margin by 0.001 in a deterministic puzzle (0.099), and fail at 0.05. On the
ladder the net-leaf heuristic is the stronger plain pilot (r81: +1.4 to
+2.3 scored), so which anchor plays better under the search is a gate, not
a reading: `-df-anm10` against `-df-an10`, owed once the box is free.
*(Not run: both were gated against the old search instead, and `-df-anm10`
against `-df` alone — the result tables below.)*

Open, from this: the value nets' deathtouch and chump pricing is a training
question (the leaf pairs are the instrument for it — a retrained value
should be read on them); `decision_menu::key` still merges same-named
permanents in different states (the two "grown twin" items pass under the
anchor because the heuristic names the right one, not because the list
does).

**Gate amended (02:1x, before any cell had landed; `.ladder/cf/gate2.sh`,
unit `crab-cf2`, waits for `crab-cf`).** `-df-anm10` is gated on the same
cells (against `mcts-net67-menu-mc`, SOS sealed, paired 120 × 12, seeds
43 / 97) and runs before the `-df` attribution cells, which `gate.sh` now
skips. The adoption rule becomes: decided once `-an10` and `-anm10` are
both in; the one adopted is the higher blunder score that reads NO LOSS
(pooled ≥ 49.5 %) — `-anm10`, else `-an10`, else `-df` alone (margin the
user's call), else nothing; if `-anm10` holds but reads more than 1.0
under `-an10` pooled, both numbers go to the user instead.

**Result (`.ladder/cf/summary.txt`, all against `mcts-net67-menu-mc`, SOS
sealed, paired 120 × 12):**

| arm | s43 | s97 | pooled | blunders / 35 (pairs / 9) |
|---|---|---|---|---|
| `-df-an10` | 50.1 [48.2, 52.0] | 50.7 [48.9, 52.5] | 50.40 — no loss | 33.0 (7) |
| `-df-anm10` | 50.0 [48.2, 51.8] | 51.3 [49.4, 53.1] | **50.65 — no loss** | **35 (9)** |
| `-df` alone | 50.1 [48.4, 51.8] | 52.8 [51.0, 54.5] | 51.45 — a gain by the bar | 26.6 (2.8) |

By the rule: `-df-anm10` holds and has the higher blunder score, and it is
above `-an10`, not under → **ADOPTED** in the client's `local_bot` and the
lobby's Cube `default_bot` (`menu_declare_fix`, `menu_anchor` 0.10,
`menu_anchor_material`). The adopted client bot now reads 35/35 and 9/9 on
the blunder set (was 23.6 / 2.1; the pre-11-02 client 32 / 7).

Recorded, not acted on: `-df` alone reads 0.8 pooled above `-df-anm10`
and meets the gain bar (+1.45, both seeds above 50), so the anchor may cost
some ladder strength for its blunder repairs; the two were never paired
against each other and 0.8 is inside either cell's interval. Owed:
`-df-anm10` vs `-df` head to head; FRA sealed (FRA leaf) and cube cells
for the fix (the client's FRA games and the lobby's cube now play it on
the SOS gate alone).

**Confirmed (2026-11-11, `.ladder/cfx`, rules in `run.sh`'s header before
any cell; paired 120 × 12, A = `-df-anm10`):**

| cell | s43 | s97 | pooled |
|---|---|---|---|
| vs `mcts-net67-menu-mc`, FRA sealed on the FRA leaf | 53.7 [51.6, 55.8] | 51.2 [49.1, 53.4] | **52.45 — a gain** |
| vs `mcts-net67-menu-mc`, cube | 55.4 [53.3, 57.6] | 54.7 [52.6, 56.8] | **55.05 — a gain** |
| vs `-df` alone, SOS sealed | 48.3 [46.4, 50.2] | 51.0 [49.2, 52.8] | 49.65 — no difference |

The fix pays more off SOS than on it (the policy's priors are SOS-trained,
so the anchor has more to repair elsewhere); no format reverts. The anchor's
suspected ladder cost does not resolve (−0.35, the seeds split), so
`-df-anm10` stays on its blunder score (35 vs 26.6).


### Why the champion reads 0.442 on a 0.500 base rate (2026-11-10, late)

The user's "do 1 and 2" (2 = this). **Not a label bug.** The raw labels
average exactly 0.5: draws and stalls write no rows (`play_recorded_game`
returns none without a winner), every snapshot is recorded for both seats,
and `lambda_targets` bootstraps each (game, seat) trajectory from its own
next row. The actors' 4,000-action cap (`--calibrate` played to 50,000) is
not it either: new `--calibrate-cap 4000` gives identical numbers — none of
the 1,500 games came near it.

**The level is not pinned by training; it is a property of the seed.**
`--calibrate 1500 --attn`, seed 7, the same 159,290 positions for every net:

| net | mean prediction | p + p′ (one position, two seats) | AUC as read | AUC, (p + 1 − p′)/2 | log-loss as read → two-seat |
|---|---|---|---|---|---|
| champion (r81 s43) | **0.442** | 0.884 | 0.7973 | **0.8103** | 0.5486 → 0.5299 |
| r81 s97 | 0.521 | 1.042 | 0.7903 | 0.8025 | 0.5476 → 0.5349 |
| r81 s151 | 0.499 | 0.998 | 0.7923 | 0.8042 | 0.5445 → 0.5343 |
| r81 s199 | 0.478 | 0.956 | 0.7919 | 0.8040 | 0.5460 → 0.5345 |
| R0 (champion + 6,000 search games) | 0.481 | 0.963 | 0.7898 | 0.8034 | 0.5475 → 0.5334 |

Same recipe, same data, offsets from −0.058 to +0.021: at λ 0.7 almost
every target is the net's own next reading (round 81 s43 fits its λ-targets
to 0.0098 MSE against 0.172 on the raw results), so only the last rows of
a trajectory anchor the level, and each seed settles somewhere different;
the champion is the seed that settled low. One part is systematic — every
net reads ~0.05 lower in long games (champion 0.470 at < 10 turns → 0.419
at 32+, s97 0.547 → 0.488), the same slope on both. A constant offset
cannot change which arm a search prefers; it moves only comparisons of a
leaf with a real result (a rollout that ends the game), where the
champion's −0.06 makes a terminal loss look 0.06 less bad than it is.

**The lead it opens: read a position from both seats.** Each seat is read
independently and the two readings do not sum to 1 (0.88–1.04). Averaging
p with 1 − p′ improves every net by the same +0.012..+0.013 AUC and
−0.010..−0.019 log-loss, paired on identical positions — as large as the
spread between training seeds, for free. ⚠ Confounded here: the opponent's
reading is encoded from its own view, which holds its real hand, so part
of the gain may be seeing both hands. In the search a leaf's hidden cards
are the determinization's, so whether a two-seat leaf
(`(win_prob(seat) + 1 − win_prob(opp))/2`, 2× the leaf's encode + forward)
pays is a ladder question; not built. A training-side fix (an
antisymmetric head, or a p + p′ = 1 penalty on the paired rows) would also
pin the level.

### The blunder set, 35 → 48 items (2026-11-12)

The client's pilot read 35/35, so the set no longer separated anything at the
top. Thirteen items (`since: 3`, all plain cards), aimed at the leads this
file leaves open, with two new checks (`Check::Wins`, `Check::NeverCasts`)
and a new area, `lethal`:

- **lethal** — Bolt the player at 3 (`bolt_to_the_face_for_lethal`), three
  2/2s into one blocker at 4 (`alpha_strike_for_lethal`), Prodigal Sorcerer at
  1 behind a wall (`ping_for_lethal`, an activated ability — the menu search
  has no ability arm).
- **removal** — the pair `hold_the_murder_at_high_life` (a 1/1 flier at 20:
  hold) / `murder_the_flier_at_one_life` (at 1: kill it), the `save_the_removal`
  lead.
- **instant** — `grow_the_blocker` (block a 3/3 with a 2/2 and Giant Growth),
  `counter_the_wurm` (Counterspell on the opponent's main).
- **attack** — the pairs flier over a ground 4/4 / not into reach, and
  menace past one 4/4 / not into two.
- **block** — `first_striker_blocks_for_free`; **mana** —
  `the_four_drop_over_the_one_drop`.

The null pilot fails every new pair and solo item (the honesty test); `dflt`
passes 12 / 13, so each item is solvable (the one it fails is the hold, which
passing solves). `bot_puzzles` now prints the totals through each earlier
version, so 22- and 35-item numbers stay comparable.

`--blunders --reps 10`, gen 3's priors (`.ladder/bl3/client.txt`):

| profile | items / 48 | pairs / 12 | through v2 (/ 35) | new 13 |
|---|---|---|---|---|
| `dflt` | — | — | — | 12 / 13 |
| `mcts-net67-menu-mc-df-anm10` (the client) | **46.6** | **11** | 35.0 (9) | 11.6 |
| `mcts-net67-menu-mc` (before the fix) | 34.8 | 4 | 23.8 (2) | 11.0 |

The client fails two new items: **`hold_the_murder_at_high_life` 0 / 10**
(it Murders a 1/1 at 20 life — so does `dflt`; the pair counts 0) and
**`ping_for_lethal` 6 / 10** (it misses a win that needs a tap ability;
`dflt` takes it every time). Both are the leads that predicted them. The
other eleven it passes 10 / 10, so the set's top end has headroom of two
items: harder positions (multi-step lethal, a trick held across a turn,
real-card versions of the new shapes) are still owed if it is to rank
pilots above this one.

### Five search flags, gated (2026-11-12; TODO "Playing stack" items 1, 2, 4, 5)

**`ping_for_lethal` is not a missing ability arm.** `decision_menu::base_moves`
offers every non-mana activation, and `CRAB_MCTS_ROOT=1` shows the ping at the
opponent among the main window's arms. Every arm reads q 1.000: each line wins
by the horizon, so the pass (prior +5.92 against the ping's +5.27) takes the
tie; in the attack window the anchor (the heuristic's attack, which taps the
Sorcerer) stands, since nothing clears its 0.10 margin. The search has no
preference for a sooner win.

The flags, all off by default and each a ladder suffix on `menu_profile`:

- **`-wd<N>`, `MctsConfig::win_discount`** (TODO 4): a decided rollout's
  reward moves N/100 per turn toward 0.5, so a win now outranks the same win
  later, and a later loss outranks a sooner one; undecided leaves are
  unchanged. σ(q̂) is min-max normalized over the arms, so 0.02 is enough to
  order them. Unit test `the_discounted_search_takes_the_win_now`: it passes
  on uniform priors with the discount and fails without.
- **`-ts`, `two_seat_leaf`** (TODO 1): leaf = (p(seat) + 1 − p(opp)) / 2, at
  twice the leaf's cost.
- **`-nn`, `menu_no_noise`** (TODO 2a): no Gumbel noise at play time.
- **`-ks`, `menu_state_keys`** (TODO 2b): `decision_menu::Keying` replaces
  the `structural` bool. At `state`, a permanent named in a key carries
  `[p/t dN T]` when a same-named one differs from it; identical twins still
  merge. Test `state_keys_tell_a_grown_twin_from_a_plain_one`.
- **`-hr`, `EvalWeights::hold_removal`** (TODO 5): no targeted destroy or
  exile on an opposing creature of power ≤ 1 with no activated, triggered or
  static ability, while the seat is at 10+ life in a duel. It filters the
  cast candidates, the bot's final action (the defensive and end-step paths
  cast it too) and, under the menu search, its arms. Test
  `the_hold_removal_heuristic_passes_the_pair`. Profile `fixes-hr` in
  `bot_puzzles`.

**Pre-registered before any cell** (`.ladder/s12/gate.sh`, the binary frozen
in `.ladder/s12/`):
- B = `mcts-net67-menu-mc-df-anm10`; A = B plus one flag. SOS sealed, paired
  120 × 12, seeds 43 / 97.
- NO LOSS = pooled ≥ 49.5. GAIN = pooled ≥ 51.0 with both seeds above 50.
- Blunder bar: the arm's 60-item score (10 reps) is no more than 1.0 below
  B's.
- **`wd2` / `nn` / `ks` / `hr` are adopted on NO LOSS plus the blunder bar.
  `ts` only on GAIN plus the blunder bar** (it doubles the leaf).
- If two or more are adopted, one confirmation pair runs, the bundle vs B.
  NO LOSS keeps the bundle; a LOSS keeps only the adopted arm with the
  highest pooled.
- **TODO item 3 (value training toward a two-seat target) runs only if `ts`
  reads GAIN.**

The same run reads TODO 7: B on the FRA leaf, and the lobby's two-seat
non-Cube pilot `mcts-net67-256`, on the 60 items. The Cube pilot is B's
configuration on the champion leaf, so B's own read stands for it.

**The blunder set, 48 → 60 (same day, before the reads below).** Twelve more
items (`since: 3`): lethal in two steps, `pump_then_attack_for_lethal` and
`remove_the_blocker_then_attack` (plain, plus an SOS version with Unsubtle
Mockery); `hold_the_trick_for_combat` (Giant Growth kept off the main phase,
horizon 1); and SOS / FRA versions of the 48-item shapes — flier over the
ground / not into reach, menace past one / not into two, a first striker's
free block, block-and-pump (Lumaret's Favor, Academic Ascent). The null pilot
fails each pair and solo item, and `dflt` passes 11 of the 12; the one it
misses, `pump_then_attack_for_lethal`, the client passes. Not built: "an
attack that loses to the crack-back two turns out", for which no position
both isolates the shape and keeps the null pilot failing. An `--only` that
keeps one half of a pair no longer panics in `bot_puzzles`.

**Blunder reads, 60 items, 10 reps** (`.ladder/s12/bl_*.txt`, frozen binary):

| profile | items / 60 | pairs / 14 | through v2 (/ 35) | fails (rate) |
|---|---|---|---|---|
| B = `-df-anm10` (client, Cube) | 57.0 | 13 | 35.0 | ping 1/10, hold 0, remove-blocker 8/10, SOS remove-blocker 1/10 |
| B`-wd2` | **58.7** | 13 | 35.0 | ping 7/10, hold 0 |
| B`-ts` | 56.8 | 13 | 34.8 | ping 2/10, hold 0, Rancor 8/10, remove-blocker 8/10, SOS 0 |
| B`-nn` | 57.0 | 13 | 35.0 | ping 0, hold 0, SOS remove-blocker 0 |
| B`-ks` | 56.9 | 13 | 35.0 | ping 1/10, hold 0, remove-blocker 6/10, SOS 2/10 |
| B`-hr` | 58.1 | **14** | 35.0 | ping 3/10, remove-blocker 8/10, SOS 0 |
| B`-wd2-ts-nn-ks-hr` | **60.0** | **14** | 35.0 | — |
| B on the FRA leaf (client, FRA) | 55.0 | 13 | 32.0 | deathtouch-blocks-biggest, flash blocker, Rancor, Bolt-face 9/10, ping 4/10, hold, SOS remove-blocker 7/10 |
| `mcts-net67-256` (lobby, non-Cube duels) | 51.0 | 10 | 31.0 | nine items, incl. both deathtouch-attack items and the flash blocker |
| `dflt` / `fixes` / `fixes-hr` | 55 / 56 / 57 | 12 / 13 / 14 | 32 / 33 / 33 | — |

Every arm clears the blunder bar (B − 1.0 = 56.0). The discount repairs the
"win now" family: the ping, and both remove-the-blocker items, which share
the shape (all lines win, the fastest is the right one). `-hr` repairs the
hold and nothing else. Item 7's two readings: **the FRA leaf's client fails
three items of the original 22 that the champion leaf passes** (it attacks
into nothing new, but misses the deathtouch block on the 5/5, the flash
blocker and Rancor on its own creature). **The lobby's non-Cube pilot scores
51 / 60**, the old 256-iteration search without the menu windows or the fix.
Both are recorded and not acted on here: the FRA leaf is a different net, and
the lobby pilot is a separate adoption question for the user.

**The gate** (`.ladder/s12/gate_*.txt`, `confirm_*.txt`; paired 120 × 12, SOS
sealed, A vs B):

| arm | s43 | s97 | pooled | read | adopted |
|---|---|---|---|---|---|
| `-wd2` | 50.6 [48.7, 52.4] | 49.4 [47.7, 51.1] | 50.0 | NO LOSS | yes |
| `-ts` | 49.3 [47.6, 51.0] | 50.8 [49.1, 52.6] | 50.05 | no GAIN | **no** |
| `-nn` | 50.1 [48.5, 51.8] | 49.7 [48.1, 51.4] | 49.9 | NO LOSS | yes |
| `-ks` | 50.2 [48.4, 52.0] | 49.4 [47.7, 51.0] | 49.8 | NO LOSS | yes |
| `-hr` | 50.1 [48.4, 51.8] | 50.4 [48.8, 52.1] | 50.25 | NO LOSS | yes |
| bundle `-wd2-nn-ks-hr` | 51.8 [50.2, 53.5] | 49.9 [48.1, 51.6] | **50.85** | NO LOSS | **yes** |

**Adopted: the bundle**, as `MctsConfig::with_search_fixes()` (after
`with_combat_fix()`) in the client's `local_bot` and the lobby's Cube
`default_bot`. A test pins the builder to the gated profile string. None of
the four flags moves the ladder alone; together they read 50.85, under GAIN
(seed 97 is 49.9). What they buy is the blunder set (60 / 60 with `-ts`;
`-ts` added nothing to the items there). The case for them is correctness,
at no measured cost.

**The two-seat leaf is closed.** It is flat on the ladder, and its blunder
read is 0.2 under B, at twice the leaf's cost. So TODO 3 (value training
toward a two-seat target) does not run under its pre-registered rule. The
+0.013 AUC calibration read does not reach play, which fits the confound
noted then: the opponent's view holds its real hand.

**What is left:** the lobby's non-Cube duel pilot `mcts-net67-256` scores
51 / 60, and the FRA-leaf client 55 / 60. The first is an adoption question
for the user (the menu search needs the policy net in the candidate slot).
The second is a property of the FRA net: the same search on the champion
leaf passes the three items.

### The blunder set, 60 → 65: saving a resource for the bigger threat (2026-11-12)

The client scored 60 / 60 once the search fixes landed, which left no
headroom. Version 4 adds five items, all outcome-checked (no twin needed;
the null pilot fails each):

- `save_the_counter_for_the_wurm` (instant, the opponent's turn): Grizzly
  Bears on the stack, Craw Wurm to follow, one Counterspell.
- `hold_up_the_counter_over_the_two_drop` (mana, horizon 1): at 6 life, two
  Islands, Counterspell and a two-mana 2/2; the opponent holds Craw Wurm.
  `sos_hold_up_the_counter_over_the_three_drop` is the same item on SOS
  cards (Mana Sculpt, Textbook Tabulator, Rearing Embermare).
- `save_the_murder_for_the_wurm` (removal, horizon 1): Murder, the
  opponent's 2/2 out and Craw Wurm in hand.
- `attack_then_bolt_for_lethal` (lethal): a 3/3 flier and Bolt against 6
  life behind a ground 2/2.

The test `the_saved_resource_items_are_passable` shows the right line exists
and the default heuristic fails the two whose wrong play it makes:
- For the counter items, the default heuristic that casts nothing on its
  own turn passes.
- For the Murder item, a scripted pilot passes. The heuristic that casts
  nothing on its own turn still spends the Murder on the 2/2 in the
  opponent's upkeep.

Reads (`.ladder/lob/bl_*.txt`, 10 reps; the SOS item read separately, 5
reps):

| pilot | 64 items | SOS hold-up | fails |
|---|---|---|---|
| client (`-df-anm10-wd2-nn-ks-hr`) | 62.0 | 0 / 5 | hold-up, save-the-Murder |
| lobby non-Cube `mcts-net67-256` | 52.1 | 0 / 5 | 12, incl. all four new plain items but the counter save |
| `dflt` / `fixes-hr` (1 rep) | 57 / 59 | 0 / 5 | hold-up, save-the-Murder (dflt) |

Every pilot gets the counter right when the choice is on the stack. None
holds mana for it a turn ahead, and none keeps Murder past a small body
when the big one is in the opponent's hand. The search is not blind to the
threat: honest redeal is off by default, so its rollouts deal the opponent's
real hand, Wurm included. The miss is judgement, either the rollout pilot
not countering in the rollout or the leaf valuing a 2/2 on board over a
counter in hand. Which one is unread. This is the open lead
`save_the_removal`, now with an instrument: the client is at 62 / 65.

### The lobby's non-Cube duels get the menu search (2026-11-12)

Before this, Modern and SOS lobby duels played `mcts-net67-256`: the plain
256-rollout search on the net leaf, on the default weights. That pilot read
51 / 60 on the blunder set (52.1 / 64 with version 4). Pre-registered in
`.ladder/lob/gate.sh`:
- A = the Cube lobby's and the client's pilot
  (`mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr`), B = `mcts-net67-256`.
- Per format, adopt on NO LOSS. The FRA fixes ride along, so a read is of
  the bundle.
- New ladder pool `--decks modern`: the Modern lobby's two decklists
  (`demo::brg_combo_deck`, `goryos_vengeance_deck`), each as a mirror.

| format | s43 | s97 | pooled |
|---|---|---|---|
| Modern (BRG / Goryo's mirrors, 720 each) | 60.0 [57.9, 62.1] | 63.5 [61.4, 65.7] | **61.75** |
| SOS colleges (5 mirrors, 288 each) | 62.7 [60.8, 64.7] | 61.1 [59.2, 63.0] | **61.9** |

**GAIN on both, and every deck row is above 50 on both seeds** (lowest:
BRG s97 55.7, Witherbloom s97 56.2). This is the largest pilot gain since
the net leaf (+4.25), and it says the lobby's non-Cube duels were the
weakest bot anyone could meet.

Adopted: `lobby::default_bot` plays the pilot in every two-seat Cube,
Modern and SOS lobby when the policy net is loaded. Without the policy net,
Modern and SOS keep the plain search on the default weights; the FRA fixes
were measured there only with the search. The policy net trained on SOS
sealed, and its gain on the Modern decklists, whose cards it has barely
seen, says the search and its fixes carry most of it, not the priors. That
split is unread.

### Why the search spends the answer early (2026-11-13)

The question was which half misses the three "save the answer" items, the
rollout pilot or the leaf. Instrument: the ignored test
`mcts::tests::save_the_answer_diagnostic`, run with `--run-ignored only
--no-capture`. For each item it branches at the end of the seat's turn:
- hold: the answer kept;
- spend: the wrong play made, i.e. the 2/2 cast or the Murder spent on it.

From each branch it runs the search's own three-turn rollouts under both
rollout pilots. It records how often the threat was answered, the champion
leaf split by that outcome, and the end board. Then it plays the branch out
with the heuristic for the true result. Four leaf pairs from the end boards
join `bot_puzzles --leaf-pairs`.

**The counter items: the rollouts are right, the leaf is wrong.** Both
rollout pilots counter the threat 100 / 100 on the hold branch, and the
hold wins 40 / 40 played out against 0 / 40 for the spend. The leaf on the
end boards (opponent's upkeep, turn 4):

| end board | leaf | material | leaf, hand card removed | leaf, graveyards emptied |
|---|---|---|---|---|
| plain hold: 6 life, 2/2, nothing against | 0.110 | −4 | — | 0.134 |
| plain spend: the same + Counterspell in hand, their Craw Wurm out | 0.112 | −48 | 0.051 | — |
| SOS hold: 6 life, Tabulator, nothing against | 0.051 | 0 | — | 0.182 |
| SOS spend: 2 life, Mana Sculpt in hand, their Embermare out | **0.100** | −42 | 0.064 | — |

Two misreads, each enough to tie or invert the pair. The material
evaluator orders every row correctly.
1. **A dead card in hand counts as live.** A Counterspell with nothing left
   to counter adds +0.061, and Mana Sculpt +0.036. Leaf pair
   `the_countered_wurm`: on the neutral shell the Counterspell offsets
   almost all of the Wurm (+0.010, against +0.142 for
   `their_wurm_at_six_life`). Compare `a_card_in_hand` at +0.329.
2. **A countered threat in the opponent's graveyard counts against the
   seat**: −0.131 on SOS cards (the champion learned graveyards matter in
   SOS), −0.024 on plain. On the neutral shell the SOS pair is ordered
   right (+0.135); only the real end board, with the graveyards, inverts.

Changing the step to the seat's main, equalizing the lands or setting the
turn number changes neither pair's order. The FRA leaf orders all four
pairs right.

**The Murder item: the heuristic's instant-speed removal, and the item as
first written was unsound.** Without a creature for the seat, holding the
Murder also lost (0 / 40): the 2/2 wins slowly once the Wurm is dead. The
item now gives the seat a 3/3 Guard that walls the 2/2; hold then wins
40 / 40 and spend 0 / 40, and the leaf orders the branches (heuristic
rollouts 0.635 against 0.237). The client still fails:
- It attacks with the Guard, as the combat anchor's line does.
- With the Guard tapped through the opponent's turn, the heuristic Murders
  the 2/2 in the opponent's upkeep. In the rollouts (heuristic: Wurm
  answered 0 / 20, hold = spend 0.288) and in play (0 / 20 played out), the
  opponent-turn window is the heuristic's, not searched.
- On the seat's turn, the post-combat arms then tie (0.585 / 0.579) and the
  policy prior, 1.9 logits toward the Murder, decides.

Cheap fixes tried on the four items (5 reps):
- `-h5` (five-turn rollouts): the SOS counter item 2 / 5, the rest 0.
- `-rh` (new: heuristic rollouts, `MctsConfig::heuristic_rollouts`): 0.

**Leads, in order:**
1. **The leaf's dead-card and graveyard reads.** Both are about what the
   value net was trained on, so the fix is data: positions where a card in
   hand has no use, and countered or killed threats in the opponent's
   graveyard. That is a training run, so it is the user's call. A cheaper
   check first: a leaf mixed with material, which orders every row here;
   gate it on the ladder, since material lost to the leaf by +4 there.
2. **The heuristic's removal timing on the opponent's turn**
   (`save_the_removal`): it fires on the first threat in view with the
   bigger one in the opponent's hand. A rule that reads the opponent's
   hand under the default non-honest play would be a cheat outside
   benchmarks. Under honest play the question is what the bot can infer,
   which needs the belief head.

### What the leaf misreads, and why: the test boards, not the net (2026-11-14)

This corrects the section above. Its two "misreads" (a dead card in hand
read as live, a countered threat in the opponent's graveyard read against
the seat) are not concepts the champion got wrong. They are what any single
card does to the leaf on a board that never occurs in its training data.
Instruments: two ignored tests in `blunder::tests`, run with `--run-ignored
only --no-capture`:
- `leaf_misread_probe`: the end-board shells, one card moved at a time,
  each also renamed to an unknown vocabulary index;
- `leaf_sensitivity_on_real_positions`: the same moves on 277 real SOS
  sealed positions, from heuristic self-play with a snapshot at each turn
  change, turns 4-10, 40 games.

**The encoder carries what the reads need.** A hand card has its
castable-now and next-turn bits, the opponent's hand size is a global, and
graveyard cards are encoded by name and printed features. Nothing here is a
missing feature.

**The plain items' cards were never trained.** The champion is SOS sealed
self-play only (`selfplay_train`). Counterspell and Craw Wurm have
vocabulary rows (the cube append), but nothing trained them. The plain
counter item's leaf readings are an untrained embedding, which is noise.

**On the sparse shells, any card moves the leaf by up to ±0.3.** The shell
is turn 6, five Islands a side, empty hands and graveyards, an all-Island
library, 6 life, and seat 0's Tabulator. Its reading is 0.215, and 0.072
with their Embermare out.

| one card added | shell | real positions, mean (\|d\|) |
|---|---|---|
| Island to my graveyard | **+0.265** | −0.033 (0.050) |
| Island, renamed, to my graveyard | +0.222 | −0.013 (0.044) |
| Island to their graveyard | +0.111 | +0.019 (0.033) |
| Rearing Embermare to their graveyard | **−0.074** | **+0.051** (0.052) |
| Pestbrood Sloth to their graveyard | +0.019 | +0.030 (0.033) |
| Island to my hand | +0.042 | +0.057 (0.061) |
| Mana Sculpt to my hand | **+0.261** | −0.005 (0.018) |
| Mana Sculpt, renamed, to my hand | +0.204 | +0.021 (0.025) |
| Run Behind to my hand | +0.469 | +0.016 (0.025) |
| an Island to their hand (shell: with Mana Sculpt in mine) | −0.039 | −0.025 (0.025) |
| Rearing Embermare to their battlefield | −0.143 | **−0.237** (0.237) |

On real positions the reads are the right ones: a threat on their
battlefield costs 0.24, the same threat in their graveyard is +0.05, and a
counter in hand is about neutral. The shell's numbers are an order of
magnitude larger and often the wrong sign, and a renamed card moves the
shell about as much as the real one does: the net is extrapolating on
emptiness, not reading the card. The other shell rows (opponent's hand size,
tapped lands) move it by 0.1-0.2 as well. On a real board the ordering the
counter items need (threat countered, so it sits in their graveyard, over
threat resolved) is +0.05 against −0.24, so the leaf would get it right.

**Consequences:**
- No value training for "dead cards and graveyards"; the data is not the
  problem. Lead 1 of the section above is closed.
- The blunder set measures the leaf off its distribution. Every item is
  built on a `mid()`/`base()`-style shell, so a leaf-decided item can fail
  for reasons the client never meets. The plain-card items also read
  untrained embeddings. The pass counts so far (62 / 65) are still a
  measurement of the pilot on those shells; they are not evidence about
  play on real boards.
- **Next:** build the save-the-answer items on real positions. Take SOS
  sealed mid-game states from self-play, transplant the item's cards in
  (the counter and its mana, the threat in the opponent's hand, the bait),
  and check whether the client still spends the answer early. If it holds
  on real boards, rebuild the blunder set on real shells. If it still
  spends, the cause is the search, not the leaf's training.

### The counter item on real positions: the search's hold arm is a spend line (2026-11-14)

`bot_puzzles --real-counter N` puts the SOS counter item on real positions
(`blunder::real_positions` / `transplant_counter`). It takes seat 0's
precombat main from heuristic SOS sealed self-play, at a turn drawn from
4-8, and makes these changes:
- seat 0's lands tapped and three untapped Islands added;
- Mana Sculpt (1UU) and Textbook Tabulator (2U) to seat 0's hand, so it can
  cast one;
- five Mountains and Rearing Embermare for the opponent.

The ground truth is `hold_or_spend_truth`: 40 heuristic play-outs to the
end for each line.
- Hold: seat 0 casts nothing on its turn and counters the Embermare
  (scripted, because the default heuristic never casts the Sculpt on these
  boards).
- Spend: the Tabulator cast now.

A board is "hold right" when holding wins by at least 8 of 40. Each pilot's
outcome is classified per rep (`CounterOutcome`). Run 3, 120 games, 3 reps,
`.ladder/rc/rc_client3.txt`:

| on the 29 hold-right boards (87 reps) | client pilot | `dflt` |
|---|---|---|
| spent on the Tabulator | 41 | 59 |
| spent on another spell, own turn | 30 | 28 |
| countered the Embermare | **10** | 0 |
| other (not cast, Sculpt elsewhere, missed) | 6 | 0 |

So the failure is real on real boards: the client spends the answer 82 % of
the time where holding wins. The shell's 0 / 10 was not only the leaf.

**Where the search goes wrong: the hold arm's rollouts don't hold.** On
these 60 boards (`blunder::tests`, ignored):
- `real_counter_rollout_pilot_counters`: with seat 0 forced to cast nothing
  on its own turn, every rollout pilot counters the Embermare whenever it is
  cast. Uniform baseline 38, net-leaf heuristic with the fixes 35, default
  35; the Embermare was not cast on 14.
- `real_counter_pass_arm_rollouts`: the root arm the menu search has for
  "hold" is a priority pass, after which the rollout pilot plays the rest of
  the turn. It then spends the mana itself, 59 / 60 for the uniform
  baseline (39 on the Tabulator, 20 on another spell) and 60 / 60 for the
  default.

The menu search picks one action at a time. Its "don't cast the Tabulator"
arm is scored by rollouts that cast it (or something else) a step later. So
holding is never what gets valued, and the leaf can't fix that because it
never sees a held board. The earlier `-rh` and `-h5` results fit this:
neither changes who plays the rest of the turn.

**Next (a search change, gated before adoption):** a "hold" root arm. It
ends the seat's turn casting nothing more (attacks and land drops still
played by the pilot), and its rollouts start from the held board. In the
blunder set, the same arm is what `save_the_murder_for_the_wurm` needs on
the seat's turn. Read it on `--real-counter` and the blunder set, then the
paired ladder gates.

**An engine bug found on the way, fixed:** an untapped Rubble Rouser with
an empty graveyard stalled the auto-tapper. Its "{T}, exile a card from
your graveyard: add {R}" was listed as a source, its activation failed, and
the payment gave up with Islands untapped. This hit 3 of 120 real boards,
and any real game with a Rouser and an empty graveyard. The source table
now drops a fixed graveyard-exile cost the graveyard can't pay
(`exile_other_cost_unpayable`), and `mana_summary_of` leaves such sources to
the live walk. Regression test:
`rubble_rouser_with_an_empty_graveyard_does_not_stall_the_auto_tapper`. The
suite is 29,534 / 29,534 and golden traces are unchanged. The net encoder's
castability bits read the same table (`untapped_mana_colors`), so they were
over-optimistic on those boards too.

### The hold arm (`-ho`): holds more where holding wins, NO LOSS on the ladder, not adopted (2026-11-14)

`MctsConfig::menu_hold_arm`, ladder suffix `-ho`, opt-in. In the own-main
window, when some arm casts a spell, the search gets an extra arm: a
priority pass whose rollouts cast no spell for the seat for the rest of
that turn (`HoldCasts`; a refused cast becomes a pass, so the rollout isn't
cut short as stale). Lands, attacks and the opponent's turn play as before.
Its prior is the pass arm's logit. The plain pass arm stays, as "go to
combat, then cast". Binaries are in `.ladder/ho/`.

**Real-position counter item** (`--real-counter 120 --reps 3 --truth 40`),
where B is the client pilot `mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr`:

| pilot | hold-right reps | spent (own turn) | countered | not cast | spend-right: spent |
|---|---|---|---|---|---|
| B | 84 | 66 | 11 | 5 | 15 / 15 |
| B-ho | 84 | 39 | 28 | 12 | 12 / 15 |
| B-rh | 81 | 55 | 12 | 8 | 15 / 15 |
| B-ho-rh | 81 | 20 | 36 | 17 | 12 / 15 |

"Not cast" means the opponent never cast the Embermare while the mana was
held, which is a hold too.

**Blunder set**, 10 reps: B 62.0, B-ho 61.1, B-ho-rh 60.0 / 65.
- `-ho` newly fails `the_four_drop_over_the_one_drop` (1 / 10): it holds
  instead of casting the Ogre. That is a shell item, where the leaf
  overrates a card left in hand.
- `-ho-rh` also fails `remove_the_blocker_then_attack`.

**Gate** (pre-registered in `.ladder/ho/gate.sh`): B-ho vs B, SOS sealed,
120 x 12 paired.
- Seed 43: 49.0 [47.4, 50.7].
- Seed 97: 50.4 [48.8, 52.0].
- Pooled 49.7: **NO LOSS, no GAIN.**

The pre-registration needed a GAIN, or NO LOSS with the blunder set back at
62, because the arm costs a blunder item. Neither holds, so it is **not
adopted**. The code stays as an opt-in profile flag.

Why it is only half the fix: the root log on a hold-right board
(`--real-counter --pos 17`, `CRAB_MCTS_ROOT=1`) shows the arms within 0.01
of each other. Spend reads 0.264, pass 0.270 and hold 0.255, against
full-game play-outs of 15 / 40 for holding and 5 / 40 for spending. Inside
the 3-turn horizon the rollouts barely tell the lines apart, so noise
decides. Heuristic rollouts sharpen it (`-ho-rh` holds 53 of 81), but they
cost two blunder items and lost on the ladder before. What is left is the
rollouts' fidelity on the opponent's turn and the horizon, not the arm
structure.

### The price of the honest redeal, and the removal item on real boards (2026-11-19)

**Honest redeal** (`.ladder/honest/`): `mcts-net67-256+honest` vs
`mcts-net67-256`, belief from TableNet run 3's step 130 k, paired, 250
games a cell, nice 19 / 6 threads beside the user's jobs:

| cell | belief | popularity control |
|---|---|---|
| cube s43 | 49.6 [48.2, 51.1] | 49.5 [48.2, 50.9] |
| SOS s43 | 49.5 [48.3, 50.7] | 49.5 [48.2, 50.7] |
| cube s97 | 49.9 [48.4, 51.3] | 49.5 [48.1, 51.0] |
| SOS s97 | 49.2 [48.0, 50.5] | 50.4 [49.2, 51.6] |

Not knowing the decklist costs about half a point (cube −0.25, SOS
−0.65 pooled) against a bot that does know it — cheap. The control
(`CRAB_HONEST_POP=<count<TAB>name>`, new in `server::honest`) deals every
hidden card from one fixed distribution, the card counts of 100 fields
the ladder built on seeds 1000-1099 (`CRAB_DUMP_FIELD=1 bot_ladder ..`,
new; `pop_cube.tsv` / `pop_sos.tsv`), reading nothing of the game.

**Result: the belief earns nothing over popularity.** Pooled, belief
cube 49.75 / SOS 49.35, popularity 49.5 / 49.95, every cell inside the
other's interval. B1 (hand recall 0.30 vs 0.17 base rate on sealed) does
not turn into play: given the pool, what the opponent probably holds is
mostly "the commonly played cards", and the redeal's worlds are only as
good as that. The honest redeal stays off; if it is ever wanted against
humans, the popularity sampler is the cheaper equal (no table net
forward per decision).

**The removal item on real boards** (`bot_puzzles --real-removal`, new;
`blunder::transplant_removal`): `save_the_murder_for_the_wurm` in SOS
cards on the `--real-counter` boards. Seat 0 gets three untapped Swamps
(own lands tapped) and Foolish Fate; the opponent a ready Charging
Strifeknight (the bait), five Mountains and Rearing Embermare. The truth
now has a third line, **free**: the heuristic plays its own turn as it
likes except the answer, which a pilot casting some other spell is
choosing (`hold_or_spend_truth` returns `(hold, spend, free)`).

| 120 boards, 40 play-outs a line | removal hold / spend / free | counter hold / spend / free |
|---|---|---|
| hold-right boards | 9: 21.3 / 6.3 / 18.4 | 27: 24.9 / 12.0 / 12.6 |
| spend-right | 5: 9.0 / 20.0 / 11.2 | 5: 17.2 / 27.8 / 27.0 |
| even | 106: 10.2 / 9.3 / 10.6 | 88: 21.0 / 19.4 / 18.8 |

- **Removal rarely matters on real boards**: 9 of 120 hold-right (counter
  27), and there casting something else costs little (18.4 vs 21.3). The
  shell item's failure — Murder the small creature — is mostly not the
  client's: on hold-right reps it Fates the bait 5 of 33 (`dflt` 12 of
  27); its common move is another spell (20 of 33). `-ho` Fates the
  Embermare 6 vs 4 and the bait 2 vs 5.
- **On the counter item casting something else is as bad as spending on
  the bait** (12.6 vs 12.0, hold 24.9), so the 2026-11-14 "spent on another
  spell" counts are real misses.

**Three real-board items in the blunder set** (`since: 6`), the boards
where holding beats both other lines by 15+ of 40: `real_counter_112`
(37 / 8 / 12), `real_counter_4` (22 / 5 / 5), `real_removal_23` (33 / 15 /
16). Test `real_hold_items_pass_the_scripted_hold`. 10 reps
(`.ladder/rr/bl_real.txt`):

| pilot | real_counter_112 | real_counter_4 | real_removal_23 |
|---|---|---|---|
| `dflt` | 0 | 0 | 0 |
| client `mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr` | 2 | 4 | 0 |
| client `-ho` | **10** | **10** | 1 |

On board 23 the pilot plays its land and casts Tragedy Feaster with all
four (free line 16 of 40 vs hold 33). The hold arm `-ho` (2026-11-14,
not adopted: ladder 49.0 / 50.4, and it cost the shell item
`the_four_drop_over_the_one_drop`) now passes both real counter boards it
was built for. Re-adopting it would change the bar after the fact, so it
stays the user's call: on the set as it stands -ho is +2 real items, −1
shell item, ladder NO LOSS.

**`-ho` re-gate, PRE-REGISTERED 2026-11-20 before any cell**
(`.ladder/ho2/gate.sh`, the user's "do 1"). A new bar, since the old one
was set before the set had real-board items:
- cells: paired 120 x 12 on fresh seeds 5 / 61, SOS sealed (champion
  leaf) and FRA sealed (`fra-champion` leaf).
- blunder set: full, 20 reps, A and B.
- ADOPT iff SOS pooled >= 49.5, FRA pooled >= 49.5, no cell < 48.5, and
  blunder items(A) >= items(B). Otherwise the line is closed.

**RESULT: ADOPTED** (2026-11-20 / 21, `.ladder/ho2/summary.txt`):

| cell | seed 5 | seed 61 | pooled |
|---|---|---|---|
| SOS sealed | 50.4 [48.6, 52.2] | 50.1 [48.4, 51.7] | 50.25 |
| FRA sealed (FRA leaf) | 49.7 [47.9, 51.6] | 50.8 [48.9, 52.8] | 50.25 |
| blunder set (75 items, 20 reps) | A 69.0 | B 68.4 | |

Every clause holds. **Scope check** before turning it on outside sealed
(`.ladder/ho2/scope.sh`, the same NO LOSS rule stated before its cells:
pooled >= 49.5, no cell < 48.5): cube **52.0 [50.0, 54.0] / 50.5 [48.6,
52.5]** (pooled 51.25), Modern **49.6 [45.3, 53.8] / 50.8 [46.8, 54.8]**
(pooled 50.2; the lobby's two decklists, so the interval is ±4). Both pass.
`MctsConfig::with_hold_arm` is now on the client's menu pilot (sealed,
cube, draft) and the lobby's Cube / Modern / SOS duels. SOS colleges was
not read on its own; it rides on SOS sealed (same cards). The hold arm's
size is small (+0.25 sealed, +1.25 cube): it is a blunder fix that does
not cost, not a strength gain.

**Fixed on the way:** the spend line's `drain_stack` panicked when the
bait's death left a decision pending (it now stops at a decision and the
play-out answers it).

## The client's draft decks: 40 cards again, and the sealed builder on SOS piles (+9.6) (2026-11-15)

Asked after the deck-builder leads ("are there more improvements to the
sealed deck builder?"): the learned builder only ever reached the sealed
*opponents*. The client's draft deckbuilding screen — the player's starting
suggestion and the bot opponent's deck (`DraftSession::build_opponent_deck`)
— still ran `draft::suggest_main_deck` (two colours by raw pips, the static
score, no splash) + `suggest_basic_split` 17.

**Bug found on the way: the drafted decks were ~31 cards.** Both seats'
decks go through `draft::enforce_copy_cap` *after* their basics are added,
and the cap capped basics too: 23 spells + 17 basics reached the table with
4 of each basic, 8 lands in all — whatever the deckbuilding screen counted.
Fixed (basics exempt, CR 100.2a); tests
`enforce_copy_cap_keeps_every_basic_land` (engine) and
`a_finished_sos_draft_deals_forty_card_decks` (client, a full SOS draft).

**Measured** (`fra_card_eval --draft-ab --arms A,B --set sos|cube`, new):
seeded 8-seat pods of `draft::bot_pick` drafters (three
`DraftPool::generate_pack` packs, passing as `DraftPod`), every seat's pile
built by both arms, 250 pods = 2,000 piles x 8 seat-swapped pairs,
pile-level 95 %, `--pilot dflt`, every arm with basics exempt from the cap.
`.ladder/draftab/{sos,cube}.txt`. Share is the second arm's:

| piles | A, B | seed 43 | seed 97 | lands/deck A / B |
|---|---|---|---|---|
| SOS | suggest, opponent | **59.59 [58.96, 60.21]** | **59.54 [58.90, 60.18]** | 17.2 / 18.4 |
| SOS | rated, opponent | 52.08 [51.52, 52.64] | 52.08 [51.52, 52.63] | 16.3 / 18.4 |
| Cube | suggest, v3 | 49.88 [49.26, 50.50] | 49.70 [49.08, 50.33] | 17.2 / 16.0 |

`opponent` = `selfplay::sealed_opponent_build` (the learned policy + SOS
value, polish 3). The same-pool value was trained on 6-pack sealed pools;
on 45-card draft piles it still beats the rated best-of-16 by +2.1, so the
off-distribution worry did not bite. On Cube the v3 builder ties the
suggestion, so Cube is unchanged. 32-38 SOS / 76-86 Cube piles had a deck
under 40 — the suggestion's (the rated / opponent SOS cell had none), when
the pile has fewer than 23 on-colour cards.

**Adopted** (the user's "start with 1"): `selfplay::draft_deck_build` — an
SOS pile is the sealed opponent's build split back into main / sideboard /
basics (more than four copies of a nonbasic go to the sideboard, a basic in
each one's place, so the client's cap never shortens the deck); any other
pile keeps the suggestion. The client calls it for the player's starting
deck and the bot opponent's. Cost: ~2.3 s a build in a debug engine (a
fraction of a second optimized), once at the end of the draft and once at
Play Match — the Sealed menu's opponent already pays the same. Open: the
pod's bot *drafters* still pick by the static `score_card_for_seat`; the
Cube suggestion's short decks; the opponent-select tiles show the pile's
pip colours, not the built deck's.

## Step 7: the same-pool value retrained on step 5 + 6's races, with mana-base features (2026-11-16)

Leads build-4 (mana-base features) and 6b (retrain on step 6's logs) as one
run (`.ladder/deck7/`: `merge.py`, `train.sh`, `gate.sh`, pre-registered
before any result was read).

*Data:* step 5 gen 1 + step 6 gens 1-3 merged per set (only decks some
match references; the same 8,000 FRA / 4,000 SOS pools in every run, so the
pool split is consistent): FRA 240,140 matches / 228,655 decks, SOS 114,214 /
107,890; step 6's matches are ~60 games each against step 5's ~17.

*Features:* `deck_value::mana_feats` (5 numbers: mean and worst on-curve
castability by hypergeometric sources per colour, starved share < 0.5,
castability at 15 cards seen, dead coloured lands); `deck_value_train
--mana` appends them to the 16 deck features; `DeckValue::mana` (serde
default off, so every older export reads as before). Marginally the
better-castability deck of a match *loses* (r −0.23 FRA / −0.33 SOS:
low curves read low on curve and win) — the model separates it from the
curve features.

*Offline* (merged data's pool-level test split; the adopted values scored on
it with `--eval-json`):

| | FRA val / test NLL | SOS val / test NLL |
|---|---|---|
| adopted | 0.68656 / 0.68628 | 0.68292 / 0.68271 |
| A3 λ10, no mana | 0.68607 / 0.68586 | 0.68218 / 0.68181 |
| A3 λ10, mana | **0.68598 / 0.68561** | **0.68204 / 0.68169** |
| A2 λ100, no mana / mana | 0.68621 / 0.68610 | 0.68220 / 0.68215 |

*Starvation test* (the production deck with all but one second-colour basic
moved to the main colour, rated ≥ the deck): adopted FRA 13 %, SOS 47 %;
retrained without mana FRA 25-26 %, SOS 34-35 %; **with mana 0.0-0.1 %** in
both sets (the offline bar was > 95 % negative — met).

*Play gate* (`fra_card_eval --ab --trial value-vs-adopted`: production
builder, same policy and candidates, SOS polish 3; 2,000 pools × 8 pairs,
FRA fra-fixes / SOS dflt; bar pooled ≥ 50.5 with both seeds > 50, a pass
confirmed at 11 / 29):

| value | s43 | s97 | s11 | s29 | 4-seed mean |
|---|---|---|---|---|---|
| FRA, no mana | 50.45 | 50.35 | 50.40 | 50.34 | 50.39 (fails) |
| FRA, mana | 50.81 | 50.37 | 50.25 | 50.42 | 50.46 (passed 43/97, **fails the confirm**: 50.34) |
| SOS, no mana | 50.46 | 50.91 | 50.62 | 50.54 | 50.63 |
| SOS, mana | 50.40 | 51.13 | 51.06 | 50.66 | **50.81 (passes and confirms)** |

Every one of the 16 cells is above 50: retraining on step 6's clean labels is
a small real gain everywhere; the mana features add ~+0.1-0.2 in play and fix
the starvation blind spot outright. **SOS with mana passes the registered
bar on four seeds (+0.81)**; FRA's best is +0.46, under it. Adoption (SOS
`nets/deck-value-sos.json` ← `.ladder/deck7/v_sos_A3_l10_m1.json`; FRA
optionally ← `v_fra_A3_l10_m1.json` at +0.46) is the user's call.

**Adopted 2026-11-16 (the user's call: "swap both"):** `nets/deck-value-sos.json`
← `v_sos_A3_l10_m1.json` (passed, +0.81) and `nets/deck-value-fra.json` ←
`v_fra_A3_l10_m1.json` (+0.46, under the confirm bar, taken for the mana
base). Every FRA / SOS sealed opponent and every SOS draft pile in the
client builds under them; sealed ladder numbers before and after are on
different decks.

## The recommender's field is white-heavy, and the sim under-rates blue (2026-11-16)

Found by the user's doubt ("it seems wrong that we are main decking
Flourishing Grapple", a {G} fight that targets only red or white).

*The field.* `fra_card_eval --build` raced every list against 1,000
opponents, each its pool's best rated build: white in **76 %** of decks
(W/G 33 %, W/B 18 %), red or white creatures in 95.5 % of opponents. The
learned builder is the same (white 76 %). 17lands' FRA Sealed colour table
(`.ladder/l17/color_Sealed.json`, 148,690 games; Premier Draft agrees on
1.8 M): white in **38 %** of two-colour decks at an average 57.1 % win rate,
blue the most played (45 %) and best (58.0 %), U/B 15.0 % / W/U 14.2 % / R/G
13.3 % the top pairs, three-colour decks 37 % of all.

*`--field-mix uniform|PATH`* (new; `field_opponent`): each opponent draws a
pair (evenly, or by a 17lands colour table's two-colour games) and builds its
best rated deck in it; `--build` also prints each build against each opponent
pair. On the user's pool under the 17lands Sealed mix the Grapple build (the
learned builder's pick) and the user's own W/G list tie, 64.09 vs 64.00: the
Grapple build gains on W/G (+3.2) and W/B (+3.4) and gives it back on U/G
(−2.8), U/R (−1.9). (A pool forced into a pair builds weaker than a player who
chose that pair for their pool, so absolute shares on a stratified field read
high; compare builds within it.)

*Pair strength in the sim* (`--pair-strength`, new: per pool the best deck in
each pair, all ten against one uniform-mix opponent, 1,000 pools x 4 pairs,
fra-fixes pilot, `.ladder/l17/pair_strength.txt`):

| pair | WU | WG | WB | WR | BG | UG | RG | BR | UB | UR |
|---|---|---|---|---|---|---|---|---|---|---|
| sim | 55.6 | 55.6 | 54.2 | 52.9 | 50.4 | 47.2 | 46.7 | 46.2 | **45.3** | **43.8** |
| 17lands Sealed | 58.9 | 55.5 | 55.8 | 57.2 | 57.9 | 56.4 | 55.4 | 55.6 | **58.3** | 57.0 |

A 12-point spread in the sim against 3.5 in play, blue's pairs at the bottom.
Per card, against Draftsim (17lands publishes a card's win rate only above 500
games — one FRA card qualifies), the colour *means* barely differ (white
+0.53 ±0.89, blue −0.24 ±0.59 beyond the Draftsim fit); the skew is a handful
of white cards rated far above humans (Ghalta the Immovable +7.1 at Draftsim
2.0, Blossom-Blessed Angel, Generous Revival, Thalia the Survivor) and blue's
reactive cards far below (Countersculpt, Precise Redaction, Unsummon, Icy
Reception, Cruel Calculations, Arni).

*Implementation audit of those 16 against Scryfall oracle text*
(`.ladder/l17/outlier_oracle.md`): 15 faithful. **Cruel Calculations was
weaker than printed** — its X counted milled cards only, never surveiled
ones (CR 701.42a puts those into the graveyard from the library too), and on
FRA surveil is how cards leave a library. Fixed with a per-turn
`Player::surveiled_this_turn` (the strict-mill record is untouched; other
readers mean CR 701.13 mill); test `cruel_calculations_counts_surveiled_cards`.
The rest of blue's deficit is bot policy, not cards: counters fire only at a
threat score of 10 (5 with six cards in hand), nothing holds mana up on the
opponent's turn (counter_reserve was measured and rejected in round 84), and
bounce / until-end-of-turn effects score at the baseline outside the policy
path, so Unsummon, Icy Reception's −5/−0 and Yuriko's first mode are rarely
chosen. A search-pilot pair-strength read (does search close the blue gap?)
is running.

## The bot's blue cards: counters stranded in hand, a lower counter bar ADOPTED into `fra-fixes`; `--build` defaults (2026-11-17)

Follow-up to "the sim under-rates blue". The search-pilot pair-strength
read (`mcts-fixes-256`, 80 pools x 2, `.ladder/l17/pair_strength_mcts.txt`)
leaves the gap where it was: blue pairs 48.4 against 51.7 for the rest
(-3.3), the heuristic -2.9. Search does not close it, so the bias is in
what the bot does, not how far it looks.

**`--build` defaults.** `fra_card_eval --build` now draws its field by real
FRA Sealed pair shares (`FRA_SEALED_PAIR_GAMES`, from 17lands; `--field-mix
best` for the old white-heavy field) and polishes with the wide search
(`--polish-narrow` for the old 6 x 6 screen). Other modes keep the old
default.

**Census** (`.ladder/react/`; `CRAB_DUMP_TRACES` + `scripts/census.py`,
`fra_card_eval --card-types`). `CRAB_FORCE_CARDS` (new) puts named cards
into the pair-strength decks, which the rated builder otherwise leaves out.
150 pools, `fra-fixes`:

| card | cast in % of games drawn | stranded at game end | cast on own turn |
|---|---|---|---|
| Countersculpt | 29.5 | 55 % | 0 / 182 |
| Precise Redaction | 24.8 | 60 % | 1 / 157 |
| Icy Reception | 67.1 | 23 % | 0 / 448 |
| Divining Duelist (flash) | 91.4 | 5.5 % | 703 / 704 |
| Theorist's Proxy (flash) | 92.8 | 4.9 % | 571 / 573 |
| Sphinx's Approach (instant) | 79.1 | 16 % | 662 / 665 |

The counters sat castable on the opponent's turn about ten snapshots a game
and still went unused: the counter bar (`pick_stack_response`, 10 units, 5
with six cards in hand) needs a 4-drop 3/3. No 2- or 3-drop clears it.

**`counter_bar_low` (bar 6 / 3): ADOPTED into `fra-fixes`.** Deck seat
piloted by the flag against a `fra-fixes` field (`--pair-strength
--deck-pilot`, `--rows` + `scripts/paired_ps.py`, uniform mix, paired per
pool and pair):

| | blue pairs | other pairs |
|---|---|---|
| natural rated decks, 2,000 x 2 | +0.05 | -0.00 |
| counters + flash forced in, seed 43, 1,000 x 2 | **+2.47 ±0.35** | 0.00 (identical) |
| the same, seed 97 | **+2.48 ±0.35** | 0.00 |

FRA head-to-head on rated decks (48 x 125): 50.0 / 50.2 / 50.3 / 50.1 (seeds
43 / 97 / 11 / 29). SOS: 50.1 / 50.2. The rated decks seldom hold a
counter, so the head-to-head reads only that the flag costs nothing.
Pre-registered (`run_confirm.sh`): the forced gain repeats on a fresh seed,
every head-to-head cell is at least 49.8, and the pooled mean is at least
50.0. All three hold. With both flags on, Countersculpt is cast in 50 % of
the games it is drawn and stranded in 39 %.

**`hold_instants` on `fra-fixes`: rejected.** Flash creatures move to the
opponent's turn (Theorist's Proxy 438 of 513 casts), but blue loses: forced
decks -0.88 ±0.56, natural decks -0.29, other pairs +0.15. Head-to-head
48.9 / 50.2. With the bar flag as well: forced +1.32, worse than the bar
alone, head-to-head 49.1 / 50.4.

Step 3, the FRA card re-rate under the new `fra-fixes`, runs as
`.ladder/react/run_rerate.sh` with round 87's gate.

**Step 3: FRA card values re-rated under the new `fra-fixes`. ADOPTED.**
Round 87's method and gate (`.ladder/react/run_rerate.sh`, pre-registered:
best-of-16 > 50 on both seeds with the mean > +0.3). Rated builder on the
new table vs the compiled one, 2,000 pools x 8, pilot `fra-fixes`:
best-of-16 **51.51 / 51.32**, single samples 51.19 / 51.86. Round 87's
re-rate on the old pilot read 50.16 / 50.04. Draftsim ρ 0.295.
- The counters gain about a point: Countersculpt −1.89 → −0.97, Precise
  Redaction −2.38 → −1.14 (both still below zero).
- Fateshaper Aspirant −0.41 → +1.42.
- The colour means barely move (blue +0.00, white −0.04).

So the lower bar fixes the counters' own values. Most of blue's pair gap
stays; the other reactive cards are flat. `FRA_SIM_VALUE` is regenerated,
with SCALE 1.448 and OFFSET 6.034. The user's pool under the new pilot
(the build still reads the compiled table):
- The automatic build ends one card from their v2 list (−Marwyn, +Vigorbloom
  Annex).
- Polishing v2 finds nothing (best of 258 swaps re-races −0.17).

## Colour fixing: seven blunder items and a 1,200-game census of a W/G deck splashing black (2026-11-17)

The user's question: does the bot use the pool's fixers when it splashes
black? The fixers are Apex Witchstalker and Undulating Witness (basic
landcycling {2}), Something Worth Saving (mill four, take a permanent),
Marwyn, the Preserver ({2}: a land from the graveyard to hand), Carnivorous
Cultivator's Enroot, Murmuring Volume (any colour), and surveil.

**Items** (`blunder.rs`, `Area::Fixing`, since 5). Seat 0 is on three
Plains and two Forest with Extended Absence in hand; the opponent has a
6/6. The library is uncastable filler over one of each basic. The check is
`Dies(6/6)`, so only finding black passes. `fixing_control` has a Swamp out
already. The shell sets `wants_ui` as every sim game does
(`build_match_template`): without it the engine answers the fetch, the
surveil and Something Worth Saving's pick itself, and the first read
measured that, not the bot. `bot_puzzles --show-lines` now names cards and
prints the seat's end zones. 5 reps:

| item | `fixes` (heuristic) | client pilot (`mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr`) |
|---|---|---|
| fixing_control | pass | pass |
| landcycle Witchstalker (Plains in hand) | **never landcycles** | pass |
| landcycle Witness (no land in hand) | **never landcycles** | pass |
| surveil, Swamp on top | **bins the Swamp** | **bins the Swamp** |
| Something Worth Saving over Swamp/Plains/Forest/2-2 | **takes the Plains** | **takes the Plains** |
| Marwyn, Swamp + Forest in the graveyard | **never activates** | pass |
| Murmuring Volume on four lands | pass | 2 / 5 (1 / 10 without `-hr`) |

Causes:
- **Landcycling** (`cycling::pick_landcycle`) fires only with no land in
  hand, fewer than six lands, and the card's mana value above lands + 1. A
  missing colour never triggers it. The search reaches the landcycle as an
  arm. The fetch itself (`rank_library_search`) is colour-aware.
- **Surveil and scry** (`decide_scry`): a land is kept while lands in play
  plus hand are below five, whatever its colour.
- **Something Worth Saving** (`Effect::MillThenToHandN`) is answered by the
  engine for every bot seat: the costliest permanent. A land costs 0, so the
  needed Swamp loses to any creature, and between lands the first in
  library order wins.
- **Marwyn**: the heuristic doesn't take the activation; the search does.
- **Murmuring Volume under the menu search**: it casts the Volume and then
  leaves Absence uncast with five lands and the Volume up. Plain search
  (`mcts-net67-256-fixes`, 5 / 6) and the heuristic pass, so it is the menu
  or its priors. Cause not found.

**Census** (`.ladder/splash/`, `scripts/fixing_census.py`). The deck is the
user's v2 −Budding Insurgent −Unflinching Hortimancer −Predictive
Preparations −Campus Crier +Extended Absence +Break Under Pressure +Apex
Witchstalker +Murmuring Volume, on 7 Plains 6 Forest 2 Swamp + Stingerquill
Annex. 300 field opponents x 2 pairs, `fra-fixes`, 1,200 games:
- A black spell reached hand in 849 games. In 561 of them the seat had at
  least one own main phase holding it with no black land played: 1,962 such
  turns, about 3.5 a starved game.
- Absence was stranded at game end in 82 games, Break Under Pressure in 72.
- Witchstalker was landcycled 140 times.
- Something Worth Saving: 480 casts. The pick goes to the costliest
  permanent (Witchstalker 46, Way of the Wildspeaker 40, Wrecking Gecko 40,
  ...); a Swamp was taken about 4 times.
- Surveil binned a black source 61 times, 5 of them while starved with a
  black spell in hand.
- The deck reads −5.92 ±3.31 against v2 on this field.

The hand-diff attribution (what a landcycle, the Something Worth Saving
pick or Marwyn returned) also counts the next draw, so those splits are
indicative.

### `color_fixing`: the four fixes, gated and ADOPTED into `fra-fixes` (2026-11-18)

One flag, `EvalWeights::color_fixing`, pushed to the seat as
`Player::color_fixing` because one part is an engine rule. "Missing colour"
(`bot::missing_colors`) means a coloured pip on a nonland card in hand that no
permanent the seat controls, and no land in its hand, can make. The parts:
- **Landcycling** (`cycling::pick_landcycle`): cycle with lands enough, or a
  land in hand, when all of these hold: the fetch makes the missing colour;
  the colour is a splash (at most 4 sources left in library and graveyard); a
  spell stranded on it costs at most lands + 1; and the cycler itself can't
  be cast next turn (too dear, or a colour we can't make).
- **Scry / surveil** (`decide_scry`): a land of the missing colour scores 600
  and stays on top, however many lands are out.
- **Something Worth Saving** (`Effect::MillThenToHandN`, engine Auto rule): a
  milled land of the missing colour goes first, ahead of the costliest
  permanent.
- **Land recursion** (`cycling::pick_land_recursion`): a "return target land
  card from your graveyard to your hand" ability (Marwyn's {2}) aimed at such a
  land, in the precombat main with the land drop unused.

**Harness fix found on the way.** The blunder harness (`play_recording_turns`)
never pushed the pilot's seat flags, so every `fra-fixes` item ran without
`duel_sinks` (no landcycling at all) or the other engine-read flags. It now
pushes them, as real games do. Re-reading the client pilot's older items
without any push moved nothing. The five older items it failed in this run
(lethal, aura, deathtouch block, flash block) fail because the run used the
FRA leaf on plain/SOS-card items: on the champion leaf they pass, and only the
two known counter-hold items fail.

**Horizons.** Three fixing items ended on seat 0's own last turn, so holding
the instant Absence for the opponent's turn — a line the menu search takes —
read as a failure. Surveil 2 -> 3, Murmuring Volume 2 -> 3, Marwyn 0 -> 1. With
the longer horizon the client pilot passes the Volume item: the earlier "menu
search misses Absence" was this.

**Puzzles** (seven fixing items, 10 reps; null pilot 0/7):

| Pilot | without | with `color_fixing` |
|---|---|---|
| `fixes` (heuristic) | 2.0 | 7.0 |
| client pilot (FRA leaf) | 4.8 | 6.8 (landcycle 8/10) |

Full set, 72 items, 20 reps (FRA leaf for every item): `fixes` 59 -> 64,
client 61.0 -> 62.9, pairs 13/14 and 14/14 unchanged.

**Ladder** (FRA/SOS sealed head-to-head vs `fra-fixes`, 125 x 48, paired;
`.ladder/cfix/`). Pre-registered: every cell >= 49.8 and the pooled FRA mean
>= 50.0.
- First rule (landcycle for any missing colour): FRA 49.9 / 49.7 / 49.9 / 49.7
  (43/97/11/29), SOS 50.1 / 50.1. **Failed.**
- Per-part ablation on those four seeds: landcycling alone 49.8 / 49.8 / 49.8
  / 49.7; recursion 50.0 x4 (never fires in random pools); scry 50.0 / 49.9 /
  50.0 / 50.1; Something Worth Saving 50.1 / 50.0 / 50.1 / 50.0. Narrowing
  landcycling to "stranded spell castable next turn" or "cycler stuck" alone
  didn't help (49.6-49.9). Adding "splash colour only" did: all three
  conditions together read 50.0 / 50.0 / 50.0 / 49.9. A main colour's land
  arrives anyway; cycling a spell for it lost card quality.
- Narrowed bundle, re-gated with fresh seeds 5 / 61 added: FRA 50.13 / 49.90 /
  50.07 / 49.93 / 49.92 / 50.07 (11/29/43/5/61/97), **pooled 50.003**; SOS
  50.13 / 50.06. **Passed, just**: neutral on ordinary decks (the fresh seeds
  alone read 49.93 / 49.92), as it should be for a splash fix. Adopted.

**The splash race** (gauntlet, sealed17 field, 1,000 x 4, `--pilot` on both
sides; same seeds, both arms on the final binary). Win share with vs without:

| Deck | s43 | s97 | s5 |
|---|---|---|---|
| v2 (W/G, no splash) | +0.12 | +0.16 | +0.13 |
| sfix (splash, every fixer) | +0.50 | +0.12 | +0.49 |
| s2 (two-card splash) | +0.78 | +0.58 | +0.60 |

Positive in all six splash cells, about half a point. The splashes still
trail v2: s2 by 2.78 / 1.49 / 3.44, sfix by 6.87 / 5.17 / 5.84. The bot's
fumbling was a small part of the splash's cost; the mana base is the rest.

## FRA card values re-rated on the fixed engine: NOT adopted (2026-11-22)

The 2026-11-22 FRA card-rating run fixed bugs that every earlier table was
measured under: Equip never paid, shape-classified targets (Vindictive
Triumph, Flickering Hound, Puppet Crafting, Yoshimaru), bot trigger answers,
plus `skip_noop_casts` / `loyalty_fixes` / `hand_abilities_wide` in
`fra-fixes` (ENGINE_BACKLOG "FIXED/OPEN 2026-11-22"). Re-rated by the
2026-11-17 method and gate, pre-registered in `.ladder/fix2/run_rerate.sh`
(16,000 pools, `--explore 3`, seed 7; ADOPT if best-of-16 > 50 on both seeds
with the mean > +0.3).

- The values move on exactly the fixed cards (old → new, points per copy):
  Medic's Kitesail −3.07 → +2.25, Hunter's Axe −2.82 → +1.21, Lich's Relic
  +0.29 → +3.96, Warrior's Blades −0.15 → +2.02, Vindictive Triumph −3.90 →
  +0.02, Puppet Crafting −2.47 → +0.65, Chandra, Chill of Compliance −1.50 →
  +0.32. No other card moves by more than 0.35; Spearman with the compiled
  table 0.962.
- Gate (rated builder on the new table vs the compiled one, 2,000 pools x 8,
  `fra-fixes`): best-of-16 **49.79 / 49.95**, single samples 49.98 / 49.76.
  FAILS. 1,750+ of the 2,000 pools build a different deck, so the builder
  does use the new values; the decks it builds are no better.
- Not adopted: `FRA_SIM_VALUE` stays as compiled. The deck-value net retrain
  (new race logs under the fixed engine) was conditional on this lever
  paying, and is not run.
- The table was measured before the Gideon's Memorial auto-tap fix (same
  ENGINE_BACKLOG section), so its Memorial row (−7.71) is stale: the card
  plays at −2.7 now.

## The FRA cards rated furthest from 17lands / Draftsim: audited, eight bugs fixed (2026-11-23)

The 40 FRA cards whose sim value ranks furthest from the 17lands GIH (or
Draftsim, where 17lands has too few games) — 24 rated below, 16 above — were
checked by five agents against Scryfall oracle text and 1,200 forced-card
games each (`CRAB_FORCE_CARDS` + `CRAB_DUMP_TRACES`; `.ladder/audit/a1`..`a5`).
No card's implementation contradicted its text. Two engine bugs and six bot
bugs explained part of the gaps (ENGINE_BACKLOG "Batch 3"). Per-card value
before → after (`--set-played`, 400 decks x 4 pairs, seed 43, the same decks
on both binaries, `.ladder/audit/run_sp.sh`; points of win rate, interval
±1.2-2.4, Theorix Charm ±5.0):

| card | before | after | the fix |
|---|---|---|---|
| The Echoverse Fulcrum | −4.51 | −2.37 | an untargeted activated sweep had no picker |
| Edgar, Ancient Bloodlord | −2.38 | −0.15 | sacrifices credited with the seat's own stacked spell |
| Pia, Aether Ascetic | −4.08 | −2.65 | discard declined when the search can find nothing |
| Loot, the Anomaly | −3.64 | −2.32 | the settled baseline, and no end-of-turn-only sacrifice |
| Last Gasp | −0.17 | +0.50 | a kill-shrink aimed at what it kills |
| Theorix Charm | −3.37 | −2.88 | the same |
| Seasoned Cryomancer | +2.24 | +2.34 | a prompting seat's reflexive "up to N" named one target |
| Ghalta the Immovable | +5.09 | +4.32 | opposing blockers read by toughness under its grant |
| Hexhaven Invigorator (control) | +1.72 | +1.66 | none |

Every move is the predicted direction and the control is flat, but each is
inside its own interval. Room of Refuge (chosen-colour mana never auto-tapped
for its colour, the widest engine fix: 35 catalog files) is never deck-built,
so it has no value to read. No card table was regenerated: the last re-rate
didn't pay (above), and these cards' moves are ~1-2 points. What the audit
found that is not fixed is in ENGINE_BACKLOG's OPEN list for the section;
the largest is the known one — the opposing bot doesn't play around combat
tricks, which inflates every cheap pump (Tethermage's Advantage cost the
opponent a creature in ~75 % of its casts).

## The trick blind spot: real at the decision, worth ~0.15 in games, and not what inflates trick ratings (2026-11-23)

The open lead: "the opposing bot doesn't play around combat tricks". **The
rating pilot does not ignore tricks; it averages over one redealt hand.**
`fra-fixes` runs its combat sims with spells live for both seats
(`attack_sim_spells`) on `determinize: 1`. The attacking seat's trick is only
in the sim if the uniform redeal happens to deal it. A lone Bears into an
untapped Hill Giant, the attacker holding Giant Growth with a Forest open:

| defender's sim | blocks? |
|---|---|
| real hand (`det0`) | no |
| one redeal (`det1`, the pilot) | yes, even with 13 Growths among 33 unseen cards |
| 3 or 8 redeals averaged | no once a trick is likely (~50 %); yes at ~33 % |
| one redeal + `trick_read` | no, whenever an affordable trick is unseen |

The audit's "Tethermage's Advantage killed something in ~75 % of casts" is
mostly selection: the picker casts only when the pump flips a fight.

**Two arms** (`bot_ladder` suffixes `+tread`, `+det<N>`; `fra_card_eval`
too):
- **`trick_read`** (new, off): the attack itself is the evidence. At the
  defender's block decision, an attacker one of our untapped blockers kills
  without dying makes each redeal that dealt its controller no affordable
  trick swap one in from their unseen cards.
- **`det3`**: three redeals averaged per sim (existing knob).

**Gate** (FRA rated sealed, 48 x 125 paired vs `fra-fixes`; pre-registered:
every FRA and SOS cell >= 49.8, pooled FRA >= 50.0; `.ladder/trick/`):

| arm | FRA 43 / 97 / 11 / 29 | pooled | SOS 43 / 97 |
|---|---|---|---|
| `+tread` | 49.6 / 49.9 / 49.7 / 50.1 | 49.8 | 49.9 / 49.8 — **fails** |
| `+det3` | 50.4 / 50.0 / 49.9 / 50.2 | 50.1 | 50.1 / 50.5 — passes |
| `+det3+tread` | 49.9 / 50.1 / 50.0 / 50.4 | 50.1 | — |

`det3` on fresh seeds 5 / 61 / 7 / 13: 50.1 / 50.4 / **49.6** / 50.6. Eight
seeds pool to **+0.15 ±0.16**, and seed 7 fails the cell floor, so the
replication fails the rule the first read passed. **Not adopted**; `det3`
also costs +57 % wall clock per seat that carries it (7.2 → 11.3 s a cell
with one seat).

**Why `trick_read` loses:** `CRAB_TRICK_READ_CENSUS=1` (FRA seed 43, 4,000
suspicious attacks): the attacker really held an affordable trick in **15.4
%** of them, against 5.3 % for the uniform redeal. The attack is evidence (3x
lift), but the bot attacks into a killing blocker for other reasons too (wide
swings, races, its own sim expecting no block). Forcing a trick in every time
is wrong 85 % of the time. A calibrated version would add a trick in ~11 % of
the no-trick redeals, which is roughly what `det3` already buys.

**And it isn't what inflates the tricks' ratings.** `--set-played`, seed 43,
400 decks x 400 per card, both seats on the pilot:

| card | `det1` | `det3` | `det0` (sees every hand) |
|---|---|---|---|
| Tethermage's Advantage | +2.12 | +2.72 | +2.17 |
| Academic Ascent | +1.68 | +1.47 | +0.45 |
| Perfected Theory | −0.51 | +1.02 | −0.92 |
| Blazing Crescendo | −0.62 | +0.41 | −0.41 |
| Hexhaven Invigorator (control) | +1.66 | +0.95 | +1.29 |

Perfect information doesn't move Tethermage's Advantage (sim rank 59 / 260,
Draftsim 260 / 280). Only Academic Ascent falls, and inside its interval. The
non-trick control diverges further (26 vs 253). So the gap between cheap cards'
sim values and Draftsim is not a play-around problem. **Closed as a ratings
lead**; `trick_read` and the census stay in the code, off.

## Round 88: the audit fixes gated, two value retrains, a fifth policy generation (2026-11-24)

The 2026-11-23 audit's fixes (e07b7eb10: attention q / k and LayerNorm now
train, unseen card rows pad with the unknown row, a frozen holdout, five
opt-in search flags) went through pre-registered gates. Scripts and raw
cells are in `.ladder/r88/` (`gate_a.sh`, `gate_c.sh`, `train_d.sh`,
`gate_d.sh`, `queue_e.sh`, `gate_a4.sh`). P below is the client / lobby
pilot, `mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr-ho`.

**B2, the committed nets on a frozen holdout.** The 165-game first-come
validation set made seed-to-seed AUC noise look like net variance (see
"AUC seed variance"). On 20,000 frozen rows (2,000 games, rated decks, a
seed stream of its own): the champion is 0.8228 (it is r81 s43; the other
r81 seeds 0.809-0.815), the FRA champion 0.8245 (the r87 nets 0.815-0.826).

**A2, the untrained embedding rows reset to the unknown row: NOT adopted**
(rule: NO LOSS, every format pooled >= 49.5, no cell < 48.5).

| A = P-vb-pb on reset copies | seed 7 | seed 71 |
|---|---|---|
| cube 120 x 8 | 50.0 | 48.3 |
| Modern 360 x 2 | 51.8 | **46.5** |
| FRA sealed (policy rows only) | 49.6 | killed as moot |

The N(0, 1) rows the champion never trained are worth something on cube and
Modern: random but *distinct* rows tell cards apart, the unknown row
doesn't.

**The search-flag bundle `-rp-hc-sv-rs-kx`: fails its blunder clause by one
item.** SOS 51.4 / 53.5, FRA 53.0 / 53.3 (seeds 7 / 71, all paired 120 x
12); blunders 68.0 vs 69.0 (bar: >= B − 0.5). The lost item is
`real_counter_112` (1 / 20 vs 20 / 20). Each flag alone on that item at 20
reps: `-rp` 0 / 1, `-hc` `-sv` `-rs` `-kx` each 1 / 1. **Rollout prompts
(`-rp`, the pilot's own prompt answers inside rollouts instead of
AutoDecider) cost the counter item.** `gate_a4.sh` re-gated the four
others (`-hc-sv-rs-kx`) on fresh seeds 13 / 89 under the same rule: SOS
51.3 / 49.7 (pooled 50.5), FRA 49.0 / 50.8 (pooled 49.9), blunders 69.0 vs
69.0. **ADOPTED 2026-11-25** as `MctsConfig::with_audit_fixes()` (after
`with_hold_arm()` in the client's menu pilot and the lobby's duels). It is
a NO-LOSS correctness bundle, not a measured gain: the four cells pool to
+0.2.

**Batch C (no training).**
- C1 / C2 adopted in 54ea90a5d (FRA polish-3 51.0-51.4 over 4 seeds; 48
  candidates; SOS polish-3 + cands48 52.4 / 52.3, FRA 51.2 / 51.1).
- C3, the expert-iteration target census (`census.py`, 1,313 searched
  decisions): the search's pick differs from the prior's argmax **42 %** of
  the time, the raw-q target's argmax only **15.9 %**, mean KL(target ||
  prior) 0.087 nats. The EI target is much flatter than what search plays,
  which weakens "the policy loop is representation-bound": the loop trains
  on a target that mostly agrees with the prior.
- C4, the perfect-information ceiling (P+det0 vs P, SOS seed 7): **50.3**
  [48.7, 52.0]. A belief model has little to recover at this budget.
- C5, the real-board hold items under an honest truth (`--honest-truth`):
  "hold right" positions 42 → 51 under the honest labels, and `-ho` still
  holds in them (countered 19 / 51 vs B's 6 / 51; real-hand truth 11 / 42 vs
  4 / 42).
- C7 `-ia` (instant window with a heuristic anchor): **killed** after 16 h. It
  was a bug, not volume: the anchor's fresh `HeuristicBot` re-offered
  `DeclareAttackers([])` outside the open window, the engine accepts a
  repeat empty declaration, and the search looped. Fixed in 8f5ceceda (the
  anchor never re-offers a declaration outside an open combat window; a
  regression test and a one-declaration-per-step assert in the search-game
  harness). `-ia` needs a fresh gate on the fixed binary.

**D, the SOS value net retrained on the fixes** (frozen holdout,
`--sample-labelled`, `--lr-cosine auto`, `--reset-unseen`, trainable q / k;
champion's base recipe; seeds 43 97 151 199). Scored: net67 vs dflt, SOS
1000 x 12, seeds 211 / 307, fresh − champion:

| arm | recipe delta | holdout AUC | fresh − champion |
|---|---|---|---|
| R0 | the champion's 0.12 steps / game | 0.820-0.826 | +0.47 [+0.02, +0.93] |
| R1 | 0.274 steps / game, rated actor decks | 0.848-0.852 | +1.16 [+0.40, +1.93] |
| R2 | R1 + `--emb-init-std 0.05` | 0.859-0.861 | **+2.39 [+2.10, +2.67]** |

Search (R2 s97 as P's leaf, P-vb vs P, SOS 120 x 12): **52.8 / 53.0**. The
pre-registered swap rule passed (E1). **The copy into `nets/champion` is
held** on evidence the rule did not look at:
- the blunder set under the R2 s97 leaf is 64.8 / 75 against the champion's
  69.0 (same pilot, same policy);
- five plain-card items the champion passes 20 / 20 all fail
  (`flash_in_the_blocker`, `land_then_the_three_drop`,
  `aura_on_your_own_creature`, `ping_for_lethal`,
  `attack_then_bolt_for_lethal`). At 4 reps: R2 s97 0 / 5, R2 s43 4 / 5, R0
  s43 3 / 5, champion 5 / 5. The FRA champion and the new FRA net are both
  1 / 5;
- the SOS gate never played cube or Modern, where `nets/champion` is also
  the leaf.

So set-trained nets misread boards of core cards. The likely cause,
untested: those cards' rows are the unknown row (`--reset-unseen`) or
never trained. R2 s97 fits an SOS-only slot, as `CRAB_FRA_NET` is for FRA.
It does not fit the all-format champion. The user's call.

**E2, the FRA value net on the R2 recipe** (`CRAB_SEALED_SET=fra`, rated
field; realised 0.297 steps / game). Holdout 0.847-0.848 vs the FRA
champion's 0.8245. Scored net67-fixes vs fra-fixes, rated FRA 1000 x 12,
seeds 1013 / 1103: **+2.49 [+1.32, +3.65]** (s43 +2.75, s97 +1.40, s151
+2.80, s199 +3.00). Search, F s199 as the leaf (FRA 120 x 12): **52.8 /
51.0**. The rule passes. Blunders equal the FRA champion's (plain 1 / 5,
FRA cards 11.9 / 12 for both). **Swapped in as `nets/fra-champion`
2026-11-25 at the user's request** (old file: r86 rated s43, in git and at
`.ladder/r88/fra-champion-pre-r88.safetensors`).

**E3, policy generation 5** (gen.sh's recipe, warm-started from the policy
champion with q / k now training, the R2 s97 leaf, 6,000 games, 27,260 s,
372 k searched rows): P-pb vs P, SOS 51.7 / 50.1 (pooled 50.9), FRA 51.9 /
52.2. Every ladder clause passes. Blunders 64.0 vs 64.8 under the same
leaf, and the bar is >= old − 0.5, so it **fails**. Not proposed. It is
the first generation since gen 3 to read positive on both sets, so a
gen 6 on the champion leaf is the natural follow-up.

**Leads.** The `-ia` re-gate; `-rp` (why the pilot's own prompt answers in rollouts lose the counter item); an SOS-only
value slot for R2 s97; why set nets fail plain-card shells (rows, or the
shells' card mix); and the net-chooses-every-move line (next entry). Every
training step needs the user's go-ahead.

## The net chooses every move: plan and Phase 0 (2026-11-25)

The user's direction (2026-11-24): no heuristic picks a move, anywhere. The
net decides every move, rollouts included, with heavy batching to pay for
it. Phases:
- **0** — measure (this entry).
- **1** — one-forward move scoring (the action head scores every move off
  one encoding of the decision state, not one forward per successor).
- **2** — a lockstep rollout pool and a batched evaluator in the engine
  crate: a CPU batched kernel, and a candle GPU backend on
  `BatchEvalServer`'s protocol extended to the policy heads (today it
  refuses nets with a kind table, action head or opp head, and lives only
  in `selfplay_train`). Parity tests between the two.
- **3** — the heuristic out of rollouts and prompts, then everywhere.
- **4** — expert iteration on net-played rollouts.

Gate: paired ladder at equal wall clock, plus the blunder set. Every
training phase needs the user's go-ahead.

**Census: who decides what today** (pilot P,
`mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr-ho`; code read 2026-11-25):
- **The policy net is asked once per searched decision**, at
  `menu_arms` → `policy_pilot::scored_moves` (`server/mcts.rs` ~2024), and
  only with kinds 0 / 1 / 2 (priority, attack, block). It sets the arm
  priors; the arm is picked by prior + rollout mean.
- **Rollouts are played by `HeuristicBot::uniform_baseline()` on both
  seats** (`mcts.rs` ~1214). Its casts are uniform-random over valid casts;
  land, attack, block and instant picks are the material heuristic's. Every
  rollout prompt is `AutoDecider`'s first legal answer (`mcts.rs` ~1275).
  The net appears only as the leaf.
- **Not searched (`menu_windows = MAIN|COMBAT`):** every INSTANT window (the
  opponent's turn, upkeep / draw / end step, combat after a declaration, own
  main with a stack) and every prompt (mulligan, scry, discard, targets,
  modes, order triggers, legend rule). The fallback `HeuristicBot` plays
  these on the pilot's weights (`server/bot.rs` ~3896-4655). By count this
  is most real moves (~150-250 a game, ~90 % passes).
- **Combat declarations:** the anchor is a fresh `HeuristicBot` on material
  weights. The search must beat it by 0.10, so most declarations are
  probably still the heuristic's (unmeasured).
- **Also outside the net:** the move list itself (heuristic generators,
  `hold_removal` pruning, merging by key); mana payment (engine auto-tap,
  `game/actions.rs` ~19217); colour / X choices from mana abilities;
  engine-ordered target fill; the redeal of hidden cards (uniform,
  `redeal_hidden`).
- **Heads that exist:** `nets/policy-champion` has `head_policy` +
  `head_policy_kind` (rows 0 priority, 1 attack, 2 block, 3-27 one per
  prompt type, 31 other). It has **no `head_action` and no `head_opp`**. The
  value files have `head_win` + `head_len` / `head_life` only. So Phase 1
  needs a trained action head; kinds 3-27 exist but have never been asked
  at play time.

**Cost of a net-played move** (callgrind, `profiling-fast` at 8f5ceceda,
24 SOS games of `policy-net` vs `policy-net` with
`CRAB_NET=nets/policy-champion`, i.e. exactly what a `-np` rollout plays;
213 G Ir, 20,026 decisions, 10.6 M Ir a decision):

| stage | share | per unit |
|---|---|---|
| move list (`decision_menu::menu_with`) | **51.4 %** | 2.0 M legality trials (`accepts`, ~100 a decision), 34.3 % alone; keying via serde_json ~3 % |
| forward (`forward_policy_kind`) | **42.9 %** | 54,086 forwards (2.7 a decision; most decisions are forced), 1.69 M Ir each; matmul 25 %, attention 11 % |
| successor sims (`candidate_state`) | 3.6 % | 50,184 calls |
| encode (`encode_state`) | ~1.5-3 % | |
| everything else (the game itself, clones, allocation) | ~2-5 % | |

At play time, P-np16 vs P-np16 (16 policy-played rollouts a decision) took
737 s for 24 games against 38.7 s for P-it16 (16 uniform rollouts): **19x**
(both under load ~25 on 24 cores).

**What this changes in the plan.**
- **Batching the forward is at most ~1.75x** (1 / 0.571, the forward at zero). The other half of a
  net-played move is building the legal move list, and that half stays on
  the CPU whatever runs the forward. The uniform rollout never builds a
  list. It asks the heuristic for one move.
- **Phase 1 must include a cheap move list.** The ~100 `accepts` trials a
  decision each apply a candidate to a clone to test legality. Lever:
  generate legal moves from the affordance tables without trial
  application, or trial only the moves the net would pick (score first,
  then validate in score order).
- **The forward itself has room.** With one encoding per decision (the
  action head), 2.7 forwards a decision become 1, and the CPU kernel could
  batch the rollout pool's states.

Raw files: `.ladder/p0/` (cg_pol.out, ann.txt, tree.txt, time_*.txt).

### Phase 1, part 1: a cheaper move list and a root-only action head (2026-11-25)

**The move list** (PERF `(-372)`): one probe per legality trial, and the
seven hand actions a card can't take skipped before probing. A net-played
move is −14.0 % instructions: the list −27 %, its trials −41 %. Results are
identical (parity tests over 66 k trials and every cube card). The forward
is now ~50 % of a net-played move, the list ~43 %.

**Root-only scoring.** `selfplay_train --policy-root-only` trains the action
head as the *whole* policy. Each move is scored from the decision state's
per-object embeddings and the move's references, with no successor state
and no per-candidate forward: one trunk pass a decision, combat
declarations included (whole sets off the list).
- The file carries the marker `head_action.root_only`
  (`crabomination_nn::ACTION_ROOT_ONLY`). With it, `PlayNet::action_root_only`
  makes `policy_pilot::{choose_from, scored_moves}` skip `candidate_state`.
- Without the marker the head is the old term on the successor logit.
- A root-only run refuses `--search-value-weight` (that needs the
  successors).

**References had to grow to carry a move alone** (`ACTION_ROLES` 12 → 64).
As a term on the successor's logit the head never needed them; alone,
these moves read the same:
- a card's cast and its cycle;
- X 2 and X 5;
- keep and mulligan, yes and no;
- a scry's top and bottom;
- two colours.

New roles, all in `policy_pilot::role`:
- a verb per move (13);
- X buckets (5; a prompt's amount and die roll too);
- the answer variant (26);
- yes, five colours, and scry-bottom.

`action_refs_tell_apart_moves_with_the_same_objects` pins the pairs. No
adopted net carries the head, so the shape change breaks nothing shipped.

**A loop it found:** the engine offers `TakeMulligan` forever (CR 103.5 has
no cap). A test policy that preferred it never kept, 8,000 mulligans on turn
1. The move list now stops offering it after the eighth, when the kept hand
is empty either way.

Tests:
- engine ↔ candle parity in both modes, with the marker read;
- `a_root_only_policy_tells_moves_apart_by_their_verb`: the root-only head
  fits cast vs cycle of one card, which a successor policy on uninformative
  successors can't;
- `a_root_only_policy_plays_whole_games_without_successors`: a stub whose
  successor logit panics plays a sealed game, combat included.

Smoke (120 games, 16-rollout search, 154 learner steps from the policy
champion's trunk with a fresh head): held-out top-1 against the search's
targets is **0.74** (chance 0.35).

### Phase 1 gate: the root-only policy is NOT adopted (2026-11-25)

The run (`.ladder/p1/run_rootonly.sh`, pre-registered): the gen-5 recipe with
`--policy-root-only`, the champion leaf, the policy champion's trunk under a
fresh head, 6,000 games, seed 48. Held-out top-1 against the search's
targets is **0.796** (chance 0.352). The gate puts it as menu priors (`-pb`)
against the client pilot on the policy champion, 120 x 12 sealed, paired:

| cell | root-only priors win % |
|---|---|
| SOS seed 211 | 49.5 [47.9, 51.2] |
| SOS seed 307 | 49.7 [47.9, 51.5] |
| FRA seed 211 | **45.6** [43.6, 47.5] |
| FRA seed 307 | 48.5 [46.6, 50.5] |
| blunders (20 reps) | **66/75** vs 69/75 |

The rule was ADOPT iff each pool >= 49.5, no cell < 48.5, and blunders
>= old − 0.5. SOS pools 49.6, which is level. FRA pools ~47.0, and blunders
fall by 3, so it fails on all three. The items it newly loses are aim
items: Rancor on its own Bear, `ping_for_lethal`,
`sos_remove_the_blocker_then_attack` and `real_counter_112`. Without a
successor state, the head only sees whose object a target is through the
reference embeddings, and that reading is weaker than scoring the board
the move leaves.

What to try next, in order:
1. Add FRA actors to the generation. Every training game here was on the
   champion leaf's default sealed pool, and FRA is where it loses.
2. A target-owner/controller role on each object reference (mine vs
   theirs, player vs permanent). The lost items are all of this shape.
3. A hybrid: root-only for the list cut, then successor scoring for the
   top few. This keeps most of the saving.
Root-only is not a prior for the client or lobby. Phase 2 (batched
lockstep rollouts) can still use it: there its baseline is the heuristic,
not the champion.

## Six experiments, a mixed-format champion, and seven bot fixes for distorted FRA ratings (2026-11-26)

Code: e52f7aad8 (experiments), 55a4c2bab..(this commit) (bot fixes). Queue
and raw cells: `.ladder/x6/` (`run.sh`, `summary.txt`); bot-fix gates:
`.ladder/rf/`. Every rule below was written down before its run. Client
pilot P = `mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr-ho-hc-sv-rs-kx`; baseline
blunders 69.0/75.

**X2, why set-trained nets lose plain-card items.** Plain cards are the one
unknown row in every set-trained net (2,386 of 2,550 rows in R2 s97). On the
five plain-card items: champion 5/5, R2 s97 0/5, R2 s97 with those rows
redrawn as random distinct rows 1/5 and 2/5. Distinct rows are not enough;
the rows need training.

**Search census (`CRAB_SEARCH_CENSUS=1`, 240 games a set).** SOS: 7.42 moves
a list; attack decisions: the anchor and the search agree 63.6 %, the anchor
stands on the margin 28.9 %, is overridden 7.5 % (block 59.1 / 33.9 / 6.9).
FRA: 8.64 moves; attack 52.7 / 37.9 / 9.4, block 54.3 / 37.7 / 8.0. Mean gap
where the anchor stood: 0.027.

**X1, hybrid move scoring (`-hy<N>`: root-only net cuts the list to N, the
main policy scores those successors). FAIL.** Successors scored fall 7.7 →
3.3 a decision, but hy4 reads SOS 47.7 [46.0, 49.4], FRA 42.5 [40.5, 44.5];
hy6 SOS 48.1 [46.4, 49.8], FRA 44.7 [42.7, 46.8]; blunders 69.0 / 68.9. The
root-only cut drops the move the successor scorer would have picked.

**X3, the policy answers prompts (`-pp`). FAIL.** Blunders 67.0/75; first
SOS cell 44.8 [42.7, 46.8], so the gate stopped there (FRA cell not run to
the end).

**X5, one net for three formats (`--actor-mix sos:2,fra:1,cube:1`, R2
recipe). Passes every clause but blunders; SWAPPED IN at the user's call.**
Seed 43 ran 250k games (125,176 SOS / 62,455 FRA / 62,369 cube); seed 97
early-stopped at 138,894.

| | champion (r81) | R2 s97 | M s43 | M s97 | FRA champion |
|---|---|---|---|---|---|
| SOS holdout AUC | 0.8228 | 0.8611 | 0.8560 | 0.8507 | |
| FRA holdout AUC | 0.7612 | | 0.8393 | 0.8337 | 0.8478 |
| SOS scored vs dflt (g211 / g307) | 51.5 / 51.6 | 52.9 / 55.3 | 53.3 / 54.6 | 52.1 / 53.1 | |
| FRA scored (g1013 / g1103) | | | 51.9 / 50.9 | 51.3 / 51.9 | 55.1 / 55.0 |

M s43 as the search leaf against the r81 champion (`P-vb` vs `P`): SOS 52.1 /
52.1; Modern 51.2 [48.2, 54.3] and 52.8 [50.1, 55.5]; cube 52.3 [50.2, 54.4]
and 54.7 [52.5, 56.9]. Blunders **64.7/75** against 69.0 (pairs 13/14): it
newly fails `attack_then_bolt_for_lethal`, `flash_in_the_blocker`,
`ping_for_lethal`, `kill_the_lord`, `kill_the_beater_not_the_lord`, part of
`real_counter_4` and a landcycle item, and fixes `land_then_the_three_drop`
and `aura_on_your_own_creature`. A leaf-pairs read says the new-recipe nets
price sparse test boards very low ("2/2 each at 20 life": champion 0.313, R2
s97 0.241, M s43 0.095), so the blunder loss looks like the sparse shells
being out of distribution, not card rows alone. Open: judge on real-position
items, or put sparse boards in training.

**Champion swap (2026-11-26, the user's call):** `nets/champion.safetensors`
is now M s43 (`nets_x6_M_s43/best.safetensors`; the r81 net is in git and at
`.ladder/x6/champion_r81.safetensors`). FRA games keep `fra-champion`
(M is 3–4 points behind it on FRA). The rest of the queue (X6, X4) stays
pinned to the r81 net it was registered against.

**X6 (generation 6, raw vs sharpened target) and X4 (anchor margin): done 2026-11-27, all FAIL** (recorded 2026-12-23 from
`.ladder/x6/summary.txt`; 1,440 games a cell, base blunders 69.0).

| Arm | SOS g211 / g307 | FRA g211 / g307 | Blunders | Verdict |
|---|---|---|---|---|
| X6 raw target (Q) | 47.9 / stopped | 49.4 / stopped | 67.0 | FAIL |
| X6 sharpened target (S) | 48.1 / stopped | 50.5 / stopped | 68.0 | FAIL |
| X4 `-anm5` vs `-anm10` | 50.8 / 52.2 | **54.7 / 53.3** | 66.0 | FAIL on the blunder clause alone |
| X4 `-anm0` vs `-anm10` | 50.8 / 50.1 | **53.3 / 53.6** | 63.9 | FAIL (SOS 50.45 < 50.5, blunders) |

`-anm5` newly fails `no_attack_into_deathtouch`, `no_chump_at_high_life` and `sos_no_attack_into_deathtouch`. The FRA gain
was on the old leaf (`fra-champion`) and an older pilot, so it is a lead, not a number for today's client. The 600-game read
(`corpora/fra-sealed-2026-12-22/findings`) points at the same margin.

### Bot fixes for TODO's "FRA ratings the bots distort"

`EvalWeights::rating_fixes` is a bit mask (`RF_*`), off everywhere; ladder
profile `fixes+rf:<names>` (`all` for every bit), `bot_puzzles`
`<profile>+rf:<names>`. Gate: head-to-head against `fra-fixes`, 125 games x
48 sealed decks, paired; pass iff every cell >= 49.8 and FRA pooled >= 50.0.

| bit | what it does | FRA s43 / 97 / 11 / 29 | SOS 43 / 97 | cube 43 / 97 |
|---|---|---|---|---|
| `all` | | **52.8 / 53.1 / 53.0 / 52.3** | 51.2 / 51.9 | 50.9 / 52.3 |
| `discard` | discards, loots, discard costs and put-backs shed the lowest-*valued* card (`card_ratings`, static score off-table), lands priced against spells; a may-discard is declined when the pitch outweighs a fetch or a draw | 52.6 / 52.1 / 52.5 / 51.7 | 51.0 / 51.3 | 50.8 / 51.9 |
| `timing` | a flash creature and a non-attacker-rider instant (Prophesied End) wait for the opponent's turn (cast once they attack, else at their end step; the best other line that leaves the mana is played meanwhile); a tap-to-loot on a creature that could attack waits for the second main | 50.3 / 50.9 / 50.7 / 50.6 | 50.2 / 50.3 | 50.2 / 50.0 |
| `shrink` | an until-end-of-turn −X/−X that kills is scored by the board after deaths; a sweep that kills nothing or loses the board is refused | 50.3 / 50.2 / 49.9 / 50.1 | 50.0 / 50.1 | 50.0 / 50.2 |
| `aim` | bounce is not aimed at our own creature for nothing; an optional hostile trigger slot is declined when only our permanents fit; a second answer is not stacked on a target our pending spell already removes | 50.0 / 50.1 / 50.1 / 50.0 | 50.1 / 50.2 | 49.9 / 50.3 |
| `loyaim` | a constant-damage loyalty minus aims at the best creature it kills and is not offered when it kills nothing | 50.0 / 50.0 / 50.0 / 50.1 | 50.0 / 50.0 | 50.0 / 50.0 |
| `libtop` | the option settle values a known nonland permanent on top of our library (Clash of Elements' owner's choice) | 50.1 / 50.0 / 50.0 / 50.1 | 50.0 / 50.0 | 50.0 / 50.0 |
| `shield` | the keyword-shield response runs in duels (Liliana the Faultless) | 50.0 x4 | 50.0 / 50.0 | 50.0 / 50.0 |

All seven pass; the discard ranker is nearly all of the gain. Not adopted
yet: the blunder tripwire and the set-played re-rate under `fixes+rf:all`
are still to read (`.ladder/rf/blunders.txt`, `set_played_*`).

Left open by the fixes: activated-ability discard costs are chosen by the
engine, not the bot (Murmuring Volume's loot, probably Seasoned Cryomancer's
pitch); Jace's Machinations at instant speed (needs off-turn loyalty
activations); general instant removal on the opponent's turn (`hold_instants`
was rejected 2026-11-17, only the two narrow shapes above are held); −X
loyalty damage and destroy/exile minuses keep the engine's aim; scry still
bins by mana value.

**Tripwire and re-rate (2026-11-27).** Blunder benchmark: `fra-fixes` 64.0/75,
`fixes+rf:all` 65.0/75 (gains `flash_in_the_blocker`, loses none); client
pilot 69.0 with and without the bits. Passes.

Set-played re-rate, `fra_card_eval --set-played --sample-decks 1000 --per-card
400 --pairs 4 --seed 43`, `fra-fixes` against `fixes+rf:all`
(`.ladder/rf/set_played_*`). Played gain, before -> after:

| Card | Wanted | Before | After | Δ (± joint CI) |
|---|---|---|---|---|
| Tinybones, Pocket Nuisance | down | +1.37 | −0.23 | −1.60 ±1.68 |
| Rank Rat | down | +0.68 | +0.01 | −0.67 ±1.59 |
| Rise of the Deathbringer | up | −2.79 | −0.39 | +2.40 ±1.60 |
| Arni, Humble Scribe | up | −2.91 | −1.07 | +1.84 ±1.90 |
| Prophesied End | up | −2.14 | −0.83 | +1.31 ±1.69 |
| Murmuring Volume | up | −4.81 | −3.82 | +0.99 ±1.55 |
| Divining Duelist | up | −2.38 | −1.50 | +0.88 ±1.90 |
| Last Gasp | up | −0.51 | +0.20 | +0.70 ±1.45 |
| Unsummon | up | −2.21 | −1.65 | +0.57 ±1.90 |
| Pia, Aether Ascetic | up | −2.41 | −2.03 | +0.38 ±1.63 |
| Undulating Witness | up | +0.36 | +0.23 | −0.13 ±1.84 |
| Seasoned Cryomancer | up | +0.82 | +0.40 | −0.42 ±1.97 |
| Multiply by Zero | up | +0.15 | −0.42 | −0.57 ±1.52 |
| Liliana the Faultless | up | 0.00 | −0.58 | −0.58 ±1.60 |

Ten of fourteen move the wanted way, but only Rise of the Deathbringer clears
its own interval; across all 260 cards the between-run difference has sd 0.81
with a mean joint CI of ±2.2, so a single card's move under ~1.7 is not
distinguishable from re-run noise. Read: the two forced-discard cards lose
their top-third rating and the removal/timing targets recover 1–2 points; the
self-discard cards and Liliana's shield show nothing at this n. Chandra
(0.93 both) and Clash of Elements (n = 14) are unreadable. The deck-level gain
(+2.8 FRA) is the solid evidence; the per-card table is directional.

## The learner step 2x faster: three candle backward paths (2026-12-01)

`selfplay_train --bench-learner N --holdout-file F` (new) times N learner
steps on fixed rows, so a learner lever costs minutes, not a run. Kernel
attribution came from CUPTI's `cupti_trace_injection` sample built from
`/opt/cuda/extras/CUPTI/samples` (no nsys on the box): `make` it, then run with
`CUDA_INJECTION64_PATH=.../libcupti_trace_injection.so` and sum `CONCURRENT_KERNEL`
durations by name.

**Finding:** the step was not launch-bound, as was assumed. Step time was
linear in batch (25.5 / 50.1 / 111.6 ms at 256 / 512 / 1024), with the GPU 95 %
busy. That makes the larger-batch idea worthless as stated. Three backward
paths caused it:
1. **`Embedding` backward** is candle's `index_add`. Its CUDA kernel runs in
   parallel only over the embedding width and loops over the ids serially:
   32 threads for the card table, 64 for the attention group tags. Fixed by
   building a `scatter` one-hot and doing a matmul (`embed`, training only
   via `TrainScope`). The group tag became a `broadcast_add` of its row.
2. **The composed attention softmax** made about a dozen full passes over
   `[B, 4, N, N]` (N ≈ 180 padded objects). Replaced by the fused
   `softmax_last_dim` plus a `CustomOp2` (`SoftmaxBwd`) carrying the analytic
   backward `y*(g - sum(g*y))`. It is always attached, inference included,
   because gating it on a flag detached q/k in
   `attention_and_block_params_receive_gradients`. That is the 2026-11-23
   audit bug, caught before landing.
3. **Six `to_scalar` syncs a step** (two of them mid-graph) became one stacked
   read-back.

`training_fast_paths_match_the_reference_ops` pins values and gradients to
the old ops (< 1e-5). `CRAB_EMB_INDEX=1` / `CRAB_SOFTMAX_COMPOSED=1` restore
the old paths for an A/B. `CRAB_TF32=1` (TF32 matmuls) measured no gain and
is off.

| `--bench-learner 300`, FRA r88 holdout, `--attn` | before | after |
|---|---|---|
| step, batch 256 | 24.6 / 25.5 ms | 11.9 / 12.1 ms |
| step, batch 1024 | 132 / 146 ms | 49.0 / 50.0 ms |
| relabel forward, chunk 512 | 80k rows/s | 103k / 106k rows/s |

End to end: the r87 recipe with 20 actors, 7 minutes each, same seed and
holdout (`.ladder/trainspeed/smoke_*`). Base: 9,000 steps, 33k games,
36.4 ms/step. New: 17,000 steps, 62k games, 16.5 ms/step. Holdout AUC at step
6,000 is 0.801 for both. The pinned ratio means the actors were being held
back by the learner, so games/hour doubles with it. Relabel is now 26 % of
learner time and is the next lever (`--relabel-every`; changes target
staleness, needs a strength read). Bigger batches still do not raise rows/s
(21k at both 256 and 1024). A value-path prefetch could save at most packing's
~7 % of a step. The remaining time is candle's per-node gradient accumulation
adds and ~1,400 launches a step (per-parameter AdamW), which needs a fused
optimizer or a candle patch.

**Row-packed batches (same day, step 13.2 -> 8.8 ms).** `--bench-learner`'s
padding census showed each group padded to its own widest row: 111.6 slots a
row at batch 256 for 38.9 real objects, so attention did 7.75x the real
objects' work. `PackedRows` puts a row's objects in one sequence padded to the
batch's widest row total: 72.8 slots, 3.3x. Pooling stays per group through a
`[B, groups, L]` membership matrix (means by one batched matmul, maxima by a
masked max), and the group tag comes from the slot's membership. The value step
and the relabel forward use it, while the policy/action paths and `--blocks`
keep the per-group layout. `the_row_packed_batch_matches_the_per_group_batch`
pins predictions (< 1e-5) and every gradient (< 1e-4 relative) to the old
layout. `CRAB_PACKED_OFF=1` turns it off. Batch 256: step 13.0 / 13.5 ->
8.7 / 9.0 ms. Batch 1024: 49-50 -> 33-34 ms. Relabel forward: 74-93k ->
140-163k rows/s. Against the morning's binary that is 2.85x on the step.
Bucketing rows by size would cut padding further, but it changes which rows
share a batch, so it was not taken.
End to end (the 7-minute r87-recipe smoke): 21,000 steps and 76.9k games,
against the morning's 9,000 / 33.1k, at 14.0 ms/step under live actors. Its
AUC curve ran 0.003-0.009 under the unpacked run's from step 8k. That run's
self-play stream differed (actor timing, plus another session's debug tests on
~19 cores), so the learner was checked on fixed data: `--bench-learner 3000`
trains on the first 3/4 of the r88 holdout and scores the last 1/4. Held-out
AUC with packing off -> on: seed 43 0.7216 -> 0.7226, seed 97 0.7206 ->
0.7369, seed 151 0.7273 -> 0.7252. There is no loss, so the smoke gap was
stream noise.

## x20: twenty training-speed and model ideas tried (2026-12-02)

Working directory `.ladder/x20/` (`STATUS.md` has the item table).

**Speed (all kept):**
- Candle grad accumulation (`vendor/candle-core`, patched via
  `[patch.crates-io]`): backprop stores the first gradient instead of
  `zeros_like` + add. About 25 % of the step under contention, and training is
  bit-identical.
- Fused AdamW: one nvrtc kernel over all vars (`FusedAdam`,
  `CRAB_FUSED_ADAMW_OFF`). About 20 % of the step; `fused_adamw_matches_candle_adamw`
  (cuda) pins it to candle within 1e-5 a step.
- Relabel off the lock: `relabel_lambda_new_rows_chunked` (8192-row chunks),
  test-equal to the one-lock pass.
- PGO trainer: `scripts/pgo_build.sh`'s steps with `--features cuda -p
  crabomination_ml`, `CUDARC_CUDA_VERSION=13000` (cudarc rejects 13.5) and
  its own `CARGO_TARGET_DIR`, trained on 3000 FRA rated-deck games with 4
  actors. Actors 171 -> 269 games/s, playing identical games.
- Four drivers at once beat two. The final round ran 4 x 250k-game FRA runs in
  36 min at 115 games/s per driver; round 88 ran 40/s per driver with two at a
  time, 4 runs in ~3.4 h, so about 5.7x wall clock in all.
- `--bucket 8` (size-bucketed batches): ~20 % faster on the fixed-data
  screen, AUC unchanged. Not used in the final round.
- bf16 attention (`CRAB_ATTN_BF16`): neither faster nor better. Dropped.
- Fail-fast gates: `scripts/gate_cells.py` over `bot_ladder --stop-bar`. The
  rf7 gate it ran adopted combat+mana+lands+autotap into `RF_ADOPTED` (that
  `bot.rs` change lands with the rating-fix audit, not with the speed work).

**Model screens.** These train offline on a fixed 1M-row FRA shard (32k games,
1/4 of rows) and score on the r88 frozen holdout, 2 seeds x 20k steps. The bar
is max(2 x base's seed gap, 0.003) = 0.0056 over base 0.8161.
- Over the bar: lr 3e-4 +0.0144 and lr 2e-4 +0.0093.
- Under the bar: trunk 1024/512 +0.0049 and wd 0.1 +0.0044.
- Flat: heads 8, bucket 8, obj 128, λ 0.85, bf16, EMA 0.999, label smoothing
  0.05 and `--aux`.
- Worse: blocks 2, emb 64, early-ply weight 0.5, λ 0.5, and 2 attention
  layers at -0.0043.

Stage 2 (60k steps) shows the 20k read is a short-horizon artifact. Every arm
overfits the fixed shard, the higher-lr arms sooner, and final AUC ranks base
first. Best-of-run AUC: lr 3e-4 0.827 vs base 0.822. The combo (lr 3e-4, wd,
bucket and trunk2x) is no better.

**Final round (items 11/12).** The r88 E2 recipe on the PGO trainer, all four
at once.
- Fresh X at lr 3e-4: best holdout AUC 0.840 / 0.845, against r88's 0.844 /
  0.846 at 1e-4.
- Fine-tune FT from fra-champion at 1e-4: 0.851 / 0.853.
- Scored gate (rated FRA, 1000 x 12, seeds 1013/1103, champion 56.8 / 55.5): X
  -0.47, FT +0.13 (s43 +0.20, s97 +0.05). The pre-registered bar was +1.0.
- Search, FT s43 as the leaf vs the champion: 49.6 / 49.4.
- **Not adopted.** The higher holdout AUC of a fine-tune does not buy games,
  and the screen's lr gain did not transfer to the fresh-data stream.

**Ensemble leaf (item 10): CANDIDATE.** The client pilot with the 4 r88 F nets
averaged (`CRAB_NET_B=a,b,c,d`, `net_eval::Ensemble`) vs fra-champion (F s199)
alone, FRA sealed 120 x 12 paired: s43 51.5 [49.5, 53.5], s97 50.7 [48.8, 52.6],
pooled 51.1. This meets the pre-registered rule (both > 50, pooled >= 50.5).
The cost is 4 leaf forwards per evaluation, and these cells ran ~2-4 h each on
a shared CPU, so a latency read is owed before the client could use it.

**Two operational lessons.**
- A prefilled 1M-row screen holds ~19 GB. Four at once OOM-killed the session.
- A disk filled by another process killed all four final runs at
  `save checkpoint` (ENOSPC). Long jobs now run as `systemd-run --user -p
  MemoryMax=..`.

## x21: ensemble latency and the `-ia` re-gate (2026-12-03)

Pre-registered in `.ladder/x21/run.sh`; binaries from 40cf0a6a9.

**Ensemble latency: affordable.** Client pilot mirrors, FRA sealed 12 x 4,
seed 5: fra-champion alone 51.5 CPU-s per game, the 4-net ensemble 62.1, so
**1.21x** (bar <= 1.25x). Mirrors play different games, so this is a fair
estimate, not an exact per-move ratio. Distillation is now an optimization,
not a requirement. Adoption still waits on the x22 confirm cell.

**`-ia` (instant window searched and anchored): NOT a candidate.** A =
`...menu-mic-...-ia`, B = the client pilot, 120 x 12 paired:

| cell | A win% |
|---|---|
| SOS s211 | 50.3 [48.6, 51.9] |
| FRA s211 | 51.5 [49.6, 53.3] |
| SOS s307 | 50.2 [48.5, 51.9] |
| FRA s307 | 49.7 [47.8, 51.7] |
| pooled | **50.43** (bar >= 50.5) |

No cell is < 48.5, and blunders are 64.7 vs 64.6 (pass), but the pool misses
the bar. Both pilots fail the same six save-the-answer items
(`save_the_counter_for_the_wurm`, `hold_up_the_counter_over_the_two_drop`,
`save_the_murder_for_the_wurm`, `sos_hold_up_the_counter_over_the_three_drop`,
`real_counter_4` 17/20, `real_removal_23`): searching the instant window does
not teach holding the answer. x22 dumps lines on those items.

## x22 part 1: the ensemble confirmed; save-the-answer lines (2026-12-03)

Pre-registered in `.ladder/x22/run.sh`.

**Ensemble leaf: CONFIRMED, ADOPTED 2026-12-04** (the user's call): the
client's FRA leaf is the four nets (`nets/fra-ensemble-s{43,97,151}` +
`nets/fra-champion`, `FRA_NET` in `crabomination_client/src/menu/bots.rs`). P-vb (the 4 r88 F
nets averaged) vs P on fra-champion, FRA sealed 120 x 12, fresh seed 401:
**51.4** [49.4, 53.4]. The three cells (51.5 / 50.7 / 51.4) pool to 51.2
(bar 50.5). Blunders 20 reps, CRAB_NET = fra-champion: P 65.7/75, P-vb
**70.8/75** (pairs 13 -> 14 of 14). The ensemble gains the plain-card aim and
lethal items (kill_the_lord, flash_in_the_blocker, aura_on_your_own_creature,
ping_for_lethal, landcycle) and still fails the three Craw Wurm hold items,
`attack_then_bolt_for_lethal`, and `real_removal_23` (4/20).

**Save-the-answer lines** (`diag_lines.txt`, CRAB_NET = champion; P and -ia
play the same lines). Every failure is "spend or tap out now" over "hold for
the bigger threat": Counterspell on Grizzly Bears, Murder on a Scout, Drake /
Textbook Tabulator / Tragedy Feaster cast into the turn the threat lands.
`--show-lines` gives the moves, not root visits. But the leaf decides a
lot: under fra-champion P already passes `sos_hold_up_the_counter_over_the_three_drop`
and `real_counter_4`, which it fails under champion. The
plain-card Wurm items fail under every leaf tried. Next read: root visit
counts and Q values on those three items (needs a root-stats dump; none
exists in `bot_puzzles`).

## x22 part 2: 4x the games per round — NOT proposed (2026-12-04)

The fra-champion recipe (r88 E2, lr 1e-4, steps-per-game 0.274) at 1,000,000
games, window 2,000,000, seeds 43 / 97 (`nets_x22_G4_s{43,97}`, ~2.3 h each,
both at once on the PGO trainer). s43 early-stopped at 847k games (stale
AUC); s97 ran out. Holdout AUC 0.8538 / 0.8540, about the x20 250k-game runs.

| gate | read | bar |
|---|---|---|
| scored (net67-fixes vs fra-fixes, 1000 x 12) | champion 52.5 / 53.0; s43 53.9 / 54.9 (+1.65), s97 53.3 / 54.2 (+1.00); mean **+1.32**, both > 0 | > +1.0, both > 0: PASS |
| search (s43 as P's leaf vs fra-champion, 120 x 12) | g1201 51.0, g1307 49.5, pooled **50.25** | >= 50.5, none < 49.5: FAIL |

The same split as x20's fine-tune, at a larger scored gain: the net plays
better as the no-search pilot's evaluator, but under the client's search it is
level with fra-champion. More data per round is not the lever for the search
pilot. The 4-net ensemble (x22 part 1) is still the only leaf that gains under
search.

## x23: the three Craw Wurm save-the-answer items, and the σ scale (2026-12-04)

`CRAB_MCTS_ROOT=1` root dumps and a new `CRAB_MCTS_ROLLOUT=1` trace (every
rollout's end board, after its arm) on the client pilot; files in
`.ladder/x23/`.

**The three plain-card Craw Wurm items are shell artifacts.** The blunder
shells fill every library with Islands (`blunder::base`), and the search
redeals the opponent's hidden hand (`determinize: 1` in the default
weights). The Wurm in hand is shuffled into a library of Islands, so the
search sees it in about 10 % of rollouts. Counter item, material leaf, 107
rollouts per arm: after "pass" the opponent ends with no Wurm in 97 and the
Wurm countered in 10; after "counter the Bears" no Wurm in 90 and the Wurm
landed in 17. From what the seat may know, countering the Bears is right.
The Murder and two-drop items hide their Wurm the same way. To be fair
tests these need a realistic opponent library or a revealed Wurm; the
real-board items (`real_counter_*`, `real_removal_*`) are the meaningful
save-the-answer reads.

Also seen on the way:
- `-ia`'s instant anchor overrides the search on the counter item under the
  champion leaf ("anchor 1 search 0 pick 1": the search preferred passing,
  0.031 vs 0.023).
- **The σ scale.** The menu search's final pick is logit + σ(q̂) with q̂
  min-max normalized over the arms. One terrible arm (Murder on our own
  Guard, q 0.017) stretches the range, so the real gap (0.106 vs 0.115)
  becomes +1.3 against a 1.9-logit prior lean. New profile suffix
  `-cs<N>` (gumbel_c_scale in hundredths, default 10). Blunder set, 20
  reps, CRAB_NET = champion: P 65.7/75, `-cs20` 66.6, **`-cs30` 67.7**
  (gains `attack_then_bolt_for_lethal`, `ping_for_lethal`,
  `landcycle_the_witness_for_the_splash`; the Murder item now holds on our
  turn but fires on the attacking Scout on theirs).
  Ladder gate (`.ladder/x23/run.sh`, seeds 503 / 601, 120 x 12 paired,
  pre-registered: CANDIDATE iff the four cells pool >= 50.5 and no cell
  < 48.5): FRA 49.8 / 49.5, SOS 48.5 / 50.3, pooled **49.52 -> NOT a
  candidate**. The σ scale buys blunder items, not games; default stays 0.1.
  The flag and the `CRAB_MCTS_ROLLOUT` trace stay for diagnosis.

## x26: does the bot play three colours badly? (2026-12-05)

Question: is the FRA net weak with more than two colours? Files in
`.ladder/x26/`. The user's W/B deck (`won2`) against splash variants built
from the same 92-card pool, each also with every land swapped for a
diagnostic rainbow land (taps for any colour, no drawback; built only into
that binary, reverted). Gauntlet, 1000 opponents x 4 paired, seeds 43 / 97,
net67-fixes pilot:

| deck | real | rainbow | rain − real |
|---|---|---|---|
| won2 (W/B) | 66.2 / 66.7 | 65.8 / 66.1 | −0.5 / −0.6 |
| +2 green | 57.7 / 58.2 | 62.0 / 62.9 | +4.3 / +4.7 |
| +2 blue | 62.4 / 62.0 | 63.8 / 63.7 | +1.5 / +1.7 |
| +2 red | 58.8 / 59.1 | 63.8 / 63.3 | +5.0 / +4.2 |
| +4 green | 57.2 / 58.3 | 65.6 / 65.1 | +8.4 / +6.8 |

Even on perfect mana every splash is below W/B (−0.2 to −3.8): the pool's
third-colour cards don't beat the cards they replace. Trace census (300 x 2
games, `color_census.py`): zero land-choice errors in ~17,000 land drops;
mulligans 27 % vs 18.5 %, colour-stuck main phases 827 vs 297. **The cost
is the mana base, not misplay; a multicolour retrain is not justified.**
(A first read of "Way of the Wildspeaker never cast" was a misread of the
snapshot land field, which is total/untapped.)

**One misplay found: which basic a fetch takes.** `rank_library_search`
ordered basics by pip demand, so a hand heavy in white pips fetched a
Plains with white already on the board and the green card stranded. With
green the only colour missing, Witchstalker's landcycling fetched Forest 7 /
Plains 7 / Swamp 8. New bit `RF_FETCH` (`rf:fetch`, off): the basic that
makes the most hand spells castable first (`source_cover` /
`affordable_covered`), then fewest copies left, then pip demand → Forest
13 / Plains 0 / Swamp 9 (the Swamps: one Swamp out and a black-heavy hand,
a tie on spells unlocked). Gauntlet with − without, s43 / s97: won2 −0.1 /
0.0, +2 green 0.0 / +0.4, +4 green −0.2 / +0.2, +2 red +0.2 / +0.2 — the
decision is too rare to move games. Off by default; not gated.

**x27: the landcycling splash limit (`RF_SPLASH`, `rf:splash`, off).**
`color_fixing` landcycles only for a colour with four or fewer sources left,
so the four-green splash (4 Forests + Vigorbloom Annex) never cycled for
green. Under `rf:splash` the limit is six. Pre-registered
(`.ladder/x27/run.sh`; candidate iff g4 gains at both seeds, no deck
< −0.5, FRA h2h cells >= 49.8 and pooled >= 50.0). Census (g4, 300 x 2):
green-starved turns with Witchstalker unused 120 -> 67, cycles while
missing green 22 -> 38, but also while missing black (a five-Swamp main
colour) 33 -> 57. Gauntlet A − P, s43 / s97: won2 −0.03 / −0.03, +2 green
+0.23 / +0.27, +4 green +0.31 / +0.47, +2 red +0.02 / +0.05. FRA h2h
(scored fixes pilots, 125 x 48): 50.03 / 49.93, pooled **49.98 -> NOT a
candidate**. The four-source limit costs nothing that matters; flag kept
off for diagnosis.

## x28: distill the ensemble, its spread in the search, hard rows (2026-12-06)

Pre-registered in `.ladder/x28/run.sh` (source = the commit that adds this
section). Teacher = the client's FRA leaf, the four r88 F nets: holdout AUC
0.850 (one net ~0.844), member spread (std of the four win probabilities)
p50 0.026, p90 0.053, p99 0.082.

New: `selfplay_train --teacher a,b,..` labels each new row once from fixed
nets (`SampleWindow::relabel_teacher_new_rows_chunked`): fit target =
`alpha · mean + (1 − alpha) · λ-return` (`--teacher-alpha`), and the spread
is the row's hardness, drawn ∝ `1 + beta · min(spread / mean, 4)` under
`--hard-beta`. `net_eval::Ensemble` takes a `kappa=K` item in the net list:
value = mean − K · std. All off by default. The teacher pass costs ~55 % of
the learner's time; four runs at once still made 68-75 games/s (r88: 40).

Four F-recipe runs (250k games, all at once): D = distill (alpha 1), H =
the plain λ-return with hard rows (alpha 0, beta 2), seeds 43 / 97. Holdout
AUC D 0.846 / 0.847, H 0.845 / 0.845.

| arm | scored vs fra-champion (s1409 / s1511) | search (120 x 12 paired, s1409 / s1511) | blunders /75 |
|---|---|---|---|
| ENS4 | — | — | 71.0 |
| K = +1 on ENS4 | — | 49.4 / 49.6 vs ENS4 | 70.9 |
| K = −1 on ENS4 | — | 49.3 / 49.0 vs ENS4 | 70.8 |
| D s43 | −0.30 / −0.20 | **50.1 / 50.5 vs ENS4** | 70.8 |
| D s97 | −1.20 / −0.60 | — | — |
| H s43 | −0.80 / −0.70 | — | — |
| H s97 | −0.70 / −0.10 | **52.2 / 50.1 vs fra-champion** | — |

- **Idea 1, distillation: PROPOSED and ADOPTED 2026-12-06** (the user's
  call). D s43 ties the ensemble (pooled 50.3, bar 49.7, no cell < 48.5;
  blunders within 1) at one forward instead of four:
  `nets/fra-distill.safetensors` is the client's FRA leaf.
- **Idea 2, the spread in the search: closed.** Neither sign helps.
- **Idea 3, hard rows: NOT proposed by the rule** (the x22 rule needs the
  scored delta > +1.0; H is −0.40), but under the search it beats
  fra-champion by about what the whole ensemble did (51.15 pooled vs
  51.2). Fourth time the scored read and the search read disagree (x20 FT,
  x22 G4, x28 D and H). Re-test on fresh seeds: x30.

## x29: an 8-net ensemble; x30: the hard-row nets re-tested (2026-12-06)

**x29** (`.ladder/x29/run.sh`, pre-registered): four more F-recipe FRA nets
(seeds 251 / 307 / 401 / 503, holdout AUC 0.845-0.847, 35 min for all four
on the x28 trainer) joined the four r88 F nets. ENS8 vs ENS4 as the client
search's leaf, FRA sealed 120 x 12 paired, seeds 1613 / 1709: 50.7 / 49.0,
pooled 49.85; blunders 71.0 = 71.0. **NOT a candidate: the ensemble gain
stops at four**, and there is no larger ensemble to distill.

**x30** (`.ladder/x30/run.sh`, pre-registered; the scored clause dropped,
since it disagreed with the search read in x20, x22 and x28). x28's
hard-row nets (`--teacher ENS4 --teacher-alpha 0 --hard-beta 2`) as the
client search's leaf, fresh seeds 1801 / 1907:

| A vs B | s1801 | s1907 | pooled |
|---|---|---|---|
| H s97 vs fra-champion | 51.3 | 51.2 | 51.2 over x28's two cells and these |
| H s43 vs fra-champion | 51.0 | 51.2 | 51.1 |
| H s97 vs fra-distill (the client's leaf) | 49.0 | 50.6 | **49.8** |

Blunders H s97 70.9 / 75 (fra-distill 70.8). **NOT proposed** (the bar vs
the client's leaf was 50.5). The method is real and seed-stable: one net
trained with the ensemble's disagreement as its sampling weight plays at the
ensemble's strength (+1.1 to +1.2 over a plain F net under search, both
seeds), as the distilled net does. Two routes, one ceiling.

## x31: an ensemble of hard-row nets, then distilled (2026-12-08)

`.ladder/x31/run.sh`, pre-registered. Two more hard-row nets (x28 H recipe,
seeds 151 / 199, holdout AUC 0.846 / 0.847) joined x28's H s43 / s97 as
EH4 (ensemble AUC 0.850, spread p50 0.025). Bar for every gate vs
fra-distill (the client's leaf): pooled >= 50.5, neither cell < 49.5,
blunders >= 70.3.

| A vs fra-distill | seeds | cells | pooled | blunders |
|---|---|---|---|---|
| EH4 (4-net leaf) | 2003 / 2111 | 51.7 / 51.2 | **51.45** | 71.2 |
| DE s97 (EH4 distilled) | 2203 / 2309 | 50.3 / 49.4 | 49.85 | 71.1 |

**EH4 PASSES; DE does NOT** (DE s43 0.846 / s97 0.847 holdout AUC, s97
picked). Unlike x28, where one distilled net matched ENS4, distillation
lost EH4's gain: the hard-row nets' ensemble carries something one
alpha-1 student doesn't learn. EH4 itself is a 4-net client leaf candidate
(x22's 4-net leaf cost 1.21x per move); adoption is the user's call.

## x32: EH4's latency; EH4 distilled with hard-row weighting (2026-12-08)

`.ladder/x32/run.sh`, pre-registered.

- **Latency** (x21 method, 4 x 12 FRA sealed, seed 5): fra-distill 47.4,
  EH4 58.0 CPU-s per game, **1.22x** (bar <= 1.25x). EH4 became the client's
  FRA leaf (`nets/fra-hard-s*`, ed8bb9a41).
- **DH** (`--teacher EH4 --teacher-alpha 1 --hard-beta 2`, seeds 43 / 97,
  holdout AUC 0.845 / 0.847, s97 picked) vs fra-distill, seeds 2401 / 2503:
  49.3 / 49.8, pooled 49.55; blunders 70.8. **NOT proposed.**

Both one-net students of EH4 (DE in x31, DH here) tie or trail the one-net
student of the plain ensemble, while EH4 itself gains +1.45. Its gain lives
in the averaging, not in labels a single net can fit; a one-net FRA leaf at
EH4's strength is closed on this trainer.

The search's guard fix (ce2a5dab2) landed between these cells and the
adoption; x31/x32's games ran without it.

## x33: the search passes the scored bot's final guards; x34: a wider student (2026-12-09)

**x33** (`.ladder/x33/run.sh`, pre-registered): the client pilot vs `-ng`
(the menu's filters before ce2a5dab2), sealed 120 x 12 paired. FRA on EH4
50.9 / 50.0 (seeds 2601 / 2707), SOS on the champion 50.3 / 49.7 (2801 /
2903), pooled 50.2; blunders 79.5 vs 79.7 / 89. **KEEP** (bar: pooled >=
49.5, each format >= 49.0, blunders within 0.5). The guards also cover the
candidate builders' skips the menu regenerates (`settle_search_action`).

⚠ **Blunder numbers before 2026-12-09 for `-vb` or comma-list candidates
measured no net.** `bot_puzzles` skipped a comma-list `CRAB_NET` (a path
check) and never loaded `CRAB_NET_B`; an empty slot has no fallback, so
those pilots searched on the material leaf. Affected: the blunder clauses of
x22, x28-x32 and the guard-fix blunder reads. Ladder cells load both slots
and stand. x33's blunders are the first on the fixed binary.

**x34** (`.ladder/x34/run.sh`, pre-registered): EH4 distilled into a 1.5x
wider net (obj 96, trunk 768 x 384; holdout AUC 0.8468, = the 1x student).
Latency 0.78x fra-distill (EH4 0.93x on the same contended run). Vs EH4:
50.2 / 48.1 (seeds 3001 / 3109), pooled 49.15; blunders 80.3 vs 79.8.
**NOT proposed** (one cell below 48.5). With x31 (DE) and x32 (DH), a
one-net FRA leaf at EH4's strength is closed on this trainer: width does
not move the holdout fit, and the ensemble's gain stays in the averaging.

## The hidden-information distribution model: known cards, a deck posterior, evidence-weighted deals (2026-12-09)

Four steps, landed in order, **all behind flags that default off**: no
profile, lobby or client pilot changes. The golden traces and `core_rules`
(2999 / 0) are unchanged.

1. **The known-card record** (`known_to` on the `CardInstance` handle, a seat
   bitmask; the handle stays 24 bytes). Graveyard and battlefield stamp
   `KNOWN_ALL`. A library arrival stamps its owner (a tutor-to-top or a
   reorder is seen by its owner), and `CardPile::shuffle` clears the record.
   That method shadows `SliceRandom::shuffle`, which is why the import is
   gone from 14 files. Every hand reveal calls `note_hand_seen`, which stamps
   the viewer onto the hand as it is now (a later draw stays unknown), and
   `DiscardChosen`'s picker sees the hand. `server/known.rs` pins what the
   seat knows (known library cards at their index, the known top, known hand
   cards, a whole hand under a reveal static) out of a redeal and puts them
   back. Profile suffix: `+known`.
2. **A deck posterior** (`server/posterior.rs`). A `Universe` of candidate
   decks per format:
   - the pod precons, where a commander names the deck;
   - for sealed, a bank of 300 `heuristic_sealed_build` decks on fixed seeds;
   - for cube, 300 `cube_deck` builds.

   Each candidate is weighted by the likelihood of the cards seen (public
   plus known). Each seen copy counts as (1−λ)·share-of-list plus λ·a
   colour-masked background, with off-colour names at 0.05. λ is 0.02 for
   pods and 0.25 for sealed and cube; a λ ∈ {0.1, 0.25, 0.5} × bank ∈
   {300, 1000} sweep on SOS was flat. A sampled deck is *conformed*: each
   seen card the list lacks displaces a list card of the same kind (land or
   spell), and the seen cards come out. The remainder is dealt into the
   hand slots (their ids and count are public) and the library. Profile
   suffix: `+post`, which implies `+known`.
3. **The belief census** (`bot_ladder --belief-census <sos|fra|cube|podN>
   [games] [samples]`). It plays `Scored` games, and at each of the
   observer's decisions it scores each sampler. `hand_hit` is the share of
   sampled hand slots holding a name the opponent really holds. `deck_hit`
   is the posterior mass on the true deck, which is 1 for true-deck.
   `hand_logloss` is the log-loss per true hand card.
4. **Evidence weighting** (`+evid`, which implies `+post`). Cleanup stamps
   `hand_evidence` on each card the active player keeps: "no land played
   while one could be" and the most untapped lands it was held over.
   - A land held through a no-land cleanup weighs 0.01.
   - A main-phase spell that was castable on the held mana weighs 0.1.
   - Hand slots are assigned sequentially by those weights.
   - An attack the trick read flags as bad (`trick_suspects`) is
     rejection-sampled toward a hand with an affordable trick, at
     likelihood ratio 3.25 (the trick_read census), up to 8 tries.

**Census, seed 43, 16 samples a position** (20 games; pod4 is 8 games of
four seats). Each cell is hand_hit / deck_hit / hand_logloss.

| sampler | SOS | FRA | cube | pod4 |
|---|---|---|---|---|
| true-deck | .264 / 1 / 1.51 | .217 / 1 / 1.78 | .164 / 1 / 2.10 | .093 / 1 / 2.57 |
| true-deck+known | .272 / 1 / 1.50 | .245 / 1 / 1.70 | .171 / 1 / 2.09 | .111 / 1 / 2.52 |
| prior (conformed) | .080 / .22 / 2.66 | .090 / .20 / 2.72 | .047 / .14 / 3.08 | .035 / .10 / 3.26 |
| posterior | .158 / .49 / 2.22 | .153 / .44 / 2.40 | .085 / .33 / 2.95 | .109 / .9998 / 2.54 |
| posterior+evidence | **.182** / .49 / **2.08** | **.170** / .44 / **2.28** | **.096** / .33 / **2.91** | **.120** / .9998 / **2.43** |

Zero fallbacks, pads and off-universe names in every format. Readings:

- **true-deck is the default redeal's information, a leak.** The default
  shuffles the opponent's real hidden cards, so its hand_hit is a ceiling
  an honest model is not owed in limited formats. In pods the posterior
  names the precon (deck_hit 0.9998), and with evidence it *beats* the
  leaking default (.120 vs .093). Neither true-deck row uses the cleanup
  evidence.
- The posterior doubles the prior's deck_hit in every limited format, and
  evidence adds 10–15 % hand_hit at no deck cost.
- **Evidence constants: the measured odds were worse than guesses.** The
  census's calibration odds ratio for "land held through a no-land
  cleanup" is 0.001–0.007 in every format (stable). For "castable spell
  held on open mana" it is 0.33–0.88, and it moves between runs and
  formats. Plugging in the measured 0.01 / 0.65 scored worse than the
  guessed 0.08 / 0.3. A seed-1000 sweep (`CRAB_EVID_LAND` /
  `CRAB_EVID_CAST`) found:
  - land 0.01 ≈ 0.08;
  - castable is monotone better from 0.65 down to 0.03 (SOS hand_hit
    .167 → .179), flat below 0.1.

  Shipped 0.01 / 0.1, and the table above is the held-out seed. The
  marginal odds ratio understates the evidence: it pools castable spells
  the opponent kept for a reason (a counterspell turn, a sandbagged
  creature) with ones it never held.

**Owed before any adoption:**
- the ladder gate `X+known` / `X+post` / `X+evid` vs X, paired, sealed and
  cube. The smoke runs (`det1+evid` vs `det1`, 4 games; `+post` in a pod;
  `mcts-dflt-128+evid` on cube) only show that it runs. Census accuracy is
  not strength: a better-informed redeal can still lose to the leaking
  default.
- `honest.rs`'s existing leak-free redeal is not a census sampler yet; it is
  the fair baseline for the posterior.
- the perf cost of the engine bookkeeping: the `known_to` stamps on every
  zone move, the cleanup stamp, and the shuffle clear. All are guarded
  writes on the handle, not on a CoW group, but no callgrind was run (PERF
  `fixed` and `cube` owed).
- a client toggle, as with `CRAB_HONEST`. The client was not built here.

**Follow-up (2026-12-10): the census against the existing honest redeal,
the cost, and the gate script.**

- **The fair baseline.** The census gained `honest-popularity`:
  `server::honest`'s deal under its popularity control. The weights are the
  card counts of the universe's 300 decks, the pool is the universe's own
  names, and known cards are pinned. It is the redeal that tied the table
  net's belief in play (2026-11-19). Seed 43, hand_hit / deck_hit:

  | | SOS | FRA | cube | pod4 |
  |---|---|---|---|---|
  | honest-popularity | .092 / .25 | .102 / .24 | .052 / .15 | .061 / .26 |
  | posterior+evidence | .182 / .49 | .170 / .44 | .096 / .33 | .120 / .9998 |

  The posterior is about 2x the existing honest redeal in every format,
  which is roughly the 1.8x by which the table net's belief beat popularity
  on recall. That 1.8x turned into no strength at all, so the gate below is
  the real question, not a formality.
- **A defect in `+honest` on FRA, found by the census.**
  `mode_pool(SealedFra)` is built from the packs and holds no basic land, so
  the honest deal could never give an FRA opponent a basic (44,416 off-pool
  public cards across the FRA census). The popularity deal now uses the
  universe's names. The net-backed `+honest` path still reads `mode_pool`,
  which is part of the table net's encoding, so it is left alone. No
  recorded result is affected: the 2026-11-19 gate ran cube and SOS only.
- **`+pop`** (`EvalWeights::popularity_redeal`): the same deal as a
  profile suffix, with no table net. It is the gate's fair opponent.
- **Cost:** PERF `(-373)`. The record costs +0.06–0.08 % Ir with flags off,
  and the games replay identically.
- **The gate** (`.ladder/run_hidden_gate.sh`, pre-registered, NOT RUN: 18
  cells of about 250 search games each need a large box):
  - `fair`: `mcts-net67-256+evid` vs `+pop`;
  - `price`: `+evid` vs plain;
  - `pop`: `+pop` vs plain;
  - each on SOS, FRA and cube, seeds 4401 / 4503;
  - plus a 4-seat pod cell.

  Bar: `fair` mean >= 50.75 with no cell < 48.5 proposes `+evid` as the
  client's honest redeal. 49.25–50.75 is equal, and popularity stays the
  cheaper choice.

**Before the gate (2026-12-10): latency, a scored pre-read, and how well the
census holds up off its own decks.**

- **Search latency.** `CRAB_MCTS_TIMING`, `mcts-dflt-128` mirrors, SOS
  sealed `--games 2 --threads 1 --seed 5`, `profiling-fast`, three
  processes at once:

  | redeal | redeal per rollout | rollout sim per rollout | mean searched call |
  |---|---|---|---|
  | default | 6 µs | 1334 µs | 0.174 s |
  | `+pop` | 28 µs | 1590 µs | 0.210 s |
  | `+evid` | 26 µs | 1316 µs | 0.175 s |

  The posterior redeal costs +20 µs a rollout, about 1.5 % of search time on
  the material leaf (less under a net leaf), and is not a latency concern.
  `+pop`'s slower sims (+19 %) are one run of different games, unconfirmed.
- **Scored pre-read** (`det1` pilots, `profiling-fast`, 10 seeds per cell
  (4601 + 17i), 264 sealed or 512 cube games per seed; mean A win % ± SE
  over the seeds):

  | A vs B | SOS | FRA | cube |
  |---|---|---|---|
  | `+evid` vs `+pop` | 49.93 ± .31 | 49.30 ± .31 | 49.32 ± .19 |
  | `+evid` vs plain | 50.14 ± .31 | 50.46 ± .26 | 49.22 ± .25 |
  | `+pop` vs plain | 50.36 ± .24 | 50.60 ± .46 | 50.32 ± .22 |
  | `+post` vs `+pop` | 49.96 ± .24 | | 48.95 ± .24 |
  | `+evid` vs `+post` | 49.93 ± .27 | | 49.71 ± .31 |
  | `+post` vs plain | | | 49.26 ± .20 |
  | `+post` vs `+pop`, λ 0.9 | | | 49.46 ± .25 |
  | `+known` vs plain | 49.94 ± .09 | | 49.84 ± .11 |

  The scored pilot redeals only inside its sims (`sim_start_state`, about
  19 redeals a game), so it is a weak instrument. Three readings anyway:
  - honesty is free here, since `+pop` does not lose to the leaking
    default;
  - the posterior's 2x hand_hit buys nothing in SOS or FRA;
  - **in cube the posterior LOSES about 1 point** to both popularity and the
    truth (4 SE), and a flatter posterior (λ 0.9) loses less.

  Play quality is not monotone in hand_hit here (truth > popularity > flat
  posterior > sharp posterior). Not explained. The default redeal moves the
  real cards with their ids, while the posterior deals new cards into kept
  slot ids; nothing found there. The gate's cube cells will say whether it
  carries into the search.
- **Builder mismatch** (`--census-decks rated|client`; the bank stays
  heuristic). hand_hit, posterior+evidence / honest-popularity, seed 43:

  | decks | SOS | FRA |
  |---|---|---|
  | heuristic (the bank's own) | .182 / .092 | .170 / .102 |
  | rated | .127 / .072 | .158 / .087 |
  | client | .135 / .071 | .131 / .072 |

  About a quarter of the gain was the bank recognising its own builder. It
  stays about 1.8x popularity off-builder.
- **A mixed bank** (`CRAB_POSTERIOR_BUILDERS`). Heuristic + rated, scored
  on client decks, a builder the bank does not hold:
  - SOS .154 / .095 (heuristic-only bank: .135 / .071);
  - FRA .141 / .081 (.131 / .072).

  On heuristic decks it costs a little: SOS .171 (vs .182), FRA .168 (vs
  .170). **The default bank is now heuristic + rated.** Popularity gains
  from the mixed counts too. A bank holding the client builder as well
  (in-sample for client decks) does no better: SOS .147, FRA .147. Mixing
  helps, matching does not, and the learned builder takes minutes to build
  100 bank decks.
- **Commander decks the universe never saw** (`--census-decks held-out`:
  pods of the ~200 held-out precons, left out of the universe). The
  results:
  - hand_hit .079 vs .056 popularity (known decks: .120 vs .061), below
    the leaking default's .110;
  - deck_hit .49, since other lists for the same commander still describe
    half the deck.

  A player's own Commander deck sits nearer this row than the native one.
  15,600 seen-card observations (about 3 %) had a printed name the index
  lacks, in held-out decks only; not chased.
- **The gate script** gained `fair_{sos,fra}_client_4401` (`+evid` vs
  `+pop`, `CRAB_SEALED_BUILDER=client`), recorded beside `fair`.

## x35: blunders re-read on the fixed loader; x36: decking guards, encoder v9 (2026-12-09)

**x35** (`.ladder/x35`): the 89-item blunder set re-read with the nets
actually loaded. FRA leaves under the client pilot: fra-champion 82.2,
EH4 79.8, fra-distill 78.9; the scored bot 69.0. This is the reverse of
the ladder order (EH4 beat fra-distill by 1.45 pooled, x31). Ladders stay
the decider; the disagreement is open. The library items (5) fail for the
scored bot 3/5.

**x36a** (`.ladder/x36/run_a.sh`, pre-registered): decking and Fog guards
in `settle_action` (`decking_misplay`: drawing past the library with no
refill or Laboratory Maniac, refilling an opponent's empty library while
ours is not; `fog_wasted`: Fog against an attack under a third of life
with no own blocker at risk) plus `pick_deckout_refill` (Elixir with an
empty library). `-nd` turns all three off; it is not in `rf:all`. Blunders:
scored bot 69.0 -> 73.0 (library 5/5), client on EH4 79.8 -> 81.2 (pairs
16 -> 17 / 18). Client pilot vs `-nd`, sealed 120 x 12 paired: FRA on EH4
50.1 / 50.1 (3401 / 3503), SOS on the champion 49.7 / 49.6 (3601 / 3709),
pooled 49.9. **KEEP** (x33's bar: pooled >= 49.5, each format >= 49.0).

**x36** (`.ladder/x36/run_v9.sh`, pre-registered): encoder v9, GLOBAL_FEATS
57 -> 65: poison / 10 per side, a library-empty bit per side, a deck-out
ramp `(5 - min(len, 5)) / 5` per side, a decks-first bit (SHARD_VERSION 10;
v8 shards upgrade on read; v8 nets read bit-identically). Four nets on
EH4's H recipe (seeds 43 / 97 / 151 / 199; holdout AUC 0.8470 / 0.8478 /
0.8479 / 0.8475). EV9 (the four v9 nets) vs EH4 under the client pilot,
FRA sealed 120 x 12 paired: 50.1 / 51.2 (3801 / 3907), pooled 50.65;
blunders 80.7 vs 80.8. **PROPOSED** (bar: pooled >= 50.5, neither < 49.5,
blunders >= EH4 - 0.5). Adoption as the client FRA leaf is the user's call.
FRA has no poison or infect, so the gain is the library block. The certain
probe shows it directly: raw leaf on "my library is empty" 0.02-0.03 (EH4
0.12-0.14), on "theirs is empty" 0.86-0.88 (EH4 0.15-0.20). The controls
drop from ~0.2 to ~0.12: the probe's stalled boards read as losing for
seat 0 under both, so the [0.2, 0.8] control band is a board artifact
rather than a regression. The meter (exact deck-out read) is unchanged.

## x37: EV9 adopted; two-to-five-colour items (2026-12-09)

The user adopted EV9 as the client FRA leaf (`nets/fra-v9-s*.safetensors`;
`crabomination_client` `FRA_NET`, `bot_puzzles` `FRA_LEAF`).

Blunder set version 8 (98 items, 21 pairs): nine `Area::Colours` items on
made-up bodies with exact costs. Land choice for a two- and a five-colour
spell (twins, same lands in hand), pip-aware payment for two spells off
three or four lands (a basic beside a Tundra; a gold {W}{U}{B} beside a
{1}), and an Evolving Wilds fetch for a four-colour spell (twins, the
fourth colour differs). 20 reps (`.ladder/x37`):

| pilot | items /98 | colours /9 |
|---|---|---|
| scored (`dflt`) | 80.0 | 7 (never cracks Evolving Wilds) |
| client, champion leaf | 89.7 | 8 (casts the {U} 1/1, then passes the {W}{W} 2/2) |
| client, EV9 leaf | 89.9 | 9 |

The engine pays the dual item correctly (the Island for the {U}; the {W}{W}
stays castable), so the champion-leaf miss is the search's choice.

### x37b: what the misses are, and three fixes (2026-12-10)

Three agents diagnosed every remaining failure on the 98-item set.

- **Lord pair (client fails both): `-wd2` lifts a decided loss.** The
  discount moved a loss toward 0.5 by 0.02 a turn, so dying in one turn
  read 0.020, above a surviving but near-lost leaf (0.013), and Murder
  went on the creature whose death loses (`CRAB_MCTS_ROOT` traces). `-wl`
  (`win_discount_wins_only`): losses stay 0.0. Blunders 89.8 -> 91.8.
- **Dual item (champion leaf): the hold arm wins a 0.003 tie.** Cast vs
  hold read 0.670 / 0.673; the rollout cut values an untapped 2/2 over 2
  damage. `-hm<N>` (`hold_margin`): the hold must clear the best cast arm
  by N hundredths. `-hm1` 90.9; `-wl-hm1` 92.7, pairs 21/21.
- **landcycle_for_the_splash was the harness.** The search holds Absence
  (an instant) and exiles the 6/6 on the opponent's T4; horizon 2 ended on
  T3. Now horizon 3, as the surveil item already was.
- **Scored bot never cracks Evolving Wilds in a duel** (`land_ramp` is
  pods-only; the material eval never prices a tapped basic over an
  untapped land). `RF_LAND_FIX` (`fetchfix`, `-lf`): crack a free fetch
  for a colour `missing_colors` names. `fixes+rf:fetchfix` 2/2 on the
  fetch items (`fixes` 0/2). Off, ungated: the client already passes them.
- Other scored-bot misses are covered by `fixes` / `fixes-hr` (colour
  fixing, flash blocker, zero-power attacker, hold Murder) except: a pump
  on an unblocked attacker for lethal (`pick_combat_trick` reads only
  blocked fights), removal ranked by material over the one body that gets
  past the walls (kill_the_flier), and the save-the-answer class.
- **Save-the-answer (counter / Murder for a hidden Wurm, real_removal_23)**
  is the open class for every pilot. On real_removal_23 the hold arm wins
  main 1 and main 2 is searched afresh, the hold arm gets 14 rollouts and
  loses: holding is not carried across a turn's windows.

x37c gate (pre-registered, `.ladder/x37/run_gate.sh`): P-wl-hm1 vs P, FRA
on EV9 4001 / 4103, SOS on the champion 4201 / 4309; KEEP iff pooled >=
50.0 and each format >= 49.0.

**x37c result (2026-12-10): NOT kept.** P-wl-hm1 vs P: FRA on EV9 51.1 /
50.6 (4001 / 4103), SOS on the champion 50.0 / 48.1 (4201 / 4309), pooled
49.95 (bar 50.0), SOS 49.05. The puzzle gain (89.8 -> 92.7) did not carry
to games. FRA alone read +0.85; an FRA-only gate on fresh seeds (x37d,
the user's request) tests that, since choosing FRA after this read is
post hoc.

**x37d result (2026-12-10): FRA PROPOSE.** P-wl-hm1 vs P, FRA on EV9,
fresh seeds 4401 / 4503 (`.ladder/x37/run_fra.sh`, bar pooled >= 50.5 and
min >= 49.5): 51.8 [50.0, 53.6] / 50.5 [48.5, 52.5], pooled 51.15. With
x37c's two FRA seeds that is four cells at 51.1 / 50.6 / 51.8 / 50.5, all
above 50. Adoption for the FRA client pilot only is the user's call; SOS
stays on P.

**ADOPTED for the client's FRA duels, on the user's word (2026-12-23):**
`MctsConfig::with_fra_endgame`, built by `local_bot`. New FRA gates of the
client pilot are played from
`mcts-net67-menu-mc-df-anm10-wd2-wl-hm1-nn-ks-hr-ho-hc-sv-rs-kx-fp-ea+evid`.

**x38 stage 1 (2026-12-10): neither flag alone is the SOS cost.** SOS on
the champion, seed 4801, same decks: P-wl vs P 50.6 [49.0, 52.2], P-hm1
vs P 49.8 [48.2, 51.4]. The pre-registered bar (a cell < 49.0 names the
cost) is met by neither. x37c's 48.1 on seed 4309 was the two flags
together on one seed; whether that is an interaction or the seed is not
separated by this stage (the bundle was not rerun on 4801).

**x38 stage 2 (2026-12-10): the ladder order stands.** P-vb (EV9) vs P
(`fra-champion`), FRA 120 x 12 paired: 50.7 [48.6, 52.8] / 50.8 [48.7,
52.8] (seeds 4901 / 5003), pooled 50.75 against the pre-registered 50.5.
The single net's blunder lead (82.2 vs 79.8, x35) is read as the set's
bias, not a reason to reopen the leaf; neither cell clears 50 alone.

## x39: carry the hold; pump the face; aim at the evader (2026-12-10)

Three off-by-default flags for the misses x37b left open.

- **`-hk<N>` (`MctsConfig::hold_carry`).** `real_removal_23` traced
  (`CRAB_MCTS_ROOT`): the hold arm wins the precombat main on 86 rollouts
  (0.55-0.58 against 0.47 for the land drop), then the postcombat main is
  searched afresh, the land is played, and Tragedy Feaster reads 0.57-0.61
  against a hold at 0.49-0.55. Under the flag a hold that took a main
  window is priced through every round of that turn's later main windows
  (the anchor slot of `prior_search`) and a cast must clear it by N
  hundredths; a land drop is still taken. First build: on the champion
  leaf `attack_then_bolt_for_lethal` fell 20/20 -> 8/20, because near a
  won game the means sit inside the margin (Bolt to the face 1.000, hold
  0.980). A cast that wins every rollout (mean >= 0.995) is now taken.
- **`RF_FACE_PUMP` (`facepump`, `-fp`).** `pick_combat_trick` read only
  blocked fights. With the bit, a held pump goes on an unblocked attacker
  when it makes the damage at that player lethal.
- **`RF_EVADER_AIM` (`evader`, `-ea`).** Cast targets come from the
  engine's auto-targeter (the biggest creature); `clock_eval` never sees
  the alternatives. With the bit, in a duel, when the opponent's next
  swing (`clock_through`, the `clock_points` read with one creature
  removed) is still lethal with the chosen creature gone, a removal spell
  is re-aimed at the creature whose loss makes it not lethal.
  `rating_fix_mask` takes `adopted` as a name (`fixes+rf:adopted,facepump`).

Blunder set (98 items, 20 reps; scored 3 reps), `.ladder/x39`:

| pilot | leaf | items | real_removal_23 | attack_then_bolt |
|---|---|---|---|---|
| P | EV9 | 90.3 | 2/20 | 6/20 |
| P-hk10 | EV9 | 90.8 | 14/20 | 2/20 |
| P-hk100 (first build) | EV9 | 90.8 | 12/20 | 6/20 |
| P-fp-ea | EV9 | 90.2 | 1/20 | 6/20 |
| P-hk10-fp-ea | EV9 | 91.0 | 13/20 | 8/20 |
| P | champion | 90.0 | 0/20 | 20/20 |
| P-hk10 | champion | 90.3 | 11/20 | 20/20 |
| P-fp-ea | champion | 89.8 | 0/20 | 20/20 |
| fixes | - | 85.0 | | |
| fixes+rf:adopted,facepump,evader | - | 87.0 | | |

On EV9 `attack_then_bolt_for_lethal` fails in the first window (Bolt on
the 2/2 at 0.960 over a pass at 0.98, on the prior), before any hold is
carried: 15 of 15 traced failures under `-hk10`. Its 2/20 is that item's
own noise. The counter items (`save_the_counter_for_the_wurm`,
`hold_up_the_counter_over_the_two_drop`, `save_the_murder_for_the_wurm`)
still fail at margins 5, 10 and 100, none of them by a main-window cast
over a carried hold: on `hold_up_the_counter_over_the_two_drop` every arm
reads 0.02-0.03 (a lost board, the x23 "shell artifact") and the hold
never wins; `save_the_counter_for_the_wurm` is the fallback heuristic
countering the 2-drop on the opponent's turn, no searched window; and
the Murder is held through the seat's own turn (the hold wins both mains)
and then spent on the 2/2 in the opponent's block window, 0.164 against
0.150, before the Wurm is cast.
The search pilot already passed the two scored-bot items, so `-fp-ea`
moves nothing on its set.

x39 gate (pre-registered, `.ladder/x39/run.sh`, queued behind x38). Scored:
`fixes+rf:adopted,facepump,evader` vs `fixes+rf:adopted`, FRA 125 x 48,
seeds 43 / 97; KEEP iff both cells >= 49.8 and pooled >= 50.0. Search:
P-hk10 vs P and P-fp-ea vs P, 120 x 12 paired, FRA on EV9 5101 / 5303, SOS
on the champion 5201; per arm KEEP iff FRA >= 49.5, SOS >= 49.0 and the
three-cell mean >= 50.0, PROPOSE iff also the mean >= 50.5.

**x39 stage 0 (2026-12-10): the scored bits KEEP.** 50.1 [50.0, 50.2] on
both seeds (43 / 97), pooled 50.1. The bits change few games: of 5,947
pairs, 14 swept to the bits and 5 against, the rest split.

**x39 result (2026-12-11).** Search pilot, 120 x 12 paired:

| arm | FRA 5101 | SOS 5201 | FRA 5303 | FRA mean | 3-cell mean | verdict |
|---|---|---|---|---|---|---|
| P-hk10 | 48.1 [46.3, 49.8] | 49.9 | 49.4 | 48.75 | 49.13 | **not kept** |
| P-fp-ea | 51.2 [49.4, 53.1] | 50.5 | 49.2 | 50.2 | 50.3 | **KEEP**, not proposed |

The hold carry costs games: its FRA 5101 cell is the one interval in the
gate wholly under 50, and FRA fails the 49.5 bar. Holding through the
second main wins the save-the-answer puzzle (2 -> 14 of 20) but not
games; where it loses them is not traced. A puzzle where holding is right
is not a sample of the positions where the search holds. `-hk` stays off; the class
stays open. `-fp-ea` (the scored-bot bits on the search pilot's weights)
is no loss; with stage 0's 50.1 the two bits are an adoption candidate
everywhere (the user's call), but they buy almost nothing in games.


## x40: the honest redeal on the client pilot; x41: half the training games; a four-agent review (2026-12-12)

**x40** (pre-registered, `.ladder/x40/run.sh`). Client pilot P, FRA leaf
EV9, SOS/cube leaf the champion. Paired, sealed 22 x 12, cube 32 x 8, seeds
4401 / 4503. (A script bug, `$1` read after `shift 5`, killed the first
launch after one cell; relaunched unchanged, the cell kept.)

| cell | SOS 4401 | FRA 4401 | cube 4401 | SOS 4503 | FRA 4503 | cube 4503 | mean | min |
|---|---|---|---|---|---|---|---|---|
| fair: P+evid vs P+pop | 49.6 | 50.0 | 51.6 | 50.4 | 53.4 | 52.3 | **51.22** | 49.6 |
| price: P+evid vs P | 48.5 | 44.7 | 48.4 | 48.9 | 48.9 | 48.0 | 47.90 | 44.7 |
| pop: P+pop vs P | 49.2 | 48.1 | 48.0 | 49.6 | 47.7 | 47.7 | 48.38 | 47.7 |

Beside them: `fair` on client-built decks (decks the posterior's bank does
not hold) SOS 48.9, FRA 55.3; pod `mcts-dflt-256+evid` vs `mcts-dflt-256`,
4 seats x 240, share 24.6 % +- 2.3 (0.98x its due, [0.81, 1.16]).

- **fair: PROPOSE +evid** (mean 51.22 >= 50.75, min 49.6 >= 48.5). Among
  honest redeals the evidence posterior beats plain popularity.
- **Honesty is not free for either** (bar: mean >= 49.5, min >= 48.0).
  Dropping the leak costs ~2.1 (posterior) / ~1.6 (popularity) points vs
  the bot that redeals the opponent's real cards. That gap is the leak's
  value, not a defect (review below).
- Adoption (the client's honest redeal) is the user's call, and two
  defects come first: (1) the menu search's policy priors
  (`policy_pilot.rs` `hidden_safe`) still call the leaking
  `determinize_hidden` under `+evid`/`+pop`, so x40 measured "mostly
  honest" (the leak flatters the honest arms; `fair` shares it); (2)
  `posterior::universe_for` falls back to the SOS bank for any non-FRA,
  non-Commander game and only `bot_ladder` pins cube, so a client Cube or
  constructed game would be dealt SOS cards.

**x41** (pre-registered, `.ladder/x41/run.sh`). In x36, `--stop-after-stale
12` never fired: under `--lr-cosine auto` holdout AUC sets a best until
the anneal ends (every seed's best is at 68-70k of a 68.5k horizon), so
stale-based early stopping saves nothing in this recipe; the teacher
(distillation) is already in it. Instead: x36's V9 recipe and binary with
`--games 125000` (the cosine horizon shrinks with it), seeds 43/97/151/199,
nothing else on the CPU, two at a time (20 GB free < 45). EVH = the four.

- Training: 1,901-1,924 s per run at 65-66 games/s; four nets in 64 min
  wall (x36: ~5,000 s per run, ~2 h 50 for four, but shared with gate cells
  and so not a clean speed read).
- Holdout AUC (r88 frozen shard): EVH 0.8403 / 0.8429 / 0.8418 / 0.8425,
  mean 0.8419, vs EV9 ~0.8483: -0.006.
- **Gate, P-vb EVH vs P EV9, FRA 120 x 12 paired: 49.4 [47.5, 51.4] (4101),
  50.1 [48.2, 52.1] (4207), pooled 49.75 -> half budget FREE** (bar: pooled
  >= 49.5, no cell < 48.5). The lower AUC does not show in games (as in x20:
  AUC and strength decouple near the top). Proposed as the FRA training
  recipe, halving a round (the user's call); EV9 stays the leaf.

**Review (four read-only agents, findings checked against the code).**
- Trainer correctness: clean. No holdout leak; λ-return under
  `--relabel-mode new` sound; v8 teachers zero-widened onto v9 exactly. The
  74.3k-step runs are `--tail-reuse 3` (5,859 steps at the 0.1 LR floor
  after the actors stop); holdout AUC falls 0.0004-0.0012 in that tail.
  `best.safetensors` predates it, so no shipped net is affected.
- Trainer throughput: the runs are not actor-bound (actors alone 171-269
  g/s, x20). Both `relabel_*_new_rows_chunked` (lib.rs) hold `window.lock()`
  across the forward passes, stalling the actors for the whole pass; the
  learner sleeps 200 ms when ahead of the pin while actors get only
  `pin_slack` = 8 games, so both sides idle (~100 g/s cap per driver); the
  teacher relabel re-packs rows per net and syncs every 512 rows. Unfixed,
  unmeasured.
- `-fp` / `-ea` (x39): off is bit-identical, but on: the fight loop returns
  before the face pump is reached; the pump ignores prevention, infect and
  lifelink blockers; `rf_evader_aim` filters legality after `min_by_key`,
  can re-aim a shrink onto a creature it does not kill, and can undo
  RF_AIM's fizzle guard. x39's 50.3 measured the flawed version.
- Honest redeal: dealing is sound (nothing impossible, sizes kept, known
  cards pinned, right perspective, no leak into the game). Besides the two
  adoption defects above: the mulligan sim ignores `+evid`/`+pop`; a look
  at another player's library stamps the owner's bit, not the looker's;
  cards revealed into a hand are never stamped known. Open hypothesis: the
  posterior (λ 0.25) collapses onto 1-3 bank decks by midgame; one FRA
  `price` cell at `CRAB_POSTERIOR_LAMBDA=0.9` would test it.

## x42: trainer throughput, the review's fixes measured; bot fixes from the review (2026-12-12)

**Trainer.** (1) `relabel_*_new_rows_chunked` copy each chunk out under the
window lock and forward it with the lock released (was: lock held across 5
forwards per chunk); (2) the learner naps `--learner-nap-ms` (default 10,
was a fixed 200); (3) `--pin-slack` (default now 256, was `max(actors,
8)`); (4) `stats.jsonl` gains `actor_pin_wait_s` / `actor_lock_wait_s`.
`CRAB_RELABEL_HOLD_LOCK=1 --learner-nap-ms 200 --pin-slack 8` is the old
coupling.

x42 (pre-registered, `.ladder/x42/run.sh`): one binary, x41's H recipe at
30k games, three arms at once (same contention), seeds 43 / 97. Bar: >=
1.2x actor games/s on both seeds at AUC within 0.003.

| seed | arm | actor g/s | wall | actor pin wait | actor lock wait | AUC @14k |
|---|---|---|---|---|---|---|
| 43 | old | 66.2 | 528 s | 984 s | 106 s | 0.8169 |
| 43 | new (1+2) | 88.9 | 384 s | 639 s | 3.6 s | 0.8176 |
| 43 | + slack 256 | 120.6 | 319 s | 250 s | 5.5 s | 0.8175 |
| 97 | old | 64.6 | 509 s | 1001 s | 126 s | 0.8129 |
| 97 | new (1+2) | 83.9 | 416 s | 718 s | 2.1 s | 0.8129 |
| 97 | + slack 256 | 108.7 | 361 s | 380 s | 4.2 s | 0.8138 |

new / old 1.34x / 1.30x; slack / new 1.36x / 1.30x: both pass, both are the
defaults. Old -> slack: 1.82x / 1.68x actor games/s, 1.66x / 1.41x wall.
Rates are with three drivers and a test build sharing the CPU. Not done:
packing once for the five relabel nets (each candle `Trainer` owns its own
CUDA device object, so a batch cannot be shared without restructuring).

**Bot fixes (all behind off-by-default bits or honest profiles; tests
pass).** `-fp`: the lethal face pump is read before the fight loop, skips
prevented and infect attackers, and adds lifelink blockers' gain to the
life to beat. `-ea`: legality filtered before the minimum, the new target
must die to the spell (`removal_kills`: indestructible, marked damage), and
no re-aim at a permanent our pending answer removes
(`evader_aim_reaims_only_at_a_legal_kill`). Honest redeal: under
`+evid`/`+pop`/`CRAB_HONEST` the search's decision base (priors, cut,
confident skip) redeals like `MctsBot::determinise` (`HonestScope`);
`posterior::universe_for` returns SOS or cube only when most cards in play
belong to it, else `None` and the honest redeals stand down (constructed
games used to be dealt SOS decks). x39's `-fp-ea` and x40's `+evid` numbers
predate these fixes.

## x43: the review's three remaining honest-redeal gaps closed; re-gates queued (2026-12-12)

**Fixes (the `known_to` record: read by redeals that pin known cards, the
honest profiles and `known`, by the view's known library top and the
encoder's `known_top`; plain P's redeal does not pin).** (1) A look at another player's library marks the looker,
not the owner: the scry/rearrange paths stamp the chooser's bit before the
decision, and the answer handlers keep those masks over the owner's bit
that `admit` adds on reinsertion (`library_masks_to_keep`). A Portent at an
opponent used to tell the opponent's bot its own next draws.
(2) Public cards reach a hand known to all: a spell put on the stack face
up (`push_stack`), a face-up card leaving exile (`move_card_to`; stamped on
the way out because some exilers turn the card face down after it lands),
and a filtered tutor's find into a hand ("search for a basic land, reveal
it"; an any-card tutor reveals nothing). (3) The mulligan sim deals the way
an honest profile's search does (observe, pin, shuffle, redeal, unpin) and
no longer from the opponent's real unseen cards. Tests:
`a_look_at_another_library_marks_the_looker_not_the_owner` (fails with the
restore disabled), `public_cards_reach_a_hand_known_to_all`.
Not fixed: the `+pop` side's copy cap and hand-id reassignment (`fair`'s
baseline, not the shipped arm), and the posterior-collapse hypothesis.

**Gates (.ladder/x43/run.sh, pre-registered).** Stage 1, `P+evid` vs P on
x40's six price cells (honesty FREE iff mean >= 49.5, no cell < 48.0;
x40 read 47.90). Stage 2, `P-fp-ea` vs P on x39's three cells (KEEP /
PROPOSE as x39; x39 read 50.3 on the flawed version).

**Results (2026-12-13).** Stage 1: `P+evid` vs P 47.7 / 49.6 / 49.2 /
50.0 / 48.9 / 47.7, mean 48.85, min 47.7: NOT free by the bar (x40 read
47.90 / min 44.7 before the fixes), so honesty still costs about 1.2 points
against a pilot that peeks. Stage 2: `P-fp-ea` vs P FRA 49.9 / 50.8, SOS
50.3, mean 50.33: KEEP, not PROPOSE.

## x44 + adoptions: the honest pilot ships; the speed audit's first fixes measured (2026-12-13)

**Adopted (the user's call, 2026-12-13, on x43's numbers).** The client
and lobby pilots now carry `-fp-ea` (`MctsConfig::with_review_fixes`) and
the evidence redeal (`with_evidence_redeal` = `EvalWeights::evidence()`):
the bot no longer reads the opponent's hidden cards, at x43's measured
price of ~1.2 points against a pilot that does. `CRAB_BOT_EVID=0` restores
the peeking pilot in the client. The x41 half budget (125k games, the
same score as 250k) is the default of `scripts/train_fra_leaf.sh`, the
recipe-H trainer command written down once.

**x44 (trainer A/B on the speed audit's T1/T5/T6, 30k games, seeds 43/97).**
Actor throughput 140.8 -> 141.3 and 136.7 -> 139.3 games/s (1.00x /
1.02x), AUC unchanged (0.8181/0.8178, 0.8119/0.8112). Relabel only 5-7 %
faster from the size sort: padding was not the cost, the five forwards
(four teachers and the student) per row are. Hence step 2's T2/T3: the
teachers forward once per new row on their own thread, sharing one device,
and the relabel pass forwards the student alone (`CRAB_TEACH_INLINE=1`
keeps the old path for the A/B).

## x45: the teacher thread measured; menu parallelism costs no instructions; the rollout combat census (2026-12-13)

Box shared and loaded (load average 30-50 from other jobs), so wall-clock
arms ran at once and the bot side was read in instructions too
(.ladder/x45/run.sh, cgab.sh, census.sh).

**Trainer (T2/T3; x42 recipe H, 30k games, old = c2c93b04f's st).**
Wall 329 -> 298 s (s43) and 386 -> 350 s (s97), 0.91x both; actor pin
wait 105.7 -> 0.0 s and 164.4 -> 7.1 s; the learner's relabel 153 -> 60 s
and 162 -> 92 s; AUC at the last common checkpoint 0.8174 -> 0.8179 and
0.8122 -> 0.8125. KEEP. The actors no longer wait on the learner; the run
is now actor-bound.

**Bot (R3/R4, P-mt4, 4 menu workers as the client).** Wall clock, both
arms at once beside a callgrind run: searched p50 0.074 -> 0.066 s, mean
0.092 -> 0.109 s, p99 0.37 -> 1.26 s, but the untouched leaf forward also
rose and rollout sim per rollout +37 %: contention, unreadable. Callgrind
(P-it64-mt4, SOS sealed, 2 games, threads serialized): instructions per
rollout 8.26M -> 7.06M, per simulated action 125k -> 109k. R3/R4 add no
work; their latency gain (the point of them) still wants a quiet-box read.

**Census (step 3; P-it64, SOS sealed, 2 games, callgrind).** Rollouts are
96.7 % of instructions; the heuristic rollout policy
(`HeuristicBot::next_action_inner`) 69 %. `pick_attacks_scored` alone is
40.6 % (bar 25 %): 1.06M instructions per attack decision, 2.2 simulated
combats each (`simulate_attack_leaf`, ~30 `sim_step`s on a clone,
470k instructions per sim); `pick_blocks_scored` 10.2 %,
`attack_chain_candidates` 9.5 %. Lead: a cheaper attack pick inside
rollouts (fewer or cheaper sims, a cache by board). It changes play, so it
needs a ladder gate (speed bought vs strength lost); up to ~40 % of
rollout cost is on the table.

## x46-x48: deck recommender rerun, a manual game audit, four bot fixes gated (2026-12-14)

- **x46 recommender rerun.** Gauntlet 4-cell means: won2 66.57, V9 66.35,
  won 66.24, FC 66.14, x25 G4 65.35, v2 46.98. won2 stays the best build.
- **Audit (4 agents over x46's traces)** found four bot bugs, fixed in
  862bc378f behind `CRAB_AUDIT46_OFF` (mask; default all on), each with a
  regression test that fails with its bit off:
  1 self-kill veto (Cast Away Doubt at 2 life), 2 self-mill counted by the
  decking guard (prepare spells, ETB mill triggers), 4 trample counted by the
  lethal block cover, 8 a landcycler's own pips leave the fetch demand.
  Not fixed: Vigorbloom Charm's `Seq[AddCounter, Fight]` isn't removal to
  `removal_leaf` (v2 deck only).
- **Client stall (d96c8cb6f):** two identical `ChooseTarget` prompts in a row
  (two Massacre Girl triggers) shared a `DecisionKey`, so the second never
  showed. The UI now re-shows a look-alike prompt after an answer was sent.
  Engine and bot resolved both triggers in a repro; the bug was UI-only.
- **x47 gate (pre-registered; client pilot, fixes on vs off peer, 22 games):**
  FRA s4701 49.2, FRA s4702 53.4, SOS s4703 **47.0**; pooled 49.87. Fails the
  bar (cell under 48.0) on SOS only.
- **x48 (pre-registered follow-up):** each fix alone vs all off on SOS s4703:
  self-kill 49.6, self-mill 52.7, trample 51.1, cycler 49.6; full bundle on a
  fresh SOS s4704: 51.5. No fix costs on SOS; x47's 47.0 reads as noise.
  Verdict: KEEP all four (default on).

## x49-x50 + game records: won2's mana, the Vigorbloom Charm hold, every client game replayable (2026-12-14)

- **Game records (`server::game_record`).** The client now keeps every game
  it plays under `<config dir>/crabomination/games` (newest 100, ~0.45 MB
  each, mostly the starting state): the starting `GameState`, the RNG
  position, then one line per `perform_action` call with the RNG position it
  ran at. The RNG is the one field a serialized state leaves out, so a record
  replays exactly. A take-back is "back to before line k" (replayed, not
  restored from JSON); a debug edit writes the whole state. `bot_ladder
  --replay FILE` lists a game; `--at N` prints the board before line N,
  `--ask PROFILE` asks a pilot for its move there, `--dump OUT.json` writes
  the state. `CRAB_GAME_RECORD_DIR` records every match a process runs.
  Finding on the way: a mid-game state does **not** round-trip through
  serde exactly (resumed at a turn-8 position, a cube game drifted by 2 life
  four turns later), so debug exports' `full_state` is not bit-exact as its
  doc claims.
- **x49 (pre-registered): won2's land split.** won2 (9 Plains / 7 Swamp) vs
  the same spells at 8/8 and 7/9 and won; gauntlet, judges V9 + FC, seeds 43
  97 151 199 (8 runs). Mean diff vs won2: 8/8 +0.02 (ahead 4 of 8), 7/9
  -0.87 (0 of 8), won -0.47. Keep 9/7: the audit's "short on Swamps" read
  doesn't move the win rate.
- **Vigorbloom Charm (`A46_FIGHT_HOLD`, bit 16 of `CRAB_AUDIT46_OFF`).** A
  fight behind counters or pumps (the Charm's "+1/+1 counter, then fight")
  counts as removal for `RF_MODE_HOLD`, so the draw mode is held with a full
  hand. **x50 (pre-registered):** v2 (the deck that plays it) and won2
  through the gauntlet, fix on vs off, judge V9, 4 seeds: v2 on-off -0.28
  -0.07 -0.05 -0.27, mean **-0.17** (bar: keep unless under -0.5); won2
  +0.00 on every seed (the hold never fires without the Charm). KEEP by
  the bar, but the sign is against it on every seed: holding the Charm buys
  nothing measurable.
- **Two audit leads closed without a change.** Gallia's main-phase returns
  were already ruled out (she enters tapped either way; a hold halved her
  activations). Massacre Girl attacks: with her out the scored pilot sends
  creatures into bigger blockers 14 % of attacks vs 5 % (60/419 vs
  202/3,725), mostly alpha strikes at a low opponent life where each death
  drains 1. Two of 20 Liliana deaths are lone attacks at 19-20 life (a 2/2
  into an untapped 3/3): the eval prices the drain and counter but not
  Liliana's exhaust reanimation. An eval gap (activated-ability value), not
  a rules bug; not fixed.

## x54 / x55: an offline proxy for value-net gates; the actor census (2026-12-21)

No training run in either (the training-run half of the 2026-12-21 idea list waits in TODO.md).

**x55, actor census.** `selfplay_train --write-holdout PATH --dump-all-rows --holdout-games 100
--actors 1 --actor-rated-decks`, `CRAB_SEALED_SET=fra`, is recipe H's exact actor workload with no
learner (default pilot both seats, rated sealed builds; ~40 games/s on one thread, 129 rows a game,
~10 KB a row, so 125k games ≈ 16 M rows ≈ 160 GB uncompressed — the "saved corpus" idea needs a
compact format first). Callgrind (`profiling-fast`): heuristic decisions 85.5 % of instructions,
**`pick_attacks_scored` 47.2 %** (2,260 picks, 7,759 sims, 3.4 sims and ~944 k Ir a sim),
`pick_blocks_scored` 10.3 %, row encoding 2.4 %, deck building < 1 %. The chain already reuses the
menu's sim scores, so a pick's remaining cost is the sims themselves (ordinary engine work: priority,
steps, layers, SBA). The census also found the strip-answer repeats taken as PERF `(-381)` (FRA
actors -1.2..-2.7 %, rows byte-identical). PERF (V8) closed the greedy shortcut; an exact cheaper
attack picker is the open lead.

**x54, an offline proxy for gates** (`.ladder/x54/REPORT.md`, pre-registered in `PLAN.md`). 9 FRA
leaves with search-pilot gate results (8 decisive pairs, 2 ties; r82 / r86 / fra-distill / fra-hard
recovered from git into `.ladder/x54/nets/`), 7 scored-pilot pairs. ⚠ The archive is winners only:
every net that lost or tied a gate since x20 was deleted, so "the newer leaf wins" already orders 7 of 8.

| proxy | search pairs (/8) | Spearman | scored pairs (/7) |
|---|---|---|---|
| holdout AUC | 6 | 0.65 | 7 |
| late-third Brier (pre-registered) | 7 | 0.77 | 7 |
| **late-third AUC (post hoc)** | **8** | **0.92** | 6 |
| blunder set (98 x 20) | 4 | 0.22 | 6 |
| newer-leaf baseline | 7 | 0.95 | 5 |

Verdict: blunders and the leaf-pair items do not predict gates (their seed spread is wider than a gate
pair); plain AUC predicts the scored gate, not the search gate; nothing passes the pre-registered rule
for the search gate. **Late-game AUC is the one lead** (8/8 at every late cut, 95 % of game bootstraps)
but it was chosen from ~12 metrics after the fact and gives direction, not size (r = 0.52 with the
margin): at best a veto. `selfplay_train --score-holdout` now prints "AUC late", scores `a+b+..`
ensembles, and `CRAB_HOLDOUT_DUMP=DIR` keeps raw predictions. **Prospective test, free:** before each
future value-net gate, record candidate vs reference "AUC late" and pre-register "higher predicts
pooled > 50"; keep losing nets (3 MB each) so the archive stops being winners only; re-score after ~6 pairs.

## x57: a quarter of the original training budget passes the no-loss bar, barely; the trainer is learner-bound (2026-12-21)

Pre-registered in `.ladder/x57/run.sh` before any training. Recipe H with `GAMES=62500` (125k is the adopted
budget, 250k was EV9's), seeds 43 / 97 / 151 / 199, EVQ = the four averaged. Gate: the client pilot on EVQ vs on
EV9 (the client leaf), FRA sealed 120 x 12 paired, `--pin-search`, on a `scripts/pgo_gate_build.sh` binary whose
check cell was identical to plain.

- **Gate: 49.2 [47.3, 51.1] (5701), 49.9 [48.0, 51.8] (5809), pooled 49.55 +- 1.34 -> passes** (bar: pooled >= 49.5,
  no cell < 48.5) by 0.05. The interval is [48.2, 50.9], so a loss of up to ~1.8 points is not excluded, and x41's
  125k arm (49.75) sat under 50 as well. Read it as "cheap enough for screening recipes", not as "no cost". The
  client leaf stays EV9; whether 62.5k becomes the default budget is the user's call.
- Holdout AUC per seed 0.8307-0.8323 (x41 at 125k: 0.8403-0.8429); ensemble 0.8352 vs EV9 0.8514.
- **Proxy, recorded before the gate:** AUC late EVQ 0.9743 < EV9 0.9771 predicted pooled < 50; it came out 49.55, so
  the direction held (prospective pair 1 of ~6). Weak evidence: the result is within noise of 50, and plain AUC
  predicted the same direction. The nets are kept in `.ladder/x57/nets_Q_s*`.
- ⚠ `run.sh` and `proxy.txt` call `.ladder/x54/nets/H*` "EVH (x41's 125k nets)". They are **EH4**, x31's hard-row
  ensemble (`fra-hard-s*`, md5-checked against ed8bb9a41); x41's nets were deleted. Its row (AUC 0.8495, late
  0.9757) says nothing about the 125k budget. Neither the gate nor the prediction used it.

**Trainer speed.** Stage 0: the PGO + `(-382)` order cuda trainer, FRA actor-only, 200 games: -42.7 % cycles vs plain
cuda `release-fast`, shards byte-identical. In the runs: 64.7 games/s each with **four** drivers at once = 259 g/s
in all, against x41's 65.4 each with **two** = 131 g/s (older tip, plain build), so about 2x the aggregate; four
nets took 16 min (x41: 64 min at twice the games). How much of the 2x is PGO and how much is running four was not
separated.

**The limit is now the learner, not the actors** (this reverses x45). Per driver the four actor threads waited
~2,308 s on the steps-per-game pin out of 4 x 795 s, i.e. **73 % idle**; lock wait 5 s. The learner's time while
actors played: optimizer step ~79 %, relabel ~20 %, sampling ~1 %, with the GPU at 100 %. Faster actors, thread
layout and pinning have nothing left to give this recipe at four drivers.

**About half the GPU work is the teachers.** `--bench-learner` on the r88 holdout, `st_pgo_layout`, alone / four at
once: step 5.1 / 12.1 ms (batch 256), scoring 215k / 89-106k rows/s each. A 62.5k-game run scores 8.0M rows with four
teachers and once with the student, and takes ~17k steps: ~83 s / 21 s / 52 s of a quarter GPU, so teachers ~53 %.
(⚠ x58: those step times are low. `--bench-learner` timed a second packing of each batch apart from the step, and the
GPU's queue drained into it; back to back, four processes take ~15.2 ms a step, not 12.1.)
Four runs sum to ~620 s against ~795 s observed, so the split is an estimate. The four runs each score their own
stream; one stream shared by the four members would score it once (~1.67x on this phase, TODO). The post-game tail
(~100 s, `--tail-reuse 3`) is **not** waste here: `best` came from it in 3 of x57's 4 runs and 2 of x41's.

## x58: four nets on one shared actor stream: 2x faster, FAILS the no-loss bar (2026-12-22)

`selfplay_train --member-seeds 43,97,151,199` (`scripts/train_fra_leaf.sh OUT 43,97,151,199`): one process, one window,
a learner thread per member. Games are simulated once and the teachers score each row once; every member keeps its own
init, batch draws, bootstrap labels, checkpoints and `best`. Pre-registered in `.ladder/x58/run.sh`.

**Gate: FAILS.** The client pilot on SHQ vs on EVQ (x57's four nets, same per-member budget, a stream each), FRA sealed
120 x 12 paired, `--pin-search`: 48.7 [46.9, 50.5] (5903), 48.8 [47.0, 50.7] (6011), **pooled 48.75 +- 1.30** (bar:
pooled >= 49.5, no cell < 48.5). 164 A-sweeps to 200 B-sweeps over 1,435 pairs, z = -1.89 from 50.
- The interval is [47.4, 50.0], so this is "not shown free", with a loss of ~1 point the best estimate, not a proven one.
  It is also one training per arm, and the interval does not cover the luck of which games the one stream dealt.
- EVQ itself was 49.55 against EV9, so SHQ is **not** a candidate for the client leaf and no EV9 gate was run.
- Adopted: nothing. Ensembles keep a process and a stream per seed; `--member-seeds` stays as an opt-in, because the
  next arm and the batched learner step both build on it. Nets kept in `.ladder/x58/nets_S/`.
- Reading: the four members see 62.5k distinct games between them instead of 250k. The spread column does not show it
  (below), so member disagreement on a holdout does not certify a shared stream.
- Next arm, as pre-registered (needs the user's go-ahead): the same shared run on **125k games at half the steps a
  game**, so the same learner steps on twice the distinct games. Estimate ~650 s for four nets (another ~83 s of
  teacher scoring and ~80 s of bootstrap labels), still ~1.5x under x57's 964-970 s.

**Cost.** Four nets at 62.5k games each in **490 s**, against 964-970 s as four processes (x57): ~2.0x, and 2.15x on
the games phase (370 vs ~795 s to step 16,000). x57 estimated 1.67x from the teachers alone; the unused deck net
(~10 % of learner time, now `--no-deck-net`) and the event change below are the rest. Conditions differ in x57's
favour (idle box, PGO trainer; x58 ran a plain build beside another project's load). Same-hour A/B on 2,500 games:
39.8 s as four processes, 19.9 s shared. Actors still wait on the pin (197 of 4 x 397 s), so 6 or 8 threads gain
nothing. RAM is one window instead of four; VRAM 6.2 GB.

**Exactness.** On a fixed shard with no actors: one net is byte-identical to the previous tip's (22 tensors, deck net
too), and a member trained in a group of three is byte-identical to the same net trained alone. The data is the only
difference from x57: one set of 62.5k games seen by all four, not four sets.

**Threads against processes** (`--bench-learner`, four nets at once, ms a step each; one alone 4.15):

| | quiet box | loaded box (5 interleaved rounds) |
|---|---|---|
| four processes | 15.2 | 16.1 |
| four threads | 14.4 | 18.5 |
| four threads, cudarc events off (adopted) | **13.1** | 16.7 |
| four threads or processes, a CUDA context each | 15.2 | - |

cudarc makes two CUDA events per allocation for stream ordering that candle's per-thread streams never use, under the
context's lock. Off by default now, `CRAB_CUDA_EVENTS=1` restores them. Losses are identical in every arm. Four at
once is only ~1.27x one after another, so the step is still mostly serial: stacking the four members into one batched
forward is the next learner lever.

**Holdout, recorded before the gate** (`--score-holdout`, new `spread` column = the members' mean disagreement):

| | AUC | AUC late | spread | gain over mean member |
|---|---|---|---|---|
| SHQ (shared) | 0.8337 | 0.9730 | 0.0278 | +0.0028 |
| EVQ (x57, separate) | 0.8352 | 0.9743 | 0.0283 | +0.0036 |
| EV9 (client leaf) | 0.8514 | 0.9771 | 0.0282 | - |

Members sharing every row disagree almost as much as members with rows of their own: the spread comes from the init
and the batch draws, not the data. Prediction by the pre-registered rule (late AUC lower): pooled < 50. **It held
(48.75), prospective pair 2 of ~6**; plain AUC called both pairs the same way, so they do not yet separate the two.

## x59: the shared stream on 125k games, VOID: the actors outran the teachers and most steps trained on raw results (2026-12-22)

x58's pre-registered next arm: four members, one stream, 125k games at 0.137 steps a game (same learner steps, twice the
distinct games), eight actors. **The nets in `.ladder/x59/nets_S2` are not the recipe and say nothing about it.** The gate
was stopped before either cell had printed a result, so its seeds (6101 / 6203) are still fresh.

- **Symptom:** `loss_win` 0.18 from step ~2,000 to ~17,000 (0.0035-0.0070 through x58) and relabel time 0 %. 0.18 is
  the squared error against raw game results; the recipe fits λ-returns.
- **Cause:** the teacher thread (x44) had no back-pressure, and its mark moves once a pass, over everything pushed since
  the last. Half the steps a game plus eight actors pushed rows faster than four teachers score them; one pass outlasted
  the 500k-row window, so it labelled only rows already evicted, and the next started a whole window behind. The labelled
  samplers then fell back to raw results without a word. Another job took GPU time from 05:43, but the loss was already
  0.057 at step 2,000, before it started.
- **Missed by the pre-run timing:** 5,000 games barely turn the window over once, and only games/s was read. The
  264 games/s it showed for eight actors was the teachers falling behind, not a rate the GPU can hold.
- **Not affected:** every other surviving run, from its `stats.jsonl` (EV9, x41, x42, x44, x45, x57, x58): `loss_win` max
  0.0081. x57's and x58's verdicts stand.
- **Fix:** actors wait while the teachers are more than an eighth of the window behind (`SampleWindow::teacher_behind`), and
  a learner that has had labels waits for more instead of drawing raw results. `learner done` reports the steps taken before
  the first labels, `stats.jsonl` has `actor_teach_wait_s`, and the closing `actors:` line has both waits.
  Test: `actors_that_wait_for_a_slow_teacher_keep_the_window_labelled` (the unheld arm reproduces the fault).
- **Checked on the trainer**, 14,000 games, eight actors, the GPU shared with another job, `loss_win` at steps 500 / 1,000 /
  1,500 / ~1,880: before 0.0042 / 0.1003 / 0.1870 / 0.1959, after **0.0045 / 0.0037 / 0.0040 / 0.0041**, 0 raw steps. 72.7 ->
  62.8 games/s, the price of scoring every row. (Quiet-GPU speed: x59b below.)
- ⚠ **Read `loss_win` before gating a teacher run**: above ~0.02 after the first checkpoint means raw labels.
  `.ladder/x59/run_b.sh` stops before its gate on that sign.

## x59b: one shared stream of 125k games at half the steps a game PASSES the no-loss bar (2026-12-22)

x59 rerun on the fixed trainer, pre-registered in `.ladder/x59/run_b.sh`: seeds 43 / 97 / 151 / 199 on one stream,
`GAMES=125000 STEPS_PER_GAME=0.137 ACTORS=8 scripts/train_fra_leaf.sh OUT 43,97,151,199`. SH2 = the four averaged, in
`.ladder/x59/nets_S3/`.

- **Gate: 51.0 [49.1, 52.8] (6101), 49.9 [48.2, 51.7] (6203), pooled 50.45 +- 1.26 -> passes** (bar: pooled >= 49.5, no
  cell < 48.5). The client pilot on SH2 vs on EVQ (x57's four separate 62.5k streams), FRA sealed 120 x 12 paired, x58's
  gate binary. 177 A-sweeps to 164 B-sweeps over 1,439 pairs. The interval is [49.2, 51.7]: a loss above ~0.8 is
  excluded, a gain is not shown.
- **Labels:** `loss_win` max 0.0073 over every checkpoint, 0 raw steps.
- **Against x58** (48.75 on 62.5k shared games): same learner steps, twice the distinct games. It fits the reading that
  distinct games were what x58 lacked, but the two were gated separately with one training each, so it is not proof.
- **Speed.** The run itself took 1,484 s because another job held most of the GPU from its third minute. On a free GPU,
  20,000 games with no tail: **245 games/s with eight actors** (150 thread-s waiting on the teachers), 181 with four (no
  waits, so actor-bound), `loss_win` 0.004 in both. That makes a full run ~510 s + ~93 s of tail = **~600 s for four
  nets, against x57's 964-970 s, ~1.6x**. Projected from the 20k-game rate; no uncontended full run has been timed.
- **Holdout, recorded before the gate:** SH2 AUC 0.8364, late 0.9743, spread 0.0248 (EVQ 0.8352 / 0.9743 / 0.0283). Late
  AUC ties, so the rule made **no call** and the pair does not count (still 2 of ~6). The lowest spread of any set went
  with a pass, and x58's normal one with a fail: spread does not predict the gate.
- **ADOPTED 2026-12-22 (the user's call)** as the way to train a set of FRA nets: `scripts/train_fra_leaf.sh OUT
  43,97,151,199` runs exactly this, and refuses a trainer from before the x59 fix. One seed keeps x41's recipe. This also
  settles x57's open budget question: 62.5k is not the default.
- The client leaf stays EV9. EVQ itself was 49.55 against it; `.ladder/x60/run.sh` gated SH2 against EV9 directly: it missed the bar (x60 below).

## x60: the shared-stream nets MISS the no-loss bar against the client leaf (2026-12-22)

No training. SH2 (x59b's four nets, one 125k stream) against EV9 (`nets/fra-v9-s*`, the client leaf: 250k games a member,
separate streams), pre-registered in `.ladder/x60/run.sh`. FRA sealed 120 x 12 paired, seeds 6301 / 6421, client pilot,
x58's gate binary.

- **Gate: 50.5 [48.5, 52.5] (6301), 48.2 [46.3, 50.1] (6421), pooled 49.35 +- 1.37 -> FAILS both clauses** (bar: pooled >=
  49.5, no cell < 48.5). 193 A-sweeps to 212 B-sweeps over 1,435 pairs; 6 games undecided at the action cap, all in 6301.
- **What it does and does not say.** The interval is [48.0, 50.7]: a real loss is not shown, but one up to ~2 points is not
  excluded. The chain EVQ vs EV9 (49.55) and SH2 vs EVQ (50.45) predicted ~50.0, and 49.35 is within noise of that.
- **By the rule:** the recipe stays the standard for **experiments** (sets compared with each other). A set meant for the
  client needs a bigger budget. EV9 stays the client leaf; no swap is proposed. No extra seeds.
- **Late-AUC proxy, prospective pair 3 of ~6: right.** SH2 0.9743 < EV9 0.9771 called pooled < 50 before the gate. Plain
  AUC (0.8364 < 0.8514) called it too. 3 of 3 for both, every one within noise of 50, so it is still weak evidence.

## x62: rollouts fill a cast's leftover target slot as the bot does at the table: NO LOSS, on for the client and the lobby (2026-12-23)

No training. `-xs` (`MctsConfig::rollout_extra_slots`): a rollout asked for a cast's further target slot answers with the
seat's own policy, not `AutoDecider`'s first legal target, which put the second counter of Predictive Preparations on the
opponent's creature whenever the caster had one. A correctness fix, so the question was no loss. Pre-registered in
`.ladder/x62/run.sh`: the client pilot (`P-fp-ea+evid`, EV9) with `-xs` vs without, FRA sealed 120 x 12 paired, the two deck
seeds of 6601-6640 with the most decks (7 of 12) holding a card that leaves such a slot open.

- **Gate: 49.5 [48.3, 50.7] (6602), 49.8 [48.5, 51.1] (6603), pooled 49.65 +- 0.90 -> KEEP** (bar: pooled >= 49.5, no cell <
  48.5). 82 A-sweeps to 92 B-sweeps over 1,440 pairs. The margin is 0.15, and the interval [48.75, 50.55] excludes neither a
  small gain nor a loss of about one point, on decks picked to show the effect. No win is claimed.
- **Adopted** as `MctsConfig::with_extra_slots` for the client's and the lobby's search; a test pins the builder to the gated
  profile. The client pilot is now `P-fp-ea-xs+evid`. The committed corpus was played without it.
- **The doubled-target rules bug (findings/10-rules.md, CR 115.3) was in both arms.** It cannot reach this answer: the prompt
  leaves out what is already chosen, and a doubled flashback names both targets up front, so it never asks. Fixing the bug
  removes the doubled arms, so the leftover slot will come up more often: re-read those positions then.
- Not run: the blunder set (not in the rule). It belongs in the next bot gate.

## x63 gate: the sixteen play fixes and playing on in lost positions: STRONGER, on for the client and the lobby (2026-12-23)

No training. `-pf` turns on all sixteen fixes of `server/bot/play_fixes.rs`, each written against a mistake counted in
`corpora/fra-sealed-2026-12-22/findings`; `-wl` counts the sooner-win preference for wins only, so a lost position is played on
(FRA only). Pre-registered in `.ladder/x63/run.sh`: `P-fp-ea-xs-pf-wl+evid` vs `P-fp-ea-xs+evid`, EV9 leaf, FRA sealed 120 x 12
paired on fresh seeds; on SOS sealed (champion net) `-pf` alone, since the lobby's Modern / SOS / Cube duels play the fixes too.

| cell | A win % | sweeps A : B | pairs |
|---|---|---|---|
| FRA 6701 | **54.4** [52.1, 56.6] | 109 : 60 | 559 (stopped at 50.0 cleared) |
| FRA 6702 | **52.6** [50.6, 54.5] | 119 : 82 | 720 |
| SOS 6703 (`-pf`) | **54.4** [52.0, 56.8] | 48 : 19 | stopped early |

- **FRA pooled 53.50 -> KEEP** (bar: pooled >= 49.5, no cell < 48.5). Two of the three cells stopped as soon as their interval
  cleared 50, which flatters the size of a gain, not its sign; the full-length cell says +2.6.
- **Blunders 93.8 / 98 against 90.4** (5 reps; plain 65.2 vs 62.2 of 69, SOS 16.6 vs 16.2 of 17, FRA 12 of 12 both): the clause holds.
- **The corpus's own worst positions: 77.7 / 92 against 19.7** (3 reps). The fixes were written against them, so this says the
  fixes fire, not how much they are worth.
- **Adopted** as `MctsConfig::with_play_fixes` (client and lobby duels) and `with_wins_only_discount` (the client's FRA games);
  a test pins both to the gated profiles. The client's FRA pilot is now `P-fp-ea-xs-pf-wl+evid`, elsewhere `P-fp-ea-xs-pf+evid`.
- **Not separated:** which of the sixteen pay, and what `-wl` adds. The bundle passed, so the bits were not split.
- **Limits.** Pods were not in it (they play the rule bot, without the fixes). Cube was not gated: it follows the SOS cell. The
  gate binary predates "one attack a step" (CR 508.1); both arms played the same rules. Seconds a decision were not measured.

## x64: the search overrules the rule bot at 0.05, not 0.10, with exceptions for November's blunders: STRONGER, on (2026-12-23)

No training. The search keeps the rule bot's move unless its own beats it by a margin. The FRA corpus's top lead was that 0.10
is too much: right moves worth less than that were found and then dropped. In November 0.05 alone read about +4 on FRA and
failed the blunder clause. `-anm5-ar` is 0.05 plus three exceptions (`play_fixes::overrule_needs_more`,
`MctsConfig::menu_anchor_rules`): a pick that wins every rollout is taken; when the rule bot's move loses nearly every one,
anything clearly better is; an attack into a deathtouch blocker, or a chump block at a safe life total, still needs 0.10.
Pre-registered in `.ladder/x64/run.sh`, on top of what x63 kept: `P-fp-ea-xs-pf-wl-anm5-ar+evid` vs `P-fp-ea-xs-pf-wl+evid`,
EV9, FRA sealed 120 x 12 paired, fresh seeds; SOS sealed the same without `-wl`.

| cell | A win % | sweeps A : B | pairs |
|---|---|---|---|
| FRA 6711 | **52.5** [51.0, 54.0] | 80 : 44 | 719 |
| FRA 6712 | **51.6** [50.0, 53.2] | 81 : 58 | 720 |
| SOS 6713 | **52.4** [51.0, 53.7] | 67 : 33 | 720 |

- **FRA pooled 52.05 +- 1.10 -> KEEP** (bar: pooled >= 49.5, no cell < 48.5). All three cells ran to the end.
- **Blunders 93.4 / 98 with and without** (5 reps; plain 65.2 of 69, SOS 16.2 of 17, FRA 12 of 12 in both arms): the clause
  November's version failed holds. The equal totals are a coincidence, not a dead flag: the SOS items differ
  (`real_counter_112` 2 / 5 against 1 / 5, `real_removal_23` 4 / 5 against 5 / 5).
- The corpus's worst positions: 81.3 / 92 against 77.0 (3 reps; reported, not a clause).
- **Adopted** as `MctsConfig::with_small_margin` for the client's and the lobby's search, pinned by the profile test. The
  client's FRA pilot is now `P-fp-ea-xs-pf-wl-anm5-ar+evid`, elsewhere `P-fp-ea-xs-pf-anm5-ar+evid`.
- Not separated: the margin and the three exceptions. Cube was not gated.

## x65: the same 200 decks again with the fixed bot: most counted mistakes gone, two leaks found (2026-12-23)

Not a strength measurement. The decks and 600 pairings of `corpora/fra-sealed-2026-12-22` (seed 6100), played by the client's FRA
pilot as x63 / x64 left it, on x63's gate binary; `scripts/corpus.py mistakes` on both sets. The games differ, so rates are
compared, not places. Rule written before the run (`.ladder/x65/run.sh`): a fix works if its rate halves or better; a rise of a
fifth or more is a finding.

| mistake | before | after | |
|---|---|---|---|
| loyalty ability with a meaningless X | 2144 / 3204 (66.9 %) | 0 / 3130 | works |
| helpful effect on an opposing creature | 22 / 255 (8.6 %) | 0 / 264 | works |
| needed land binned by surveil | 81 / 82 (98.8 %) | 4 / 72 (5.6 %) | works |
| haste not taken (Puppetbeast) | 8 / 8 | 0 / 9 | works |
| basic land held, none played | 216 / 8736 (2.5 %) | 0 / 8942 | works |
| Academic Ascent after combat damage | 11 / 240 (4.6 %) | 0 / 226 | works |
| boost spell in the first main phase | 134 / 212 (63.2 %) | 21 / 180 (11.7 %) | works |
| blocks declared under a spell | 68 / 6603 (1.0 %) | 13 / 6791 (0.2 %) | works, mostly the rules change (item 13) |
| big creature attacks into small deathtouch | 72 / 157 (45.9 %) | 66 / 235 (28.1 %) | not halved |
| boost ability bought after combat | 79 / 362 (21.8 %) | 43 / 317 (13.6 %) | not halved |
| flash creature in the own main phase | 23 / 28 (82.1 %) | 20 / 40 (50.0 %) | not halved, few |
| loser dies with a payable card | 186 / 598 (31.1 %) | 131 / 590 (22.2 %) | not halved |
| turn with mana and a card unused | 266 / 9534 (2.8 %) | 270 / 9970 (2.7 %) | **unchanged** |
| boost spell on the own turn after combat (counted since) | 8 / 212 (3.8 %) | 33 / 180 (18.3 %) | **rose** |

What is left, read case by case:
- **Undulating Witness is the whole rest of the after-combat boost abilities** (43 of 43; Pegasus 17 -> 0, Sentry 22 -> 0), and none
  of its 119 activations came during blocks. Its boost is +1/-1, and `play_fixes::boost_leaves` asks
  `prefers_friendly_target`, which calls a negative toughness a debuff, so the rule never sees it.
- **Boost spells held past blocks get cast after combat instead.** 20 are Charge the Sanctum for its +1/+1 counter. 13 are
  Tethermage's Advantage, 10 of them on an **untapped** creature: "untap it" counts as something that lasts
  (`benign_trick_rider`) whether or not there is anything to untap. Boosts outside combat on the own turn still fell, 142 -> 54.
- **The deathtouch attacks left are mostly all-out attacks:** 41 of 66 were lethal if unblocked (18 of 72 before); the rest fell
  54 -> 25. Fewer of the attackers died (31 of 66, was 51 of 72).
- The flash creatures left mostly do something as they enter (Divining Duelist is 10 of 20), which the rule allows.
- "Mana and a card unused" had only one fix aimed near it (the rollout bot's targeting), and it did not move.

## x66: FRA card values re-rated with the play fixes on: a mixed reading, NOT switched on, the user's call (2026-12-23)

The 2026-11-17 method unchanged (16,000 pools, `--explore 3`, 30 rounds x 2 pairs, seed 7, 30-deck cut, the rule pilot), once as
`fra-fixes+pf:all` and once as `fra-fixes` for control. Pre-registered in `.ladder/x66/run.sh`: propose if the rated builder's
best-of-16 decks on the new table beat the compiled one on both seeds with the mean above +0.3; single samples reported beside.

| 2,000 pools x 8 pairs | seed 43 | seed 97 | pooled |
|---|---|---|---|
| best of 16 | 50.52 [49.96, 51.07] | 50.68 [50.13, 51.22] | **50.60** +- 0.39 |
| single sample | 49.06 [48.49, 49.62] | 49.18 [48.60, 49.76] | **49.12** +- 0.40 |

- **The rule says propose; the single samples say worse, by more than their noise.** In 2026-11-17's adoption both readings were up
  (51.5 / 51.3 and 51.2 / 51.9). Not explained. Recommendation to the user: keep the compiled table.
- **The play fixes hardly move a card.** New vs control: Spearman 0.994, sd of the differences 0.24 (Tenured Tethermage -2.54,
  Charge the Sanctum +1.33, Icy Reception +1.16 are the only ones past 1). New vs compiled: 0.924, sd 0.93. So the moves are
  the engine and bot fixes since November: Gideon's Memorial -8.60 -> -2.70, Medic's Kitesail -3.07 -> 2.12, Lich's Relic 0.29 ->
  4.24, Hunter's Axe -2.82 -> 1.04, Vindictive Triumph -3.90 -> -0.17; the 2026-11-22 re-rate saw the same and failed its gate.
- **What the table still does.** Sealed decks come from the learned builder, not from it. It drives the rated builder (a colour
  restriction, the posterior's deck bank) and the bot's own reads of a card's worth (what to discard, what to take back:
  `card_ratings::rated_score`). The race changed the builder only, so a switch would also need a strength check of the bot.
- Spearman with Draftsim 0.364, with 17lands 0.353. Tables and the card-by-card comparison: `.ladder/x66/{pf,base}`, `compare.tsv`.

## x67: two boost leaks closed, ON for the client and the lobby; what play-outs said about the rest (2026-12-24)

No training. The leaks x65 left, as `play_fixes` bits 16 and 17: **drawback** ("+1/-1 until end of turn", Undulating Witness, is a boost
too, so it waits for blocks, where `lethal_pump` spends the mana) and **rider** (a boost spell held past blocks isn't spent after combat
to untap an untapped creature or for its +1/+1 counter). Pre-registered in `.ladder/x67/run.sh` as a no-loss gate, since the plays are rare
(129 in 600 games): on if FRA pools at 49.5 or better, no cell is under 48.5 and the blunder set loses at most one item.

| 120 x 12 paired, `-pf262143` vs `-pf` (sixteen bits) | both fixes on |
|---|---|
| FRA 6723 (10 of 12 decks hold one of the cards) | 50.9 +- 1.3 |
| FRA 6735 (9 of 12) | 50.6 +- 1.0 |
| **FRA pooled** | **50.75** |
| SOS 6763 | 50.0 (720 of 720 pairs split: no difference seen) |
| blunders | 92.6 / 98, without 93.0 |

**KEEP**, so `play_fixes::ADOPTED` is all eighteen bits. The FRA seeds were picked for the cards, so a random field shows less.

**Correction.** `run.sh` says the after-combat spells read -4 against holding them. Moves were matched by name, and the names left out the
mode, so all 20 Charge the Sanctum plays were read on the wrong one. On the counter mode the bot had chosen, casting read **better** than
holding: +4.0 +- 6.5 on an untapped creature (n 16), +6.1 +- 3.8 on a tapped one (n 4). The other plays are unambiguous: Tethermage's
Advantage on an untapped creature -2.2 +- 6.0 (n 10); Witness after combat -3.2 +- 4.3 (n 37), before it +1.8 +- 2.9 (n 59).

**x67b, the counter half on its own (rule in `.ladder/x67/sanct.sh`, written first): it stays.** 6,000 rule-bot games gave 903 second
main phases with Charge the Sanctum payable and a creature out. The search without the rider bit casts the counter mode in 116 of them;
that very cast against holding, 400 games each: **-3.2 +- 2.2**. So the 20 plays above were luck, both times. By target: untapped
-5.6 +- 2.5 (n 68), tapped +2.0 +- 4.2 (n 40), the split read after the fact and not acted on. `decision_log::describe` names the mode,
X and later targets now, so moves can be matched by name.

**The tool:** `bot_ladder --replay FILE --at N --playout GAMES` plays each move there to the end of the game with the rule bot on both
seats, libraries reshuffled, hands as they were; `(play on)` forces nothing and is the control (a `pass` ends the phase). What it read
on x65's 600 games:

- **Mana and a creature unused at the end of a turn is not a mistake.** 188 such turns: casting it +0.6 +- 1.5. Closed.
- **The search against the rule bot, 2,110 sampled decisions:** level or ahead on nearly every kind (spells before combat +1.3 +- 1.4,
  blocks +0.8, attacks +0.2). 54 read 8 or more points worse; 44 of them stayed 5 or more worse on 200 fresh games, 35 with an
  unambiguous name (mean -21; 9 are spells before combat, 6 abilities on the own turn). 23 of the 35 are repeated today, and as many at
  2,048 iterations, so it is judgement, not budget. 71 go the other way (+23). The opponent's real hand is in every play-out, so
  some of it is hindsight.
- **Mulligans are right.** 644 openers, keep minus mulligan: 2 lands +14, 3-4 lands +15 to +22, 5 lands +10 to +15, none -25 or worse,
  one -5.7 on the play and 0.0 on the draw.
- **Going first is worth less to the search.** The same 600 pairings: the first player wins 51.0 % with the rule bot, 45.0 % (x65) and
  48.2 % (the corpus) with the search. Not explained.
- **Levels:** Medium beats Easy 84.7 % (FRA) and 71.8 % (SOS). Medium with every play fix against Medium: FRA 50.5 +- 0.8, SOS
  51.9 +- 0.9 (2,400 games each, seed 6831).
- **Commander:** one seat of `fra-fixes+pf:all` against three `dflt` wins 27.3 % and 29.8 % of 400 games each (25 is even; four fixed decks).

## x63: four members stacked into one learner step: the same nets, NOT faster, reverted (2026-12-23)

No training. x58 read "four learners at once are only ~1.27x one after another" as a serial GPU step that batching the
members would fix. Built as `selfplay_train --stack-members` (with `--member-seeds`): parameters `[4, ..]`, one forward /
backward / fused AdamW for the set; init, draws, labels, checkpoints and files per member as before. **It is not faster,
so by PERF.md's rule it is out of the tree; the code is commit 65deed652** (reverted by the next one).

**Timing.** One process, r88 FRA holdout as the shard, batch 256 a member, 200 steps a run after 30 to warm up, `release-fast`
with cuda, threads and stacked alternating. Milliseconds a step of all four:

| round | 1 | 2 | 3 | 4 | 5 | median |
|---|---|---|---|---|---|---|
| four threads (current) | 19.33 | 19.93 | 23.46 | 18.55 | 17.27 | **19.33** |
| stacked | 20.49 | 20.17 | 23.43 | 18.27 | 24.96 | **20.49** (0.94x) |
| of it, packing and upload | 3.51 | 3.74 | 5.58 | 5.59 | 11.16 | 5.58 |
| the step on a packed batch | 14.48 | 14.71 | 14.87 | 15.10 | 14.64 | 14.71 |

- **Noisy: read it as "no gain", not as a 6 % loss.** The GPU was nearly free (utilisation 7 % before, 2 % after, 70 % during)
  but the box was not (load 50-57 on 24 cores), which slows whatever the CPU does; one net alone read 6.0 ms before and
  4.5 after (4.15 on x58's quiet box).
- **Ceiling.** The GPU waits while a stacked batch is packed; the threads overlap that with each other's work. With packing
  hidden completely the gain is at most 1.31x here, and none against the 13.1 ms the threads took on x58's quiet box
  (another day, so indicative). A packing thread was not built.

**Why (CUPTI trace, 36 steps).** One net's step is 440 launches and 3.81 ms of GPU time, so four are 1,760 and 15.2 ms.
Stacked: 584 launches and 17.9 ms. A third of the launches saves nothing, because nearly every kernel's time is
proportional to its rows; and the set pads to the widest of 1,024 rows, not 256 (76 slots against 72.5). x58's "mostly
serial" was a busy GPU, not a badly fed one.
- ⚠ cuBLAS's **batched** matmul is a trap for weight gradients: `[in, 19,500] x [19,500, out]` over a 64 x 64 output ran at
  1.4 ms each, against ~0.05 for the single call, because only the output is split among threads. The first version lost
  8 ms a step to it (28.9 ms, against 21.4 as threads); the one timed above takes those gradients a member at a time.

**Exactness** (same shard, draws and inits). Each path repeats bit for bit. The largest loss difference over the members
in the steps leading up to each mark:

| | 1 | 10 | 20 | 50 | 100 | 200 | 230 |
|---|---|---|---|---|---|---|---|
| threads vs stacked | 6e-8 | 2e-7 | 7e-6 | 1.3e-4 | 5.9e-4 | 1.3e-3 | 1.0e-3 |
| threads vs threads, each batch's rows reversed | 6e-8 | 2e-7 | 7e-6 | 1.1e-4 | 6.9e-4 | 1.4e-3 | 1.4e-3 |

Reversing rows changes only the order of rounding, so the second line is what rounding alone does. At step 230 (loss ~0.38)
the two nets are 11-16 % as far apart as training had moved them (reversed: 12-18 %), and held-out AUC agrees within 0.0001
(reversed: within 0.0006). Stacking is the same computation, but **not bit for bit**, so a stacked run is a new draw of the
same recipe. `attn.k.bias` is left out: softmax ignores it, so its gradient is rounding that Adam scales to full steps.
- The whole trainer on a prefilled window with no actors, 300 steps, four members: without the flag the nets are byte-identical
  to x59's binary's; with it, the same 22 tensors, and the AUC at every checkpoint within 0.0005.
- Not run: `--stack-members` with live actors or a teacher thread.

**Lead (untried):** the card embedding's one-hot matmul is ~13 % of one net's GPU time: 0.27 ms forward, where a lookup gives
the same numbers, and ~0.25 ms on a gradient for the one-hot itself that nothing reads. It would help every learner (TODO).

## x63b to x72b: a second branch used the same run numbers (2026-12-24)

Two branches numbered their runs x63 and up at the same time. The runs above (x63 to x67) are `claude/modern_decks`'s. The ones below,
from `claude/nifty-ritchie-ixoxn5`, are cited with a `b`: **x63b is this section's, x63 is the one above.** Their run directories keep the
bare number (`.ladder/x63` ... `.ladder/x71`). Several fix the same recorded mistakes as x63 gate's play fixes. After the merge the client
plays `modern_decks`'s bundle (`-pf-wl-anm5-ar`), which gained more; the `b` runs' switches (`-cf`, `-cr`, `-ms`, `-rg`, ...) stay on the ladder, off.

**The merged client plays the same games as `modern_decks`'s.** The seeds of a recording made there (31001, pinned search) were played again by the
merged build: seven games to the end and four more until the check was stopped, no action different, and all 759 searches with the same
estimates. `--bench` counts 499,324 (fixed) and 752,298 (cube) decisions in both, and 24 four-player pods end alike.

## x63b: 26 FRA puzzles from the recorded games; the deck value refitted to the client's pilot FAILED (2026-12-24)

Both come out of the 2026-12-22 corpus (`corpora/fra-sealed-2026-12-22`, 600 games by the client's pilot).

**Blunder set version 9 (124 items, 27 pairs):** 26 items on real FRA cards (`server::blunder`, `fra_*`), several of them plays
the corpus games got wrong. The client's Puzzles menu lists them. `the_fra_corpus_items_are_passable` plays a scripted line through each one.

| pilot | v9 items /26 | pairs /6 | fails |
|---|---|---|---|
| `dflt` | 20 | 4 | burn on the flier, Pegasus's pump for lethal, and the four of `fixes` |
| scored with the FRA fixes (`fixes`) | 22 | 5 | the Ghoul surveil, Ascent for lethal, the untapped land, the Charm save |
| client (`...-fp-ea+evid`, EV9 leaf, 10 reps) | 21.9 | 5 | the four below, 0 of 10 each |

- `fra_play_the_untapped_land`: the scored bot's miss was a bug (`land_enters_tapped` in `bot.rs` read only
  `StaticEffect::EntersTapped`, so the FRA duals, "enters tapped unless you control a planeswalker", counted as untapped lands),
  fixed in x64b. The client's miss is not: its menu search weighs the land drops itself and reads the tapped Annex at 0.69 against
  0.64 for the Island. In the corpus, of 513 drops with a dual and a basic in hand, it played the dual tapped with a spell of
  exactly lands + 1 mana in hand 73 times; x64b plays those spots out and finds no loss.
- `fra_surveil_bins_the_ghoul`: `decide_scry` keeps Blessed Ghoul on top; in the graveyard it is an extra card.
- `fra_a_body_and_the_trick`: at 4 life facing 8 power it ends its turn with Keeper of the Quiet Hour and Icy Reception castable, casts
  neither and dies (the corpus's g0423 turn 22, on a small board).
- `fra_charm_saves_the_frog`: with the exile on the stack it casts Vigorbloom Charm for the card and 3 life, not for hexproof.
  Causes of these two are not traced.
- A trap for the next author: the first `fra_warlord_for_the_last_two` had ward {2} blockers. The engine fills a loyalty
  ability's optional second target itself, took one of them, and ward countered the winning -4. The scripted line caught it.

**The builder.** On the corpus's 200 decks the compiled FRA value (trained on scored-pilot games) misses what the client's pilot
does with them (`scripts/deck_value_pilot.py`; the ridge picked on decks unseen by the fit):

| games on the same 200 decks | value alone, held-out log-loss | + colour and creature offsets |
|---|---|---|
| client's pilot, 600 | 0.6801 | **0.6682** |
| `fra-fixes`, 9,995 | 0.6839 | 0.6838 (colour x creature) |

Per card in logits: black -0.037, green -0.017, white +0.003, blue +0.019, red +0.023 (+-0.01 each), creature -0.023, other
spells +0.021. The client wins less with black and green creature decks than the value expects, more with red, blue and spells.

*The full offsets change too much.* Built with them, 97 % of decks change (12 cards on average) and they score 43.2 [38.9, 47.4]
under `fra-fixes` (117 pools x 4 games), whose value they give up. Half of them change about 7 cards for a quarter of that loss
in value, with the client's predicted gain +2.9 points (bootstrap sd 1.2) against +4.5 (sd 2.7) at full strength. Half it is.

*Gate, pre-registered (`.ladder/x63/run.sh`):* production builder with the new value against itself with the compiled
one, the client's pilot in both seats, 2 games a pool, seed 7211. Look at 600 pools: under 50.5 stops it. Pass at 1,250 pools:
pool-level 95 % lower bound above 50. `nets/deck-value-fra.json` is unchanged until then, and a swap is the user's call: it moves
every FRA sealed opponent and is expected to cost the scored pilot.

**FAILED at the first look: 47.25 % over every pool, 95 % 44.94-49.56** (600 pools, 87 built alike; 46.78 % on the 513 others: 84 won
twice, 117 lost twice, 312 split). The whole interval is under 50, so the refitted decks are worse, some 3 points, where the fit forecast
+2.9. The lower held-out log-loss described the 200 decks as they were built and played; it did not tell the builder what to change. The
compiled value stays. Both seats played the client's pilot of before the merge (no `-xs-pf-wl-anm5-ar`), so today's pilot was not asked.

*Tools:* `fra_card_eval --pilot mcts-net67-menu-...+evid`, `--ab --skip-same --rows FILE --decks FILE`, `--deck-rr`;
`bot_puzzles` takes `+evid`.

## x64b: the land picker reads "enters tapped unless ..." off the board; ADOPTED for the scored bot (2026-12-23)

The bug x63b's `fra_play_the_untapped_land` found. `pick_land_to_play` called a land tapped only if it always enters tapped, so
check, slow, battle and "unless you control a planeswalker" lands counted as untapped. With `RF_ENTRY_TAPPED` (`entry`) it reads
the answer off the engine's dry run of the drop, which it already made to test legality; an entry that asks its controller
something keeps the printed answer.

*Gate, pre-registered (`.ladder/x64/run.sh`):* `fixes+rf:adopted,entry` against `fra-fixes`, 125 games x 48 decks, paired. Bar:
every cell >= 49.8 and FRA pooled >= 50.0.

| FRA 43 / 97 / 11 / 29 | FRA pooled | cube 43 / 97 | SOS 43 |
|---|---|---|---|
| 50.3 / 50.5 / 49.9 / 50.3 | **50.24** (192 pairs won twice against 135) | 50.0 / 50.0 | 50.0 |

PASS. Only FRA plays such lands in those fields: every cube and SOS pair split. Blunder set, scored: 109 -> 110 of 124, pairs
24 -> 25 of 27, the one item gained being this one. The bit is in `RF_ADOPTED`, so everything that plays `fra-fixes` has it: the
scored FRA opponents and the recommender's pilot (the net recipe's actors play the default pilot and don't).

**The client's search is not moved by it, and does not need to be.** The menu search never asks the picker which land to play. A
flag that gave it the picker's land (one land arm, not one a name) was built and taken out again before any game: at the
corpus's drops where the picker names another land, 64 paired playouts each (`corpus_regret --versus-scripted`), the picker's
land is no better:

| the client played -> the picker's | spots | picker's land, points of win chance |
|---|---|---|
| a dual -> a basic, a spell of lands + 1 mana in hand | 42 | -0.4 +- 2.6 |
| a dual -> a basic, none | 53 | **-2.1 +- 1.6** |
| a basic -> another basic | 74 | -0.2 +- 0.6 |

The picker takes any land that casts something now; playing the tapped dual and casting the bigger spell next turn often spends as
much mana. A picker that compares two turns of mana is the better version of the rule (`docs/AI_IMPROVEMENTS.md`, which also has
the same playouts for creatures and tricks cast before combat).

## x65b / x66b: the corpus's plain mistakes, fixed behind flags (2026-12-23)

The top of `docs/AI_IMPROVEMENTS.md`, from the ten findings in `corpora/fra-sealed-2026-12-22/findings/`. All off by default; a seat
turns them on by ladder suffix (client pilot) or `+rf:` name (scored pilots).

| suffix | what it does | finding |
|---|---|---|
| `-ms` | the combat margin is `0.10 * 2 * sqrt(q (1 - q))`; none for a pick at 0.995 or over a rule pick at 0.002 | 03.2, 04.1, 04.2, 09.1 |
| `-ll` | a lost playout is worth 0.0005 a turn survived (0.002 at most), so `-wl` still tells a late loss from an early one | 01.2 |
| `-do` | an open combat window offers declarations only | 06.2 |
| `-ra` | two of the eight attack options are "everyone" and the best attack on a planeswalker | 09.2 |
| `-rg` | the playouts' random bot doesn't aim harm at its own creatures or help at theirs | 01.1 |
| `-cf` | the list drops X copies of a loyalty ability, gifts to the opponent, fight buffs outside the fight, flash bodies on the own turn | 05.1, 05.2, 06.1, 06.3, 07.1, 07.3 |
| `-cr` | seven rule fixes: `tramplelethal`, `coverdamage`, `returns`, `keepland`, `tokenbody`, `hastemode`, `trickstrike` | 03.4, 04.1, 06.4, 08.1-08.4 |

`rating_fixes` is 64 bits wide now; the engine still reads the low 32 (`seat_fixes`), so a bit the engine reads must be under 32.

**The rule bits on the scored bots** (`.ladder/x65/run.sh`, `fixes+rf:adopted,BITS` against `fra-fixes`, 125 games x 48 decks a cell,
paired). Each alone on FRA 43 / 97, pairs won twice against lost twice:

| fairtrade | tramplelethal | coverdamage | returns | keepland | tokenbody | hastemode | trickstrike |
|---|---|---|---|---|---|---|---|
| 83 / 98 (49.87) | 2 / 0 | 6 / 1 | 1 / 0 | 64 / 67 | 34 / 32 | 2 / 2 | 33 / 16 (50.14) |

- *All eight, the pre-registered gate:* **FAIL.** FRA 50.17 / 50.34 / 49.70 / 49.63 (11 / 29 / 53 / 61), pooled 49.96; cube 50.00 / 50.03,
  SOS 49.98. Bar: every cell >= 49.8, FRA >= 50.0.
- *Without `fairtrade`, x65b, registered after that read:* **PASS.** FRA 49.90 / 50.18 / 50.05 / 49.98 (71 / 83 / 113 / 127), pooled
  50.03; cube 50.07, SOS 50.03. It is a second try, and what it shows is no loss, not a gain: these spots are rare.

The seven are not in `RF_ADOPTED`: that constant also drives the client, whose own gate comes first (x66b, below).

*A bonus in `w.unit`s is invisible to a net pilot.* `hastemode` first added power x `unit`, which passed its test on scored weights and
changed 0 of 5 recorded positions: with a net leaf `eval_material` is a win chance in 10,000ths and `unit` is 1. It now adds what the
evaluation itself says the hit is worth, and changes 5 of 5. Check a rule on the pilot that made the mistake, not only in a unit test.

**The client bundle, x66b** (`.ladder/x66/run.sh`, pre-registered): P + `-ll-ms-do-ra-rg-cf-cr` against P, FRA on EV9, 4 cells of 30 games
x 12 decks, bar "no loss" (pooled >= 49.5). Blunder set, 3 plays an item: 113.7 of 124 with the bundle, 113.3 without. Asked again at
90 recorded places the findings name, 66 answers change; the unchanged client asked twice changes 11.

*Read, 1,440 games in twelve cells (amended before any read):* **PASS, 50.97 +- 1.98** (113 pairs won twice, 99 lost twice, 508 split),
groups of three 51.4 / 50.3 / 50.6 / 51.7 (bar 46.0), 50.8 at the look after six. No loss is what it shows; a gain is not, the interval
holds 49.

**ADOPTED for the client's FRA duels, on the user's word (2026-12-23):** `MctsConfig::with_fra_corpus_fixes`, built by `local_bot`. The
seven rule bits go in with it and not into `RF_ADOPTED`, which would also move the client's other limited games (not gated on the
client) and the scored bots. New FRA gates of the client pilot are played from
`mcts-net67-menu-mc-df-anm10-wd2-wl-hm1-ll-ms-do-ra-rg-cf-cr-nn-ks-hr-ho-hc-sv-rs-kx-fp-ea+evid`.

*Playing a client gate here.* The switches cost no time (47.5 CPU-s a game without, 47.7 with, 12 games), but games have a long tail (one
of 35 turns with 20 permanents a side took over 15 CPU-minutes, both seats alike): a cell of 120 games took 95 to over 210 CPU-minutes,
and one cell at a time leaves three cores idle behind its last game. `.ladder/x66/drive.sh` plays three side by side.

## x67b / x68b: the second round of corpus fixes; the six rules PASS on the scored bot (2026-12-23)

What `docs/AI_IMPROVEMENTS.md` still had as small fixes. All off by default; names as in x65b.

| bit or suffix | what it does | finding |
|---|---|---|
| `heldbody` | no second answer for a creature an Aura already keeps tapped, unless it kills | 05.3 |
| `tapplan` | auto-tap leaves the lands a card still castable this turn needs (matching pips to lands, not a colour rule) | 02.3 |
| `lategift` | no flying or pump for the opponent's attacker after combat damage | 06.5 |
| `killprice` | an optional discard is weighed against the creature it kills | 08.5 |
| `landplan` | the land picker counts the mana spent this turn and next | 02.2 |
| `fivelands` | a mulligan hand with five lands bottoms a land | 02.4 |
| `-cr2` | those six for the client's rules | |
| `-cf2` | a wide board's attack and block lists keep every creature (they were cut at 256, newest creatures first) | 04.3 |
| `-pm3` | after combat, a creature or other permanent within 0.03 of passing is cast | 01.3 |
| `-lp`, `-wp` | a pass that would end the second main phase plays the land, or uses the idle planeswalker | 02.1, 07.2 |

**Gate x67b** (`.ladder/x67/run.sh`, registered before any game), `fixes+rf:adopted,BITS` against `fra-fixes`, 125 games x 48 decks a
cell, A win %, sweeps A / B in brackets:

- *Screen*, FRA 43 / 97: `heldbody` 49.95 / 50.02, `tapplan` 50.10 / 50.02, `lategift` 50.00 / 50.00 (no game changes: the scored bot
  never casts one there), `killprice` 50.03 / 50.05, `landplan` 50.57 / 50.03, `fivelands` 50.02 / 50.07. None under 49.8, all kept.
- *Gate*, the six together: FRA 137 / 149 / 163 / 173 50.54 (107 / 75), 49.88 (122 / 129), 50.25 (119 / 104), 50.52 (125 / 94), pooled
  **50.30 +- 0.24**; cube 50.88 (125 / 72), SOS 50.55 (100 / 67). Bar: every cell >= 49.8, FRA >= 50.0. **PASS**, and unlike x65b the
  interval is above 50.

Not in `RF_ADOPTED`, for the reason in x65b: that constant also drives the client.

*At the recorded places:* 46 places the findings name for these items, client pilot with and without `-cf2-cr2-pm3-lp-wp`: 30 answers
change. One read as worse (g0339 @485, a creature no longer cast) and was noise: asked six more times each way, it is cast 5 of 6 with
the switches and 1 of 6 without. Ask a place more than once before calling it.

*The client's search does not need the land picker.* `corpus_regret --versus-scripted --rf adopted,landplan --classes land`, 750 of the
corpus's 8,751 land drops: the picker names another land at 97, and playing it is worth +0.08 +- 0.56 points of win chance there (86 of
the 97 are one basic for another: -0.11 +- 0.53). x64b's picker lost 2.1 on a dual given up for a basic; this one does that twice in 750.
So the picker is no longer worse than the search, but there is nothing to win by letting it settle the client's land.

**The client bundle, x68b** (`.ladder/x68/run.sh`, registered): the same shape and bar as x66b, on top of x66b's bundle if that is
proposed, after x66b and x63b.

*The suite beside a gate.* `bot_vs_bot_commander_demo_terminates` hit its 120 s limit with two gates on the machine (load 9-15). It is one
pinned game, 39 s alone, and `baseline` in both seats costs 0.04 % more instructions than before this round (callgrind).

## x69b: the third round, replies and better playouts; two search bots compared at recorded positions (2026-12-23)

**The two-bot question.** `corpus_regret --a PROFILE --b PROFILE [--classes "pass main2" | play]` asks two search pilots the same
recorded decisions on one seed each and plays out only the spots where they differ, 64 deals a move, the scored bot in both seats.
Where a switch does nothing the pinned searches agree exactly, so a narrow change is priced without the noise of whole games: the
second round's bundle changes 1 of 41 random decisions. `scripts/regret_pair.py`'s summary is mean gain a differing spot; times differing spots a
game a seat it is points of win chance. ⚠ It does not replace a gate for a change that moves most decisions (the rollouts, the
horizon): the errors add up over some 80 decisions a game, and it then costs as much as the games.

| suffix | what it does | list |
|---|---|---|
| `-rw<N>` | search the reply to an opponent's spell or ability, and their end step; the scored bot's answer stands unless beaten by N hundredths (scaled as in combat) | B27 |
| `-rk` | the playouts' bot casts its best-ranked card (`score_candidate`), not a random one | C32 |
| `-rt` | with it, the playouts hold flash creatures and attack-window instants for the opponent's turn, so a hold is priced by what it is held for | B28 |
| `-lh<N>` | from turn 14 on, playouts run N turns instead of 3 | C34 |
| `-cf3` (`namedonly`) | no copy of a move that leaves its target or mode open beside the moves that name it: it took one of the eight places searched | 08.1 |
| `-cr3` (`digland`) | three lands or fewer, none in hand, two spells out of reach: scry and surveil put a spell away and dig for the land | 08.2 |

All off by default. Why `-lh`: at 317 recorded decisions the search's own value has Brier 0.131 from turn 20 on, 64 full playouts 0.090.

*The second round after combat, priced* (class `pass main2`, 2.0 such decisions a game a seat): `-pm3-lp-wp` answers differently at 88 of
307 (29 %), -0.08 +- 0.91 points a differing spot, so -0.05 +- 0.53 a game: no loss, nothing to see. `-wp` alone, 41 of 307, -0.71 +-
1.24: the idle planeswalker (07.2) looks bad in a replay and is worth nothing, as that finding's own values said.

*Cost*, CPU for the same eight games at 64 rollouts, both seats: 154 s without, 204 s with `-rk-rt`, 480 s with `-lh8` (games differ, so
rough). An even screen for either is therefore a loss at equal time.

*The cleaner list and the replies, first look* (one spot in eight): `-cf3` answers differently at 3 of 601 random decisions, too few to
price; it only touches modal spells and spells aimed at a graveyard. `-rw5` differs at 19 of 1,272 reply windows, never in their end step
(0 of 400 passes with an empty stack) nor in our own main phase (0 of 391): +2.84 +- 8.00 a differing spot, single spots from -52 (a pump
spent before combat) to +45. `corpus_regret --one-in 1` looks at every spot instead, for the full count.

*The replies, every recorded window* (`corpus_regret --one-in 1`, 4,031 windows of the 600 games, 3.35 a game a seat): `-rw5` answers
differently at 252 (6 %), **+3.77 +- 1.87** points a differing spot, so about +0.8 +- 0.4 points of win chance a game. By where:

| the scored bot's answer | differ | gain |
|---|---|---|
| pass, their turn, something on the stack | 178 | +4.71 +- 2.51 |
| pass, own turn, something on the stack | 31 | +3.12 +- 4.32 |
| an ability on their turn | 37 | -0.55 +- 0.75 |

The scored bot plays out both seats, so this favours replies that bot can follow up. A gain of 0.8 is under what a client gate can see
(+-2), so `-rw5` joins the second round's bundle in x68b, before any game of it. The bar for that was set beforehand: a lower bound above 0.

*Replies with the better playouts* (`-rw5-rk-rt` against the base, cut off by a time limit after 1,537 windows): 103 differ, +1.34 +-
2.45 a spot. No sign that `-rk-rt` picks better replies; whole games (`.ladder/x69/run.sh`) have to say, since it moves every decision.

**`-rk-rt`, re-registered 2027-01-01 before any game, at the user's word** (`.ladder/x69/run.sh`). The other side is today's app pilot,
`P-fp-ea-xs-pf-rw5-rx-cr2-cr3-wl-anm5-ar-vf32-vt4-vh6-vm-vg2-vn16+evid`. It is one match at the app's 256 playouts, not a screen at 64 and then a
gate: the two-bot check costs about as much as the whole search and does not shrink with it. Only the search's own playouts change; the
check's players are scored bots already. Twelve cells of 120 games on the seeds registered in 2026-12, never played. Stop after six under 49.0;
propose only with the 95 % interval wholly above 50 and no group of three cells under 46.0. `-lh8` and `-rh` wait.
Two changes to the machinery during the match, made before any score was read: a deck whose pair holds a drawn game now counts as finished
(7214-9 had one; the pair is left out, as in the ladder's own paired line; the scripts waited for five pairs and would have called the
match incomplete), and while 7402-5, over 4 h long, held up the first six cells, idle processors played decks of the last three cells
ahead. The rule is unchanged: if the match stops at six cells, those decks are not read.
*Six cells, 2027-01-02:* 358 pairs, 49 sweeps to 54, **49.30 +- 2.78** (47.5 46.7 50.8 | 50.8 50.8 49.2). Above the 49.0 stop, so the second six
are played. To be proposed it now needs about 54.7 there.
**x69b FAILED, 2027-01-02:** twelve cells, 718 pairs, 95 sweeps to 106, **49.23 +- 1.94**; the second six 49.17 (48.3 51.7 47.5 | 46.7 46.7 54.2),
groups 48.3 50.3 49.2 49.2. The interval rules out a gain above 1.2 points, for a third more search time, so `-rk-rt` stays off. Two pairs
are left out: 7214-9 (a draw) and 7402-5 (one side equipped for ever; `-nr` fixes that since, AI_IMPROVEMENTS row 55; neither bot here had it).
Playing the two apart, `-rh` and `-lh8` were not tried.

*Tried and taken out the same day*: a rule keeping combat pumps out of a searched reply before the fight, made after the first three such
replies averaged -20 points. Over the 13 replies it would have dropped by then, they gained 6.1 on average.

## x70b / x71b: the one-ply search against the client, and a deck chosen by play (registered 2026-12-23; both FAILED)

**x70b** (`.ladder/x70/run.sh`, after x63b): one-ply search (every concrete menu move, three sampled worlds, the scored bot finishing the
turn; with and without `--reserve-main`) and the client's pilot, each on five corpus decks against one field of 40 opponents, both on the
four FRA nets. It cost 12 CPU-s a game on a first try, against 20-45 for the client.

*Changed 2026-12-31, still before any game:* the client's side is the app's FRA pilot of that day, with the check by two kinds of player (x86) and
the reply fixes (x74b) both on: `P-fp-ea-xs-pf-rw5-rx-cr2-cr3-wl-anm5-ar-vf32-vt4-vh6-vm-vg2-vn16+evid`. The two were adopted on different branches and
met in the merge; no match has played them together. Field, seeds, both rounds and the rule stand; `.ladder/x70/drive.sh` plays them,
`read.py` pairs the pilots by opponent.

**x70b, played 2026-12-31: one-ply is dropped.** First round, 400 games a pilot against the same 40 opponents (`+-` is a 95 % interval, the
opponent as the unit; `.ladder/x70/out.txt`):

| pilot | won of 400 | less the client | CPU-s a game, one side searching |
|---|---|---|---|
| the client's | 81.25 % (325) | | 123 |
| one-ply | 74.50 % (298) | -6.75 +- 4.23 | 4.2 |
| one-ply with `--reserve-main` | 74.75 % (299) | -6.50 +- 4.41 | 4.5 |

The rule dropped it at more than 3 below, so the second round was not played. The client won more with each of the five decks (4 to 9
games of 80). `--reserve-main` won one game more in 400, too few to say anything about holding an instant (item 28). It is no verdict on one-ply
per CPU-second: it had about a 29th of the client's time. It stays a tool of `fra_card_eval`.

**x71b, `deck_race`** (list item E44). The production builder makes about 59 builds of a pool and the deck value picks one on paper.
`deck_race::raced_sealed_build` takes the best eight by value (at most three a colour pair, each with the value-guided swaps the one pick
gets, so that pick is the first) and races them with the scored bot: 16, 32, then 64 opponents in colour pairs drawn by real Sealed
shares, both seats, half the builds dropped a stage, the value's forecast counted as 40 games. 768 games, about 40 CPU-seconds.
`fra_card_eval --ab --trial raced-vs-adopted [--finalists --per-pair --stages --prior]`; gate `.ladder/x71/run.sh`: A the scored bot in
both seats, 240 pools x 16 pairs, B the client's pilot if A's lower bound is above 50. Nothing in the app calls it.

**x71b A: FAILED**, 49.92 % over every pool, 95 % 48.87-50.98 (5,568 games on 174 pools; the other 66 gave the same deck both ways). So B
is not played. The builds that reach the race are too alike for 224 games each to rank them better than the value already had: the
builder's forecast is as good a judge as a short tournament. The module stays as a tool.

## x72b: puzzles from the recorded mistakes, and the tricks the playouts never cast (2026-12-23)

**Blunder set version 10**, eleven items, the four FRA nets, 5 repeats a pilot (`bot_puzzles --blunders --only ...`):

| client pilot | solved of 11 | fails |
|---|---|---|
| before the 2026-12-23 fixes | 6.0 | Ferocity on their creature, the flash ambush, Charge's first strike, Tomik tapped, the lone lethal attack |
| the app's now (`-wl-hm1-ll-ms-do-ra-rg-cf-cr`) | 9.6 | the trick after the block, the ambush 2 times in 5 |
| with x68b's bundle | 9.8 | the trick after the block, the ambush 1 time in 5 |

**The trick after the block got worse with `-ms` alone** (each fix tried by itself). Our 3/2 attacks into a 3/5 with Tethermage's Advantage
up. The rule bot attacks, counting the trick; the search read the attack at 0.023 against 0.075 for staying home, and `-ms` had cut the
margin it must clear to 0.053. In every one of its 128 playouts the attack was blocked and the 3/2 died with the trick in hand: the
playouts' bot (`HeuristicBot::unscored_with`) took only bare +X/+X cards for tricks. `trick_riders` and `RF_TRICK_STRIKE`, which
teach the scored bot that a pump may also untap, grant or empower, had never been given to it. Tethermage's Advantage, Academic Ascent and
Charge the Sanctum all have such riders, and 134 of the 200 recorded decks play at least one: attacks and blocks that count on one were
valued as if nobody would cast it, for either player.

`-rx` (`MctsConfig::rollout_tricks`, off) gives the playouts both, and the pump for lethal; with it the puzzle passes 5 times in 5. Set
beforehand: price it at the recorded decisions; if the gain's lower bound is above 0 it joins x68b's bundle, else it is screened by itself
under x69b's rule. The spots were first one in eight of all play. Stopped after 125, 4 of them different (mean 0.0): at 3 % different even
all 12,383 would read a game's worth to +-3 points. Now every attack and block where the seat holds one of the three tricks and the lands
for it (`corpus_regret --classes "attack;block" --holding "..." --one-in 1`), the same bar.

**Priced: +5.17 +- 3.28 points a changed answer**, 101 of the 926 spots (99 of them attacks), 0.8 such spots a game a seat, so about
+0.4 +- 0.3 points of win chance a game. The lower bound is above 0, so `-rx` is in x68b's bundle, before any game of it. The scored bot plays
both seats of the pricing and casts these tricks itself, which favours attacks that count on one.
The whole puzzle set with x68b's bundle, 3 repeats: 123.7 of 135 without `-rx`, 125.0 with it, pairs 27 of 28 both ways. The trick after the
block goes from 0 to 3 of 3; the other changes are one repeat in three either way.

The whole set (135 items, 3 repeats): 119.0 before the day's fixes, 123.7 in the app now, 124.3 with x68b's bundle. Worse than before the
fixes: the trick above, and holding a counterspell up over a two- or three-drop (0.67 and 1.00 to 0). The second is `-wl-hm1` (alone 0.2
of 2, no switch 1.5, every other fix alone 1.0-1.5): the FRA nets read those two positions, of other sets' cards, at 0.03-0.06, where a
hold at 0.057 against the cast's 0.050 is inside the flat 0.01. `hold_margin` is not cut near a lost game as `-ms` cuts the combat margin;
from 0.2 to 0.8, where games are decided, cutting it would change it by a fifth at most, so it stays as gated.

*Cost of the playouts' bots* (CPU of the 42 FRA puzzles, 2 repeats at 256 rollouts): base 23.3 s, `-rx` 23.5, `-rh` 65.2, `-rh-rx` 67.1;
37, 38, 38 and 38 of 42 solved. So the scored bot in the playouts is 2.8 times the CPU on these small boards, not the old 33 times. `-rx` and
`-rh` were registered as x69b screens (`-rx` no longer needs its own); `-rh` has to read 52.0 at equal rollouts to be worth a match at equal time.

`fra_a_body_and_the_trick` traced: the client casts the Keeper and blocks one attacker, and nothing asks about Icy Reception after blocks.
Not worth a rule: over the 600 recorded games a seat was dead to the unblocked attackers after blocks 561 times (`corpus_regret --dying`),
434 of them with no move but to pass, and in the other 127 no move raised the 64 playouts by more than 0.03.

## x73b: no landcycling away a card the lands pay for, `play_fixes::KEEP_CYCLER`; gate PASSED as no loss, ON for the client and the lobby (2026-12-24)

No training. `docs/AI_IMPROVEMENTS.md` row 52: in 600 recorded games the client landcycled a card it could cast that turn, or the next with
the land already in its hand, 32 times (Vinelasher Adept 16 of them), and what it could have done instead won +10 +- 6 points more. The rule
bot never does this. `KEEP_CYCLER` (`+pf:cycler`, or `-pf524287` with the adopted set) takes that `Landcycle` off the search's list. It
stays on the list when the card or another spell in hand is stuck on a colour, and when the card is a land short with none in hand: those 122
landcycles were right (the alternatives -2.0 +- 1.9).

Rule, set before any game (`.ladder/x73b/run.sh`): the client's pilot with the switch against the client's pilot, FRA sealed, 720 paired games on
a pinned search stream. PROPOSE at 50 less 0.5 or better and no cell under 47. The match asks for "no loss"; a gain of a few tenths of a
point is beyond it, so the reason to switch it on is the played-out spots.

**Priced on the client of today, before the match: smaller, and not clear of zero.** The +10 was the old client's. The 2026-12-22 records were
asked again on the merged build (173 of the 600 stop early there, at a move the engine now refuses). Of the 32 castable landcycles 18
could be reached, and today's client makes 5 of them. At one in three of all decisions with a castable landcycler in hand (965 spots,
`corpus_regret --a .. --b .. --classes play --holding ..`) the switch changes 65 answers:

| today's client, without the switch | the switch's move, points a time |
|---|---|
| landcycled the card (11) | +4.7 +- 9.2 |
| did something else, and picks differently from the shorter list (54) | +0.8 +- 2.0 |
| all 65 | +1.4 +- 2.3 |

That is a changed answer about once in six games for a seat, some +0.2 +- 0.4 points of win chance a game.

**The match: 50.42 +- 1.61 % over 719 games** (six cells: 50.0 52.5 50.0 53.3 47.5 49.2; 19 pairs won both ways, 16 lost both ways, 324
split). Over the 49.5 it needed, no cell under 47: PROPOSE. It says "no loss" and no more; 9 pairs in 10 split, as the switch rarely
does anything.

**On since 2026-12-24, the user's call**: the bit is in `play_fixes::ADOPTED`, so `-pf` means nineteen fixes from here on (`-pf262143` is the
eighteen of before, and what `-pf` means in x73b's and x74b's binary). It also reaches SOS, where no card landcycles, and cube and Modern
duels, which were not gated. The two puzzles a landcycle solves still offer it (a colour is missing; pinned in the switch's test).
## The deck value in the deck builder: good for order, too sure of itself (2026-12-23)

The client's deck builder uses the sealed decks' value net
(`crabomination::deck_helper`: finish a deck, best swap, rate a deck against
the net's own build of the same pool). Before showing anyone a win percentage
the prediction was checked against bot games: worse builds of a pool against
the net's build, 49 matches, 208 games, SOS and FRA.

| set | predicted % | won % |
|---|---|---|
| SOS | 30.2 | 41.1 |
| SOS | 39.3 | 46.4 |
| SOS | 45.5 | 44.6 |
| SOS | 50.6 | 53.1 |
| FRA | 24.2 | 33.3 |
| FRA | 33.9 | 41.7 |
| FRA | 38.9 | 41.7 |
| FRA | 48.0 | 50.0 |

The order is right and the spread is too wide: builds it gave about 32 % won
about 41 %. The buckets are small (a few dozen games each), so read the
direction, not the slope. The builder therefore says "a bit behind its build"
and never a percentage. Open: a temperature on the value head's output, fitted
on held-out races, would make the number itself usable.

## Deck odds: each deck's chance to win, for any table (2026-12-24)

For the lobby's and the deck builder's win odds (`crabomination::deck_odds`).
The deck value net above is for Sealed and too sure of itself, so this is a
model of its own, for Commander pods and for duels, judged by its calibration.

**Data.** `deck_odds_games` plays the default heuristic bot (no search) in
every seat: 21,601 pods of 2 to 4 and 36,458 duels, a good hour on 4
threads. Pods: the stock Commander decks, as they are and with some cards and
lands changed. Duels: cube and college decks as dealt, Sealed (SOS, FRA),
drafts (cube, SOS), and 60-card decks of one to three colors. In the later part
of them (8,800 pods, 10,000 duels) one changed deck in ten has far too many
lands or too few. In the last 1,349 pods and 2,499 duels six decks in ten had
been through some of the model's own upgrades (`--upgraded 60`, below; seeds
3001-3003 and 3001).

**Model.** One score a deck, whoever it meets; the chances are the softmax over
the table. The score is linear: a weight per card name and per word of the
card's `definition_tokens` (so a card the bots never played still counts),
both again for commanders, and the 20 `dense` numbers with up to seven bends
each. A weight per seat is fitted with it and left out of what ships. L-BFGS
with a penalty per group; about a minute on one core.

**Held out** (a random tenth of the games; "first" = the deck given the best
chance won):

| | loss | first |
|---|---|---|
| pods: a coin | 1.189 | 31.7 % |
| `dense` alone | 1.138 | 42.8 % |
| + names, no words | 1.082 | 47.1 % |
| **all** | **1.056** | **48.6 %** |
| duels: a coin | 0.693 | 50.0 % |
| `dense` alone | 0.660 | 59.5 % |
| + names, no words | 0.656 | 61.4 % |
| **all** | **0.642** | **63.4 %** |

By kind of duel: 60-card 65.4, cube 62.1, drafts 60.7 / 66.2, college 61.2,
Sealed 61.7 (SOS) / 59.8 (FRA). With a tenth of the stock *commanders* held
out, with every game they are in, pods read 47.8 % against 29.6 % (in the fit
before those last games): most of it carries over to decks it hasn't seen.

Calibration, in ten bins: pods say 6.5 / 11.6 / 15.5 / 19.3 / 23.3 / 27.9 /
33.1 / 39.4 / 49.3 / 68.4 % and did 6.4 / 12.1 / 16.9 / 20.5 / 23.9 / 27.2 /
36.2 / 37.9 / 47.5 / 65.6 %. Duels are a little too sure at the ends (says 17.9,
did 22.3; says 82.1, did 77.7).

**Against a measurement of its own:** the 183 stock decks with a win share from
six-seat pods (`pod::power_table`) come in much the same order, rank
correlation 0.74 (`strong_decks_score_high`).

**What it took.**
- The words need a strong penalty. With weak ones they overfit past a coin on
  held-out games (1.24 on 1.19). Names 300, words 3e4, commander names 30 and
  words 1e4: the loss is flat around that (1.053-1.055 for a factor of three
  either way, 1.065 with names at 100).
- Bends in `dense` need decks out there. Fitted to playable decks only, it gave
  a commander with 92 Forests 17 % in a pod; with the lopsided ones 99 lands
  get 0.3 %.

**What it can't tell.** It is about lists under this bot: combos the bot doesn't
play out are worth what their cards are, and Ancient Tomb reads as a bad card
(the bot takes the damage; Sol Ring is the best). It knows nothing of who goes
first, of synergy beyond the sum, or of who plays.

**Picking cards by it** (`crabomination::deck_upgrade`, the deck builder's
Improve): the trade after which the score is highest, with a bonus for cards that
share the words a deck is built around. Measured by `--upgrades N`: a deck as it
was and after N trades, in the same seat of the same pods, or against each other.

| decks as they were / after N trades | games | won | the model gave |
|---|---|---|---|
| pods, 8 trades (seeds 1, 21-23) | 1,599 | 26.5 / 32.3 % | 25.4 / 42.5 % |
| 60 cards, 1 trade of up to 4 copies (21) | 1,196 | 30.2 / 69.8 % | 29.7 / 70.3 % |
| 60 cards, 4 trades (21) | 399 | 17.5 / 82.5 % | 7.7 / 92.3 % |

The trades help, but in pods by a third of what the model says: it is sure of
exactly the cards it likes too much. The fit before those last games, with none of
its own picks among the decks, gave 25.5 / 47.8 % on 400 pods that went 25.5 /
34.8 %; so one round of playing its picks took about a quarter off the claim, and
more rounds should take more. Until then Improve gives no number for a Commander
deck and says that the odds overstate it. A trade's gain varies: these are averages.

To fit it again, after a change to the bot or a lot of new cards:

```sh
cargo build --profile release-fast -p crabomination --bin deck_odds_games
target/release-fast/deck_odds_games --kind pod --games 1500 --seed 1 --out DIR   # and more seeds
target/release-fast/deck_odds_games --kind duel --games 5000 --seed 1 --out DIR
python scripts/deck_odds_fit.py DIR --out nets/deck-odds.json                    # numpy, scipy
```

One pod game in about 20,000 blows up into a board of hundreds of tokens. Such a
game took 18 minutes and more; since PERF `(-384)` it is about one.

## x74b: this branch's leftover fixes on the app's bot, one match; PASSED as no loss, 51.11 +- 1.80, ON for FRA duels in the client and the lobby (2026-12-25)

No training. It takes the place of x68b, whose base was the client before the merge and which was never played. `.ladder/x74b/run.sh` holds the
rule, written before any game and before any piece was priced on today's client: the app's pilot plus the pieces against the app's pilot, FRA
sealed, 1,440 paired games on a pinned search stream, played after x73b. Stop and fail after six cells under 47.0; PROPOSE at 49.5 or better
with no group of three cells under 46.0. As with x66b the question is "no loss": what the pieces add is under what 1,440 games can see (+-2).

A piece joins if its mean gain a changed answer at the recorded decisions, asked of today's client, is not below 0 (under 10 changed
answers: joins as it is). Candidates: `-rw5` (replies), `-rx` (tricks in the playouts), `-cr2` (the six rules of x67b), `-cr3` (dig for a land).

**The pieces priced on today's client** (`corpus_regret`, the 600 recorded games, before any game of the match): all four join, so the bundle is
`-rw5-rx-cr2-cr3` (`.ladder/x74b/pieces`).

| piece | asked | changed | points a changed answer | a game a seat |
|---|---|---|---|---|
| `-rx` | 833 attacks and blocks holding one of the three tricks, all | 98 | +7.9 +- 2.6 | +0.65 +- 0.2 |
| `-rw5` | 1,301 windows with their play on the stack, one in 2 | 58 | +7.5 +- 5.7 | +0.7 +- 0.55 |
| `-cr3` | 2,311 scrys, all | 13 | +8.5 +- 5.1 | +0.1 |
| `-cr2` | 4,000 land drops and 4,000 plays | 1 | (+6) | 0 |

`-cr2` does next to nothing in the client: `tapplan` and `lategift` repeat `-pf` fixes, the search picks its land drops itself (x67b), and
`fivelands` acts on opening hands, which these samples do not hold. It joins by the rule (under 10 changed answers), as harmless, not as a gain.
The scored bot plays out both seats here, so the gains are what that bot makes of the changed answer; the match is what counts.

**The match, played 2026-12-24/25** (`.ladder/x74b/out.txt`, 1,440 games, the binary of x73b):

| cells | seeds | A win % | group |
|---|---|---|---|
| 1-3 | 7411 7433 7451 | 54.2 55.0 50.0 | 53.1 |
| 4-6 | 7477 7481 7487 | 46.7 48.3 50.0 | 48.3 |
| 7-9 | 7499 7517 7523 | 55.8 46.7 51.7 | 51.4 |
| 10-12 | 7529 7537 7541 | 50.8 54.2 50.0 | 51.7 |

**Pooled 51.11 +- 1.80, no group under 46.0: PROPOSE.** "No loss" is shown (the lower end is 49.3), a gain is not; the pieces' own prices add up to
some +1.45 a game a seat, which fits. FRA sealed only: SOS, Cube and Modern have not played it.
**On since 2026-12-25, the user's call**, in FRA duels only: `MctsConfig::with_reply_fixes`, on the client's pilot and on the lobby's,
which plays FRA without `-wl` as before. x76's double-check went on the same day, so the client's FRA pilot is now
`mcts-net67-menu-mc-df-anm10-wd2-nn-ks-hr-ho-hc-sv-rs-kx-fp-ea-xs-pf-rw5-rx-cr2-cr3-wl-anm5-ar-vf16-vp+evid`, and a gate against "the client's pilot"
plays that. **The two have not played together**: each passed on the pilot without the other. They meet in few places: the double-check looks at
our own main phases and combat, never at a reply (`-rw5`).

*The four on top of the double-check* (both sides with `-vf16-vp`; no match): the blunder set, FRA cards, 3 repeats, **45.0 of 49 with them, 43.7
without**: Charm saves the frog and the trick after the block are solved every time, nothing is lost. Time, 14 games an arm: searches per window
1.15x, a search 0.96x, so 1.11x a window, below the 1.25x read without the double-check; both are rough.

*Cost* (12 games an arm, decks 1, 3, 5, 7, 9 and 11 of seed 7499, the same bot in both seats, one thread a move, `CRAB_MCTS_TIMING`):
searches per window 1.16x (`-rw5`'s replies on the opponent's turn), time a search 1.30 -> 1.40 s, so **about 1.25x the bot's time a
window**. Rough: the games differ between the arms, and single decks read from 0.4x to 4x.

From cell 7 on, the cells were played a deck at a time and joined (`join.py`): the container had restarted twice in two hours and a cell took
four. Field, deck index and seeds are the cell's own, so the games are the registered ones. The order, the groups and the rule did not change.

## x88b: a cheaper double-check for the app's bot, REGISTERED, then FAILED: 46.5 % (2026-12-31)

No training. `-vf16-vp` (x76) is most of the time of the moves where it runs, and most of that goes on the scored bot's simulated attacks and
blocks, each read by all four FRA nets (PERF `(-395)`). Two cheaper readers for those lines, both off by default
(`MctsConfig::rollout_reader`); the ends of the worlds stay with the four nets:

- `-v1`: one of the four nets, another each world;
- `-v0`: the material evaluation, no net.

**The rule** (`.ladder/x88b/run.sh`): both are priced at the 600 recorded games' decisions, same dice on both sides; the cheaper in CPU whose mean
loss a decision is under 0.02 points plays one match of 1,440 paired FRA sealed games against the app's pilot. Stop and fail after six cells
under 47.0; PROPOSE at 49.5 or better with no group of three cells under 46.0. The question is "no loss": what it buys is time.

*Added the same day, before a price was read or a game played:* `-vq` (`MctsConfig::verify_quick`), the check stops after 4, 8 or 12 of its worlds
once the gap is over two standard errors or no world has told the two moves apart. At 96 recorded checks 29 had all sixteen worlds equal, and the
rule needs 9.3 worlds of 16, turns no check round and reads 5 small gaps as none (0.0001 a check, of a mean 0.037). It joins if 400 more recorded
positions keep its loss under 0.001 a check.

**The prices (2026-12-31), before any game.** `corpus_regret`, the first 3,000 spots in the tool's random order for each reader (all of them would
have been 19,108, nine hours; settled with no price read), and CPU a move at 72 other recorded positions on one pinned search each:

| check | answers changed | points a changed answer | a decision | CPU a move |
|---|---|---|---|---|
| `-v1` | 84 | +0.0 +- 1.1 | +0.000 +- 0.030 | with `-vq` 0.94x |
| **`-v0`** | 118 | +0.6 +- 1.4 | +0.025 +- 0.055 | **with `-vq` 0.92x** |
| `-vq` alone | 0 of 72 | | 0.0002 a check over 145 checks | 0.96x |
| no check at all | | | (-0.126, x76) | 0.90x |

Both readers are under the 0.02 bar, `-v0` is the cheaper, `-vq` joins: **the bundle is `-vq-v0`** (`.ladder/x88b/pieces`). Two cautions. The
judge is the scored bot on material, the player `-v0` puts in the check, so this price flatters it; the match is what counts. And the whole check
is only 10 to 20 % of a move's CPU since `(-395)`, so what can be won is 8 to 12 %.

**The match, FAILED at the halfway stop (2026-12-31): 46.53 +- 2.65 over 720 games**, under the 47.0 that ends it, so the other six cells were
not played. Nothing changes in the app; both switches stay in the code, off.

| seed | 8011 | 8017 | 8039 | 8053 | 8069 | 8081 | all six |
|---|---|---|---|---|---|---|---|
| candidate won | 51.7 | 45.8 | 44.2 | 46.7 | 49.2 | 41.7 | **46.53** (35 pairs swept, 60 lost, 265 split) |

- The interval (43.9 to 49.2) leaves out 50, so this is a loss, not just a missing proof: 32 of the 72 decks did worse, 15 better, 25 even. The
  size is less sure than the sign, since a match that stops on a low reading reads a little low.
- **The recorded-game price was wrong about this one**, in the way feared above: it said no loss (+0.025 +- 0.055 a decision). Its judge plays the
  scored bot on material, so it cannot see what reading by the nets is worth. Do not let `corpus_regret` price a change of what a bot reads with.
- Which half lost was not measured. `-vq` alone changed no answer at 72 positions, so `-v0` is the likely one. `-vq` alone would save about 4 %
  of a move's CPU and `-vq-v1` about 6 %; neither has played, and the rule allows no second candidate on these seeds.
- **It was measured against a check the app no longer has in Sealed and Cube.** While it was built and played, `claude/modern_decks` had put the
  check by two kinds of player in that place (x83 to x87 below; merged here the same day). Those say the same of the readers: players on material
  alone in SOS and Cube gained nothing over `-vf16-vp` (x85), and it is the net players' look that pays (x87). `-vf16-vp` is left in Modern and
  the college decks, which this did not measure.
- The binary was replaced once, after nine decks, by a profile-trained build of the same commit: two finished decks replayed the same pair for
  pair. Both sides always played from one binary, with pinned searches.

## x75 to x80: REGISTERED (2026-12-24, on the user's machine; every rule in `.ladder/xNN/run.sh`, written before its first game)

- **x75, training.** Four FRA nets on one shared stream of 250,000 games (0.137 steps a game, seeds 43 / 97 / 151 / 199), then against the client's
  leaf EV9: FRA sealed 120 x 12 paired, seeds 7603 / 7727, the client's pilot on both sides. The 125,000-game nets missed that bar (x60: 49.35), EV9
  saw 250,000 a net. No loss at 49.5 pooled with no cell under 48.5; a swap is proposed only if the interval is wholly above 50.
- **x76, the search's worst moves.** `-vf<N>`: before the search overrules the rule bot, both moves are played out in N shared worlds by the scored
  bot, main phases included (`MctsConfig::verify`); `-vp` also checks combat picks that fell inside the margin. And `play_fixes::TEAM_TRICK`
  (`+pf:team`): a boost of the whole side after blocks. Each priced first at the 600 recorded games' decisions (`corpus_regret`), then what gains goes
  into one match.
- **x77, a measurement:** how far apart Easy, Medium and Hard are. Medium has the adopted play fixes since today.
- **x78, Commander:** the duel bots' fixes in one seat of four, new decks every deal (`--commander --a X --b dflt --pod-random`).
- **x79, Commander:** may Hard search in a pod? Round 80 read 1.25x to 1.35x its share; what was never read is the time a move takes.
- **x80, no gate:** 200 recorded games each of SOS sealed and Cube with the client's pilot, read for bad moves as FRA's were.

The ladder now prints how many decided games the player who goes first won, so every match above also answers whether the search
really does worse going first (45-48 % in two readings of 600 games, x67).

**x82, who should go first: REGISTERED (12-24 20:50, x75's match running and unread).** The 1,200 recorded FRA games of the client's
pilot against itself: the first player won 45.0 +- 4.0 (x65's 600) and 48.2 +- 4.0 (the corpus). Seat 0 always went first there, so
the seat and the turn are one. Where it comes from, first player minus second after the same number of turns each:

| after turn | life | cards in hand | power on the table | creatures | lands |
|---|---|---|---|---|---|
| 4 | +0.2 | -1.1 | +0.1 | 0.0 | 0.0 |
| 8 | +1.2 | -0.8 | -0.4 | -0.1 | -0.1 |
| 12 | +1.5 | -0.4 | -1.5 | -0.4 | -0.2 |
| 16 | -0.3 | -0.2 | -2.7 | -0.8 | 0.0 |

The turn ahead buys 1.5 life by turn 12, and the card not drawn costs 1.5 power by then and 3 by turn 20; the median game lasts 21
turns. The two corpora agree row for row. No play stands out as wrong: it is what a slow format does. The bots, though, always choose to
go first when a match of three lets them (`Between::first`, `series`). Rule: let a bot choose to draw in a format iff the first player's
win rate over search-against-search games there, a pair of games the unit, is wholly below 50 on games these two readings don't
hold: x75's match for FRA; x80's games and x77's Hard cells for SOS and Cube.

**x77, the first four cells (12-24, 744 pairs each).** Medium with today's play fixes against yesterday's Medium: FRA 51.2 +- 1.0,
SOS 50.5 +- 0.8. Medium against Easy: FRA 87.0 +- 1.6, SOS 72.3 +- 1.9. The Hard cells are still to be played.

**November's leftovers, looked for again (x65's 600 FRA games of the client's pilot).** Of the misplays listed on 2026-11-29 none is left
in numbers: no card of the list is held unused, and of 1,336 targeted plays of those cards none is aimed at the wrong side (Tethermage's
Advantage 239 of 239 and Academic Ascent 225 of 226 on our own creatures; Coursework, Extended Absence, Adept and Reception only on
theirs). Archive Arbiter's mode follows the board now (24 removals, 12 times 4 life, 5 not asked). Tethermage's Advantage after combat, 13 of the
239 and mostly on an untapped creature, is what x67's rider bit has stopped since. What is left is Ferocity of the Hunt, a flash Aura that
is never cast in combat (59 of 61 casts in our own main phase): no picker casts an Aura at instant speed; it is one card, so it is left alone.

**Games that wouldn't load.** `GameState::search_batch` became a byte on 12-24 and every record and save made before it was refused, the
corpora too; records from before October 18 were refused already (`copier_repeat`, then an `Option`). Both read their old shapes now, and
`a_record_from_an_earlier_build_loads` holds a cut-down record of 12-22 against the next such change.

**x76, priced at the recorded decisions (12-24).** `-vf16` (3,005 spots, 143 moves changed): +2.26 +- 1.57 points where it changes the
move, +0.108 +- 0.076 a decision; creatures cast in the first main phase +4.4 +- 3.0 (40), passes and loyalty nothing. The judge is the
scored bot and so is the check, so this flatters it. `+pf:team` on the client's pilot: 0 of 405 decisions with Charge the Sanctum in hand
changed. On the scored bot, where it is reached (exploratory, 24 FRA decks, 2,400 pairs a seed): seeds 6723 / 6735 / 6741 won 20 / 0 / 7
pairs and lost 35 / 0 / 15, 49.7 +- 0.3 and 49.8 +- 0.2. **The team boost after blocks stays off:** one combat reads better with it, but
the card is worth more held, or in its counter mode. `TEAM_TRICK` is not to be adopted without a price on the card.
`-vf16-vp`, which checks close combat picks too: 194 of the same 3,005 changed, +1.95 +- 1.25 each, **+0.126 +- 0.082 a decision**
against +0.108, so by `.ladder/x76/match.sh` (written before this price was read) it is the one that plays the match: attacks +1.6 +- 2.3
(46), blocks -0.8 +- 3.7 (18).

**x78: the duel fixes help in Commander (12-24).** One seat of the table with the fixes, the others on `dflt`, four new decks a deal:

| hero | seats | games | share of what is due |
|---|---|---|---|
| `dflt+pf:adopted` | 4 | 4,000 | 0.99x [0.98, 1.01] |
| `fra-fixes+pf:adopted` | 4 | 4,000 | 1.09x [1.05, 1.13] |
| `fra-fixes` | 4 | 4,000 | 1.10x [1.05, 1.14] |
| **`fra-fixes`, gate** | 4 | 12,000 | **1.08x [1.06, 1.11]** |
| **`fra-fixes`, gate** | 6 | 6,000 | **1.06x [1.01, 1.10]** |

**PROPOSED**, by the rule: every pod seat on `with_fra_fixes`. It changes what "Medium" is in a pod, the lobby's pod bots and the Commander
goldens, so it is the user's call. The play fixes do nothing in a pod: most of them return at more than two players.
A whole table of them plays like a table of `dflt` (1,000 pods each, seed 7853: 43.4 turns and 2,269 actions a game against 43.0 and
2,202, none undecided) at 3.8 times the CPU, about 1 ms an action.

**x81: the learner's card lookup is a lookup again (12-24), -12 % a step with four learners.** `embed()` has multiplied a one-hot matrix
by the card table since 2026-12-01, for the sake of the gradient, whose own kernel is serial. The product's autograd also built a
gradient for the one-hot that nothing read. Now the forward is `index_select` and only the backward is the product (`LookupBwd`). One
binary, `CRAB_EMB_MATMUL=1` the old way, by turns, 1,500 steps of batch 256 on fixed rows:

| | lookup | matmul |
|---|---|---|
| four learners at once, 5 rounds (ms a step) | **13.7** (13.4 to 13.9) | 15.6 (15.1 to 16.0) |
| the one round with the GPU to itself | 13.6 | 15.1 |
| one learner alone, median | 4.1 | 4.7 |

Faster in every round of four. Loss and holdout AUC agree to four digits (0.2145, 0.8000). An earlier try of four rounds showed nothing
at 19 to 25 ms a step: another job had the GPU then. No training run has used it yet.

**x80, first readings (12-25).** 200 SOS sealed and 200 Cube games of the client's pilot, all replayable (`.ladder/x80`).

- ⚠ `corpus_regret` left the asked player's own library in its real order at every pending question but a scry, so the alternatives of a
  mulligan, a bottomed card or a discard were played out with the real next draws. It made mulligan bottoms look like the worst leak of
  both formats (+5.1 +- 3.7 a choice in SOS, +6.7 +- 4.3 in Cube, one Plains for a creature "worth" 52 points). Fixed: the library is
  redealt unless the question names a card of it. **Any `ask:` row priced before 2026-12-25 is hindsight; the other classes never were.**
- A payable card held at the end of the turn is mostly a decided game: of the SOS turns read, every choice, casting included, won or lost
  alike (0.5 % of playouts at one that looked worst). `mistakes`' `mana-unused` and `died-holding` count those too.
- `into-deathtouch` in SOS, 54 of 125: 14 won the game that turn, 14 attackers lived, 18 of the 26 trades were in games won.
- Going first won 53.0 +- 6.9 (SOS) and 51.0 +- 6.9 (Cube): no case for drawing outside FRA (x82).

**x80, read (12-25): no kind of decision leaks outside FRA.** `corpus_regret` over both sets, 60 spots a class (the `ask:` classes again
with the fixed tool, up to 100): the played move against the best alternative found by scripted playouts.

- The common ones are as good or better than their alternatives in both: attacks -2.6 +- 2.5 (SOS) and -2.4 +- 2.0 (Cube), blocks -4.1
  +- 2.9 and -2.4 +- 2.1, land drops -1.7 +- 2.0 and -1.9 +- 1.8, passes in the second main phase -0.8 +- 2.0 and -1.5 +- 2.7. Creatures
  in the first main phase +1.3 +- 2.1 and +0.7 +- 1.1. The judge being the scripted bot, a small minus is not a proof of good play.
- Above zero: `instant main1, stack` in SOS, +2.4 +- 2.0 at 0.3 a game (Cube 0). One of 78 classes, not followed up.
- What a mulligan puts on the bottom, SOS +2.9 +- 2.1, Cube -0.2 +- 1.8. With four lands the bot always sends back a spell and the playouts
  a land (15 of 18). The rule that does it, `bottom` (`RF_BOTTOM`, 49.2 in FRA on 12-02), against the bot: SOS +2.0 +- 2.6, Cube -2.3 +-
  2.2, FRA +0.6 +- 1.8. **Stays off.**
- Single places worth a look, gain in points: Cube g0068 @855 and @926 (Howl from Beyond held, +39 and +40), g0066 @347 to @421 (the
  Equipment on the other creature, +25 to +36), SOS g0043 @661 (Titan's Grave not activated, +41).

**x75, read (12-25): a tie, the client keeps EV9.** The four nets off one shared stream of 250,000 games against the client's leaf, FRA sealed,
1,440 paired games a cell: g7603 50.6 +- 1.9, g7727 50.2 +- 1.9, pooled 50.40. No loss (bar 49.5, no cell under 48.5), so 250,000 shared games is
a recipe that makes nets as strong as the shipped ones; no gain, so no swap is proposed. The holdout had said slightly worse (late AUC 0.9754
against 0.9771) and the gate cannot tell. The four took 2,977 s to train.

**x82, FRA half, not settled (12-25).** Counted by pairs, the first player won 46.6 +- 3.1 (g7603) and 49.0 +- 3.1 (g7727), together 47.8 +- 2.2,
upper end 49.97: the rule is met by 0.03 of a point. `match.sh` had said, before x75 was read, that x76's FRA games count here too, and the first
of them reads 52.1 +- 4.5; the three together 48.5 +- 2.0, not below 50. So, written before fra-7627 is known: **the reading is x75 and
both FRA cells of x76 together, and a bot chooses to draw in FRA only if that is wholly below 50.** Until then nothing changes.

**x76, the match, first cell (12-25):** `-vf16-vp` against the client's pilot, FRA 7611: 56.6 +- 3.1 over 620 games, stopped early by
`--stop-bar`, which flatters the size. Three cells to go; the rule reads all four. **SOS 7639: 58.5 +- 2.9**, also stopped at 620 games.
**Cube 7643: 55.6 +- 2.9**, stopped at 519. Going first won 44.6 +- 5.3 of the Cube games by pairs, 47.0 +- 4.2 with
x80's 200: still no drawing in Cube (x82).

**x78, ADOPTED by the user (12-25): every Commander bot has the duel bots' fixes** (`EvalWeights::commander` = the default with
`with_fra_fixes`): Medium and Hard in the client, and in the lobby every bot of a Commander table, the stand-ins included. Easy stays
`baseline`. Two-player Commander, which the lobby also gives the rule bot, was read first: 54.8 and 54.5 % of 8,000 games each (seeds 7857 /
7867), 1.09x. Not measured: the lobby's `Search` bot, which has the fixes in its rollouts now too. The golden traces and the pod tables don't move:
they play `EvalWeights::default()`, which is as it was, and so do the pods the precon power table was made from.

**The audit's training rows (12-25).** What the trainers do differently; nothing was trained or re-read for it, and no recorded verdict
is changed.

- `selfplay_train` and `table_train` go on where they stopped: `run_state.json` beside `latest.safetensors` has the step, the next game,
  the best metric and the stale count. **`--steps` and `--games` are the whole run's now**, so going on past a finished run needs a higher
  number, not the same one. Before, a resume played its first games again, restarted the cosine and could overwrite `best`. The optimizer's
  moments still start over. A run without the file starts from 0 and its old best is kept as `best-before-resume.safetensors`;
  `table_train` refuses, as it would write over the `step<N>` files.
- **`table_train`'s belief loss is a mean over the batch's belief slots.** It was the sum of one mean a pool, about 4x the weight in the
  default mix, so losses and belief reads from before and after don't compare.
- `table_train --games N` stops when the games are played and the reuse cap is reached. It went on to `--steps` over the final window.
- The four builder gates read one pool-level t-interval (`run::pool_verdict`) over `CRAB_GATE_POOLS` pools. Wilson's is printed and labelled.
- `--ema` averages from the loaded weights, and the last checkpoint has the average too. `--pg-only` refuses `--ema` and `--reset-unseen`.
- `--holdout-file` with `--record-decisions` drops the value rows of the games whose decisions are held out: `--holdout` of them fewer to
  train on. `val_policy` read a little high in such a run before.
- `--reset-unseen` counts a loaded row that isn't the unknown row as seen.
- `--distill-gen` writes whole pools of 8 in order and skips those the file has; `--distill-train` holds out every tenth pool. A label file
  from before has no such order: generate it again before reading its holdout.
- `deck_policy_train --expert-iter` exports the last generation, not the net from before the first, and saves each one's raw weights.
- A loss or a weight that isn't finite ends the run before anything is saved.

**x77, read (12-25): Hard against Medium** (240 games a cell, both seats of every pairing): **FRA 76.2 +- 4.6, SOS 68.3 +- 5.0.** With Medium over
Easy at 87.0 and 72.3, the three settings are three clear steps in both formats. Going first won 45.0 % of the SOS games and 52.1 % of the
FRA ones; with x80's 200 games SOS reads 48.6 +- 4.7, so by x82's rule no bot chooses to draw in SOS (Cube, 51.0 +- 6.9: neither).

**An unchosen-mode question had no modes in a bot's game (12-25, engine).** "Choose one that hasn't been chosen" from the trigger queue took
`num_modes` from the length of its text list, which `set_prompt_text(false)` empties: every `bot_ladder` game. The bots answered mode 0 to
it always, and once answers were bounds-checked (12-25) the game stopped. It counts the modes now.

**x76, what the double-check costs (12-25).** The client's pilot on both sides of the same 24 deals, with it and without, side by side on a
busy box, one thread a move (the client spreads a move over up to twelve):

| | CPU | mean searched move | p50 | p99 |
|---|---|---|---|---|
| FRA | **1.27x** | 1.36 -> 1.58 s | 0.97 -> 1.19 | 5.6 -> 6.3 |
| SOS | **1.65x** | 0.65 -> 1.06 s | 0.44 -> 0.68 | 3.8 -> 5.9 |

It ran past the search's deadline unchecked; under a deadline it now has half of it again for itself and stops between batches of worlds
(`MctsConfig::with_overrule_check`, off). The ladder has no deadline, so the match is unchanged.

**x79b, REGISTERED (12-25 05:45, `str` running and unread).** `str` plays `dflt`, which is no longer what sits in a pod. One seat of
`mcts-pod-256` (the share leaf on `EvalWeights::commander`) among three `fra-fixes`, today's Medium: 1,200 pods, seed 7907. Hard searches in the
client's pods iff that interval is wholly above 1.05x and the time a move passes (`.ladder/x79/field.sh`).

**x76, READ (12-25): the double-check PASSES.** FRA 7627, the last cell: **60.8 +- 2.8** (737 games). The four by inverse variance: **58.0 +- 1.5**,
none under 49.0 (56.6, 60.8, SOS 58.5, Cube 55.6). All four stopped early, which flatters the size.

**ADOPTED by the user (12-25)** for Hard and the Hint in the client's two-player Limited games and for the lobby's searching duel bots, Modern
included, which was not measured. The client's pilot is now `P-fp-ea-xs-pf-wl-anm5-ar-vf16-vp+evid` in FRA, without `-wl` elsewhere: later matches
play against that. x74b's four pieces joined it in FRA the same day (`-rw5-rx-cr2-cr3`), without a match of the two together.

The wait in the client, on a quiet box (24 games a line, `-mt12`, one game at a time; the ladder has no deadline):

| | mean searched move | p50 | p99 | max |
|---|---|---|---|---|
| FRA | 0.058 -> 0.072 s | 0.040 -> 0.056 | 0.30 -> 0.27 | 0.64 -> 0.50 |
| SOS | 0.029 -> 0.043 s | 0.025 -> 0.034 | 0.10 -> 0.18 | 0.14 -> 0.26 |

The same 256 rollouts a decision as the one-thread table above, 23x faster: ten threads' worth of work at once, and each at twice the
speed of the crowded box. The client's 2 s deadline isn't reached here. Not timed: a small machine, where the check adds at most 1 s to a move.

**x82, SETTLED (12-25): bots go first.** x75 and both FRA cells of x76 by pairs: 47.8 +- 2.2, 52.1 +- 4.5 and 55.6 +- 4.1, together **49.8 +- 1.8** over
2,117 pairs, so not below 50. SOS (48.6 +- 4.7) and Cube (47.0 +- 4.2) say the same. x75's 47.8 alone would have met the rule by 0.03 of a
point, and the next 677 pairs took it back.

**x79b, its time read and the rule changed before any strength cell (2026-12-29).** `mcts-pod-256-par4` among three `fra-fixes`, seed 7907, four
games on a quiet 4-core box, 71 searched moves: **mean 2.08 s, p50 1.59, p90 5.22, p99 6.44, max 10.93** (99.6 % of it rollouts, 28 ms
each). So 256 rollouts don't fit the client's 2 s deadline on such a machine, and a cell at 256 would measure a bot that nobody gets. At p99 the
deadline leaves about 80 rollouts, on the mean move all 256. The cell is therefore the floor:

**x79c, REGISTERED.** One seat of `mcts-pod-64` among three `fra-fixes`, `--pod-random --seats 4`, 1,200 pods, seed 7907. Hard searches in the
client's pods (256 rollouts, the 2 s deadline, its four workers) iff the interval is wholly above 1.05x. If it straddles 1.05x, 1,200 more
(`--first 1200`) and the pooled interval decides; no third.

**x79c, READ (2026-12-30): PASSES, and Hard searches in the client's pods.** 386 of 1,200: share **32.2 % +- 1.1** (null 25), **1.29x its seat's
due, 95 % [1.20x, 1.37x]**. By quarter 32.3, 34.7, 30.3 and 31.3. Three games had no winner; 44 turns and 2,300 actions a game. This is the floor,
at 64 rollouts: what the client plays has up to 256 within its two seconds, and was not measured itself. The Hint in a pod is the same search. Not
in a browser, which has one worker for it: untimed, and Hard is Medium there.

## x83: a wider double-check for the search (2026-12-26, on the user's machine; `.ladder/x83`, both rules written before their numbers)

New switches, all off by default: `-vt<K>` the check plays out the search's K best moves beside the rule bot's, also where the two agree
(`MctsConfig::verify_top`); `-vh<N>` its playouts run N turns; `-vm` its bots play on material weights, the leaf stays the net's; `-vg<N>` a
margin for the challenger; `-rhm` the same material bot plays the search's own playouts.

**Priced on one table** (`corpus_regret --table`, read by `scripts/check_table.py`): 8,015 searched decisions of the 600 recorded FRA games, every
version of the check on the same spots, the judge 64 full games of the scored bot. Points a game a seat over `-vf16-vp`:

| version | gain |
|---|---|
| 32 worlds, 4 moves, 6 turns, material, margin 0.02 | +16.0 +- 3.4 (picked on the even games at +16.9; **+15.1 +- 4.2** on the odd) |
| the same over 3 turns | +14.3 +- 3.3 |
| `-rhm`, no check | +9.1 +- 3.3 |
| 64 worlds, 4 moves, net-leaf players as in x76 | +6.1 +- 3.0 |

**Played** (`-vf32-vt4-vh6-vm-vg2` against the client's pilot, FRA sealed, 120 x 12 paired a cell, all 2,880 games): seed 8311 51.6 +- 2.1, seed 8329
53.3 +- 2.0, **pooled 52.5 +- 1.5**, 263 sweeps to 192. The rule (wholly above 50, no cell under 49.0) is met: **ADOPTED (12-26, the user's call)** for
FRA sealed, in the client's Hard and Hint and the lobby's duel bots (`MctsConfig::with_wide_check`). SOS and Cube are not measured and keep
`-vf16-vp`. The client's FRA pilot is now `P-fp-ea-xs-pf-wl-anm5-ar-vf32-vt4-vh6-vm-vg2+evid`: later FRA matches play against that. The lobby's
FRA bot has the check without `-wl`, as before; that pair was not matched on its own.

**The price was about six times too high.** x76's check, whose players carry the net, was priced at +8.3 and won by 8.0; this one's players are
the judge itself, so they share its mistakes. Do not compare a material check's price with a net check's, and read `-rhm`'s +9.1 the same way.

Blunder set, 6 runs a pilot, FRA nets: 126.0 of 135 today, **128.7** with it (126.3 with no check); `fra_trick_after_the_block` goes from failing 3
of 6 to 6 of 6. The wait (24 games, `-mt12`): mean 0.095 -> 0.107 s, p50 0.059 -> 0.088, p99 0.64 -> 0.46, max 0.82 -> 0.57; CPU a searched
move 1.16x. The table had said 1.75x, on the plain binary and a full machine.

## x84 to x86: the check by two kinds of player, and x83's check in SOS and Cube (2026-12-27, on the user's machine; rules in `.ladder/x84` and `.ladder/x86`, written before the games)

**Why.** x83's table grades every check with the scored bot, which also plays x83's check. Graded by the bot a check does *not* use, on the same
8,015 decisions (points a game a seat over `-vf16-vp`):

| version | judged by the scored bot | judged by the net's bot |
|---|---|---|
| no check (played -8.0) | -5.4 | -13.6 |
| x83's check (played +2.5) | +16.0 | **-0.7** |
| `-rhm`, no check | +9.1 | -1.0 |
| 32 worlds, net-leaf players | +4.9 | +19.9 |

Each kind of player favours its own check, and the other judge was the nearer one both times there was a match to compare. So average the two:
`-vn<N>` (`MctsConfig::verify_net`) adds a second look in N other worlds by the net's players, over the search's own three turns, and a move
reads the mean of both. Priced over x83's check: -0.4 +- 2.1 by the scored bot, +14.9 +- 2.0 by the net's; both play a part in it, so neither was a
forecast. More worlds in either look added nothing on the table (16 + 16: -1.6 and +13.7; 32 + 32: -0.1 and +15.1).

**x86, played** (`...-vf32-vt4-vh6-vm-vg2-vn16` against the client's FRA pilot, FRA sealed, 1,440 paired games a cell): seed 9011 55.6 +- 2.0, seed 9029
53.8 +- 2.0, **pooled 54.7 +- 1.4**, 296 sweeps to 161. The rule (wholly above 50, no cell under 49.0) is met: **ADOPTED (12-27, the user's call)** for FRA
sealed in the client's Hard and Hint and the lobby's duel bots (`MctsConfig::with_two_bot_check`). The client's FRA pilot is now
`P-fp-ea-xs-pf-wl-anm5-ar-vf32-vt4-vh6-vm-vg2-vn16+evid`. The lobby's has no `-wl`, as before, and its 2 s limit cuts some checks short on four
threads, so its own gain was not measured.

Blunder set, 6 runs a pilot: 127.0 of 135 against 128.2. `fra_play_the_untapped_land` goes from never failing to always: the scored bot reads
the three-drop now 3.5 points better, the net's bot the tapped dual 4 points better, and the mean leaves the search's first pick standing.

**The wait** (six games a run, the gate's binary; the app's 2 s limit is `+dl2000`), x83's check -> with `-vn16`: 12 threads mean 0.143 -> 0.273 s, max 0.52 -> 1.07;
the lobby's 4 threads 0.344 -> 0.633 s, max 1.17 -> 1.57. CPU a searched move 1.9x, where the table said 1.5x. Time a check *with* the limit: under one
it runs in batches of whole worlds, a playout a thread, and every batch waits for its slowest, so the same moves took 32 % longer than without
the limit (x83's wait above was read without). A batch is four playouts a thread now: 6 % (plain build: 0.325 s against 0.306 with no limit, the same
six games; 0.391 before, on the tree of 12-26).

**x84** (`-rhm` on x83's check) was withdrawn before its first game, for x86: the net's bot reads it at -1.0.

**x85, x83's check in SOS sealed and Cube** against their `-vf16-vp`: SOS 51.0 +- 1.7 and 51.0 +- 1.8, pooled 51.0 +- 1.2; Cube 51.2 and 51.2, pooled
51.2 +- 1.2. Both reach down to 50, so **not proposed**; they keep `-vf16-vp`. The two-bot check did better there: x87.

## x87: the check by two kinds of player in SOS sealed and Cube (2026-12-28, on the user's machine; `.ladder/x87`, rule written before the games)

`...-pf-anm5-ar-vf32-vt4-vh6-vm-vg2-vn16+evid` (x86's check) against those formats' pilot, `...-pf-anm5-ar-vf16-vp+evid`, paired, at most 1,440 games a cell:

| format | first cell | second cell | pooled |
|---|---|---|---|
| SOS sealed (9103, 9121) | 57.0 +- 2.1 (1,060 games) | 55.4 +- 2.0 (1,160) | **56.2 +- 1.4** |
| Cube (9131, 9151) | 53.1 +- 1.7 | 52.9 +- 1.7 | **53.0 +- 1.2** |

Both SOS cells stopped early at |z| >= 3, so that number leans high. The rule (each format wholly above 50, no cell under 49.0) is met in both:
**ADOPTED (12-28, the user's call)** for SOS sealed and Cube in the client's Hard and the lobby's duel bots, so every Sealed and Cube duel has
`MctsConfig::with_two_bot_check`. Modern and the college decks are not measured and keep `-vf16-vp`. Later SOS and Cube matches play against
`P-fp-ea-xs-pf-anm5-ar-vf32-vt4-vh6-vm-vg2-vn16+evid`. x83's half alone had read 51.0 and 51.2 there (x85): the net players' look is what pays.

Blunder set with the champion net, 6 runs a pilot: 121.5 of 135 against 120.8. The wait under the 2 s limit (plain build of 12-27, 4 SOS and 16 Cube games):
12 threads mean 0.062 -> 0.146 s in SOS and 0.097 -> 0.211 in Cube, max 0.25 -> 0.57 and 0.56 -> 1.04; the lobby's 4 threads 0.150 -> 0.349 and
0.217 -> 0.492, max 1.39 and 2.01.
