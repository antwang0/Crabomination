# 10: rules

All five are engine bugs, and all are still in the branch tip `b88d29be3` (read in the code, not run).

## 1. Predictive Preparations, flashed back, puts both counters on one creature

- **What:** "each of one or two target creatures" accepts the same creature twice.
- **How often:** 65 of 83 two-target flashback casts (62 games). Hand casts: 0 of 103.
- **Places:** g0471:393 @295 (Shatterwing Pegasus 3/4 to 5/6), g0015:641 @487, g0023:268 @195, g0066:548 @416.
- **Rule:** CR 115.3, 601.2c.
- **Cause:** only the hand cast checks `distinct_target_range` (`game/actions.rs`, `DuplicateTarget`). `cast_flashback` goes through
  `half_targets_violate`, which never compares targets; other casts from outside the hand share that gate. The bot's list
  (`server/decision_menu.rs`, target combinations) offers the double and relies on the engine to refuse it.
- **Fix:** check in `half_targets_violate`; skip doubles in the list.
- **Confidence:** all 65 checked in the real position; bot side from the code.

## 2. Stun counters never come off while any Infinite Coursework is in play

- **What:** a creature stunned for one untap step (Cryotheory Adept, Hapatra) stays locked, though the Aura is on another creature.
- **How often:** 12 games, 50 untap steps. Without the Aura the counter came off normally 45 times.
- **Places:** g0068:640 @491, g0443:803 @616 (Titanbones locked for 8 steps, growing to 28/27), g0140:877 @672, g0479:779 @603.
- **Rule:** CR 122.1d: the counter is removed instead of untapping.
- **Cause:** `game/stack.rs:do_untap` skips every permanent for which `untap_prevented_by_static` is true, which
  includes any stun counter or "doesn't untap next time" flag, so the code that removes them isn't reached.
- **Fix:** ask only about the static there; the client's badge keeps the wider question.
- **Confidence:** checked in the real position. In g0068 it came off once the Aura left.

## 3. Ghalta the Immovable ignores power and toughness changes

- **What:** "toughness greater than its power" is read from printed numbers plus counters.
- **How often:** Ghalta was in play in 71 games. Wrong damage from 6 creatures (2 games); wrong but harmless in 5 more games.
- **Places:** **g0546:699 @534**: a Dragon made 1/4 by Garruk deals 1, not 4. The opponent survives at 2 and wins next turn. g0546:653 @498: the same Dragon fails to kill a 1/4. g0428:498 @380: four attackers with −5/−0
  deal 0 instead of 2, 2, 3 and 1.
- **Cause:** `game/layers.rs:requirement_matches_card_typed`, arm `ToughnessGreaterThanPower`.
- **Fix:** compare computed values in `game/combat.rs:combat_damage_value`.
- **Confidence:** checked in the real position.

## 4. Life-gain triggers vanish when a combat asks two questions

- **What:** if a combat asks for a damage order and a dies trigger then asks for a target, "whenever you gain life" doesn't trigger.
- **How often:** 4 of 4 (4 games). With only one of the two questions the triggers came.
- **Places:** g0127:650 @496 (Lyra's own counter missing), g0277:663 @508 (Bloombrute's card),
  g0083:704 @544, g0305:2089 @1632 (Bloombrute's draw from an empty library, which would have lost the game).
- **Cause:** `game/mod.rs`, `ResumeContext::CombatDamage` arm: if `resolve_combat` leaves a decision pending, the combat's events are
  dropped instead of dispatched. Dies and combat-damage triggers take another path and survive.
- **Fix:** dispatch them once the target is chosen.
- **Confidence:** g0127, g0083 and g0277 checked in the real position; g0305 from the log.

## 5. Spells before attackers or blockers are declared

- **What:** a player acts first in the declare step, then declares with the spell still on the stack.
- **How often:** 78 of 12,940 attack and 60 of 6,603 block declarations.
- **Places:** g0197:400 @302, g0319:604 @457, g0441:958 @743, g0012:469 @354, g0008:621 @478.
- **Rule:** CR 508.1, 509.1: declaring comes before anyone has priority.
- **Cause:** `game/stack.rs:defender_declares_first` and `advance_step` give priority first and count a pass as the declaration.
  `TODO.md` has it as half fixed. Mostly harmless: the play was usually legal a step earlier.
- **Fix:** refuse that seat's other actions until it has declared.
- **Confidence:** log, cause read in the code.

## Clean

By script, every mismatch looked at: other life-gain triggers (292), enters triggers (7,746 casts), dies triggers (279 combats),
about 7,700 combat damage results, mana paid (3,457 steps, taxes and reductions included), Infinite Coursework's 114 hosts, Tetsuko's
unblockable attackers (191), land drops, sorcery timing, hand size, legends. Sampled: loyalty changes (124).

Read in full: 11 games (g0061, g0083, g0163, g0213, g0288, g0367, g0428, g0471, g0490, g0512, g0546).
