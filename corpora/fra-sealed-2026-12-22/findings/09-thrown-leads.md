# 09: thrown leads

Main causes in the 30 lost leads I read: 12 the leader's own play, 8 a strong opposing card (Kindred Judgment, Kwia), 6 fliers the leader
couldn't stop, 2 the stun bug (`10-rules.md`, 2), 2 mana flood or no real lead. "Asked" means the recorded bot was asked again in the
replayed position; numbers like 0.60 are its own win estimate.

## 1. The leader feeds its board into untapped blockers, a creature or two at a time

- **How often:** by a crude score, losers who were ahead made 361 attacks; 36, in 36 games, lost clearly more than they gained. Winners who
  were ahead: 73 of 1,696.
- **Places:** g0507:867 @664, :960 @739, :1040 @803, :1123 @870, :1190 @921 (22 to 9 ahead, five attacks in a row lose the whole board);
  g0474:535 @405 (Gecko into Ghalta); g0376:827 @640 (Verdant Kraken, a free 3/3 each upkeep, into five blockers); g0181:899 @696.
- **Better:** stay home, or send only what survives; the blockers were face up.
- **Cause:** often the fixed rule. Its attack stands unless the search's reads more than 0.10 higher (`mcts.rs`, `menu_anchor`). It
  overruled the search in 11 of 12 bad attacks I picked by hand, but in only 8 of 18 taken from the count above, near its usual rate (38 %
  of FRA attack decisions in the x6 census). Most gaps are small, but where estimates are low 0.10 can't be cleared: 0.090 against 0.022
  at g0474 @405, 0.103 against 0.031 at g0507 @921.
- **Fix:** gate the margin again on today's FRA nets, fixed and relative. In the x6 queue 0.05 beat 0.10 with 54.7 / 53.3 % on FRA, and 0
  with 53.3 / 53.6 %; both failed only the blunder clause (66.0 and 63.9 of 75, base 69.0). `ML_NOTES.md` still lists that test as running.
  Older nets and pilot, so a lead, not a result.
- **Confidence:** the overruling is checked in the real position; that it costs these games is my reading.

## 2. With a big board, the good attack isn't among the eight options searched

- **What:** the policy net picks the eight. With five or more creatures they are mostly "nobody" and one or two attackers, so the leader
  sits still while the opponent catches up.
- **How often:** 641 attack decisions had five or more able attackers; 332 sent two or fewer. I asked 20 stay-home or small attacks again
  with 64 options and six times the search: 4 changed to a clearly better one, all in two games (3 of 10 picked from leads, 1 of 10 random).
- **Places:** g0376:906 @703 (24 to 13; five attack, 0.93 against 0.84 for nobody), g0376:974 @757 (all seven, 0.96 against 0.91),
  g0568:748 @575 (three attack, two at Garruk, 0.64 against 0.47; Garruk was left alone to the end), g0568:900 @695 (two Beasts, 0.75
  against 0.58).
- **Fix:** keep a slot for "everything attacks" and one for the best attack on a planeswalker. Simply searching 12 at the same budget lost
  1.0 before (`ML_NOTES.md`).
- **Confidence:** checked in the real position, one run each.

## 3. When nearly lost, the bot stops casting

- **What:** with `-wd2`, losing next turn scores 0.020, above a survival estimated lower, so passing beats casting a blocker.
- **How often:** in 160 of 600 games the loser ended its last turn with a payable creature or token maker in hand. In 32 the final attack,
  as made, would not have killed through the extra blockers.
- **Places:** g0030:501 @383 (17 life; keeps Hexhaven Battalion and a land, dies next turn), g0505:787 @603 (one blocker short), g0058:767
  @587, g0474:607 @462.
- **Fix:** `-wl` (built, off). With it the bot plays the land in g0030 and casts in g0505; g0058 and g0474 still pass. `-wl-hm1` read 50.5
  to 51.8 on FRA and awaits a decision (`ML_NOTES.md`, x37b to x38).
- **Confidence:** checked in all four positions; the 32 are arithmetic on the log. Small: most of these games were lost anyway.

## Ruled out or clean

- **Staying home when ahead** is usually right: 7 of the 10 lead positions kept "nobody" with 64 options (g0572 @324, g0193 @570).
- **Missed kills:** 1 in 214 turns where a seat 8+ life ahead had lethal through every blocker (g0373:994, won anyway).
- **Empty library:** ended 2 of 600 games (g0003, g0305).
- **Verdant Kraken** died in 15 of its 28 attacks, but 11 of those seats won.
- **Fliers** dealt 60 % or more of the damage after the peak in 16 of the 40 biggest thrown leads. One clear misplay: g0443:922 @715 casts
  Sureshot Sower as a 3/1 instead of discarding it to kill the flier.

Read start to end: 10 games (g0181, g0291, g0376, g0388, g0414, g0416, g0488, g0507, g0568, g0572). From the lead to the end: 20 more.
