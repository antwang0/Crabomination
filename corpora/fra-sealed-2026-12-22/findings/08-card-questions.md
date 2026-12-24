# 08: the questions cards ask

Search picks plays; fixed rules in `server/bot.rs` answer the questions below.

## 1. Graveyard returns take the cheapest card

- **What:** asked which card to return, the bot gives the lowest mana value.
- **How often:** 39 asks offered different mana values; 38 took the cheapest (33 games; 2+ mana below the best in 21). Generous
  Revival 19, Fateshaper Aspirant 9, Rewrite Regrets 4, Restore with Empathy 4, Liliana the Repentant 2.
- **Places:** g0262:491 @368 (four mana for Unflinching Hortimancer 2/1, not Blossom-Blessed Angel); g0414:598 @457 (Emergency
  Phytomedic 1/1 over Fateshaper Aspirant 3/4); g0115:653 @495 (Rank Rat over Rampart Hunter); g0305:1673 @1296 (Titanbones over Kwia
  Vigorbloom 6/6, six Lotuses in play); g0412:726 @554 (Forest over Hungering Puppetbeast).
- **Better:** the best card that can be used soon; everything is face up.
- **Rule:** the engine labels these picks `PickValue::Cost` (off-board target ask in `game/actions.rs`, trigger targets in
  `game/mod.rs`), and `decide_choose_cards` gives up the cheapest on `Cost`. A cast that names its target chooses sensibly;
  `decision_menu.rs` keeps an untargeted copy beside the aimed ones, probably why the ask comes up. Fix: label returns to our side
  `Gain`, rank by card rating (`best_own_graveyard_return` exists), drop the untargeted copy. `own_graveyard_picks` needs `Gain`, so
  it doesn't help. `ENGINE_BACKLOG.md` lists the label as open.
- **Ruled out:** g0261:245, a cheap card on four lands, is defensible.
- **Confidence:** all five checked in the real position.

## 2. Surveil bins the land the hand is waiting for

- **What:** a land goes to the graveyard once lands in play plus hand reach five, whatever the hand costs.
- **How often:** with five or six such lands and a spell costing exactly one more, 87 of 88 were binned (64 games, Ghaltas not
  counted). Without a landcycler in hand: 33 (24 games). Of those, 11 reached that land count next turn, 11 took two to five turns,
  11 never did.
- **Places:** g0140:598 @454, 770 @588, 845 @647 (five lands, Ruric Thar and Krakens in hand; the sixth came on T28); g0259:217 @160
  and 316 @237 (two Mind Meanderers); g0079:391 @297.
- **Better:** keep it when the hand holds a spell it would cast.
- **Rule:** `decide_scry`, the fixed `sources < 5`. Discards already use `hand_land_target`; use it here.
- **Weaker sibling:** on two or three lands, none in hand, two or more uncastable spells, a spell on top was kept 47 of 55 times
  (g0401:310 @231; log only).
- **Caveat:** these seats won 53 of the 87, so the gain may be small.
- **Confidence:** the places checked in the real position.

## 3. Sacrifices: tokens count as worthless, and the "yes" isn't priced

- **How often:** Winter, Tormented Loner: 23 yes of 31, 4 poor trades. A token went all 8 times one was on offer, 3 clearly wrong.
- **Places:** g0126:591 @453 (opponent at 3 life, no fliers, no hand: gives a 4/6 flier for a Cadet); g0332:647 @495 (at 2 life, its
  only other creature, a 4/4, for one of three Cadets); g0486:671 @516 (a 4/4 Beast to make a 4/4 Beast, Blessed Ghoul on offer);
  g0414:845 @650 (Cadet 3/3 over Blessed Ghoul, which can return itself).
- **Rule:** `sacrifice_keep_value` returns -1 for every token; `decide_optional_trigger` (`SacrificeForPayoff`) doesn't compare loss
  with gain. Fix: value tokens by body, and settle the "yes" by outcome.
- **Confidence:** checked in the real position.

## 4. Hungering Puppetbeast never picks haste

- **How often:** 0 of 21. Eight came before combat on the turn it was cast; about six were good attacks for a 6/6.
- **Places:** g0106:301 @226, g0412:513 @391 (hexproof, opponent tapped out); g0470:487 @368; g0501:313 @235; g0530:515 @396 (trample
  on a creature that can't attack).
- **Ruled out:** g0502:268, g0303:381: a double block kills it.
- **Rule:** `decide_mode_by_outcome` scores the settled board; `keyword_value` has no haste term.
- **Confidence:** checked in the real position.

## 5. Tether Technician discards real cards for small targets

23 yes of 27, about seven doubtful: g0481:729 (Ruric Thar for a 1/1), g0129:688, g0312:442. Log only.

## Clean

Trigger order (nearly all identical triggers), Kindred Judgment types, legend rule, Predictive Preparations declines, ward payments,
Divining Duelist, Variable Chaser, Guiding Hydra's counters, Curse-Marred Demon, most discards. Not judged: X sizes, Craftwork
Crusher.

Read in full: 11 games.
