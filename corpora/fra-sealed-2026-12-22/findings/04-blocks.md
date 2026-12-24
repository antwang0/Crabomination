# 04: blocks

A fixed rule proposes a block (`bot.rs:pick_blocks_scored`); the search's choice replaces it only when it averages more than 0.10
higher (`menu_anchor`, `mcts.rs:menu_window`). "Asked" means the recorded bot was asked again in the replayed position (250 of 264
answers matched the record). Counts of legal blocks come from my own combat model.

## 1. The rule's block dies on the spot though another block survives

- **How often:** 515 decisions where not blocking was lethal and some block survived; 29 dying blocks chosen, 28 of them ending the
  game there.
- **Places:** g0378:676 @511 (8 life; Saheeli blocks the 3/4 flier and dies to exactly 8; blocking the 6/6 leaves 3), g0051:564 @424
  (three creatures on Ghalta, the 6/6 flier unblocked), g0377:645 @493 (the best flier spent on a Thopter), g0284:532 @404 (Ghalta
  idle beside a menace attacker), g0331:506 @378 (moving Rank Rat to the 3/3 leaves 1 life).
- **Better:** any surviving block; it is face-up arithmetic.
- **Cause:** in 19 of the 29 the search preferred a surviving block and the margin kept the rule's, which lost every rollout. In 9 no
  surviving block was among the eight options searched; in one every option lost. The rule's own gaps: `lethal_cover_candidates`
  reads power, so it misses Ghalta's toughness damage, and gives up after one greedy assignment; `pick_blocks_inner` (line 23197)
  adds a blocker's toughness where its damage is meant.
- **Fix:** drop the margin when the rule's block loses every rollout and another option doesn't.
- **Size:** small. In 12 of the 19 the surviving block reads exactly 0.040, which under `-wd2` means every rollout still lost, one
  attack later. Expect better-looking play, not visibly more wins.
- **Confidence:** all 29 asked in the real position. Survival is confirmed by rollouts in the 19; in the other 10 it rests on the model
  (g0331 and g0059 also by hand).

## 2. When behind, the margin hides the search's block

- **How often:** 137 times a seat on 6+ life had an able blocker, declared no block and lost at least half its life. All asked, 3
  without data: the search agreed 57 times, chose this itself once, and was overruled 76 times. In 18 of the 76 its block read at
  least 1.5 times and 0.03 higher (a cut chosen after seeing the values).
- **Places:** g0571:388 @293 (17 to 7; four small creatures trade for a 4/4 and a 6/6, opponent tapped out; 0.045 against 0.120),
  g0389:585 @442 (9 to 1; Tomik could chump the lone double striker; 0.040 against 0.142), g0016:494 @369 (17 to 7; a double block
  kills Titanbones; 0.096 against 0.192).
- **Cause:** a fixed 0.10 is most of the scale when a position is worth 0.05 to 0.20.
- **Fix:** a margin relative to the rule's value, gated. Margins of 0 and 0.05 failed the "chump at high life" blunder item, and 0.10
  against no margin was even head to head (49.65; `ML_NOTES.md`, "Gate amended").
- **Against it:** the search's number is the best of several noisy ones, so gaps are flattered. g0571 held in three repeats; g0016 and
  g0389 flip between repeats.
- **Confidence:** the overruling is checked in the real position; that the blocks are better is the search's opinion plus my reading
  of these three.

## 3. On wide boards the oldest creatures are never offered as blockers

- **What:** `decision_menu.rs:block_declarations` adds creatures one by one, "no block" first, then cuts to 256 plans. Those kept leave
  the longest-in-play creatures idle.
- **How often:** the list is cut in 106 of 4,293 decisions; in 58 (46 games) an able blocker is in no plan. Simulated from the code; the
  13 asked all agree.
- **Places:** g0331:506 @378, g0312:627 @486 (every listed plan dies; the rule's plan saved it), g0535:929 @718 (only the newest four of
  eight can block; not shown to be a mistake, since holding back kept a counterattack).
- **Fix:** seed the list with the rule's plan and its one-creature changes, or thin it evenly.
- **Confidence:** high on the mechanism, low on the cost: in 3 of the 58 every listed plan dies while another lives, and the rule's plan
  saved two.

## Clean

- Free kills: 513 taken, 22 missed. Safe blocks that kill nothing: 218 taken, 35 missed.
- At a safe life total: 12 of 381 chumps (four are Blessed Ghoul, which comes back), 5 bad trades of 519.
- Multi-blocks: 48 of 893 killed nothing, about half in lost positions. Unexplained: four blockers on one first striker, the search's
  choice (g0377:569 @434, g0040:384 @290).
- False alarms dropped: g0097:871 (double strike), g0546:695 (won), lifelink blockers surviving exact lethal.

Read start to end, as condensed logs without priority passes: 11 games, all picked because they were flagged.

Outside the topic: `attack_declarations` cuts its list the same way (topic 3).
