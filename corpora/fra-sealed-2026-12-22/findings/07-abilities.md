# 07: Planeswalkers and activated abilities

"Asked again" means `--at N --ask` with the build that made the records. "Wide" adds `-a64` and 1,536 to 2,048 iterations.

## 1. Copies of one loyalty ability fill the search's eight arms

- **What:** each loyalty ability is offered once per meaningless X (up to 9 times), so the search often compares one move with itself.
- **How often:** 2,144 of 3,204 loyalty activations (67 %) carry an X; no walker I read has an X ability. In 32 random windows
  with a Jace at 3+ loyalty, the arms held a median of 3 distinct moves.
- **Cost:** large for Garruk, Veiled Butcher: 85 of 86 activations (20 games) were the +2, one the −2, none the −3. Asked wide at 14
  random ones, another move scored at least 0.06 higher in 7. Small for Jace: in 23 random windows
  the played ability was at most 0.026 below the wide search's best.
- **Places:** g0060:774 @601 (all eight arms the same +2; wide: −2 0.77, played 0.44), g0262:408 @303 (a cast 0.65, played 0.45),
  g0568:844 @650 (−2 0.95, played 0.76), g0262:328 @241 (−2 0.83, played 0.65), g0366:381 @281 (a better +2 target)
- **Better:** Garruk's −2 with a spare creature, or a cast first; the seat sees all of it.
- **Searched.** `decision_menu.rs:base_moves` ignores `x_cost`. Fix: offer the X copies only when `loyalty[idx].x_cost` is set.
- **Confidence:** checked in the code and the positions. The effect on win rate is not measured.

## 2. Jace left unused with Way of the Paradox in play

- **What:** the seat passes both main phases with a free loyalty ability available, though each use would also gain 1 life.
- **How often:** in 126 random games, a Jace at 3+ loyalty went unused on 40 of 84 turns with Paradox, against 17 of 272 without.
  Three games hold 26 of the 40. Paradox was cast in 58 of the 600.
- **Places:** g0078:1006 @769 and nine more of its turns between T18 and T44, g0029:783 @605 (empty hand, loyalty 7),
  g0199:914 @706 (empty hand), g0305:505 @378
- **Better:** −3 to draw, or −1 to surveil. Waiting has a cost: of 81 Jaces left idle at 2+ loyalty, 18 had lost loyalty or were
  gone a turn later.
- **Searched, steered by the policy net.** With Paradox its score for the ability was 2.9 to 8.4 below passing in 16 of 16
  windows; without, within 0.3 or above passing in 14 of 14. The rollouts call it a tie (mostly within 0.04), so the policy decides.
  My guess at the cause: Paradox grants a land drop, and `encode.rs` gives the net "land drops remaining", so the result may look
  like a turn with its land unplayed. Fix to try: when the search passes the second main phase with an unused walker, play
  `bot.rs:pick_loyalty_ability`'s choice.
- **Confidence:** pattern checked, cause not. By the search's own values each miss is cheap.

## 3. Until-end-of-turn pumps bought for nothing

- **What:** the seat pays for a pump or flying after combat, or before combat on a creature that then stays home.
- **How often:** 147 of 427 own-turn activations (88 after combat, 59 before), about 450 mana. Mostly Undulating Witness, Afterthought
  Sentry and Shatterwing Pegasus. Usually the mana was spare; in 18, it left a castable card uncastable.
- **Places:** g0016:529 @394 (life 7, Fateshaper Aspirant never cast), g0253:428 @323, g0387:559 @419, g0188:713 @542
- **Better:** cast the card, or keep the mana.
- **Searched.** `ML_NOTES.md` records this fixed in the rule bot's sink, but the search's list offers it again. Fix: reject these
  after combat in `bot.rs:candidate_filter_rejects`.
- **Confidence:** counted from the log. Asked again at the first two, the search ranked the pump below a cast.

## Checked and found clean

- Graveyard abilities (Blessed Ghoul, Campus Crier, Theoretical Necromancer, Gallia, Cryotheory Adept): 98 games, 137 turns used, none
  left idle with the mana open through the opponent's turn. Marwyn sat idle only without a land to return.
- Abilities granted by Ways of the Healer, Wildspeaker and Deathbringer are used. Killing Jace beside Sanctum Lurker is
  correct: walkers survive there at 0.
- Opposing walkers were attacked on 195 of 451 turns with a creature available; the rest I didn't judge.
- Not checked: Equip, Eardrum Rattler (rarely used).

Read in full: 10 games (g0060, g0062, g0078, g0239, g0366, g0375, g0505, g0527, g0568, g0593).

Outside this topic: castable creatures held while dying, g0505:803 @612, g0078:1588 @1217, g0375:672 @511. In the first two every move
scored about 0.02, so noise picked the pass.
