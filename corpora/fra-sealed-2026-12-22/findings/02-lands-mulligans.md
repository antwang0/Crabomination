# 02: lands and mulligans

"Asked" means the recorded bot was asked again in the replayed position. Its answers vary between runs.

## 1. A land stays in hand because playing it scores no better than passing

- **How often:** 226 of 8,746 own turns with a land to play (2.6 %): 43 with three or fewer lands out, 55 with four or five, 128 with
  six or more (mostly harmless). 37 left the seat exactly one mana short of a hand card, that turn or later.
- **Places:** g0292:137 @94 (one land out, two Swamps in hand), g0570:32 @17 (turn 1), g0004:221 @158 (three lands, two Plains in
  hand), g0396:230 @167, g0245:314 @230 (four lands, three Islands and Kindred Judgment in hand)
- **Better:** play the land, then pass.
- **Searched** (`mcts.rs:menu_window`). Asked at all 98 misses with five or fewer lands; two causes:
  - *Ties.* In 71, land and pass were the only moves, and pass led by 0.015 on average. 26 of the 98 played the land this time.
  - *The land scores too low.* In 21, passing led by more than 0.05. In 17 of those the seat still had a choice after the land: the
    land had read 0.12 below passing, yet once it was played, passing read the same as before. Probable reason: the simulated turns
    spend the extra mana badly, and there is no "land, then hold" option.
- **Fix:** when the search passes in the second main phase, play what `bot.rs:pick_land_to_play` returns; it already declines the
  deliberate holds. Expect little: `mcts_land_first`, on the older search, was even (49.5 ±2.2, `ML_NOTES.md`).
- **Confidence:** checked in the real position; the cost in wins is not measured.

## 2. The wrong land, leaving a spell uncastable

- **How often:** in 118 of 3,132 choices between different lands, another land allowed more mana to be spent over this turn and the
  next (my own mana model). `pick_land_to_play`'s rule, as I re-implemented it, was right in 94 of them, but wrong in 42 places where
  the search was right.
- **Places:** g0136:71 @46 (second Plains over Island; Surveillance Phantasm waits a turn), g0400:71 @46 (tapped Commons over Swamp),
  g0047:74 @49, g0501:156 @110, g0248:186 @136
- **Searched.** Of the 94, asked again, 66 repeated the land and 21 took the better one; the average gap was 0.03. In g0136 and g0400,
  playing the better land and then holding scored the same as the land chosen, so finding 1's second cause probably applies.
- **Fix:** let `pick_land_to_play` settle land choices that score close together. Gate it.
- **Confidence:** g0136 and g0400 checked and repeatable; the last three flip between runs. Small: many cases only delay a pump.

## 3. Auto-tap takes the last land of a colour a cheap card needs

- **How often:** 29 payments in 26 games stranded a card that another payment left castable. On turns with one spell: 27 of 139 chances.
- **Places:** g0262:224 @162 (Pegasus paid with both Forests and a Plains, so Flourishing Grapple is stuck; both Plains and a Forest
  would do), g0091:291 @215, g0200:376 @280, g0093:130 @91, g0329:306 @226
- **Rule:** `actions.rs:auto_tap_for_cost_inner`. `RF_AUTOTAP` spares the last source of any colour the hand needs, but also counts
  cards too expensive to cast with what is left. The last Plains, "needed" by a six-drop, ties with the last Forest, and board order
  decides: 16 of the 29. Eight more stranded a card with only hybrid costs, which the rule skips on purpose.
- **Fix:** count only cards castable with the lands left over, hybrids included.
- **Confidence:** lands checked before and after each payment; cause read from the code. Small: 13 of the 29 cards are
  Tethermage's Advantage.

## 4. With five lands, a mulligan sometimes bottoms a spell instead of a land

6 of 16 first mulligans (g0070, g0128, g0168, g0245, g0437, g0568), by rule (`bot.rs:shed_order`). The known fix, `RF_BOTTOM`, failed its
gate (49.2); only the narrower "never bottom a spell with five lands" is untried. Log only; all six lost, which proves nothing.

## Clean

- **Hands kept:** seven-card keeps won 52, 57, 52 and 44 % with two to five lands, six-card hands 36 %. I read the 20 first hands of
  two to four lands that were thrown back and saw no clear error.
- **Unsettled:** 16 keeps with three or four lands matching under half the spells' colours won 4. Too few to judge.

Read start to end, as condensed logs: 12 games (g0004, g0035, g0103, g0195, g0245, g0255, g0288, g0292, g0396, g0447, g0509, g0589).

Outside the topic (1): castable cards sat in hand for many turns: Blossom-Blessed Angel in g0396, turns 11 to 27; Ajani Resolute in
g0195, about turns 10 to 20.
