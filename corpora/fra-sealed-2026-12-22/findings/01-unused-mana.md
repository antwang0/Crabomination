# 01: unused mana

A **miss** is an own turn, three or more turns before the game ended, that ends with an affordable creature, planeswalker or plain
value sorcery in hand and nothing cast or activated on the opponent's turn either. **193 misses in 5,856 chances, 141 games**; in 138 the
seat cast nothing at all, in 120 it wasn't ahead on power. (85 more holds did use the mana on the opponent's turn.) The rate is 1-2 % at
three to five lands, 8 % at eight, 13 % at ten or more. No common card stands out: Blessed Ghoul 30 of 510, Tam's Resistance 13 of 440.

The search makes all of these plays. "Asked" means the recorded bot was asked again at `@N`.

## 1. Removal that can only hit its own creatures freezes the bot

- **What:** rollouts are played by a bot that casts random spells, and it aims the held removal at its own creature. Every line that
  plays on then looks bad, so the seat passes.
- **How often:** holding Your Fate Ends Here and another castable card, the seat kept that card on 11 of 32 turns when the removal had
  no target but its own creatures (4 games), and on 0 of 57 when the opponent had one. With any such removal, a land was kept on 11 of
  88 turns, against 2 % otherwise. The state is common: 177 turns, 99 games.
- **Places:** g0524:845 @644 and :1081 @816 (8-9 lands, nothing cast on its own turns from T23 to its death on T34), g0280:453 @340,
  g0396:553 @408 (two five-drops kept), g0402:240 @177 (a land)
- **Better:** play the creature or land; nothing forces the removal.
- **Cause:** `mcts.rs:rollout_holding` uses `bot.rs:HeuristicBot::uniform_baseline`, whose `rating_fixes` is 0, so the own-target guards
  (`RF_AIM`, `RF_POLARITY`) are off. **Fix (untried):** turn them on there.
- **Confidence:** checked. The rollout bot aimed it at its own Thalia (g0524) and Kwia (g0280) in 4 of 4 tries each. With the removal
  swapped for another instant in the record, the bot played on in 10 of 12 positions where it had passed. Effect on wins not measured.

## 2. Nearly lost, it prefers dying next turn to surviving

- **How often:** on 139 of 393 last turns before a loss the seat held such a card. In 20, one more ground blocker survived the attack
  that came (my combat arithmetic). Eleven asked: ten passed again.
- **Places:** g0030:517 @392 (17 life, six lands, three 2/2s in one card), g0290:735 @559 (15 life), g0587:679 @520 (13 life),
  g0028:872 @675, g0410:782 @592
- **Better:** the blocker; the attackers were on the table.
- **Cause:** `-wd2` pays 0.020 for losing next turn, but a line that survives gets the net's 0.004-0.015. At g0030 passing died in 176 of
  176 rollouts, the land and the creature in 0 of 62, and passing won.
- **Fix:** `-wl` (exists, off) played on in all five; g0084:756 @593 still passed. It is part of `-wl-hm1`, whose adoption is pending
  (`ML_NOTES.md`, x37d).
- **Confidence:** checked. Expect few extra wins: the search puts these positions near 1 %.

## 3. Near-ties go to keeping the card

- **How often:** most of the rest. 46 random misses asked: the policy net preferred the cast in 44, but passing read a median 0.02
  higher and won 30 again.
- **Places:** g0012:631 @479, g0104:622 @474, g0032:35 @18 (turn 1), g0431:92 @61, g0339:634 @485 (a flying blocker, six lands open)
- **Better:** cast it; nothing else wanted the mana.
- **Cause, partly inferred:** rollouts stop after three turns and the net overrates a card in hand (`ML_NOTES.md`, `-ho`). With 14 turns
  g0032 casts. After combat, "pass" and "hold" are one line entered twice.
- **Fix:** not `-hm1`: with `-wl-hm1`, 29 of 46 still passed. Its margin checks only the hold arm, so plain pass wins instead, and
  only 2 of the 29 were within 0.01. Merge the arms after combat, then gate a margin near 0.03.
- **Confidence:** the lean is checked; that casting is better is my judgement, and each case is worth little.

## Clean

- Surgical Precision: never held with a toughness-4 target (69 cast).
- Refute Destiny: 36 of 42 holds had no green or blue creature to hit.
- Predictive Preparations: with two or more creatures, 5 held, 136 cast.
- Tethermage's Advantage, Academic Ascent: 109 of 251 and 81 of 150 holds were cast on the next opposing turn.
- Not explained: g0452:1221 @947, g0195:370 @270 (two castable cards and a land kept).

Read in full, 11: g0036, g0054, g0077, g0084, g0273, g0280, g0339, g0396, g0402, g0502, g0524.

For topic 3: g0502 T22, Ruric Thar attacks alone into eight blockers.
