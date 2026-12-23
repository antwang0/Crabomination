# 05: removal and other targets

Removal is aimed well; the mistakes are mostly helpful effects given to the opponent. "Asked again" means `--at N --ask` with the
build that made the records.

## 1. Ferocity of the Hunt goes on the opponent's creature

- **What:** the seat gives an opposing creature +1/+0, deathtouch and a return to play when it dies.
- **How often:** 13 of 60 casts, 13 games. In 10 the caster had no creature; in 3 it had its own.
- **Places:** g0200:142 @99 (Void Extrapolator then attacks six times), g0092:113 @79, g0268:114 @78, g0580:787 @598 (own Budding
  Insurgent in play), g0100:783 @601 (five own creatures; the target is Kwia Vigorbloom).
- **Better:** keep it for an own creature. Nothing on these boards rewards targeting the opponent.
- **Searched.** The values are close (g0092: 0.262, holding 0.228), so noise can pick it. `bot.rs:rf_polarity_misaimed` should veto it
  but only knows harmful Auras on our own creature. Fix: also reject `is_beneficial_aura` on an opposing creature.
- **Confidence:** all 13 checked in the real position. Asked again at 10, the client aimed at an opposing creature 7 times.

## 2. After combat, counters and flying go to the opponent's creature

- **What:** Predictive Preparations' optional second counter, and Tomik, Orzhov Lawmage's tap for flying.
- **How often:** Preparations: 6 of 53 two-target casts after combat, 0 of 264 before. Tomik: 4 of 5 activations after combat, 0 of 8
  earlier.
- **Places:** g0015:638 @484 (at 2 life, with a second own Cadet there), g0346:775 @596 (second own creature too), g0111:452 @336,
  g0389:633 @477 (Tomik taps, at 1 life, for Unflinching Hortimancer), g0115:702 @533.
- **Better:** no second target, or an own one; leave Tomik untapped to block.
- **Searched.** In the same veto, the checks on later targets and on until-end-of-turn gifts stop at combat damage. Fix: use the
  first target's `lasting` test for later targets, and reject such gifts after combat too. The empty-second-target fix
  under way may shrink the Preparations half.
- **Confidence:** g0015, g0346 and g0111 checked in the real position, the rest from the log. Asked again, Tomik repeated 2 of 2,
  Preparations 0 of 2.

## 3. A second answer for a creature already under Infinite Coursework

- **What:** the seat stuns, destroys or enchants a creature its own Aura already holds tapped and without abilities.
- **How often:** 7 of 63 such plays made while one was in play; in 6 another target was there.
- **Places:** g0396:1089 @831 and 1105 @843 (two Cryotheory Adepts, eight mana, on one locked Beast; the free Blossom-Blessed Angel
  attacked next turn), g0021:431 @324, g0544:614 @466, g0278:645 @495 (Surgical Precision on Verdant Kraken).
- **Better:** the free creature, or keep the card.
- **Against it:** the stun counts if the Aura is destroyed, as a turn later in g0068:769 @589.
- **Searched.** g0278 reads 0.770 against 0.774 for the free creature: a small cost. Fix to try: drop a stun on a creature
  that already can't untap.
- **Confidence:** all 7 checked in the real position. Asked again at 6, the client repeated 2.

## Also in other reports

- Both Preparations counters on one creature (10, finding 1): I found the same 65 casts.
- Pumps before blocks (06, finding 2): 11 of 15 Tethermage's Advantages there went on a creature that didn't block. In three it was
  for reach against a flier, which comes too late (g0205:313 @234, g0315:689 @520, g0572:479 @362).

## Clean

- **Removal on a minor creature:** of 555 casts with a choice, 78 took a smaller creature by a size score. I read all 78 boards;
  nearly all have a reason (unpayable ward, clearing a blocker, the bigger one already answered). Doubtful: g0453:536 @406 (Living
  Library on Blessed Ghoul, not Massacre Girl 6/6), g0094:341 @254, g0137:662 @505, g0372:172 @124. The client repeated all four,
  having tried the bigger target; two were near ties.
- **Damage too small:** 4 of about 200 burn spells; 9 of 69 bites and fights, some finished in combat.
- **Hostile spells on an own creature:** none in about 1,000.
- **Budding Insurgent:** 41 targets, none clearly wrong.
- Not checked: Garruk's −4/−1 targets, equipment.

Read in full, as condensed logs: 14 games (g0012, g0026, g0200, g0205, g0284, g0363, g0396, g0409, g0484,
g0509, g0510, g0538, g0574, g0577), 12 picked at random.
