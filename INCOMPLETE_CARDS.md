# Incomplete cards — implemented but missing a printed capability

Cards that resolve and play, but whose implementation **drops or approximates a
real-Magic capability** (the canonical example: a card that should be castable
from the graveyard but isn't). Distinct from *blank* cards (gated by
`core_rules::structural_audit::no_shipped_card_is_a_blank_stub`, formerly the
`audit_stubs` binary) — these look done.

## Reading key — most of the tables here are history, not a worklist

⚠ A "cube-frozen exact fix" row below is corrected in Commander games since 2026-12-23 when `decks/commander_texts.rs` names the card; the duel
definition waits for the net retrain.

An audit pass lands as a narrative plus a `| Card | Was | Printed |` table of
what it **fixed**, so a card named in one of those rows is fixed, not open:
the "Was" column is the old code. Only these are open work — 🟡 rows, a
"Residue" list under a fixed table, and the numbered `### N. No … primitive`
sections. Checked 2026-09-20 by matching the ten pod decks' 410 card names
against this file: 48 mentions, every substantive one a fixed-table row.

## How this file was produced / how to regenerate

Run the companion auditor:

```
cargo run -p crabomination --bin audit_incomplete                  # both passes
cargo run -p crabomination --bin audit_incomplete -- --structural-only
cargo run -p crabomination --bin audit_incomplete -- --comments-only
python3 scripts/audit_variant_coverage.py     # the third filter, no build
```

It has two independent passes:

1. **Structural** (comment-free, authoritative): serde-walks every card's
   effect tree and flags *dead modes* (a `ChooseMode`/`ChooseN`/`Escalate` arm
   that resolves to `Noop`/empty) and *dead abilities* (a triggered / activated
   / loyalty ability with an empty effect). An empty arm is a bug regardless of
   what the card "should" do. **Re-run 2026-09-03 (unchanged since 2026-08-23): 21,795 unique cards, one
   finding — Elite Interceptor, already triaged below as not a gap.**
   `audit_stubs` on the same tip: 21,795 scanned, **0 flagged**.
2. **Comment scan**: lists every `pub fn … -> CardDefinition` factory whose doc
   comment carries an approximation marker (`approximation`, `modeled as`,
   `omitted`, `stub`, `body only`, `collapsed`, …). As of 2026-08-23: **910 of
   22,568 factories** across 707 catalog files carry such a note (was 470 of
   8,092 — the catalog has roughly tripled since, and the *rate* is flat at
   ~4 %).

3b. **Oracle cross-reference** (`scripts/audit_bottom_random.py`,
   `scripts/audit_target_walkers.py`; no build): the passes above read the
   *code*, so neither can see a card whose tree is well-formed and says
   something the printed card does not. These read a field out of the source
   and compare it against the committed scryfall cache. **Both were written
   after a tracker row turned out to be a claim about code that nobody had
   re-read** — the pattern is worth repeating for any field whose default is
   the wrong answer.

3. **Variant coverage** (`scripts/audit_variant_coverage.py`, comment-free,
   no build): the two passes above look *inside* one card's effect tree, so
   neither can see a card whose tree is fine and whose *engine* arm is a
   no-op. This one cross-references each capability enum against the catalog
   and the engine both ways. **2026-08-31: 0 dead
   capabilities over 1,695 variants; 2 dead primitives.** 2026-09-13: 0 dead
   capabilities over 1,697; **1** dead primitive. See "The other direction" below.

The tables below are a human triage of those 470 + the structural findings,
grouped by the **missing engine primitive** so each cluster is one work-item.

## ⚠️ Caveat: doc comments lie (~30% stale on the HIGH tier)

Spot-checking the worst findings turned up comments that say "omitted" over code
that *does* wire the capability (and the reverse). The structural pass exists
precisely because it can't be fooled this way. Cross-reference the comment scan
against pass 1 to hunt stale comments. Confirmed stale so far:

| Comment claims | Reality |
|---|---|
| **Arclight Phoenix** — "graveyard recursion omitted" | Fully wired (`FromYourGraveyard` begin-combat trigger gated on 3+ I/S). Stale first comment block. |
| **Silversmote Ghoul** — "returns ALL graveyard creatures" | Code uses `Selector::This` → returns only itself, which is *correct*. |
| **Griselbrand** — "Stub: vanilla 7/7" | Draw-7/pay-7-life is actually wired. |

Items below marked **✓** were code-verified; unmarked HIGH items are
doc-derived — confirm before acting.

---

## Structural dead capabilities (authoritative — from pass 1)

**Dead abilities are now a suite gate.** `crabomination_tests`
`core_rules::structural_audit::no_shipped_card_has_a_dead_ability` asserts
over the whole catalog that no card ships a triggered / activated / loyalty
ability whose effect resolves to nothing, so that half of pass 1 can't
regress silently and doesn't need a triage table here any more. The walker
lives in `crabomination::audit` — one copy, shared by both audit binaries
and the test.

Dead **modes** stay out of the gate and still want human triage: a `Noop`
arm is also the idiom for a deliberate "you may … (or decline)" option. Run
`cargo run -p crabomination --bin audit_incomplete -- --structural-only`
for the current list.

| Card | Location | Verdict |
|---|---|---|
| Sublime Epiphany ✓ | stx/extras_02.rs:668 | **Fixed.** All five modes now real: mode 1 → `Effect::CounterAbility`, mode 3 → `Effect::CreateTokenCopyOf`. |
| Elite Interceptor ✓ | sos/mdfcs.rs:181 | **Not a gap.** Arm #2 (`Noop`) is the deliberate "decline" half of "you may tap or untap"; the draw is unconditional. |

Closed as of the 2026-08-09 re-mine (all three were real, all three fixed at
the helper rather than per card — see the commit):

| Card | Was | Fix |
|---|---|---|
| Magosi, the Waterveil | empty ETB trigger | `tapped_etb_land` no longer emits `etb(Noop)` |
| Oran-Rief, the Vastwood | empty ETB trigger | same helper |
| Annie Joins Up | empty "legendary creature enters" trigger | `joins_up`'s `ongoing` is now `Option<TriggeredAbility>`; Annie's second ability is static |
| Circling Vultures | flagged, **not a bug** | the auditor's cost-only carve-out now covers the five self-moving costs, not just `sac_cost` |

> Note: an earlier manual pass mislabeled the Sublime Epiphany finding as a
> card called "Persist" — the structural auditor is the source of truth.

### The other direction — a shipped card whose ability the *engine* drops

Both audit binaries look **inside** one card's effect tree, so neither can see
the failure where the tree is well-formed and the engine has nothing to do
with it: an exhaustive `match` is satisfied by an `A | B | C => {}` arm, so a
variant can be on shipped cards, type-check everywhere, resolve without a
panic, and do nothing. `scripts/audit_variant_coverage.py` asks that question
by cross-referencing each capability enum against the catalog and the engine,
with the no-op arms **discovered** rather than hardcoded (the layer pass's
"these statics are not continuous effects" arm alone is 780 lines).

**Reading at 2026-08-27 — zero.** Over `StaticEffect` (471 variants), `Effect`
(987) and `Keyword` (237): **no variant that shipped cards use lacks an engine
arm outside a no-op**, including all 441 statics the layer pass explicitly
declines to turn into continuous effects. The filter is cheap (~40 s, no
build) and it gates on this half only.

**One dead primitive falls out of the other direction** — an implemented
effect nothing constructs, i.e. capability waiting for the card that wanted
it, at no engine cost. (`ExileTopAndMayCastUpToMv` was one of three and is
constructed now; `AddRadCounters` was the second and got its cards
2026-09-13.)

| Primitive | Resolver | The card shape it is for |
|---|---|---|
| `Effect::GrantCastBackFromGraveyard { what }` | `effects/mod.rs` | "you may cast it from your graveyard" — ⚠ **no printed card prints this**; the row below says why the lane stays anyway |
| `Effect::LockSpellsAfterGrantedCast { what }` | `effects/mod.rs` | the granted cast's "then you can't cast spells this turn" rider |
| `Effect::DestroyWithinTotalManaValue { filter, cap }` | `effects/mod.rs` | "destroy any number of target … with total mana value N or less" |
| `Effect::EnlistThen { then }` | `effects/mod.rs` | "if it enlisted, …" |
| `Effect::RevealOpponentTopPutOntoBattlefield { count, filter }` | `effects/mod.rs` | "reveal the top N of target opponent's library; put a [filter] onto the battlefield under your control" |

**Reading at 2026-10-08 (ninth Commander run):** structural pass 0 over
25,679 cards (three reviewed empties: Braids, Elite Interceptor, Hullbreaker
Horror); `audit_variant_coverage.py`: 0 dead capabilities, **5** dead
primitives (the table). None is a shipped card's gap; each waits for a card
or a deletion.

**Closed 2026-09-13:** `Effect::AddRadCounters { who, amount }` — Nuclear
Fallout (`decks::recent329`) plus `sets::pip`'s Contaminated Drink, Glowing One
and Feral Ghoul. The CR 728.2 turn-based action had been implemented and
`core_rules`-tested the whole time with nothing to drive it. Both sessions
working this branch picked Nuclear Fallout off the same audit row the same day;
the duplicate was dropped at the rebase.

**Check the encoding caution in TODO before adding a card for one**: whether a
new catalog entry moves `Vocab` decides whether it invalidates the trained
nets, and that question is not answered here.

### The same direction again, found 2026-09-17 — a *leaf* the engine drops

`audit_variant_coverage.py` asks whether a `Keyword` variant has an engine
arm. It cannot ask whether the arm's **argument** is one the arm can read:
`Keyword::CantBeBlockedBy` / `CantBeBlockedExceptBy` carry a
`SelectionRequirement`, and `blocker_matches_block_filter` (`game/mod.rs`) is
a third hand-written walker over that enum whose `_` arm answers `false`. It
is state-free on purpose — it runs inside `blocker_pair_block`'s
(blocker x attacker) loop, PERF `(-333)` — so a leaf that needs the board
silently drops. **And `false` is not conservative in both directions:** under
`CantBeBlockedExceptBy` it makes the attacker unblockable, under
`CantBeBlockedBy` it kills the restriction.

Now a suite gate: `core_rules::cr_rules::audit_block_restriction_filters_use_
leaves_the_block_walker_handles` walks every factory's serialized definition
(printed keywords and granted ones alike), pulls every block filter out of it
and asserts each leaf is one the walker handles or a named exception. ✅ **ZERO
exceptions as of 2026-09-17, out of 30 filters** — the audit's `KNOWN_DEAD`
list is empty and the test fails if a line is added back without a card to
carry it.

The one entry it held, Temple Thief's `IsEnchanted`, is fixed: CR 303.4 is a
board fact, so it is a **parameter** (`blocker_enchanted`) threaded through
`can_block_attacker_computed`, answered once per *blocker* rather than per
(blocker, attacker) pair, and behind `attachment_in_scope()` so a board with
nothing attached pays a fold read. 📐 **The useful half is the shape, not the
card**: a state-free walker that needs one board fact takes it as an argument
from the caller that already holds `&GameState` — and the same commit made
`GameState::permanent_is_enchanted` the single oracle, which the requirement
walker's two `IsEnchanted` leaves now call instead of open-coding the same
`battlefield.iter().any(..)` a third and fourth time.

---

## Missing-primitive buckets (the engineering view)

Fix the primitive → fix the whole cluster.

### 1. No multi-target / "up to N targets" / "divided as you choose" prompt
**Solved** via `Effect::ApplyToTargets` (up to N), `Effect::DealDamageDivided`
(divide as you choose), and `Effect::DealDamageDividedEvenly` + per-extra-target
cast tax (Fireball). Return to Dust ✅ (real instant, main-phase-gated 2nd
target), Rag Dealer ✅ (single-graveyard lock), Skullsnatcher ✅ (that player's
graveyard), Pull from the Grave / Rabid Attack ✅ (were stale rows), Yosei ✅
(`SlotGroups` + `SameControllerAsTargetSlot(0)`, 2026-10-23).

