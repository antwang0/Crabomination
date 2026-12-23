# 06: Instant speed

"Asked again" means `--at N --ask` with the build that made the records.

## 1. Pumps cast before attacking

- **What:** the seat casts Tethermage's Advantage (+2/+2) in its first main phase, then attacks into a warned defender.
- **How often:** 62 casts in 59 games: 9 changed a fight, 6 more won that turn, 47 bought 2 damage or nothing. Cast after blocks
  on the seat's own turn, 53 of 57 changed the fight. Charge the Sanctum: 72 of 91 casts are also this early.
- **Places:** g0147:146 @105 and g0072:194 @141 (into an untapped 1/1 deathtouch), g0588:511 @393, g0277:570 @435, g0505:677 @517
- **Better:** attack, then cast after blocks; the possible blockers are visible.
- **Searched.** `bot.rs:cast_candidates` keeps pumps out of the main phase, but the search's move list offers them. Fix: the same
  exclusion there, except for lethal or evasion (Academic Ascent's flying belongs before blocks).
- **Confidence:** checked. Asked again at the last four and g0394:388, the client repeated 8 of 10; the rule bot never
  pumped. g0147 passed on its one try.

## 2. A spell cast before blocks, still on the stack when blocks are declared

- **How often:** 60 of 6,603 block declarations, 56 games. 27 were pumps on an own creature; 18 of those creatures never fought.
- **Places:** g0012:469 @354, g0077:245 @182, g0271:216 @158, g0205:313 @234, g0088:550 @419
- **Better:** block, then cast. CR 509.1 gives nobody priority before blocks.
- **Searched, with the anchor.** In the 27 pump cases the search preferred the cast 15 times; 11 times the anchor (the rule bot on
  the material score) overruled it. Likely causes: `bot.rs:run_combat_window` scores with until-end-of-turn pumps still on, and
  `stack.rs:pass_priority` turns the defender's pass into "no blocks" even with a spell on the stack, so simulations lose the
  block. Fix: offer only declarations there, and expire end-of-turn effects before scoring, as `pick_combat_ability_scored` does.
- **Confidence:** checked. The client repeated all five; the rule bot casts at all five on the material score and at none on the
  net. Each cause's share is not measured.

## 3. Flash creatures cast in the own main phase

- **How often:** 28 of 33 casts. Five Divining Duelists tapped a creature before combat, a fair reason; 23 gained nothing visible.
- **Places:** g0332:319 @241 (Edgar, also losing his end-step counters), g0144:1021 @797, g0035:439 @328,
  g0293:769 @586, g0083:436 @324
- **Better:** the opponent's turn, as a blocker or at the end step.
- **Searched.** The hold (`bot.rs:waits_for_their_turn`) is only in the rule bot's `main_phase_action_with`. Fix: apply it to the
  search's list, for flash creatures only; the blunt `hold_instants` was rejected (`ML_NOTES.md`).
- **Confidence:** checked, mixed. The client repeated g0035, g0083 and g0548 6 of 6; g0144 and g0332 passed on one try each.

## 4. Charge the Sanctum's first strike not counted

- **How often:** 10 missed of 20 windows after blocks where only Charge helped. Our creature traded; first strike would save it.
- **Places:** g0024:406 @307, g0317:268 @199, g0328:277 @205, g0338:409 @306, g0243:595 @458
- **Better:** cast mode 1 on the trading creature.
- **Rule.** `bot.rs:pick_combat_trick` reads the mode as +2/+0, dropping first strike and the +1/+1 counter, so a creature that
  already kills its opponent never counts as saved. Fix: count both.
- **Confidence:** clear in the code; g0024 checked (passes with five lands open), the rest from the log.

## 5. Academic Ascent on the opponent's attacker at end of combat

- **How often:** 11 casts in 29 windows, 10 with no creature of its own. It buys only a 2-loyalty Jace.
- **Places:** g0019:227 @167, g0043:158 @112, g0182:227 @167, g0221:144 @100, g0483:150 @106
- **Better:** usually keep it for an own creature.
- **Rule.** `bot.rs:pick_defensive_removal_any` is still asked at end of combat. Fix: stop after damage.
- **Confidence:** g0019 checked; that it's wrong is a guess, since the Jace usually gave 1 to 3 activations.

## Clean

- Defender's pumps after attacks: 123 of 134 changed the fight or made the block possible.
- Tricks after blocks: used in 137 of 154 chances; 10 of the 17 misses are finding 4.
- Counterspells: 4 countered in 12 chances, too few to judge. Refute Destiny and Memory Trap aren't any.
- Not settled: Terminal Criticism (cast 2, held 16) and Your Fate Ends Here (cast 7, held 14) at the opponent's end step; legal
  targets not checked.

Read in full: 10 games (g0012, g0024, g0147, g0253, g0293, g0332, g0354, g0394, g0443, g0588), and g0077 but for a few lines.
