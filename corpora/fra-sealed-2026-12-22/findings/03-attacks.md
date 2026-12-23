# 03: attacks

A fixed rule proposes an attack; the search's choice replaces it only when it averages more than 0.10 higher (`menu_anchor`,
`mcts.rs:menu_window`). "Asked" means the recorded bot was asked again in the replayed position. Value pairs are chances to win: the
rule's attack, then the search's best. Counts come from my own combat model.

## 1. Big creatures attack into a small deathtouch blocker

- **How often:** 145 creatures with power plus toughness of 8 or more faced an untapped deathtoucher, usually the 1/1 Arcane
  Amphisbaena. 59 attacked and 47 died, in 39 games.
- **Places:** g0006:866 @668 (5/5; 0.54 against 0.74 at home), g0304:461 @345 (5/6; 0.42 against 0.59 at home), g0099:709 @551 (6/6;
  0.83 against 0.92 at home), g0029:421 @320 (4/4; 0.50 against 0.58 at home)
- **Better:** stay home, or remove the visible blocker first.
- **Rule.** `bot.rs:block_outcomes` accepts any trade, whatever the two creatures are worth. All 47 positions asked: the attack was the
  rule's in 43, and the search's best read 0.061 higher on average, against 0.026 in 38 random attacks.
- **Fix:** compare values before accepting a trade, in the proposing rule only. In the blunder set's deathtouch puzzles it was the
  search that attacked (`ML_NOTES.md`, `-df-anm10`), so check those too.
- **Confidence:** checked in position; the first two clear the margin when asked again, so chance played a part. I didn't find why the
  rule's own simulated fight misses this.

## 2. The 0.10 margin keeps the rule's attack over a better one

- **How often:** the rule stood against the search in 22 of the 38 random attacks, and in 24 of 35 asked from the 59 that lost the most
  creature value.
- **Places:** g0314:768 @588 (0.96 against 1.00; two attackers sent at Jace, game lost), g0474:535 @405 (lone 5/5 into Ghalta, which
  deals 7; 0.03 against 0.11 at home), g0077:830 @648 (lone 4/4 into a 6/6 and six others; 0.02 against 0.09 at home), g0204:600
  @457 (0.83 against 0.89 at home; game lost)
- **Fix:** take an attack that wins every rollout, as `CARRY_WIN_NOW` does for held casts. Otherwise a relative margin: see finding 04
  for what was gated.
- **Confidence:** all four kept the same preference in two repeats; g0474 cleared the margin in one. Gaps are flattered, being the best of
  several noisy values, and half the random ones were under 0.01.

## 3. Attacks that leave a lethal swing back

- **How often:** 177 of 6,035 attacks that didn't end the game. In 69, staying home would have survived the visible board; 45 of
  those died next turn (45 games).
- **Mostly lost already:** all 45 asked; in 24 nothing read above 0.06. In the other 21 the margin kept the rule's attack 10 times,
  the two agreed 5 times, and the search chose it 6 times.
- **Places:** g0098:365 @272 (6 life; 0.26 against 0.34 at home), g0118:626 @476 (Ruric Thar into a double block at 7 life; 0.13
  against 0.19 at home), g0122:644 @494 (the search's own: a 1/2 flier for 1 damage at 7 life)
- **Fix:** mostly follows from 2. **Confidence:** checked in position; survival at home is my model's.

## 4. One lethal missed

- **Place:** g0346:557 @430. Ghalta, 11/11 trample, attacks Jace with the opponent at 3 and one 3/5 blocker. Game lost.
- **Rule, kept by the margin** (0.95 against 1.00, same in two repeats). `lethal_over_walkers` in `bot.rs:pick_attacks_inner` lets each
  blocker cancel a whole attacker, ignoring trample. Fix: count the excess. Checked in position.

## Looks bad, costs little

`pick_attacks_inner` sends everyone when total power reaches the opponent's life, ignoring blockers (`lethal_swing`), and then skips
`hold_back_for_crack_back`. That was 416 attacks, some ugly: g0476:580 @439, g0553:971 @748. But 335 were by the eventual winner, and in
30 random ones the rule's attack read 0.009 below the best on average. The blocker-aware version, `attack_blocker_guard`, lost under the
search (round 75). Low priority.

## Clean

- Lethal through any blocks: 506 of 514 taken; seven of the other eight attacked with everyone.
- Unblockable attackers with no defensive use: 1,576 of 1,580 sent. Attackers no block kills, with little swing back: 888 of 991.
- `decision_menu.rs:attack_declarations` cuts its list in roughly 186 of 12,940 steps; all 21 lethals among them were taken.
- Dropped: g0358 and g0419 (lifelink blockers), g0022 and g0187 (attacking was right), g0576 (flips between repeats).

Read start to end, as condensed logs: 12 games, mostly flagged ones.

Outside the topic: castable cards held while dying, g0084 T22 and g0204 T31 (topic 1).