### 2. "Choose two of four" modal selection — ✅ closed 2026-09-28
Spells choose their modes as they are cast (`ChooseModesCast`, CR 700.2a): 23
former resolution-time `ChooseN` spells moved (Kolaghan's / Kozilek's / Austere
/ Cryptic / Lorehold Command, Sublime Epiphany, …), the Will cycle and the
Inscriptions via `CardDefinition::modes_widen`. `ChooseN` is left on modal
*triggers* — whose modes are chosen as they go on the stack since 2026-11-29
(CR 700.2b, `game/multimode_trigger.rs`) — and on Steal the Show (the SOS
pool's two-seat bot is single-mode); Gix's Command moved 2026-11-29.

### 3. MDFC back faces — **mechanism is fully wired** (`back_face` + `GameAction::CastSpellBack`/`PlayLandBack`; 71 cards use it)
The "engine-wide ⏳" notes on these were stale. Status:
- ✅ **Pestilent Cauldron // Restorative Burst** — back attached; from-hand back-cast test. ⚠ It has **no** transform-cast-from-graveyard rider — the row below says why the claim that used to stand here was wrong on both halves.
- ✅ **Wandering Archaic // Explore the Vastlands** — back wired (`{4}` → add 6 colorless, gain 3 life) + test.
- ✅ **Selfless Glyphweaver // Deadly Vanity** — back wired via new `Effect::EachPlayerKeepsOneSacrificeRest` (each player keeps one creature/PW, sacrifices the rest) + test.
- ✅ **Birgi // Harnfel** — Harnfel back wired ("Discard a card:" → `ExileTopAndGrantMayPlay { 2 }` this turn), cast from hand as an artifact + test.
- 🟡 **transform-and-cast-from-graveyard** — the *mechanism* is wired:
  `GameAction::CastSpellBack` hops a permitted graveyard card into hand for the
  back-face cast pipeline (Muldrotha idiom), gated by a one-shot
  `CardInstance::may_cast_back_from_graveyard` flag that
  `Effect::GrantCastBackFromGraveyard` sets. **No card grants it**, and the
  claim that used to stand here — "Pestilent Cauldron's sac ability grants it;
  Restorative Burst is then castable from the graveyard" — is wrong on both
  halves: the real Cauldron's third ability is `{4}, {T}: Exile four target
  cards from a single graveyard. Draw a card.` (checked against the oracle
  cache, 2026-08-28), it has no sacrifice cost and no rider, and the shipped
  definition matches the oracle exactly. `GrantCastBackFromGraveyard` is a
  **dead primitive** in `audit_variant_coverage.py`'s table below, which is how
  this was caught — a tracker row asserting a construction the filter says does
  not exist.

### 4. No "controller-of-target" / "that player" actor (forces each-opponent / you)
**The primitive shipped long ago** (`PlayerRef::ControllerOf`, `OwnerOf`,
`OwnerOfMoved`, and a plain `TargetFiltered { filter: Player }` slot); what was
left here were rows nobody had re-read against the code.

~~Generous Gift~~ ✅ · ~~Hellrider~~ ✅ (now `Attacks/YourControl` →
`DealDamage { DefendingPlayer, 1 }`; was `SelfSource` → `EachOpponent`, doubly
wrong) · ~~Harsh Annotation~~ ✅ — **the row was stale**, it has used
`ControllerOf(Target(0))` for the token since it was written ·
~~Kemuri-Onna~~ ✅ (2026-08-29) — the ETB was `Discard { EachOpponent }` under a
comment calling that "the only sensible target"; CR 115.1 says it is a target
slot, and the bounce now goes to `OwnerOfMoved` rather than `You` ·
~~Channeled Force~~ ✅ (2026-08-29) — **not this bucket at all: the whole card
was invented.** It shipped as a Sorcery whose effect was "the chosen player
draws the difference between the two chosen players' hand sizes", with no
additional cost and no damage clause. The real card is an Instant, "as an
additional cost discard X cards; target player draws X; deal X to up to one
target creature or planeswalker" — rebuilt on `AdditionalCastCost::
DiscardXFromCost`, the shape Sickening Dreams and Firestorm already use, and
the test that locked in the invented text is replaced.

~~several CHK Ninjas~~ ✅ (2026-08-29) — all six re-read against the oracle.
Four were already right (Okiba-Gang and Walker bind the damaged seat as
`PlayerRef::Target(0)`, Skullsnatcher as `ExileUpToNFromGraveyards { of }`,
Higure and Ninja of the Deep Hours are self-scoped). **Two were not:** Throat
Slitter and Mistblade Shinobi filtered "that player controls" as
`ControlledByOpponent`, which agrees in a heads-up game and lets the Ninja
destroy or bounce an *uninvolved* third seat's creature. Both carry
`ControlledByTriggerPlayer` now, and the regression test builds the third seat.

**Still open:** Emeritus of Truce // STP — an **SOS** card, so its definition
*is* its spec (no oracle to arbitrate) and TODO's encoding caution names that
pool; leave it to a run that intends a pool change. **And the
lesson the two closed rows share is a filter for the rest of this file:** a row
here is a claim about code, and three of the five in this bucket were wrong
about it in both directions — one card was already fixed, one was broken
differently than the row said. Re-read the definition against the oracle cache
before working a row; it costs a minute and it changed the answer twice.

### 5. No "first/Nth spell this turn" / "no card drawn this turn" gate (over-triggers)
**Stale** — `Predicate::SpellsCastThisTurn{Equals,AtLeast}` + `EventSpec::
once_per_turn` ship. Frostpyre Arcanist — **this row was about a card that does
not exist**: the shipped body was an invented once-each-turn Magecraft return,
and the printed card is an ETB library tutor with a Giant/Wizard cost reduction
(`audit_oracle_verbs.py`, `search_library` class). Rewritten; the row is moot.
Thalia, Heretic Cathar ✅ (enters-tapped static; never had this gap). The
Quandrix/Prismari rows are fabricated `_b###` synthesized cards — moot.

### 6. No additional-cost-with-life/exile · no Phyrexian mana (riders dropped / folded into resolution)
Mostly **solved**: Deep Analysis ✅ (`PayLife`) · Resurgent Belief ✅ (flashback
gy-exile rider) · Necrotic Fumes ✅ (`ExilePermanent`) · Final Payment ✅
(`SacrificeOrPayLife`) · Mana Vault ✅ (upkeep may-pay-{4} untap + draw-step
burn) · Channel ✅ (real life-for-{C} via the payment funnel). Remaining:
Birthing Pod ({G/P} pip on an activation; Mox Diamond ✅ `EntersOnlyIfPaid`) ·
Vicious Rivalry · **Mechtitan Core** (Shorikai's EDHREC seat): "exile this
and four other artifact creatures and/or Vehicles you control" is a cost; the
Core's own exile is (`exile_self_cost`), the four are exiled as the ability
resolves behind a `condition` that four exist — so a response that removes
one still mints Mechtitan off three. Needs an exile-other-permanents cost
beside `sac_other_filter`. · ✅ **Firebender Ascension**'s quest-counter
copy ships (`Keyword::AttackTriggerQuestCopy`, `game/quest_copy.rs`; firebending
now uses the stack, CR 605.1b). An equipment-granted attack trigger the attack
commit sources off the Equipment does not count as the creature's.

### 7. Whole keyword mechanics unmodeled (each = a cluster)
- **Learn** → modeled as Draw 1 (Reduce // Rubble, Mascot Interpretation, the Lessons cycle, Quandrix Field Trip).
- **Delve** → cast at full cost (Tasigur, Magmatic Sinkhole).
- **Splice onto Arcane** → omitted (Desperate Ritual).
- **Awaken / sac-Spawn alt-cast** → omitted (Birthing Hulk, Hand of Emrakul, OGW Eldrazi).
- **Channel land cost-reductions / land-search** → dropped (decks/lands.rs cluster).
- **Wish (cast from outside the game)** → omitted (Spawnsire of Ulamog).

### 8. No copy-token / "you may choose new targets on the copy" primitive
Quandrix Snapcaster · Prismari Maestro · Echocasting Symposium · Lorehold Tomb Robber ·
Prismari, the Inspiration · Mirror Image (legendary-strip).

### 9. No type/color rewrite on existing permanents (layers 4–5)
**Largely solved** — `Effect::BecomeCreatureType` (one-shot layer-4 set-types) +
`EquipBonus.set_creature_types`/`set_land_types`/`set_card_types`/`set_colors`
+ the CR 613.8 type-lord recompute now ship the "becomes a [color] [type]"
family (Turn to Frog, Snakeform, Polymorphist's Jest, Frogify, Darksteel
Mutation, Witness Protection, Song of the Dryads, Imprisoned in the Moon).
~~Kasmina's Transmutation~~ ✅ (now its real Aura). Remaining: Fractalize ·
Lorehold Reclamation (Spirit-typing) · Fractal-token color/type riders ·
type-gated `CardMatch` lords.

### 10. "Rest on bottom of library" approximated as "leave on top" / "to graveyard"
**Stale as written** — `LookPickToHand { rest_to_graveyard: false }` already
bottoms the rest. Augur of Bolas ✅ and Sea Gate Oracle ✅ verified.

**But the spot-check found a different defect underneath it, and it was a
class of 41** (2026-08-29). The rest reaches the bottom; it reaches it **in the
order it was revealed**. `LookPick::rest_bottom_random` is what shuffles the
batch, it is `false` by default, and 38 of the catalog's 135 `LookPick` cards
print "…on the bottom of your library in a random order" without it — Memory
Deluge, Vivien Reid, Ellywick Tumblestrum, Narset, Militia Bugler, Carth the
Lion and 32 more. Three had it and should not (Sleight of Hand and Stress Dream
bottom exactly one card, so the shuffle is a no-op that still draws game RNG;
Flow State prints "in any order", which is a choice, not chance). All 41 fixed.

**Why it matters more here than on paper:** the player has just seen those
cards, so a deterministic bottom leaves their order as known information in
the state the encoder observes, and a self-play net can learn it. The printed
rule exists to destroy exactly that information.

`scripts/audit_bottom_random.py` keeps it closed — it cross-references each
factory's `name:` against the committed scryfall cache in both directions;
129 checked, 0 findings. Geometer's Arthropod and Conjurer's Bauble were the
two spot-check rows that came back clean (Bauble's "up to one **target**
card" is a `Selector::one_of` chosen card rather than a target slot, which is
the Kemuri-Onna shape in bucket 4 and is left as the one open residual here);
Paradox Surveyor was one of the 38.

---

## Commander format staples — the provenance pair, complete

Path of Ancestry and Opal Palace both ship on CR 106.6 mana provenance
(`SpendRestriction::is_rider`, the riders `CommanderTypeScry` /
`CommanderCastCounters`), CR 106.6a's per-mana count included:
`PaymentSideEffects::spent_restrictions` carries `(restriction, pips)`, so two
rider pips on one cast are two scry triggers and two counters-per-cast, which
is what the 2020-11-10 Mana Reflection rulings on both cards say. Nothing is
rounded off; no row here.

## Duel-pool cards read against their own rulings (2026-12-26, two-hundred-thirty-eighth) — what the fixes left

916 frozen cards that had rulings of their own; ~70 wrong, 66 put right (`commander_texts.rs`, tests `core_rules::frozen_rulings`). Open:

- 🟡 **Reality Smasher**: ward that hears abilities too. Wants a trigger whose effect can name the spell that targeted it.
- 🟡 **Adeline, Resplendent Cathar**: the token attacks the opponent, never a planeswalker of theirs.
- 🟡 **Sylvan Library**: "drawn this turn" is the last cards of the hand, not the cards drawn.
- 🟡 **Comeuppance**: guards the planeswalkers there as it resolves, not a later one.

### Seated cards, second reading (450 with the longest rulings, 2026-12-26)

~95 wrong; about 60 put right (tests `recent_b::seated_rulings`). Open, each needing more than a swap:

- 🟡 **A choice nobody is asked for**: Panglacial Wurm (a person, mid-search);
  Silent Hallcreeper (mode and target as the trigger goes on the stack);
  Alms Collector ×2; Debt of Loyalty (which shield).
- 🟡 **A trigger or permission that is a flag**: Timothar ×2 with a token doubler;
  Fealty to the Realm.
- 🟡 **Order and timing**: Tempt with Mayhem; Zndrsplt's Judgment and Divergent
  Transformations (all choose, then all act, active player first); Stridehangar Automaton (its Thopter shares no rider);
  Feather, the Redeemed and flashback.
- 🟡 **Copies**: Muddle (myriad once a copy);
  Catch of the Day; Mindlink Mech crewed by a land; "this ability" of a Clone of Volrath; Skullbriar under Humility.
- 🟡 **The rest**: Takklemaggot with no host; Necrotic Plague (a target, not a choice); Refraction Trap (the Trap is the source); Firesong and Sunspeaker (one
  trigger a life gain); Case of the Burning Masks and blinked sources; Conspiracy Unraveler outside the hand; Dark Impostor and noncreature cards; Wicker
  Picker ×2; Ice Cauldron and Illusionary Mask under a cost reduction; Warp World's Auras; The Masamune and emblems;
  Celestial Mantle moved in response; Mechanized Production with its artifact gone; Adagia copying an Aura with no host.

### Unseated cards, fifth reading (ranks 660-1355 by rulings length; 2026-12-26)

- 🟡 **Stolen**: Stalking Leonin (the choice is the first controller's). **Per source**: Goblin Artisans, Lazier Goblin's motivate.
- 🟡 **Dice**: Chicken à la King hears d6s only.

### Seated and unseated cards, fourth reading (seated ranks 2500-9885, the 660 longest unseated; 2026-12-26)

- 🟡 **A choice nobody is asked for**: Vault 21, Shadrix's
  modes, Quina-type riders per event.
- 🟡 **Missing primitive**: Takklemaggot with nothing to enchant, Spawnsire of Ulamog's {20}, Louvaq's "modified", Sovereign's Realm, Glamer Spinners' host for all of them, Regicide's color as a target restriction, Sundering Stroke-shaped divisions
  with two totals (Shatterskull Smashing).
- 🟡 **Look-back**: Alpha Brawl in a duel (one exchange at a time), Blaze Commando per "deals".
- 🟡 **Small**: Glarecaster's two halves are two charges; Sage of Hours below five; Court of Locthwain; Mysterious Stranger may name fewer;
  Barret with no Equipment.

### Seated cards, third reading (ranks 450-2500 by rulings length, 2026-12-26)

About one in twenty wrong; most put right (tests `recent_b::seated_rulings_{b..d}`). Open, each needing more than a swap:

- 🟡 **A choice nobody is asked for**: Raubahn (no Equipment).
- 🟡 **A permission or trigger that is a flag**: Whispersteel Dagger (creatures that arrive later); Court of Locthwain (free until end of turn, not in the upkeep); Grip of Chaos (uses the stack); Gilanra and Forger's Foundry (the mana's own trigger).
- 🟡 **Exactly how many**: V.A.T.S. (toughness equal again as it resolves).
- 🟡 **Look-back and simultaneity**: Laelia (each card of a cascade);
  All Will Be One (one trigger a player for a combat's toxic); Dance of Many ×2; Fortune gone before end of combat (its saddler still blinks).
- 🟡 **The rest**: Secret Arcade and permanent spells; Chandra, Hope's Beacon and Adventure cards, Bilbo's Adventure half; Tyvar the Bellicose and mana abilities without {T};
  Ral Zarek's uncalled flips; Abstruse Appropriation ({C} only); Jester's Scepter; Land Equilibrium when an opponent's effect puts the land; Stalking Leonin stolen;
  Night Shift of the Living Dead ×2.

## Pod-deck cards read against their oracle (2026-09-26) — what the fixes left

`audit_incomplete` intersected with `pod/decks.rs`, each flagged body read
against Scryfall. Fixed in the same pass (tests in `modern/dropped_riders.rs`):
Etali, Primal Storm; Puresteel Paladin; Colossus Hammer; Terror of the Peaks;
Hagra Mauling; Plaguecrafter; Angelic Destiny; Legion Warboss; Veyran;
Shalai; Howling Mine; Claim Jumper; Ophiomancer; Smuggler's Copter; Magda;
Nahiri, the Harbinger; Kari Zev; Marionette Master; Bloodthirsty Adversary;
Aura of Silence; Compulsive Research; Mask of Griselbrand; Cankerbloom;
Bitter Triumph; Ursine Monstrosity; Finale of Devastation; Teferi's
Protection; Comeuppance; Decree of Justice; Experiment Twelve; Guardian
Project; Pteramander; Mobilized District; Dragonkin Berserker; Voracious Fell Beast; Lethal Scheme;
Circuitous Route; Augur of Autumn; Imprisoned in the Moon; Serra Avenger;
Smoke; Sylvan Library ("drawn this turn" read as the hand's tail — see
`Effect::PayLifeOrPutBackDrawnThisTurn`); Master Biomancer's Mutant rider; Compulsive Research's target player;
Ajani's Chosen's Aura move (offered for an Aura on your own creature only);
Comeuppance's reflection; Conduit of Worlds' {T} cast (cast as it resolves, per
its ruling, since `01BaSouG`); Deep Analysis' target
player; Mishra's Factory's pump; Astrologian's Planisphere's third draw;
Fiery Justice's life (a targeted opponent since `SlotGroups`).

Read and left open: none. Telling Time, Zack Fair, Waste Management and
Quandrix Command's "target player" (a player slot inside the modal cast, as
Maestros Confluence's goad) since done.

## Oracle-vs-definition scans (2026-09-27, session `01J1Ud7u`) — what the fixes left

~45 cards fixed from `dump_cards --grep` / `--shape` scans (TODO's Commander
NEXT item 13 lists them); residuals the scans surfaced but did not close:

| Card | Residual | Why |
|---|---|---|
| Chevill, Bane of Monsters | "a permanent an opponent controls" dies is read as any permanent with a bounty counter | bounty counters only go on opponents' permanents, so it differs only after a control change |

## Oracle-vs-definition scans (2026-09-28, session `01BA6uAJ`) — what the fixes left

| Card | Residual | Why |
|---|---|---|
| Nesting Dragon, Clown Extruder | the Dragon Egg / Clown Robot tokens lack Egg / Clown | neither is a `CreatureType`; adding one touches the observation vocabulary (`audit_token_types.py` allowlist) |

## Resolution-time picks handed to the player (2026-10-02) — what the fixes left

"Choose a card / a permanent" made on resolution (CR 608.2d) was a `Take` /
`TakeGreatestPower` / `TakeGreatestManaValue` engine pick on ~25 pod cards;
they now go through `shortcut::choose_one_then` (`Effect::ChooseOneAmong`,
whose headless default is the best pick for a gain and the least for a harm
on your own things). Fixed: God-Pharaoh's Gift, The Mending of Dominaria
(its "may" too), Path of the Schemer, Soul of Windgrace, Prototype Portal,
Obscura Confluence (the target player chooses), Nahiri, the Lithomancer
(+2 and −2, with their "may"), Zara, Ugin's Mastery, Armed and Armored,
Desecrator Hag (only the cards tied for greatest power — `PowerAbove` now
reads a card's printed power), Sanwell, Mission Briefing, Idris, Currency
Converter, Journey to the Lost City, Astarion's Thirst, This Is How It Ends
(the facing player picks), The War Games, Kefnet the Mindful, Scarlet Witch,
West Coast Expansion, Desecrate Reality, Wreck and Rebuild (its "may" too),
Fugitive of the Judoon (two picks in turn), Infernal Offering (each player
returns their own pick; its "choose an opponent" was already asked — the
residual note was stale), and per player inside a `ForEach`: Summon: Esper
Valigarmanda, The Weaver King, Valki. **`Effect::MaySacrifice` asks which
permanent** (CR 701.21a) — 82 cards; the source stays a last resort and a
headless seat keeps the weakest-first pick.

Multi-card picks: `Effect::ChooseSomeAmong` (`shortcut::choose_some_then`,
exactly N or up to N) — Haunting Voyage's "up to two", Insatiable
Frugivore's three each loop. Left on the same scan: Foreboding
Steamboat, Neyam Shai Murad's "that player chooses". (Dawnbreak Reclaimer's
two choosers and `Effect::ExileFromGraveyard`'s per-player pick are asked
since `01VKHeZo`.)

## Oracle-vs-definition scans (2026-09-28, session `01WRiz7c`) — what the fixes left

Scans: `audit_copy_except.py`, `audit_nontoken.py`, `audit_control_duration.py`,
`audit_return_controller.py`, `audit_other_and_side.py`, `audit_missing_static.py`
(all exploratory; the pod-scoped rows are fixed or listed here).

| Card | Residual | Why |
|---|---|---|
| Sunscourge Champion | eternalize's "Discard a card" additional cost isn't paid | the `eternalize` shortcut carries a mana cost only |

## The pod-deck `audit_incomplete` rows (2026-09-26, session `0199ZAiL`)

`audit_incomplete`'s comment scan intersected with the 183 pod decks gave 153
rows. Read against their bodies: **37 docs were stale** (the body already did
what the doc said was missing — rewritten, among them Ponder, Chain Lightning,
Jeska's Will, Kodama's Reach, Ephemerate), **11 were substring false
positives** (Indomitable / Brontodon / Oversimplify — the audit now matches a
marker only at a word start), and **104 are real**: the audit's output is the
list, each doc names its gap. One was a body bug and is fixed (Expressive
Iteration bottomed an unseen card). Whole catalog: 841 → 795 rows.

## Commander additions of session `01WRuXc5bu` (2026-12-22) — the approximations named

| Card | Gap |
| --- | --- |
| 🟡 The Holodeck | The "from outside the game" half offers no sideboard card in formats that have one. Exact in Commander, which has none (CR 903.5f, 903.11). |

## Commander additions of session `01Jywzky` (2026-10-21) — the approximations named

Open 🟡 rows (each card plays; the clause named is approximated):

| Card | Gap |
| --- | --- |

## Commander additions of session `01NkAE5B` (2026-10-20) — the approximations named

Open 🟡 rows (each card plays; the clause named is approximated):

| Card | Gap |
| --- | --- |
| 🟡 Animate Artifact | "As long as enchanted artifact isn't a creature" reads the host's **printed** card; an artifact animated by another effect (a crewed Vehicle) still gets MV/MV (the CR 613.8 dependency is not modeled). |

## Commander additions of session `015BCEt5` (2026-09-26) — the approximations named

`decks::cmdr_top1000` and `decks::cmdr_legends` add 27 COMMANDER_BACKLOG cards
on existing primitives. What each rounds off:

| Card | Approximation | What it needs |
|---|---|---|
| Mythos of Illuna | the {R}{G} fight runs inside the spell, not as the token's own ETB trigger — no window to respond between entry and fight | a token copy carrying a granted triggered ability |
| Najeela, the Blade-Blossom | an opponent's Warrior attacking asks the "you may" (its controller gets the token); the headless seat declines | nothing — a strategy choice, noted |

## Inline approximations in seated cards (2026-12-01, `modern_decks` seventeenth)

`audit_incomplete`'s comment pass reads only the doc block above a factory; an
approximation noted *inside* the body (a back face, one ability) was invisible.
Ral, Monsoon Mage — a seated commander — had four on his back face. New pass:
`audit_incomplete -- --inline --seated`. Fixed:

| Card | Was | Printed |
|---|---|---|
| Ral, Leyline Prodigy | base loyalty only; +1 one IS spell this turn; −2 one target, draw always; −8 any card free | +1 loyalty per IS cast this turn; +1 every IS until your next turn; −2 divided among one or two, draw only beside another blue permanent; −8 IS only |
| Nivix, Aerie of the Firemind | any card, until the end of your next turn | IS only, until your next turn |
| Will, Scholar of Frost | +1 mandatory target | up to one |
| Hurkyl's Recall | artifacts target player controls | owns (`Selector::OwnedBy` now names a player slot) |
| Tezzeret the Seeker | +1 untaps one | up to two |
| Sokka / Joshua | discard any number / exactly two | up to two, draw that many |
| Search for Glory | no lifegain | 1 life per {S} spent |
| Kaito, Dancing Shadow | +1 detain (locks abilities) | can't attack or block |
| Nahiri, the Unforgiving | 0 had no MV cap | MV less than her loyalty (`ManaValueLessThanCountersOnSource`) |
| Cloud, Ex-SOLDIER | ETB attach mandatory | up to one |
| Domri Rade | +1 bottomed a non-creature | it stays on top (`LookPick::rest_on_top`) |
| Kusari-Gama | splash spared a second blocker | each other creature that player controls |
| Multiple Choice | X=2 bounced for every opponent (`EachOpponent`) | one chosen player (`HostileOpponent`) |

Residue (open):
- 🟡 **Zaffai and the Tempests** — the free IS cast is pre-picked at your first main. `ZeroAlternativeCostOncePerYourTurn { IS }` is the fix, but Zaffai is in the SOS pool (frozen for nets).
- 🟡 **Jadzi, Steward of Fate** — Oracle's Gift counters only the new Fractals; in the cube pool (frozen).

**"Up to one target" shipped as a required target** (CR 601.2c; oracle scan over seated cards, 37 rows).
`OptionalTargets { min: 0 }` lets a seat name no target, and lets the bot's pickers decline a hostile slot with only
its own side legal (`declines_own_side_pick`) or a fight it can't win (`fight_pick`). Wrapped: Kogla (test
`recent_a::cmdr_frodo::kogla_declines_a_fight_it_would_lose`), Mischievous Pup,
Stickytongue Sentinel, Nurturing Pixie, Meldweb Curator, Courier Bat, Earth Kingdom Jailer, Unctus's Retrofitter,
Skyskipper Duo, Shimmerwing Chimera, Azure Beastbinder; then (nineteenth run) Bespoke Battlegarb, Blacksmith's
Talent (slot 1), Bloodbat Summoner, Clement, Ifrit (Clive's chapter I fight), Ghostly Keybearer, Host of the Hereafter,
Living Lectern (now activates with no other creature), Oko the Ringleader (hexproof only with a copy), Protective
Parents, Salvation Engine, Salvation Swan, The Triumph of Anax (slot 1), Veteran Ice Climber, Torgaar, and Chandra,
Pyromaster's +1 (slot 1, now "that player's" creature — the +1 couldn't activate on an empty board). Reviewed and left
(`audit_up_to_one.py` `REVIEWED`): Earth Rumble, Finale of Promise, Grub, Yangchen, Yuna, Relic Crush; 🟡 The Myriad
Pools stays required (cube pool, frozen). Kept required on purpose: Dreamdew Entrancer and Diregraf Scavenger —
their own-side target is the payoff (draw two; the drain), and the optional slot's generic picker would spare it. Rerun: the oracle "up to one (other )?target" vs a body with no
`OptionalTargets` / `min_targets: 0`, seated idents, vocab cards excluded.

## "Tied for least / greatest — X chooses" (2026-12-11, `modern_decks` seventy-first)

Selectors that broke a printed tie by battlefield order (`LeastPowerAmongAll`, `LeastToughnessAmongAll`,
`LeastToughnessYouControl` — all removed) are `R::HasLeastPowerAmong` / `HasLeastToughnessAmong` (ties pass) under
`choose_one_then`. Fixed:

| Card | Was | Printed |
|---|---|---|
| Drop of Honey, Porphyry Nodes, Purging Scythe | first tied creature | you choose; Nodes' sacrifice is a state trigger |
| Bounce Chamber | least toughness among all, then filtered (your 1/1 blanked it) | among creatures you don't control |
| Every bolster (`bolster` / `bolster_value` / `bolster_then`; Dragonscale General, Optimus Prime, Sandsteppe War Riders) | first tied creature | CR 701.39a: you choose |
| Tariff | last tied creature | the billed player chooses |
| Discovery // Dispersal | last tied permanent | that opponent chooses |
| Mirkwood Trapper | their greatest-power attacker | that player chooses any attacker |
| Midnight Crusader Shuttle | their greatest-power creature | a creature of your choice |
| Every villainous choice (CR 701.55a) | the harm estimate, never asked | a UI / scripted chooser is asked; headless seats keep the estimate |

~~Galactus (an opponent tied for most life — earliest seat)~~ (seventy-fourth:
`Effect::ChooseOpponentWithMostLifeThen`, + The Black Gate, The Master, Gallifrey's End; picked at beginning of combat). Frozen (cube): Triumph of
Gerrard (I–III are "target creature you control with the greatest power", shipped untargeted on
`GreatestPowerYouControl`), Elite Spellbinder / Zero, Incorporeal Sensate ("you may exile" is forced — shared arm).

## The rulings passes over the pod seats (2026-12-03..08, ranks 451-23265)

Every seated card was read against its rulings; the record is `git show 6736ea3b:INCOMPLETE_CARDS.md`. All ~170 leftover rows were
read against the code on 2026-12-27: the frozen ones are in `commander_texts.rs`, nearly all the rest were already fixed. Open:

- 🟡 **Confusion in the Ranks**: the permanent is picked on resolution, not targeted.
- 🟡 **Exotic Pets**: the counters go round-robin over the two Fish, not where you say.
- 🟡 **Battle for Bretagard** III copies one of each name: no pick among same-named tokens, nor a decline.

## "Returns … with a counter on it" placed after entry (CR 122.6 / 614.1c)

Fixed 2026-10-23: 27 cards that moved a card onto the battlefield and then put
the counter on `LastMoved` now stamp it first (`Effect::SpellEntersWithCounters`
ahead of the `Move`), so it enters with it — Shilgengar, Queen's Bay Paladin,
Graceful Restoration, Battle of Hoover Dam and the rest. Still placed after
entry, because the moved card is chosen *by* the move (a search or a pick):

| Card | Mover |
|---|---|
| Cauldron's Gift | `MoveChosen` |
| Vision Quest | `SearchZones` |
| Magmatic Hellkite | the land search |
| The War in Heaven | its chapter's pick |
| Emperor of Bones | `SeparatedPile` |
| Sothera, the Supervoid | `Take` over its exile |

## Multiplayer wording — the N-seat audit, and what it still misses

Every implemented card whose oracle says "each opponent" was read against its
body for a fan-out ref. Adeline, Resplendent Cathar was fixed with
`Effect::ForEachOpponent` and Esper Sentinel with a per-caster count.

✅ **Per-opponent *targeting* is closed.** The eight cards that read "for each
opponent, [verb] up to one target X that player controls" — the five
Primordials, Grasp of Fate, Omega Heartless Evolution and Tempted by the Oriq
— now carry `Effect::ForEachOpponentTarget` (CR 601.2c): at most one target
per controller, at most one per opponent, chosen as the spell or ability goes
on the stack. It is a constraint on the chosen set rather than one target slot
per opponent, because a slot is declared statically by the card literal and
"one per opponent" is a count only the game knows.

⚠ **What it rounds off**, both minor and both documented at the variant:
- "Up to one" is what seven of the eight print, so the optional slot is
  faithful. Sylvan Primordial's clause is *mandatory* per opponent and could
  in principle be declined here; its targets are pure upside, so no real seat
  does.
- Sylvan's "for each permanent destroyed this way, search your library for a
  Forest" fires once per *target* rather than once per permanent that actually
  died, so an indestructible or regenerated target still fetches.

### The `each_opponent` audit's standing residuals

`scripts/audit_each_opponent.py` is the sweep in a script: every implemented
card's printed text read for a clause that names opponents as the *recipients*
of an effect, its factory body (plus the same-file helpers and
`effect::shortcut`) read for a fan-out reference. Trigger *timing* ("at the
beginning of each opponent's upkeep") is excluded — the event system already
fires once per such step. **Seven survivors as of 2026-09-18**, none of them a
plain missing fan-out:

| Card | Residual |
|---|---|
| Damping Engine | the whole "controls more permanents than each other player" lock, plus its sacrifice-to-ignore rider. |
| Grim Reminder | not a gap — `Effect::SearchRevealPunishSameNameCasters` is the per-opponent walk, under a name the regex can't see. |

Two residuals the CR 603.2c batch ratchet
(`catalog_registration::every_batched_damage_trigger_fires_once_a_batch`) signs
off by name rather than fixes, both filed here:

| Card | Residual |
| --- | --- |

## Cultural Exchange's two player slots (2026-09-20)

✅ Closed 2026-12-23: `Effect::ExchangeCreaturesBetween` (two target players, any number for as many, all or nothing).

"Choose any number of creatures **target player** controls. Choose the same
number of creatures **another target player** controls. Those players exchange
control of those creatures." Modelled as `ExchangeControlChoosing` between
**you** and an opponent, so there are no two player slots at all and the
printed "another" has nowhere to hang.

⚠ **The narrowing has teeth at N seats**: the printed card can swap two
*opponents'* creatures, handing one of them a board it never had, and this
cannot. In a duel the two readings coincide. Allowlisted in
`audit_another_target` with that reason rather than silently passing.

## The "defending player" class (2026-09-20) — closed, with two named references and one residual

32 cards print a clause that selects a permanent "defending player controls";
all are on `SelectionRequirement::ControlledByDefendingPlayer` now.
`scripts/audit_defending_player.py` gates it. Two rows answer the seat by a
**different, equally exact reference** rather than by the atom, and both are
allowlisted with the reason:

- **Tromokratis** — "can't be blocked unless all creatures defending player
  controls block it" is `Keyword::CantBeBlockedUnlessAllBlock`, and CR
  509.1b's loop in `combat.rs` scopes it with `defender_for(atk.target)`,
  per attack. Exact at any seat count.
- **Kusari-Gama** — its `DealsCombatDamageToCreature` body resolves *after*
  the combat teardown, so no attack record is left to read the seat from.
  The trigger binds the damaged **blocker** as slot 0 and that creature's
  controller is the defending player by definition.

⚠ **One residual, unrelated to the seat.** Kusari-Gama's "each **other**
creature defending player controls" is approximated as *the non-blocking
ones*, so a second blocker that was not the one damaged is spared where the
printed card splashes onto it. Pre-existing, and orthogonal to this class.

⚠ **Two cards can only be cast during combat and always could have been.**
Yare and Mercadia's Downfall are instants whose only reference is "defending
player", which CR 506.2 defines relative to an attacking creature. With no
attack declared they have no legal target and cannot be cast — correct, and
a change from the previous behaviour, which let them name any opponent's
creature at any time. A combat with **two** different defenders leaves the
clause ambiguous and the filter takes nothing; the printed cards predate
multiplayer templating and the CR gives no tiebreak.

## Non-targeted clauses that still declare a target slot (2026-09-20)

69 non-Aura cards print no "target" anywhere and still carry a
`target_filtered` slot. The **six** where the target provably cannot see what
the clause is about are fixed and gated by
`scripts/audit_resolution_order.py` (a mill or surveil that fills the zone
the same resolution then reaches into). What remains is a census, not a
defect list:

- **The karoo shape** — "when this land enters, return a land you control to
  its owner's hand": Azorius Chancery, Boros Garrison, Dimir Aqueduct,
  Golgari Rot Farm, Gruul Turf, Izzet Boilerworks, Rakdos Carnarium, Selesnya
  Sanctuary, Simic Growth Chamber, plus Kor Skyfisher, Whitemane Lion,
  Species Gorger and the Planeshift gainlands (Fleetfoot Panther, Horned
  Kavu, Lava Zombie, Silver Drake, Shivan Wurm, Sawtooth Loon, …).
- ⚠ **What it rounds off**: the choice is made when the trigger goes on the
  stack rather than on resolution, so it fizzles if the chosen permanent
  leaves in response where the printed trigger would pick another; and a
  permanent with **shroud** cannot be chosen at all, because a target slot
  is a target.
- These are all "a permanent **you control**", so the practical exposure is
  narrow — your own shroud creature, or your own permanent bounced in
  response to your own trigger.

Left as a census on purpose: nothing here is wrong on a still board, and a
ratchet whose rows are not bugs is one nobody closes.

## Exert: the cost is announced, the modal is not (2026-09-20)

CR 508.1g / 701.43d. `GameAction::DeclareAttackersExerting { attacks, exert }`
carries the announcement and `EventKind::Exerted` carries the linked "when you
do", so a creature that attacks without paying gets neither the bonus nor the
skipped untap. All six exert cards are on it.

⚠ **What is left is the ask.** A declaration that does not announce the cost
falls to `exert_pays_off` — take the exert when the linked bonus has a legal
target or needs none — which is a policy, not a choice. A `wants_ui` seat
therefore cannot decline an exert its policy would take, or take one its
policy declines, because no `Decision` is surfaced at declare-attackers time.
The shape for it is a per-attacker ask inside the declaration, and it is the
same gap `DeclareAttackersBanded` has for bands.

💡 The policy is answerable *only because the bonus is linked*: with the old
unconditional `Attacks` trigger there was nothing on the card that said which
trigger the exert was buying.

## Melee is applied off-stack when it is a printed keyword (2026-09-20)

CR 702.121a — "Melee is a **triggered** ability. 'Melee' means 'Whenever this
creature attacks, it gets +1/+1 until end of turn for each opponent you
attacked with a creature this combat.'" The engine has two representations of
it and only one is a trigger:

- `Keyword::Melee` is applied as a **direct pump inside `declare_attackers`**
  (`combat.rs`, next to the exert and Raid bookkeeping) rather than put on the
  stack. Wings of the Guard, Grenzo's Ruffians, Deputized Protester.
- `effect::shortcut::melee()` is the real trigger
  (`Value::OpponentsAttackedThisCombat`), which is what a card that *grants*
  melee has to use. Adriana, Captain of the Guard's second line.

The **size** is the same either way — the count is fixed at declaration and
CR 702.121a's own ruling says it does not matter whether the attackers are
still attacking, still on the battlefield, or still in the game. What the
off-stack half rounds off is that the bonus cannot be responded to, is not
seen by "whenever a player casts a spell or a triggered ability is put onto
the stack" effects, and survives a Stifle. Both halves do stack, which is CR
702.121b ("if a creature has multiple instances of melee, each triggers
separately") — a Wings of the Guard under Adriana gets both, which
`cr_702_121_melee_counts_opponents_and_each_instance_triggers_separately`
pins at 1/1 → 5/5 over two attacked opponents.

⚠ The citation was **702.122** in `effect.rs`, `effect/shortcut.rs` and one
test; 702.122 is *Crew*. Melee is **702.121**. Fixed at the same commit.

## The zone-blind target class (2026-09-20) — closed, with two handed on

`scripts/audit_target_zone.py`. **The filter language has no implicit zone**:
`legal_targets_for_filter` applies the same `SelectionRequirement` to every
zone an effect can reach, so `target_filtered(R::Creature)` on a printed
"target creature card **from your graveyard**" is satisfied by a creature on
the *battlefield* — and `auto_target_for_effect` walks the battlefield first.
27 cards when the audit was written, **0** now (`--gate` fails on any row).

What made it a class rather than a list is that half of it was **invisible in
self-play**: `Effect::prefers_graveyard_target` sends the picker to the
graveyard for a `Move` to your hand, to your battlefield, or to exile, so
those cards mostly did the right thing for the wrong reason and only misfired
when every graveyard was empty. The other half has no such classifier — every
`Move` to a **library**, and every bespoke effect — and misfired always.
Mortuary Mire (a Judith pod-deck land) tucked live creatures; Cremate exiled a
permanent off the battlefield for {B}; Scrabbling Claws, Ghost Vacuum, Ambush
Wolf, Leonin of the Lost Pride and Break Ties were the same shape.

- The filter says the zone with `from_your_graveyard()` /
  `from_any_graveyard()` / `InOpponentGraveyard`, or the effect variant
  carries it in its own name.
- A **mixed** clause ("from the battlefield and/or from graveyards") needs
  `SelectionRequirement::OnBattlefield` for its on-board half; without it that
  half is zone-free and reaches a hand, a library and exile as well. Angel of
  Serenity and Daretti's ultimate are the two.
- **Exile is the same defect and a much rarer wording.** Two rows, and a
  clause can name both zones: Sorceress's Schemes returns "target instant or
  sorcery card from your graveyard **or** exiled card with flashback you
  own", and a body that says the first is not a body that says the second —
  the audit asks for every zone a clause names, not the first.
- Hand and library were measured and are empty.
- An effect whose arm builds its own candidate list out of
  `players[*].graveyard` may be exempted in `RESOLVER_ZONE`, conditioned on the
  arm and re-checked every run. None is today.

⚠ **Two rows were handed to `audit_incomplete`** (Rydia's Summon shipped 2026-10-11; Elrond's mana-ability gap filed the same day and fixed late that day): the clause is not
modelled at all, so there is no filter to correct.

| Card | Residual |
| --- | --- |
| Elrond, Moon-Reader | ✅ fixed 2026-10-11: a `{T}` creature mana ability draws off `TappedForMana`, any other off `AbilityActivated { mana: true }` (`ActivationTrait::ManaWithoutTap`, emitted only for `{T}`-less mana abilities, so no hot-path cost); one shared once-a-turn. |
| Jeska, Thrice Reborn | ✅ fixed 2026-10-28: a prompting seat names each extra slot of a multi-target loyalty ability as it activates (`ResumeContext::LoyaltyExtraTargetPick`, validated like slot 0, CR 115.3 distinct, nothing paid until named — `jeska_minus_x_asks_a_prompting_seat_for_each_extra_target`); a headless seat keeps `auto_extra_targets_for`. (Tasha's +1 fills one card from **each** opponent's graveyard — `tasha_pages_one_card_from_each_opponents_graveyard`, 2026-10-24.) |

Three approximations the fixes left standing, each documented at its variant:

| Card | Residual |
| --- | --- |
| Scrabbling Claws | ✅ targets the **player** (`TargetPlayerThen` + `ExileFromGraveyard { Target(0) }`, CR 115.1) and that player picks the card (`ExileFromGraveyard` asks the exiling seat; the headless pick is the cheapest). |
| Goblin Welder | ✅ fixed 2026-10-26: the graveyard card is slot 1, `InGraveyardOfTargetSlotController(0)` (CR 601.2c), and `WeldArtifacts { a, b }` does nothing unless both are still legal. |
| Ambush Wolf / Angel of Serenity | ✅ closed 2026-10-30: the Wolf's "up to one" is `OptionalTargets { min: 0 }` (declines, never takes its own card) and the Angel is `ApplyToTargets { min_targets: 0 }` with `OtherThanSource`. |

## A layer observation, filed by the card that surfaced it (2026-09-20)

**Cyberdrive Awakener** animates each *noncreature* artifact you control into
a 4/4 with `Effect::BecomeCreature` (not `BecomeCreatureLosingTypes` — the
printed line adds the creature type and keeps the artifact one, which the test
asserts). Its own static, "Other artifact creatures you control have flying",
then does **not** reach the Sol Ring it just animated, although a permanent
that was *printed* an artifact creature does get the keyword.

✅ Closed (thirty-sixth): the animated Sol Ring now flies — pinned by
`cyberdrive_awakener_anthem_reaches_what_it_animated`. The original note:
That is a **layer** question, not a card gap: a
`StaticEffect::GrantKeyword { applies_to: EachPermanent(filter) }` whose
filter names a card type does not see a type another continuous effect added
in layer 4 (CR 613.1d, and the dependency in CR 613.8). Nothing else in the
catalog pairs an animate-all with a type-filtered anthem on the same card, so
this is the first place it shows. The card is complete and its test says both
halves; the interaction is the open item, and it wants a run that can price
re-evaluating `applies_to` against computed characteristics rather than
printed ones.

## The "another target" class (2026-09-20) — closed, with four approximations named

`scripts/audit_another_target.py`, and ENGINE_BACKLOG's fifty-third find.
41 cards print "another target"; the census splits them by where the *other*
object comes from and both columns are now 0.

Four rows are allowlisted on the **source-relative** side with their reasons,
and two of them are real approximations rather than false positives:

| Card | Residual |
| --- | --- |
| Fiendish Panda | ✅ not a gap: the printed filter is "another target **non-Bear** creature card" and the Panda is a Bear Demon, so the type line already excludes it. |
| Atzocan Archer / Nessian Wilds Ravager | 🟡 "may have it fight **another** target creature" is narrowed to "a creature you don't control" **on purpose**. The "may" is answered by `optional_trigger_beneficial`, which takes a body with no self-cost; the picker's last-resort rank then hands a mandatory defender slot the bot's *own* creature on a board with no opposing one. A narrowing never allows an illegal play, which is what this class is about. |

Five are allowlisted on the **slot-relative** side because the two slots
cannot name one object: Pit Fight, Go for Blood's shape, Domri Rade's −2 and
Ulvenwald Tracker are all "you control" against "an opponent controls";
Stiltzkin, Moogle Merchant's slot 0 is a *player*; Comet Storm is one
`ApplyToTargets` instance, where CR 115.3 already forbids the repeat.

⚠ **Four fight cards are approximations in the other direction and stay.**
Domri's −2, Ulvenwald Tracker, Atzocan Archer and Nessian Wilds Ravager all
print "another target creature", which includes one of your own;
`OtherThanTargetSlot(0)` (or `OtherThanSource`) is the faithful filter and
each was tried. **A `Fight` defender slot is classified hostile, so the
picker ranks an own creature last — but "last" is still "picked" on a
mandatory slot with nothing else legal**, so the faithful filter hands the
bot a strictly losing fight on an empty opposing board. A narrowing cannot
make an illegal play; widening here makes a legal bad one. The rules argument
is real and the fix belongs with the bot's fight evaluation, not the filter.

## CR 903.4 color-identity divergences (from the Scryfall audit)

`cr_903_4_computed_color_identity_matches_scryfall` (core_rules /
`catalog_registration.rs`) compares every implemented card's computed identity
against Scryfall's `color_identity`: the rows left are none of them an
identity-walk gap. The list in that test is the
ratchet; this is the engineering view of it.

| Card | Gap | What it needs |
|---|---|---|
| Chittering Host | not a card gap — a colorless meld result; Scryfall gives it its halves' {B}, and it is never a deck's card | nothing |

## The INVENTED-ability columns (2026-09-19) — residuals only

Eleven cards that did something they do not print were rewritten to the
oracle at the forty-fifth find (ENGINE_BACKLOG has the method and the list).
Both auditors read **0** at the closing tip:

```
python3 scripts/audit_invented_may.py      # 0 / 948 bodies with a needle
python3 scripts/audit_invented_trigger.py  # 0 / 4,103 claims, 20 allowed, 0 stale
python3 scripts/audit_invented_rider.py    # 0 / 1,248 bodies with a needle, 4 rule-implied
python3 scripts/audit_synthesised_name.py  # 0 / 21,383 documented factories
```

The **rider** column is a table — one line per rider — and opened with four
rows: `DestroyNoRegen`, `CantBeRegeneratedThisTurn`, `once_per_turn: true` and
`sorcery_speed: true`; **ten** more followed, every one of them the mirror of
a `clause_ratchet` row in `core_rules/catalog_registration.rs`
(`EntersTapped`, `etb_tap()`, `enters_with_counters: Some(`,
`Keyword::CantBeCountered`, `HexproofFrom`, `Keyword::MustAttack`,
`MustBeBlocked`, `PreventUntap`, `Keyword::Unblockable`,
`Keyword::Defender`), taking the column from 392 bodies to 1,248 and naming
four more cards:

| Card | Shipped | Prints |
|---|---|---|
| Cephalid Coliseum | enters tapped; wheel costs `{2}{U}`; no Threshold gate | no enters-tapped clause; `{U}`; "Activate only if there are seven or more cards in your graveyard" |
| Glimmerpost | enters tapped (Cloudpost's clause, not its own) | no enters-tapped clause |
| Deep-Sea Kraken | `CantBeCountered`; Suspend 9—`{1}{U}` | "This creature can't be blocked"; Suspend 9—`{2}{U}` |
| Gleaming Overseer | `Unblockable` to every Zombie you control | "Zombie **tokens** you control have hexproof and **menace**" |

Two of those were one bug each behind the card. `locus_count_value` is shared
by Glimmerpost and Cloudpost and filtered to Loci **you control** where both
print "on the battlefield"; and Gleaming Overseer's token filter was
*unreachable* until the engine stopped dropping it (ENGINE_BACKLOG, the
forty-sixth find). ⚠ **A keyword is printed wording**: modular (CR 702.43a)
and STX's prepared each cost a false positive on the
`enters_with_counters` row, and "hexproof from" is the modern keywording of
"can't be the target of …" on three older cards.

It read 14 and closed at 0: eight sweepers and spot
removal carried a "can't be regenerated" rider nothing printed (Akroma's
Vengeance, Fumigate, Hush, **Mortify**, Planar Cleansing, Planar Outburst,
Pure Reflection, Starfall Invocation — Mortify's own test asserted the wrong
rule and was rewritten), Ominous Seas ran on a different clock in three ways
at once, and Lonis, Genetics Expert carried **Lonis, Cryptozoologist's**
abilities. One residual and two rule-implied allowances:

| Card | Residual | Why |
|---|---|---|
| ✅ Phyrexian Battleflies | closed 2026-09-29: one ability with `max_activations_per_turn: Some(2)` (it had become an uncapped copy plus a once-per-turn copy, i.e. unlimited) | `core_rules/cr_recent109.rs::phyrexian_battleflies_pumps_at_most_twice` |
| Arcanum Wings | `sorcery_speed: true` with no printed clause | CR 702.64a — aura swap **is** "Activate only as a sorcery" by rule |
| Roadkill Rodney | same, reported in the audit's token bucket | the flag is on the **Mutagen token**, whose own printed text says "Activate only as a sorcery"; a factory holds its tokens' rules text and the card's oracle does not |

Two of the first eleven kept a documented residual rather than shipping whole:

| Card | Residual | Why |
|---|---|---|
| Tome of the Infinite | the activation's `Draw 1` stands in for "conjure a random card from its spellbook" | Alchemy conjure has no primitive (pre-existing row below). The invented ETB scry beside it is gone |

## The printed-card audits (2026-08-25..09-19) — closed

Fourteen columns of every shipped card were read against its oracle: costs, timing, loyalty, token sizes, trigger events, scopes and
filters, amounts, helper-built abilities, additional costs, the card's own cost and body, ability counts, synthesised names. Each is
a script now (`scripts/audit_*.py`, gated by `every_audit_gate_holds`); the ~250 cards they corrected are listed in
`git show 6736ea3b:INCOMPLETE_CARDS.md`.

## Lower-severity inventory

~150 MED/LOW findings beyond the above. They cluster into the buckets in §
"Missing-primitive buckets," plus:

- **Conditional-gate flattening** (~12): a printed "if/may" condition dropped,
  effect fires unconditionally. **Re-read 2026-09-07 and the named examples
  are stale**: Silverquill Standardbearer, Lorehold Crackleflame and
  Witherbloom Mortislide are synthesized names with no oracle to be wrong
  against, and Witherbloom Apprentice prints no condition (magecraft drain
  1, which is what ships). The bucket has no verified member; a future
  entry names the card *and* the oracle clause it drops.
- **Optional "may" → mandatory — now has an auditor, and it is bigger than
  ~10.** `scripts/audit_dropped_may.py` diffs every catalog definition against
  the offline Scryfall cache and flags the ones whose oracle says "you may"
  and whose definition carries no optional primitive: **349 of 11,094 cards
  checked** (314 of 11,092 at 2026-09-09) (3,901 synthesized `(b###)` names are skipped — they have no
  oracle to be wrong against, which is why the hand-written list above was
  ten). Reminder text and "…rather than pay this spell's mana cost" are
  filtered out; the residue still contains false positives where the engine
  models the choice elsewhere, so read the oracle before fixing one.
  **The cluster where declining actually matters is "you may destroy /
  sacrifice / tap"** — an effect that can hurt its own controller, and a
  trigger's targets are mandatory once it triggers, so the "may" is the only
  out. Eight of those were fixed at the fifty-fourth pass (Aura Shards,
  Reclamation Sage, Manglehorn, Noxious Gearhulk — which also could target
  itself despite "another" — Trygon Predator, Leonin Snarecaster, Choking
  Tethers' cycling trigger, Gitaxian Anatomist); each has a decline test.
  Bounding Krasis and Pestermite followed (`Effect::TapOrUntap` inside a
  `MayDo`; Pestermite also carried a `SkipNextUntap` rider it does not
  print), and Chain Stasis / Thassa's Ire / Sword of the Paruns already had
  the primitive. Detention Sphere (2026-09-09): mandatory *and* able to
  target itself — the printed "not named Detention Sphere" is
  `OtherThanSource` now, the may restored. The rest of that cluster, read
  the same day: Fiend Hunter's filter was `ControlledByOpponent` then, so the
  may was moot — ⚠ **the filter is `OtherThanSource` since 2026-09-20** (the
  fifty-third find; the printed clause is "another target creature", which
  includes one of yours), so the may is a live choice again and the row
  above stands on its own. Mistbreath Elder's bounce is printed
  mandatory (the may is on the "otherwise" fallback the doc approximates),
  Cloudstone Curio already carries `MayReturnSharingPermanentType` (the
  auditor's token list does not see it), and Restoration Angel / Felidar
  Guardian's blink of your own creature is a may the bot would always take.

  **The inverse audit was run and is not worth repeating: noise-dominated.**
  Definitions that are optional where the oracle has no "may" come back 37
  strong and almost all of them are name aliasing — a transform back face or
  a token whose `name:` field matches a *different* real card ("Ghostly
  Castigator", "Vildin-Pack Alpha", "Merfolk", "Spirit"), so the lookup finds
  the wrong oracle. The two genuine-looking ones checked (Coalition Relic,
  Hullbreaker Horror) were not defects: Hullbreaker's `MayDo` models "choose
  up to one", which really is optional. Any future name-keyed audit against
  the cache has to reject a definition whose `name:` is a back face or a
  token before it can say anything.
- **"each opponent" instead of "target/defending player"** (multiplayer drift):
  Bojuka Bog, Tormod's Crypt, … — 1v1-equivalent. Re-read 2026-09-07:
  Hellrider already reads `PlayerRef::DefendingPlayer`; Barbed Servitor's
  oracle has no player clause at all; Lorehold Apprentice *prints* "each
  opponent". Three of the five named were not members.
- **Per-N counting flattened to a constant**: Witherbloom per-creature-milled
  lifegain (×3 → flat +1); Fractal Caller and Prismari Pyroshaper are
  synthesized names (no oracle). **Manifold Key was on this row for the wrong
  reason and was a real defect of another kind — FIXED 2026-09-07**: it
  shipped with the Voltaic Key costs it was written from ({1},{T} evasion,
  {T} untap, no "another"); the printed card is {3},{T} for the evasion and
  {1},{T} to untap *another* artifact. Tests in `stx::part_01` pin both
  costs and the self-target refusal.
- **Manland pump / artifact-creature type / land detail dropped** across
  `decks/lands.rs`. Mishra's Factory, Blinkmoth Nexus, Inkmoth Nexus and
  Mishra's Foundry animate as artifact creatures and carry their pumps
  (2026-09-27); Ghost Quarter and Field of Ruin both ship
  their basic-land search riders (Ghost Quarter's doc comment claimed
  otherwise and is fixed); Thespian's Stage's only residual is the printed
  "except it has this ability" on the copy. Nothing verified open here.
- **Missing creature subtypes bridged to a related type** (cosmetic):
  Dwarf→Warlock, Rhino→Bard, Kor→Warlock, Gorgon→Snake, …

For the full machine-generated list, run the auditor (`--comments-only`).


## Search filters (2026-09-28, `scripts/audit_search_filters.py --gate`, 0)

Fixed: Farseek (any basic → Plains/Island/Swamp/Mountain, nonbasics too), Gift of
Estates (basic Plains → any Plains), Gatecreeper Vine (+ Gate), Shefet Monitor
(+ Desert), Invasion of Theros (+ Aura, Demigod), Brightglass Gearhulk and
Micromancer ("mana value 1" was ≤ 1). ~~Residual: Tallowisp fetches any Aura~~ (fixed sixty-third:
`R::AuraWithEnchantCreature`).

Target adjective / type-list scan (same session): fixed Azorius Charm and Ballista
Squad (had dropped "attacking or blocking"), Restless Ridgeline ("attacking"),
Teferi TR / Divine Gambit / Earth Kingdom Jailer ("artifact, creature, or
enchantment" read as any nonland permanent), Trickster Mage ("artifact, creature,
or land"), Divine Gambit's gift-back (a land is a permanent card). Residuals:
Kitesail Larcenist is still a plain exile (the per-player "becomes a Treasure
for as long as" wants a while-source-on-battlefield `BecomeTreasure`); Hollow
Marauder draws off the last discard only, not one per opponent who discarded
low; Solitude / Shriekmaw / Pit Fight / Teferi TR keep the documented
opponent-only narrowing (Atzocan Archer's reason).

## Scope and slot scans (2026-09-28, session `012RbSk7`) — what the fixes left

Fixed: "target opponent <verb>" read as every opponent (`scripts/audit_target_vs_each.py
--gate`, 0 — the Thunder Junction deserts, Highway Robber, Diregraf Captain, Al Bhed
Salvagers, Keldon Marauders, Clackbridge Troll, Hunted Bonebrute), the CR 506.3 attack scopes (`scripts/audit_attack_scope.py --gate`, 0 —
thirteen bare "attacks you" cards, Oath of Kaya, Revenge of Ravens), the
"for each player / opponent … target … that player controls" slots (Blatant
Thievery, Nils, Riptide Gearhulk, Demonic Junker), 21 "up to" spells whose
slots were mandatory, "if you cast it" riders (Lutri, Iridescent Tiger,
Sentinel's Mark, Weftwalking), Wojek Investigator's per-opponent count, Rain
of Embers' players and flyers, Ink-Eyes / Boneyard Parley targets, Laelia's
library-exile event.

| Card | Residual | Why |
|---|---|---|
| Weftwalking | "the first spell each player casts during each of their turns may be cast without paying its mana cost" is absent | no once-per-turn-per-player free-cast static |
| Choreographed Sparks, Render Speechless, Cost of Brilliance, Homesickness, Vibrant Outburst, Burrog Barrage, Chelonian Tackle, Dissection Practice, Impractical Joke | copy any-controller spell / "up to" slots still mandatory | SOS pool — frozen; this also blocks the CR 601.2c later-slot gate (TODO) |
| Spoils of the Vault | the misses go to the graveyard, not exile, and the reveal stops after 10 cards | AutoDecider names no card, so the printed uncapped reveal would exile its whole library and kill it — the cap waits on a naming policy |
| Rhuk, Hexgold Nabber | only the attack half: an equipped creature of yours DYING doesn't move its Equipment to Rhuk | the Equipment falls off before the trigger resolves; `AttachedToMe` of the dead creature needs last-known attachments |
| Imprison | neither the {T}-ability tax nor the attacks-or-blocks tax is implemented | two pay-or-destroy triggers on the enchanted creature's actions |
| Jace, Vryn's Prodigy | the −9 emblem mills EACH opponent five, not one target opponent | an emblem trigger with a player target is untested ground; the ultimate is rarely reached |
| The Raven's Warning | III "you may put a card you own from outside the game on top of your library" does nothing | no wish-to-library-top effect (`WishToLibrary` shuffles in); a Commander game has no sideboard, so the gap only shows in sideboarded play |

### EDHREC average-deck seats (`decks::cmdr_edhrec3`, 2026-10-11 Commander run) — open residuals

Ardenn and Elrond were closed 2026-10-11 late (CR 701.3b host legality;
`ManaWithoutTap`). New seats' residuals go here.

| Card | Residual | Why |
|---|---|---|
| 🟡 Exchange of Words | the swap ends as the enchantment leaves (CR 611.2b, since 2026-12-01) but is baked, not a layer-3 effect: a snapshot reload forgets the record, and a grant baked onto a side mid-exchange is overwritten by the restore | `ColdState::text_exchanges` (`game/text_exchange.rs`, `#[serde(skip)]`) |
| 🟡 Mikey & Don, Party Planners | "if you cast a creature spell this way" also counts a Mutant, Ninja or Turtle creature cast off the library top through another permission (Vizier of the Menagerie) | the extra counter keys on `R::WasCastFromLibrary`; an uncapped `PlayFromLibraryTop` cast records no granting source |
| 🟡 Shelob, Child of Ungoliant; Supper for Spiders | the copy / the returned cards enter as the creature and become Food artifacts right after (CR 707.9b / 614.1c want them to enter as Food) | `CreateTokenCopyOf` and `Move` have no type-replacing entry rider; `Effect::BecomeFoodArtifact` rewrites them on the battlefield |
| 🟡 Chandra, Heart of Fire | −9's "any number" exiles every red instant and sorcery, and the library half is a move, not a search (no search triggers or taxes) | `Move` over `Selector::Both(graveyard, library)` |
| 🟡 Verdant Mastery, Fervent Mastery | their picks are still separate searches (two taxes under Leonin Arbiter) | left out of `OneSearch` (`01M3bbRx`): STX cards in the two-player pool |
| 🟡 Lagrella, the Magpie | the two +1/+1 counters go on as the card returns, not by a separate trigger | fixed 2026-10-30 otherwise: any creature (yours too) may be exiled, and one returning under your control gets the counters (`ExileReturnZone::BattlefieldCountersIfYours`) |
| 🟡 Fortune's Favor | the opponent's split has no face-down pile — you see both | rides `FactOrFiction` |
| 🟡 Primal Surge | a seat past 150 permanents stops putting | the board bound is the engine's, not the card's (`Effect::RepeatWhile`) |
| 🟡 Baba Lysaga, Night Witch | a headless seat never sacrifices Baba herself (a choosing seat is offered her since 2026-11-29) and sacrifices a full three-type batch or nothing | `distinct_type_sac_batch` is the auto-line |
| 🟡 Magar of the Magic Strings | a snapshot reload rebuilds the face-down puppet as a plain 2/2 (as it does Missy's Cybermen) | the serde wire stores only `face_down_permanent` |
| 🟡 Spellweaver Volute | the enchanted card is a link, not an attachment: CR 704.5m (its card left the graveyard) is checked when the sorcery trigger resolves, and "enchanted"/Aura-count effects don't see it | `Effect::SpellweaverVolute` |
| 🟡 Ib Halfheart, Goblin Tactician | the blocked Goblin deals its 4 just before it is sacrificed (the blockers leave the block map with it), and only while it is still yours | `DealDamageFrom` + `SacrificeSelected` |
| 🟡 Lens of Clarity | the look-at-top half is `MayLookAtOwnLibraryTop`; looking at face-down creatures you don't control isn't surfaced to the seat's view | — |
| 🟡 Jasmine Boreal of the Seven | an attacker that gained a keyword loses the evasion since 2026-12-05 (`names_creatures_with_abilities` at block legality); a granted non-keyword ability (an Equipment's "has '{T}: …'") still doesn't disqualify it, and a printed-ability attacker that lost all abilities isn't granted it | `GrantKeyword { CantBeBlockedBy }` filtered printed `HasNoAbilities` |
| 🟡 Soundwave, Sonic Spy | the instant or sorcery card is chosen as the trigger resolves (`MoveChosen` from the damaged player's graveyard), not targeted as it triggers | `MoveChosen` + `CastWithoutPayingImmediate { copy }` + `CastImmediatelyThisResolution`; a summing batch trigger goes on the stack at its first dealer, before the total its target is measured by |
| 🟡 Draugr Necromancer | only the Draugr that exiled a card grants its cast (another seat's Draugr can't cast it); snow mana as any type is modelled since 2026-12-05 (`snow_pays_unreachable_pips`: an unreachable colored pip becomes {S}) | `MayPlayPermission.player` is one seat |
| 🟡 Grub, Notorious Auntie | the copy's "at the beginning of the end step, sacrifice this token" is a delayed sacrifice, not an ability the token has (a copy of the token lacks it) | `BlightThen` + `SacrificeAtNextEndStep` |
| 🟡 Noctis, Heir Apparent | warp-strike's return is a delayed trigger read off its activator's next declaration, not its owner's when they differ | `DelayedKind::PlayersNextDeclareAttackers` |
| 🟡 The Unluckiest Planeswalker | the +1's Gremlin rides your next Aura spell this turn, not the spending of that specific mana | `OnYourNextSpellMatchingThisTurn` |
| 🟡 The Celestial Toymaker | the attack trigger's face-down pile is face down to no one: a headless defender reads its names when picking | a hidden-pile option in `run_separate_into_piles` |
| 🟡 Phyrexian Portal | the opponent's two piles are face down, but the headless exile pick reads their names | the same hidden-pile option |
| 🟡 Immortal Coil | its state trigger, like every `state_trigger`, re-arms only once the graveyard has been non-empty (ruling 2008-10-01: it re-triggers at once under Platinum Angel) | `state_trigger` |
| 🟡 Vedalken Squirrel-Whacker | "you may exchange **one** result": when several d6s are rolled at once a person is asked about each | `roll_one_die` does not know its batch |
| 🟡 Kor Dirge | a bot takes the first hostile source, not the one about to hit hardest (a person is asked) | a ranked source pick |
| 🟡 Jester's Scepter | the exiled card is binned as the ability resolves, not as its cost, and is always one that names the target spell | a pick of an exiled card as a cost |
| 🟡 Monitor Monitor | a person is asked die by die since 2026-12-23, so several dice of one roll can't be rerolled together | `roll_one_die` does not know its batch |

## Seated commanders with a printed gap (`01KabMxS` audit, 2026-10-22)

Every seated commander's doc was scanned for approximation markers and each claim checked against the body (stale
docs fixed: Aang, Emrakul, Gut, Long Feng, Baral, Teval; fixed in code: Herigast's granted emerge, Alirios's untap
lock, Basri's exert, Frodo's Ring-bearer must-be-blocked, Reno and Rude sacrificing itself; 2026-10-23: Absolute Virtue, Alpharael, Edgar,
Elenda, Gorm, Olivia, Storrev, Surrak, Tomik, Yosei; 2026-10-23 second: Kang, Mm'menon, Fblthp, Heart of Kiran, The Unagi, Zidane, Balthier and Fran, Minsc's subtype, The Lunar Whale's top-card look — `recent_b/cmdr_seated_gaps.rs`). Still open:

| Card | Missing | Needs |
| --- | --- | --- |
| 🟡 Arachne | the hand look | cosmetic or minor |

## "When you do" payoffs that target too early (CR 603.12, 2026-10-26)

`scripts/audit_when_you_do.py` lists the implemented cards whose printed "When you do, … target …" has no
`Reflexive` / `ReflexiveTrigger` in its factory: the payoff targets as the outer trigger goes on the stack,
before the cost or choice that gates it, and resolves inline (no response window). **80 cards** at the audit;
closed: the Plans (`plan_payoff`), Bolg of the North, Yotia Declares War, Undead Butler; 2026-10-26 second pass:
Armix (73 seats), Ancient Bronze Dragon, Leyline Tyrant, The Fugitive Doctor, Earthbender Ascension (also "target
creature you control", was any creature), Eastfarthing Farmer, The Fire Nation Drill (`MayTap` on `IsSource`: a
tapped Drill can't "do"), Doombot Harbinger (`MayExileSelfThen`), Escape Protocol, Foray of Orcs, Dream Eater, Dáin Ironfoot
(`ResolutionCarry` now carries `LastCreatedToken`), Spellbook Vendor, Blaster Hulk, Curious Forager, Ty Lee, Artful
Acrobat, Faebloom Trick, Killmonger, Meanders Guide, Sandbender Scavengers, Unscrupulous Contractor, Zoraline,
Atraxa's Skitterfang (an absent oil counter no longer "does"; its keyword is the reflexive trigger's mode, picked
as it goes on the stack — `push_reflexive_trigger` now picks modes, CR 603.3c), Edgar's Awakening (was an untargeted pick), General
Traag, Heart-Piercer Manticore, Hurska Sweet-Tooth, Icewrought Sentry (was an untargeted pick), Saheeli, Radiant
Creator, Snaremaster Sprite, Aurora Shifter, Merry Bards, Selfcraft Mechan, Forum Filibuster, and the zero-seat
Anthropede, Boilerbilges Ripper, Cornered Crook, Cyclops Superconductor, Diregraf Horde (was an untargeted pick),
Gastal Blockbuster, Kishla Trawlers (no creature card exiled, no payoff), Mount Velus Manticore, Sample Collector,
Sunfire Torch, Wick's Patrol; a reflexive trigger's
hostile player slot now aims at an opponent at two seats too (Leyline Tyrant hit its own controller); the script now strips reminder text (madness / conspire / casualty) and counts an exert
trigger as the reflexive one;
**Open:** Guide
of Souls 46 (the reflexive shape; its flying counter and indefinite Angel type are fixed, 2026-11-28), Earth Rumble and Curse of the Werefox are done (the Werefox's "that creature" is the Role's host — `AttachedTo(LastCreatedToken)`
through the carry); Earth Rumble's "up to one" creature of yours is modelled as one. Kappa Tech-Wrecker done (`Predicate::SourceHasKeywordCounter`). Open: Savai Thundermane and Awaken the Honored Dead (cube — frozen), Miasma Demon (its "up to that many" cap on a
reflexive's slots is untested). Anthropede's "discard a card or pay {2}" offers both (2026-12-23). The bot declines a "may [cost]. When you do" whose payoff has no legal target
(`reflexive_payoff_untargetable`). ⚠ A "may [cost]. When you do" wrapper
changes what `optional_trigger_beneficial` / the may-discard ask can see of the payoff — check the bot's
decline still holds when no target exists before converting one (Armix's discard).

## "Any number of target players / opponents" modelled as one seat or as a fan-out (2026-10-26)

`/tmp`-free check — the oracle text says "any number of (other) target …" and the factory holds no multi-target
construct (`max_targets` / `ApplyToTargets` / `ForEach*Target` / a slot past 0). Closed this pass: Priest of
Forgotten Gods (79 seats), Brago, King Eternal (39 — and it is now a legal target of its own ability, per the
2020-11-10 ruling), Hollow Marauder, Thraben Charm, Officious Interrogation. **Open, by seats:** ~~Command the Dreadhorde~~ (two-hundred-fourteenth);
Ral Zarek, Guest Lecturer 5 (the
one row `audit_target_opponent` still prints, 2-player pool); ~~Portal Manipulator 4~~ (targets as it triggers, eighty-ninth);
Frantic Salvage 2; Bone Harvest 2; Tocasia, Dig Site Mentor 1; Graceful Takedown 1;
~~Drafna's Restoration 1~~ (targeted, fifty-seventh); Cabal Conditioning 1; Weaver of Lies / Reward the Faithful / Piper's
Melody / Embolden 0.
Closed 2026-12-03: Iname, Life Aspect, Nethroi and Reunion of the House (`SlotsTotalPowerAtMost`). Paradoxical Outcome (targeted since 2026-12-03): the draw is checked before the return, so an owned commander its
owner sends to the command zone (CR 903.9b) still draws.

## "Target player [acts]" modelled without a player target (2026-10-26)

`scripts/audit_target_player_acts.py` — the printed clause makes a PLAYER the target and has them act
("target player searches their library", "target player exiles a card from their graveyard"), but the body
names no player target, so player hexproof, "becomes the target" and the seat choice at N > 2 are all missing
(CR 115.1). Closed this pass: Fertilid (41 seats — it searched the CONTROLLER's library and put the land on
their own side, with no target at all) and Scrabbling Claws' tap ability. Lonis, Cryptozoologist 54 and the two other
"target **opponent**" unit variants (Fertile Imagination, Liar's Pendulum) synthesized `Player`, so the caster was
a legal choice, and the three "target **player**" ones (Cabal Therapy, Brain Pry, Stain the Mind) declared the
slot only in `primary_target_filter` — so the ACTIVATION / CAST validator took a target the enumerator never
offered, and Cabal Therapy cast with no target at all. **Open, by seats:** Jace, the Perfected Mind 12 (a loyalty ability carries one
target — the Jeska row); Vindictive Lich 5 (its modes target, the sacrifice choice is the engine's); End of the
Hunt 2; Cabal Therapist / Cabal Therapy / Sméagol 1 each (Careful Consideration closed 2026-10-27); eleven more at 0 seats.

## Star Trek Commander precons (2026-10-28)

The three TRC precons (seats 6094-6096, `decks::trek_federation` / `trek_klingon` / `trek_borg`). Open 🟡 rows
(each card plays; the clause named is approximated):

| Card | Printed | Approximation |
|---|---|---|
| 🟡 Cmdr. Troi, Outgoing Empath | the opponent's free spell is copied | a UI opponent whose target pick parks the cast loses the copy rider (`PlayerMayCastFromHandFree`); headless seats are exact |
| 🟡 Martok, Hero of the Empire; Galvanizing Tenor | up to X targets | `CapTargetsAt` over a seven-slot ceiling, so an eight-seat game's seventh opponent is the most it can reach |
| 🟡 Võx, Child of the Collective | undaunted counts opponents as the spell is cast | the count is fixed when the grant resolves (`GrantNextMatchingSpellUndauntedThisTurn`) |

## Star Trek EDHREC closers, third batch (2026-11-01, `01WRuXc3G1`)

`decks::trek_singles3` (seats 6141-6162). Open 🟡 rows (each card plays; the clause named is approximated):

| Card | Printed | Approximation |
|---|---|---|

## Star Trek EDHREC closers, fourth to seventh batches (2026-11-01, `01WRuXc4Bu`)

`decks::trek_singles4` .. `trek_singles7` (seats 6163-6188). Open 🟡 rows (each card plays; the clause named is
approximated):

| Card | Printed | Approximation |
|---|---|---|

## EDHREC closers, eighth batch (2026-11-26, `01WRuXc3U3`)

`decks::trek_singles8` (seats 6189-6205). Open 🟡 rows (each card plays; the clause named is approximated):

| Card | Printed | Approximation |
|---|---|---|

## EDHREC singles short only their commander (2026-11-26, `01WRuXc5Gy`)

`decks::cmdr_nov26`. Open 🟡 rows:

| Card | Printed | Approximation |
|---|---|---|
| 🟡 Massimo, the Magician | each granted trigger copies "the exiled card" — its own | the exiled card is linked to the creature (`ExileLinkedTo`), so a creature that entered twice under Massimo (or under two Massimos) holds two triggers that each copy every card linked to it |

## EDHREC singles short one card, second batch (2026-11-26, `01WRuXc3os`)

`decks::cmdr_nov26_b`. Open 🟡 rows:

| Card | Printed | Approximation |
|---|---|---|
| 🟡 Sahir, Visitor in Darkness | "a spell or ability you control causes you to lose exactly 1 life" | read as non-damage loss only (no ruling; a ping is the damage half's trigger, not both), and only losses during a resolution — life paid as a cost never counts |

`decks::cmdr_nov26_c`:

| Card | Printed | Approximation |
|---|---|---|
| 🟡 Romulan Bird-of-Prey | "as long as this Spacecraft isn't a creature, it has hexproof" | read as "fewer than eight charge counters" (its creature band): an effect that animates it below 8 keeps the hexproof (a `WhileCondition` reads printed types mid-gather); the charge trigger's intervening if reads computed types since 2026-12-12 |

`decks::cmdr_nov27`:

| Card | Printed | Approximation |
|---|---|---|
| 🟡 Itazura, Lingering Wick | "each opponent secretly chooses a number 0 or greater" | the ask's maximum is the best exiled spell's mana value (a higher bid buys nothing a bot can see); bots bid as a life payment |
| 🟡 Chira, All In | "select one or more targets at random" | heard for Grip of Chaos's reselection (2026-12-13, `01WRuXc3xH`); still not heard: `Selector::RandomAmong` "any target chosen at random" (Goblin Test Pilot, unseated) — a `&self` selector with no event path |

`sets::drk2` (2026-11-30, `modern_decks` twelfth — read while wiring its combat half):

| Card | Printed | Approximation |
|---|---|---|

## Stack-target census residue (2026-12-15, `modern_decks` hundred-eighteenth)

~~**Silver Wyvern**~~ (fixed hundred-twentieth: `ChangeSpellCreatureTarget` with an ability arm; Quicksilver Dragon
now creature-only too; the bot's `auto_target_for_ability` asks again with the source, so Torchling's redirect finds
a target).


## Printed qualifier censuses (2026-12-17, `modern_decks` hundred-thirty-third)

Target qualifiers (nonland / nonbasic / tapped / attacking / legendary / colour / power / mana value ...), "each / all"
scopes, token specs (2,102 printed "create a N/M colour Type token with ..." against the minted `TokenDefinition`:
P/T, colours, keywords) and front-face type line / P/T / loyalty against the built definitions: no wrong encoding
bar one row.

| Card | Gap | Blocker |
|---|---|---|

## Admitted approximations still open (2026-12-23, `modern_decks` two-hundred-eleventh, `01WRuXc4Ls`)

What is left of "every card whose own comment admits a dropped clause" (some 100 read, the rest fixed or stale):

- 🟡 Atzocan Archer / Nessian Wilds Ravager (frozen): narrowed targets, on purpose.
- 🟡 Rhystic Cave: its mana ability uses the stack (a payment can't stop to ask the table, and its errata bars it from one).
- 🟡 Compost, The Council of Four: miss a trigger when the opponent it watches dies to the same event, or to its own spell.
- 🟡 Last Rites, Sacred Rites, Rites of Refusal and the other "discard any number" payoffs: a pod bot discards only spare lands, whatever the payoff is worth.

## Read against the oracle, still open (2026-12-24, `modern_decks` two-hundred-nineteenth, `01WRuXc44v`)

- 🟡 Torrent of Lava: no "{T}: prevent the next 1 damage" while it is on the stack.
- 🟡 Takklemaggot: with no creature left it stays in the graveyard instead of returning as a pinging non-Aura.
- 🟡 Spawnsire of Ulamog: no {20} (cards from outside the game; Commander has none, CR 903.11).

## The most-seated cards, still open (2026-12-24, `modern_decks` two-hundred-twenty-first, `01WRuXc57a`)

- 🟡 Raubahn: with no Equipment the trigger has no target, and is put on the stack for nobody to see.
- 🟡 The "you may put a quest counter" enchantments always put it, on purpose (nobody declines).

## The rest of the seated cards, still open (2026-12-24, `modern_decks` two-hundred-twenty-second, `01WRuXc2Qp`)

- 🟡 Tyvar, the Bellicose: only {T} mana abilities are heard.
- 🟡 Druid of the Emerald Grove: searches after its roll, not before.

## Found by the phrase census, still open (2026-12-24, `modern_decks` two-hundred-twenty-third, `01WRuXc2Vx`)

- 🟡 Xu-Ifit, Osteoharmonist (outside Commander): what it returns still has its enters trigger.
- 🟡 Goblin Artisans: may pick a spell another Artisans has targeted.

## A second read of the unseated catalog, still open (2026-12-25, `modern_decks` two-hundred-twenty-fifth, `01WRuXc4fC`)

- 🟡 Shoreline Scout: forgets a Merfolk or Island that entered this turn and left.

## Unseated cards against their own rulings, still open (2026-12-25, `modern_decks` two-hundred-twenty-fifth, `01WRuXc4fC`)

- 🟡 CR 601.2d outside Commander: the frozen duel pools still divide on resolution (`announced_division.rs`); inside a wrapper (`SlotGroups`, a may, an alternate half) everyone does.
- 🟡 Discover the Impossible: a split card is judged as a card, not by the half cast.
- 🟡 Time to Reflect: the Zombie is judged now, not as it blocked. Giant Oyster: untapped in the draw step.

- 🟡 The last ones (ranks 1356-3183, two-hundred-forty-fifth): Foul-Tongue Invocation (a Dragon in hand is always revealed).

## Seated cards against their own rulings, still open (2026-12-25, `modern_decks` two-hundred-twenty-seventh and -eighth)

All 9,884 seated cards that have rulings of their own are read.

- 🟡 Counted or read too late: Show of Confidence (copies).
- 🟡 Fixed set where later arrivals count, or the reverse: The Brothers' War II.
- 🟡 Not simultaneous: Wrath of the Skies (`energy_sweep.rs` knows only the `ForEach` shape), Rescue from the Underworld.
- 🟡 Craig Boone, Gaea's Blessing, Orcus's return, Valgavoth, Cut Short (abilities other than loyalty), Conjurer's Mantle (a wearer that left), Curie's copy, Dancer's Chakrams: a ruling's corner each.
- 🟡 Necrotic Plague: its target isn't announced.
- 🟡 Several graveyard-card targets of an *ability* outside `ApplyToTargets`: one that left isn't a hole, as a spell's is.
- 🟡 Damping Engine: may be paid twice, with an activated ability.
- 🟡 Goblin Flectomancer: may change only some targets.
- 🟡 Rod of Absorption: a static, not a trigger.
- 🟡 Abstruse Appropriation: any mana pays. Fortune's Favor: both piles are seen.
- 🟡 Adeline (frozen): */4 is a 7c bonus. Jester's Scepter: the exiled card is no cost.

## Previewed cards, still open (2026-12-25, `modern_decks` two-hundred-twenty-ninth, `01WRuXc6ho`)

- 🟡 Temple of Khonshu (MDD): not added. "Unless you control a Dimension": nothing printed says what kind of card a Dimension is.
- 🟡 Hela // Dark Tutor: the card found goes to hand before "or graveyard" is chosen, and the spell is called Hela on the stack.
