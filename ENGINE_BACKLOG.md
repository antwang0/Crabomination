# Engine backlog

What each run landed, newest handoffs first in `TODO.md`. Compacted 2026-12-27 from 2.3 MB: sections dated since
2026-12-20 are verbatim; of the older ones only the rows still marked open (⏳ 🟡 💡 Open) or a warning (⚠) are kept, under
their old headings in "Open rows from before". Everything else is `git show 6736ea3b:ENGINE_BACKLOG.md` (a code comment
that names an older section means that file). ⚠ An old open row is a lead, not a fact: of 170 like it in INCOMPLETE_CARDS
all but four had been fixed since. Read the code first.

## WORKED 2026-12-25 (`modern_decks` two-hundred-twenty-fourth, `01WRuXc3kW`) — the 2026-12-22 whole-codebase audit, and five bug classes beside it

The audit's 174 findings and 12 side observations, found at `0f992ed`, read in full at
`git show 4aaa1b7:ENGINE_BACKLOG.md`. Every row was worked. About 55 had been fixed by the sessions between
without being ticked; ⚠ check a row against the code before writing its fix. Rules tests:
`core_rules/audit_findings.rs`.

**Classes found beside it, each closed at every site:**

- **"Prepared" read as a counter** (~16 readers): modified, The Ozolith, doubling, copying, remove-a-counter
  costs, Solemnity. Read `CardInstance::counter_kinds`, never `counters.iter()`.
- **An untap past the stun counter** (5 sites, costs included; CR 122.1d): `untap_permanent` is the one door.
- **`*` power read as 0 off the battlefield** (CR 604.3, 9 sites): `pt_here`; base power is `base_pt_of`.
- **Life offered to a player who can't lose any** (CR 119.8, 16 sites): `can_pay_life`, or
  `cost_life_payable` for a cost of a spell or ability. Neither takes the life total any more.
- **Exchanges half-made** (CR 119.7-8, 701.12): `effects/life_exchange.rs`; hand / graveyard / library swaps
  meet Rest in Peace and the command zone.
- Also: life changes open-coded beside `adjust_life_emit` (16 sites; two lost the event), "until your next
  turn" ability grants that lasted for ever, attack taxes that overwrote each other.

**Still open:**

- *Too many targets on a cast* are dropped, not refused: a test relies on it.
- *The deck table stays in the engine crate* (~40 % of its lines): a crate split of its own.
- "Discard any number" offers a person the whole hand and a decline; `Decision::Discard` still has no minimum,
  so a client can't say "between 0 and N".
- A land tapped before a spell's *first* payment bounce can still take its place (client).
- A click on the next prompt's modal right after answering one is not guarded: decisions carry no number.
- The client reads priority as its own seat's, so a person controlling another player's turn (CR 724) can answer
  that player's prompts but isn't offered their priority.
- The greedy blocker's fix (power, not toughness) was bisected, not laddered.
- The browser build and the running client were not looked at (no display here).

**The audit did not cover:** most of `run_effect_body`'s arms, `effects/targeting.rs` after 1600,
`effects/events.rs` after 1800, the layer gather and its dependency order, most trigger resolution in `stack.rs`,
`server/evasion.rs`, most of `server/blunder.rs`, the SIMD kernels.

## LANDED 2026-12-22 (Commander run, `modern_decks` hundred-eighty-seventh, `01WRuXc5WE` routine) — the hold-back's commander damage, the oracle cache

- ✅ **Bot / pods, CR 903.10a — `commander_guard::hold_back_for_commanders`**, a stage after the declaration is
  settled. Threat = dealt + next hit >= 21, the hit counting printed / granted double strike, the commander's own
  "+N/+0 when it attacks", and an Attacks trigger on its side that grants double strike (Reyav). Greedy: each threat
  takes a distinct blocker (two for menace), the smallest attacker first; forced and vigilant attackers untouched.
  The chump-block set gated on `commander_damage.is_empty()`, so a 21-power commander's *first* hit went unblocked.
- 🔎 **A/B on the same seed, hold-back on / off (32801, 2..8 x 1,500):** draws 11 / 11 and turns a game within 0.2 at
  every seat count, board caps 3 / 2. It is a rules fix, not a measured win; the seed's Descent-into-Avernus count
  (11 of 10,500) is the seed's.
- ✅ **Tool — `build_oracle_cache.py`** (see TODO 3μ). Errata read: docs/CARD_BACKLOG.md "The 2026-12-21 oracle refresh".
- **Undecided read legal:** Descent into Avernus x11, Divine Intervention (32802 3s g361), deck 4337 board caps
  (32801 3s g27, 5s g174), Endless Ranks of the Dead's mandatory mint (32801 6s g1259). Fuzzed: 32803 7s
  g132 (Descent), 8s g196 (Zellix, Sanity Flayer's mint loop, called by the no-progress watch; not traced further).
- Sweeps (release): 32800 (2..8 x 60), 32801 (2..8 x 1,500), 32802 (`CRAB_POD_CONCEDE=20`, 3..8 x 400), 32803
  (`CRAB_POD_FUZZ=100`, 3..8 x 400): 15,720 games, **0 panics**, 17 undecided.

## LANDED 2026-12-22 (Commander run, `modern_decks` hundred-ninety-ninth, `01WRuXc64S` routine) — each card is its own oracle: metamorphic sweeps over the catalog

Claimed: pod seeds 33160-33199.

- 💡 **`crabomination/examples/meta_sweep.rs`** runs every card in the catalog through a dozen events (its own turn and the next seat's) twice,
  in two ways that must come out the same, and prints what differs. No oracle text is needed, a debug build takes one to five minutes a relation,
  and a row is a lead to read against the card. Relations: `lki` (the source left in response), `subject` (what entered did), `fizzle` (every target
  left), `stolen` (seat 1 owns the source), `clone` (a creature that became a copy), `twin` (a spell copied against cast twice), `left` (four seats, one
  conceded, against three), `rot` (another chair).
- ✅ **Engine, CR 508.5 — an attacker that left keeps its defending player** (`game/departed_attacks.rs`). "Defending player loses 2 life" hit the
  weakest opponent once the attacker was killed in response; "tapped and attacking" tokens and myriad copies never came (CR 508.4, 702.116a).
  `attack_or_last_known(id)` is the read. **⚠ A new arm asks it, never `self.attacking.iter().find(..)`,** and gates on `combat_has_attackers()`.
- ✅ **Engine, CR 608.2h — what entered and left in response is read as it left.** Warstorm Surge, Terror of the Peaks, Pandemonium and some twenty
  others read the *printed* power, without counters or anthems. `note_stacked_source_lki` keeps a waiting trigger's subject, and a
  `WithTriggerBatch`'s members, too. A Clone gone in response is copied as what it was (`departed_as_something_else`).
- ✅ **Engine, CR 113.7a — a choice made as the ability resolves is kept though its source is gone** (`source_choices` / `source_choices_mut`): Rith,
  Treva, Dromar, Alrund, Echo Chamber chose a color, type or creature and read back nothing. ⚠ `battlefield_find_mut(source)` before a `chosen_…` write drops it.
- ✅ **Engine, CR 701.44a / 701.44c — explore offers the graveyard** ("may put the revealed card into their graveyard" was never asked, 43 card files) and
  happens for a permanent that left first. A pod's bot bins what it can't cast soon while short of lands; a duel's bots keep the card.
- ✅ **Engine, CR 701.48a — learn in a Commander game is "you may discard a card. If you do, draw a card"**, not a free card.
- ✅ **Engine, CR 608.2b — every target illegal, nothing happens:** slots past the eighth were unchecked (`bf_slots` / `cast_bf_slots` are `u32` now) and a
  target inside a `RepeatWhileMay` was invisible to the slot walkers (Delina copied an exiled creature).
- ✅ **Engine, rulings — "an opponent lost life / was dealt damage / drew this turn" counts one who has left the game** (`seats_over_turn`: spectacle,
  Spinerock Knoll, Sygg, Notorious Throng, Thought Sponge); "for each opponent who …" doesn't (Gnoll War Band).
- ✅ **Engine, CR 508.4 — what enters attacking never "attacked":** `put_into_combat_attacking` marked it `attacked_this_turn`, so Relentless Assault
  untapped Hanweir Garrison's Humans. One creature attacking in two combats is one creature (Windbrisk Heights), attackers that died since still
  attacked you (Mangara, Trouble in Pairs), and the Curse of Opulence cycle pays an opponent only while a creature of theirs still attacks.
- ✅ **Engine, CR 109.2 / 115.1 — nothing targets a card in a hand or a library:** Drag Under could be cast at the creature another had just bounced
  (`target_out_of_zone` knew graveyards and exile).
- ✅ **Targeting: a headless pick doesn't depend on the chair.** The multi-slot picker named the lowest seat for a hostile slot (312 cards aimed
  elsewhere when the seats were turned); it ranks opponents with `default_hostile_opponent` now, as the single-slot picker did already. A graveyard target went by seat too, and a seat-0 Wreck Remover named its own graveyard, declined, and exiled nothing.
- ✅ **Cards:** Soaring Lightbringer triggers once per player attacked; Witch-king, Sky Scourge counts the Wraiths that attacked; Cyclops Gladiator,
  Tahngarth, Vein Drinker and Predatory Urge trade damage and don't fight (`shortcut::trade_damage`; the ruling: a Gladiator gone first still deals it).
- 🔎 **Clean:** `left` (Rampant Frogantua alone, rightly), `stolen` (14 rows, all "its owner"), `clone` (3 rows, double-faced cards a copy can't turn
  over), `twin` (storm, "cards named …", mana spent: a copy has none), `subject` and the opponents'-turn half of
  `lki` after the fixes. `rot` has 28 left: random picks, and second or graveyard slots with nothing to rank them.
- ✅ **Bots, CR 508.1 / 509.1 — a Commander seat's declaration is dry-run before it is made** (`server/declaration_repair.rs`): the engine refuses it
  whole, so the card its error names goes home, or in, and the rest stands. Hollow Warrior swung with everything and nothing was left to tap: the seat
  lost three combats running (33169, 6 seats). `hold_back_for_commanders` never checked an attack it had emptied (Seeker of Slaanesh).
- ✅ **Prompts a person couldn't answer:** a cast's later slot was offered the target already in an earlier one ("another target creature you control":
  Common Goal, Tandem Takedown; the only answer refused, then asked again); a target "with mana value X" names X, so X isn't asked (Plaguebearer);
  Treasure Vault doesn't count as mana for its own {X}{X}, {T}.
- 💡 **Read the `REJECT` lines:** `CRAB_POD_TRACE=0` with `CRAB_POD_PERSON=4 CRAB_POD_FUZZ=100`, `CRAB_SIM_REJECTS=names` for the engine line. 100 games a
  seat count found all of the above with no panic among them. The fuzzer now keeps its promise and skips a declaration the engine refuses, so a
  combat `REJECT` is a bug again.
- ~~OPEN: `max_prompt_x` counts sources that can't pay.~~ It is only a first guess; `payable_x` (`x_prompt.rs`) finds the real bound by paying.
- ~~OPEN: Breath of Fury gone in response still owes the sacrifice.~~ (251st) (`ExileUpToNFromGraveyards` ranks across graveyards; no card uses it now.)
- **Not shown red first:** the "a player who left still counts", learn, explore-to-graveyard, Mangara / Curse / Windbrisk and card-in-hand tests were written after
  their fixes, and the indestructible-target rulings were right already; the rest were seen failing in a sweep.

## LANDED 2026-12-26 (`modern_decks` two-hundred-thirty-eighth, `01WRuXc6iP` routine) — the duel pools' cards against their rulings, and questions in words

Tests `core_rules::{frozen_rulings,undone}`, `recent_b::unsets`. Pod seeds 34800-34859.

- 💡 **916 frozen cards had rulings nobody had read them against**: three read-only readers over `oracle_beside_def.py --rulings` (the `*` rows), four
  minutes, **about 70 wrong (8 %)**, twice the rate of any earlier read. 43 are `commander_texts.rs` rows, the rest engine. What is left:
  INCOMPLETE_CARDS' first list.
- ✅ **Engine, by rule:** Hushbringer hushes a leaving that is a dying, and nothing about an artifact's; "that creature's controller" is whoever has it as
  it dies (`WhenTargetDiesThisTurn`, some 35 cards); CR 616.1f two Gather Specimens cancel; CR 609.7b "a red source" asks again as the damage comes; CR 603.10a
  a sacrificed pile goes at once; CR 608.2h Reflector Mage names what it was, Earthshaker Khenra reads its last known power; CR 604.3 Duplicant of a `*/*`;
  Balance: lands, hands, creatures; counters of the departed go on each of a doubler's tokens; one Illusion an owner; Mana Clash's flips have no winner;
  Atraxa's picks are matched to types; Ashiok's -X finds the -10's cards and asks which; a person is asked about each opening-hand card (CR 103.6).
- ✅ **CR 613.8b: a second March of the Machines (or Titania's Song) left every artifact 0/0**: each read the other's creatures as already there.
- 💡 **`meta_sweep_parts/undo.rs`**, ten relations over the whole catalog, seconds to two minutes each. **Clean:** `lent`, `rephased`, `echoed`, `annulled`,
  `refused` (a twelfth of the catalog, to the last serialized field), `ordered`. **`oneless`**: Titania's Song. **`huge`** (billions of life and power):
  a dozen sums overflowed, and Investigate, Conjure and Piper Wright's kin pushed an event a point of damage until memory ran out. **`lit`**: "another target
  creature", "power less than this creature's" and "mana value X" abilities weren't outlined for a person who could use them. **`worded`**: see below.
- ✅ **Questions in words** (`Effect::prompt_text`, `Keyword::words`, `CounterType::counted`): 420 cards asked for a target with a blank line, 340 left out whose
  ability it was; "put 1 PlusOnePlusOne counter(s)", "grant firststrike", "each of up to N targets", "Choose 1 cards" are gone; one target takes a whole
  division unasked.
- 💡 **Then 450 seated cards with the longest rulings, the same way: ~95 wrong (21 %)**, half of them needing a rule of their own (INCOMPLETE_CARDS). Put
  right, by class: CR 707.9d a copy "except it's 1/1" drops the formula it had, and "white" its hybrid pips (every offspring, embalm and Kaya token); a spell
  whose every target is the one creature is "targets only" (Zada, Precursor Golem, Beamsplitter Mage, each copy re-aimed whole); a trigger that copies a spell
  copies it countered (Vesuvan Duplimancy, Zevlor, Magmarch); "additional upkeep steps after this phase" come after combat (Obeka did nothing); two of a
  replacement both apply (Chains of Mephistopheles, Phial of Galadriel, two Sphinxes); Worship's kin below 1 life; a life total that "becomes" is a gain
  (Exquisite Archangel); Guile's offer is made once; a Harm's Way whose target is no longer a creature; CR 708.10 Mirrorweave over a face-down creature.
- 19 Unglued to Unfinity cards (`decks/unsets_a.rs`), alpha strike (`Keyword::AlphaStrike`).
- New primitives: `Effect::{SacrificeUnlessItsCostPaid, ExileUntilLesserMayCastFree, RedealLandsAtRandom}`, `StaticEffect::{InstantsAndSorceriesHaveCasualty,
  NobodyLosesToEmptyLibrary}`, `Keyword::CantBeCounteredWhileCastCondition`, `OpeningHandEffect::StartInPlayOnTheDraw`, `Effect::{ExileAtEndOfCombat, NextLossThisTurnDraws}`.

- TODO's 5η, moved verbatim: **Gates (two-hundred-thirty-third, `01WRuXc3fY`):** `crabomination_tests` 32,762 / 2 strict (precon long pole excluded), the two a new test and the three-seat pod digest, moved by the headless aims (re-blessed); both fixed and the 867 rules, golden and audit tests re-run / 0. The other crates (client excluded) 2,121 / 0: the first run found `GameState` eight bytes over its cap (`combat_blocks_from`, in the cold group now). release-fast typecheck clean. Merged with the two-hundred-thirty-fourth: the whole suite on the merge before its last commit 32,882 / 7, all seven that session's audit rows and new tests, fixed by it; on the final tree core_rules and the un-set tests 4,719 / 0, release-fast typecheck clean. Not run: pods, `--bench`, clippy, the client. `meta_sweep aimed` / `sworn` / `arted` run again after the fixes: a regression ("you and that player" on a damage trigger, Xyris) and three printed readers (a live base size, Slag Fiend, Curse of Conformity), fixed. **Next seed: claim past 34619** (34500-34559 unused).
- TODO's 3γ, moved verbatim: **Two-hundred-twenty-eighth (`01WRuXc3NA`): the last 3,884 seated cards against their own rulings, and targets an opponent chooses** — ~125 of them wrong, ~200 cards put right (ENGINE_BACKLOG has the rules; tests `recent_b::cmdr_dec25_{e,f}`). **⚠ "Target … of an opponent's choice" is `OpponentChoosesPermanentThen { untargeted: false }`: announced by `announced_pick.rs`, last among the item's targets. ⚠ "+X/+X, where X is its power" takes `Value::NonNeg`; "double its power" doesn't. ⚠ "Remove a counter from this. If you do" asks `shortcut::this_can_lose` first: a creature that died still has its counters as last known information. ⚠ Combat damage's `TriggerSource` on an Equipment's own trigger is the damaged player: "it" is a `YourControl` trigger with a dealer filter of `IsHostOfSource`. ⚠ A targeted exploit payoff is a trigger of its own: a test drains the stack after it.** **⚠ "Your choice of flying or haste" is `shortcut::your_choice_of`, never a mode.** Next: INCOMPLETE_CARDS' last list, then a second read of the seated cards whose rulings are the mechanic's (`--shared` hides them).

## LANDED 2026-12-26 (`modern_decks` two-hundred-forty-third, `01WRuXc5QV` routine) — every plane there is, tribute paid on entry, the "if" asked twice

111 planes and phenomena (`sets/planes_{opca,moc,who}.rs`; `ohop::planes()` has 151). Tests `recent_b::planes`, `recent_b::seated_rulings_g`, `core_rules::commander_texts`.
Pod seeds 35100-35159. The shortest rulings of the unseated cards were read to rank ~160 and the middle (1500-1540) sampled: one card in two hundred wrong, so that
end is done; `anom`-style keyword statistics over the whole dump found one card with an invented body (Nessian Wilds Ravager).

- ✅ **Planes, CR 311.2 / 901:** several face up at once (Spatial Merging, Norn's Seedcore); a face-up plane hears combat damage and combat steps; its statics reach the
  layers when gated (`WhileCondition`: Prahv) or live-filtered (Towashi's modified), untap steps, casts, mana, hand size, deaths. `plane_statics()` is the one walk.
- ✅ **CR 901.9: the planar die dispatched its triggers twice** (once in the roll, once in `perform_action`): "whenever you roll" drew two.
- ✅ **"Until a player planeswalks"** is `PlanarHolds` (`cold.planar`); Chaotic Aether's outlasts leaving a phenomenon. The seat whose turn it is with no planar deck leaves
  the plane its owner's (CR 311.5).
- ✅ **Cards can't enter from exile this turn** (Bad Wolf Bay): `move_card_to`'s scan never asked about exile.
- ✅ **CR 702.104a: tribute is paid as the creature enters** (`shortcut::tribute_as_it_enters`), 11 cards; the unpaid half triggers and aims only once nobody paid.
- ✅ **CR 603.4: "if this is an enchantment"** (17 Opal, Hidden and Veiled cards, Lurking Skirge), **Eminence** (`shortcut::eminence`: Edgar, Inalla, Sidar Jabari, Arahbo),
  Hydro-Man, Wowzer, The Bird Pool: asked again on resolution.
- ✅ **CR 114.4: "whenever you attack" and "whenever … deals combat damage" from an emblem or a "this turn, whenever"** never triggered: Kaito Shizuki's −7, the last
  chapter of Roads Go Ever, Ever On, Basri Ket's −2 (one trigger for the declaration).
- ✅ **CR 114.4: statics on an emblem that nothing read** (`emblem_statics(seat)`): no maximum hand size (Tamiyo, Mordenkainen, Wrenn and Seven), storm (Ral, Crackling
  Wit), Shellfish Scholar's discount, Truth or Dare's open hand. The other ~20 statics emblems carry have a reader each.
- ✅ **`intervening_if` over a bare body** did nothing; it takes the "if" from the filter now (17 more cards: Withering Wisps, Demonic Rising, Graf Rats, ...).
- ✅ `command_zone_sources` sits behind `offboard_keyword_grants`: a game with no plane or scheme pays one bool.
- ✅ Reservoir Kraken asks each opponent and makes one Fish; Angel of Serenity's "may"; Fractal Tender wants *your* counter; Nessian Wilds Ravager has tribute.
- ✅ **Bot:** up to three more planar rolls on idle mana after combat (`server/planar_die.rs`). **Client:** the plane chip says what is counted on it.

### TODO's older Commander handoffs, moved verbatim (2026-12-26)

- 3φ. **Two-hundred-forty-seventh (`01WRuXc3o8`): statics behind a gate, the mana a card asks after, whose Equipment it is, and a pod bot's combats** — ENGINE_BACKLOG has the list; tests `recent_b::{behind_a_gate,first_plays_{s..w}}`. **⚠ A static is read through `active_static` / `controls_static` (`audit_gate_peel.py` is a gate). ⚠ A new "mana spent" predicate goes in `ASKS` (`CardDefinition::asked_mana`), or nobody pays for it on purpose. ⚠ "This Equipment" in a lent ability is `Selector::AttachmentGranting`, pinned on push. ⚠ A picker for a combat step goes in that step's arm of `next_step`, and its test through `HeuristicBot::next_action`: the lethal pump was never reached.** 💡 Next: `scripts/unplayed_census.py --dead` (what bots never activate), then first plays of the names `a`..`r` still untested. Next pod seed 35500.
- 5τ. **Gates (two-hundred-forty-sixth, `01WRuXc4F1`), merged with `18f524d8`:** `scripts/suite.sh rules` 30,848 card tests and 4,818 others, 0 failed (goldens, digests and audit gates in it); `suite.sh engine` 1,780 / 0 (precon sample in it); release-fast typecheck clean on stable; the client checks (its tests not run). Pods with debug assertions on (`opt-level=1`), 2-6 seats, seeds 35280-35339, salted (`CRAB_POD_SALT=45`), half conceding: ~12,900 games, **3 panics, each fixed and replayed**, 0 undecided; the last 3,600 clean, two seats flagged as people (`CRAB_POD_PERSON=2`) and answers fuzzed (`CRAB_POD_FUZZ=200`), which found two of the three. Not run: `--bench`, clippy. Next pod seeds: past 35399.
- 3υ. **Two-hundred-forty-sixth (`01WRuXc4F1`): payments kept in hand, what makes a land a land, first plays** — ENGINE_BACKLOG has the list; tests `recent_b::{open_rows_b,judge_calls_{zt..zz},source_statics,first_plays_{a..i}}`. **⚠ "Unless they pay before that step" is `shortcut::unless_paid_before` (`Effect::PayAnyTime`, `GameAction::PayNow`), never a question asked as the step comes. ⚠ A static's filter that asks about its source needs that source where it is read: a spell in hand is judged by `evaluate_requirement_on_card`, which has none (Cloud Key's and Semblance Anvil's arms in `actions.rs`). ⚠ "Other than this" in a `Value` works only through `ctx.source`.** **⚠ A gather read that can fall back to last-known information is one `gather_key` never sees; `CRAB_MEMO_AUDIT=1` audits every memo hit of a debug run and names the sources.** 💡 8,300 cards still have no test naming them (one in seventy of the wordiest was wrong, the short ones are likely dry); judge questions on layers and costs are dry too. Next pod seeds: past 35399.
- 3τ. **Two-hundred-forty-fifth (`01WRuXc6o2`): what a person could not do from the client; the last unread rulings** — ENGINE_BACKLOG has the list; tests `recent_b::{play_ways,open_rows,ruling_sweep}`. **⚠ A question only a person gets asks `poses_to_person`; `seat_prompts` is true of bots. ⚠ A new `GameAction` gets its rows in `game/play_ways.rs`, a new list of plays its line in `play_lists!` (or the client passes over it). ⚠ In an action, `person_picks` / `person_says` / `person_picks_option` may be called anywhere: the action is rehearsed and run again with the answer.** 💡 Every card's own rulings are read; what pays now is what a *person* meets: list an enum's variants or a view's fields and grep the client for each, and then **how each is reached** (crewing had its row in a menu that never opened); `CRAB_POD_LISTED=1` pods say what the client wouldn't have offered.
- 5χ. **Gates (two-hundred-forty-eighth, `01WRuXc3Cx`), merged with `d833ff3b`:** `suite.sh rules` 31,291 card tests and 4,819 others, `suite.sh engine` 1,807 with the precon sample, 0 failed (a pod digest and the pod table re-blessed: the pod bot plays more); the wasm32 check (before the last two engine edits) and the release-fast typecheck clean. Pods with debug assertions and strict answers, seeds 35531-35595 (plain, persons with fuzz and salt, concessions): 2,900 games before the merge, 0 panics, 0 undecided; 150 four-seat games against the run's first binary: 37.9 turns a game for 37.5, 12 % slower. Not run: `--bench`, clippy, the client's tests, a ladder of the pod bot against its old self.
- 3π. **Two-hundred-forty-first (`01WRuXc55P`): every seated card with rulings of its own is read, and the 660 longest of the others; ~210 put right** — ENGINE_BACKLOG has the list; what is left is INCOMPLETE_CARDS' "fourth reading". Tests `recent_b::seated_rulings_{e,f,g}`. **⚠ "When you control no X, sacrifice this" is `state_trigger` with `Effect::SacrificeSource`. ⚠ A headless `MayDo` says no: script a yes. ⚠ "Prevent that damage and …" still does the rest when it can't prevent.** Next: the other 2,500 unseated cards with rulings (`oracle_beside_def.py --unseated --rulings`; claimed by the two-hundred-forty-second; one in twelve was wrong), and the planes' combat triggers.
- 3ρ. **Two-hundred-forty-third (`01WRuXc5QV`): all 151 planes, tribute paid on entry, CR 603.4 asked twice** — ENGINE_BACKLOG has the list; tests `recent_b::planes`. **⚠ A static that may sit on a plane is read through `plane_statics()` / `seat_static_sources`, never `battlefield` alone, and a card-type or keyword gate must know it (`command_zone_sources`). ⚠ "Whenever …, if [state]" is `shortcut::recheck_if` / `recheck_filter`; a trigger kind a combat walker fires itself (`YouAttack`, combat damage) must walk emblems and planes too. ⚠ An action's handler returns its events; `perform_action` dispatches them.** Next: the two-hundred-forty-second's unseated readings go on from rank 660 down; the short end is done.
- 3ο. **Two-hundred-fortieth (`01WRuXc3x1`): two thousand seated cards against their own rulings, ~210 put right** — ENGINE_BACKLOG has the list; what is left is INCOMPLETE_CARDS' "Seated cards, third reading". Tests `recent_b::seated_rulings_{b,c,d}`. **⚠ One door each: a look's leftovers `bin_off_library`, never `CardMilled`; off the battlefield into exile `push_exiled_off_field`; loyalty activations `loyalty_uses_allowed`; a permanent that has left `source_or_last_known` / `departed_snapshot`. ⚠ A choice the card makes as it resolves is `shortcut::your_choice_of`, not `ChooseMode`.** Next: `oracle_beside_def.py --seated --rulings` from rank ~6500 (2500-6500 are claimed; still one in twenty wrong); next pod seed 35040.
- 3κ. **Two-hundred-thirty-fifth (`01WRuXc3q8`): locks nobody gets round, taxes on free casts, grants under a later strip, 34 un-set cards** — ENGINE_BACKLOG has the list; tests `core_rules::table_locks`, `recent_b::playtest_{h,i}`. **⚠ A card lifted off a library enters through `place_from_library`; a new "can't enter" goes in `battlefield_entry_from_zone_blocked`. ⚠ An effect that makes a player sacrifice or discard asks `can_be_sacrificed` / `shielded_from_discard`, and a "down to N" loop breaks when the discard is refused. ⚠ A free cast goes through `cast_card_aimed`, which bills its taxes; a caller that has billed them says so (`cast_card_aimed_billed`). ⚠ What an attachment gives its host is `host_bonus`, not `live_bonus`; a new grant carries its source's timestamp (`grant_stripped`). ⚠ A permanent that enters attached is `enter_attached`, so "becomes attached" is heard.** After a new effect arm: `meta_sweep` `caged nosac noland nosearch taxed` (half a minute each on a binary built at `CARGO_PROFILE_DEV_OPT_LEVEL=1`).
- 5π. **Gates (two-hundred-forty-third, `01WRuXc5QV`):** `crabomination_tests` 33,961 / 0 strict (audit gates, goldens and digests in it; one pod digest re-blessed), release-fast typecheck clean on stable, the client checks clean. Pods with debug assertions on (`opt-level=1`), 2-6 seats: 500 Planechase pods and 300 salted plain ones (3 games each), 200 Planechase ones with concessions: no panic, one honest draw (Goblin Psychopath). `crabomination --lib` 1,772 / 1 (precon sample in it), the seeded pod table, re-blessed. Not run: `--bench`.
- 3θ. **Two-hundred-thirty-third (`01WRuXc3fY`): whose side a headless seat aims at, a characteristic given by a static, INCOMPLETE_CARDS' last rows, 79 un-set cards** — ENGINE_BACKLOG has the list; tests `core_rules::last_rows`, `recent_b::playtest_{f,g}`. **⚠ `meta_sweep aimed` (25 seconds) after any new targeted effect: a body that hurts "target player" is on `player_slot_is_hostile`, a gift on `prefers_friendly_target`. ⚠ `R::HasCardType(t)` reads the layers like the named leaf; a new characteristic a set can be filtered by needs its leaf bit, its `Gates` field and its line in the re-run's `settled`. ⚠ An "as long as" over a pump or a keyword is asked in phase two (`Gated`). ⚠ "This combat" is `combat_blocks`, "this turn" the turn's log.** 💡 Compile in a mirror of the tree (copy the changed files, build there): sources can be edited while it builds. Next: the rows left in INCOMPLETE_CARDS, the un-set cards not in yet (CARD_BACKLOG's playtest section).
- 3η. **Two-hundred-thirty-first (`01WRuXc3u8`): INCOMPLETE_CARDS' last ten lists, and the class behind each row** — ENGINE_BACKLOG has the list; tests `core_rules::listed_corners`. **⚠ One door each: "search graveyard, hand and library for that name" is `Effect::ExileNamesakes`; an edict on several seats goes through `seats_sacrifice`; "your next untap step" sets `untap_skip_seat`; a creature tapped for its power is `Effect::WithTappedPower`; "when you do" is `Effect::ReflexiveTrigger`. ⚠ A frozen card's comment may say a clause is missing: look in `commander_texts.rs` first.** What is left of those lists is one ruling a card, most needing a primitive of its own. Next: `meta_sweep`'s `swamped` / `arted` / `sworn` to the end.
- 3ζ. **Two-hundred-thirty-second (`01WRuXc4Jq`): "you may search", INCOMPLETE_CARDS' open rows, 62 software and playtest cards** — ENGINE_BACKLOG has the list; tests `recent_b::{cmdr_dec25_g,playtest_d,playtest_e}`. **⚠ A printed "you may search your library" is `shortcut::may_search(..)`: under Leonin Arbiter / Stranglehold a bare `Search` shuffles, a "may" doesn't (`audit_may_search.py --gate`). ⚠ "Attach target Aura to another creature" targets the Aura alone: `choose_one_then(hosts, You, Attach { to: chosen_one() })`, which offers legal hosts only. ⚠ "Creatures … this turn" as a rule, not a set, is `GrantKeywordToMatchingThisTurn`. ⚠ A per-player loop whose body may ask is a `Seq` of `BindScratch { Controller(p) }`, never a `for` over `run_effect`. ⚠ A helper of "At the beginning of …, if X" ends in `intervening_if`.** Next: the rows left in INCOMPLETE_CARDS' last lists are a ruling's corner each; `docs/CARD_BACKLOG.md` names the playtest cards that need one rule apiece; `python3 scripts/audit_intervening_if.py DUMP` still prints ~30 rows, all of them conditions that can't change between trigger and resolution.
- 3ε. **Two-hundred-thirtieth (`01WRuXc4Xb`): printed where the current one counts, and fifty listed corners** — ENGINE_BACKLOG has the list; tests `core_rules::residual_clauses`, `core_rules::cr_subrules_zb`. **⚠ One door each: colours `colors_here` / `color_set_here`, mana value `zone_mana_value`, creature types `creature_types_now`, land `is_land_now`, creature `computed_is_creature`, off the battlefield too; `definition.printed_colors()` is for a copiable value. ⚠ A static with a live filter goes on the gather's `late` list (CR 613.8); a size that counts the board goes in `counts_the_board`. ⚠ "A creature dealt damage this way would die" is `shortcut::damage_exiles_if_it_kills`, not `ExileIfWouldDieThisTurn` ("that creature would die"). ⚠ A `tinted` / `keyed` row is often the harness's: a creature that was in hand when it was printed on, or the granting permanent sacrificed.** Next: `meta_sweep` `arted`, `sworn`, `swamped` to the end; a colour-changer lane (PERF `(-394)`). INCOMPLETE_CARDS' last lists are the two-hundred-thirty-first's.
- 3ξ. **Two-hundred-thirty-ninth (`01WRuXc4nE`): three hundred judge questions; cards with more than one face** — ENGINE_BACKLOG has the list; tests `recent_b::judge_calls_{k..z,za..ze}` on `judge_kit`. **⚠ A modal card played or cast as its back is `play_back_face` / `revert_transform`, never a bare `set_definition`. ⚠ An effect that exiles a permanent and means to find it again stamps it with `stamp_exiled` and moves it with `move_card_to`: a melded or mutated one is several cards. ⚠ On an adventure is `adventure_of(seat)` (who cast it), not the owner. ⚠ A new permission to play from a graveyard or a library is shown to a person by `zone_plays_on`. ⚠ Scratch set around `run_effect(body)` is not reset while `suspend_signal` is set.** 💡 Ordinary rules questions are nearly dry (one in forty); what paid was asking them of an object with two faces, two halves or two cards. Next: the two OPEN lines there; the same questions of face-down exile, Rooms and prototypes.
- 5ρ. **Gates (two-hundred-forty-fourth, `01WRuXc4Ee`):** `crabomination_tests` 34,241 / 0 strict (goldens, digests and audit gates unmoved), the engine's own 1,773 / 0 (precon sample in it), the small crates' tests, release-fast typecheck clean on stable with no warnings. Pods with debug assertions on (`opt-level=1`), 2-6 seats, seeds 35160-35219, most salted (`CRAB_POD_SALT=45`), half conceding: 1,629 games, no panic, no stall, one honest draw (Casey & Raph take both seats to 0). Not run: `--bench`, the client, clippy.
- 3ν. **Two-hundred-thirty-eighth (`01WRuXc6iP`): 1,366 cards read against their own rulings, ten sweep relations, questions in words** — ENGINE_BACKLOG has the list; what is left is INCOMPLETE_CARDS' first list. Tests `core_rules::{frozen_rulings,undone}`, `recent_b::{seated_rulings,unsets}`. **💡 The rulings read is the best lead source going: 8 % of the frozen cards and 21 % of the seated ones with the longest rulings were wrong; `oracle_beside_def.py --rulings` next takes the seated cards past the first 450. ⚠ A copy given its own P/T calls `drop_defining_pt`. ⚠ "Targets only" means every target is that one (`additional_targets.iter().all(..)`), and a copy re-aims every slot. ⚠ A trigger that copies "that spell" reads `spell_to_copy`. ⚠ `meta_sweep huge / oneless / worded` after a new sum, type changer or prompt.** Next pod seed 34980.
- 3μ. **Two-hundred-thirty-seventh (`01WRuXc3aQ`): two hundred judge questions, mana with strings attached, 73 playtest cards** — ENGINE_BACKLOG has the list; tests `recent_b::judge_calls{,_b..j}`. **⚠ "Mana spent" and "unspent mana" are `ManaPool::floating` / `floating_of`; `total()` leaves restricted mana out. ⚠ A new way to cast pays with `spell_kind_for` and stamps its colors (`stamp_spent_colors`); a new activated-ability action pays through `pay_action_mana(seat, source, cost)`. ⚠ `try_pay_with_auto_tap{,_mode}` is for what is neither.** 💡 A question that goes wrong is one member of a class: grep the function that answered it. ⚠ A build mirror filled with `cp -a` keeps old mtimes and cargo runs a stale binary: `touch` what was copied. ⚠ A test's cube card is the duel text; ask `catalog::commander_text` before calling it a bug (Remand). Next: the un-set cards CARD_BACKLOG names; more questions.
- 3λ. **Two-hundred-thirty-sixth (`01WRuXc3bL`): Contraptions, hosts and augment, last strike; what a headless seat gives away** — ENGINE_BACKLOG has the list; tests `recent_b::playtest_{j,l,m}`. **⚠ A new `Effect` that takes a target needs its line in `prefers_friendly_target`: the default is hostile, and `meta_sweep aimed` can't see a gift that waits (a granted ability, a compulsion); `meta_sweep idle` lists those. ⚠ A supplementary deck of its own is `decklist` + `LobbyDeck` + `series::seat_supplementary`. ⚠ `GameState` is at its size cap: a rare flag goes in `ColdState`, and `cow::tests` is in the engine's `--lib`, not in `crabomination_tests`.** 💡 `meta_sweep reloaded` / `interrupted`: a card's game saved and loaded, on the stack and before each answer. Next: CARD_BACKLOG's playtest section names what is left.
- 3δ. **Two-hundred-twenty-ninth (`01WRuXc6ho`): triggers that skipped the door, picks nobody was asked for, five previewed cards** — ENGINE_BACKLOG has the list; tests `core_rules::cr_subrules_{u..za}`, `recent_b::previews`. **⚠ A trigger pushed by hand (not from the dispatcher) asks `etb_trigger_multiplier` and `lost_all_abilities` first. ⚠ A search is `Effect::Search*`, never `library.iter().find(..)` in an arm: the arm skips the pick, Ashiok and Opposition Agent. ⚠ "That much plus N" is `plus` in `scale_damage_to_inner`, not `amount`. ⚠ Only `settle_day_and_night` transforms a daybound permanent: a test turns one with `set_day_night`. ⚠ `ScriptedDecider` answers `your_choice_of` with `Amount(i)`, not `Mode(i)`.** Next: new previews (`scripts/preview_gaps.py ORACLE.jsonl.gz` lists what Scryfall has and the catalog doesn't; Temple of Khonshu waits on a rule for Dimensions); other keyword arms in the engine that read `definition.keywords` and not `lost_all_abilities`; INCOMPLETE_CARDS' last list is mostly rulings' corners now.
- 5ν. **Gates (two-hundred-thirty-eighth, `01WRuXc6iP`):** on the merge with the two-hundred-thirty-seventh's `f8db02ef`: `crabomination_tests` 33,741 / 0 strict (two pod digests and the seeded pod table re-blessed); `crabomination --lib` 1,771 / 0 (precon long pole excluded); release-fast typecheck clean; engine clippy clean, the tests' and catalog's not run to the end. Client, before the merge: 601 / 1, a real one (`new_name` sorted the tenth game of a second before the ninth), fixed. Debug pods 34800-34807, 2-8 seats, the unseated catalog dealt in, a fifth conceding: 730 games, 0 panics, 0 undecided. `--bench` (release-fast) 194,510 decisions, as the two-hundred-thirty-sixth, 0 stalls, `determinism ok`, 167-174 games/s.
- 5ξ. **Gates (two-hundred-thirty-ninth, `01WRuXc4nE`), merged with the two-hundred-thirty-eighth:** `crabomination_tests` 33,741 / 0 strict (precon long pole excluded). `crabomination --lib` 1,770 / 1 at opt-level 1: the pod outcome table, red since `3fa949f7` (bisected; this run's traces were identical), re-blessed. Client 602 / 1, the file-name order now fixed. Clippy (workspace libs and bins, client excluded): the two stack-size estimates and two bins' lints. Release-fast typecheck clean. Pods with debug assertions on, seeds 34860-34865, 2-6 seats, the run's cards dealt in: 306 games, **1 panic** (the melded pile, fixed), 0 stalls. Not run: `--bench`, `meta_sweep`, the zone plays on a screen.
- 5μ. **Gates (two-hundred-thirty-seventh, `01WRuXc3aQ`):** `crabomination_tests` 33,288 / 0 strict (goldens, digests, audit gates in it); before the last pod fixes the whole workspace (client and precon long pole excluded) 35,407 / 0. Release-fast and client typechecks clean. Pods with debug assertions on (`opt-level=1`), seeds 34740-34799, 2-8 seats, half with the run's cards and half with the unseated catalog, half conceding: 3,600 games, **0 panics, 0 stalls**, 1 board cap, after four real bugs they found (a free cast against "cast only if", a land that stopped being one, CR 903.9b for a commander made in play, the bot's fossilize gate). Not run: `--bench` (the land-type gate now asks about card types too: measure it), the client's tests; clippy not finished. **Next seed: claim past 34799.**
- 5ι. **Gates (two-hundred-thirty-sixth, `01WRuXc3bL`):** on the merge `58640e0e`, `crabomination_tests` 33,007 / 2 strict (precon long pole excluded), two of the run's own aim tests; fixed in `sequence_side` and the 642 un-set, golden, digest and audit tests re-run / 0. `crabomination --lib` 1,769 / 0. Client: clippy clean, 602 / 0; its new piles not looked at on a screen. Clippy: the two stack-size estimates. Release: `--bench` 194,510 decisions (as the two-hundred-twenty-ninth), 0 stalls, `determinism ok`; pools cube / sos / sealed (200 games, seed 30710) 752,466 / 468,956 / 1,072,750, 0 stalls. Release pods 34681-34698, 2-8 seats, 6,600 games (the run's castable cards, then 20 unseated cards a deck, some with fuzz or concessions): **0 panics, 0 stalls**, 3 draws, each everyone dying at once (CR 104.4a). ⚠ A pod seats no Contraption or Attraction deck, so those ran in tests only. **Next seed: claim past 34799.**
- 3σ. **Two-hundred-forty-fourth (`01WRuXc4Ee`): three hundred judge questions on stolen, copied, phased and blinked permanents; the unseated rulings to rank 1355** — ENGINE_BACKLOG has the list; tests `recent_b::{unseated_rulings_a,judge_calls_{zf..zs}}`. **⚠ "Sacrifice it" is `SacrificePermanent` (yours only); "its controller sacrifices it" is `SacrificeSelected`. ⚠ An id kept outside `CardInstance` needs a line in `leave_registries.rs` or `new_object.rs`. ⚠ A phased-out permanent isn't in `battlefield_find`: a sweep that drops what it can't find drops what will be back.** 💡 Left: unseated ranks 1356-3183 (one in fifty); questions on phasing, state triggers and this-turn logs paid best. Next pod seeds: past 35399.
- 5σ. **Gates (two-hundred-forty-fifth, `01WRuXc6o2`):** card tests 30,852 / 30,852, nextest 4,818 / 4,818 with the audit gates, client 613 / 613, release-fast typecheck clean; pods with debug assertions and strict answers, seeds 35220-35339 and 35600-35699 (persons, salted, concessions): 2 panics, both fixed, 0 stalls; seeds 35800-36139 on the merged tree: 0 panics, 0 stalls; `CRAB_POD_LISTED` 35700-36199: 3 unlisted plays, all listed since. Engine half 1,779 with the precon sample, two old label strings corrected and re-run. Not run: `--bench`, full clippy.
- 5κ. **Gates (two-hundred-thirty-fifth, `01WRuXc3q8`):** `crabomination_tests` 33,010 / 0 strict (precon long pole excluded; goldens and pod digests unchanged); the other crates (client excluded) 2,121 / 0; release-fast typecheck clean. Pods with debug assertions on (`opt-level=1`), seeds 34620-34655, 2-8 seats, the unseated catalog dealt in, half of them conceding: 10,346 games, **1 panic** (34637, fixed and replayed), 0 stalls. Not run: `--bench`, the client, clippy. Next pod seeds: past 34799.
- 5θ. **Gates (two-hundred-thirty-fourth, `01WRuXc6Hz`), on `97cf0871`:** `crabomination_tests` 32,885 / 0 strict (precon long pole excluded; goldens, pod digests and audit gates in it); the other crates (client excluded) 2,121 / 1, `GameState`'s size, fixed and the 222 cow / format / view / pod tests re-run; release-fast typecheck clean. Debug pods 34560-34564 and 34570-34573 with the run's cards dealt in, 2-6 seats: **0 panics, 0 stalls**; without Platinum Persecutor 48 of 48 decided (with it nobody can lose, so 1 game in 5 or so draws or runs to the action cap). Not run: clippy, the client, `--bench`.

## LANDED 2027-01-02 (`modern_decks` two-hundred-sixty-seventh, `01WRuXc64X` routine) — code nobody had read, read

Claimed: pod seeds 38200-38299; tests `recent_b::birch_{a..g}`. Four rounds of read-only reviewers over effect arms, the stack, the layers, cast and combat paths, the server and the client; each finding was
traced to a card in the catalog, checked against the code, fixed and tested.

- ✅ **CR 603.6e:** Oblivion Ring's return, and its kin's, is a trigger (`Effect::ReturnExiledAs`), hushed by Hushbringer; "until this leaves" stays immediate.
- ✅ **CR 615.12:** "prevent 1 of that damage" and Thunderstaff's shave asked nothing of "can't be prevented". Energy Field, The Wanderer and umbra armor shield what they say.
- ✅ **CR 601.2h: one permanent paid twice.** What a cost taps or sacrifices makes none of its mana: crew, saddle, conspire, attack taxes, equip, craft (`hold_tapped`, `sole_sacrifices`).
- ✅ **CR 305.7 / 113.10b under a strip:** Steam Vents under Blood Moon made no mana; what a Squirrel Nest or a later Equipment gives stays; Drana and Linvala, Marvin and Manascape Refractor borrow nothing from a Frog.
- ✅ **CR 608.2b:** Dismiss fizzles when its spell has gone, a Spree mode or a fused right half does nothing to a target that gained hexproof.
- ✅ **CR 603.2c:** two damage triggers of one source were one (Essence Sliver beside another, two Equipment); Aphelia's two activations fire twice.
- ✅ **CR 613.8:** Porcelain Gallery, Starfield of Nyx, Sedge Sliver, Leyline of Singularity, Ray of Frost, a suspected or ring-bearing Mutavault read types and colours as they are; Codsworth gave two wards; Mindwhisker shrank a teammate's.
- ✅ **CR 508.1b:** attacking a battle isn't attacking its protector: no Propaganda. **CR 510.1c:** damage is divided in no order.
- ✅ **CR 702.34a:** Lier's flashback beside mayhem or jump-start. A flashback, an escape or a menu's cast of a modal spell asks its mode (`ask_cast_mode`).
- ✅ **What a person was never asked:** a defeated Siege's spell, Trade Secrets' "up to four", a sector, cost picks in some twenty arms. "Choose two" answered with one is made up to two, and asks for no third target.
- ✅ **A person naming a card was shown hidden ones** (the hand a Cabal Therapy was about to open, the library's top): `names_to_offer`. The prompt takes any name typed.
- ✅ **Server:** restoring a journal doubled its work with every take-back; a reconnecting player hears what is left of their rope; a cut last line no longer loses the record.
- ✅ **CR 603.2c: one trigger for several at once.** `event_kind_fans_out` lacked twelve kinds: a Psychogenic Probe under Timetwister, Karmic Justice under Armageddon, King T'Challa, Archivist of Oghma, Lullmage Mentor.
- ✅ **Taii Wakeen never drew in a real game** (the creature had died by the time its toughness was asked), and "any other target" refused every player to `OtherThanTriggerSubject`, so Toralf shot himself.
- ✅ **CR 502.3: whose untap step.** "During your untap step", a Winter Orb and a Mist of Stagnation held what a Seedborn Muse untaps on another's. Stasis and Yosei skip an additional one; a Stonehorn Dignitary skips an additional combat.
- ✅ **CR 704.5h:** deathtouch damage counts until the next check, not the turn. **702.16n, 702.103b, 608.3b:** a bestowed Aura under a Spectra Ward, an Authority of the Consuls, and with its host gone. **102.3:** Valentin's exile.
- ✅ **CR 702.16b:** the many-slot picker asked no source of a protection, a Flagbearer or a graveyard already claimed (Elektra, Royal Assassin, Geth's Summons).
- ✅ **CR 603.3b:** two triggers of one source can be put in either order (`DecisionAnswer::TriggerOrderAt`, by place).
- 💡 **Method:** a reviewer told "name a card, trace it, or don't report it" was right nine times in ten.
- Open, traced and not fixed: Zidane stolen with others makes one Treasure, and one for a
  teammate's taking (`LostControl`); a delayed trigger with a captured target is stacked before the APNAP sort (Flickerwisp); a suspect under an earlier strip keeps no menace (CR 613.7); Sheltering Prayers and Stature read printed lands and power;
  Sunglasses of Urza on hybrid pips; Hojo on reinforce; `decision_menu`'s `perms` lists no order when a source repeats, and its attacks name one opponent (bot-moving, needs the gate).
- **Gates:** card programs and `core_rules` 37,093 / 0 strict, audit gates and goldens in them; the client 616 / 0 and clippy `-D warnings`; release-fast typecheck clean. `suite.sh engine` 1,816 / 2, both this run's (a saved flag
  turned into a count, so an older build's games didn't load: `count_or_flag`; Energy Field's badge), fixed after. Pods with debug assertions and strict answers, seeds 38200-38299, 3-6 seats, four games a seed, plain, `teams`, `2hg`,
  `planechase`, `vanguard`, `alternating`, `emperor`, half salted, a third with a person, half conceding: 400 games, 0 panics, all decided. Not run: `--bench`, the running client on a screen, clippy outside the client.
  ⚠ Run `suite.sh engine` before the push: it is the only one that reads an old record.

## LANDED 2027-01-01 (`modern_decks` two-hundred-sixty-sixth, `01WRuXc4pD` routine) — what a teammate is, and whom a headless seat aims a player's spell at

Claimed: pod seeds 38100-38199; tests `recent_b::{ember_{a..f},playtest_za}`.

- ✅ **CR 102.3: a teammate is neither you nor an opponent.** Three phrases were written as their duel reading: "you don't control" as "an opponent controls" (117 cards, `opponents_as_not_yours` for the frozen pools),
  "each other player" as `EachOpponent` (some 20, `PlayerRef::EachOtherPlayer`), "your team controls" as "you control" (10, `your_teams()`). `scripts/audit_teammates.py --gate` holds all three at 0. A negated opponent scope is
  right in a team game too (`spare_teammates`).
- ✅ **CR 702.117a** surge hears a teammate's spell; **702.119a** emerge from artifact takes one that is no creature; **701.34** one poison counter a pooled team; **701.42c** a copy or a token that would meld stays in exile.
- ✅ **Whom a headless seat's "target player" is** (pods; duels keep the nets' picks): an edict, a discard, a mill or a graveyard's exile went to seats with nothing to lose (`opponent_it_hurts`); Persecute, Worst Fears, Extract and
  Orim's Chant went to their own caster, a cascaded Walk the Aeons to an opponent (`Effect::{harms,gifts}_player_slot`, `effect/player_side.rs`); "for each .. target player .." names whoever has most (`player_it_counts_most`).
- ✅ Toxrill, Grave Betrayal, Well of Ideas, Aerial Extortionist, Augusta, Veiled Crocodile, Splinter and Kaya, Spirits' Justice, corrected at source; Grave Pact and Conciliator's Duelist in `commander_texts.rs`.
- New cards: Garruk the Slayer, Cheer, Wizard from Beyond, In Residence (`decks::playtest_za`). What is left of the playtest and holiday lists asks for things outside a game (hands, glasses, other tables).
- ✅ `recent_b`'s 106 oldest Commander modules are `mh`'s: a card-test edit 11.1 -> 8.2 s (PERF).
- 🔎 153 subrules asked that `cr_coverage.py --uncited` listed (`ember_{a..f}`); most held.
- Open: Naughty // Nice wants a card kept in a hand that isn't its owner's (CR 400.3 is built in). Range of influence: `graveyard_exile_locked` and `lands_cant_enter_the_battlefield` still read the whole table.
- **Gates:** on `7fbad754`: card programs 32,335 / 0 strict, `core_rules` 4,861 / 1 (a stale allowlist row in `audit_that_player.py`, removed, that gate re-run clean), `suite.sh engine` 1,817 / 0. Release-fast typecheck clean; CI green on `f46f4401`. Pods with debug assertions and strict answers, seeds 38100-38199, 3-6 seats, plain, salted, `2hg`, `teams`, `alternating`, `emperor`, `deploy`, `range1`, the later half with concessions and persons: 1,152 games, 0 panics, all decided. Not run: `--bench`, clippy.

## LANDED 2026-12-31 (`modern_decks` two-hundred-sixty-fifth, `01WRuXc2SS` routine) — Vanguard, and what a command zone's static reaches

Claimed: pod seeds 38000-38099; tests `recent_b::{vanguard_b,reed_{a..c}}`, `core_rules::cr_902`.

- ✅ **CR 902: every Vanguard avatar** (98 missing ones and Ral's Vanguard, `decks::vanguard_b`), and pods that deal them: `CRAB_POD_VARIANT=vanguard`. Also `rumble` (CR 904.12, Supervillain Rumble: each player an
  archenemy) and `onedeck` (CR 901.15, one planar deck for the table).
- ✅ **CR 113.6: a static off the battlefield was read for a few effects only.** Taxes, discounts, damage doublers, "can't lose", draw caps, revealed hands, skipped draw steps, as-dies replacements and team pumps asked the
  battlefield; they ask `GameState::rule_sources` (it, planes, schemes, avatars). `offboard_keyword_grants` forgot the avatars at the first cleanup.
- ✅ **CR 118.7b: "reduces only the amount of colored mana"** (Edgewalker, Ragemonger, Morophon) took what was left over off the generic part: `ColoredOnlyCostReduction`.
- ✅ **CR 702.47d, 608.2b: a spliced target** that is gone fizzles the spell with its other targets, and a splice with nothing to aim at is refused (`spell_target_gate.rs`).
- ✅ **CR 801.10: "players" and "each player" are those in range** (`GameState::reaches`): Rule of Law and its kin, life, draw, search, cycling and loyalty locks, table-wide taxes and discounts.
- ✅ New Way Forward's damage is the spell's, not the shielded source's. Knight of New Alara counts multicolored creatures' colors alone.
- ✅ **Bots:** an avatar's ability with a target or an {X} (`command_zone.rs`), its tricks in combat (`combat_ability.rs`), and the land Dakkon's makes of a colored card.
- New: `Value::RandomBetween`, `Effect::{GainRandomKeywords,OfferRandomCopies}`, `OpeningHandEffect::BeginGame`, `R::{WasUnearthed,BlockingYourCreature,WithFewerCountersThanX}`.
- 🔎 62 tests on subrules `cr_coverage.py --uncited` listed (`reed_{a..c}`). What is left of that list is definitions and turn order.
- **Gates:** on `fbfd6534`: card programs 32,146 / 0 strict, `core_rules` 4,862 / 0 with the audit gates, `suite.sh engine` 1,816 / 1, two pod checks that didn't know an avatar or a communal deck, fixed and re-run; release-fast typecheck clean.
  Pods with debug assertions and strict answers, seeds 38000-38099, 2-6 seats, four games a seed: `vanguard` (half of them salted, with persons), `rumble` and `onedeck` (half conceding): 400 games, 0 panics, 0 stalls. Clippy (client included): nothing in this run's files. Not run: `--bench`, the client's tests.

## LANDED 2026-12-28 (`modern_decks` two-hundred-sixty-fourth, `01WRuXc3d6` routine) — the subrules nobody had named, team games first

Claimed: pod seeds 37900-37999; tests `recent_b::quill_{a..h}`, `core_rules::{cr_801_b,cr_805_b,cr_810}`. 💡 **`scripts/cr_coverage.py --uncited` against the CR text: a test for each subrule no test or comment names failed one time in
four**, where a judge question on well-trodden cards failed one time in forty. What is left of the list: layers and timestamps (613.7m-n, 613.8c), copies (707.9c-g, 707.10e), merged and flip cards (731.2f-h, 731.3a-e), Two-Headed Giant Planechase (901.12).

- ✅ **CR 810.8a-b: a Two-Headed Giant team loses with either of its players.** One who was decked, conceded or was told "you lose the game" left the other playing on; `award_win` put the winner's own teammate out. A Platinum
  Angel, a Phyrexian Unlife and an Abyssal Persecutor are the team's (`pool_mates`).
- ✅ **CR 810.9g-h, 810.10: "can't gain life", "can't lose life", nor pay any, and "can't get poison counters" hold for the team**; poison is read (Leeches, corrupted, Chained Throatseeker, proliferate) and removed as the
  team's (`effective_poison`, `take_poison`).
- ✅ **CR 805.8: one effect that skips a turn or a combat for both teammates skips one** (`one_a_turn`), and who controls a player's turn or combat (Mindslaver) controls the team's.
- ✅ **CR 801.8-801.15: a limited range of influence** (the Emperor) stops statics, "your opponents" locks (`reaches_foe`), attachments, the world rule, "you win the game" and "the game is a draw" (`game/range.rs`). "Players" and "each
  player" (Rule of Law, Sulfuric Vortex) too since the two-hundred-sixty-fifth (`GameState::reaches`). **OPEN:** the table-wide locks with no seat in hand (`graveyard_exile_locked`, `lands_cant_enter_the_battlefield`).
- ✅ **CR 614.10: "skip your draw step"** (Necropotence, Colfenor's Plans), a skipped next draw step and Fasting's skip the step: a Howling Mine heard it begin, and players got priority in it. CR 614.10a: "skip your next turn"
  (Meditate, Chronatog) is spent on an extra turn, which is the next one.
- ✅ **CR 702.179d: speed goes up by a trigger**, once a turn, that waits on the stack and can be countered.
- ✅ **CR 615.12: what can't be prevented still costs the counter** (Oathsworn Knight, Polukranos, Unchained, the Phantoms).
- ✅ **CR 702.1c: "if it has hexproof" hands on the variant it has** (Soulflayer, Urborg Scavengers: `GainKeywordsOfCards`).
- ✅ **CR 731.2i: a mutated pile transforms by its double-faced cards**, wherever in it they are. CR 702.22i: an effect that blocks one of a band blocks the band. CR 116.2e: discarding a Circling Vultures is a special action.
- 🔎 Dry: 27 questions on counters and locks, 24 on Eye of the Storm, Shared Fate and their like, 24 on hands, worlds, orbs and who wins; a census of cards sharing a line and not its encoding (all of its real rows are in
  `commander_texts`); the client's boards, menu and lobby on a software-rendered screen.

## CLAIMED 2026-12-28 (`modern_decks` two-hundred-sixty-third, `01WRuXc5Pi` routine)

Pod seeds 37800-37899; tests `recent_b::bench_*`; new `meta_sweep` relations in `meta_sweep_parts/bench_*.rs`.

## LANDED 2026-12-28 (`modern_decks` two-hundred-sixty-second, `01WRuXc4Sp` routine) — a card is what is printed once it has left

Claimed: pod seeds 37700-37799; tests `recent_b::{desk_a..,playtest_z}`, `core_rules::cr_recent62`. Relations in `meta_sweep_parts/{earlier,refusals,arrangements}.rs`.

- ✅ **CR 728: a restarted game deals the printed cards** (Karn Liberated). A Clone, a face-down, a transformed, a melded or a mutated permanent stayed what it was, a spell's copy became a card, Attractions,
  Contraptions, schemes and planes were shuffled into the deck. The starting player is the one who restarted and skips their draw in a duel; a shared life total starts over; emperors, ranges, deploy, ante,
  a person's mana setting and the decks beside the deck carry over (`cards_of`, `teams_at_the_start`). What Karn deploys enters: a planeswalker died, and nothing triggered.
- ✅ **CR 730: a subgame** starts at the format's life, with the teams, the variant and the commanders of the main game, and a random player first.
- ✅ **CR 708.9, 712.6a, 718.3, 400.7: a spell off the stack is the printed card, whatever took it** (`CardInstance::leave_the_stack`): a face-down, prototyped, disturbed or kicked one sent to a hand, a library or exile.
- ✅ **CR 400.7: what was written on a permanent goes with it**: a Siege's mode (it came back with the old mode and the new one; a Clone of one too), a Licid that was an Aura, Primal Clay's size, a Food made of a
  creature card, an overload's "each", the sacrifice a spell was cast for, a keyword or a type a spell gained.
- ✅ **CR 702.103b: a bestowed creature is an Aura** to whatever counts, moves, finds or hears Auras (Kor Spiritdancer, Siona, Fumble, "target Aura"): `is_aura_now`, `is_enchantment_kind`.
- ✅ Vren counts a creature exiled by any effect, not by a death replaced alone.
- ✅ **CR 303.4, 301.5: "enchanted" is an Aura on it, "modified" an Equipment or one's own Aura**, not whatever is attached and an enchantment, or an artifact, by an Enchanted Evening or a Mycosynth Lattice.
- ✅ **CR 400.7: a permanent that comes back did nothing this turn**: not tapped, not attacked "on its own turn", nor dealt or been dealt damage (`forget_damage_history`). An airbent card costs what it says once back in a hand.
- ✅ **CR 115.7a: "change the targets" is all of them or none** (Goblin Flectomancer; `ChangeTargetsOfSpell`).
- ✅ **CR 608.2c: one verb is one event.** "Destroy X and Y", "exile / return .. and .." were two steps, so the first of the two never saw the second go (a Blood Artist dying with another creature), and "one or
  more" heard two batches: 47 cards say it with `shortcut::both`, the frozen ones in `commander_texts` (`one_verb`). "Destroy up to three target creatures" (every `ApplyToTargets` that only moves its target, some
  260 cards) was one after the other too: `effects/at_once.rs`, in Commander games as `ForEach` is.
- ✅ **CR 603.7: "sacrifice / exile / return them at the beginning of the next end step" is one delayed trigger** for all of them (some 180 cards), not one each: one batch to "one or more", one thing to respond to,
  and what a mass flicker returns enters together (Eerie Interlude's Soul Wardens). `effects/at_once.rs`: `join_delayed`, `delay_return_from_exile`, in Commander games. Left: Semester's End (its counters are one each).
- ✅ **CR 115.7: a later target slot is repointed among its own candidates**; "target player and target creature" offered slot 1 the players of slot 0, so Redirect moved only the first.
- ✅ **CR 615.8, 614.9: "the next time damage would be dealt" is all of one event**, a combat damage step or one sentence: Glarecaster, Awe Strike, Mirrorwood Treefolk, Kill-Suit Cultist, a Circle of Protection
  and Desperate Gambit were spent by the first of two simultaneous hits (`drop_spent_one_shots`). Glarecaster's two halves are one charge.
- ✅ Rows of INCOMPLETE_CARDS: Whispersteel Dagger covers creatures that die later that turn (`CastOneFromGraveyardThisTurn`, on the turn's graveyard grants), Rescue from the Underworld returns both at once,
  Damping Engine is paid once a turn, Romulan Bird-of-Prey reads whether it is a creature, Sylvan Library knows what was drawn, Comeuppance covers a later planeswalker, a stolen Stalking Leonin has no quarry.
- ✅ **Archenemy: 72 schemes there were none of** (`decks::schemes_b`, tests `recent_b::schemes_b`): the 2010 set's other half and Duskmourn Commander's; "the last two
  schemes" was said of a list without them. A scheme's statics and triggers work from the command zone wherever a plane's do (`command_zone_abilities_active`), and a static that lasts a turn or until your next
  one scales damage and doubles lands' mana (`all_emblem_statics`). New: `LockUntilYourNextTurn`, `SetSchemeInMotionAgain`, `NextSchemesSetInMotion`, `MayTapTotalPower`, `EventScope::ChosenPlayerTargeted`.
  An abandoned scheme is a new object. `Selector::ControlledBy` with an X in its filter matched nothing.
- ✅ **CR 608.2c: "Destroy target creature. Its controller …": 47 more cards did the second sentence first** (a Soul Warden saw what replaced her enter; Nature's Claim). What a permanent was (attacking, tapped,
  damaged, whose) is known after it left. `a_removal_pays_last_and_one_search_is_one` finds the next one.
- ✅ **CR 603.2c: what one sentence exiles is heard leaving once** ("one or more"), and "for each opponent, exile up to one", airbend several and phase out several are one instruction (`at_once::over_all`).
- ⚡ `structural_audit::every_audit_gate_holds`: the gates that read the source took 674 s of CPU, now about 200: a brace matcher shared by 21 scripts (`scripts/rust_blocks.py`), and three scans that read a
  file once per card.
- ✅ Temple of Khonshu (always tapped: no card is a Dimension yet), Land Station.
- 💡 **The relations that paid ask a card that left what is still written on it:** `reprinted` (its definition), `fresh` and `reentered` (every other field), `restarted`, `remanded`. ⚠ A card's definition is
  written with `bake_grant`, never `definition_make_mut` or `set_definition`, unless it is a token or a copy that says so: only a baked one is taken back.
- 🔎 Read over the whole catalog and dry since: `witnessed`, `overheard`. Left: Silver Surfer (its lands return tapped, so it goes card by card). Dry: `yesterday`, `spent`, `secondcombat`, `richer`, `pinned`, `unmoved`, `renamed` (a fortieth of the catalog each). `conferred`, `baked`, `armed`, `emblemed`, `spelled`: what is left is a scope that no Equipment, Aura or emblem
  has (an Equipment lending "whenever a creature you control deals combat damage", "when this leaves"; an emblem hearing a spell deal damage).
- 💡 **Next, unclaimed: Vanguard (CR 902).** 98 avatars aren't in the game (29 of paper's, 69 of Magic Online's; `vanguard.rs` has eight and the shape), and no variant deals them. Schemes left approximate:
  Bow to My Command asks the active opponent alone for creatures (its whole team may tap); Dance, Pathetic Marionette's revealed creatures wait in exile.
- **Gates**, on the merged tree: card programs 31,934 / 0 strict, `core_rules` 4,476 / 0 with the audit gates, `suite.sh engine` 1,816 / 0 with the precon sample (on the merge of `86352848`, as are 30 more Archenemy pods; release-fast typecheck clean); client 616 / 0, its opening-hand prompt and settings seen on a screen (not the watcher's Pause);
  release-fast typecheck clean. Pods with debug assertions and strict answers: seeds 37700-37719 plain (120 games), 37720-37799 with persons playing listed plays (272), 37720-37789 as Archenemy with every
  scheme (140): 0 panics, 0 stalls. Not run: `--bench`, clippy.

## LANDED 2026-12-28 (`modern_decks` two-hundred-sixty-first, `01WRuXc5hp` routine) — the same card by another door, and abilities lent out

Claimed: pod seeds 37600-37699; tests `recent_b::{thin_ice_a..f,playtest_y}`. The fewest-tested mechanics (forecast, epic, ripple, gravestorm, offering ..) were asked first:
**one question found the class** (a Clone of an Etched Oracle caught no sun), and the relations written after it found the rest. `meta_sweep_parts/{copies,nought}.rs`:
`mimicked`, `homecoming`, `faced`, `doorway`, `struck`, `conferred`, `baked`, `armed`, `emblemed`, `spelled`, `nought`.

- ✅ **CR 707.5 / 616.1c: a permanent that enters as a copy is one before anything else about its entry.** Its "enters with" counters were counted off the Clone: no Triskelion, modular,
  sunburst, converge, bloodthirst, devour or graft copy had any, and the 0/0s died.
- ✅ **CR 616.1f / 614.12:** a Vesuva pays for its Lotus Vale, a Metamorph for its Mox Diamond (`copy_entry_refused`), and a Clone of Xantcha is an opponent's.
- ✅ **CR 712.14: entering back face up isn't transforming** (Cult of the Waxing Moon, Norn's Inquisitor heard Fable of the Mirror-Breaker come back).
- ✅ **CR 715.3b: an Adventure has none of the creature's text**: Stoke Genius cost less for Hearth Elemental's graveyard (`half_spell_probe`).
- ✅ **CR 608.2h: a delayed "when that creature dies", "whenever a creature you control dies this turn"** reads the creature as it was (`keep_dead_lki`): Infested Thrinax, End-Blaze Epiphany and
  Rushed Rebirth read the card in the graveyard, without its counters and pumps, and a Clone as a 0/0.
- ✅ **CR 603.10a / 113.1a: an ability lent to a creature looks back like a printed one** (`departed_listeners`): Agent of the Iron Throne's commander didn't see itself die, nor what died with it. A
  lent "whenever you attack" was never heard.
- ✅ CR 122.6: loyalty counters on a token planeswalker are put on it. CR 702.59a: recover hears your creature die under another player's control. A Copy Enchantment of Oubliette taps what comes back.
- ✅ **CR 114.4: an emblem hears an opponent's step** (Sorin, Solemn Visitor's never did a thing); `thin_ice_e` asks every kind of emblem trigger, 52 rows.
- ✅ **CR 400.7a: a permanent keeps until end of turn what its spell gained** (Tyvar Kell's haste); a grant to a spell that was countered no longer waits for its next cast.
- ✅ **An Aura or Equipment that lends "whenever a permanent (artifact or creature, ..) dies"** hears its bearer die, and one that lends "another creature" or "an opponent's" doesn't (`hears_its_bearer_die`).
- ✅ **CR 603.3d: a lent cast trigger that "triggers only once each turn"** (Folk Hero) drew for every spell. `thin_ice_f` asks 56 cards that lend an unusual trigger.
- ✅ `gen_factory_lists.py` keeps a card on the list it was moved to by hand: a rerun made Pizza Parlor legal and Penance Stare a test card.
- ✅ Five promo cards, `decks::playtest_y`.
- 💡 **OPEN, no card needs it today:** an emblem or a static's grant hears no `Attacks` scope but its bearer's and `OpponentControl` (`ControllerAttackedByOpponent`, `AnyPlayerAttacks`, `YouAttackedPlayer`);
  an Equipment's "when this creature leaves the battlefield" is silent on a bounce or an exile; "one or more" and the colours of mana spent aren't told to an emblem.
- 🔎 Dry over the catalog: `nought` (0 rows of 38,000), `struck`, `doorway` and `homecoming` once the above was in. `conferred`, `baked`, `armed`, `emblemed` and `spelled` over the catalog too: what is left is the OPEN row, or the card's (a Licid, a card that hears from the graveyard).

## LANDED 2026-12-28 (`modern_decks` two-hundred-sixtieth, `01WRuXc5yS` routine) — a spell on its way to the stack, and the engine cut where it was one piece

Tests `recent_b::leftovers_{a,b}`. Pod seeds 37500-37599 claimed.

💡 **The method: two routes to one thing.** List what one route calls and the other doesn't (a script over the function bodies), then read the difference. Casting from the hand against every other
way of casting, combat damage against the rest, a land from the hand against one from the graveyard: each had a hole. A static read only in noncombat code, or a flag spent only by the hand path, is a lead by itself.

- ✅ **CR 202.3e: a mana value asked as a spell is announced counts its X** (`scratch.announcing_x`, read by `face_view_of`): Lurrus, Thryx, protection from a mana value (Haktos), and
  `mana_value_lock` for Void Winnower, Lavinia, Angel of Eternal Dawn, Sanctum Prelate, Living Breakthrough. The locks ask the **face** cast (`spell_announced`): Stomp is two, a face-down spell nothing.
- ✅ **CR 601.3b: "as though it had flash" is for every way to cast a spell** (`timing_bars`): under a Leyline of Anticipation nothing evoked, overloaded, face down, foretold, disturbed, in exile, nor a sorcery half
  could be cast at instant speed. Teferi's "sorcery spells" let creatures in.
- ✅ **"The next spell you cast this turn"** (Quicken, a granted convoke or improvise) is spent by the next one however it is cast (`spend_next_spell_grants`), not by one from the hand alone.
- ✅ **CR 601.3, 205.4e: "cast only during combat", ".. before blockers", a legendary sorcery's legend** bind a flashback, an escape and an alternative cost (`cast_window_open`).
- ✅ **CR 613.7: a keyword lost until end of turn is lost at a timestamp.** What gained indestructible after a Shadowspear didn't have it, nor an Equipment's hexproof. "Loses hexproof" takes "hexproof from blue".
- ✅ **"If a card was put into exile this turn"** (Ennis, Ashiok's Nightmares) is counted by the zone (`CardPile::arrivals`); Rest in Peace, a hand, hideaway and most of a library weren't. Ranar hears a hand exiled face down, and a plot.
- ✅ A mana value read off a library or graveyard is `zone_mana_value` (split cards, Rooms) in some twenty effects; "each opponent" of a source that has left is its ability's controller's, not seat 0's.
- ✅ **Rescue Retriever** shields attacking Soldiers in combat. City in a Bottle, Cornered Market and a land's own mana cost hold for a land from the graveyard.
- ✅ **CR 601.2f: what a spell's targets do to its cost reads every target, on every way to cast** (`Aims`): Killian, Spellwild Ouphe, Head of the Class and "costs less if it targets" read the first; Battlefield
  Thaumaturge counted one; strive, Hinata and Terror of the Peaks' life were billed from the hand, the command zone and an alternative cost alone.
- ✅ **One total cost for every way to cast** (`settle_cast_cost`, `printed_cost_cuts`): Dargo's and Torgaar's cut for what an escape sacrificed, a waterbend, Hatred's X life, the colours an X may be paid in.
- ✅ **What mana says of the spell it pays for** (Cavern of Souls, Path of Ancestry, Opal Palace, Pyromancer's Goggles) holds for a foretold, plotted, retraced, escaped, impulse-cast and madness spell: every payment tells
  `note_cast_payment_riders`, `finalize_cast` does the rest. So is "as you cast this spell" (Draconic Roar) asked there.
- ✅ **CR 700.2a, 601.2b: modes chosen as a spell is cast** are named by a flashback, an escape, a foretold, plotted or lent card too (`cast_naming_modes`): Cryptic Command did one thing, a Spree its first for nothing.
- ✅ **CR 118.9: a flashback, a foretold and a plotted card take additional costs** (`FaceGrant::Flashback`, `cast_kept`): a kicked Burst Lightning, a delved Treasure Cruise under Snapcaster Mage.
- ✅ **CR 601.2c: as many targets as it asks for** (`miscounted_targets`), and none for a spell that names none, out of any zone. A chain spell's copy is "copied" (Archmage Emeritus).
- 💡 **`WATCHED=1 meta_sweep flashback|zone|escaped|plotted`** seats permanents that hear, tax and discount beside the spell: 2,337 rows at first, all but a handful read against the card since.
- ✅ **CR 700.13: a triggered ability that targets an opponent, or what is theirs, is a crime**; so is an ability whose second target is, and a reinforce. A card of theirs outside a graveyard isn't.
- ✅ **Tallies off the events**: a counter put on something this turn (Wakka, by proliferate), oil activity (anyone's oiled permanent), "destroyed by an opponent" (Cobra Trap, Karmic Justice, by any verb that destroys).
- ✅ Tempt with Mayhem's caster's copies resolve first; the foes of a friend-or-foe spell sacrifice at once.
- 🔧 **`run_effect_body` is 47 functions** behind `effect_arms::arm_group`, and **the pod's deck lists are the crate `crabomination_decks`** (PERF, "the effect match cut in 47").
- ✅ **CR 113.2c: what a card has and was given too is two abilities, and its player uses either** (`two_costs.rs`, `escape_extra.rs`): Snapcaster Mage on a Faithless Looting ({R}), Tectonic Reformation on a cycling
  land, Lorehold's miracle, unearth, mayhem, sneak, madness, two escapes (Uro under Underworld Breach), two alternative costs it was given (Henzie, Fist of Suns), both landcyclings of Igneous Pouncer. The cheaper payable
  one unasked; a person is asked where more than mana tells them apart. For good, a keyword whose instances each work is another instance (`Keyword::join`): annihilator, prowess, toxic.
- ✅ **CR 607.2: what a lent escape exiles isn't "exiled with" the spell** (Abdel Adrian made a Soldier of each, Lumbering Battlement +2/+2). A buried card with several things to do has a row for each (`keyword_ways`).
- ✅ **One road out of the graveyard** (`cast_out_of_graveyard`, nine copies of it before): refused, or stopped to ask, the card lies where it lay. An alternative cost, a modal back, mutate and a lent Adventure left it in hand.
- ✅ **CR 702.103b: a bestowed permanent is an Aura to whatever asks** (Siona, Kor Spiritdancer, Bruna, Consecrate Land), and it, an attached reconfigure Equipment and an impending Overlord are no creatures to a static
  read while the layers are gathered (`set_aside_as_creature`: Overwhelming Splendor, Blazethorn Scarecrow).
- ✅ **A land tapped for mana is what it is now**: Crypt Ghast under Urborg, Nissa under Yavimaya. ⚠ `requirement_matches_card` reads the *printed* card: for one on the battlefield ask `evaluate_requirement_static_on`.
- ✅ CR 120.1: nothing deals damage to a permanent that is no creature, planeswalker or battle. "Or pay {3}{B}", strive's asking and a graveyard counting itself, on a flashback. A sleeping play permission
  (`MAY_PLAY_DORMANT`) crashed every view of the table.
- 💡 **What a bot never weighs, held against what the engine offers** (`meta_sweep unbotted | shunned | spurned | hoarded | sided`: cards, ways to play one, zones a permission opens, the one card in hand two rounds later,
  whose thing each target is). It found the rows below; all of it for Commander seats only. ⚠ A switch in `EvalWeights` that a duel profile leaves off is off in the pods too: gate on `commander_game()` beside it.
- ✅ **Pods: a permission to play a card was never used** (`may_play`, a duel switch): Hostage Taker, Gonti, Thief of Sanity and some forty more; a land so granted out of a graveyard. Nothing was ever plotted, reinforced or bloodrushed.
- ✅ **Pods: whom an Aura is for** (`server/aura_side.rs`): Presence of Gond, Spawning Grounds, All That Glitters and sixty more went on an opponent's permanent, Hold for Ransom on the caster's. One that helps some hosts and
  cripples the rest goes by the host (Bonds of Faith); "enchant land" finds a land.
- ✅ **Pods: a commander is cast every way a card in hand is** (`commander_ways`): The Prismatic Bridge, a multikicked Batroc, bestow, a lent convoke; an {X} commander sizes its X.
- ✅ **Pods: bites were refused as gifts to an opponent's creature** (`slot_is_for_them`: Nature's Way, Domri's Ambush, twenty-odd sorceries). X is a target's mana value (Entrancing Melody), as many as there are (By Force, Selective
  Snare), the cards to give up (Haunting Misery), or only a discount (Torgaar, Dargo). Khalni Hydra's pips count.
- ✅ **Pods: an instant is weighed against the combat it would decide** (`combat_ability::is_combat_spell`): Turn to Frog, Glorious Charge, Celestial Flare.
- ✅ **Pods: what the evaluator didn't count was never cast** (`turns_to_come`, `is_noop_cast`'s signature): an extra turn (Time Walk, Expropriate), a goaded creature (Disrupt Decorum), an opponent's missed step, the crown.
  Final Fortune *was*, and lost its caster the game (`pact_guard`). A token copy goes for the best permanent on the table and never for a legend it has. What takes the blockers away is cast for a lethal swing (`lethal_swing`).
- ✅ **CR 730.2: a subgame's cards are worded once.** A Commander game's subgame edited each card's Commander text a second time: a panic beside Thunder Brute or Parallax Nexus (pod seeds 37516, 37517), a lost trigger elsewhere.
- 🔎 Duels have the same holes in `polarity_misaimed`, `target_polarity_misaimed` and `is_beneficial_aura`; left alone while their nets are as trained.
- 💡 New sweeps: `meta_sweep doubled | second | guised`, `ASK=2` (a person who pays by hand), and `burnt | shrunk | given | raised | flickered`.
- 🔎 Dry: statics behind a "while" wrapper (66 variants, every reader peels), emblem statics (27), a direct `tapped = true`, a shuffle or a counter that goes round its door, a seat that defaults to 0, a second copy of each static (`second`), a push into a zone round its door.

## LANDED 2026-12-28 (`modern_decks` two-hundred-fifty-ninth, `01WRuXc3oC` routine) — the same thing done another way, and what a label says it costs

Claimed: pod seeds 37400-37499 (and 38000-38059); tests `recent_b::{states_a,playtest_w,play_ways}`. Relations in `meta_sweep_parts/{states,ways,printed,carried}.rs`: `turned`, `anew`, `nextday`, `minus`,
`snuffed`, `shut`, `fees`, `sized`, `grown`, `hueless`, `grounded`, `ways`, `barred`, `labelled`, `tagged`, `offered`, `permits`. **Those that ask the same event or cast by a sibling path paid;
those about what a permanent has been through were dry.**

- ✅ **CR 118.12, 603.2e: a card exiled by a cost, off the stack or off a library is heard** (`game/exile_watch.rs`: Ketramose, Laelia, The War Doctor, Rakshasa Vizier).
- ✅ **CR 702.29e: landcycling is cycling** (Stabilizer, Fluctuator, New Perspectives, cards cycled this turn): `cycling_is_shut_off`, `pay_cycling_mana`, `discard_to_cycle`.
- ✅ **CR 601.2f by every way to cast:** a face-down spell and a disturbed back meet Sphere, Ugin and Trinisphere; a bestowed one is an Aura (Thalia, creature-only mana, Steel Golem;
  CR 702.103b); life paid for a Phyrexian pip and a {2/G} paid {G} count for what mana they are under a Trinisphere (`pay_phyrexian`, `mono_hybrids_settled`).
- ✅ **CR 601.2c:** a Flagbearer is chosen whatever the cast; an alternative cast checks every target. **CR 601.3:** Meddling Mage stops an Adventure creature out of exile.
- ✅ **CR 613.4c:** a perpetual +N/+N is over a base size set later. **CR 704.5p:** gear that was gear for a Bludgeon Brawl falls off after it (`made_equipment`).
- ✅ Bloodthorn Flail's discard owes the activation tax, and a person picks it. "Tap N" costs remember what was tapped (`remembers_tapped`).
- ✅ **The price offered is the price taken.** `cast_price`, `priced_ability` (`game/ability_cost.rs`, the total `activate_ability` pays) and `equip_price` write every label: ways to cast,
  flashback, disturb, harmonize, mayhem, evoke, split halves, activated abilities, equip. `KnownCard::price` puts a gold chip on a hand card that costs other than it prints, and the
  command-zone badge knows more than the commander tax. `labelled` and `tagged` hold it over the catalog; their rows left are X, emerge and a target's own discount.
  The hand menu's morph, bestow, prototype, Adventure, foretell and plot rows are `KnownCard::way_prices`; a loyalty cost shows Carth's [+1] (`loyalty_cost_paid`).
- ✅ **What the engine takes from a seat is offered to a person** (`meta_sweep offered`, `CRAB_POD_LISTED`; tests `play_ways`): a flashback or harmonize lent until end of turn
  (**a Snapcaster's spell could not be cast from the client at all**), Scotty's beam, Kaito's abilities on the turn he is no planeswalker, abilities of buried cards and of planeswalkers at "X
  target creatures" or "mana value X", X = 0 where a token has it, X tapped or exiled (Secluded Starforge, Osgir). What Sen Triplets and Xanathar let you play is a play way of its own (`WayZone::{TheirHand,TheirLibrary}`),
  a commander's lent cost (Fist of Suns, Dream Halls) another. So is a land Kagha or Coram digs up, and a spell whose X can't be 0
  (Mind Grind). `permits` asks it of whatever a card lets a seat play from any zone; neither relation has a row left. Twinning Staff and Mirrorpool name a spell on the stack.
- ✅ Doc Aurlock's plots cost less from the hand, not off the library as Fblthp has it (CR 702.170a, `plot_total`).
- ✅ Eleven cards, `decks::playtest_w`. Statics for them: `NoAlternativeCosts` (Htbr; CR 118.9), `ControllerIsFlagbearer`, `ControllerBargainsAnyPermanent`; `R::{Bargained,ExiledByWarp}`.
- ⚠ An Aura or a "creature you don't control" Aura the sweep hangs on your own creature falls off at the first state-based check: `ways` rows of an Aura going are that.
- **Gates**, on the merge of `2d030e1f`: `scripts/suite.sh` 31,748 card tests, 4,825 in `core_rules` and the other crates (goldens, digests and audit gates in it), 1,816 in the engine half
  with the precon sample, 0 failed; client 613 / 613; release-fast typecheck clean on stable; clippy (nightly, libs and bins): nothing new. Debug-assertion pods, strict answers: seeds 37402-37406
  with every view projected, 37422-37426 with the run's cards dealt in, 37442-37446 conceding, 37450-37497 and 38000-38059 `LISTED`: 0 panics, 0 stalls. **Not run:** `--bench`, the running client on a screen.
- 💡 What `preview_gaps.py --all` has left is acorn and playtest text that needs a mana symbol ({Z}, {L}, {C/P}), a guild, a booster or a real-world fact.

## LANDED 2026-12-27 (`modern_decks` two-hundred-fifty-eighth, `01WRuXc4yR` routine) — a spell cast as an effect resolves is a spell, and what a person could not activate

Claimed: pod seeds 37300-37399; tests `recent_b::cast_midway_a`. Relations in `meta_sweep_parts/{partly,carried}.rs`.

- ✅ **CR 709.3a / 712.11b / 715.3a: "you may cast that card" is any face of it** (`CastWithoutPayingImmediate` and its kin, 125 cards: Stomp off an exiled Bonecrusher Giant, Tibalt off a
  Valki), paid ones by that face's cost, a copy by a copy of the whole card. **"Cast a [..] spell from among them", "if it's a [..] spell"** is asked of the face:
  `SelectionRequirement::CastAs`, written `shortcut::castable_as(what, fits)` in both the choice and the cast (18 cards). A headless seat casts fronts alone.
- ✅ **CR 118.8 / 118.9d: a cast an effect makes may be kicked** (`game/midway.rs`): kicker, "and/or", multikicker, buyback, entwine, replicate, squad, offspring, action kickers, casualty,
  bargain; on cascade, discover, suspend and "any number of them" too, and off a Bolas's Citadel. The dearest the mana allows leads, which is what a bot takes; what costs a permanent comes last.
- ✅ **CR 707.12: a copy is made, and cast, where its card is** (exile, graveyard), not from the hand; "copy it, then you may cast the copy" (`CopyCardAndCastFree`, 17 files) and the two that
  copy several ask their caster whether and at what.
- ✅ **CR 601.2c: a kicked spell with a second target could not be cast by a person at all** (Jilt, Orim's Thunder, Magma Burst): the first was asked for, and the cast refused. **An entwined
  one asks each mode's** and checks each against its own mode (`Effect::entwined`); the bots aim both.
- ✅ **CR 602.2b: an ability of two targets was refused a person** (Brass Squire, Goblin Welder, Soul Conduit, some 45): the client sends the one clicked. An optional second was never offered.
- ✅ **CR 606.4: an ultimate of several targets was lit at any loyalty,** and refused after it had asked (Sorin, Oko's -5, Jace).
- ✅ **CR 601.2b: "target card with mana value X" in a graveyard** is asked for before X and names it (Lazav, Geth, Likeness Looter). The largest X beside a graveyard target was never paid for:
  70 was offered on five mana (`settle_target_ask`).
- ✅ **CR 601.2d: a division among one group of targets is announced** (Rhino, Terrible Trampler), and one whose total the cast decides (Shatterskull Smashing); a target gone took no share with it.
  "Earthbend 3, then earthbend 3" put both on the land that was left (Cracked Earth Technique, Dai Li Agents).
- ✅ **A spell Kess, Karador, Lurrus, Gisa and Geralf, Serra Paragon or Rivaz lets a player cast from the graveyard was never offered to a person** (`zone_plays.rs` knew Muldrotha's kind
  of permission alone; it asks `buried_grant` now). **CR 601.2f:** a spell is lit if some target makes it payable: one of any number (strive), or the one it costs least at (`cheapest_aim`).
- 🔎 Dry: `stacked` (an ability activated twice in a row, 20 rows, all its discards and once-only text).
- 💡 `meta_sweep carried` plays the client's part: it is the relation that found what no bot could. ⚠ Its rows for a modal spell sent without a mode, and an X named by a target on the
  battlefield, are its own: the client asks for both itself.
- ✅ **CR 601.2c before 601.2h: casualty and bargain may sacrifice what the spell is aimed at** (it was refused); a kicker's sacrifice paid midway
  is the caster's pick; Spellweaver Volute's copy is cast by its controller, who then says where the Aura goes.
- Gates: rules half 31,670 card tests + 4,825/4,825 (strict); pods 37300-37383 (2-6 seats, person / listed / fuzz), 0 panics; `release-fast` typecheck.

## LANDED 2026-12-27 (`modern_decks` two-hundred-fifty-fifth, `01WRuXc3y8` routine) — a permission is for every face and every payment, and a person is asked for the targets the client left out

- ✅ **CR 601.2c: a cast sent without its targets asks a person for them** (`game/next_target.rs`). The client knew only what a card's front aims at: **a targeted Adventure (Stomp), a pitched Force of Will, a cleaved
  or prowled spell went out aimless and was refused**, a spree asked for a target if any mode had one, and an aftermath, right, fused or escaped spell of two targets went without the second.
- ✅ **CR 118.9 / 601.2b: a spell cast by a permission is paid for like one from the hand** (`game/lent_cast.rs`): kicked, bought back, overloaded, evoked, convoked, bestowed, morphed … from the graveyard, exile and the library's
  top. 62 pairs of payment and zone were refused (`recent_b::pay_anywhere` is the matrix); a person's menu lists them (`play_ways.rs`).
- ✅ **CR 709.3a / 712.11b / 715.3a: a permission is for every face that is such a spell** (Petty Theft under Kess, no Stomp under Karador), an escape something gave a card for each face (Underworld Breach on Ice), and
  **a cascade, discover, Possibility Storm, Etali or Kaya's emblem too** (`game/free_face.rs`): Stomp off a Bloodbraid Elf, never Tibalt off Valki (CR 702.85a). Bots settle each face.
- ✅ **CR 702.102: fuse** — a person was never offered a fused spell with targets; each half's targets are checked against that half; from the hand only.
- ✅ `GameAction::{target_slot, add_target, x_slot}` replace the client's lists of casts by hand; each list lacked some (a right half off `PlayWay::aimed`, X of a kicked spell).
- ✅ **`CRAB_POD_LISTED=1` asks whether that way of playing the card is listed**, not only the card: spree cards were offered by their cheapest mode alone (Requisition Raid with no artifact in play), cleave by the uncleaved target.
- ✅ **A person was never offered the plain graveyard cast under Kess, Karador, Lurrus, Chainer or Noctis** (`game/zone_plays.rs` read Muldrotha's list alone), nor a creature spell payable through Castle Garenbrig or Secluded
  Courtyard (the hand-tapping payment said "not enough mana"; it says to tap now), nor a commander for its other cost alone, a "choose one or both" by its second mode, a strive at one target, a spell whose picked aim is taxed.
- ✅ **CR 702.42a: entwine** gives each mode as many targets as it names (Blinding Beam). ✅ "X target cards" can't be declined short of X (Shattered Crypt).
- ✅ **Illusionary Mask did nothing for one who was asked**: the colors an activation was paid in were lost at its first question (`ResumeContext::Trigger::mana_spent_by_color`).
- 🔧 **Two pod modes that play as the client does**: `CRAB_POD_BARE=1` tries a person's casts with the targets the client leaves out, `CRAB_POD_LISTED=1` asks a person's own view for that way of playing the card from that zone,
  and says why not. Pair them with `CRAB_POD_PERSON=5 CRAB_POD_SALT=95`: every row above came from them, and the last 440 games have none.
- ✅ **A person was never offered the plain graveyard cast under Kess, Karador, Lurrus, Chainer or Noctis** (`game/zone_plays.rs` read Muldrotha's list alone), nor a creature spell payable through Castle Garenbrig or Secluded
  Courtyard (the hand-tapping payment said "not enough mana"; it says to tap now), nor a commander for its other cost alone, a "choose one or both" by its second mode, a strive at one target, a spell whose picked aim is taxed.
- ✅ **CR 702.42a: entwine** gives each mode as many targets as it names (Blinding Beam). ✅ "X target cards" can't be declined short of X (Shattered Crypt).
- ✅ **Illusionary Mask did nothing for one who was asked**: the colors an activation was paid in were lost at its first question (`ResumeContext::Trigger::mana_spent_by_color`).
- 🔧 **Two pod modes that play as the client does**: `CRAB_POD_BARE=1` tries a person's casts with the targets the client leaves out, `CRAB_POD_LISTED=1` asks a person's own view for that way of playing the card from that zone,
  and says why not. Pair them with `CRAB_POD_PERSON=5 CRAB_POD_SALT=95`: every row above came from them, and the last 440 games have none.
- ✅ Confusion in the Ranks and Necrotic Plague target; Secret Arcade's and Biotransference's spells change type for everyone; uncalled coins; Fortune's saddler; Panglacial Wurm offered to a person and a pod bot; Dina's Guidance,
  Mind Bend, Whim of Volrath, Crystal Spray, Dream Cache and Dark Tutor choose as they resolve (CR 608.2d).
- ✅ The open "reload mismatch" (seed 36739) was the probe's: it answered fewer questions than the game had asked. `CRAB_POD_RELOAD_DUMP` writes both sides of a difference.
- 💡 A lent spell with both convoke and delve is offered with one of them at a time. Bolas's Citadel takes no kicker. A permission's kicked or overloaded casts aren't among a bot's candidates.

## LANDED 2026-12-27 (`modern_decks` two-hundred-fifty-seventh, `01WRuXc4x2` routine) — what happens at once, and costs paid too late

Claimed: pod seeds 37200-37299; card file `decks::playtest_v`; tests `recent_b::together_{a..}`. Relations in `meta_sweep_parts/together.rs`.

- ✅ **CR 603.10a: "whenever you sacrifice [another] permanent" sees what was sacrificed with it** (Juri, Mayhem Devil, Gixian Infiltrator, Zodiark: 142 triggers;
  `co_departed_listener_candidates`). An Equipment's own ability looks back too (Tarrian's Soulcleaver), "those creatures" of a trigger that left with them are bound
  (The Skullspore Nexus made a 1/1), and a card in the graveyard only since then hears nothing (Bridge from Below, Soul Shredder).
- ✅ **CR 603.10: the second of two targeted triggers off one event read printed power.** Choosing the first one's target dispatched `BecameTarget`, whose end cleared
  `died_card_snapshots` for the rest of the batch (Stalking Vengeance, Death's Presence, Beifong's Bounty Hunters). The push holds them over it.
- ✅ **CR 704.3 / 603.10a: a watcher killed by the same state-based check hears the others** (Blood Artist, Judith, Syr Vondam beside a Bear under a Pyroclasm, in
  Commander games): its own aimed death trigger was put on the stack first and cleared the batch's record. `hear_targeting` keeps `died_card_snapshots` over its dispatch.
- ✅ **CR 603.2 / 704.4: what killed it, it heard** (`departed_listeners.rs` hears damage to a player, tokens, mills, scries, discards and cards leaving a graveyard,
  by the live walk's own rules: Darien, Flameblade Angel, Dragonborn Champion). ⚠ Not "put into a graveyard from anywhere" (Sefris ruling). Ob Nixilis, Captive
  Kingpin answered any loss as he died. A dead listener's trigger knows "that player" (`actor` was `None` in six look-back lanes).
- ✅ **CR 603.3b: triggers off a cast are stacked in turn order**; on an opponent's turn seat 0's went below everybody's (`fire_spell_cast_triggers`).
- ✅ **CR 400.7: Jace, Vryn's Prodigy, Nicol Bolas, the Ravager, Huatli and Vorinclex killed in response to "exile him, then return him transformed"** stay dead.
- ✅ The state-based board fold read live statics, which no write to the battlefield announces: a Domestication that lost its abilities tripped its audit.
- ✅ **A death trigger's filter reads the last-known power** of the dead and of its source (`trigger_subject_lki`; Drizzt under an anthem).
- ✅ **CR 400.7: a source that died with the trigger's subject is not found** (Magus of the Bridge exiled itself out of the graveyard, Squirrel Sanctuary came back):
  `SOURCE_GONE` from the push. An Aura that went the way of its host is (400.7f).
- ✅ **CR 614.12a: cards returned together each count the others** (`count_entering_together`: two Golgari Grave-Trolls).
- ✅ **CR 702.167a: "Exile this artifact" is craft's cost.** It stayed on the battlefield until the ability resolved. Necrotic Ooze, Trazyn, Thranduil and Agatha's Soul
  Cauldron skipped every "Exile this:" ability (Perilous Vault), taking the flag for a graveyard's.
- ✅ **"Put a counter on it. If you do / when you do" where none goes on** (`shortcut::if_counters`: 14 cards), and "you may search. If you do" where nobody may
  (`Predicate::CanSearchLibrary`, `optional_offer_forbidden`): Prishe's Wanderings, Elfhame Sanctuary, Trench Gorger, Unlucky Cabbage Merchant.
- ✅ `scripts/list_drift.py`: Penance Stare was fenced off as a playtest card and six of Nauctis' as Arena's own; all are in paper sets now.
- ✅ **CR 603.6c / 603.10a: "exiled from the battlefield" (or a graveyard) looks back**: Ketramose, Captain Marvel, Soulherder and Kaya see what is exiled with them, their own exile too.
  "Into exile" or "into a graveyard from anywhere" hears an earlier step, not the one its source leaves in (`departed_listeners.rs::looks_no_further`; `mark_death_step` ends a step at any such move).
- ✅ **CR 603.2c: `CardExiledFrom` and `PutIntoHandFromGraveyard` fire once a card** (Soulherder and Captain Marvel in Commander games, Veteran Ghoulcaller); Sabotage Strategist once a raid.
- ✅ **Teysa Karlov doubles a death however it is worded** (Edgar, Ajani's Last Stand, Ygra) and no longer a sacrifice trigger (ruling 2019-01-25; `is_a_creatures_death`).
- ✅ "As though it had flash if you pay {2} more" owes nothing under a Vedalken Orrery (`owes_for_flash`).
- ✅ **CR 702.140e: a mutated pile kept only the abilities in the four lists of the card beneath**: soulbond, state triggers, loyalty abilities, `*` sizes and "exile it instead" are abilities too
  (`take_abilities_beneath`). ⏳ "Gets +1/+1 for each" modelled as `DynamicPt` is still lost beneath, and a double-faced card beneath doesn't transform.
- ✅ **Laelia hears each card of a cascade or discover** (ruling 2024-06-07): "exile cards from the top of your library until" takes them one at a time (`exile_from::ALONE`, nine effects).
- ✅ Feather brings back a spell cast with flashback (CR 616.1, ruling 2021-03-19).
- ✅ **CR 102.3: a bot's second and later targets were its teammate's creatures too** (Reckless Spite, Homesickness, Done); it aimed Consume and Tergrid's Lantern at itself (`player_slot_is_hostile`).
- ✅ **CR 601.2c: "two target creature cards" asks nobody for the first where there is only one** (`cards_wanted`); "X target cards" offers no way out short of X beside a rider.
- 💡 `TEXTS=1 meta_sweep MODE` runs a relation on the 250 cards `commander_texts.rs` rewords, `FACES=1` on the backs, Adventures, Omens and right halves, in seconds each: no sweep had read either before
  (they found Soulherder, Consume and Tergrid's Lantern). All 144 relations were run on both, the first dozen rows of each read. `ASK=1` seats a person.
- 🔎 `meta_sweep` relations, new: `batched`, `paired`, `swept`, `lastbreath`, `fallen`, `apnap`, `rested` found the above; `tokened`, `offturn`, `infected`, `warded`,
  `orphaned`, `resold`, `interposed`, `owed` (what each cost took, against the text: 5,800 cards), `twice`, `enslaved`, `coined`, `flashed`, `merged`, `legion` (`scripts/pair_rows.py`) and `wild` (a person who answers no, last or at random: the whole catalog, 30 slices of a minute) are dry.
- **Gates, on `d2df5032`:** card tests 31,668 / 0, `core_rules` 4,471 / 0 with the audit gates, `suite.sh engine` 1,816 / 0, all strict; release-fast typecheck clean. Debug pods 37200-37239, 2-6 seats:
  480 games of 480 decided, 0 panics. The look-back pass is 0.05 % of a `cube` game's instructions (debug callgrind). Not run: clippy, the client, `--bench`.

## LANDED 2026-12-27 (`modern_decks` two-hundred-fifty-sixth, `01WRuXc6r4` routine) — "this way", "that player" and "you may draw", when something else got there first

About 160 judge questions on commons of play (nearly all answered right) and ten sweep relations (where the bugs were). Tests `recent_b::bench_calls_{a..f}`; pod seeds 37100-37148.

- ✅ **CR 614.6 / 701.17c: discarded, milled, sacrificed or destroyed "this way" counts what a replacement exiled** (Rest in Peace, Leyline of the Void), and "put into a graveyard
  this way" or "died" doesn't. One door to mill, `mill_card`; `GameEvent::CardMilledAway` for a card that ended in exile; Eivor, Grub's Command, Sludge Titan, Terastodon,
  March of Souls, Dread Summons, Liliana's Indignation, Song of Blood, `PermanentLeftBattlefield { replaced_death }` (Thragtusk once).
- ✅ **"That player" is whoever did it** (`PlayerRef::TriggerEventPlayer`), not who controls the card by the time the trigger resolves: 21 cards (Harsh Mentor, Burning-Tree Shaman,
  Suture Priest, Polluted Bonds, Confounding Conundrum, ...), Possibility Storm. ⚠ `PlayerRef::Triggerer` is computed live.
- ✅ **A countered X spell keeps its X, or its Adventure's cost,** for a trigger that reads it (`spell_countered_since`).
- ✅ **CR 607.2: "exiled with this" is this permanent's exile** (`CardsInZone { zone: Exile }` + `ExiledWithSource`; 29 cards counted every such permanent's).
- ✅ **CR 400.7: a creature back in play still died, with what rode it** (`auras_at_death` re-keyed: Tobias, Hateful Eidolon, Cass); Equipment is no Aura there.
- ✅ **CR 701.21: who can't sacrifice can't** (`Predicate::CanSacrifice`: Plaguecrafter, Invoke Despair, Skull Storm, Momentum Breaker under a Sigarda). Shellshock counts what it hurt.
- ✅ **CR 121.3: "you may draw. If you do, …" is no offer to one who can't** (`optional_draw_forbidden`): the looters discarded for nothing under an Omen Machine or a spent Spirit of
  the Labyrinth; Kwain, Kuroki, Explosion of Riches, Read the Runes, Horrid Shadowspinner.
- ✅ Rassilon's conspire on a spell cast from exile by a permission (`casting_hop`).
- 🔎 **`meta_sweep` relations** `traded`, `vanished`, `cremated`, `risen`, `unspelled`, `buried`, `strangers`, `onloan`, `siege` (`meta_sweep_parts/subject.rs`) and `denied`
  (`LOCK=nodamage|nosac|nodiscard|nocounter|nosearch|nogain|nodraw|onedraw|notheft`). `buried` over the whole catalog takes ten minutes: give it names. Their remaining rows were read.
- Open: "put counters on it. If you do" under a Solemnity (Wall of Resurgence, Noyan Dar, Auron, Sphinx-Bone Wand) and Prishe's Wanderings' "when you search" where nobody may.
  The `unk` cards claimed were not started; the claim is released. ~70 are left, most about the event itself; Team Perseverance and Now THIS Is Aether Racing need a mode per team
  with its own targets.

## LANDED 2026-12-27 (`modern_decks` two-hundred-fifty-third, `01WRuXc4YF` routine) — nine playtest cards, and a loop that drained nobody

A short run: its challenge decks were written at the same hour as the two-hundred-fifty-fourth's (below), whose are the ones kept. Pod seeds 36900-36923.

- ✅ **CR 614.6: a challenge deck that would lose life has lost none.** Cards or damage come instead, but the loss was still announced and tallied: Vito and Bloodthirsty Conqueror
  fed each other to a draw against Xenagos (3 seats, seed 36905 game 11, now decided on turn 16). `adjust_life_applied` is 0 for that seat.
- ✅ Nine cards, `decks/playtest_s.rs`: Tinfoil Helm, The River Warlock, Felothar, Ral, Infernal Spawn of Evil, Surprise, Nerd! (`inverted_boosts.rs`), Impatient Iguana
  (`OpeningHandEffect::BecomeStartingPlayer`), Memory Bank, Mana Max (`mana_burn.rs`).
- Stale rows: Sunscourge Champion's discard (`commander_texts.rs`), Battle for Bretagard's "nor a decline" (asked in the `ForEach` arm, beside its runaway guard).
- ⚠ **Claim what you turn to, not only what you started with:** the claim here named cards, the work became the challenge decks, and two sessions wrote them.
- ⚠ `preview_gaps.py` prints a card's faces one a line: a "Sorcery — Adventure" is half of a card (Coronation of the Wilds is Keeper of the Crown's).
- Pods with debug assertions and strict answers, on the merged challenge decks: 252 games of 2-4 seats, some salted, fuzzed or conceding, 0 panics, the one draw above.
- **Not done:** the 🟡 rows it claimed, "Duel-pool cards" down, are as they were but for the stale ones; free to claim.

## LANDED 2026-12-27 (`modern_decks` two-hundred-fifty-fourth, `01WRuXc3c4` routine) — the Theros challenge decks, words for every effect, what a person can attack

- ✅ **Three ways to play: Face the Hydra, Battle the Horde, Defeat a God** (`game/challenge.rs`, `Variant::{Hydra,Horde,Xenagos}`, `--variant hydra|horde|xenagos`): 45 deck cards and the 21 Hero cards
  (`decks/challenge_decks.rs`), the seat that plays itself, no life for the Horde (damage mills), Heads that come back, Xenagos kept in play by his Revelers, a Hero for each player, and an Easy / Normal / Hard setting in the menu
  and the lobby. Card counts from the published lists. Bots aim at the Heads and the Revelers (`server/challenge_aim.rs`).
- ✅ **Client: a person could not attack a battle**, nor a creature that may be attacked: `ClientView::attackable_permanents`, the click and the highlight. Protocol 12.
- ✅ **CR 712 / 715: an Adventure, an Omen, a right half or a modal back off Bolas's Citadel** costs that face's mana value in life (`game/cast_cost.rs`).
- ✅ Regicide can't target what wasn't noted, at the cast and on resolution; Reality Smasher hears spells only; Conjurer's Mantle remembers its wearer; Shoreline Scout counts a Merfolk that left.
- ✅ **Words for the last 694 silent effects** (185 kinds of spell, 300 of trigger, chapter and mode, 22 activated: `effect/words_{sole,spells}.rs`); none is silent now, and the tests say so.
- ✅ **2,600 phrases that ended in a bare "target"** ("untap target") say "it", or name the target of their own clause; a keyword that states a rule is not "gained" ("gains cant attack"); a drain names who loses; "each opponent" is not "each player".
- ✅ **Bot:** Earthquake, Hurricane, Rolling Earthquake and Exsanguinate were cast for X = 0 (`x_zero_is_noop` stopped at a `ForEach`); "you may have it fight" is declined when the target is its own.
- 🔎 Dry: cards whose filter is narrower than the printed "target" (a scan of every `target_filtered` against the oracle, both ways): three rows, two of them already right in `commander_texts.rs`.
- ✅ Surprise, Nerd! (`inverted_boosts.rs`), "you become the starting player" (`OpeningHandEffect::BecomeStartingPlayer`), Mana Max's Treasures (`mana_burn.rs`), and six more in `playtest_s.rs`.
- Stale rows: Sunscourge Champion's discard (`commander_texts.rs`), Battle for Bretagard's "nor a decline" (a person was asked all along).
- ⚠ `preview_gaps.py` prints a card's faces one a line: "Sorcery — Adventure" is half of a card, not one of its own.

## LANDED 2026-12-27 (`modern_decks` two-hundred-fifty-first, `01WRuXc3pU` routine) — rows left open, five rocks and a lock for the pod bots, 37 playtest and un-set cards

- ✅ **CR 510.2: a shield that depends on your life is read once per damage step** (`ResolutionScratch::combat_seals`): Caduceus at 29 was read again after lifelink in the same step.
- ✅ **A commander that stopped being one could still go to the command zone** (CR 903.9b): the redirect goes with the designation (`drop_commander_redirects`; The Zassacre Zirl).
- ✅ Breath of Fury gone in response uses its last host; Druid of the Emerald Grove searches before it rolls. Stale OPEN rows: Animate Dead's aim, granted Modular / Cascade and the two umbra armors were already done.
- ✅ **Pod bots** (`server/table_rocks.rs`): Temple Bell / Kwain, Memory Jar / Magus of the Wheel, Goblin Welder, Scroll Rack, The Chain Veil. `+noidle` on a `bot_ladder` profile turns the pod-only idle rules off for an A/B (not run).
- ✅ **A lock names what it would lock** (`names_to_lock`, pods): Meddling Mage named the commonest permanent with any ability, mana lands included; now an opponent's commander, and Pithing Needle an ability that isn't mana.
- ✅ Avacyn's color is the attackers', not its own hand's. A removal pick goes by worth, not power (`takes_off_the_board`). A small creature whose `{T}` the generic sink would take stays home (`wants_its_tap`: Aladdin).
- ✅ New rules, each with a card: extra steps after a phase, granted squad, commander-only offspring, jump-start without the exile, Control Point battles, two cards mashed into one creature, a text box taken from another.
- ✅ 37 cards: `decks/{playtest_q,playtest_r,unsets_b}.rs`. 34 effect wordings beside the two-hundred-fifty-second's.
- ⚠ **A helper that resolves an effect by hand leaves a Commander game's enters triggers held** (`arrival_triggers.rs`): cast the card in the test instead. ⚠ A card goes to its owner's hand, so "put their card into your hand" (Gifts Given, Spy Eye, Naughty // Nice) can't be written.
- 💡 **`--probe seated` with this binary, A to B read (700 of ~10,000 rows):** most empty rows want something the probe's board lacks. Arcum Dagsson never aimed at its own artifact creature (fixed). Leads left: Bomat Courier's cash-in, a commander's own `{T}`.
- ✅ **CR 712.8a: a land played as a modal card's back forgot its front through a save** (`CardInstanceWire::played_as_back`): after a reload it went to the graveyard as the land. Found by `CRAB_POD_RELOAD=1` pods.
- 🔎 Slow, not stuck (stacks taken 20 s apart are in different decisions): `CRAB_POD_SALT=45 CRAB_POD_VARIANT=grand bot_ladder --commander --pod-random --seats 3 --seed 36744 --first 1 --games 1`, past 15 minutes with debug assertions at 73 permanents;
  the layer gather is under every sample.
- **OPEN:** Warping Wurm; Volrath. Pods: 36710-36766 on every variant, salted, strict answers (54 clean sets of 15 or 25 games, 0 panics, one real draw; two reload sets and 36744 timed out).

## LANDED 2026-12-27 (`modern_decks` two-hundred-fifty-second, `01WRuXc2D8` routine) — attachments that remember their host, text changed on the stack, words for the rare effects, and 2 MB of trackers retired

- ✅ **CR 608.2h / 400.7: an Aura's or Equipment's trigger is about the creature it was on as it triggered** (`game/lender.rs`, `Selector::HostAsTriggered`,
  `StackItem::Trigger.host`): some 70 cards read wherever the attachment had gone since, or nothing once the wearer had died.
- ✅ **CR 612 / 105.3: words and colors change on a spell** (`game/effects/reword.rs`, `crabomination_base::textrewrite`): "nonblack" is "nongreen", a token's color is a word, "Island" in a
  Tsunami is; the permanent keeps it, for the turn or for good. Sleight of Mind, Glamerdye, Alter Reality, Spectral Shift, Magical Hack, Crystal Spray, Blind Seer, the laces, Ersatz Gnomes, Vodalian Mystic. On a permanent the
  whole text changes, not only its protection. The replacement is never the same word.
- ✅ **CR 113.6: an ability of a spell on the stack** (`game/stack_borne.rs`, `server/stack_borne.rs`): Lightning Storm, fed and turned by any player, bots too.
- ✅ **CR 702.103a: "Bestow—[mana], [cost]", and bestow from the graveyard** (`StaticEffect::BestowAlsoCosts`): Detective's Phoenix had no bestow at all.
- ✅ 13 "Unknown Event" cards; the last open rulings, about 35 (tests `recent_b::last_rulings_a`); 9 more frozen cards put right in Commander games; Codie no longer discovers; Wormfang Drake may be let go; Nathan Drake's mana.
- ✅ **17 cards kept another counter than the one they print** (Helix Pinnacle's "charge", Ominous Seas' "tide"): 12 new kinds, and `audit_counter_kinds.py --gate`.
- ✅ A pod bot proliferates what is good for it and not what is good for an opponent (tower, quest and verse counters grew on both sides).
- ✅ **A `{T}: create tokens` creature really stays home** (`tap_maker.rs`): the question was asked in the declare attackers step, where nobody may act (CR 508.1), so the answer was always no, and
  the stages after it sent the creature in anyway. Krenko attacked for 3 every turn. ✅ `{X}{X}` is priced twice by the generic sink (Death Kiss): the three dearest X tried were none it could pay.
- ✅ **Words for some 700 effects that showed their name in the code** (`effect/words_rare.rs`; `recent_b::spoken_words` counts what is left).
- 🔧 **Trackers**: INCOMPLETE_CARDS 307 KB -> 93 KB (every leftover row of the rulings passes read against the code: four of ~170 were still true), ENGINE_BACKLOG 2.3 MB -> 0.6 MB, FEATURE_ROADMAP's stale rows. The old text is `git show 6736ea3b:FILE`.
- 💡 **An open row more than a few weeks old is probably fixed; a "🟡" in a card's own doc is probably not** (that is where the Phoenix was).

## LANDED 2026-12-27 (`modern_decks` two-hundred-fiftieth, `01WRuXc59o` routine) — what a headless seat aims at, shapes that did nothing, and 34 planes

`meta_sweep told` read by eye and by numbers: every trigger of the turn (~5,000 rows), every static on the board (~1,250), every Aura and Equipment on a 2/2 (1,100), and the reverse (what a card
does that its text doesn't say). **One card in two thousand was wrong; the seat's aims were wrong in one of sixty.** The words are dry; what a bot does with them isn't.

- ✅ **CR 602.2b: an ability that says "target" nowhere took whatever target was sent with it.** A Shivan Dragon's breath killed a Skulking Ghost, was warded against, and fizzled when the stray target left. A
  spell refused one; an ability now drops it (`stray` in `activate_ability_inner`).
- ✅ **A gift class (`prefers_friendly_target`)**: modular (23 Arcbound cards), counters moved, doubled or added to (Simic Fluxmage, The Ozolith, Vorel), "remove a -1/-1 counter", shields from a chosen source, divided
  prevention, "choose N" spells (Verdant Confluence), counters that keep what has them (Divinity, Indestructible, Fate ..) went to an opponent's creature.
- ✅ **A harm class (`player_slot_is_hostile`)**: Disintegrate, Lava Burst, Explosive Revelation, Angrath's Rampage, half-mills, Ignite Memories, Sirocco, redirected damage (Harm's Way, `deals_on_to_slot`), Fireball's later
  slots and some twenty more were aimed at the caster. "Life total becomes 20" goes by who has more; exchanged life totals name the seat and whoever has the most (`life_swap_pick`).
- ✅ **An aim that would do nothing ranks last** (`game/idle_aim.rs`, pods): flying for what flies, haste for what could attack, a tap for what is tapped, "destroy" for the indestructible, "if it has mana value 3 or
  less" for a five-drop. Past an opponent with nothing else, the next one's creature.
- ✅ A pod seat sacrifices first what it is losing anyway: borrowed for the turn, or under an opponent's Aura (Inevitable End took the Angel and left its host). Returning your own permanent is a cost inside a `Seq` too.
- ✅ **Two shapes that resolve and do nothing**: a step trigger's "that player" read as `TriggerEventPlayer` (Collapsing Borders never gained or dealt), and "choose one" whose body names `TriggerSource`, not
  `SeparatedPile` (Minamo's chaos returned nothing). Gate: `structural_audit::a_choice_is_used_and_a_step_has_no_event_player`. ✅ Haunter of Nightveil's anthem asked for opponents twice and matched nobody.
- ✅ **34 "Unknown Planechase" planes and phenomena** (`sets/planes_unk.rs`, tests `recent_b::planes_unk`); cycling granted by a plane; `Value::{MostCountersOnOneOfYours, PlanarDieRollsThisTurn}`.
- ✅ **A plane heard one event a batch** (CR 603.2c): the command-zone walk stopped at the first match, even one its filter then refused, and never read "once each turn". Goldmeadow, Takenuma, Grand Ossuary and some
  twenty more missed the rest of a wrath or a batch of arrivals. It follows the graveyard walk's rules now. The land- and creature-type presence gates see planes.
- ✅ **A read nothing writes**: every definition as JSON, each `LastMoved` / `LastCreatedToken` / `Target(n)` / `TriggerEventAmount` with nothing before it to set it. Mindreaver's heroic named no player; Witherbloom
  Necrogale's haste went to a token it never made. ✅ Takklemaggot with no host left; Torrent of Lava's ability, granted from the stack (`grant_scan` reads a waiting spell's statics, CR 113.6).
- 🔧 **`CRAB_POD_VARIANT=planechase` and `archenemy` deal from every plane and scheme in the catalog, not fifteen and eight**: 28 of the first 30 audit seeds failed. Fixed: the bot's escape / unearth / convoke / blitz
  gates and the layer-5 gate read no plane; `gather_key` missed `shared_team_turns` (the team's attack is planned a member at a time); a combat-damage claim crowned a player who had left; an i32 size overflow.
- ✅ **CR 802.4a: a teammate's creature blocked for you in every team variant**; only shared turns allow it (805.10d). `GameState::blocks_for`. ✅ Imperial Mask copied itself for one teammate of several.
- ✅ **"You may pay A or B" asked B of the ability's controller** once the seat parked between the two (Emberwilde Djinn took the wrong player's life and went to them): `MayPayBy`, `PlayerChoosesOne`, an ante branch, a
  theft-or-search and a copied spell's new targets run as the player through `run_as_player`, which re-wraps the tail.
- 🔧 `RICH=1 meta_sweep told` runs on a board with something of every kind and a turn behind it; `EV=worn` puts an attachment on a 2/2; `told_rows.py --worn`, `--players`.
- 💡 **An arm missing from a side check reads "hostile" (a permanent) or "mine" (a player).** To find them: dump each effect whose slot names a player and whose tree harms `Target(slot)` while
  `player_slot_is_hostile` says no; 48 rows, 7 of them wrong.
- Tests `recent_b::told_by_eye_a`.

## LANDED 2026-12-27 (`modern_decks` two-hundred-forty-ninth, `01WRuXc2om` routine) — whose side an aim is on, what the menus say, and cards nobody had played

First plays by **rare pairs**: rank untested cards by how few cards share each pair of pieces (effects, filters, fields) and play the top of the list; ~200 played (tests
`recent_b::first_plays_{j..p}`), one wrong in twenty-five, against one in seventy by length. Then two sweeps over the whole catalog, which paid better still.

- ✅ **CI had been red for eight pushes**: `park_spent_abilities`' marker was `1 << 32`, too wide for wasm32's `usize`. `scripts/fast.sh check --target wasm32-unknown-unknown -p crabomination_client`
  is the local check.
- ✅ **`meta_sweep told`** writes what each card did in words; `scripts/told_rows.py FILE [--sides]` puts it beside the printed text. The numbers all agreed. `--sides`: **~40 cards a headless seat aimed at the
  wrong side** (a gift on an opponent's permanent when its own were "avoided", a base P/T of 0/2 on its own, "can't attack unless", licids, an attached token). `own_before_theirs`, `EquipBonus::is_a_gift`,
  `keyword_is_friendly`, `permanent_slot_is_hostile`; later slots too (`auto_extra_distinct_slot_targets`). Pods only. Tests `recent_b::aimed_sides`.
- ✅ **`meta_sweep costs`** prints each activated ability's cost, condition and effect and each trigger as the client shows them; `scripts/cost_rows.py FILE [--gates]` lists what differs from the card. The menu
  left out exert, blight X, "exile a card from your hand", counters from among permanents and a dozen more; said "Sacrifice a permanent" for a Treasure and "{1}" for {C}; every condition it had no words for
  was "conditional". `server/cost_words.rs` (its `let ActivatedAbility { .. }` names every field: a new cost doesn't compile unsaid), `server/trigger_words.rs`, `effect/words.rs`.
- ✅ **A choice made as it resolves was locked in when cast** (CR 608.2d): Razor Barrier, Essence Filter, Lava Storm, Reign of Terror, Winding Way, Endling, Brightling and nine more were `ChooseMode`; they are
  `your_choice_of`, so nothing is announced and nothing counts as modal. Left: the frozen ones and Thanos (`server/modal_wipe.rs` picks its parity).
- ✅ **An ability on the stack is no card**: a fan-out slot (`ApplyToTargets`) dropped it as gone, so Katara's Reversal countered the spell and not the ability.
- ✅ **CR 121.2: "the first card drawn in the draw step" is a card, not a count** (`Player::first_drawn_this_step`): a doubled first draw fed Orcish Bowmasters, Xyris, Leela and Wiretapping one extra.
- ✅ `core_rules::target_walkers`: what the slot walker asks of slot 0 the primary walker asks too (~20 effects had one and not the other).
- ✅ One each: Scarred Puma's partner is judged on the declared batch, and excuses a must-attack; Taigam's rebound; Pearl-Ear's trigger (a spell's targets asked on the stack); Scrying Glass's colour; a villainous
  choice's buttons in words; "seek a card of each type" reads every card; Vhati and Sentinel keep the base toughness 7b.
- ✅ Dread Defiler drained nothing: it read the sacrificed creature's power for an exiled card (`Selector::CostExiledCards`). Betrothed of Fire's "sacrifice enchanted creature" could never be paid (`R::AttachedToSource` is what is on the source; its host is `R::IsHostOfSource`). Stand or Fall binds creatures that arrive later.
- ✅ Pod bots: Aggravated Assault after an attack that hurt (`server/extra_combat.rs`); Oran-Rief's counters with a tap nothing wants.
- ~~OPEN: Druid of the Emerald Grove searches after its roll.~~ (251st)

## LANDED 2026-12-27 (`modern_decks` two-hundred-forty-eighth, `01WRuXc3Cx` routine) — what a pod bot does with the abilities it owns

`unplayed_census.py --dead` names cards whose abilities no bot ever used; `bot_ladder --probe NAMES|@FILE|seated` (`pod/probe.rs`) says which of them are holes:
three bots, a full board, the card out, and each ability counted by the step it was used in. Of 4,750 abilities 1,560 were never used; most of what is left wants a board the probe has not got.
Every rule below is for Commander seats only, so duels, nets and `--bench` are unchanged. ~160 first plays (tests `recent_b::{first_plays_x..z,graveyard_doors,odds_and_ends}`).

- ✅ **CR 400.7: "return / exile that creature at the next end step" is not the card in the graveyard** (Alora, Postmortem Lunge): `delayed.rs` `taken_from_battlefield`.
- ✅ **CR 800.4a: nobody who has left takes the crown or the initiative** (`set_monarch`, `take_initiative`): the claim combat damage makes is a trigger, and its taker can be gone when it resolves (precon sample, seed 5673).
- ✅ CR 616.1: a person with two umbra armors says which goes. Diligent Farmhand counts as Muscle Burst.
- ✅ **`server/seal.rs`: every removal rule aimed at creatures.** Seal of Cleansing, Qasali Pridemage and Strip Mine sat 39 turns beside a Sol Ring. A permanent that isn't a creature has a price now (`nuisance`).
- ✅ **`answer_ability.rs`: removal is answered from the battlefield**: countered, turned aside, stepped out of, or paid for with the creature that is lost anyway (`GameState::stack_victim`).
- ✅ `combat_ability.rs`: an ability is worth what the simulated combat says; a creature in combat may sacrifice itself (Bottle Gnomes). `extra_combat.rs`: a second combat is bought for creatures that attacked.
- ✅ `idle_value.rs`: what no score sees, bought with idle mana (venture, earthbend, a tutor to the top, life, energy, a guard untapped, Vilis, Mindslaver, "deals combat damage" for an attacker that got through).
- ✅ `graveyard_grant.rs`: a way back given to a graveyard card (Araumi, Cursecloth Wrappings, Confession Dial) is taken when the bot's next play is that card.
- ✅ `end_step_ping.rs`: a chip of any size, read off the outcome, and one paid in what untaps at once (Sif's Spearmaster, Shao Jun). `put_from_hand.rs`: lands and non-creatures (Sakura-Tribe Scout, Stoneforge
  Mystic). `land_ramp.rs`: fetches with a rider or to hand. `evasion.rs`: "can't be blocked except by". `generic_sink.rs` asks again about what an ability's own generator turned down.
- ✅ A walker makes its body after combat when that leaves it alive (`loyalty_pick::wasted_after_combat`: Elspeth, Nissa), and counts only the worst single opponent as the threat to it. Birthing Pod eats what has a next step.
- **OPEN:** CR 510.2: a shield that depends on your life total is read again after lifelink in the same damage step (Caduceus at 29). Bots never use: Scroll Rack, Memory Jar, Goblin Welder, Rowan, Scion of War, The Chain
  Veil, group draws (Temple Bell, Kwain).

## LANDED 2026-12-26 (`modern_decks` two-hundred-forty-seventh, `01WRuXc3o8` routine) — statics behind a gate, the mana a card asks after, and whose Equipment it is

First plays of factory names `s`..`z` (527 cards, longest text first, then the ones with a catch in them; tests `recent_b::first_plays_{s..w}`): one wrong card in a hundred, but each named a class.
The classes paid far better than the cards (tests `recent_b::behind_a_gate`). Pod seeds 35340-35399.

- ✅ **A static under "as long as …" read without its gate**: Dáin's attack tax was never charged, Caduceus shielded its bearer from a Bolt and not from a blocker, and a **bot saw no gated permission at
  all** (Valgavoth's graveyard casts, `BoardFacts`). `scripts/audit_gate_peel.py` had the class since September and a 25-line window that excused all of it; it is a gate in the suite now.
- ✅ **CR 601.2g: what a card asks of the mana spent on it is met when it can be** (`CardDefinition::asked_mana`, `cost_in_asked_colors`): sunburst (`wants_converge` looked for `ConvergedValue` alone:
  Etched Oracle died off four colors of land), sunburst lent by Lux Artillery and Solar Array, adamant, "if {W} was spent" (~35 cards), any one color, {C}, snow counted (CR 107.4h), and the colors spent
  on an ability (Paragon of Modernity). It tries the richer cost on a clone, so a cost that can't be paid that way is paid as before. A new "mana spent" predicate goes in `ASKS`.
- ✅ **CR 702.6e: "sacrifice this Equipment", "return it to its owner's hand" name the one that lent the ability** (`game/lender.rs`): with a second attachment on the creature, Blazing Torch sacrificed the
  other one, and Trusty Boomerang and Sunfire Torch took both. `pin_lender_on_push` writes the lender into the ability as it goes on the stack.
- ✅ **CR 725.2 / 726.2: the crown and the initiative taken by combat damage are a trigger** of whoever held them, after all the damage is dealt (`claim_by_combat_damage`, `push_crown_claims`): Tamiyo, Upriser
  Crowned never triggered. A duel hands them over at once until the next net retrain.
- ✅ **A pod bot passed through its own combats.** The active seat's declare-blockers arm answers for the whole window, so `pick_lethal_pump` (and Eiganjo's channel), one chain below, had **never been
  asked**: its unit test called the picker. With a spell on the stack, an attacker's seat and a blocker's passed: no pod bot ever countered a spell cast in combat. Both fixed for Commander seats
  (`answering`; the lethal pump for duels under `duel_pumps` too, which means that flag's 50.1 / 50.2 gate measured nothing: re-gate it). ⚠ **A picker's test drives `HeuristicBot::next_action`
  through the step, not the picker.** `server/idle_pump.rs`: firebreathing short of lethal, Kessig Wolf Run, Castle Embereth, Mirror Entity, when nothing in hand or in play wants the mana. ⚠ **A lookahead settles with `settle_to_quiescence`, never `drain_stack`** (a test helper that unwraps):
  a trigger asking mid-probe panicked seeds 35439, 35443, 35446.
- ✅ A copying Aura's host is what it may enchant (`copying_aura_host` wanted a creature: Mechanized Production was never cast); a bot sees a lit station band's permission (Exploration Broodship).
- 💡 `scripts/unplayed_census.py BIN SEED 90 24 --dead` names both: its list is what to work next (Aggravated Assault, Oran-Rief, Timberwatch Elf, Academy Ruins, Thespian's Stage, Stoneforge Mystic). Probe a
  card by playing whole turns with one bot against seats that pass, never by setting `g.step`.
- ✅ Adeline's soldiers may go for the planeswalker (`commander_texts.rs`). Synth Eradicator chooses as it resolves. Steel Exemplar is paid in one color. The lesser of two umbra armors goes (CR 616.1).
- ✅ `structural_audit::cr_605_1a_every_ability_that_adds_mana_is_known_to`: the audit `effect_could_add_mana`'s comment named was gone from the suite.
- ⚠ **An oracle that scans a definition's `Debug` text misses the next spelling** (a keyword, a new predicate): when adding one, grep `debug_flags` for its siblings.
- **OPEN:** a person with two umbra armors isn't asked. CR 510.2: a shield that depends on your life total is read again after lifelink in the same damage step (Caduceus at 29).
  Warping Wurm's phase-in counter resolves under its upkeep trigger for a bot.

## LANDED 2026-12-26 (`modern_decks` two-hundred-forty-sixth, `01WRuXc4F1` routine) — payments kept in hand, what makes a land a land, and cards nobody had played

Open INCOMPLETE rows, ~190 judge questions (**one in fifty wrong**), then a census (statics that ask about their source) and **first plays**: 9,270 catalog cards had no test
naming them; ~355 of the wordiest are played now (**one in seventy wrong**, all in the wordiest third). Tests `recent_b::{open_rows_b,judge_calls_{zt..zz},source_statics,first_plays_{a..i}}`.

- ✅ **"Unless they pay {2} before that step", "any time you could cast an instant, you may pay {1}"**: `Effect::PayAnyTime` at the root of a delayed trigger's body (`shortcut::unless_paid_before`),
  paid by `GameAction::PayNow` (`game/pay_now.rs`), listed in `play_ways`, taken by bots out of idle mana (`server/pay_now.rs`): Glass Asp, Nafs Asp, Sabertooth Cobra, Quenchable Fire, Guardian Angel.
- ✅ **CR 613.8: "nonbasic lands are Mountains" depends on what made a permanent a land** (Ashaya, Imprisoned in the Moon). The filter read printed types, so a Blood Moon missed both; snow was
  printed too. A Wasteland asks the same (`R::IsNonbasicLand` through `is_land_now`).
- ✅ **"After that turn, that player takes an extra turn"** follows the turn it names (`Effect::ExtraTurnAfterNext`): at three seats Emrakul's came first, before the next player's own.
- ✅ **CR 611.2c**: Hellish Rebuke names the permanents there as it resolves, by entry stamp, whoever has them later.
- ✅ **CR 608.2n**: a spell that changes a target is on the stack while it does: a Counterspell can be turned on the Misdirection.
- ✅ **CR 601.2c / 603.3c**: a mode with an "up to one" target may be chosen for nothing, by a person, and by anyone when the other modes are worse (Kobayashi Maru lost a turn early).
- ✅ **A filter that lost its source**: Semblance Anvil never discounted; `Value::PermanentCountControlledByMatching` counted the source among "other" (Butch DeLoria, Eagle of the Great Shelf, Serah Farron
  alone with one other legend); Triarch Stalker's choice was kept nowhere.
- ✅ **A stale layer memo**: an Aura whose host had just died still read it from last-known information (Combat Research), which `gather_key` can't witness. Found by the precon sample's audit, one hit in
  1,024; `CRAB_MEMO_AUDIT=n` audits one in n.
- ✅ **CR 614.12**: a permanent's own "enters with an additional counter" counts when it is about that permanent alone (Brokers' Safeguard). ✅ Halo Forager pays {0}; Ruin in Their Wake's land may go to hand.
- ✅ **CR 704.3**: what a source's untapping ends ("for as long as this remains tapped") is settled before the upkeep's first player acts (salted pod, seed 35287); a headless seat leaves Endoskeleton tapped
  while its own creature would die without it.
- ✅ **A token a seat sends into combat attacked nothing**: Phantom Steed's and Gyrus's copies parked a `Noop` with the question, and `rewrap_parked` drops one (pod with people, seed 35293).
  ✅ `available_mana` read no colour off Nykthos while the payer paid with it (seed 35322).
- ✅ Oath of Ghouls compared graveyards the wrong way round. ✅ A discard of the whole hand asks a person nothing.
- 💡 First plays from here: `comm -23` of the factories against `catalog::name(` in the tests, by oracle length (the first 725 of 8,857 read). ⚠ A scripted answer of the wrong kind is *spent* as a "no": print
  `asked(&g)`. ⚠ `Value` filters are asked with `ctx.source`: "other than this" works in a count.

## LANDED 2026-12-26 (`modern_decks` two-hundred-forty-fifth, `01WRuXc6o2` routine) — what a person could not do

The engine has 100-odd actions and the client sent all but sixteen of them. **A person could foretell or plot a card and never cast it, cast an adventure and
never the creature, and had no delve, mutate, ninjutsu, casualty, entwine, aftermath, exert, band, suspend X, X morph, companion or helpers for a waterbend ability.** The
method, for the next look: list an enum's variants and grep the *client* for each (`GameAction`, `Decision`, the fields of `ClientView` / `KnownCard`); then read every
`x_value: None`, `mode: None`, `sacrifice: None` it sends. Tests `recent_b::{play_ways,open_rows}`.

- ✅ **`ClientView::play_ways`** (`game/play_ways.rs`): every way to play a card that is an action of its own, dry-run, one row a choice worth telling apart (each unblocked
  attacker for ninjutsu, over or under each host, each mode, each kicker subset). The hand menu and the graveyard strip list them. A new `GameAction` goes there.
- ✅ **CR 601.2b, cards that pay:** an action that leaves its paying cards open is a question for a person (`pose_cost_cards`, `ResumeContext::CostCards`): escape (the client
  took the first N), delve, bargain (**"Cast with Bargain" cast it unbargained**), harmonize's creature (never offered), the Marches, exert, bands, waterbend, flashback taps.
- ✅ **CR 107.3a, X:** a cast off the ordinary road was for X = 0 (Starnheim Unleashed foretold, Ribbons, X harmonize, an alternative or back-face X, Shark Typhoon's cycling):
  `pose_cast_x`, before any path of its own.
- ✅ **CR 601.2b, "sacrifice a creature or pay {3}{B}"**: a person paid with the creature whenever they had one, collected optional evidence whenever they could, and
  got the engine's pick of "sacrifice or discard" (`or_pay.rs`, ~45 cards). Corpse Lunge's card, a teamwork cast's creatures and Dragon's Fire's Dragon are theirs too.
- ✅ **CR 903.8:** a commander's back face, adventure, omen, kicker, multikicker, bestow, morph, delve and convoke, from the command zone.
- ✅ **CR 702.139a: a companion needs the starting deck to meet its condition, and a player has one.** Any companion card in a sideboard could be called for {3}, and several
  in turn (`PlayerCold::companions`, judged by `series::seat_sideboard`). Bots call theirs; they also turn up an {X} morph and tap helpers for a waterbend ability.
- ✅ **The client passed priority over twenty lists of plays** (an instant adventure, a split card's right half, a morph, a miracle, a pitch cost, a graveyard ability):
  `ClientView::has_a_play` over the one `play_lists!`. A targeted back face was never reported castable.
- ✅ **"Up to one target"**: Pass aims a spell, an ability or a loyalty ability at nothing; it could only be cancelled.
- ✅ Impulse-drawn spells with targets couldn't be cast (the tile sent no target); nor cards lent from another player's graveyard.
- ✅ INCOMPLETE rows: Sleep, Green Sun's Twilight, Vision Charm, Nethergoyf's escape, Whims of the Fates, Etali and Eye of
  the Storm (the caster's order), Dragon's Fire. Two un-set cards.
- ⚠ **`seat_prompts` is true of bots** (`wants_ui`); a question only a person gets asks `poses_to_person`. ⚠ An arm that ranks for a person is one the audits
  (`audit_silent_pick`, `audit_unposed_choice`) can't see when it is a *cost*, or when the client fills the answer in.
- ✅ **CR 107.4f: Phyrexian mana is paid with mana or 2 life as its payer says** (`pay_phyrexian_as_asked`). The engine took the Island
  whenever there was one, so nobody could Probe for life on turn one; K'rrik's {B} too.
- ✅ **CR 601.2b, the last silent payments**: a sacrifice of several different things (Urborg Panther), Drought's Swamps, which kind of counter comes off, and CR 702.158's sectors.
- ✅ **The last unseated rulings (ranks 1356-3183): every catalog card with rulings of its own is now read.** One in a hundred wrong: Ertai's Trickery (never countered anything),
  Blade of the Swarm (never found an exiled card with warp; `R::HasWarp`), Full Bore (no warp left to see), Jetsam (every spell from one graveyard), Bloodfire Infusion (the Aura is the
  source), Lowland Basilisk and every "at end of combat" an ability makes after combat (it waits for the next), Shadowbane (no planeswalkers), Glyph of Life (the caster's, and paid though the Wall
  dies), Malignant Growth, Ceaseless Searblades, Dralnu's Pet, Rapid Fire, Goblin Pyromancer, Merfolk Assassin, Kor Castigator, Nissa, Nature's Artisan (untapped), Azra Bladeseeker, Buried Ogre
  (out of the deck, `OpeningHandEffect::StartInGraveyard`), Strutting Turkey, Ordinary Pony, Timmerian Fiends. Tests `recent_b::ruling_sweep`.
- ✅ **CR 614.9 / 615.12: a redirection, and "destroy that creature instead", prevent nothing**, so damage that can't be prevented doesn't stop them (`replaces_damage`).
- ✅ Cards: Choose Your Demise, Every Hope Shall Vanish (the last two schemes), The Archenemy's Charm, Alesha, Who Makes History, Auspicious Aquarium.
- ✅ Client: the log says what dealt the damage and previews the card a line names, whatever the line; the end screen names the card that hit players hardest.
- ✅ **CR 614.12a: a played land with two entry questions asked only the first** (Multiversal Passage: the type, and never the 2 life). `ResumeContext::LandEntry` parks again. Found by the pods below.
- ✅ **A person could not crew a Vehicle, saddle a Mount, turn a morph face up or unlock a Room, and could equip only by hovering the Equipment and pressing E**: the menu that offers them opened only for a
  permanent with an activated ability besides (`has_ability_menu_entry`; the rows and the test now come from one `permanent_actions`). They glow when they can be used (`equip_ready`, `crew_ready`), a
  crew is worth a stop at the beginning of combat, and Fortifications and Bludgeon Brawl's Equipment are offered too. Found by `CRAB_POD_LISTED`.
- ✅ **Eight choices the engine made for a person as for a bot**: riot (CR 702.136a), devour (702.82a; it ate only small tokens), the body of a Primal Clay, a wish's card (Karn, the Great Creator's too), the plane kept on top,
  the creature returned instead of an empty draw, left or right (CR 803), Land Equilibrium's land. `scripts/audit_unasked_person.py` is the gate: whatever branches on `seat_prompts` and asks no person is listed with its reason.
- ✅ **CR 509.1b: a creature that can block several attackers could be given one** (Palace Guard; `ClientView::block_limits`, `BlockingState::{pick,aim,step_back}`), and a planned block couldn't be moved or taken back.
- ✅ An "X can't be 0" ability (Lair of the Hydra) and an improvise or convoke cast whose helpers also make its mana (Kappa Cannoneer) weren't offered: the last three of `CRAB_POD_LISTED` over 183 games.
- ✅ **"Any player may activate this ability"** had its rows in the menu, and no menu on another player's permanent (Excavation).
- ✅ **CR 701.28: "as this transforms, attach it to a player"** stranded its question when the flip came off the stack (Curse of Leeches). Found by the pods.
- ✅ **Modes in words**: 340 modes on 255 cards (every shock land's two among them) were offered to a person as "choose target", and "destroy all creatures" read "destroy target". `view::mode_description` names every step;
  `untargeted_phrase` says what an effect without a target acts on.
- ✅ Multani's Presence (a spell you *cast*), Slaughter Games (an opponent), Crypt Lurker (which payment, as it resolves). What was said at a table opens its match's log; a seat with no portrait shows its commander.
- ✅ **CR 115.1: aiming an ability, a loyalty ability or an Equipment showed no targets** (`ClientView::aims`, `game/aims.rs`; a test holds each list to what the engine takes). A filter the
  client can't judge hid every target under a "non-", and the click was refused (`legal_target_filter`, now three-valued). Menu rows and prompts in words: `ability_row_text`, `target_noun`.
- ✅ A deck clock saved and restored within half a second had more time than its limit (rounded up; a test failed one run in fifty).
- ✅ **CR 602.2b, 107.3a: a person activating any of the ~50 abilities whose X isn't mana got X = 0** ("Sacrifice X creatures", "Remove X counters", energy, life, cards, tapped artifacts:
  Krav, Marath, Chatterfang, the storage lands). `x_is_not_mana`, `payable_x_of_things`; an X-sized cost added to `ActivatedAbility` goes in both. "X target creatures" spells (Curse of the
  Swine, By Force, Wake the Dead) and Moxite Refinery weren't offered at all. Found by `CRAB_POD_LISTED`. So was a granted crew or saddle (Kotori), and its row gave the printed number.
- `CRAB_POD_FUZZ` takes random `play_ways`. `CRAB_POD_LISTED=1`: of the plays a bot makes, which the client would not have offered a person (`ClientView::offers`), to stderr.

## LANDED 2026-12-26 (`modern_decks` two-hundred-forty-fourth, `01WRuXc4Ee` routine) — three hundred judge questions on stolen, copied, phased and blinked permanents

Unseated cards against their own rulings, ranks 660-1355 (**one in fifty wrong, none of the last seventy; start at 1356**), eight open INCOMPLETE rows, then questions in words about permanents that changed
hands, zones or faces (**one in ten wrong at first, one in twenty at the end; phasing, state triggers and this-turn logs paid best, stolen spells nothing**).
Tests `recent_b::{unseated_rulings_a,judge_calls_{zf..zs}}`; pod seeds 35160-35219.

- ✅ **CR 701.21a: you sacrifice only what you control.** `SacrificePermanent` = "sacrifice it"; `SacrificeSelected` = "its controller sacrifices it". ~27 cards moved to the right one.
- ✅ **CR 603.8: a state trigger countered, or whose source was blinked, triggers again; one waiting isn't doubled** (`rearm_state_triggers`, `state_trigger_waits`).
- ✅ **CR 702.26f: control that ends while its permanent is phased out moves as it phases in** (`TempControl::lapsed`), Control Magic survives a phasing, and a Sower or Tidebinder phased out
  lets go (`end_effects_tracking`). An Aura or Equipment phased out alone comes back unattached if its host was blinked;
  a temporary copy, a goad and a lent ability run out while it is away.
- ✅ **CR 400.7: a blinked permanent has done nothing this turn**: `part_from_turn_logs` renames the old object in the damage logs (Sengir Vampire, Whirling Dervish, Reciprocate); its once-a-turn
  permissions, taxes paid, lures, haunts, "when that creature attacks" watches and decay go too.
- ✅ **CR 707: copies.** A flipped permanent is copied as its top half, a solved Case unsolved, a transformed token copy keeps both faces (populate and combat copies too), Molten Sentry as the body it is.
- ✅ Warp waits for a later turn; blitz's haste and draw are the object's; endure with no permanent makes the Spirit; the Ring forgets a bearer that changed hands; a manifested land can't be paid up;
  a shield counter covers all of a combat's damage; a card on top of the library with a permission is offered to seats and bots.
- ✅ "Only once each turn" is one face's ability (`park_spent_abilities`: Wolfbitten Captive); a double-faced permanent isn't turned face down by Cyber Conversion (CR 712.16).
- ✅ New: `Predicate::{ControlledAsItLeft, SourceFoughtThisCombat}`, `Value::{GraveyardSizeBeforeDeaths, TotalToxicOf}`, `Selector::RandomOfARandomGraveyard`, `Effect::ExchangeGreatest`,
  `R::LastDrawnThisTurn`, `EntersChoiceMode::by_coin`.
- ⚠ **An id kept outside `CardInstance` needs a line in `leave_registries.rs` or `new_object.rs`.** ⚠ **Off the battlefield by phasing, `battlefield_find` is `None` and the thing still exists.**

## Open claim 2026-12-26 (`modern_decks` two-hundred-forty-second, `01WRuXc4yS` routine; taken over by the two-hundred-forty-fourth, above)

**Unseated** cards (no pod deck, not frozen) against their own rulings, longest rulings first (`oracle_beside_def.py --unseated --rulings`); tests
`recent_b::unseated_rulings_*`; pod seeds 35040-35099.
⚠ The 660 with the longest rulings are read and put right already (two-hundred-forty-first, below; `seated_rulings_g`): start past them.

## LANDED 2026-12-26 (`modern_decks` two-hundred-forty-first, `01WRuXc55P` routine) — the last seated cards against their own rulings, and the first of the others
## CLAIMED 2026-12-26 (`modern_decks` two-hundred-forty-first, `01WRuXc55P` routine)

Seated ranks 2500-9885 by rulings length (all the seated cards with rulings of their own are now read; about one in fifty wrong at the end), then the 660 longest of the 3,183
unseated ones (**one in twelve wrong**). ~210 cards and arms put right; the rest are INCOMPLETE_CARDS' "fourth reading". Tests `recent_b::seated_rulings_{e,f,g}`; pod seeds 34980-35039.

- ✅ **CR 603.8: "when you control no Islands, sacrifice this" is a state trigger on the stack.** `sacrifice_when` (at once, no stack) is gone; its 15 cards use `state_trigger`.
- ✅ **CR 305.7: a land given a basic type keeps its card types and colors** (`BecomeBasicLand`, `LandsBecomeChosenBasicType`: ~20 cards turned creature and artifact lands into plain ones).
- ✅ **CR 615.12: unpreventable damage is dealt and the rest of the replacement happens** (Bloatfly Swarm, Sekki, Khârn; `counters_stand` for Gatta and Luzzu, not Brace for Impact).
- ✅ **CR 107.3m: a mode of an enters trigger reads the X the permanent was cast with** (`trigger_mode_has_target` asked at X = 0, so Orcus's second mode was never legal).
- ✅ **CR 702.37b: no megamorph counter for a free turn-up.** ✅ **CR 111.4: an unnamed token goes by every subtype it has.** ✅ **CR 702.33: exact targets per kick** (`targets_one_plus_kicks`).
- ✅ **A choice the card makes as it resolves** (`your_choice_of`): Hinder's caster, Catastrophe, Mercurial Transformation, Éowyn, Season of Gathering and a dozen more.
- ✅ **"Whenever a card leaves" for the card itself**, once-ever triggers (`EventSpec::only_once`), `BecameBlocked` for an effect or a token that enters blocking, one placement for a devour,
  noncreature Elves in 17 tribal counts, mandatory free casts (`CastFreeIfAble`), "put all" reveals against "you may", days and nights as a permanent enters.
- ⚠ **A test of "sacrifice when" drains the stack.** ⚠ **An `AnyPlayerMayAccept` whose `accepted` is `If { can pay }` asks only the seats that can.**

## LANDED 2026-12-26 (`modern_decks` two-hundred-fortieth, `01WRuXc3x1` routine) — two thousand seated cards against their own rulings

Ranks 450-2500 by rulings length (`oracle_beside_def.py --seated --rulings`); tests `recent_b::seated_rulings_{b..d}`, pod seeds 34920-34979. About one in twenty
was wrong; ~210 put right, the rest are INCOMPLETE_CARDS' "third reading".

- 💡 **The classes that kept paying:** a choice made as the trigger goes on the stack that the card leaves to resolution (`shortcut::your_choice_of`); "if you do" with nothing asking
  whether it was done; a read of a permanent that has left (`source_or_last_known`, `departed_snapshot`, `resolve_with_blocked_lki`, `auras_at_death`); "any number" taken as all.
- ✅ **CR 701.13: "milled" and "put there from a library" are two questions.** `bin_off_library` is the one door for a look's or reveal's leftovers
  (`CardRevealedIntoGraveyard`, never `CardMilled`); `note_milled` for a mill. `R::MilledThisTurn` is the narrow one, `R::PutIntoGraveyardFromLibraryThisTurn` the wide one.
- ✅ **CR 606.3: `loyalty_uses_allowed`** is the one count of loyalty activations; the bot and the view had their own (no Chain Veil, no Oath of Teferi).
- ✅ **CR 400.7: `part_from_old_object`** clears what named the old object: a chosen permanent, an untap lock, "discarded this turn".
- ✅ **CR 613.4b: levels are layer 7b.** ✅ **CR 508.1d: "attack a player other than you" is a requirement, not goad** (`attacks_elsewhere`; Kardur, Maximum Carnage).
- ✅ **CR 608.2b: every later target slot's filter is asked again on resolution** (`hole_departed_slots`).
- ✅ **Loses hexproof takes "hexproof from" too** (`Keyword::is_a`). ✅ **A keyword that is an activated ability** (cycling, equip, crew, saddle, ninjutsu) is one:
  `has_keyword_activated_ability` (Tazri, Tsabo's Web).
- ✅ **Tokens gone this turn are remembered** (`turn.gone_tokens`, `this_turns_card`): Admiral Beckett Brass, Geralf. ✅ **Heavy Fog and Deep Wood** ask what attacks as damage is dealt.
- ✅ **CR 610.3: every way off the battlefield into exile says where from** (`push_exiled_off_field`, beside each `remove_from_battlefield_to_exile`): Ketramose and Soulherder
  missed an Oblivion Ring and a flicker. ✅ **CR 701.38: a vote on cards is a vote** (extra votes, `Voted`, `VotingFinished`: Council's Judgment, Custodi Squire).
- ✅ **CR 603.7: "whenever that creature is dealt damage this turn"** is `Effect::WheneverDealtDamageThisTurn` (Arcbond), a delayed trigger and no granted ability.
  ✅ **CR 603.7b: an "at end of combat" that never comes lapses with the turn.** ✅ **CR 601.2c: a `CapTargetsAt` ability counts its X as it is activated.**
- ✅ **CR 903.9b: a commander bottomed instead of buried** (Wheel of Sun and Moon, Quintorius) is offered the command zone: `bottom_of_library_instead` (pod seed 34925).
- ✅ **`EventSpec::of_a_permanent`**: "an ability of a creature" isn't one a card in a graveyard has (Harsh Mentor and four more).
- ⚠ **A headless `ask_seat_amount` answers 0 under `AutoDecider`**, the bot its kind's best: a test over "any number" scripts an `Amount`.
- ✅ **A champion, a champion's victim, Mossbridge Troll's tappers, Liar's Pendulum's name** and three dozen more picks are a person's now.

## LANDED 2026-12-26 (`modern_decks` two-hundred-thirty-ninth, `01WRuXc4nE` routine) — three hundred more judge questions, and cards with more than one face

Tests `recent_b::judge_calls_{k..z,za..ze}`, `core_rules::free_cast_asks` over `recent_b::judge_kit` (every card as Commander prints it, state-based actions after each step). Pod seeds
34860-34919.

- 💡 **Same method, thirty classes of question, about one in forty wrong now** (it was one in twelve), and nearly all of the wrong ones were one subject:
  **a card that is more than one card, or has more than one face.** Layers, combat, copies, damage and the stack were right.
- ✅ **CR 712.8a: a modal card played as its back face stayed that face for the rest of the game**: a Bala Ged Sanctuary bounced was a land card in hand, a
  dead Tibalt was no Valki. One door: `CardInstance::play_back_face` (the front kept in `front_face`), undone by `revert_transform` in every other zone.
  A blinked Malakir Mire stays in exile (CR 400.4a), and a saved game reloads the face (`CardSnapshot::played_as_back`).
- ✅ **CR 712.11 (2020-09-25): "you may play lands from your graveyard" takes the land on the back**, and so does the top of the library (Crucible of Worlds,
  Oracle of Mul Daya); a permission to play a card from exile covers its other face at that face's cost, and a commander is cast by its back out of the
  command zone (Esika as The Prismatic Bridge). ✅ The bot never played the land on a modal card's back: `pick_land_back_to_play`.
- ✅ **CR 712.21 / 730.3c: a melded or mutated permanent came back as one card, or none**, from Cloudshift, Flickerwisp, Banisher Priest and Oblivion Ring:
  its cards remember the pile they left (`CardCold::pile_left`), "return that card" moves them all (`move_card_to`), and a link is written on each
  (`stamp_exiled`).
- ✅ **CR 715.3d: an Adventurer card waits in exile for whoever cast the Adventure**, not its owner (Thief of Sanity's Stomp): `CardInstance::adventure_of`.
  ✅ An Adventure, an Omen or a right half may be cast off the top of the library (`library_top_face_cast`) and, out of exile, costs what the permission says
  (`face_cost_from_exile`); a flashback given to a split card covers its right half (`cast_buried_half`).
- ✅ **CR 608.2h: "when you cast this spell" forgot the mana spent once the spell was countered** (Prossh made no Kobolds).
- ✅ CR 715.2a: "choose a card name" refused an Adventure's name, and read a back face by its front (`card_registry::lookup_face`).
- ✅ Skyclave Apparition and Severance Priest gone first still exile (their token is a second trigger), and one player gets one token for all they own.
- ✅ CR 613.8: Sliver Legion counted printed Slivers: an animated Mutavault wasn't one, a frogged Sliver still was.
- ✅ Settle the Wreckage targets its player (Leyline of Sanctity stops it).
- ✅ **The client: a person had no way to play a land out of a graveyard or anything off the top of a library** (Crucible, Muldrotha, Lurrus, Future Sight, Courser):
  `ClientView::zone_plays` (`game/zone_plays.rs`), on the graveyard's cast strip and in its browser.
- ✅ **CR 730: mutated onto a melded pair, the mutating card left the game** when the pile did (pod seed 34861 game 39), and a pile whose first card was
  transformed, flipped, face down, prototyped or a copy came apart as what it had been showing. The first card keeps what lies under it (`apply_mutate`),
  a copy knows whether it is the pile's or a card's (`TempCopy::in_pile`), and "every card of this permanent" is `component_cards()`. A saved game keeps the pile.
- ✅ **Scratch reset while its body was waiting for an answer**: a player asked mid-effect came back to an emptied pile (Plargg and Nassari cast nothing; its
  "unclaimed stash" line in a pod log was the lead) or a chosen number of 0 (Choice of Damnations drained nobody, or took every permanent). The census: a
  `self.x = …` straight after `run_effect(body)` resets only when `suspend_signal` is none, or the body goes in a `BindScratch`.
- ✅ The client's "game you left" could offer an older one: two names given in one second sorted 9 after 10 (`game_record::new_name`).
- **⚠** A test that puts a permanent straight into a Commander game (`resolve_effect`) hears its entry only at the next `check_state_based_actions`:
  `judge_kit::enters` settles. A duel sweeps mid-resolution, so ask a rules question in `judge_kit::pod`.

## LANDED 2026-12-26 (`modern_decks` two-hundred-thirty-seventh, `01WRuXc3aQ` routine) — two hundred judge questions, and mana with strings attached

Tests `recent_b::judge_calls{,_b..j}`, `recent_b::{playtest_o,playtest_p,unknown_event_b}`. Pod seeds 34740-34799.

- 💡 **The method: the question a judge is asked, written as a test before looking at the engine** (Humility and Opalescence, a fight with one side gone,
  Food Chain and Misthollow Griffin). 210 of them, about one in twelve wrong; each wrong one was read for its class:
- ✅ **CR 106.6 / 601.2h: restricted mana.** `ManaPool::total()` leaves it out, and everything that asked "how much was spent" or "how much is unspent"
  asked `total()`: converge, adamant, "if no mana was spent to cast it", Omnath, mana burn. `floating` / `floating_of` count it.
- ✅ **CR 106.6: what a payment is for.** Adventure and split halves, a card cast from exile (Food Chain with Misthollow Griffin), madness and a cast made
  as something resolves paid as nothing in particular, so creature-only mana refused them; equip, reconfigure, cycling, reinforce and ninjutsu weren't
  abilities, so abilities-only mana refused them and spells-only mana paid. A special action and "you may pay" are neither (`not_a_cast_or_activation`).
- ✅ **The colors spent** were kept by the ordinary cast alone: ten more cast paths stamp them (`stamp_spent_colors`, `cast_mana_spent_by_color`), and
  `finalize_cast` reads converge off them. **A madness cast counted as paid with nothing** (Lavinia countered it).
- ✅ CR 118.9d: under Omniscience a kicker, buyback or entwine costs only itself. CR 616.1f: a second Academy Manufactor replaces the first's three (nine).
- ✅ CR 613.4a / 208.2a: a stripped `*/*` is 0/0 or its printed other half; Station's size is 7b. CR 606.4 / 614: a loyalty ability's plus meets "if you
  would put" (Vorinclex, Pir), and Doubling Season doubles no counter put as a cost.
- ✅ CR 704.5m: Animate Dead with nothing to bring back is swept. CR 702.18a: equip and reconfigure ask whether their target can be targeted.
- ✅ CR 103.5a / 902.5: opening hands and mulligans take the Vanguard's hand modifier (and Sovereign's Realm's). CR 702.88a: a permanent spell rebounds.
- ✅ A name-scoped static ("creatures with a chosen name get") reached no layer; the legend rule keeps the Dark Depths with fewer counters; a target in the
  command zone was no card to a filter (`requirement_card_off_battlefield`).
- ✅ **From the pods:** CR 601.3: a free cast went round "cast this spell only if" and lost the spell that offered it (Invoke Calamity). CR 205.1a: what
  stopped being a land kept its land types for the printed fast paths (`land_types_may_change`, the twin of `creature_types_may_change`).
- **73 playtest and Unknown Event cards** (CARD_BACKLOG). New rules of their own: commander enchantments (`follows_its_commander`), lands that cost mana,
  life staked in secret, counters that work backwards, an emblem that saves once, "you can't attack with an odd number".
- **Right already, asked anyway:** the other 180-odd, which stay as tests.

## LANDED 2026-12-26 (`modern_decks` two-hundred-thirty-sixth, `01WRuXc3bL` routine)

Tests `recent_b::playtest_{j,l,m}`. Pod seeds 34680-34739.

- ✅ **Unstable's Contraptions** (`game/contraptions.rs`): the Contraption deck, three sprockets, the CRANK! counter (a turn-based action as the upkeep
  begins: pushed and resolved at once, so a person can be asked and nobody can answer it), assembling, reassembling, the scrapyard. 45 Contraptions, 23
  cards that assemble. **Steamflogger Boss's second line was missing**: `StaticEffect::RiggersAssembleTwo`.
- ✅ **Hosts and augment** (`game/augment.rs`, 34 cards): one merged pile (`CardInstance::combine`), read back by `CardDefinition::augmented`.
- ✅ **Last and triple strike**: the combat damage step comes round once more for them (`last_strike_step`, a `ColdState` field).
- ✅ **CR 718.2: an Attraction deck a player lists came to no game.** `decklist` filed it and `LobbyDeck` dropped it; it is checked
  (`format::validate_supplementary_deck`: ten cards, no two alike) and seated now (`series::seat_supplementary`), and so is a Contraption deck.
- ✅ **Whose creature a headless seat picks, a second time** (`prefers_friendly_target`; the first was the two-hundred-thirty-third's, by results). What
  shows nothing at once was read as hostile by default, or friendly by keyword:
  - **Given away to an opponent's creature:** a granted trigger (Acidic Dagger, Trash the Town, Sygg, Blitzball Stadium, Verdant Rebirth, Dragon-Cursed
    Halls); every rescue: regeneration (Death Ward, Asceticism, Reknit, some fifteen), a damage shield (Samite Pilgrim, Indestructible Aura, Anoint, some
    twenty), a shield or charge counter (Boon of Safety, Coretapper), "when it dies this turn, return it" (Undying Malice, Feign Death, Graceful
    Reprieve, Malakir Rebirth, Adarkar Valkyrie), a chosen color's protection (Bathe in Light), Silhouette, Overblaze, Terrifying Presence.
  - **Done to its own:** "attacks this turn if able" (Into the Fray, Boiling Blood, Incite, Nahiri, Basandra, Heckling Fiends, Rage Nimbus, Imp's
    Taunt, Courtly Provocateur), The Pandorica's exile out of phase, Arachnus Spinner's web, Wistful Thinking on itself, Death by Dragons for the others.
  - A step that only names the target or recolors it takes no side (`says_nothing_of_sides`); a shape no one step decides is `sequence_side`: Pharika
    and Funeral Pyre exile their own card for the token.
- 💡 **`meta_sweep idle`** (new): an aim that shows nothing yet, `own` or `theirs`: 2,965 rows, most a source's own ability; read those with a
  `TargetFiltered`. **`reloaded`, `interrupted`** (new): the game saved and loaded with the ability on the stack, after it, and before each answer
  everyone is asked for: **no difference in the whole catalog.** At `opt-level=1` (20 minutes to build) a relation takes half a minute to eight.
- ✅ **CR 111.7: a token copy of an Attraction lay in the junkyard for the rest of the game.**
- 💡 `preview_gaps.py` left out Scryfall's `host` and `augment` layouts, so 34 cards were missing from every gap list.

## LANDED 2026-12-25 (`modern_decks` two-hundred-thirty-fifth, `01WRuXc3q8` routine) — locks nobody gets round, and what an as-enters effect does

Tests `core_rules::table_locks`, `recent_b::playtest_{h,i}`. Pod seeds 34620-34679.

- 💡 **`meta_sweep`'s lock modes** (`meta_sweep_parts/locks.rs`; half a minute each on a binary built at `opt-level=1`, many minutes at 0): every card
  played beside a permanent that says what can't happen (35 modes: `caged`, `nosac`, `noland`, `nosearch`, `taxed`, ...); a row is an arm that skipped the
  door. `scripts/lock_rows.py` drops the rows the card's text explains. Also `whole` (every card is in one zone, under one owner), `settled` (state-based
  actions have nothing left), `leak` (a hand or library seen by who shouldn't), `ally`.
- ✅ **CR 614.17: cards lifted off a library entered past Grafdigger's Cage** (some forty digs, reveals and polymorphs: Collected Company, See the
  Unwritten): `place_from_library` puts them back on the bottom. No card at all is manifested past it (ruling 2019-07-12).
- ✅ **Worms of the Earth: a searched land entered anyway** (some 190 cards, Rampant Growth to Path to Exile): the gate is
  `battlefield_entry_from_zone_blocked`, which knows lands now.
- ✅ **Sigarda, Tamiyo: an effect's sacrifice or discard went round the shield** in twenty arms (`can_be_sacrificed`, `shielded_from_discard`, both by
  `resolution_causer`; a cost is your own). A punisher's "unless" no longer offers it. **"Discard down to the fewest" against Tamiyo never ended.**
- ✅ **Battles' defense and a token's or land's loyalty go through the counter doublers** (`scale_entering_line`); Rasputin's cap is read after the lock.
- ✅ **What an as-enters effect does is heard** (`pending_cost_events`): life, counters and discards on entry, and what a dead exiler gives back.
- ✅ **CR 701.3b: an Aura that arrives attached, or is moved, "becomes attached"** (`moved_aura_events`, `enter_attached`): Role tokens, searched and
  returned Auras; Siona and Eriette heard cast ones only.
- ✅ **CR 101.2: "you may cast your commander" and "cast a copy of a random card"** met neither Drannith Magistrate nor Teferi.
- ✅ **CR 118.9d: a spell cast "without paying its mana cost" as something resolved owed no tax** (Thalia, Sphere of Resistance, Trinisphere): cascade,
  discover, rebound, suspend, "you may cast it" — some 170 cards, one funnel (`cast_card_aimed`). Madness is taxed and discounted.
- ✅ **CR 613.7: a trigger or an activated ability an Aura, an Equipment, a static or an effect gave outlived a "loses all abilities" that came later**
  (Dress Down over Snake Umbra, over The Tabernacle): `grant_stripped`, `host_bonus`; an earlier strip still leaves the grant.
- ✅ **CR 205.1a: a permanent that stopped being a creature kept its creature types for the printed fast paths** (The Warring Triad, a God under eight
  cards; three-seat pod 34637): `creature_types_may_change`.
- ✅ **CR 102.3: "[creatures with flying] your opponents control" on a static took a teammate's** (`spare_teammates`); Tempting Wurm asked one.
- ✅ A tutor for "a card" revealed it under Aven Mindcensor; paying any amount of life under a life lock panicked (Minion of the Wastes, Nameless Race);
  Madcap Experiment dealt no damage; Assemble the Team didn't search.
- New primitives: `Keyword::AlsoCommander`, `R::CreatesToken`, `Value::{LifeGainEventsThisTurn, DistinctManaValuesPlayedThisTurn}`,
  `Effect::{SearchTopThird, ForgetChosenModes, StripCommander, RandomMissingToken}`, `StaticEffect::{MatchingLoyaltyAbilitiesCostExtra,
  CommanderDamageToOpponentsTripled, YourDamageOfExactlyBecomes, CreaturesEnterAsCopyOfNamed, SpeedUncapped, KeepsEveryRole, YourSpellsHaveSplitSecond}`.
- **⚠** `StaticEffect::CantBecomeUntapped` is per object (`This`, `AttachedTo(This)`, `ChosenPermanentOfSource`): a global form does nothing.

## LANDED 2026-12-25 (`modern_decks` two-hundred-thirty-fourth, `01WRuXc6Hz` routine) — the Unknown Event cards, and the readers of the printed type line

102 cards of Scryfall set `unk` (`decks/unknown_event_{a,b,c,d,e}`; tests `recent_b::unknown_event`, `core_rules::current_types`). Pod seeds 34560-34619.

- ✅ **CR 613.1d: some twenty readers asked the printed type line, not the current one**: the legend rule and Sharkey under a lost or gained supertype
  (`has_supertype_now`), land counts and untap locks (`is_land_now`), sector assignment, Crackling Doom's greatest power, Spacecraft and Treasure mana.
  What is left of `definition.is_*` was read: off the battlefield, or a bot's guess.
- ✅ **CR 113.6b: a static that prints the command zone (`statics_in_command_zone`) reaches every gather now**, not cost reductions only: anthems, keyword
  grants, type changes, granted triggers. The door is `command_zone_statics_active()`; `offboard_keyword_grants` counts such a card whole.
- ✅ **"Once each turn" on a granted or attached trigger** has an index of its own (Well Rested shared one with its host's first trigger).
- ✅ **"Each [creature] deals N damage to any target" is hostile** (`EachDealsDamage`): a bot shot itself with Princess Snowfall's Dwarves.
- ✅ **CR 115.2: "target card from a graveyard" as `target_filtered(R::Any)`** (Restless Cottage, a dozen Lorehold cards) could take a permanent; write
  `R::Any.from_any_graveyard()`. Territorial Kavu's was a pick at resolution, not a target.
- ✅ **A body behind "you may pay", "discard", "reveal any number", "exile from your graveyard" or a die is aimed as the body is** (`paid_body` in
  `slot_owner`): Jubilant Mascot, Neyith, Ivy Seer, Forgotten Harvest and Growth Spurt grew an opponent's creature; Emeritus of Truce gave them the
  Inkling; Overtaker stole its caster's own ("gain control" written `to: You`).
- 💡 **`meta_sweep priced`** (the printed cost to the pip casts it, one mana less doesn't) and **`lapsed`** ("this turn" is over a turn later): new
  relations, under two minutes each. Both ran to the end, 280 and 296 rows, every one printed (a reduction, a Phyrexian symbol, a source that taps for
  its own cost; a counter, a Role, a sacrificed anthem): **no bug**.
- The two-hundred-thirty-third wrote 41 of the same cards at the same time; theirs are kept, and this run's tests check them (Drop Bear's Koala and size, a
  day counter, The Paradise Bird's rulebreaker).
- **⚠** `Effect::OverTriggerBatch` under combat damage is filled only when it is the outermost effect (The King of Grixis).
- New primitives: `R::{NameWordsAtLeast, NameLettersAtLeast, NameStartsWith, IsPlaytest, ManaValueAtMostDevotionTo, PlayerWithPoison}`,
  `Value::{DevotionToHybrid, LongestManaCurve, RootUp}`, `Effect::{EndDayAndNight, ResetCommanderTax, ForgetCommanderDamage}`,
  `Value::{FoodsSacrificedThisTurn, CreatureTypesInPlay}`, `RulebreakerCards::Any`.

## LANDED 2026-12-25 (`modern_decks` two-hundred-thirty-third, `01WRuXc3fY` routine) — whose side a headless seat aims at, INCOMPLETE_CARDS' last rows, 79 un-set cards

Tests `core_rules::last_rows`, `recent_b::playtest_{f,g}`. Pod seeds 34500-34559.

- 💡 **`meta_sweep aimed`** (new relation, 25 seconds over the catalog): the one target of a seat nobody answers for, against every legal target on the
  other side; a row is an aim the seat would be better off reversing. 472 rows on its first run. Auras (cast from hand the bot picks their host itself)
  and answers with a token for the victim (Beast Within) are the harness's; the rest was real:
  - **A pump written `0 - X` or `-2 - X` read as a gift** (`value_is_non_negative`): 33 cards (Death Wind, Kagemaro, Erebos's Intervention, Liliana of the
    Dark Realms) shrank their caster's own creature.
  - **"Untap target creature and gain control of it"** took its caster's own (Overtaker, Bringer of the Red Dawn): the theft decides now.
  - **"Target player" for what strips a hand, a library, a pool or a whole board** went to the caster unless its effect was on
    `player_slot_is_hostile`'s list (Identity Crisis, River's Rebuke, Memoricide, Sudden Spoiling, a damage inside a `ForEach`, `WithX` or
    `DamageCantBePrevented`): the list has them, and a step that says nothing of sides (a color, a revealed hand) no longer decides.
  - "Target player gains N life" went to an opponent; a card "to its owner's hand" came out of an opponent's graveyard first (Revive the Fallen);
    doubled power, a keyword counter and a 4/4 base were not gifts; an Aura cast for free landed anywhere, and one whose bonus is a
    static (Eldrazi Conscription, Splinter Twin) read as hostile to every bot (`host_gains`).
- ✅ **`swamped` / `sworn` / `arted`, run to the end.** `swamped`: clean. The other two found readers of the printed line:
  - **`R::HasCardType(..)` never read the layers** (all three requirement walkers): some 220 filters ("nonartifact creatures" beside Encroaching Mycosynth,
    affinity, "for each artifact"). It is the named leaf now (`R::Artifact`, `R::Creature`, ...).
  - **CR 613.8: a supertype is a leaf family of its own** (`leaf::SUPERTYPE`): "legendary creatures you control get" (Day of Destiny, Jodah, Mirror Box) reads
    what Leyline of Singularity or the Ring made legendary. `is_legendary_here`, `is_snow_here`; the last known information keeps it (Nasty End).
  - **CR 613.8: "as long as …" over a pump or a keyword is asked in phase two** (`Gated`): `WhileCondition` and an attachment's host riders (Kolvori,
    Combat Research, Shield of the Oversoul) saw the printed host. The re-run takes a pass a link: Mycosynth, March of the Machines, an anthem.
  - Radiance reaches the kind its target line names, not every type the subject has.
- ✅ **"This combat" and "this turn" are two block logs** (`GameState::combat_blocks`): Cathedral Membrane, Infernal Medusa, Tolarian Entrancer, Urborg Panther and
  Baneclaw Marauder read the combat's, Venomous Breath (`Selector::BlockPartnersThisTurn`) and Defiant Vanguard the turn's.
- ✅ CR 509.1c: `Keyword::MustBlockEach` (Blaze of Glory). CR 508.4: Jet's creature attacks whom you pick. CR 608.2h: a `*/*`'s last known base power is on its
  snapshot (Kodama of the Center Tree). A pick that "you may put onto the battlefield" may go to hand (`LookPick::may_keep_in_hand`: Break Out, Whiskervale
  Forerunner). `Effect::HealInsteadOfDestroyedThisTurn` (Pyramids), `AttackingDoesntTapThisCombat` (Johan), `EndCopiesFromThis` (Niko).
- ✅ Vaevictis's sacrifices all come before any reveal; Skeletonize wants its damage dealt; Decaying Soil looks back; two Heliod's Punishments count apart;
  Shuriken deals its own damage; Riveteers Provocateur skips a card with blitz.
- Rows found right already and dropped: Defiant Vanguard, Etched Slith, Aphetto Dredging, Rielle, Axgard Artisan, Balduvian Fallen.

## LANDED 2026-12-25 (`modern_decks` two-hundred-thirty-first, `01WRuXc3u8` routine) — INCOMPLETE_CARDS' last ten lists, and the class behind each row

Tests `core_rules::listed_corners`. Pod seeds 34400-34459. A row was one card; its class was usually more.

- ✅ **CR 701.23 / 614: "search graveyard, hand and library for cards with that name" is one door**, `Effect::ExileNamesakes` (`named_exile.rs`, 33 cards):
  a barred search still strips the other zones, a person takes any number, Aven Mindcensor cuts the depth.
- ✅ **CR 101.4: an edict on several seats is chosen by all, then happens at once** (`table_choices.rs::seats_sacrifice`), and so are "all but N", "half",
  forage and Living End. In Commander; a duel is unchanged.
- ✅ **CR 611.2c: a rule for the turn binds what arrives later** ("can't attack", "blocks if able", a group's prevention). "Those creatures" (Call for Aid) is a
  fixed set: the conversion is the card's, not the engine's. Two fogs no longer overwrite each other's scope (`raise_fog`).
- ✅ **CR 701.43a: exert and "your next untap step" name a player** (`CardInstance::untap_skip_seat`, some fifty cards): a stolen creature untaps for its new
  controller.
- ✅ **CR 615.1 / 609.7: "a source of your choice"** for Eye for an Eye and Dark Sphere.
- ✅ **CR 702.184a: the power of a creature tapped for a cost is read on resolution** (`Effect::WithTappedPower`; station, Impelled Giant); a chosen
  creature's is `Value::ChosenForCostPower` (Close Encounter, Monstrous Emergence, Dragon's Fire).
- ✅ **CR 603.12: "when you do" is a trigger of its own** on some twenty more cards, and it keeps what set the enclosing ability off: "it" and "that
  much" were the source and 0 (Halana bit for her own power, Spare Dagger's damage came from the Dagger).
- ✅ **Several permanents leaving by one effect are one event** when each is judged (Pernicious Deed) or bounced (`damage_run.rs`; Commander).
- ✅ **"Of an opponent's choice" is announced** for The Abyss, Magus of the Abyss, Echo Chamber, Mausoleum Turnkey: `OpponentChoosesPermanentThen`.
  `PlayerChoosesToDestroy`, `TokenCopyOfOpponentChoice` and `ReattachTargetAura` are gone.
- ✅ Doubling a negative life total; a lock's tap that taps nothing is no event; an exile at end of combat is heard; counters of each kind are asked per kind.
- ✅ Some ninety more cards, each a ruling's corner (Enchantment Alteration, Mister Negative, Moment of Truth, Fight or Flight, Pyxis of Pandemonium, Assembled
  Alphas, Bleeding Effect, Echoing Deeps, …).

## LANDED 2026-12-25 (`modern_decks` two-hundred-thirty-second, `01WRuXc4Jq` routine) — "you may search", INCOMPLETE_CARDS' open rows, 62 software and playtest cards

Tests `recent_b::cmdr_dec25_g`, `recent_b::playtest_{d,e}`.

- ✅ **CR 701.23 rulings (Leonin Arbiter, Stranglehold, Mindlock Orb): a player who can't search still does "then shuffle"**, and one who
  "may search" can't choose to, so shuffles nothing. The engine did neither shuffle. `Effect::OneSearch { may }` /
  `shortcut::may_search` is the printed "you may search": only a person is asked (a bot always searches), so no bot's play moves.
  82 cards said "may" and had no may: 64 where they are defined, 18 frozen ones in `commander_texts.rs`. ⚠ A new "you may search"
  takes `may_search`, not a bare `Search`, or it shuffles under a lock.
- ✅ **CR 603.4, the last of the "if"s**: Nissa Vastwood Seer, Rufus Shinra, Scourge of the Throne, Pelt Collector (Commander text), Kozilek the
  Great Distortion ask again on resolution; Sage of the Skies, Tokka & Rahzar and the Arena survival / infusion / end-step cards no longer trigger on a false one.
- ✅ **CR 701.3b: "attach target Aura to another creature" targets the Aura alone**: the host is chosen on resolution among those it can enchant
  (Crown of the Ages, Autumn-Tail, Enchantment Alteration, Glamer Spinners; `choose_one.rs` filters any `Attach` to `chosen_one()`).
  Infectious Rage's random host is one it can enchant.
- ✅ **A per-player loop dropped a parked pick**: "each player chooses a creature type and …" ran on past a person who was being asked
  (Grave Sifter, now "any number"). It is a `Seq` of `BindScratch`es (`ScratchBinding::ChosenCreatureType`).
- ✅ Picks nobody was asked for: each counter kind for Bribe Taker and Exotic Pets, Goblin Festival's new controller. Doubling Chant is one search
  whose finds enter together. Run Away Together wants two controllers.
  Gomazoa shuffles the owners. Rampaging Raptor: that player's battle. Assembled Alphas: once a blocker. Delaying Shield, Chariot of the Sun
  (`SetBasePT` with `power: BasePowerOf(same)` sets the toughness alone), Thalakos Dreamsower, Earth Rumble.
- ✅ New: `R::NameContains`, `R::ProtectedByTriggerPlayer`, `Value::NoncreatureSubtypesInAllGraveyards`, `Keyword::BedtimeStory`, statics
  `OpponentsTokensAndCountersHalved`, `IgnoreActivateOnlyAsSorcery`, `ReplaceControllerLossWithTransformSelf`.
- Rows found stale and dropped: Might of Old Krosa, Golgari Raiders, Unbreathing Horde, Swordsworn Cavalier.

## LANDED 2026-12-25 (`modern_decks` two-hundred-thirtieth, `01WRuXc4Xb` routine) — printed where the current one counts, and fifty listed corners

Tests `core_rules::residual_clauses`, `core_rules::cr_subrules_zb`. Read: INCOMPLETE_CARDS' last lists, then the class behind each row.

- ✅ **CR 105.2 / 613.1e / 709.4b: a card's colours are `colors_here` / `color_set_here`** (painted by Painter's Servant or Mycosynth Lattice, both
  halves of a split card), not `definition.printed_colors()`: some fifty readers (imprints, pitch costs, named discards, devotion-like counts).
- ✅ **CR 202.3 / 709.4b: a card's mana value is `zone_mana_value`**: some seventy-five readers took the front or fused cost.
- ✅ **CR 205.3 / 604.3: creature types and types by zone**: `creature_types_now`, `is_land_now` (22), `computed_is_creature`, which now answers for
  Grist and granted types off the battlefield (24).
- ✅ **CR 613.8: a live filter waits for the changes it reads.** `AnthemForFilter[If]` (condition too), `GrantKeyword` and `SetBasePtForFilter` with a
  filter that isn't card-only go on the gather's `late` list (`LateStatic`) while anything changes a characteristic; a size in `counts_the_board` is
  counted after colours as well as types (Faeburrow Elder, Earthen Ally, Blessing of the Nephilim, Common Cause, Konda's Banner).
- ✅ **CR 613.1f: impending, sunburst, umbra armor, "may choose not to untap" asked a stripped permanent** (`audit_strip_reads` floor 147).
- ✅ **CR 707.10: copies of loyalty, {X} and costly abilities are triggers that take new targets** (`loyalty_copy.rs::push_copy_trigger_of`).
- ✅ **CR 702.97a: scavenge counts the power the card had in the graveyard** (`Value::SacrificedPower`).
- ✅ **A trigger per source of damage names its source** (`EventSpec::per_damage_source` on SelfSource triggers fans out; Tephraderm, Phyrexian Obliterator,
  Belltower Sphinx, Crag Saurian); Rain of Gore spares combat lifelink; Possibility Storm digs for a spell that is gone.
- ✅ Cards: Historian's Boon, Vraska (Swarm's Eminence, the Unseen) and her Assassins, Ghyrson Starn, Reaper of Sheoldred, Rona, Archfiend of Spite,
  Saw in Half, Medomai's Prophecy, Rowan's Talent, Curse of Hospitality, Subira, Foot Chopper, Neerdiv, Gomazoa, Veteran Adventurer, Siege Dragon, Fear
  of the Dark, Guild Artisan, Sword Coast Sailor, Agent of the Shadow Thieves, Delaying Shield, Thalakos Dreamsower, Poetic Ingenuity, the Trophy /
  Tribute / Trinket Mages, Goblin Festival, Grave Sifter, Niv-Mizzet Reborn.
- ✅ **CR 614.1a: "a creature dealt damage this way would die" exiled one whose damage was prevented** (Anger of the Gods and fourteen more):
  `shortcut::damage_exiles_if_it_kills` rides the damage.
- ✅ More corners: Eluge's "{U} (or {1}) less" takes blue pips first; Crown of the Ages' new host is chosen, not targeted; Run Away Together with one
  controller left; Rampaging Raptor's battle is that player's; Kathril's hexproof variants; Bribe Taker asks per kind; the Quicksmiths' lent ability
  doesn't come back with control (CR 611.2b).
- 💡 **`meta_sweep` against the printed line** (`meta_sweep_parts/printed.rs`): `tinted` `typed` `arted` `sworn` `swamped` `keyed` `abled` play a board
  where a static gives every card a colour, creature type, artifact, legendary, Swamp, keyword or ability against one where it is printed on them. A row
  is a reader of the printed line, or a card that asks for "no abilities" / "colorless" (false).
  `typed` ran to the end, one real row (the type a headless seat names is counted on the current types); `keyed` and `abled` were stopped part-way,
  the harness's rows but for the one below. `swamped`, `arted`, `sworn`: run to the end by the two-hundred-thirty-third (five minutes each).
- ✅ **CR 113.10: "creatures with no abilities" counts a granted activated or triggered ability** (`is_granted_an_ability`: Muraganda Petroglyphs, Ruxa) and
  not a stated fact ("can't be blocked", what Ruxa says of combat damage: `Keyword::states_a_fact`).

## LANDED 2026-12-25 (`modern_decks` two-hundred-twenty-ninth, `01WRuXc6ho` routine) — triggers that skipped the door, picks nobody was asked for, five previewed cards

Tests `core_rules::cr_subrules_{u..z}` (170, one interaction each), `recent_b::previews`. About one new test in fourteen failed on a real bug:
the interactions of much-played cards are mostly right now. **What paid was reading the class behind each find.**

- ✅ **CR 603.10a: a creature with a targeted dies trigger, first to die in a state-based sweep, missed everything that died with it** (Blood
  Artist in combat or under Infest). Its own trigger dispatches a batch as it is pushed, which cleared the snapshots (`death_snapshot_hold`).
- ✅ **CR 702.74a / 702.175a: evoke's sacrifice and offspring's token are enters triggers**: Torpor Orb, an opposing Elesh Norn and Humility stop
  them, Panharmonicon doubles offspring. ⚠ A trigger pushed by hand asks `etb_trigger_multiplier` and `lost_all_abilities` first.
- ✅ **CR 614.12: fading, vanishing, bloodthirst and devour counters under Humility.**
- ✅ **CR 702.145: a daybound *spell* made it day, countered or not.** Only a permanent does; nothing but day and night transforms one
  (Moonmist did); one that gets daybound back at night turns at once (`settle_day_and_night`).
- ✅ **CR 616.1: "that much plus 2" went before a doubler** (Torbran under Furnace of Rath). The damaged player orders them: after a doubler,
  before a halver, and never onto damage reduced to nothing.
- ✅ **CR 303.4a: Animate Dead and Dance of the Dead target their creature card as they are cast** (`shortcut::enchant_buried_creature`; the
  spell's target is handed to the enters trigger). Animate Dead in Commander only: its duel text is frozen.
- ✅ **Picks the engine made for a person**: the creature sacrificed for emerge or as an offering (CR 702.119a), Infernal Tutor with no hand (it
  took the top card), Isperia, Scholarship Sponsor, Natural Balance, Borderland Explorer, Gaea's Balance, Global Ruin, Planar Overlay, the Aura
  searches. The searches among them ignored Ashiok and Opposition Agent too. `audit_silent_pick.py` reads "the first match" as a pick now.
- ✅ **CR 601.2c: Etali's free Soulfire Eruption aimed at its own caster.** `player_slot_is_hostile` read a body with an `If`, or with a step
  aimed at nobody (exile a card, scry), as a gift; 35 cards change sides (Peek, Tribute to Hunger, Addle). A hostile "any number of targets"
  goes on from the seats to the opponents' permanents. Found by a drawn pod.
- ✅ `CRAB_POD_SALT_NAMES` without `CRAB_POD_SALT` dealt nothing in and said nothing: it salts four a deck now, and calls out unknown names.
- ✅ Auratouched Mage took an Aura from the hand or graveyard, and nothing went to hand once she was gone.
- ✅ **CR 724.5, client: a person controlling another player's turn could not pass that player's priority**, so the match stood still
  (`ClientView::you_act`). ⚠ Not looked at in a running client.
- ✅ CR 608.2d: "tap or untap" and "your choice of" on the last 14 cards that announced it. Muldrotha: one land a turn. Arcane Denial and
  Indentured Djinn: how many is said once.
- ✅ Previewed cards (`decks/previews.rs`): Beta Ray Bill, Hela // Dark Tutor, Rise from the Nether, The Noble Serpent, Xeketh. **Vengeance** is an
  Aftermath half on a permanent card (`CardDefinition::vengeance`): the main half's characteristics alone outside the stack.
- 💡 `scripts/cr_coverage.py --uncited 702 704` lists the subrules no test or engine comment names (~1,400; most are definitions).
- **OPEN:** a person who controls another player still sees their own hand row; the controlled hand is only in that player's panel.

## LANDED 2026-12-25 (`modern_decks` two-hundred-twenty-eighth, `01WRuXc3NA` routine) — the last seated cards against their own rulings, and targets an opponent chooses

Tests `recent_b::cmdr_dec25_{e,f}`. Eight readers of ~485 cards each over the 3,884 left by the two-hundred-twenty-seventh (same method):
~125 of them wrong (3.2 %), ~200 cards put right with the others that shared a mistake. What is left is INCOMPLETE_CARDS' last list.

- ✅ **CR 601.2c: "target … of an opponent's choice" is a target** (`announced_pick.rs`): picked once the action that put the item on the stack is
  over, heard by ward and hexproof (the controller's, not the chooser's), checked again on resolution; the ability can't be activated with nothing to
  pick. Arena, Magus of the Arena, Volcanic Offering, Cuombajj Witches, Karplusan Minotaur, Mogg Assassin, Preacher, Evangelize, Diaochan, Erithizon,
  Bladegriff Prototype, Nova Pentacle.
- ✅ **CR 107.1b: "+X/+X, where X is its power" with a negative power shrank the creature** (35 cards; `Value::NonNeg`). "Double its power" stays signed.
- ✅ **Exploit's targeted payoffs chose their target as the creature entered**: a reflexive trigger now, so an exploit needs no legal target.
  Headless, a reflexive "counter target spell or ability" found no target at all: the multi-slot auto-picker never looks at the stack
  (`push_reflexive_trigger` falls back on the single-slot one; in the shared walker it moves the duel goldens).
- ✅ **CR 608.2d: "gains your choice of flying or haste" was a mode announced with the ability** (`shortcut::your_choice_of`, 22 cards, and Vhati il-Dal).
- ✅ CR 701.21a: "sacrifice it at the beginning of the next end step" took a creature its reanimator no longer controlled (Footsteps of the Goryo and
  four more: `SacrificeAtNextEndStep`, not a delayed `SacrificePermanent`).
- ✅ **CR 608.2b: a spell with several graveyard-card targets still moved one that had changed zones.**
- ✅ CR 113.7a: an eminence trigger does nothing once its commander has changed zones (`mark_gone_on_stack`).
- ✅ CR 701.17b: "you may mill N" isn't offered over a shorter library. CR 104.4a: "each player with exactly 13 life loses" is one event.
- ✅ CR 508.4: a creature put onto the battlefield attacking by Winota or Najeela attacks whom its controller says.
- ✅ CR 603.2c: "attacks a planeswalker you control" is once for each planeswalker (Oath of Kaya; the defender-side walk ignored `batch_per_defender`).
- ✅ CR 303.4g: an Aura put onto a host it can't enchant stays where it was (`AttachAuraFromGraveyardTo`). CR 303.4f / 110.2a: a returning Plague is its
  ability's controller's.
- ✅ "Tap or untap" asks a person, and a bot no longer untaps an opponent's permanent. Forgotten Ancient may keep some of its counters.
- ✅ `SpellWasKicked` reads the permanent's own kick outside enters triggers (Skizzik); a copy nobody cast was "cast during your main phase".
- 💡 The common finds this time: an "if" or "it" not checked once the source had left (counters taken off last known information, `shortcut::this_can_lose`);
  a "when you do" resolved inline (`Reflexive`); "equal to the number of" as a 7c bonus; an Aura's trigger acting on its host at resolution.
  An equipped creature's combat damage has the damaged player as `TriggerSource`: "it" needs a `YourControl` trigger with `dealer_filter: IsHostOfSource`.

Moved verbatim from TODO's NEXT:

- 3σ′. **Two-hundred-seventeenth (`01WRuXc44T`): specialize, heist, prismatic, incorporate, actualize** — 649 of Arena's ~794 own cards are in (`decks/alchemy_{a..j,o}.rs`; tests `recent_b::alchemy_*`), on `effects/digital.rs`. **⚠ A specialized face is a card of its own (`CardDefinition::specialized`): skip it wherever cards are offered (decks, random conjures, the builder). ⚠ A perpetual change is written into the definition *and* logged with its values fixed (`perpetual_changes`), which is what a face replays: a new `Perpetual` field goes in `write_change`, a new value in `fixed_change`. ⚠ `Effect::SpellGainsTrigger` bakes (gone with the permanent): a trigger meant to last is `Perpetually`.** `EventScope::SelfSource` hears the permanent's own `Performed` acts now. **Best next moves:** `scripts/digital_gaps.py` lists the 145 left, docs/CARD_BACKLOG "Arena's own cards" what each needs (a trigger that works in exile, counters of any kind removed, "put into your hand from your library", "wasn't chosen during your last combat" would take ~15); Path of Ancestry's rider under a doubler; a sixth census relation.
- 3ρ′. **Two-hundred-sixteenth (`01WRuXc4pN`): Arena's own cards** — seek, conjure, perpetual changes, spellbooks, double team, boons, intensity, starting player (shorthand `alchemy_kit`, spellbooks `alchemy_books`). They are `is_digital_only`: a constructed or Commander deck refuses them and the unseated deal skips them unless `CRAB_POD_SALT_NAMES` names them. **⚠ Read `copiable()` for a copy (it strips perpetual changes), and list a new holder of definitions in `perpetuate`. ⚠ A conjured card is no token and in nobody's starting deck: `is_conjured`.** Upkeep keywords (echo, cumulative upkeep) ask the doublers now (CR 603.2d).
- 5σ′. **Gates (two-hundred-seventeenth, `01WRuXc44T`):** suite, client aside, 33,104 run strict without the precon long pole: 3 failures, two wrong tests and two unreviewed audit rows, one of them hiding a real gap (exile and "whenever you attack"); fixed, then 3,998 affected tests re-run green but one test's setup, fixed and re-run (144 / 0). Goldens hold; release-fast and the client type-check; clippy not finished (engine lints read, client's not). Pools fixed / cube / sos / sealed 499,324 / 752,298 / 463,150 / 1,066,146 as before, `determinism ok`. Pods 33860-33880, 8,680 games, 2-8 seats, the 276 new cards dealt in (`CRAB_POD_SALT=45`), plain / concede: **0 panics, 0 stalls, 0 caps**, one real draw.

## LANDED 2026-12-25 (`modern_decks` two-hundred-twenty-sixth, `01WRuXc4gp` routine) — the Comprehensive Rules subrules no test names

Tests `core_rules::cr_subrules_{a..t}` (420, one interaction each). Method: list the CR subrules no test cites, write a test where the
engine could plausibly be wrong, then the same with famous rulings of old staples; run a batch, fix the failures. **About one test in seven
failed on a real bug** in the first half, one in ten at the end; the batches on layers, new objects and keyword instances paid best, tribal and
combat staples were clean.
💡 **A test belongs where an effect changes what another reads** (type changers with counters, locks, costs); a famous card alone rarely fails.

- ✅ **Layers (613):** the second pass hands a set its computed land types (Kormus Bell under Urborg, Conversion after Blood Moon), card types
  after the *other* changers (March of the Machines under Mycosynth Lattice), and "no abilities" (Muraganda Petroglyphs, Ruxa); a land set to a
  basic type loses its statics (305.7); a size that counts the board (Cranial Plating, Master of Etherium, Heedless One) counts it as changed: the
  gather runs again over its own type changes when both share a board (`counts_the_board`); subtypes go with their card type (205.1a); Anger's cycle wakes for Blood Moon's Mountains.
- ✅ **New objects (400.7) and tokens (111.8):** a token off the battlefield never comes back and never sits in a library; a flickered creature is
  free of its old thief; "until this leaves" by a source that blinked exiles nothing; Fiend Hunter and Tidehollow Sculler gone first exile for good.
- ✅ **Copies and faces (202.3b, 707, 712):** a back face has its front's mana value, a copy of one 0; as-enters choices are made after the copy;
  a Copy Enchantment that became an Aura picks a host.
- ✅ **State-based actions:** a creature Aura or Equipment comes off (303.4d, 704.5p); protection sheds Equipment (702.16d). In a Commander game
  they wait for the resolution to end (704.4); a duel keeps the sweep its nets saw.
- ✅ **Keyword instances:** prowess, storm, sunburst, vanishing, fading each count; soulbond uses the stack (`game/soulbond.rs`); haunt is its own
  targeted trigger; suspend's haste lasts while you control the creature (702.62a); daybound enters transformed at night.
- ✅ **Costs, casts, steps:** no counter to put, no cost paid (118.3: Devoted Druid and blight under Solemnity); a skipped untap step untaps and
  phases nothing, Seedborn Muse's included (614.10); each target of a divided effect gets one (601.2d); a split card on the stack has the name of
  the half cast; "a card" searched for must be found (701.23d); Time Raveler stops casts mid-resolution.
- ✅ **Zones:** persist and undying ask Grafdigger's Cage; a land can be manifested under it (701.40f); Helm of Obedience counts cards that reach the
  graveyard; Necropotence leaves a madness card alone; Gather Specimens' thief gets the enters ability.
- **OPEN:** Animate Dead cast with its target named fizzles (it is cast untargeted and picks on entering). `Keyword::Modular` / `Cascade` alone do
  nothing, so a grant of either is a no-op. Volrath's Shapeshifter changes at the next state-based check, not at once.

## LANDED 2026-12-25 (`modern_decks` two-hundred-twenty-seventh, `01WRuXc4ZJ` routine) — the seated cards against their own rulings, and dividing on cast

Tests `recent_b::cmdr_dec25_{c,d}`, `core_rules::audit_findings`. Method: `oracle_beside_def.py --seated --slim --rulings DIR`, most seated
first, twelve readers of 500 cards who fixed what an existing primitive could and reported the rest: ~200 of 6,000 (3.3 %), 16-28 a part in the second
three thousand against 10-19 in the first. What is left is INCOMPLETE_CARDS' last list.

- ✅ **CR 601.2d / 603.3d: damage, counters and prevention are divided as they are announced** (`announced_division.rs`, Commander games): a target gone by
  resolution takes its share with it, a copy keeps the split (`cast_division`, `StackItem::Trigger::division`), a person is asked before anyone gets priority.
- ✅ **Ten battle lands tapped for two mana** (`ManaPayload::Colors` adds each colour once): two abilities now.
- ✅ **CR 613.4c: "gets +1/+1 for each …" was a layer-7a characteristic** on ~40 cards (Knight of the Reliquary, Death's Shadow, Multani, Uril): a base-P/T
  setter wiped the bonus, and the card was that big in a hand or library. `DynamicPt::bonus_base`, `DynamicPt::Gets` where `*/*` cards share the formula.
- ✅ **"Whenever a card leaves your graveyard" heard one card a batch** (Syr Konrad, Murktide Regent, Along the Crooked Way, Erebos's Titan): the
  dispatcher collapsed the events; "one or more" is each card's own `once_per_batch`.
- ✅ CR 702.100b / 702.110b / 702.123a: evolve asks again on resolution, exploit pays only for a creature still here, fabricate without its creature
  makes the Servos.
- ✅ CR 614.12a: "enters with a counter for each … in your graveyard" counts the card coming from there (Diregraf Colossus, Ulamog).
- ✅ CR 611.2c: Veil of Summer covers the permanents you have, not later ones. CR 704.8: a creature dying with both ±1/±1 piles keeps them as LKI.
- ✅ Last known information: what was attached to a source that left (Valduk, Kemba, Wyleth), a paired creature (Donna Noble), "saddled", counters on the
  source, a countered spell's targets, who controlled a countered ability (Ertai), a returned or exiled Clone's types and mana value (Lukka, Reality Scramble).
- ✅ Teferi's lock holds mid-resolution, and suspend asks the card's real timing. "Spells that target a Merfolk you control cost {2} more" taxes once
  (`per_target` for Skybonder and Callaphe) and Monastery Siege taxes "you". The Chain Veil reaches planeswalkers that arrive later. A player who left still
  "lost life this turn". "If you would put counters" isn't an opponent's (`by_you`). Odric shares "hexproof from". A face-down exiled card has no
  characteristics (Oblivion Sower, Ulamog).
- 💡 The readers' most common finds, in order: an attachment's trigger reading `AttachedTo(This)` for the creature that attacked (`TriggerSource`); an
  "if" not asked again; a negative power used as X; only the last of a doubler's tokens touched; a reflexive "when you do" with nothing done.

## LANDED 2026-12-25 (`modern_decks` two-hundred-twenty-fifth, `01WRuXc4fC` routine) — the unseated catalog read again, then against each card's own rulings

Tests `recent_b::cmdr_dec25_{a,b}`. Method: read-only readers over the phrase census's other 917 names, a second read of the
unseated cards (3,100 long ones ~1.1 % wrong, 6,187 short ones ~0.7 %), then `oracle_beside_def.py --rulings DIR` (new: each
card's Scryfall rulings under its text) over 2,752 of them: ~110 finds, **4 %**, the best rate of any read so far. ~230 cards
put right; what is left is INCOMPLETE_CARDS' last two lists.

- ✅ **CR 510.2: "whenever this is dealt damage" triggered once per blocker**; once a combat step now, with the total (`EventSpec.per_damage_source`
  for "whenever a source deals damage to this"). Gate: `audit_damage_binding.py`.
- ✅ **CR 603.4: an event trigger's "if" wasn't asked again on resolution** (58 cards; only step triggers were). `shortcut::recheck_if` keeps the
  conjuncts about the event out of the second asking.
- ✅ **CR 701.21a: "sacrifice this" sacrificed a permanent its controller had lost** (`Effect::SacrificeSource`, an opponent's Equipment as a cost).
  "Its controller sacrifices it" is `AsPlayer { ControllerOf(This) }` (Soul Ransom).
- ✅ **CR 613.11: maximum hand size is one fold in timestamp order**, no longer "no maximum" first and the shifts last.
- ✅ **"Can't be countered" also spared the namesakes** (Counterbore, Quash) and stopped an exile that counters nothing (Ashiok's Erasure).
- ✅ **CR 614.9: a redirection whose new recipient is gone, or no longer something damage can be dealt to, still took the damage.**
- ✅ **Shuriken never changed hands**: unattached for the cost, it was no longer the attachment that granted the ability. The activation carries it.
- ✅ **CR 611.2c: "creatures … can't block this turn" reaches later arrivals** (Ember Gale, Predatory Focus, Rumbling Ruin).
- ✅ **CR 508.1d: "if this attacks, all creatures you control attack"** binds its own declaration (Viashino Bey).
- ✅ **"If you don't" ran only when there was nothing to take** (`MillThenToHand`), and Angel of Grace, a damage floor, kept its player from losing.
- ✅ Removal before the life it pays, 16 cards (a dies trigger's order, an indestructible target).

## LANDED 2026-12-24 (`modern_decks` two-hundred-twenty-third, `01WRuXc2Vx` routine) — attachments' own triggers, two-trigger exiles, and a census of phrases

Tests `recent_b::cmdr_dec24_h`. Method: `scripts/phrase_census.py` (its docstring has how), then `oracle_beside_def.py` over the names, read-only readers.

- ✅ **CR 603.3a: 50 Auras and Equipment gave their own "whenever enchanted / equipped creature …" to the creature**: its controller chose the targets
  and drew the cards, its hexproof and colours were read. `triggers_on_equipment`; the attack walk now binds the host as the trigger's subject.
  Gate: `audit_attachment_trigger.py`.
- ✅ **CR 603.6e: a two-trigger exile whose source left first exiled nothing** (Oblivion Ring, Fiend Hunter, Worldgorger Dragon: 28 cards; right for
  "until this leaves"). `departed_source_returns_by_trigger`; six cards lacked the flag.
- ✅ **CR 702.149a: training was asked again as it resolved** (the shortcut, ~20 cards).
- ✅ **CR 701.5a: "counter target spell" over a bare slot took any permanent** (~25 cards; `target_filter_for_slot`), "any target" a land (6).
- ✅ CR 707.10: a copy counted as "cast from anywhere other than your hand" (`Predicate::CastFromOutsideHand`).
- ✅ CR 611.2c: "don't untap during their next untap step" over a whole side binds what comes later (Icebreaker Kraken, Mana Vapors); Telekinesis'
  two untap steps are no stun counters (`SkipNextUntaps`).
- ✅ Lost clauses: Disciplined Duelist's shield counter, Highway Robbery's land, Charforger's impulse draw, Stalking Stones' artifact type, Tenth District
  Hero's legendary, Mob Lookout's connive. Wrong player: Fell Stinger, Avatar of Will, Malcolm, Metamorphose. Never worked: Grip of Amnesia's payment,
  Three Wishes' cleanup, Miasma Demon's targets, Keldon Twilight's "if no creatures attacked", Liege of the Hollows' count.
- ✅ A mill where the text reveals (Gather the Pack, Tracker's Instincts), a trigger made a keyword (Venomous Fangs), a replacement made a trigger
  (Kumano's Blessing), every counter for one kind (Ventifact Bottle, Discordant Spirit) and one kind for every (Spiteful Squad), a missing "may" (8).
- 💡 INCOMPLETE_CARDS' last list has what the readers found and this run left.

## LANDED 2026-12-24 (`modern_decks` two-hundred-twenty-second, `01WRuXc2Qp` routine) — every seated card read once, the 6,500 most seated twice, the frozen ones read at last

Tests `recent_b::cmdr_dec24_g`, `core_rules::commander_texts`. Method as the run before (`oracle_beside_def.py --slim`, one read-only reader a
part, each find checked against the arm): the 3,787 seated cards of 170+ characters nobody had read, 10,586 shorter ones, 1,968 frozen ones, then a
**second** read of the 6,500 the last run had read. Yield: long 1.4 %, 120-169 characters 0.4 %, shorter 0.35 %, frozen 1.5 %, second read 1.0 %.
~200 cards fixed, 28 rows in `commander_texts.rs`.

- ✅ **CR 608.2h: `Value::SacrificedPower` / `Toughness` read the raw body**, anthems and Equipment missing, for every sacrifice but a spell's cost
  (five sites; 56 catalog files read them).
- ✅ **CR 601.3: `cast_condition` was asked of a cast from hand only**: Rakdos from the command zone and Twice Upon a Time off its adventure ignored
  theirs. `cast_condition_met`, read by `zone_cast_lock`, the command-zone cast and the adventure's creature half.
- ✅ **CR 111.1: a dying token was "a card put into a graveyard"** (`event_matches_spec_rest`; ~30 cards). `EventSpec::tokens_too` for the three
  that name objects.
- ✅ **CR 115.3: "two target creatures" as a `Seq` of two single-target effects let one creature fill both slots** (~35 cards).
  `SelectionRequirement::unlike_slots(0..slot)`.
- ✅ **CR 702.85a: `Keyword::Cascade` with no `cascade(mv)` trigger did nothing** (6 cards).
- ✅ `lands_played_this_turn` was kept until its player's next turn (River of Tears tapped for {B} on everyone else's).
- ✅ "When you next cast a creature spell this turn, it enters with …" went to the next one to *resolve*; it rides the spell from its cast.
- ✅ A graveyard card's combat trigger counted as fired before its filter was read (Auntie's Snitch); Vengeful Pharaoh hears a planeswalker hit.
- ✅ "Whenever combat damage …": Stone Haven Outfitter's "equipped creature dies" reads what rode it as it left.
- ✅ Scroll Rack's "put into your hand" was a draw; Proteus Staff dug the owner's library; Genesis Wave asked nothing; The Chain Veil's extra uses
  were one pool; a token destroyed by March of Souls paid nobody; Death Match's target was picked by the wrong seat.
- ✅ Turn-wide for one spell (`DamageCantBePreventedThisTurn`, 4), "X target" as up to X (6), a discount on anyone's Wizard (6), `CounterSpell` with
  no spell filter (6), an attacking token that isn't tapped (`JoinCombatAttackingUntapped`, 5), "as it enters, choose a color" on the stack (4), a mass
  removal that reads toughness as it goes (3).
- ✅ From INCOMPLETE_CARDS: Thousand-Year Storm (`Value::AsTriggered`), The Akroan War (`StaticsUntilYourNextTurn`), Unable to Scream, Surestrike
  Trident, Tangled Colony, Fateful Tempest (`VoteTally::EachOnceForX`), Dihada, Crawling Sensation / Veronica / Rain of Riches.
- ⚠ A reader's "this doesn't tap" was wrong (`JoinCombatAttackingChosen` does): the test caught it. Test a find, don't trust it.
- 💡 A wrapper effect missing from `eff_find` hides its body's target filter from the cast gate: `cr_601_2c_every_catalog_target_filter_is_surfaced`
  says so.

## LANDED 2026-12-24 (`modern_decks` two-hundred-twenty-first, `01WRuXc57a` routine) — the 6,500 most-seated cards read against their printed text

Tests `recent_b::cmdr_dec24_f`. Method: `oracle_beside_def.py` with the type line, colours and descriptions taken out (~130k tokens a 650-card
part), ten read-only readers, each find checked against the variant's arm before it was written down. 1.0-1.5 finds a hundred cards at every seat rank:
the top 650 were no cleaner than the last. A find that looked like a class was then run over the whole dump.

- ✅ **CR 508.4: a token "tapped and attacking" attacks what its controller picks** (~60 cards; it always followed the source, else the first
  opponent), and so do nine cards that put a card in attacking. Only a seat that is asked anything is asked; a headless one keeps the old default.
- ✅ **CR 500.8: "after this main phase, there is an additional combat phase"** brought a main phase nobody printed, and ran after the turn's own
  combat when cast precombat: `Effect::AdditionalCombatPhaseOnly` (Moraug, Last Night Together, Full Throttle, Grim Reaper's Sprint).
- ✅ **CR 603.10a: `AnotherOfYours` read a dead creature's owner**: a stolen creature that died triggered its owner's Garna and not the thief's (75
  cards). Athreos, "another creature you own", had been right by that mistake.
- ✅ **"Connives" was a draw, a discard and a counter** in `shortcut::connive`, Raffine and Spymaster's Vault (~20 cards): nothing that watches or
  replaces a connive saw it.
- ✅ **"~ or another nontoken …"**: a token copy didn't hear itself (22 cards; `TriggerSourceIsSelf` beside the filter).
- ✅ **"The first … each turn" as `once_per_turn` alone** forgets what happened before the permanent arrived (10 cards): add
  `FirstLifeGainThisTurn`, `FirstBatchThisTurn`, `CastSpellFirstMatchingThisTurn` or a count.
- ✅ **"Transformed under its owner's control"** (8), **"you may choose new targets for the copy"** (6), **"your commander"** without `OwnedByYou`
  (4), **"whenever you play a card"** on a land that was put (4), **"face down"** exiled face up (9), **"any target"** without battles (5), an
  attachment's own trigger given to the creature's controller (6; CR 603.3a), "that creature deals damage" dealt by the spell (2).
- ✅ A cost paid as `SacrificePermanent { This }` in a "you may … if you do" was offered with the permanent gone (`may_cost.rs`).
- ✅ Artist's Talent's level-3 bonus: `noncombat_damage_bonus_for` skipped gated statics.
- ✅ The recorded approximations of Soul Sculptor (`Duration::UntilCreatureSpellCast`), Guardian Beast (`OthersCantGainControlOfYour`, read by
  `change_control`), Elemental Expressionist (`ExileIfLeavesBattlefieldThisTurn`), Impulsive Maneuvers (`NextCombatDamageThisTurn`), Liquid Fire (its
  split is a mode).
- 📐 Census recipes that paid, all over `beside.txt`: a keyword the text has and the definition doesn't (connive), `once_per_turn` beside "first",
  `CopySpell {` beside "new targets", `NotToken` beside "or another nontoken".
- 💡 Unread: ~3,800 seated cards of 170+ characters (seat count 3 and under) and ~9,600 shorter ones. Open rows: INCOMPLETE_CARDS' last list.

## LANDED 2026-12-24 (`modern_decks` two-hundred-twentieth, `01WRuXc3yK` routine) — the banned paper cards, playtest and un-set cards, exact ban lists

Moved verbatim from TODO's NEXT:

- 3φ′. **Two-hundred-twentieth (`01WRuXc3yK`): the banned paper cards, playtest and un-set cards, exact ban lists** — `decks/restricted.rs` (Balance, Fastbond, Time Vault, Hullbreacher …: every earlier list skipped what no format allows), `decks/alchemy_p.rs`, `decks/playtest_{a,b,c}.rs` (199, `is_playtest`, in no format), `unf.rs`'s stragglers. **Fixed on the way:** a draw of N stopped at the first one a Notion Thief took (CR 121.2, `draw_batch.rs`), and "each player draws" stopped the table at the first empty library; a non-legendary card that "can be your commander" was refused (CR 903.3a); "can't lose / can't win" under a gate was never read (`static_spares_from_loss`); a conjure "attached to" lost its host; Standard, Pioneer and Pauper validated against *Modern's* ban list, and Modern's, Legacy's and Vintage's were stale — the one list is `printings` (`Format::legality`), written by `scripts/printings.py` from Scryfall, re-run it after an announcement. **⚠ `draw_n` says whether the library held, not whether a card was drawn: ask `cards_drawn_this_turn` for "each player who does". ⚠ A die's result reads as `Value::LastDieRoll` only where an arm matched it. ⚠ A test's trigger targets are auto-picked: `ScriptedDecider` isn't asked for them. ⚠ Two `nextest` runs at once swap the binary under each other: hundreds of 3 ms failures mean that.** **Best next moves:** docs/CARD_BACKLOG "Playtest and un-set cards" lists what one small rule each would bring; other `draw_one_or_deck` / `DrawOutcome::Skipped` readers; a Brawl ban list of its own.
- 5φ′. **Gates (two-hundred-twentieth, `01WRuXc3yK`, on `dadcdf2`, the two-hundred-nineteenth merged):** `crabomination_tests` 31,407 / 0 strict, `crabomination --lib` 1,712 / 0 (precon long pole excluded from both); server / ml / nn / art / base 341 / 0 before that merge; release-fast typecheck clean. `--bench` 194,086, 0 stalls, `determinism ok`. Release-fast pods of the new cards only (`CRAB_POD_SALT=40`), 33986-33992, 34000, 34001, 2 / 3 / 4 / 6 seats: ~4,100 games, **0 panics, 0 caps**, one draw, fixed: 33992 6 seats game 55, Fastbond replaying a fetch land beside Greensleeves, was called a mandatory loop (CR 104.4b); a land drop restarts the watch now and a bot stops at 64 a turn. One "Incoming!" on a 336-permanent board is a 490 s game in a debug build, 8.7 s optimized: no hang. **Not run:** clippy, the client build, pool digests, callgrind. Next seed: claim past 34001.

## LANDED 2026-12-24 (Commander run, `modern_decks` two-hundred-nineteenth, `01WRuXc44v` routine) — shipped cards read against their printed text

Tests `recent_b::cmdr_dec24_e`. Method: `target/debug/dump_cards --grep ""` joined to the oracle cache by `scripts/oracle_beside_def.py`, read card by card (every unseated, unfrozen card with more than 70 characters of text, ~6,900; ~640 seated ones), then each kind of mistake as a census over the whole catalog.

- ✅ **~175 cards**: clauses lost, widened or invented, where the card is defined; Myr Battlesphere, Crowd-Control Warden and Locker Room (duel pools) as `commander_texts` rows. The unseated catalog was ~2.3 % wrong, the seated sample ~1 %.
- ✅ **"This" triggers were deaf to a paid cumulative upkeep and a paid echo**: `EventScope::SelfSource` is an allowlist of events and lacked both (Balduvian Fallen).
- ✅ **`R::AttachedToSource` means "attached to anything"**: Shagrat counted everyone's Equipment, Three Dog could eat any Aura of yours, Captain America's Throw asked for any attached Equipment, and Snowblind's attacking half and Favorable Destiny never applied.
- ✅ "Whenever you attack a player" (`YouAttackedPlayer`): its filter could not see which player, and a granted trigger was not heard (Dollmaker's Shop mints per player now).
- ✅ A modal ability activated for its untargeted mode wanted a graveyard target if another mode has one (Triassic Egg).
- ✅ A random discard can take the spell its own text returned to hand first (Hanabi Blast).
- ✅ "The next Dragon spell you cast" without "this turn" waits as long as it takes (the two-hundred-eighteenth's `NextSpellCosts`, Stonehide Ancient).
- ✅ "The number of times this ability has resolved" (`Value::SourceResolutionsThisTurn`, Bronze Cudgels), and Nissa, Resurgent Animist digs on the second resolution, not the second land *played*.
- ✅ "Exile it, then cast it now; the library's bottom instead of the graveyard" without a play permission (Kylox's Voltstrider); landwalk and protection shared as families (Concerted Effort); Tome of the Infinite's own spellbook.
- New: filters `PlayerLostLifeThisTurn`, `SacrificedThisTurn`, `SameNameAsACardInYourGraveyard`, `SharesNameWithAnotherHandCard`, `AttachedToMatching`; values `InstantsCastThisTurn`, `DamageToPlayerBySourceThisTurn`; effects `ShieldYouFromGroundAttackersThisTurn`, `PreventNextFromChosenSourceTo`, `SpellBecomesCreature`, `RemoveNewCountersAtNextEndStep`; cost riders `exile_other_to_library_bottom`, `counters_from_attachment`; an exile-permanents cost of several asks a person which.
- 💡 Open rows: INCOMPLETE_CARDS' last list.

Moved verbatim from TODO's NEXT:

- 3υ′. **Two-hundred-nineteenth (`01WRuXc44v`): shipped cards read against their printed text** — `scripts/oracle_beside_def.py` puts a card's oracle beside its definition with the defaults dropped; reader agents over every unseated card (~6,900) and a seated sample (~640), then a census per kind of mistake they found: ~175 cards fixed, most of them past every regex gate (ENGINE_BACKLOG two-hundred-nineteenth; tests `recent_b::cmdr_dec24_e`). **⚠ `R::AttachedToSource` is "attached to anything" (the cost path alone narrows it): `AttachedToThisSource` / `IsHostOfSource` mean this one. ⚠ `EventScope::SelfSource` matches an allowlist of events: a new `Performed` act about one permanent goes in it. ⚠ A filter's `IsAttackingTriggerPlayer` needs `trigger_event_player_scratch` set while it is evaluated.** **Best next moves:** the seated catalog is ~1 % wrong by that sample, and ~12,100 seated cards are unread: read them in parts (`--parts`), and turn each find into a census.
- 5υ′. **Gates (two-hundred-nineteenth, `01WRuXc44v`, merged with the two-hundred-eighteenth):** `crabomination_tests` 31,261 / 0 strict (367 s; precon long pole excluded; audit gates in it, goldens and pod digests unchanged), the other crates (client excluded) 2,053 / 0; release-fast typecheck clean; the client type-checks (before the merge); clippy not run. `--bench` 194,086, 0 stalls, `determinism ok`; pools fixed / cube / sos / sealed 499,324 / 752,298 / 463,150 / 1,066,146 as before. Pods 33920-33947, ~49,500 games, 2-8 seats, unseated cards dealt in (`CRAB_POD_SALT=45` / `70`), plain and with concedes and persons: **0 panics, 0 stalls, 0 caps**, seven draws (five simultaneous deaths, an Undying Beast recast every turn, 33941 2 seats game 5536 unread). ⚠ Two engine builds at once ran out of memory again: `--build-jobs 1`. Next seed: claim past 33959.

## LANDED 2026-12-24 (`modern_decks` two-hundred-eighteenth, `01WRuXc2xz` routine) — the last of Arena's own cards

Pod seeds 33880-33919; tests `recent_b::alchemy_{k,l,m}`. 145 cards (nine more are the two-hundred-seventeenth's `alchemy_o.rs`); `scripts/digital_gaps.py` lists none now.

- ✅ **CR 708.8: an ability a face-down permanent gained went when it was turned up** (and the stash it left would have reverted the card to the blank 2/2): `CardInstance::set_face_under_grants`, for turning over either way and for specialize.
- ✅ **Gates were skipped on three statics read off the definition**: the legend rule's off switches (`sba_bits` too), `CastFromGraveyardMatching`. A `WhileCondition` / class-level gate holds now.
- ✅ "Collected evidence" is true in a permanent spell's own ETB filter; `SourceHasCountersAtLeast` reads its source in any zone; "if you do" follows `CastAnyOrderWithoutPaying`; a library card an `Effect::Move` puts into a graveyard is announced (`CardRevealedIntoGraveyard`).
- ✅ **Where a hand's cards came from** (`game/hand_watch.rs`): off until a card asks (`Effect::WatchHandArrivals`), then a comparison of hands and libraries at each dispatch, which no path into a hand can miss.
- ✅ "Chosen during your last combat" (`Effect::ChooseModeNotLastCombat`, `unchosen_mode.rs`), "the next [filter] spell costs less / more" past the turn (`Player::next_spell_costs`), behold and forage as optional costs, blight X, covercast, abilities that work in exile (`EventScope::WhileExiled` with `YouAttack`) or as a card leaves a graveyard, a drafted planeswalker (`Effect::ForgePlaneswalker`), an emblem with an activated ability (`StaticEffect::EmblemHasAbility`, a card in the command zone).
- ✅ Cost statics on an emblem (`ColoredSpellTax`, `ColoredCostReduction`, `GrantWarpToHandCards`) are read.
- ✅ **CR 701.21a: a permanent tapped to pay for something became tapped.** Tap-another and tap-N costs, conspire, harmonize, flashback, tapping an ally to attack or block, Station helpers, the pack fight and a regeneration's tap were silent; all go through `GameState::tap_as_cost`. {Q} announces its untap.
- ✅ **CR 614.6: surveil, dredge, a declined madness card (CR 702.35b), Petra Sphinx's miss and the like went into the graveyard raw**, past Rest in Peace: `route_to_graveyard`, and `bin_off_library` for a card lifted off a library.
- ✅ **CR 502.3: an added beginning phase's untap step** had a loop of its own: no locks, no caps, no "becomes untapped". It is `untap_permanents` now, and CR 302.6 still holds.
- ✅ **Counters taken off or put on without a word**: shield, stun, a move, an SBA cap, Tidus's shed; lore counters, a doubled poison total, Ormos. A cost or turn-based action queues its event on `scratch.pending_cost_events`.
- 💡 The census that found these is ten lines: every `.tapped = true` / `.remove_counters(` / `send_to_graveyard(` with no event or funnel within 20 lines.

**Second half: ~450 cards drawn at random and read beside their printed text** (dump against `scripts/.scryfall_cache.json`; tests `recent_b::card_reads`, `cr_recent150`). About one card in fifteen gave a lead, half of them classes:

- ✅ **CR 702.108b, 702.86b, 702.121b, 702.25c, 702.68b, 702.64c, 702.189b: instances of a keyword that each work** collapsed into one when granted twice (Bria beside a Monastery Swiftspear, two Sidewinder Slivers). `Keyword::instances_add` is the list the layers read; annihilator, firebending, melee and prowess trigger once an instance.
- ✅ **CR 608.2c: "destroy target … Its controller …" paid first and removed second** on 42 cards, so Rapid Hybridization's Frog triggered the Soul Warden it killed. The frozen ones are `commander_texts` rows.
- ✅ **CR 701.23: one printed search run as several** (28 cards: Yasharn, Conflux, Squadron Hawk, Nissa's Pilgrimage): one Leonin Arbiter tax, one search event. `shortcut::one_search`; an "up to N" inside one joins it. A batch shuffles aloud once, "put them on top" shuffles before the first card and not at all before, and a prompting seat's paused search goes on as the same search and ends when it finds nothing.
- ✅ **CR 204.2: ~95 transforming back faces had no colour indicator** and were colourless (Delver's Aberration, every Werewolf, the Final Fantasy summons).
- ✅ **CR 601.2c: "up to one target" written as a required target** (24 cards): with nothing to target, Persistent Constrictor took no life and Elspeth Resplendent couldn't use her +1. `shortcut::up_to_one`.
- ✅ **CR 122.1 / 614.16: experience, rad and ticket counters skipped Vorinclex, Winding Constrictor (rad, tickets) and All Will Be One**; Aetheric Amplifier left rad and tickets alone, proliferate tickets. `GameState::give_player_counters` is the funnel, `GameEvent::PlayerCountersAdded` the event. ⚠ `EventKind` is at its 128: a new kind needs a wider mask or a `KeywordAct`.
- ✅ Single cards: Sarkhan, the Dragonspeaker stayed a planeswalker as a Dragon; Liliana, Untouched by Death reached only the Zombies already dead; Roving Actuator ignored Void; Tomb Hex asked for a land still in play; Valkyrie's Call gave a flying counter; Huatli stopped five creatures at most; three "{2}: Sacrifice this" were costs; Charitable Levy; seven "create two" were two creations.
- 📐 Gates: `structural_audit::{a_removal_pays_last_and_one_search_is_one, a_back_face_without_a_cost_has_its_colour}`.
- 💡 Bot: an ability with "blight X" is asked about at each mana value it can reach (`generic_sink`).
- ✅ A series listed a player's deck in the order of its shuffled library (one lobby test in fifteen failed on it).
- **Gates** (the two-hundred-nineteenth and -twentieth merged): `crabomination_tests` 31,406 / 0 strict, goldens unchanged; the other crates 2,053 run, two failures (eight bytes too many in `GameState`, a Modern deck with The One Ring, banned since the exact lists) fixed and their neighbours re-run, 64 / 0. Release-fast builds; `--bench` 194,086, 0 stalls, `determinism ok`. Pods 33880-33901, ~27,000 games, 2-8 seats, the new cards or the whole unseated catalog dealt in (`CRAB_POD_SALT=45`), one block conceding: 0 panics, 0 stalls, 0 caps, two draws (both players dead at once). ⚠ Not run: clippy, the client, the precon long pole.

Moved verbatim from TODO's NEXT:

- 3τ′. **Two-hundred-eighteenth (`01WRuXc2xz`): the last of Arena's own cards** — `scripts/digital_gaps.py` lists none (`decks/alchemy_{k,l,m}.rs`, tests `recent_b::alchemy_{k,l,m}`; ENGINE_BACKLOG has the rules). **⚠ A static that asks a scan bit or `definition.static_abilities` peels its gate: `StaticEffect::ungated()` for the bit, `active_static` for the answer. ⚠ An effect that changes a permanent's face calls `set_face_under_grants` (CR 708.8). ⚠ A per-object record is reset by `forget_prior_object_turn_state` at the *dispatch* of its entry, after the rest of the resolution that made it: what a resolution stamps on its own arrival can't live there.** **⚠ Card shapes: `shortcut::one_search` for "an A card and a B card", `up_to_one` for "up to one target", the removal before what its controller gets, a `color_indicator` on every costless back face; a keyword whose instances each work goes in `Keyword::instances_add`; counters on a player go through `give_player_counters`.** **Best next moves:** other readers of ungated statics (`grep 'match sa.effect'` over `live_statics`), INCOMPLETE_CARDS' last list, a sixth census relation.

## LANDED 2026-12-24 (Commander run, `modern_decks` two-hundred-seventeenth, `01WRuXc44T` routine) — specialize, heist, prismatic, incorporate; ~275 more of Arena's cards

Pod seeds 33860-33879; tests `recent_b::alchemy_{e,g,h,i,j}`.

- ✅ **Specialize** (`Effect::Specialize`): one ability a color, each gated by its own discard, so no new decision; the face is a card of its own (`CardDefinition::specialized`: no deck holds one, no random conjure deals one). The face takes over
  what had changed the card perpetually (`CardDefinition::perpetual_changes`, replayed) and the abilities it had gained (Lae'zel). `KeywordAct::Specialized` is heard in the graveyard too (Karlach). The bot's pick: `transform_sink::pick_specialize`.
- ✅ **Heist** (`Effect::Heist` draws three, then asks over them, so a parked ask comes back to the same cards), **prismatic** (`Keyword::Prismatic`, read by `spell_kind`), **incorporate** and nine other perpetual changes (`Perpetual`), **actualize**, the most prevalent creature
  type, `SeekAmongTop`, `GetBoonNoting`.
- ✅ **CR 400.7: a trigger a spell gained went with the card for good** — `Effect::SpellGainsTrigger` wrote it into the definition; a bounced creature kept it. It is a baked grant now.
- ✅ "When this [enlists / exploits / becomes renowned]" of a permanent's own was never matched: `EventScope::SelfSource` knew no `Performed` subject.
- ✅ "Seek a card of the chosen type" reads the source's choice (the off-battlefield filter only knew the resolution's).
- ✅ `Keyword::HexproofFromCardTypes` replaces the two one-card spellings (CR 702.11f).
- ✅ **Counters that came off without `GameEvent::CounterRemoved`** (CR 122.1c/d, 614): a shield or stun counter spent, a moved counter, Freyalise's Winds, Dr. McCoy, "remove all counters", all said nothing, so "whenever counters are removed" missed them.
  `KeywordAct::CountersRemoved` is the any-kind event. An additional beginning phase's untap step (CR 500.8) fires "becomes untapped" now too.

## LANDED 2026-12-24 (Commander run, `modern_decks` two-hundred-sixteenth, `01WRuXc4pN` routine) — Arena's own cards

Pod seeds 33840-33859; tests `recent_b::alchemy_{a,b,c,d}`, `recent_b::cmdr_dec24_d`.

- ✅ **372 digital-only cards and the verbs they print** (`effects/digital.rs`): `Effect::Conjure` (named, drafted from a spellbook, chosen, random out of the catalog, a duplicate), `Perpetually` (P/T, keywords, abilities, costs,
  intensity; follows the card through every zone, a merge, a copy's return and a reload), `DoubleTeam`, `GetBoon` / `SpendBoon`, `SeekByCardType`, `KeywordAct::{Sought, Conjured}`, `Predicate::WasStartingPlayer`.
- ✅ CR 707.2: a perpetual change isn't copiable (`CardDefinition::copiable` strips it); a duplicate has it.
- ✅ CR 903.5a: a constructed or Commander deck with one is refused (`DeckError::DigitalOnlyCard`); draft, sealed and freeform take them. A random conjure draws from cards legal in decks.
- ✅ **CR 603.2d — echo, cumulative upkeep and the other upkeep / end-step keywords trigger an additional time** (`keyword_ticks.rs` asked no doubler).
- ✅ **CR 800.4a — a player who leaves while another is asked takes their objects off the question** (`departed.rs::withdraw_departed_options`): a sacrifice offered a borrowed creature whose owner had conceded, and every answer naming
  it was refused, so that seat was stuck; a trigger aimed at the departed player's creatures likewise. Stalls in a concede + person pod, not panics. **OPEN:** the other `PendingEffectState`s drop a stale id silently; none is known to refuse.
- ✅ CR 614.1a: `StaticEffect::SelfDiesShuffledIntoLibrary` (Saiba Syphoner). The pod's card-conservation check counts conjured cards apart.
- 💡 `scripts/digital_gaps.py` lists what is missing, by mechanic; `--book "<card>"` prints a spellbook.
- **Dropped, not faked:** Head of the Class, Tomakul Phoenix, Cloudsculpt Armorer (counters of any kind removed), Kithkin Brinefarer (any card put into your hand from your library).

## LANDED 2026-12-24 (Commander run, `modern_decks` two-hundred-fifteenth, `01WRuXc4aj` routine) — what triggers an additional time; one event's dead leave together; what a resolution can charge

Pod seeds 33800-33839; tests `recent_b::cmdr_dec24_d`.

- ✅ **CR 603.2d — the funnels beside the dispatcher asked no source-keyed doubler**: damage triggers, the defender's and "a player attacks" / "you attack a player" triggers, Saga chapters, ward, Room doors, mutate, a
  spell's damage, a leaving player's. Roaming Throne (149 seats), Harmonic Prodigy (143), Delney (86) and Annie Joins Up (52) did nothing for "deals combat damage to a player". `GameState::trigger_fires` / `attack_caused_fires` are
  the count and `repeat_fires` the list form. **⚠ A new push site for a permanent's trigger asks one of them.** Each fire picks its own mode and targets, a person's too.
- ✅ **CR 603.10a — a doubler reads what just died** (only Delney's filter did), counts as it dies itself, and two that die together count for each other (`departed_doublers`, `simultaneous_deaths.rs`).
- ✅ **CR 120.3 / 704.3 — a run of damage steps is one event** (`effects/damage_run.rs`): "X damage to each creature and each player" is a `ForEach` and a `Seq`, and each step swept the dead before the next, so a Fire Servant hit first
  doubled nothing after it. Commander games.
- ✅ **CR 603.10a / 608.2h / 701.8 — what one event removes leaves together** (`effects/shed_counters.rs`, Commander games): indestructible is asked once (Gimli saved himself mid-Wrath), dies triggers choose targets once
  all have left (a Reveillark moved first found nothing to return), each is known as it was before any left (`group_lki`: an anthem in the same Upheaval), and Ravenous Slime grows afterwards.
- ✅ **CR 107.3f / 601.2h — a payment asked for mid-resolution is what the seat can pay** (`game/most_payable.rs`): "you may pay {X}", join forces and "pay up to" counted a source as one mana; a person's join forces pledge was
  dropped when which land to tap was a choice; Leonin Arbiter's {2} came only from floating mana, so no pod seat searched under one. "Pay per counter / for each .. or sacrifice" asks a person.
- ✅ **CR 614.12 — a Grafdigger's Cage or Weathered Runestone that enters with other permanents locks out none of them** (`settled_permanents`).
- ✅ CR 616.1: two Bloodletters of Aclazotz quadruple. A pod bot's land pick, ability filter and reanimation X count its rocks.
- 💡 **Six more relations in `scripts/inert_census.rs`** (its header; a debug build runs one in 2-4 minutes, `cargo build -p crabomination_tests --example` after copying it): `MANA=1` (a charge off a pool against off lands: read clean),
  `TWICE=1` (a doubled trigger against the ability printed twice), `STAT=1` (a second copy of a static that adds nothing: one bug in 588 rows), `ORDER=1` (a permanent that came first against one that came last: the
  death group's four bugs), `REV=1` (a spell on a board laid out the other way round: clean) and `MASS=1` (buried first or last before a mass reanimation: the lock above). ⚠ `cargo test --example X` builds a harness, not the example.
- **OPEN:** the mana riders' triggers (Path of Ancestry; echo and cumulative upkeep: the two-hundred-sixteenth's) and "when you lose control" (Khârn, CR 603.10d) ask no doubler. At the next net retrain drop `commander_game()` from `open_damage_run`, `death_governors_last` and `open_leave_group`.

## LANDED 2026-12-24 (Commander run, `modern_decks` two-hundred-twelfth, `01WRuXc2M3` routine) — triggers that never fired, and the attacker that outlasts the player it attacked

Pod seeds 33680-33719; tests `recent_b::cmdr_dec24_a`.

- ✅ **CR 608.2b — a killing blow's "deals combat damage to a player" trigger did nothing**: its bound player target had left, so the item was countered. `StackItem::Trigger::target_bound` marks a target the event named, not a
  chosen one; "that player" stays readable. `KILL=1` listed 139 cards.
- ✅ **CR 506.4 / 508.1k — an attacker stays in combat when the player it attacks leaves**: still attacking, still blocked, dealing no damage to nobody. `core_rules::multiplayer`'s CR 800.4e test asserted the opposite; the rule's own
  text is quoted there now.
- ✅ **CR 601.2c — "for each opponent, up to one target creature that player controls" asks a person seat by seat** (`per_seat_fan_out`; `min_targets` 1 is mandatory: Vaevictis Asmadi, Guff Rewrites History, Turf War).
- ✅ **CR 603.2c — noncombat damage to several opponents at once is a trigger each** (Chandra's Incinerator); `EventSpec::once_per_batch_per_player` (Zellix, Lo and Li: a mill of each of two players).
- ✅ **CR 706 — a stored die result is a roll** (`announce_roll`, `Value::LastRollDice`); Resolute Veggiesaur triggers once a roll.
- ✅ Cards: Stick, Daredevil, Farsight Mask, Slagstone Refinery, Power Depot (none could fire); Winter's Chill (this combat), Tranquil Frillback (one trigger, up to X modes), Simic Guildmage (`ReattachAuraSameController`), Firestorm
  Phoenix (`SelfDiesToHandLocked`), Emblazoned Golem (five one-pip kicker options), Stolen Uniform and Ogre Geargrabber (`unattach_as_control_is_lost`). A bot pays the *most* kicker options it can, not the highest index.
- ✅ **CR 509.1c — two bot creatures that must block a menace attacker block it together** (`gang_for_obliged`; each alone found nothing to block, and the empty declaration was refused: a person-fuzz `REJECT`).
- ✅ Pod bots: a "discard any number" parts with the lands past the seventh (`game/surplus_discard.rs`; none before).
- ✅ **CR 509.1c — a bot choosing another seat's blocks** (Invasion Plans, Master Warcraft) meets what that seat owes; a "must be blocked if able" attacker left alone sank the declaration.
- ✅ **CR 107.3a — the X a person is offered** was about 1,023 when the activation also asks for a sacrifice (Fiend Artisan): that ask came before the mana, and the probe read it as paid (`x_prompt.rs`).
- ✅ Pod bots: "tap target creature" on an attack aims at the attacked player's untapped blockers (`game/attack_clear.rs`); a trigger passes over a target the seat's own stack already takes away (`game/spoken_for.rs`).
- 💡 **`scripts/inert_census.rs` has five relations over the whole catalog, 30-100 s each** (copy it to `crabomination_tests/examples/`, build release-fast, delete it after): `TRIG=1` (never fires / changes nothing), `KILL=1` (works
  only if the opponent survives), `AIM=1` (same event from another opponent), `SUM=1` (two opponents at once against apart), `PAIR=1` (a second copy adds nothing). `TRIG` and `KILL` paid; `AIM`, `SUM`
  and `PAIR` read out (181 `PAIR` rows, one bug: Charismatic Conqueror, whose second copy makes its Vampire off a permanent the first got tapped).
- **Released, not built:** Guardian Angel's rider (a player-hosted ability), Lightning Storm (an ability of a stack item), Glamerdye / Sleight of Mind / Magical Hack on a spell, Kor Dirge's bot pick.
- **OPEN:** INCOMPLETE_CARDS' last list.

## LANDED 2026-12-24 (Commander run, `modern_decks` two-hundred-fourteenth, `01WRuXc4hV` routine) — the auto-payer counts mana; mana abilities behind another effect; the admitted approximations

Pod seeds 33760-33799; tests `recent_b::cmdr_dec24_c`, `game/live_mana.rs`. Not done of the claim: Nog, Massimo, Thermopod's forced payment, an ability sticker under a strip.

- ✅ **CR 601.2g / 106 — the auto-payer took every source for one mana** (`game/live_mana.rs`; Commander games and hand-paying seats, a duel's bots keep their order). {2} off a Sol Ring tapped a land too; a Gaea's Cradle
  with no creatures was tapped for {G} beside a Forest and the cast failed; a coloured pip never found Bloom Tender (146 seats), Faeburrow Elder (83), Mox Amber (241), Chrome Mox (230) or Meteor Crater;
  **a {C} pip was never paid at all** (CR 107.4c), so no bot had cast an Eldrazi with one, and Ulalek's {C/W} pips were paid as generic (CR 107.4e). The payer asks what a tap makes (`tap_yield`), stops when the pool covers the cost, picks the source that fits what is owed
  (`generic_tap`: Nykthos's {2} for devotion over its {C}), and drops one whose own cost can't be paid instead of giving up.
- ✅ **The bot's mana estimate follows** (`available_mana`): a Cradle was one mana whatever the board, a Signet, Cabal Coffers, Nykthos, a storage land's bank, Wild Growth, Mirari's Wake and Mana Reflection none, and a candidate
  past the total is never probed. Treasures and Lotus Petals count toward a spell (`AvailableMana::for_spell`, not toward a repeatable sink), and a Phyrexian pip costs no mana:
  the payer always pays it with life. A seat with three lands and five Treasures never weighed a seven-drop.
- ✅ **CR 605.1a — mana behind another effect is a mana ability**: Metalworker's, Sacellum Godspeaker's and Rosheen's reveal (a person picks the cards), Yurlok's "each player adds", Rasputin, Thornvault Forager. The four Coldsnap
  taplands (Frost Marsh, Boreal Shelf, Arctic Flats, Highland Weald) hid their colours in a `ChooseMode`: no payment ever tapped one. `every_ability_that_could_add_mana_is_a_mana_ability` looks for the mana anywhere now; it asked
  the predicate it audits.
- ✅ **CR 107.3 — a storage land's X** was activated at 0 by the payer, its {1} wasted; it is sized to the shortfall (`remove_counter_x`).
- ✅ **CR 701.61 / 602.2b — forage is a cost** (`ActivatedAbility::forage_cost`: Camellia, Thornvault Forager), not a question on resolution. Rasputin's dream counters are one too.
- ✅ **CR 614.9 / 615.12 — `Effect::DamageToStands`**: damage to a creature neither prevented nor dealt to something else, in combat too: Lava Burst, and Whippoorwill, whose second sentence was missing.
- ✅ **CR 601.2c — Command the Dreadhorde and Uldaros Theorix target** (`Effect::ReanimateTargetsForLife`: a headless caster stops at five life). CR 601.2d: a person dividing N names N targets at the most (any amount known at the cast).
- ✅ **CR 122.1 — an exalted counter is a counter** (`CounterType::Exalted`; `add_counters` / `remove_counters` keep the triggers in step). "For each counter removed this way" counted a kind of keyword counter once.
- ✅ The Muckslinger Gang's +3/+3 off the battlefield (`game/off_board_pt.rs`); Talruum Piper lures fliers only (`StaticEffect::LuresOnly`).
- 💡 **Three censuses, a minute or less each, kept in `scripts/`:** `payer_census.rs` puts every card with a mana ability on a board and holds what a hand can make of it against what a payment finds; `cost_census.rs` pays every
  cost (spells, abilities, alternative casts) off a filled pool and off lands; `nested_mana.rs` lists mana a mana ability hides. **⚠ A test or a census that asks a predicate about itself passes: ask the board.**
- ✅ **CR 118.9 — a pod bot answers for an alternative cost** (`server/alt_answer.rs`): the stack responses paid mana only, so Fierce Guardianship (303 decks), Flawless Maneuver (266) and Deadly Rollick (339) sat in hand
  beside the commander that frees them and Force of Will (175) was a five-mana spell. A pitched card is priced against the threat; a life-only cost (Snuff Out) is weighed on the main path. Swords to Plowshares and Path met no attacker either:
  `pick_defensive_removal` read destroy and damage, not exile.
- ✅ **A pod bot transmutes and answers with a spree mode** (CR 702.53: `channel.rs::pick_transmute`, a noncreature card at six lands; CR 702.172: `spell_response.rs::spree_answer`, a copy or a retarget): Muddle the Mixture (128 decks)
  and Return the Favor (120) were the census's last two rows. None of these answers was measured in win rate.
- ✅ Graceful Takedown targets its enchanted creatures. **OPEN:** Soundwave's target needs a summing batch trigger to be aimed once the batch is whole (it goes on the stack at the first dealer).
- ✅ **CR 605.3a — the payer could run for ever** (its own regression, found by a 5-seat pod): a source that can't pay its own cost is skipped for the next, and each asked all the others, so a board of Signets, or of Mountains under
  Skyseer's Chariot ({2} more), was factorial. Sources with a cost nest two deep, and a taxed one counts its tax (`mana_source_tax`). **⚠ A sweep that stops printing is a hang: `gdb -p PID -batch -ex "thread apply all bt"` names the loop.**
- 💡 `scripts/unplayed_census.py BIN SEED GROUPS GAMES` lists the cards pod bots never play, by the share of their expected seatings (3 s a group at 30 games); `--dead` pools the abilities never activated.
- **⚠ At the next net retrain** drop `weighs_mana_sources`' gate: a duel's bots still can't pay {C} or tap a Mox Amber for a colour.

## LANDED 2026-12-24 (Commander run, `modern_decks` two-hundred-thirteenth, `01WRuXc3PT` routine) — printed "target" cards that chose on resolution; what a look shows

Pod seeds 33720-33759; tests `recent_b::printed_targets`.

- ✅ **CR 115.1 / 601.2c — "up to N target cards" are targets.** Some 38 cards declared none and picked as they resolved (the "graveyard target modelled as a resolution pick"
  rows of `audit_ability_targets.py`), so nobody saw the cards in response and a replacement was picked for one that left: Faerie Macabre, Unlicensed Hearse, Soul-Shackled Zombie, Kaya, Sorin, Fight On!, Macabre Waltz,
  Afterlife from the Loam, Rite of Renewal .. Shortcuts: `exile_up_to_target_cards{,_of_one_graveyard}`, `return_up_to_targets_to_hand`, `shuffle_up_to_targets_into_library`. The audits' reviewed rows went with them.
  Retired: `ImprintFromGraveyard`, `PutAnyNumberFromGraveyardOnTop`.
- ✅ **CR 603.3d / 601.2c — triggers' targets.** A trigger short of two required targets leaves the stack (Spellweaver Helix, `short_of_targets`); the automatic fill of later slots ignored what they ask of each other,
  so a bot's "from a single graveyard" took from two. A loyalty ability's target filter reads the X announced (Sorin's −X).
- ✅ **CR 406.3 — a card exiled face down was shown to its owner, whoever that was.** Necropotence, Bomat Courier, Asmodeus and a dozen more showed their controller a card nobody may look at; Jester's Scepter and Grimoire
  Thief showed the victim, not the thief. A view names one to its may-play holder, else to an owner who saw it go (`known_to`: from hand, hideaway, a search), else to whom `Effect::LookAtFaceDown` lets look (exiled cards
  too now). The "play for {N}" cost of a hidden card told the table its mana value.
- ✅ **CR 701.20e — "look at the top card of target player's library" showed a person nothing** (17 cards): the engine noted who saw it and no view read the note. `known_library_top` names the run off the top its viewer knows,
  until a shuffle; the client's chip lists it.
- ✅ **Parallel Thoughts and Mangara's Tome took the top seven / five cards** where they print a search: `SearchUpToN` under `ExileFaceDown`, then `ShuffleExiledPile`.
- ✅ Kinship is one shortcut (13 cards): you look first, whatever the card is; Kithkin Zephyrnaut never asked and never revealed. One creature type common to *all* the targets (Selective Snare, Aphetto Dredging:
  `SharesCreatureTypeWithTargetSlot(0)` compared pairs). Channel Harm covers permanents that come later (CR 611.2c) and asks; Soulfire Grand Master replaces, with no trigger (CR 614.1); Gogo's ability can't be copied;
  Immortal Coil's and Shah of Naar Isle's choices are a person's.
- **Stale rows closed:** Rimewind Cryomancer, Chandra the Firebrand, Draugr Necromancer's snow mana.
- **OPEN:** INCOMPLETE_CARDS' last list.
- **Gates:** `--bench` 194,080 decisions, 0 stalls, `determinism ok`; pools fixed / cube / sos / sealed 499,324 / 752,298 / 463,150 / 1,066,146, unchanged. Release-fast pods 33720-33731, `CRAB_POD_SALT=45`, 2-8 seats, plain /
  concede / persons with fuzz: 2,260 games, **0 panics, 0 stalls**, no `REJECT`, one draw (Descent into Avernus killed the last two, CR 104.4a). callgrind `--games 6 --threads 1`: fixed 1,241,934,208 (-0.23 %), cube 3,616,579,087 (-0.12 %) against the two-hundred-eleventh.s. 33732-33759 released.

## LANDED 2026-12-24 (Commander run, `modern_decks` two-hundred-eleventh, `01WRuXc4Ls` routine) — the clauses cards admitted dropping, and the spells that did nothing

Pod seeds 33640-33679; tests `recent_b::cmdr_dec23_l`, `recent_b::unexercised`, `core_rules::commander_texts`.

- ✅ **CR 608.2d — a resolving instant or sorcery keeps its own choices.** "Choose a color / permanent" wrote to a card in no zone, so the rest of the spell read nothing: Wash Out, Searing Rays, Polymorphous Rush did
  nothing. `scratch.spell_choices` behind `source_choices` / `source_choices_mut`; an effect arm that filters with the source-blind `evaluate_requirement_on_card` concretizes with `resolve_chosen_color(chosen_color_of(ctx))`
  (Addle, Crosis; Mourner's Shield's exiled color).
- ✅ **CR 608.2d — "you may choose a card from it"** (`Effect::MayPickFromHand`: Vendilion Clique and seven more) lets a person take none; an answer naming a card not offered, or one twice, is refused (`checked_card_pick`).
- ✅ **CR 201.3 — whoever chooses a card name is asked** (`name_a_card`: Tunnel Vision, Petra Sphinx, Nebuchadnezzar, Isperia). **⚠ Every name prompt offered a person quick picks out of the opponent's hand or library**;
  `without_hidden_names` strips them for a person as the question is parked (a bot still ranks by them).
- ✅ **The five OPEN cards, and some 80 whose own comment admitted a dropped clause**: `one_spell_any_type.rs`, `lingering_song.rs`, `planeswalker_costs.rs`, `ExchangeCreaturesBetween` (Cultural Exchange), `ReflectNextSpellDamage`
  (Aegis of Honor), `EachOfDifferentColors` (Open the Omenpaths), `CopiesAreColor` (Fork) .. 16 rows more in `commander_texts`. 45 stale "Residuals" headers and ~28 stale doc clauses went, each checked against the code.
- ✅ Also dead or wrong: Flaring Pain (prevention stayed on), Flames of the Raze-Boar (its target's death lost "that player", CR 608.2h), Cabal Therapist (a bot stripped its own hand), Invoke Prejudice, Survivor's Med Kit.
- 💡 **Two censuses paid.** (1) *Engine pieces only untested cards use* (a variant, a helper, a trigger + scope pair): test one card of each. (2) **`scripts/inert_census.rs`**: cast every instant and sorcery (`ABIL=1`: activate every
  ability) on five rich boards beside a twin with a blank effect; what comes out equal did nothing. 8,105 + 8,357 cards, 522 rows, nearly all the board's fault. **Next:** the same over triggered abilities and ETBs.
- 50 cards sampled at random and read against their oracle text: no bug.
- **OPEN:** INCOMPLETE_CARDS "Admitted approximations still open".
- **Gates** (TODO's 5μ′, moved verbatim): **Gates (two-hundred-eleventh, `01WRuXc4Ls`, with the tenth's cards in):** suite, client aside, 32,744 / 0 / 16 strict without the precon long pole; goldens hold; clippy (client included) the two stack-size estimates; release-fast builds. `--bench` 194,086, 0 stalls, `determinism ok`; pools 499,324 / 752,298 / 463,150 / 1,066,146 as before; callgrind +0.35 % fixed, +0.90 % cube over both runs. Pods 33640-33649, 15,520 games, 2-8 seats, plain / concede / persons with fuzz / the changed cards dealt in: **0 panics, 0 stalls**, one draw, no `REJECT`. Next seed: claim past 33719 (33650-33679 released). callgrind Ir, `--games 6 --threads 1`: fixed 1,240,554,547 -> 1,244,851,907, cube 3,588,564,747 -> 3,621,001,506.

## LANDED 2026-12-23 (Commander run, `modern_decks` two-hundred-tenth, `01WRuXc5VV` routine) — stickers as one subsystem (CR 123); a person picks what a cost is paid with

Pod seeds 33600-33639; card file `decks::cmdr_dec23_k`.

- ✅ **CR 123, all of it that a card asks for.** `Effect::PutSticker(StickerPut)` puts any kind on any object its controller owns: the object, the sticker, a name's position, all asked before anything is paid
  (`game/stickers.rs`). Tickets pay (123.3c). The 48 printed sheets carry their two ability and two P/T stickers; the 96 abilities are `crabomination_base::sticker_abilities`, one arm each.
  - **⚠ `CardInstance::set_definition` re-applies the stickers** over whatever the object becomes (a copy, a back face, face down) and `CardDefinition::unstickered` holds what is under them;
    `set_copiable_definition` is gone. A definition cloned from the current one and written to (`become_aura`) is told apart by the sticker count beside `unstickered`.
  - A P/T sticker put on a permanent is a layer-7b effect with its own timestamp (613.7k); in every zone the definition carries its numbers too.
  - `StaticEffect::BorrowsAbilityStickers` (Pin Collection, Clandestine Chameleon): `borrowed_stickers`, synced in the state-based sweep once a sheet is drawn.
  - CR 702.33h sticker kicker (Wicker Picker) is one more `kicked_options` entry, `GRANTED_STICKER_KICKER_OPTION`, offered to bots and people where a granted offspring is.
  - `R::HasSticker`, `Value::StickersOn`, `KeywordAct::StickerPlaced(kinds)`, `DynamicPt::Stickered`; also `R::CreatureTypesAtLeast`, `R::PowerOrToughnessOfSource`, `Value::GenericManaIn`, `Value::TypeLineWords`.
- ✅ **42 cards:** every sticker card of Unfinity Scryfall calls Commander-legal, Costume Shop in the pods' Attraction deck. Wee Champion, Command Performance and Done for the Day are exact now.
- ✅ **Client:** a ticket chip, the stickers in the inspector, and a stickered permanent's art is looked up by the name under its stickers.
- ✅ **Prompt, CR 601.2b / 601.2h / 602.2b — a person picks what pays a cost** (`person_pays_with`, `pays_with`, over `rehearsal.rs`): sacrifices, discards, returned permanents and exiled graveyard cards of an additional
  cost outside the plain hand cast (flashback, jump-start, aftermath ..) or for more than one permanent, an alternative cost's (Fireblast, Gush, Orim's Cure, Foil), blight, behold, evidence, processed cards, and an activation's tapped,
  untapped, returned, exiled and second sacrificed objects, and what a craft exiles. The engine took the cheapest without a word. **⚠ A new cost that picks objects ends in `pays_with`.**
  - 💡 **`meta_sweep paid`** (new relation, 1 minute over the catalog): a person casts or activates every card over a full board; what they gave up, with a twin of it left, must have been offered. 50 cards on its first run, 0 now
    (what it still prints is mana: strive past the floating mana, Imperiosaur; and "at random" costs).
  - It found Kaervek's Spite: "discard your hand" was seven cards, so it couldn't be cast with fewer (`AdditionalCastCost::DiscardHand`).
- ✅ **Prompt, CR 608.2d — a person picks what a resolution takes** (`person_takes` in `run_effect_batched`: a `Move` / `Untap` / `Destroy` of a `Selector::Take` over their own graveyard, exile or the board; Overlord of the
  Balemurk): the first in line went. Also a soulbond pair, or none (702.95a), what an attack cost returns or sacrifices (508.1g), what a ward-shaped cost does (Soldevi Excavations, Lake of the Dead), Soul Immolation's X and
  creature, a mana ability's tapped helper, Fabrication Foundry's exiled artifacts, Monitor Monitor's reroll.
  - 💡 **`meta_sweep singled`** (new relation, ~70 s): everyone is a person with two of everything; whatever befell one twin and not the other was a target or was offered. ~60 rows on its first run; what is left is shuffles,
    reads of a zone's order, and casts the harness makes outside an action.
  - `person_picks` topped a short answer up to its maximum, not its minimum ("one or more" took them all).
- ✅ **CR 605.3a — a payment spends lands before creatures.** The auto-tapper ranked "Sacrifice a creature: Add one mana" with the lands: a bot's Ashnod's Altar played before its Forests ate the board for {2}. Such a
  source is a last resort now (`mana_source_cost_rank`), and tapping a helper (Jaspera Sentinel) comes after the lands. **OPEN:** when nothing else can pay, a person's payment still activates one and takes the
  cheapest creature unasked (Thermopod's {S}; `cr_601_2g_an_auto_tap_leaves_no_question_open` pins the no-question half).
- ✅ **Prompt, CR 608.2d — "an opponent gains control of it"** and its like (`PlayerRef::HostileOpponent` in a gain of control, fateseal, a hand looked at ..) asks a person which, once a resolution (`name_the_opponent`).
- ✅ **CR 107.3a — a flashback whose X only an additional cost pays** (Conflagrate, Firecat Blitz) asks a person for X and a pod's bot names one (`flashback_cost_x`); both cast it for X = 0.
- ✅ Start // Finish (the sacrifice is a cost). The five OPEN cards of the runs before (North Star, Veteran Bodyguard, Titania's Song, Light Up the Night, Close Encounter) and Farmstead were also done by the two-hundred-eleventh,
  whose forms the merge kept.
- **OPEN (stickers):** a loses-all-abilities effect strips an ability sticker put on after it (the ability is in the definition; CR 613.7k would keep it). A melded or merged permanent keeps the stickers of the card it is
  built on only (123.5a-c). Borrowed stickers that shrink rebuild the definition, dropping a permanent grant baked beside them. The sticker kicker's ticket and sticker come as a trigger over the spell, not as the cost is
  paid. One sticker kicker however many Wicker Pickers.

- **Gates (two-hundred-tenth, `01WRuXc5VV`):** suite, client aside, 32,744 / 0 / 16 strict without the precon long pole; goldens hold; clippy (nightly, client included, before the last merge) the two stack-size estimates. `--bench` 194,086, 0 stalls, `determinism ok`; pools 499,324 / 752,298 / 463,150 / 1,066,146, unchanged; callgrind +0.03 % fixed, +0.64 % cube. ~6,860 pod games, 2-8 seats, plain / concede / persons + fuzz: **0 panics, 0 stalls**, no `REJECT`, one draw (`--seats 7 --seed 33602 --pod-decks 5401,2516,2908,5632,4761,3997,3140 --first 142 --games 1`, unread). ⚠ Two engine compiles at once are an OOM here: `--build-jobs 2`, and no release build beside it. ⚠ Two sessions did the same five OPEN cards in parallel: push the claim, and read the other claims. 33612-33639 released.

## LANDED 2026-12-23 (Commander run, `modern_decks` two-hundred-ninth, `01WRuXc4M8` routine) — the last fourteen Commander-legal cards outside the stickers

Pod seeds 33560-33599; card file `decks::cmdr_dec23_j`.

- ✅ **All fourteen left by the two-hundred-eighth**, each with a primitive of its own:
  - Word of Command (`effects/word_of_command.rs`): the caster picks the card and its target; it is paid off the victim's lands alone (`with_sources_only`, `ManaFrom::Lands`); the control (CR 723) is taken again as
    that spell resolves (`commanded`, asked in `resolve_top_of_stack`).
  - Illusionary Mask (`game/masks.rs`): `masked` ids turn up as they would become tapped (`dispatch_triggers_for_events`), deal or be dealt damage (`deal_damage_to_from`, both combat damage steps).
  - Camouflage (`game/camouflage.rs`): the declaration's attackers are pile labels, dealt again at random; `declare_blockers_checked(.., false)` skips the CR 509.1c requirements.
  - Ice Cauldron (`effects/ice_cauldron.rs`, `SpendRestriction::OnlyCard`), Piracy (`TurnRegistries::pirates`, `ManaPool::restrict_since`), Ghostly Flame (`game/ghostly_flame.rs`),
    Null Chamber / Cyclopean Tomb / Wish / Mirror-Shield Hoplite (`effects/last_verbs.rs`), Benthic Explorers (`untap_others_cost` over another player's lands), Suffocation, Fatal Lore, "Name Sticker" Goblin.
- **⚠ A filter asked of a damage *source* goes through `as_damage_source(filter, src)`** (Ghostly Flame); protection asked for attaching or targeting doesn't (`is_protected_from`).
- ✅ **Backup is read off the ability** (`TriggeredAbility::is_backup`, CR 702.165a): a test pins the list to the 25 cards that print it.
- ✅ Altar of the Lost pays for flashback spells only (`SpendRestriction::FlashbackSpellFromGraveyard`); it paid for any spell cast from a graveyard.
- **Documented, not modelled:** Fatal Lore's opponent picks as it resolves, not as it is cast (the creatures are targeted on a trigger right after); Wish's card is picked as it resolves and waits in exile. No bot taps
  another player's land under Piracy.
- **OPEN (cards):** the 46 sticker cards of Unfinity (CR 123: tickets, ability, P/T and art stickers; only name stickers are modelled, `sticker.rs`). Veteran Bodyguard takes combat damage only; Titania's Song's last turn;
  North Star's one spell; Light Up the Night's flashback; Close Encounter's chosen creature; Wickerwing Effigy's Bird (not legal). The frozen rows out of the table are as the two-hundred-eighth left them.

**Gates:** at `2b211a83`, `crabomination_tests` (nightly, strict, precon long pole excluded) **30,725 / 0 / 1**, goldens unchanged; the other crates 1,904 / 0 / 14. The bench, pods and callgrind below were read before that
commit's two clippy lints (no behaviour change). Release-fast (stable): `--bench` 194,086 decisions, 0 stalls, `determinism ok`; pools fixed / cube / sos / sealed 499,324 / 752,298 / 463,150 / 1,066,146, all as the two-hundred-seventh had them. Pods, 2-8 seats:
`CRAB_POD_SALT_NAMES` of the 14 new cards and the Altar, 33560-33564, 120 + 700 plain, 700 with `CONCEDE=20`, 80 + 420 with 2 persons and fuzz, and 700 over the whole catalog (33565): 2,720 games, 0 panics, 0 stalls, no `REJECT`, one draw
(33562, 6 seats, game 78: all remaining seats died together, CR 104.4a). Callgrind against `3c4cc0b2` (the run's start), 6 games: fixed 224.5 M -> 225.7 M Ir (+0.52 %), cube 628.3 M -> 630.7 M (+0.39 %). Clippy (nightly, all targets): the two known stack-size estimates; the client compiles, with one size-of-variant lint of its own. ⚠ Build the other crates' tests with `--build-jobs 1`: the lib and its test harness side by side is an OOM. Seeds 33566-33599 are released.

## LANDED 2026-12-23 (Commander run, `modern_decks` two-hundred-eighth, `01WRuXc3N6` routine) — the last thirteen listed cards; repeated costs are one payment

Claimed: pod seeds 33520-33559; card file `decks::cmdr_dec23_h`.

- ✅ **Engine, CR 601.2f / 601.2h — multikicker, squad, replicate and splice mana is part of the spell's total cost** (every format; `cast_with_extra_mana`, folded where a plain kicker is). It was a
  payment of its own beside the spell's: "mana spent to cast it", converge and colours spent missed it, mana restricted to such spells couldn't pay it, no reduction reached it. **⚠ A new optional
  mana cost goes through `cast_with_extra_mana`**, not `try_pay_with_auto_tap_queued` beside the cast. Found by Primitive Justice's own test.
- ✅ **Engine, CR 400.7a — a trigger granted to a spell**: `GrantTriggeredAbility` passed over a spell a cast trigger names (`EntityRef::Card`), and a granted "when this enters" was baked on after
  the entry had read its triggers. `every_granted_trigger_kind_reaches_a_walk_that_reads_its_bucket` caught the second half.
- ✅ **Engine — an untap lock behind a condition locks** (`PreventUntap` inside `WhileCountersAtLeast` ..): both untap walks peel the gates now (`active_static`).
- ✅ **Engine, CR 115.1 — "target … chosen at random"** (`game/random_target.rs`, `R::TargetChosenAtRandom`): drawn from the legal ones as the ability goes on the stack, so it can be answered and
  fizzle. Scab-Clan Giant let you choose; Goblin Test Pilot aimed on resolution at what it couldn't target.
- ✅ **Prompt, CR 601.2f — a later target whose own tax can't be paid isn't offered** (the two-hundred-sixth's OPEN row: Bounty of the Hunt, Esior under Hearts on Fire).
- ✅ **13 cards** (`decks::cmdr_dec23_h`): Celestial Dawn (`YourCardsAndManaAreColor`; ⚠ mana that isn't white still can't pay a {C} pip, which "as though it were colorless" allows), Paleontologist's
  Pick-Axe (`AttachedIsCopyOfCraftCard`), Cherished Hatchling, Raging River (`effects/raging_river.rs`: a `CantBeBlockedBy` naming the bank), Spark Rupture (`LoyalPlaneswalkersAreCreatures`), Primitive
  Justice (one repeatable {1}{R/G}), Merseine (`host_mana_cost`), Bat Colony (a Cave lane in the pool, beside the Desert's), Soldevi Sentry, Stromgald Spy (`hands_shown_while`), Cunning Giant, the two
  Wiitigos (`game/combat_history.rs`, kept only while `StaticEffect::RemembersCombat` is out).
- ✅ **Cards corrected:** Lithomancer's Focus (colorless sources), Wishmonger (its target's controller names the color), Pyramids (an Aura *attached to a land*).
- ✅ **Eleven more rows in `commander_text`:** Damping Sphere (it turned every dual land that entered into a {C} land, and taxed the second spell alone: `LandsTappedForTwoOrMoreMakeOneColorless`,
  `AdditionalCostPerEarlierSpell`), Nowhere to Run (took shroud, left ward), Balefire Dragon, Concealing Curtains, Dauthi Voidwalker, Divergent Equation, Faerie Miscreant, Frilled Deathspitter, Restless
  Spire, Sundering Eruption, Triumph of Gerrard. Solemnity was right already.
- 💡 **`meta_sweep nextslot`**: a person names slot 0, and whatever the next prompt offers is taken and nothing else is. Two seconds over the catalog, 21 rows, three bugs: an
  answer outside the offer went through where a modal cast judges its targets on resolution (`submit_decision` refuses it now); "any target" beside a slot that names a graveyard took a
  graveyard card (`is_board_only`: a player is no card, CR 109.2); a legendary sorcery with no legend asked for its targets and was then refused (CR 205.4e). Left, by design: Rise of the
  Eldrazi asks before its {C} is tapped for.
- ✅ **11 more cards** (`decks::cmdr_dec23_i`): **⚠ every "last missing cards" list so far had passed over two dozen printed, Commander-legal cards.** The oracle cache has no legality: ask Scryfall's bulk
  file (`oracle_cards`, `jsonl_download_uri`, gzipped) for `legalities.commander == "legal"` and take away the names `dump_cards` prints. Done: Sunglasses of Urza, Hipparion
  (`BlockTaxAgainstPower`), Soul Burn (`x_mana_also`), Spoils of War (`x_exact`: an X the card defines and charges for), Illusionary Terrain, Illuminated Folio, Raiding Party, Vodalian War Machine
  (`remembers_tapped`), Call to Arms, Imperiosaur and Security Rhox (`only_mana_from`, `game/mana_from.rs`: every other source out of reach, the floating mana put aside).
  The fourteen left are the two-hundred-ninth's; past them only Unfinity's sticker cards (CR 123).
- ✅ **Prompt, CR 601.2f / 107.3a — a person's cast that can't be paid is refused before its targets are asked for** (`settle_target_asks`, on the probe): the X offered counted an ask as a payment (Comet
  Storm: X up to 1,022), and an unpayable multikick was found out after every target was named. Seen only with `CRAB_POD_TRACE=1` on a person pod: **⚠ the pod summary prints no `REJECT` without it.**
- ✅ **Robustness — a board of a thousand copied tokens** (`game/ability_strip.rs`): Biowaste Blob tokens doubled past 2,300 beside an Imprisoned in the Moon, and every read of a static ran a layer pass for its
  source: 8,405 actions took 120 s (6 seats 33530 game 131), 25 s now with the same outcome. A strip that names its permanents asks the layers about those alone; what remains is the state-based
  actions' own whole-board pass. 💡 The pod summary's `slow game` line is the lead: read it.
- **OPEN (cards):** Veteran Bodyguard takes combat damage only; Titania's Song's last turn; North Star's one spell; Light Up the Night's flashback; Close Encounter's chosen creature;
  Wickerwing Effigy's Bird. Frozen rows still out of the table: Elite Spellbinder's, Blood Seeker's and Revealing Eye's "may", Karn Liberated, Doomsday Excruciator, Fork's red copy, Conflagrate and
  Fireball (20 slots), the SOS "up to" slots.

**Gates**, on the merged tip with the two-hundred-ninth's cards: whole suite but the client's (nightly, strict, precon long pole excluded: 24 minutes on this container's 4 cores and not done) 32,628 / 0 / 16, goldens and pod digests
unchanged but for the one row its commit justifies; clippy over the workspace the two stack-size estimates; client and release-fast typecheck clean. Release-fast (stable): `--bench` 194,086, 0 stalls, `determinism ok`; pools
499,324 / 752,298 / 463,150 / 1,066,146 as before; callgrind against `c0a800ba` (`--games 6`) `fixed` 1,235.2 -> 1,240.6 M (+0.43 %), `cube` 3,570.2 -> 3,588.6 M (+0.52 %), of which this run's own cards and fixes
+0.22 / +0.26 %. Pods 33520-33539, 2-8 seats, plain / the new cards dealt in / concede / 1, 2 and 4 persons with fuzz: 13,580 games, **0 panics, 0 stalls**, no `REJECT` after the prompt fix, three draws (Descent into Avernus
kills everyone at once, CR 104.4a). Seeds 33540-33559 are released.

## LANDED 2026-12-23 (Commander run, `modern_decks` two-hundred-seventh, `01WRuXc4Pb` routine) — a Commander deck plays the printed text; one encoding, two printed texts

Claimed: pod seeds 33480-33519; card files `decks::cmdr_dec23_f`, `decks::commander_texts`.

- ✅ **Engine, the frozen pile is live in Commander** (`catalog::commander_text`, `game/commander_texts.rs`): a card whose duel definition is held for the nets (`cube`, `sos`, the
  `fixed` decks) is swapped for its printed text as `seat_commanders` seats a deck, so a duel stays byte-identical and a pod plays the card. 78 rows: Null Rod, Stony Silence,
  Cursed Totem, Goblin King, Umezawa's Jitte, Corpse Dance, Goryo's Vengeance, Phelia, Vengevine, Hellrider, Vorinclex, Urza .. **⚠ A wrong frozen card gets a row there, any other card is
  fixed where it is defined** (`core_rules::commander_texts` holds both ways). At the net retrain each row moves into its definition.
- 💡 **The method: cards with one encoding must print one text.** `scripts/audit_same_encoding.py`: group `dump_cards --effects` (or `--trigger-events`) by the encoded string, name and prompts
  aside, compare each card's printed clause with its group's by a set of qualifier words, read the odd ones out. 1,150 rows, 220 after the grammar ("may", "its", "you") is
  dropped, some 25 bugs; the trigger heads gave 5 in 170. The same over `StaticEffect` variants gave 7 in 22 groups. It finds what a sweep can't: a card that is wrong the same way every time. Read since and dry: whole abilities, cost, condition and effect together (979 rows, all ability words).
- ✅ **Engine, CR 614 — "instead of any other type" keeps the amount** (`game/land_mana_swap.rs`): Infernal Darkness, Deep Water, Pale Moon, Chaos Moon, Hall of Gemstone, Pulse of
  Llanowar and Quarum Trench Gnomes shared Contamination's "type **and amount**", so an Ancient Tomb made one mana. Pulse asks at each tap; the Hall ("any other color") and the Gnomes ("instead
  of white mana") leave the rest; a land sacrificed for its mana counts; the auto-payer reads the new types.
- ✅ **Engine, CR 605.1a — the payer and the bot pass over a locked source** (`static_locks_mana_of`, fed to `GrantScan::locked`; pods): a rock under Karn, Null Rod, Linvala, Grand Abolisher, Revoker,
  detain or Interdict was tapped, refused, and the cast failed beside lands that could pay. **⚠ A new lock on activated abilities goes there and in `static_effect_grants_activated`.**
- ✅ **Cards, by definition:** Lich's Tomb saved its player from poison, decking and commander damage; Empyrial Archangel and Protector of the Crown took their controller's *creatures'* damage; Planar Void was a
  Rest in Peace (it is a trigger: creatures die, CR 700.4); Pristine Angel and Leonin Battlemage heard only their own cast; Mongrel Pack died anywhere; Sunhome Enforcer's life came off players only; Cinder
  Hellion, Zealot of the God-Pharaoh, Vulshok Replica and Razortip Whip hit whom they don't name; Pilgrims of Justice and Virtue shielded you alone; Decorated Griffin all damage; Catch took creatures only;
  Final Payment killed planeswalkers; Yavimaya Granger found to hand; Wall of Corpses killed any attacker; Ether Well and Pyrophobia lacked a clause; Undying Rage came back from exile.
- ✅ **6 cards** (`decks::cmdr_dec23_f`): Reality Twist, Naked Singularity, Ritual of Subdual (`LandsProduceTypeInstead`), Back from the Brink (`GraveyardCreaturesMayBecomeTokens`), Taunt (`taunted_by`, beside
  Public Enemy), Taste of Paradise (`Keyword::Squad` is a repeatable cost that is no kicker).
- 💡 **`meta_sweep heard`**: a trigger resolving with a target it was never offered does nothing (CR 608.2b); `agree` reads each mode of a "choose one". Both read over the whole catalog: `heard` is
  clean (80 rows: "any target" at a card that was never on the battlefield, modes, a filter that wants the trigger's event); `agree` has one new class, a cast that names its mode accepts what it was
  never offered. **OPEN:** Light the Way, Prismari Charm, Darigaaz's Charm (a creature *card* in a graveyard), Defend the Rider and Lorehold Battlemage (a player). Its other rows are pairs of slots.
- **OPEN:** Lithomancer's Focus's "by colorless sources"; Scab-Clan Giant's target "chosen at random"; Wishmonger's color (its target's controller's choice); Veteran Bodyguard takes combat damage only. Pyramids destroys any Aura, not one "attached to a land". Frozen rows not
  in the table yet (each needs more than a swap): Restless Spire, Concealing Curtains, Elite Spellbinder's and Blood Seeker's "may", Remand, Nowhere to Run, Solemnity, Damping Sphere's scale, Kaya / Karn Liberated, Doomsday Excruciator (`ExileFaceDown`).
- ✅ **Read since: activation costs, activation conditions and static conditions** (every ability whose printed lines pair off, 8,649 of them): "sacrifice a …" may take its own
  source (CR 602.2b), and some 280 abilities refused it (`sac_other_may_be_source` is off by default; Infernal Tribute and Krav are the ones that met it). Cruel Sadist and
  Copper-Leaf Angel paid 1 for X; Meteor Storm let you pick its two; Rag Man works all your turn; Lesser Werewolf only as blockers are declared; Dwarven Sea Clan in the first-strike step
  too. Static conditions were dry. Later target slots: Betrayal at the Vault, Feral Contest and Fleeting Reflection took one creature twice (CR 115.3). Cards with fewer encoded abilities
  than printed ones: **Reclusive Taxidermist gave "{T}: Add one mana of any color" to every permanent at the table**, and Dark Privilege gave its regeneration to its host (CR 113.7). Modes (1,239): Wail of War
  shrank every opponent, Depth Defiler never let you name the player, Orzhov Charm left the Auras. ⚠ A new "sacrifice **a**" cost sets the flag, "**another**" doesn't.
- ✅ **Engine, CR 104.2b — one win path** (`award_win`, `sba_loss_cover.rs`): an opponent's "you win the game" no longer reads a seat's "can't lose": Lich's Mastery doesn't say your opponents
  can't win, Platinum Angel does. Erithizon's defending player picks; a random reveal is shown to the table (CR 701.20a).
- ~~**OPEN (cards), as far as this run read them:**~~ taken by the two-hundred-eighth: Celestial Dawn; Paleontologist's Pick-Axe; Cherished Hatchling; Raging River; Spark Rupture; Primitive Justice; Merseine; Bat Colony; Soldevi
  Sentry; Stromgald Spy (a list of seats on the permanent, "for as long as"); Cunning Giant (near `free_division_targets`, all to one creature); the two Wiitigos (a turn stamp of the last
  block and attack against the seat's `last_turn_ended`).

- **Gates:** `crabomination_tests` (nightly, strict, precon long pole excluded) **30,697 / 0 / 1** on the merged tip, goldens and pod digests unchanged; the other crates 1,903 / 0 / 15; the client compiles;
  clippy (nightly, all targets, client aside) the two stack-size estimates. Release-fast at `2c4384a0`: `--bench` 194,086 decisions, 0 stalls, `determinism ok`; pools fixed / cube / sos / sealed 499,324 / 752,298 /
  463,150 / 1,066,146, as before; callgrind against `cf3274e7` (the run's first commit), 6 games: fixed 1,232.7 M -> 1,235.2 M Ir (+0.20 %), cube 3,563.9 M -> 3,570.2 M (+0.18 %). Pods, `CRAB_POD_SALT=45`, 2-8
  seats, 33480-33484: 5,180 plain, 2,400 with `CONCEDE=20`, 720 with 2 or 4 persons and fuzz = **8,300 games, 0 panics, 0 stalls, 2 draws, no `REJECT` line**. Not re-benched after the last merge.
- Seeds 33485-33519 are released.

## LANDED 2026-12-23 (Commander run, `modern_decks` two-hundred-sixth, `01WRuXc5NV` routine) — 72 of the last missing cards, copies of copies

Pod seeds 33440-33479; card file `decks::cmdr_dec23_e`.

- ✅ **58 cards** (`decks::cmdr_dec23_e`), each of the first 42 with a primitive or an odd shape of its own. **⚠ Count what is missing off `dump_cards`, not
  off the catalog's string literals:** a card whose name another card quotes (Jump, Exile, Stream of Life, Lore Weaver, Dovin, Domri; 16 of them)
  read as there.
- ✅ **Engine, CR 613.1f — "cards in graveyards lose all abilities"** (`game/graveyard_mute.rs`, Yixlid Jailer): the cards are rewritten as they arrive
  (`Graveyard::push`) and restored by whatever admits them next (every pile, the battlefield, the stack), so no reader had to be asked. "When this dies" still
  looks back (CR 603.10a); "from anywhere" doesn't fire. **⚠ A new container for cards calls `card.unmute()` as it admits one.** An effect that casts a
  spell straight out of a muted graveyard picks its modes and targets off the card with its keywords gone.
- ✅ **Engine, CR 704.3 — the legend and world rules wait for the resolution to end.** `check_state_based_actions_mid_resolution` ran them, so a copy of a legend
  that got a counter, or entered with one, met the rule before the effect that made it was done with it. Found by `meta_sweep touched`.
- ✅ **Engine — `Selector::EachMatching { zone: Stack, filter }` ignored its filter** (one shipped user, with `Any`), and "the next time *this creature* would
  deal damage" (`PreventNextDamageFromChosenSource { filter: IsSource }`) offered a choice of source and found none.
- ✅ **Engine, for the cards:** `KeywordAct::CumulativeUpkeepPaid`, `EventScope::YouTargeted`, `Keyword::EchoSacrifice`, `R::{EnteredSinceYourLastTurn,
  SecondSpellCastThisTurn, PlayerDamagedBySourceThisGame}`, `Value::PlayersWhoRolledThisTurn`, `ExtraManaKind::Restricted`,
  `SpendRestriction::{CumulativeUpkeepOnly, ThreeColorSpells}`, `StaticEffect::{ExileOtherDyingCreaturesWithThis, ReplaceDrawWithRevealedCreatures,
  PreventCombatDamageToSelfExilingLibrary}`; resolutions in `effects/chosen_losses.rs` and `effects/single_card_verbs.rs`.
- 💡 **`CRAB_POD_SALT_NAMES` paid for itself on its second use:** 40 two-seat games of the 14 new cards panicked on a 0/0 that had untapped for its last +1/+1
  counter. **⚠ A change made in the untap step that no event tells of sets `scratch.phased_since_sweep`**, or the state-based check before upkeep is skipped.
- 💡 **`meta_sweep recopied` / `touched`** (CR 707.2): a token copy of a token copy, and of an original with counters, grants, a colour, types and stats
  put on it. `touched` is read and right but for the legend rule: what is left is the original's own effect on its copy, or its death to a stat it was
  given. `recopied` was run over `etb` for a quarter of the catalog only, and most of its rows are the first copy's effect on the second.
- **Documented, not modelled:** Glass Asp and Quenchable Fire ask for the payment as the step begins, as Nafs Asp does; Snowfall's mana is added without asking.
- ✅ **14 more** (`decks::cmdr_dec23_g`: Judgment of Alexander, Curse of Leeches, Ascent of the Worthy, Divine Deflection ..), with
  `effects/shields.rs` (`Effect::{ShieldYouThisTurn, ShieldTeamDealing, BearYourCreaturesDamage, NoteCountersBefore, RemoveNewCountersAtNextCleanup}`),
  `StaticEffect::CountersReplaceUntap`, `Keyword::{UntapsByRemoving, PaidNotKicked}` and `Predicate::SourceSacrificedToEmerge`.
  **⚠ Whether a spell *is kicked* is `CardInstance::is_kicked_spell()`** (CR 702.33d); `.kicked` only says its optional cost was paid.
- ✅ **Engine, CR 701.21a — a creature sacrificed to emerge, offering, bargain or an alternative cost died unheard** (every format): only `PermanentSacrificed`
  was raised, so no Blood Artist and no "whenever you sacrifice a creature" saw it; nor a creature Saga's end (CR 714.4). Found by Foul Emissary's own test.
  **⚠ Pay a sacrifice through `sacrifice_as_cost`** (`stack.rs`), not a hand-pushed event beside `remove_to_graveyard_as_cost`.
- ⚠ **The client had stopped compiling again** (`CounterType::{Despair, Paralyzation}`, this run's): a new counter kind needs its two client arms, and the suite
  doesn't build the client.
- ✅ A person was offered a later target whose tax they can't pay (closed since: `strive_slots.rs`).
- **OPEN (cards): the two-hundred-seventh has them.** What each wants, as far as this run read it: Celestial Dawn; Paleontologist's Pick-Axe; Cherished Hatchling (a
  filtered flash grant and a this-turn "whenever you cast"); Raging River; Spark Rupture; Primitive Justice (two repeatable costs); Merseine (a cost read off the
  host); Bat Colony (a Cave lane in the mana pool); Soldevi Sentry ("when it regenerates this way"); Stromgald Spy; Cunning Giant; the two Wiitigos ("since your last
  upkeep"). ⚠ Read a card's whole text before calling it plain: Blorbian Buddy's second line makes a ticket counter, and the audit, not the reader, caught it.

**Gates:** suite (`crabomination_tests`, nightly, strict, the precon long pole excluded) 30,637 / 0 / 1 with the goldens unchanged, and the other crates 1,903 / 0 / 15; the client compiles; clippy (nightly, all targets, client aside) the two known stack-size estimates; release-fast (stable) `--bench` 194,086 decisions, 0 stalls, `determinism ok`; pools fixed / cube / sos / sealed 499,324 / 752,298 / 463,150 / 1,066,146, as `d821cb3` had them. Pods with `CRAB_POD_SALT=45`, 2-8 seats, plain / concede / 2 and 4 persons with fuzz: 33440-33456, 2,410 games, 0 panics, one draw (Divine Intervention). With only the new cards dealt in (`CRAB_POD_SALT_NAMES`): the first 58, 33463-33472, 192 debug games clean; the last 14, 33473-33479, 143 debug games, one panic, fixed and replayed (the 0/0 above), and 33457-33459 + 33461, 310 release games, 0 panics.

## LANDED 2026-12-23 (Commander run, `modern_decks` two-hundred-fifth, `01WRuXc3bw` routine) — a player leaves, every card; what is offered is what is taken

Claimed: pod seeds 33400-33439.

- 💡 **`meta_sweep` relations for a departure** (`examples/meta_sweep_parts/leave.rs`): `quit` (concede with it on the stack: as if the card had never been), `parted`
  (it resolved, then they left: as if the card had left first), `returned` (a permanent a departed seat had taken), `willed` (your ability, their source), `thinned` (a
  seat gone in response counts as one gone before), `vain` (every target left with its seat), `faded` (what lasted "this turn" ends). All seven read clean now.
- ✅ **Engine, CR 800.4a / 113.7a / 608.2h — what leaves with its owner is remembered as any other exit is.** `objects_leave_with_player` took cards off the board
  with none of the leave funnel's notes: an ability another seat controls lost its source's counters, power and host (Blade of the Bloodchief, Jenova, Teferi's
  Realm), "for as long as this remains" went on, revolt / void and "left without dying" heard nothing, a Stitcher's Graft never let go, an Oubliette's prisoner came
  back untapped. It calls `note_target_lki` for all of them before the first goes, and `on_left_battlefield` for each after.
- ✅ **Engine, CR 109.2 — "target creature" never takes a graveyard card, whatever the spell does with it** (every format). Some 60 cards that move or exile their target
  (Final Death, Revoke Existence, Ashes to Ashes, Cruel Revival, Riverwheel Sweep) *preferred* a card in a graveyard, and a cast that named one was accepted.
  `SelectionRequirement::is_board_only` is the question; `Effect::offboard_target_scope` / `graveyard_first` the one place it is asked. **⚠ A filter that means a card says its zone**
  (`from_your_graveyard()`); `meta_sweep astray` lists what aims off the board without naming one.
- 💡 **`meta_sweep agree` (`aim.rs`): the targets offered against the targets a cast takes.** 30 rows, the second-slot ones right. It found **CR 115.1** — "target permanent" written
  `R::Any` or a bare `R::ControlledByYou` accepted a player (Rescue, Rescind, Temporal Spring, Felidar Guardian, Merrow Reejerey ..) — and an any-target behind a wrapper
  (Words of War) that took a creature card in a graveyard.
- ✅ **Engine, CR 602.2b — a mana value held against what the cost sacrifices** (`SacOtherMv`, `R::ManaValueOneAboveOneAmong`): Sidisi, Regent of the Mire could name only a
  mana value 1 card; Scrap Welder did nothing once its only payer was gone. `without_cast_only` drops the relation at resolution.
- ✅ **CR 903.9a is a "may": a commander that comes back by itself waits to** (`game/commander_comes_back.rs`; bots and headless seats): persist, undying, the Ojers, Edgar, Princess
  Yue, Harold and Bob, Hellcat, a flicker's delayed return (Nezahal; anyone's Flickerwisp). It went home and the return found nothing. `meta_sweep crowned` (a commander / the
  same card not one) lists the rest: Auras, Flickerform, "you may pay". ⚠ A scripted answer still rules.
- ✅ **Prompt, CR 107.3a — the X offered can be paid, again:** a source that makes nothing (a Gyre Sage with no counters) had `ManualTapRequired` say yes to any X, and a person was asked
  for a commander's X up to 64 times running. `payable_x` taps everything to see.
- 💡 **Sweeps in a minute each:** `cargo +nightly --config 'profile.dev.opt-level=1' build --example meta_sweep` in its own `CARGO_TARGET_DIR` (15-20 min once, seconds for the example
  alone) runs a relation over the catalog in 20-190 s, against 5-20 minutes in debug.
- 🔎 **Clean:** `returned` (0 rows), `quit`, `thinned`, `faded` (every row a delayed trigger of the departed, an initiative, an extra turn, a tax already paid). The 33403 draw (8 seats, game 122) is
  Descent into Avernus.
- **OPEN:** a declined commander whose return then fails (the trigger countered) stays where it lies; a person's own prompt says nothing of a pending return. `crowned` covers only the
  card's own text: a Gift of Immortality or Cauldron of Souls on a commander still loses to the command zone.
- **Not shown red first:** the Oubliette, Stitcher's Graft, "target permanent" and commander tests were written after their fixes; each class was seen failing in a sweep.

- ✅ **Prompt, CR 601.2c — of "X target creatures", the ones named are X** (Runed Arch): a person who had named one was asked for X, and any other number refused.
- ✅ **`GameState` under its size cap again** (`cow::tests::game_state_stays_small`, red since `c25656b`): Second Guess's spell id is on its caster (`Player::cast_turns_second_spell`).
  ⚠ That guard is in the *engine's* lib tests, which a `crabomination_tests` run alone doesn't touch.

- ✅ **Engine, CR 509.1b / 509.1c — a Lure nothing may legally block binds nobody** (every format): menace with "can't be blocked by more than one creature" (Jaheira under You Look Upon the
  Tarrasque and Alpha Authority) had every declaration refused, the empty one too; a bot passed on, a person would have been stuck. Found reading 33406's one `REJECT`.

**Gates:** `crabomination_tests` 30,622 / 1 / 1 strict on the closing engine (precon long pole excluded; goldens and pod digests unchanged; the one, two new cards' color identity, came with a merge and was fixed upstream in `7f3e70b`; with that merged, a subset re-run); the other crates (client excluded) 1,902 / 1 / 15 before the last merge, the one
the size cap above, fixed and passing since. Release-fast at `d21df5b` (all but that last block fix): `--bench` 194,086 / 0 stalls / `determinism ok`; pools fixed / cube / sos / sealed 499,324 / 752,298 / 463,150 /
1,066,146 (were 499,324 / 752,312 / 463,138 / 1,066,464: CR 109.2 and the neighbours' rulings, not bisected). Speed was **not** measured against the engine before this run. Pods 33400-33411, 2-8 seats, plain /
concede / 2 and 4 persons with fuzz: 28,210 games, 8,540 of them on `d21df5b`, **0 panics**, three draws (Descent into Avernus all). No prompt `REJECT` left; one `DeclareAttackers([])` refused with one creature able (33409, 4 seats, t14,
unread). Clippy (nightly, client excluded): two stack-size estimates. 33412-33439 released.

## LANDED 2026-12-23 (Commander run, `modern_decks` two-hundred-fourth, `01WRuXc3ks` routine) — stand-ins: stripped, minted, put, blinked together

Claimed: pod seeds 33360-33399.

- ✅ **Engine, CR 613.1f — what a stripped permanent still had** (`meta_sweep textless`: against a card printed with no text; beside the two-hundred-third's
  `muted`, which landed the triggers): printed indestructible (`destroy_permanent` and lethal damage read the raw keyword beside the computed one), prowess, echo,
  fading and vanishing, abilities an Equipment or Aura gives its host, "when this becomes unattached" (`forget_host_if_stripped`), Energy Storm's prevention.
  What is left is right: a layer 4 change goes on into layers 5-7 (CR 613.6), changeling and devoid are set before layer 6, Kozilek triggers from the graveyard.
- ✅ **Engine, CR 714.3a / 614.12 / 601.2 — a token copy enters as the card would** (`meta_sweep minted`): a Saga token had no lore counter and never told its
  first chapter; a Myojin token had been "cast from your hand"; Lotus Vale's entry cost and Primeval Spawn's exile weren't asked of a token.
- ✅ **Engine, CR 702.63a / 614.1c — a land drop is an entry** (`meta_sweep landed`, cast or played against put): an Omenpath had no time counters, a Dryad Arbor no
  counter from a Metallic Mimic; a Flesh Duplicate put onto the battlefield had its vanishing counters twice.
- ✅ **Engine, CR 400.7 — the gone subject is named by id** (`EffectContext::trigger_source_gone`): a `ForEach` rebinds `trigger_source` and the flag stayed, so
  a World Shaper token returned no land. **⚠ A flag about a rebindable slot goes stale; keep the id.**
- ✅ **Engine, CR 608.2c / 603.6a — a group blink is one exile and one return** (Brago, Displace, Ghostly Flicker), closing the two-hundred-second's row.
- ✅ **Engine, CR 113.8 — `ControllerOf(This)` in a resolving trigger is who controlled it** (`EffectContext::ability_controller`; The Dalek Emperor), closing another.
- 💡 **`meta_sweep`'s `arrive` left a Commander game's held arrival triggers in the scratch**, so the `etb` rows of every mode were blind; it runs the check now
  (`lki` and `swiped` over `etb`: read, all right). `PART=1/4` and `EV=blocked,o-blocks` cut a run to a minute; `blocked` / `o-blocks` are new events.
- ✅ **Engine, CR 113.7a / 608.2h — a block trigger outlives its source** (`blocked` / `o-blocks`): "that creature" was read off the live block map, so 31 cards
  (Engulfing Slagwurm, Loyal Sentry, Ashmouth Hound) did nothing once the source was bounced or stolen in response. `blocks_or_last_known` falls back on the
  turn's declared blocks, and `part_from_old_object` hands those to the object that left. A *target* "creature blocking it" is still illegal then (Goblin Javelineer).
- ✅ **Engine, CR 509.1g — a creature whose attacker left combat goes on blocking** (`release_blockers_of`; Commander games: a duel's traces are frozen). **⚠ A
  `block_map` entry may have no attackers.**
- ✅ **Engine, CR 601.2f / 107.3a — the X a hand-paying seat is offered can be paid** (`game/x_prompt.rs`): the ceiling was one mana a source, less nothing for a
  tax or a colour, and an unpayable answer was posed again without end (Mimeoplasm, Rock Slide: 64 `REJECT`s running); it also counted a Sol Ring as one.
- ✅ **Engine, CR 602.2b / 700.2a — an activation keeps its mode through its cost picks**: every replay after a pick (what to sacrifice, tap, discard; X; the
  floating-mana question) sent `mode: None`, so a person's Breya always came back as her first mode, the target illegal (24 `REJECT`s running). "Sacrifice two"
  is asked of the player who pays, not only "sacrifice one". **⚠ A new `ActivateAbilityChoice` carries `asked_mode`, not `chosen_mode`.**
- 🔎 **Read, right:** a pod bot's `DeclareAttackers([])` refused with Orcish Conscripts goaded (CR 508.1d: two others could have attacked with them); it recovers.
- **OPEN:** a token copy of an Eldrazi titan dying doesn't trigger "put into a graveyard from anywhere" (CR 111.7; four cards). A card with a "when this leaves"
  of its own keeps its exile links through a blink (`drop_old_links`), and so does one recast.

**Gates (merged tip `916e91e`):** `crabomination_tests` 30,550 / 0 / 1 strict; two-player goldens unchanged. `--bench` 194,086 / 0 stalls / `determinism ok`; pools fixed / cube / sos /
sealed 499,324 / 752,312 / 463,138 / 1,066,464 (were 499,324 / 751,646 / 463,150 / 1,066,512; every-format rulings, not bisected). Callgrind (6 games) against `7ac3ad1`, neighbours' `(-392)` included: fixed +0.08 %, cube -0.42 %, sealed +0.07 %.
Pods 33360-33373, 2-8 seats: 17,900 games, 0 panics, two draws, no `REJECT` line on the closing engine. 33374-33399 released.

## LANDED 2026-12-23 (Commander run, `modern_decks` two-hundred-third, `01WRuXc4Bu` routine) — "you" on a permanent is its controller

The two-hundred-fourth (`53bb788`) read the same strip class the same morning; the two fixes merged into one set of helpers.
Claimed: pod seeds 33320-33359; card file `decks::cmdr_dec23_d`.

- ✅ **Engine, CR 109.5 — a static that says "you" is asked from its controller's seat, not from the player it is being applied to.** An opponent's
  Dryad of the Ilysian Grove made *your* lands every type (`land_type_granters` carries the controller now), Stasis-shaped untap locks
  (`PreventUntap(EachPermanent)`) read "you" and "this" off the untapping player, and four cards spoke of the active player: Moderation, Yawgmoth's
  Agenda, Nikya of the Old Ways, Forethought Amulet (`StaticEffect::CapSpellDamageToYou`).
- 💡 **`meta_sweep theirs` / `own`: put the card under seat 0 and play seat 1's (seat 0's) own turn beside it.** A `theirs` row whose text speaks only
  of "you" is a bug (485 rows, all read); an `own` row whose text speaks only of opponents is one.
- ✅ **Engine, CR 508.1d — no requirement binds an attack that costs a sacrifice, a bounce or a tapped creature**, as none binds a mana tax (a goaded
  Leviathan), **nor one Peace Talks forbids** (a Juggernaut left every declaration illegal, the empty one too). Both were pod `REJECT` lines.
- ✅ **Engine, CR 113.10b / 613.1f — a permanent that lost its abilities does nothing.** Some 25 readers took its printed list as it stood: Omniscience,
  Yawgmoth's Agenda, flashback and free-cast grants, Llawan, Trouble in Pairs, Gandalf's doubling, combat shields (Statecraft, Dolmen Gate), Inquisitor's
  Flail, Topography Tracker, Rod of Absorption, and everything an Equipment or a soulbond half lends (Neko-Te, Necrosynthesis, Viridian Longbow,
  Deadeye Navigator). **⚠ Read a permanent through `live_statics` / `live_triggers` / `live_bonus`**; `scripts/audit_stripped_reads.py` gates it.
- 🔎 **`meta_sweep muted` / `masked` / `gone`** (stripped, face down, left): each must change neither turn and hear no event. All three clean now; what
  `muted` still prints is an effect that starts in layer 4 and so outlives the strip (Titania's Song, Oni Possession, Ygra; CR 613.6).
- ✅ **Cards, CR 708.5 —** Lens of Clarity and Lumbering Laundry never showed a face-down creature (`MayLookAtTheirFaceDownCreatures`).
- ✅ **Engine, CR 702.56a — `CastSpellReplicate` with no replicate cost is refused**: it made free copies of any spell.
- ✅ **Engine, for the cards below:** a target slot inside a board filter is bound as the board is read (`resolve_target_slots`); nine filters, four
  counters, five statics (`AlternativeCostForFilter`, `PreventDamageToAttached`, `PreventThisDamageToMatching`, `SacrificedToSaveAttached`,
  `FirstSpellOnOwnTurnFree`), `Keyword::CantCrew`, `DelayedTriggerKind::WhenYouLoseSource`, `MayPlayDuration::TurnsSourceAttacks`.
- ✅ **102 cards** (`decks::cmdr_dec23_d`), and of the two-hundredth's OPEN rows: Weftwalking, Lost in Thought, Binding Negotiation, the five Shards
  Heralds, Magnetic Mountain. Winter's Chill and Talruum Piper were there already.
- ✅ **Bots and persons, pods — every `REJECT` line of a 7,000-game sweep read and fixed:** a bot whose pick the engine refused for a block or attack
  *requirement* lost the whole declaration; `declaration_repair` now sends the creature named, a second one where menace or "can't attack alone" needs it,
  or everyone at a Tromokratis (CR 509.1c / 508.1d). A tapped source is refused before its sacrifice or X is asked for (CR 602.2b), and the engine's own
  auto-tap asks a hand-paying seat nothing (CR 601.2g: Phyrexian Tower's sacrifice was asked from inside a cast that went on without the answer).
- ⚠ **`MayDo` around something a seat wants makes a headless seat decline it** (Binding Negotiation's discard): offer the choice as modes with the wanted
  one first.
- **OPEN:** Light Up the Night's flashback, Scab-Clan Giant's random fight, Titania's Song's last turn, North Star, Altar of the Lost, Close
  Encounter's warped card, Wickerwing Effigy's Bird; the missing cards are the two-hundred-sixth's.

**Gates:** full suite (client excluded) 32,462 / 0 / 16 strict at `d610d99` (precon long pole excluded, 406 s + 360 s; two-player goldens and pod digests
unchanged). `--bench` 194,086 / 0 stalls / `determinism ok`; pools fixed / cube / sos / sealed 499,324 / 752,312 / 463,138 / 1,066,464 with this run's engine, as
before it; 752,298 / 463,150 / 1,066,146 for the last three on the merged tip `d821cb3` (neighbours' rulings). Release pods on that tip with `CRAB_POD_SALT=45`,
2-8 seats, plain / concede / 2-4 persons with fuzz: 6,930 games over 33321-33326 and 33331-33333, **0 panics, no `REJECT` line**, two draws. The client
compiles. 33334-33359 released.

## LANDED 2026-12-23 (Commander run, `modern_decks` two-hundred-second, `01WRuXc3mB` routine) — what left and came back is a new object

Claimed: pod seeds 33280-33319.

- ✅ **Engine, CR 400.7 / 608.2b — a blinked permanent is not the one a spell or ability names** (`game/new_object.rs`, every format). A card keeps its
  `CardId` through every zone and a target was only marked "was on the battlefield", so Cloudshift saved nothing from a Murder and a returned creature
  got the counters meant for the old one: 5,900 rows of the catalog for targets, 3,700 for sources. **As a card enters the battlefield, whatever on the
  stack still names its last self (target, source, subject, batch, the host in an Aura's snapshot) is handed a fresh id nothing else has**, its
  last known information, combat record and exile links with it. No arm has to ask: `battlefield_find` of the old one finds nothing.
  **⚠ A new entry route calls `part_from_old_object` before its push.** `find_card_anywhere` answers with last known information for an object in no
  zone; to ask whether a card exists, use `find_card_in_zones`.
- ✅ **Engine, CR 400.7 / 113.7a — an ability can't move its source out of the zone it left to:** some 110 cards ("return this to its owner's hand",
  Viashino Sandstalker) came back from exile. `StackItem::Trigger::gone` says which of source and subject left while it waited. CR 400.7f's Aura (a Genju) is found.
- ✅ **Engine, CR 603.10a / 608.2h — what is exiled, bounced or tucked is remembered as it left** (`note_left_without_dying` takes the `lki_clone` made
  before): its counters, pumps and damage were wiped first, so "when this leaves, draw a card for each counter" (Thought Gorger) drew none.
- ✅ **Engine, CR 702.26b / 608.2h — a phased-out source or subject has last known information** (myriad, Echo Chamber, Warstorm Surge).
- ✅ **Engine, CR 400.7 — what was done to or by the old object ends:** goad, detain, a frozen untap, "can't attack", "prevent all damage it would deal",
  cipher, "other than that creature"; "the second time this resolved this turn", "one that hasn't been chosen", "already attacked that player", the times it
  attacked, and (CR 607.2a) the cards it exiled and tokens it made (Mimic Vat, Narset). A delayed "destroy / sacrifice that creature" is bound to the
  object in every step of its body (`bind_delayed_objects`; Berserk, Goblin Sappers, Junkyo Bell).
- 💡 **Eight `meta_sweep` relations**, each under two minutes: `blink`, `blinktgt`, `blinksubj`, `reborn`, `shed` hold a blink against *another card of the same
  name taking its place*, which makes nearly every row a bug; `swiped` (control changes in response), `blank`, `phased`. `meta_sweep MODE "Name|Name"`
  over an earlier run's names takes seconds. What is left is right: cards that keep counters, "you lose the game", picks by id.
- 🔎 **Clean:** `blank`; `swiped` bar the row below.
- ✅ **Cards, CR 305.4 — Burgeoning and The Endstone heard a land put onto the battlefield as one played** (`EventKind::LandPlayed` is landfall's
  event; the filter is `shortcut::land_was_played()`). New gate `scripts/audit_land_played.py`. Shiny Impetus pays its controller, not a thief.
- **OPEN:** The Dalek Emperor stolen in response makes the thief its Daleks ("you" is who controlled the trigger, CR 113.8;
  `ControllerOf(This)` inside a villainous choice reads the board, 33 cards spell "you" that way). A card
  with a "when this leaves" of its own keeps its exile links through a blink, that trigger being yet to come (`drop_old_links`), and so does one
  recast. "Exile them, then return them" (Ghostly Flicker) flickers one after the other.
- **Not shown red first:** the leaves-trigger, phasing, goad and delayed-body tests were written after their fixes; the sweeps showed each class failing.

**Gates:** full suite (client excluded) 32,303 / 0 / 16 strict (1,226 s beside a release build; precon long pole excluded; two-player goldens and pod digests
unchanged). `--bench` 194,086 / 0 stalls / `determinism ok`; pools fixed / cube / sos 499,324 / 751,646 / 463,150 identical to the merged tip, **`sealed` 1,066,512**
(was 1,065,920: an every-format ruling above, not bisected). Release-fast pods with `CRAB_POD_SALT=45`, 2-8 seats, plain / concede / 2 and 4 persons with fuzz:
33280-33285, 3,780 games, all decided, **0 panics**, no `REJECT` line. 33286-33319 released.

## LANDED 2026-12-23 (Commander run, `modern_decks` two-hundred-first, `01WRuXc63J` routine) — declarations come first, the corpus's rules bugs, asked against unasked

Worked: the engine bugs of `corpora/fra-sealed-2026-12-22/findings/10-rules.md`; the OPEN rows of the
hundred-ninety-seventh and hundred-ninety-ninth. Not the bot findings (01-09): those are measured one at a time by the ML session.

- ✅ **Engine, CR 509.1 / 802.4a / 508.1 — in a pod nobody acts before the declarations** (`game/declare_first.rs`). The active player had
  priority in the declare blockers step before a single block, and between one defender's blocks and the next's. The attacked players declare in turn
  order now, spells, non-mana abilities and special actions are refused with `DeclareFirst` until each has, and the attack comes first in its step
  the same way (Commander duels included). **"Attacks and isn't blocked" (CR 509.3g) and frenzy fired at the first defender's declaration for every
  attacker, the ones another player had yet to block included, and again at each further one.** ⚠ Ask `block_declaration_due(seat)` for "is it this seat's
  turn to block", `block_declarer_due()` in a simulation. The pod bots' pre-block removal moved to the declare attackers step.
- ✅ **Corpus finding 10, 1-4 (every format):** a flashback names each target once (CR 115.3, `names_a_target_twice` for every cast path and the bots'
  menu); a stun counter and other one-shot holds come off beside an untap static (CR 122.1d, `untap_static_holds`); "toughness greater than its
  power" is `Keyword::AssignsCombatDamageByGreaterToughness`, compared as damage is assigned (CR 510.1a / 613.4: a layer-6 grant can't see layer 7;
  Ghalta, Ancient Lumberknot, Bedrock Tortoise, Tapestry Warden, the Kingpin, Bark of Doran); a combat that asks two questions keeps its
  events' triggers. With it: a trigger behind another's target ask is asked for its own (CR 603.3d; it was aimed by the engine), and the
  active player has priority after such a combat (CR 510.3). 5 (acting before the declaration) was done for pods and Commander here, and for
  duels on 2026-12-23 (`cr_508_1_509_1_a_duel_declares_before_anyone_acts`).
- ✅ **Bot, pods — a return takes the best graveyard card** (corpus finding 08 #1): the ask was labelled `Cost`, so Eternal Witness fetched the
  cheapest. `offboard_pick_value` says `Gain` in Commander games unless the slot exiles; `zone_picks::pick_from_graveyards` ranks. Duels unchanged.
- 💡 **`meta_sweep asked`:** the catalog at a table that is asked and answers as the engine would, against one that isn't. A minute or five; only rows whose
  *totals* differ (cards per zone, life, counters) or where an answer was refused are printed, some 130, nearly all a declined "may". It found:
  - **CR 601.2c** — a further target offered and then refused (V.A.T.S.'s equal toughness, Chaotic Transformation's types): `fits` filters the ask.
  - **CR 601.2c** — "up to" / "any number of target cards" in a graveyard: a prompting caster was refused with nothing there and couldn't name fewer
    than one (Brought Back, March from the Tomb; `offboard_slot0_optional`).
  - **CR 608.2c** — a mandatory pick asked as "up to": Hidetsugu and Kairi, Agonizing Memories, Doomsday, Memory Leak, Psychic Intrusion, an
    exiled-with return (`choose_exactly_cards`). **⚠ `choose_up_to_cards` is for text that says "may" or "up to".**
  - **CR 603.2c** — `DiscardedBatch` went out again at every question a resolution stopped for: Tinybones dealt 6, not 3.
- ✅ **Engine, CR 601.2 / 107.3 / 118.8 / 118.9d — a card cast from exile is cast like any other** (`meta_sweep zone`: 456 spells did something else when
  "you may cast that card" let them out; every impulse draw, Hostage Taker, Gonti). {X} was announced and not paid (284 cards), additional costs were
  skipped (Fling kept its creature), converge / adamant / "if {B} was spent" read nothing, a kicker couldn't be paid. The card hops through the hand
  pipeline now, as a commander does: `game/exile_cast.rs`, `HopFrom::Exile`; the permission says only what stands in for the mana cost, and X is 0
  when nothing does (CR 107.3b). What is left in the sweep (38) says "from your hand".
  Casts an effect makes (cascade, discover, Etali) and flashbacks owe their additional costs too (`game/additional_costs.rs`:
  `settle_additional_costs`, `printed_costs_payable`, `pay_cast_costs`, shared by every path); a flashback and a harmonize count colors and mana spent
  (`CastSpend`), a flashback its waterbend. **⚠ A new way to cast goes through the hop or calls those three; `finalize_cast` pays nothing.**
- ✅ **CR 903.8 / 118.8 — a commander cast from the command zone is the ordinary cast, on a hop** (`meta_sweep command`: 8 rows, now 5 whose text reads
  the zone). `cast_from_command_zone` was a third copy of the pipeline: Dargo and Torgaar never got to sacrifice, and colors spent weren't counted.
  Geode Golem's cast without paying keeps `cast_from_command_zone_as` and owes the printed costs. `InExile` / `InCommandZone` see a card mid-hop.
- ✅ **CR 115.3 — one instance of "target" names distinct objects wherever the effect holds it** (`meta_sweep person`: Soul Strings offered its second
  target the first): `distinct_target_range` looks behind `UnlessPlayerPays` and through a `Seq` beside `SlotGroups` (Loaming Shaman, Magma Opus, Suffer
  the Past, Thorin, Portal Manipulator, Spinning Wheel Kick), and a multi-mode cast checks each chosen mode (`spree_targets::distinct_slot_ranges`;
  Blessed Alliance untapped one creature twice). The sweep's other rows are picks: a seat that is asked pays with another creature.
- ✅ **CR 107.3a / 903.8 — a hand-paying seat names X for a commander**, asked net of the tax (it was cast for X = 0; Grenzo, Dungeon Warden).
- **OPEN:**
  - A hand-paying seat may be asked for a target of a spell that can't have all it needs (Entreat the Dead at X = 2 with one creature card), and the cast
    is refused after the answer. `meta_sweep free`: 621 rows, all counterspells with nothing to counter, X, converge, or "from your hand" by eye, not all read.
  - One pod in 2,800 hits the action cap with 69 triggers up: Animation Module under Cathars' Crusade and a Scute Swarm asks for {1} once per
    permanent, 3,800 times a game (`--pod-decks 860,4824,1670,1668 --first 25 --games 1 --seed 33247 --seats 4`).

**Gates:** full suite (client excluded) 32,309 / 0 / 16 strict on the closing engine (1,333 s beside a release build; precon long pole excluded).
Two-player goldens unchanged; the pod digests were re-blessed for declarations first. `--bench` 194,086, 0 stalls, `determinism ok`; pools fixed /
cube 499,324 / 751,646 unchanged, **`sos` 463,138 and `sealed` 1,066,464 now** (were 463,150 / 1,066,512). Instructions against the base: +0.35 %
`fixed`, +0.37 % `cube`, other sessions' merges included. Release-fast pods 33243-33250, 2-8 seats, plain / concede / 2 and 4 persons with fuzz, half
with `CRAB_POD_SALT=45`: 11,340 games, **0 panics**, one draw, one action cap (ENGINE_BACKLOG). Clippy (nightly, all targets, client included): two
stack-size estimates. 33253-33279 released.

## LANDED 2026-12-23 (Commander run, `modern_decks` two-hundredth, `01WRuXc3NF` routine) — 579 missing cards, 38 old approximations closed

Pod seeds 33200-33239; card files `decks::cmdr_dec23_a` / `_b` / `_c` (shared shorthand in `decks::cmdr_kit`, test scaffolding in `recent_b/cmdr_kit.rs`).

- ✅ **Engine, CR 509.1c — a block that answers no requirement gives way to one that would** (Commander games, `block_may_give_way`): a Rampant Elephant
  or Lure attacker's blockers may be declared against something else first and must still be found. The bot's block planner reads it.
- ✅ **Engine, CR 508.1c / 509.1b — creatures that attack or block only beside others** (`CantAttackUnlessOthersAttack`, `CantBlockUnlessOthersBlock`); pod
  attacks drop an unpartnered attacker (`drop_unpartnered`).
- ✅ **Engine, CR 404.3 — a graveyard's order counts** (`Predicate::CardsAboveSourceInGraveyard`: Nether Shadow, Krovikan Horror). `Effect::Clash` reports
  `KeywordAct::Clashed`. "You choose a card from their hand" with an X reads the paid X; protection "from that spell's colors" reads the stack.
- ✅ **Engine, CR 614.6 — Wheel of Sun and Moon** (`EnchantedPlayersGraveyardCardsGoToLibraryBottom`): a subset of `graveyard_exiled_for`, so every "it never
  died" reader covers it; only the two placement sites ask `graveyard_bottomed_for`.
- ✅ **Engine, CR 704.5j — a resolved "becomes legendary" meets the legend rule.** The sweep looked for a *static* supertype grant only, so two
  Vitu-Ghazis lived side by side. It asks `continuous_effects` too. Every format.
- ✅ **Engine — who forced the discard:** `GameEvent::OpponentCausedYouToDiscard` carries `by`. **⚠ "That player" in a trigger is `trigger_that_player`, not
  `event_actor`:** the event stays the discarder's, or Spiritual Focus stops hearing it.
- ✅ **Engine — small locks and permissions:** a card name nobody can play until your next turn (`NamePlayLockForAll`, checked in `play_locked_for_all`, lands
  too), a spell on the stack that taxes what targets it (`SpellsTargetingThisCostMore`), any-color mana for planeswalker spells, no turning face up on an opponent's
  turn (Karlov Watchdog), "creatures enchanted player controls enter tapped", "whose controller has N cards in their graveyard".
- ✅ **Cards — 38 old ones get the clause their doc comment said was dropped.** 💡 Census: grep the catalog's doc comments for *approximated / dropped / omitted /
  not modelled* and ask of each whether today's primitives close it; most did. The Genjus came back when only the Aura died (the wrong half of the trigger), and
  CARD_BACKLOG's note that the right one can't fire was stale. Tests that had set a counter by hand to match the approximation now make the event happen.
- 🔎 **`cr_608_2_a_look_that_shrinks_to_nothing_spends_its_pick`** had gone red under the hundred-ninety-ninth's CR 608.2h change (a departed player's life loss
  still counts), so its look no longer shrank; it now counts a board that leaves.
- **OPEN (census, not built):** Weftwalking's free first spell, Light Up the Night's flashback (remove X loyalty), Scab-Clan Giant's random target, Titania's Song's
  last turn, North Star's one spell, Altar of the Lost's flashback-only mana, Close Encounter's chosen creature, Wickerwing Effigy's Bird, Lost in Thought's buy-off,
  Binding Negotiation's exile half; the revealing player's choice in `DiscardChosenFromRevealed` (hand order stands in). Cards: the five Shards Heralds (three disjoint
  sacrifices), Winter's Chill, Talruum Piper, and about 170 Commander-legal cards left, nearly all needing their own primitive.
- ✅ **Prompts and bots:** the refused-declaration repair and the later-slot prompt were written here too, and dropped for the hundred-ninety-ninth's (`declaration_repair.rs`,
  `9ed4a13`), which landed first. 💡 Two sessions read the same `REJECT` lines on the same day: claim a finding, not only the seeds.

**Gates:** full suite (client excluded) 32,287 / 0 / 16 strict on `a5918c5` merged with `086320d` (1,088 s beside a release build; precon long pole excluded); after the last merge, 382 of
the suites it touches. Clippy (nightly, client excluded): the two stack-size estimates only. `--bench` 194,086, `determinism ok`, 0 stalls throughout. On this run's own engine the pools read
fixed / cube / sos / sealed 499,324 / 751,508 / 463,388 / 1,065,888, the hundred-ninety-ninth's numbers exactly, so nothing here moves a two-player game. **On the merged tip they read 499,324 / 751,646 /
463,150 / 1,065,920:** the change came in with the other sessions' engine commits, most likely `b6cc129`'s five every-format rulings (not bisected). Instructions against `b21e2f9` (callgrind, 6 games): fixed +0.26 %, cube
+0.23 %. Pods with `CRAB_POD_SALT=45`, 2-8 seats, plain / concede / 2 and 4 persons with fuzz: 33200-33233, 12,320 games, all decided, **0 panics**; the last 1,960, on the merged tip, with no `REJECT` line.
33234-33239 released.

## LANDED 2026-12-22 (Commander run, `modern_decks` hundred-ninety-eighth, `01WRuXc5Ho` routine) — the 197th's OPEN row, picks for persons, 327 cards

Claimed: pod seeds 33120-33159; card files `decks::cmdr_dec22_zc` .. `_zg`; EDHREC ranks 24,599-30,700 (the plain missing cards).

- ✅ **Engine, CR 614 / 603.10a — two permanents that replace deaths, dying together, replace each other's.** The group was already moved with its
  governors last (`death_governors_last`), so the last one had nobody left to replace it: of two opposing Kalitases under a Wrath one died. The
  replacers of a group are remembered as they were (`ResolutionScratch::co_dying_replacers`, written only for two or more) and every redirect walk
  reads them through `death_replacers(dying)`. **⚠ A caller of `death_governors_last` owes `close_death_group()` after its loop.** Every format.
- ✅ **Engine, CR 614.12 — tokens created together don't see each other as they enter** (Commander games): five Rite of Replication copies of a Master
  Biomancer each got the earlier copies' counters. `mint_token_with_counters` lifts the batch's earlier tokens (`set_aside_co_arrivals`) when the
  token or its batch could read them (`mint_reads_co_arrivals`), so a hundred Treasures cost nothing.
- ✅ **Engine, CR 702.172a / 118.8d — a Spree or Tiered spell cast by an effect takes its modes and pays for each** (`cast_aim.rs`, `mode_costs`); it
  resolved with no mode. One the caster can't pay a mode of isn't cast. A modal spell cast off Bolas's Citadel names its modes too.
- ✅ **Engine, CR 608.2d — eight picks the engine made in silence are a person's:** Kathril's counters, Selective Adaptation, Aven Courier, Contractual
  Safeguard, Grime Gorger, Gift of Perfection, Grim Reminder, Signal the Clans; also Xenosquirrels' shift, Bamboozling Beeble's ignored roll and the
  counter a Falco Spara cast removes. `audit_silent_pick.py --open` lists nothing open.
- ✅ **Engine, CR 603.10a / 614 — a group that dies as one event moves as one.** Some thirty resolvers and costs (Balance, Cataclysm, "each player
  sacrifices N", keep-one sweeps, X-sacrifice costs, exploit-style costs) moved their dead one by one in board order, so a Kalitas, Teysa or Mikaeus that went
  first missed the rest. They go through `destroy_together` / `sacrifice_together` (seat per victim) / `sacrifice_group` (costs and rules). **New gate
  `scripts/audit_death_loops.py`:** a `for` loop that moves its own victim is a red row unless reviewed (three are).
- ✅ **Engine, CR 701.40a — a manifested card is the one "put counters on it" means:** `Effect::Manifest` never bound `Selector::LastMoved`, so Wildcall
  and Formless Nurturing shipped counting nothing; `Effect::ReturnSelf` neither, so Retched Wretch came back with its abilities. 💡 Census: list the effects a
  factory names before its `Selector::LastMoved` and ask which arms never write `last_moved_cards`; the rest (32 variants) bind.
- ✅ **Engine, CR 608.2d / 615.1 / 614.9 / 706.6 / 702.24a — five more questions for a person:** whose damage a Battletide Alchemist prevents, an opponent's
  too (`scale_damage_asking`: the answer is put before the `&self` scaling and read back by it), each damage event a Blood of the Martyr may take, what a
  Squirrel-Whacker's d6 is exchanged with, a creature for each of Sheltering Ancient's counters, and an unbounded number for Volcano Hellion
  (`PlayerChoosesNumber { uncapped }`). **Blood of the Martyr had a once-per-creature limit its Oracle text never had**; a headless martyr now stops before it
  would die of it. ⚠ A test seat under a `ScriptedDecider` is not a person: `person_*` reads the script; use `AutoDecider` with `manual_mana`.
- ✅ **Cards fixed:** Rebound and Reflecting Mirror could aim a spell at anything (`Effect::ChangeSpellTargetAmong { among }`, which also is Meddle's);
  Locthwain Paladin's adamant counter never came (**an "enters with" reads `SourceCastWithColorSpent`; `ManaSpentOfColorAtLeast` is a resolution's**).
- ✅ **Cards:** 327. `_zc`: Terrifying Presence, Grisly Sigil, Sundering Stroke, Sigardian Paladin, Faith's Shield. `_zd` / `_ze` / `_zf`: EDHREC ranks
  24,599-30,700 with a text under ~200 characters. `_zg` (17): symmetrical sweeps and a few plainer cards. New atoms: `R::SharesNoCreatureTypeWithTargetSlot` (**never negate a slot atom: with no slots bound
  it says yes, so the `Not` says no**), `R::DealtNoncombatDamageThisTurn`, `R::IsObject`, `Predicate::PlusOneCounterPutOnCreatureThisTurn`.
- 💡 **Method for a card batch:** Scryfall's bulk minus the catalog's string literals is the missing list; cost, type line and P/T are generated from it and only
  the behaviour is written, after `scripts/nearest_factory.py` over the whole list. The first compile was clean each time.
- **OPEN:** Winter's Chill's this-combat scope; Talruum Piper's fliers-only lure (a filtered `AllMustBlock`). About 890 Commander-legal cards are still missing: what is left of
  the shorter texts needs a new shape each (Raging River, Descent into Madness, Rite of Ruin, Call to the Void, Siren's Call, Camouflage).
- **Not shown red first:** the Kalitas group tests (All Is Dust, Barter in Blood), the co-dying pair, created-together and Spree tests were written after their fixes.

## LANDED 2026-12-22 (Commander run, `modern_decks` hundred-ninety-seventh, `01WRuXc2ga` routine) — a person's choices during any action, copy keywords on the stack, 17 cards

Claimed: pod seeds 33080-33119; card file `decks::cmdr_dec22_zb`.

- ✅ **Engine, CR 608.2d — every action at a table with a person can stop to ask** (`game/rehearsal.rs`, one mechanism with the hundred-ninety-sixth's).
  It covered a resolution; it is now the whole action, so a question also comes up where no effect is under way: dredge (CR 702.52a) and the other
  "you may … instead" of a draw, Library of Leng, Island Sanctuary, Zur's Weirding, what a Winter Orb or "you may choose not to untap" leaves tapped
  (CR 502.3), Strict Proctor's tax, assist, enlist, which creatures are tapped or sacrificed for a cost, the opponent named for a Gift or a Siege's protector.
  The state is cloned before the action and put back when a question has no answer (`rng` with it), not run on a clone. Only a person pays for it.
  Siblings of `decide_for`: `person_picks` / `person_says` / `person_picks_option` / `person_picks_amount`, `None` for a seat nobody asks.
- ✅ **Engine, CR 608.2d — picks the engine made in silence.** Some 40 arms ranked their candidates and took the best without reading any decider:
  Fact or Fiction split and chose its own piles; Balance, Oath's catch-up, time travel, energy payments, "remove up to N counters", Guild Feud. A person
  makes them now; a bot keeps the ranking. **New gate `scripts/audit_silent_pick.py`** (`--open` lists eleven one-card rows left).
- ✅ **Engine, CR 702.40a / 702.56a / 702.69a / 702.78a / 702.153a — storm, replicate, gravestorm, conspire and casualty are triggers** in Commander
  games (`game/cast_copies.rs`, `KeywordTick::CastCopies`): they can be countered or responded to, and they still copy a spell countered in response
  (CR 608.2h). A duel copies with the cast until the nets retrain.
- ✅ **Cards:** 17 (`_zb`): the damage shields that watch creatures (`Effect::PreventAllDamageByCreaturesThisTurn`), Risen Executioner
  (`StaticEffect::CastSelfFromGraveyardForMore`), Burn at the Stake (`AdditionalCastCost::TapAnyNumber`), Vexing Sphinx (`CumulativeUpkeepCost::Discard`).
  "Targets you" is not "you or a permanent you control": Shell of the Last Kappa, Reflecting Mirror; Hydromorph Guardian / Gull watch creatures.
- ✅ **`CRAB_POD_PERSON=<n>`** (`pod/person.rs`): a pod whose first `n` seats are asked what a person is asked; pair it with `CRAB_POD_FUZZ`, and read
  `CRAB_POD_TRACE=0`'s `REJECT` lines: a refused answer is a bug in the prompt or in the harness. No bot reaches any of this. It found:
  - **CR 601.2 / 602.2 — a cost's second question forgot the first answer** (`game/replay.rs`): floating mana and a sacrifice were asked in turns forever.
    The answers now ride with the question. A cast that pays more around its inner cast (replicate, squad, multikicker, casualty, conspire, bargain,
    splice, spree, …) was charged for the extras when it stopped to ask, then came back plain; it is undone and replayed whole.
  - **CR 702.33c** — the lands tapped for a multikicker used up the answer about floating mana.
  - A cost refused permanents its own prompt listed: Viscera Seer itself (CR 602.2b), anything for "exile a creature you control" (Fear of Abduction).
- 🔎 **OPEN:** Terrifying Presence ("other than target creature" on the dealer side); Reflecting Mirror's new target must be a player; Grisly Sigil,
  Sundering Stroke, Sigardian Paladin, Faith's Shield; Xenosquirrels' die shift isn't asked. Of two death-replacers destroyed together only the first is replaced. All unclaimed.

## LANDED 2026-12-22 (Commander run, `modern_decks` hundred-ninety-sixth, `01WRuXc6Pm` routine) — who chooses: free casts, resolution-time picks, 34 cards

Claimed: pod seeds 33040-33079; card file `decks::cmdr_dec22_za`.

- ✅ **Engine, CR 601.2b-c — a spell cast by an effect names every mode and every target** (`game/effects/cast_aim.rs`). Each "cast it
  without paying" (cascade, discover, madness, hideaway, a Siege's back face, ~110 cards) passed slot 0's target and no mode, for a headless
  seat and a pod's bot too: a cascaded Rabid Bite had no second target, a Cryptic Command ran its first mode alone (a counter with nothing
  to counter). `auto_cast_aim` fills the modes that have a target, better ones first, then each slot; `ask_cast_aim` puts them to a prompting
  seat. A cast that pays for {X} (`pay_own_cost`) chooses X (CR 107.3a). A modal spell with no mode it can take isn't cast.
  `cast_card_for_free` completes a slot-0-only call in a Commander game; `cast_card_aimed` takes a whole aim. The pools and a duel's
  bots keep the old cast until the nets retrain. Closes the hundred-ninety-fourth's OPEN row bar Knowledge Pool, Amped Raptor and chaos wheels.
- ✅ **Engine, CR 503.1a / 603.4 — All Hallow's Eve, Ertai's Meddling and Uvilda tick as triggers from exile**, in every format
  (`game/exiled_ticks.rs`, `KeywordTick::ExiledCounter`; no frozen pool holds them). The Meddling keeps the stack item: the last counter puts the
  original spell back, uncast, with its targets, modes and X, and "can't be countered" doesn't stop the exile. Uvilda's cast is offered once, as
  the last counter leaves.
- ✅ **Engine, CR 608.2d — a resolution-time choice is put to the player who makes it** (`game/effects/choices.rs`). Some 45 arms read
  `self.decider` first, so a person got the engine's default and a pod's bot never applied its policy. `poses_choices` (a person or a pod's
  bot): manifest dread (28 cards), "mill, then take one / up to N" (47), cipher (36), endure (10), a countered spell's owner, "each opponent
  exiles …" (each picks their own, all before any moves: CR 101.4), a named card, Head Games, Deliver Unto Evil, Moonlight Bargain, Mohiam.
  `poses_to_person` (the engine's default beats a bot's generic answer): the Chain cycle's copies, "tap up to N", a damage source (CR 609.7a: the
  Circles), and **every colour** (`pose_color`): "protection from the color of your choice" (Mother of Runes) never asked.
- ✅ **Engine, CR 106.7 / 605 — the colour of the mana is the tapper's.** Only Command Tower's and "any one color" payloads asked; Exotic Orchard,
  Fellwar Stone, Reflecting Pool and "any combination of colors" took the hand's best. `add_mana_asking` runs the effect on the answers so far and, at
  a pip with none, undoes it and asks. Auto-tap answers through its own decider and never gets there.
- ✅ **Engine, CR 608.2d / 614.12a — a question that can't park is found on a copy first** (`game/rehearsal.rs`): with a person at the table, each
  resolution (and each resumption of one) runs on a clone; the first question the clone can't answer is posed while nothing has happened
  (`ResumeContext::Rehearsed`), and the real one follows on the answers — `rng` travels with the clone, so both see the same cards and dice.
  Covers a cast or reanimated permanent's as-enters choices, new targets for a copied or moved spell (Twincast, storm), the free casts from
  cards just exiled (Etali, Amped Raptor, Knowledge Pool, Invasion of Alara: taken or left, moded and aimed), Thieves' Auction, which partner,
  a Siege's protector, two-colour text changes, a type per player. `decide_for(seat, …)` / `decide_or_policy` / `aim_free_cast` / `name_seat` /
  `color_by` are the calls. Bots never clone here. ⚠ Not before a logged ask in the same arm: the parked arm re-runs and asks twice.
  **New gate `scripts/audit_unposed_choice.py`** (that order too; `--open` lists what is left: 33 arms before the rehearsal, 8 after, of which
  one is a real gap). It reads `.decide(` and the `chosen_*color*` helpers — a helper that hides a decider read behind another name is its
  blind spot, which is how the colours were missed the first time.
- ✅ **Bot, Commander: "tap up to N" picks the strongest opposing creatures** — `AutoDecider`'s empty answer tapped nothing.
- ✅ **Cards:** 34, EDHREC ranks 9,800-26,900 (`_za`). `NameCardThenExileFromZones { filter, per_hand_card }`, `LifeBidding { opens_at_zero }`.
  💡 **`scripts/nearest_factory.py NAME …`** prints, for each oracle line, the shipped card that reads most like it and its factory; the batch
  compiled first time and its four test failures were all in the tests.
- 🔎 **OPEN:** an opponent named for a cost or a state-based action (Gift, a battle's new protector), or before an unlogged ask (Murmurs
  from Beyond, Development, `SearchSplitOpponentChooses`): `choose_opponent_at_once` takes the engine's. (Closed since: a Spree spell cast free,
  `free_cast_asks`; tokens created together.) Of two
  death-replacers destroyed together only the first is replaced. Claimed and not written: Eerie Interference, Terrifying Presence, Forfend,
  Chameleon Blur (a filter-to-filter damage shield), Risen Executioner (a graveyard-cast surcharge), Burn at the Stake (tap any number as
  a cost), and the rest of the claim's names — all free again.

## LANDED 2026-12-22 (Commander run, `modern_decks` hundred-ninety-fifth, `01WRuXc4Kx` routine) — permanents that enter or die together, 60 cards

Claimed: pod seeds 33000-33039; card file `decks::cmdr_dec22_ya`.

The engine moves the cards of one event one at a time; what is read in between must not depend on the order.

- ✅ **CR 603.6a / 603.4 / 603.2d — an arrival's own enters trigger is judged once its event is complete** (Commander games;
  `game/arrival_triggers.rs::judge_arrivals`). Two Ghitu Journeymages returned by a Living Death each saw no other Wizard or
  only the second did; a Yarok or Mother of Machines entering alongside counted or not by board order. The event is the
  innermost effect that moved the cards; `ForEach { Move }` / `ApplyToTargets { Move }` are one (`open_entry_group`).
  Closes the hundred-ninetieth's OPEN row.
- ✅ **CR 614.12 / 614.13a — entry replacements don't see simultaneous arrivals** (Commander games;
  `set_aside_co_arrivals`, around `place_card_in_dest`): a Clone in Living Death copied an earlier arrival, a devourer ate
  one, a Squad Captain counted it, an Imposing Sovereign tapped it.
- ✅ **CR 700.4 / 702.12b — destroying a group is one event** (`effects/shed_counters.rs::ready_simultaneous_destroy` /
  `destroy_together`, ten arms): indestructible is read before anything leaves (Timber Protector under a Wrath).
- ✅ **CR 614 / 603.10a — what governs a death counts for those it dies with**: it leaves last (`death_governors_last`;
  destroy, state-based sweep, Living Death, edicts) — a replacement (Kalitas), a doubler or suppressor (Teysa Karlov,
  Hushbringer), a granter of undying, persist or a trigger (Mikaeus), an attachment (Skullclamp, Kaya's Ghostform) — and
  dispatch reads a dead doubler or suppressor off its snapshot (`simultaneous_deaths.rs::repeat_for_dead_doublers`,
  `last_step_hushed`). Rulings: Kalitas 2016-01-22, Mikaeus 2018-12-07, Teysa 2019-01-25, Hushbringer 2019-10-04. A wiped
  Teysa — a commander — doubled nothing. `death_trigger_extra_fires` also read a stripped doubler's printed list (CR 113.10b).
- Tests: `core_rules::cr_recent149` (`cr_603_4_simultaneous_*`, `cr_603_2d_a_doubler_or_norn_*`, `cr_614_12_*`,
  `cr_702_12b_*`, `cr_614_kalitas_*`, `cr_603_10a_a_doubler_or_hushbringer_*`, `cr_603_10a_a_granted_dies_ability_*`,
  `cr_603_10a_listeners_swept_*`). The seven up to `a_doubler_or_hushbringer` were run on the old engine and fail
  there; `a_granted_dies_ability` failed until undying's granters were ordered last; `listeners_swept` was never seen red.
- ✅ **Cards — "Sacrifice a creature:" may take the source** (`sac_other_may_be_source`): Tymaret, Toxrill (a Slug), Rune-Brand
  Juggler, Phyrexian Ghoul and Atogatog refused to pay with themselves. New gate: `scripts/audit_sac_source.py`.
- ✅ **Cards:** 60, EDHREC ranks 25,600-27,900 (`_ya`), generated from the bulk: cost, type line and P/T are Scryfall's, only
  the behaviour is written by hand. ⚠ **280 were written; the hundred-ninety-fourth landed 220 of them first**, past the
  claimed band. The waste bought one thing: its cards passed this run's independent tests (594 of 595; the miss was a test
  poking a field). A claim only works if it is fetched before a batch is chosen, not only before the push.
- 🔎 ✅ Tokens minted together don't see each other's entry replacements now (`cr_recent149`). **OPEN:** two death-replacers destroyed
  together: only the first is replaced by the other.

⚠ From the hundred-ninety-fourth: its `_u` .. `_x` (now pushed) already hold most missing cards of ranks 9,800-27,690 and `_y` / `_z` the plain ones to 32,676. Re-run the missing list after this fetch; the next free file band is `_za`.

## LANDED 2026-12-22 (Commander run, `modern_decks` hundred-ninety-fourth, `01WRuXc2pK` routine) — keyword triggers that skipped the stack, 896 cards

Claimed: pod seeds 32960-32999; card files `decks::cmdr_dec22_u` .. `_z`.

- ✅ **Engine, CR 503.1 / 702.24a / 702.30a / 702.32a / 702.63a / 702.176a / 720.3a / 702.50a / 729.1 — ten "at the beginning of …" keyword
  halves were turn-based actions.** The upkeep step has none: cumulative upkeep, echo, fading and vanishing ticked before anyone
  had priority, so nothing could answer or counter them; so did impending and a Case's "to solve" in the end step and rad
  counters in the main phase, and epic's copy. A Commander game now pushes one trigger each (`Effect::KeywordTick`, `game/keyword_ticks.rs`),
  bound to the object (CR 400.7) and sacrificing only what its controller still controls (CR 701.21a). A duel keeps the in-place
  sweeps (`process_*`) until the nets retrain.
- ✅ **Engine, CR 702.24a — "you may pay".** A prompting player was charged every cumulative upkeep that isn't mana or life with no
  way to decline, and the engine picked what they sacrificed, which lands they took and which creature got the counters; the
  "doesn't pay" trigger (Thought Lash, Heart of Bogardan) never fired for them. Under Solemnity they owed one payment with no counter.
- ✅ **Engine, CR 702.35a — madness's cast is a triggered ability** (`Effect::MadnessCast`, `game/madness.rs`). It was offered inside the
  discard, mid-resolution, to the decider only: a prompting seat was never asked and never named the spell's target.
- ✅ **Engine, CR 701.54a** — a prompting player names their own Ring-bearer.
- ✅ **Engine, CR 310.12b / 704.5v — a defeated Siege's back face is cast.** A permanent back face flickered in as a state-based action:
  no trigger, no cast, nothing to counter. Same trigger family; one whose trigger was countered goes to the graveyard.
- ✅ **Engine, CR 601.2c / 608.2d — a spell cast as an effect resolves is its caster's.** `cast_immediate` (every "you may cast it without
  paying", ~110 cards) took each offer and aimed it for a prompting seat, on a comment that a parked cast loses the loop around it;
  `ForEach` has spliced its remainder for months. Now they accept or decline each spell and name slot 0's target, in any zone the spell
  reaches (graveyard and stack targets too); "any number, in any order" is their order (`cast_any_order_asking`). An arm with work left
  after the cast queues it: `cast_picked_free` for a card already picked, `settle_after_park` / `Effect::SettleUncast` for "the rest"
  (`game/effects/immediate_cast.rs`; tests `core_rules/free_cast_asks.rs`).
- ✅ **Cards:** 896 (`_y` / `_z`'s 499 are generated from oracle templates and read against their text, tests table-driven).
  `GraveyardCastBySacrificingOncePerTurn { exile_after }`; `CounterType::Flame`.
- ✅ **Card, CR 601.2c — Midnight Ritual** exiled nothing: `Selector::AllTargets` resolves battlefield objects only, and its targets are in a
  graveyard. The other twelve users aim at permanents.
- 🔎 **Read clean:** a 30-card random sample of seated cards against their oracle (0 defects) — sampling is no longer a lead.
  💡 **Method that paid instead:** grep the engine for its own "turn-based action", "synchronous" and "follow-up" comments and read
  the CR rule each one names.
- 🔎 **OPEN:** still in place, each a printed trigger: All Hallow's Eve's fuse
  (`process_exile_countdowns`), Ertai's Meddling (`process_delayed_spells`), Uvilda's hone counters (`process_hone`). A prompting seat's
  resolution-time cast still auto-picks: slots past the first, modes and X; everything in Knowledge Pool, Amped Raptor's energy cast,
  Finale of Promise, a chaos wheel's each-player cast, and `loyalty_copy`'s wipe (`run_cast_unasked`).

## LANDED 2026-12-22 (Commander run, `modern_decks` hundred-ninety-third, `01WRuXc4og` routine) — 232 cards, a per-blocker trigger class

Claimed: pod seeds 32920-32959; card files `decks::cmdr_dec22_p` .. `_t` (`_s`, `_t` unused).

- ✅ **CR 509.3d — "whenever this becomes blocked by a creature" fired once a combat.** `BecomesBlocked` is deduped per attacker
  (509.3c), which an effect over `BlockingCreatures` hides and a scalar doesn't: Infiltration Lens, Rabid Wolverines, Pygmy
  Troll, Cave Tiger, Viashino Weaponsmith, Retaliation, Tel-Jilad Wolf, Giant Shark. `shortcut::blocked_by_each`;
  `cr_509_3d_becomes_blocked_by_a_creature_fires_per_blocker`. Census of all 60 cards with the wording: the rest act on the set.
- ✅ **CR 101.2 — a name lock on an "until this leaves" exile.** `spell_name_locked` read `exiled_with` only; Ixalan's Binding links
  by `exiled_by`.
- ✅ **Two-player assumption:** Cruel Grimnarch's "for each opponent who can't" asked the table's largest hand. Census of every
  `If` whose condition and body both say `EachOpponent`: the other two are right.
- ✅ **Rows closed:** Back for Seconds targets (CR 601.2c); Open the Omenpaths' mana pays for enchantments
  (`SpendRestriction::CreatureOrEnchantment`); Explore the Vastlands takes one land and one instant or sorcery.
- ✅ **CR 603.4 — 51 "when this enters, if it was kicked / if you cast it" triggers** fired and only then found the "if" false: an
  unkicked Torch Slinger asked for a target and gave Strict Proctor a trigger to tax. Wrapped in `shortcut::intervening_if`;
  `cr_603_4_an_unmet_if_puts_no_enters_trigger_on_the_stack`.
- ✅ **Bot, CR 104.4a — a life bid priced as upside.** Menacing Ogre (4s 32927 g891, salt 45; 2s 32933 g3645, salt 60): each seat
  bid the maximum and the table died together. The controller's bid is `AmountKind::Life`, the others' `Cost { free: 0 }`; Mages'
  Contest's raise is `Life` (a bot bid its whole total).
- ✅ **Cards:** 232. `Predicate::SurveiledThisTurn`.
- 🔎 **OPEN:** Open the Omenpaths' second color may repeat the first. Skipped, each with its blocker: Vexing Sphinx (cumulative
  upkeep—discard), Sigardian Paladin ("put a +1/+1 counter on *a* creature this turn", any controller's), Herald of Anafenza (no
  `ActivationTrait::Outlast`), Swooping Pteranodon (a delayed trigger that targets a land), Terrifying Presence (a by-object
  fog), Dream Thief ("another blue spell"), Skin Invasion (an Aura returning as a transformed creature), Makeshift Mannequin.
  `audit_intervening_if.py`'s 25 rows left: 7 frozen (Citanul Woodreaders, Goblin Bushwhacker, Gatekeeper of Malakir, Kor
  Sanctifiers, Tourach, Robber of the Rich, Faerie Miscreant), eight dies triggers that read last-known counters or power in
  the body, and "whenever a player casts" ones (Boromir, Vexing Bauble, Tokka & Rahzar, Adrenaline Jockey, Sage of the Skies).

## LANDED 2026-12-22 (Commander run, `modern_decks` hundred-ninety-second, `01WRuXc5W7` routine) — the audits' blind spots, twelve cast paths with no target filter, Control Magic as a static

Claimed: pod seeds 32880-32919.

- ✅ **Tool — the source audits judged cards by the wrong name.** Nine `audit_*.py` readers took the first `name: "…"` in a
  factory: a token's, a back face's, or (for a card built through `..legend("Name", …)`) nothing at all, so three of them
  never saw most Commander cards; ten more read `oracle_text` only, which 2,700 multi-face cards don't have. Shared
  reader: `scripts/printed_name.py` (`match`, `oracle`). ⚠ A new source audit uses it. Also: `audit_stash_in_loop` read 6
  engine files and `audit_loop_splice` 8 of ~250 (both read the tree now), and eleven ratchets had no `--gate`, so
  `audit_gates.py` never ran them and they had rotted; they are gated now.
- ✅ **Engine, CR 601.2c — `game/cast_target_fit.rs`.** Flashback, foretold, plotted, retrace, escape, harmonize, a split
  card's right half, aftermath, the command zone and may-play casts checked shroud / hexproof / protection but never the
  spell's own target filter. One gate in `perform_action_inner`, before anything is paid.
- ✅ **Engine, CR 613.1b — `StaticEffect::ControlEnchanted` (`game/enchanted_control.rs`).** 33 Auras' "You control
  enchanted creature" was an enters trigger: respondable, deaf to the Aura moving or changing hands. Synced with the
  control stack at each SBA check (`TempControl::by_static`), in attachment-timestamp order. Brooding Saurian's
  "gains control of what they own" now layers over the stack instead of erasing it. Bot: Grafted Identity's +1/+1 no
  longer reads as a boon for the bot's own creature.
- ✅ **Engine, CR 613.7** — an ability granted by the Aura that strips its host survives (`granted_by_its_stripper`;
  Heliod's Punishment, whose task counters come off by "{T}" now, not on upkeep). **CR 608.2d** — Fumble asked after its
  bounce, so a prompting caster's re-run found no target and left the stolen gear unattached; Shivan Wumpus went to the
  library before the sacrifice was answered. Eleven single-seat asks joined `Effect::with_asked_seat`; ⚠ an arm that asks two seats must not (gated in `audit_seat_from_selector.py`).
- ✅ **Engine, CR 400.7 / 704.5m-n** — a creature blinked within one resolution (Cloudshift, Ghostly Flicker) kept its Pacifism,
  Control Magic and Equipment: it re-enters under its old `CardId`. `shed_stale_attachments` (`game/unattach.rs`) runs as a
  card enters through `move_card_to`.
- ✅ **Cards (each found by a widened audit):** a printed "target opponent" that let you aim at yourself (Phelddagrif ×3, Ox
  Drover, Haunt the Network, Waking the Trolls); Vohar recast for free; "when you do" payoffs resolved inline (Fireblade
  Artist, The Motherlode, Filigree Racer, Passenger Ferry, Ajani, Nacatl Avenger; CR 603.12); "player or planeswalker"
  that refused a walker (Blightning, Lunge, Witch Hunter, Energy Bolt, Deathforge Shaman, Naar Isle); Reverent Silence /
  Skyshroud Cutter paid one opponent of "each other player"; Enslaved Horror reanimated for its controller; Never //
  Return exiled permanents; Invasion of Tarkir's Dragons; Mist Dancer's encore; Phantom Wings / Briar Shield's sacrifice
  is a cost; Watery Grasp tapped its host; Walking Dream summed the table; "target" cards picked on resolution (Extus,
  Toph, Dawn of the Dead, Restless / Nostalgic Dreams, Rats' Feast, Return to the Ranks; CR 601.2c); state triggers that
  waited for a step (City in a Bottle, Jihad — which also read every opponent —, Goblins of the Flarg; CR 603.8); 30
  board-state intervening ifs (CR 603.4).
- 🔎 **OPEN:** frozen pools — Frilled Deathspitter (planeswalker target), Goblin Chainwhirler (each planeswalker), Concealing
  Curtains ("you may … if you do", draws regardless), Divergent Equation (X targets), Faerie Miscreant (CR 603.4). Not
  frozen: ~~Open the Omenpaths' creature-only mana, Explore the Vastlands, Back for Seconds~~ (hundred-ninety-third), the ~75 fire-time rows
  of `audit_intervening_if.py` (kicked / cast / mana spent).

## LANDED 2026-12-22 (Commander run, `modern_decks` hundred-ninety-first, `01WRuXc3nV` routine) — 354 cards, a persist return that never "entered"

Claimed: pod seeds 32860-32879.

- ✅ **Engine, CR 603.6a / 702.79a / 702.93a — a persist or undying return wasn't an entry.** `persist_undying_return_now`
  pushed the card onto the battlefield and emitted `PermanentEntered`, but a permanent's own enters trigger is queued by
  `fire_self_etb_triggers`, which only `move_card_to`, a cast and a mint call: Kitchen Finks gained nothing on its return,
  Murderous Redcap never shot again, Geralf's Messenger came back untapped, and "enters from a graveyard" was never true
  of one. Every other `battlefield.push` in the engine fires it (census of all twelve). Commander games only until the
  next net retrain.
- ✅ **CR 614.10** — `step_skipped_for` matched `SkipStep` bare, so a gated one (Gibbering Descent's hellbent) never skipped.
- ✅ **CR 110.2a / 601.2c** — `ReturnSelfTransformedAttachedTo` entered under the owner, and its host was in one target
  walker of four, so a targeted host auto-picked a player. It sits beside `ReturnSelfAttachedTo` in all of them now.
- ✅ **CR 614 / 601.2g** — `auto_tap_for_cost_inner` read printed colors under Contamination / Deep Water; {1}{B}{B} off
  three Islands was refused. `auto_tap_replaced_lands` runs first. 💡 Open: the bot's color gate (`available_mana`) still
  reads the printed colors, so it doesn't *propose* that cast.
- ✅ **CR 118.9** — `AlternativeCost::{exile_from_graveyard_filter, exile_from_graveyard_top}`: Spinning Darkness asked for
  a hand card that was in a graveyard. The bot offers both users.
- ✅ **CR 608.2d — five effects ran on past a suspended ask.** `ask_seat_*` / `choose_up_to_cards` answer `None` for a
  seat that prompts (every pod bot), and the arm must return and be re-run; Goblin Game (an endless loop: 20 of 22
  undecided salted games), Phyrexian Dreadnought (8 seats), Alaundo (a seated commander), Tainted Specter and Crashing
  Boars treated it as "chose nothing". `scripts/audit_swallowed_suspend.py --gate` holds the class at 0;
  `cr_608_2d_an_effect_waits_for_a_prompting_seat` plays it.
- ✅ **CR 107.3 — Bargaining Table priced off the first opponent's hand.** `Value::SmallestHandSizeAmong`; the
  singular-fan-out audit read only `Effect` arms, and now reads the 139 `Value` / `Predicate` arms too (0 left).
- ✅ **CR 603.10a / 704.5m — an Aura's lent "whenever this is dealt damage" was lost on lethal damage.** The dispatcher's
  look-back found the attachment only on the battlefield; an Aura is in the graveyard by then (Druid's Call, Binding
  Agony, Pain for All, Spiteful Shadows). `cr_603_10a_an_auras_lent_damage_trigger_survives_lethal_damage`.
- 🔧 **Tool: `CRAB_POD_SALT=<n>`** swaps n cards of every pod deck for unseated catalog cards of its identity (~10,400 of
  33,700 factories are in no deck, so no pod had ever played them); `CRAB_POD_SALT_LOG=1` prints who got what. The 608.2d and
  107.3 finds came from it, the second only under debug assertions.
- ✅ **Primitives:** `Effect::ExileUncastNontokenCreaturesThisTurn`; `StaticEffect::{PlayersCantSearchLibraries,
  YourInstantSorceryDamageBonus, OpponentsNamedSpellTax, SelfCostIncreasedIf, SetBasePowerForMatching}`;
  `CumulativeUpkeepCost::ManaAndLife`; `DynamicPt::ExiledWithSourceTotalPowerFixedToughness`;
  `Value::PermanentsPutIntoGraveyardThisTurn`.
- 🔎 **Skipped, each with its blocker** (best-ranked first): Eerie Interference and Judgment of Alexander (a this-turn
  shield over you *and* yours by source kind), Terrifying Presence (a by-object fog), Faith's Shield (one chosen color for a
  player and many permanents), Swooping Pteranodon, Apple of Eden, Illicit Auction (bidding), Burn at the Stake (tap any
  number as a cost), Radiant Grace and Curse of Leeches (a transforming Aura on a player), Hidetsugu Consumes All (damage
  by one source to one player this turn), Risen Executioner and Demilich (a counted graveyard surcharge), Wheel of Sun and
  Moon, Wiretapping, Drain Power, Foraging Wickermaw, Psychotic Episode, Celestial Dawn, Maestros Ascendancy (the exile
  rider), Ascent of the Worthy, Diminishing Returns ("up to seven"), Paleontologist's Pick-Axe, Cherished Hatchling,
  Discover the Impossible, Torment of Venom, Word of Command, Bounty of the Hunt, Rogues' Gallery (five color slots that
  can't be filled sparsely), Divine Deflection, Makeshift Mannequin, Meandering Towershell, League Guildmage, Lithoform
  Blight, Hibernation's End, Raging River, Séance, Call to the Void, Lich, Psychic Rebuttal, Vexing Sphinx, Captured by the
  Consulate, Brain Gorgers, Wake to Slaughter, Piracy, Lost in the Woods.

## LANDED 2026-12-22 (Commander run, `modern_decks` hundred-ninetieth, `01WRuXc4mT` routine) — an arrival's enters trigger waits for the sweep

Claimed: pod seeds 32840-32859.

- ✅ **Engine, CR 603.3 / 704.3** — `game/arrival_triggers.rs` holds a mid-resolution arrival's own enters triggers (the
  cast path's too) for the sweep in `check_state_based_actions_into` / `resolve_top_of_stack`; mode, targets and APNAP
  order are settled there. CR 725.1a drops them when the turn or combat ends. A Probing Telepathy copier keeps the
  direct push. Duels keep the at-entry push (nets, golden traces).
- ✅ **Engine, Strict Proctor** — one {2} covered every fire of a doubled trigger, a declined tax dropped the permanent's
  remaining triggers, and landfall was never taxed (`untaxed_entry_fires`).
- ✅ **Engine, CR 608.2h** — `scale_damage_to_inner`'s filtered modifiers (`DoubleDamageFromControlledMatching`,
  `DoubleDamageFromCreaturesEnteredThisTurn`, `ControlledCreatureTypesDealExtraDamage`) read a left source's LKI.
- ✅ **Engine** — `ConditionalEquipBonus::host_filter` was evaluated with no source, so `EnchantedByAnotherAura` counted
  the Aura itself.
- ✅ **Bot, CR 104.4b** — `loop_hazard::self_return_loop_in_reach`; a probe returning to one board under an ever deeper
  stack (`PROBE_DEEPENINGS`) is a loop. **CR 104.4a** — `x_self_harm::copied_etb_harm`.
- ✅ **CR 603.4, closed by the hundred-ninety-fifth** — a self-ETB's intervening "if you control another …" (Ghitu Journeymage) is evaluated in
  `fire_self_etb_triggers` as each card arrives, so of several simultaneous arrivals the first misses the later ones.
  Evaluating at the resolution's end would instead count what the same resolution did *afterwards*; it needs the
  multi-entry effects to say which entries are one event.
- ✅ **Cards:** 671 by EDHREC rank (9,000-29,000), `decks::cmdr_dec22_c` .. `_f`, `_k`, `_l`, generated from the oracle
  text with cost, type line, P/T and keywords cross-checked against the Scryfall bulk before compiling.
- 🔎 **READ, first sweep:** 24,500 pod games, 5 undecided: two Descent into Avernus kills, one board cap (Myrel under Firebender
  Ascension copies), the Twinflame draw above (fixed), one Ganax + Draconic Visitor loop under `CRAB_POD_FUZZ`.

## LANDED 2026-12-22 (Commander run, `modern_decks` hundred-eighty-eighth, `01WRuXc5bu` routine) — the last TRK / TRC / MSH / MSC / HOB cards, an unenforced ability ward, a dead arrival's cast

Claimed: pod seeds 32820-32839.

- ✅ **Cards:** `decks::trek_singles10` (44) and `marvel_singles` (19) empty `set_gaps.py trk trc msh msc hob` of
  Commander-legal cards; `cmdr_dec22` (44) and `cmdr_dec22_b` (63) take EDHREC ranks 8,700-18,000. ~3,420 legal cards
  remain, none a commander outside the sticker cards. Primitives: `StaticEffect::TokensBecome` (CR 614.1a / 616.1f,
  Holo-Engineer), `Predicate::{ThisSpellWasYourFirstThisGame, CardsExiledWithSourceShareCardType, CastSpellUsedTeamwork}`,
  `GraveyardPlayRider::None`, `CounterType::Invasion`. ⚠ A missing-name scan must fold accents ("Jökulhaups" ships).
- ✅ **Engine, CR 115.4 / 602.2b — "can't be the target of abilities from [filter] sources" was never read on an
  activation.** `check_target_legality` had no source on that path, so Artifact Ward stopped nothing; its test passed
  without a legal control case. The ward now lives in `ability_target_has_protection`, which every ability path and the
  CR 608.2b re-check ask. Single-read keyword census otherwise clean.
- ✅ **Engine, CR 608.2h — "if it wasn't cast" / "if you cast it" read the battlefield only**, so a creature that died on
  arrival read as uncast and Preston, the Vanisher copied it. `permanent_was_cast` reads the last-known object, and
  casts from a graveyard, a library or the command zone (`CardInstance::cast_from_command`, CR 903.8) count.
- ✅ *(hundred-ninetieth)* **CR 603.3 / 704.3 — a put-onto-the-battlefield creature's own enters trigger picked its target before
  state-based actions run** (`movement.rs` calls `fire_self_etb_triggers` mid-resolution; a cast creature's waits). A
  reanimated Karmic Guide that dies on arrival should be able to return itself. Every entry path is in reach.
- ✅ *(hundred-ninetieth: a loop gate)* **6s 32774 g1333** (the 185th's unread draw): the killer is an opponent's Elesh Norn. Karmic Guide dies
  on arrival, a Preston token's copy of its trigger returns it, and the copy triggers stack to 1,424. Its opening
  (Preston copying a *cast* Guide) is fixed above. A `loop_hazard` probe of a cast reanimate-on-entry creature was
  tried and reverted: its test never saw the loop, so find the shape there first.

## LANDED 2026-12-22 (Commander run, `modern_decks` hundred-eighty-ninth, `01WRuXc4Q6` routine) — CR 805 shared team turns

- ✅ **CR 805** (`game/shared_turn.rs`, `core_rules/cr_805.rs`, 19 tests): `active_player_idx` names one member of the
  active team; ~130 engine and ~200 bot equality reads became `on_active_team`. CR 502.2a (day / night reads the whole
  previous team), 506.5 (a teammate's attacker is company), 514.1, 611.2b, 805.4d, 805.8, 805.10b-d, 904.2.
- ✅ **CR 810.9a** — `set_team_life` mirrors the pool onto every member's `Player::life`; half / third-of-your-life
  losses are sized before the first is applied (`half_life_each`, `shared_life_losses`).
- 🔎 2HG games fell from two turns a team to one: ~18 turns at 4 seats, ~27 at 6. Pods: 32800-32811 (~7,400 games: 2hg at 4 / 6 / 8 seats, archenemy at 4 / 5 / 6, plain 3..7, incl. `CRAB_POD_CONCEDE=20` and `CRAB_POD_FUZZ=100`; 47 more with debug assertions on): **0 panics**, 2 undecided (a Dire Fleet Ravager draw, the CR 810.9a bug, fixed; a legal Descent into Avernus draw). An 8-seat plain leg (32805) ran past its 110 s limit and is not counted. **Next seed: claim past 32839.**
- 💡 Open: `layers.rs`'s card-match `ControlledByOpponent` (only a static `AllOpponents` can't express; none ships);
  CR 805.8's control of a whole team. `CRAB_POD_TRACE`'s life column printed the starting total before 810.9a's fix.

## LANDED 2026-12-21 (Commander run, `modern_decks` hundred-eighty-sixth, `01WRuXc32g` routine) — a reloaded game state, the multiplayer variants under bots

Three lenses no earlier pass had: *does a serialized state play on the same*, *do bots survive the other multiplayer
variants*, *does a human's view build on every board*. Seeds 32780-32789.

- ✅ **Server / engine — a serialized `GameState` was unreadable in nearly every Commander game** (833 of the first
  sweep's probes failed). Who reads one: a client-run remote bot (`bot_runner.rs` logged "unreadable state" and the
  server played the seat), a debug export, a record checkpoint. Four causes, each a class:
  - **Integer map keys in a `#[serde(flatten)]` group** write but don't read back (serde buffers the key as a string):
    `commander_cast_count` broke the state at the first commander cast. Maps are `[[k, v], ...]` now (`IdMap`,
    `serde_pairs`); an old snapshot's map still loads. ⚠ A new id-keyed `HashMap` in a CoW group needs
    `with = "serde_pairs"`.
  - **Cards travel by name**, so a token outside nine names ("Beast", "Goblin") failed the load, and "Spirit" came back
    as SOS's. `def_wire.rs`: `base_def` / `live_def` carry a definition the name doesn't give back, as its differences
    from the default (a vanilla token is ~200 bytes; frames cap at 16 MiB). The writer runs the restore and compares.
  - **57 `CardInstance` fields were in no wire struct** (exert's untap skip, regeneration shields, `spree_modes`, attack
    and damage tallies). `card_rest.rs` lists them once; `every_card_field_is_on_the_wire` fails on a field in neither.
  - **129 `GameState` fields were `#[serde(skip)]` as "transient" but live at rest or across a suspended ask**
    (`combat_damage_plan_step`: a state reloaded in the combat damage step dealt its damage twice; `leaves_bf_lki`).
    Still skipped: caches, reentrancy guards, the RNG, `token_replacement_pick` (an address), `Vec<GameEvent>` queues.
- 🔧 **Tools:** `CRAB_POD_RELOAD=n` + `scripts/reload_sweep.sh` (lockstep, JSON-path diff), `CRAB_POD_VIEW=n` (every
  seat's `ClientView` built, read back, and checked for a name only hidden zones hold), `CRAB_POD_VARIANT=...`.
- ✅ **CR 311.6** (a planeswalked-away plane kept its counters: Naar Isle came back round burning), **CR 901.10 / 800.4p**, **CR 904.2** (the archenemy's opponents are one team), **CR 810.6** (the starting 2HG team's
  first draw), **CR 807.3** (`shuffle_seating` left loaded decks owned by their old seat), **CR 102.3** (a teammate read as
  an opponent: each-opponent statics, crimes, opponents' graveyards, Shared Fate, turn-scoped taxes, seven bot aims),
  **CR 803.1a / 801.3** (a walker or battle past the attack-left seat demanded an attack nothing could make, and a battle
  there could be attacked; attack-left pods, seed 32789).
- 💡 Open: **CR 805 shared team turns** (TODO "Formats": a 2HG team takes two turns in a row); `layers.rs`'s
  `ControlledByOpponent` card-match leaf reads a teammate as an opponent; the bot's `c.controller != seat` board reads
  (hundreds) count a teammate's board as hostile — play quality only.

## LANDED 2026-12-21 (Commander run, `modern_decks` hundred-eighty-fifth, `01WRuXc5jv` routine) — a scaled lethal face, a self-killing blink, a Thalisse echo, a Gratuitous Violence LKI

Claimed: pod seeds 32770-32779 and their findings; then the 184th's open lifelink-into-Tainted-Remedy attack
(8s 32755 g28, CR 104.4a).

- ✅ **Bot / pods, CR 104.3b — a damage trigger takes a lethal face, its damage scaled** (`efbb0d4`,
  `damage_pick::lethal_face`): Ill-Tempered Loner dealt 8 under Fiery Emancipation + Gratuitous Violence shot a
  Wolf where the last opponent's 9-life face ended the game, and Coalhauler Swine's trigger then killed both
  survivors (4s 32772 g1418, drawn — now won). `lethal_face` ran only under `burn_for_lethal` (off in every pod
  pilot) and read the raw amount; pods now always ask it, through `scale_damage_to` (a source that left: its
  controller's flat `damage_factor`). Pod golden table re-blessed (0xC0FFEE 104 -> 59 turns, winner unchanged,
  bisected; aggregate turns/game 38.82 -> 38.81). `damage_pick::a_pod_lethal_face_counts_the_damage_tripler`.
- ✅ **Engine, CR 608.2h — Gratuitous Violence doubles a creature source that left** (`dd698e2`): the Swine
  killed by the combat damage it answers dealt 4 x 3, not 4 x 3 x 2. An off-board source reads
  `offboard_source_is_creature` + the LKI controller. Only Gratuitous Violence prints the static; no frozen pool.
  `recent214::gratuitous_violence_doubles_a_dead_creatures_trigger` (fails at base). 💡 The same on-board-only read
  remains in `scale_damage_to_inner`'s Trance Kuja (`DoubleDamageFromControlledMatching`) and Valley Flamecaller
  blocks — same fix if a seat ever needs it.
- ✅ **Bot / pods, CR 104.4a — an optional blink skips a creature whose re-entry kills its controller** (`945dffd`,
  `may_gate::trim_self_killing_blinks`, `x_self_harm::etb_harm_of`): Conjurer's Closet blinked Themberchaud under
  Panharmonicon — 27 to every seat at 17 life, an eight-seat draw (8s 32774 g1299). `an_optional_blink_whose_etb_kills_its_controller_stays_empty`.
- ✅ **Bot gates, CR 603.2 — a token mint is priced with its end-step "tokens created this turn" echo** (`89841df`,
  `GameState::end_step_token_echo` in `effect_token_estimate`): Deploy to the Front's 264 Soldiers under Thalisse,
  Reverent Medium came back as as many Spirits (8s 32774 g1625, board cap). Four Commander cards read
  `TokensCreatedThisTurn`; none frozen. `a_token_mint_counts_thalisses_end_step_echo` (fails at base).
- 🔎 **Read legal:** CR 104.4b mill loops with a self-shuffling creature card (Syr Konrad + The Mindskinner + Vigor,
  fuzzed 6s 32773 g532; Zellix + Serra Avatar / Vigor, fuzzed 8s 32773 g748, 6s 32776 g753); fuzzed 8s 32773 g172
  (Fractured Identity on Smaug, Wicked Worm: seven simultaneous "X Treasures, X = opponents' artifacts" ETBs, board
  cap); 5s 32774 g1366 (Endless Ranks of the Dead under doublers, board cap). Open, unread: **6s 32774 g1333** — a
  Karmic Guide re-entering under Preston, the Vanisher dies on each entry (killer not found) and the stack grows to
  1,424 (draw). Slow, decided: **2s 32776 g1195, 122 s** — Scute Swarm at ~900 permanents, ~0.15 s a priority pass
  (PERF's ~1,000-permanent pass candidate).
- ✅ **Bot / pods, CR 104.4a — lifelinkers stay home when Tainted Remedy turns their drain lethal** (`df99179`,
  `pod_attack::drop_self_draining_lifelinkers`): a 4-life seat swung 13 lifelink power beside its lethal infect into
  an opponent's Tainted Remedy and drew the table (the 184th's 8s 32755 g28 — now decided). Biggest first, double
  strike and `damage_factor` counted. `a_lifelinker_that_drains_its_controller_under_tainted_remedy_stays_home`.
- 💡 **Open, read not fixed:** 7s 32779 g1078 (board cap) — Dack's Duplicate copied Bosco, Just a Bear ("a Food for
  each legendary creature you control") over a board of Sakashima legend copies: 155 -> 1,025 in one ETB; the copy
  pick / cast gate missed the count. 8s 32770 g761 — Molten Disaster X 7 at 18 life; the caster declined Wandering
  Archaic's "pay {2} or I copy it" and three resolutions killed the table (a pay-to-deny ask has no self-harm read).
  8s 32770 g129 — Marina Vendrell's Grimoire + Enduring Tenacity grew a 904-item stack (life 971 / -800, a growth
  draw). 8s 32772 g1951 — Archon of Sun's Grace growth draw; 7s 32772 g1188 (Hapatra) and 8s 32772 g1923 (stack
  955) board caps. Legal: 6s 32779 g190 (two seats that can't lose trade attacks to the action cap, life -1,202).
- Every other undecided game: a CR 104.4a Descent into Avernus all-lose upkeep (closed as no-lever by the 182nd).
- **Debug-assertions every-deck audit sweep** (`scripts/pod_sweep.py` seed 32778, every target deck at 3 / 5 / 7
  seats, 4,311 games): **0 panics / assertion failures**; 1 Descent draw; 1 block past 1,200 s (5s 3281260 — the
  148th's Homunculus Horde stack, 270 s and decided on release).
- Sweeps (release): 32770 (2..8 x 1,000), 32771 (`CRAB_POD_CONCEDE=20`, 3..8 x 500), 32772 (2..8 x 3,000),
  32773 (`CRAB_POD_FUZZ=100`, 3..8 x 1,000) on the base; 32774 (2..8 x 2,000) on `efbb0d4`'s binary; 32776
  (2..8 x 2,000), 32777 (`CRAB_POD_CONCEDE=20`, 3..8 x 600) on the merged tip; 32779 (2..8 x 1,500) and 32779
  (`CRAB_POD_CONCEDE=20 CRAB_POD_FUZZ=100`, 3..8 x 400) on `df99179` — **81,500 games, 0 panics**, 44 undecided
  (0.054 %: 36 draws — 25 of them Descent —, 7 board caps, 1 action cap). All claimed seeds used.
- Gates: full suite 31,316 / 0 / 16 strict at `23f9384` (662 s; precon long pole excluded; golden traces + pod
  digests green, pod table re-blessed in `efbb0d4`); `--bench` 194,086 / 0 stalls byte-identical, determinism ok;
  pools fixed / cube / sos / sealed 499,324 / 751,390 / 463,388 / 1,065,888 identical; clippy `-p crabomination
  --lib --tests --bins -D warnings` 0 (71 min cold); release-fast typecheck clean.

## LANDED 2026-12-22 (Commander run, `modern_decks` hundred-eighty-fourth's second half, `01WRuXc43T` routine) — an every-deck audit sweep, a lifelink trim, global damage doublers

Claimed: pod seeds 32790-32799 (a debug-assertions `overflow` sweep of every target deck at 4 / 6 seats, then
release sweeps) and their findings.

- **Every-deck debug-assertions audit sweeps** (`scripts/pod_sweep.py`, `overflow` + `-C debug-assertions=yes` at
  `449ba05`): 32790 at 4 / 6 seats, 2,657 games, **0 bad**; 32791 at 2 / 3 / 5 / 7 / 8 seats, 1 bad (the Exocrine
  draw below), 0 assertion failures, 0 panics.
- ↩️ **Bot / pods, CR 702.15b / 104.4a — lifelinkers stay home when their hit would kill under a gain-becomes-loss**
  (8s 32755 g28): built here as `lifelink_loss.rs` (`782c0b2`) while the hundred-eighty-fifth built the same trim as
  `pod_attack::drop_self_draining_lifelinkers` (damage multipliers counted, an engine-accept guard). Two walkers for one
  rule is the class to avoid: mine is removed, its test moved onto theirs (`pod_attack::tests::a_lifelink_hit_*`).
- ✅ **Bot / pods, CR 614.2 / 104.4a — the self-harm X cap and veto read global damage doublers**
  (`x_self_harm::damage_factor` + every `DoubleDamageDealt`, the seat's own `DoubleDamageToYou`;
  `self_harm_x_cap` divides by it in a Commander game): an opponent's Dictate of the Twin Gods doubled an Exocrine for
  X 10 at 20 life, a two-seat draw (audit seed 3280080). `x_self_harm::tests::a_global_damage_doubler_*` (19 at
  base). Golden traces and the 85 seeded `pod::` tests identical.
- ✅ **Bot / pods, CR 603.2d / 707.2 — a blinked trigger doubler under an entering copier runs away**
  (`runaway_copy::trigger_doubler_blink_runs_away`, inside `blinks_copy_runs_away`; an optional blink whose every
  target runs away declines, `copy_pick::blink_all_runaway`): Preston, the Vanisher copied each blinked Starfield
  Vocalist once per Vocalist-doubled fire, 95 by turn 90 (7s 32792 g51, action cap — decided now, 15 s). The
  concurrent `656d1f1` caps the flood a blink's copies then trigger; this stops the doublers compounding.
  `copy_pick::blink_tests::a_blinked_trigger_doubler_*` (false at base).
- Merged beside `01f61a6`: the same CR 311.4 invariant fix (Naar Isle's flame counter in the command zone, the
  variant pod test's seed 5) — theirs kept. ⚠ **Seed collision:** the hundred-eightieth's third part also swept
  32790-32794 after this claim was pushed; 32792 g51 was read by both.
- Release sweeps on the tip: 32792 (2..8 x 1,500), 32793 (`CRAB_POD_FUZZ=100`, 3..8 x 500) — 13,500 games, 0
  panics, 10 undecided: g51 fixed, Divine Intervention, Descent x4, and **💡 open: 8s 32792 g302 — a Zellix +
  Altar of the Brood (+ Vigor) mill chain** that is finite (each Horror mills each opponent one; libraries bound
  it) but passes the growth watch's 400 at 8 seats and is drawn (also fuzzed 6s 32756 g34). A resolution that
  shrinks a library is progress toward the chain's end; the watch has no room for a library anchor (it is packed
  into `mandatory_loop_watch`), and a Serra Avatar shuffle-back makes the same chain truly infinite (32757 g594).
  Released: 32795-32799.
- Gates at `301736e`: full suite 31,316 / 0 / 16 strict (501 s; precon long pole excluded; golden traces identical;
  31,336 / 0 / 16 at the merged tip `ee1886b`, release-fast typecheck clean);
  clippy `-p crabomination --lib --tests` 0; `--bench` 194,086 / 0 stalls byte-identical, `determinism ok`; pools
  fixed / cube / sos / sealed 499,324 / 751,390 / 463,388 / 1,065,888 identical.

## LANDED 2026-12-21 (Commander run, `modern_decks` hundred-eighty-fourth, `01WRuXc43T` routine) — Wonder Man, a token batch's "already control", pod sweeps

Claimed: the seated residual Wonder Man, Hollywood Hero (two `PowerUpOnceMore` sources); pod seeds 32750-32759 and
their findings. Released unbuilt, read: **Volcano Hellion** (an uncapped choice needs a headless pick beside `max`, and
`decision_menu` enumerates `0..=max` for the net pilot, so the cap must stay small — a `max: your life` plus a
headless `best: toughness` is the shape) and **Mikey & Don** (the engine already takes the free grant over a paid one,
`library_top_*_grant_for`, so the counter only misfires under Bolas's Citadel's life route — record the grant at cast
time if it's ever taken).

- ✅ **CR 702.193 — Wonder Man, Hollywood Hero counts per source** (`GameState::power_up_extra_activations`): a
  nonlegendary copy beside him allowed two activations, not three. `cmdr_oct16_a::cr_702_193_*` (fails at base).
- ✅ **CR 614.12 — a multi-token mint's tokens don't count each other as "already controlled"**
  (`GameState::token_batch_floor`, a plain field set only while a `CreateToken` batch of 2+ runs): Giada, Font of
  Hope gave the second of two Angels made together two counters (her ruling: they don't count each other), Jean-Luc's
  federation saw the earlier Faerie's type. Found by an oracle census of "already control" (3 cards; Grek the Ogre's
  is a token-pick, not a count). `cmdr_angels::giada_counts_*` (fails at base: `[1, 2]`), `trek_singles6::jean_luc_*`.
  Residual: a non-token simultaneous entry (a mass reanimation of Angels) still enters one at a time and counts
  earlier returns — the ids are old, so the floor can't mark them; an `EntryPasses`-style entrant list would.
- ✅ **Bot / pods, CR 104.4b — a damage trigger inside a runaway chain goes face** (`damage_pick::runaway_face`, past
  two growth windows of the watch, `GameState::growth_chain_len`): All Will Be One + Casey Jones + The Red Terror grew
  the stack one a cycle while the pick chipped creatures a point at a time; the watch drew it at 400 resolutions with
  every life total still (8s 32753 g1293 — now won by the chain's controller). `damage_pick::tests::a_runaway_chain_*`
  (its control: without the chain the pick is a creature). ⚠ The face route still counts one growing resolution per
  point dealt, so a chain against > ~330 total opposing life would still reach 400; widen only if a sweep shows it.
- ✅ **Bot / pods, CR 104.4a — a per-permanent each-player burn counts toward the self-kill veto**
  (`x_self_harm::per_permanent_self_damage`): Acidic Soil at 7 life with ten lands drew with the last opponent (7s
  32753 g346). `x_self_harm::tests::a_per_land_burn_*`.
- ✅ **Pods — `entering_mint_estimate` nests a bounded depth** (`ENTERING_MINT_MAX_NEST` = 4, a thread-local with a
  drop guard): `mass_entry_mint` puts the entrant on a cloned board, so a blink among its own triggers priced its own
  re-entry without bound and a release worker overflowed its stack — the sweep's only abort (7s 32755 g374, now
  decided). `eval::tests::a_self_blinking_minter_prices_a_bounded_reentry` (overflows at base).
- Read legal: Descent into Avernus (the 182nd closed it, no lever) — 6s 32750 g940, 8s 32750 g369, 4s / 5s / 6s 32751
  g78 / g123, 5s / 6s / 8s 32753 g272 / g631 / g1038, 3s / 6s / 6s / 7s 32755 g122 / g944 / g1017 / g489.
  **7s 32755 g353** (board cap): Sunken Hope's mandatory upkeep bounce under The Ooze + Primal Vigor, every creature
  carrying ~400 counters from Ouroboroid's combat trigger — any pick mints ~800 Mutagens (a leaver trim was built,
  proved inert on this board — its test passed at base — and reverted). **Fuzzed 6s 32756 g34**: a finite Zellix +
  Altar of the Brood + Vigor mill chain the growth watch drew at 400, a few resolutions short of the board bound.
  **Fuzzed 8s 32756 g360** (board cap): 962 Treasures from a doubled-and-tripled combat-damage mint over a long
  endgame against a fuzzed seat. 💡 **8s 32755 g28** (CR 104.4a draw): a 4-life seat swung lifelinkers into the
  defender's Tainted Remedy while its Blightsteel's poison killed that defender — an attack gate could price lifegain
  turned to loss under an opponent's Tainted Remedy / Rain of Gore.
- 8s 32757 g594 read legal (CR 104.4b): Zellix + Altar of the Brood + Mesmeric Orb over a Serra Avatar that shuffles
  itself back when milled — a mandatory loop with no exit.
- Sweeps (release): 32750 (2..8 x 1,000), 32751 (`CRAB_POD_CONCEDE=20`, 3..8 x 600), 32752 (`CRAB_POD_FUZZ=100`,
  3..8 x 400) on the base; 32753 (2..8 x 1,500), 32754 (CONCEDE=20, 3..8 x 800) on the batch fix; 32755 (2..8 x 1,500;
  the 7-seat leg aborted at g374, re-run on the overflow fix), 32756 (FUZZ=100, 3..8 x 500); 32757 (2..8 x 1,000),
  32758 (CONCEDE=20, 3..8 x 600) on the tip — 52,400 games, **1 abort (fixed), 0 panics**, 19 undecided (0.036 %):
  17 draws (12 Descent into Avernus; Acidic Soil and the Red Terror chain fixed above) and 2 board caps read legal.
  Released: 32759.
- Gates at `32496f0` + the trackers: full suite 31,284 / 0 / 16 strict (518 s; precon long pole excluded; golden
  traces identical); workspace clippy (`--exclude crabomination_client --all-targets`, 80 min cold) 0; release-fast
  typecheck clean; `--bench` 194,086 / 606.5 / 0 stalls byte-identical, `determinism ok`; pools fixed / cube / sos /
  sealed 499,324 / 751,390 / 463,388 / 1,065,888 identical at the tip (every change is `commander_game()`-gated or
  pod-only). Residual-free decks 6,221 / 6,374 (`pod_residuals.py`).

## LANDED 2026-12-21 (Commander run, `modern_decks` hundred-eighty-third, `01WRuXc9n0` routine) — the sequential-entry residue, a repeating blink pile

Claimed: the hundred-seventy-eighth's left sequential-entry resolvers (Grist's Insects, Cultivator Colossus, Insatiable
Frugivore, Claim Jumper, Calamity, Another Round); pod seeds 32740-32749 and their findings.

- ✅ **Engine, CR 603.2 — `RepeatWhile { max }`; `MayRepeat` and Grist's +1 record entry passes** (`328dd5c`):
  "repeat this process once" is `max: 2` (Primal Surge `u32::MAX`; a suspend's continuation carries the remainder).
  `MayRepeat` (Frugivore's Foods, the three vis2 users) and Grist's Insect loop tag each repeat as one
  `EntryPasses` pass. Frugivore's first Food sits outside the `MayRepeat` (a Food hears nothing — left).
- ✅ **Cards, CR 603.2 — Calamity, Claim Jumper, Cultivator Colossus as `RepeatWhile` passes** (`3039669`):
  Calamity made both saddler copies in one pass, so the second heard the first (a Soul Warden saddler gained 4, now
  3 — `cr_recent149::cr_603_2_calamity_s_second_copy_does_not_hear_the_first`, fails on the old encoding). Colossus's
  chain (was unrolled 20 deep) is uncapped; Claim Jumper's second fetch rechecks the land count. **Another Round is
  correct unwired:** every creature it returns was on the battlefield before the spell, so each hears every pass
  (and "latest pass" tagging would wrongly hide a creature returned in pass 1 only from one returned in both).
- ✅ **Bot / pods, CR 707.2 — a repeating blink pile prices every pass** (`e306b84`):
  Another Round X 7 under Preston, the Vanisher blinked Exalted Sunborn on all eight passes — no copy trigger resolves
  between passes, so `trim_runaway_blink_pile` priced one blink (1 -> 3 doublings) while eight Preston copies queued:
  885 Rumor Gatherers and a 4,096-item stack (8s 32742 g2389). `GameState::blinks_copy_runs_away(seat, id, blinks)`;
  a resolving spell whose effect holds a `Repeat` is priced at X + 1
  (`copy_pick::blink_tests::another_rounds_pick_prices_every_pass`, fails at one blink).
- **Closed as legal:** 32740 6s g406 (action cap: the last two seats each hold Darksteel Angel — "you can't lose" — one
  at -10,198 life, and neither can answer an indestructible Angel); 32742 4s g2849 (board cap: the Farmer Cotton seat's
  Of Herbs and Stewed Rabbit chapter III under Parallel Lives — the hundred-eighty-first's 32376 7s 151 shape, at 773
  life against one 73-life seat). Draws seen: Descent into Avernus (the hundred-eighty-second's claim).
- Sweeps (release, `--pod-random`, `--threads 2`): 32740 (2..8 x 1,000), 32741 (`CRAB_POD_CONCEDE=20` x 500), 32742
  (2..8 x 3,000), 32743 (`CRAB_POD_FUZZ=100` x 1,000) at the first tip; 32744 (2..8 x 3,000), 32742 8s x 3,000 again,
  32745 (CONCEDE=20 x 1,000), 32746 (2..8 x 2,000) at the blink-pile fix — 83,500 games, **0 panics**, 22 undecided
  (19 draws, 1 action cap and 1 board cap read legal, 1 board cap fixed). 32746 4s g1551 took 246 s (decided; a
  Scute Swarm stack, PERF candidates). 32747-32749 released.

## LANDED 2026-12-21 (Commander run, `modern_decks` hundred-eighty-second, `01WRuXc2qr` routine) — a self-ETB self-kill, a double-striking commander's 21st point

Claimed: pod seeds 32730-32739 and their findings; the bot lever on Descent into Avernus draws (TODO 3ε's 💡).

- ✅ **Bot / pods, CR 104.4a — a permanent's own ETB harm counts toward `kills_self`** (`0d24b45`,
  `x_self_harm::etb_self_harm`): Themberchaud ("X damage to each player, X = your Mountains") at 9 life with 10
  Mountains drew a level two-seat endgame (4s 32730 g826 — now decided, the seat attacks and wins). `kills_self`
  read only the spell's own effect (a creature's is `Noop`) and returned early for `CastFromCommandZone`. Now
  evaluates the self-ETB's each-player / you damage and life loss at cast time, times Panharmonicon-style
  doublers; hand and command zone. `commander_game()` only. `x_self_harm::a_self_etb_that_kills_its_caster_is_held`.
- ✅ **Bot / pods, CR 903.10a / 702.4b — a double-striking commander's unblocked hit counts twice** (`a573898`,
  `heuristic_pt::commander_hit`, read by the chump-block commander-lethal set and `fog::danger`): Reyav, Master
  Smith's granted double strike (8 + 8) read as 8, so the 21st point went unblocked at 987 life and the table
  drew under Abyssal Persecutor (4s 32733 g2073). `bot_chumps_a_double_striking_commander_about_to_deal_its_21st_point`.
  The attack side too (`940bcef`): `lethal_pump`'s `by_commander` reads the strike count, and a scaling pump's X
  for the 21st point starts from the damage already dealt (it was `21 - power`, over-paying X).
  💡 **Open, not fixed: the pod hold-back has no commander-damage model.** The g2073 replay is still a draw at the
  tip: p2 swung its whole board on its own turn, so nothing was untapped to chump Reyav, whose double strike is
  granted only as it attacks (its own trigger) — `hold_back_for_crack_back` reads life only, against one seat.
- 🔎 **Descent into Avernus: closed, no lever.** 12 of the 21 undecided games read here are its CR 104.4a all-lose
  upkeeps (2..7 seats); in each the controller was itself at or below X, so the draw is that seat's best result,
  and nothing in its hand could remove its own enchantment. A cast gate would only trade draws for losses.
- 🔎 **Read legal (niche bot blindness, not fixed):** fuzzed 6s 32732 g495 — Chain Reaction's caster killed by an
  opponent's Stuffy Doll naming it (`kills_self` doesn't see damage reflection); 6s 32733 g1833 — Pariah cast on an
  opponent's Stuffy Doll that names the Pariah's controller (CR 104.4b mandatory loop, 1,424 stacked Repercussion
  triggers); 7s 32733 g1989 — Arcbond on Sakashima in response to the caster's own Blasphemous Act under its own
  Fiery Emancipation + Furnace of Rath (13 → 78 → 156 to each player); 6s 32733 g1356 — ~67 Verdant Kraken token
  copies (Second Harvest) mint 20 Tentacles each upkeep (board cap, mandatory); 8s 32733 g230 Polyraptor (known
  CR 104.4b); Price of Progress all-dead (6s 32733 g1173); Stormfist Crusader's controller at 1 life (4s 32734 g1597).
- Sweeps (release): 32730 (2..8 x 3,000), 32731 (`CRAB_POD_CONCEDE=20`, 3..8 x 1,000), 32732 (`CRAB_POD_FUZZ=100`,
  3..8 x 2,000) on the base; 32733 (2..8 x 3,000) on `0d24b45`; 32734 (2..8 x 3,000), 32735 (`CRAB_POD_CONCEDE=20`,
  3..8 x 1,500) on the merged tip `6a67652` — **90,000 games, 0 panics**, 32 undecided (0.036 %: 31 draws, Descent
  into Avernus 18 of them; 1 board cap, read legal). Released: 32736-32739.


## LANDED 2026-12-21 (Commander run, `modern_decks` hundred-eighty-first, `01WRuXc6Uz` routine) — the 32376 7s 151 read, a 27-minute pod game, two copy gates

Claimed: the hundred-seventy-eighth's open 32376 7s 151 (a seat taps its creature army for mana precombat); pod
seeds 32720-32729 and their findings.

- ✅ **Closed as legal: 32376 7s 151** (`124c016` adds the tool that read it: `CRAB_POD_TRACE` now prints the
  declarer's creature census — able / tapped / sick — on every `DeclareAttackers` line). The 178th's reading was
  wrong: p6 (Farmer Cotton) held **0-9 creatures** at each declaration t65-t91 (none tapped on 10 of its 14 turns;
  7 of 9 tapped once, at t69),
  because p3's Grave Pact + recursion (Bloodghast, Nine-Lives Familiar, Reassembling Skeleton, Ayara, High Market)
  ate one per p3 death. The cap: t93 The Battle of Bywater / March of the Multitudes X 12 under Anointed Procession
  + Parallel Lives took p6 to ~270 Foods; t95 Of Herbs and Stewed Rabbit's chapter III ("a Halfling for each Food",
  doubled) went 502 -> 1,024 permanents and Rosie Cotton's per-token trigger put 1,046 on the stack — mandatory, and
  p6's library was already 0 (it would have lost its t97 draw).
- ✅ **Bot gates — `pending_stack_tokens` stops at the board bound** (`f03f538`): 32721 6s g938 took **1,649 s**
  (decided): Twinning Staff token copies kept copying Second Harvest until 424 copies waited, and each gate call
  priced every copy against ~300 tokens (`ForEach` -> `token_replacement_estimate` -> a statics walk per token).
  Every reader subtracts the sum from `BOARD_GATE` room, so capping it moves nothing (pools, `--bench`, golden
  and pod digests identical): 4.0 s. ⚠ The sweep's 6-seat block ran 1,834 s against ~300 s expected — **grep the
  `slow game` lines** (`CRAB_POD_SLOW`, default 20 s); a decided slow game is invisible to `undecided_by`.
- ✅ **Bot / pods, CR 707.10 — the copy response counts the stacked mint** (`ec695eb`): `pick_copy_response`
  read only `battlefield.len()` against `BOARD_GATE`; it adds `pending_stack_tokens` and one more copy of the top
  spell. `stack_response_tests::copy_response_counts_the_stacked_mint` (fails at base).
- ✅ **Bot gates, CR 702.69a — the cast gate prices the spell's own storm / gravestorm copies** (`affe962`):
  Follow the Bodies at gravestorm ~72 under two Adrix and Nev, Academy Manufactor and Piper Wright made 244 each
  of Clue / Food / Treasure / Map (audit 7s seed 3275828, board cap; now decided). `cast_copy_estimate` read other
  permanents' cast triggers only. `eval::tests::cr_702_69a_the_cast_gate_prices_gravestorm_copies`.
- **Debug-assertions every-deck audit sweep** (`scripts/pod_sweep.py` seed 32723, every target deck at 3, 5 and 7
  seats — the 180th took 4 and 6 — 4,311 games): **0 panics / assertion failures**; 2 undecided (the board cap above,
  one Descent into Avernus draw).
- Sweeps (release): 32720 (2..8 x 500), 32721 (2..8 x 3,000), 32722 (`--a dflt` 2..8 x 150) on the base;
  32724 (2..8 x 2,000), 32725 (`CRAB_POD_CONCEDE=20`, 3..8 x 600) on the fix — 43,150 games, **0 panics**, 14
  undecided, **every one read: a CR 104.4a Descent into Avernus simultaneous loss** (32720 2s g183 / 6s g67 / g473;
  32721 3s g195 / g1618, 5s g2066, 6s g2818, 8s g2428; 32722 3s g93 / 6s g94; 32724 3s g1048, 7s g79 / g889, 8s
  g899); slow games past 20 s on the fix: 0. 💡 Descent is now the *only* residual undecided cause.
  Still slow, unchanged by the cap: the 180th's 6s 32714 g203 (21.7 s; a ~170-item Etali stack, priority passes).
  Then 32726 (`CRAB_POD_FUZZ=100`, 3..8 x 1,000, the fix binary): 6,000 games, **0 panics**, 6 undecided, all read
  legal — two Descent draws (4s g869, 6s g6), CR 104.4b loops: Polyraptor (4s g853), Ganax (5s g494), and a new one,
  3s g625: Pain for All on p1's indestructible Hazoret, Godseeker with p0's Pariah on it too — p0's damage goes to
  Hazoret, which deals it to each opponent again (the loop drained p2 first); a board cap, 7s g120, is deck 4337's
  Hollowhenge Overlord mint (read legal by the 178th). Released: 32727-32729.

## LANDED 2026-12-21 (Commander run, `modern_decks` hundred-eightieth third part, `01WRuXc4sd` routine) — a blink's copy-trigger flood

Claimed: pod seeds 32790-32799 and their findings.

- ✅ **Bot / pods, CR 603.2d — a blink whose entering copies flood the stack runs away**
  (`GameState::copy_entry_triggers`, read by `blinks_copy_runs_away` ahead of its doubler test): under Preston, the
  Vanisher beside 95 Starfield Vocalist copies, a blinked Knight of the White Orchid made 96 Knight copies whose ETB
  searches fired 96 times each — ~9,000 asks, 70,015 actions in p3's turn 90 (7s 32792 g51, action cap — now
  decided, t106). The gate priced only token-doubler copies (`token_multiplier_weight`); it now also declines a
  blink whose copies' entry triggers (their own ETBs plus the seat's creature-entry listeners, under the entry's
  doublers) pass `MAX_STACK_ITEMS / 2`. `copy_pick::blink_tests::a_blink_whose_copies_flood_the_stack_runs_away`
  (fails at base). Pools and `--bench` identical.
- Read legal: 7s 32792 g98 (Divine Intervention), 8s 32792 g302 (Vigor + Altar of the Brood + Zellix, a CR
  104.4b mandatory loop); every other undecided is Descent into Avernus.
- Sweeps (release, tip `075c63f`): 32790 (2..8 x 1,500), 32791 (`CRAB_POD_FUZZ=100`, 3..8 x 600), 32792 (4..8 x
  3,000), 32793 (`CRAB_POD_CONCEDE=20`, 3..8 x 800) — 36,900 games, **0 panics**, 12 undecided (11 draws, 1 action cap
  fixed).
- On the fix: 32794 (3..8 x 1,000) — 0 panics, 2 draws (7s g653: both survivors decked in one SBA check, CR
  704.5b; 7s g619: Altar of the Brood + Zellix, CR 104.4b). Full suite 31,286 / 0 / 16 strict (638 s); clippy
  `-p crabomination --lib --tests -D warnings` 0 with the early-return follow-up (85 min). Released: 32795-32799.

## READ 2026-12-21 (Commander run, `modern_decks` hundred-eightieth second half, `01WRuXc4sd` routine) — INCOMPLETE 🟡 table; pod seeds 32760-32769

Claimed: INCOMPLETE_CARDS' open-approximation table (the rows from "Weftwalking" to "Done for the Day"): stale rows
and cheap fixes on seated, non-frozen cards; then pod seeds 32760-32769 and their findings. **Read, no cheap fix:**
joined every row against `pod/decks.rs` (seats) and the four frozen-pool files. The top rows by seats are UI-only
asks whose headless answer is the bot's (Battletide Alchemist 9 — prevention for an opponent; Night Shift of the
Living Dead 9, Xenosquirrels 8, Bamboozling Beeble 7, Vedalken Squirrel-Whacker 4, Monitor Monitor 3 — die asks;
Zur's Weirding 4) or need a primitive (Primal Surge 5 — the engine's board bound; Supper for Spiders 5 — a
type-replacing entry; Winter's Chill 4 — a this-combat prevention). Every row checked is accurate as written; the
one stale row found this run (Nael / Voda) is removed.

- ✅ **Bot / pods, CR 506.2 — a capped defender takes the strongest attackers** (`fit_attacker_caps`): the cap kept
  the first N declared, so a 1/1 Spirit took Crawlspace's second slot over anthem-pumped creatures for 113 turns
  against a 677-life Baird / Authority of the Consuls / Norn's Annex seat (8s 32762 g2189, board cap — now decided,
  t110). An over-cap defender's attacks reorder by computed power; nothing moves when no cap is exceeded.
  `pod_attack::tests::cr_506_2_a_capped_defender_takes_the_strongest_attackers` (fails at base). Pools and
  `--bench` identical.
- Read legal: 5s 32762 g2392 (Acidic Soil, CR 104.4a); fuzzed 8s 32763 g419 (an Electroduplicate Themberchaud
  token lost the legend rule and its ETB still dealt 21 to each player — LKI; the trace names the departed source
  "?"); fuzzed 8s 32763 g74 (board cap: 32 Esix-copied Zellix under Doubling Season against a Propaganda seat).
  Every other undecided: Descent into Avernus. Slow, decided: 7s 32762 g2443 (33 s; PERF candidate).
- Sweeps (release, merged tip `c97603c`): 32760 (2..8 x 1,500), 32761 (`CRAB_POD_CONCEDE=20`, 3..8 x 800), 32762
  (4..8 x 3,000), 32763 (`CRAB_POD_FUZZ=100`, 3..8 x 500) — 33,300 games, **0 panics**, 14 undecided (12 draws, 2
  board caps: one fixed, one fuzzed legal).
- On the fix (`bl` at the cap commit): 32764 (3..8 x 1,000) — 0 panics, 2 Descent draws. Full suite 31,280 / 0 / 16
  strict (729 s; golden traces + pod digests identical); clippy `-p crabomination --lib --tests -D warnings` 0 at
  `29dc6f1` (87 min). Released: 32765-32769.

## LANDED 2026-12-21 (Commander run, `modern_decks` hundred-eightieth, `01WRuXc4sd` routine) — a free-sacrifice payoff cap, an every-deck audit sweep

Claimed: pod seeds 32710-32719 and their findings.

- ✅ **Bot / pods, CR 601.2c — a free sacrifice run stops at its "up to that many target" payoff's legal targets**
  (`GameState::sacrifice_payoff_slots`, read in `Effect::SacrificeAnyNumber`'s arm before the board gate): Campsite
  Cuisine gave 58 Foods for six attackers; Nuka-Cola x Gandalf the White x Academy Manufactor made six tokens a
  Food and the board reached 1,011 (8s 32712 g2545, board cap — now decided, Samwise wins t79). Read only when the
  reflexive trigger's whole body is the X-capped `ApplyToTargets` (Campsite Cuisine, Swashbuckler Extraordinaire);
  Nyssa of Traken also draws that many and keeps her run. `cmdr_edhrec28::campsite_cuisine_sacrifices_one_food_per_attacker`
  (fails at base: 6 free of 6), `nyssa_of_traken_keeps_its_whole_free_run`. Pools identical.
- **Every-deck debug-assertions audit sweeps** (`scripts/pod_sweep.py`; seed 32713 at 4 and 6 seats, 2,657 games;
  seed 32719 at 3 and 8 seats, 2,922 games): 0 panics / assertion failures; 5 draws, all legal (Divine
  Intervention's printed draw, three Descent into Avernus, and 3s 3273538: Arcbond on an infect Blight Mamba under
  Blasphemous Act gave both survivors 13 poison at once).
- Read legal: every other undecided game is a CR 104.4a simultaneous loss to Descent into Avernus (3s 32710 g843,
  8s 32710 g25 / g464, 6s 32712 g1359 / g2785, 8s 32712 g620, 4s 32714 g1243). Slow, decided: 6s 32714 g203
  (25 s; Etali, Primal Conqueror blinked by Displacer Kitten off each free cast — a ~170-item stack, ~0.3 s a
  priority pass; PERF candidate).
- Sweeps (release): 32710 (2..8 x 1,000), 32711 (`CRAB_POD_CONCEDE=20`, 3..8 x 500), 32712 (4..8 x 3,000) on the
  base; 32714 (2..8 x 1,500), 32715 (`CRAB_POD_CONCEDE=20`, 3..8 x 800), 32716 (`--a dflt`, 3 / 4 / 6 x 150),
  32717 (`CRAB_POD_FUZZ=100`, 3..8 x 400) on the fix — 53,650 games, **0 panics**, 12 undecided (11 draws, 1 board
  cap fixed). Fuzzed 6s 32717 g271 read legal: Blor's lifelinked trample killed p0 as Plague Drone turned p2's
  60-life gain into a loss (CR 104.4a). 32718 (3..8 x 1,000): 0 panics, 2 draws (Descent; Polyraptor, CR 104.4b). All claimed seeds used.
- Gates: full suite 31,274 / 0 / 16 strict at `5e00dad` (688 s; precon long pole excluded; golden traces
  identical) and the precon long pole alone green at `846198c` (2,414 s); clippy `-p crabomination --lib --tests -D warnings` 0 (87 min cold) and `-p crabomination_tests --test recent_b` 0 (49 min); release-fast typecheck clean;
  `--bench` 194,086 identical, determinism ok.
- Tracker: INCOMPLETE_CARDS' Nael / Voda "keep none" row was stale (`up_to: true` since the fiftieth) — removed.

## LANDED 2026-12-21 (Commander run, `modern_decks` hundred-seventy-ninth, `01WRuXc5et` routine) — a replicating clone token, a flooding copy pick

Claimed: pod seeds 32380-32399 and their findings (32394-32399 released).

- ✅ **Bot / pods, CR 707.2 — a clone token declines a self-ETB token copier** (`58d3d66`; `copy_pick.rs`):
  Astral Dragon's ETB copied a Cursed Mirror; each Mirror token entered as another Astral Dragon aiming at the Mirror
  again — 404 Dragons, a growth-loop draw at turn 14 (2s 32390 g1802). The copy is a "may", so the loop is the bot's
  to stop; `entry_starts_loop` never probed it (`makes_tokens_repeatably` skips a self-ETB). The CR 701.36
  `replicates` guard (token clone + Commander seat) now also covers a candidate whose self-ETB makes token copies.
- ✅ **Bot / pods, CR 603.6a — a trigger's token-copy pick skips a listener whose batch floods the stack**
  (`b990224`; `bot.rs::token_copy_nonlegend_targets`): Three Blind Mice's III copied a Trostani token under six
  Mondraks, 64 Trostanis each hearing the batch, 4,096 triggers (4s 32390 g49) where a Mouse copy queued ~256. A
  target whose batch load passes `MAX_STACK_ITEMS / 2` (the cast gate's `entry_load.rs` bound) is dropped while
  another remains; `commander_game()` only.
- Read, legal: Donna Noble under an opponent's Pariah, indestructible on her turn via Anara (CR 104.4b; 4s 32382
  g978); Divine Intervention; Homunculus Horde copies doubling under Consecrated Sphinx vs Kazuul's Ogres (fuzz board
  cap, 7s 32383 g1010); Blech + Iridescent Hornbeetle (oracle counts counters, not creatures — the implementation is
  right; board cap 7s 32382 g1262); a Ghostly Prison / Static Orb prison whose Ilharg cycles a 1-card library
  (no-progress draw, 7s 32382 g1572); fuzz-armed loops — Archon of Sun's Grace under Enchanted Evening, Sanguine Bond
  + Exquisite Blood against Darksteel Angel, Polyraptor + Marauding Raptor, Ganax (the 178th's claim). Every other
  undecided a CR 104.4a simultaneous loss: **Descent into Avernus is ~60 % of them** (it hits each player), then
  Themberchaud, Repercussion, Sulfuric Vortex, Impact Tremors.
- Sweeps (release-fast): binary A (`6031c82`) 32380 (2..8 × 300), 32381 (CONCEDE × 300), 32382 (× 3,000), 32383
  (FUZZ=100 × 1,500), 32384 (CONCEDE × 1,500), 32385 (× 2,000), 32388 (`--a dflt` × 120); binary B (`1a2cea7`, the
  178th's attack gates) 32390 (× 2,000), 32391 (CONCEDE × 1,500); binary C (the fixes) 32392 (× 2,000), 32393
  (FUZZ=100 × 1,500) — 110,040 games, **0 panics**, 34 undecided (0.031 %; 3 board caps — one fixed, two legal — the
  rest draws, one fixed). Audit build (`overflow` + debug-assertions, binary A): 32386 (4,6 CONCEDE), 32387 (3,5,8
  FUZZ=2000), 32389 (2,7 CONCEDE) — 10,952 games, 0 panics, 0 assertions, 9 undecided (fuzz loops, above). Turns/game
  32382: 18.93 / 28.48 / 38.78 / 48.90 / 59.39 / 68.91 / 79.35. Pools fixed / cube / sos / sealed 499,324 / 751,390 /
  463,388 / 1,065,888 and `--bench` 194,086 / 0 stalls identical B vs C, determinism ok; `bench_ab.py` 8 pairs
  paired median +1.10 % (noise); golden traces + pod digests identical.

## LANDED 2026-12-21 (Commander run, `modern_decks` hundred-seventy-eighth, `01WRuXc5uc` routine) — a sequential-entry primitive, an owner's end step, two attack-aim reads

Claimed: pod seeds 32370-32379 and their findings; the hundred-seventy-sixth's opens: The Eternal Wanderer's
"that player's next end step"; 32356 7s 956 (`spread_face_attacks` skipped a 53-life seat); the sequential-entry
census beyond Sin. Later: the hundred-seventy-seventh's opens 7s 32364 g1358 (The Reaver Cleaver's doubled hits) and
fuzzed 7s 32369 g321 (Ganax + Visitor).

- ✅ **Engine, CR 603.2 / 603.6a — a "repeat this process" enters its permanents one pass at a time**
  (`cd97a34`, `game/sequential_entry.rs`): an oracle census of seated cards ("repeat this process" + an entry)
  found the class beyond Sin — Primal Surge (`RepeatWhile`), Eureka / Hypergenesis (the repeating
  `EachPlayerMayPutPermanentFromHand`), Thieves' Auction, Delina's rolls (`RepeatWhileMay`). Every entrant heard
  every other (a Soul Warden Primal Surge put last gained for the creatures before it); the Hypergenesis ruling:
  "later ones may cause triggered abilities of earlier ones to trigger, but not vice versa". `EntryPasses` tags
  each pass's entrants locally and commits them to `ResolutionScratch::entry_passes` (sorted, replacing Sin's pair
  list) only when two passes both entered something. `cr_recent149::cr_603_2_*` (2). Left, no listener in
  practice: Grist's Insects, Cultivator Colossus's lands, Insatiable Frugivore's Foods, Claim Jumper's Plains,
  Calamity's copies, Another Round (bespoke resolvers, unwired).
- ✅ **Cards — The Eternal Wanderer's +1 returns at its owner's next end step** (`a5ad399` engine
  `Effect::ExileReturnAtOwnersNextEndStep`, `4f980b9` card): it came back at the activator's end step. The only
  one of the 46 plain-flicker cards whose oracle says "that player's"; 90 seats.
- ✅ **Bot / pods, CR 613.4 — the walker redirect reads computed power** (`5a8acd2`, Commander games only;
  `pod_attack::tests::cr_613_4_the_walker_redirect_reads_computed_power`): two 108-power equipped Thorins read as
  printed 3s and went at a 4-loyalty Domri beside the last opponent on 43 (7s 32364 g1358 — now decided at t59).
  The 177th's "108-power hits dealt 216" was two attackers, not a missed doubler. `spread_face_attacks` reads
  computed power too.
- ✅ **Bot / pods, CR 613.4 — combat heuristics read computed P/T in a Commander game** (`6031c82`,
  `server/heuristic_pt.rs`; 39 `bot.rs` sites: safe-attack, blocker damage, block outcomes, attack / block
  pickers, gang / chain blocks, MCTS candidate sorts, block requirements / caps, attach and X-damage picks). The
  duel keeps the printed read (frozen pools). Pod golden re-blessed (winners unchanged); A/B seed 32372 seats
  3..8 x 500: turns/game and undecided unchanged (2 draws / 3,000 each), wall clock ~4-6 % slower under load
  (noisy). 💡 Left printed: `server/eval.rs`, `pod/` gates, hand / graveyard reads (correct there).
- ✅ **Bot / pods, CR 508.1b — an unfinishable chosen defender no longer keeps every attacker off a seat the
  attack finishes** (`536de8e`; moved pod golden 4242, re-blessed by the 175th in `5ac37a3`). ⚠ Its commit cites
  32356 7s 956 wrongly (corrected in `5a8acd2`): by the blocker margin neither seat there was finishable.
- ✅ **Bot / pods, CR 510.1 / 603.2 — the attack gate prices a blocker's "that many" damage mint** (`88e3786`,
  `pod_attack::blocker_damage_mint` in `board_bound_attacks`, Commander games only): a stolen 10,000-power Jumbo
  Cactuar swung into an untapped Hornet Nest, 960 Insects to the board cap (6s 32373 g239).
  `stack_response_tests::a_hornet_nest_blocker_s_mint_is_priced`.
- **Closed as legal:** 32356 7s 956 (Hollowhenge Overlord under Doubling Season: ~1,000 Wolves; the spill was
  right by its margin — p0's three blockers against one 483-power attacker and 3-power Wolves); fuzzed 32369 7s
  321 (p2's Stasis Snare held the Visitor; p2 died, the Snare left with it, CR 800.4a / 610.3, and the Visitor
  returned beside Ganax — a mandatory CR 104.4b loop); 32370 8s 866 (the same Wolf deck 4337 under a Propaganda
  seat: 988 Wolves, 514 Chief of the Wilds triggers).
- Sweeps (release): 32370 (2..8 x 1,000), 32371 (`CRAB_POD_CONCEDE=20` x 500), 32372 (3..8 x 500 on each of
  two binaries) — 16,500 games, **0 panics**, 10 undecided (9 draws, 1 board cap read legal). Then 32373 (2..8 x
  1,000, binary B), 32374 (`CRAB_POD_CONCEDE=20` x 500) and 32375 (`CRAB_POD_FUZZ=100` x 300) on C, 32376 (2..8 x
  500) on the final binary D — 16,100 more, **0 panics**, 4 undecided (2 draws; 32373 6s 239 fixed above; 32376 7s
  151 open below). Pools fixed / cube / sos / sealed 499,324 / 751,390 / 463,388 / 1,065,888 and `--bench` 194,086 /
  0 stalls identical at A, B (fixed) and D; golden + pod digests re-blessed as above. 32377-32379 released.
- 💡 **Open: 32376 7s 151 — a seat taps its creature army for mana before combat and never attacks.** A Hobbit
  token seat (Farmer Cotton / Notary Hobbits / Parallel Lives, 100+ 1/1 Halflings, later 523) with Cryptolith Rite
  and Elven Chorus (creatures tap for mana) reaches each declaration with 3-6 untapped creatures, swings Bilbo and
  Craterhoof only into a five-creature Grave Pact seat on ~100 life for 25 turns (68 Food activations), then caps.
  Not the computed-P/T change: a debug probe re-ran `pick_attacks_scored` with the printed read forced at every
  declaration from t81 and it chose the same attackers; base and A only decide at t67 on a different trajectory.
  Lead: precombat mana payment / activations that tap would-be attackers (prefer lands and non-creature sources
  before combat on the seat's own turn), or hold the creature-mana Food loop until after combat.

## LANDED 2026-12-21 (Commander run, `modern_decks` hundred-seventy-seventh, `01WRuXc6BU` routine) — two prompting asks, three attack-gate gaps, a looping graveyard pick

Claimed: pod seeds 32360-32369 and their findings; the hundred-seventy-fifth's open: a prompting seat is not asked
the CR 701.12c redistribution (a permutation decision).

- ✅ **Engine, CR 701.12c — a prompting caster assigns each redistributed total** (`ac875be`;
  `effects/life_redistribute.rs`): one `ask_seat_option` per chosen player in turn order, remaining totals listed
  headless pick first, the last player takes the one left; every ask before any change. Reverse the Sands' "engine
  picks" doc was its residual (4 sole decks; residual-free 6,210 → 6,214). ⚠ Pod seats all set `wants_ui`, so a pod
  bot now answers the ballot (`decide_option_by_outcome`, option 0 on a tie = the old pick).
- ✅ **Engine, CR 702.116a — a prompting controller is asked each myriad copy** (`03dda54`;
  `effects/turtle_power.rs`): one `ask_seat_bool` per other opponent the gate allows, mints after the last ask (the
  gate counts accepted copies, not the minted board). Pod bots answer yes (test pins it).
- ✅ **Bot / pods, CR 603.2 / 603.6a — a minted token's entry fan-out** (`98f10e3`; `eval.rs::token_entry_fanout`):
  `effect_token_estimate`'s `CreateToken` adds, on a crowded board, other permanents' "whenever another [Dragon] you
  control enters" mints per token (one level, under `entering_etb_fires`); `attack_token_estimate` counts the
  attacker's own "whenever a Dragon you control attacks" (it skipped the attacker for every scope). Utvara Hellkite ×
  Ganax: 190 attack triggers made a Dragon + five Treasures each (fuzzed 5s 32363 game 192, now decided).
- ✅ **Bot / pods, CR 702.6e / 510.4 / 614.1a — an Equipment's "that many" combat-damage mint** (`0258500`): the attack
  gate never read `equipped_bonus` triggers (they reach the host through `equip_granted_trigger_sources`, not
  `granted_triggers`); now on any board, with "that many" = power after the doubling replacements, a double striker's
  second step at its power grown by the first step's tokens (a clone probe: Adaptive Omnitool), player and planeswalker
  triggers not both. 💡 **Open: 7s 32364 game 1358** still caps — The Reaver Cleaver on a 108-power double striker
  dealt 216 a step (life and Treasures both doubled) from a source `combat_hit_amount` doesn't see (not Furnace of Rath
  / The Sound of Drums / Desperate Gambit); the gate priced 108 + 432 against 216 + 1,512. Find the doubler first.
- ✅ **Bot / pods, CR 104.4b — a trigger's off-board target pick skips a looping card** (`4db5f8f`;
  `bot.rs::loop_free_trigger_picks`, `loop_hazard::pick_starts_loop`): the headless pick avoided it
  (`trigger_target_loops`), but a prompting seat's `ChooseCards` modal went to the policy — Guardian Scalelord returned
  Draconic Visitor beside Ganax and drew a 20-10 game (2s 32366 game 1267, now decided). ⚠ `trigger_target_loops`
  pushes the trigger onto a clone that still holds the pending modal, so inside a bot ask its probe answers the modal
  itself and every candidate reads as a loop — submit the pick (`pick_starts_loop`) instead. The off-board modal's
  `PickValue` is always `Cost` (a reanimation returns the cheapest card): a frozen-pool fix (Gravedigger shapes).
- Read, legal: 32361 4s 2553 (Hollowhenge Overlord + Progenitor Mimic copies + Shadow of the Second Sun's extra
  upkeeps: exponential Wolves); 32363 7s 1065 (Zellix + Altar of the Brood + Worldspine Wurm shuffling back: a CR
  104.4b mandatory loop); every other undecided a CR 104.4a draw (Descent into Avernus the top cause; Repercussion, Price of Progress). 💡 Open: fuzzed 7s
  32369 game 321 — Ganax + Draconic Visitor assembled again (Ganax cast at t64 without the Visitor; the loop began at
  t69 combat damage, unread).
- Sweeps (release-fast): 32360 (2..8 × 300), 32361 (× 3,000), 32362 (`CRAB_POD_CONCEDE=20` × 1,500), 32363
  (`CRAB_POD_FUZZ=100` × 1,500), 32364 (× 2,000), 32365 (`--a dflt` × 120), 32366 (× 2,000), 32367 (CONCEDE × 1,500),
  final binary 32368 (× 1,000) and 32369 (FUZZ × 800) — 96,040 games, **0 panics**, 41 undecided (0.043 %: 38 draws,
  3 board caps — one fixed, one legal, one open). Pools fixed / cube / sos / sealed 499,324 / 751,390 / 463,388 /
  1,065,888 and `--bench` 194,086 / 0 stalls identical at every binary; golden + pod digests identical.

## LANDED 2026-12-21 (Commander run, `modern_decks` hundred-seventy-sixth, `01WRuXc5qX` routine) — a sequential-entry dispatch, a storm stack gate, five pod gates

Claimed: pod seeds 32350-32359 and their findings; the hundred-seventy-third's two opens (Paradox Haze under
Extravagant Replication; a seat already holding a drain pair when an opponent's Angel lands).

- ✅ **Engine, CR 603.2 — a resolution's later entrant doesn't hear the entries before it** (`1138140`):
  Sin, Spira's Punishment copies graveyard cards one pass at a time (repeat on a land); the dispatcher read the
  whole resolution's events against the final board, so a Tireless Provisioner copied last heard every land copy
  before it — 8 Provisioners x 24 land copies, 938 Foods in one attack (8 seats 32351 game 2277, board cap).
  `ResolutionScratch::late_entrants` holds (listener, entrant) pairs a sequential loop records; the battlefield
  pair loop skips a listed `LandPlayed` / `PermanentEntered` and the dispatch clears the list (guarded). Only
  Sin's resolver writes it. `fin::sin_s_last_copy_does_not_hear_the_lands_before_it` (fails without).
  Census: "repeat this process" in catalog docs names three cards — Sin, a life-loss repeat (STX iconic) and
  a clash repeat (Auntie) — so Sin is the only sequential-entry resolver found; per-iteration mints inside other
  resolvers are left unaudited (most are simultaneous by their oracle). ⚠ Superseded by the 178th: the docs
  census missed every card whose doc doesn't quote the phrase — an oracle census over seated cards found Primal
  Surge, Eureka / Hypergenesis, Thieves' Auction and Delina's rolls (now `sequential_entry::EntryPasses`).
- ✅ **Engine / pods, CR 702.40a — a headless free cast counts its storm copies against the stack gate**
  (`81bb96d`, `GameState::free_cast_overflows_stack`; `CastWithoutPayingImmediate` and `auto_free_cast_ok`):
  Displacer Kitten re-blinking Etali, Primal Conqueror under Prismari's granted storm stacked 697 objects, a
  549 s board cap (6 seats 32351 game 1582; now decided in 5 s).
  `spell_copy::tests::cr_702_40a_a_free_cast_whose_storm_copies_overflow_the_stack_is_declined`.
- ✅ **Bot / pods, CR 111.1 — Sin's random graveyard copy prices each land repeat and its landfall**
  (`effect_token_estimate`, `eval::tests::a_random_graveyard_land_copy_prices_its_landfall`).
- ✅ **Bot / pods, CR 707.2 / 603.7 — an opponent's flicker of a doubler is priced under its owner's copiers**
  (`724cc7c`, `token_blowup`): The Eternal Wanderer's +1 on an opponent's Exalted Sunborn beside its owner's
  Preston, 987 Sunborns (4 seats 32355 game 1363). `pod::tests::cr_707_2_an_opponent_s_flicker_of_a_doubler_*`.
  💡 The Wanderer's return is encoded `ExileReturnToOwnerNextEndStep` (the next end step); the card says "that
  player's next end step" — open, card-text.
- ✅ **Bot / pods, CR 705.1 / 603.2d — a coin-flip cast trigger prices the won-flip mints** (`9439739`,
  `you_cast_token_estimate` + `won_flip_token_estimate`): Krark, the Thumbless fired 33 times a cast (32 Clone
  Legion Harmonic Prodigies) beside 16 Tavern Scoundrels, 949 Treasures (4 seats 32355 game 1981).
- ✅ **Bot / pods, CR 104.4b — an opponent who gains back every drain arms the drain loop** (`12dda75`,
  `loop_hazard::mirrors_gains`): Vito cast beside Exquisite Blood against a last live opponent holding Wedding
  Ring drew a 7-seat pod at 2,199 vs 68 life (32350 game 77, now decided).
- ✅ **Bot / pods, CR 500.9 / 603.2 — a copy of an extra-upkeep granter under an upkeep copier compounds**
  (`6c9b7b6`, `upkeep_grant_copy_runs_away`): the 173rd's Paradox Haze under Extravagant Replication.
- ↩️ **Released:** a seat already holding a drain pair when an opponent's Angel lands — the arming probe only
  sees a cast on the stack; an "already armed" gate needs a resolution probe of every life-moving action.
- **Closed as legal:** CR 104.4a simultaneous losses (Descent into Avernus ~all of them; Earthquake, Themberchaud,
  both libraries empty); CR 104.4b 32353 3s 1205 (Worldspine Wurm shuffles itself back each time Altar of the
  Brood mills it, feeding Undead Alchemist + Zellix — hidden information); 32356 2s 85 (both seats under Platinum
  Angel); 32351 7s 2489 (919 Angels can't damage a Cho-Manno + Pariah's Shield seat); Divine Intervention.
- **Gates:** see TODO's Commander NEXT 5w.

## LANDED 2026-12-21 (Commander run, `modern_decks` hundred-seventy-fifth, `01WRuXc665` routine) — the stray-target refusal, a redistribution, a "target opponent" class, a populate clone

Claimed: pod seeds 32340-32349 and their findings, incl. 32342 7 seats 631 (a populated Sakashima token entering as
another Nesting Dovehawk beside Ojer Taq copies; stack cap).

- ✅ **Engine, CR 115.1 / 601.2c — a target sent for an untargeted hand-cast spell is refused** (`8a09d2e`;
  `required_target::spell_has_no_target_slot`, the mirror of `required_target_missing`). The hundred-seventieth's
  attempt failed on the walker; after the 172nd's exhaustive `selector_parts` list its failure list classified as:
  the promised gift's body is the one read (Wildfire Howl, Valley Rally); modes chosen later are skipped
  (`has_mode_choice` + Spree / Tiered / Escalate roots); **Reversal of Fortune was a real bug** ("target opponent
  reveals" had no slot — the bot cast it untargeted; now the Liar's Pendulum lists); six tests sent stray targets
  the body never reads (Time Wipe, Silverquill Inquisitor's Mark, Divergent Equation ×2, and Foray of Orcs /
  Faebloom Trick, whose reflexive payoff picks its own target when pushed, CR 603.7d). Unreachable in self-play.
- ✅ **Engine + card, CR 701.12c / 119.7-8 / 810.9f — `Effect::RedistributeLifeTotals`** (`60fc124`, `457a31d`;
  `game/effects/life_redistribute.rs`). Reverse the Sands (4 seats) traded with the richest opponent only; now every
  chosen player gets one whole total back (rulings 2004-12-01), a can't-gain / can't-lose player sits out, one member
  per team. Engine-picked for every seat: the highest total to the caster, the lowest to the opponents with the most
  life. 💡 A prompting seat is not asked (a permutation decision).
- ✅ **Cards, CR 115.1 — "target opponent" never takes its controller; class gated at 0** (`960af6a`). A bare
  `PlayerRef::Target(n)` slot is any player: 17 cards (11 seated — Sting, Bilbo's Sword 20 seats, Rush of Dread 7,
  Stiltzkin 6, Iroh 5, Jon Irenicus, Reap, Elspeth's Nightmare, Zedruu, Gerrard Capashen, Dubious Delicacy, Bill
  Ferny) now declare the opponent filter per slot (`declare_target_opponent_slot(n)`, new, for "target opponent gains
  control of target permanent you control"). `scripts/audit_implicit_target_opponent.py --gate` (Keeper of the Flame
  reviewed) runs in `every_audit_gate_holds`. Two sibling scripts read row by row and gated with `REVIEWED` lists:
  `audit_each_opponent.py` (16: dedicated per-opponent statics / values, two token-name collisions) and
  `audit_target_player_acts.py` (12: helpers and implicit-opponent unit variants the regex can't see). 💡 One real
  gap, frozen-pool: **End of the Hunt** (sos, 2 seats) targets the creature, not the opponent — exact fix
  `on_target_opponent` + the opponent's pick among its greatest-MV creatures / planeswalkers.
- ✅ **Bot / pods, CR 701.36 — a clone token declines a recurring populater** (`e442dc5`, `copy_pick`): the only
  populate target was a Sakashima token, each copy entering as another Dovehawk — 82 Dovehawks under four Ojer Taqs, a
  4,096-deep stack (32342 7 seats 631). `populate_copy_runs_away` counts populaters by name and can't see a clone that
  becomes one.
- Re-blessed: the seeded pod table's 4242 (60 / 2,874 → 54 / 2,601) for the 178th's `536de8e` (CR 508.1b attack
  spill; bisected by revert — it landed without the re-bless and the merged tip was red on that test alone).
- Read, legal: 32345 8 seats 660 (2,994-turn action cap: Uba Mask replaces every draw from two empty libraries, CR
  121.6a, beside Island Sanctuary; neither survivor can attack or kill the other).
- Read, legal: 32341 6 seats 707 (Silent Arbiter lets one creature attack a combat; Loyal Guardian's lieutenant
  counters under Doubling Season feed Iridescent Hornbeetle to 975 Insects); fuzzed 32344 8 seats 265 (a
  `CRAB_POD_FUZZ` swing put ~400 Wolves into one 15-life seat beside a 5-life one, then Hollowhenge Overlord doubled
  the pack — `pod_attack::spread_face_attacks` splits in an unfuzzed pick).

## LANDED 2026-12-21 (Commander run, `modern_decks` hundred-seventy-fourth, `01WRuXc3MX` routine) — three blink / Saga pod gates

Claimed: pod seeds 32320-32329 and their findings; the hundred-seventy-first's open 32291 8 seats 1477 cost (each
Soldier entering asks every Dovehawk's counter trigger) — released unworked: N Dovehawks × M token entries is the
rules' own N·M triggers on a pillowfort stall, not a defect.

- ✅ **Bot / pods, CR 603.6a — a flicker prices its returning cards' ETB mints** (`1a2654e`; `effect_token_estimate`'s
  exile-and-return arm, the five variants on the cast gate's allow-list): Eerie Interlude on 20 Hare Apparents under
  Panharmonicon + Delney read 0 at an 896-permanent board; the end-step return minted ~1,200 Rabbits (7 seats 32323
  game 1248, now decided). `eval::tests::cr_603_6a_a_flicker_prices_its_returning_etb_mints`.
- ✅ **Bot / pods, CR 714.2 / 614.13 — a Treasure shields only the Saga chapters that fire on entry** (`49a10dc`,
  `saga_copy_mint`): City of Death cast beside an Adrix and Nev token read its own chapter I Treasures as the plain
  target for II..VI; the bot spent them, and IV could copy only Adrix (6 seats 32325 game 870: 68 Adrix). A
  self-sacrificing token still shields the CR 714.3b entry chapters (the hundred-seventy-third's Three Blind Mice
  Food case); a later chapter needs a lasting plain token. 870 itself still caps — its lasting shield, an Arcane
  Signet token, died to an opponent's artifact wipe at t60 (read: an exogenous shield loss; a stricter "every later
  chapter compounds" rule would override the 173rd's Food/Mouse shields).
  `pod::tests::a_saga_whose_only_later_shield_is_a_treasure_compounds`.
- ✅ **Bot / pods, CR 603.6a / 603.2d / 614.13 — a blink prices its return's mints and entering copies** (`58b0c48`):
  `GameState::reentry_mint` (own ETB mints + entering-copy triggers) behind the flicker arm and a `Move` back onto
  the battlefield of a permanent (Airbender Ascension's exile-then-return `Seq`); `entering_copy_mint` compounds for a
  doubler (one model with `blink_copy_runs_away`); **`entering_copier_fires` counts Elesh Norn, Mother of Machines**
  (one more fire, none under an opponent's — the Panharmonicon-only walk read one Preston fire); the pod gate prices
  an optional blink-trigger target pick, so a pick with no safe alternative declines. The Mind Stone's end-step blink
  of a nontoken Exalted Sunborn went 62 -> 1,025 permanents (7 seats 32325 game 187, now decided).
  `pod::tests::cr_603_6a_a_blink_pick_that_feeds_an_entering_copier_under_doublers_is_gated`,
  `copy_pick::blink_tests::elesh_norn_doubles_an_entering_copiers_fires_on_a_blinked_doubler`.
- 🔎 **Read, legal:** Descent into Avernus all-lose draws (CR 104.4a; 32320 5s 126, 32322 2s 712 / 2s 2214 / 6s 131 /
  6s 434, 32323 4s 1743 / 7s 1616 / 7s 2435 / 7s 1452, 32325 5s 2933 / 6s 1088 — still nearly every draw); CR 104.4b
  mandatory loops: Polyraptor + Aether Flash (32322 3s 2910, 32325 7s 1108), Vigor shuffling back into a library
  milled by Altar of the Brood under Zellix (32322 5s 542, 32323 3s 436), Exquisite Blood + Enduring Tenacity on a
  Platinum Angel seat (32323 7s 70), Sanguine Bond + Exquisite Blood against a Wedding Ring seat (32325 7s 80),
  Archon of Sun's Grace under an unlocked Secret Arcade (every Pegasus an enchantment; FUZZ 32324 8s 198); 32321 7s 67
  (CONCEDE: Themberchaud's ETB at 8 life took both last seats); 32322 6s 2146 (decked seat, then three can't-lose
  seats at once); 32322 6s 1354 (action cap: 13 Abyssal Persecutors per seat, no out); 32323 8s 685 (board cap:
  Thalisse's mandatory end-step echo under Parallel Lives + Anointed Procession on a Ghostly Prison stall); 32323
  8s 2783 (Divine Intervention's printed draw); 32325 5s 2411 (combat all-lose); 32322 7s 2893 (Acidic Soil at 5
  and 3 life); FUZZ 32324 6s 963 (The Brothers' War III); FUZZ 32324 6s 179 (board cap: Hollowhenge Overlord's
  mandatory upkeep Wolf per creature token, 972 Wolves). Final binary: Descent into Avernus (32327 2s 304 / 5s 242,
  FUZZ 32328 5s 163 / 6s 116 / 7s 469); Worldspine Wurm shuffling back under Altar of the Brood + Zellix (32327 4s
  1117, CR 104.4b); Polyraptor's loop (32327 8s 899); FUZZ 32328 4s 205 (board cap: Scute Swarm's mandatory landfall
  under Ojer Taq + Parallel Lives beside Verdant Kraken, the 162nd's legal-growth shape).
- **Pods:** release 32320 (2..8 × 300), 32321 (`CRAB_POD_CONCEDE=20` × 300), 32322 / 32323 (× 3,000), 32324
  (`CRAB_POD_FUZZ=100` × 1,000), 32325 (× 3,000), 32326 (CONCEDE × 2,000), final binary 32327 (× 2,000) and 32328
  (FUZZ × 800) — 107,800 games, 0 panics, 41 undecided (0.04 %), every one read. Seed 32329 released. **Gates:**
  TODO's Commander NEXT line 5za.

## LANDED 2026-12-21 (Commander run, `modern_decks` hundred-seventy-third, `01WRuXc2n3` routine) — a drain loop, two Saga gates, permanent-spell copies, a populate, a "draw that many"

Claimed: pod seeds 32310-32319 and their findings; also 32330-32334 (final-binary confirmation).

- ✅ **Bot / pods, CR 104.4b — a cast that arms a drain loop against a can't-lose opponent is declined** (`0b09d85`,
  `loop_hazard::arms_drain_loop`, Commander seats): a mandatory "whenever you gain life, an opponent loses life"
  trigger (Vito, Sanguine Bond) beside a mandatory "whenever an opponent loses life, you gain life" one (Exquisite
  Blood, Bloodthirsty Conqueror) is a loop only a death ends; with a live opponent under Platinum Angel / Darksteel
  Angel the first life gained draws the game. The token probes can't see it (life moves every pass, nothing grows),
  so the pair is read structurally. Two finds: debug sweep 32315 seed 3237410 (6 seats, Vito at 639 life) and 32312
  8 seats 1701 (Sanguine Bond + Conqueror). `loop_hazard::tests::vito_beside_exquisite_blood_against_platinum_angel_is_a_loop`.
  💡 Open, same family: a seat already holding the pair when an opponent's Angel lands still draws on its next life
  gain (lifelink attack, a gain spell) — the gate only covers the arming cast.
- ✅ **Bot / pods, CR 614.13 / 714.3b — a Saga chapter that can copy only a doubler token compounds** (`6a710f7`,
  `GameState::saga_copy_mint`): Three Blind Mice entered on two lore counters under Doubling Season, so II fired
  beside I (targets chosen before I's Mouse existed) with only Doubling Season tokens to copy — 16, then 995 Doubling
  Seasons on turn 28 (3 seats 32316 game 1343). Each copy now joins the doubling count, held to
  `TOKEN_DOUBLER_CEILING`. Pools fixed / cube / sos / sealed identical (the estimate also feeds
  `effect_token_estimate`). `pod::tests::a_saga_copying_only_doubler_tokens_is_priced_as_compounding`.
- ✅ **Bot / pods, CR 707.10f — a permanent spell's cast-trigger copies are priced as entering tokens** (`9e0d670`,
  `token_blowup`): a cast minting nothing returned before any pricing, so Thought Vessel beside The Sixth Doctor under
  286 Twinning Staff tokens stacked 287 copies onto 886 permanents (5 seats 32316 game 649).
  `pod::tests::a_permanent_spell_s_cast_copies_count_as_entering_tokens`.
- ✅ **Bot / pods, CR 701.36 / 614.13 — a doubler copy beside a recurring populate with no plain creature token is a
  runaway** (`GameState::token_copy_is_runaway_doubler`: each step-trigger populate counts as one more copier, as
  Ocelot Pride does): Quasiduplicate's flashback on Ojer Taq beside Nesting Dovehawk and a Sakashima copy of it left
  only Ojer Taq tokens for the combat populates — 965 (4 seats 32330 game 1897).
  `pod::tests::a_doubler_copy_beside_a_recurring_populate_is_a_runaway`.
- ✅ **Bot / pods, CR 707.10f — a Saga's cast copies each run its chapters** (`44bf0a0`, `token_blowup`): the chapter
  mints were added once however many copies the cast got; City of Death under 64 The Sixth Doctor tokens (Quantum
  Misalignment under six Adrix and Nev) was 65 Sagas, 62 → 1,025 (6 seats 32330 game 2435, now decided).
  `pod::tests::a_saga_s_cast_copies_each_mint_its_chapters`.
- ✅ **Bot, CR 704.5b / 107.3 — a "may … draw that many" reads its amount off the suspended trigger** (`21e3316`,
  `may_draw_would_deck`, Commander games): the draw counter never looked inside `WithX` and counted a computed amount
  as one card, so Mister Negative swapped 109 life for 13 and drew 96 off its library; the deck-out beside its
  draw-punisher's kill drew a 5-seat pod (debug sweep 32317 seed 3235630).
  `bot::tests::a_may_draw_that_many_reads_its_amount_off_the_trigger`.
- **Closed as legal:** 32312 7 seats 1582 (Hulk triples its counters each upkeep under Shang-Chi, 182 → 546 → 1,650;
  an opponent's Evacuation bounced it under The Ooze); 32312 7 seats 758 and 8 seats 2014 (Hollowhenge Overlord —
  behind Ghostly Prison, and behind a symmetric Ensnaring Bridge at hand 0); every draw read was CR 104.4a (Descent
  into Avernus ×5, Themberchaud's ETB) or a CR 104.4b can't-lose stall.
- 💡 **Open (final-binary sweep 32330, unread past the board line):** 6 seats 2861 (641 Scute
  Swarms under four Doubling Seasons, a Rampaging Baloths landfall at the cap), 8 seats 2435 (six The Night of the
  Doctor, 68 Heroes' Podium, five Mondraks, two Ojer Taqs, 882 Soldiers — still caps after `44bf0a0`); 32333 8 seats
  (one board cap, unread).
- 💡 **Open:** debug sweep 32317 seed 3235348 (8 seats, turn-100 cap) — Extravagant Replication copied Paradox Haze
  each upkeep, and each Haze adds an upkeep (883 Hazes): the upkeep analogue of copying a doubler; the copy target
  pick should skip an extra-step grant under an upkeep copier. Niche (the seat had no creatures).
- **Gates:** see TODO's Commander NEXT 5x.

## LANDED 2026-12-20 (Commander run, `modern_decks` hundred-seventy-second, `01WRuXc3jc` routine) — one exhaustive target-walker list, six pod gates

Claimed: pod seeds 32300-32309 and their findings; the hundred-seventieth's open "an untargeted spell cast with a
`target` is accepted"; the hundred-sixty-ninth's open 32271 8 seats 926.

- ✅ **Engine, CR 115.1 / 601.2c — class: the two target walkers read one exhaustive list** (`5ebc642`).
  `requires_target`'s census and `target_filter_for_slot`'s slot walk each walked `Selector` and `Value` by hand with a
  catch-all arm and drifted (as Mudhole once did the other way): the census missed `CreaturesBlockedByThisTurn` (Glyph
  of Doom, Glyph of Reincarnation) and `GreatestManaValueControlledMatching` (Juxtapose). The bot reads
  `requires_target` to decide whether to pick targets, so it cast all three with none. `selector_parts` /
  `value_parts` (`effect/query.rs`) are exhaustive matches — a new variant stops compiling there. Census method:
  `dump_cards --ability-targets` rows with `requires 0, nested 1` (517, mostly modal roots and binders), the
  binders stripped from `--effects`' Debug — 21 rows, 3 real; after the change exactly those 3 rows move. New gate
  `target_walkers::every_body_naming_a_cast_time_target_requires_one` (spells / activated / loyalty; triggers skipped —
  an event-bound `Target(0)` is the damaged player, Orochi Soul-Reaver / Gonti). The Glyphs aim at a Wall creature.
- 💡 **Still open — the refusal itself.** The cast `target` also carries choices that are not targets in
  `requires_target`'s sense: gift promises (Wildfire Howl, Valley Rally, the gift_tdm casts), reflexive "when you do"
  picks (Foray of Orcs, Faebloom Trick), `MoveChosen` X picks (Divergent Equation), Reversal of Fortune, Season of the
  Burrow, Time Wipe, Silverquill Inquisitor's Mark — the 170th's failure list minus Glyph / Juxtapose. Classify which
  of those read the cast target (a `gift` field, a reflexive fallback), then `spell_has_no_target_slot` is one line.
- ✅ **Bot / pods, CR 603.6a — a fifth paid copy of an entry-listening host is declined** (`464a334`,
  `renewal_guard::token_copy_of_crowded_entry_listener`, Commander only): Springheart Nantuko on Kodama of the East
  Tree beside Sakashima made 14 Kodamas over 718 Scute Swarms, 6,703 Kodama asks (the 169th's 32271 8 seats 926: 367 s
  action cap → decided on turn 80 in 0.7 s).
- ✅ **Bot / pods, CR 603.3b — Sovereign Okinec Ahau's "power over base" attack counters feed the attack-mint
  estimate** (`9f80952`, `attack_counter_boost`): after Byrke it took Jacked Rabbit to ~445 power under Doubling Season,
  890 Rabbits in one swing with one opponent left at 48 life (32301 8 seats 2504 — now decided).
- ✅ **Bot / pods, CR 702.116a / 603.6a — myriad's copies are priced in the attack gate** (`9c57b16`, `81bb7ac`): the
  tapped view holds myriad's tapped copies (granted myriad too) before a "tapped creatures" mint, and the myriad token
  estimate adds each copy's own "when this enters" mint. Five attacking Aang and Katara with myriad beside four The
  Master, Multiplied made 15 copies, ~47 Allies each, 931 in all (32301 7 seats 654 — now decided). A duel makes no
  myriad copies.
- ✅ **Bot / pods, CR 603.7 / 707.2 — an entering copier waits out a flickered doubler's return** (`ead2f51`,
  `GameState::doubler_awaits_return` in `token_blowup`): Semester's End and Eerie Interlude exiled Exalted Sunborn to the
  end step, then Preston, the Vanisher was cast from the command zone; the end step made 11 Sunborns, then 846 Skyclave
  Apparitions (32301 8 seats 2626 — now decided).
- ✅ **Bot / pods, CR 603.2 — a cast permanent whose step trigger mints a quarter of the gate a turn is held**
  (`token_blowup`): Nesting Dovehawk's beginning-of-combat populate under nine Exalted Sunborns (copied by Orvar,
  Mirage Mockery and Quantum Misalignment) made 512 copies of a populating token a turn into an Authority of the
  Consuls seat at 556 life (32304 8 seats 63, board cap). `mint_trigger` priced only upkeep / own-ETB mints against
  the board; a per-turn step mint at `BOARD_GATE / 4` (`token_copy_of_runaway_minter`'s bound) now holds the cast.
  💡 The nine Sunborns themselves came from cast copies of a token doubler under Orvar — read, not fixed.
- **Gates:** see TODO's Commander NEXT 5y.

## LANDED 2026-12-20 (Commander run, `modern_decks` hundred-seventy-first, `01WRuXc3cD` routine) — a masked loop probe, a Saga copier, a target accessor, a combat counter projection, a mass return

Claimed: pod seeds 32290-32299 and their findings; the hundred-sixty-eighth's open 32264 7 seats 32 (Descendants'
Fury's yes beside Ganax, `answer_starts_loop`); the hundred-sixty-seventh's open 32254 8 seats 522 (City of Death's
forced copy of an Adrix token); the hundred-sixty-ninth's open `targets_repeat_minter` cast-variant family and 32275 4
seats 450 (`end_step_mint` vs a beginning-of-combat per-creature counter trigger still to come).

- ✅ **Bot / pods, CR 104.4b — a loop probe's decline world declines the same source's later asks**
  (`loop_hazard::declined_in_probe`, read by `decide_pending_policy`'s in-lookahead path): two Descendants' Fury
  triggers (two damaged players) were on the stack, and the decline probe let the second answer yes inside the
  probe, so "no" read as a loop too and the first yes went through — Draconic Visitor revealed beside Ganax drew
  32264 7 seats game 32 (now decided). `loop_hazard::tests::a_second_fury_trigger_does_not_mask_the_first_ones_loop`
  (fails on the old probe).
- ✅ **Bot / pods, CR 714.2 / 707.10f — a doubler cast's copies are priced against token-copying Saga chapters to
  come** (`multiplier_cast_copies_run_away`: each "copy target token you control" chapter above the Saga's lore count
  is one more copier pass, beside the end-step copier's one): The Sixth Doctor's copy of Adrix and Nev was the only
  non-Saga token City of Death IV-VI could take, 80 → 1,025 (32254 8 seats 522, now decided).
  `pod::tests::cr_714_2_a_doublers_cast_copy_under_a_token_copying_saga_is_a_runaway`.
- ✅ **Bot / pods, CR 601.2c — class: one `GameAction::targets()` accessor for every cast and activation**
  (`game/types.rs`): `targets_repeat_minter` read only `CastSpell` / `ActivateAbility` targets (the 169th's open
  family — a flashback / kicked / convoked cast at another seat's Polyraptor went unwatched); `token_blowup`'s
  hand-written 30-variant slot-1+ list now asks it too (behaviour-preserving). Left by design: ~30 `CastSpell`-only
  target reads in `bot.rs` scoring, each beside an enumerator that only builds `CastSpell` — widening them moves
  duel decisions. `loop_hazard::tests::a_flashback_cast_at_a_repeat_minter_is_watched`.
- ✅ **Bot / pods, CR 603.2 / 507.1 — the end-step mint gate fires the seat's combat counter triggers still to
  come** (`end_step_mint::precombat_counter_triggers`): The Earth Crystal cast precombat put no counter itself, so it
  priced as no growth while Loyal Guardian's lieutenant counter on ~125 Insects was still ahead of Iridescent
  Hornbeetle's end step. Before the seat's combat both probes resolve its beginning-of-combat `AddCounter` triggers.
  The Crystal is now held; 32275 4 seats 450 still board-caps at that end step on mandatory growth alone (Loyal
  Guardian under Doubling Season, combat deaths into Sengir and The Ooze) — read, legal.
  `end_step_mint::tests::a_counter_doubler_before_a_combat_counter_trigger_stops_at_the_board_gate`.
- ✅ **Bot, CR 603.6a — a "return all … from your graveyard" spell prices its entering mints together**
  (`GameState::mass_entry_mint`, shared by `effect_token_estimate`'s `Move`-onto-the-battlefield arm and a new
  `ReturnAllMatchingFromGraveyardToBattlefield` arm; the cast gate's allow-list takes the variant): Ascend from Avernus
  at X = 18 returned 28 Hare Apparents beside Delney, board cap in one resolution (5 seats 32293 game 1007, now
  decided). `eval::tests::cr_603_6a_ascend_from_avernus_prices_its_etb_mints_together`. ⚠ The gate is every seat's
  (duels too): the pools are the proof it moved nothing there.
- 🔎 **Read, legal:** 32290 4s 44, 32291 4s 927 / 6s 836 / 8s 437 / 8s 650, 32292 8s 698, 32293 8s 1401, 32297 6s 896, 32294 (CONCEDE)
  3s 121 / 5s 172 / 7s 297 / 8s 365 (Descent into Avernus all-lose draws, CR 104.4a — every draw of the run but four);
  32293 6s 1473 (commander damage and 42 life lost in one first-strike step); 32295 (`CRAB_POD_FUZZ=100`) 5s 228
  (Divine Intervention's printed draw) and 3s 364 (a fuzzed March of the Machines beside Pitiless Plunderer — each
  Treasure a 0/0 that dies into the next, a real CR 104.4b loop; the probe flags that cast in a scratch replay, so the
  swap was the fuzzer's); 32291 4s 1 (a combat all-lose); 32291 7s 145 (Arcbond on a ~300-power Ghalta, then the
  Arcbond seat's own Dawnsire trigger at 5 life — it chose the draw); 32292 2s 390 (Acidic Soil at 2 and 3 life);
  32290 8s 72 (Shang-Chi at ~900 counters left twice under The Ooze — no free choice minted it); 32291 8s 1477 (a
  pillowfort stall: Mirrormind Crown made every token a Nesting Dovehawk while the last opponent sat at 950 life
  behind Propaganda / Sphere of Safety; 79,115 actions, 152 s, board cap).
- 💡 **Open:** myriad's "you may" for a prompting seat (CR 702.116a: per-opponent; the engine declines only a
  runaway — needs a pausable per-opponent ask, client-only value); 32291 8s 1477's cost (each Soldier entering asks
  every Dovehawk's counter trigger — 36k passes a seat).
- **Pods:** release 32290 (2..8 × 300), 32291 / 32292 / 32293 (× 1,500), 32294 (`CRAB_POD_CONCEDE=20` × 600), 32295
  (`CRAB_POD_FUZZ=100` × 400), 32296 (`--a dflt` × 120), 32297 (final binary × 1,000) — 48,440 games, 0 panics, 21
  undecided (0.04 %). Seeds 32298-32299 released. **Gates:** TODO's Commander NEXT line 5x.

## LANDED 2026-12-20 (Commander run, `modern_decks` hundred-seventieth, `01WRuXc3Lw` routine) — a counter-doubling attack; the untargeted-cast check reverted

Claimed: the hundred-sixty-eighth's open "an untargeted spell cast with a `target` is accepted" (a missing `GameError`);
the hundred-sixty-eighth's open fuzzed 32263 7 seats 189 (Kalonian Hydra feeding Iridescent Hornbeetle's end-step mint);
pod seeds 32280-32289 and their findings.

- ↩️ **Reverted: Engine, CR 115.1 / 601.2c — refusing a target sent for an untargeted hand-cast instant or sorcery**
  (`6ea63dd`, reverted by `1f87538`). A Wrath of God cast with a stray permanent or player stores it, and the CR 608.2b
  resolution check fizzles the Wrath once that permanent leaves — still open. The check keyed on
  `Effect::requires_target()`, which **misses whole encoding families**: a `PlayerRef::Target(0)` inside `biggest(..)`
  (Juxtapose), `MoveChosen`'s targets (Divergent Equation), gift promises (Wildfire Howl, Valley Rally), Time Wipe,
  Glyph of Doom, Reversal of Fortune, Season of the Burrow, Faebloom Trick, Foray of Orcs, Silverquill Inquisitor's
  Mark — 12 suite failures outside core_rules, i.e. legal casts the bot makes. In the shared gate it was worse (28
  core_rules failures, pod digests moved): a permanent spell's cast target feeds its entry trigger (evoke, echo,
  detain, partner with), Spree / `ChooseModesCast` name targets per mode, and `half_spell_probe` carries the main
  face's effect. 💡 **Next step:** an exhaustive "does slot 0 exist" walker that agrees with
  `target_filter_for_slot_in_mode` *and* every resolver that reads `Target(0)` (the requires_target / target-filter
  family the Commander prompt names as one bug class) — then the refusal is one line. Animate Dead (an Aura with no
  `Attach` filter) is the same lead. Unreachable in self-play: the bot and UI send `None` for an untargeted spell.
- ✅ **Bot / pods, CR 508.1 / 603.2 — an attack trigger that grows the end-step mint past the gate is held**
  (`end_step_mint::trim_attacks_outgrowing`, after the land-return trim in the declaration pipeline): attack-trigger
  attackers are dropped, last first, while the probed declaration outgrows `BOARD_GATE`. Kalonian Hydra at 525
  counters doubled every creature's counters into Iridescent Hornbeetle's end step, 974 Insects (fuzzed 32263 7 seats
  189 — now decided, 81 turns). Commander seats with an end-step mint only.
- **Gates** (pods, `--bench` and pools on a binary that still carried `6ea63dd`; golden traces identical with and
  without it): core_rules 3,335 / 0 / 1; the engine lib's gate tests green; golden and pod digests identical;
  `--bench` 194,086 / 606.5 / 0 stalls byte-identical, `determinism ok` (308 games/s); pools fixed / cube / sos /
  sealed 499,324 / 751,390 / 463,388 / 1,065,888 identical. Release pods 32280 (2..8 × 500), 32281
  (`CRAB_POD_FUZZ=100` × 300), 32282 (× 3,000), 32283 (`CRAB_POD_CONCEDE=20` × 1,500) — 37,100 games, **0 panics**,
  11 undecided (0.03 %, all draws; 32280 6 seats 32 read: a CR 104.4a all-lose). Final tip (after the revert) 32284
  (2..8 × 1,000): 0 panics, 3 draws; `--bench` byte-identical. Seeds 32285-32289 released.

## LANDED 2026-12-20 (Commander run, `modern_decks` hundred-sixty-ninth, `01WRuXc5Cv` routine) — three pod gates, a cast-variant class

Claimed: pod seeds 32270-32279 and their findings. (The precon long pole's Generous Soul failure was the
hundred-sixty-eighth's, `311ca67`, landed concurrently — released.)

- ✅ **Bot / pods, CR 601.2 / 614.13 — a free-cast pick off a reveal is priced as the cast** (`token_blowup`'s
  `SubmitDecision(Cards([id]))` arm on a min-0 "… without paying its mana cost" `ChooseCards`): Cosmic Cube cast
  Second Harvest over three Adrix and Nev tokens (19 doublers), then Koma, Cosmos Serpent — 2^19 Coils at the next
  upkeep (32271 6 seats 1870; decides on turn 81). A gated decision answer now takes its decline
  (`accepted_optional_pick`) instead of an illegal pass; every other gate is false on a decision, so nothing else
  moved. `pod::tests::a_free_cast_pick_of_an_upkeep_minter_under_doublers_is_priced`.
- ✅ **Bot / pods, CR 601.2b — class: `token_blowup` priced 8 of the ~40 cast actions.** A kicked / convoked /
  delved / escaped / retraced / bargained / replicated … cast fell to `_ => return false`. Every cast of the card's
  own face now shares the zone-agnostic arm (split / adventure / omen / prototype / back-face / bestow / mutate casts
  stay out: their effect isn't the card's). `a_convoked_or_kicked_cast_is_priced_like_a_plain_cast`. The same shape in
  `loop_hazard::targets_repeat_minter` was closed by the hundred-seventy-first's `GameAction::targets()` (`7d35005`);
  left: `bot.rs`'s `action_x` / `with_x` size 8 shapes (X enumeration, bot-side).
- ✅ **Bot / pods, CR 714.2 / 714.3b — a Saga's chapter mints are priced at its cast** (`saga_copy_mint` in
  `token_blowup`): a convoked Of Herbs and Stewed Rabbit (III: a Halfling per Food) over 270 Foods under three
  doublers board-capped two turns later (32273 3 seats 1452; decides on turn 31).
  `a_saga_s_chapter_mint_is_priced_at_its_cast`.
- ✅ **Bot / pods, CR 702.49 / 733.2a — a seat's ninjutsus share the per-turn repeat cap** (`RepeatGuard::admit_named`):
  Ninjutsu is its own action and was never counted. Moon-Circuit Hacker and Mistblade Shinobi returned each other
  ~330 times in one declare-blockers step, each entry investigating under Academy Manufactor, its Treasure paying the
  next {U} (32274 7 seats 174; decides on turn 64). `cr_733_2a_a_seat_stops_ninjutsu_swaps_past_the_cap`.
- **Read, legal:** 32271 7 seats 2014 (Tomb Blade's punisher: the seat sacrificed a ~180-counter Big Mother Mouser
  rather than lose 1 life; its Robots + The Ooze's Mutagens under Doubling Season were 977 tokens — the option eval
  prices the tokens over the life, defensible); 32271 8 seats 2327 (a lock: Pariah's Shield on a Darksteel Plate
  creature soaks 653 Insects a turn while Hornbeetle grows the board); 32273 8 seats 1012 (Hollowhenge Overlord's
  upkeep doubling against an Authority of the Consuls seat at 326 life — the hundred-sixty-sixth's 422 shape).
- 💡 **Open:** 32271 8 seats 926 — Springheart Nantuko bestowed on Kodama of the East Tree beside Sakashima of a
  Thousand Faces (a real landfall combo): each land's "pay {1}{G}: copy the host" made 14 Kodamas over 718 Scute
  Swarms; 61,846 actions, 421 s, action cap before the board cap. 32275 4 seats 450 (`CRAB_POD_CONCEDE=20`) —
  The Earth Crystal cast precombat beside Doubling Season, then Loyal Guardian's mandatory beginning-of-combat
  lieutenant counter on ~125 Insects fed Iridescent Hornbeetle's end step (1,025 permanents): `end_step_mint` reads
  only counters already placed this turn, not a beginning-of-combat per-creature counter trigger still to come.
- **Gates:** see TODO's Commander NEXT 5w.

## LANDED 2026-12-20 (Commander run, `modern_decks` hundred-sixty-eighth, `01WRuXc3EW` routine) — a team pump, three loop shapes, a countered disturb

Claimed: pod seeds 32260-32269 and their findings; the hundred-sixty-sixth's open 32245 7 seats 1526 (Food / Treasure
board under Parallel Lives) and 32244 5 seats 1986 (three Abyssal Persecutors, action cap).

- ✅ **Bot / pods — a team pump that makes the precombat swing lethal is used first** (`lethal_swing::pick_pump_swing`):
  a "creatures you control get +X/+X until end of turn" activation or sorcery whose settled state passes
  `lethal_swing_first`. A seat on 299 Foods held Night of the Sweets' Revenge for 67 turns against one opponent at 104
  life and grew to the board cap (32245 7 seats 1526, now decided); also decides 32244 7 seats 135 (the 166th's
  unread Gyome / Greta Food board).
- ✅ **Engine / pods, CR 104.4b — a headless free cast at a Commander seat skips a loop-priming permanent**
  (`GameState::auto_free_cast_ok`, every `DeciderKind::Auto => true` free cast: Etali, Invasion of Alara, the re-offer
  loop, the energy cast, rebound / suspend): Etali, Primal Storm cast Marauding Raptor beside its controller's
  Polyraptor and the first blocker's damage drew a 6-seat pod (32260 6 seats 944).
- ✅ **Bot / pods, CR 104.4b — a death-fed table ping beside a damage-fed copier is a primed loop**
  (`loop_hazard::primed`): Last Laugh is probed as many times as the frailest Polyraptor takes to die; cast beside
  Polyraptor it board-capped a 6-seat pod at 565 Polyraptors and 3,223 pending pings (32261 6 seats 53).
- ✅ **Engine / pods, CR 303.4f — a trigger's graveyard-card target that loops is passed over**
  (`loop_hazard::trigger_target_loops` in `auto_target_for_trigger_xc`): Animate Dead's entry pick took Worldgorger
  Dragon every time with another creature card in a graveyard (the 165th's open, 32231 6 seats 1869's shape).
- ✅ **Engine, CR 711.8 / 702.160a — a spell countered or moved to a zone shows its front face and printed card**
  (`Effect::CounterSpellToZone` / `MoveSpellToZone`): Memory Lapse put a disturbed Generous Soul on its owner's
  library as the back face; the graveyard route already reverted transform and prototype, the hand / library / exile
  arms didn't. Caught by the pod debug invariant in the precon seat test (Falthis and Kydele, seed 0x1859);
  `cr_recent140::memory_lapse_on_a_disturbed_spell_tops_its_front_face` (`311ca67` — ⚠ the hundred-sixty-ninth's
  claimed precon long-pole failure; with it the sampled precon test runs clean here).
- 🔎 Read, legal: 32244 5 seats 1986 (a table-wide Abyssal Persecutor lock, no removal in reach); 32244 7 seats 2070
  (Dina + Exquisite Blood into an opponent's own Platinum Angel at −400, no removal: a CR 104.4b draw); 32260 4 seats
  679 (Chaos Warp revealed Polyraptor under its owner's Aether Flash — hidden information); CR 104.4a all-lose draws
  (the rest of 32260-32265's undecided). Pods: release 32260 (2..8 × 1,000), 32261 / 32264 (× 1,500), 32262 / 32265
  (`CRAB_POD_CONCEDE=20` × 600 / 500), 32263 (`CRAB_POD_FUZZ=100` × 400) — 38,500 games, 0 panics, 16 undecided
  (0.04 %: 14 draws, 2 board caps — one fixed); 32266 `--a dflt` × 150 (1,050 games, all decided); 32267-32269
  released. **Gates:** TODO's Commander NEXT line 5v.
- 💡 Open: **32264 7 seats 32** (a CR 104.4b draw with three seats alive: Descendants' Fury's "you may sacrifice one
  of them" — answered yes at p4 — revealed Draconic Visitor beside Ganax, Astral Hunter, every Treasure a Dragon;
  `answer_starts_loop` should have probed the yes — find why it didn't: the `MayBody` path, the `ChooseCards`
  sacrifice pick inside the probe, or a library the probe can't see); fuzzed 32263 7 seats 189 (Kalonian Hydra at 525
  counters feeds Iridescent Hornbeetle's end-step mint, 974 Insects — the attack gate doesn't price `end_step_mint`
  for an attack trigger's counters — ✅ the 170th's `bc1806b`); an untargeted spell cast
  with a `target` is accepted and an Aura spell then fizzles on a graveyard target (Animate Dead with
  `target: Some(card)` goes to the graveyard; the bot and UI send `None` — ✅ the 170th's `6ea63dd` refuses it).

## LANDED 2026-12-20 (Commander run, `modern_decks` hundred-sixty-seventh, `01WRuXcuqE` routine) — CR 603.3b, three pod gates

Claimed: CR 603.3b for a prompting seat's declaration attack triggers; pod seeds 32250-32259 and their findings; the
hundred-sixty-second's open 32207 8 seats 578.

- ✅ **Engine, CR 603.3b — a prompting attacker orders its declaration's attack triggers** (`game/declare_trigger_order.rs`,
  `ResumeContext::StackTriggerOrder`): nobody receives priority before they are all placed, so one `OrderTriggers` ask
  permutes the seat's block above the declaration's stack base once its target picks and the prompt backlog settle
  (posed from the declaration or the state-based sweep). 🟡 Commander / Brawl only: ⚠ **the simulator's duel seats
  prompt** — ungated, the ask moved the golden digests (+2 actions on seed 1, winners and turns unchanged). Flip with a
  net retrain beside CR 117.3c and rebound. `cr_recent150::cr_603_3b_*`.
- ✅ **Bot / pods, CR 701.66a / 605.1a — a payment that sacrifices a returning land prices its landfall**
  (`server/land_return_gate.rs`): 32207 8 seats 578's lands "came another way" — Evendo Brushrazer's "{T}, Sacrifice a
  land: Add {R}{R}" paid a Ghostly Prison tax and a Rockalanche flashback by sacrificing earthbent lands, each came back
  and fired 395 Scute Swarms (790 copies a declaration). The pod's action gate probes a cast / activation (or reads the
  bot's settled state); the declaration trims attackers by a binary search over the prefix. Pre-check: a commander seat,
  a landfall fan-out, a pending `WhenCardLeavesBattlefield` return of one of its lands. 578 decides (107 turns).
- ✅ **Bot / pods, CR 707.2 / 111.1 — a token copy of a land prices its landfall fan-out** (`effect_land_entry_estimate`:
  `CreateTokenCopyOf` of a land, scaled by the doublers; `ForEach` binds each entity as the body's trigger source):
  Second Harvest copied twelve Forest Dryads under Parallel Lives beside 448 Scute Swarms, 4,096 copies (32250 6 seats
  713). It decides (66 turns).
- ✅ **Bot / pods, CR 603.2 / 614.13 — the end-step gate prices every end-step token mint** (`server/end_step_mint.rs`:
  any `CreateToken` / `CreateTokenCopyOf` in a seat's end-step trigger, not only "per +1/+1 counter put"): a Spark Double
  copy of Adrix and Nev (a fourth token doubler) took Ocelot Pride's end step ("a Cat, then a copy of each token that
  entered this turn") from 47 permanents to 1,025 (32254 3 seats 736 and 6 seats 736 — same deck). Both decide.
- 💡 **Open: 32254 8 seats 522** — The Sixth Doctor's mandatory copy of an Adrix and Nev cast made a token Adrix, and City
  of Death's later chapters ("a token copy of target non-Saga token you control") were *forced* onto Adrix tokens (the
  only legal targets): 80 → 1,025. The copy pick already drops compounding doublers (`token_copy_nonlegend_targets`);
  the free choice was the Adrix cast under The Sixth Doctor with chapters left on a token-copying Saga. Unclaimed.
- **Gates:** pools fixed / cube / sos / sealed 499,324 / 751,390 / 463,388 / 1,065,888 and `--bench` 194,086 / 606.5 /
  0 stalls identical, `determinism ok`; golden and pod digests identical; core_rules 3,329 / 0 strict, engine lib
  1,444 / 0. Release pods: 32250 (2..8 × 1,000, pre-gate binary), 32251 (× 1,000), 32252 (`CRAB_POD_CONCEDE=20` ×
  1,000) — 21,000 games, **0 panics**, undecided 9 (0.04 %): 7 simultaneous-loss draws (CR 104.4a; 32250 4s 736 and 7s
  662 read), 32250 6s 713 (fixed above). Later binaries: 32253 (`--a dflt` + `CRAB_POD_FUZZ=100` × 500), 32254 (×
  2,000), 32255 (final binary × 1,000) — 24,500 more games, **0 panics**; 32253 5s 417 read (Altar of the Brood mills
  Vigor, Vigor shuffles itself back, Zellix makes a Horror: a genuine mandatory loop, CR 104.4b); 32254's three board
  caps read (two fixed above, 8s 522 open). Workspace clippy (`--exclude crabomination_client --all-targets`, 102 min
  cold under a sweep) 0; full suite 31,218 / 0 / 16 strict (511 s, precon long pole excluded); release-fast typecheck
  clean. Seeds 32256-32259 released.

## LANDED 2026-12-20 (Commander run, `modern_decks` hundred-sixty-sixth, `01WRuXc38p` routine) — a twin's delayed sacrifice, seven pod gates

Claimed: pod seeds 32240-32249 and their findings; the hundred-sixty-fourth's open 32222 7 seats 422 (Nadier +
Hollowhenge Overlord); the hundred-sixty-third's unread 32211 6 seats 3838 (Darksteel Angels action cap).

- ✅ **Engine, CR 614.13 — a doubled token's delayed "sacrifice / exile it" binds every twin** (`Effect::DelayUntil`,
  `delayed::names_last_created_token`): the plain form bound only `last_created_token`, so Kiki-Jiki, Reflection of
  Kiki-Jiki, Splinter Twin and nine other "copy … sacrifice (exile) it at the next end step" cards kept all but one
  twin under a doubler (the capture form already fanned). Reflection under Exalted Sunborn: 68 Sunborns (32240 6
  seats 103). `modern::dropped_riders::cr_614_13_a_doubled_kiki_copy_sacrifices_every_twin`.
- ✅ **Bot / pods, CR 104.4b — the primed-loop probe skips step / turn triggers** (`loop_hazard::primed`): an
  end-step mint fires once and never off its own result; Iridescent Hornbeetle under Doubling Season minted to the
  cap in every candidate's probe (32240 6 seats 632: 244 s → 0.2 s) and read the counters' action as a loop.
- ✅ **Bot / pods, CR 603.2 — an action is priced by the end-step per-counter mint it grows**
  (`server/end_step_mint.rs`, in the pod action gate): settles the action, drains, holds it when Hornbeetle's
  pending Insects pass the board gate (Chatterfang's Squirrel sacrifices under Mazirek: 972 Insects, 32240 8 seats
  263). The cast-trigger estimate (`cast_counter_mint_estimate`) saw only Defiler-style cast triggers.
- ✅ **Bot / pods, CR 614.13 — a spell at a doubler counts every cast-target copier** (`token_blowup`,
  `cast_copies_compound`): the Duplimancy branch matched only `CastSpellTarget` and priced one copy; Orvar's
  "copy one of those" reads `TakeGreatestManaValue(AllCastSpellTargets)`. Quasiduplicate on Mondrak beside two
  Mondraks and three Orvars: 11 Mondraks, 735 Knights (32241 4 seats 2607). Also an Aura that copies its host
  (Followed Footsteps) is held off a doubler, Equip's twin.
- ✅ **Bot / pods, CR 104.4b — the loop gate probes a card the action targets in another seat's zones**
  (`targets_repeat_minter`): Reanimate on an opponent's Polyraptor beside their Aether Flash (32244 8 seats 1783).
- ✅ **Bot / pods, CR 704.5a — the default opponent skips a seat whose zero-life loss is waived**
  (`hostile_opponent_score`): HYDRA Assault Robot pinged Soul Echo's seat at -191 for each Treasure Malcolm minted
  (32244 8 seats 1837, a CR 104.4b draw).
- ✅ **Bot / pods, CR 603.10a — counters on any creature under The Ooze are priced** (`counter_mint_runs_away`
  reads the controller's per-counter leave watchers, not only the target's own): 984 Mutagens off Mutagen Man
  (32244 4 seats 2603).
- 🔎 Read, legal: 32222 7 seats 422 (one Hollowhenge Overlord doubling Wolves each upkeep under Ghostly Prison —
  closes the hundred-sixty-fourth's lead); 32211 6 seats 3838 (33 Darksteel Angels vs a hexproof one, two
  indestructible can't-lose seats, no answer in either library); 32241 7 seats 509 (Peacekeeper + Uba Mask, 691
  turns, a no-progress draw); 32241 7 seats 858 (Eloise + March of the Machines primed while Marionette Master was
  the payoff — the probe read a win — then Marionette died attacking: a CR 104.4b draw); 32245 7 seats 2904 (Dina +
  Exquisite Blood into Platinum Angel); 32244 8 seats 305 (Divine Intervention); 32243 2 / 5 seats (fuzzed play
  started Harmonic Prodigy / Ganax loops); 32244 5 seats 1986 (p0's three Abyssal Persecutors and p3's one: no seat
  can lose, `no_win.locked` spends the budget by design). Simultaneous-loss draws: the rest.
- 💡 Open: **32245 7 seats 1526** (Food / Treasure board under Parallel Lives, Nuka-Cola, Peregrin Took, Ninja
  Pizza: batches of +10 permanents per attack-step trigger round, Teething Wurmlet ordering, 1,005 at turn 67);
  32244 7 seats 135 (Gyome / Greta / Doubling Season Food board, unread); 32244 7 seats 2070 (Platinum Angel at -400, a no-progress draw).
- **Gates:** see TODO's Commander NEXT line 5t (suite 31,196 / 0 / 15; clippy 0; pools and `--bench` identical;
  105,000 release pod games, 0 panics). Open slow game: 32246 6 seats 160 (698 s, Scute Swarm + Avenger of Zendikar).

## LANDED 2026-12-20 (Commander run, `modern_decks` hundred-sixty-fifth, `01WRuXc5xb` routine) — myriad, a frozen table, two loop shapes

Claimed: pod seeds 32230-32239 and their findings; the hundred-sixty-first's unread 32191 5 seats 635.

- ✅ **Bot / pods, CR 702.116a — a doubler's own myriad is a self-copy** (`combat_copies_attacker`): Auton Soldier
  and Sakashima as Bard, King of Dale each carried myriad; the first minted 8 Bards, the second under them 2^11 —
  924 Bards, a board cap (32191 5 seats 635; decides). Counted only with a second opponent alive. ⚠ The myriad
  *estimate* still compounds per opponent, but the tokens enter together (Scryfall ruling: "The token creatures all
  enter the battlefield at the same time"); it over-prices on the safe side, and the sacred
  `cr_702_116a_a_myriad_copy_of_a_tripler_compounds` pins it — left. 🟡 Myriad's "you may" is still dropped by the
  engine (`turtle_power.rs` always creates).
- ✅ **Bot / pods, CR 603.2d — past the board gate the attack trim bounds growth by half the room left**
  (`board_bound_attacks`): one table-wide "deals combat damage to a player" mint priced each hit at a token, and on a
  board already past `BOARD_GATE` that one token dropped *every seat's* attackers — a 769-Scute seat under Verdant
  Kraken froze the table's combat from turn 54 to 108 (32231 7 seats 2072: 228,694 actions, 192 s → 7,959 actions,
  1.4 s). Same class as the 141st's "a mintless death never trims".
- ✅ **Bot / pods, CR 104.4b — the loop probe sees a Worldgorger cycle** (`loop_hazard.rs`): Animate Dead on a lone
  Worldgorger Dragon loops with no token and no growth, so neither the gate nor the verdict saw it (32231 6 seats
  1869 drew on turn 23). The gate opens for an `ExileReturnIsLeaveTrigger` card in reach, and a probe that returns to
  one state after a resolution twice reads as a loop (`PROBE_REPEATS`). 💡 Open, same shape: the returning Aura's
  re-entry auto-picks the Dragon again even with another creature card in a graveyard (CR 303.4f lets its owner
  choose) — the probe now keeps the bot from casting into it, but the auto pick is the loop.
- ✅ **Bot / pods, CR 104.4b — an entering spell copier beside a permanent copier** (`spell_copy_loop_in_reach`):
  Replication Technique demonstrated on Naru Meha under Twinning Staff stacked 512 copies (32232 8 seats 938).
- Read as legal: Abyssal Persecutor locks with every library empty (32230 7 seats 74), CR 104.4a all-lose draws (most
  of 32231's undecided), Altar of the Brood + Zellix (32231 7 seats 1358, the 157th's shape), Platinum Angel ×2 under
  a drain (32231 6 seats 2708). 💡 Open, unread: 32232 4 seats 2749 (107 s, board cap: 814 Saprolings + 178 Treefolk
  under Parallel Lives, 747 Sapling Nursery triggers stacked).

## LANDED 2026-12-20 (Commander run, `modern_decks` hundred-sixty-fourth, `01WRuXc53M` routine) — five pod gates

Claimed: pod seeds 32220-32229 and their findings; the hundred-sixty-first's open Doppelgang (32195 8 seats 833, X×X
copies of ETB-triggerers) and unread 32196 5 seats 806 (Academy Manufactor under Anointed Procession); the
hundred-sixty-second's open half of Zagorka (opponents' `AnyPlayerMayAccept` Sanctum on a Scute board).

- ✅ **Bot / pods, CR 603.6a — the cast gate prices a token batch's entry triggers** (`game/entry_load.rs`,
  `token_entry_trigger_load`): a Doppelgang for X 20 on a Selvala board made 21 Selvalas each hearing ~400 entries,
  4,036 triggers to the stack bound (32195 8 seats 833); the token count was in bounds. A cast whose tokens' listener
  load (the board's, plus each token copy of a listener hearing its own batch) passes `MAX_STACK_ITEMS / 2` is held.
- ✅ **Bot / pods, CR 111.1 — Zagorka's offer is priced on the asked seat** (`may_body_passes_board_gate(state,
  seat)`): `find_maydo_body` matched only `MayDo`-family prompts, so an `AnyPlayerMayAccept` offer was never
  screened; it is now found by its prompt and priced for the seat answering.
- ✅ **Engine, CR 702.116a — myriad's "you may" declines a runaway copy** (`turtle_power.rs`, `optional`): Auton
  Soldier as Bard, King of Dale (a token doubler) made each myriad copy one more doubler; the second trigger minted
  924 (32191 5 seats 635, the 161st's "Sakashima-as-Bard"). Projected from the doublings before the trigger (CR
  614.16: sized once — the sacred `cr_614_16_myriad_copies_of_a_doubler_are_sized_once` caught a per-opponent
  re-read). Myriad can't fire in a duel.
- ✅ **Bot / pods, CR 715.3a — a token copy of a Saga is priced with its chapters** (`saga_copy_mint`): Romana II
  copied City of Death tokens under four Adrix and Nev, 16 Treasures a copy then five copies of 16 (32222 7 seats 60:
  354 City of Death, 525 Treasures).
- ✅ **Bot / pods, CR 702.82a — a devour's free run prices the per-counter mint it feeds** (`counter_fed_mint`, in
  `SacrificeAnyNumber`'s board gate): Mycoloth devoured ~50 tokens under Doubling Season + Parallel Lives, 211
  counters, 844 Saprolings at its upkeep (32224 8 seats 275).
- Gates: full suite 31,181 / 0 / 15 strict at `6e288ed` (512 s; precon long pole excluded; golden traces identical); workspace clippy (`--exclude crabomination_client --all-targets`) 0 (75 min cold, after one fix: a const assertion in the new `entry_load` test); release-fast typecheck clean; pools fixed / cube / sos / sealed 499,324 / 751,390 / 463,388 / 1,065,888 identical at every binary (five builds); `--bench` 194,086 / 606.5 / 0 stalls byte-identical, `determinism ok`, throughput pairs base/tip 179.8k/176.9k and 171.2k/174.3k (noise); release pods 32220 (2..8 × 400), 32221 (× 600), 32222 / 32223 (× 1,000), 32224 (× 2,000), 32225 (`CRAB_POD_CONCEDE=20` × 1,000), 32226 (`CRAB_POD_FUZZ=100` × 500) — 47,700 games, 0 panics, 22 undecided (0.05 %: simultaneous losses; caps 32222 7 seats 60 and 32224 8 seats 275 fixed, 32222 7 seats 422 (Nadier) and fuzzed 32226 4 seats 465 open).
- 🔎 Read: 32226 4 seats 465 (`CRAB_POD_FUZZ=100`: Rise from the Tides under Thousand-Year Storm, fuzzed play) left.
  32196 5 seats 806 decides at this tip (a later run's fix). 32220 7 seats 180, 32222 ×6 and 32223 ×2 draws
  are simultaneous losses. 💡 Open: **32222 7 seats 422** — Nadier, Agent of the Duskenel + Hollowhenge Overlord,
  980 Wolves (the hundred-sixty-third's Nadier claim; left to them).

## LANDED 2026-12-20 (Commander run, `modern_decks` hundred-sixty-third, `01WRuXc3zL` routine) — eight pod gates, a token-copier loop

Claimed: pod seeds 32210-32219 and their findings; the hundred-sixtieth's open Nadier lead (32183 6 seats 587).

- ✅ **Engine, CR 733.2a / 111.1 — token copiers share the copier-repeat stop** (`copy_loop.rs`): Replication
  Technique's copy aimed at Naru Meha made a fresh Naru token whose ETB copied the original again, the legend rule
  taking the token (7 seats 32213 game 592, 105,523 actions). `cr_recent118::cr_733_2a_token_copiers_share_the_stop`.
- ✅ **Gates (all pods-observable, pools identical):** Nadier's power-counted leave mint — counters on it are held
  near the gate (`counter_mint_runs_away`, `copy_pick::counter_safe_targets`, the pod action gate) and
  `sacrifice_token_estimate` prices a SelfSource `PermanentLeavesBattlefield` mint (32183 6 seats 587); a token copy
  of a trigger doubler (`trigger_doubler_copy_runs_away`; `doubles_triggers` adds Veyran's cast doubler and the
  death / leave doublers — Vesuvan Duplimancy on Veyran, 32211 2 seats 670); a doubler copy beside a token copier
  counts the copier's copies (Irenicus's Vile Duplication on Ojer Taq under five Ocelot Prides, 32211 4 seats 2535);
  `you_attack_token_estimate` prices each fire (Rabble Rousing copies under a legendary-trigger doubler, 32211 6
  seats 3946); past the gate a paid activation under a "whenever you sacrifice" mint is passed (Quina + Ninja Pizza's
  Foods + Nuka-Cola, 32211 7 seats 1324); a zero-cost `MayPayBy` whose else mints for another seat is paid on a
  crowded board, even past `OPTIONAL_LOOP_CAP` (Charismatic Conqueror, 32213 8 seats 3472); the sim-priced defensive
  removal probes `4096 / board` candidates from `BOARD_GATE / 8` (`--a dflt` 32214 3 seats 401: 1,737 → 780 s; 💡 still slow — gdb samples sit in `run_combat_window` → token mints → `gather_continuous_effects` per permanent, O(n²) layers on a ~300-permanent board).
- **Gates:** full suite 31,177 / 0 / 15 strict; clippy `-p crabomination --lib --tests` 0; release-fast typecheck clean;
  pools identical at five binaries; `--bench` 194,086 / 606.5 / 0 stalls identical, determinism ok; release pods
  32210-32215 (~133,000 games): 0 panics. Seeds 32216-32219 released.
- 💡 Open: 32215 7 seats (one action cap among games 1920 / 255 / 513, unread); 32211 6 seats 3838 (action cap at turn 94: 33 Darksteel Angels and Propaganda, unread); 32211 7 seats
  1827 (399 Dragons, a draw); the `--a dflt` sweep 32214 stopped after 4 seats (worker restart).

## LANDED 2026-12-20 (Commander run, `modern_decks` hundred-sixty-second, `01WRuXc2JV` routine) — rebound as a cast, a legend-keep loop

Claimed: pod seeds 32200-32209 and their findings; the hundred-fifty-ninth's open "rebound compounds a doubler copy"
(CR 702.88a: rebound becomes the optional free cast from exile it is, not a re-run of the effect); the hundred-sixtieth's
unread 32184 7 seats 2056 (end-step triggers of a departed source growing x2-3 an end step).

- ✅ **Engine, CR 702.88a — rebound's upkeep trigger is an optional free cast from exile** (`game/rebound.rs`,
  `Effect::CastReboundSourceFree`): it re-ran the effect (no cast, no "whenever you cast", nothing to counter, no
  decline, the card exiled for ever). Cast from exile it goes to the graveyard; declined it stays exiled; the
  board-bound gate and the `CastFree` ask are shared with suspend (`offer_free_cast_from_exile`). 🟡 **Commander /
  Brawl only** (`commander_game()`): Ephemerate, Staggershock, Distortion Strike and Faithless Salvaging are in the
  frozen cube — drop the branch at the next retrain (TODO's frozen pile). Census of every other "cast" site that
  could be a re-run (`definition.effect.clone()` callers): clean.
- ✅ **Bot / pods, CR 704.5j — the headless legend keep** (`legend_keep_default`): cards held in exile "until it
  leaves" count as board state, and in a Commander game a tie keeps the nontoken card over a token copy (ungated it
  moved the frozen SOS pools — Quandrix, the Proof's copies — so duels keep newest until the retrain). Preston, the Vanisher's 0/1 copy
  of a returned Abdel Adrian won as the newest id; the card went to the graveyard, Karmic Guide returned it, Preston
  copied it again — 1,745 legend-rule collisions on one turn, the 6,000-play cap (32201 6 seats 581; decides now).
- ✅ **Bot / pods, CR 111.1 — a resolving "you may" that makes a land token prices the landfall fan-out**
  (`may_body_passes_board_gate`, the cast gates' lands × landfall term): Zagorka, Mother of Sanctum's Sanctum on a
  Scute Swarm board under doublers. ⚠ It does **not** decide 32201 7 seats 1870 (`e5165ed`'s message says it does):
  the Sanctums there were taken at ~120 permanents, under the gate, and the cap is Verdant Kraken's *mandatory*
  Forest Tentacle at every upkeep, x8 under Adrix and Nev + Parallel Lives + Primal Vigor, each firing ~500 Scute
  Swarms — legal growth (`CRAB_POD_TRACE=5300`). The opponents' half (`AnyPlayerMayAccept` on the asked seat's
  board) is the hundred-sixty-fourth's (`8951720`).
- ✅ **Cards (residual-free decks 6,210 → 6,212):** Scheming Fence pays its borrowed abilities with mana of any color
  (`ability_spend_kind`'s `any_color`, CR 609.4b); Suppression Ray's paid {E} stuns that many tapped creatures
  (`PayAnyEnergy` → `ChooseSomeAmong` over the untapped ones, stunned just before the tap); Strongbox Raider's doc.
- 🔎 Read: **32184 7 seats 2056 is legal exponential growth** — Ochre Jelly's split under p4's Doubling Season with
  p5's Elesh Norn, Grand Cenobite out: each 2-counter copy enters a 0/0, dies "with two or more", and its delayed
  end-step trigger makes two copies (CR 122.6 / 614.1c); no engine bug. 32174 8 seats 13 decides at this tip.
  32201 7 seats 1181: two Darksteel Angel can't-lose seats and a decked one, a legal draw.
- **Gates:** full suite 31,169 / 0 / 15 strict at `e5165ed`; `--bench` 194,086 / 606.5 / 0 stalls byte-identical,
  determinism ok; pools fixed / cube / sos / sealed 499,324 / 751,390 / 463,388 / 1,065,888 identical at the tip
  (rebound alone checked too); golden traces identical, pod digests moved by rebound alone (stash-verified). Release
  pods 32200-32207 (84,000 games, 2..8 seats, incl. `CRAB_POD_CONCEDE=20` on 32202 / 32206): **0 panics**; undecided
  ~0.05 % — CR 104.4 draws, 581 (fixed), and legal growth: 1870 (Verdant Kraken), 32205 3 seats 445 (two Toxrills
  under a symmetric Primal Vigor + Revel in Riches), 32207 4 seats 663 (64 Ondu Spiritdancers × 64 Myrkul tokens, the
  4,096-trigger bound). 💡 Open: 32207 8 seats 578 (100 turns) — p6's 775 Scute Swarms (no doubler) passed the cap although
  `land_drop_fits_board` gates land plays: the stack holds Toph, Hardheaded Teacher ×3 and Springheart Nantuko
  triggers (Earthbender Ascension, Spelunking, Valakut Exploration on board) — find the land-entry path that skips the
  landfall gate. Seeds 32208-32209 released.
  Workspace clippy (`--exclude crabomination_client --all-targets`, 116 min cold): one concurrent `clone_on_copy`
  (`server/copy_pick.rs`), fixed; release-fast typecheck clean.

## LANDED 2026-12-20 (Commander run, `modern_decks` hundred-sixty-first, `01WRuXc2Li` routine) — a once-a-turn attack trigger, a third seat's lock, seven gates

Claimed: pod seeds 32190-32199 and their findings; the hundred-fifty-eighth's open "stacked same-name permanent spells
under-price each other" (Thrumming Stone's Hare Apparent ripple, 32161 3 seats 1550); the 157th's open 32155 6 seats
2521 (Emeria under Preston); the 160th's open Abyssal Persecutor ×3 action cap (32183 4 seats 301).

- ✅ **Engine, CR 603.3d — "whenever you attack … for the first time each turn" fires once a turn.** The `YouAttack`
  walk (`combat.rs`) ignored `EventSpec::once_per_turn`: Desert Were-Worm untapped its attackers and added a combat
  at every combat — an endless turn the progress watch called a draw (5 seats 32191 game 2937, 10,985 actions).
  Keyed after the filter, as the other attack walks (`cmdr_edhrec23::desert_were_worm_extra_combat_at_twelve_power`).
  Only Were-Worm carries the flag on a `YouAttack` today.
- ✅ **Bot, CR 104.3d — a third seat's Abyssal Persecutor keeping a losing seat in is a lock** (`pick_break_win_lock`);
  "losing" includes an armed empty-library draw and ten poison, and a bot whose own loss waits on a lock leaves it
  (`cr_recent150::cr_104_3d_the_bot_answers_a_third_seats_persecutor_unless_it_shields_it`). 32183 4 seats 301 still
  caps: no seat draws removal in time (p3 is decked and shielded) — read, legal.
- ✅ **Gates, CR 405.5 — stacked permanent spells count the ones resolving first** (`stacked_permanent_count_mint`,
  `runaway_copy.rs`, fed by `pending_stack_tokens_uncached`): closes the 158th's Thrumming Stone / Hare Apparent lead
  for an ETB `CreateToken` counting matching permanents you control.
- ✅ **Gates, CR 614.13 — a creature card put onto the battlefield is priced under entering-copy triggers**
  (`entering_copy_mint`; `blink_copy_runs_away`'s copier count shared as `entering_copier_fires`): Emeria's upkeep
  return under Preston and eleven Exalted Sunborns — 32155 6 seats 2521 now decides.
- ✅ **Gates, CR 603.3b — a power-counted attack mint reads counter doublings that resolve first**
  (`attack_counter_boost`): Jacked Rabbit under Byrke, Doubling Season and Branching Evolution, 980 Rabbits (6 seats
  32191 game 2728, now decided).
- ✅ **Bot, CR 614.13 — a disturbed copying Aura skips a doubler host** (`copying_aura_host` takes the cast face):
  Mirrorhall Mimic's Ghastly Mimicry on an opponent's Mondrak, 932 Mondraks (7 seats 32191 game 2211).
- ✅ **Bot, CR 614.13 — a paid copy of an Aura's host is a copy of a doubler** (`copied_object`'s `AttachedTo(This)`):
  Springheart Nantuko on Bard, King of Dale (5 seats 32191 game 635); and **renewal_guard's twin now asks
  `token_copy_is_runaway_doubler`** — it priced a copy of a creature tripler untripled (Cadric's copy of Ojer Taq under
  Mondrak, then Determined Iteration's populate: 1,000 Ojer Taqs, 4 seats 32194 game 1444).
- ✅ **Gates, CR 111.1 — land tokens price their landfall fan-out** (`effect_land_entry_estimate`'s `CreateToken`
  arm): Awaken the Woods for X 14 under 830 Scute Swarms, 4,096 stacked copies (6 seats 32194 game 1176).
- 💡 Open: 32191 5 seats 635 still caps — a Sakashima-as-Bard attack trigger (source named "Bard, King of Dale")
  mints ~924 Bards at t58; unread which ability it is. 32183 6 seats 587 (Nadier's leave mint at ~480 power, Death's
  Presence counters aimed at Nadier; the death was a forced Grave Pact sacrifice) — unaddressed: the gate would be a
  counter-target pick away from a power-scaled leave minter.
- 💡 Open: **a mass mint's entry-trigger load is unpriced** — Doppelgang for X ≈ 20 copied Selvala, Prime Speaker
  Zegana, Tishana and Whirlpool Warrior twenty times each, and every copy's "whenever another creature enters"
  fired for every other copy: 4,036 Selvala triggers, the stack bound (8 seats 32195 game 833; board only 466). The
  cast gate prices the 400 tokens against `BOARD_GATE`, not their triggers against `MAX_STACK_ITEMS`
  (`combat_hit_load` is the attack-side shape).
- 🔎 Read, legal: 32194 4 seats 1009 / 6 seats 1284 (Zellix + Altar of the Brood, a mandatory mill loop, as the
  157th's 32113 5 seats 479); 32194 8 seats 2816 (Worldspine Wurm + Syr Konrad, as the 158th's 32166 6 seats 887);
  32191 3 seats 901 and the other draws sampled: simultaneous losses.

- Gates: full suite 31,163 / 0 / 15 strict at `a70f8dc` (868 s run under a concurrent pod sweep; precon long pole excluded; golden traces identical); release-fast typecheck clean; clippy `-p crabomination -p crabomination_tests --all-targets` at the merged tip `f606d12`: 0 warnings (95 min cold); pools fixed / cube / sos / sealed 499,324 / 751,390 / 463,388 / 1,065,888 identical at every binary (three builds); `--bench` 194,086 / 606.5 / 0 stalls byte-identical, `determinism ok`; release pods 32190 (2..8 × 1,000), 32191 (× 5,000), 32192 (`CRAB_POD_CONCEDE=20` × 2,000), 32193 (`CRAB_POD_FUZZ=100` × 1,000), 32194 / 32195 (× 3,000), 32196 (× 2,000), 32197 (CONCEDE=20 × 1,000) — 126,000 games, 0 panics, 70 undecided (0.06 %: simultaneous losses, read loops, seven board caps — five fixed, 32195 8 seats 833 (Doppelgang) and 32196 5 seats 806 (an Academy Manufactor Food / Clue / Treasure board under Anointed Procession, unread) open). **Next seed: claim past 32199** (32198-32199 released).

## Follow-ups noticed, May to June 2026 — retired 2026-12-27

1,300 lines of cards and primitives "deferred this run". All 432 cards they name are in the catalog, and every card's
rulings have been read since; what is still open about a card is in `INCOMPLETE_CARDS.md`. Text: `git show 6736ea3b:ENGINE_BACKLOG.md`.

## Rollback / Undo — Phases 0 and 1 (moved verbatim from TODO, 2026-12-21)

Seeded serialized `GameState.rng` behind every "at random" (undo cannot
re-roll a shuffle; replay is bit-exact); persisted-history serde fidelity is
still gated on the `CardInstanceWire` dropped-fields fix and the round-trip
property test (Infrastructure → Snapshot Round-Trip Test), which in-memory undo
does not need. A checkpoint at the top of `perform_action`, restored on `Err`,
for every action (`cow::tests::rejected_action_restores_state_exactly`).
Semantics, each a bug first:
- Suspension is not failure: `GameError::ManualTapRequired` is exempted — it
  leaves forced pips tapped and mana floating for the client's pending-cast
  driver (`sos::mana_shapes` tests).
- The restore keeps the live decider; the checkpoint clone holds a blank one,
  and swapping that in wipes a `ScriptedDecider` mid-script.
- A failed resume restores to the suspended state, not to before the original
  action. Multi-step atomicity across a suspend/resume chain is future work.

**Perf:** the checkpoint is the engine's largest single structural cost and is
never read on the bench workload (PERF's forty-third pass, candidate (-13)).
Any narrowing is a rules-correctness argument first and a perf change second.

## The Commander handoffs of runs 221-227, 230 and 231's gates, moved verbatim from TODO's NEXT (2026-12-26)

- 3β. **Two-hundred-twenty-sixth (`01WRuXc4gp`): the Comprehensive Rules subrules no test named** — 420 tests, `core_rules::cr_subrules_{a..t}`, about one in seven red on a real bug; some sixty engine fixes (ENGINE_BACKLOG has the list by rule). **⚠ A size that counts permanents reads them after the type changes: a new counting static goes in `counts_the_board`, or it counts the printed board. ⚠ A set filtered by a new characteristic needs its leaf bit (`requirement_leaf_bits`) and its `Gates` field. ⚠ A token off the battlefield neither moves nor enters a library. ⚠ In a Commander game no state-based action runs mid-resolution (704.4); a duel's still does. ⚠ An Aura put on by hand in a test needs `bestowed` if it is a creature card, or it falls off (303.4d).** Next: the same method where one effect changes what another reads (colors, names, abilities granted to spells); `docs/CR_COVERAGE.md` lists what is cited.
- 3α‴. **Two-hundred-twenty-seventh (`01WRuXc4ZJ`): the 6,000 most-seated cards against their own rulings, and dividing on cast** — ~200 cards and some thirty engine rules (ENGINE_BACKLOG has the list and the method; tests `recent_b::cmdr_dec25_{c,d}`, `core_rules::audit_findings`). **⚠ "Gets +1/+1 for each …" is `DynamicPt::Gets(..)` or a variant in `DynamicPt::bonus_base`: a bare formula is a `*/*`. ⚠ `ManaPayload::Colors` adds every colour listed: "or" is one ability a colour. ⚠ `EventKind::CardLeftGraveyard` fires a card at a time: "one or more" takes `.once_per_batch()`. ⚠ An attachment's "it" is `TriggerSource`, not `AttachedTo(This)`. ⚠ `ExileIfWouldDieThisTurn` goes before the damage: a death is swept mid-resolution. ⚠ A divided amount is announced (`announced_division.rs`): a body behind a new wrapper isn't, unless `divided` looks through it.** Next: the last 3,884 seated cards with rulings (`oracle_beside_def.py --seated --slim --rulings DIR`, from number 6,001: the yield was still rising), then INCOMPLETE_CARDS' last list, where a target an opponent chooses would close six cards.
- 3α″. **Two-hundred-twenty-fifth (`01WRuXc4fC`): the unseated catalog read again, then against each card's own rulings** — ~230 cards and twenty-odd engine rules put right (ENGINE_BACKLOG has the list, the yields and the method; tests `recent_b::cmdr_dec25_{a,b}`). **`scripts/oracle_beside_def.py --rulings DIR` found one wrong card in 25, against one in 100 for any read of the text alone.** **⚠ An event trigger's "if" is asked again only through `shortcut::recheck_if`; "sacrifice this" fails once its controller lost it; an "up to" untap over anyone's lands must keep bots off the opponents'.**
- 3αα. **Two-hundred-twenty-fourth (`01WRuXc3kW`): the 2026-12-22 audit worked through, five bug classes beside it** — ENGINE_BACKLOG "WORKED 2026-12-25" has the classes, the one door for each and what stays open; tests `core_rules::audit_findings`. 💡 A stuck pod now prints what it asks (`CRAB_CAP_DIAG=1`). Gates (before the last merge of the other session): `crabomination_tests` 31,619 / 1 strict (the one a wrong new test, since rewritten; precon long pole excluded; goldens and pod tables re-blessed for the greedy blocker fix, bisected), the other crates 2,119 / 0, client 599 / 0; release-fast typecheck clean; `--bench` 194,510, 0 stalls, `determinism ok`, four pools 0 stalls; pods 34016 (1,200 games, 2 / 3 / 4 / 6 seats; the six it stopped replay to an end) and 34017 (400): **0 panics, 0 stalls**. **Not run:** clippy, a ladder for the blocker fix. Next: a person who controls another player's turn (Mindslaver) can answer its prompts but the client still reads priority as its own seat's (`priority == your_seat`); INCOMPLETE_CARDS' last three lists. Next seed: claim past 34018.
- 3ω′. **Two-hundred-twenty-third (`01WRuXc2Vx`): what a phrase usually comes with** — `scripts/phrase_census.py` learns which definition tokens go with each printed phrase and lists the cards that lack them; ten readers over its first ~2,150 names found ~70 wrong (4.8 % of the top 837, 2 % of the next 1,313, against ~1 % read blind). 131 cards rewritten and ~65 more put right by four engine fixes (ENGINE_BACKLOG has the list; tests `recent_b::cmdr_dec24_h`). **⚠ "Whenever equipped / enchanted creature …" outside quotes is the attachment's: `triggers_on_equipment` (gate `audit_attachment_trigger.py`), its effects read `AttachedTo(This)` or `TriggerSource`. ⚠ "When this leaves, return the exiled card" printed as its own trigger takes `StaticEffect::ExileReturnIsLeaveTrigger`: gone first, it exiles for good. ⚠ `AttackedWithCountAtLeast` is this combat's; the turn's is `PlayerAttackedThisTurn`. ⚠ "Any target" is `target_any()`, never a bare `Target(0)`. ⚠ "That creature deals damage" is `DealDamageFrom`.** **Best next moves:** the census's remaining names (run it on a fresh dump), INCOMPLETE_CARDS' last list.
- 3ψ′. **Two-hundred-twenty-second (`01WRuXc2Qp`): every seated card read once, the 6,500 most seated twice, the frozen ones at last** — ~200 cards and 28 `commander_texts.rs` rows (ENGINE_BACKLOG has the list, the yields and the rules; tests `recent_b::cmdr_dec24_g`, `core_rules::commander_texts`). A second read of the same cards still found 1.0 %. **⚠ `Value::Sacrificed*` is the computed body now. ⚠ A cast condition binds every zone (`cast_condition_met`). ⚠ `PutIntoGraveyard` hears cards, not tokens: `EventSpec::tokens_too` for "another artifact". ⚠ "Two target X" as two effects takes `.unlike_slots(0..slot)`. ⚠ A count "before it" on a cast trigger is `WithX { x: Value::AsTriggered(..) }`. ⚠ `Keyword::Cascade` alone does nothing: `shortcut::cascade(mv)`. ⚠ "Until your next turn, creatures … attack" is `StaticsUntilYourNextTurn`. ⚠ A cast trigger's filter runs before its event is tallied (`first_each_turn.rs`).** **Best next moves:** a second read of the 9,700 unseated cards; INCOMPLETE_CARDS' last list, the attachment-trigger row first (seven cards, one flag each, if `DefendingPlayer` reads from the Equipment); a "was cast, not copied" predicate (four cards).
- 3χ′. **Two-hundred-twenty-first (`01WRuXc57a`): the 6,500 most-seated cards read against their text** — ten readers over `oracle_beside_def.py`'s output cut to what a reader needs; ~150 cards by reading, ~150 more as the classes they named (ENGINE_BACKLOG has the list; tests `recent_b::cmdr_dec24_f`). The most popular cards were no cleaner than the rest: 1.0-1.5 % wrong. **⚠ "Tapped and attacking" with no player named is the controller's pick (CR 508.4): `CreateTokenAttacking { defender: None }` and `JoinCombatAttackingChosen`; `JoinCombatAttacking` is only for "attacking that player". ⚠ `once_per_turn` is never "the first … each turn": add the turn's own count. ⚠ `EventScope::YouAttackedPlayer` goes with `EventKind::Attacks`. ⚠ An additional combat without "followed by an additional main phase" is `AdditionalCombatPhaseOnly`. ⚠ A Class- or condition-gated static is read through `active_static`, not `match sa.effect`.** **Best next moves:** the ~3,800 seated cards of 170+ characters still unread (seat count 3 and under) and the ~9,600 shorter ones; INCOMPLETE_CARDS' last list, each row with its missing piece.
- 5ε. **Gates (two-hundred-thirtieth, `01WRuXc4Xb`), merged with the two-hundred-twenty-ninth's last:** `crabomination_tests` 32,581 / 0 strict (precon long pole excluded; goldens and pod digests unchanged), the other crates (client excluded) 2,121 / 1, the one a trigger label (Vraska hears any damage to a planeswalker now), fixed and the 128 `server::view` tests re-run; release-fast typecheck clean; clippy (nightly, lib and bins) a handful of style warnings. Callgrind `(-394)`: fixed +0.17 / cube +0.38 / sealed -0.10 %, the same games. Not run: `--bench`, pods, the client. `meta_sweep` `typed` ran to the end; `tinted` stopped on time, `keyed` / `abled` stopped part-way, `arted` / `sworn` / `swamped` hold no finished run.
- 5δ. **Gates (two-hundred-twenty-ninth, `01WRuXc6ho`):** `crabomination_tests` 32,515 / 0 strict, the other crates (client excluded) 2,121 / 0 (precon long pole excluded from both); client and release-fast typecheck clean; `--bench` 0 stalls, determinism ok, 194,510 decisions before and after the last fix. Release-fast pods 34341-34379 (2-8 seats, 7,500 salted games: this run's cards, then 20 unseated cards a deck; some with persons, fuzz and concessions): **0 panics, 0 stalls**, 4 draws: three Descent into Avernus (CR 104.4a), one Soulfire Eruption aimed at its own caster (fixed, the game replays decided). ⚠ Salting needed `CRAB_POD_SALT=n` as well as the names until this run. Not run: clippy, the client's GUI, the pool digests. **Next seed: claim past 34379.**
- 5γ. **Gates (two-hundred-twenty-eighth, `01WRuXc3NA`, merged with the two-hundred-twenty-sixth's last):** `crabomination_tests` 32,325 / 0 strict (precon long pole excluded; duel goldens and pod digests unchanged), the other crates (client excluded) 2,120 / 1, the one a bot that lost its haste pick when a mode became an option (`haste_worth` serves both now), fixed and re-run (server tests 1,330 / 0, goldens and pod digests 522 / 0); release-fast typecheck clean. Debug pods 34300-34305 with the 194 changed cards dealt in, 2-6 seats, 800 games, 160 of them persons with random answers (`CRAB_POD_PERSON=6 CRAB_POD_FUZZ=100`): **0 panics, 0 stalls, 0 undecided**. Not run: clippy, the client, `--bench`, the pool digests. **Next seed: claim past 34339.**
- 5β. **Gates (two-hundred-twenty-sixth, `01WRuXc4gp`):** `crabomination_tests` 32,215 / 0 strict (precon long pole excluded; duel goldens and pod digests unchanged; pod outcome 0xC0FFEE re-blessed, a disturbed face's mana value), the other crates (client excluded) 2,121 / 0 (precon seats excluded); release-fast typecheck clean, clippy read for `crabomination`'s library only. `--bench` 0 stalls, `determinism ok`; pools fixed / cube / sos / sealed 495,236 / 753,916 / 468,956 / 1,072,750 decisions, 0 stalls: every pool moved (rules a duel shares, not bisected). Release-fast pods 34200-34222, 46,830 games, 2-8 seats, plain / unseated cards dealt in / concedes: **0 panics, 0 stalls, 0 action caps**, two board caps (~980 Treasures off Old Gnawbone), 15 draws (12 with everybody dead at once; Uba Mask with every library empty; two mandatory loops). Not run: the client, a throughput A/B of the gather's three new gates. Next seed: claim past 34339.
- 5ζ. **Gates (two-hundred-thirty-first, `01WRuXc3u8`):** `crabomination_tests` 32,675 / 2 strict (precon long pole excluded; goldens and pod digests unchanged), the two a test's wrong answer kind and a merge pick, both fixed and re-run; release-fast typecheck clean; the other crates (client excluded) 2,120 / 1 (the bot's read of Mister Negative's draw), fixed and the 673 bot and view tests re-run. Debug pods 34402-34406 with 90 of the run's cards dealt in, 2-6 seats, 150 games: **0 panics, 0 stalls, 0 undecided**; fixed / cube 10 games a deck, 0 stalls, `determinism ok`. Not run: clippy, the client, a full `--bench`. **Next seed: claim past 34459.**

## Open rows from before 2026-12-20

### FIXED/OPEN 2026-11-22 (FRA card-rating run) — equip never paid, shape-classified targets, bot trigger answers

OPEN:

### FIXED/OPEN 2026-10-23 (Commander run, `01EtjJfo`) — a death-replacement bug class, 20 seated-deck 🟡 rows

- ~~**OPEN:** Gandalf the White's "leaving" half — the dispatcher's `TriggerCandidate` carries no leaver id, so a
  leave doubler can't read what left.~~ Stale (checked 2026-10-25, `claude/modern_decks`): the dispatcher reads
  `triggered_by_leave` → `leave_trigger_extra_fires` (`game/mod.rs`), pinned by
  `cmdr_edhrec11::gandalf_the_white_doubles_triggers_a_leaving_legend_causes`. One token-engine board cap (TODO NEXT item 6).

### FIXED/OPEN 2026-10-25 (Commander run, `013mwV6T`) — shipped-card residuals ranked by seated-deck count

- **OPEN (bot), half fixed by `01NTUmZf`** (`auto_target_for_ability` at the single-slot activation sites; the
  multi-slot walker is still unaware): the slot walker / `auto_target_for_effect` check `check_target_legality` but not the ability
  source's protection, so a bot may skip an activated or loyalty ability whose first pick is protected though another
  target is legal (`state.accept` rejects it cleanly — no stall).
- **OPEN, next by count:**
  Agadeem's Awakening (29), Sakashima's Protege (27), Urza's Bauble (25, the random look),
  Palantír of Orthanc (22), Karn Living Legacy (21). ~~`RemoveCountersUpTo`'s headless pick ignores whose side a counter
  helps (Heartless Act, Rhys the Evermore 14) — a side-aware pick would close both.~~ Heartless Act closed (`01M3bbRx`: `CounterType::is_harmful`, `only_helpful`); Rhys stays remove-all — undying wants its +1/+1s gone too.

### FIXED/OPEN 2026-11-27 (Commander run, `01WRuXc3os`) — 18 seats, five primitives, two bot asks

- ⚠ **Pair averages built around a color-chooser mix colors** — every Clara Oswald pair but the Eleventh Doctor's (seated
  earlier), and Vhal + Sword Coast Sailor (Ley Weaver), fail CR 903.4. `edhrec_scan_pairs.py --legal --max 0` lists them as
  complete; filter on Scryfall identities first (the one-liner: union the commanders' `color_identity`, count average cards
  outside it). McCoy and There's Coffee in that Nebula were written for two such decks and are finished cards anyway.
- ⚠ A test that scripts a free cast from hand answers three asks: the may, `ChooseCards` (the pick), then
  `OptionalTrigger { CastFree }` ("Cast without paying?").
- ⚠ The scan resolves names by slug, so an apostrophe name it can't slug (Sol'Kanar) reads as missing though seated.
- OPEN: Yume (the last commander-only single); Mohiam (+ Nix), Benjamin Sisko (+ Final Frontier) one short. Sash and
  Waistcoat, Chira, Glava, Matoc and The Madcap Jester were closed concurrently by `01WRuXc5RU` (`decks::cmdr_nov27`) —
  this session's duplicate Sash / Write into Being / `ManifestOneOfTopTwo` were dropped before push.

### FIXED/OPEN 2026-12-04 (Commander run, `modern_decks` thirty-second) — rulings pass over seat ranks 1051-1250, three classes

- OPEN: Pyroblast / Hydroblast color check at resolution (kept as a target restriction — bot-waste tradeoff); Cut a Deal
  (empty-library opponents); Akiri (Equipment-you-control scope); battles missing from "any target" (Jeska) and
  "permanent card" (Shifting Woodland); the thirty-first's Birgi / Eternal Wanderer / Freed from the Real / Phelia /
  Mindbreak Trap rows.

### LANDED 2026-12-19 (Commander run, `modern_decks` hundred-fifty-ninth, `01WRuXckQJ` routine) — CR 613.6, three loop / runaway gates

- 💡 **Open — rebound compounds a doubler copy** (8 seats 32174 game 13: Quantum Misalignment on Adrix and Nev, 1 -> 3
  doublings at the cast, the upkeep rebound copied a token Adrix to 11, then The Sea Devils hit the cap). A cast-time
  gate (`746d0fc`) contradicted the sacred `pod::tests::cr_614_13_a_tripler_copy_spell_past_the_ceiling_is_passed`
  and was reverted (`181bb1d`). The gate belongs at the rebound: the engine runs rebound as a mandatory re-run of the
  effect (`game/mod.rs` "Rebound" delayed trigger, fresh auto-target) rather than CR 702.88a's optional free cast, so
  a pod seat can't decline it; making it a real optional cast is the fix (check the duel pools: rebound cards may sit
  in `sos` / `cube`).
- 💡 Open: 32176 8 seats 1193 (974 Insects — Iridescent Hornbeetle's end-step mint per counter put, fed by Hydra's
  Growth / The Earth Crystal / Managorger Hydra counter doubling; all mandatory once Hydra's Growth is on, so the gate
  would be its cast or attach). Descent into Avernus remains the commonest undecided game (table burns, CR 104.4a).

### LANDED 2026-12-19 (Commander run, `modern_decks` hundred-fifty-eighth, `01WRuXc6Ut` routine) — Esix's doubled copies, six runaway gates

- 💡 Open: **stacked same-name permanent spells under-price each other** — Thrumming Stone's ripple put ~25 Hare
  Apparents on the stack at once under Panharmonicon + Delney, and each was priced against the Hares on the board,
  not the stacked ones resolving first (O(k²) under-count; 3 seats 32161 game 1550, 949 Rabbits). A fix needs the
  stack walk in `pending_stack_tokens_uncached` to feed earlier-resolving permanent spells into a `CountMatching`.
  32165 7 seats 22 (The Ooze's Mutagens under Doubling Season and the Ozolith) is the hundred-fifty-ninth's claimed
  leaves-mint lead, unread here.

### LANDED 2026-12-19 (Commander run, `modern_decks` hundred-fifty-seventh, `01WRuXc31o` routine) — suspend on the stack, five token gates

- 💡 **Open: 32155 6 seats 2521** — p3 stood on eleven Exalted Sunborn tokens (past `TOKEN_DOUBLER_CEILING`) after a
  wipe; Emeria's upkeep return of Priest of Ancient Lore under Preston, the Vanisher then minted 977. Unread: how the
  eleventh doubling landed, and Emeria's "may" isn't board-gated.

### LANDED 2026-12-19 (Commander run, `modern_decks` hundred-fifty-sixth, `01WRuXc3irC` routine) — the LKI class, a full-board attack stall, Cadira

- 💡 Open: **a hostile kill doesn't price the victim's leaves mint** — p3's Ertai Resurrected destroyed a Roadkill
  Rodney carrying The Ozolith's counter pile, and The Ooze's "Mutagen per +1/+1 counter" under Doubling Season hit
  the cap (32144 5 seats 1675, 984 Mutagens). The removal pick would need `sacrifice_token_estimate` from the
  victim controller's side (2425a26 made it read leaves mints; the concurrent c3d0496 gates the Ozolith's hoard move,
  which covers this replay's feed but not a hostile kill of a creature that grew its counters another way).
- 💡 For the hundred-fifty-fifth's claimed Ocelot Pride lead: 32142 4 seats 2861 still caps at the merged tip
  `1d19325` (Ocelot Pride ×2 copying 261 Mondrak tokens under Doubling Season, 632 Cats).

### LANDED 2026-12-19 (Commander run, `modern_decks` hundred-fifty-fifth, `01WRuXc5Kx` routine) — a lethal-damage LKI trigger, three token gates

- 💡 Open: the pod seats never pay Smothering Tithe's {2} on a board near the gate (32139 7 seats 246).

### LANDED 2026-12-19 (Commander run, `modern_decks` hundred-fifty-fourth, `01WRuXc3wb` routine) — seven runaway gates, a gift-damage pick

- ⚠ Overlap: the hundred-fifty-fifth (`01WRuXc5Kx`) claimed 32104 game 2811 after this run had read it; fixed here
  (`1a6d499`). The hundred-fifty-sixth landed the same `CastSpellMatches` / `CopySpellNonLegendary` read in
  `cast_copy_estimate` (its wider copy list kept at the merge).

### LANDED 2026-12-19 (Commander run, `modern_decks` hundred-fifty-third, `01WRuXc4Pq` routine) — seven token gates, a face-up LKI trigger, Yarus

- 💡 Open: 32113 8 seats 1217 (`--a` default): 943 Arcane Signet + 10 Parallel Lives tokens on p6 (Sin, Adrix and Nev
  token, The Gitrog Monster, Six, Sidisi) — still caps after the Sin gate; the board was ~970 by turn 81 (blockers
  951+) and the cap fires at turn 91 on Sidisi's ETB, so the copier is earlier — `CRAB_MAX_ACTIONS` doesn't cut a pod;
  bisect with `CRAB_POD_TRACE` ids. 32113 5 seats 479: a
  draw at 468 Horrors (Mesmeric Orb untaps under Zellix, Sanity Flayer + Altar of the Brood + Mindcrank; stack 50) —
  unread whether a bound or a loop ended it.

### LANDED 2026-12-19 (Commander run, `modern_decks` hundred-fifty-second, `01WRuXc4bd` routine) — a memory abort, three runaway gates, a loop past the probe bound

- 💡 Open, read not fixed: 7 seats 32104 game 2811 (972 Spirits off Sekki, Seasons' Guide with no doubler on the
  board, Fall of Cair Andros triggers on the stack — unread; perhaps closed by `b42f09e`'s excess-damage gate, not re-run). 8 seats 32101 game 2686 (Ocelot Pride's end step under Adrix and Nev copies: its Cat is
  doubled, then every token that entered this turn is copied under the same doublers — the batch squares itself;
  Spark Double + Sakashima copying Adrix fed it. Needs a cast gate pricing the seat's recurring end-step mints at the
  new doubling count — `c3eae28` prices a permanent's own end-step mint, not the board's; not re-run); 5 seats 32104 game 1620 (City of Death's II-VI copy "target non-Saga token you control" and the
  seat had spent its Treasures, so the only target was an Adrix token — forced; holding a non-doubler token for the
  Saga is a strategy fix); 8 seats 32101 game 722 (Extravagant Replication on Hollowhenge Overlord, five Overlords —
  "for each Wolf, create a Wolf" is a doubler in trigger form `copies_own_tokens` doesn't name).

### LANDED 2026-12-19 (Commander run, `modern_decks` hundred-fifty-first, `01WRuXc61p` routine) — counter targets, six gates, a draw-clock pick, the suspend may

- 💡 Open: 32096 8 seats game 1270 (887 Rats: a seat at 1,182 life answered a repeated "pay how much life for Rats?"
  `ChooseAmount { LifeOfRemaining }` ask by 3 a time — the amount isn't board-gated); 7 seats game 914 (987 Ojer Taqs
  under Anointed Procession + Elas il-Kor, unread).
- 💡 Open, fuzzed: 32095 8 seats game 1424 (`CRAB_POD_FUZZ=100 CRAB_POD_CONCEDE=20`): 980 Ojer Taqs under Mirror Box +
  Bard, King of Dale after a Glasspool Mimic copy — unread past the attack triggers.
- 💡 Open: `--a dflt` 5 seats 32093 game 263 took 1,828 s for 3,968 actions (decided) — the dflt chain budget again
  (PERF hundred-forty-eighth), unprofiled.

### LANDED 2026-12-19 (Commander run, `modern_decks` hundred-fiftieth, `01WRuXc6YA` routine) — ETB fires, storm copies, a death-mint keep

- 💡 Open: 32077 6 seats game 303 (`--pod-random --seed 32077 --seats 6 --first 303`): 772 Rabbits — Cadira, Caller of
  the Small's combat-damage mints under Doubling Season while p2's Divine Presence / Righteous Aura blunt the swing; the
  attack gate prices the attacker's own attack mints, not another permanent's "tokens deal combat damage" mint. Read,
  legal: 32077 6 seats game 488 (CR 104.4b: Eloise's investigate under an opponent's March of the Machines — each Clue
  is a 0/0 that dies and investigates again).

### LANDED 2026-12-19 (Commander run, `modern_decks` hundred-forty-ninth, `01WRuXc6qc`) — four runaway gates, a reflip stop, the strip lane

- 💡 Open, filed not chased: 32064 7 seats game 296 (Hedge Shredder's milled lands into 764 Scute Swarms' landfall —
  lands entering off a mill skip `land_drop_fits_board`); 32064 7 seats game 1977 (Thousand-Year Storm copying Rise from
  the Tides — since priced by the hundred-fiftieth's `cast_copy_estimate`); 32062 8 seats game 171 (904 Spirits under Doubling
  Season + Parallel Lives + Kodama of the East Tree, unread); 32062 8 seats game 416 (Soultether Golem draw, unread).
  Closing sweeps at the tip: 32066 6 seats game 1804 (14 Adrix and Nev copies under Romana II / The Sixth Doctor, 969
  Etalis), 860 (Ratadrabik of Urborg + two Teysa Karlovs copying a dying Mondrak — a mandatory trigger), 32067 (`--a
  dflt`) 7 seats game 65 (671 Worldwalker Helm token copies under Brudiclad + Dan Lewis), 8 seats game 190 (939 Exalted
  Sunborns, Phelia on the stack) — all unread past the board.

### LANDED 2026-12-18 (Commander run, `modern_decks` hundred-forty-sixth, `01WRuXc2LF`) — the Peacekeeper stall, friendly triggers, a copied mint

- 💡 **Open:** FUZZ=100 32024 5 seats game 243 (`--pod-decks 3459,6275,615,513,1861 --first 243 --seed 32024 --seats 5`):
  board cap, Academy Manufactor + Adrix and Nev + Piper Wright / Nuka-Cola / Nick Valentine minting Clues, Foods and
  Treasures (the documented Manufactor growth family; 253 triggers on the stack). `effect_removes_permanent` doesn't
  count -X/-X or `SetBasePT` kills; other lock shapes ("can't attack you", Propaganda taxes) aren't locks for this pick.

### LANDED 2026-12-18 (Commander run, `modern_decks` hundred-forty-fifth, `01WRuXc68u`) — a copy cycle, two bot picks

- 💡 **Open (bot, still capping):** 32010 6 seats game 1911 — Absorbing Man (a seat's commander) re-copies the
  opponent's own Platinum Angel each of its turns; that seat sits at -56,058 life, the other never holds a removal
  spell for it, and its Fumigate is undone by the recast. The lever is the bot's own Angel (the copy's source).

### LANDED 2026-12-18 (Commander run, `modern_decks` hundred-forty-third, `01WRuXc4xo`) — a payment rollback, four bot / gate picks

- 💡 **Open (legal growth, mandatory):** 31980 8 seats game 261 after the may-gate fix — City of Death's chapter copies
  "target non-Saga token you control" with only Anointed Procession tokens legal (1,024 more); 31989 7 seats game 743 —
  Nesting Dovehawk's populate with only Mondrak tokens (941). Both are mandatory with no other legal pick; the upstream
  choice that made the first doubler token is the lead.
- 💡 **Open, the top lead:** a 355-turn board stall, 258,428 actions, 2,249 s release, decided (6 seats 32001 game 98,
  `--pod-decks 945,243,6365,4574,3792,1629 --first 98 --seed 32001 --seats 6`): Biowaste Blob copies itself each upkeep,
  six seats sit at 18-49 life and no one attacks; samples sit in `ability_strip_in_scope` under `lost_all_abilities`
  (a strip on the board). Read why the attack pickers decline before touching the turn cap.
- 💡 **Open:** 8 seats 32001 game 80 — 11 Adrix and Nev with two City of Death (`--pod-decks
  1186,198,908,5386,5499,887,6137,5012 --first 80 --seed 32001 --seats 8`): the second copy went past the ceiling
  although Treasures were legal; find which picker answered.

### LANDED 2026-12-17 (Commander run, `modern_decks` hundred-thirty-seventh, second half, `01WRuXc5JG`) — costs a mana payment ate; a granted self-feed

- 💡 Open, bot: **All Will Be One aimed at The Incredible Hulk** (31924 7 seats game 502, `--pod-decks
  4187,893,1525,3293,5395,5033,5691 --first 502`): each 1-damage hit puts a counter on The Red Terror, which re-fires
  All Will Be One; Hulk's enrage counter outgrows the marked damage, so he never dies, while the face (52 life) was a
  legal target that the same loop would have killed. Needs a "this damage can never kill it" read in `trim_unhurt`
  (damage per event vs a self-growth enrage) — not taken: a targeting-preference change moves the duel pools.

### LANDED 2026-12-17 (Commander run, `modern_decks` hundred-thirty-seventh, `01WRuXc5JG`) — the restricted retry's carry; a shielded opponent

- 💡 Not taken: a general bot breaker for a trigger target pick the CR 104.4b watch sees repeating (drop the repeated
  pick once `mandatory_loop_watch` repeats pass a quarter of the draw threshold). Without per-seat memory it flips
  back after every re-anchor, trading a false draw for an action cap; no non-damage instance has been seen in 48,500
  games this run.

### LANDED 2026-12-17 (Commander run, `modern_decks` hundred-thirty-fourth, `01WRuXc3oR`) — the two pre-existing pod finds

- ✅ ~~Open: a failed auto-tap payment rolls back only the pool and the taps~~ — taken by the hundred-thirty-fifth
  (`f9a8328`, CR 605.3b, which also keeps the departed sources' mana). A local events-only version here
  (`keep_unrestorable_payment_events`) passed the suite and was dropped for it, unlanded.
- ✅ ~~Left: the Persecutor bot lever~~ — the hundred-thirty-fifth (`fdb3f34`).

### LANDED 2026-12-17 (Commander run, `modern_decks` hundred-thirty-second, `01WRuXc4Cehq`) — a changed or copied target becomes the target

- ⚠ **`sealed` bench workload moved** at `ad9dbd0`: 1,066,286 -> 1,065,888 (Mica, Reader of Ruins' copy of
  Homesickness keeps an opposing Emeritus of Ideation as target — its ward {2} now triggers; traced with
  `CRAB_DUMP_TRACES`, 2 of 960 games differ). `fixed` / `cube` / `sos` and `--bench` identical.

### LANDED 2026-12-16 (Commander run, `modern_decks` hundred-twenty-sixth, `01WRuXc58F`) — CR 117.3c in Commander

- 💡 Left, filed: CR 116.2c-e special actions with no `GameAction` — Circling Vultures' "discard any time you could
  cast an instant" (116.2e) is a from-hand activated ability (`wth2.rs`, `discard_self_cost`), so it uses the
  stack where the rules have none; no seated card needs 116.2c/d. `is_special_action` lists every variant that exists.

### LANDED 2026-12-16 (Commander run, `modern_decks` hundred-twenty-fourth, `01WRuXc3vF`) — the CR 602.2 leftovers

- 💡 Left, filed: **CR 117.3c** — after a spell or ability, priority goes to the active player
  (`give_priority_to_active`, actions.rs), not the player who cast / activated it; a non-active activator can't hold
  priority. Every pool and trace would move, so it waits for a retrain. (Landed for Commander / Brawl by the
  hundred-twenty-sixth, `priority_to_actor`; duels still wait.)

### LANDED 2026-12-15 (Commander run, `modern_decks` hundred-twenty-third, `01WRuXc3ta`) — keyword activations use the stack (CR 602.2a)

- 🔎 Left, filed: **ninjutsu** still resolves at once (the ninja's defender would ride in an `Effect`, and the base
  crate can't name `AttackTarget`); crewer triggers on the cost (above).

### LANDED 2026-12-15 (Commander run, `modern_decks` hundred-twenty-second, `01WRuXc6kS`) — activation cost modifiers and the activation event on every keyword action

- 💡 Left: equip / crew / cycling resolve at once rather than on the stack (CR 602.2), so they can't be copied
  (Rings, Bracers on reconfigure) or responded to.

### LANDED 2026-12-15 (Commander run, `modern_decks` hundred-twenty-first, `01WRuXc3To`) — activation locks and taxes on every activation action

- ✅ ~~OPEN (filed, not built)~~ fixed by the hundred-twenty-second (`a2ab02899`: `note_keyword_activation` emits it
  `stackless: true`; copy / X / target-reading listeners carry `EventSpec::on_the_stack()` and skip it — once equip is
  on the stack, its event drops `stackless` and Rings can copy it): **the keyword activations emit no `GameEvent::AbilityActivated`** — only
  `activate_ability_inner`, `ninjutsu` and `activate_loyalty_ability_picked` push it, so Harsh Mentor ("an ability
  of an artifact, creature, or land") misses equip / crew / saddle / reconfigure, and "activated this turn" tallies
  miss them. ⚠ Equip and reconfigure resolve on activation (no stack object, CR 602.2 wants one), so an event alone
  invites Rings of Brighthearth / Lithoform Engine to copy an ability that was never on the stack — put equip on
  the stack first, then emit.

### LANDED 2026-12-15 (Commander run, `modern_decks` hundred-seventeenth, `01WRuXc5Bc`) — the as-enters strip; the dungeons read against their oracle

- 💡 Bot lead: a `DenyEffect` tax with a non-mana cost is always paid (`decide_optional_trigger`), so Sandfall Cell
  at 40 life sacrifices a land to dodge 2 life. The ask carries no cost or consequence (`PayMana { cost: None }`).

### LANDED 2026-12-15 (Commander run, `modern_decks` hundred-sixteenth, `01WRuXc6B3`) — slot-0-less casts; a stripped permanent's field abilities

- 💡 **`growth_loop` misreads an exponential finite cascade as a loop** (31615 7-seat game 797): Tergrid stole three
  discarded Plains at cleanup, each landfall fanning over a doubling Scute Swarm army (189 → 375 → ~750 triggers);
  each new cascade returned above the first window's reach, so `note_growth_loop` declared a CR 104.4b draw. The
  game was bound for the board cap either way (both undecided), so it is a label, not a result; a fix would key
  the reach on the *triggering event*, not the step.

### LANDED 2026-12-14 (Commander run, `modern_decks` hundred-fifteenth, `01WRuXc6xq`) — the strip's non-static abilities; Gravestorm's replaced deaths

- 🔎 Left: `max_counters_of_kind` (one card, a static read under `iter_mut`) still caps a stripped permanent.
  Census closed clean: `soulbond_bonus` / `equipped_bonus` / `level_bands` feed the layer gather, which drops a
  stripped source (a frogged Wolfir Silverheart probed: partner 2/2). Unread: `exile_countdown`, `station`.

### LANDED 2026-12-14 (Commander run, `modern_decks` hundred-twelfth, `01WRuXc6jp`) — blind "may" screens, a blink that restarts a loop

- 💡 **Lead (uncensused, same class as the first fix): `GameState::find_card_anywhere` (395 callers) misses a
  resolving spell too** — engine paths that need it ask `resolving_spell_def`; a census of callers handed a
  resolving spell's id (sources of its own asks, "this spell" reads) is open — claimed by the hundred-eleventh's
  second half. First hit, read only: the bot's Prismatic Strands `ChooseColor` arm (`bot.rs`, `find_card_anywhere(
  *source)` + `PreventAllDamageFromChosenColorGlobally`) never matches the resolving instant, so it names the
  fallback's colour (most pips in hand; White on an empty hand), not the attackers'. 43 callers pass a source.

### LANDED 2026-12-14 (Commander run, `modern_decks` hundred-eleventh) — a targetless free cast; two pod invariants

- 💡 Open lead: a *player* cast (`CastSpell`, flashback, grants) of a target-requiring spell with `target: None` is
  accepted (`spell_targets_legal` checks only named targets; `GameError::TargetRequired` was raised nowhere). Bots
  and the client always name one, so unreachable in self-play — the fix needs the prompting-seat paths that ask
  for the target after the action (CR 601.2c) told apart first.

### LANDED 2026-12-14 (Commander run, `modern_decks` hundred-fifth, `01WRuXc5ym7J`) — CR 113.10b strip-read residuals

- 📐 Left printed by design (the 123): the layer gather (`gather_continuous_effects_inner`) and `land_type_granters`
  (mid-gather reads take the printed view regardless), off-battlefield CDA reads (`off_battlefield_pt`,
  `zoned_cda_pt`), deck validation / seating (`format.rs`, `pod/`, avatar seating, opening hands), LKI snapshots
  (Darigaaz's own death), `zone.rs` presence lanes (cache builders — must stay supersets), `server/` bot scoring,
  `loyalty_abilities_for` (free fn over a slice). Hand-converted after the sweep: Kenessos's scry extra, the surveil extra, `ScryBecomesDraw`,
  `LandsProduceColorInstead`, Agatha's Soul Cauldron check (123). `has_regeneration` is a `&self` method now (a frogged
  Mossbridge Troll regenerated). 💡 Left small: `actions.rs` Thran Portal's mana-ability life cost (20870).

### LANDED 2026-12-13 (Commander run, `modern_decks` ninety-eighth, `01WRuXc3xH`) — pods 31447-31450, the ninety-fifth's last M+ rows

- Left: the hidden face-down piles (the bot probe simulates the cards; a pile-local flag fixes only the UI prompt).

### LANDED 2026-12-13 (Commander run, `modern_decks` ninety-seventh, `01WRuXc4pE`) — the ninety-fifth's M+ rows, two counter-lock classes

- Left: Snowblind (a layer-7 read of the host's toughness excluding its own -Y — recursion risk in the gather); Cover of
  Winter / Matoc / Chira went to the ninety-eighth.

### LANDED 2026-12-13 (Commander run, `modern_decks` ninety-sixth, `01WRuXc5mi`) — pods 31427-31430, CR 104.4b dips, exert subjects

- Left: hidden face-down piles (the bot's
  probe reads every card it simulates; a pile-local fix doesn't change that), the rest of the ninety-fifth's M+ rows.

### LANDED 2026-12-13 (Commander run, `modern_decks` ninety-third, `01WRuXc5ZZ`) — pods 31397-31406, CR 603.10a movers

- ⚠ **`cube` moved, intended:** `--bench --decks cube --games 200 --seed 30710` 748,000 -> 748,106 decisions at
  `f52b4ef79` — Luminous Phantom (Lunarch Veteran's back) sees the creatures that die with it (394 look-back fires in
  1,600 games, bisected by env-gating each change on a debug `bot_ladder`). `--bench`, `fixed`, `sos`, `sealed`
  byte-identical. No encoding change; a behaviour change in a frozen pool, recorded for the next net comparison.
- 💡 Open, same class: a departed leaves listener and departures in an EARLIER step of its resolution (it was there;
  the walk misses it) — `departed_listener_candidates` would take the leave kinds if a test shows a printed case.

### LANDED 2026-12-13 (Commander run, `modern_decks` ninety-first, `01WRuXc5ZZ`) — pods 31377-31386, CR 400.7 object binding

- 💡 **Open lead: card-level delayed bodies.** The eighty-ninth's ~30 `MatchingAmong { This / Target(0), OnBattlefield }`
  guards still pass a blinked return (same id). `DelayUntilWithCapture` leaves a battlefield capture unstamped
  because its entry stamp used to be drawn later; the push→dispatch rebind now makes a stamp safe there — but
  `TargetIsCapturedObject` reads `find_card_anywhere` (a dead card keeps its stamp) and some bodies act on the
  source, not the capture (Gift of Immortality), so it wants a per-body census first, not a blanket guard.

### LANDED 2026-12-12 (Commander run, `modern_decks` eighty-ninth, `01WRuXc6`) — pods 31357-31361, residual triage

- ✅ Residuals: Portal Manipulator (player + "any number of attacking creatures their opponents control" are targets
  at trigger time — `R::ControlledByOpponentOfTargetSlot`, `TargetAttackersNowAttackTargetPlayer`, bot pair picker
  `portal_redirect_pick`; ward applies), Meticulous Excavation (`R::HasUnearth`), Venser's Diffusion (suspended-card
  target), Thaumaton Torpedo (`Predicate::AttackedWithSpacecraftThisTurn`), Heliod's Punishment (`CounterType::Task`
  timer), Dryad Greenseeker (put into hand, not drawn). Stale: Safe Passage's live shield (`fog_creature_group`).

### CLAIMED 2026-12-12 (Commander run, `modern_decks` eighty-eighth) — pods from 31351, multiplayer leave-the-game edges

- ✅ Residuals (`pod_residuals.py --rank` triage, 70 cards read): Great Whale untapped opponents' lands first (battlefield
  order); Archmage's Newt's saddled {0} flashback; Disciple of Perdition's "may choose both"; Dominion Saboteur's
  keyword counters. Ten stale docs / rows closed. Residual-free decks 6,114 → 6,139.

### CLAIMED 2026-12-11 (Commander run, `modern_decks` seventy-eighth) — funnel census continued, pods from 31251

- Open, filed: Yasharn / Angel of Jubilation leave sacrifice-cost mana sources (Treasure, Lotus Petal) in the auto-tap
  table — activation refuses them and they rank last, so only castability probes are wrong. (Kodama of the Center Tree: closed by
  the seventy-ninth.) Unverified lead: `GainControlWhileSourceTapped` skips its
  `TempControl` when another temp control already holds the card — the first steal's unwind (Act of Treason at end of
  turn) then likely hands the card back while the later, still-live steal (Old Man of the Sea) should keep it.

### CLAIMED 2026-12-11 (Commander run, `modern_decks` seventy-fifth) — shared-arm census, pods from 31220

- Open: Shifting Grift (Spree allocates one slot per mode — two per mode needs the cast and resolve paths), Kodama of
  the Center Tree (soulshift X misses itself; LKI power is exact except under pumps), Mark for Death ("other
  creatures that player controls" — a live lock can't name the target slot), a divided amount only known at
  resolution (a trigger's `TriggerEventAmount`, Polukranos) still fills past it.

### CLAIMED 2026-12-11 (Commander run, `modern_decks` seventy-fourth) — fuzzed every-deck sweeps, pods from 31216

- ⚠ **For the seventy-fifth's shared-arm census — already read here:** `Scry | Surveil | LookAtTop | RearrangeTop |
  LookTopArrangeTopOrBottom` (LookAtTop fixed; the rest right), `CounterSpellToZone | MoveSpellToZone` (counter
  event fixed; the 23 `MoveSpellToZone` users are all moves), and every `Effect::Counter*` arm. The 38 multi-variant
  arms of `effects/mod.rs` were listed (a 12-space `Effect::A … | Effect::B` regex, both one-line and stacked forms);
  the others are unread.

### CLAIMED 2026-12-11 (Commander run, `modern_decks` seventy-first) — "tied for least/greatest, you choose", pods from 31191

- ⚠ PERF's seventieth row reads cube 747,676; the seventieth's own tip `9b9ef09d7` reads **748,016** (built clean, this
  run) — a later seventieth commit moved it. Use 748,016 as the cube base.

### CLAIMED 2026-12-10 (Commander run, `modern_decks` seventieth) — the 31161 Sixth Doctor lead, the older lead-8 rows, pods from 31181

- Left open: Sen Triplets (an all-abilities lock needs the auto-tapper to honour it; only taxes / ward matter), Mogg
  Assassin (the opponent's target slot at activation), Mikey & Don, Juxtapose's tie, Backdraft (unseated).

### CLAIMED 2026-12-10 (Commander run, `modern_decks` sixty-eighth) — the defending-player census, X-can't-be-0, pods from 31159

- ⚠ Seed collision: the sixty-seventh's closing pods ran 31159-31161 concurrently with this run's 31161-31163; both
  clean. 31164-31165 confirmed the merged tip, 31166 the closing tip. Next seed 31167.

### CLAIMED 2026-12-10 (Commander run, `modern_decks` sixty-second) — the loop-watchdog OPEN, pods from 31128

- OPEN (bot, rules-correct): 31128 / 6 / 848 — seat 3 attacked with a stolen Grizzlegom whose trigger drained 35 / gained 35
  (so ~35 Islands too: every land all types) and, by the life totals, decked itself on the draw clause the moment its
  victim died → CR 104.4a draw (inferred from the trace, library size not printed).
  `decking_misplay` covers casts / activations only; an attack trigger's `Draw` amount is a `Value`, not a `Const`.
  → ✅ both this run and the sixty-third landed a guard; merged into the sixty-third's `drop_decking_attacks`, made
  strict (`< lib`): 848 read 33 Islands over 33 cards at declaration and two Overlord of the Hauntwoods attack triggers
  added Everywhere lands before Grizzlegom resolved. The replay ends decided.

### CLAIMED 2026-12-09 (Commander run, `modern_decks` sixty-first) — the sixtieth's leftovers, pods from 31124

- OPEN, **the mandatory-loop watchdog draws a loop a choice could break** (CR 104.4b needs *only* mandatory actions):
  `pod_sweep` 31126, `--seats 6 --pod-decks 5657,3631,4515,1587,1365,5704 --games 1 --seed 3115402` (audit build) —
  Boros Reckoner's "that much damage to any target" with every opponent untargetable; the bot aims it at the Reckoner
  itself every time (legal: itself, Clara Oswald, its own face), so `mandatory_loop_watch` sees the anchor repeat and
  draws. Fix shape: a repeat whose cycle contains a bot target/mode choice should re-ask with the repeated pick
  excluded (or the bot should not pick a target that retriggers the source). Ganax + Draconic Visitor (3114132) and the
  two Descent into Avernus all-lose rows are real draws.

### CLAIMED 2026-12-09 (Commander run, `modern_decks` sixtieth) — filed OPEN rows, pods from 31122

- ⚠ (note from the fifty-ninth) **Phytotitan and Manifold Mouse already landed** in `0e1be5f73` (pushed minutes
  before this claim merged); the fifty-ninth did not touch Living Twister or the rest of this list. Workspace clippy
  was 0 at `c7f1db863` (all targets, 76 min).

### CLAIMED 2026-12-09 (Commander run, `modern_decks` fifty-eighth) — who-vs-picker over another player's hand, pods from 31116

- OPEN, cube-frozen exact fixes: Karn Liberated +4 → `ExileFromHandLinked { who: target_filtered(R::Player) }` (the
  caster picked); End of the Hunt → `TargetPlayerThen { OpponentPlayer, PlayerExilesPermanents { filter: (Creature |
  Planeswalker) ∧ HasGreatestManaValueAmongControlled(..) } }` (it targeted the permanent).

### CLAIMED/FIXED 2026-12-09 (Commander run, `modern_decks` fifty-sixth) — per-type attack tally, batch picks, searchers, pods from 31111

- 🟡 Mogg Assassin: the lost flip destroys the targeted creature's controller's pick — at resolution, not as a target.

### CLAIMED/FIXED 2026-12-09 (Commander run, `modern_decks` fifty-fourth) — attacks into a full damage shield, pods from 31105

- ⚠ **The candidate was misdiagnosed:** no seat held Solitary Confinement. The wall was Noble Heritage (CR 702.16j:
  "you gain protection from that player until your next turn"), and Krenko's bot *bought* it every upkeep by taking the
  two counters. Read the board (a temporary `eprintln` of each seat's permanents + `no_damage_reaches`) before trusting
  a filed diagnosis.

### CLAIMED/FIXED 2026-12-08 (Commander run, `modern_decks` fifty-third) — cast-window census, Aura fixes, pods from 31102

- ⚠ **Already landed by the fifty-second (`792e50d5c`, pushed minutes after this claim):**
  `structural_audit::every_audit_gate_holds` (dumps written in-process via `crabomination::dump_cards`,
  `audit_gates.py --list-dumps` / `CRAB_GATE_DUMPS`, 26 s, skipped without python3). Verified it fails on a red gate.
  Nothing more to build for "gates in the suite"; pods 31102+ remain yours.

### CLAIMED/FIXED 2026-12-08 (Commander run, `modern_decks` fifty-first) — the combat batch, then the may-cost census

- OPEN: `OtherThanTriggerSubject` stamped only where `mentions_trigger_subject` looks (the concurrent
  `structural_audit` gate `78b1ecf45` now checks the target-filter half).

### CLAIMED/FIXED 2026-12-08 (Commander run, `modern_decks` fiftieth) — class sweeps, not bands

- OPEN (found, not built): **a combat-damage `once_per_batch` trigger can't read its batch.** `combat.rs`'s
  `DealsCombatDamageToPlayer` dispatch dedupes per (listener, damaged player) via `combat_trigger_fired_this_step` and
  never goes through `trigger_effect_for`, so `WithTriggerBatch` / `OverTriggerBatch` ids stay empty there (tried for
  Zurgo and Ojutai's "return one of those Dragons": the pick saw nothing). Fix: collect the sub-step's dealers per
  key before pushing, or rewrite the effect when the deduped trigger fires; it is the combat hot path — price it on
  `--bench`. Unblocks Zurgo and Ojutai and any "one or more creatures deal combat damage … those creatures" card.
  Frozen (add to the pile): Sphinx's Approach, Corpse Dance, Liliana the Last Hope, Overlord of the Balemurk, Ichorid,
  Dauthi Voidwalker, Grapple with the Past, Zaffai, Embrace the Paradox, Mind Roots.

### FIXED/OPEN 2026-12-08 (Commander run, `modern_decks` forty-ninth) — the last three rulings bands, four classes

- OPEN: the three tables' OPEN lines. 💡 Recurring shapes worth a primitive: "you choose a card" written as
  `Selector::Take`/`TakeGreatestManaValue` (Wormfang ×4, Tymaret, Urza's Tome, Shimian Specter — the forty-seventh's
  class, still ~10 rows); `Cloak { from_hand }` with no pick; `domain_dig` / `LookTopKeepOneRestToGraveyard` with no
  "up to"; Shape Stealer / Zurgo and Ojutai reading one trigger subject for a per-object batch.

### FIXED/OPEN 2026-12-08 (Commander run, `modern_decks` forty-eighth) — two delayed-trigger classes + band 20251-21050

- OPEN: INCOMPLETE_CARDS "ranks 20251-21050" OPEN line.

### FIXED/OPEN 2026-12-06 (Commander run, `modern_decks` forty-seventh) — CR 614.1c class + band 18651-19450

- OPEN: INCOMPLETE_CARDS "ranks 18651-19450" OPEN line.

### FIXED/OPEN 2026-12-06 (Commander run, `modern_decks` forty-sixth) — rulings band 16251-17050 + two classes

- ⚠ `Effect::GrantKeywordToMatchingThisTurn` matches its filter card-locally (printed keywords), so "creatures without
  flying can't block this turn" (Gruul Charm) can't move to it without catching granted flyers — needs a computed-read
  variant; Seismic Stomp / Falter are fine (no keyword in the filter).
- OPEN: INCOMPLETE_CARDS "ranks 16251-17050" OPEN line.

### FIXED/OPEN 2026-12-06 (Commander run, `modern_decks` forty-fifth) — rulings band 15051-15850 + four leads

- OPEN: INCOMPLETE_CARDS "ranks 15051-15850" OPEN line (Transforming Flourish, Tale of Tamiyo IV, Anafenza, Verdant
  Mastery, Uba Mask, Bucolic Ranch, Call to the Kindred, Cauldron Haze, Consume Spirit). Cube-frozen: Promise of Power.
- ⚠ Equipment-granted abilities modelled on the Equipment (`tap_other_filter: IsHostOfSource`) are activated by the
  Equipment's controller; the rulings give the choice to the equipped creature's controller (differs only after a
  steal). Not built.

### FIXED/OPEN 2026-12-06 (Commander run, `modern_decks` forty-fourth) — rulings band 13451-14250, three censuses

- OPEN (engine): `AdditionalCastCost::ExileFromGraveyard` auto-picks the lowest MV (Draconic Intervention's X);
  Demonmail Hauberk's equip sacrifice auto-picks (and may take the target); Clarion Conqueror's planeswalker lock
  (no lock on the loyalty path); an ability → source selector (Interdict's "that permanent"); a "during your next
  turn only" may-play duration (Galvanic Relay); owner-keyed "died this turn" (Fresh Meat). Cards: INCOMPLETE_CARDS.

### FIXED/OPEN 2026-12-06 (Commander run, `modern_decks` forty-fourth) — rulings pass 12651-13450, four classes

- OPEN: see INCOMPLETE_CARDS "ranks 12651-13450" (Whiskervale Forerunner, Rinoa, Reverse the Sands, Quicksilver
  Fountain's lingering Island, Treachery, Varina's attack snapshot, Aerie Ouphes' persist LKI, the host-tap
  summoning-sickness gap on `tap_other_filter: IsHostOfSource`). Cube-frozen exact fixes: Thundertrap Trainer,
  Thieving Magpie, Warren Instigator, Somber Hoverguard (the frozen pile is now ~52 cards).

### FIXED/OPEN 2026-12-05 (Commander run, `modern_decks` forty-third) — rulings passes over seat ranks 10251-11850, two classes

- ⚠ Two agent claims were wrong: Greenwarden's "if you do" (the `may_cost` move-this arm already refuses) and
  `EventScope::ActivePlayer` step triggers (`fire_step_triggers` reads it as "your step"). Both are in the brief's
  do-not-report list now.
- OPEN: Confusion in the Ranks (target chosen by the entering permanent's controller, computed types), Autumn's Veil
  (blue/black-only variants), Fork (red copy), Steam Augury (pile roles reversed; `FactOrFiction` needs a chooser
  flag), Fairgrounds Trumpeter / Rowdy Research (per-turn tallies), Devouring Greed (additional cost), Star Pupil,
  Nine Lives, Rampage of the Clans, Archghoul of Thraben, Avacyn's Judgment; auto-picks Breath of Fury (engine
  arm), Harold and Bob, Assimilation Assessor, Aerith Rescue Mission, Desperate Gambit. Cube-frozen exact fixes:
  Thopter Foundry, Killian's Confidence, Prized Amalgam, Null Rod + Stony Silence (mana abilities), Bone Shredder,
  Saheeli Rai, Sab-Sunen (the frozen pile is now ~48 cards).

### FIXED/OPEN 2026-12-05 (Commander run, `modern_decks` forty-second) — rulings passes over seat ranks 8651-10250, six classes

- OPEN: Calamity (one pick per repetition), Peace in Our Time (player-level "can't attack this turn"), Red Sun's
  Twilight token artifacts, Hoofprints' may; cube-frozen exact fixes: Brightglass Gearhulk, Knight of the Reliquary,
  Urza Chief Artificer, Restless Cottage, Opposition, Aether Figment (the frozen pile is now ~39 cards).

### FIXED/OPEN 2026-12-05 (Commander run, `modern_decks` forty-first) — rulings passes over seat ranks 6651-8650, three engine fixes, an affinity class

- OPEN (each filed in INCOMPLETE_CARDS): Mechtitan Core's four, Battlefield Improvisation's Equipment pick, Yidaro's
  per-seat cycle count, Unable to Scream, Shifting Grift's two-target Spree modes, Spellweaver Helix
  (`ImprintFromGraveyard` auto-picks), Dollmaker's Shop per defender, Flayer of the Hatebound, Reason // Believe,
  Vraska the Unseen's damager binding, Jailbreak, What Must Be Done / Denry Klin (enters-with as a trigger), Dauntless
  Dourbark, Glaring Spotlight, Glen Elendra Guardian, Protector of the Wastes, Armory Automaton. Cube-frozen with exact
  fixes: Embrace the Paradox, Phyrexian Revoker, Nowhere to Run, Overlord of the Balemurk, Metamorphosis Fanatic,
  Solemnity, Hellrider, Goblin Chainwhirler, Kinsbaile Cavalier, Ardent Plea — the frozen pile is now ~33 cards.
- ⚠ Agent false positives this run: Grazing Gladehart (`landfall` *is* `LandPlayed`, which hears every land entering),
  Djeru and Hazoret (the grant is cast through `CastFromZoneWithoutPaying`, already free). Read the engine before
  trusting a "this variant does X" claim.

### FIXED/OPEN 2026-12-05 (Commander run, `modern_decks` fortieth) — rulings passes over seat ranks 5451-6650, three classes

- OPEN: Gilded Drake's "still resolves if its target becomes illegal" (no fizzle-immunity flag); Mister Hyde's counter
  pick; Nessian Wilds Ravager (cube-frozen: Monstrosity shipped, prints Tribute 6); Botanical Brawler's per-permanent counter tally; Fire Covenant's 8-target cap; Skyknight Squire's Knight type;
  Lair of the Hydra X ≥ 1. Cube-frozen with exact fixes (INCOMPLETE_CARDS): Grim Affliction, The Endstone, Umezawa's
  Jitte, Welcome to Sweettooth, Restless Spire, Cursed Totem, Blood Seeker — the frozen pile is now 19 cards.

### FIXED/OPEN 2026-12-05 (Commander run, `modern_decks` thirty-ninth) — rulings passes over seat ranks 3851-5450, four classes

- OPEN (each read, filed in INCOMPLETE_CARDS): Satoru's "no mana spent", Transmute Artifact's in-effect sacrifice,
  Muxus's "all", Snort's empty-hand opt-in, Shrieking Drake's untargeted bounce, Orvar's pick, Sorin Lord of
  Innistrad's −6 iteration, Reach the Horizon's distinct names, Inquisitive Glimmer's unlock discount, Historian's
  Boon's trigger timing, Lair of the Hydra's X ≥ 1, Skyknight Squire's Knight type, Dominus of Fealty's own-target,
  Dragon's Fire's resolution-time power, Reckless Crew's Equipment pick, Morningtide's Light past 8 targets, Hammer of
  Purphoros's enchantment Golem, Battle for Bretagard III's pick. **Cube-frozen with exact fixes named** (apply at the next retrain): Collector
  Ouphe, Goblin King, Leyline of the Guildpact, Malevolent Rumble, Burgeoning, The Endstone, Stubborn Denial, Get
  Lost, Vorinclex Voice of Hunger, Den of the Bugbear, Eldrazi Confluence, Search for Azcanta, Banefire, The Mightstone
  and Weakstone; SOS-frozen: Vastlands Scavenger.

### FIXED/OPEN 2026-12-05 (Commander run, `modern_decks` thirty-eighth) — classes, rulings pass 3451-3650

- ⚠ INCOMPLETE_CARDS' prose "Residue" lines drift stale (Carpet of Flowers, Emergence Zone, Spell Swindle were
  long fixed): read the def before working a residue line.

### FIXED/OPEN 2026-12-04 (Commander run, `modern_decks` thirty-seventh) — the thirty-sixth's OPEN residue

- OPEN (each read and declined this run): rad
  counters (All Will Be One — a new `GameEvent` for one card); Draugr Necromancer's snow-only "any type" spend (a
  partial relaxation of the payment solver); Mycosynth reads that bypass `off_battlefield_colors`; Mindbreak Trap /
  Curse of the Swine / Clever Concealment target caps (bite only past 8 targets).

### FIXED/OPEN 2026-12-04 (Commander run, `modern_decks` thirty-sixth) — the residue primitives, by seat count

- OPEN: rad counters for All Will Be One (no rad event); Pain for All's LKI power; Noxious Assault's block poison
  has no placer; Mycosynth Lattice for reads that bypass `off_battlefield_colors`; Mindbreak Trap / Curse of the
  Swine / Clever Concealment target caps; Coat of Arms counts printed creature types (`PumpPerSharedType` runs in
  the layer gather — needs the layer-4 dependency); Jubilant Skybonder's tax counts one target; Necromancy's
  instant-speed cleanup sacrifice; Scourge of the Throne's filtered first attack; The Earth King's attacker count at
  resolution. `audit_panics` reads 10 bare (fixture builders in `server/blunder.rs`, `honest.rs`, compiled policy
  parses in `selfplay.rs` — not reachable from bot self-play; an allowlist or `Result` is the fix).

### FIXED/OPEN 2026-12-04 (Commander run, `modern_decks` thirty-fifth) — rules leads, an Aura-ability class

- OPEN, unchanged: Exploration Broodship, Animation Module (counter kind),
  ripple's optional reveal, The Last Agni Kai, Emrakul the World Anew, Norn's Annex, Riveteers Confluence.

### FIXED/OPEN 2026-12-04 (Commander run, `modern_decks` thirty-fourth) — rulings bands 2651-3450

- OPEN (the agents' residue; each is a primitive): Fight's back-swing excess (Last Agni Kai), "protection from
  permanents cast this turn" (Emrakul, the World Anew), additive color on `EntersAsCopy` (Jolly Balloon Man),
  colorless-Eldrazi spend restriction (Eldrazi Temple), a chosen keep-set (Slaughter the Strong), {W/P} attack tax
  (Norn's Annex), a threshold-crossing station grant (Exploration Broodship), an exile-from-battlefield event
  (Syr Vondam), ripple's optional reveal (Thrumming Stone), counter-kind choice (Animation Module).

### FIXED/OPEN 2026-12-04 (Commander run, `modern_decks` thirty-third) — rulings band 1851-2050, the target-opponent ratchet

- OPEN: Mycosynth Lattice off-battlefield colorlessness (INCOMPLETE_CARDS).

### FIXED/OPEN 2026-12-03 (Commander run, `modern_decks` thirty-first) — rulings pass over seat ranks 451-850, two bug classes

- OPEN (read, not fixed): Chandra, Torch of Defiance's first +1 (cast during resolution or take 2 now — needs a
  resolution-time cast offer); Cut a Deal (per opponent who drew); Expressive Iteration (the exile / bottom split is
  library order, not a choice); Birgi's boast-twice; Helm of the Host's token haste is EOT; Gitaxian Probe opponent-
  only; The Ozolith's leave half is a static (×2 only via non-legendary copies — negligible) and its combat trigger has
  no intervening "if it has counters"; Fact or Fiction's pile split is a fixed rule.
- ⚠ The two intermediate commits `da0591e25` / `b02f339bb` (a conflicted rebase) leave `modern::rulings_pass` unparsable;
  `9415b1e8a` repairs it — skip them in a bisect of the `modern` binary.

### FIXED/OPEN 2026-12-03 (Commander run, `modern_decks` thirtieth) — rulings pass over seat ranks 151-450, intervening ifs

- OPEN — intervening ifs left (one at a time, each with a test — fire-time context differs): kicked / "if you cast it" /
  prowl / surge / sneak / web-slinging self-ETBs (~35; Thieving Skydiver's X shape), defending-player attack rows
  (Reaper of Night, Robber of the Rich), Mangara the Diplomat, Suppressor Skyguard, dies-with-counters (Ambitious
  Augmenter, Basri's Lieutenant, Ochre Jelly, Deathknell Berserker), mana-spent cast rows (Boromir, Vexing Bauble,
  Drowner of Truth, Tokka & Rahzar), Callow Jushi / Cunning Bandit / Curious Obsession (pushed triggers).
- ✅/OPEN — **the reverse class** (Valakut, Archaeomancer's Map): an event trigger whose intervening if lives only in
  `EventSpec.filter`, with no `Effect::If` body, is never rechecked on resolution (only `fire_step_triggers` sets
  `PendingTriggerPush.intervening_if`). `audit_intervening_if.py --recheck` (added concurrently by `47bae363a`; this run's `--filter-only` merged into it) lists ~409 seated rows; most are
  immutable once true ("if you cast it", kicked, mana spent, "you attacked this turn") and need no recheck. New
  `shortcut::recheck_filter` (the filter becomes an `If` body too; only for filters with no `TriggerSource` part —
  event identity must not be rechecked) on 50 board-state rows (Bloodhall Priest, Blizzard Strix, the Hedge-Mages,
  Vraska the Cutting Glare, Sigarda Champion of Light, Ishkanah, Redemption Choir, Headless Specter, …). Check after a
  wrap: `dump_cards --trigger-events`, an `If` body whose cond names `TriggerSource` (Adaptive Training Post and
  Archivist of Gondor were reverted for that). OPEN: the rest of the 409 — rows whose "if" shares the filter with an
  event-identity part need the part split by hand (Field of the Dead, Genesis Chamber, Crown of Gondor, Hulkling).
- OPEN (read, not fixed): **Bident of Thassa** grants `MustAttack` to the creatures present at resolution, not a turn-long rule
  (late hasty creatures escape, Humility strips it); **The Ozolith** feeds only the first Ozolith and its leave half is
  a static, not a trigger; **Supreme Verdict** destroys one at a time (`ForEach`), missing the batched-destroy path
  Dr. McCoy's replacement reads; **Mox Amber** reads printed colors / supertypes. Always-right "may" dropped
  (not fixed, no bot decision lost): Tireless Tracker, Rampaging Baloths.

### FIXED 2026-12-03 (Commander run, `modern_decks` twenty-seventh) — the last "any number of target …: all" rows

- Open (exposure only, not reproduced): the twenty-fifth's Hammer of Nazahn decline is specific to Dan Lewis's granted
  Equipment — a plain Equipment entering under Hammer is accepted by `decide_optional_trigger`.

### FIXED 2026-12-03 (Commander run, `modern_decks` twenty-sixth) — X-target activations, gift player slots, a creature-copy dedupe

- OPEN (observation): 30370 / 8 seats / game 145 (`--pod-decks 5283,5594,5571,2236,5176,5517,6038,3055 --first 145`)
  ran 5,163 turns to the action cap (14 s): Omen Machine ("players can't draw") on six empty libraries, Magus of the Moat
  holding every attacker, and Innkeeper's Talent's +1/+1 counter each turn keeps CR 104.4's digest moving — the same
  shape as the twenty-fourth's Platinum Angel lock. A "no seat can progress" detector would end both.

### FIXED 2026-12-02 (Commander run, `modern_decks` twenty-fifth) — a second never-returning pod block: Dan Lewis Equipment, a re-probed cascade

- OPEN: the Hammer of Nazahn "may attach that Equipment" is declined on every Dan Lewis token (the bot's optional-trigger
  sim reads a flat +1/+0 as no gain) — the "Equipment auto-attach scope" lead in NEXT.

### FIXED 2026-12-02 (Commander run, `modern_decks` twenty-fourth) — a never-returning pod block, battlefield-order untaps, a mana ability

- OPEN (observation): seed 30340, 8 seats, game 651 (`--pod-decks 892,1516,471,4813,5308,6138,1755,1676 --first 651`)
  ran 1,044 turns / 574,002 actions to the action cap (~300 s of the block): the last two seats both hold Platinum Angel
  (one also Platinum Emperion), both libraries empty, p4 at −518,437 life. A real lock — but the board never repeats
  (903 Zombie Druids from Mesmeric Orb + Out of the Tombs), so the no-progress watch never arms. A "no seat can lose"
  detector (every living seat under a can't-lose static with nothing able to remove it) would end it as a draw early.
- OPEN: Mishra's Helix (unseated) converts the same way as Krosan Restorer / Wave Elemental — the bot's
  `auto_targets_for_effect_all_slots_x` fills an activated `ApplyToTargets` (checked this run); Candelabra's X slots want
  `TargetsExactlyX` at an activated X.

### FIXED 2026-12-02 (Commander run, `modern_decks` twenty-third) — printed "target" vs untargeted encodings

- OPEN (reviewed, not fixed): Wave Elemental / Mishra's Helix / Candelabra / Krosan Restorer's threshold (an activated
  "up to N / X target" fan-out wants the bot's `additional_targets` checked first), Weaver of Lies / Chong and Lily /
  Paradoxical Outcome ("any number of target …": all), Turtle Tracks / Curse of Surveillance ("any number of target
  players"), Spectral Searchlight ("choose a player" encoded as a target).

### FIXED 2026-12-01 (Commander run, `modern_decks` eighteenth, `01WRuXc32G`) — in-body approximations, owner's-control flips

- Open, recorded: Zaffai (SOS) and Jadzi (cube) are frozen-pool residuals; Back for Seconds, Salvation Swan, Song of
  Freyalise (revoke at upkeep, not untap — `GrantActivatedAbilityToMatching` knows only EOT / permanent).

### FIXED 2026-12-01 (Commander run, `modern_decks` fifteenth) — a left source's identity, object colors vs pips

- OPEN: a rerouted combat hit's triggers still fire inline, not in the CR 510.2 batch. The memo's whitelist could take
  more value shapes (`Value::Sum`, graveyard counts) if a pod finds another copy swarm.

### FIXED 2026-12-01 (Commander run, `modern_decks` fourteenth) — cast vs put onto the battlefield

- OPEN (read, not built): granted *colors* of an off-battlefield source (`printed_colors()` in the funnel's protection /
  Sulfuric Vapors reads); `split_cast`, `cast_as_prototype`, `entered_by_cast` stay with their own paths (not in the list);
  a rerouted combat hit's triggers still fire inline, not in the CR 510.2 batch.

### FIXED 2026-11-30 (Commander run, `modern_decks` thirteenth) — an ability whose source left the battlefield

- OPEN (read, not built): printed keywords / colors only — an off-battlefield source's *granted* keywords (an anthem's
  lifelink) are not in `lki_clone`. Other spell-only stamps that may want an ability arm: `resolving_spell_lifelink_seat`,
  `resolving_spell_deathtouch_seat` (both "spells you control have …", correct as spell-only). Blood of the Martyr is
  still whole-turn; a rerouted combat hit's triggers still fire inline, not in the CR 510.2 batch.

### FIXED 2026-11-30 (Commander run, `modern_decks` twelfth) — rerouted combat damage, and the funnel arms combat never read

- OPEN (read, not built): ~~Martyrs of Korlis in combat~~ (✅ thirteenth run); Blood of the Martyr is whole-turn rather than once per creature;
  the combat resolver fires a rerouted hit's triggers inline, not with the step's CR 510.2 batch.

### FIXED 2026-11-29 (Commander run, `modern_decks` seventh, `01WRuXc2os`) — a pod stall, two primitives, 21 residuals

- ✅ Residuals: Fall of the Impostor / Crush Underfoot (tie / Giant chosen), Patch Up / Scout for Survivors / The War in
  Heaven / Tocasia (targets on the existing `R::SlotsTotalManaValueAtMost` — a wrapper was half-written and reverted
  when the atom turned up), Wicked Slumber (each stun counter placed by choice), Zethi (`CapTargetsAt` over
  `TimesKicked`), Dai Li Agents (`SlotGroups`), Invoke the Ancients (exactly one counter), S.S. Botany Bay (each player
  picks), Ride Down (this combat's partners).

### FIXED/OPEN 2026-11-29 (Commander run, `modern_decks` fifth) — the first upkeep, a doubler-copy runaway, six residuals

- ✅ Residuals: Hide in Plain Sight looks at five and cloaks the two chosen (cube card); Ashnod's Intervention's exile
  half (a `WhenTargetLeavesBattlefieldThisTurn` watcher — a granted leave trigger is gone with the card before
  dispatch); Dire Undercurrents' discard targets any player; Crypsis is protection from opponents' creatures only;
  Hellspark / Out of Bounds docs were stale (unearth and assist are modelled). Cloak cites CR 701.58 (702.182 is Job
  Select).

### FIXED/OPEN 2026-11-29 (Commander run, `modern_decks` fourth) — enchant-player hosts, the draw-instruction funnel, five residuals

- **OPEN (stall, Commander only):** token-engine board caps are the whole undecided residue besides CR 104.4a draws —
  Mondrak + Helm of the Host + Divine Visitation (950 Angels, `--seats 7 --pod-decks 6214,1180,2956,5372,3036,631,832
  --seed 29770 --first 260`), Jinnie Fay + Doubling Season + Parallel Lives + Rabble Rousing (977 Cats), an Ally
  engine (985). The cap fires before the swarm attacks.

### FIXED/OPEN 2026-11-29 (Commander run, `modern_decks` third) — CR 700.2b multi-mode triggers, dead modal abilities, two pod caps

- **OPEN (perf, Commander only):** a 6-seat game took 81.5 s (`--pod-decks 2200,2111,6234,5390,5581,3445 --seed 29763
  --first 465`): a Dualcaster Mage + Face Yourself chain (832 on the stack) leaves hundreds of attackers; the bot's
  DeclareAttackers took 10.7 s and combat damage 20 s, every gdb sample in `fire_combat_damage_triggers` (PERF
  candidate).
- ⚠ A `ChooseN` modal *spell* still picks at resolution (Steal the Show, Silverquill Verse — 2-player pools).

### FIXED 2026-11-28 (Commander run, `01WRuXc3Nf`) — the cube freeze lifted for target-deck defects, a 14-minute pod game

- ⚠ **A shape-matcher on an effect's top level breaks when a fix wraps it in `Seq`** — `loyalty_pick::impulse` lost
  Chandra's impulse +1 (caught by `bot_walker_takes_the_impulse_plus_over_the_mana_plus`). Grep the bot for the variant
  before wrapping a shipped effect.
- Left (exposure / niche): Hawkeye, Battletide Alchemist, Mikey & Don, Invasion of Ikoria's always-search, Kargan
  Intimidator, Chief Montgomery Scott (`PutFromHandOntoBattlefield` has no pre-entry stamp), Kraven, Aragorn.

### FIXED 2026-11-28 (Commander run, `01WRuXc4cX`) — Falcon's target, a combat-scoped fog, CR 121.3

- ⚠ **The sweep's one action cap is a real lock, not an engine loop:** seed 29682, 8 seats, `--pod-decks
  3319,5275,3600,6224,311,605,1160,3474 --first 257` — four survivors, Intruder Alarm (no untaps) + Hushbringer (no ETB
  triggers, so the Alarm never untaps anything) + Omen Machine (no draws) + empty libraries: no player can attack or
  lose, 7,661 turns. Psychic Vortex's age counters grew every turn (the CR 121.3 bug), so the no-progress watch never
  saw a repeat; with the fix the Vortex is sacrificed. Nothing in the CR ends such a game (CR 104.4b is mandatory
  loops only); the action cap is the right outcome.

### FIXED 2026-11-28 (Commander run, `01WRuXc6wB`) — six residuals, four primitives

- ⚠ `audit_decision_plumbing.py`'s one `DEAD` (`effects/mod.rs`, `GuessTopCardKind`) is a false positive: both arms
  stay reachable on a `false` guess.

### FIXED 2026-11-27 (Commander run, `01WRuXc4b7`) — Whtz and nine legal gap pairs

- ⚠ Don't edit the tree while the suite compiles: a mid-build edit fails it as a compile error (cost one suite run).

### FIXED/OPEN 2026-11-27 (Commander run, `01WRuXc6sk`) — 39 Star Trek seats, six primitives

- OPEN: The Eighth Doctor // Yasmin Khan needs Over the Top (each player reveals per nonland permanent, permanents
  enter, the rest to graveyards). ~17 zero-gap Doctor / companion / Background pairs (`edhrec_scan_pairs.py --legal
  --max 0`, ranks 3407-6963) stay unseated per the earlier policy. Lava Coil (cube, frozen) still approximates its
  exile rider with a toughness check; `Effect::ExileIfWouldDieThisTurn` is the exact shape (Khaaaaaaaaaaaannn!).

### FIXED/OPEN 2026-11-27 (Commander run, `01WRuXc2yT`) — a land-type recursion, two residuals, 10 seats

- OPEN (PERF candidate 2026-11-27): Sword of the Squeak on a ~300-token board, 5-8 s an action.

### FIXED/OPEN 2026-11-27 (Commander run, `01WRuXc4uj`) — Assist, random discard, an optional-loop cap, 3 seats

- OPEN: Assist on the other cast paths (flashback, foretell, alternative costs); with convoke / delve it is not offered.
- OPEN: Chira's "select targets at random" (`Selector::RandomOf` / `RandomAmong` / `TakeRandom` have no event path).

### FIXED/OPEN 2026-11-27 (Commander run, `01WRuXc5RU`) — seven closers' primitives, two walker bugs

- OPEN: Chira's "select targets at random" — `Selector::RandomOf` / `RandomAmong` / `TakeRandom` have no event path.

### FIXED/OPEN 2026-11-26 (Commander run, `01WRuXc5Gy`) — coven / gated-static cost, CR re-pin, Massimo

- OPEN: Sahir — `GameEvent::LifeLost` carries no cause and the dispatch runs in `perform_action` after the outermost
  resolution has cleared `resolution_causer`, so "a spell or ability you control causes you to lose exactly 1 life" can't be
  read off the event; cheapest shape is a synthesized event pushed at the end of the outermost resolution
  (`effects/mod.rs`, where the causer is still set) for each `LifeLost` of the causer; Eminence exists
  (`TriggerZone::CommandZoneToo`). Itazura (opponents' secret numbers), Yume (granted assist + the assisting seat's
  choice), Miss Highwater (contract counters, lose-game token copies).

### FIXED/OPEN 2026-11-26 (Commander run, `01WRuXc3U3`) — `--pod-random`, two pod bugs, 17 seats, two Rulebreakers

- OPEN cards (Commander-legal EDHREC singles short only their commander): Itazura, Yume, Miss Highwater, Sahir —
  each a new primitive (DECK_FEATURES `01WRuXc3U3`). Chief Montgomery Scott's deck moved to five missing.

### FIXED/OPEN 2026-11-01 (Commander run, `01WRuXc4Bu`) — 26 Star Trek seats, four primitives

- OPEN: Chief Montgomery Scott (an "enters with X counters" rider on a put-from-hand), Worlds Within Worlds; the
  three-card Star Trek decks (Georgiou, Brad Boimler, Scotty Miracle Worker, Zero, M'Ress, Armus, Khan).
  `edhrec_scan_pairs.py --legal --max 0` lists ~20+ complete partner / Background / Doctor pairs not seated (closed by
  earlier runs' cards, so not seated under the "your own cards" rule).

### FIXED/OPEN 2026-11-01 (Commander run, `01WRuXc3G1`) — 22 Star Trek seats, four primitives

- OPEN: Q, Stacking the Deck; La Forge, Thoughtful as Ever (a placer-aware any-counter registry). See TODO NEXT line 5.

### FIXED/OPEN 2026-11-01 (Commander run, `01WRuXc5aX`) — the Equipment half of CR 603.3a

- ⚠ Residual shape: `AttachedTo(This)` reads the *current* host, so an Equipment moved in response retargets "that creature".

### FIXED/OPEN 2026-10-30 (Commander run, `01WRuXc67u`) — a 25-minute pod decision, a copy event's subject, strict sweeps

- **Open:** the rank top is still choice exposure (Dawnhand Dissident, Battletide Alchemist, Hawkeye, Mikey & Don);
  Sphere of Annihilation's exile is one object at a time (no MV-vs-counters filter for one simultaneous `Exile`).
  Lead: a scratch scan of `effects/mod.rs` finds 41 arms with an early `return Ok(())` ahead of a logged ask and no
  `clear_answer_log` — the demonstrate shape; each leaks only if its subject vanishes while the ask is parked (a
  concession), and the leak is dropped at resolution end, so it shows only under `CRAB_ANSWER_LOG=strict`.

### FIXED/OPEN 2026-10-30 (Commander run, `01WRuXc3kK`) — strict sweeps, a face-down manifest leak, a craft-exile origin, cast-condition probes

OPEN:
- ⚠ **Cube-frozen, written up, not shipped** (each doc names the fix; landed and reverted in this run, `9a104ccda`):
  Amped Raptor (the printed card exiles until a *nonland* card, charges {E} equal to its mana value, and only when
  cast from hand — the reverted `ExileUntilNonlandMayPayEnergyToCast` is in `c7b0dc4c8`), The One Ring and Doomsday
  Excruciator (no "if you cast it" gate — `TriggerSourceEnteredByCast`), Wilt-Leaf Liege (no opponent-discard deploy
  — `opponent_discard_deploys`). Apply with the next net retrain. The Ring and the Raptor were already on
  INCOMPLETE's cube-frozen row; the Excruciator and the Liege join it.

### FIXED/OPEN 2026-10-29 (Commander run, `01WRuXc6Fk`) — the take-spent once-a-turn class, residual rank, pod sinks

OPEN:

### FIXED/OPEN 2026-10-29 (Commander run, `01WRuXc2ns`) — strict-sweep answer-log leaks, mid-resolution mana abilities, granted graveyard triggers

OPEN:

### FIXED/OPEN 2026-10-29 (Commander run, `01WRuXc672`) — target-shaped residuals, four rules classes, audit and census sweeps

OPEN:
- ⚠ **Cube-frozen, written up, not shipped: Power Depot's modular never fires** — `shortcut::modular_dies` is
  `on_dies` (`CreatureDied`) and Power Depot is a noncreature artifact land (CR 702.43a: "put into a graveyard").
  The fix is Blaster's back-face shape (`EventKind::PermanentDied` on Power Depot's own trigger, now safe on both
  death paths); changing the shared helper would move the Arcbound cube cards too.

### FIXED/OPEN 2026-10-29 (Commander run, `01WRuXc33x`) — seated-deck rows by rank, CR 508.4's defender pick, untap / charge sinks

OPEN:

### FIXED/OPEN 2026-10-28 (Commander run, `01WRuXc2p1`) — pod-mined bot losses, a control-duration class, multi-target loyalty asks

OPEN:

### FIXED/OPEN 2026-10-28 (Commander run, `01WRuXc3Wv`) — 26 seated-deck rows, seven primitives, a prevention class

OPEN:

### FIXED/OPEN 2026-10-27 (Commander run, `01WRuXc6pH`) — seven primitives, 19 seated-deck rows, stale docs

OPEN:

### FIXED/OPEN 2026-10-27 (Commander run, `01WRuXc6yK`) — emblem abilities, the Revolt funnel class, five primitives

OPEN:

### FIXED/OPEN 2026-10-27 (Commander run, `01WRuXc5`) — 70 seated-deck residuals, two primitives, the creature-damage watcher class

OPEN:

### FIXED/OPEN 2026-10-26 (Commander run, `01WvrAp6`) — the CR 603.12 lane, dropped "may"s, the loop-splice ratchet

OPEN:

### FIXED/OPEN 2026-10-26 (Commander run, `01AsBSRF`) — 40 seated-deck cards, six engine primitives, two stale-row sweeps

OPEN (audited cheap, not done — each needs a bot-pick decision first):

### FIXED/OPEN 2026-10-26 (Commander run, `01GQxp2B`) — 26 seated-deck cards, stale residual docs, the mana-ability lock

OPEN:

### FIXED/OPEN 2026-10-25 (Commander run, `01NTUmZf`) — a CR 732.2a drain shortcut, eight player-chosen returns, bot protection picks

OPEN: the Skypainter pod (6-seat `--pod-decks 6054,2881,4375,3323,4191,834 --seed 1073858`) still decides in ~590 s —

### FIXED/OPEN 2026-10-25 (Commander run, `01M3bbRx`) — the targeted-player event, chosen-source redirects, a CR 903.4f misreading

~~OPEN: the Enduring Tenacity + Exquisite Blood drain against a 22,562-life seat runs to the action cap (8-seat `--pod-decks 3901,5276,901,1843,4744,4931,1048,1498 --seed 1071172`) — finite, so neither loop watch fires; a CR 732.2 shortcut for a two-trigger drain would end it.~~ Fixed by `01NTUmZf` (`game/drain_shortcut.rs`). Board caps 7 / 8,380 at seeds 10702-10703 (Scute Swarm, Hare Apparent, Saheeli, Tireless Tracker; all reproduce on the session's base binary).

### FIXED/OPEN 2026-10-25 (Commander run, `01Y6ZRFx`) — the last five EDHREC singles, a state-trigger class, stale residual docs

- ⚠ **`pod_residuals.py` over-reports**: of the docs checked this run, Secluded Starforge (19 decks), Leatherhead (13) and
  Ringing Strike Mastery (7) named gaps the code had already closed. Read a flagged doc against its body before building.
- **OPEN:** Devouring Rage / Reroute go uncast in 1,000 Molly Hayes pods (the trick heuristic
  never picks a 5-mana pump; Reroute needs an activated ability with one target on the stack) — not plumbing bugs.

### FIXED 2026-10-25 (Commander run, `01M2Ffkh` second pass) — no seats: kicker count, three engine shapes, seven seated-deck rows

- **OPEN, priced:** Karn, Living Legacy (21 decks) needs an emblem that is a damage *source* (`Emblem` has no id);
  Jacob Hauken's free play needs a your-turn gate and land counting on `OneCastPerTurnAmongGranted`; Wizard's
  Rockets' X mana ability (no X on a mana ability); `ActivateLoyaltyAbility` extra targets (human seats only).

### FIXED/OPEN 2026-10-24 (Commander run, `01M2Ffkh`) — 33 seats, a stale layer memo, a sacrifice-cost draw loop, a trigger-stack hang

- **OPEN (board cap, not a bug):** Myrel, Shield of Argive doubling Soldiers each attack against Authority of the Consuls'
  life gain (4-seat, `--pod-decks 2269,4383,1503,4564 --seed 1020504`): exponential tokens reach the 1,024 bound before a
  lethal swing.
- **OPEN (board cap, not a bug) → seat re-seeded:** seat 3074 (Sakashima of a Thousand Faces + Sidar Kondo) at the
  seat test's seed 0x1618 (`--commander --a dflt --pod-decks 3074,1,2,3 --seed 5656`): Nesting Dovehawk populates a
  token Exalted Sunborn under Anointed Procession, each Sunborn doubling the next populate — 69 Sunborns and 882 Birds
  at turn 63. This run's trajectory changes moved the game onto it; re-seeded to 0x7EFE43 (decides at turn 50,
  `92726d5f2`), both overflow shards green at 6,087 seats. Audit sweeps 10164 + 10165 over seats 6055-6086 at 3/4/6
  seats: 250 games, 0 bad.
- **Left on the single list, each blocked on primitives:** Irini Sengir (10: Gloom's activation-cost increase for white
  enchantments, Tourach's Chant's "unless they put a -1/-1 counter", Dunerider Outlaw's "dealt damage to an opponent this
  turn", Leshrac's Sigil's look-and-discard), Major Teroh (Drought), Stockman (Arcum's Whistle, Acidic Dagger, Balduvian
  Shaman), Living Lightning (Lightning Storm), and the Unfinity Attraction decks (Blorpityblorpboop 23, Tusk and Whiskers
  22, Roxi 20).

### FIXED/OPEN 2026-10-24 (Commander run, `01S1RwZ4`) — the counter-placer class, "as long as you control", Livio's bot

- **Open:** Pir's "your team" (no team pods); The Phasing of Zhalfir's lock ends with the Saga, not its control
  (`PhaseOut { until_source_leaves }` has no control clause). Neko-Te's lock is one untap (`SkipNextUntap`; its trigger is granted to the creature, so `TapAndLockWhileSourcePresent` would key on the wrong source). Quicksmith Spy/Rebel: the grant is gated on controlling the chosen artifact, so it comes back if control returns.

### FIXED/OPEN 2026-10-24 (Commander run, `01RsnzAo`) — shipped-card defects by seated-deck count, one stall

- **Open, priced:** Gilanra (only Barracks of the Thousand shares `MarksCast`, never in one seated deck — moot
  until a copy effect matters); Swashbuckler Extraordinaire's per-attacker offer (a targeted "up to that many" over
  `SacrificeAnyNumber` would sacrifice every Treasure under the headless `free` count); Tale of Tinúviel's "as long
  as you control" needs a controller-scoped `Duration`.

### FIXED/OPEN 2026-10-24 (Commander run, `01GE2zTS`) — 16 shipped-card defects in seated decks, three engine classes

- **Open:** Aegar's
  "a spell you controlled" (owner stands in); Beorn's Hospitality's tracking P/T (a 7b grant over `BecomeCreature`).
  An audit of gated statics (`WhileCondition` & co.) whose reader matches the raw effect found only the improvise one.

### FIXED/OPEN 2026-10-21 (Commander run, `01KPxZ3H`) — 21 seats, 61 cards, pod Attraction decks, snow by colour

- **OPEN (lists, after this run):** both are drained of cheap closers. Singles: Hogaak (929, claimed by `01KabMxS` with
  command-zone convoke/delve). Pairs: only Faceless One / Prismatic Piper decks (illegal) and the 1,339 zero-gap pairs
  the convention doesn't seat. ⚠ `edhrec_scan_top.py` has no legality filter (Whtz, Hela, the Un-cards): filter the
  commander AND each missing card by Scryfall's `legalities.commander`.
- **OPEN (bot):** Sunbird Standard's craft is a last-resort sink; Ray of Enfeeblement / Wring Flesh (-X/-1 instants) were
  never cast in 160 Loot pods; Gustha's Scepter is never activated (a hand-stash has no main-phase score).

### FIXED/OPEN 2026-10-21 (Commander run, `01Jywzky`) — 30 seats, 99 cards, the single-commander list

- **OPEN (bot):** Mairsil's deck — Torchling's five abilities, Endling's menace / ±1 and Hateflayer's {Q} shot are
  never activated (census seed 9409); Grand Master of Flowers' lock +1 never chosen over the search +1.
- **OPEN (single-commander closers, each a primitive):** Zevlor (654 — per-opponent copies of a single-target
  spell: model on `copy_redirect.rs`'s Magmarch copy; the one-shot needs a "targets a single opponent or their
  permanent" spell filter, `SpellTargetsMatching` reads permanents only); Hogaak (929 — a graveyard cast paid by
  convoke + delve only, and a bot that assembles it); Jorn (483, ten snow cards — Boreal Outrider needs snow mana spent
  by color, Glittering Frost an enchanted-land-is-snow + extra mana, The Three Seasons' chapter III); Tivadar (Justice
  needs `DealsDamage` with `AnyPlayer` scope for spells: `fire_spell_damage_listeners` walks `YourControl` only;
  Luminesce / Surge of Salvation want a by-colour prevention shield over a seat's creatures — `PreventionTarget` has
  no creatures-of-seat key). ⚠ The rest of `edhrec_scan_top.py`'s one-card list (Itazura, Valko, Yume, Tolabow, …) is
  NOT Commander-legal (Mystery Booster / Unfinity / Star Trek / Marvel promos) — the script has no legality filter.

### FIXED/OPEN 2026-10-21 (Commander run, `01R3xh4r`) — 42 cards, 21 seats, thirteen primitives

- **OPEN (one-gap left):** none legal — Apple of Eden / Springsage Ritual / Gustha's Scepter / Pick-Axe close only Faceless One / Piper decks (illegal). The
  Seventh Doctor + Graham O'Brien needs Attractions (Monitor Monitor, Command Performance). ⚠ 1,343 legal zero-gap pair
  decks are unseated (`edhrec_scan_pairs.py --legal --max 0`): the convention seats only decks a session's own cards close.

### FIXED/OPEN 2026-10-20 (Commander run, `01NkAE5B`) — 46 one-gap closers, 45 seats, two bug classes

- ⚠ Before adding a variant, grep the WHOLE enum: `SpendRestriction::KickedOnly` duplicated `KickedSpellsOnly`
  (reverted) and only core_rules' exhaustive walk caught it.
- **OPEN (one-gap closers left, each a primitive):** Vedalken Squirrel-Whacker (2 decks: the d6 exchange
  replacement in `roll_one_die` — needs a seat-routed ask outside an effect), Invasion of New Phyrexia (2 decks: the
  Teferi back), Barroom Brawl (the opponent to your left + a copy offer), Arcane Proxy (a target filter reading the
  source's power: the walkers resolve only X/converge), Worldpurge, Tombstone Stairwell, Soul Echo, Mindlink Mech,
  Eye of Ojer Taq, Braided Net, Draconian Gate-Bot. Gustha's Scepter and Pick-Axe close only Piper / Faceless One
  decks, which fail legality. ⚠ The bot never activates Forcefield.

### FIXED/OPEN 2026-10-20 (Commander run, `01E4rMUL`) — 190 seats, 527 cards, seven bug classes

- **OPEN (pair list):** nothing of `01E4rMUL`'s — the Seventh Doctor + Graham is `01R3xh4r`'s claim (Command Performance needs ticket counters, a new player counter for proliferate / double / remove-all and the view; Monitor Monitor's "pay {1}: reroll" needs a pay prompt inside `roll_one_die`); the Piper / Faceless One chooser pairs stay unseatable.
- **Left on the 2/3-gap list** (each needs a primitive): Monastery Raid (no "freerunning cost was paid" predicate), Voracious Dragon (Goblins devoured), Flux (see `01FnAVVR`), Three Bowls of Porridge (`ChooseUnchosenMode` picks at resolution, after targets), Worldpurge, Invasion of Arcavios (outside-the-game search), Dimir Strandcatcher (cards put into a graveyard from anywhere but the battlefield), Gonti's Machinations (first life loss each turn), Brand of Ill Omen (a controller-scoped creature-spell lock), Burnout ("the next turn's upkeep", any player's), Banish into Fable (cast-from-hand copies per permanent type), Energy Storm (prevent damage from instants/sorceries), Mana Short (lose unspent mana), Battle of Frost and Fire (a this-turn "whenever you cast a spell with mana value 5+" watcher).

### FIXED/OPEN 2026-10-20 (Commander run, `01DDeUtc`, part two) — 59 one-gap pair closers, 65 seats, 12 primitives

- **OPEN (one-gap closers left, each a primitive):** Scheming Fence (a chosen permanent's abilities: lock +
  borrow + any-color spend), Vedalken Squirrel-Whacker (d6 exchange replacement), Experimental Frenzy (can't play
  from hand — the hand-cast path has no zone lock), Blossombind (can't have counters put on it), Shivan Wumpus
  (an any-player land sacrifice with a headless policy), Invasion of Gobakhan (a cast-from-exile grant with a
  {2} tax), Invasion of New Phyrexia's Teferi back, Fatehold Chronologist (prepared), Turtles Forever, Soul
  Echo, Fraying Line, Mystery Key, The Book of Vile Darkness. ⚠ Out of Bounds (assist), Consecrate Land (the
  other-Auras clause), Realm Razer (one until-leaves exile) and The End (owner's zones) carry INCOMPLETE rows.

### FIXED/OPEN 2026-10-17/18 (Commander run, `019Y6J4R`) — 183 closer cards, 272 seats, the cast-lock and wish classes

- **OPEN, researched (each a missing primitive):** Aegar (no excess-damage event for combat damage or
  planeswalkers, no "a Giant, Wizard, or spell you controlled dealt damage to it" history); Deification (chosen planeswalker type + the all-but-one-loyalty replacement); Wee Champion (no
  sticker-placed event; the catalog's only sticker card is in `cmdr_etali`); Hogaak (can't-spend-mana +
  convoke/delve-only payment from the graveyard, and a bot that assembles it); combat damage to a **battle** has no
  `EventKind` (Rankle and Torbran joins Beamtown Beatstick's INCOMPLETE_CARDS row). Veiling Oddity (no "last time counter removed while exiled" event). Not attempted: Invasion of
  New Phyrexia, Wizard's Spellbook.
- ⚠ **Myra's Marvels partners (Nocturno, Ignacio, Hardy, Fluros) are not Commander-legal** — the pair scan's
  biggest "blockers" (61 pair decks) can never seat. Several other one-gap commanders are Unfinity / acorn too
  (Sahir, Claire D'Loon, D00-DL, Brad Boimler, Devil K. Nevil, Truss, Solaflora, Tolabow, Rusko, Itazura) —
  filter the scan by Scryfall legality before ranking.

### FIXED/OPEN 2026-10-17 (Commander run, `3chree`) — 161 closer cards, 135 seats

- **OPEN, researched (each a missing primitive):** Teferi's Talent (granted loyalty ability), Eater of Virtue
  (keywords from exiled cards), Miss Highwater (player contract counters + lose-game copies), Chaotic
  Transformation (five optional typed slots + controller's reveal), Sculpted Sunburst, Fishing Pole, Conqueror's Galleon (exile-and-return-transformed), Mosswood Dreadknight
  (cast-as-Adventure grant from graveyard), Kitesail Skirmisher ("attacking the same player"), Precognition
  Field, Skullmulcher (devoured count), Gilt-Leaf Winnower (P != T), Pack Attack (players attacked count),
  Screaming Swarm (attacker count on "whenever you attack"), Cast Through Time (granted rebound). Board cap:
  Hollowhenge Overlord's Wolves (pod seed 37306, seats 3729/3733/3753/3773, game 16).

### FIXED/OPEN 2026-10-16 (Commander run, `01P5K4L5`) — The Temporal Anchor, the duplicate-legend loop

- **OPEN board cap:** sweep 9504 seed 952392 (8 seats, Pest Infestation / Second Harvest / Shamanic
  Revelation tokens).

### FIXED/OPEN 2026-10-15 (Commander run, `01ANcpHx`) — the full-list scan's two-card gaps

- ✅ ~~**OPEN (bot):** storm-style cast copies keep the original's target~~ — fixed by `012vc8CU`.

### FIXED/OPEN 2026-10-13 (Commander run, `01CwrNTA`) — EDHREC ranks 1501-2000

- **OPEN:** `StaticEffect::WhileCondition` wrapping `AnthemForFilter` is not peeled by the layer
  pass (Path of Bravery and Paladin Class use `PumpTeamIf` instead; no shipped card wraps an anthem).
  The ranks 1501-2000 leftovers need primitives: Killing Wave (sacrifice unless pay X life each),
  Knight-Errant of Eos (MV ≤ convokers), Torrent of Souls (two slots behind spent-colour gates),
  Glorious Sunrise (a land gains a mana ability until end of turn), Khalni Hydra (coloured cost
  reduction per creature), Horn of the Mark ("two or more attack *a* player"), Raff (tap exactly
  two). ⚠ The long-pole pod test took 4,109 s under load at 1,515 seats.
- ~~**OPEN (bot):** an ETB `OptionalTargets` trigger (Kraul Harpooner, Winter Eladrin) can be declined
  by the auto-targeter even with a good target; the card tests resolve the trigger directly.~~ Stale
  (2026-10-25, `claude/modern_decks`): cast by a `wants_ui` bot seat both take the opposing target;
  pinned by `cmdr_rank2k_j::a_bot_cast_*`.

### FIXED/OPEN 2026-10-13 (Commander run, `019gJJoX`) — six EDHREC seats from the unclaimed primitive gaps

- **OPEN — Sanguine Bond + Exquisite Blood against a 99,153-life last opponent** (seed 99300260,
  6 seats, action cap): a finite mandatory loop that outruns the 32k-action cap; the life totals
  (p0 at -104,729, the winner at 99,153) look like an earlier unbounded gain worth tracing.
- ✅ ~~**OPEN:**~~ *(fixed 2026-11-01, `01WRuXc3Wo`: `lki_clone` bakes computed card types / subtypes; cost sacrifices snapshot every permanent and hold the snapshots to the action's own batch)* Senator Peacock's granted Clue subtype is gone from the sacrificed card, so Fleeting
  Memories / Morska-style "whenever you sacrifice a Clue" miss a Peacock-made Clue (Peacock's own
  trigger reads "an artifact", which is exact while Peacock is out). `lki_clone` snapshots
  creature types only.
- **OPEN (bot):** Gor Muldrak's deck never activates its creature-type changers (Imagecrafter,
  Mistform Mutant, Unnatural Selection) — the bot has no "make it a Salamander" plan.

### FIXED/OPEN 2026-10-13 (Commander run, `01VkPyqk`) — 15 EDHREC seats from the 2026-10-13 rescan

- **OPEN:** Tilonalli's Summoner reads the city's blessing as its Elementals are made, not at the
  end step; Scion of Halaster's grant is live with a noncreature commander too; The Enigma Jewel
  crafts with exactly four; Jhoira's Timebug targets only something with a time counter
  (INCOMPLETE_CARDS rows). One debug board cap: Second Harvest under Doubling Season and Maskwood
  Nexus (seed 40011 game 4 at the pre-rebase numbering) — real token growth.

### FIXED/OPEN 2026-10-13 (Commander run, `01BJKf54`) — 106 EDHREC seats from the 1500 rescan's one- to three-card gaps

- **OPEN (bot, action cap):** The Cabbage Merchant's EDHREC deck assembles a real infinite
  (Academy Manufactor + Peregrin Took + Nuka-Cola Vending Machine + Krark-Clan Ironworks + Trail of
  Crumbs) and the bot loops Food/Treasure for 3,000+ plays in one main phase at 155 life while the
  last opponent sits at 1 (a 4-seat pod with Belbe/River Song/Zurzoth, seed 31402 game 13; 1,324 s
  debug to the 4,000-play cap). Not seated — the debug long-pole test gives each row 50,000
  actions. Same lever as Preston/Elesh Norn and Cathars' Crusade.
- **OPEN:** Hidetsugu and Kairi's Mirage Mockery — entwine over two targeted modes needs distinct
  target slots per mode (unverified); unclaimed.
- **OPEN, each a primitive:** Firesong and Sunspeaker (a life-gain event that knows its source —
  `EventKind`'s mask is full), Zevlor (copy-per-other-opponent next spell), Herald of Leshrac
  (cumulative upkeep paid by stealing a land), Defiler of Dreams (optional life-for-{U} cost),
  Leonardo da Vinci, Mirrormind
  Crown. (Jace, Reality Sculptor's "activate only if" FIXED 2026-10-20: `LoyaltyAbility.condition`.)
  Whtz and Maular are Rulebreakers (not Commander-legal) — never seat them.

### FIXED/OPEN 2026-10-12 (Commander run, `01NRsiVW`, cmdr_edhrec15) — 80 EDHREC seats from ranks 1001-1500's two-card gaps

- **OPEN (sweep seed 112, 440 games over 1170-1186, 3 undecided):** Eloise + March of the
  Machines with no drain on board is a true mandatory loop (seed 11232 g24 ends as the CR 104.4b
  draw, correctly); with Lucy MacLean's once-a-turn copies varying the state the loop detector
  misses it and the game reaches the action cap (11232 g28) — FIXED: `loop_hazard`'s probe now
  also reads a never-draining stack that minted 24 tokens as a loop, so the bot declines the
  half that starts it. Syr Konrad
  + Kozilek, Butcher of Truth reached the action cap at stack 421 (11254 g4) — FIXED: The
  Mindskinner turns each ping into three mills, each milled creature card pings again, and Vigor,
  Worldspine Wurm and Kozilek shuffle back — a CR 104.4b loop that grows only the stack (sweep
  seed 113 hit it 4 times in 4,320 games, stack 3,209). `growth_loop.rs` now counts a trigger
  resolving `STACK_LOOP_DEPTH` (1,024) deep as growth, so it ends as the draw.
- **Open (claimed in TODO):** MOM Elesh Norn's "a source an opponent controls deals damage to you
  or a permanent you control" trigger has no event (spell damage reaches only `YourControl`
  watchers); Kraven's "creature with the greatest power among its controller's" death filter;
  Farmstead Gleaner's {Q}; Errant, Street Artist's "spell that wasn't cast" target; Jace, Reality Sculptor's
  empower; Herald of Leshrac's cumulative upkeep of land control.

### FIXED/OPEN 2026-10-12 (Commander run, `01WK58mx`) — 138 EDHREC seats from two top-1000 rescans

- **Open (claimed, not built):** Emrakul, the Exigent Doom (hand-exile land grant until cast),
  Angel of Jubilation (no life/sacrifice payments — no central gate), Mystic Reflection (next
  entries enter as copies), Painter's Servant (a color added to every card in every zone) — each a
  primitive; they hold Ultima, Avacyn, Esix and Teysa back. Allosaurus Shepherd / Urza's Workshop
  (Eladamri, Molecule Man) belong to `01L4tuaB`'s batch. INCOMPLETE_CARDS rows: Liliana of the Dark
  Realms, Teferi Temporal Pilgrim, Lara Croft, Eradicator Valkyrie, Sentinel Tower, Chiss-Goria.

### FIXED/OPEN 2026-10-12 (Commander run, `01L4tuaB`) — a hundred and thirty-four EDHREC seats and a bug class

- **Open:** a results-table roll can't park for a UI seat mid-resolution, so Night Shift's shift
  is the headless pick there; `GameEvent::DiceRolled` carries no total (Vexing Puzzlebox).

### FIXED/OPEN 2026-10-11 (Commander run, `01FWi9DN`, concurrent with `01Lnhgw3`) — eleven EDHREC seats, the primitives under them

- **Open (INCOMPLETE_CARDS):** Mikey & Don's extra counter keys on any library-top cast; Scuttlemutt
  names one color; Shelob's and Supper for Spiders' Foods enter as creatures first; Myojin of Cryptic
  Dreams' counter is an ETB trigger. (Minas Morgul's shadow-counter Wraith: fixed,
  `Duration::WhileHasKeywordCounter`.)

### FIXED/OPEN 2026-10-11 (Commander run, `01Lnhgw3`) — ten EDHREC seats, CR 723.2, and five bug classes the sweeps and seats found

- **Open (INCOMPLETE_CARDS "EDHREC average-deck seats"):** Elemental Teachings' split is heuristic,
  Galadriel's Dismissal kicked targets only the player, Esoteric Duplicator can't copy a sacrificed
  TOKEN (no LKI past the trigger), Exchange of Words outlasts the enchantment, Court of Locthwain's monarch grant replaces the
  lasting one. A top-level auto-tap that sacrifices a source and then fails has the same rollback gap
  as ①; bots never reach it (their casts are probed first).

### FIXED/OPEN 2026-10-11 (nineteenth Commander run, `01Vk2K6g`, concurrent with `017yfeX4`'s second firing) — sixteen EDHREC seats and the primitives under them

- **Open** (INCOMPLETE_CARDS "EDHREC average-deck seats … open residuals"):
  Echoes of Eternity doesn't double a colorless *spell's* trigger or a
  leaves-the-battlefield one (the doubler reads its source live); Maralen's
  free-cast cap is read at exile, not at cast; Elrond, Moon-Reader misses mana
  abilities (no `AbilityActivated` for them); Ardenn's attach is creature-only;
  Behold the Sinister Six! doesn't check distinct names; Venom, Deadly
  Devourer's reflexive target is chosen up front.

### FIXED 2026-10-11 (Commander run, `01Mwhi27`, concurrent with `017yfeX4` and `01Vk2K6g`) — a 90-minute pod, seventeen target-deck residuals, seven seats

- **Residuals closed** (pod_residuals 365 → 374 clean before the concurrent
  Toph seat): Rydia's Summon, Xu-Ifit's Skeleton-with-no-abilities, Garnet's
  "any number of Sagas", Summoner's Grimoire's tapped-and-attacking
  enchantment, Haste Magic's stale doc, Berserk's "only before the combat
  damage step" (a cast condition; ⚠ SOS pool), Rielle's "first time each
  turn", Summon: Brynhildr's lore-counter play window
  (`MayPlayDuration::TurnsLoreCounterPutOnSource`), Tibalt's Trickery's
  different-name cascade and random 1-3 (and now an uncounterable spell's
  controller still cascades), Secret Tunnel's two shared-type targets
  (`SharesCreatureTypeWithTargetSlot`), Eladamri's tap-two activation and
  private look, Insidious Fungus's land drop.

### FIXED 2026-10-11 (Commander run, `017yfeX4` second firing) — answer-log leaks, mana burn's SBA, optional loops

- Left, classified: Polyraptor's forced reveal (above), token board caps
  (Myrel doubling under Isshin + Karlach's extra combats: 1,024 permanents in
  one turn, no lethal yet because the tokens are summoning-sick), CR 104.4a
  simultaneous losses. Not bugs.

### FIXED/OPEN 2026-10-10 (seventeenth Commander run, `017yfeX4`) — eight EDHREC seats, eleven primitives, the CR 601.2c census

- ⚠ **`EachPlayerDoes` over a `LastMoved` grant needs `Effect::ClearLastMoved`
  per iteration** — without it the last seat's `GrantMayPlay` re-granted every
  earlier seat's card to itself (Rocco's first cut).
**Residuals fixed in target-deck cards** (`pod_residuals` named them once the
- ⚠ **A statically granted "when this leaves the battlefield" fired on bounce
  and exile but never on death** (Candlekeep Sage's commander grant): the
  snapshot pass paired it with `PermanentLeftBattlefield` only.
**Still open from the scan:** (Anti-Venom seated as 356 by the eighteenth run); **Be'lakor** —

### FIXED/OPEN 2026-10-10 (sixteenth Commander run, `01S495N5`) — "up to one target" modelled as required

- Open, low value: a stack-spell slot (Subtlety) has no own-side decline;
  the scan's remaining `either` rows are friendly counters/pumps or
  per-player fan-outs.

### FIXED 2026-10-09 (twelfth Commander run, `01G4zUa3`) — per-slot 608.2b for spells, four more invariants, two bot stalls

Open, not defects: **Gremlin Tamer + Secret Arcade** (seat 271, Marina

### FIXED 2026-10-08 (tenth Commander run, `01GdFPW9`) — state invariants on the audit build

- Open: a Gold token sat in a graveyard after a settled action (819316, the
  token invariant) on the binary before the CR 506.4 fix; the fix moved that
  group's games and the case no longer replays. Likely a cousin of the
  CR 605.3b Treasure path — watch the token invariant.
Open: a SPELL's later slots are re-checked only through the all-illegal

### FIXED/OPEN 2026-10-06 (Commander routine) — a prompting seat never named a directly-pushed trigger's targets

**Open, ranked by how often a pod reaches them** (a read-only audit, not yet

### FIXED/OPEN 2026-10-02 (Commander routine, `claude/modern_decks`) — face-down exile, and the implicit "target opponent"

- **OPEN:** ⚠ `EventKind::Investigated` took tag 127, the **last bit of the
  `u128` kind mask** (`EventKind::bit` debug-asserts `< 128`). The next kind
  needs a payload on an existing kind or a wider mask (the fold to `CardMemo`'s
  one spare word already shares bits, so a second word there is the cost).
- **OPEN:** `query.rs::IMPLICIT_OPPONENT_TARGET` makes every
  `GainControl { to: Target(n) }` recipient an *opponent* slot. Donate prints
  "target player", so it can't hand a permanent to a teammate or back to you.
  Domineering Will sidesteps it with `TargetPlayerThen { filter: Player }`;
  Donate is in the cube, so changing the default moves the two-player pools.

### FIXED 2026-09-29 (session `012RbSk7`) — protection was a cast-time rule: nothing re-checked it at resolution, and a resolving spell had no colour

⚠ **Any new "where is this source" lookup must fall back to

### FIXED 2026-09-26 (session `012put2X`) — two pod hangs, two pod loops, a debug-gate find, and ~20 Commander residuals

- ⚠ **A pod HANG, not a cap** (8 seats, seed 49003 game 559): the action cap
  counts actions, so one action that never returns is invisible to it — the
  census block ran 87 minutes on one thread. Cadric, Soul Kindler copied an
  Adrix and Nev with thirty-odd Adrix copies out; `CreateTokenCopiesHasteSac`
  doubled per doubler with no cap, 2^32 mints inside one bot probe. Only
  `CreateToken` was capped. **`GameState::doubled_token_count`** now sizes
  every mint loop (copy, populate, Incubator, fight-each, attacking); the game
  ends as a `BoardCap`. `CreateTokenAttacking` skipped CR 614.13 doublers
  altogether and doubles now. Find it with `gdb -p <pid> -batch -ex "thread
  apply all bt"`, then bisect `--first i --games 1` under `timeout 20`.
- ⚠ **A second pod HANG, the stack's this time** (4 seats, seed 65002 game
  41): Venser, Fervent Forger's ETB copies an opponent's Replication
  Technique twice; each copy makes a token Venser whose ETB copies it again.
  A real (player-stoppable) combo — the bot always takes the copy mode — and
  each action past ~1,700 stack items walked the whole stack per target
  pick, until one never returned. **`recommend::MAX_STACK` (512)** is the
  stack's simulator bound beside `MAX_BATTLEFIELD`: copies stop there and
  the game ends as a `BoardCap`. ⚠ `stop_reason` must fire AT the bound
  (`>=`): at `>` the chain hovered just under it and ran 800,003 actions.
  ⚠ **And it counts SPELLS, not stack items**: the first cut counted every
  item and ended three legitimate five-seat games (771 Kazuul attack
  triggers, 652 Trostani lifegain triggers, a Scute Swarm landfall burst).
- ⚠ **Rot Hulk returned itself** (8 seats, seed 49013 game 630, 3,730 Woe
  Strider activations): its "return up to X target Zombie cards" picked at
  resolution, so a Hulk sacrificed in response came back with the Zombie
  sacrificed before it. Targets on entry now (CR 603.3d).
- ⚠ **Two Missys** (6 seats, seed 47010 game 5, 1,918 Sakura-Tribe Elder
  activations) — the same find as `01LEHArn`'s seed 56181, fixed there in
  `move_card_to`; this session's tests add the cross-controller case and the
  Elder shape.
- ⚠ **A debug-only find, again**: the bot's `sink_facts` gate closed a
  coloured ability whose pips the per-colour estimate couldn't cover, and
  that estimate leaves non-rider restricted pool mana out — Vedalken
  Engineer's artifact-only mana pays Executioner's Capsule. Release pods
  just skipped the play; the debug build's gate-soundness `debug_assert!`
  caught it (4 seats, seed 91040 game 15). Gate stays open while any
  restricted mana floats. A debug census (`--games 20-30` a group) is still
  the cheapest way to find what release pods wrap silently.
- ⚠ **Bisect note**: the pod golden table went red at an upstream commit
  (`34774e835`, auto-tap for prompting seats — pod seats ARE `wants_ui`, so
  a "prompting seats only" change moves every pod game); re-blessed there.
  `git bisect reset` takes no `-q` — a failed reset left the stash popped
  onto the bisect's detached HEAD.
- Residuals closed: `MayPlayDuration::UntilSourceExilesAnother` (Superior
  Foes, Furious Rise, Unstable Amulet); `AbilityTargetsMatching` (Siren
  Stormtamer counters abilities); `IsAttackingTriggerPlayer` (Echoing
  Assault, once per player attacked); Bloodthirster's attack restriction;
  Chaos Mutation's different controllers; equip Pirate {1} (Gemcutter
  Buccaneer's Treasures, Pirate Hat); "for as long as you control" untap
  locks (Merchant Raiders, Shipbreaker Kraken, Dungeon Geists, Wall of Stolen
  Identity); Somnophore (its own damage, that player's creature); Sand Squid
  (while tapped, may not untap); Hordewing Skaab (the batch's distinct
  opponents); Estinien and Beckett Brass (combat damage only); "starting
  with you" (The Horus Heresy, Druid of Purification); Perch Protection's
  life lock until your next turn; stale rows closed (Humble Defector's
  target opponent and the gift recipients were already chosen).
- **Open:** Angel of Destiny's "each player it attacked this turn" (the last
  one only; `combat_defenders` is armed only for Port Razer's keyword);
  Khârn's "an opponent of your choice" inside a damage replacement (can't
  suspend there); `Will of the X` read "as you cast" at resolution
  (modes are also chosen at resolution — CR 601.2b, a cast-time mode pick).

### FIXED 2026-09-26 (session `015BCEt5`) — the player-choice batch, and a board slot that reached a graveyard

- ⚠ **`ChooseOpponentThen`'s body lost its opponent across a suspend**: the
  parked half resumed after the arm restored the scratch and named the
  source's empty `chosen_player` (Infernal Offering's sacrifices). Bound now
  (`ScratchBinding::ChosenOpponent`).
- ⚠ **Myth Unbound summed both partners' casts** (CR 903.8) —
  `Value::CommanderCastsOf`; a cost static now sees the spell being cast as
  its trigger source.
- ⚠ **CR 109.2 — a board slot accepted a graveyard card**: the cast and
  activation validators applied the zone-free filter, so Lightning Bolt
  could be cast at a creature card in a graveyard (and fizzle). The bot
  did exactly that — Judith's Slaughter Pact probed at a Walking Ballista
  that had just died, seed 4242 of the pod golden table. The validators
  now take the enumerator's scope (`target_out_of_zone`:
  `may_target_offboard_card || mentions_offboard_zone`).
- ⚠ **Hate Mirage was never cast** (unplayed in all five pod decks): its
  token copies read as a gift, so the all-slots walk never spent an
  optional slot on "creatures you don't control" — a filter that rules out
  your side now settles the side (`excludes_your_side`).
- 💡 **The ability census** (`--card-census` lists a played card's printed
  abilities no seat activated): ~1,500 across the 183 seats. The pod-only
  `server/generic_sink.rs` takes the ones no shape generator covers when the
  resolved eval beats passing. ✅ *(2026-10-07, fifth run)* untap-a-land ramp
  (`server/untap_ramp.rs`: Arbor Elf, Kiora's Follower untap a tapped land in
  the seat's own main phase when that makes a hand card castable).
  ✅ Grimoire of the Dead: its charge (`counter_sink::pick_discard_charge`)
  was gated on six lands and a land in hand and fired in none of 12 games;
  at four lands and a spare card it charges ~once a round and the payoff
  fires (1 of 40 four-seat games, seed 280000). Whirler Rogue IS taken
  (`server/evasion.rs`; `whirler_rogue_taps_two_artifacts_*`) — the old row
  was stale. ✅ Chainer, Nightmare Adept's "discard a card: cast a creature
  from your graveyard this turn" (`server/graveyard_cast.rs`: own main
  phase, a spare card, when the permission makes a graveyard creature
  castable) — taken in both 40-game censuses (seeds 280000 / 281000).
  ✅ Hideaway lands' free play (`server/hideaway.rs`, asked ahead of the
  main-phase casts so the land isn't tapped for mana first): Mosswort Bridge
  had never been activated in eleven decks (6-seat census, seed 290000).
  The census's other large classes (30 games a group, so noisy) are mostly
  not gaps: emblem ultimates are taken when affordable (the walkers rarely
  reach them), and a Monolith's untap is mana-neutral or worse. Left:
  Selesnya Guildmage / Trading Post token makers.
  `{X}` abilities (Geth) and Class levels (no eval can price one) are taken
  now. 💡 **The two-player bot never levels a Class either** — the generic
  pass is pods-only to keep `--bench` fixed; porting the Class rule moves it.

### FIXED 2026-09-26 (session `01VVD5mW`) — Timey-Wimey's follow-ups and a residual sweep

- ⚠ **Vanishing's sacrifice was not a trigger** (CR 702.63a). The upkeep
  sacrificed on the spot when the last counter came off, and nothing else
  removing the last counter (time travel, Clockspinning) sacrificed at all;
  a vanishing permanent with no counters (Out of Time, nothing phased) was
  sacrificed at its first upkeep. `game/vanishing.rs` synthesizes the
  last-counter trigger, stacked under the permanent's own triggers.
- ⚠ **Tokens and copies with vanishing entered with no counters** — The
  Girl in the Fireplace's Human Noble and every Flesh Duplicate copy died at
  their first upkeep (`mint_token_with_counters`,
  `reseed_entering_counters_after_copy`).
- ⚠ **Idris, Soul of the TARDIS had no abilities**: its "has the exiled
  card's activated abilities" static read the imprint link, which
  `ExileUntilSourceLeaves` never sets. The abilities (triggered ones too)
  are stamped as the card is exiled (`AcquireAbilitiesOfExiledWithSource`).
- ⚠ **Time travel ticked exiled cards that aren't suspended**, and the
  WhileSuspended trigger walk ignored gained suspend; one predicate now
  (`CardInstance::is_suspended`, `R::IsSuspended`). A suspended card's last
  counter still triggers it (Dinosaurs on a Spaceship).
- ⚠ **A granted Changeling never met a type lord**: `AllWithCreatureType`
  read the printed keyword list (Mirror Entity, Shields of Velis Vel).
- ⚠ **"Until your next turn" coded as "this turn"**: Jace, Telepath
  Unbound's +1, Gideon, Battle-Forged's +1, Arlinn, the Pack's Hope's +1
  (new Player flags). A catalog audit (oracle "until your next turn" vs. no
  next-turn duration in the body, goad/detain excluded) lists 16 more
  candidates, mostly 2-player-pool cards — a lead, not a verdict. Worked
  2026-09-26 (`015BCEt5`): Dovin's −1, Rootwise Survivor's haste, Eon
  Frolicker's protection and Mythos of Vadrok's rider fixed; Amplifire was
  already right. Left: Rowan's back face, Crystalline Resonance.
- ⚠ **Dancer's Chakrams' commander pump never applied**: it was gated on
  `Predicate::SourceIsEquipped` — the *Equipment itself* being equipped —
  instead of the Equipment being attached. No other Equipment reads that
  predicate (audited). The pump now also skips the wearer (`IsHostOfSource`
  resolves live because `IsCommander` is a live leaf; a card-only filter
  with `IsHostOfSource` would still read it source-blind — a lead).
- ⚠ **A condition-gated "loses all other creature types" on `This` never
  landed** (Goddric): the live lose-types pass had no `Selector::This` arm.
- ⚠ **Creatures dying together didn't see each other die** (CR 603.10a).
  The battlefield walk finds "whenever another creature dies" observers
  only on the battlefield, and the self-death funnel fires a dying card's
  triggers only for its own death — so under Wrath of God, Midnight Reaper
  drew one card (its own death), not one per nontoken creature, and every
  Zulaport / Pitiless Plunderer / Grim Haruspex that died in the sweep saw
  nothing else. `game/simultaneous_deaths.rs` reads the death snapshots of a
  batch with two or more deaths. Known over-reach: two deaths in one
  resolution that were *sequential* ("destroy …, then sacrifice …") are
  treated as simultaneous. Found through Valiant Endeavor, whose die-roll
  wipe was one-at-a-time and is now one `Destroy`.
- ⚠ …and the converse: **a graveyard-functioning death trigger fired for the
  creatures it died beside** — Furious Forebear under a Wrath returned itself
  for the Bear, though under the look-back it was on the battlefield, where
  that ability doesn't function. The dispatch's graveyard walk now skips a
  batch's deaths for a card that died in the same batch; the look-back pass
  never fires `FromYourGraveyard` scopes.
- ⚠ **"That player" / "defending player" read as every opponent** — a
  catalog audit (damage/attack triggers whose doc says that player or
  defending player but whose body reads `ControlledByOpponent`,
  `InOpponentGraveyard` or `EachOpponent`) found nine: Deluxe Dragster, Neyam
  Shai Murad, Scion of Darkness, Hellkite Tyrant, Balefire Dragon, Polis
  Crusher, Storm the Citadel, Territorial Hammerskull, Frenzied Trapbreaker,
  Silent Skimmer. Invisible in two-player games; in a pod each hit the wrong
  seats. Now `ControlledByTriggerPlayer` / `ControlledByDefendingPlayer` /
  `PlayerRef::DefendingPlayer` (CR 603.2, 506.2).
- Open, deeper than a row: Tamiyo, Field Researcher's +1 needs a timed
  grant to name its granter's controller (`GrantedTrigger.source` is kept but
  never reaches the trigger's context); Knight of New Alara needs its P/T
  pump to read layer-5 colors (a dependency, CR 613.8); Admiral Beckett
  Brass needs a combat-only damager list; Ludevic's Olag copy and Cosima's
  voyage are unbuilt.

### FIXED 2026-09-25 (the Commander routine, Prismari Performance) — an emblem's flashback grant, and a spell-target trigger with no target

- **Open:** the shared `magecraft` helper listens to `SpellCast` only, so no
  magecraft card triggers on a copy (CR 207.2c: "cast or copy"). Widening it
  would move every magecraft card the bench plays; Zaffai carries its own
  `SpellCopied` trigger instead.

### FIXED 2026-09-24 (the Commander routine, Draconic Rage) — attaching to nothing detached

- **Open:** Berserker's Frenzy's "choose any number of creatures" has no
  controller-chosen, untargeted multi-pick; it takes every opposing creature.

### FIXED 2026-09-20 (the sixty-third find) — a target-deck card CASTABLE BY NO PATH, and the multi-target pump the trick picker folded onto one creature

⚠⚠ **The blast radius was SEVEN cards and reasoning said one.** A source census

### FIXED 2026-09-20 (the sixty-second find) — the pod worker was the one game worker in the tree still on the 2 MiB spawn default, so EVERY Commander pod aborted on a deb…

⚠ **And the reason nobody hit it: the pod smoke is the only game loop in the

### FIXED 2026-09-20 (the fifty-eighth find) — a printed "may" that belongs to ANOTHER SEAT, asked of the controller, and why "the bot answers the same" hid it

⚠ **The needle excludes an intervening "you".** "At the beginning of each
💡 **The lead is that the other ten `audit_*.py` readers are separate

### FIXED 2026-09-20 (the sixty-first find) — CR 701.38a: the council vote ran in SEAT-INDEX order because the rule is implemented twice and only one half used the helper

⚠ **The tally cannot see it, so neither can a test that reads the tally.**
⚠ **A bot-half lead was filed here and then checked and withdrawn.** A
💡 **Read the policy before filing the lead** — `AutoDecider`'s

### FIXED 2026-09-20 (the sixtieth find) — CR 800.4a: fourteen walks handed a DEPARTED seat a role, and `LowestLife` gave it one every single time

⚠ The pick shape needed its own matcher — a pick is an expression, not a

### FIXED 2026-09-20 (the fifty-ninth find) — "mill, THEN return" was choosing BEFORE the mill, because a clause with no printed "target" was a cast-time target

💡 **Three of the six came from the ratchet, not from the census that started
⚠ **THE SHARP HALF OF A WIDER CLASS, AND THE SPLIT IS THE POINT.** 69

### FIXED 2026-09-20 (the fifty-eighth find) — six printed "you may"s dropped in the CUBE pool, and restoring one is two edits because the second is the POLICY

💡 The new rows are asserted through the *policy*, not through the wrapper's
⚠ Two rows in the same column were **false positives** and close with a
⚠ `ScriptedDecider` falls back to `AutoDecider` when its script runs out, so

### FIXED 2026-09-20 (the fifty-seventh find) — exert was AUTOMATIC and its bonus was not LINKED, so Glorybringer bought a skipped untap over an empty board

⚠ **Three citations were wrong and one of them headed a whole set file.** The
⚠ **Residual: the ask.** A `wants_ui` seat cannot decline an exert its policy
💡 `every_self_source_trigger_kind_reaches_a_dispatcher` caught the new kind

### FIXED 2026-09-20 (the fifty-sixth find) — "defending player" is ONE seat and 32 cards had it as "any opponent", including three that were worse than imprecise

⚠ **Kusari-Gama is the fourth and needs a different reference entirely**: the
⚠ **One test asserted a wrong premise and had to move.** Yare was cast with

### FIXED 2026-09-20 (the fifty-fifth find, second half) — the 24 "another target" rows it uncovered

💡 **The one that needed reading rather than rewriting: Setessan Tactics.**

### FIXED 2026-09-20 (the fifty-fourth find) — "any player may …" closed on the FIRST acceptance, so six of seven seats were never offered and the consequence could run tw…

**⚠ And the ask loop had to move before the apply loop, which is a rule and

### FIXED 2026-09-20 (the fifty-third find) — the printed word "another" between two target slots had no way to be said, so a creature fought itself and Cone of Flame deal…

⚠ **Two allowlists, both keyed on the factory ident and both stale-checked by

### FIXED 2026-09-20 (the fifty-second find) — the filter language has no implicit ZONE, so a printed "target card from a graveyard" was satisfied by a permanent on the ba…

⚠ **Three rows are `audit_incomplete`'s, not this audit's**, and the script

### FIXED 2026-09-20 (the fifty-first find) — a FAN-OUT `PlayerRef` handed to an arm that resolves it SINGULARLY, nineteen cards, and every one invisible in a duel

⚠ Two sites stay, allowlisted with their reason; `--gate` fails on a stale
💡 **The ranked answer is aimed at HOSTILE clauses, and two of the sites are

### FIXED 2026-09-19 (the fiftieth find) — one of five trigger walks in `declare_attackers` never carried `event.filter`, so a defender-side intervening `if` was written, …

* ⚠ **What this walk still cannot do.** It fires *inside* the per-attacker
  loop, and `GameState.attacking` is filled by that same loop, so a predicate
  that counts the declaration reads a **partial batch** there. The self-source
  walk collects and fires after the step and can count; this one would have to
  move its pushes to match, which reorders the stack. Until then a count gate
  on a defender-side trigger belongs inside the effect as an `Effect::If`,
  which resolves after the step is over. Mangara, the Diplomat and Trouble in
  Pairs are both written that way, and the constraint is in `combat.rs` beside
  the evaluation as well as here.

### FIXED 2026-09-19 (the forty-ninth find) — "enters tapped" is a REPLACEMENT too, and 83 cards shipped it as a trigger in a clause the 614.12 audit cannot match

⚠ **Three of the rows were reader misses, and finding them is the script's
⚠ **Four test assertions were holding the trigger shape in place** and were
⚠ **A reader fix worth copying into the sibling scripts.** The name-keyed

### FIXED 2026-09-19/20 (the forty-eighth find) — "As this ~ enters" is a REPLACEMENT and 89 shipped cards modelled it as an ETB TRIGGER: 89 → 6

⚠⚠ **CORRECTED THE SAME DAY, AND THE CORRECTION IS THE LESSON: THE ASKING
⚠⚠ **THE LAND DROP IS THE ONE ENTRY PATH THAT CANNOT REPLAY, AND IT NEEDED
⚠⚠ **TWO VEHICLES FOR THE pay-life-or-tapped BUCKET WERE TRIED AND BOTH WERE
⚠ **THE RESIDUAL, RECORDED RATHER THAN FIXED: `as_enters_effect` asks a
⚠ **And a fixture gotcha that cost three separate rounds of red tests.**

### FIXED 2026-09-19 (the forty-sixth find) — a static's filter leaf that the chosen `AffectedPermanents` variant cannot carry is SILENTLY DROPPED, and a dropped leaf wide…

⚠ **One carve-out, and it is load-bearing for the fast path.**
⚠⚠ **`AllOpponents` is deliberately left unguarded, and that is the second
⚠⚠ **And the escape hatch had a hole that would have been WORSE than the
⚠ **A card-side fix is not a fix until the engine can express it.** The

### FIXED 2026-09-19 (the forty-fifth find) — the INVENTED-ability column, built the way this file's own "CLOSED WITH A REASON" note prescribed, and the eleven cards it na…

⚠⚠ **And the second card with that scope had the flag set AND a comment
**⚠ And the rider column found the shape the other two could not: a card
**⚠ Three reader bugs, and every one of them silently scored a card against a

### FIXED 2026-09-19 (the forty-fourth find) — a printed "TARGET opponent" clause modelled as a fan-out is invisible in a duel and hits the whole table in a pod

- ⚠⚠ **A "target player" slot aims at the CASTER unless the seat's
  `hostile_player_targets` flag is on.** It is on in `EvalWeights::default()`
  (round 67 adopted it) and off in a bare `two_player_game()`, so 24 tests
  needed the flag rather than a target. `player_slot_is_hostile` is the list
  of shapes whose polarity is not in doubt; a variant missing from it aims at
  the caster in bot play too.
- ⚠⚠ **`friendliness_of_targeting_children` read `any` over a `Seq`'s
  children, so a rider aimed at the SAME seat flipped the whole clause.**
  Oildeep Gearhulk is `Seq[DiscardChosen(target player), Draw(that player)]`:
  the draw read as a gift, the trigger aimed at its own controller, and the
  Gearhulk made its **caster** discard. It reads the **first** targeting child
  now — which keeps Shadrix Silverquill's `Seq[Draw, LoseLife]` mode friendly
  (the `any` answer) and flips only the shape where a hostile clause comes
  first. ⚠ The obvious alternative — making the heuristic picker slot-aware
  (`prefers_friendly_target_for_slot`) — was written and reverted: on a modal
  body with `mode: None` `slot_owner` resolves to the **first mode**, not the
  chosen one, and that flipped Shadrix.

### FIXED 2026-09-19 (the forty-third find) — a LOOP whose body suspends parks only the BODY, and twenty of them ran on and dropped the rest

**OPEN, each waiting on a primitive that does not exist** (the allowlist
- ⏳ `Effect::MayPayRepeatedly`: the arm's resume path is a re-run from the
  top over the answer log (`answer_already_acted_on`), which a spliced tail
  would double-count.
- ⏳ `Effect::SearchExileLinked`: the tail needs the already-exiled picks'
  `exiled_with` stamps re-applied, which a remaining count cannot carry.
- ⏳ `Effect::SacrificeAnyNumber` — OPEN **by the catalog**, not by the code:
  all six `per_each` bodies are choiceless (draw, counters, drain, life), the
  same judgement `ForEachOpponent` used to carry as a `debug_assert!`. The
  sacrifices are inline zone moves rather than an `Effect`, so the fix when
  one stops being choiceless is to **hoist every sacrifice ahead of every
  payoff** — which is what CR 608.2 says the printed text does anyway — after
  which the tail is a plain `Seq` of `per_each`. ⚠ That hoist moves
  `Value::SacrificedCount` inside `per_each` from 1..n to n; no card reads it
  there today (Last-Ditch Effort's `per_each` is `Noop`).
- ⏳ The ante branch loop (`effects/mod.rs`, the `AnteTopOfLibrary` arm). Its
  second pass calls `ante_top_card` *and* runs the branch, so a tail would
  have to hoist every ante ahead of every branch — a real ordering change
  for a CR 407 mechanic that no pool plays.

### FIXED 2026-09-17 (forty-first find) — a presence gate whose fold mask named a family NONE of the modifications it looks for carries

⚠ **Two sessions took the same PERF candidate on the same day, and this find is

### FIXED 2026-09-17 (fortieth find, and the biggest blast radius of the run) — the requirement walker built a computed-view closure per characteristic and TWO WERE NEVER …

⚠⚠ **THE COST IS THE RUN'S ONE REAL PRICE AND IT IS THE MECHANISM PERF

### FIXED 2026-09-17 (thirty-seventh to thirty-ninth finds) — a THIRD and FOURTH place that answers "what is this creature's power", the type half beside it, and the censu…

⚠⚠ **AND THE CENSUS IS THE HALF WORTH CARRYING: of the ~26 remaining reads
⚠ **605 `definition.is_*()` reads remain and this is NOT a grep to run to the

### FIXED 2026-09-17 (thirty-fifth find, and the largest call-site class the walker sweep has turned up) — 61 production sites filter `self.battlefield` through the walker…

⚠ **But the arms were not the bug — the callers were, and that is the

### FIXED 2026-09-16 (thirty-fourth find) — `Value::PowerOf` reads the raw instance power, so a creature under an anthem is flung for its printed power

⚠ **This one is not free, and the reason is worth carrying.** Callgrind

### FIXED 2026-09-16 (thirty-second find) — a conjunction of two creature types flattens into ONE slot, and the second leaf silently widens the static

⚠ **Which half survives depends on the And-tree's shape**, so a test that

### FIXED 2026-09-16 (thirty-first find) — SEVEN copies of "is this object green", and the one the layer pass uses walks `ManaSymbol::Colored(_)` alone

⚠ **And `printed_color_set` itself had a hole**: its pip match handled

### FIXED 2026-09-16 (twenty-ninth find) — `WithAnyCounter` and `HasNoCounters` are not complements, and the two disagreeing lines are TEN APART IN THE SAME WALKER

⚠ **The other 49 differing arms are still unread**, and the method is cheap:

### FIXED 2026-09-16 (twenty-eighth find) — the layer pass's own requirement walker answers `HasKeyword` off the PRINTED list, so a keyword-filtered static anthem misses e…

⚠ **The fix is not circular, and that is the whole argument.**

### FIXED 2026-09-16 (twenty-seventh find) — the block planner's poison clock reads Toxic off the PRINTED list while Infect beside it reads all four sources

⚠ **The rest of the `definition.keywords.iter()` census (36 sites) is NOT this

### FIXED 2026-09-13 (twenty-sixth find) — the sweep's only surviving cap, and the field in the digest that was bookkeeping rather than progress

* ⚠ **The same shape is still in `c.id`, pinned and NOT fixed.** A permanent
  enters the digest by a monotonic id, so a board that REPLACES one with an
  identical one (a token made and sacrificed every turn, a blink that returns a
  new object under CR 400.7) never returns to an anchor.
  `cr_104_4_the_turn_digest_reads_progress_and_not_bookkeeping` asserts it.
  Left open deliberately: no board has asked in ~3.1 M swept games, and `id` is
  what tells two boards apart, so keying a definition instead changes what the
  digest means. **It is the first hypothesis for the next survived cap**, and
  the run that takes it should have a board in hand and a negative control.

### FIXED 2026-09-12 (twenty-fifth find) — nineteen cards print a colour their mana cost cannot carry, and none had an indicator

⚠ **No encoding moves with it.** The deck encoder reads

### FIXED 2026-09-12 (the drift list, once it could be read) — 25 cards shipped a mechanic they print, one shipped the WRONG one, and one shipped an ability it does not pr…

⚠ **Priest of Fell Rites is the false positive that cost a test.** Its unearth

### FIXED 2026-09-12 (twenty-third find) — a `condition` is not a cost, and the census that closed the class asked the wrong question

⚠ **Krark-Clan Ironworks reads the same and is NOT this** — CR 605.3a resolves

### FIXED 2026-09-12 (twenty-second find) — a name no card has is audited by nobody, and that is where a second, worse copy of a card lives

⚠ **A helper-built factory's name comes from its `pub fn`**, so a typo in its

### CLOSED 2026-09-13 (was OPEN 2026-09-11) — the first capped board in ~1.3 M swept games, diagnosed and NOT a rules defect: Beacon of Immortality makes a WG cube mirror …

⚠ **CLOSED, AND BY THE FIRST OF THE TWO QUESTIONS THIS ENTRY CALLS OUT OF

### FIXED 2026-09-12 (twentieth find) — the asked seat was re-derived on every re-run in fifteen arms, and the fix belongs in the ask helper, not in the arms

  ⚠ **AND THE SEAT-LIST REF THAT WOULD CLOSE THEM IS NOT WORK — DO NOT BUILD

### FIXED 2026-09-11 (seventeenth find) — `MayDoBy` re-derived the seat it asks from the land the same resolution had just destroyed

⚠ **That per-arm fix was then generalized and this section is the narrow half.**

### FIXED 2026-09-11 (the plumbing column, worked one by one) — six asks answered by the wrong player, and the column's repeat rows are CLOSED

⚠ **That accounting reads `resolution_answer_log.len()` as "my answers", so it

### FIXED 2026-09-11 (what the census found in 28 seconds) — a RESUMED resolution reset its own scratch, so every "from among them" pick after a suspend read an empty set:…

⚠ **The first version of this fix was a `GameState` bool, and the size guard
⚠ **Read this box before the rest of the section, which is preserved as the

### FIXED 2026-09-11 (tenth find) — one resolution's leftover answer stranded the next arm's ask for ever: the seed-835 Karn stall

⚠ **The transferable half is the instrument, and it is nearly free on this

### The `debug-assertions` sweep found FIVE real defects, and the committed grid was green on all of them

⚠ **AND THE COMMITTED DEFAULT GRID IS GREEN ON THE TREE THAT HAD ALL FIVE.**
⚠ **The bot's presence-gate audit is what caught it, and it caught an ENGINE bug
⚠ **The transferable half: a *closed* stall lead is not a closed board.** This
⚠ **And the same for a capped game.** `undecided_by cap N` was read as a turn
⚠ **The `--window 250000` leg matters on its own**: `(-52)`'s correction says
Still open in the same family, sized and left: `apply_as_enters_effect`
⚠ **The one test of the guard drained the stack between activations**, which is

### CLOSED — the two stall-sweep leads, and why neither is a bug

⚠ **Read the section above first: the Beacon lead is closed as a *stall* and was
⚠ **The transferable half: a correct board can be quadratic.** An actor's

### CLOSED — what the seeded cube smoke test left behind (eighty-fifth pass)

Left standing: resource pressure during that particular run (the container
**~~Still open, one predicate and one use~~ — FIXED at the ninetieth pass, and

### Engine correctness audit — 2026-06-11

- 🟡 **Uncached layer recomputation is the dominant engine cost.**
  Largely addressed via `GameState::with_frozen_layers` — a scoped,
  lazily-filled memo of the gathered continuous-effect set (sound by
  construction: the closure only holds `&GameState`; clones reset to
  unfrozen, so bot dry-runs stay correct). Frozen scopes now cover
  `resolve_selector` (every `EachPermanent`/`ControlledBy` filter),
  `legal_attackers`/`legal_blockers`, the bot's `pick_blocks`, the full
  client-view projection (`project_for`), and
  `damage_prevented_by_protection`. Test
  `frozen_layers_match_unfrozen_computation`. (A global generation-counter
  dirty-flag cache was rejected: `GameState` fields are mutated directly
  throughout tests/server, so invalidation can't be guaranteed.)
  Remaining: within a frozen scope `compute_battlefield` still re-applies
  layers per call (`apply_layers` over all permanents per blocker in
  `legal_blockers`); hoist `&[ComputedPermanent]` snapshots there if
  profiles still show it.
- 🟡 **Affordance probing clones the world per candidate**
  (`affordances.rs`). `compute_hand_affordances` now builds **one**
  library-stripped template per sweep and threads it through every
  category's `_on` variant; keyword-gated categories (buyback / dash /
  blitz / …) pre-filter to matching hand cards before any dry-run.
  Remaining: each candidate still pays one `template.clone()` +
  `perform_action` dry-run — a non-mutating `validate_action` path would
  eliminate the per-candidate clone entirely (large refactor; only worth
  it if profiles show view projection hot).
- 🟡 **The combat planners and the combat legality checks are two readings of
  the same rules, and five of them disagreed.** Found at the seventy-sixth
  pass with `CRAB_SIM_REJECTS` (PERF's (-55)): the bot's declarations are the
  only actions in the simulator that go through `perform_action`'s checkpoint,
  so a rejected declaration leaves exactly one trace — a rollback — and until
  that instrument landed nothing read it.
  **~~Still open~~ — STALE, and the ~310-line refactor it asks for is already
- 🟡 **Parallel hand-maintained walkers** (combat pair closed) — guard test
  `cr_601_2c_every_catalog_target_filter_is_surfaced` now serde-walks every
  catalog effect for `TargetFiltered` slots and asserts
  `target_filter_for_slot_in_mode_kicked` surfaces each one (caught + fixed
  `DiscardChosen` / `ManaClash` holes; ChooseN gets a cast-time fallback
  filter). `evaluate_requirement_static` no longer `unreachable!`s on
  zone-agnostic atoms (HasSpellSubtype/HasEnchantmentSubtype/…) — it delegates
  to `evaluate_requirement_on_card` against the located card.

### Decision-plumbing audit (2026-07): bare `decider.decide` sites

> ⚠ **RE-RUN MECHANICALLY 2026-08-28 AND THE "~45 LIVE BUGS" BELOW IS STALE.**

### Discovered engine follow-ups (claude/modern_decks)

⚠⚠ **The reader took four passes to become trustworthy, and every pass was a
⚠ The reverse direction (body excludes the source, print never says "another")
⚠ And one bug in the audit's own bookkeeping, worth naming because it defeats
- 🟡 **Aristocrats self-death scope audit** — fixed Zulaport Cutthroat, Cruel
  Celebrant, Vengeful Bloodwitch (`AnotherOfYours`→`YourControl`; their oracle is
  "this *or* another creature you control dies", so their own death now drains).
  Both self-death funnels (the SBA lethal-damage `die_triggers` push **and** the
  destroy/sacrifice `remove_to_graveyard_with_triggers` path) now evaluate the
  trigger's `.with_filter` against the dying creature (bound as `TriggerSource`
  via the death snapshot), so a *filtered* `YourControl`/`AnyPlayer` "this or
  another [type] you control dies" trigger fires on self-death only when the
  source matches. Remaining (card work): sweep the ~49 `AnotherOfYours`
  CreatureDied cards and switch any whose oracle includes "this" to
  `YourControl` after verifying each against Scryfall.
- 🟡 **MH3 gaps still open** (`python3 scripts/set_gaps.py mh3`). Shipped since:
  the `{C}`-spent predicate (Drowner, Wumpus), Propagator Drone, Path of
  Annihilation, Deem Inferior, Snow-Covered Wastes, Imskir Iron-Eater
  (`Value::HalvedRoundDown`), Bespoke Battlewagon (energy Vehicle), Monstrous
  Vortex (`Effect::Discover`), Aether Revolt
  (`StaticEffect::NoncombatDamageToOpponentsBonus`), Idol of False Gods
  (`StaticEffect::SelfHasKeywordWhileCountersAtLeast`), Spymaster's Vault
  (targeted connive-X), Monumental Henge (dig-for-historic), Inventor's Axe
  (`CardDefinition.equip_energy_cost`), Emissary of Soulfire (exalted counters
  modeled as permanently-granted `exalted()` via `Effect::GrantTriggeredAbility`
  now honoring `Duration::Permanent`), Winter Moon
  (`StaticEffect::MaxOneNonbasicLandUntap`), Cursed Wombat
  (`StaticEffect::CounterAmplifierOncePerTurn` — once-per-turn per-permanent
  +1/+1 amplifier), Rush of Inspiration (energy modal DFC), Rosecot Knight
  (ETB dig for artifact/enchantment). **mh3d batch (20 cards) shipped:** Depth
  Defiler (`CastSpellWasKicked` choose-one/both), Expel the Unworthy
  (kicker-widens-target), Collective Resistance (mana-Escalate — fixed the
  `Escalate` cost overflow), Twisted Riddlekeeper + Herigast (Emerge, now used),
  Ugin's Binding, Abstruse Appropriation, Dog Umbra, Thief of Existence,
  Amphibian Downpour, Ondu Knotmaster // Throw a Line, Hydroelectric Specimen,
  Eladamri, Party Thrasher, Suppression Ray, Bloodsoaked Insight, Genku,
  Charitable Levy (`Predicate::SourceHasCountersAtLeast`), Emperor of Bones,
  Ripples of Undeath. **mh3e batch (12 cards, `sets::mh3e`, tests `tests/mh3e.rs`)
  shipped:** Vega (`SpellNotCastFromHand` trigger), Chthonian
  Nightmare (`ActivatedAbility.energy_x_cost` — pay X {E}, reanimate MV-X),
  Glimpse the Impossible (impulse-3 + per-card end-step Spawn), Argent Dais
  (`Predicate::AttackedWithCountAtLeast` + AnyPlayer attack observers), Lethal
  Throwdown (modal additional-sac + conditional draw), Jolted Awake
  (`Effect::PayEnergyValue`), Volatile Stormdrake (`Effect::PayEnergyOrElseValue`
  + ExchangeControl auto-target fix), Planar Genesis
  (`Effect::LookTopDeployLandOrHand`), Pyretic Rebirth (gy-return + MV burn),
  Reiterating Bolt (base bolt), Unstable Amulet (energy ETB + `SpellNotCastFromHand`
  ping + impulse), Izzet Generatorium (`StaticEffect::EnergyGainBonus` +
  `Player.energy_spent_this_turn`/`GameState::spend_energy` +
  `Predicate::EnergyPaidThisTurnAtLeast`). **Since:** Volatile Stormdrake now has
  `Keyword::HexproofFromAbilities` (CR 702.11d — opponents' abilities can't target
  it) and Reiterating Bolt has `Keyword::ReplicateEnergy(3)` (energy-paid Replicate,
  copy-per-payment). Still open, each needing one primitive:
  optional Exert + haste-if-spent-on-creature mana (Arena of Glory);
  alt-cost-by-energy permission (Primal Prayers); a "may reveal + else +1/+1
  counter" look-top rider (Rosecot Knight);
  two-independent-kickers (Wastescape Battlemage); the real Sundering Eruption //
  Volcanic Fissure (name collides with an existing fabricated `sundering_eruption`
  in `decks::modern` — replacing it means rewriting that card's two tests);
  sacrifice-count-driven search (The Hunger Tide Rises IV).
  **Other MH3 gaps worth doing next (existing-primitive-friendly):** Nissa's
  Pilgrimage (search-2-basics-split-to-bf+hand + spell-mastery-to-3 — needs a
  split-destination search), Powerbalance (opponent-cast → reveal-top free-cast
  if same MV), Baru, Wurmspeaker (Wurm anthem + cost-reduction-by-greatest-power),
  Shilgengar (Blood-sac engine + mass finality reanimate), Echoes of Eternity
  (colorless-trigger doubler + copy-colorless-spell-on-cast). Card-level
  approximations are noted on each mh3d/mh3e factory doc comment (Party Thrasher
  plays both exiled cards; Ripples has no {1}+3-life gate; Dog Umbra drops the
  opponent-control rider; Emperor drops the counter reanimation; Herigast drops
  the emerge-granting static; Pyretic Rebirth/Jolted Awake model "up to one"
  targets as required).
- ⏳ **Noticed this run (recent110/111 sweep):**
  - **Counter-placer attribution** still open (see All Will Be One entry) —
    `GameEvent::CounterAdded` has ~55 construction sites; a `placed_by`
    field is mechanical but wide.
  - **Skipped cards needing a primitive each:** Lightning Storm (any-player
    stack-only activated ability), Tibalt's Trickery (random 1–3 mill +
    exile-until-different-name free cast), Bottled Cloister (end-step hand
    exile / upkeep return), Cenn's Tactician (counter-gated multi-block),
    Nourishing Shoal (pitch-X alt cost reading the pitched card's MV),
    Prismatic Strands (prevent-by-color + tap-white-creature flashback
    cost), Abundance (draw-replacement dig), Experimental Frenzy
    (can't-play-from-hand static + top-of-library play), Mycosynth Lattice
    (all-colorless + spend-any halves). (Pili-Pala / Phyrexian Unlife /
    Salvage Titan / Qasali Ambusher shipped in `recent112` — {Q} costs via
    `ActivatedAbility.untap_self_cost`, `ControllerDoesntLoseFromLife`.)
  - **Approximations to revisit:** Tidebinder Mage's lock is a one-shot
    `SkipNextUntap` (printed: while you control it); Hypergenesis dumps all
    hand permanents at once (printed: alternating one-at-a-time loop);
    Molten Psyche's metalcraft burn reads the first opponent's draw count
    (exact in 1v1); Loaming Shaman shuffles the whole graveyard (printed:
    any number of target cards); Hurkyl's Recall bounces artifacts the
    target *controls* (printed: owns); Emrakul's cast-trigger mind-control
    turn unmodeled; Oath of Nissa's planeswalker any-color rider unmodeled;
    Balance auto-picks keeps (a wants_ui picker would be faithful).

### Suggested next-up tasks

- ⏳ **`audit_printed_body`'s remaining skips are the hard residue.**
  `--list <kind>` prints the factories. `nocache` 3,749 is the synthesized
  sets (`audit_card_names.py` takes the rest) and **700 of `nonliteral`'s 887
  are LANDS**, which print no mana cost, so closing them buys the cost column
  nothing. What still has a card behind it: `nocolors` 961, `nosubtypes` 144,
  `notyped` 62, `nokeywords` 35. ⚠ **Print every skip you add** — the P/T
  column skipped 41 % of creatures silently for as long as it existed and read
  "0 wrong P/T" the whole time; `nopt`, `noadv` and `noloyalty` are 0 and are
  gates now, so a row in any of the three is a NEW IDIOM, not a new card.
- ⏳ **The ML side of a saturated feature has not been checked**: what a
  `player::SCALE_CEILING` row does to a net that never saw one.
- ⏳ `BecomeChosenColor` picks per source, not per target — bot strength, not
  a rules defect.
- ⏳ One decision-plumbing row is open **on purpose**:
  `ChangeTargetOfAbility` (Reroute) writes its new target BETWEEN its two
  asks, so routing it needs the two-pass split first.
- ⏳ **A "next spell only" spend permission.** North Star grants CR 609.4b for
  the whole turn (`Player.may_spend_any_color_this_turn`); the printed card
  scopes it to one spell.
- ⏳ **`Duration::UntilYourNextUpkeep`** — Halfdane, Gabriel Angelfire and the
  rest of the "until your next upkeep" wordings currently round to
  `Permanent` / `UntilYourNextUntap`.
- ⏳ **Legends is at 9 gaps** (`set_gaps.py leg`). Seven waves shipped 264
  cards; see "Legends — opened" above for what's left and why — each remaining
  card is blocked on one primitive.
- ⏳ **The client can't declare attacking bands.** The engine action
  (`GameAction::DeclareAttackersBanded`) and the `ClientView.attack_bands`
  read-back ship, and the tooltip names a creature's bandmates, but the
  attack UI has no band-grouping affordance — a human player can only attack
  unbanded.
- ⏳ **`Effect::ReplaceCreatureTypeText` rewrites the definition via a serde
  round-trip.** It substitutes any string value equal to the type's variant
  name, skipping the `name` key. That reaches every filter and effect body
  without a per-variant visitor, but a future enum with a unit variant named
  after a creature type would be caught in the same net.
- ⏳ **The auto-targeter fills only one graveyard slot of an "up to N target"
  trigger** (Celestial Gatekeeper). `auto_extra_targets_for` now peels a `Seq`
  whose only targeting member is the multi-target body, and the graveyard walk
  honors the `avoid` set, but the extra slot still comes back empty — the
  remaining break is somewhere between the peel and
  `auto_target_for_effect_avoiding_set`. A `wants_ui` seat picks both.
- ⏳ **Spy Network's "top card of that player's library" clause is dropped.**
  The hand and face-down halves ship (`LookAtHand` + `LookAtFaceDown`); a
  one-card library peek needs a `library_top_revealed_to` twin of
  `GameState.face_down_revealed_to`.
- ⏳ **`RevealTopOpponentChoosesToHand`'s opponent is a heuristic**, not a
  prompt — it hands over the lowest-mana-value eligible card. Fine for
  Karn's +1 and Animal Magnetism, but a real pick belongs on the opposing
  seat's decider.
- ⏳ **`Effect::EachPlayerChoosesCreatureTypeThen` asks the synchronous
  decider for every seat**, so a UI player isn't prompted for their own
  Harsh Mercy / Patriarch's Bidding pick (same gap as `TemptingOffer`). The
  single-chooser `ChooseCreatureTypeThen` does suspend correctly.
- ⏳ **`Effect::HeadGames`' search is a single `ChooseCards` prompt**, not the
  standard `SearchLibrary` flow, so it doesn't route through the search-tax /
  can't-search statics. Fold it into `Effect::Search` once that path can
  search one player's library on another player's picks (CR 701.19a).
- ⏳ **`Effect::MayCopyThisSpell` prompts the affected seat through the
  installed decider**, not that seat's UI suspend — see the Server bullet
  above. Same for the chain's retarget (`repoint_copy_target`).
- ⏳ **The Chain cycle's toll is all-or-nothing per link.** The printed cards
  let the affected player decline the copy *after* paying (they may sacrifice
  a land, and only then choose whether to copy); the engine asks first and pays
  only on a yes. Observationally identical unless a sacrifice trigger changes
  the player's mind.
- ⏳ **CR 121.8 / 121.9** — mid-cast face-down draw and reveal-on-draw, the two
  remaining CR 121 clauses.
- 🟡 **CR 115.7c** — "change any targets" now walks every declared slot
  (`Effect::ChangeTargetOfAbility`; test `cr_115_7c_reroute_repoints_every_slot`).
  Remaining: letting the chooser keep a *subset* of the current targets rather
  than repointing each slot that has an alternative.
- ⏳ **Sector designations are auto-assigned.** `GameState::assign_sectors`
  (CR 704.5u) spreads a player's creatures round-robin instead of asking; a
  `wants_ui` seat should get the real choice. `Effect::ChooseSector` likewise
  auto-picks the fullest sector for a bot/auto seat.
- ⏳ **Search the City's return is auto-picked.** With several exiled copies of
  a name, `Effect::SearchTheCityReturn` returns the first — the printed text
  lets the controller choose which.
- ⏳ **recent239 (DSK/OTJ/MKM) deferred, each blocked on one primitive:**
  - **Type-filtered death tally** — "if a non-Zombie creature died this turn"
    (Undead Sprinter's graveyard-cast condition). Needs either a filtered
    death predicate or a small per-turn typed tally on `Player`.
  - **Tap-1-or-2-then-each-deals-power** — Coordinated Clobbering (needs
    explicit tapper target slots + a shared recipient slot).
  - **Dual-pile exile-return-to-hand linked to LTB** — Fear of Abduction (the
    additional-cost-exiled own creature and the ETB-exiled opponent creature
    both return to their owners' hands when it leaves).
- ⏳ **Newly-noticed primitives (RNA batch):**
  - **Your instants/sorceries have deathtouch** static — Pestilent Spirit
    ("Instant and sorcery spells you control have deathtouch"). No static
    grants deathtouch to a player's I/S spell damage yet.
  - **Opponent activates a nonmana ability of an artifact/creature/land →
    ping** — Immolation Shaman. `EventKind::AbilityActivated` exists but there
    is no scope/filter for "source is an artifact/creature/land, nonmana."
  - **Tap N untapped creatures of a type as a cost** — Persistent Petitioners'
    "Tap four untapped Advisors you control: target player mills twelve" (only
    its `{1},{T}: mill 1` half would ship without this). Also its
    "any number of copies in a deck" deckbuild waiver.
  - **Land animation with haste that stays a land** — Clan Guildmage's second
    mode ("target land becomes a 4/4 Elemental with haste; still a land").
  - **Move a +1/+1 counter between your creatures** — Combine Guildmage's
    second ability + its "creatures enter with an extra counter this turn."
  - **Riot as a granted static** (Rhythm of the Wild) — riot currently only
    ships as an intrinsic ETB trigger, not a "nontoken creatures you control
    have riot" anthem; plus its "creature spells can't be countered."
  - **Opening-hand reveal → first-upkeep bonus** (Sphinx of Foresight) —
    approximated as a recurring upkeep scry 1; the reveal-from-opening-hand
    path (an `OpeningHandEffect`) isn't wired for the scry-3 rider.
  - **Spells targeting this cost {2} more for opponents** (Sphinx of New Prahv)
    — a self-referential targeted-spell tax static.
- ⏳ **Newly-noticed primitives (discovered during the DSK/BLB gap batch):**
  - **Gift on a permanent (creature/artifact)** — the gift's `gifted_effect`
    resolves only on the instant/sorcery spell path; a Gift *creature*
    (Scrapshooter, Starforged Sword) needs the permanent-ETB path to check
    `card.gift_promised` and run `gifted_effect` as the ETB.
  - **Forage / cost-hybrid mana abilities** — Thornvault Forager's
    "{T}, Forage: add two mana" wants a forage additional cost on
    `ActivatedAbility` (only cast-cost `Effect::Forage` exists today).
  - **Enchant-player auras + `PlayerStaticTarget::Enchanted`** — Grievous Wound
    ("enchanted player can't gain life; when dealt damage, lose half life"):
    no player-attaching aura support today.
  - **"You gave a gift" trigger** (`EventKind::GaveGift`) — Jolly Gerbils.
  - **Delirium-gated modal count** ("choose one; if delirium, choose one or
    more instead") — Let's Play a Game.
  - **Per-turn ability-resolution count** ("draw if this is the second time
    this ability resolved this turn") — Harvestrite Host.
  - **"No mana spent to cast" ETB gate** — Freestrider Commando's
    enters-with-two-counters (verify `ctx.mana_spent` is threaded to a
    self-ETB trigger before wiring; the plot/reanimate cases both want 0).
  - **Type/ability rewrite auras** ("becomes a colorless Food artifact with …,
    loses all other card types and abilities") — Sugar Coat.
- ⏳ **Deferred cards from the recent156-161 waves (each blocked on one
  primitive):**
  - **Two-target "your creature deals damage = power to their creature"** —
    Felling Blow. The `Selector::Target(0/1)` shape works (Hunter's Edge) but
    the per-slot you-control / opponent target filters aren't declared, so it's
    approximated; wants explicit multi-target-slot filters.
  - **Per-creature "prevent all combat/creature damage this turn" shield** —
    Fleeting Flight, Eerie Interference (fog scoped to one creature / player).
  - **Reflexive "discard N, then N targets get -2/-2"** — Miasma Demon links a
    variable discard count to a variable target count.
  - **"Your +1/+1-counter creatures have first strike during your turn"** —
    Inspiring Paladin's team clause (a PumpTeamIf gated on both a turn predicate
    and a per-creature counter filter).
- ⏳ **recent127-128 (OTJ/WOE) follow-ups / deferred:**
  - **Young Hero Role toughness gate** — the granted attack trigger fires
    unconditionally; the printed "if its toughness is 3 or less" wants a
    trigger-source toughness predicate.
  - **Boneyard Desecrator** — the effect-path sacrifice (`SacrificeAndRemember`)
    doesn't stamp `sacrificed_was_outlaw` (only the activated `sac_other_filter`
    path does); wire the tuple if a spell ever needs it.
  - **Cactarantula / Consuming Ashes** (OTJ) still need a control-a-Desert cost
    reduction and a target-mana-value reflexive predicate, respectively. (Aloe
    Alchemist ✅ via the new `EventKind::BecomesPlotted` trigger.)
- ⏳ **recent131-134 (WOE waves 4-7) follow-ups / noticed:**
  - New primitives this run: `DynamicPt::NonlandPermanentsControlled` (Regal
    Bunnicorn `*/*`), `Keyword::CantBeBlockedByPowerAtLeast(N)` (Squeak By —
    the fixed-threshold mirror of `CantBeBlockedByPowerAtMost`), and the
    enchantment-matters idiom (`PermanentDied`/`EntersBattlefield` +
    `EntityMatches { TriggerSource, Enchantment/Aura }` — Wicked Visitor,
    Savior of the Sleeping, Ashiok's Reaper, Rimefur Reindeer, Tanglespan
    Lookout). Role tokens (Sorcerer/Cursed/Royal/Wicked) reused via
    `CreateTokenAttachedTo`; the Wicked Role's death-drain needed the engine to
    collect **`PermanentDied`/`SelfSource`** leave-triggers for non-creatures
    (previously only `CreatureDied`/`PermanentLeavesBattlefield` were gathered —
    fixed in `stack.rs`). Also new: `Value`-free `MayPay` reflexives on ETBs
    (Unassuming Sage, Snaremaster Sprite).
- ⏳ **recent139 (WOE wave 12) noticed / deferred:**
  - **Gnawing Crescendo**'s "whenever a nontoken creature you control dies this
    turn, make a Rat" wants a delayed-death turn-scoped trigger sibling of
    `Effect::CreaturesYouControlEnteringThisTurn` (only the enters variant
    exists). The +2/+0 team-pump half is trivial once that lands.
  - **Eerie Interference** ("prevent all damage by creatures to you and your
    creatures this turn") wants a source-filtered scoped fog — the existing
    `PreventAllDamageThisTurn`/`PreventAllCombatDamageInvolving` don't gate on
    *dealer is a creature*.
  - **Expel the Interlopers** (destroy all creatures with power ≥ a chosen
    0–10) wants a dynamic power threshold in the destroy filter (filters take a
    fixed `i32`; the chosen number would need `PowerAtLeastValue`).
  - **Frantic Firebolt** approximates X = 2 + instant/sorcery cards in gy,
    dropping the "…or have an Adventure" graveyard contribution (no
    graveyard-card `HasAdventure` filter).
  - **Rotisserie Elemental** (skewer-counter impulse) and **Sentinel of Lost
    Lore** (exile-Adventure modal) still deferred. (Discerning Financier shipped
    — recent290.)
- ⏳ **Noticed in recent146-148 (approximations worth revisiting):**
  - **Back for Seconds** returns only one card to hand if bargained but the
    reanimation is declined (the "up to two total" cap models the
    battlefield-put as *replacing* the second return); faithful when you take
    the reanimation. A true "choose up to two targets, then optionally redirect
    one" would need a post-target redirect step.
  - **Faebloom Trick / Twisted Sewer-Witch-style "when you do" reflexive taps**
    are modeled as a plain `Effect::Seq` (targets chosen up front) rather than a
    CR 603.7 reflexive trigger.
  - **ManifestDread + attach** (Cursed Windbreaker) attaches to "a face-down
    creature you control" because `Selector::LastMoved` is clobbered by the
    dread's second card going to the graveyard after the manifest. A
    `Selector::LastManifested` (or having `ManifestDread` stamp the manifested
    id) would let "attach to that creature" be exact when multiple face-downs
    exist.
  - **Johann once-per-turn** is a per-player flag, so two Johanns still grant
    only one top-of-library cast per turn (each printed ability is independently
    "once each turn").
- ⏳ **recent113 (MH1 + Eldrazi) follow-ups / deferred:**
  - **Vorinclex, Voice of Hunger** — needs a "whenever you/an opponent tap a
    land for mana" trigger (no `EventKind` for tap-land-for-mana yet); the
    mana-doubling half + opponent "that land doesn't untap next" half both
    hang on it. Praetor cycle is otherwise complete.
  - **It That Betrays** — "whenever an opponent sacrifices a nontoken
    permanent, put that card onto the battlefield under your control": needs a
    sacrifice-watching trigger + LKI of the sacrificed card for a reflexive
    reanimation (no such event today).
  - **Void Winnower** X-spell corner: the even-MV cast lock reads the *printed*
    mana value, so an `{X}` spell counts as MV 0 (even) regardless of the
    chosen X. Faithful for fixed-cost spells; thread the announced X to be
    exact.
- ⏳ **Deferred (noticed, not tackled):**
  - **Mycosynth Lattice** — "all permanents are artifacts" fits
    `AddCardTypeToMatching`, but the all-colorless + spend-any-color halves
    have no primitives.
  - **Glimpse of Tomorrow / Emperor of Bones** — shuffle-permanents-and-
    redeploy; exiled-with + counters-added reflexive return.
- ⏳ **All Will Be One placer attribution** — `GameEvent::CounterAdded` carries
  no "who placed" seat, so the enchantment fires off counters landing on your
  permanents + poison hitting opponents (exact in two-player). Threading the
  placing controller through the counter funnel would make it exact in
  multiplayer and unlock "whenever an opponent puts a counter…" designs.
- ⏳ **Rhuk's dies-half** — "equipped creature … attacks or dies"; the dies
  half needs the victim's attachment list snapshotted before the equipment
  unattaches (LKI for attachments).
- ⏳ **CastWithoutPayingImmediate copy-mode** — Capricious Hellraiser should
  cast a *copy* (original stays exiled); a `copy: bool` rider on the effect
  would also serve future "copy it and you may cast the copy" cards.
- ⏳ **recent34–38 follow-ups / deferred cards (this run):**
  - Approximations still to revisit: Pir's Whim (full friend/foe vote →
    you=friend/opponents=foe), Three Dreams (different-names search dropped).
    ✅ Gather the Pack (spell mastery's 2nd creature via `Effect::MillThenToHandN`
    + `Value::IfAtLeast` over I/S in gy), ✅ Hour of Promise (3+ Deserts Zombies),
    Golden Demise
    (Ascend + city's-blessing opponents-only), Yahenni's Expertise (MV≤3 free
    cast via `CastFromHandWithoutPaying`), and Goblin Assault ("Goblins attack
    each combat" via `GrantKeyword(MustAttack)`) are now faithful.
- ⏳ **recent31 (multicolor staples) follow-ups / deferred cards:**
  - Dimir Charm mode 3 ("look at top three, put one back, rest into graveyard")
    is modeled as **mill 2** — wants a look-top-N-keep-one-rest-to-graveyard
    effect (a target-player surveil-to-graveyard variant).
  - Atarka's Command mode 3 ("put a land from your **hand**") reuses
    `PutFromHandOrGraveyardOntoBattlefield` (also allows graveyard) — wants a
    hand-only put primitive.
  - Foul-Tongue Invocation drops the "reveal a Dragon from hand" additional
    cost; the bonus 4 life is gated on controlling a Dragon instead.
  - **Deferred — need new primitives:** Necropolis Fiend ({X},{T}, exile X from
    gy: −X/−X — activated abilities have no `{X}` cost + Value-count gy-exile);
    Bonehoard (living-weapon equip
    +X/+X where X = creature cards in all graveyards — `EquipScale` counts
    battlefield permanents, not graveyards); Dromoka's Command (mode "prevent
    all damage target instant/sorcery would deal" — no prevent-spell-damage
    effect); Pyromancer Ascension (quest-counter + spell-copy enchantment);
    Crime // Punishment (split card).
- ⏳ **recent20 (OTJ) approximations / follow-ups:** (✅ Magda, the Hoardmaster's
  "Sacrifice three Treasures: make a 4/4 Scorpion Dragon" now ships via
  `sac_other_filter: Some((Treasure, 3))`.) Gisa's "Ward—{2}, Pay 2 life" is
  modeled as Ward—{2} (the life half is dropped — `WardCost` has no compound
  variant); Bovine Intervention mints the Ox before the destroy so
  `ControllerOf(Target)` still resolves. Also: CR 700.13 crime detection covers
  cast + activated-ability targets but not a *triggered* ability that targets an
  opponent's stuff as it's put on the stack, nor targeting a spell/ability an
  opponent controls beyond stack *spells* (abilities on the stack aren't
  checked). **Spree** (Lively Dirge) still ⏳ — multi-chosen additional costs.
- ⏳ **recent21 approximations:** Trick Shot drops the "2 to another target
  creature token" rider (just 6 to a creature); Patient Naturalist drops the
  "else create a Treasure" when no land is milled. Stingerback Terror / Canyon
  Crab / Bedrock Tortoise deferred (card-in-hand-scaled CDA P/T, a "didn't cast
  from hand this turn" flag, and assigns-damage-by-toughness, respectively).
- ⏳ **recent17–18 (Foundations) approximations to revisit:** Kitsa, Otterball
  Elite drops the "{2},{T}: copy target instant/sorcery you control" ability
  (needs a copy-spell activated ability gated on power ≥ 3); Run Away Together
  is modeled as any-two-creatures bounce (the "controlled by different players"
  restriction isn't enforced); Sky Crier / Dryad Greenseeker approximate
  "put into hand" as a draw; Angel of Finality / Burglar Rat target each
  opponent rather than a chosen player (1v1-faithful). (✅ Charmed Sleep ships as
  a `tap_down_aura` — ETB tap + `PreventUntap` on the host.)
- ⏳ **Cards noticed this run (recent12–15) but deferred — need new primitives:**
  Kutzil's Flanker (mode 1 wants a "creatures that left the battlefield under
  your control this turn" count); Caustic Bronco (attack-reveal life-loss/drain
  equal to the *revealed card's* mana value — a Value reading a just-revealed
  card); Mosswood Dreadknight (cast-from-graveyard-as-Adventure death rider);
  Ao, the Dawn Sky (dies-modal "look top 7, deploy nonland permanents with total
  MV ≤ 4"); Gix, Yawgmoth Praetor (combat-damage "may pay 1 life: draw" +
  discard-X exile-and-play); Valgavoth (opponent-graveyard-exile replacement +
  play-from-exile-paying-life); Battle Cry Goblin (Pack tactics — "if you
  attacked with total power ≥ N this combat"); Goblin Recruiter (search any
  number + arrange on top); Divergent Transformations / Seeds-cycle's last
  Undaunted card (polymorph-reveal-until-creature).
- ⏳ **Equipment-matters follow-ups** (`decks::recent12`): a
  **token-exile-at-next-end-step** delayed trigger (Valduk's Elementals
  currently persist); Nahiri's −8 currently drops the deployed permanent's
  haste + return-to-hand rider (search-to-battlefield only). Bruenor
  Battlehammer needs a per-creature "+2/+0 per Equipment attached to *it*"
  anthem + a free-first-equip-each-turn allowance. (While-equipped team anthems
  + conditional keyword-by-attached-count ✅ — Auriok Steelshaper, Balan.)
- ⏳ **recent2 card approximations** (`decks::recent2`, all noted in doc
  comments): March of Otherworldly Light drops the "exile white cards to reduce
  cost" rider; Conduit of Worlds ships only the play-lands-from-graveyard static
  (not the {T} cast-from-graveyard half); Lord Skitter's Rat-ETB exiles a card
  rather than "up to one target"; Llanowar Greenwidow drops the Domain cost
  reduction (its exile-if-it-would-leave rider ships, `ExileIfLeavesBattlefield`). Newer wave: Sunfall's Incubate
  now ships (`Effect::Incubate`, CR 701.53); Ossification is modeled as a standalone O-Ring (no enchant-a-basic
  rider); Steamcore Scholar drops the "unless you discard an I/S or flyer"
  reprieve; Subterranean Schooner explores any creature you control (not
  specifically the one that crewed it); Gathering Throng searches up to three;
  Hexgold Slith drops the optional pay-{E}-for-first-strike attack ability.
- ⏳ **Noticed this run (recent2 MOM/WOE/OTJ wave):** real-card primitives still
  missing — a Value for "noncreature spells a player cast this
  turn" (Magebane Lizard); **Spree** multi-additional-cost casting (Phantom
  Interference, Three Steps Ahead); chosen-card-type cost reduction (Stenn);
  cast-from-an-opponent's-graveyard on combat damage (Tinybones). Warren
  Warleader needs a "create a tapped, attacking token" mint + a "whenever you
  attack" (declare-attackers) trigger distinct from `Attacks/SelfSource`.
- ⏳ **Haunt / Ripple / Unearth follow-ups** (shipped this push):
  - Haunt's haunted-creature is auto-picked (prefers an opponent's) and the
    exile-haunting is modeled as a `route_to_graveyard` replacement, not a real
    targeted stack trigger — add a controller choice + a proper trigger.
    Combat-damage haunt (Souls of the Faultless) is unmodeled.
  - Ripple's free-cast prompts go through `Decision::OptionalTrigger`; the
    "Spells you cast have ripple N" static (Thrumming Stone) isn't wired.
  - Unearth models only the end-step exile, not "exile it if it would leave the
    battlefield" (same gap as Goryo's). A client affordance to surface
    graveyard-activated abilities (the bot already offers them) is missing.
  - Card approximations: Surging Æther's "target spell or permanent" → creature;
    Surging Sentinels' protection-on-white-cast rider dropped.
- ⏳ **Missing keyword mechanics:** Sunburst-on-noncreature charge counters (the
  +1/+1 creature path ships via `Value::ConvergedValue`). (Haunt ✅ —
  `Effect::HauntCreature`; Ripple ✅ — `shortcut::ripple`/`Effect::Ripple`.)
- ⏳ **Ikoria cards deferred (need new primitives or are complex):**
  - **IKO walkers still missing:** Narset of the Ancient Way (restricted-mana +1
    spendable only on noncreature spells + discard-linked damage; −6 emblem) and
    Lukka, Coppercoat Outcast (+1 exile-top-3 with conditional cast-from-exile;
    −2 reveal-until-greater-MV deploy). Vivien, Monsters' Advocate now ships
    (cast-from-top static, +1 token+keyword-counter, −2 lesser-MV tutor via the
    new next-spell `event_amount` wiring).
  - ✅ **Winota, Joiner of Forces** — `Effect::LookTopMayDeployAttacking`
    (look top six, deploy a Human creature tapped-and-attacking with
    indestructible EOT, bottom the rest; auto-picks highest power). Test
    `winota_deploys_human_when_nonhuman_attacks`. Remaining ⏳: a `wants_ui`
    picker (currently auto-pick) and the "up to one" decline.
  - ✅ **Memory Leak** — `Effect::ExileChosenFromHandOrGraveyard` (cross-zone
    exile of a nonland from the target's hand or graveyard; auto-picks highest
    MV) + Cycling {1}. Test `memory_leak_exiles_highest_mv_across_zones`.
    Remaining ⏳: a `wants_ui` chooser (currently auto-pick).
  - **Other complex IKO holdouts** (next-run candidates):
    Kinnan (tap-for-mana doubling + big-creature dig), Quartzwood's faithful
    "any trampler you control" batch trigger, Sea Serpent
    (can't-attack-unless-defender-has-Island + sac-if-no-Islands), Titans' Nest
    (surveil + restricted exile-for-mana).
  - **Brokkos, Apex of Forever** ships with mutate+trample; the "cast from
    graveyard using its mutate ability" rider is dropped — `cast_mutate` only
    reads the hand. A `mutate_from_graveyard` flag + a graveyard cast path
    (mirroring `cast_escape`) would finish it.
  - **Glimpse the Cosmos** ships the dig-3-take-1; the "cast from graveyard
    while you control a Giant" rider is dropped — needs a board-conditional
    graveyard-cast permission (conditional flashback) primitive.
  - Client keyword label/tooltip arms for `ProtectionFromManaValueParity` are
    compile-verified — `crabomination_client` now builds headless via the
    pkg-config + linker shim recipe above (rustc 1.95, `LIBRARY_PATH=/tmp/pc`).
    Runtime/GPU verification still needs the local `verifier-client` skill.
  - **Approximations shipped this run** (dropped riders, all noted in the card
    doc comments): Gust of Wind / Tentative Connection / Mythos of Brokkos's
    "spent {X}{Y}" upgrades (no mana-provenance-by-color spend-tracking yet);
    Mythos of Nethroi's {G}{W} upgrade; Parcelbeast's "you may" on the land.
- ⚠️ **Fabricated real-name STX cards (correctness sweep).** Many STX factories
  reuse *real* STX card names but carry invented cost/types/oracle text (the
  synthesizer collided with real names). **Cost + P/T are now fully swept**:
  `scripts/audit_stx_drift.py` reports 0 cost/PT drift across the whole `stx/`
  tree (148 mana-cost literals + 61 power/toughness literals corrected to the
  Scryfall cache this run, doc-comment titles synced via
  `scripts/fix_doc_costs.py`, coupled test fixtures rewritten via
  `scripts/fix_test_mana.py`). Re-run `python3 scripts/audit_catalog_stats.py stx` (which replaced the
  STX-only `audit_stx_drift.py` / `audit_stx_types.py`) to keep it at zero
  after adding cards.
  ✅ **Type-line + keyword sweep (2026-06-14/15).** `audit_stx_drift.py` only
  checks cost + P/T; it never inspects type line or keywords. Added
  `scripts/audit_stx_types.py` to cover those (top-level keyword field only, so
  it skips conditional/granted keywords nested in statics/equip-bonuses/tokens).
  Against a freshly-refetched real Scryfall cache it found **49 creature-type +
  ~15 real keyword drifts**. Fixed: **47 creature types** + **20 keywords**
  (Mavinda Cleric+Vigilance → Bird Advisor+Flying; Beledros Demon+Trample/Lifelink
  → Elder Dragon+Flying; Galazeth → Elder Dragon; Disciplined Duelist FirstStrike
  → DoubleStrike; Codespell Cleric → Vigilance; Spectacle Mage Prowess → Flying;
  Inkfathom Witch → Fear; Inkfathom Divers → Islandwalk; Lone Rider → First
  strike+Lifelink; etc. — two coupled tests in `tests/stx/part_25.rs` updated,
  one Intimidate test in `tests/modern.rs` given a Reach blocker). Full suite
  green (8551). Audits now clean except:
  - **3 creature types** — Eyetwitch, Quandrix Pledgemage, Silverquill Pledgemage
    are synthesized cards whose Pest/Fractal/Inkling *synergy tests* depend on the
    wrong type (retyping breaks the tests; needs card + test reworked together).
    (Eccentric Apprentice fixed — added `CreatureType::Tiefling`.)
  - **1 keyword** (Lone Rider) — a benign DFC artifact: the modeled front face is
    correct (First strike+Lifelink); the flagged Trample is the *back* face only.
  Note: several conditional/granted keywords were left as the catalog already
  models them correctly via statics (Leech Fanatic's your-turn lifelink, Sticky
  Fingers' aura-granted menace, Silverquill Pledgemage's magecraft flying) — the
  audit no longer flags those. Many fixed cards are fabricated-real-name
  collisions whose **bodies are still synthesized**; a correct stat block ≠ a
  faithful card.
  **Effect-body sweep complete**: Hofri Ghostforge, Fervent Mastery, and
  Strixhaven Stadium (point counters + ten-point `Effect::LoseGame`) are now
  faithful. ✅ this run: **Stonebinder's Familiar**
  (`EventKind::CardExiled` once-per-turn-during-your-turn trigger, retyped Spirit
  Dog), **Confront the Past** (faithful 2-mode: reanimate gy PW + remove 2X
  loyalty from an opp PW — the "MV X or less" reanimation gate is dropped, no
  X-aware MV target filter yet). Per card:
  replace the body with the Scryfall text and rewrite its test(s); watch for
  fixture coupling. Swept faithful this run: **Mage Duel** (+1/+2 then fight),
  **Tempted by the Oriq** (permanent MV≤3 steal), **Mentor's Guidance**
  (conditional copy-on-cast + scry/draw), **Bayou Groff** (Plant Dog 5/4 +
  sacrifice-a-creature additional cost; pay-{3} alternative dropped). Confirmed
  already-faithful (stale notes): Frost Trickster (Bird Wizard, ETB tap+stun),
  Eager First-Year (magecraft self-pump), Owlin Shieldmage (Flying + Ward 3
  life), Promising Duskmage (death-draw if +1/+1 counter).
  Bayou Groff is now faithful — `AdditionalCastCost::SacrificeOrPay`
  auto-sacrifices when a match exists, else folds the pay into the cost.
- ⏳ **Discovered during the Eldrazi/devoid pass (not yet done):**
  - **Generalize variable-power CDA** (`*/N` from a count). Tarmogoyf, Vile
    Aggregate (`DynamicPt::ColorlessCreaturesControlled`, shipped this run),
    etc. are each a name-keyed row in `dynamic_pt_for_name`; a
    `Modification::SetPowerToughness` fed directly by a `Value` would drop the
    per-card name table entirely (e.g. Walker of the Wastes = lands named
    Wastes you control).
  - ✅ **"Defending player exiles N permanents they control"** (opponent-chosen)
    — `Effect::PlayerExilesPermanents { who, count, filter }`; the exile
    analogue of Annihilator's forced sac. Ships Bane of Bala Ged. The affected
    player auto-picks the weakest N; a human-defender chooser (a UI suspend
    like the Sacrifice path) is the remaining follow-up.
  - ✅ **Devoid-aware `Colorless` filter.** `SelectionRequirement::Colorless`
    now treats `Keyword::Devoid` as colorless (CR 702.114 CDA) at every static
    eval site (`eval.rs` ×2, `layers.rs`), so Devoid creatures with colored
    pips count for colorless-matters triggers/filters. Exercised by Flayer
    Drone (drains on a Devoid creature entering). Full color-setting effects
    (rare type/color changers) still read cost pips — a deeper follow-up.
- ⏳ **Discovered this run (modern_decks card pass), not yet done:**
- 🟡 **Energy ({E}) follow-ups.** (b) **✅ "pay {E}{E} or sacrifice/bounce"
  rider** — `Effect::PayEnergyOrElse { amount, otherwise }` ships Lathnu
  Hellion (sac) and Greenbelt Rampager (bounce). (c) **✅ EnergyGained trigger
  event** — `EventKind::EnergyGained` (CR 107.16) fires "whenever you get one
  or more {E}"; Aetherborn Marauder wired. (d) **✅ damage→energy feedback** —
  Harnessed Lightning (deal 3; get {E}{E}{E} if it hit a permanent). (a)
  **✅ energy-gated mana abilities** — `ActivatedAbility.energy_cost` (CR
  107.16) gates an ability on {E}, spent up front like the mana/life
  pre-pay; Aether Hub (`{T}: Add {C}` + `{T}, Pay {E}: Add any color`) and
  Servant of the Conduit are now faithful. The affordance/bot paths gate via
  `would_accept`, so unpayable energy abilities are auto-excluded.
- ⏳ **Future batch — focus on engine-feature-unlocking cards**: priority
  candidates are Helix Pinnacle (keyword counter), Walking Ballista
  (Nth-counter trigger), and cards that exercise CR 122.4 (counter cap)
  / 122.7 (Nth-counter threshold trigger). Each lands new engine
  capability tracked in the rules-audit section above.
- 🟡 **CR 119.7 — "Can't gain life"** (push modern_decks claude/modern_decks
  branch). The gain-life half of CR 119.7 is now wired via the new
  `StaticEffect::PlayerCannotGainLife { target: PlayerStaticTarget }`
  primitive + the `player_cannot_gain_life_now(seat)` helper called
  from `GameState::adjust_life`. The `Player.cannot_gain_life: bool`
  flag is also exposed (set by emblems / future grant effects but
  currently dormant); `adjust_life` ORs the dynamic battlefield check
  with the cached flag. Witherbloom Lifeglobe (b143) ships the
  "Your opponents can't gain life" static; lock-in tests
  `witherbloom_lifeglobe_b143_prevents_opp_lifegain`,
  `witherbloom_lifeglobe_b143_releases_lifegain_lock_when_it_leaves`.
  The lose-life half (CR 119.8) is also ✅ — `StaticEffect::
  PlayerCannotLoseLife { target }` + `player_cannot_lose_life_now(seat)`
  drops negative deltas in `adjust_life` (covering both `Effect::LoseLife`
  and the damage path). Silverquill Lifeward (b146) ships "Your opponents
  can't lose life"; tests `cr_119_8_player_cannot_lose_life_blocks_lose_life_paths`,
  `cr_119_8_player_cannot_lose_life_blocks_burn_damage`. Remaining ⏳: (b)
  the redistribute-life-totals clause (CR 119.7, last sentence) still wants a
  `Effect::DistributeLifeTotals` check. **Exchange-life-totals already respects
  the lock** — `Effect::ExchangeLifeTotals` routes through `adjust_life_applied`,
  so the gaining half is dropped for a can't-gain player (test
  `cr_119_7_exchange_life_totals_respects_cant_gain_life`). (c) Tainted Remedy's
  "instead, that player loses that much life" replacement is now ✅ via
  `StaticEffect::LifeGainBecomesLoss` + `life_gain_becomes_loss_now`
  (redirects positive deltas in `adjust_life`; Silverquill Reproach b209;
  test `cr_614_life_gain_becomes_loss_for_opponent`).
- ⏳ **Damage-source choice primitive (CR 120.7)** (push
  claude/modern_decks batch 119 — new suggestion, paired with the new
  CR 120.7 audit row). The current `Effect::DealDamage` path threads
  `ctx.source` correctly, but the catalog has no spells / abilities
  that ask the controller to *choose* a source of damage (Browbeat,
  Burning of Xinye, Vendetta-style "deal damage equal to source's
  power"). A `Selector::ChosenSourceOfDamage { filter }` plus a
  `DecisionKind::ChooseSource` decision-point would unblock these.
  Engine-wide ⏳; low priority since no current STX/SOS/cube card
  needs it.
- 🟡 **Copy-token primitive** — `Effect::CreateTokenCopyOf { who, count,
  source, extra_creature_types, override_pt }` ships the token-copy half
  (Cackling Counterpart-style), and `Effect::BecomeCopyOf` ships the
  enter-as-a-copy half (Clone, Phantasmal Image, Mockingbird). Both carry
  `extra_creature_types`; the token variant also has `override_pt`.
  Remaining: a *continuous* layer-1 "becomes a copy" effect (Helm of the
  Host's per-combat haste-token loop, Mirrorform aura) — these still need a
  layer-1 copy effect rather than the one-shot definition rewrite.
- 🟡 **`effect::shortcut::magecraft_loot()` callsite reduction** (push
  claude/modern_decks batch 107 — partial pass). Eight inline
  `magecraft(Seq([Draw 1, Discard 1]))` callsites across `stx::prismari`
  (3) and `stx::quandrix` (5) collapsed onto the existing
  `magecraft_loot()` helper. Remaining ⏳ inline callsites may still
  exist in `stx::extras` and other set modules — future cleanup pass
  can run the same regex sweep there.
- ⏳ **Transient triggered-ability grant primitive** (push
  modern_decks batch 47 — new suggestion). Several STX/SOS cards
  print "until end of turn, each [creature] you control gains
  [trigger]" — e.g. SOS Root Manipulation ("creatures you control
  get +2/+2 and gain menace and 'Whenever this creature attacks,
  you gain 1 life.' until end of turn") and Rabid Attack ("any
  number of target creatures each get +1/+0 and gain 'When this
  creature dies, draw a card.' until end of turn"). The engine has
  no primitive that grants a trigger for a duration; today these
  riders are dropped (the body half ships, the trigger-grant
  half doesn't). Wiring shape: a new `Effect::GrantTriggeredAbility
  { what: Selector, trigger: TriggeredAbility, duration: Duration }`
  primitive that injects a transient trigger onto each matched
  permanent (stored alongside `granted_keywords_eot` for cleanup
  per CR 614.7c). Cards unblocked: Root Manipulation, Rabid Attack,
  plus future "gain 'attack-trigger gain life'" / "gain 'dies-draw'"
  patterns.
- ⏳ **Permanent-copy primitive** (push modern_decks batch 47 —
  new suggestion). Multiple STX/SOS cards print "create a token
  that's a copy of target X" (Echocasting Symposium, Applied
  Geometry, the Colorstorm Stallion / Elemental Mascot "if 5+
  mana spent, create a token that's a copy of this" Opus halves).
  Today these collapse to a vanilla token mint. Engine needs a
  `Effect::CreateCopyToken { what: Selector, modifier: Option<TokenModifier> }`
  primitive that copies the chosen permanent's printed
  characteristics (P/T, types, abilities) into a fresh
  `TokenDefinition` at resolution time. The `modifier` field
  would carry the optional "except it's also a Fractal" /
  "except its base P/T is 4/4" overrides per the printed cards.
  Cards unblocked: Echocasting Symposium, Applied Geometry,
  Colorstorm Stallion (big-body), Elemental Mascot (big-body),
  any future Saheeli / Sublime Epiphany permanent-copy mode.
- ⏳ **Layered-effect `Effect::GrantKeyword` for `UntilNextTurn`** —
  The batch-24 fix above honors `EndOfTurn` and `Permanent` durations.
  `UntilNextTurn`/`UntilYourNextUntap` is wired to permanent mutation
  (no cleanup), which is incorrect. Needs a separate `granted_keywords_
  untilnext: Vec<Keyword>` slot or routing through the proper layered
  system. No STX/SOS card uses this duration today, so the gap is
  doc-tracked but unaddressed.
- ⏳ **Batched sacrifice picker for cost-paid filters** (push
  modern_decks batch 18 suggested) — `Effect::Sacrifice { filter, …}`
  works for the post-resolution sac (Witherbloom Pestkeeper's
  activation step uses it). The cost-paid sac branch (the engine's
  `sac_cost: true` field on `ActivatedAbility`) is a single source-only
  sac and doesn't expose a filter. Wiring shape: extend the activation
  cost field to optionally carry a `SelectionRequirement` filter that
  drives the cost-time fodder picker, so cards like Pestkeeper can
  declare "sac a Pest you control" as a *cost* (rejecting activation
  without a Pest) rather than as the first step of the effect
  (resolves even if no Pest exists). Today's resolve-time filter is
  permissive — if no Pest is available, the sac step is skipped and
  the -2/-2 still resolves.
- ⏳ **`Predicate::CastFromZone(zone)`** (push modern_decks batch 18
  suggested) — the just-landed `CastFromHand` / `CastFromGraveyard`
  pair covers the hand/gy split, but a generalised `CastFromZone(Exile)`
  / `CastFromZone(Library)` is still ⏳. Threading shape: stamp a
  `cast_zone: Zone` field on `CardInstance` alongside `cast_from_hand`
  + propagate to `EffectContext.cast_zone` via
  `for_spell_with_source`. Future Cascade / Suspend / Flashback-from-
  exile riders ("if cast from exile, …") would key off this.
- ⏳ **Inkling / Pest tribal completeness** (push modern_decks
  current): with the 22-card extras drop the Silverquill Inkling pool
  now has 1+/+1 lord support, lifelink fliers, drain payoff, and
  artifact drain. The Witherbloom Pest pool similarly has token
  spawners + a destroy-plus-Pest sorcery + a 2-Pest ETB body. A
  cross-college BG/WB sealed pool could lean into these new shells.
  Slot into the SoS Silverquill / Witherbloom pool selector once the
  decklist generators support tribal weighting.
- ⏳ **Spirit-tribal Lorehold archetype** (push modern_decks): the new
  Spirit Banner (+1/+1 anthem for Spirits) joins Quintorius's
  pre-existing Spirit lord and the Lorehold token chain (Sparring
  Regimen, Lorehold Excavation, Quintorius). With this in place,
  a Spirit-tribal Lorehold variant deck could lean into the
  Sparring-Regimen-attack → counter rain → anthem combo. Slot it
  into the SoS Lorehold pool selector.
- ⏳ **Inkling-tribal Silverquill archetype** (push modern_decks): the
  new Quartzwood Inkling + Inkwell Strider + Inkling Studies join the
  pre-existing Tenured Inkcaster tribal anthem and Felisa Fang of
  Silverquill's Inkling generator. With at least 5 distinct Inkling
  minters and a +2/+2 lord in the catalog, a Silverquill Inkling
  tribal pool is now viable.
- ⏳ **`SelectionRequirement::ManaValueAtMostX`** (push modern_decks
  batch 39 suggested) — the current `ManaValueAtMost(u32)` predicate
  takes a compile-time constant, but several STX/SOS cards print
  "mana value X or less" gates where X is the spell's cast-time X
  (Mind into Matter's "put a permanent with mana value X or less
  from your hand onto the battlefield tapped"). Wiring shape: add a
  new variant that reads `EffectContext.x_value` at evaluation time,
  same as `Value::XFromCost` reads it for damage / counters / draws.
  The evaluator (`evaluate_requirement_static` in
  `game/effects/eval.rs`) would need to thread the X value through,
  same way it threads `source` today. Cards unblocked: Mind into
  Matter, future X-cost search-and-cheat-onto-battlefield primitives.
- ⏳ **Refactor existing STX/SOS Silverquill drain creatures to use
  `etb_drain`/`etb_gain_life`** (push modern_decks batch 39 suggested)
  — the new `effect::shortcut::etb_drain(N)` and
  `effect::shortcut::etb_gain_life(N)` helpers (added in batch 39)
  collapse the canonical 7-line ETB drain / gain-life trigger into
  one helper call. ~40 existing cards across `stx::silverquill`,
  `stx::witherbloom`, and `stx::lorehold` (Silverquill Marshal,
  Silverquill Loremender, Silverquill Drainmaster, Inkling Scriptwarden,
  Inkling Pamphleteer, Lorehold Skydefender, etc.) inline the same
  pattern manually. A future cleanup pass should refactor them to
  reduce code duplication; functional behavior is unchanged.
- ⏳ **"Tap N creatures as additional cost" cost primitive** (push
  modern_decks batch 39 noted) — Group Project's Flashback cost is
  "Tap three untapped creatures you control" (no mana cost), which
  doesn't fit the existing `AlternativeCost { mana_cost,
  exile_from_graveyard_count, ... }` shape. Wiring shape: extend
  `AlternativeCost` with `tap_count: Option<(u32, SelectionRequirement)>`
  so a cost-paid validator can require N permanents matching the
  filter to be untapped + tap them as the spell finishes paying.
  Cards unblocked: Group Project (Flashback), future "Tap an
  untapped artifact you control" cost shapes from Mirrodin /
  Convoke siblings.
- ⏳ **`Predicate::ManaValueAtMostV(Value)` — value-keyed mana-value
  filter** (suggested by push modern_decks's Mind into Matter +
  Sundering Archaic gaps) — both cards want a target / candidate
  filter capped by a runtime-evaluated `Value` (X-from-cost for Mind
  into Matter, ConvergedValue for Sundering Archaic's "exile target
  nonland permanent an opponent controls with mana value less than
  or equal to the number of colors of mana spent"). The current
  `SelectionRequirement::ManaValueAtMost(u32)` is a static cap. A
  Value-keyed sibling needs to thread `EffectContext` (for the X
  value) into both `evaluate_requirement_static` and
  `evaluate_requirement_on_card` — significant call-site refactor.
  Cast-time validation also needs to know the chosen X at the time
  targets are picked (currently the engine picks targets first then
  pays X, so this would need either re-ordering or a "deferred
  validation" pass). Two ⏳ cards exercise this gap; deferring until
  a third card stacks on or the cast pipeline is otherwise touched.
- ⏳ **Augusta, Dean of Order — same-power attackers trigger** (push
  modern_decks STX Silverquill 🟡) — the printed "Whenever you attack
  with three or more creatures with the same power, each of those
  creatures gets +1/+1 and gains your choice of flying, first strike,
  vigilance, or lifelink until end of turn" needs a **batched** post-
  attacker-declaration event (not the per-attacker `Attacks` event
  we have today). Suggested shape: new `EventKind::AttackersDeclared`
  that fires once after `declare_attackers` resolves, with the list
  of attackers exposed via `ctx.attackers_declared`. The trigger
  would then need to find the largest same-power group and pump only
  those creatures (custom selector logic). Skipped until a second
  batched-attack trigger appears in the catalog.
- ⏳ **Mavinda, Students' Advocate — cast-IS-from-graveyard static**
  (push modern_decks STX Silverquill 🟡) — the printed "Once during
  each of your turns, you may cast an instant or sorcery spell that
  targets only a single creature from your graveyard. If a spell
  cast this way would be put into your graveyard, exile it instead."
  is a static ability that grants a cast-permission, not an
  activated ability. Needs (a) a per-player "this-turn cast-from-gy
  budget" counter, (b) a target-introspection at cast time
  ("targets only a single creature"), and (c) a delayed replacement
  to route the resolving spell to exile instead of graveyard.
  Update (was stale): the {0} graveyard-cast ability *is* wired
  (`silverquill.rs::mavinda_students_advocate`) — but as a {0}
  once-per-turn **activated** ability, not the printed static, and the
  "targets only a single creature" sub-filter is dropped (any IS card
  in your graveyard is eligible). The body is 2/3. (Its creature type and
  keywords were wrong — Human Cleric + Vigilance — and were corrected to
  Bird Advisor + Flying in the 2026-06-14 type/keyword sweep; see "Fabricated
  real-name STX cards".)
- ⏳ **Foretell alt-cost primitive** (suggested by push modern_decks's
  Saw It Coming addition) — Foretell ({2} on cast, alt cost {1}{U} on
  the turn after it's foretold from hand for {2}). Wiring shape:
  (a) a new `ActivatedAbility`-style "Foretell" action that exiles
  the card face-down from hand for {2}; (b) a per-card "foretold
  this turn" flag tracked on the exiled card; (c) an `AlternativeCost`
  variant with `not_this_turn_only: bool` that gates the alt cost on
  the prior-turn foretell. Currently Saw It Coming ships as a
  vanilla {2}{U} counter — the Foretell discount path is engine-wide
  ⏳.
- ⏳ **`Predicate::AnyOppHasMoreLandsThanYou`** (suggested by push
  modern_decks's Gift of Estates ramp-spell addition) — Gift of
  Estates's printed gate is "If an opponent controls more lands than
  you, search your library for up to three Plains cards." Today the
  gate is omitted and the spell unconditionally searches three
  Plains. Wiring shape: add a new `Predicate::AnyOppHasMoreLandsThanYou`
  primitive that walks `self.players[opponent]` count of permanents
  matching `SelectionRequirement::Land` and compares against
  `self.players[controller]`'s land count. Same primitive unblocks
  any future "if you're behind on lands" catch-up effect (Tithe,
  Knight of the White Orchid's ETB trigger, Land Tax).
- ⏳ **`EventKind::BecameTarget`** (suggested by push modern_decks's
  Battle Mammoth addition) — Battle Mammoth's printed rider is
  "Whenever a permanent you control becomes the target of a spell or
  ability an opponent controls, draw a card." Today the body ships
  as a 6/5 trampler with the trigger omitted. Wiring shape: a new
  `EventKind::BecameTarget { target, source, source_controller }`
  event emitted by `validate_target_legality` at cast-time and by the
  ability-activation walker. Triggers listening on the event would
  fire post-cast / post-activation. Same primitive unblocks
  Witchstalker Frenzy, Bygone Bishop variants, Glasspool Mimic's
  copy trigger, and any "becomes target" cycle.
- ⏳ **`Predicate::ManaValueGreatest` — sacrifice picker filter**
  (suggested by push modern_decks's Soul Shatter addition) — Soul
  Shatter's printed Oracle is "Each opponent sacrifices a creature or
  planeswalker with the greatest mana value among permanents that
  player controls." Today the auto-picker takes the lowest-CMC
  matching permanent. Wiring shape: a new sacrifice-filter that
  reads each candidate's `card.definition.cost.cmc()` and picks the
  max. Same primitive unblocks future "with the highest power" /
  "with the lowest toughness" picker variants (Skull Fracture,
  Slaughter Specialist, etc.).
- ⏳ **`Effect::DiscardOrSacrifice` — additional-cost picker for "discard
  a card or sacrifice a creature"** — STA Bone Shards (already wired as a
  Sorcery in `mod_set::instants`) uses a `Seq(ChooseMode([Sacrifice 1
  creature, Discard 1]) + Destroy target creature)` approximation. The
  Strixhaven Mystical Archive reprint of Bone Shards is an *instant*
  with the same pick-as-additional-cost rider. Suggested shape: bump
  the picker into a real cost-time decision (so insufficient resources
  to pay one option force the other), wire it via `AlternativeCost`
  with two cost branches keyed off a `ChooseAlternativeCost` decision
  shape. Same primitive unlocks "Pay {X}, sacrifice a creature, or
  discard a card" cycles in future sets.
- ⏳ **Burst Lightning kicker / kicker-as-modal** — STA reprint Burst
  Lightning's "Kicker {4} → 4 damage instead of 2" is an alt-cost-
  implies-mode shape: paying the kicker changes the spell's behavior at
  resolution. Currently wired as the unkicked 2-damage body only. The
  engine's `AlternativeCost` is one cost branch; threading the *paid*
  alt-cost into resolution-time mode selection would unblock Burst
  Lightning, Rite of Replication, Aether Vial-style kicker shells.
  Suggested shape: add `Predicate::CastWithKicker(name)` + thread the
  kicker payment status into `EffectContext`.
- ⏳ **`Predicate::ManaValueEquals(N)` — exact MV target filter** —
  Postmortem Lunge's "target creature card with mana value X" target
  filter (push modern_decks) synthesizes equality as
  `All([ValueAtLeast(MV, X), ValueAtMost(MV, X)])`. A first-class
  `ValueEquals` (or `ManaValueEquals`) predicate would compress the
  expression and let auto-target pickers natively narrow to the exact
  candidate set. The `If` gate on Postmortem Lunge could then drop to
  a plain target filter.
- ⏳ **`Value::PowerOfTargetExiledThisResolution`** — push (modern_decks)
  closed the simpler half via the `Value::PowerOf` evaluator-zone-walk
  extension (gy/exile/hand lookups now work), unlocking Lorehold
  Excavation's "X = its power" rider. The leftover gap is the
  ordering subtlety: a card that triggers _after_ exile (e.g.
  Lavaball Trap's hypothetical "exile a creature; you create an X/X
  where X is its power") needs to read power from the post-Move
  exile zone, not the pre-Move graveyard. The eval extension already
  walks exile, so most cases are covered — only the corner case of
  "the source card itself was exiled by the same effect" might need
  a temp-cached power. Suggested shape: stash `last_zone_changed_card`
  on `EffectContext` (sibling to `trigger_source`) and add
  `Value::PowerOfLastExiled` that reads from it. Open until a real
  card surfaces the gap (currently none in the Crabomination
  catalog).
- ⏳ **Multi-target prompts on instants/sorceries** — recurring 🟡
  reason across docs/CARD_BACKLOG.md (Strixhaven section) (Divergent Equation, Vibrant Outburst,
  Snow Day, Devious Cover-Up, Crackle with Power, Magma Opus,
  Homesickness, Dissection Practice, Cost of Brilliance, Render
  Speechless, Conciliator's Duelist, Rabid Attack, Together as One,
  Reconstruct History's "or more" mode-count picker, …). The engine's
  spell-cast path takes a single `Target` and the auto-decider can't
  pick multiple. Suggested shape: change `GameAction::CastSpell.target`
  from `Option<Target>` to `Vec<Target>` (or `Option<TargetSet>`),
  thread the slot index into `Selector::Target(n)` (already there),
  and bump cast-time target validation to walk every slot. The bot
  harness's AutoDecider needs a per-effect target-count introspection
  to pick N targets; a lazy first pass could just pick the same
  target N times (with deduplication on per-slot legality). Worth
  ~10 🟡 → ✅ promotions.
- ⏳ **Partner-pair primitive** — Plargg / Augusta (STX Dean cycle), the
  Battlebond Partner cycle, and the C20 Commander Partners all share a
  printed "Partner with [other Legendary]" rider that searches the
  library for the named partner on the Partner-carrier's ETB. Engine
  has no `Keyword::PartnerWith(name)` or `Effect::SearchByName`
  primitive yet. Suggested shape: add `Keyword::PartnerWith(&'static
  str)` + an ETB trigger that fires `Effect::Search { filter:
  HasExactName(name), to: Hand(You) }`. Once landed, the STX Dean
  cycle (Augusta + Plargg, Embrose + Valentin, Imbraham + Lisette,
  Lukka + Adrix) and the Battlebond legendaries can wire the partner
  half faithfully.
- ⏳ **`PlayerRef::Opponent` (single-opponent helper)** — engine has
  `EachOpponent` (all opps) and `Target(_)` (cast-time targeting) but
  no "the singular non-controller opp" ref. In 2-player games these
  collapse to the same player, but `Selector::Player(PlayerRef::
  Opponent)` would read more naturally for single-opp effects (e.g.
  "target opponent draws a card" in Baleful Mastery). Workaround
  today is `EachOpponent` which fan-outs in multiplayer.
- ⏳ **Add Inkling-tribal payoffs to the cube/SOS pools** — push XXXI
  added Tenured Inkcaster as an Inkling lord (+2/+2 to other
  Inklings). The catalog now has 4+ Inkling minters (Inkling
  Summoning, Defend the Campus, Silverquill Pledgemage,
  Promising Duskmage, Felisa Fang of Silverquill's Inkling
  generator) — a Silverquill SOS variant pool could lean heavily
  into the tribal pump. Add Inkling Mascot's printed "draw or pump"
  payoff variants once the multi-target prompt lands.
- ⏳ **Audit and update docs/CARD_BACKLOG.md (Strixhaven section) tables on every push** — push
  XXXI found 5 cards (Lorehold Apprentice, Lorehold Pledgemage,
  Storm-Kiln Artist, Sparring Regimen, Spectacle Mage) whose code
  was fully wired but whose 🟡 notes hadn't been updated. A simple
  end-of-push audit script (`audit_strixhaven2.py` did this for the
  SOS tables, since removed along with them) extended to also walk STX-row notes against the
  factory's `triggered_abilities` / `static_abilities` / activated-
  ability complexity could flag stale rows automatically.
- ⏳ **`StaticEffect::SelfPumpIf` (conditional anthem on the source)** —
  Honor Troll's "as long as you've gained life this turn, gets +2/+0
  and lifelink" wants a conditional self-pump that checks a
  predicate (typically `LifeGainedThisTurnAtLeast(1)`) every time
  layers recompute. Shape:
  `StaticEffect::SelfPumpIf { condition: Predicate, power, toughness, keywords }`.
  Wire into `static_ability_to_effects` to conditionally emit the
  PumpPT + GrantKeyword pair only when `condition` is true.
- 🟡 **Multi-target action shape** — Push (modern_decks) lands the
  foundational primitive: `GameAction::CastSpell` (and the other four
  cast variants) gain an `additional_targets: Vec<Target>` field
  alongside the existing `target: Option<Target>`. Slot 0 stays in
  `target`, slots 1+ flow through `additional_targets`. The new field
  has `#[serde(default)]` for snapshot back-compat. Threaded through
  `StackItem::Spell`, `ResumeContext::Spell`, `cast_spell`,
  `cast_spell_with_convoke`, `cast_spell_back_face`, `cast_flashback`,
  `cast_spell_alternative`, `finalize_cast`,
  `continue_spell_resolution`, `EffectContext::for_spell_with_source`
  (merges both into `ctx.targets`). Cast-time validation walks every
  slot via `target_filter_for_slot_in_mode(slot_idx, mode)` and runs
  hexproof/legality checks on each. **Snow Day promoted** as the
  first two-slot card: `Effect::Seq([Tap(target_filtered slot 0),
  AddCounter(Target(0)), Tap(TargetFiltered slot 1), AddCounter(
  Target(1))])`. "Up to two" semantics fall out naturally — slot-1
  selectors resolve to nothing when only one target is passed, so
  the second tap+stun pair is a no-op. Tests:
  `snow_day_taps_and_stuns_target_creature` (slot 0 only),
  `snow_day_taps_and_stuns_two_target_creatures` (both slots).
  **Still 🟡 because the AutoDecider's auto-target picker does not
  yet populate `additional_targets`** — cards relying on the bot to
  pick slot-1 targets need manual promotion (Crackle with Power,
  Render Speechless, Vibrant Outburst, Devious Cover-Up, Decisive
  Denial mode 1, etc.). The cast API supports them; the bot harness
  hasn't been updated to drive them. Easy follow-on push: extend
  `auto_target_for_effect_avoiding` to take a slot count and return
  `Vec<Target>` with per-slot legality.
- 🟡 **Lesson sideboard model** — primitive landed. `Player.sideboard`
  holds Lessons "outside the game"; `Effect::Learn { who }` surfaces
  `Decision::Learn` (reveal a Lesson into hand / discard-to-draw /
  decline) via `DecisionAnswer::Learn(LearnChoice)`, and falls back to
  `Draw 1` when no Lessons sideboard is configured (so existing
  no-sideboard games and tests are unchanged). **All** Strixhaven Learn
  cards are now wired to `Effect::Learn` — the four canonical ones plus the
  Lessons that themselves Learn (Guiding Voice, Mascot Interpretation,
  Reduce // Rubble, Lesson in Honor) and Professor of Symbology.
  `cube::build_cube_state` seats each player with the standard
  `cube::lessons_sideboard()` via `GameState::add_card_to_sideboard`, so
  Learn fetches in real cube games. Covered by
  `tests::game::{learn_fetches_a_lesson_from_the_sideboard,
  learn_rummage_discards_then_draws, learn_decline_does_nothing}` and
  `cube::tests::build_cube_state_gives_each_seat_a_lessons_sideboard`.
  The client UI suspend flow is wired: a `wants_ui` player's Learn suspends
  on `Decision::Learn` (`PendingEffectState::LearnPending`) and the client's
  `decision_ui::spawn_learn_modal` / `handle_learn_buttons` render the
  reveal-a-Lesson / discard-to-draw / decline modal, submitting
  `DecisionAnswer::Learn(LearnChoice)`. Covered by
  `tests::game::learn_ui_player_suspends_and_resumes_via_submit_decision`.
  Remaining: populate sideboards in the other deck-build paths (formats /
  draft).
- ⏳ **Counter-multiplier primitive** — Already used by Tanazir
  (via the ForEach idiom). Future cards (Vorinclex, Doubling
  Season) want a true multiplier on counter accrual; tracked
  separately.
- ⏳ **Mana-spent-on-cast introspection** — Opus / Increment
  riders read "amount of mana spent to cast that spell" on the
  just-cast spell event. The engine doesn't yet preserve the
  numeric mana-paid total per stack item; this would unblock
  Aberrant Manawurm, Tackle Artist, Expressive Firedancer, etc.
  Suggested shape: `Value::ManaSpentOnCast(Box<Selector>)` that
  reads from `StackItem::Spell.mana_paid_total`.
- 🟡 **CR 700.2d — modal "choose two" / "choose more than one"** —
  `Effect::ChooseN { picks: Vec<u8>, modes: Vec<Effect> }`. Each
  target-bearing mode owns its own cast-time target slot, assigned in
  default-`picks` order (`target_filter_for_slot_in_mode` + the
  resolution-time `slot_of_mode` map both key off `picks`), so a
  "choose two" spell can take e.g. a spell target for one mode and a
  permanent target for another (Cryptic Command counter+bounce,
  Kolaghan's Command reanimate + any-target damage, Steal the Show,
  the five Strixhaven Commands). The auto-decider/UI run the default
  `picks`; a `ScriptedDecider` can pick any subset, but **targets only
  route correctly for mode-subsets of the default `picks`** (both the
  cast-time validation and the resolution slot map are keyed off the
  card's default `picks`, and the dense `target`+`additional_targets`
  vec can't represent a slot-1-only pick). Closing that needs cast-time
  mode selection: bump `GameAction::CastSpell.mode: Option<usize>` →
  carry the chosen ChooseN picks, validate/route slots against them
  rather than the default. Still ⏳.
- ⏳ **`magecraft_self_untap()` / `magecraft_drain_each_opp(N)`
  shortcuts** — push XXVII added two new shortcut helpers in
  `effect::shortcut`. Future STX/SOS Magecraft creatures should
  prefer these over the verbose inline form for consistency. Hall
  Monitor (push XXVII) and Witherbloom Apprentice (refactored in
  push XXVII) demonstrate the pattern.

### MagicCompRules coverage audit

- 🟡 CR 708 — Face-Down Permanents
- 🟡 **CR 616 — Interaction of Replacement and/or Prevention Effects** —
  616.1c/616.1g ✅: the enters-as-a-copy replacement outranks the enters-tapped
  one, so tappedness is re-decided against the copied characteristics
  (`reapply_enters_tapped_after_copy`; Clone of Rusted Sentinel enters tapped —
  `cr_recent42::cr_616_1c_*`). **616.1e player choice ✅ for draws** — the
  competing "dig instead of drawing" replacements (Parallel Thoughts, Tomorrow,
  Archmage Ascension, Abundance) are enumerated as `DrawDig` and the drawing
  player picks which applies (`choose_draw_replacement` / `apply_draw_dig`); a
  declined optional pick drops out and the choice is offered again. A headless
  seat keeps the canonical order. `cr_recent74::cr_616_1e_*`. Remaining:
  616.1a self-replacement priority, and the same player choice for the
  non-draw replacement families (ETB, damage, counters).
- 🟡 **CR 509.2 / 510.1c — Banding** — a banding blocker routes the blocked
  attacker's damage order + assignment to the defending player, including
  banding *granted during the combat* (Wall of Caltrops' block trigger;
  `cr_509_2_banding_blocker_lets_defender_assign_damage`,
  `cr_recent74::cr_509_2_banding_gained_midcombat_still_routes_assignment`).
  Attacking bands (`declare_attackers_banded`) and "bands with other"
  (`Keyword::BandsWithOther` + `bands_with_other_qualities`) both ship.
  Remaining: the band-blocks-multiple damage-distribution corner.
- 🟡 **CR 303 — Auras** — characteristic-overriding Auras ✅ (`EquipBonus.{set_base_pt,set_card_types,set_creature_types,set_colors,remove_abilities}` install layer 4/5/6/7b continuous effects on the host — Ichthyomorphosis "0/1 blue Fish, no abilities", One with the Stars "becomes an enchantment", Heliod's Punishment "loses abilities + can't attack/block"; removal is ordered before the aura's own keyword grants so they survive — test `cr_613_aura_set_base_pt_then_counter`). **Aura/Equipment-granted step triggers ✅** (CR 702.6e — `fire_step_triggers` now dispatches `EquipBonus.triggered_abilities` whose kind is a step, sourced on the host and scoped to the host's controller; Pillory of the Sleepless's "enchanted creature has: at your upkeep, you lose 1 life" — `cr_702_6e_aura_granted_upkeep_trigger_keys_on_host_controller`). **CR 303.4a "enchant player" ✅** — `CardInstance.attached_to_player` anchors an Aura to a seat, `PlayerRef::EnchantedPlayer` and `EventScope::EnchantedBySource` read it, `StaticEffect::PumpPT` takes a `Selector::ControlledBy` anthem scope, and the orphan-Aura SBA leaves player-Auras alone (`catalog::sets::curses`; tests `core_rules/cr_recent37`). **CR 702.103f ✅** — a bestowed Aura that is unattached *or* attached to an illegal object reverts to a creature instead of dying. Remaining: replacement-style Aura ETB (enters attached under another rule).
- 🟡 **CR 603.10 — Last-Known Information** — full LKI for mid-resolution stack sources (e.g. lifelink 702.15c). Aura death LKI is now path-independent: `remove_to_graveyard_with_triggers` records `auras_at_death` before the host leaves, so `EventScope::EnchantedBySource` triggers fire on the destroy/sacrifice funnel as well as the lethal-damage SBA (`cr_603_10_enchanted_dies_trigger_fires_on_a_sacrifice`). (CR 603.6d "leaves the battlefield" self-source triggers now also fire on the lethal-damage SBA path, not just the destroy/sacrifice path — Thought-Knot Seer's LTB draw.) Sac-as-cost activated abilities that read the sacrificed source's own counters at resolution now stash `leaves_bf_lki` during cost payment (it outlives the per-dispatch `died_card_snapshots` clear) so `Value::TotalCountersOn { This }` reads the last-known total — Twitching Doll's "Spider per counter on it" (`twitching_doll_nests_then_sacs_for_spiders`). `SelectionRequirement::ControlledByYou` now falls back to `died_card_snapshots` for the LKI controller, so a graveyard-scoped "a creature you control dies" trigger fires only for your creatures — Furious Forebear (`cr_603_10_died_creature_controller_read_from_lki`). CR 603.10a self-death: both self-death funnels (SBA lethal-damage + destroy/sacrifice) now evaluate a filtered `YourControl`/`AnyPlayer` death trigger's `.with_filter` against the dying creature via the death snapshot, and the destroy/sacrifice path fires self-inclusive scopes (was SelfSource-only) so an aristocrat drains for its own sacrifice (`cruel_celebrant_drains_on_its_own_sacrifice`).
- 🟡 **CR 704 — State-Based Actions** — Saga SBA ✅ (`saga_chapters` reach
  final chapter → sacrifice, unless a chapter ability is still on the stack);
  spell-copy-off-stack identity ✅ (704.5d/e — the token-purge SBA sweeps
  copies from every non-stack zone; test
  `cr_704_5e_countered_spell_copy_ceases_to_exist`); Role uniqueness ✅
  (704.5y). Illegally-attached Aura ✅ (704.5n / 303.4f — an Aura whose live
  host fails its printed `aura_enchant_filter`, e.g. a "you control" Aura on a
  stolen creature, goes to the owner's graveyard; tests `cr_704_5n_*`).
  Zero-toughness → graveyard ✅ (704.5g, test
  `cr_704_5g_zero_toughness_creature_dies`). Battle-with-no-defense-counters
  defeat ✅ (704.5x via `defeat_battle`, `tests/mom.rs`). Speed SBA ✅ (704.5z —
  `check_state_based_actions` seeds speed 1 for engines controllers; test
  `cr_704_5z_engines_seed_speed_sba`). Multi-SBA "collapse into one
  replacement" ✅ (704.7 — `StaticEffect::ReplaceControllerLossWithReset` +
  `GameState::apply_loss_reset`; Lich's Mirror replaces a life *and* poison
  loss once, and covers the draw-from-empty loss too; `cr_recent42::cr_704_7_*`).
  Dungeon removal ✅ (CR 309.6 — room abilities use the stack and the
  finished dungeon leaves the game as the last one resolves;
  `cr_recent84::cr_309_6_*`).
- 🟡 **CR 613 — Interaction of Continuous Effects** — 613.7 timestamps ✅ (object timestamps stamped on entry/attach/face-up/transform from the shared effect counter; statics order by `object_timestamp()`; tests `cr_613_7_*`). Remaining: no dependency analyzer (613.8); CDA-first pre-pass (613.3). (EOT keyword grants now join the walk timestamped — audit P1 row closed. Static keyword-grant scopes now route a `ToughnessGreaterThanPower` leaf through the `CardMatch` dynamic path — read against printed P/T + counters per the `CardMatchPowerGated` approximation — so Tapestry Warden / Ancient Lumberknot grant their keyword only to your T>P creatures.) Layer-4 additive card-type static ✅ (`StaticEffect::AddCardTypeToMatching` — "nontoken artifacts you control are lands in addition to their other types", Toph, the First Metalbender; `toph_metalbender_artifacts_are_lands_and_end_step_earthbend`). **CR 613.2 computed-subtype consistency ✅** — `HasArtifactSubtype`/`HasLandType`/`HasSupertype` requirements now read a battlefield permanent's *computed* (post-layer) subtypes/supertypes, matching card-type and creature-type checks, so continuous subtype grants (Sugar Coat's Food, Vraska's Treasure, Song of the Dryads' Forest, the Ring-bearer's Legendary) are seen by aura-legality SBAs and filters (`blb::sugar_coat_makes_a_food`; fixed the Alpine Moon test that had leaned on the printed-subtype read). `EquipBonus.set_artifact_types` installs the layer-4 artifact-subtype override.
- 🟡 **CR 208 — Power/Toughness** — base-P/T-only checks (208.4b). 208.3 noncreature P/T now observable for `*`-power Vehicles: `DynamicPt::LandsControlledPower` sets power off a count while toughness stays printed, `computed_permanent()` reports it on a non-crewed (noncreature) Vehicle (Lumbering Worldwagon `*`/4; test `lumbering_worldwagon_power_tracks_lands`). Conditional base-P/T set ✅ (`StaticEffect::SetBasePtIf` — live layer-7b SetPowerToughness gated on a predicate; counters/+N stack on top per 613.7c/f — Snowmelt Stag "5/2 during your turn"; `snowmelt_stag_*`). CR 604.3 CDAs: `DynamicPt::LandsControlledPlusLandsInControllerGraveyard` (Multani, Yavimaya's Avatar), `DynamicPt::CardTypesInOpponentsGraveyards` (Nighthawk Scavenger), `DynamicPt::InstantsSorceriesInControllerGraveyard` (Enigma Drake), `DynamicPt::CreaturesControlledPower` (Suki `*`/4), `DynamicPt::PlusCountersOnLandsControlledPower` (Toph `*`/3), `DynamicPt::NoncreatureNonlandCardsInControllerGraveyard` (Dragonfly Swarm `*`/3), `DynamicPt::ColorsAmongAlliesControlledPower` (Earthen Ally `*`/2), `DynamicPt::EnchantmentsInPlay` (Yavimaya Enchantress `2/2`, +1/+1 per enchantment in play — `tests/recent72.rs`), `DynamicPt::ForestsInPlay` (Traproot Kami `0/*`, toughness = Forests on the battlefield — `tests/recent100.rs`), all live-recomputed by `computed_permanent()`; `tests/recent47.rs`, `tests/recent50.rs`, `tests/tla.rs`.
- 🟡 **CR 119 — Life** — 119.7 set-to-lowest ✅ (`Value::LowestLifeTotal` + Repay in Kind); exchange-life-totals ✅ (Soul Conduit, Mirror Universe, Magus of the Mirror); life-gain→loss replacement ✅ (`StaticEffect::LifeGainBecomesLoss`, Tainted Remedy); life-gain **bonus** replacement ✅ (119.10 — `StaticEffect::LifeGainBonus { target, amount }` folded into `adjust_life` via `life_gain_bonus_now`; Honor Troll's "gain that much plus 1"). 119.7 rest-of-game lifegain lock ✅ (`Effect::LifeGainLockGame` sets the permanent `Player.cannot_gain_life` flag, distinct from the turn-scoped lock — Screaming Nemesis via `Selector::Target(0)`; test `screaming_nemesis_redirects_damage`). Life-total-threshold statics ✅ (`Predicate::PlayerLifeAtLeast` gates a live self-anthem — Angel of Vitality's +2/+2 at 25+ life; `cr_119_*`, `tests/recent17.rs`). Life-vs-*starting*-total statics ✅ (`Predicate::PlayerLifeAtLeastAboveStarting` gates tiered self-pumps — Elenda, Saint of Dusk +1/+1/menace above starting, +5/+5 more at 10+ above; `elenda_scales_with_life`). Exact-life gate ✅ (`Predicate::PlayerLifeExactly` — Hidetsugu's Second Rite deals 10 only if the targeted player is at exactly 10; `hidetsugus_second_rite_needs_exactly_ten`). Redistribute-life-totals (119.7) is exact at two players — Reverse the Sands rides `ExchangeLifeTotals`, `reverse_the_sands_swaps_life_totals`; a true multiplayer redistribution (each player picks which total they get back) is still open. Remaining: per-source life-gain replacement breadth. (Audit follow-up closed: every `LifeGained` emitter now uses `adjust_life_applied`, and `SetLifeTotal`/`ExchangeLifeTotals` route through the funnel — so a can't-gain-life lock on the player who would gain blocks their half of an exchange while the other still loses; test `cr_119_7_exchange_life_totals_respects_cant_gain_life`.)
- 🟡 **CR 121 — Drawing a Card** — one-shot draw replacement ✅
  (`Effect::ReplaceYourNextDrawThisTurn` queues a charge on
  `Player.next_draw_replacements`; `draw_one` spends the front charge and
  resolves its body — auto-targeting it when it needs one — and unused charges
  clear at the turn boundary. The Onslaught Words cycle;
  `classic_sets/ons::words_cycle_replaces_the_next_draw`). Draw-count
  replacement (121.2a) ✅ via `StaticEffect::ControllerDrawsDoubled` in `draw_one` (Thought Reflection; stacks per 614.5, reentrancy-guarded); **condition-gated** draw doubling ✅ (`ControllerDrawsDoubledIf` — Vnwxt's max-speed draw-two; test `cr_121_2a_conditional_draw_replacement`). Draw-count board gates ✅ via `SelectionRequirement::ControllerDrewAtLeastThisTurn(n)` (reads `Player.cards_drawn_this_turn`), wired as a `SelfHasKeywordWhile` condition (Foggy Swamp Hunters lifelink/menace, June unblockable). Choose-to-draw (121.3 / 121.2b) ✅ — `GameState::may_choose_to_draw` stops `Effect::MayDo` / `Effect::MayPay` offering an optional draw to a capped player (a rules-declined `MayPay` still runs its `else_`), and the per-turn cap now gates `draw_one` itself so *every* draw source is capped, not just `Effect::Draw`'s count; an empty library deliberately doesn't block the choice. Chains of Mephistopheles ships as a global replacement in `draw_one` with a CR 614.5 reentrancy guard (`cr_recent74::cr_121_2a_chains_replaces_each_extra_draw_once`). Remaining: mid-cast face-down draw (121.8); reveal-on-draw (121.9).
- 🟡 **CR 502 — Untap Step** — untap caps are now filtered (`StaticEffect::MaxOneUntapPerStep { filter }` — Winter Moon's nonbasic lands and Imi Statue's artifacts share one path; `imi_statue_caps_artifact_untaps_at_one`). CR 502.3 "doesn't untap while it has a [kind] counter" now reads the **computed** keywords at both untap gates, so a *granted* lock counts (Temporal Distortion's hourglass counters), not just a printed one — `cr_recent63::cr_502_3_counter_gated_permanent_doesnt_untap`. Phasing (502.1 / 702.26) ✅: `do_phasing`
  runs as a turn-based action at the top of the untap step, moving the active
  player's phasing permanents (and their attachments) to `GameState.phased_out`
  and phasing back in everything they control there — modelled as a side zone
  so every battlefield query ignores phased-out cards and no ETB/LTB fires, all
  state retained (Tolarian Drake). Targeted phase-out ✅ via `Effect::PhaseOut`
  (Vodalian Illusionist). Daybound/Nightbound DFC transform (502.2) ✅ — see
  CR 712 below.
  `StaticEffect::PreventUntap` honors `Selector::This` (Basalt/Grim Monolith)
  and `Selector::AttachedTo(This)` (Claustrophobia/Dehydration). Per-player
  one-step land-untap lock ✅ (502.3 — `Effect::LandsDontUntapNextUntapStep` +
  `Player.lands_dont_untap_next_untap`, consumed in `do_untap`; Bontu's Last
  Reckoning, `cr_502_3_bontus_lands_skip_one_untap_step`). Self-scoped
  untap-on-every-step ✅ (502.3 — `StaticEffect::UntapSelfEachUntapStep`, a
  `do_untap` follow-up pass untaps the source on each *other* player's untap
  step too, Stun counters still interpose; Thousand Moons Infantry,
  `thousand_moons_infantry_untaps_on_opponent_untap`).
- 🟡 **CR 509 — Declare Blockers** — cost-to-block (509.1d-f). **509.3a–e ✅**: "whenever this blocks" / "becomes blocked" fire ONCE per creature (the `BlockerDeclared` fan-out dedupes on the trigger's own side of the pair), `Selector::BlockedAttacker` resolves every attacker a multi-blocker is blocking so the per-object wordings (509.3b/d) reach all of them from one instance, and `EventKind::{BlocksNOrMore,BecomesBlockedByNOrMore}` gate on the finished block assignment (509.3e — Lairwatch Giant). Tests `core_rules/cr_recent35::cr_509_3*`. **Multi-block ✅** (509.1b — `block_map` is blocker → `Vec<attacker>`; `Keyword::CanBlockAdditional(n)` / `CanBlockAnyNumber` set the per-combat cap; Guardian of the Gateless, Knight of Sorrows, Valor Made Real; tests `core_rules/cr_recent35`). Put-onto-battlefield-blocking (509.4) ✅ — `Effect::CreateTokenBlocking` + the `cast_only_after_blockers` gate (Flash Foliage; test `cr_509_4_flash_foliage_blocks_the_attacker`). Blocker legality now reads the computed view ✅ (509.1a — animated manlands / crewed Vehicles block). ("Can't be blocked except by N or more creatures" ✅ via `Keyword::CantBeBlockedExceptByN` — Pathrazer of Ulamog, generalizing Menace.) Per-pair block restriction (509.1b — "target creature can't block this creature this turn") ✅ via `Effect::CantBlockSourceThisTurn` + `GameState.cant_block_pairs` (Kozilek's Pathfinder); "must be blocked if able" (509.1c) ✅ via `Keyword::MustBeBlocked` (Loathsome Catoblepas). Power-based block restriction ✅ (`Keyword::CantBeBlockedByPowerLess` — Formation Breaker; inverse of Skulk, `formation_breaker_blocks_only_by_equal_or_greater_power`). The bot's block planner now satisfies the minimum-blocker count for Menace **and** `CantBeBlockedExceptByN(n)` (tops up or drops the block), so it never submits an illegal under-filled multi-block. Protection-by-mana-value block restriction ✅ (`Keyword::ProtectionFromManaValueExcept` — Haktos can't be blocked by a creature whose MV isn't the chosen number; test `cr_509_1b_protection_from_mv_restricts_blockers`). Protection-by-mana-value-**parity** ✅ (`Keyword::ProtectionFromManaValueParity { odd }` — Lavabrink Venturer's ETB odd/even choice; gates targeting, blocking, and combat-damage prevention CR 702.16e; tests `lavabrink_venturer_parity_protection`, `cr_702_16e_parity_protection_prevents_combat_damage`). Blocker-side "can block only creatures with flying" ✅ (`Keyword::CanBlockOnlyFlying` — Wanderlight Spirit, Shacklegeist, Pinnacle Emissary's Drone; test `cr_509_1b_can_block_only_flying_restriction`). Conditional attack/block gates (509.1a / 508.1a) ✅ — `Keyword::CantAttackOrBlockUnlessHandSizeAtMost(n)` (Hazoret the Fervent), `Keyword::CantAttackOrBlockUnlessDelirium` (Patchwork Beastie, via `GameState::delirium_active`), and `Keyword::CantAttackOrBlockUnlessDescend(n)` (The Ancient One, via `GameState::descend_count`), enforced in `declare_attackers` + `blocker_can_block_attacker` + `legal_attackers`/affordances and surfaced as client chips. "Can't attack or block alone" (509.1c) ✅ — `Keyword::CantAttackOrBlockAlone` rejects a lone-attacker / lone-blocker batch (Toby's Beast token; tests `cant_attack_or_block_alone_*`, `cant_block_alone_*`).
- 🟡 **CR 118 — Costs** — interactive mana-ability decline (118.3c); hybrid-pip per-reduction choice (118.7e); general unpayable-cost gate (118.6). Board-conditional self cost reduction ✅ (CR 601.2f — `StaticEffect::SelfCostReducedIfControlEach`, discounts a spell while you control a permanent matching each filter — Of One Mind's Human + non-Human). Opponent target-tax ✅ (`StaticEffect::TaxOpponentSpellsTargeting`, threaded through `extra_cost_for_spell` with the spell's chosen target — Jubilant Skybonder, Callaphe Beloved of the Sea). Mana-spent-vs-MV gate ✅ (`Effect::CounterSpellDrawIfUnderpaid` reads the countered spell's stored `mana_spent` against its mana value — Unravel draws only on a cost-reduced/alt-cast spell). Total-power self-reduction ✅ (`StaticEffect::SelfCostReducedByTotalPower` — Ghalta, Primal Hunger; `ghalta_costs_less_per_total_power`). Per-graveyard-creature self-reduction ✅ (`StaticEffect::SelfCostReducedPerCreatureInGraveyard` — Ghoultree; `ghoultree_costs_less_per_graveyard_creature`). Death-gated self-reduction ✅ (`StaticEffect::SelfCostReducedIfCreatureDiedThisTurn` — Bone Picker; `bone_picker_is_cheap_after_a_death`). Player-wide predicate-gated reduction ✅ (`StaticEffect::CostReductionWhile { filter, amount, condition }` — Gran-Gran's "noncreature spells you cast cost {1} less while 3+ Lessons in your gy"; generic-only clamp tested in `cr_601_2f_gran_gran_lesson_discount_is_generic_only`). Source-power-scaled reduction ✅ (`StaticEffect::CostReductionBySourcePower` — "Aura and Equipment spells cost {X} less, X = this creature's power" — Golden-Tail Trainer). Board-count "affinity for [type]" reduction (`SelfCostReducedPerPermanentMatching`) now evaluates board-state filters (`IsModified`, tapped, …) through `evaluate_requirement_static`, so Walking Skyscraper's "costs {1} less per modified creature" works; `tests/recent100.rs`. **CR 107.16 variable {E} cost ✅** — `ActivatedAbility.energy_x_cost` spends the activation's chosen `x_value` in energy and threads that X into resolution so `ManaValueExactlyXFromCost` gates the target (Chthonian Nightmare; `cr_107_16_variable_energy_cost_pays_chosen_x`). Value-amount energy pay/upkeep ✅ (`Effect::PayEnergyValue`, `Effect::PayEnergyOrElseValue` — Jolted Awake, Volatile Stormdrake). **CR 107.16 variable life cost ✅** — `ActivatedAbility.x_life_cost` drains the chosen X in life and threads that X into resolution (Krumar Initiate's "Pay X life: endure X"; `cr_107_16_pay_x_life_variable_activation_cost`). Card-level "costs {N} less if you've cast another spell this turn" ✅ (`self_cost_reduction_if_cast_spell` — Rally the Monastery).
- 🟡 **CR 113 — Abilities** — emblems+CDA zones (113.6); full ability removal (113.10b); "can't have" anti-grant (113.11). Counter-target-ability (113.9) ✅ — `Effect::CounterAbility` (Consign to Memory, Stifle) with precise targeting via `SelectionRequirement::HasAbilityOnStack`.
- 🟡 **CR 115 — Targets** — Aura subtype (115.1b); zero-target cast-time gate (115.6 — **blocked**: many targeted spells are cast with `target: None` and auto-target at resolution (counterspells → top of stack; "target player" discard → an opponent), so a naive "requires_target ⇒ reject None" gate breaks Pact of Negation / Pyroblast / Cabal Therapy / Metallurgic Summonings. A real fix must make cast-time supply the target for every targeted spell first); change-target corners (115.7a-d, cross-spell exchange). Same-target rejection *within one multi-target instance* (115.3) ✅ — `Effect::distinct_target_count` + a cast-time duplicate check reject the same object filling two divide/support slots (Forked Bolt); cross-clause sharing stays legal. "Up to N target" triggers now fill every slot ✅ (115.1c) on both the **Attacks** path (combat.rs — Lagorin's "up to two Mounts/Vehicles"; `cr_115_1c_attack_trigger_fills_all_target_slots`) and the **ETB** path (stack.rs's `auto_extra_targets_for` — Azorius Justiciar detains two; `cr_115_1c_etb_trigger_fills_all_target_slots`). "Counter target spell that targets you or a permanent you control" ✅ via `SelectionRequirement::SpellTargetsControllerOrControlled`, which reads a stack spell's chosen targets per CR 115.9b (Hindering Light; `cr_115_9b_target_filter_reads_the_current_targets`). **CR 601.2c "must be chosen as a target" ✅** — `StaticEffect::FlagbearersMustBeTargeted` + `flagbearer_violation` gate both the cast and activation paths, the auto-targeter prefers a Flagbearer, and `PermanentView.is_flagbearer` explains the rejection client-side (Standard Bearer, Coalition Honor Guard, Coalition Flag; `cr_recent60::cr_601_2c_*`).
- 🟡 **CR 116 — Special Actions** — Companion ✅ (116.2g / 702.139 —
  `GameAction::CompanionToHand`, {3} sorcery-speed sideboard→hand; deck-build
  restriction ✅ via `CardDefinition.companion` + `format::companion_restriction_met`,
  enforced by the server deck loader). (Foretell/Plot/Suspend ✅; manifest turn-face-up `GameAction::TurnFaceUp` ✅ — CR 708.5. Morph cast-face-down spell path still ⏳.)
- 🟡 **CR 105 — Colors** — type-line + color rewrite rider (105.3 second half).
  Color-count value (105.2 — `Value::ColorCountOf`, "for each of its colors";
  colorless/devoid counts 0 per 105.2c) ✅ — Breathe Your Last; tests
  `cr_105_2c_colorless_counts_zero_colors`, `breathe_your_last_gains_life_per_color`.
- 🟡 **CR 122 — Counters** — defense counters / Battle type (122.1g) ✅ (`CounterType::Defense`, CR 310). Counter-clear on zone change (122.2) ✅ strict — cleared at every zone-change funnel; dies-with-counters triggers read the `died_card_snapshots` / `leaves_bf_lki` LKI caches (Felisa, Ambitious Augmenter). `-0/-1` / `-1/-0` counter types ✅. Counter-removal as an activation gate ✅ — `CounterType::Fuse` + an `ActivatedAbility.condition` on `Value::CountersOn` ≥ N (Goblin Bomb's "remove five fuse counters: deal 20"). "Choose a kind of counter at random it doesn't have" ✅ via `Effect::AddRandomMissingCounter` (keyword counters + +1/+1, never duplicating a present kind; respects Solemnity — Crystalline Giant). Return-a-died-creature-with-a-keyword-counter ✅ — a `CreatureDied`/`AnotherOfYours` trigger `Move`s `Selector::TriggerSource` (its gy card) back to the battlefield, then `AddKeywordCounter` on `Selector::LastMoved` (Luminous Broodmoth's flying counter; `luminous_broodmoth_returns_with_flying`). CR 614.16 additive replacement for *every* counter kind ✅ — `StaticEffect::ExtraCounterAllKinds` (Winding Constrictor) adds one to any counter placed on your creatures, via `GameState::scaled_counter_count`; composes with Hardened Scales (+1/+1-only) and Doubling Season. The player-counter "counters you'd get" half now covers energy **and** experience (`AddExperience` honors `extra_any_kind_adders_for`; `cr_614_16_winding_constrictor_boosts_experience`). Poison now scales too ✅ — `GameState::scaled_player_counter_count` (adder + doublers) routes every poison site (AddPoison, AddCounter(Player), Infect/Toxic combat); `cr_614_16_winding_constrictor_boosts_poison`. Keyword counters granting the keyword via layers ✅; test `cr_122_1_keyword_counter_grants_keyword` (Gift of the Viper). "Enters with N counters" ✅ (`CardDefinition.enters_with_counters` — Argent Dais's two oil; `cr_122_1_permanent_enters_with_printed_counters`). CR 122.5 relocation now moves **keyword counters** too — `Effect::MoveAllCounters` drains the separate `keyword_counters` map alongside `counters` (Reluctant Role Model; `cr_122_5_move_all_counters_relocates_keyword_counters`). CR 122.6 "remove up to N counters" ✅ — `Effect::RemoveCountersUpTo { what, amount }` drains any kinds from a permanent (greedy) or poison from a player (Price of Betrayal; `price_of_betrayal_strips_permanent_counters`, `_strips_player_poison`).
- 🟡 **CR 401 — Library** — play-with-top-revealed + play/cast-from-top ✅
  (401.5/401.6 — `StaticEffect::{TopOfLibraryRevealed,PlayFromLibraryTop}` plus
  the turn-scoped `Player.play_from_top_this_turn` grant
  (`Effect::GrantPlayFromTopThisTurn` — The Belligerent), both honored by
  `library_top_playable` + `known_library_top`/HUD chip; Courser, Oracle of Mul
  Daya, Mystic Forge). Remaining: the mid-cast "new top stays hidden until
  the spell finishes" timing nuance (401.5 second sentence); multi-card
  same-position picker (401.4). (401.7 `LibraryPosition::FromTop` ✅.)
- 🟡 **CR 706 — Rolling a Die** — ignore-roll riders (the roll-extra-and-
  ignore-lowest replacement now also covers `Effect::RollAndStoreDice`, CR
  706.2 — `cr_recent82::cr_706_2_*`). Stored rolls (706.8) ✅
  (`CardInstance.stored_die_results`, `Effect::{RollAndStoreDice,
  RerollStoredResults}`, `Value::GreatestSameStoredResult` — Centaur of
  Attention; `cr_706_8_*`). Roll trigger (706.6) ✅ — `EventKind::RolledDice`/`GameEvent::DiceRolled { player, count, high }` fires once per roll instruction ("whenever you roll one or more dice"). Result-referencing effects ✅ via `Value::LastDieRoll` (706.4 — Ancient Copper Dragon). **Result-gated triggers ✅** — `Predicate::DieResultAtLeast(n)` filters a roll trigger on the roll's greatest result (Ground Pounder's "roll a 5+ → trample"), reading `DiceRolled.high` through `event_amount`. (modifier / reroll-at-most / doubles ✅.) Remaining ⏳: ignore/reroll-replacement riders; the CR 706.8b reroll is auto-chosen (keep the most common face, reroll the rest) rather than prompting per result.
- 🟡 **CR 707 — Copying Objects** — in-place copy (707.4); MDFC-face copy (707.8); static copy effects (707.2c); copied "as enters" choices (707.6); spell-copy exceptions (707.9). (Enter-as-copy "except it's also [type]" ✅ via `EntersAsCopy.extra_card_types` — Phyrexian Metamorph copies any artifact/creature and stays an artifact. Token-copies with haste + delayed sacrifice ✅ via `Effect::CreateTokenCopiesHasteSac` — Devastating Onslaught's X copies, CR 707.2 + 111 + 701.16. `CreateTokenCopyOf` now takes `override_colors` (exact-color copy — Ardyn's 5/5 black Demon) and `enters_tapped` (Sin's tapped copies; `cr_707_2_token_copy_enters_tapped`).)
- 🟡 **CR 205 / 613.4 — Adding subtypes** — `Effect::AddCreatureTypes` grants
  creature types *in addition* to a permanent's own via a layer-4 additive
  `AddCreatureType` (Jenova, Ancient Calamity's "becomes a Mutant in addition to
  its other types"; `jenova_buffs_and_grants_mutant`), complementing
  `BecomeCreatureType`'s full set. Remaining: adding card types/supertypes via
  the same one-shot shape.
- 🟡 **CR 506 — Combat Phase** — remove-from-combat ✅ (506.4 — `Effect::RemoveFromCombat` pulls a targeted attacker/blocker out of combat, releasing its blockers; Labyrinth of Skophos, test `cr_506_4_*`). **Skip-combat ✅** (`Effect::SkipNextCombatPhase` + `Player.skip_next_combat`; `advance_step` jumps Begin Combat → postcombat main when the active player has a charge — Stonehorn Dignitary; tests `cr_506_active_player_skips_their_combat_phase`, `cr_506_skip_only_eats_one_combat`). Surfaced in `PlayerView.skip_next_combat` + a "⚔ skip" client chip. "block as though" restrictions (506.6); combat-step cast-timing gates (506.7). `PlayerRef::DefendingPlayer` now resolves off the *triggering attacker* for `YourControl`-scoped Attacks triggers (not just the ability source), so "whenever a creature you control attacks, defending player loses N" fires correctly (Leeching Sliver, CR 509.2). Combat-damage-to-player triggers now carry the damage dealt as `event_amount` (CR 119.3), so `Value::TriggerEventAmount` riders scale by the hit (Visions of Brutality). Such triggers now also **auto-target a graveyard card** when their effect prefers one (`prefers_graveyard_target`) instead of always binding slot 0 to the damaged player — Efreet Flamepainter recasts an instant, Venerable Warsinger reanimates a creature. (`CopySpell` / `CastWithoutPayingImmediate` are now surfaced by `primary_target_filter`, so on-cast self-copy and gy-recast triggers auto-target correctly; `CastWithoutPayingImmediate` accepts a `Permanent` entity-ref for the targeted gy card.)
- 🟡 **CR 508.1a — Attack restrictions** — the keyword gate list now covers "can't attack if it attacked during your last turn" (`Keyword::CantAttackIfAttackedLastTurn`, off the `attacked_own_turn` → `attacked_last_turn` untap roll-over) and a one-turn ban armed by an effect (`Effect::CantAttackNextTurn` + `CardInstance.attack_ban`, promoted at the bearer's untap and cleared the turn after). Both surface as `PermanentView.cant_attack_this_turn`. Tests `cr_508_1a_attacked_last_turn_restriction_lifts_after_one_turn`, `wall_of_dust_benches_what_it_blocks`. Remaining: the restriction list is a hand-written match rather than a general predicate.
- 🟡 **CR 508.3a — Put onto the battlefield attacking** — `Effect::CreateTokenAttacking`
  (tokens) and `Effect::JoinCombatAttacking { what }` (existing permanents — a
  reanimated/blinked creature joins combat tapped + attacking; Alesha, Who
  Smiles at Death reanimates via `Move→Battlefield` + `JoinCombatAttacking`).
  Remaining: choose the attacked defender/planeswalker (currently follows the
  source's attack, else the first opponent).
  (token attackers — Mobilize/Myriad) and `Effect::LookTopMayDeployAttacking`
  (deploy a real library card tapped-and-attacking with indestructible EOT,
  bottom the rest in random order per 401.4 — Winota) both join the current
  combat by pushing onto `attacking` past the declare-attackers gate. Remaining:
  a controller's-choice defender pick (currently follows the triggering creature).
- 🟡 **CR 701.45 — Learn** — reveal-Lesson / discard-to-draw decision ✅; the in-graveyard "if you would learn, you may instead return this" replacement ✅ via `StaticEffect::MayReturnFromGraveyardInsteadOfLearn` consulted at the top of `Effect::Learn` (Retriever Phoenix). Remaining ⏳: Lesson sideboard population in some deck-build paths.
- 🟡 **CR 614 — Replacement Effects** — general "instead" framework. Damage *halving* ✅ (614.5 — `StaticEffect::HalveDamageDealt`, Ghosts of the Innocent; composed with doublers via `scale_damage` at both damage funnels). Skip-step (614.10) ✅ via `StaticEffect::SkipStep` consulted in `advance_step` — a skipped upkeep/draw never occurs (no turn-based actions, triggers, or priority); a skipped untap skips untapping/phasing/day-night but the turn still starts (Eon Hub, Stasis). Skip-*turn* ✅ (`Player.skip_turns`, Chronatog / Ral Zarek -7). Damage *redirection* (614.9) ✅ via `StaticEffect::RedirectDamageToSelf` at both damage funnels (Palisade Giant; one redirect per event per 614.5). (ETB-counters, token/counter/damage *doubling*, regen, EtbTriggerTax, Maze-of-Ith per-source prevention ✅. Creature-ETB / death **trigger suppression** ✅ via `StaticEffect::SuppressCreatureEtbTriggers { also_dies }` — Torpor Orb / Tocatli Honor Guard / Hushbringer; `etb_trigger_multiplier` returns 0 for creature entrants and the dies-trigger gather paths skip while a suppressor is in play.) Enters-*untapped* replacement ✅ — `StaticEffect::LandsEnterUntapped` overrides any enters-tapped effect for the controller's lands in `apply_enters_tapped_replacement` (Spelunking).
- 🟡 **CR 615 / 614.9 — Prevention & redirection** — source+target-scoped prevention ✅ (`PreventDamageToYourCreaturesFromYourSources` — Light of Sanction; `PreventThisDamageToColor` — Indentured Oaf's own damage to red creatures; both wired into the combat + noncombat funnels — `cr_recent14`). Damage **redirection** (614.9) ✅ — `Effect::RedirectNextDamage` + `PreventionShield.redirect_to` deals the soaked N to a chosen permanent (Carom, Razia); `RedirectControllerDamageToEquippedCreature` sends a player's damage to the equipped creature (Pariah's Shield). Global "combat damage can't be prevented" ✅ (`StaticEffect::CombatDamageCantBePrevented` — Frenzied Baloth; bypasses shields for any creature-sourced damage, sharing the Questing-Beast combat approximation). Source-scoped "damage dealt by this can't be prevented" ✅ (`StaticEffect::SourceDamageCantBePrevented` — Excruciator; keyed on the damage source in `apply_prevention_shields`, so only its own damage bypasses shields — `cr_615_12_excruciator_source_scoped_unpreventable`). Per-source / per-N shields ✅ (`PreventionShield.source` + `Effect::PreventNextDamageFromChosenSource` — Wojek Apothecary, Stave Off). Prevented damage can now be **redirected to a player**, not just a permanent (`PreventionShield.redirect_to_player` — Acolyte's Reward at face). Non-combat prevention breadth — Mending Hands ✅ (next-4 shield on any target); prevent-and-gain ✅ via `Effect::PreventNextDamageAndGainLife` + `PreventionShield.gain_life` (Reverse Damage, Candles' Glow — `candles_glow_prevents_and_gains`). Attachment-scoped combat fog ✅ (`StaticEffect::PreventAllCombatDamageToAttached` — General's Kabuto carries the prevention for its host). Player-scoped combat fog ✅ (`Effect::PreventAllCombatDamageToPlayerThisTurn` — "prevent all combat damage that would be dealt to you this turn", Druid's Deliverance; `GameState.combat_damage_prevented_to_players_this_turn`, honored in `prevent_combat_to_target` — `druids_deliverance_prevents_combat_damage_to_you`). Player+permanents noncombat prevention ✅ (`StaticEffect::PreventNoncombatDamageToYouAndYourPermanents` — The Wanderer; gates the noncombat funnel for both the controller and any permanent they control — `the_wanderer_prevents_noncombat_damage_to_you`). Source-of-your-choice prevention (615.7) ✅ via
  `Effect::PreventAllDamageFromChosenSourceThisTurn` +
  `GameState.damage_prevented_sources`, consulted at both damage funnels
  (Burrenton Forge-Tender; the source is chosen as the ability resolves,
  among stack spells and battlefield permanents). Per-shield source
  restriction ✅ — `PreventionShield.{source,one_event}` +
  `Effect::PreventNextDamageFromChosenSource` (the damage source is now
  threaded through `apply_prevention_shields` at both funnels; Circle of
  Protection cycle, Rune of Protection: Red/Black). Blanket controller immunity
  ✅ — `StaticEffect::PreventAllDamageToController` (Glacial Chasm) at the
  player-directed branch of both funnels; surfaced as `PlayerView
  .damage_fully_prevented` + a client "🛡 immune" chip. Your-creatures noncombat
  immunity ✅ — `StaticEffect::PreventNoncombatDamageToYourCreatures` (Mark of
  Asylum; noncombat-only because combat damage to creatures is marked off the
  shared funnel). Turn-scoped incoming-only combat prevention ✅ —
  `Effect::PreventCombatDamageToTargetThisTurn` + `GameState
  .combat_damage_prevented_to_this_turn`, consulted at the
  `combat_damage_prevented_to_self` chokepoint (Fleeting Flight; the creature
  still deals its own combat damage). Remaining ⏳: outgoing-only combat
  prevention; per-source combat shields for a single creature.
- 🟡 **CR 500 — Turn structure** — `Predicate::CurrentStepIs(TurnStep)` gates "activate only during [your] upkeep/end step" abilities (Mirror Universe, Magus of the Mirror). Extra **combat-phase** insertion ✅ (CR 505.1b — `AdditionalCombatPhase` at End of Combat + `AdditionalCombatPhaseAfterMain` post-main re-entry, Relentless Assault). Extra **upkeep steps** ✅ (CR 500.9 — `Effect::AdditionalUpkeepStep` + `Predicate::IsFirstUpkeepThisTurn`; Paradox Haze, `cr_500_9_*`). Remaining ⏳: extra draw/main steps (no card yet needs them).
- 🟡 **CR 305 — Lands** — see git for the per-clause detail. `LandType::Cave`
  added (CR 305.6 land subtypes), unblocking the LCI Cave lands + Caves-matter
  payoffs (Forgotten Monument grant, Compass Gnome tutor, Gargantuan Leech
  affinity, Spelunking). One-shot additive basic-land-type grant ✅
  (`Effect::GainAllBasicLandTypes` — layer-4 `AddLandType` ×5 per resolved land,
  CR 305; Energybending, `energybending_fixes_lands_and_draws`). Counter-gated
  land-type static ✅ (CR 305.7 — `StaticEffect::LandTypeChangerWhileCounters`
  only materializes while the source holds ≥N of a counter kind; Zhao, the Moon
  Slayer — "nonbasic lands are Mountains while Zhao has a conqueror counter";
  `zhao_taps_nonbasics_and_conquers_to_mountains`). As-enters *chosen*-basic-type
  additive static ✅ (CR 305.6/305.7 — `Effect::ChooseBasicLandTypeForSource`
  stamps `CardInstance.chosen_land_type`, `StaticEffect::LandsYouControlAreChosenType`
  adds it to your lands with the intrinsic mana ability following; Realmwright,
  `cr_305_6_realmwright_land_taps_for_chosen_color`).
- 🟡 **CR 701.48 — Learn** — populate Lesson sideboards in the format / draft deck-build paths (engine + cube ✅).
- 🟡 **CR 702.15 — Lifelink** — LKI corner (702.15c): triggered-ability source leaving the battlefield mid-resolution.
- 🟡 **CR 701.34 — Proliferate** — permanents' counters + player poison ✅;
  player experience/energy ✅; "whenever you proliferate" triggers ✅
  (`EventKind::Proliferated`, fires once per instance, incl. from the
  graveyard — Voidwing Hybrid); "proliferate twice instead" ✅
  (`StaticEffect::ProliferateTwice`, 2^n for n Tekuthals). Remaining:
  per-player UI choice of which permanents/players to proliferate.
- 🟡 **CR 601 — Casting Spells** (logged as "CR 706 — Casting spells") — minor; see git. Symmetric off-turn cast lock ✅ (`StaticEffect::PlayersCastOnlyOnOwnTurn` — Dosan the Falling Leaf gates every seat that isn't the active player, its controller included; `dosan_locks_off_turn_casts_for_both_seats`). "Opponents can't cast from anywhere but their hands" ✅ via `StaticEffect::OpponentsCantCastFromAnywhereButHand`, checked in `cast_from_zone_blocked`. The foretell / plot / adventure-creature exile-cast paths now gate on it too (`cast_foretold`/`cast_plotted`/`cast_adventure_creature`; test `drannith_magistrate_blocks_foretold_cast`). Suspend's eventual cast gates on the same lock ✅ (`cast_card_for_free` → `cast_from_zone_blocked`; test `cr_702_62e_suspend_final_cast_blocked_by_drannith`). CR 601.2 "unless"-cost affordability: `punisher_option_affordable` now rejects an empty-hand `Discard` dodge (can't choose a cost you can't pay), so a hand-empty player takes the penalty (`perforating_artist_*`, `osseous_sticktwister_delirium_punisher`). CR 702.8 flash-timing: the cast-timing check now honors the `ControllerSorceriesAsFlash` static (was a no-op — only `ControllerSpellsHaveFlash` was consulted), so Teferi, Time Raveler's static and Hypersonic Dragon let their controller cast sorceries at instant speed (`teferi_static_grants_controller_sorceries_as_flash`); the six duplicated `flash_granted` blocks collapsed into one `battlefield_grants_flash` helper.
- 🟡 **CR 117.1 — Order of priority** — APNAP corner cases; see git.
- 🟡 **CR 301 — Artifacts** — see git.
- 🟡 **CR 800 — Multiplayer / leaving the game** — see git.
- 🟡 **CR 903 — Commander Variant** — 903.4d back-face identity ✅; 903.4
  color-indicator + activated-ability-cost + adventure/split-half identity ✅
  (`format::color_identity` unions them; `cr_903_4_identity_*`). Remaining:
  903.9 optional rider.

### The 2026-09-12/13 handoff detail, moved verbatim from TODO's NEXT

⚠ **One item below is overtaken and the correction is in PERF, not here** (this
5. ⚠⚠ **THE SEVENTH AND EIGHTH COLLISIONS HAPPENED TODAY AND CLAIMING EARLIER CANNOT FIX THEM** — this session ran the whole `EventKind` fan-out census independently (`EntersBattlefield`, the seven kinds, the three `once_per_batch` pins, the graveyard double-record) and discarded its own copy TWICE, each time minutes after the other session pushed the same finding; both sessions were in flight before either claimed. **What produced unique work both times was reading the other session's LANDED COMMIT adversarially**: CR 701.27f came out of disagreeing with its recalibrated test, and the graveyard walk came out of asking whether its one-walk fix covered the other walk. On a shared branch the highest-yield minute is on what just landed, not on the backlog. **Seed frontier 1272** — this session then took **1252..1261** and it was the block that paid: **30 cells / 138,000 games / 2 failures**, both seed 1254 (`cube` and `all`; `sealed` clean), both the one defect in item 3(f), and the same block re-read **30 cells / 148,000 games / 0 failures** `cap 0 / board 0 / stuck 0 / draw 16` after the fix. **1262..1271 TAKEN and clean: 30 cells / 148,000 games / 0 failures**, `cap 0 / board 0 / stuck 0 / draw 12`, swept at the opening tip and RE-swept at the closing one because item 3(h) changes what the bots are asked and so which games they play. **1272..1281 TAKEN and it FAILED: 30 cells / 148,000 games / 4 failures**, all `cap`, all surviving the script's own 50,000-action re-run — `all` **1274** (unlabelled) and `all` **1281** (`[SATURATED LIFE]`, turn 2001). **1274 is fully diagnosed and deliberately NOT fixed; the diagnosis is in PERF's `1274` entry and it is the next run's highest-value pull.** Two Thopter Foundries on 30 lands: sacrifice a Thopter, gain 1 life, make a Thopter. `CRAB_PROGRESS_WATCH=1900` over 56 turns reads EVERY digest field as period-2 except two — **`life` is monotone** (+1 per own turn; 946 at turn 1927, 3831 at turn 7696) and **`ids` never repeats** (the remade Thopter is a new `CardId` though the board is identical). ⚠ **Removing either one alone fixes NOTHING** — the digest is a single `u64`, so one aperiodic field suffices and there are two. At 200,000 actions: turn 7696, `repeats 0/12`, **`since 8/8`**, re-anchoring forever. What is left is a DESIGN call (is a token remade each turn 'a permanent entering and leaving'? is mutual unbounded life gain progress?), and the `tapped` change that closed 1159 was the same kind of call landed with a 20,000-game negative control — so it needs a run, not a corner of one. ⚠ **TEST THE CHEAPER HYPOTHESIS FIRST — it may not be a WATCH bug:** p0 sits on **`poison9`, one counter from losing**, for all 5,769 turns, and 2 Thopters against 946 life is no clock either, so this may be a board the bots fail to WIN rather than one that cannot be won — a `dflt` quality question, not a digest question. **Frontier 1282; 1282..1291 is untaken.** Before that, this session took **1232..1241** (pre-merge tip, `cap 0 / board 0 / stuck 0 / draw 14`, the first block under the tightened verdict) and **1242..1251** (merged tip, `-C debug-assertions=yes`, `draw 12`), 60 cells / 296,000 games / 0 failures between them. ⚠⚠ **THE FOURTH SAME-SEED COLLISION: BOTH sessions swept 1222..1231 on 2026-09-13**, independently, and both read **30 cells / 148,000 games / 0 failures / `cap 0 board 0 stuck 0 draw 4`** — byte-identical verdicts off two different builds, which is a determinism cross-check nobody asked for and an hour each nobody needed to spend. This one ran under `-C debug-assertions=yes`, so the new `resolve_player` fan-out gate ran on every decision of all 148,000 games; theirs did not. **TAKE THE NEXT SEEDS FROM PERF'S TABLE, NOT FROM THE TOTAL, AND SAY IN THIS LINE WHICH BLOCK YOU ARE TAKING BEFORE YOU TAKE IT** — that is now FIVE collisions in two days — the fifth was the dead-primitive item, where both sessions independently picked **Nuclear Fallout** off the same `audit_variant_coverage` row and one copy was dropped at the rebase — and the table is the only thing that stops it.
⚠ **Two lines below have been overtaken and the corrections are in NEXT, not
1. ⚠⚠ **SEVERAL SESSIONS SHARE THIS BRANCH. FETCH BEFORE YOU START AND BEFORE EVERY PUSH.** Rebase, never force. A new pod seat goes at the END of `target_decks()` with the next free number — seats moved three times in one run (57 → 59) as others landed first; renumber the comment, the commit message and DECK_FEATURES when you rebase. ⚠ **DISK** fills silently (a background command's output vanishes): `rm -rf target/debug/incremental` + `find target/debug/deps -maxdepth 1 -type f -size +50M -mmin +20 -delete` before any optimized build. `release-fast` `bot_ladder` ~8.5 min, full suite ~170 s, clippy ~3 min. Wait on a **pid**, never `pkill -f`.
7. 💡 **Open queue:** **Y'shtola (163) wins 56 % of six-seat pods** (17302) while Dogmeat (173) wins 1.6 % and Madison (169) 2.3 % — the next bot lead is what Y'shtola's drain does that the Aura/Equipment and energy decks' attacks don't (census the six-seat pod, compare damage sources). (The seed-9405 8-seat caps decide as of `01VVD5mW`: a 2,200-game 8-seat sweep, seed 9501, seats 11-183, had none, and Observed Stasis is cast.) ⚠ **A Scute Swarm board below the gate is slow, not capped** (measured as `--pod-decks 128,127,126,125,124,123 --seed 11107 --first 259` with Sefris at 128, now 132: 814 Swarms, 8,171 no-op landfall triggers each cycling six seats of priority — 104 s for one decided game); ✅ **the Scute Swarm (seed 10521) and Extravagant Replication (seed 10511) board caps no longer reproduce** (1,000 / 1,000 decided on both seeds, session `011z4qQX`); ✅ **census over all 182 seats (six-seat batches, 300 games, seeds 21001+) decided every game but one CR 104.4b draw** after four fixes (session `011z4qQX`): Fireball cast single-target with the declined extra slot read as acceptance; token makers gated at 150 permanents (Whirler Thopters under Legion Loyalty, seed 21139); a Pariah'd player ranked last as a damage target; ⚠ **the loop digest reads damage clamped to printed toughness** (a Pariah'd Brash Taunter's mandatory loop climbed its damage forever, seed 21091 — now a draw). An **8-seat all-seat census** (groups of eight, seeds 23001+, 300 games each, 7,200 games) decided all but one board cap: `--pod-decks 81,82,83,84,85,86,87,88 --seed 23081 --first 50` — Woe Strider sacrifices (229) under Mazirek counter up Mycoloth, whose mandatory upkeep trigger mints a Saproling per counter (722 Saprolings + 225 Pests); the next lead is a sacrifice-for-value gate that prices a Mycoloth-style counter-to-token engine, or clutter measured before the upkeep burst. ✅ The 8-seat `--pod-decks 122,121,120,119,118,117,116,115 --seed 9405 --first 379` cap was **Dualcaster Mage + Replication Technique** (991 Mages; the copy's "choose new targets" is answered inline by the engine's `AutoDecider`, never by the bot): past 150 permanents a self-aimed copy now defaults off its target (`repoint_copy_slot`), 500/500. The two other old repros (seeds 10411, 10420) now decide; 10423 / 9405 #368 end in no-progress draws. Klauth's Will now cast (an "up to X" slot behind If / ChooseN was read as mandatory). A 600-game all-seat census (seeds 22001+, 18,300 six-seat games) decided every game but one no-progress draw (`--pod-decks 31..36 --seed 22031 --first 16`), and Clever Concealment was cast there; the only card never cast is Sudden Substitution (Kadena — needs an opposing noncreature spell on the stack and a bot that steals spells); ✅ **a sacrifice outlet fed by triggers is gated at 150 permanents** (Woe Strider + Eloise + Chatterfang, 968 Clues, `--pod-decks 73,74,75,76,77,78 --seed 20073 --first 184` — `renewal_guard::board_is_cluttered`); X burn at "any target" auto-targets the opponent's face first and the bot burns face only for lethal, so Fireball goes uncast (Nature of the Beast census); Suspend X (Aeon Chronicler); a random-opponent damage split to planeswalkers (Vial Smasher); life-lost counting for "each player who lost life" (Blood Tyrant); "up to one target" choosing none (Star Athlete, Key to the City); `Effect::ExileFromHand` for a prompting seat; bots never emit 6 cast variants; per-slot trick evaluation, `audit_dropped_may`, the invented-target census. Condemn (Nahiri) was unplayed at 31-32 seats. A Chishiro / Nelly two-seat endgame drew on no progress (`--pod-decks 116,93,106,109 --seed 10411 --first 37`; Chishiro answered 447 decisions). Again beside Otrimi (`--pod-decks 122,109,113,119 --seed 10423 --first 442`, 432 decisions). A Scute Swarm board still reaches the board cap through lands put onto the battlefield by effects (landfall fires on any land entry; the bot's gate covers only its hand land drop — `--pod-decks 122,116,111,106 --seed 10420 --first 422`).
8. ⚠ **CR 511.3** (combatants leave combat as end of combat ENDS) and **CR 601.2c** (a required target nothing can fill makes the cast illegal) are both enforced now — a card body written around the old timing / an empty target is a bug, not a quirk.
1. ⚠ **Several sessions share this branch: fetch before you start and before every push; rebase, never force.** A new pod seat goes at the END of `target_decks()`. Disk fills silently: `rm -rf target/debug/incremental` + `find target/debug/deps -maxdepth 1 -type f -size +50M -mmin +20 -delete` before an optimized build (release-fast `bot_ladder` ~13 min cold, ~4 min engine-only; suite ~9 min). The previous NEXT, verbatim, is ENGINE_BACKLOG's last section.
8. ⚠ **CR 511.3** and **CR 601.2c** are enforced (combatants leave at end of combat; an unfillable required target makes the cast illegal) — a card body written around the old timing is a bug.
10. ⚠ **`--bench` invariant is now 197,136** (200,190 → 200,398 by `01VVD5mW`'s CR 603.10a fix, creatures dying in one batch seeing each other die; → 197,136 by `015BCEt5`'s CR 109.2 fix, the bot no longer aims removal at creature cards in a graveyard). Bisects and pools in PERF. The same session closed ~45 Commander residual rows (ENGINE_BACKLOG `01VVD5mW`); open there: Tamiyo, Field Researcher's granter, Knight of New Alara's layer-5 read, Beckett Brass's combat-only tally.
1. ⚠ **Several sessions share this branch: fetch before you start and before every push; rebase, never force** — two Commander sessions (`019jxPyq`, `0199ZAiL`) ran at once this run and shipped the same Liesa fix minutes apart. New pod seats go at the END of `target_decks()`. Disk: `rm -rf target/debug/incremental` + `find target/debug/deps -maxdepth 1 -type f -size +50M -mmin +20 -delete` before an optimized build (release-fast `bot_ladder` ~11-14 min). The previous NEXT, verbatim, is ENGINE_BACKLOG's last section.
14. ⚠ Card fixes touch cube cards too (Etali, Koma, Expressive Iteration, Disallow, …): `--bench` can't see them — run the cube/sos/sealed pools after a card batch. **Loop hunting:** `CRAB_POD_TRACE=<n> --first i --games 1` (release build, `01J1Ud7u`) prints every action from action n — turn, step, stack depth, seat — and a per-turn `uniq -c` names a doubling loop at once; `CRAB_CAP_DIAG=1` names the capped board and stack.

### Search reveals (2026-10-09, `01Ug49mf`)

- **OPEN:** several Notion Thieves are still first-found, not the drawer's choice (CR 616.1). Mana Screw and Jack-in-the-Mox keep the stack, so no payment counts on a coin or a die.
