//! Ability "shell" types: static / triggered / activated / loyalty ability
//! descriptions plus the `StaticEffect` continuous-effect enum. Split out of
//! `effect.rs` (no behavior change); re-exported from `effect` so existing
//! `crate::effect::TriggeredAbility` paths keep resolving.

use super::*;
use serde::{Deserialize, Serialize};
use crate::card::{CounterType, Keyword, SelectionRequirement};

// ── Static abilities ─────────────────────────────────────────────────────────

/// A static ability description — what continuous effect(s) it emits while
/// its source is on the battlefield. Translated at layer-computation time
/// into concrete [`ContinuousEffect`] values by the engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaticAbility {
    // Widen the `&'static str` description to an owned `String` on the wire
    // (and re-intern on load). The `StaticStr` alias keeps serde's derive
    // from pinning `StaticAbility: Deserialize<'static>` — required now that
    // `TokenDefinition` (a non-`'static`-bound serde type embedded in
    // `Effect`) carries a `Vec<StaticAbility>`.
    #[serde(with = "crate::static_str_serde")]
    pub description: crate::static_str_serde::StaticStr,
    pub effect: StaticEffect,
}

/// A continuous effect produced by a static ability. Subsumes the old
/// `StaticAbilityTemplate` enum; maps 1-to-1 to one or more
/// `layers::Modification`s.
/// What a triggered mana ability adds (CR 605.1b — `ExtraManaOnLandTap`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExtraManaKind {
    /// One mana of a type the land just produced (Mana Flare).
    Mirror,
    /// One mana of a type the land just produced for each other land its
    /// controller has with the same name (Sasaya's Essence).
    MirrorPerOtherNamesake,
    /// A fixed color (Wild Growth's {G}).
    Fixed(crate::mana::Color),
    /// The source's ETB-chosen color (Utopia Sprawl).
    ChosenColor,
    /// [`Mirror`](Self::Mirror) for any permanent `filter` matches, land or not (Eloren Wilds).
    MirrorAnyPermanent,
    /// One {C}, only when the tap produced colorless mana — however much
    /// (Forsaken Monument's ruling). The one kind whose `filter` may match a
    /// nonland: Ultima says "a land", Forsaken Monument "a permanent".
    MirrorColorless,
    /// One mana of any color, chosen by the controller at tap time (Buried in
    /// the Garden — "adds an additional one mana of any color").
    AnyColor,
    /// One fixed-colour mana per creature of the given type anywhere on the
    /// battlefield (Elvish Guidance — "an additional {G} for each Elf on the
    /// battlefield").
    FixedPerCreatureType(crate::mana::Color, crate::card::CreatureType),
    /// N mana "in any combination of colors" (Market Festival's two). Each
    /// pip is picked independently by the same needs-aware heuristic as
    /// [`ExtraManaKind::AnyColor`].
    AnyColors(u32),
    /// A fixed color, but only while the granting source carries at least
    /// `n` counters of `kind` (Rikala, Homarid King — "if there are three or
    /// more tide counters on Rikala, add an additional {U}"). Below the
    /// threshold the grant adds nothing.
    FixedWhileSourceCounters(crate::mana::Color, CounterType, u32),
    /// N of a color with a spending restriction (Snowfall's {U}, "only to pay
    /// cumulative upkeep costs").
    Restricted(crate::mana::Color, u32, crate::mana::SpendRestriction),
    /// One more of the source's ETB-chosen color, only when the tap produced
    /// that color (Gauntlet of Power — "a basic land is tapped for mana of the
    /// chosen color").
    ChosenColorIfProduced,
    /// {color} equal to the source's intensity, which then intensifies
    /// (Runaway Growth).
    FixedBySourceIntensity(crate::mana::Color),
}

/// serde default for `ReplaceDamageToSelfWithCounters.kind` — Phytohydra's
/// original behaviour, so old snapshots keep deserializing.
fn plus_one_plus_one() -> CounterType {
    CounterType::PlusOnePlusOne
}

/// How a damage-to-counters static words its counters, which decides what
/// unpreventable damage does to it (CR 615.12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DamageToCounters {
    /// "…put that many counters on it instead" (Phytohydra): a replacement
    /// (CR 614), applied whether or not the damage can be prevented.
    #[default]
    Instead,
    /// "…prevent that damage and put that many counters on it" (Panther
    /// Habit, Anti-Venom): unpreventable damage is dealt AND the counters
    /// come, an additional effect (CR 615.5, 615.12).
    PreventAndPut,
    /// "…prevent that damage. Put a counter … for each 1 damage prevented
    /// this way" (Vigor, Phyrexian Hydra): unpreventable damage is dealt and
    /// prevents nothing, so no counters.
    PreventPerPoint,
}

/// What a permanent played through a `GraveyardPlayOncePerTurnWithRider`
/// grant gains as it enters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GraveyardPlayRider {
    /// "When this permanent is put into a graveyard from the battlefield,
    /// exile it and you gain N life" (Serra Paragon).
    ExileAndGainLife(u32),
    /// "If this permanent would leave the battlefield, exile it instead of
    /// putting it anywhere else" (The Eighth Doctor).
    ExileIfItWouldLeave,
    /// Nothing (The Holodeck).
    None,
    /// "It perpetually becomes a 2/1 Rat creature in addition to its other
    /// types" (Mischievous Lookout).
    PerpetualRat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StaticEffect {
    /// Grant +p/+t to everything the selector picks.
    PumpPT { applies_to: Selector, power: i32, toughness: i32 },
    /// "Each creature you control gets +`per_power`/+0 for each time it has
    /// attacked this turn" (Moraug, Fury of Akoum): per object, read off
    /// `CardInstance::times_attacked_this_turn` in layer 7c.
    PumpPowerPerTimesAttackedThisTurn { applies_to: Selector, per_power: i32 },
    /// Anthem scaled by the counters on the *source*: everything the
    /// selector picks gets +(n×per_power)/+(n×per_toughness) where n is the
    /// source's `kind`-counter count (Joraga Warcaller's "Other Elf
    /// creatures you control get +1/+1 for each +1/+1 counter on this").
    PumpPTPerCounterOnSource {
        applies_to: Selector,
        kind: crate::card::CounterType,
        per_power: i32,
        per_toughness: i32,
    },
    /// "This creature gets +`per_power`/+`per_toughness` for each [filter] you
    /// control" (Karn's Construct token). Resolved live in
    /// `gather_continuous_effects`, since the count needs the `GameState`.
    PumpSelfByControlledPermanents {
        filter: SelectionRequirement,
        per_power: i32,
        per_toughness: i32,
    },
    /// "This creature gets +`per_power`/+`per_toughness` for each [thing]",
    /// where the count is an arbitrary `Value` evaluated live against the
    /// source (Lumbering Battlement's `CardsExiledWithSourceCount`). The
    /// general sibling of `PumpSelfByControlledPermanents`.
    PumpSelfByValue {
        amount: Value,
        per_power: i32,
        per_toughness: i32,
    },
    /// "As long as [condition], this creature gets +P/+T and has [keyword]"
    /// (Carnage Interpreter: one or fewer cards in hand). The `Predicate` is
    /// evaluated live with the source as context on every layer recompute; the
    /// pump and `keyword` apply only while it holds.
    PumpSelfIf {
        condition: Predicate,
        power: i32,
        toughness: i32,
        /// Keywords granted only while the condition holds. Dragon's Rage
        /// Channeler's delirium grants both Flying and "attacks each combat"
        /// (`MustAttack`), so this is a list rather than a single keyword.
        #[serde(default)]
        keywords: Vec<Keyword>,
    },
    /// "As long as [condition], this creature has base power and toughness
    /// P/T." The base-P/T-setting sibling of `PumpSelfIf` — installs a live
    /// layer-7b `SetPowerToughness` while the predicate holds (counters and
    /// +N/+M still stack on top per CR 613.7c/f). Snowmelt Stag
    /// ("During your turn, this creature has base power and toughness 5/2").
    SetBasePtIf { condition: Predicate, power: i32, toughness: i32 },
    /// CR 604.3 — a characteristic-defining ability setting this permanent's own
    /// base power/toughness from live game state ("this creature's power and
    /// toughness are each equal to …" — Ixidron). Emitted as a layer-7a
    /// `SetPowerToughness`, so +N/+N and counters still stack on top.
    SelfBasePtFromValue { power: Value, toughness: Value },
    /// "This creature can attack as though it didn't have defender as long as
    /// [condition]." A self-static gating defender-bypass on a live predicate
    /// (controller as context). Drowsing Tyrannodon ("…as long as you control
    /// a creature with power 4 or greater").
    CanAttackIgnoringDefenderWhile { condition: Predicate },
    /// CR 508.1a — "This creature can attack players who attacked you during
    /// their last turn as though it didn't have defender" (Weathered
    /// Sentinels). The waiver is per defending player, so the declaration
    /// checks each such attack's target (`GameState::defender_waived_only_vs_last_turn_attackers`).
    CanAttackPlayersWhoAttackedYouLastTurn,
    /// CR 702.152 — "Each [filter] spell you cast has blitz. The blitz cost
    /// is equal to its mana cost" (Henzie "Toolbox" Torre). Surfaced as the
    /// spell's alternative cost by `effective_alternative_cost_in` when it
    /// has no printed one.
    GrantBlitzToSpells { filter: SelectionRequirement },
    /// "Blitz costs you pay cost {1} less for each time you've cast your
    /// commander from the command zone this game" (Henzie) — applied to every
    /// blitz cost, printed or granted, as its generic part.
    BlitzCostLessPerCommanderCast,
    /// CR 903.8 — "Rather than pay {2} for each previous time you've cast this
    /// spell from the command zone this game, pay 2 life that many times"
    /// (Liesa, Shroud of Dusk). Read off the spell's own definition as it is cast.
    CommanderTaxPaidInLife,
    /// CR 726 — "The monarch controls enchanted creature" (Fealty to the
    /// Realm). Applied when the monarch changes (`GameState::
    /// sync_monarch_control`); the steal lasts while the Aura stays attached.
    MonarchControlsEnchanted,
    /// "If you would create one or more Treasure tokens, instead create those
    /// tokens plus an additional Treasure token" (Jolene, the Plunder Queen)
    /// — one extra per resolution that minted a Treasure for the controller,
    /// beside `TokenCreationAddsToken`.
    TreasureCreationAddsTreasure,
    /// "Spells you cast but don't own cost {amount} less to cast" (Gonti,
    /// Canny Acquisitor).
    SpellsYouDontOwnCostLess { amount: u32 },
    /// CR 709.5e — "Unlock costs you pay cost {N} less" (Inquisitive
    /// Glimmer): generic mana off the controller's Room door unlocks.
    UnlockCostReduction { amount: u32 },
    /// "If a creature you control dealing combat damage to a player causes a
    /// triggered ability of a permanent you control to trigger, that ability
    /// triggers an additional time" (Felix Five-Boots). Read at the
    /// combat-damage trigger push.
    DoubleControllerCombatDamageToPlayerTriggers,
    /// "The first face-down creature spell you cast each turn costs {amount}
    /// less to cast" (Kadena, Slinking Sorcerer) — read by
    /// `face_down_cast_cost` off `Player::face_down_spells_cast_this_turn`.
    FirstFaceDownSpellEachTurnCostsLess { amount: u32 },
    /// CR 614 — "If a nontoken creature would die, exile that card with a
    /// `counter` counter on it instead" (Rayami, First of the Fallen), for
    /// every player's creatures.
    ExileDyingNontokenCreaturesWithCounter { counter: crate::card::CounterType },
    /// CR 614 — "If a nontoken creature an opponent controls would die, exile
    /// that card with a `counter` counter on it instead. You may cast spells
    /// from among [those cards]" (Draugr Necromancer): the exiled card carries
    /// a cast grant for this permanent's controller, live while they control a
    /// permanent with this static (`WhileExiledIfHolderControlsCounterCaster`).
    ExileDyingOpponentCreaturesWithCounterCastable { counter: crate::card::CounterType },
    /// "[Creatures the selector picks] get +X/+Y", where X and Y are live
    /// [`Value`]s evaluated with the source as context — the dynamic-magnitude
    /// sibling of `PumpPT` (Meishin, the Mind Cage's "all creatures get -X/-0,
    /// where X is the number of cards in your hand"). Resolved in
    /// `gather_continuous_effects`, so it recomputes every layer pass.
    PumpPTByValue { applies_to: Selector, power: Value, toughness: Value },
    /// "As long as [condition], [creatures the selector picks] get +P/+T" — the
    /// conditional-team sibling of `PumpSelfIf` / `PumpPT` (Beastmaster
    /// Ascension). Resolved live in `gather_continuous_effects`: the predicate
    /// is evaluated with the source as context, and while it holds a layer-7
    /// pump is emitted for `selector_to_affected(applies_to)`.
    PumpTeamIf {
        condition: Predicate,
        applies_to: Selector,
        power: i32,
        toughness: i32,
        /// Keywords granted while the condition holds (Thornfist Striker's
        /// Infusion trample).
        #[serde(default)]
        keywords: Vec<Keyword>,
    },
    /// "All [filter] have 'This gets +P/+T as long as [condition]'" — the
    /// conditional self-pump granted to a class of permanents (Sedge
    /// Sliver). Unlike `PumpTeamIf`, the condition is evaluated per affected
    /// permanent with *that permanent's controller* as "you", so each
    /// player's Slivers check their own board.
    GrantPumpSelfIf {
        filter: SelectionRequirement,
        condition: Predicate,
        power: i32,
        toughness: i32,
        #[serde(default)]
        keywords: Vec<Keyword>,
    },
    /// "[Creatures the selector picks] have base toughness N" — a layer-7b
    /// characteristic-setting anthem (Maha, Its Feathers Night's "creatures your
    /// opponents control have base toughness 1"). Emits a
    /// `Modification::SetToughness` for `selector_to_affected(applies_to)`; base
    /// power is untouched and +1/+1 counters / 7c pumps stack on top per CR 613.
    SetBaseToughnessForMatching { applies_to: Selector, toughness: i32 },
    /// CR 613.4b — "[permanents] have base power N", toughness untouched
    /// (Withercrown).
    SetBasePowerForMatching { applies_to: Selector, power: i32 },
    /// Grant a keyword to everything the selector picks.
    GrantKeyword { applies_to: Selector, keyword: Keyword },
    /// CR 611.2 — "[filter] permanents have `keyword` as long as their
    /// controller controls `max` or fewer [`count_filter`]" (Sheltering
    /// Prayers). The gate is read per affected permanent's own controller, so
    /// each player's board is judged separately.
    GrantKeywordWhileControllerControlsAtMost {
        filter: SelectionRequirement,
        keyword: Keyword,
        count_filter: SelectionRequirement,
        max: u32,
    },
    /// CR 717.2 — a static ability that only applies while the source Class
    /// enchantment is at level `n` or higher. Wraps `inner`; its continuous
    /// effects are emitted only while `CardInstance.class_level >= n`. Powers a
    /// Class's higher-level static abilities (a level-gated anthem or granted
    /// keyword).
    WhileClassLevelAtLeast { n: u8, inner: Box<StaticEffect> },
    /// CR 611.2 — a static ability whose continuous effect only applies during
    /// the source controller's turn. Wraps `inner`; emitted only while
    /// `active_player == source controller` (Blacksmith's Talent's level-3
    /// "during your turn, equipped creatures you control have double strike and
    /// haste"). Nests inside `WhileClassLevelAtLeast`.
    WhileYourTurn { inner: Box<StaticEffect> },
    /// CR 611.2 — a static ability whose continuous effect only applies while
    /// `condition` (evaluated from the source's controller) holds. The general
    /// gate behind the `WhileYourTurn` / `WhileCountersAtLeast` family
    /// (Wirecat — "can't attack or block if an enchantment is on the
    /// battlefield").
    WhileCondition { condition: Predicate, inner: Box<StaticEffect> },
    /// CR 611.2 — the mirror of `WhileYourTurn`: the wrapped continuous effect
    /// applies only during turns *other than* the source controller's (Oak
    /// Street Innkeeper's "during turns other than yours, tapped creatures you
    /// control have hexproof"). Emitted only while `active_player != controller`.
    WhileNotYourTurn { inner: Box<StaticEffect> },
    /// CR 611.2 — "As long as there are `n` or more `kind` counters on this,
    /// [inner]." The counter-gated wrapper behind the Quest enchantment cycle
    /// (Quest for Renewal, Quest for Ula's Temple).
    WhileCountersAtLeast { kind: CounterType, n: u32, inner: Box<StaticEffect> },
    /// CR 702.122b / 702.171c — "crews Vehicles and saddles Mounts as though
    /// its power were N greater." Adds `amount` to each affected creature's
    /// power *only* when summing crew / saddle totals (it is not a real P/T
    /// modification). `applies_to` is usually `Selector::This` (Cloudspire
    /// Captain, Deathless Pilot). Read in `GameState::crew` / `saddle`.
    CrewSaddlePowerBonus { applies_to: Selector, amount: i32 },
    /// "This creature crews Vehicles and saddles Mounts using its toughness
    /// rather than its power" (Interface Ace). Read in `GameState::crew` /
    /// `saddle` — a self-only marker; the crew/saddle sum substitutes the
    /// creature's computed toughness for its power.
    SelfCrewsSaddlesWithToughness,
    /// CR 613 — the source has `keyword` as long as it itself matches
    /// `condition` ("As long as this creature is equipped, it has double
    /// strike" — Kor Duelist). Recomputed live against the source via
    /// `evaluate_requirement_static`, so board-state conditions (IsEquipped,
    /// IsEnchanted, IsModified) track correctly.
    SelfHasKeywordWhile { keyword: Keyword, condition: SelectionRequirement },
    /// "This creature has <keyword> as long as <condition>" (Barrow Naughty:
    /// another Faerie), where the condition is a live board [`Predicate`] with
    /// the source as context, not a source-matching filter like
    /// `SelfHasKeywordWhile`.
    SelfHasKeywordWhilePredicate { keyword: Keyword, condition: Predicate },
    /// "All [filter] have protection from the chosen color" — the color is
    /// read from the source's `chosen_color` ETB stamp (Ward Sliver). No-op
    /// until the choice is made.
    GrantProtectionFromChosenColor { applies_to: Selector },
    /// CR 702.16 — "[affected] have protection from creatures of the chosen
    /// type" (Riders of Gavony): the creature-type twin of
    /// `GrantProtectionFromChosenColor`, reading the source's
    /// `chosen_creature_type` stamp. Inert until chosen.
    GrantProtectionFromChosenCreatureType { applies_to: Selector },
    /// CR 612 — "All instances of color words in the text of spells and
    /// permanents are changed to the chosen color word" (Swirl the Mists).
    /// Emits a layer-3 `ReplaceColorWord(other, chosen)` over every permanent
    /// for each of the four other colors; inert until the source's
    /// `chosen_color` is stamped.
    AllColorWordsBecomeChosen,
    /// Crown of Convergence — while the top card of the controller's library
    /// is a creature card, their creatures sharing a color with it get
    /// +`power`/+`toughness`. Gathered live (it reads the library).
    AnthemForColorSharedWithLibraryTop { power: i32, toughness: i32 },
    /// "Your opponents can't cast spells of the chosen color" — reads the
    /// source's `chosen_color` ETB stamp (Iona, Shield of Emeria). Gated at
    /// the cast dispatch.
    OpponentsCantCastChosenColor,
    /// Void Winnower — "Your opponents can't cast spells with even mana
    /// values" (zero is even). Gated at the cast dispatch off the spell's
    /// printed mana value.
    OpponentsCantCastEvenMv,
    /// Angelic Arbiter — "Each opponent who cast a spell this turn can't
    /// attack with creatures." Gated in `declare_attackers` off the declaring
    /// player's `spells_cast_this_turn`.
    OpponentsWhoCastCantAttack,
    /// Bloodthirsty Blade, Redemption Arc — "equipped / enchanted creature
    /// is goaded" (CR 701.15), by this permanent's controller. Read by
    /// `GameState::goaders`; no layer effect.
    AttachedIsGoaded,
    /// Galea, Kindler of Hope — "when you cast an Equipment spell this way [off
    /// the top of your library], it gains 'When this Equipment enters, attach
    /// it to target creature you control.'" Read by the library-top cast path.
    LibraryTopEquipmentAttachesOnEntry,
    /// "As this becomes attached to a creature, choose a color" (Sanctuary
    /// Blade): the choice is part of the attachment, made before any player
    /// gets priority, not a trigger. Read by `apply_as_attached_choices`.
    ChooseColorAsAttached,
    /// "As this Equipment becomes attached to a creature, choose a creature
    /// card name and a creature type. Equipped creature's name and creature
    /// type are the last chosen name and creature type" (Psychic Paper). Chosen
    /// with the attachment (`apply_as_attached_choices`); the rename is a
    /// copiable-value edit on the host (CR 707.9b) lasting while attached (CR
    /// 611.2c, the `WhileSourceAttached` copy sweep).
    AttachedTakesChosenNameAndType,
    /// "Enchanted creature … is named [name]" (Honest Work's Humble Merchant):
    /// the [`AttachedTakesChosenNameAndType`](Self::AttachedTakesChosenNameAndType)
    /// rename with the name printed, not chosen.
    AttachedIsNamed {
        #[serde(with = "crate::static_str_serde")]
        name: crate::static_str_serde::StaticStr,
    },
    /// "Enchanted creature is a copy of the chosen creature" (Metamorphic
    /// Alteration, CR 707.2): applied with each attachment by
    /// `apply_as_attached_choices`, from the chosen creature's copiable values
    /// as the effect first began to apply; ends with the attachment (CR 611.2c).
    AttachedIsCopyOfChosen,
    /// "As this becomes attached to a creature, choose an exiled creature card used to craft
    /// this. Equipped creature is a copy of the last chosen card" (Dinosaur Headdress).
    AttachedIsCopyOfCraftCard,
    /// Marker: `GameState::combat_history` is kept while this is out
    /// (`R::InCombatSinceYourLastUpkeep`).
    RemembersCombat,
    /// "Triggered abilities you control can't cause you to sacrifice or
    /// exile creature tokens you control" (The Master, Multiplied). Read by
    /// `game/token_shield.rs` while one of its controller's triggered
    /// abilities resolves, and by the end-of-combat token cleanup (myriad's
    /// "exile the tokens at end of combat" is such a trigger).
    YourTriggersCantRemoveYourCreatureTokens,
    /// Thundermane Dragon — "if you cast a creature spell this way [off the
    /// top of your library, matching `filter`], it gains haste until end of
    /// turn." Read by the library-top cast path, not a trigger.
    LibraryTopCastGainsHaste { filter: crate::card::SelectionRequirement },
    /// Angelic Arbiter — "Each opponent who attacked with a creature this turn
    /// can't cast spells." Gated at the cast dispatch off the caster's
    /// `Player.attacked_this_turn`.
    OpponentsWhoAttackedCantCast,
    /// Sandswirl Wanderglyph — "Each opponent who attacked you or a
    /// planeswalker you control this turn can't cast spells." The same cast
    /// gate, keyed on whom they attacked (`attacked_players_this_turn` /
    /// `attacked_walkers_of_this_turn`).
    OpponentsWhoAttackedYouCantCast,
    /// Lavinia, Azorius Renegade — "Each opponent can't cast noncreature spells
    /// with mana value greater than the number of lands that player controls."
    /// Gated at the cast dispatch against the caster's live land count.
    OpponentsCantCastNoncreatureAboveLandCount,
    /// Void Winnower — "Your opponents can't block with creatures with even
    /// mana values" (zero is even). Consulted in the block-legality check.
    OpponentsCantBlockWithEvenMv,
    /// "Goaded creatures your opponents control can't block" (Bothersome
    /// Quasit). Shares Void Winnower's block-lock presence gate.
    OpponentsGoadedCreaturesCantBlock,
    /// CR 701.15 — "Creatures your opponents control with power less than
    /// [this]'s power are goaded" (Baeloth Barrityl). Read by
    /// `GameState::goaders`; the powers compared are each instance's own
    /// (printed, pumps, counters), not layer anthems, so goad never asks the
    /// layer system.
    OpponentCreaturesWithLesserPowerAreGoaded,
    /// CR 701.15 — "Other creatures with the same name as this creature are
    /// goaded" (Mocking Doppelganger's copy rider). Read by `goaders`.
    OthersNamedLikeThisAreGoaded,
    /// CR 701.15 — "All [filter] are goaded" (Koloth, Tribble Hunter's
    /// Tribbles), goaded by this permanent's controller. Read by `goaders`.
    MatchingAreGoaded { filter: SelectionRequirement },
    /// "Each [creature_type] creature gets +P/+T for each *other*
    /// [creature_type] on the battlefield" (Sliver Legion). State-aware:
    /// gathered with the live battlefield count, one effect per matching
    /// permanent.
    PumpPTPerOtherOfType {
        creature_type: crate::card::CreatureType,
        power: i32,
        toughness: i32,
    },
    /// "Each creature gets +P/+T for each other creature on the battlefield that
    /// shares a creature type with it" (Coat of Arms, CR 702-adjacent tribal
    /// anthem). Resolved state-aware in `gather_continuous_effects`: one
    /// per-creature layer-7 effect scaled by the count of other creatures
    /// sharing ≥1 creature type (Changeling shares every type). Affects every
    /// creature on the battlefield, all controllers.
    PumpPerSharedType { power: i32, toughness: i32 },
    /// "Each nontoken creature you control gets +P/+T for each other creature
    /// you control with the same name as that creature" (Mirror Box). Resolved
    /// state-aware in `gather_continuous_effects` beside
    /// [`Self::PumpPerSharedType`] (they share its pre-scan bit): one
    /// per-creature layer-7c effect scaled by that creature's same-name count.
    /// Face-down creatures have no name (CR 708.2) and match nothing.
    PumpPerSameNameCreatureYouControl { power: i32, toughness: i32 },
    /// Each creature `applies_to` matches gets +`per_power`/+`per_toughness`
    /// for each of *its own* creature types, capped at `max` types (CR 613.7c
    /// layer-7 per-target dynamic pump). Diligent Zookeeper's "+1/+1 for each
    /// of its creature types, to a maximum of 10."
    PumpPTPerOwnCreatureType {
        applies_to: Selector,
        per_power: i32,
        per_toughness: i32,
        max: u32,
    },
    /// "[applies_to] you control get +per/+per for each [count_filter] you
    /// control" — a team anthem scaling with a controlled-permanent count
    /// (Warrior of Light: legendary creatures, `applies_to == count_filter`).
    /// Both filters are controller-relative. With `count_graveyard`, matching
    /// cards in the controller's graveyard count too (Cid, Timeless Artificer).
    /// Resolved live in `gather_continuous_effects_inner`.
    PumpTeamByControlledPermanents {
        applies_to: SelectionRequirement,
        count_filter: SelectionRequirement,
        per_power: i32,
        per_toughness: i32,
        #[serde(default)]
        count_graveyard: bool,
        /// "for each OTHER [count_filter] you control" — an affected permanent
        /// that itself matches `count_filter` doesn't count itself (Heroes'
        /// Podium). Defaults to false.
        #[serde(default)]
        exclude_self: bool,
        /// "+1/+1 for each of its colors" (Knight of New Alara): each affected
        /// permanent counts its own printed colors instead of `count_filter`.
        #[serde(default)]
        per_own_color: bool,
        /// "+1/+1 for each +1/+1 counter on it" (Clamavus): each affected
        /// permanent counts its own counters of this kind instead of
        /// `count_filter`.
        #[serde(default)]
        per_own_counter: Option<crate::card::CounterType>,
        /// Chroma — "+1/+1 for each white mana symbol in its mana cost" (Light
        /// from Within): each affected permanent counts its own pips of this
        /// color instead of `count_filter`.
        #[serde(default)]
        per_own_pips: Option<crate::mana::Color>,
        /// "Each [applies_to]" — every player's, not only yours (Thelon of
        /// Havenwood's Fungi). Meaningful with `per_own_counter` / `per_own_pips`.
        #[serde(default)]
        any_controller: bool,
    },
    /// CR 121.2a — "If you would draw a card, you may instead search your
    /// library for a card, put that card into your hand, then shuffle."
    /// A controller-scoped, optional draw replacement (Archmage Ascension,
    /// usually behind `WhileCountersAtLeast`).
    MayReplaceDrawWithTutor,
    /// CR 121.2a — "If you would draw a card, you may skip that draw instead"
    /// (Obstinate Familiar). Controller-scoped and optional; the auto policy
    /// skips only when the library is empty (the draw that would otherwise
    /// lose the game).
    ControllerMaySkipDraws,
    /// CR 121.2a — "If you would draw a card, you may put a [kind] counter on
    /// this instead" (Pursuit of Knowledge). Controller-scoped and optional;
    /// offered only while this has fewer than `stop_at` counters of `kind`
    /// (the count its payoff spends), so the auto policy banks exactly that.
    MayReplaceDrawWithCounter { kind: crate::card::CounterType, stop_at: u32 },
    /// "[applies_to] you control get +per/+per for each Equipment attached to
    /// *this creature*" (Armament Master). The attachment-scaled sibling of
    /// `PumpTeamByControlledPermanents`, which counts board-wide instead.
    PumpTeamPerAttachmentOnSource {
        applies_to: SelectionRequirement,
        attachment_filter: SelectionRequirement,
        per_power: i32,
        per_toughness: i32,
        /// Count the attachments on each affected creature instead of on the
        /// source — "each creature you control gets +2/+0 for each Equipment
        /// attached to it" (Bruenor Battlehammer).
        #[serde(default)]
        each_counts_its_own: bool,
    },
    /// "As long as this has `n` or more `kind` counters on it, it's an
    /// (artifact) creature." War Balloon (3+ fire counters). Emits a layer-4
    /// `AddCardType(Creature)` self-effect while the count holds; the printed
    /// P/T already carry the creature stats.
    SelfIsCreatureWhileCountersAtLeast { kind: crate::card::CounterType, n: u32 },
    /// "As long as this has `n` or more `kind` counters on it, it has
    /// `keyword`." The keyword-granting sibling of
    /// `SelfIsCreatureWhileCountersAtLeast` (Idol of False Gods — annihilator 2
    /// once it has eight +1/+1 counters). Emits a layer-6 keyword-grant
    /// self-effect while the count holds.
    SelfHasKeywordWhileCountersAtLeast {
        kind: crate::card::CounterType,
        n: u32,
        keyword: crate::card::Keyword,
    },
    /// "[permanents] are [card type] in addition to their other types" — a
    /// layer-4 additive `AddCardType` over everything `applies_to` resolves to
    /// (Toph, the First Metalbender: "nontoken artifacts you control are lands").
    /// Graaz — "Other creatures you control have base power and toughness
    /// 5/3" (layer 7b over a CardMatch filter).
    SetBasePtForFilter {
        applies_to: Selector,
        power: i32,
        toughness: i32,
    },
    /// The live-magnitude sibling of `SetBasePtForFilter` — "creatures you
    /// control have base power and toughness each equal to [value]"
    /// (Porcelain Gallery). Both `Value`s are evaluated with the static's
    /// source as context on every layer pass.
    SetBasePtForFilterFromValue {
        applies_to: Selector,
        power: Value,
        toughness: Value,
    },
    /// Graaz — "… and are Juggernauts in addition to their other creature
    /// types" (layer 4 additive creature type over a CardMatch filter).
    AddCreatureTypeToMatching {
        applies_to: Selector,
        creature_type: crate::card::CreatureType,
    },
    /// CR 205.3 / 613.1d — "[matching creatures] are every creature type" as a
    /// layer-4 type effect, not a changeling grant: losing all abilities
    /// (layer 6) leaves it (Omo, Maskwood Nexus). Reads as changeling.
    EveryCreatureType { applies_to: Selector },
    /// CR 205.3 / 613.1d — "[matching creatures] lose all creature types"
    /// (Curse of Conformity). Layer 4, resolved live so `applies_to` may be a
    /// `ControlledBy` seat.
    MatchingLoseAllCreatureTypes { applies_to: Selector },
    AddCardTypeToMatching {
        applies_to: Selector,
        card_type: crate::card::CardType,
        /// Artifact subtype added alongside the type — "other creatures are
        /// Food artifacts in addition to their other types" (Ygra).
        #[serde(default)]
        artifact_subtype: Option<crate::card::ArtifactSubtype>,
    },
    /// CR 613 — each other non-Aura enchantment becomes a creature (layer 4)
    /// with base power and toughness each equal to its mana value (layer 7b).
    /// Opalescence (`yours_only: false`, always on) and Starfield of Nyx
    /// (`yours_only: true`, `requires_five: true` — active only while its
    /// controller has five or more enchantments). Materialized state-aware in
    /// `gather_continuous_effects_inner` since the gate reads the board.
    NonAuraEnchantmentsAreCreatures {
        #[serde(default)]
        yours_only: bool,
        #[serde(default)]
        requires_five: bool,
    },
    /// CR 613 — each noncreature artifact becomes an artifact creature
    /// (layer 4) with base power and toughness each equal to its mana value
    /// (layer 7b). March of the Machines.
    /// `yours`: only the controller's (Karn's vanguard card).
    NoncreatureArtifactsAreCreatures { yours: bool },
    /// CR 205.4 / 613.1d — "All lands are no longer snow" (Melting): each
    /// permanent matching `filter` loses `supertype` (layer 4).
    MatchingLoseSupertype { filter: SelectionRequirement, supertype: crate::card::Supertype },
    /// CR 613 — "Lands you control are `power`/`toughness` creatures with
    /// [keywords]. They're still lands" (Natural Emergence). Layer 4 adds the
    /// Creature type, layer 7b sets the base P/T, layer 6 grants the keywords.
    MatchingLandsAreCreatures {
        filter: SelectionRequirement,
        power: i32,
        toughness: i32,
        #[serde(default)]
        keywords: Vec<Keyword>,
        /// Layer-4 creature types the animation grants (Ambush Commander's
        /// "are 1/1 green Elf creatures"). Empty leaves the type line bare.
        #[serde(default)]
        creature_types: Vec<crate::card::CreatureType>,
        /// Layer-5 colours the animation sets. Empty keeps the land colourless.
        #[serde(default)]
        colors: Vec<crate::mana::Color>,
    },
    /// CR 613 layer 4 — "All nonland permanents are legendary" (Leyline of
    /// Singularity). Adds the Legendary supertype to every nonland permanent
    /// on the battlefield, so the legend rule (CR 704.5j) collapses duplicates
    /// by name across all players. Materialized in
    /// `gather_continuous_effects_inner` (scans the live battlefield).
    AllNonlandPermanentsAreLegendary,
    /// CR 205.4 / 613.1d — "Permanents with [counter] counters on them are
    /// [supertype]" (Rimefeather Owl's ice counters make permanents snow).
    /// Materialized in `gather_continuous_effects_inner` beside the
    /// Legendary scans.
    PermanentsWithCounterHaveSupertype { counter: crate::card::CounterType, supertype: crate::card::Supertype },
    /// CR 205.4 / 613.1d — "Enchanted creature is legendary" (On Serra's
    /// Wings), "Enchanted land is snow" (Glittering Frost): the permanent
    /// this Aura or Equipment is attached to gains the supertype in layer 4.
    /// Materialized in `gather_continuous_effects_inner`, beside the Leyline.
    AttachedHasSupertype(crate::card::Supertype),
    /// Strip a keyword from matching permanents (CR 613 layer 6) — "creatures
    /// your opponents control lose hexproof and shroud" (Nowhere to Run). A
    /// layer-6 `Modification::RemoveKeyword`, the mirror of `GrantKeyword`.
    LoseKeyword { applies_to: Selector, keyword: Keyword },
    /// CR 113.11 — "lose [keyword] and can't have or gain [keyword]" (the
    /// Theros Archetypes). Beats any grant regardless of timestamp; a
    /// layer-6 `Modification::CantHaveKeyword`.
    CantHaveKeyword { applies_to: Selector, keyword: Keyword },
    /// Replace ETB for matching permanents ("enters tapped").
    EntersTapped { applies_to: Selector },
    /// "This permanent enters tapped unless [condition]" (Horned Loch-Whale —
    /// "enters tapped unless it's your turn"). The conditional sibling of
    /// `EntersTapped`: affected permanents enter tapped only when `condition`
    /// (evaluated with the source as context) is *false*. Applied in
    /// `apply_enters_tapped_replacement`.
    EntersTappedUnless { applies_to: Selector, condition: Predicate },
    /// "Lands you control enter the battlefield untapped" (Spelunking, Amulet
    /// of Vigor-adjacent). An enters-untapped replacement that overrides any
    /// enters-tapped static for lands the source's controller controls.
    LandsEnterUntapped,
    /// "[filter] permanents you control enter untapped" — the filtered
    /// `LandsEnterUntapped` (Gond Gate's Gates).
    MatchingEnterUntapped { filter: SelectionRequirement },
    /// "Lethal damage dealt to matching creatures is determined by their power
    /// rather than their toughness" (Zilortha, Strength Incarnate / Mountain
    /// Goat). The SBA reads `power` as the lethal threshold for any creature
    /// `applies_to` matches.
    LethalDamageByPower { applies_to: Selector },
    /// Controller may play one additional land per turn.
    ExtraLandPerTurn,
    /// "You may play any number of lands on each of your turns" (Fastbond).
    AnyNumberOfLandPlays,
    /// "Each player may play an additional land during each of their turns"
    /// (Storm Cauldron): `ExtraLandPerTurn` for every player, whoever
    /// controls the source.
    ExtraLandPerTurnEachPlayer,
    /// Generic cost reduction for spells matching filter.
    CostReduction { filter: SelectionRequirement, amount: u32 },
    /// CR 601.2f — "Spells cost {N} less to cast" for EVERY player (Helm of
    /// Awakening), not just the source's controller.
    AllPlayersSpellsCostLess { amount: u32 },
    /// `AllPlayersSpellsCostLess` for spells matching `filter` only — Arcane
    /// Melee's "instant and sorcery spells cost {2} less", every caster.
    AllPlayersCostReduction { filter: SelectionRequirement, amount: u32 },
    /// "Players have no maximum hand size" — every player, not only the
    /// controller (Price of Knowledge). Read by `effective_max_hand_size`.
    AllPlayersNoMaximumHandSize,

    /// "Players don't lose the game for drawing from an empty library" (Mine, Mine, Mine!; CR 104.3c).
    NobodyLosesToEmptyLibrary,
    /// CR 601.2f — "[filter] spells you cast cost `less` less to cast", where
    /// `less` names COLORED pips (Ragemonger's "{B}{R} less"). Applied via
    /// `ManaCost::reduce_by_cost`, so an unmatched colored pip falls back to
    /// removing one generic instead. Mandatory, like every cost reduction.
    ColoredCostReduction { filter: SelectionRequirement, less: crate::mana::ManaCost },
    /// [`Self::ColoredCostReduction`] that "reduces only the amount of colored
    /// mana you pay" (Bard Class): a pip the spell's cost lacks reduces
    /// nothing rather than a generic.
    ColoredOnlyCostReduction { filter: SelectionRequirement, less: crate::mana::ManaCost },
    /// CR 601.2f / 118.3 — "As an additional cost to cast [filter] spells, you
    /// may pay 2 life. Those spells cost {C} less to cast if you paid life
    /// this way" (the Defiler cycle). One `{C}` pip becomes `{C/P}`: the
    /// payment already pays that with 2 life exactly when `C` is missing.
    PhyrexianPipForSpells { filter: SelectionRequirement, color: crate::mana::Color },
    /// "For each {C} in a cost, you may pay 2 life rather than pay that mana"
    /// (K'rrik, Son of Yawgmoth): every `{C}` pip of the controller's spells
    /// becomes `{C/P}`, which the payment covers with 2 life only when `C`
    /// is missing.
    PhyrexianPipsForAllSpells { color: crate::mana::Color },
    /// CR 601.2f — "[filter] spells you cast cost `more` more to cast", where
    /// `more` names COLORED pips (the Invasion Leech cycle's "{W} more"). Only
    /// the source's controller pays it; applied before any reduction so a
    /// discount can't eat the surcharge.
    ColoredSpellTax { filter: SelectionRequirement, more: crate::mana::ManaCost },
    /// Cost reduction for spells whose name matches the source's `named_card`
    /// (chosen via `Effect::NameCard`). Council of the Absolute — "spells with
    /// the chosen name you cast cost {2} less".
    NamedSpellCostReduction { amount: u32 },
    /// CR 702.36b — "Face-down creature spells you cast cost {N} less to cast"
    /// (Dream Chisel). The morph cast has no printed cost to filter on, so it
    /// gets its own static rather than a `CostReduction` filter.
    FaceDownSpellsCostLess { amount: u32 },
    /// Generic cost reduction equal to the controller's experience-counter
    /// count, for spells matching `filter` (Mizzix of the Izmagnus — "Instant
    /// and sorcery spells you cast cost {X} less, where X is the number of
    /// experience counters you have"). Generic-only; clamped at the generic pip.
    CostReductionPerControllerExperience { filter: SelectionRequirement },
    /// "[filter] spells you cast cost {1} less for each point of `amount`"
    /// — a value-scaled controller-wide reduction (Rakdos, Lord of Riots
    /// reads the life your opponents have lost this turn). Generic-only.
    CostReductionByValue { filter: SelectionRequirement, amount: crate::effect::Value },
    /// "Spells you cast cost {1} less to cast for each card type they share
    /// with cards exiled with this creature" (Cemetery Prowler; CR 601.2f).
    CostReductionPerTypeSharedWithExiled,
    /// Generic cost reduction equal to the source permanent's computed power,
    /// for spells matching `filter` (Golden-Tail Trainer — "Aura and Equipment
    /// spells you cast cost {X} less, where X is this creature's power").
    /// Generic-only; clamped at the generic pip.
    CostReductionBySourcePower { filter: SelectionRequirement },
    /// "The first [filter] spell you cast each turn costs {N} less to cast"
    /// (Serah Farron, Venat). Keyed on `Player.spell_ids_cast_this_turn`: the
    /// discount lapses once a matching spell has already been cast this turn.
    /// Generic-only, like every other flat reduction.
    FirstMatchingSpellEachTurnCostsLess { filter: SelectionRequirement, amount: u32 },
    /// "The first kicked spell you cast each turn costs {`amount`} less"
    /// (Vine Gecko) — keyed on `Player.kicked_spells_cast_this_turn`.
    FirstKickedSpellEachTurnCostsLess { amount: u32 },
    /// "The first [filter] spell you cast each turn costs {1} less to cast
    /// for each [kind] counter on this" (Zimone, Infinite Analyst). The
    /// per-counter sibling of `FirstMatchingSpellEachTurnCostsLess`.
    FirstMatchingSpellEachTurnCostsLessPerCounter { filter: SelectionRequirement, kind: crate::card::CounterType },
    /// Like `CostReduction`, but applies only while `condition` holds for the
    /// controller (Gran-Gran — "Noncreature spells you cast cost {1} less as
    /// long as there are three or more Lesson cards in your graveyard"). The
    /// predicate is evaluated from the controller's perspective. Generic-only.
    CostReductionWhile {
        filter: SelectionRequirement,
        amount: u32,
        condition: crate::effect::Predicate,
    },
    /// Generic cost reduction for spells the controller casts *from their
    /// graveyard* (Gravebreaker Lamia — "Spells you cast from your graveyard
    /// cost {1} less"). Applied only on the graveyard-cast paths (flashback /
    /// retrace / escape / disturb / aftermath); clamped at the generic pip.
    /// "Flashback costs you pay cost {N} less" (Catalyst Stone). Applies to
    /// the source controller's flashback casts only.
    FlashbackCostReduction { amount: u32 },
    /// "This spell costs {X} less to cast this way" on the flashback card
    /// itself (Visions of Glory): read off the card being cast, not the board.
    SelfFlashbackCostsLess { amount: crate::effect::Value },
    /// "Flashback costs your opponents pay cost {N} more" (Catalyst Stone) —
    /// the mirror of `FlashbackCostReduction`.
    OpponentFlashbackTax { amount: u32 },
    GraveyardCastCostReduction { amount: u32 },
    /// CR 702.187 — "Each nonland card in your graveyard has mayhem. The
    /// mayhem cost is equal to its mana cost" (Green Goblin's Goblin Formula).
    GraveyardNonlandHaveMayhem,
    /// CR 701.50 + 614.1a — "If a creature you control would connive,
    /// instead you draw a card, then that creature connives" (Leader,
    /// Super-Genius). Each instance draws one first.
    ConniveDrawsFirst,
    /// Generic cost reduction for spells the controller casts *from exile*
    /// (Doc Aurlock — "Spells you cast … from exile cost {2} less"). Applied on
    /// the exile-cast paths (foretell, adventure-creature, plotted, impulse
    /// pay-own-cost); clamped at the generic pip.
    ExileCastCostReduction { amount: u32 },
    /// `ExileCastCostReduction` for cards exiled WITH this source only
    /// (`exiled_with`) — Urianger Augurelt's "spells you cast this way cost
    /// {2} less".
    LinkedExileCastCostReduction {
        amount: u32,
        /// {`amount`} less for each opponent — "that spell has undaunted"
        /// (Durnan of the Yawning Portal, CR 702.125a).
        #[serde(default)]
        per_opponent: bool,
    },
    /// "Spells you cast from anywhere other than your hand cost {N} less"
    /// (Fortune Teller's Talent level 3): the top of the library, a
    /// graveyard, exile or the command zone. Generic mana only.
    NonHandCastCostReduction { amount: u32 },
    /// "Auras attached to permanents you control have umbra armor" (Umbra
    /// Mystic, CR 702.89) — read by `apply_umbra_armor` for the host's
    /// controller.
    AurasOnYourPermanentsHaveUmbraArmor,
    /// CR 614.8 — "If the attached land would be destroyed, instead sacrifice
    /// this and that land gains indestructible until end of turn" (Crackling
    /// Emergence, Harmonious Emergence).
    SacrificedToSaveAttached,
    /// "Players can't cast spells of the chosen type" (Archon of Valor's
    /// Reach) — the source's `chosen_card_type`, for every player.
    NoOneCastsChosenCardType,
    /// CR 614.1c — "As long as this is tapped, other permanents enter tapped.
    /// As long as it's untapped, other permanents enter untapped" (Archelos,
    /// Lagoon Mystic). Applied last in `apply_enters_tapped_replacement`.
    OthersEnterWithSourceTapState,
    /// CR 707.10 — "If you would copy a spell one or more times, instead copy
    /// it that many times plus an additional time" (Twinning Staff). Read by
    /// `copy_stack_spell_controlled` for the copies' controller.
    SpellCopiesPlusOne,
    /// "Casualty X. The copy isn't legendary and has starting loyalty X"
    /// (Ob Nixilis, the Adversary): read off the spell as its casualty copy
    /// is made, X being the sacrificed creature's power. No battlefield
    /// effect.
    CasualtyCopyLoyaltyFromSacrifice,
    /// "Each nonland card in your hand without foretell has foretell. Its
    /// foretell cost is equal to its mana cost reduced by {`reduce`}" (Dream
    /// Devourer, CR 702.143). A card foretold this way keeps that cost once
    /// exiled (`GameState::granted_foretell_costs`).
    HandNonlandCardsHaveForetell { reduce: u32 },
    /// "[filter] spells you cast have conspire" (Wort, the Raidmother, CR
    /// 702.78) — consulted with the printed keyword by the conspire cast path.
    /// `from_exile`: only spells cast from exile (Rassilon, the War
    /// President), which the conspire cast takes off a may-play grant.
    GrantConspireToSpells {
        filter: SelectionRequirement,
        #[serde(default)]
        from_exile: bool,
    },
    /// Generic cost reduction for the controller's Plot activations from hand
    /// (Doc Aurlock — "Plotting cards from your hand costs {2} less"). Applied
    /// in `plot_card`; clamped at the generic pip.
    PlotCostReduction { amount: u32 },
    /// "Ninjutsu abilities you activate cost {N} less to activate" (Silver-Fur
    /// Master). Applied in `ninjutsu`, commander ninjutsu included; clamped
    /// at the generic pip.
    NinjutsuCostReduction { amount: u32 },
    /// Like `CostReduction`, but only on turns other than the controller's
    /// (Naiad of Hidden Coves — "During turns other than yours, spells you
    /// cast cost {1} less"). Applied in `cost_reduction_for_spell` when the
    /// caster is not the active player.
    CostReductionDuringOpponentsTurn { filter: SelectionRequirement, amount: u32 },
    /// "Your Nth spell each turn costs `amount` less" (Highspire Bell-Ringer —
    /// second spell). Applied in `cost_reduction_for_spell` when the caster
    /// controls the source and is about to cast their `nth` spell this turn
    /// (i.e. `Player.spells_cast_this_game_turn == nth - 1`). Generic-only.
    CostReductionNthSpell { filter: SelectionRequirement, nth: u32, amount: u32 },
    /// "The first creature spell you cast each turn costs `amount` less"
    /// (Conduit of Ruin). Unlike `CostReductionNthSpell` (which keys off the
    /// total spell count), this gates on the controller's *creature*-spell
    /// count for the turn (`Player.creatures_cast_this_turn == 0`).
    /// Generic-only.
    CostReductionFirstCreatureSpell { amount: u32 },
    /// "The first instant or sorcery spell you cast each turn costs `amount`
    /// less" (Melek, Reforged Researcher). Gates on the controller's
    /// instant/sorcery-spell count for the turn
    /// (`Player.instants_or_sorceries_cast_this_turn == 0`). Generic-only.
    CostReductionFirstInstantOrSorcery { amount: u32 },
    /// The live-magnitude sibling: "… costs {U} (or {1}) less to cast for each
    /// [value]" (Eluge, the Shoreless Sea): colored pips first, then generic.
    FirstInstantOrSorceryColoredLessPer { less: crate::mana::ManaCost, per: Value },
    /// Generic cost reduction for spells whose chosen target matches
    /// `target_filter` (Killian, Ink Duelist: "spells you cast that target a
    /// creature cost {2} less"). Applied in `cast_spell_with_convoke` and its
    /// back-face / alt-cost siblings after the target is validated, clamped at
    /// the generic pips (CR 601.2f / 118.7a).
    CostReductionTargetingFilter {
        spell_filter: SelectionRequirement,
        target_filter: SelectionRequirement,
        amount: u32,
    },
    /// Damping-Sphere-style "spells cost {amount} more after the first
    /// spell that player casts each turn." `filter` narrows which spells
    /// are taxed; the cost increase is applied at cast time when the
    /// caster's `Player.spells_cast_this_game_turn >= 1`.
    AdditionalCostAfterFirstSpell { filter: SelectionRequirement, amount: u32 },
    /// "Each spell a player casts costs {1} more to cast for each other spell that player has
    /// cast this turn" (Damping Sphere).
    AdditionalCostPerEarlierSpell { amount: u32 },
    /// Thalia-style unconditional tax: spells matching `filter` cost
    /// `amount` more to cast, every time (no first-spell gate). Applied at
    /// cast time alongside `AdditionalCostAfterFirstSpell` in
    /// `extra_cost_for_spell`.
    AdditionalCost { filter: SelectionRequirement, amount: u32 },
    /// Drought — "Spells cost an additional 'Sacrifice a Swamp' to cast for
    /// each black mana symbol in their mana costs" (CR 601.2b; CR 107.4 —
    /// hybrid and Phyrexian black symbols count). Every player's spells, paid
    /// through the shared `AdditionalCastCost::SacrificePermanent` payer;
    /// activated abilities (auto-tapped mana abilities included) pay it in
    /// `activate_ability_into`.
    SacrificeSwampPerBlackSymbolToCast,
    /// Grand-Arbiter-style tax: spells matching `filter` cast by an opponent of
    /// the source's controller cost `amount` more (Sphinx's Decree, Thalia of
    /// Traben-for-opponents). Unlike `AdditionalCost`, the source's controller
    /// is exempt. Applied in `extra_cost_for_spell`.
    OpponentSpellsCostMore { filter: SelectionRequirement, amount: u32 },
    /// "The first [filter] spell each opponent casts each turn costs {N} more to cast" (Heartwood Storyteller Avatar).
    OpponentsFirstSpellEachTurnCostsMore { filter: SelectionRequirement, amount: u32 },
    /// "If an instant or sorcery spell you cast would cause you to draw one or more cards, draw an additional card", and
    /// it deals 1 additional damage to whatever it damages (Ral's Vanguard).
    YourInstantsAndSorceriesDrawAndDealOneMore,
    /// "You may play any colored card from your hand as a copy of a basic land card chosen at random that can produce
    /// mana of one of the card's colors" (Dakkon Blackblade Avatar): a land play, CR 305.1.
    ColoredHandCardsPlayAsRandomBasics,
    /// "Spells your opponents cast from graveyards or from exile cost {N}
    /// more to cast" (Aven Interrupter). The origin is the card's zone as the
    /// cost is figured, or the graveyard a hop-through-hand cast came from.
    OpponentSpellsFromGraveyardOrExileCostMore { amount: u32 },
    /// Jubilant-Skybonder-style "spells your opponents cast that target a
    /// [`target_filter`] permanent you control cost `amount` more" — a
    /// continuous target-tax read off the source's controller. Evaluated in
    /// `extra_cost_for_spell` against the spell's chosen target; the tax only
    /// applies to spells cast by an opponent of the source's controller.
    /// `per_target`: each such permanent has the ability, so a spell aimed at two
    /// of them pays twice (Jubilant Skybonder, Callaphe); "that target a … you
    /// control" is one tax (Kopala). `target_filter` may name you (Monastery Siege).
    TaxOpponentSpellsTargeting {
        target_filter: SelectionRequirement,
        amount: u32,
        #[serde(default)]
        per_target: bool,
    },
    /// The activated-ability half of `TaxOpponentSpellsTargeting`: "abilities
    /// your opponents activate that target a [filter] you control cost {N}
    /// more to activate" (Kopala, Warden of Waves).
    TaxOpponentAbilitiesTargeting { target_filter: SelectionRequirement, amount: u32 },
    /// "Spells your opponents cast that target this creature cost `amount` more
    /// to cast" (Sphinx of New Prahv). The self-scoped sibling of
    /// `TaxOpponentSpellsTargeting`: the tax applies only when the chosen
    /// target is the source permanent itself. Read in `extra_cost_for_spell`.
    TaxOpponentSpellsTargetingThis { amount: u32 },
    /// "Spells your opponents cast that target this creature cost an
    /// additional `life` life to cast" (Terror of the Peaks) — an additional
    /// cost, so CR 119.4 gates the cast. Read by `life_tax_for_spell`.
    LifeTaxOpponentSpellsTargetingThis { life: u32 },
    /// Elderwood Scion — "spells you cast that target this creature cost
    /// {amount} less". Read with the cast's chosen target by
    /// `cost_reduction_for_spell`. `any_caster`: any player's spells
    /// (Spellwild Ouphe); `opponents_only`: only its controller's opponents'
    /// (Accursed Witch). On a Curse, "this" is the player it enchants
    /// (Infectious Curse's "spells you cast that target enchanted player").
    CostReductionForYourSpellsTargetingThis {
        amount: u32,
        #[serde(default)]
        any_caster: bool,
        #[serde(default)]
        opponents_only: bool,
    },
    /// "Each [`spell_filter`] spell costs {1} more to cast for each
    /// [`count_filter`] its controller controls" (Hum of the Radix). The tax
    /// scales off the *caster's* board, not the source's, and applies to every
    /// player. Read in `extra_cost_for_spell`.
    SpellTaxPerControllerPermanent {
        spell_filter: SelectionRequirement,
        count_filter: SelectionRequirement,
    },
    /// Card-intrinsic "This spell costs {X} less to cast, where X is the
    /// greatest power among creatures you control" (The Great Henge). Read by
    /// `cost_reduction_for_spell` off the *spell being cast* (not battlefield
    /// permanents), so it only discounts its own cast. Generic-only; clamped by
    /// `ManaCost::reduce_generic`. No continuous-layer effect.
    SelfCostReducedByGreatestPower,
    /// Card-intrinsic "This spell costs {X} less to cast, where X is the total
    /// power of creatures you control" (Ghalta, Primal Hunger). Read by
    /// `cost_reduction_for_spell` off the *spell being cast*. Generic-only;
    /// clamped by `ManaCost::reduce_generic`. No continuous-layer effect.
    SelfCostReducedByTotalPower,
    /// Card-intrinsic "This spell costs {1} less to cast for each creature card
    /// in your graveyard" (Ghoultree). Read by `cost_reduction_for_spell` off
    /// the *spell being cast*. Generic-only; clamped by `ManaCost::reduce_generic`.
    SelfCostReducedPerCreatureInGraveyard,
    /// Card-intrinsic "This spell costs {`per`} less to cast for each card in
    /// your graveyard matching `filter`" — the generalized sibling of
    /// `SelfCostReducedPerCreatureInGraveyard`. Serpent of the Pass ({1} less
    /// per noncreature, nonland card). Generic-only; clamped by the caller.
    SelfCostReducedPerGraveyardCardMatching {
        filter: SelectionRequirement,
        per: u32,
    },
    /// Card-intrinsic "This spell costs {`per`} less to cast for each permanent
    /// you control matching `filter`" — Affinity for [type] (Allies at Last —
    /// Affinity for Allies). Generic-only; clamped by the caller.
    SelfCostReducedPerPermanentMatching {
        filter: SelectionRequirement,
        per: u32,
    },
    /// Card-intrinsic "This spell costs {1} less to cast for each card type
    /// among cards in your graveyard" (Emrakul, the Promised End). Distinct
    /// card types, not card count. Generic-only; clamped by the caller.
    SelfCostReducedPerCardTypeInGraveyard,
    /// Card-intrinsic "This spell costs {X} less to cast, where X is the
    /// total mana value of noncreature artifacts you control" (Metalwork
    /// Colossus). Generic-only; clamped by the caller.
    SelfCostReducedByNoncreatureArtifactMv,
    /// "You don't lose the game for having 0 or less life. As long as you
    /// have 0 or less life, all damage is dealt to you as though its source
    /// had infect." (Phyrexian Unlife.) Gates the CR 704.5a loss SBA and
    /// flips both player-damage funnels to poison at ≤ 0 life.
    ControllerDoesntLoseFromLife,
    /// "You don't lose the game for having 0 or less life" with no infect
    /// rider — Pact Weapon, gated `WhileCondition(WhileSourceAttached)`.
    /// Read by `GameState::player_zero_life_waived` at the CR 704.5a SBA.
    ControllerDoesntLoseForZeroLife,
    /// Yasharn, Implacable Earth — "Players can't pay life or sacrifice
    /// nonland permanents to cast spells or activate abilities." Read by
    /// `GameState::cost_life_payable` (every spell / ability life-cost gate,
    /// Phyrexian mana included) and `can_be_sacrificed_for_cost` (activation
    /// sacrifice costs).
    PlayersCantPayLifeOrSacrificeNonlandForCosts,
    /// Card-intrinsic "This spell costs {amount} less to cast if a creature died
    /// this turn" (Bone Picker). Generic-only; clamped by `ManaCost::reduce_generic`.
    SelfCostReducedIfCreatureDiedThisTurn { amount: u32 },
    /// Card-intrinsic "This spell costs {amount} less to cast if [condition]"
    /// (Avatar of Hope — "if you have 3 or less life"). Evaluated for the
    /// caster at cast time. Generic-only; clamped by `ManaCost::reduce_generic`.
    SelfCostReducedIfPredicate { amount: u32, condition: Predicate },
    /// CR 509.1b — "…can block an additional creature each combat for each
    /// Equipment attached to it" (Kemba's Legion). Folded into `max_blocks_on`.
    SelfCanBlockAdditionalPerAttachedEquipment,
    /// Card-intrinsic "This spell costs {X} less to cast, where X is your
    /// Domain" (CR 702.43 — Leyline Binding). Read by `cost_reduction_for_spell`
    /// off the *spell being cast*; the count is the distinct basic land types
    /// among the caster's lands (0–5). Generic-only; clamped by
    /// `ManaCost::reduce_generic`. No continuous-layer effect.
    SelfCostReducedByDomain { per: u32 },
    /// Card-intrinsic "This spell costs {X} less to cast, where X is the number
    /// of differently named lands you control" (Fungal Colossus). Read by
    /// `cost_reduction_for_spell` off the *spell being cast*. Generic-only;
    /// clamped by `ManaCost::reduce_generic`. No continuous-layer effect.
    SelfCostReducedByDistinctLandNames,
    /// Card-intrinsic "This spell costs {amount} less to cast during your turn"
    /// (Mental Modulation). Read by `cost_reduction_for_spell` off the spell
    /// being cast when the caster is the active player. Generic-only; clamped by
    /// `ManaCost::reduce_generic`. No continuous-layer effect.
    SelfCostReducedDuringYourTurn { amount: u32 },
    /// "Dash costs you pay cost {amount} less" (Warbringer) — read off the
    /// battlefield by the dash cast path for the static's controller only.
    ControllerDashCostsLess { amount: u32 },
    /// "This spell costs {X} less to cast, where X is your devotion to
    /// `colors`" (Daybreak Chimera; CR 700.5). Read by
    /// `cost_reduction_for_spell` off the spell being cast; generic only,
    /// clamped by `ManaCost::reduce_generic`.
    SelfCostReducedByDevotion { colors: Vec<crate::mana::Color> },
    /// "This spell costs {N} less to cast for each card you've discarded
    /// this turn" (Hollow One). Card-intrinsic; read by
    /// `cost_reduction_for_spell` off `Player.cards_discarded_this_turn`.
    SelfCostReducedPerDiscardThisTurn { per: u32 },
    /// "This spell costs {N} less to cast for each creature you attacked with
    /// this turn" (Search Party Captain), read by `cost_reduction_for_spell`
    /// off `Player.creatures_attacked_this_turn`; generic only. With
    /// `all_players`, every player's attackers count (Witchstalker Frenzy).
    SelfCostReducedPerCreatureAttackedThisTurn {
        per: u32,
        #[serde(default)]
        all_players: bool,
    },
    /// CR 702.125 — Undaunted: "This spell costs `per` less to cast for each
    /// opponent." Read off the spell being cast in `cost_reduction_for_spell`.
    /// Generic-only.
    SelfCostReducedPerOpponent { per: u32 },
    /// "This spell costs {N} less to cast for each other spell cast this
    /// turn" (Thrasta). Counts every player's casts; this spell isn't cast
    /// yet at cost time, so no self-exclusion is needed. Generic-only.
    SelfCostReducedPerSpellCastThisTurn { per: u32 },
    /// Card-intrinsic "This spell costs `amount` less to cast if you control a
    /// permanent matching each of `filters`" (Of One Mind — a Human creature
    /// *and* a non-Human creature). Read by `cost_reduction_for_spell` off the
    /// *spell being cast*; the discount applies only when every filter has at
    /// least one match among the caster's permanents. Generic-only.
    SelfCostReducedIfControlEach { filters: Vec<SelectionRequirement>, amount: u32 },
    /// Card-intrinsic "This spell costs `amount` less to cast if `condition`"
    /// (Gigastorm Titan — you've cast another spell this turn; Lashwhip Predator
    /// — your opponents control 3+ creatures). The predicate is evaluated at
    /// cost time with the caster as controller. Generic-only, clamped.
    SelfCostReducedIf { condition: Predicate, amount: u32 },
    /// "[Condition], this spell costs {N} more to cast" (Hurkyl's Final
    /// Meditation off your turn), read off the spell being cast.
    SelfCostIncreasedIf { condition: Predicate, amount: u32 },
    /// The COLORED sibling of `SelfCostReducedIf` — "This spell costs
    /// {U}{U}{U} less to cast if an opponent has drawn four or more cards
    /// this turn" (Even the Score). Folded into
    /// `colored_cost_reduction_for_spell` with the caster as controller.
    SelfColoredCostReducedIf { condition: Predicate, less: crate::mana::ManaCost },
    /// The per-count sibling — "This spell costs {G} less to cast for each
    /// green creature you control" (Khalni Hydra): `less` once per `count`,
    /// read from the caster's side. Colored pips only ever reduce matching
    /// pips (CR 601.2f).
    SelfColoredCostReducedPer { less: crate::mana::ManaCost, count: Value },
    /// "This spell costs {1} less to cast for each [amount]" with the count
    /// read off a `Value` from the caster's side (Licia, Sanguine Tribune:
    /// life gained this turn).
    SelfCostReducedByValue { amount: Value },
    /// "Each player can't cast more than one spell each turn" (Rule of Law,
    /// Eidolon of Rhetoric, Archon of Emeria). Enforced at the central
    /// `perform_action` cast gate against `Player.spells_cast_this_game_turn`.
    OneSpellPerTurn,
    /// "You can't cast more than one spell each turn" — `OneSpellPerTurn`
    /// binding only the source's controller (Colfenor's Plans).
    ControllerOneSpellPerTurn,
    /// "You can cast spells only during your turn and you can cast no more
    /// than `max` spells each turn" (Fires of Invention). Binds the source's
    /// controller only; enforced beside `OneSpellPerTurn`.
    ControllerCastsOnlyOnTurnUpTo { max: u32 },
    /// CR 303.4a — "Enchanted player can't cast more than one spell each turn"
    /// (Curse of Exhaustion). Scoped to the source Aura's enchanted seat.
    EnchantedPlayerOneSpellPerTurn,
    /// "Each opponent can't cast more than one spell each turn" — the
    /// one-sided sibling of `OneSpellPerTurn`, scoped to the source's
    /// opponents (I Bask in Your Silent Awe).
    OpponentsOneSpellPerTurn,
    /// "Each player can't cast more than one noncreature spell each turn"
    /// (Deafening Silence). Enforced at the central `perform_action` cast gate
    /// against `Player.noncreature_spells_cast_this_turn`.
    OneNoncreatureSpellPerTurn,
    /// "Each player who has cast a nonartifact spell this turn can't cast
    /// additional nonartifact spells" (Ethersworn Canonist). Enforced at the
    /// central `perform_action` cast gate against
    /// `Player.nonartifact_spells_cast_this_turn`.
    OneNonartifactSpellPerTurn,
    /// "Each player can't cast more than one non-Phyrexian spell each turn"
    /// (Phyrexian Censor), against `Player.non_phyrexian_spells_cast_this_game_turn`.
    OneNonPhyrexianSpellPerTurn,
    /// "Each spell costs {N} more to cast except during its controller's turn"
    /// (Defense Grid). A generic-mana tax folded into `extra_cost_for_spell`,
    /// skipped when the caster is the active player.
    SpellsCostMoreExceptOnControllerTurn { amount: u32 },
    /// CR 601.2f — "Spells of the chosen type cost {amount} more to cast"
    /// (Arachne, Psionic Weaver): every player's spells sharing a card type
    /// with the source's `chosen_card_type`.
    ChosenCardTypeSpellsCostMore { amount: u32 },
    /// CR 104.3c override — "If you would draw a card while your library has
    /// no cards in it, you win the game instead" (Laboratory Maniac, Jace,
    /// Wielder of Mysteries, Thassa's Oracle's gate). Consulted by
    /// `lose_to_empty_draw`.
    WinInsteadOfDrawFromEmpty,
    /// CR 614 — "If you would draw a card while your library has no cards in
    /// it, instead return a creature card from your graveyard to the
    /// battlefield. If you can't, you lose the game" (Out of the Tombs).
    ReanimateInsteadOfDrawFromEmpty,
    /// CR 104.3d — "You can't lose the game and your opponents can't win the
    /// game" (Platinum Angel). Consulted by the SBA loss checks,
    /// `lose_to_empty_draw`, and the win/lose one-shot effects.
    ControllerCantLoseGame,
    /// "[This] can't leave the battlefield as long as a [filter] is on the battlefield" (Xenagos Ascended).
    CantLeaveWhile { filter: SelectionRequirement },
    /// A `Keyword::Ward` standing in for "whenever this becomes the target of a *spell* an opponent controls, counter that
    /// spell unless ..." (Reality Smasher).
    WardHearsOnlySpells,
    /// "You can't lose the game" and no more (Lich's Mastery): an opponent can still win it (CR 104.2b).
    ControllerCantLose,
    /// CR 615 — "As long as this is untapped, if a creature would deal combat
    /// damage to you, prevent N of that damage" (Thunderstaff). Shaves N off
    /// each damaging creature's combat damage to the source's controller.
    ReduceCombatDamageToControllerWhileUntapped(u32),
    /// CR 615 — "If a creature would deal combat damage to you and/or one or
    /// more creatures you control, prevent X of that damage, where X is the
    /// number of `counter` counters on this" (Cover of Winter). Shaved per
    /// combat damage event in the prevention funnel.
    ReduceCreatureCombatDamageToYouAndYoursByCounters { counter: crate::card::CounterType },
    /// CR 614.9 — "As long as this creature is untapped, all combat damage
    /// that would be dealt to you by unblocked creatures is dealt to this
    /// creature instead" (Weathered Bodyguards). Read by
    /// the combat-damage-to-player path beside Turn the Tables' redirect.
    AbsorbUnblockedCombatDamageWhileUntapped,
    /// The same with "all damage", noncombat included (Veteran Bodyguard).
    AbsorbUnblockedDamageWhileUntapped,
    /// CR 615.10 — "If a [filter] source would deal damage to you, prevent
    /// `amount` of that damage" (Sphere of Purity). Applies separately to each
    /// damage event, combat or not, and only to damage aimed at the controller.
    ReduceDamageToControllerFromSource { filter: SelectionRequirement, amount: u32 },
    /// CR 702.16 — "you have protection from [filter]" (Gor Muldrak's
    /// Salamanders): damage from a matching source to the controller is
    /// prevented (702.16e) and a matching source can't target them (702.16b).
    ControllerProtectionFromMatching { filter: SelectionRequirement },
    /// CR 104.3d flip side — "You can't win the game and your opponents
    /// can't lose the game" (Abyssal Persecutor).
    ControllerCantWinGame,
    /// CR 614 — "Damage that would reduce your life total to less than 1
    /// reduces it to 1 instead" (Worship, gated on controlling a creature
    /// via `requires_creature`). Applied at the damage-to-player life sites;
    /// the damage is still dealt (triggers fire), only the life change is
    /// clamped.
    DamageWontReduceControllerLifeBelowOne { requires_creature: bool },
    /// CR 614 — "As long as you have `floor` or more life, damage that would
    /// reduce your life total to less than `floor` reduces it to `floor`
    /// instead" (Elderscale Wurm). Read beside the floor-of-one statics.
    DamageWontReduceControllerLifeBelowWhileAtLeast { floor: u32 },
    /// CR 120.3a / 614 — "damage doesn't cause you to lose life" (Archon of
    /// Coronation, gated on being the monarch through `WhileCondition`). The
    /// damage is still dealt — combat damage still makes its dealer's
    /// controller the monarch — only the life change is replaced.
    DamageDoesntCauseControllerLifeLoss,
    /// CR 601.2b — card-intrinsic optional additional cost: "you may sacrifice
    /// any number of creatures; this spell costs {N} less to cast for each."
    /// `per` is the per-creature generic reduction. Carried on the spell's own
    /// `static_abilities`; cast via `GameAction::CastSpellSacrificeReduce`
    /// (Awaken the Blood Avatar). No continuous-layer effect.
    SacrificeCostReduction { per: u32 },
    /// "As an additional cost to cast this spell, you may exile any number of
    /// [filter] cards from your hand. This spell costs {N} less to cast for
    /// each card exiled this way." (the Marches). The pitch sibling of
    /// `SacrificeCostReduction`, cast through the same
    /// `GameAction::CastSpellSacrificeReduce` with hand cards in `sacrifices`.
    ExileFromHandCostReduction { per: u32, filter: crate::card::SelectionRequirement },
    /// "This spell costs {amount} less to cast if it's bargained" (CR 702.176 —
    /// Ice Out, Johann's Stopgap). Read by `cast_spell_bargain` when the
    /// Bargain cost is actually paid. No continuous-layer effect.
    BargainCostReduction { amount: u32 },
    /// Leyline-of-Sanctity-style "you have hexproof": opponents can't
    /// target the source's controller with spells or abilities they
    /// control. Checked by `check_target_legality` for `Target::Player(_)`.
    ControllerHasHexproof,
    /// "Each opponent can't venture into the dungeon more than once each
    /// turn" (Keen-Eared Sentry). Read at the venture site
    /// (`game/venture_limit.rs`); no layer effect.
    OpponentsVentureOncePerTurn,
    /// CR 702.21a — "you have ward [cost]" (Unsettled Mariner's "whenever you
    /// … become the target of a spell or ability an opponent controls, counter
    /// it unless its controller pays"): the source's controller is warded as a
    /// permanent is. Read by `push_ward_triggers_for_targets`.
    ControllerHasWard(crate::card::WardCost),
    /// CR 702.18 — "you have shroud" (Ivory Mask): *no* player, the source's
    /// controller included, may target them. Checked alongside
    /// `ControllerHasHexproof` in `check_target_legality`, and unlike hexproof
    /// it isn't pierced by the ignore-hexproof statics.
    ControllerHasShroud,
    /// Glaring Spotlight — "creatures your opponents control with hexproof can
    /// be the targets of spells and abilities you control as though they didn't
    /// have hexproof." The source's controller ignores plain `Hexproof` on
    /// opponents' creatures when checking target legality.
    IgnoreOpponentsCreatureHexproof,
    /// "Ward abilities of [creatures your opponents control] don't trigger" (Nowhere to Run).
    OpponentsCreaturesWardDoesntTrigger,
    /// Kaya, Bane of the Dead — "Your opponents and permanents your opponents
    /// control with hexproof can be the targets of spells and abilities you
    /// control as though they didn't have hexproof." The broad sibling of
    /// `IgnoreOpponentsCreatureHexproof`: the source's controller ignores plain
    /// `Hexproof` on opponents' *permanents* (any type) *and* on opponent
    /// players when checking target legality.
    IgnoreOpponentsHexproof,
    /// Tomik, Distinguished Advokist — "Lands on the battlefield and land cards
    /// in graveyards can't be the targets of spells or abilities your
    /// opponents control. Your opponents can't play land cards from
    /// graveyards." Read by `GameState::tomik_locks`.
    LandsUntargetableByOpponents,
    /// Ashiok, Dream Render — "Spells and abilities your opponents control can't
    /// cause their controller to search their library." While any player
    /// controls this static, that player's opponents' searches of their own
    /// library find nothing (CR 701.19 "can't search"). Checked in the
    /// `Effect::Search` resolver alongside Shadow of Doubt's turn-wide lock.
    OpponentsCantSearchLibraries,
    /// Stranglehold — "Your opponents can't search libraries": every library,
    /// not only their own (Bribery, Praetor's Grasp). Also binds what
    /// [`Self::OpponentsCantSearchLibraries`] binds.
    OpponentsCantSearchAnyLibrary,
    /// "Players can't search libraries" (Mindlock Orb) — its controller too.
    PlayersCantSearchLibraries,
    /// Opposition Agent — "You control your opponents while they're searching
    /// their libraries… they exile each card they find. You may play those
    /// cards for as long as they remain exiled, and you may spend mana as
    /// though it were mana of any color to cast them." Library-search resolvers
    /// read it through `GameState::search_hijacker`: the static's controller
    /// makes the pick, and each found card is exiled with a `WhileExiled`
    /// may-play for them (cast cost = mana value as generic).
    ControlOpponentsSearches,
    /// CR 601.2c — the Flagbearer restriction (Standard Bearer, Coalition Honor
    /// Guard, Coalition Flag): while an opponent of this permanent's controller
    /// chooses targets for a spell or ability they control, they must choose at
    /// least one Flagbearer on the battlefield if able. Enforced at cast /
    /// activation time by `flagbearer_violation`.
    FlagbearersMustBeTargeted,
    /// "You are a Flagbearer" (Enroll in the Coalition): a player to be chosen as one.
    ControllerIsFlagbearer,
    /// "You can bargain any permanent instead of just artifacts, enchantments, and tokens" (Dan, Shrewd Trader).
    ControllerBargainsAnyPermanent,
    /// CR 119.7 — the players `target` names can't gain life (Erebos, God of
    /// the Dead: each opponent). `compute_battlefield` sets their
    /// `Player.cannot_gain_life` each recompute, and `adjust_life` drops
    /// positive deltas for them.
    PlayerCannotGainLife { target: PlayerStaticTarget },
    /// CR 119.8 — the players `target` names can't lose life (Platinum
    /// Emperion). Checked via `player_cannot_lose_life_now` on the lose-life
    /// paths (`Effect::LoseLife`, `Effect::Drain`, damage to a player); life
    /// payments are gated too ("a cost that involves having that player pay
    /// life can't be paid").
    PlayerCannotLoseLife { target: PlayerStaticTarget },
    /// CR 119.4b / 701.21 — "Players can't pay life or sacrifice creatures to
    /// cast spells or activate abilities" (Angel of Jubilation). Read by
    /// `GameState::cost_life_payable` / `sacrificeable_for_cost`; no layer.
    PlayersCantPayLifeOrSacrificeCreaturesForCosts,
    /// CR 119.4b — "Players can't pay life to cast spells or to activate
    /// abilities that aren't mana abilities" (Karn's Sylex). Read by
    /// `GameState::cost_life_payable_for`; a mana ability's life cost is exempt.
    PlayersCantPayLifeForNonManaCosts,
    /// CR 105.3 / 613.1e — "All cards that aren't on the battlefield, spells,
    /// and permanents are the chosen color in addition to their other colors"
    /// (Painter's Servant). Permanents through a layer-5 `AddColor`; cards in
    /// every other zone (stack included) through `GameState::painted_colors`.
    ChosenColorEverywhere,
    /// Celestial Dawn's other half: spells you control and nonland cards you own off the
    /// battlefield are `color` (CR 613.1e), you may spend `color` mana as though it were mana
    /// of any color, and other mana only as though it were colorless (CR 609.4b).
    YourCardsAndManaAreColor { color: crate::mana::Color },
    /// CR 609.4b — "You may spend `from` mana as though it were `to` mana" (Sunglasses of Urza).
    YouMaySpendColorAsColor { from: crate::mana::Color, to: crate::mana::Color },
    /// CR 614 — life-gain replacement: while active, when a targeted player
    /// *would* gain life, they lose that much life instead (Tainted Remedy:
    /// "If an opponent would gain life, that player loses that much life
    /// instead."). Consulted in `adjust_life` for positive deltas before the
    /// gain applies; the redirected loss is itself final (not re-replaced).
    /// `EachPlayer` is Rain of Gore's: only what a player's own spell or ability
    /// would make them gain.
    LifeGainBecomesLoss { target: PlayerStaticTarget },
    /// CR 614 — life-gain bonus replacement: while active, when a targeted
    /// player *would* gain life, they gain that much plus `amount` instead
    /// (Honor Troll: "If you would gain life, you gain that much life plus 1
    /// instead."). Consulted in `adjust_life` for positive deltas. Per
    /// CR 119.10 a gain of 0 isn't a gain, so the bonus only applies on a
    /// genuine positive delta.
    LifeGainBonus { target: PlayerStaticTarget, amount: i32 },
    /// CR 614 — life-gain multiplier replacement: while active, when a targeted
    /// player *would* gain life, they gain `factor` times that much instead
    /// (Rhox Faithmender / Boon Reflection: "you gain twice that much life
    /// instead"). Consulted in `adjust_life` for positive deltas, applied
    /// before any additive `LifeGainBonus`. Multiple multipliers compound.
    LifeGainMultiplier { target: PlayerStaticTarget, factor: i32 },
    /// CR 614 — "If [target] would lose life, they lose `factor` times that
    /// much instead" (Selenia's Curse on the enchanted player). The loss
    /// mirror of `LifeGainMultiplier`; compounds with it and with Bloodletter.
    LifeLossMultiplier { target: PlayerStaticTarget, factor: i32 },
    /// CR 614 — "If you would gain life while you have `life` or less life,
    /// you gain twice that much life instead" (Phial of Galadriel). Read with
    /// `LifeGainMultiplier` in `life_gain_multiplier_now`, against the
    /// controller's life before the gain.
    ControllerLifeGainDoubledAtOrBelow { life: i32 },
    /// CR 121.2a / 614 — when the source's controller would draw a card, they
    /// draw two instead (Thought Reflection). Consulted per draw in `draw_one`;
    /// the extra draw isn't re-doubled by the same pass (CR 614.5), though
    /// stacked doublers each apply once.
    ///
    /// ⚠ Not Alhammarret's Archive: that card and Teferi's Ageless Insight
    /// except the first draw of your draw step, which is
    /// [`Self::ControllerDrawsDoubledExceptFirstEachDrawStep`].
    ControllerDrawsDoubled,

    /// CR 121.2a / 614 — "If you would draw a card except the first one you
    /// draw in each of your draw steps, draw two cards instead" (Alhammarret's
    /// Archive). That exception is the whole difference from
    /// [`Self::ControllerDrawsDoubled`], so they can't share a variant. Read as
    /// `step == Draw && active player == drawer && first draw of the step` (off
    /// `Player::cards_drawn_this_step`); a draw in another player's draw step
    /// is doubled.
    ControllerDrawsDoubledExceptFirstEachDrawStep,
    /// Like `ControllerDrawsDoubled` but only while `condition` holds for the
    /// source's controller ("Max speed — if you would draw a card, draw two
    /// cards instead" — Vnwxt, Verbose Host).
    ControllerDrawsDoubledIf { condition: Predicate },
    /// CR 614 — Notion Thief: if an *opponent* of the source's controller would
    /// draw a card except the first one they draw in each of their draw steps,
    /// that player skips the draw and the source's controller draws instead.
    /// Consulted in `draw_one`, exempting the turn-based draw-step draw.
    OpponentExtraDrawsRedirected,
    /// Hullbreacher — `OpponentExtraDrawsRedirected`'s reach, but the source's
    /// controller creates a Treasure instead of drawing.
    OpponentExtraDrawsBecomeTreasures,
    /// CR 121.2a / 614 — "If you would draw a card while you have no cards in
    /// hand, instead draw `extra` additional card(s) and lose `life_loss` life"
    /// (Blood Scrivener). Consulted in `draw_one` only when the source's
    /// controller's hand is empty at draw time; the replacement draws are not
    /// re-replaced (guarded by the draw-replacement reentrancy flag).
    EmptyHandDrawBonus { extra: u32, life_loss: u32 },
    /// CR 614.1a — "As long as you have `max` or fewer cards in hand, if you
    /// would draw one or more cards, you draw that many cards plus one
    /// instead" (Quantum Riddler). Read per draw instruction by `draw_n` and
    /// the draw step, not per card.
    DrawsPlusOneWithHandAtMost { max: u32 },
    /// CR 701.34 / 614 — "If you would proliferate, proliferate twice
    /// instead" (Tekuthal, Inquiry Dominus). Consulted per `Effect::Proliferate`
    /// resolution for the source's controller; n copies → 2^n proliferations.
    ProliferateTwice,
    /// CR 614 — Melira, the Living Cure: if the source's controller would get
    /// one or more poison counters, they get one instead and can't get more
    /// this turn. Consulted in the `add_poison` funnel.
    PoisonCappedAtOnePerTurn,
    /// "You can't get poison counters" (Melira, Sylvok Outcast). Consulted in
    /// the `add_poison` funnel.
    PlayerCannotGetPoison,
    /// "Creatures you control can't have -1/-1 counters put on them"
    /// (Melira, Sylvok Outcast) — the full-lock sibling of
    /// `MinusCounterReduction`.
    NoMinusCountersOnYourCreatures,
    /// CR 614.9 — damage redirection: all damage that would be dealt to the
    /// source's controller or another permanent they control is dealt to the
    /// source instead (Palisade Giant). Applied once per damage event
    /// (CR 614.5). Combat damage aimed at the controller's *other creatures*
    /// isn't redirected (blocker damage keeps its normal path).
    RedirectDamageToSelf,
    /// CR 614.9 — "All damage that would be dealt to you is dealt to this creature instead" (Empyrial Archangel,
    /// Protector of the Crown): yours only, not your other permanents'.
    RedirectControllerDamageToSelf,
    /// CR 614.9 — "All damage that would be dealt to you is dealt to equipped
    /// creature instead" (Pariah's Shield). Only player-directed damage is
    /// redirected, and only to the creature this Equipment is attached to.
    RedirectControllerDamageToEquippedCreature,
    /// Codie's lock: the source's controller can't cast permanent spells
    /// (creature/artifact/enchantment/planeswalker). Checked at the main
    /// cast gate in `cast_spell`.
    ControllerCantCastPermanentSpells,
    /// "You can't cast noncreature spells" (Nikya of the Old Ways). The
    /// controller-scoped sibling of `ControllerCantCastPermanentSpells`;
    /// checked at the cast site against the caster only (opponents are
    /// unaffected, unlike the global `NoncreatureSpellsCantBeCastIf`).
    ControllerCantCastNoncreatureSpells,
    /// "You can't cast creature spells" (Grid Monitor). The creature-side
    /// sibling of `ControllerCantCastNoncreatureSpells`.
    ControllerCantCastCreatureSpells,
    /// "Enchanted creature's controller can't cast creature spells" (Brand of
    /// Ill Omen): the Aura's lock binds whoever controls the creature it is on.
    EnchantedControllerCantCastCreatureSpells,
    /// "You can't cast instant or sorcery spells" (Hymn of the Wilds).
    ControllerCantCastInstantsOrSorceries,
    /// CR 315.5a — "You are the starting player" (Power Play). Read by
    /// `GameState::apply_starting_player_conspiracies` before the first turn;
    /// ties are broken at random.
    ControllerIsStartingPlayer,
    /// "Noncreature spells with mana value `min_mana_value` or greater can't be
    /// cast" and (when `or_has_x`) "noncreature spells with {X} in their mana
    /// costs can't be cast." Global — locks every player while any permanent
    /// has it (Gaddock Teeg). Checked at the main cast gate in `cast_spell`.
    NoncreatureSpellsCantBeCastIf { min_mana_value: u32, or_has_x: bool },
    /// "Noncreature spells with mana value equal to the source's chosen number
    /// can't be cast" (Sanctum Prelate). Reads the source permanent's
    /// `chosen_number`; inactive until the ETB choice resolves.
    NoncreatureSpellsWithChosenManaValueCantBeCast,
    /// CR 615.12 — while active, damage can't be prevented (global). A
    /// permanent-static sibling of `Effect::DamageCantBePreventedThisTurn`;
    /// `apply_prevention_shields` bypasses all shields while any source on the
    /// battlefield has this. Sulfuric Vortex, Sunspine Lynx, Everlasting Torment.
    DamageCantBePrevented,
    /// CR 702.80a (by reference) — "All damage is dealt as though its source
    /// had wither" (Everlasting Torment): damage to a creature from any source
    /// lands as -1/-1 counters. Read by the noncombat damage funnel and both
    /// combat-damage legs through `all_damage_is_wither_now`.
    AllDamageDealtAsThoughWither,
    /// CR 614.1a — "If a source you control would deal noncombat damage to a
    /// creature an opponent controls, put that many -1/-1 counters on that
    /// creature instead" (Soul-Scar Mage): no damage is dealt.
    YourNoncombatDamageToOpposingCreaturesIsCounters,
    /// CR 615.12 (source-scoped) — "Damage that would be dealt by this
    /// [permanent] can't be prevented." Only bypasses shields when the damage
    /// source is the permanent carrying the static (Excruciator), unlike the
    /// global `DamageCantBePrevented`.
    SourceDamageCantBePrevented,
    /// CR 615 — "As long as you control another creature, prevent all damage
    /// that would be dealt to this creature by spells that target it"
    /// (Bronze Horse). Read at the damage funnel against the resolution's own
    /// target list.
    PreventTargetingDamageWhileYouControlAnotherCreature,
    /// CR 614 — "If an opponent would lose life during your turn, they lose
    /// twice that much life instead." (Bloodletter of Aclazotz.) A life-loss
    /// doubling replacement scoped to the source controller's turn and their
    /// opponents; consulted by `adjust_life`.
    OpponentLifeLossDoubledDuringYourTurn,
    /// CR 615.12 (scoped) — combat damage dealt by creatures the source's
    /// controller controls can't be prevented (Questing Beast). Bypasses
    /// prevention shields only for damage whose source is a creature that
    /// controller controls.
    ControllerCreaturesCombatDamageCantBePrevented,
    /// CR 615.12 — *all* combat damage can't be prevented, regardless of
    /// controller (Frenzied Baloth). Bypasses prevention shields for any
    /// damage whose source is a creature (the combat approximation shared
    /// with `ControllerCreaturesCombatDamageCantBePrevented`).
    CombatDamageCantBePrevented,
    /// Onakke Oathkeeper — "creatures can't attack planeswalkers you control
    /// unless their controller pays {N} for each creature they control that's
    /// attacking a planeswalker you control" (CR 508.1g). The planeswalker-only
    /// sibling of `AttackTaxToController`.
    AttackTaxOnYourPlaneswalkers { amount: Value },
    /// CR 508.1g / 107.4f — Norn's Annex: attacking the source's controller or
    /// their planeswalkers costs {C/P} per attacker — that colour or 2 life.
    /// The planner prices each pip as one generic (`attack_tax_for`);
    /// `declare_attackers` pays it as mana when it can, else life.
    AttackTaxPhyrexianToController { color: crate::mana::Color },
    /// CR 508.1g — creatures can't attack the source's controller (and, with
    /// `protect_planeswalkers`, their planeswalkers) unless the attacking
    /// player pays `amount` generic for each such attacker. `declare_attackers`
    /// sums the tax over all protected attacks and pays it from the pool,
    /// auto-tapping for any shortfall, or rejects the declaration. `amount` is
    /// evaluated with the static's controller as "you": `Value::Const(2)` for
    /// Ghostly Prison, a count of enchantments for Sphere of Safety. Copies
    /// stack.
    AttackTaxToController {
        amount: Value,
        protect_planeswalkers: bool,
        /// Narrows the tax to attackers matching it (Elephant Grass — nonblack
        /// creatures only). `None` taxes every attacker.
        #[serde(default)]
        filter: Option<SelectionRequirement>,
    },
    /// CR 508.1 — absolute attack prohibition. "Creatures can't attack you"
    /// (and, when `protect_planeswalkers`, a planeswalker you control) — a hard
    /// no, not a tax. Checked in `declare_attackers`. Blazing Archon,
    /// Peacekeeper-style locks. (`AttackTaxToController` is the payable sibling.)
    /// `filter`, when set, narrows the prohibition to attackers matching it
    /// (Reverence — "creatures with power 2 or less can't attack you").
    CreaturesCantAttackController {
        protect_planeswalkers: bool,
        #[serde(default)]
        filter: Option<SelectionRequirement>,
    },
    /// CR 509.1d — "Creatures can't block unless their controllers pay `amount`
    /// for each of those creatures." `declare_blockers` sums the tax over every
    /// active source and pays it from each blocking player's pool, auto-tapping
    /// for any shortfall, or rejects the declaration. `only_while_attacking`
    /// limits it to while the source is attacking (Archangel of Tithes).
    BlockTaxToController {
        amount: Value,
        #[serde(default)]
        only_while_attacking: bool,
        /// Narrows the tax to blockers matching it (Heat Wave — nonblue only).
        #[serde(default)]
        filter: Option<SelectionRequirement>,
        /// The tax is paid in life rather than mana (Heat Wave).
        #[serde(default)]
        life: bool,
    },
    /// CR 702.25b — "Other creatures you control with flanking have
    /// flanking" (Cavalry Master): each source adds one more instance to each
    /// of its controller's other flankers. Counted in the flanking pass.
    OtherFlankersHaveFlanking,
    /// CR 509.1d — "Enchanted creature can't be blocked unless defending
    /// player pays {`amount`} for each creature they control that's blocking
    /// it" (Awesome Presence): charged per blocker assigned to the host.
    BlockTaxForEnchantedAttacker { amount: u32 },
    /// "This creature can't block creatures with power N or greater unless you pay {`amount`}"
    /// (Hipparion): charged with the host taxes, per assignment.
    BlockTaxAgainstPower { power: i32, amount: u32 },
    /// CR 121.2b — Targeted players can't draw more than `max` cards each
    /// turn. While active, an `Effect::Draw` that would push a player past
    /// `max` (counting `Player.cards_drawn_this_turn`) is truncated. Models
    /// "Each player can't draw more than one card each turn" effects (Aven
    /// Mindcensor-style draw locks, Spirit of the Labyrinth's `max: 1`
    /// applied to each opponent).
    CapDrawsPerTurn { target: PlayerStaticTarget, max: u32 },
    /// CR 705.3 — Krark's-Thumb-style coin-flip advantage: while active, each
    /// coin flip the targeted player makes is replayed an extra time and
    /// treated as heads if any replay came up heads. Counted (and summed, so
    /// multiple sources stack) by `coin_flip_advantage_now`, which feeds the
    /// `Effect::FlipCoin` resolver on top of `Player.coin_flip_advantage`.
    CoinFlipAdvantage { target: PlayerStaticTarget },
    /// CR 705 — "The first time you flip one or more coins each turn, those
    /// coins come up heads and you win those flips" (Edgar, King of Figaro's
    /// Two-Headed Coin). Read by `flip_one_coin` for its controller; each
    /// coin is its own flip, so a simultaneous batch heads only its first.
    FirstCoinFlipEachTurnHeads,
    /// Damping Sphere — "lands that tap for more than one mana produce {C}
    /// instead". At `play_land`, while one is active, an entering land whose
    /// ability would produce more than one mana gets a single `{T}: Add {C}`
    /// instead. MDFC front faces and basics are skipped (already one mana).
    LandsTapColorlessOnly,
    /// "Lands `applies_to` are every basic land type" (CR 305.7 — Leyline of
    /// the Guildpact). Emits a layer-4 `SetLandTypes([Plains, Island, Swamp,
    /// Mountain, Forest])`; the engine's intrinsic-basic-land mana abilities
    /// then let each affected land tap for any color.
    GrantAllBasicLandTypes { applies_to: Selector },
    /// "Permanents `applies_to` are all colors" (CR 105.2c — Leyline of the
    /// Guildpact's color half). Emits a layer-5 `SetColors([W,U,B,R,G])`, so
    /// devotion / protection-from-color / color matters reads see all five.
    GrantAllColors { applies_to: Selector },
    /// "Permanents `applies_to` are colorless" (CR 105.2c — Mycosynth Lattice's
    /// colour half). Emits a layer-5 `LoseAllColors`, the mirror of
    /// `GrantAllColors`. Only the battlefield half is materialized; the printed
    /// clause also blanks the colour of cards in other zones, which nothing in
    /// the engine reads.
    GrantColorless { applies_to: Selector },
    /// "Other players can't gain control of [filter you control]" (Guardian
    /// Beast). Read by `change_control`.
    OthersCantGainControlOfYour { filter: SelectionRequirement },
    /// CR 613.1e — "all cards that aren't on the battlefield [and] spells are
    /// colorless" (Mycosynth Lattice's off-battlefield half; `GrantColorless`
    /// covers its permanents). Read by `off_battlefield_colors`.
    OffBattlefieldColorless,
    /// CR 613 layer 5 — "[applies_to] are [color]" (Darkest Hour). Sets the
    /// colour outright rather than adding to it.
    SetColorOfMatching { applies_to: Selector, color: crate::mana::Color },
    /// The as-enters-chosen sibling of `SetColorOfMatching` — "all nonland
    /// permanents are the chosen color" (Shifting Sky, CR 613 layer 5). Reads
    /// the source's `chosen_color`; inert until one is stamped.
    SetColorOfMatchingToChosen { applies_to: Selector },
    /// CR 704.7 — "If you would lose the game, instead shuffle your hand, your
    /// graveyard, and all permanents you own into your library, then draw seven
    /// cards and your life total becomes 20" (Lich's Mirror). One application
    /// replaces every simultaneous loss state-based action.
    ReplaceControllerLossWithReset,
    /// CR 614 / 104.3 — "If you would lose the game, instead exile [this]
    /// and your life total becomes 1" (The Golden Throne). Read by the loss
    /// SBA through `apply_loss_exile_self`; the exile spends the shield, so a
    /// loss state that survives the life reset (poison, commander damage)
    /// ends the game at the next check.
    ReplaceControllerLossWithExileSelf,
    /// "If you would lose the game, instead exile [this], then return it to the battlefield transformed under your
    /// control" (Liliana's Other Contract). The life total stays where it was.
    ReplaceControllerLossWithTransformSelf,
    /// [`ReplaceControllerLossWithExileSelf`](Self::ReplaceControllerLossWithExileSelf)
    /// whose life total becomes the controller's starting life total
    /// (Exquisite Archangel).
    ReplaceControllerLossWithExileSelfAtStartingLife,
    /// CR 614 — "If your life total would be reduced to 0 or less, instead
    /// transform this creature and your life total becomes `life`. Then if
    /// this creature didn't transform this way, you lose the game" (Enduring
    /// Angel). Applied in the CR 119 funnel (`adjust_life`), so the life total
    /// never reads 0.
    LifeToZeroTransformsSelf { life: i32 },
    /// "As long as [a donor card] has [keyword], this has [keyword]" (Death-Mask
    /// Duplicant, Cairn Wanderer, Rayami). Each listed entry is answered by
    /// `Keyword::answers_listed`, so `Protection(White)` / `Landwalk(Island)`
    /// / `Hexproof` stand for their whole family and the donor's own variant
    /// is gained. Printed keywords only. Live-resolved in
    /// `gather_continuous_effects_inner`.
    GainKeywordsOfCards { from: KeywordDonors, keywords: Vec<Keyword> },
    /// "This creature gets +X/+Y, where X is the exiled creature card's power
    /// and Y is its toughness" (Phyrexian Ingester). Live-resolved off the
    /// card stamped `exiled_with = this`.
    PumpSelfByExiledWithStats,
    /// Mirror Golem — "this creature has protection from each of the exiled
    /// card's card types" (CR 702.16). Live-resolved off the exile zone.
    ProtectionFromExiledWithCardTypes,
    /// CR 609.4b — "Players may spend mana as though it were mana of any
    /// color" (Mycosynth Lattice). Consulted by the payment funnel, which
    /// relaxes the cost's coloured pips to generic for every seat while any
    /// source of this static is on the battlefield.
    PlayersMaySpendManaAsAnyColor,
    /// CR 609.4b, controller-scoped — "You may spend mana as though it were
    /// mana of any color" (Chromatic Orrery): every spell and ability its
    /// controller pays for.
    YouMaySpendManaAsAnyColor,
    /// CR 609.4b, name-restricted — "You may spend mana as though it were mana
    /// of any color to cast spells with the chosen name" (Unexpected
    /// Potential). Reads the source's `named_card`; a face-down hidden agenda
    /// has none, so nothing applies until it's turned face up.
    MaySpendManaAsAnyColorForNamedSpells,
    /// CR 613.1c — "equipped creature has all names of nonlegendary creature
    /// cards in addition to its name" (Spy Kit). Read by name matching, not by
    /// the layer walk.
    GrantsAllNonlegendaryCreatureNames,
    /// "You may spend mana as though it were mana of any color to cast creature
    /// spells with mana value equal to the chosen number" — Emissary's Ploy.
    /// Reads the source's `chosen_number`.
    MaySpendManaAsAnyColorForCreaturesWithChosenMv,
    /// "You may spend mana as though it were mana of any type to cast
    /// creature spells" (Vizier of the Menagerie) — read as any color.
    MaySpendManaAsAnyColorForCreatureSpells,
    /// The same for Case spells (Case File Auditor).
    MaySpendManaAsAnyColorForCaseSpells,
    /// "You may spend mana as though it were mana of any color to cast spells you don't
    /// own or to activate abilities of permanents you control but don't own" (Nathan Drake).
    MaySpendManaAsAnyColorForUnowned,
    /// The planeswalker-spell half of the same (Oath of Nissa).
    MaySpendManaAsAnyColorForPlaneswalkerSpells,
    /// "As long as this is on the stack, spells that target it cost {N} more
    /// to cast" (Kaervek's Torch). Read off the stack in `extra_cost_for_spell`.
    SpellsTargetingThisCostMore { amount: u32 },
    /// "Permanents your opponents control can't be turned face up during your
    /// turn" (Karlov Watchdog).
    OpponentsCantTurnFaceUpOnYourTurn,
    /// "As long as enchanted creature is face down, it can't be turned face up"
    /// (Unable to Scream).
    HostCantTurnFaceUp,
    /// CR 100.2 — "Your minimum deck size is reduced by N" (Advantageous
    /// Proclamation). Read by `format::validate_full_deck`, not the game loop.
    ReduceMinimumDeckSize(u32),
    /// CR 100.2a / 903.5b — "A deck can have any number of cards named ~"
    /// (`None`: Relentless Rats, Hare Apparent) or "up to N" (`Some(N)`:
    /// Seven Dwarves, Nazgûl). Read by `format`'s copy counts, not the game.
    DeckMayHaveCopies(Option<u32>),
    /// Rulebreaker (Commander, CR 903.5e: a deck-construction ability of the commander) — "A
    /// deck with this commander can have [`cards`] of any color identity and
    /// any basic land cards" (Maular, Seluma, The Everforger). Read by
    /// `format::validate_commander_deck` for a commander, not by the game.
    RulebreakerAnyColorIdentity { cards: RulebreakerCards },
    /// Rulebreaker — "A deck with this commander has no maximum deck size"
    /// (Whtz, the Bibliophile): the CR 903.5a 100 becomes a minimum.
    RulebreakerNoMaxDeckSize,
    /// Rulebreaker — "the color identity of instant and sorcery cards in your
    /// deck can include one color of your choice not in your commander's color
    /// identity, and your deck can have any basic land cards" (Tolabow, Loch
    /// Rascal): one extra color, the same for every such card.
    RulebreakerSpellsOneExtraColor,
    /// "Your starting hand size is reduced by N" (Sovereign's Realm's five).
    StartingHandSizeReduced(u32),
    /// "Your starting deck can't have basic land cards" (Sovereign's Realm).
    /// Enforced by `format::validate_full_deck`, not by the engine.
    StartingDeckCantHaveBasicLands,
    /// CR 103.4 — "Draw an additional hand of seven cards as the game begins.
    /// Before taking mulligans, shuffle all but one of your hands into your
    /// library." (Backup Plan.) Each source grants one extra opening hand.
    ExtraOpeningHand,
    /// "Activated abilities of artifacts can't be activated unless they're
    /// mana abilities" (Damping Matrix). Checked globally in
    /// `activate_ability` (affects every player).
    ArtifactActivatedAbilitiesLocked,
    /// `ArtifactActivatedAbilitiesLocked` without the mana-ability exception
    /// (CR 605.1a): "Activated abilities of artifacts can't be activated"
    /// (Clarion Conqueror; Null Rod, by `decks::commander_text`). In `dispatch_bits::MANA_STATIC`, so the mana path's lane sees it.
    ArtifactActivatedAbilitiesLockedInclMana,
    /// Teferi, Time Raveler-style: each opponent can cast spells only any
    /// time they could cast a sorcery. Checked at cast time on the
    /// opponent's side.
    OpponentsSorceryTimingOnly,
    /// Teferi, Time Raveler +1: until your next turn, you may cast sorcery
    /// spells as though they had flash. Tracked via `Player.sorceries_as_flash`
    /// (set/cleared by the loyalty ability + `do_untap`).
    ControllerSorceriesAsFlash,
    /// "You may cast [filter] spells as though they had flash." Sigarda's
    /// Aid (Auras + Equipment). Consulted at the cast-timing gate.
    ControllerSpellsHaveFlash { filter: SelectionRequirement },
    /// The symmetric sibling: "*Any player* may cast [filter] spells as though
    /// they had flash" (Vernal Equinox). Same cast-timing gate, but the grant
    /// isn't scoped to the source's controller.
    AnyPlayerSpellsHaveFlash { filter: SelectionRequirement },
    /// Card-intrinsic "You may cast this spell as though it had flash if
    /// `condition` holds" — consulted at the cast-timing gate against the
    /// card being cast (not a battlefield permanent). Serpent of the Pass's
    /// "if 3+ Lessons in your graveyard". `condition` is evaluated from the
    /// caster's perspective.
    SelfFlashIf { condition: crate::effect::Predicate },
    /// "Each instant and sorcery card in your graveyard has flashback. The
    /// flashback cost is equal to that card's mana cost." Lier, Disciple of
    /// the Drowned. Consulted by the flashback-cast path and surfaced in the
    /// graveyard view so the UI offers the recast.
    GraveyardInstantsSorceriesHaveFlashback,
    /// Scotty, Miracle Worker: during your main phase, each instant and
    /// sorcery card in your graveyard has beam me up at its mana cost — a
    /// flashback that also returns another creature you control (not this
    /// one) to its owner's hand.
    GraveyardInstantsSorceriesHaveBeamMeUp,
    /// "Each [filter] card in your graveyard has flashback [cost]" — `None`
    /// is "equal to that card's mana cost". Iroh, Grand Lotus: non-Lesson
    /// instants and sorceries at their mana cost, Lessons at {1} (each under
    /// `WhileYourTurn`). Read by `graveyard_flashback_grant`.
    GraveyardMatchingHaveFlashback {
        filter: crate::card::SelectionRequirement,
        cost: Option<crate::mana::ManaCost>,
    },
    /// CR 702.97 — "Each creature card in your graveyard has scavenge. The
    /// scavenge cost is equal to its mana cost." Varolz, the Scar-Striped. The
    /// granted scavenge is surfaced as a virtual `from_graveyard` activated
    /// ability at index ≥ printed_count on each of the controller's graveyard
    /// creature cards.
    GraveyardCreaturesHaveScavenge,
    /// "Exile a creature card from your graveyard and pay its mana cost: Create a token that's a copy of that card.
    /// Activate only as a sorcery" (Back from the Brink). Offered on each creature card as a virtual
    /// `from_graveyard` ability, each at a cost of its own ({X} is 0, its ruling).
    GraveyardCreaturesMayBecomeTokens,
    /// CR 614 — "If a permanent with a `0` counter on it would untap during its controller's untap step, remove all
    /// `0` counters from it instead" (Freyalise's Winds).
    CountersReplaceUntap(crate::card::CounterType),
    /// CR 702.141 — "Each [filter] card in your graveyard has encore {X},
    /// where X is its mana value." Sliver Gravemother. Surfaced beside the
    /// scavenge grant as a virtual `from_graveyard` ability. With
    /// `mana_cost`, "its encore cost is equal to its mana cost" (Wire
    /// Surgeons) — the card's own cost, colours and all.
    GraveyardCardsHaveEncore {
        filter: SelectionRequirement,
        #[serde(default)]
        mana_cost: bool,
    },
    /// CR 702.84 — "Each [filter] creature card in your graveyard has unearth
    /// {cost}" (Solemn Doomguide). Surfaced beside the encore grant as a
    /// virtual `from_graveyard` ability.
    GraveyardCardsHaveUnearth { filter: SelectionRequirement, cost: crate::mana::ManaCost },
    /// CR 614.13 — "If one or more tokens would be created under your control,
    /// twice that many tokens are created instead" (Adrix and Nev). The token
    /// half of Doubling Season. Read at `Effect::CreateToken` resolution: each
    /// active copy the controller has doubles the count (2 → 4×, 3 → 8×).
    DoubleTokens,
    /// Primal Vigor's token half — `DoubleTokens` for every player, whoever
    /// controls the source (CR 614.13).
    DoubleTokensEveryone,
    /// "If one or more creature tokens would be created under your control,
    /// three times that many of those tokens are created instead" (Ojer
    /// Taq, CR 614.1a). Applied with the doublers in
    /// `GameState::scaled_token_count`, to creature tokens only.
    TripleCreatureTokens,
    /// "The first time you would create one or more tokens each turn, you may
    /// instead create that many tokens that are copies of enchanted permanent"
    /// (Moonlit Meditation). A once-per-turn CR 614 replacement on the token
    /// batch, keyed off the Aura's host; declines when the Aura is unattached.
    FirstTokensEachTurnBecomeCopiesOfAttached,
    /// "The first time you would create one or more tokens during each of your
    /// turns, you may instead choose a creature other than [this] and create
    /// that many tokens that are copies of that creature" (Esix, Fractal
    /// Bloom). The once-per-turn CR 614 replacement of
    /// `FirstTokensEachTurnBecomeCopiesOfAttached`, on its controller's turn
    /// only; the engine picks the creature of greatest mana value (anyone's)
    /// and declines when there is none.
    FirstTokensOnYourTurnBecomeCopiesOfChosen,
    /// CR 614.16 — "If one or more counters would be put on a permanent you
    /// control, twice that many of those counters are put on that permanent
    /// instead" (Branching Evolution). Read at `Effect::AddCounter` resolution:
    /// each active copy doubles the count. Composes multiplicatively with
    /// `DoubleTokens` (Doubling Season prints both).
    DoubleCounters,
    /// Vorinclex, Monstrous Raider: counters this permanent's controller puts
    /// on a permanent or player are doubled; counters an opponent of theirs
    /// puts are halved, rounded down. Keyed on who places them (the resolving
    /// effect's controller where an effect places them, else the receiving
    /// permanent's controller or player), read in the CR 614.16 chain.
    CountersByPlacerDoubledOpponentsHalved,
    /// "If an opponent would create one or more tokens, or put one or more counters on a permanent or player, they
    /// make half that many instead, rounded down" (Halving Season).
    OpponentsTokensAndCountersHalved,
    /// "Commander enchantment": this Aura stays on its commander through every face-up zone (the five "Taught by …").
    CommanderEnchantment,
    /// "Your maximum life total is N" (You Compleat Me), on an emblem.
    ControllerLifeCap(i32),
    /// An emblem's "If you would lose the game, instead your life total becomes 20, shuffle your graveyard into your library, you lose all
    /// poison counters, and you lose this emblem" (Puresteel Angel).
    EmblemSavesOnce,
    /// "You can't attack with an odd number of creatures" (Rule with an Even Hand).
    ControllerAttacksInEvenNumbers,
    /// "Players can't become the monarch" (Fioran Reformist's democracy).
    NobodyBecomesMonarch,
    /// "+1/+1 counters give −1/−1 and −1/−1 counters give +1/+1" (Uh, Squen & Cragg Made a Card).
    CountersWorkBackwards,
    /// "Each creature card in your graveyard has fossilize", at its mana cost less {N} (Sue, Everlasting Dinosaur).
    GraveyardCreaturesHaveFossilize { less: u32 },
    /// "Tapped creatures can block" (Siege Elemental): everyone's.
    EveryTappedCreatureCanBlock,
    /// "Your opponents can't … remove poison counters" (Quest Compleated Beast).
    OpponentsKeepPoison,
    /// "If a player would create a Treasure token, instead an opponent of your choice loses N life" (The No Mana Bard).
    TreasuresBecomeLifeLoss { life: i32 },
    /// "If an opponent would create a Treasure token beyond the first one they create each turn, instead you draw a card" (Dockbreacher).
    OpponentsExtraTreasuresBecomeDraws,
    /// "If an opponent would create a [name], they create [into] instead" (Bloodspatter Vampire).
    OpponentsTokenNamedBecomes { name: String, into: crate::card::TokenDefinition },
    /// Has the activated abilities of all other permanents (Vazal, the Compleat).
    HasActivatedAbilitiesOfOtherPermanents,
    /// "You may ignore the words 'Activate only as a sorcery' while activating abilities" (Terry Pin); equip's too.
    IgnoreActivateOnlyAsSorcery,
    /// The doubling half alone — "if you would put one or more counters on a
    /// permanent or player, put twice that many" (Innkeeper's Talent).
    CountersByPlacerDoubled,
    /// The filtered sibling — "if one or more counters would be put on
    /// [filter] you control, twice that many … instead" (Loading Zone's
    /// "creature, Spacecraft, or Planet"). Read against the receiving
    /// permanent in `scaled_counter_count_on`.
    /// `by_you`: only counters its controller puts (Dr. Joseph M'Benga).
    DoubleCountersMatching {
        filter: crate::card::SelectionRequirement,
        #[serde(default)]
        by_you: bool,
    },
    /// CR 614.16, additive — "If one or more +1/+1 counters would be put on a
    /// creature you control, that many plus one are put on it instead"
    /// (Hardened Scales). Each copy adds one; applied before any
    /// `DoubleCounters` multiplier.
    ExtraPlusOneCounters,
    /// "If one or more +1/+1 counters would be put on [filter] you control,
    /// that many plus one are put on it instead" — the filtered sibling of
    /// `ExtraPlusOneCounters`, evaluated against the receiving permanent with
    /// this permanent as the source (Benevolent Hydra's "another creature",
    /// Ozolith's "artifact or creature"). Read in `scaled_counter_count_on`.
    ExtraPlusOneCountersMatching { filter: crate::card::SelectionRequirement },
    /// "If one or more `kind` counters would be put on [filter] you control,
    /// that many plus one are put on it instead" (Optimization Annex's charge
    /// counters on an artifact). Read in `scaled_counter_count_on`.
    ExtraCountersOfKindMatching { kind: crate::card::CounterType, filter: crate::card::SelectionRequirement },
    /// "If you would put one or more `kind` counters on [filter] you control,
    /// put twice that many instead" (Lt. Cmdr. Geordi La Forge's charge
    /// counters) — `DoubleCountersMatching` for one kind.
    DoubleCountersOfKindMatching { kind: crate::card::CounterType, filter: crate::card::SelectionRequirement },
    /// CR 614.16 self-scoped additive variant — "If one or more +1/+1 counters
    /// would be put on THIS, that many plus one are put on it instead." Mowu,
    /// Loyal Companion. Like `ExtraPlusOneCounters` but only for placements onto
    /// the static's own source permanent; applied before any doubler.
    ExtraPlusOneCounterOnSelf,
    /// CR 614.16, multiplicative, +1/+1 only — "…twice that many are put on it
    /// instead" (Kami of Whispered Hopes). Unlike `DoubleCounters`, only +1/+1
    /// placements onto the controller's creatures; composes multiplicatively
    /// with it.
    DoublePlusOneCounters,
    /// Primal Vigor's counter half — "+1/+1 counters put on a creature" are
    /// doubled for every creature, whoever controls the source (CR 614.16).
    DoublePlusOneCountersEveryone,
    /// CR 614.16, additive, every counter kind — "If one or more counters would
    /// be put on an artifact or creature you control, that many plus one of
    /// each of those kinds are put on it instead" (Winding Constrictor; its
    /// player-counter clause is approximated away). Applied with
    /// `ExtraPlusOneCounters`, before the `DoubleCounters` multiplier.
    ExtraCounterAllKinds,
    /// `ExtraCounterAllKinds` over "a creature or planeswalker you control or
    /// … yourself" (Lae'zel, Vlaakith's Champion): creatures and players as
    /// the Constrictor, a noncreature planeswalker instead of an artifact.
    ExtraCounterOnCreaturePlaneswalkerOrYou,
    /// `ExtraCounterAllKinds` over "a permanent you control", with no player
    /// clause (Pir, Imaginative Rascal).
    ExtraCounterOnPermanents,
    /// `ExtraCounterOnPermanents` for counters its controller puts — "if you
    /// would put" (Doc Samson); another player's placement isn't scaled.
    ExtraCounterOnPermanentsYouPut,
    /// CR 614 — "If you would get one or more {E}, you get that many plus
    /// `amount` instead." An energy-only gain bonus (Izzet Generatorium), unlike
    /// `ExtraCounterAllKinds` which boosts every counter kind.
    EnergyGainBonus { amount: u32 },
    /// CR 614 — "If you would get one or more {E}, you get twice that many
    /// {E} instead" (Aether Refinery). Applied after `EnergyGainBonus`, one
    /// doubling per copy.
    EnergyGainDoubles,
    /// CR 614.2 — "If a source would deal damage … it deals double that damage
    /// instead" (Furnace of Rath), global. Read by
    /// `GameState::damage_doublers`; each active instance doubles. Applied on
    /// both damage funnels, noncombat `deal_damage_to_from` and combat's
    /// `scale_combat_damage`.
    DoubleDamageDealt,
    /// CR 614.5 — "If a source would deal damage to a permanent or player,
    /// it deals half that damage, rounded down, instead." (Ghosts of the
    /// Innocent.) Read by `GameState::damage_halvers`; applied after any
    /// doublers at both damage funnels.
    HalveDamageDealt,
    /// CR 706.6 — "If you would roll one or more dice, instead roll that many
    /// dice plus N and ignore the lowest N rolls" (Pixie Guide, Barbarian
    /// Class). Ignored rolls never happened: no results-table arm, no doubles,
    /// no trigger. Read by `GameState::extra_dice_for`; instances stack.
    RollExtraDiceIgnoreLowest(u32),
    /// "If a Rigger you control would assemble a Contraption, it assembles two
    /// Contraptions instead." (Steamflogger Boss.)
    RiggersAssembleTwo,
    /// "Increase the result of each die you roll by N" (Squirrel-Powered Scheme).
    YourDieResultsRaised(u8),
    /// "If you would roll a die, instead roll two of those dice and ignore one
    /// of those results" (Krark's Other Thumb).
    YourDiceRolledTwice,
    /// "If you roll a 3 on a six-sided die, you may reroll that die" (Clam-I-Am).
    YouMayRerollThrees,
    /// CR 706.2 — "After you roll a die, you may pay 1 life. If you do,
    /// increase or decrease the result by 1. Do this only once each turn"
    /// (Night Shift of the Living Dead). Read by the `RollDie` resolver.
    PayLifeToShiftDieOnceEachTurn,
    /// CR 706.2 — "After you roll a die, you may remove a [counter] counter
    /// from this creature. If you do, increase or decrease the result by 1"
    /// (Xenosquirrels). Read in `Effect::RollDie` after the Night Shift
    /// offer; the headless pick shifts a die up into a better arm.
    RemoveCounterToShiftDie(crate::card::CounterType),
    /// CR 701.27 — "[filter] can't transform" (Immerwolf: "Non-Human
    /// Werewolves you control can't transform"), the filter read from this
    /// permanent's controller. Checked by `GameState::transform_permanent`.
    CantTransform { filter: SelectionRequirement },
    /// CR 615 — "Prevent all combat damage that would be dealt to this." A
    /// self-static the combat-damage resolver honors (zeroing damage marked on
    /// the permanent) unless combat damage can't be prevented this turn (615.12).
    /// Fog Bank, Guard Gomazoa.
    PreventAllCombatDamageToThis,
    /// The attached-host sibling: "prevent all combat damage that would be
    /// dealt to equipped creature" (General's Kabuto).
    PreventAllCombatDamageToAttached,
    /// "Prevent all combat damage that would be dealt to and dealt by enchanted
    /// creature" (Sandskin) — the combat-only sibling of
    /// `PreventAllDamageToAndFromEnchanted`.
    PreventAllCombatDamageToAndFromEnchanted,
    /// CR 615 — "Prevent all combat damage that would be dealt to [filter]",
    /// the filter read with the source's controller as "you" (Losheel,
    /// Clockwork Scholar's "attacking artifact creatures you control").
    PreventAllCombatDamageToMatching { filter: crate::card::SelectionRequirement },
    /// CR 615 — "prevent all damage that would be dealt to other attacking
    /// [filter] you control" (Rescue Retriever's Soldiers): combat and
    /// noncombat, read only while the damaged permanent is attacking, with
    /// the source's controller as "you".
    PreventAllDamageToAttackingMatching { filter: crate::card::SelectionRequirement },
    /// "Prevent all damage that would be dealt to this permanent" — the
    /// combat+noncombat superset of `PreventAllCombatDamageToThis`, consulted
    /// on both damage funnels. Wrap in `WhileYourTurn` for turn-gated
    /// protection (Gideon Blackblade during your turn).
    PreventAllDamageToThis,
    /// CR 615 — "Prevent all damage that would be dealt to this permanent by
    /// creatures" (Istvan, Butcher of Eln): all combat damage, and noncombat
    /// damage whose source is a creature (a fight, a pinger).
    PreventAllDamageToThisFromCreatures,
    /// CR 702.29 — "Players can't cycle cards" (Stabilizer). Checked in
    /// `cycle_card` before any cost is paid.
    PlayersCantCycle,
    /// "If a cycling ability of another nonland card would cause you to draw a
    /// card, instead exile cards from the top of your library until you exile a
    /// card that shares a card type with the cycled card. You may cast that
    /// card without paying its mana cost. Then put the exiled cards that weren't
    /// cast this way on the bottom of your library in a random order"
    /// (Unpredictable Cyclone). Read by `cycle_card` in place of the draw.
    CyclingDrawBecomesSharedTypeCast,
    /// CR 702.36b — "All morph costs cost {amount} more" (Exiled Doomsayer).
    /// Applies to the turn-face-up cost, not to casting a card face down.
    MorphCostsMore { amount: u32 },
    /// CR 702.138 — this card's escape exiles any number of other cards with
    /// this many card types among them, not a count of cards (Nethergoyf).
    EscapeExilesCardTypes(u32),
    /// CR 615 — "If a source would deal `max` or less damage to this creature,
    /// prevent that damage" (Callous Giant). Per-event, all-or-nothing: a
    /// larger event is unaffected.
    PreventSmallDamageToThis { max: u32 },
    /// CR 614 — "If a source would deal `at_least` or more damage to a
    /// permanent or player, that source deals `capped` damage instead"
    /// (Divine Presence). Global; applied after doubling/halving.
    /// CR 614 — "If an instant or sorcery source would deal N or more damage to
    /// you, it deals M damage to you instead" (Forethought Amulet).
    CapSpellDamageToYou { at_least: u32, capped: u32 },
    CapLargeDamage { at_least: u32, capped: u32 },
    /// "Prevent all damage that would be dealt to and dealt by enchanted
    /// creature" (Heart of Light) — both directions, any damage type. Read
    /// off the source Aura's live host.
    PreventAllDamageToAndFromEnchanted,
    /// The incoming-only half: "prevent all damage that would be dealt to
    /// enchanted creature" (Inviolability).
    PreventAllDamageToEnchanted,
    /// The outgoing-only half: "prevent all damage that would be dealt by
    /// enchanted creature" (Muzzle).
    PreventAllDamageByEnchanted,
    /// CR 704.5j — "the 'legend rule' doesn't apply" (Mirror Gallery). The
    /// legend-rule SBA is skipped entirely while this is on the battlefield.
    LegendRuleDoesntApply,
    /// CR 704.5j — "the 'legend rule' doesn't apply to permanents you
    /// control" (Mirror Box, Sakashima of a Thousand Faces). The controller-
    /// scoped sibling of [`Self::LegendRuleDoesntApply`]: the SBA skips every
    /// same-name group controlled by this permanent's controller, and still
    /// applies to everyone else's.
    LegendRuleDoesntApplyToYourPermanents,
    /// CR 704.5j — "the 'legend rule' doesn't apply to [filter] you control"
    /// (Sliver Gravemother: Slivers). Matching permanents of this permanent's
    /// controller sit out the SBA; the rest of their legendaries still group.
    LegendRuleDoesntApplyToYourMatching(SelectionRequirement),
    /// "Prevent all combat damage that would be dealt to this creature by
    /// creatures blocking it." The narrower sibling of
    /// `PreventAllCombatDamageToThis` — only strikes-back from this creature's
    /// blockers are blanked (damage taken while *it* blocks still applies).
    /// Read in the combat-damage resolver's attacker-takes-from-blocker branch.
    /// Armored Transport.
    PreventAllCombatDamageToThisFromBlockers,
    /// "Prevent all damage that would be dealt to this creature by creatures
    /// it's blocking." The blocker-side mirror of
    /// `PreventAllCombatDamageToThisFromBlockers`, and not combat-only — a
    /// blocked attacker's noncombat pings are prevented too (Wall of Vapor,
    /// Wall of Shadows).
    PreventAllDamageToThisFromBlocked,
    /// "Prevent all combat damage that would be dealt to this creature by
    /// [filter] creatures" — Enchanted Being (enchanted creatures), Wall of
    /// Putrid Flesh, Marble Priest (Walls). Read in the combat-damage funnel
    /// against the dealer.
    PreventCombatDamageToThisFromMatching { filter: SelectionRequirement },
    /// CR 614.5 — "If a source would deal damage to an opponent or a
    /// permanent an opponent controls, it deals double that damage instead."
    /// (Gisela, Blade of Goldnight.) Scoped to the static's controller's
    /// opponents; consulted by `GameState::scale_damage_to`.
    DoubleDamageToOpponents,
    /// CR 614.5 — `DoubleDamageToOpponents` for "a source **you control**"
    /// (Twinflame Tyrant): another seat's damage to an opponent isn't doubled.
    DoubleYourSourcesDamageToOpponents,
    /// CR 614.5 — "If a source would deal damage to an opponent, it deals
    /// double that damage to that player instead" (Fiendish Duo): players
    /// only, not their permanents.
    DoubleDamageToOpponentPlayers,
    /// CR 614.5 / 303.4a — "If a source would deal damage to enchanted player,
    /// it deals double that damage instead" (Curse of Bloodletting).
    DoubleDamageToEnchantedPlayer,
    /// CR 614.5 — "If a source would deal damage to you, it deals double that
    /// damage to you instead" (Goldnight Castigator): the static's controller,
    /// players only.
    DoubleDamageToYou,
    /// CR 614.5 — "If a source would deal damage to this creature, it deals
    /// double that damage to this creature instead" (Goldnight Castigator).
    DoubleDamageToThis,
    /// CR 614.1a — "If enchanted creature would deal combat damage to a
    /// permanent or player, it deals double that damage instead" (The Sound
    /// of Drums): one doubling per such attachment, at the combat funnels
    /// only (`GameState::attached_combat_damage_doubling`).
    AttachedDealsDoubleCombatDamage,
    /// CR 614.1a — "If this creature would deal combat damage to a player, it
    /// deals double that damage to that player instead" (Charging Tuskodon),
    /// at the attacker-to-player combat funnel only.
    SelfDealsDoubleCombatDamageToPlayers,
    /// CR 702.193 — "You may pay {0} rather than pay the power-up cost of the
    /// first power-up ability you activate during each of your turns"
    /// (Advancing the Spirit). Read at activation; `Player::power_up_turn`
    /// says whether one was already activated this turn.
    FirstPowerUpEachYourTurnFree,
    /// CR 702.193 — "Power-up abilities of other creatures you control cost
    /// {N} less to activate" (Hulk, Gamma Goliath). Generic only.
    OtherPowerUpsCostLess { amount: u32 },
    /// CR 508.1d — "If this creature attacks, all creatures you control attack
    /// if able" (Viashino Bey): a requirement on the declaration that has it.
    SideAttacksIfThisAttacks,
    /// "Boast abilities you activate cost {1} less to activate for each [filter]
    /// you control" (Dragonkin Berserker, CR 702.142).
    BoastsCostLessPer { filter: crate::card::SelectionRequirement },
    /// CR 702.193 — "Each power-up ability of permanents you control can be
    /// activated an additional time" (Wonder Man, Hollywood Hero).
    PowerUpOnceMore,
    /// "You may remove a loyalty counter from a planeswalker you control
    /// rather than pay [this Vehicle]'s crew cost" (Heart of Kiran, CR 118.9):
    /// a `GameAction::Crew` naming no creatures pays it.
    CrewByRemovingLoyaltyCounter,
    /// CR 614.1a — "If another creature would deal combat damage to equipped
    /// creature, it deals double that damage to equipped creature instead"
    /// (Inquisitor's Flail's second line): the receiving side of
    /// `AttachedDealsDoubleCombatDamage`, at the same combat funnels.
    AttachedTakesDoubleCombatDamage,
    /// CR 614.5 — "If a source would deal damage to the chosen player or a
    /// permanent they control, it deals double that damage instead" (Sawhorn
    /// Nemesis): the player this permanent chose as it entered
    /// (`CardInstance::chosen_player`).
    DoubleDamageToChosenPlayer,
    /// CR 614.5 — "If a source controlled by one of the chosen players would
    /// deal damage to the other chosen player or a permanent that player
    /// controls, that source deals double that damage" (Bitter Feud), with
    /// the two players this permanent's controller and its `chosen_player`.
    DoubleDamageBetweenYouAndChosenPlayer,
    /// CR 614.5 — "If a creature you control that entered this turn would deal
    /// damage, it deals twice that much damage instead." (Neriv, Heart of the
    /// Storm.) Combat and noncombat alike; consulted by `scale_damage_to`.
    DoubleDamageFromCreaturesEnteredThisTurn,
    /// CR 614.2 — "If a creature you control would deal damage to a permanent or
    /// player, it deals double that damage instead." (Gratuitous Violence.)
    /// Source-controller-restricted (unlike the global `DoubleDamageDealt`);
    /// combat and noncombat alike; consulted by `scale_damage_to`.
    DoubleDamageFromControlledCreatures,
    /// The filtered sibling of `DoubleDamageFromControlledCreatures` — only
    /// sources you control matching `filter` deal double damage (Trance Kuja's
    /// Wizards). Same funnel (`scale_damage_to`).
    DoubleDamageFromControlledMatching { filter: SelectionRequirement },
    /// CR 614.2 — "Double all damage equipped creature would deal" (Mjölnir,
    /// Hammer of Thor): the attached creature's damage, combat or not.
    AttachedDealsDoubleDamage,
    /// CR 614.1a — "If damage would be dealt to [this], instead that damage is
    /// dealt, but all other damage already dealt to it is healed" (Wolverine,
    /// Fierce Fighter): marking damage first clears what was marked.
    NewDamageHealsOldDamage,
    /// Storied — "If you control three or more artifacts, legendaries, and/or
    /// Sagas, you have an enduring story for the rest of the game" (Óin the
    /// Brave). Read on permanent entry like `Ascend`.
    Storied,
    /// CR 614.5 Hellbent — "As long as you have no cards in hand, if a source you
    /// control would deal damage to a permanent or player, it deals double that
    /// damage instead." (Anthem of Rakdos.) Any source (not just creatures),
    /// gated on the static's controller having an empty hand; `scale_damage_to`.
    DoubleYourSourcesDamageWhileHellbent,
    /// CR 614.2 — "If a source you control would deal damage to a permanent or
    /// player, it deals `factor` times that damage instead" (Fiery
    /// Emancipation, ×3).
    ///
    /// ⚠ Its own field rather than a doubling count: the rest of the funnel
    /// accumulates powers of two (`amount << doublers >> halvers`) and 3 isn't
    /// one. Two of these multiply (×9) and compose with the doublers by
    /// multiplication, as CR 614's "instead" chain does in any order.
    MultiplyDamageFromYourSources { factor: u32 },
    /// CR 614.5 — "If a source you control would deal *noncombat* damage to an
    /// opponent or a permanent an opponent controls, it deals double that
    /// damage instead." (Solphim, Mayhem Dominus.) Noncombat-only and also
    /// requires the *source* to be controlled by the static's controller, so
    /// it's applied in the `deal_damage_to_from` funnel rather than
    /// `scale_damage_to`.
    DoubleNoncombatDamageToOpponents,
    /// The Rollercrusher Ride — "if a source you control would deal noncombat
    /// damage to a permanent or player while [condition], it deals double that
    /// damage instead." Unlike `DoubleNoncombatDamageToOpponents` this also
    /// doubles damage aimed at your own side.
    DoubleYourNoncombatDamageWhile { condition: Predicate },
    /// "If a source you control would deal noncombat damage to an opponent or a
    /// permanent an opponent controls, it deals that much damage plus `amount`
    /// instead" — the additive sibling of `DoubleNoncombatDamageToOpponents`,
    /// in the same `deal_damage_to_from` funnel. `while_revolt` gates it on CR
    /// 702.139 revolt; `players_only` drops the permanents (Torture Pit).
    NoncombatDamageToOpponentsBonus {
        amount: u32,
        while_revolt: bool,
        #[serde(default)]
        players_only: bool,
    },
    /// "If another source you control would deal noncombat damage to a
    /// permanent or player, it deals that much damage plus `amount` instead"
    /// (Tor Wauki the Younger). Any recipient, your own side included; the
    /// static's own permanent is excluded. Applied in the same
    /// `deal_damage_to_from` funnel as `NoncombatDamageToOpponentsBonus`.
    NoncombatDamageFromOtherSourcesBonus { amount: u32 },
    /// "If a source you control would deal noncombat damage to an opponent or
    /// a permanent an opponent controls, it deals that much damage plus X
    /// instead, where X is [this creature]'s power" (Hawkeye, Young Avenger).
    /// The power-scaled sibling of `NoncombatDamageToOpponentsBonus`, read in
    /// the same `noncombat_damage_bonus_for` walk.
    NoncombatDamageToOpponentsPlusOwnPower,
    /// CR 614.5/615 — "If a source would deal damage to you or a permanent
    /// you control, prevent half that damage, rounded up." (Gisela.) The
    /// remainder is floor(amount/2) — same arithmetic as a halver, scoped
    /// to the static's controller's side.
    HalveDamageToYou,
    /// "If a source would deal damage to you, prevent N of that damage"
    /// (Urza's Armor). Applied per damage event to the static controller's own
    /// life total, after the additive bonuses and before the doublers.
    ReduceDamageToYouBy(u32),
    /// "If a source would deal damage to a player, you may prevent X of that
    /// damage, where X is the number of [filter] you control" (Battletide
    /// Alchemist). A person is asked for each damage event; every other seat
    /// takes it for its own team and declines it for opponents. X is read per
    /// damage event.
    ReduceDamageToYourTeamByCount { filter: SelectionRequirement },
    /// "If a spell would deal damage to a permanent or player, it deals that
    /// much damage minus `amount` instead" (Benevolent Unicorn). A global
    /// shave on *spell* damage only, applied to every recipient.
    ReduceSpellDamageBy { amount: u32 },
    /// "If a spell would deal damage to you or another permanent you control,
    /// prevent that damage" (Rem Karolus, Stalwart Slayer). Any spell's
    /// damage, read in `apply_prevention_shields`; the static's own permanent
    /// is not covered.
    PreventSpellDamageToYouAndYourOtherPermanents,
    /// "Prevent all damage that would be dealt by instant and sorcery spells"
    /// (Energy Storm) — every recipient. Only an instant or sorcery deals
    /// damage as a spell (CR 608.2), so it reads `damage_source_is_spell`.
    PreventAllSpellDamage,
    /// "If a spell would deal damage to an opponent or a permanent an opponent
    /// controls, it deals that much damage plus `amount` instead" (Rem
    /// Karolus) — any spell's, not only yours.
    SpellDamageToOpponentsBonus { amount: u32 },
    /// CR 614.5 — "If an instant or sorcery source you control would deal damage
    /// to a permanent or player, it deals that much damage plus `amount`
    /// instead" (Pyromancer's Swath).
    YourInstantSorceryDamageBonus { amount: u32 },
    /// "If a [colour] source would deal damage to you, prevent `amount` of
    /// that damage" (the Odyssey Sphere cycle). The colour-scoped sibling of
    /// `ReduceDamageToYouBy`.
    ReduceColorDamageToYouBy { color: crate::mana::Color, amount: u32 },
    /// "If a source would deal damage to a creature you control, it deals that
    /// much damage minus N to that creature instead" (Lashknife Barrier).
    /// The creature-side sibling of `ReduceDamageToYouBy`; applied in
    /// `GameState::scale_damage_to` before the doublers.
    ReduceDamageToYourCreaturesBy(u32),
    /// CR 615.1 — "Prevent all damage that would be dealt to you and
    /// permanents you control by sources with the chosen name" (Gideon's
    /// Intervention): the name is the source's `named_card`.
    PreventDamageToYouAndYoursFromNamed,
    /// "As long as you control a creature [if `requires_creature`], if damage
    /// dealt to a planeswalker you control matching `filter` would result in
    /// all loyalty counters on it being removed, instead all but one of those
    /// counters are removed" (Deification, CR 614.1a).
    DamageLeavesYourPlaneswalkersAtOneLoyalty { filter: SelectionRequirement, requires_creature: bool },
    /// CR 615 — "If a source an opponent controls would deal damage to you or
    /// a permanent you control, prevent N of that damage" (Valkmira,
    /// Protector's Shield): a shave per damage event, read by the source's
    /// controller in `GameState::scale_damage_to`.
    ReduceOpponentDamageToYouAndYoursBy(u32),
    /// The filtered sibling of `ReduceDamageToYourCreaturesBy`: only creatures
    /// you control matching `filter` get the reduction (Daunting Defender's
    /// Clerics, Circle of Solace-style tribal shields).
    ReduceDamageToYourMatchingCreaturesBy { filter: SelectionRequirement, amount: u32 },
    /// CR 615 — "If a source would deal damage to another [filter] you
    /// control, prevent all but `cap` of that damage" (Temple Altisaur). Read
    /// beside `ReduceDamageToYourMatchingCreaturesBy` in
    /// `GameState::scale_damage_to`; the static's own permanent is excluded.
    CapDamageToYourOtherMatchingCreatures { filter: SelectionRequirement, cap: u32 },
    /// CR 614.5 — "If a [color] source you control would deal damage to an
    /// opponent or a permanent an opponent controls, it deals that much damage
    /// plus `amount` instead" (Torbran, Thane of Red Fell); `source_color:
    /// None` matches any source. Added in `GameState::scale_damage_to` before
    /// the doublers / halvers. `other`: "another source", excluding the
    /// static's own permanent (Thor, Asgard's Avenger).
    AddDamageToOpponents {
        source_color: Option<crate::mana::Color>,
        amount: u32,
        #[serde(default)]
        other: bool,
        /// "A red **or artifact** source" (Mechanized Warfare): an artifact
        /// source qualifies whatever its colors.
        #[serde(default)]
        or_artifact: bool,
    },
    /// CR 614.5 — "If a noncreature source you control would deal damage to a
    /// creature, battle, or opponent, it deals that much damage plus `amount`
    /// instead." (Disciples of the Inferno.) Any creature counts, yours too.
    NoncreatureSourceDamageBonus { amount: u32 },
    /// CR 614.5 — like `AddDamageToOpponents` but the bonus equals the number of
    /// `kind` counters on this static's own source permanent, read live at
    /// damage time (Fated Firepower — "+ the number of fire counters on this").
    AddDamageToOpponentsPerCounter { kind: crate::card::CounterType },
    /// CR 614.x — "If a [color] source would deal damage to a player, it deals
    /// that much damage plus `amount` to that player instead." Unlike
    /// `AddDamageToOpponents`, this matches *any* controller's source of the
    /// color and *every* player (Tok-Tok, Volcano Born). Applied in
    /// `scale_damage_to` before the doublers/halvers.
    AddDamageFromColorToPlayers { color: crate::mana::Color, amount: u32 },
    /// CR 614.5 — "If a creature you control of one of these types would deal
    /// damage to a permanent or player, it deals that much damage plus `amount`
    /// instead." (Valley Flamecaller — Lizard/Mouse/Otter/Raccoon.) Keyed on the
    /// damage *source*'s computed creature types + controller; applied in
    /// `scale_damage_to` before the doublers/halvers.
    ControlledCreatureTypesDealExtraDamage {
        types: Vec<crate::card::CreatureType>,
        amount: u32,
    },
    /// CR 614.x — "If another [color] source you control would deal damage to a
    /// permanent or player, it deals that much damage plus `amount` instead."
    /// (Jaya, Venerated Firemage.) Unlike `AddDamageToOpponents`, it hits *any*
    /// permanent or player (not only opponents') and excludes the static's own
    /// source permanent. Applied in `scale_damage_to` before the doublers.
    YourColorSourcesDealExtraDamage {
        color: crate::mana::Color,
        amount: u32,
        /// "A [color] source you control", its own included (Searing Soloist).
        #[serde(default)]
        include_self: bool,
    },
    /// "If a source you control would deal damage, it deals that much plus
    /// `amount` instead" (I Call for Slaughter): to anything, whatever the source.
    YourSourcesDealExtraDamage { amount: u32 },
    /// CR 614 — "If a [color] instant or sorcery spell you control would deal
    /// damage, it deals double that damage instead" (Fire Servant). Applies
    /// only while the damage source is a *spell* of that color with one of the
    /// listed card types, controlled by this static's controller.
    YourColorSpellDamageDoubled { color: crate::mana::Color },
    /// Elesh Norn, Mother of Machines — "Permanents entering the battlefield
    /// don't cause abilities of permanents your opponents control to trigger.
    /// If a permanent entering the battlefield causes a triggered ability of a
    /// permanent you control to trigger, that ability triggers an additional
    /// time." In `etb_trigger_multiplier`, an opponent's copy zeroes your ETB
    /// triggers and each of your own adds one fire.
    EtbTriggerSpotlight,
    /// "If a permanent entering the battlefield causes a triggered ability of a
    /// permanent you control to trigger, that ability triggers an additional
    /// time" (Panharmonicon). Unlike `EtbTriggerSpotlight` it only adds fires,
    /// never suppresses. Read via `etb_trigger_multiplier`; `entering` narrows
    /// which entrants count, from this static's controller's view (`Any` for
    /// Yarok).
    DoubleControllerEtbTriggers { entering: crate::card::SelectionRequirement },
    /// "If a [leaving] permanent leaving the battlefield causes a triggered
    /// ability of a permanent you control to trigger, that ability triggers
    /// an additional time" — Gandalf the White's leaving half. `leaving` is
    /// read against the left object's last known information (CR 603.10a).
    DoubleControllerLeaveTriggers { leaving: crate::card::SelectionRequirement },
    /// Aboleth Spawn — "Whenever a creature entering under an opponent's
    /// control causes a triggered ability of that creature to trigger, you may
    /// copy that ability. You may choose new targets for the copy." Read at the
    /// three ETB-trigger push sites via `entering_trigger_copiers`: each fire
    /// of the entering creature's own ETB-caused trigger gets one copy per such
    /// static an opponent of its controller has, controlled by that opponent,
    /// as a "may" asked of them.
    CopyOpponentsEnteringCreatureTriggers,
    /// "If a triggered ability of an Ally you control triggers, that ability
    /// triggers an additional time." Katara, the Fearless. Read at trigger
    /// dispatch via `ally_trigger_extra_fires`; adds one fire per copy for
    /// any non-ETB or ETB trigger whose source is an Ally the controller
    /// controls.
    DoubleControllerAllyTriggers,
    /// Drivnod, Carnage Dominus — "If a creature dying causes a triggered
    /// ability of a permanent you control to trigger, that ability triggers an
    /// additional time." Read at trigger dispatch off the `triggered_by_death`
    /// candidate flag.
    DoubleControllerDeathTriggers,
    /// The Masamune — "Equipped creature has 'If a creature dying causes a
    /// triggered ability of this creature … to trigger, that ability triggers
    /// an additional time.'" `DoubleControllerDeathTriggers` scoped to the
    /// triggers of the permanent this Equipment is attached to.
    DoubleEquippedCreatureDeathTriggers,
    /// Cloud, Midgar Mercenary — "As long as this is equipped, if a triggered
    /// ability of this or an Equipment attached to it triggers, that ability
    /// triggers an additional time." Read at trigger dispatch from the
    /// trigger's source (`source_trigger_extra_fires`).
    EquippedSelfAndEquipmentTriggersTwice,
    /// "Damage isn't removed from this creature during cleanup steps"
    /// (Ancient Adamantoise) — the CR 514.2 sweep skips it.
    KeepsDamageThroughCleanup,
    /// "If damage would be dealt to this creature while it's equipped, prevent
    /// that damage. When damage is prevented this way, sacrifice an Equipment
    /// attached to this creature" (Outfitted Jouster).
    PreventDamageToSelfSacrificingEquipment,
    /// "Damage isn't removed from creatures during cleanup steps" (Case of the
    /// Market Melee): [`Self::KeepsDamageThroughCleanup`] for the whole board.
    CreaturesKeepDamageThroughCleanup,
    /// "You may pay {0} rather than pay the unearth cost of the first unearth
    /// ability you activate each turn" (Highway Reaver).
    FirstUnearthEachTurnFree,
    /// "It can't become night" (Angel of Eternal Dawn).
    CantBecomeNight,
    /// "Your opponents can't cast spells with mana value greater than the
    /// number of turns they have begun" (Angel of Eternal Dawn).
    OpponentsCantCastAboveTurnsBegun,
    /// "As long as this card is on top of your library, … you may cast it"
    /// (Chittering Illuminator). Read off the card there.
    CastSelfFromLibraryTop,
    /// "If this would deal noncombat damage, it deals that much plus `amount`
    /// instead" (Conductive Current's gift).
    OwnNoncombatDamagePlus { amount: u32 },
    /// An emblem's activated ability: `CreateEmblem` puts a card with it in
    /// the command zone (Enter the Eternities).
    EmblemHasAbility { ability: Box<ActivatedAbility> },
    /// "Once each turn, you may pay {0} rather than pay the mana cost for a
    /// [filter] spell you cast", from any zone (Grenzo, Crooked Jailer).
    ZeroCostOncePerTurnFromAnywhere { filter: SelectionRequirement },
    /// "If you would empower Jace, you may instead put that many loyalty
    /// counters on a Jace you control" (Remnants of Beleren).
    EmpowerMayGrowAnyJace,
    /// "Each [creature] crews Vehicles and stations permanents as though its
    /// power were `amount` greater" (Stoic Star-Captain).
    CrewStationPowerBonus { applies_to: Selector, amount: i32 },
    /// Covercast — "whenever you cast another instant or sorcery spell, if
    /// five or more mana was spent, this card intensifies", wherever it is.
    Covercast,
    /// A triggered ability of yours a creature you control becoming a target
    /// caused triggers an additional time (Valiant Emberkin).
    DoubleControllerCreatureTargetedTriggers,
    /// "The first spell you cast [each turn] that targets a creature costs
    /// `less` less", colored pips only (Head of the Class).
    FirstCreatureTargetingSpellColoredLess { less: crate::mana::ManaCost },
    /// CR 614.1c / 508.4 — "If a creature you control would enter while you
    /// control an attacking creature, instead it enters tapped and attacking"
    /// (Kira Nerys, Firebrand). Applied by `apply_enters_attacking_replacement`.
    YourCreaturesEnterAttacking,
    /// "[filter] spells you cast from exile have convoke" (Party Thrasher,
    /// CR 702.51). Read by the may-play cast path only, which taps the
    /// fewest untapped creatures that make the cost payable.
    ExileCastSpellsHaveConvoke { filter: crate::card::SelectionRequirement },
    /// "You may cast the exiled card by waterbending {X} rather than paying its
    /// mana cost" (Hama, the Bloodbender, CR 701.67): a cast of a card exiled
    /// with this may tap your untapped artifacts and creatures for its generic.
    ExiledWithThisCastByWaterbend,
    /// "You may spend [color] mana as though it were mana of any color to pay
    /// the activation costs of this creature's abilities" (Quicksilver
    /// Elemental, CR 609.4b) — every ability it has, printed or gained.
    SpendColorAsAnyForOwnAbilities { color: crate::mana::Color },
    /// Isshin, Two Heavens as One / Windcrag Siege (Mardu) — "If a creature
    /// attacking causes a triggered ability of a permanent you control to
    /// trigger, that ability triggers an additional time." Read at trigger
    /// dispatch off the `triggered_by_attack` candidate flag (and the
    /// self-source attack path in `combat.rs`).
    DoubleControllerAttackTriggers,
    /// Hama Pashar, Ruin Seeker — "Room abilities of dungeons you own trigger
    /// an additional time." Read where `Effect::Venture` pushes the room's
    /// trigger (`dungeon_room_extra_fires`); the extra copies carry no
    /// CR 309.6 completion tail, so a dungeon completes once.
    DungeonRoomsTriggerTwice,
    /// Dungeon Delver (a Background) — "Commander creatures you own have
    /// 'Room abilities of dungeons you own trigger an additional time.'" One
    /// extra fire per commander creature its owner controls, read off the
    /// battlefield by `dungeon_room_extra_fires`.
    CommanderCreaturesRoomsTriggerTwice,
    /// Panoptic Projektor — "If turning a face-down permanent face up causes
    /// a triggered ability of a permanent you control to trigger, that
    /// ability triggers an additional time." Read at trigger dispatch off the
    /// `triggered_by_face_up` candidate flag.
    DoubleControllerTurnedFaceUpTriggers,
    /// Krang, the All-Powerful — "If a player drawing a card causes a
    /// triggered ability of a permanent you control to trigger, that ability
    /// triggers an additional time." Read at trigger dispatch off the
    /// `triggered_by_draw` candidate flag.
    DoubleControllerDrawTriggers,
    /// CR 603.2 — "If you gaining life causes a triggered ability of a
    /// permanent you control to trigger, that ability triggers an additional
    /// time" (Dr. Beverly Crusher).
    DoubleControllerLifeGainTriggers,
    /// Barbara Wright — "Sagas you control have read ahead" (CR 715.3c): read
    /// in `saga_enter_advance` beside the printed `read_ahead` flag.
    YourSagasHaveReadAhead,
    /// Anhelo, the Painter — "The first instant or sorcery spell you cast
    /// each turn has casualty N." Read by `GameState::casualty_for` (the
    /// `CastSpellCasualty` action and the bot's casualty block).
    FirstInstantSorceryHasCasualty(u32),

    /// "Each instant and sorcery spell you cast has casualty N" (Silverquill, the Disputant).
    InstantsAndSorceriesHaveCasualty(u32),
    /// Rod of Absorption — "Whenever a player casts an instant or sorcery
    /// spell, exile it instead of putting it into a graveyard as it
    /// resolves." Read at the end of spell resolution
    /// (`resolving_spell_absorber`): the card goes to exile stamped
    /// `exiled_with` this permanent, so `R::ExiledWithSource` finds it.
    ExileResolvingInstantsAndSorceries,
    /// River Song's Diary — `ExileResolvingInstantsAndSorceries` for a spell
    /// cast from its owner's hand only.
    ExileResolvingHandCastInstantsAndSorceries,
    /// Ancient Greenwarden — "If a land entering causes a triggered ability
    /// of a permanent you control to trigger, that ability triggers an
    /// additional time." Read at trigger dispatch: a landfall trigger (the
    /// `triggered_by_land_entry` candidate flag) or an ETB-caused trigger
    /// whose entering subject is a land gets one extra fire per copy.
    DoubleControllerLandEntryTriggers,
    /// "If a creature you control being dealt damage causes a triggered
    /// ability of a permanent you control to trigger, that ability triggers
    /// an additional time" (Wayta, Trainer Prodigy — CR 603.2d). Read at
    /// trigger push through the `damaged_creature_controller` candidate
    /// field; the damaged creature's last-known information counts when the
    /// damage was lethal.
    DoubleControllerCreatureDamagedTriggers,
    /// The filter-based sibling of `DoubleControllerTriggersOfType`: "If a
    /// triggered ability of a creature you control matching `filter` triggers,
    /// that ability triggers an additional time" (Delney, Streetwise Lookout).
    /// A source that just left is read by last known information (CR 603.10a);
    /// `include_spells` adds "a triggered ability of a [matching] spell you
    /// control" (Echoes of Eternity).
    DoubleControllerTriggersMatching {
        filter: crate::card::SelectionRequirement,
        #[serde(default)]
        include_spells: bool,
    },
    /// "If a triggered ability of a [type] you control triggers, that ability
    /// triggers an additional time" — `DoubleControllerAllyTriggers` for any
    /// creature types. Read via `subtype_trigger_extra_fires`: one extra fire
    /// per copy for a trigger whose source is a controlled creature of one of
    /// `types`. `exclude_source` keeps the doubler off its own triggers
    /// (Harmonic Prodigy's "another Wizard").
    DoubleControllerTriggersOfType {
        types: Vec<crate::card::CreatureType>,
        #[serde(default)]
        exclude_source: bool,
    },
    /// "If a triggered ability of a legendary creature you control triggers,
    /// that ability triggers an additional time" (Annie Joins Up). The
    /// supertype-keyed sibling of `DoubleControllerTriggersOfType`.
    DoubleControllerLegendaryCreatureTriggers,
    /// "If a triggered ability of a permanent you control triggers, that
    /// ability triggers an additional time" (Fractured Realm) — the
    /// unconditional sibling of the type/supertype-keyed doublers.
    DoubleControllerPermanentTriggers,
    /// "If you casting … an instant or sorcery spell causes a triggered
    /// ability of a permanent you control to trigger, that ability triggers an
    /// additional time" (Veyran, Voice of Duality). Read by
    /// `fire_spell_cast_triggers`; copies raise no cast triggers here.
    DoubleYourInstantSorceryCastTriggers,
    /// "Creatures entering the battlefield don't cause triggered abilities to
    /// trigger" (Torpor Orb): an entering creature fires no ETB triggers, its
    /// own or other permanents' (`etb_trigger_multiplier` returns 0).
    /// `also_dies` extends it to creature-death triggers (Hushbringer).
    SuppressCreatureEtbTriggers {
        #[serde(default)]
        also_dies: bool,
        /// Extends suppression to entering **artifacts** as well (Doorkeeper
        /// Thrull — "Artifacts and creatures entering don't cause abilities to
        /// trigger"). `#[serde(default)]`.
        #[serde(default)]
        also_artifacts: bool,
    },
    /// "Each other planeswalker you control has the loyalty abilities of
    /// [this]." (Kasmina, Enigma Sage.) Read by `activate_loyalty_ability`,
    /// which appends the source's loyalty abilities (indices ≥ printed
    /// count) to every other friendly planeswalker.
    OtherPlaneswalkersHaveSourceLoyaltyAbilities,
    /// "[This] has all loyalty abilities of all other planeswalkers on the
    /// battlefield" (Nicol Bolas, Dragon-God). Self-scoped: read by
    /// `effective_loyalty_abilities`, which appends every *other* battlefield
    /// planeswalker's loyalty abilities (any controller) past the printed count.
    HasAllOtherPlaneswalkerLoyaltyAbilities,
    /// Ichormoon Gauntlet — "Planeswalkers you control have '[0]: Proliferate'
    /// and '[−12]: Take an extra turn after this one.'" Appended past the
    /// printed abilities at loyalty-activation time.
    PlaneswalkersHaveLoyaltyAbilities { abilities: Vec<LoyaltyAbility> },
    /// "Enchanted planeswalker has [loyalty abilities]" (Liliana's Talent):
    /// appended past the printed ones on the planeswalker this is attached to.
    AttachedPlaneswalkerHasLoyaltyAbilities { abilities: Vec<LoyaltyAbility> },
    /// "Whenever you activate a loyalty ability of enchanted planeswalker,
    /// copy that ability" (Rowan's Talent): read as the ability goes on the
    /// stack (`copy_loyalty_ability_for_grants`); the copy keeps its targets.
    CopyAttachedPlaneswalkerLoyaltyAbilities,
    /// "As long as this Equipment is attached to a creature, the first time
    /// you would create one or more tokens each turn, you may instead create
    /// that many tokens that are copies of equipped creature" (Mirrormind
    /// Crown; CR 614.1a, read by `token_replacement_for`).
    FirstTokensEachTurnCopyEquipped,
    /// "If this creature would be destroyed, regenerate it" (Mossbridge
    /// Troll; CR 701.15): an unending regeneration shield, read wherever a
    /// shield is (`has_regeneration`).
    RegeneratesInsteadOfDestroyed,
    /// "If another creature you control with a +1/+1 counter on it would be
    /// destroyed, instead remove all +1/+1 counters from it and all damage
    /// already dealt to it is healed" (Dr. McCoy, Surly Surgeon; CR 614.8).
    OtherCounteredCreaturesShedCountersInsteadOfDestroyed,
    /// "Planeswalkers you control aren't put into their owners' graveyards
    /// for having 0 loyalty" (Sanctum Lurker) — exempts them from CR 704.5i.
    YourPlaneswalkersSurviveZeroLoyalty,
    /// CR 401.6-adjacent: the controller may play/cast cards matching
    /// `filter` from the top of their library (Courser of Kruphix /
    /// Oracle of Mul Daya lands, Mystic Forge artifact+colorless spells).
    /// Checked in `play_land_with_face` and `cast_spell`.
    PlayFromLibraryTop { filter: crate::card::SelectionRequirement },
    /// CR 702.170 — "The top card of your library has plot; you may plot
    /// nonland cards from the top of your library" (Fblthp, Lost on the
    /// Range). `plot_card` accepts the library's top card, charging the
    /// card's own mana cost as its plot cost.
    MayPlotFromLibraryTop,
    /// Like `PlayFromLibraryTop`, but capped at one cast/play from the library
    /// top per turn (Johann, Apprentice Sorcerer — "Once each turn, you may cast
    /// an instant or sorcery spell from the top of your library"). Tracked via
    /// `Player.cast_from_library_top_this_turn`.
    PlayFromLibraryTopOncePerTurn { filter: crate::card::SelectionRequirement },
    /// Like `PlayFromLibraryTop`, but a *spell* cast this way pays life equal to
    /// its mana value instead of its mana cost (Bolas's Citadel). Lands are
    /// still played for free. Read by the cast-from-top path.
    PlayFromLibraryTopPayLife { filter: crate::card::SelectionRequirement },
    /// "You may cast [filter] spells from the top of your library by
    /// sacrificing a [sacrifice] permanent in addition to paying their other
    /// costs" (Into the Pit). Spells only — no land plays. Read by the
    /// cast-from-top path (`library_top_sacrifice_grant`).
    PlayFromLibraryTopBySacrificing {
        filter: crate::card::SelectionRequirement,
        sacrifice: crate::card::SelectionRequirement,
    },
    /// "You may cast [filter] spells from the top of your library by
    /// removing a counter from a creature you control in addition to paying
    /// their other costs" (Falco Spara, Pactweaver). Spells only. Read by the
    /// cast-from-top path (`library_top_counter_grant`).
    PlayFromLibraryTopByRemovingCounter { filter: crate::card::SelectionRequirement },
    /// "Creatures you control with +1/+1 counters on them have all
    /// activated abilities of all creature cards exiled with [the
    /// source]." Agatha's Soul Cauldron — the exile-zone sibling of
    /// `HasActivatedAbilitiesOfGraveyardCreatures`.
    CounteredCreaturesHaveAbilitiesOfExiledWithSource,
    /// "[Permanents] you control have all activated abilities of all
    /// [`lenders`] cards exiled with [the source]" (Steward of the Harvest,
    /// `filter` = creatures, `lenders` = lands; Hazel's Brewmaster, Foods and
    /// creature cards). `None` lends from every exiled card. Collected by
    /// `grant_scan`; rides the activated-grant lane.
    ControlledHaveAbilitiesOfExiledWithSource {
        filter: crate::card::SelectionRequirement,
        #[serde(default)]
        lenders: Option<crate::card::CardType>,
    },
    /// "As long as the top card of your library is a [filter] card, this
    /// creature has all activated abilities of that card" (Conspicuous
    /// Snoop). A self-only grant surfaced by `granted_abilities_for`,
    /// reading the controller's live library top.
    HasActivatedAbilitiesOfLibraryTop { filter: SelectionRequirement },
    /// Grafdigger's Cage: creature cards in graveyards and libraries can't
    /// enter the battlefield, and players can't cast spells from graveyards
    /// or libraries.
    GraveyardLibraryLockdown,
    /// Weathered Runestone: Grafdigger's Cage over NONLAND PERMANENT cards —
    /// none enters from a graveyard or library, and players can't cast spells
    /// from graveyards or libraries.
    NonlandPermanentGraveyardLibraryLockdown,
    /// Kunoros, Hound of Athreos: the graveyard-only sibling — creature
    /// cards in graveyards can't enter the battlefield and players can't
    /// cast spells from graveyards (library plays unaffected).
    GraveyardLockdown,
    /// Soulless Jailer: permanent cards in graveyards can't enter the
    /// battlefield, and players can't cast noncreature spells from
    /// graveyards or exile.
    GraveyardExileLockdown,
    /// Underworld Breach: each nonland card in the controller's graveyard
    /// has escape — its own mana cost plus exile `exile_count` other cards.
    GraveyardCardsHaveEscape { exile_count: u32 },
    /// A narrowed Underworld Breach: cards in the controller's graveyard
    /// matching `filter` may be cast for their mana cost plus exiling
    /// `exile_count` other graveyard cards (Kotis, Sibsig Champion), via the
    /// escape path (`effective_escape` / `GameAction::CastEscape`).
    /// `your_turn_only`: the controller's turn only; `once_per_turn`: each
    /// source's grant is spent by one cast a turn.
    GraveyardCardsHaveEscapeMatching {
        filter: SelectionRequirement,
        exile_count: u32,
        #[serde(default)]
        your_turn_only: bool,
        #[serde(default)]
        once_per_turn: bool,
    },
    /// CR 508.1 — "No more than `n` creatures can attack you each combat"
    /// (Crawlspace). Enforced when attacks are declared against the source's
    /// controller; planeswalker and battle attacks are unaffected, matching
    /// the printed "attack you".
    AttackerCapAgainstController { n: usize },
    /// "Each creature card in your graveyard has the chosen creature type in
    /// addition to its other types" — the type comes from the source's
    /// as-enters `chosen_creature_type`. Ashes of the Fallen. Read by the
    /// hidden-zone card evaluator, so graveyard-scoped tribal filters
    /// (Patriarch's Bidding, Rally cards, soulshift) see it.
    YourGraveyardCreaturesHaveChosenType,
    /// "…and the same is true for creature spells you control and creature
    /// cards you own that aren't on the battlefield" — the any-zone sibling
    /// of `YourGraveyardCreaturesHaveChosenType`, gated by `filter` (Leyline
    /// of Transformation). Pairs with `MatchingAreChosenTypeToo` for the
    /// battlefield half, which layers handle.
    OwnedCardsOffBattlefieldAreChosenTypeToo { filter: SelectionRequirement },
    /// Conspiracy: the same, instead of the creature types they have.
    OwnedCardsOffBattlefieldAreChosenType { filter: SelectionRequirement },
    /// The fixed-type sibling: matching creature spells you control and cards
    /// you own off the battlefield are `creature_type` too (Roshan, Hidden
    /// Magister's Assassins; the battlefield half is `AddCreatureTypeToMatching`).
    OwnedCardsOffBattlefieldAreTypeToo { filter: SelectionRequirement, creature_type: crate::card::CreatureType },
    /// Maskwood Nexus's off-battlefield half: matching creature spells you
    /// control and cards you own that aren't on the battlefield are every
    /// creature type (CR 205.3). The battlefield half is a changeling grant.
    OwnedCardsOffBattlefieldAreEveryCreatureType { filter: SelectionRequirement },
    /// "Land cards you own that aren't on the battlefield are [type]s in
    /// addition to their other types" (Dune Chanter's Deserts). Read by the
    /// off-battlefield `HasLandType` arms; the battlefield half is a
    /// `LandTypeChanger`.
    OwnedLandCardsOffBattlefieldHaveLandType(crate::card::LandType),
    /// "[`having`] spells you control and [`having`] cards you own that aren't
    /// on the battlefield are [`add`]s in addition to their other types" (CR
    /// 205.1a / 611.3a; Biotransference). Read by
    /// `card_off_battlefield_gains_card_type`; the battlefield half is an
    /// `AddCardTypeToMatching`. `nonland`: nonland cards only (Encroaching
    /// Mycosynth).
    OwnedCardsOffBattlefieldHaveCardType {
        having: crate::card::CardType,
        add: crate::card::CardType,
        #[serde(default)]
        nonland: bool,
        /// Permanent spells you control, not cards elsewhere (Secret Arcade).
        #[serde(default)]
        spells_only: bool,
    },
    /// Six: during the controller's turn, nonland permanent cards in their
    /// graveyard have retrace (CR 702.55).
    GraveyardPermanentsHaveRetraceDuringYourTurn,
    /// "[filter] cards in your graveyard have retrace" (Deeproot Historian),
    /// read by `GameState::effective_retrace`.
    GraveyardCardsHaveRetrace { filter: SelectionRequirement },
    /// CR 702.133 — "each [filter] card in your graveyard has jump-start"
    /// (Niv-Mizzet, Supreme), read by `GameState::effective_jump_start`.
    GraveyardCardsHaveJumpStart { filter: SelectionRequirement },
    /// "Spells you cast with jump-start aren't exiled" (Jiffy, Vehicle Repairer).
    JumpStartDoesntExile,
    /// CR 702.190 — "Creature cards in your graveyard have sneak [cost]. You
    /// may cast creature spells from your graveyard using their sneak
    /// abilities" (Ninja Teen's level 3): a printed sneak is used as printed,
    /// any other creature card takes this one. Read by the graveyard
    /// alternative-cast hop (`GameState::graveyard_sneak_cost`).
    GraveyardCreaturesHaveSneak { cost: crate::mana::ManaCost },
    /// "Land cards in your graveyard have dredge N" (The Necrobloom, CR
    /// 702.52) — read by `GameState::try_dredge_instead_of_draw`.
    YourGraveyardLandsHaveDredge(u32),
    /// Karn, the Great Creator: activated abilities of artifacts the
    /// controller's opponents control can't be activated.
    OpponentsCantActivateArtifactAbilities,
    /// Ulamog, the Defiler: the source has annihilator X, where X is the
    /// number of +1/+1 counters on it (computed-keyword injection).
    AnnihilatorPerPlusOneCounter,
    /// CR 614.10 — skip-step replacement: "[players/you] skip [their/your]
    /// <step> step(s)." The skipped step never occurs — no turn-based
    /// actions, step triggers, or priority (a skipped untap also skips
    /// phasing). Eon Hub (upkeep, all players), Stasis (untap, all players).
    SkipStep {
        step: crate::TurnStep,
        /// `true` = every player's step; `false` = only the controller's.
        all_players: bool,
    },
    /// Ensnaring Bridge — creatures with power greater than the number of
    /// cards in this permanent's controller's hand can't attack. Enforced
    /// in `declare_attackers` against layer-computed power.
    AttackPowerCapByControllerHand,
    /// CR 305.7 — "[lands] are <type>" statics. `replace: true` strips the
    /// other land types and all abilities (Blood Moon / Magus of the Moon —
    /// the intrinsic mana ability follows the computed type); `false` adds
    /// the type alongside (Urborg, Tomb of Yawgmoth).
    LandTypeChanger {
        applies_to: Selector,
        land_type: crate::card::LandType,
        replace: bool,
    },
    /// CR 305.7 — `LandTypeChanger` whose type is the source's
    /// `chosen_land_type` (Phantasmal Terrain: "As this Aura enters, choose a
    /// basic land type. Enchanted land is the chosen type."). No-op until
    /// the as-enters choice stamps it.
    LandTypeChangerChosen { applies_to: Selector, replace: bool },
    /// CR 305.7 — "Basic lands of the first chosen type are the second chosen type" (Illusionary Terrain).
    ChosenBasicsAreSecondType,
    /// CR 305.7 — "Lands you control are the [chosen] type in addition to
    /// their other types." Reads the source permanent's `chosen_land_type`
    /// (stamped by `Effect::ChooseBasicLandTypeForSource` as it entered) and
    /// adds that basic land type to every land the source's controller
    /// controls (layer-4, additive). No-op until a type is chosen. Realmwright.
    LandsYouControlAreChosenType,
    /// CR 205.3 — "Creatures you control are the chosen type" (Conspiracy).
    /// Reads the source's `chosen_creature_type` (stamped as it entered) and
    /// *replaces* every controlled creature's subtypes with it at layer 4.
    /// No-op until a type is chosen. The printed rider covering creature
    /// spells and creature cards you own off the battlefield is not modeled.
    CreaturesYouControlAreChosenType,
    /// CR 205.3 — "[filter] you control are the chosen creature type in
    /// addition to their other types" (Lifecraft Engine's Vehicles). A layer-4
    /// *additive* subtype grant keyed to the source's `chosen_creature_type`;
    /// no-op until a type is chosen.
    MatchingAreChosenTypeToo { filter: SelectionRequirement },
    /// CR 601.3 — "Players can't cast spells with the same name as a nontoken
    /// permanent" and can't play nonbasic lands sharing such a name (Cornered
    /// Market). Symmetric; checked at the cast and land-play gates.
    NoSpellOrNonbasicLandSharingAPermanentName,
    /// CR 305.7 — a `LandTypeChanger` gated on the source carrying at least `n`
    /// counters of `kind`. The layer effect only materializes while the
    /// threshold holds (Zhao, the Moon Slayer — "As long as Zhao has a
    /// conqueror counter on him, nonbasic lands are Mountains").
    LandTypeChangerWhileCounters {
        applies_to: Selector,
        land_type: crate::card::LandType,
        replace: bool,
        kind: crate::card::CounterType,
        n: u32,
    },
    /// "Each instant and sorcery spell you cast costs {N} less to cast for
    /// each creature it targets" (Battlefield Thaumaturge). Generic-only,
    /// applied in `cost_reduction_for_spell`.
    YourISSpellsCostLessPerTargetCreature { amount: u32 },
    /// CR 601.2f — "Spells you cast cost {1} less to cast for each card with
    /// the same name as that spell in your graveyard" (Locket of Yesterdays).
    SpellsCostLessPerSameNameInYourGraveyard,
    /// "Spells you cast cost {`yours_less`} less to cast for each target.
    /// Spells your opponents cast cost {`opponents_more`} more to cast for
    /// each target." (Hinata, Dawn-Crowned.) Generic only; read by
    /// `per_target_cost_shift` on every cast path that knows its targets.
    PerTargetSpellCost { yours_less: u32, opponents_more: u32 },
    /// "Abilities you activate that aren't mana abilities cost {N} less to
    /// activate. This effect can't reduce the mana in that cost to less
    /// than one mana." Zirda, the Dawnwaker (generic-only reduction).
    ActivationCostReduction { amount: u32 },
    /// "Activated abilities of creatures you control cost {N} less to activate.
    /// This effect can't reduce the mana in that cost to less than one mana."
    /// Biomancer's Familiar / Training Grounds-style (generic-only). Applies
    /// when the ability's source is a creature the static's controller controls.
    YourCreatureActivatedAbilitiesCostLess { amount: u32 },
    /// The symmetric form: "Activated abilities of creatures cost {N} less …
    /// can't reduce the mana in that cost to less than one mana" — every
    /// player's creatures (Heartstone). Generic-only, floored like the above.
    CreatureActivatedAbilitiesCostLess { amount: u32 },
    /// The same, by the static's source's power: "cost {X} less to activate,
    /// where X is [this]'s power" (Agatha of the Vile Cauldron).
    YourCreatureActivatedAbilitiesCostLessBySourcePower,
    /// "Activated abilities of [filter] you control cost {N} less to
    /// activate" (Sam, Loyal Attendant's Foods). Generic only, no floor.
    MatchingActivatedAbilitiesCostLess { filter: SelectionRequirement, amount: u32 },
    /// The floored sibling — "… can't reduce the mana in that cost to less
    /// than one mana" (Forensic Gadgeteer's artifacts).
    MatchingActivatedAbilitiesCostLessFloored { filter: SelectionRequirement, amount: u32 },
    /// "Activated abilities of cards in your graveyard cost {N} less to
    /// activate. This effect can't reduce the mana in that ability's
    /// activation cost to less than one mana" (Convergence of Dominion; its
    /// commander gate is a `WhileCondition`).
    GraveyardActivatedAbilitiesCostLess { amount: u32 },
    /// "Activated abilities of creature cards in your graveyard cost {N}
    /// less to activate" (Embalmer's Tools) — generic only, no one-mana
    /// floor, and only for a creature card's abilities.
    GraveyardCreatureAbilitiesCostLess { amount: u32 },
    /// "If a spell or ability you control would counter a spell, instead
    /// exile that spell and you may play that card without paying its mana
    /// cost" (Guile) — CR 614.1a, read in `countered_spell_off_stack`; the
    /// permission is Spelljack's (`MayPlayDuration::WhileExiled`).
    CounterBecomesExileFreePlay,
    /// "The first activated ability of an artifact you activate each turn
    /// costs {N} less to activate" (Tezzeret, Betrayer of Flesh). Generic
    /// only, no floor; mana abilities count as the first (2022-02-18 ruling).
    FirstArtifactAbilityEachTurnCostsLess { amount: u32 },
    /// "The first activated ability you activate during your turn that
    /// targets a creature you control costs {N} less to activate" (Professor
    /// Hojo). Generic only; equip counts. Read by
    /// `GameState::own_creature_target_discount`.
    FirstOwnCreatureTargetingAbilityCostsLess { amount: u32 },
    /// "If a creature you control would explore, instead it explores, then it
    /// explores again" (Topography Tracker) — read by `Effect::Explore`.
    ExploresTwice,
    /// "If a creature you control would explore, instead you scry 1, then that
    /// creature explores" (Twists and Turns) — read by `Effect::Explore`
    /// (`game/explore.rs`); each such permanent adds a scry 1.
    ScryBeforeExploring,
    /// "You gain life rather than lose life from radiation" (Strong, the
    /// Brutish Thespian) — read by the rad-counter turn-based action.
    GainLifeFromRadiation,
    /// "You may look at an additional N cards each time you surveil"
    /// (Enhanced Surveillance), read by `Effect::Surveil`.
    SurveilLooksExtra { n: u32 },
    /// "If you would scry a number of cards, scry that many cards plus `n`
    /// instead" (Kenessos, Priest of Thassa), read by `Effect::Scry`.
    ScryLooksExtra { n: u32 },
    /// "If you would scry a number of cards, draw that many cards instead"
    /// (Eligeth, Crossroads Augur — CR 614.1a), read by `Effect::Scry`.
    ScryBecomesDraw,
    /// Thran Portal — "This land is the chosen type in addition to its other
    /// types": the source's own `chosen_land_type`, layer 4 (Realmwright's
    /// `LandsYouControlAreChosenType` covers every land you control).
    SelfIsChosenLandType,
    /// Thran Portal — "Mana abilities of this land cost an additional `n`
    /// life to activate": stamped on its intrinsic (CR 305.6) mana abilities.
    SelfManaAbilitiesCostLife(u32),
    /// "You may play lands and cast spells from among cards in your graveyard
    /// you've surveilled this turn … pay life equal to its mana value rather
    /// than its mana cost" (Eye of Duskmantle): stamped as a pay-life may-play
    /// permission on each card surveilled into the graveyard.
    MayPlaySurveilledThisTurnForLife,
    /// CR 702.131b — Ascend on a permanent: any time its controller controls
    /// ten or more permanents, they get the city's blessing. Checked on every
    /// permanent entry (`GameState::apply_permanent_ascend`).
    Ascend,
    /// CR 702.27b — "Buyback costs cost {N} less" (Memory Crystal). Reduces
    /// the generic part of the buyback surcharge only, and only for its
    /// controller's casts.
    BuybackCostsLess { amount: u32 },
    /// DFT — "Exhaust abilities of other permanents you control cost {N} less
    /// to activate" (Boom Scholar). Generic-only, never below one mana; applies
    /// only to CR 702.177 exhaust abilities of the controller's *other*
    /// permanents.
    OtherExhaustActivationCostReduction { amount: u32 },
    /// Elvish Refueler — "During your turn, as long as you haven't activated
    /// an exhaust ability this turn, you may activate exhaust abilities as
    /// though they haven't been activated." Lifts the CR 702.177 once-per-game
    /// gate for the controller's first exhaust activation of each of their
    /// turns.
    ExhaustReusableOnYourTurn,
    /// CR 702.6 — "You may activate equip abilities any time you could cast an
    /// instant" (Leonin Shikari). Lifts the sorcery-speed gate on the
    /// controller's `GameAction::Equip`.
    ControllerEquipAtInstantSpeed,
    /// CR 702.6 — "Equip costs you pay cost {N} less" (Auriok Steelshaper,
    /// Brass Squire-style discounts). Reduces the controller's equip-cost
    /// generic by `amount`, never below the colored portion.
    EquipCostReduction { amount: u32 },
    /// "Equip abilities you activate of other Equipment you control cost {N}
    /// less" (Bladehold War-Whip): `EquipCostReduction` sparing its own equip.
    EquipCostReductionOtherEquipment { amount: u32 },
    /// "Equip abilities you activate that target this creature cost {N}
    /// less to activate" (Fervent Champion, Helitrooper, Cloud, Planet's
    /// Champion) — `EquipCostReduction` gated on the equip's target being
    /// the static's own permanent.
    EquipCostReductionTargetingSelf { amount: u32 },
    /// "Equip abilities you activate that target enchanted creature cost {N}
    /// less to activate. Aura spells you cast that target enchanted creature
    /// cost {N} less to cast." (Strong Back.) Reduces the generic part of
    /// the controller's equip cost or Aura spell whose target is the
    /// permanent this Aura enchants. Read by `GameState::equip` and the
    /// spell cost-reduction walk.
    CostReductionTargetingHost { amount: u32 },
    /// "You draw cards from the bottom of your library rather than the top"
    /// (River Song). Read by `draw_one` for the static's controller.
    ControllerDrawsFromBottom,
    /// Belt of Giant Strength — "this ability costs {X} less to activate,
    /// where X is the power of the creature it targets", on the Equipment's
    /// own equip. Read by `GameState::equip`.
    EquipCostReducedByTargetPower,
    /// Dragonfire Blade — "this ability costs {1} less to activate for each
    /// color of the creature it targets", on the Equipment's own equip. Read
    /// by `GameState::equip`.
    EquipCostReducedPerTargetColor,
    /// "This ability costs {1} less to activate for each [filter] you
    /// control" on its own equip (Plate Armor: each other Equipment). The
    /// filter is read with the Equipment as source. Read by `GameState::equip`.
    EquipCostReducedPerControlled { filter: SelectionRequirement },
    /// "This ability costs {N} less to activate if [condition]" on its own
    /// equip (Crown of Gondor: {3} less while you're the monarch).
    EquipCostReducedWhile { condition: crate::effect::Predicate, amount: u32 },
    /// "This Equipment's equip ability costs {N} less to activate if it
    /// targets a [filter]" (Ghostfire Blade: {2} less for a colorless
    /// creature). Read by `GameState::equip` against the chosen target.
    EquipCostReducedIfTarget { filter: crate::card::SelectionRequirement, amount: u32 },
    /// "Equipment you control have equip {0}" while `condition` holds
    /// (Puresteel Paladin's metalcraft). The {0} equip is always the cheaper
    /// of the two, so `GameState::equip` pays it in place of the printed one.
    EquipmentYouControlEquipZeroWhile { condition: crate::effect::Predicate },
    /// CR 702.6c — "Equipment you control have equip [quality] {0}": a second
    /// equip ability that only targets a creature matching `filter` (Syr
    /// Gwyn's "equip Knight {0}"). `GameState::equip` pays {0} when the target
    /// matches.
    EquipmentYouControlEquipZeroFor { filter: crate::card::SelectionRequirement },
    /// CR 702.6 — "Equipment you control have equip `cost`" (Astor, Bearer of
    /// Blades' {1}): a second equip ability on each of them. `GameState::equip`
    /// pays it in place of the printed one when it is cheaper.
    EquipmentYouControlHaveEquip { cost: crate::mana::ManaCost },
    /// CR 613 — "Each noncreature, non-Equipment artifact is an Equipment
    /// with equip {X} and 'Equipped creature gets +X/+0,' where X is that
    /// artifact's mana value" (Bludgeon Brawl). Global; the granted subtype,
    /// equip cost and bonus are all computed per artifact.
    ArtifactsAreEquipment,
    /// "[filter] artifacts are Equipment in addition to their other types
    /// and have 'Equipped creature gets +`power`/+`toughness`' and equip `equip`"
    /// (Arterial Alchemy: Blood tokens you control). `filter` reads the
    /// source's controller as "you". Rides Bludgeon Brawl's per-artifact pass.
    /// `filtered_equip` is a cheaper "equip [quality] {N}" (Gemcutter
    /// Buccaneer's "equip Pirate {1}"), as `CardDefinition::equip_filtered_cost`.
    MatchingArtifactsAreEquipment {
        filter: SelectionRequirement,
        equip: crate::mana::ManaCost,
        power: i32,
        #[serde(default)]
        toughness: i32,
        #[serde(default)]
        filtered_equip: Option<Box<(SelectionRequirement, crate::mana::ManaCost)>>,
    },
    /// CR 702.35 — "Each [filter] card you own that isn't on the battlefield
    /// has madness. The madness cost is equal to its mana cost." (Falkenrath
    /// Gorger.) Consulted where a discard looks for a madness cost.
    OwnedCardsHaveMadness { filter: SelectionRequirement },
    /// CR 707.2 / 614.1c — "[filter] creatures you control enter as a copy of
    /// `of`" (Infinite Reflection: nontoken creatures, the enchanted creature;
    /// Essence of the Wild: creatures, this). Applied where `enters_as_copy` is.
    CreaturesEnterAsCopyOf { filter: SelectionRequirement, of: crate::effect::Selector },
    /// The same of a card by name (The Inspector Inspector).
    CreaturesEnterAsCopyOfNamed { filter: SelectionRequirement, name: String },
    /// CR 606.3 override — "You may activate loyalty abilities of planeswalkers
    /// you control on any player's turn any time you could cast an instant."
    /// (Teferi, Temporal Archmage's emblem.) Printed on a planeswalker it
    /// covers that planeswalker only (Teferi, Master of Time). Read by
    /// `activate_loyalty_ability`.
    LoyaltyAbilitiesAtInstantSpeed,
    /// CR 606.3 — "Players can't activate planeswalkers' loyalty abilities"
    /// (The Immortal Sun). Read in `activate_loyalty_ability`.
    NoLoyaltyAbilities,
    /// CR 615 — "If a spell you control would deal damage to an opponent,
    /// prevent that damage. Create a `token` for each 1 damage prevented this
    /// way." (Hostility.) Applied in the noncombat damage funnel.
    SpellDamageToOpponentsBecomesTokens { token: std::sync::Arc<crate::card::TokenDefinition> },
    /// CR 601 — "Players can't cast spells during combat." (Basandra, Battle
    /// Seraph.) A cast-time lock for every seat during the combat phase.
    PlayersCantCastDuringCombat,
    /// "Your opponents can't cast spells during combat" (Marisi, Breaker of
    /// the Coil) — the opponents-only half of Basandra's lock (CR 506.1).
    OpponentsCantCastDuringCombat,
    /// "Creatures controlled by players who chose war get +3/+0. Creatures
    /// controlled by players who chose peace get +0/+3." (Archangel of
    /// Strife.) The choices are the source's `modes_chosen`, indexed by seat
    /// (0 war, 1 peace), stamped by `Effect::EachPlayerChoosesWarOrPeace`.
    WarOrPeace,
    /// CR 602.5 / 614 — "Activated abilities cost {N} more to activate
    /// unless they're mana abilities." Applies to every player's
    /// activations (Suppression Field).
    ActivationTax { amount: u32 },
    /// CR 602.5 / 614 — "Activated abilities of [filter] cost {N} more to
    /// activate" (Gloom's white enchantments). Every player's non-mana
    /// activations whose source matches `filter`.
    FilteredActivationTax { filter: SelectionRequirement, amount: u32 },
    /// "Activated abilities of sources with the chosen name cost {N} more to
    /// activate" (Skyseer's Chariot). The name comes from the static source's
    /// `named_card` (CR 201.3, stamped by `Effect::NameCard`); mana abilities
    /// are taxed too, matching the printed wording's lack of an exclusion.
    NamedSourcesActivationTax { amount: u32 },
    /// CR 201.3 — "Activated abilities of sources with the chosen name can't be
    /// activated unless they're mana abilities" (Pithing Needle). The name is
    /// the static source's `named_card`, as for
    /// [`Self::NamedSourcesActivationTax`].
    ///
    /// This used to be implicit — any permanent whose `named_card` matched shut
    /// the abilities off — but `named_card` also backs taxes, cast locks
    /// (Meddling Mage) and land neutralization (Alpine Moon), and every such
    /// card silently suppressed the named card's abilities too. A named effect
    /// keeps them apart.
    NamedSourcesAbilitiesCantBeActivated,
    /// `NamedSourcesAbilitiesCantBeActivated` without the mana-ability
    /// exception (Phyrexian Revoker). In `dispatch_bits::MANA_STATIC`.
    NamedSourcesAbilitiesCantBeActivatedInclMana,
    /// CR 602.5 / 614 — "Activated abilities of enchanted/equipped creature
    /// cost {N} more to activate" (Oppressive Rays). Applies only to
    /// activations whose source is the permanent this Aura is attached to.
    AttachedActivationTax { amount: u32 },
    /// CR 602.5b — "Activated abilities of [filter] cost an additional
    /// 'Sacrifice a [sacrifice]' to activate" (Brutal Suppression). Applies to
    /// every player's non-mana activations whose source matches `filter`; the
    /// activator sacrifices one matching permanent per taxing static.
    ActivationAdditionalSacrifice {
        filter: SelectionRequirement,
        sacrifice: SelectionRequirement,
    },
    /// CR 606 — "Loyalty abilities of planeswalkers your opponents control
    /// cost {N} more to activate" (Eidolon of Obstruction). Summed across the
    /// taxers an activating player's opponents control and paid as extra
    /// generic mana at `activate_loyalty_ability`.
    OpponentLoyaltyActivationTax { amount: u32 },
    /// Tithe Taker — "During your turn, spells your opponents cast cost {amount}
    /// more and non-mana abilities your opponents activate cost {amount} more."
    /// Only bites on the source controller's turn and never taxes the
    /// controller's own spells/abilities. Spell half read in
    /// `extra_cost_for_spell`; ability half in `effective_ability_mana_cost`.
    OpponentActivityCostsMoreOnYourTurn { amount: u32 },
    /// "During each of your turns, you may cast a permanent spell of each
    /// permanent type from your graveyard." Muldrotha, the Gravetide
    /// (checked in `cast_spell`; per-type-per-turn tally on the player).
    MayCastPermanentsFromGraveyard,
    /// "During each of your turns, you may play a land and cast a spell from
    /// among cards in graveyards that were put there from libraries this
    /// turn." (Coram, the Undertaker.) Any graveyard; a one-land, one-spell
    /// budget per turn (`game/milled_play.rs`).
    MayPlayCardsMilledThisTurn,
    /// Kagha, Shadow Archdruid — "once during each of your turns, you may play
    /// a land or cast a permanent spell from among cards in your graveyard
    /// that were put there from your library this turn." Own graveyard, one
    /// play a turn, its own budget beside Coram's (`game/milled_play.rs`).
    MayPlayOwnMilledPermanentOncePerTurn,
    /// "During your turn, you may play cards exiled with this. If you cast a
    /// spell this way, pay life equal to its mana value rather than pay its
    /// mana cost." (Valgavoth, Terror Eater.) Read by
    /// `cast_from_zone_without_paying`; land plays through the grant share the
    /// engine-wide may-play land gap.
    PlayExiledWithSourceForLife,
    /// "During your turn, you may cast creature spells from among cards you
    /// own exiled with this creature by removing `counters` counters from
    /// among creatures you control in addition to paying their other costs"
    /// (Dawnhand Dissident). Read by `cast_from_zone_without_paying`
    /// (`game/linked_exile_counter_cast.rs`).
    CastLinkedExiledCreaturesForCounters { counters: u32 },
    /// "You may play lands and cast noncreature spells from among cards you
    /// exiled that have fetch counters on them, and you may spend mana as
    /// though it were mana of any color to cast those spells" (Haldan, Avid
    /// Arcanist). The grants are stamped as the cards are exiled
    /// (`MayPlayDuration::WhileHolderControlsFetchPlayer`) and woken or parked
    /// as a permanent with this static enters or leaves.
    PlayFetchCounteredExiles,
    /// "If [this] is your commander, choose a color before the game begins.
    /// [It] is the chosen color." (Clara Oswald's Impossible Girl). Read once,
    /// by `GameState::seat_commanders`; inert in play.
    CommanderChoosesColorBeforeGame,
    /// "You may cast [filter] spells from your graveyard by paying `life`
    /// life in addition to paying their other costs. If you cast a spell this
    /// way, it enters with a finality counter." Noctis, Prince of Lucis
    /// (checked in `cast_spell`; the life is paid on a successful cast and
    /// the finality counter stamped via `CardInstance.pending_etb_counters`).
    GraveyardCastWithLifeSurcharge { filter: SelectionRequirement, life: u32 },
    /// "Once during each of your turns, you may cast a [filter] spell from your
    /// graveyard" (Gisa and Geralf) — the no-sacrifice sibling of
    /// `GraveyardCastBySacrificingOncePerTurn`, sharing its per-source tally.
    /// With `exile_after`, a spell cast this way that would go to the graveyard
    /// is exiled instead (Kess, Dissident Mage; CR 702.34a).
    GraveyardCastOncePerTurn {
        filter: SelectionRequirement,
        #[serde(default)]
        exile_after: bool,
        /// "…with mana value less than or equal to the number of `kind`
        /// counters on [this]" (Arcade Gannon's quest counters).
        #[serde(default)]
        mv_at_most_counters: Option<crate::card::CounterType>,
        /// "If you cast a spell this way, that artifact enters tapped"
        /// (Edgar, Master Machinist).
        #[serde(default)]
        enters_tapped: bool,
        /// "…that artifact creature enters with a finality counter on it"
        /// (Overflow Submatrix).
        #[serde(default)]
        finality: bool,
    },
    /// "Once during each of your turns, you may cast a [filter] spell from your
    /// graveyard by sacrificing a [sacrifice] in addition to paying its other
    /// costs" (Exploration Broodship's station band). Checked in `cast_spell`
    /// on the controller's turn; one cast per source per turn
    /// (`PlayerCold::graveyard_sac_cast_sources_this_turn`). Read off
    /// `static_abilities` and the active station bands' `statics`.
    GraveyardCastBySacrificingOncePerTurn {
        filter: SelectionRequirement,
        sacrifice: SelectionRequirement,
        /// "If a spell cast this way would be put into your graveyard, exile it
        /// instead" (Maestros Ascendancy).
        #[serde(default)]
        exile_after: bool,
    },
    /// "Once during each of your turns, you may play a land from your graveyard
    /// or cast a [filter] spell from your graveyard. If you do, it gains 'When
    /// this permanent is put into a graveyard from the battlefield, exile it
    /// and you gain `rider_life` life.'" (Serra Paragon). Shares
    /// `GraveyardCastOncePerTurn`'s tally; the rider is baked onto the
    /// permanent as it enters (`bake_grant`, so it ends with the object — CR
    /// 400.7). The Eighth Doctor's version: a historic land (`land_filter`;
    /// `None` = any land) and an exile-if-it-would-leave rider.
    GraveyardPlayOncePerTurnWithRider {
        filter: SelectionRequirement,
        rider: GraveyardPlayRider,
        #[serde(default)]
        land_filter: Option<SelectionRequirement>,
    },
    /// CR 401.5: the controller plays with the top card of their library
    /// revealed (surfaced to every seat via `PlayerView.library_top`).
    TopOfLibraryRevealed,
    /// "You may look at the top card of your library any time" (Sphinx of Jwar
    /// Isle) — the private sibling of [`TopOfLibraryRevealed`]: only the
    /// controller's own view carries `library_top`.
    MayLookAtOwnLibraryTop,
    /// CR 708.5 — "you may look at face-down creatures you don't control any
    /// time" (Lens of Clarity, Keeper of the Lens). Read by the client view.
    MayLookAtTheirFaceDownCreatures,
    /// "When the chosen player loses the game, you win the game" (Shinryu,
    /// Transcendent Rival) — the player is the source's `chosen_player`; the
    /// SBA pass that eliminates them pushes the trigger (CR 603.2, 104.2a).
    YouWinWhenChosenPlayerLoses,
    /// "Creatures you control of the chosen type get +P/+T", keyed to the
    /// source's `chosen_creature_type` (set by `Effect::NameCreatureType`) and
    /// resolved live in `gather_continuous_effects`; nothing while no type is
    /// chosen. `exclude_source` for "other creatures" (Adaptive Automaton).
    /// `opponents` applies the (usually negative) modifier to opponents'
    /// creatures instead (Plague Engineer). `per_counter: Some(kind)`
    /// multiplies by the source's `kind` counters (Door of Destinies).
    AnthemForChosenType {
        power: i32,
        toughness: i32,
        #[serde(default)]
        exclude_source: bool,
        #[serde(default)]
        opponents: bool,
        /// Applies to EVERY player's creatures of the chosen type, ignoring
        /// `opponents` (Engineered Plague's "all creatures of the chosen
        /// type get -1/-1").
        #[serde(default)]
        all_players: bool,
        #[serde(default)]
        per_counter: Option<crate::card::CounterType>,
    },
    /// "Creatures you control of the chosen color get +P/+T" — the color
    /// sibling of `AnthemForChosenType`, keyed to `CardInstance.chosen_color`
    /// (stamped by `Effect::ChooseColorForSelf`). Heraldic Banner. Resolved
    /// live in `gather_continuous_effects`; no effect while no color is chosen.
    AnthemForChosenColor { power: i32, toughness: i32 },
    /// "[filter] you control get +P/+T [and have keywords]" — a printed-filter
    /// anthem (Balthier and Fran: Vehicles), unlike `AnthemForChosenType`.
    /// Resolved live in `gather_continuous_effects` as a layer-7 pump plus a
    /// layer-6 grant per `keywords` entry, over
    /// `AffectedPermanents::CardMatch`. `opponents` targets opponents'
    /// permanents instead.
    AnthemForFilter {
        filter: SelectionRequirement,
        #[serde(default)]
        power: i32,
        #[serde(default)]
        toughness: i32,
        #[serde(default)]
        keywords: Vec<Keyword>,
        #[serde(default)]
        opponents: bool,
        /// "[filter] get +P/+T" with no controller scoping at all — every
        /// seat's matching permanents are pumped (Konda's Banner). Overrides
        /// `opponents`. Defaults false for snapshot back-compat.
        #[serde(default)]
        all_players: bool,
        /// "During your turn, [filter] you control have …" — the anthem only
        /// applies while its controller is the active player (Yuna, Hope of
        /// Spira). Defaults false (always on) for snapshot back-compat.
        #[serde(default)]
        only_your_turn: bool,
        /// "[filter] get +P/+T *for each [kind] counter on this*"
        /// (Chitterspitter's acorn-scaled Squirrel anthem). Multiplies
        /// `power`/`toughness` by the source's live counter count.
        #[serde(default)]
        scale_by_counters_on_self: Option<crate::card::CounterType>,
    },
    /// CR 702.44 — "each other Samurai you control gets +1/+1 for each point of
    /// bushido it has" (Takeno, Samurai General). Each matching creature is
    /// pumped by its own bushido rating, so the modifier varies per permanent.
    PumpPerBushido { filter: SelectionRequirement },
    /// Condition-gated sibling of `AnthemForFilter`: "as long as [condition],
    /// [filter] you control get +P/+T and have [keywords]" (Sword of the
    /// Paruns' tapped/untapped halves). The predicate is evaluated against the
    /// source each layer pass; when it fails the anthem contributes nothing.
    AnthemForFilterIf {
        filter: SelectionRequirement,
        #[serde(default)]
        power: i32,
        #[serde(default)]
        toughness: i32,
        #[serde(default)]
        keywords: Vec<Keyword>,
        condition: Predicate,
        /// "[filter] get +P/+T" with no controller scoping — every seat's
        /// matching permanents are pumped (Common Cause). Mirrors
        /// `AnthemForFilter::all_players`.
        #[serde(default)]
        all_players: bool,
    },
    /// CR 905.2b — the source has every keyword its controller noted while
    /// drafting cards with the source's name (Animus of Predation). No
    /// keywords outside a drafted game.
    SelfHasDraftNotedKeywords,
    /// "As long as [condition], this is an artifact creature" — the type-line
    /// analogue of `SelfHasKeywordWhilePredicate`. Emits a layer-4 `AddCardType(Creature)`
    /// self-effect while the predicate holds (Midnight Mangler — a Vehicle that
    /// is a creature during turns other than its controller's; the printed P/T
    /// already carry the stats). Read via live game state.
    SelfIsCreatureIf {
        condition: Predicate,
        /// "He's a 3/4 Ninja creature" with no "that's still a planeswalker"
        /// (Kaito, Bane of Nightmares' ruling): he stops being one.
        #[serde(default)]
        sheds_planeswalker: bool,
        /// Creature types the animated body gains (Kaito's Ninja). Empty keeps
        /// the printed subtypes (Midnight Mangler).
        #[serde(default)]
        creature_types: Vec<crate::card::CreatureType>,
    },
    /// "You and creatures you control have protection from the chosen card
    /// type" (Serra's Emissary). The type is the source's
    /// `chosen_card_type`; grants `Keyword::ProtectionFromCardType` to the
    /// controller's creatures at layer 6, and the player-side half is read
    /// directly at the spell/ability targeting and damage gates.
    YouAndCreaturesProtectionFromChosenCardType,
    /// "Planeswalkers' loyalty abilities you activate cost an additional
    /// [+N] to activate" (Carth the Lion). Shifts every loyalty ability's
    /// cost by +N for the controller.
    LoyaltyAbilitiesCostExtra(i32),
    /// The same of [filter] planeswalkers' (Tomik, Devoted to Chaos).
    MatchingLoyaltyAbilitiesCostExtra { filter: SelectionRequirement, amount: i32 },
    /// "If an opponent would be dealt commander damage, they receive triple that amount of commander damage instead": the
    /// tally alone (Triple Threat).
    CommanderDamageToOpponentsTripled,
    /// "Your speed can increase beyond 4" (Gomif, Fast Racer).
    SpeedUncapped,
    /// "Any number of Role enchantments can be attached to this" (Maeve, Wearer of Many Hats): CR 704.5z passes it by.
    KeepsEveryRole,
    /// "If a source you control would deal exactly N damage, it deals M instead" (Mijo, the Bull).
    YourDamageOfExactlyBecomes { exactly: u32, instead: u32 },
    /// CR 614 — "If a modular triggered ability would put one or more +1/+1
    /// counters on a creature you control, that many plus N are put instead"
    /// (Zabaz, the Glimmerwasp).
    ModularBonusCounters(u32),
    /// CR 702.66 — "Spells you cast have delve." Teval, Arbiter of Virtue.
    /// Read at cast time by `controller_grants_spells_delve`: a delve-cards
    /// list is accepted on any spell whose controller has this static, not
    /// just spells printed with `Keyword::Delve`.
    SpellsYouCastHaveDelve,
    /// "Instant and sorcery spells you cast have affinity for [filter]" (CR
    /// 702.40; Witherbloom, the Balancer): {1} less per permanent matching
    /// `permanent_filter`, generic only (CR 601.2f / 118.7a). Applied in
    /// `cost_reduction_for_spell`, additively with the spell's own
    /// `CardDefinition.affinity_filter`, so Witherbloom's self-cast affinity
    /// doesn't double-dip.
    GrantAffinityToISSpells {
        permanent_filter: SelectionRequirement,
    },
    /// "`spell_filter` spells you cast have Affinity for `permanent_filter`"
    /// (CR 702.40) — the general sibling of `GrantAffinityToISSpells` whose
    /// spell scope isn't fixed to instants/sorceries. Tezzeret, Master of the
    /// Bridge grants creature and planeswalker spells affinity for artifacts.
    /// Generic-only via the `ManaCost::reduce_generic` clamp.
    GrantAffinityToSpells {
        spell_filter: SelectionRequirement,
        permanent_filter: SelectionRequirement,
    },
    /// "Instant and sorcery spells you cast have storm." (CR 702.40.)
    /// Read at CAST time in `cast_spell`'s intrinsic-storm branch, so the
    /// copy count is the true storm count — spells cast before this one
    /// this turn — and responses cast after it can't inflate the number
    /// (unlike a resolution-time `Value::StormCount` trigger). Powers
    /// Prismari, the Inspiration.
    GrantStormToISSpells,
    /// CR 702.61 — "each spell you cast has split second if mana from an
    /// artifact was spent to cast it" (Shadow the Hedgehog's Chaos Control).
    /// Read live by `stack_has_split_second` off `cast_artifact_mana`.
    YourSpellsHaveSplitSecondIfArtifactManaSpent,
    /// CR 609.4b — "you may spend mana as though it were mana of any color to
    /// activate abilities of creatures you control" (Agatha's Soul Cauldron).
    /// Read by the activation cost path, which makes the coloured pips generic.
    MaySpendManaAsAnyColorForYourCreatureAbilities,
    /// CR 614.1a — "if a red source you control would deal an amount of
    /// noncombat damage less than [this]'s power to an opponent, that source
    /// deals damage equal to [this]'s power instead" (Ojer Axonil). Applied
    /// last in the noncombat funnel: the damaged player orders replacements,
    /// and after the doublers and bonuses is the order that deals least.
    RaiseRedNoncombatDamageToOpponentsToPower,
    /// CR 702.49 — "each creature card in your hand has ninjutsu [cost]"
    /// (Satoru Umezawa). Read by `GameState::hand_ninjutsu_cost`.
    HandCreaturesHaveNinjutsu(crate::mana::ManaCost),
    /// "Instant and sorcery spells you control have deathtouch" (Pestilent
    /// Spirit, Tainted Strike-style). Read in `deal_damage_to_from`: damage a
    /// controller's resolving instant/sorcery deals to a creature is treated
    /// as deathtouch damage. No continuous-layer effect (spells aren't
    /// permanents).
    YourISSpellsHaveDeathtouch,
    /// "Whenever you cast a creature spell, that creature enters with N
    /// additional counters of `kind` on it." Read at creature-spell resolution
    /// (`stack.rs::resolve_spell`), after printed `enters_with_counters` and
    /// before SBA, for the static controller's own casts. `value` may be
    /// `Const(N)`, `XFromCost` or `ConvergedValue` (Wildgrowth Archaic: colours
    /// spent).
    ExtraEtbCountersForCreatureCasts {
        kind: CounterType,
        value: Value,
    },
    /// "Each other creature you control of the chosen type enters with an
    /// additional counter of `kind` on it" (Metallic Mimic), keyed to the
    /// source's `chosen_creature_type`. Unlike
    /// `ExtraEtbCountersForCreatureCasts` it applies to any entry (casts,
    /// tokens, reanimation) of a different matching object. Read at both
    /// ETB-counter sites (`stack.rs`, `movement.rs`) via
    /// `chosen_type_etb_counter_specs`.
    ChosenTypeEntersWithCounter { kind: CounterType },
    /// "Creatures you control of the chosen type have [keyword]" — a keyword
    /// grant keyed to the source permanent's `chosen_creature_type` (set at ETB
    /// via `Effect::NameCreatureType`). Sibling of `AnthemForChosenType`,
    /// emitting a layer-6 `AddKeyword` over the controller's matching creatures.
    /// Edgar's first strike / trample. `opponents: true` applies to each
    /// opponent's matching creatures instead; `all_players: true` to every
    /// player's ("Creatures of the chosen type have …" — Steely Resolve, Cover
    /// of Darkness).
    GrantKeywordToChosenType {
        keyword: crate::card::Keyword,
        #[serde(default)]
        opponents: bool,
        #[serde(default)]
        all_players: bool,
    },
    /// "Creature spells you cast of the chosen type cost {amount} less" — a
    /// generic-only cost reduction keyed to the source permanent's
    /// `chosen_creature_type` (set at ETB via `Effect::NameCreatureType`).
    /// Applied in `cost_reduction_for_spell_zoned`; Changeling spells qualify.
    /// Herald's Horn ({1}); `any_caster`: every player's (Urza's Incubator,
    /// "Creature spells of the chosen type cost {2} less").
    ChosenTypeSpellCostReduction {
        amount: u32,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        any_caster: bool,
    },
    /// "Each spell you cast costs {1} less to cast for each of the chosen
    /// colors it is" (Seal of the Guildpact) — generic only, keyed to the
    /// source's `chosen_colors` (`Effect::ChooseTwoColorsForSource`).
    ChosenColorsSpellCostReduction,
    /// "You may cast this spell as though it had flash if it targets
    /// [filter]" (Timely Ward — a commander). Read by the cast path's timing
    /// gate against the declared slot-0 target.
    SelfFlashIfTargets { filter: crate::card::SelectionRequirement },
    /// "If an opponent would draw two or more cards, instead you and that
    /// player each draw a card" (Alms Collector, CR 614.1a). Read by
    /// `Effect::Draw` on a batch of two or more.
    OpponentMultiDrawBecomesOneEach,
    /// "As long as this is tapped, no more than `n` creatures can attack you
    /// each combat" (Mirri, Weatherlight Duelist) — Crawlspace's cap, gated on
    /// the source being tapped.
    AttackerCapAgainstControllerWhileTapped { n: usize },
    /// "Each other [creature_type] creature you control enters with an
    /// additional `kind` counter" (Oona's Blackguard). Fixed-type sibling of
    /// `ChosenTypeEntersWithCounter`; Changeling entrants count.
    TypeEntersWithCounter { creature_type: crate::card::CreatureType, kind: CounterType },
    /// "Each other [creature_type] creature you control enters with an
    /// additional `kind` counter for each permanent matching `per` you
    /// control" (Giada, Font of Hope — `per` = "Angel you control", so a new
    /// Angel enters with +1/+1 counters equal to your Angel count). Read at the
    /// same ETB-counter sites as `TypeEntersWithCounter`; the entrant is
    /// excluded from the count.
    TypeEntersWithCountersPerControlled {
        creature_type: crate::card::CreatureType,
        kind: CounterType,
        per: crate::card::SelectionRequirement,
    },
    /// "Each creature you control that's one of `types` enters with `amount`
    /// additional `kind` counters on it" (Arlinn, Voice of the Pack — Wolves
    /// and Werewolves enter with an extra +1/+1). A flat per-entry bonus, read
    /// at the same ETB-counter sites.
    TypedCreaturesEnterWithExtraCounter {
        types: Vec<crate::card::CreatureType>,
        kind: CounterType,
        amount: u32,
    },
    /// "Each other creature you control enters with a number of additional
    /// `kind` counters equal to this creature's power" (Master Biomancer). Read
    /// at the same ETB-counter sites as `TypeEntersWithCounter` via
    /// `chosen_type_etb_counter_specs`; the source's live power (layers applied)
    /// sets the count, so a pumped Biomancer grants more.
    OtherCreaturesEnterWithCountersEqualToSourcePower { kind: CounterType },
    /// "Each other creature you control enters … as a `creature_type` in
    /// addition to its other types" (Master Biomancer's Mutant). Read by
    /// `apply_etb_type_riders` beside `chosen_type_etb_counter_specs`, at the
    /// same three entry sites; the type is an indefinite layer-4 addition.
    OtherCreaturesEnterAsAdditionalType { creature_type: crate::card::CreatureType },
    /// CR 614.12 — "As a [filter] permanent you control enters, [effect]":
    /// `effect` runs on the entrant (`Selector::Target(0)`) inside the
    /// battlefield hop, from `game::as_enters` on every entry path (Displaced
    /// Dinosaurs' 7/7 Dinosaur). Never applies to its own source.
    MatchingEntersWith { filter: SelectionRequirement, effect: Box<crate::effect::Effect> },
    /// Arwen, Weaver of Hope — each other creature you control enters with
    /// that many more `kind` counters as the source's live toughness.
    OtherCreaturesEnterWithCountersEqualToSourceToughness { kind: CounterType },
    /// "Each other creature you control enters with an additional X `kind`
    /// counters on it, where X is the number of `kind` counters on this"
    /// (Bloodspore Thrinax). The counter-count sibling of the power one.
    OtherCreaturesEnterWithCountersEqualToSourceCounters { kind: CounterType },
    /// Kalain, Reclusive Painter — "Other creatures you control enter with an
    /// additional `kind` counter on them for each mana from a Treasure spent
    /// to cast them" (the entrant's own `cast_treasure_mana`).
    OtherCreaturesEnterWithCountersPerTreasureMana { kind: CounterType },
    /// Frenzied Saddlebrute — "All creatures can attack your opponents and
    /// planeswalkers your opponents control as though those creatures had
    /// haste" (CR 302.6 waived per defender; read by
    /// `GameState::attack_as_though_haste`).
    CreaturesAttackYourOpponentsAsThoughHaste,
    /// Averna, the Chaos Bloom — "As you cascade, you may put a land card from
    /// among the exiled cards onto the battlefield tapped" (after the last
    /// card is exiled, before the cast decision). Read by `Effect::Cascade`.
    CascadeMayPutExiledLandTapped,
    /// "Each [filter] you control enters with a `keyword` counter on it"
    /// (Tayam's vigilance, Veiled Ascension's flying on face-down creatures):
    /// placed as it enters (CR 122.6), by `apply_etb_keyword_counters` at the
    /// three entry sites, not by a trigger after it.
    MatchingEntersWithKeywordCounter { filter: SelectionRequirement, keyword: crate::card::Keyword },
    /// "This enters with a `keyword` counter on it [if you cast it from your
    /// hand]" (Leatherhead, Swamp Stalker; Myojin of Cryptic Dreams): read off
    /// the entering card itself by `apply_etb_keyword_counters` — a CR 614.1c
    /// replacement, so the counter is there before any ETB trigger.
    SelfEntersWithKeywordCounter { keyword: crate::card::Keyword, #[serde(default)] if_cast_from_hand: bool },
    /// "Each permanent you control matching `filter` enters with `amount`
    /// additional `kind` counters on it" (Muzzio's Preparations — the filter
    /// carries `NamedBySource`, resolved against the source's chosen name).
    MatchingEntersWithExtraCounters {
        filter: SelectionRequirement,
        kind: CounterType,
        amount: u32,
    },
    /// `MatchingEntersWithExtraCounters` with a live count: "nontoken
    /// creatures you control enter with an additional +1/+1 counter on them
    /// for each creature that died under your control this turn" (Gorma, the
    /// Gullet). `value` is evaluated for the source as each permanent enters,
    /// whatever put it there.
    MatchingEntersWithCountersPer {
        filter: SelectionRequirement,
        kind: CounterType,
        value: Value,
    },
    /// "Each planeswalker you control enters with an additional `amount`
    /// loyalty counters on it" (Oath of Gideon). Read alongside the
    /// creature-scoped enters-with statics in `chosen_type_etb_counter_specs`.
    PlaneswalkersEnterWithExtraLoyalty { amount: u32 },
    /// CR 502.3 — "Untap this permanent during each other player's untap
    /// step" (Endbringer). The self-scoped sibling of
    /// `UntapYoursEachUntapStepFiltered`: only the source untaps, and only on
    /// an untap step that isn't its controller's.
    UntapSelfEachOtherUntapStep,
    /// Strict Proctor — "Whenever a permanent entering causes a triggered
    /// ability to trigger, counter that ability unless its controller pays
    /// {amount}." Read at ETB-trigger dispatch (`fire_self_etb_triggers` and
    /// `dispatch_triggers_for_events`): for each ETB trigger pushed, its
    /// controller is asked whether to pay `amount` generic from their pool;
    /// declining or being unable counters the ability (CR 701.5a). The
    /// AutoDecider pays when enough mana is floated. One tax per Proctor.
    EtbTriggerTax {
        amount: u32,
    },
    /// CR 502.3 — "Permanents matching `applies_to` don't untap during their
    /// controllers' untap steps" (Stasis, Winter Orb). `do_untap` skips any
    /// permanent an active `PreventUntap` selector matches. The selector is
    /// evaluated against the candidate, not the source, so both targeted
    /// ("nonbasic lands don't untap") and global ("creatures don't untap")
    /// forms compose.
    PreventUntap {
        applies_to: Selector,
    },
    /// CR 502.4 — like [`StaticEffect::PreventUntap`], but it reaches every
    /// seat's untap step rather than only the static's controller's, and can
    /// be gated on `condition` (evaluated from the source). Intruder Alarm
    /// ("creatures don't untap"), Walking Dream ("doesn't untap if an
    /// opponent controls two or more creatures"), and an Aura's
    /// `AttachedTo(This)` (Fall from Favor).
    PreventUntapGlobal {
        applies_to: Selector,
        #[serde(default)]
        condition: Option<crate::effect::Predicate>,
    },
    /// CR 701.38 — "While voting, you get `0` additional votes" (Brago's
    /// Representative). Read by the `Effect::Vote` ballot loop, which gives the
    /// source's controller that many extra picks.
    AdditionalVotes(u32),
    /// Trinisphere: while the source is untapped, every spell that would
    /// cost less than `amount` mana to cast costs that much instead
    /// (generic is added to bring the total up). Applies to all players.
    /// Read by the cast paths in `game/actions.rs` after cost reductions.
    SpellCostFloor {
        amount: u32,
    },
    /// Omniscience: the controller may cast spells from their hand without
    /// paying their mana costs. Consulted by
    /// `GameState::player_casts_hand_spells_free`, which lets
    /// `CastFromZoneWithoutPaying` resolve a hand spell free of charge.
    CastHandSpellsFree,
    /// "While you're searching your library, you may cast this card from your
    /// library" (Panglacial Wurm): a marker read off the card in the library by
    /// the generic search (`offer_casts_while_searching`), never a layer effect.
    CastFromLibraryWhileSearching,
    /// Like `CastHandSpellsFree` but restricted to hand spells matching
    /// `filter` — "You may cast Dragon spells without paying their mana costs"
    /// (Dracogenesis). Consulted by `player_casts_hand_spells_free`.
    CastFilteredSpellsFree { filter: crate::card::SelectionRequirement },
    /// CR 701.59 — "You may collect evidence N rather than pay the mana cost
    /// for spells you cast" (Conspiracy Unraveler). Read by
    /// `cast_from_zone_without_paying`, which bills the evidence instead of
    /// the mana; scoped to the caster's own hand.
    CastHandSpellsForCollectEvidence { amount: u32 },
    /// Aluren (CR 601 alt-timing) — "Any player may cast creature spells
    /// with mana value `max_mv` or less without paying their mana cost and
    /// as though they had flash." Read by
    /// `GameState::player_casts_cheap_creature_free` from the free-cast
    /// action; grants instant-speed timing for the qualifying creature.
    AnyoneCastsCheapCreaturesFree { max_mv: u32 },
    /// "Attacking creatures you control have <keyword>" (Blade Historian).
    /// Resolved in `compute_battlefield`, which has the live
    /// `GameState.attacking` list, into a layer-6 grant on the controller's
    /// attackers; `affects()` can't see combat state, so this can't go through
    /// `selector_to_affected`.
    GrantKeywordToAttackers { keyword: Keyword },
    /// "[Permanents matching `applies_to`] have '<ability>'" (Cryptolith Rite:
    /// "Creatures you control have '{T}: Add one mana of any color'").
    /// `applies_to` is an `EachPermanent(filter)` evaluated from the static's
    /// controller, so "you control" scopes correctly. `activate_ability`
    /// surfaces it as a virtual ability at an index past the printed ones, so
    /// the normal cost and mana path works unchanged.
    GrantActivatedAbility {
        applies_to: Selector,
        ability: ActivatedAbility,
        /// Optional gate on the granting source's controller (Hellbent —
        /// "has '{B}: Regenerate this creature'" only while hand-empty).
        /// Evaluated from the source's controller; `None` = always granted.
        #[serde(default)]
        condition: Option<crate::effect::Predicate>,
    },
    /// "This permanent has all activated abilities of all cards exiled with
    /// it" (Myr Welder). A self-static: `granted_abilities_for` folds in every
    /// activated ability printed on a card stamped `exiled_with = this`.
    HasActivatedAbilitiesOfExiledWithSelf,
    /// "This creature has all activated abilities of the chosen permanent
    /// except for loyalty abilities" (Scheming Fence): the printed activated
    /// abilities of the permanent stamped on `chosen_permanent`, read live.
    HasActivatedAbilitiesOfChosenPermanent,
    /// "Activated abilities of the chosen permanent can't be activated"
    /// (Scheming Fence) — mana abilities too. Gathered into `GrantScan` (so a
    /// locked permanent drops out of the mana-source table) and checked at
    /// activation.
    ChosenPermanentAbilitiesCantBeActivated,
    /// `HasActivatedAbilitiesOfExiledWithSelf`, each borrowed ability only
    /// once each turn (CR 602.5b — Locus of Enlightenment, the cards used to
    /// craft it).
    HasActivatedAbilitiesOfExiledWithSelfOnceEachTurn,
    /// "This permanent has all activated abilities of all cards you own in
    /// exile with [counter] counters on them" (Mairsil, the Pretender's cage
    /// counters). A self-static like `HasActivatedAbilitiesOfExiledWithSelf`,
    /// but keyed on the counter and the owner rather than a link to this
    /// object, so a commander that re-enters keeps its earlier cages.
    HasActivatedAbilitiesOfOwnedExiledWithCounter { counter: crate::card::CounterType },
    /// "[This] has all activated abilities of all cards in exile with
    /// `counter` counters on them" — whoever owns them (Rex, Cyber-Hound's
    /// brain counters).
    HasActivatedAbilitiesOfExiledWithCounter { counter: crate::card::CounterType },
    /// CR 605.1b — triggered mana ability: "Whenever [a matching land] is
    /// tapped for mana, its controller adds [extra]." Doesn't use the stack;
    /// resolved immediately at the mana-ability fast path. `enchanted_only`
    /// restricts to the land this source enchants (Wild Growth);
    /// `filter` matches the tapped land (Vernal Bloom's Forests).
    ExtraManaOnLandTap {
        #[serde(default)]
        enchanted_only: bool,
        filter: SelectionRequirement,
        extra: ExtraManaKind,
        /// Only fires while the source's controller is the monarch (Regal
        /// Behemoth). Defaults to false via `#[serde(default)]`.
        #[serde(default)]
        while_monarch: bool,
    },
    /// "Each [filter] card in each player's hand has typecycling [cost]"
    /// (Homing Sliver's slivercycling grant). Consulted by `landcycle_card`
    /// and the hand-affordance view for cards whose printed keywords lack
    /// cycling; `search` is the fetch filter (CR 702.29e).
    GrantTypecyclingToHandCards {
        filter: SelectionRequirement,
        cost: crate::mana::ManaCost,
        search: SelectionRequirement,
    },
    /// CR 702.29 — "Each [filter] card in your hand has cycling [cost]"
    /// (Rhet-Tomb Mystic). Consulted by `cycle_card` and the hand view for a
    /// card with no printed cycling; only its controller's hand is granted.
    GrantCyclingToYourHandCards { filter: SelectionRequirement, cost: crate::mana::ManaCost },
    /// A plane whose other statics speak of every player's things ("instant
    /// and sorcery cards in graveyards have flashback" — Otaria): each seat has
    /// them. Read by `GameState::seat_static_sources`.
    EachPlayerHasThese,
    /// Naktamun: each creature card in your graveyard has embalm at its mana cost.
    GraveyardCreaturesHaveEmbalm,
    /// The Caldaia: creature spells you cast from your hand have blitz `cost`.
    CreatureSpellsFromHandHaveBlitz { cost: crate::mana::ManaCost },
    /// The Matrix of Time: during your turn, you may play cards exiled with
    /// this (`GameState::sync_planar_controller` renews the permission).
    PlayExiledWithThisOnYourTurn,
    /// Grixis: [`GraveyardCardsHaveUnearth`](Self::GraveyardCardsHaveUnearth) at the card's own mana cost.
    GraveyardCardsHaveUnearthAtManaCost { filter: SelectionRequirement },
    /// Edge of Malacol: "if a creature you control would untap during your
    /// untap step, put `n` +1/+1 counters on it instead."
    CountersInsteadOfUntapping { n: u32 },
    /// The Western Cloud: prevent all damage that would be dealt to `filter` you control.
    PreventAllDamageToYours { filter: SelectionRequirement },
    /// Kessig: prevent all combat damage that would be dealt by `filter`.
    PreventAllCombatDamageByMatching { filter: SelectionRequirement },
    /// Skybreen: spells that share a card type with the top card of a library can't be cast.
    NoSpellSharingATypeWithALibraryTop,
    /// Windriddle Palaces: you may play lands and cast spells from the top of any player's library.
    PlayFromAnyLibraryTop,
    /// Prahv: "if you attacked with creatures this turn, you can't cast spells."
    ControllerCantCastAfterAttacking,
    /// The Doctor's Tomb: a creature that would die is exiled and its controller loses `n` life.
    DyingCreaturesExiledTheirControllersLose { n: i32 },
    /// Two Streams Facility: who last chose green anchor (the source's
    /// `modes_chosen`, 0) may play an additional land; who chose red waterfall
    /// (1) has creatures with +2/+0 and haste.
    AnchorOrWaterfall,
    /// Ichor Elixir — "If you would roll one or more planar dice, instead roll
    /// that many planar dice plus one and ignore one." Read by
    /// `GameState::planar_die_face`.
    ExtraPlanarDie,
    /// Susan Foreman — "If you would planeswalk, instead look at the top two
    /// cards of your planar deck, put one on the bottom of your planar deck
    /// and the other on top, then planeswalk." Read by
    /// `GameState::planeswalk`.
    PlaneswalkSeesTopTwo,
    /// "All [filter] permanents have '[triggered ability]'" (CR 613 layer 6
    /// grant — Kataki, War's Wage's "All artifacts have 'At the beginning of
    /// your upkeep, sacrifice this artifact unless you pay {1}'"). The
    /// ability fires as though printed on each matching permanent, so
    /// `YourControl`/`SelfSource` scopes read that permanent's controller.
    GrantTriggeredAbility {
        filter: SelectionRequirement,
        ability: Box<TriggeredAbility>,
    },
    /// "[filter] have '[static ability]'" (CR 613 layer 6 — a Background's
    /// "Commander creatures you own have …"): the static is written into each
    /// matching permanent's definition as an effect (`bake_grant`: not
    /// copiable, gone when it leaves), so it reads that permanent's
    /// controller as "you". Kept in step by `GameState::sync_granted_statics`
    /// at each state-based-action check.
    GrantStaticAbility {
        filter: SelectionRequirement,
        ability: Box<StaticAbility>,
    },
    /// "You control enchanted [permanent]" (Control Magic; CR 613.1b): the
    /// Aura's controller controls its host while it is attached, synced at
    /// each state-based-action check (`game/enchanted_control.rs`).
    ControlEnchanted,
    /// CR 118.9 — "You may pay {X} rather than pay the mana cost for [filter]
    /// spells you cast, where X is that spell's mana value" (Kentaro, the
    /// Smiling Cat). Read by `effective_alternative_cost`.
    GenericAlternativeCostForFilter { filter: SelectionRequirement },
    /// CR 118.9 — "You may pay [cost] rather than pay the mana cost for
    /// [filter] spells you cast" (Runeforge Champion).
    AlternativeCostForFilter { filter: SelectionRequirement, cost: crate::mana::ManaCost },
    /// "[filter] cards in your hand have warp [cost]" (Tannuk, Steadfast
    /// Second): a hand card the filter admits may be cast for `cost` as a
    /// warp alternative cost (exiled at the next end step, recastable from
    /// exile later). Read by `effective_alternative_cost`.
    GrantWarpToHandCards { filter: SelectionRequirement, cost: crate::mana::ManaCost },
    /// CR 702.173 — "[filter] spells you cast have freerunning [cost]" (Ezio
    /// Auditore da Firenze). Read by `granted_alternative_cost_in`.
    GrantFreerunningToSpells { filter: SelectionRequirement, cost: crate::mana::ManaCost },
    /// CR 702.188 — "[filter] spells you cast have web-slinging [cost]"
    /// (Amazing Spider-Man). Read by `granted_alternative_cost_in`.
    GrantWebSlingingToSpells { filter: SelectionRequirement, cost: crate::mana::ManaCost },
    /// CR 118.9 — "You may pay `energy` {E} rather than pay the mana cost for
    /// [filter] spells you cast" (Nissa, Worldsoul Speaker). Read by
    /// `effective_alternative_cost`. `flash`: "if you cast a spell this way,
    /// you may cast it as though it had flash" (Primal Prayers).
    EnergyAlternativeCostForFilter {
        filter: SelectionRequirement,
        energy: u32,
        #[serde(default)]
        flash: bool,
    },
    /// CR 118.9 — "Once during each of your turns, you may cast a [filter]
    /// spell by paying life equal to its mana value rather than paying its
    /// mana cost" (Demon of Fate's Design). Read by
    /// `effective_alternative_cost`; tracked by
    /// `Player.life_alt_cast_used_this_turn`.
    LifeAlternativeCostOncePerYourTurn { filter: SelectionRequirement },
    /// CR 118.9 — "Once each turn, you may pay {0} rather than pay the mana
    /// cost for a [filter] spell you cast from your hand" (Darksteel
    /// Monolith). Tracked by `Player.zero_alt_cast_used_this_turn`.
    ZeroAlternativeCostOncePerTurn { filter: SelectionRequirement },
    /// "Once each turn, you may pay {0} rather than pay the mana cost for a
    /// spell you cast with mana value X or less, where X is the number of
    /// [kind] counters on this" (As Foretold) — any zone; shares Darksteel
    /// Monolith's once-each-turn tracker.
    ZeroCostOncePerTurnMvAtMostSourceCounters(crate::card::CounterType),
    /// "Once during each of your turns, you may cast a spell from your hand
    /// … without paying its mana cost" (One with the Multiverse): the
    /// Monolith grant, gated to its controller's turn. Shares
    /// `Player.zero_alt_cast_used_this_turn`.
    /// CR 118.9 — "The first spell each player casts during each of their
    /// turns may be cast without paying its mana cost" (Weftwalking). Every
    /// seat's; a spell cast before this entered counts as the first.
    FirstSpellOnOwnTurnFree,
    ZeroAlternativeCostOncePerYourTurn { filter: SelectionRequirement },
    /// CR 118.9 — "Once each turn, you may pay {0} rather than pay the mana
    /// cost for a spell you cast from exile" (Warped Space). Waives the
    /// pay-own-cost rider a `may_play_until` grant stamps on an exiled card;
    /// tracked by `Player.free_exile_cast_used_this_turn`.
    FreeExileCastOncePerTurn,
    /// `FreeExileCastOncePerTurn` limited to spells matching `filter` —
    /// Tlincalli Hunter's "a creature spell you cast from exile". Shares
    /// the same once-per-turn tally, and also waives an adventurer's cast.
    FreeExileCastOncePerTurnMatching(SelectionRequirement),
    /// CR 121.2a / 614 — "The first time you would draw a card each turn,
    /// instead look at the top two cards of your library. Put one of them into
    /// your graveyard and the other back on top of your library. Then draw a
    /// card." (Scion of Halaster's grant to your commander.)
    FirstDrawEachTurnMillsOneOfTwo,
    /// CR 121.2a — "If you would draw a card, look at the top `count` cards of
    /// your library instead. Put one into your hand and the rest on the bottom
    /// in any order" (Tomorrow, Azami's Familiar). `rest_to_graveyard`: "and
    /// the rest into your graveyard" (Underrealm Lich).
    ReplaceDrawWithLookN {
        count: u32,
        #[serde(default)]
        rest_to_graveyard: bool,
    },
    /// CR 121.2a — "If you would draw a card, return a card from your
    /// graveyard to your hand instead. If you can't, you lose the game"
    /// (Forbidden Crypt). Mandatory.
    ReplaceDrawWithGraveyardReturn,
    /// CR 121.2a — "If you would draw a card, instead reveal the top `count`
    /// cards of your library. Put all creature cards revealed this way into
    /// your hand and the rest on the bottom" (Sages of the Anima). Mandatory.
    ReplaceDrawWithRevealedCreatures { count: u32 },
    /// CR 121.2a — "If you would draw a card, reveal the top card of your
    /// library instead. If it's a creature card, put it into your graveyard.
    /// Otherwise, draw a card" (Enduring Renewal). Mandatory.
    ReplaceDrawCreaturesToGraveyard,
    /// CR 121.2a — "If you would draw a card, exile the top `count` cards of
    /// your library instead. You may play those cards this turn" (Eruth,
    /// Tormented Prophet).
    ReplaceDrawWithImpulse { count: u32 },
    /// CR 121.2a — "If you would draw a card, exile the top card of your
    /// library face down instead", the card exiled with the source (Asmodeus
    /// the Archfiend's Binding Contract; `Selector::CardExiledWithSource`
    /// cashes them in). Mandatory; an empty library exiles nothing.
    ReplaceDrawWithExileFaceDownWithSource,
    /// CR 121.2a — "If a player would draw a card, instead they draw a card
    /// and reveal it. If it matches `filter`, that player discards it unless
    /// they pay `life` life" (Breathstealer's Crypt). Global.
    DrawsRevealedTaxed { filter: SelectionRequirement, life: u32 },
    /// CR 121.2a — "If a player would draw a card, they reveal it instead.
    /// Then any other player may pay `life` life. If a player does, put that
    /// card into its owner's graveyard. Otherwise, that player draws a card"
    /// (Zur's Weirding; `game/zurs_weirding.rs`). Global.
    DrawsRevealedOthersMayPayLifeToBin { life: u32 },
    /// Alpine Moon — lands matching the source's chosen name
    /// (`CardInstance.named_card`) that opponents control lose all land
    /// types and abilities. Pair with a `GrantActivatedAbility` over
    /// `NamedBySource` lands for the "{T}: Add one mana of any color" half.
    NamedLandsNeutralized,
    /// Quina, Qu Gourmet — "If one or more tokens would be created under your
    /// control, those tokens plus a [definition] token are created instead."
    /// Applied once per resolution that minted 1+ tokens for the controller
    /// (CR 614.13-style single application).
    TokenCreationAddsToken { definition: crate::card::TokenDefinition },
    /// The artifact-token sibling: "If one or more artifact tokens would be
    /// created under your control, those tokens plus a [definition] token are
    /// created instead" (Stridehangar Automaton's Thopter).
    ArtifactTokenCreationAddsToken { definition: crate::card::TokenDefinition },
    /// The creature-token sibling: "If one or more creature tokens would be
    /// created under your control, those tokens plus a [definition] token
    /// are created instead" (Queen Allenal of Ruadach's Soldier).
    CreatureTokenCreationAddsToken { definition: crate::card::TokenDefinition },
    /// CR 614.1a — "If you would create one or more tokens, you may instead
    /// create that many [one of `options`] tokens" (Jinnie Fay). Applied per
    /// token at mint time by `GameState::token_replacement_for`.
    TokensMayBecome { options: Vec<crate::card::TokenDefinition> },
    /// CR 614.1a — "If one or more creature tokens would be created under
    /// your control, that many [into] tokens are created instead" (Divine
    /// Visitation). Mandatory, applied per creature token at mint time by
    /// `GameState::token_replacement_for`, ahead of any `TokensMayBecome`.
    CreatureTokensBecome { into: crate::card::TokenDefinition },
    /// CR 614.1a — "If one or more artifact tokens would be created under
    /// your control, that many [into] tokens are created instead" (Draconic
    /// Visitor's 5/5 Dragons). The artifact sibling of `CreatureTokensBecome`,
    /// read after it in `token_replacement_for`.
    ArtifactTokensBecome { into: crate::card::TokenDefinition },
    /// CR 614.1a — "If one or more tokens would be created under your control,
    /// that many [into] tokens are created instead" (Holo-Engineer): every
    /// kind of token, read with its two siblings in `token_replacement_for`.
    TokensBecome { into: crate::card::TokenDefinition },
    /// "Stun counters can't be removed from permanents your opponents
    /// control" (Fear of Sleep Paralysis): at the untap step (CR 122.1d) such
    /// a permanent keeps its stun counter and stays tapped.
    OpponentsStunCountersStay,
    /// CR 614.1a — "If you would create a [name] token, create [into]
    /// instead" (Fisher's Talent's Fish → Shark → Octopus). Applied at mint
    /// time by `GameState::named_token_replacement`, which also peels a Class
    /// level gate.
    TokenNamedBecomes { name: String, into: crate::card::TokenDefinition },
    /// CR 614.1a — "If you would create a [name] token, instead create a
    /// [name] token and [also]" (Bilbo, Fellow Conspirator's Food → Food +
    /// Treasure). Applied at the mint funnel; the extra isn't re-replaced
    /// (CR 614.5).
    TokenNamedAlsoMints { name: String, also: crate::card::TokenDefinition },
    /// CR 508.1a — Mystic Barrier: "Each player may attack only the nearest
    /// opponent in the last chosen direction and planeswalkers controlled by
    /// that opponent." The direction is the source's `Effect::
    /// ChooseAttackDirection` pick; read by `GameState::barrier_defender`.
    AttackOnlyNearestOpponentInChosenDirection,
    /// Chatterfang — "If one or more tokens would be created under your
    /// control, those tokens plus that many [definition] tokens are created
    /// instead." Like `TokenCreationAddsToken` but scaled to the number of
    /// tokens the resolution minted for the controller.
    TokenCreationAddsTokenPerToken { definition: crate::card::TokenDefinition },
    /// Academy Manufactor — "If you would create a Clue, Food, or Treasure
    /// token, instead create one of each." Applied at the mint funnel with a
    /// CR 614.5 reentrancy guard (the extra mints aren't re-replaced).
    ClueFoodTreasureMintsOneOfEach,
    /// Necrotic Ooze — "As long as this is on the battlefield, it has all
    /// activated abilities of all creature cards in all graveyards." Surfaced
    /// by `granted_abilities_for` (which walks every graveyard for creature
    /// cards and clones their battlefield-usable activated abilities onto the
    /// source). A self-only grant: only the permanent carrying this static
    /// gains the abilities.
    HasActivatedAbilitiesOfGraveyardCreatures,
    /// "As long as this is on the battlefield, it has all activated abilities
    /// of all artifact cards in your graveyard" (Trazyn the Infinite) — the
    /// own-graveyard, artifact sibling of the Necrotic Ooze grant.
    HasActivatedAbilitiesOfYourGraveyardArtifacts,
    /// "[This] has all activated abilities of all [filter] cards in your
    /// graveyard" (Thranduil, the Elvenking — Elf cards). The filtered
    /// generalization of `HasActivatedAbilitiesOfYourGraveyardArtifacts`;
    /// graveyard-only activations stay behind, as for Necrotic Ooze.
    HasActivatedAbilitiesOfYourGraveyardMatching { filter: crate::card::SelectionRequirement },
    /// Marvin, Murderous Mimic — "has all activated abilities of creatures you
    /// control that don't have the same name as this creature." The
    /// battlefield sibling of `HasActivatedAbilitiesOfGraveyardCreatures`;
    /// also surfaced by `granted_abilities_for`.
    HasActivatedAbilitiesOfOtherNamedControlledCreatures,
    /// Robaran Mercenaries — "has all activated abilities of all legendary
    /// creatures you control"; Marvin's sibling over a supertype.
    HasActivatedAbilitiesOfControlledLegendaryCreatures,
    /// Drana and Linvala — "has all activated abilities of all creatures your
    /// opponents control." The opponents' sibling of
    /// `HasActivatedAbilitiesOfOtherNamedControlledCreatures`; also surfaced
    /// by `granted_abilities_for`. A self-only grant.
    HasActivatedAbilitiesOfOpponentCreatures,
    /// CR 700.5 / Theros gods — "As long as your devotion to [colors] is
    /// less than `threshold`, this isn't a creature." Resolved at
    /// `gather_continuous_effects` time (which can read devotion via the
    /// live `GameState`) into a layer-4 `RemoveCardType(Creature)` self-
    /// effect, but only while the gate is unmet. Heliod, Erebos, Thassa,
    /// Nylea, Purphoros, and the rest of the Nyx pantheon.
    NotCreatureWhileDevotionBelow {
        colors: Vec<crate::mana::Color>,
        threshold: u32,
    },
    /// "This isn't a creature unless [condition]" — the general sibling of
    /// `NotCreatureWhileDevotionBelow` (Arvinox, the Mind Flail: "unless you
    /// control three or more permanents you don't own"). Shares that
    /// variant's stateful gather pass and gate bit: a layer-4
    /// `RemoveCardType(Creature)` self-effect while `condition` (read from the
    /// source's controller) fails.
    NotCreatureUnless { condition: Predicate },
    /// CR 700.5 — "Your devotion to each color and each combination of colors
    /// is increased by one." Altar of the Pantheon. Each permanent the player
    /// controls carrying this static adds 1 to every non-empty devotion query.
    DevotionBonus,
    /// CR 615 — "If a creature would deal combat damage to this creature,
    /// prevent that damage and put a +1/+1 counter on this creature."
    /// Ironscale Hydra. A self-only combat-damage replacement consulted at the
    /// creature-vs-creature damage sites.
    PreventCombatDamageToSelfAndGrow,
    /// CR 615 — "If combat damage would be dealt to this creature, prevent
    /// that damage and exile that many cards from the top of your library"
    /// (Gloom Surgeon).
    PreventCombatDamageToSelfExilingLibrary,
    /// CR 615 — "If this creature would deal combat damage to a creature,
    /// prevent that damage and that creature's owner shuffles it into their
    /// library" (Weeping Angel). Read at the creature-vs-creature combat
    /// damage sites; the shuffles follow the damage step's assignments.
    CombatDamageToCreatureShufflesIt,
    /// CR 614 — "If damage would be dealt to this creature, put that many
    /// +1/+1 counters on it instead." Phytohydra; `how` carries the
    /// prevention-worded variants. Consulted at both the combat and
    /// noncombat self-damage sites.
    ReplaceDamageToSelfWithCounters {
        /// Which counter the damage becomes — `PlusOnePlusOne` for Phytohydra,
        /// `MinusOneMinusOne` for Phyrexian Hydra.
        #[serde(default = "plus_one_plus_one")]
        kind: CounterType,
        #[serde(default)]
        how: DamageToCounters,
    },
    /// CR 614 — "If damage would be dealt to this creature, sacrifice that
    /// many permanents instead" (Dralnu, Lich Lord). A replacement, not a
    /// prevention, so it applies even when damage can't be prevented. Read
    /// by `trade_counters_for_damage`, the combat and noncombat funnel.
    ReplaceDamageToSelfWithSacrifices,
    /// "If equipped creature would be dealt damage, prevent that damage and put
    /// that many `kind` counters on it" (Panther Habit): the
    /// `ReplaceDamageToSelfWithCounters` of the permanent this is attached to,
    /// read at the same two damage sites.
    ReplaceDamageToAttachedWithCounters { kind: CounterType, how: DamageToCounters },
    /// Vigor — "If damage would be dealt to another creature you control,
    /// prevent that damage. Put a +1/+1 counter on that creature for each 1
    /// damage prevented this way": the `ReplaceDamageToSelfWithCounters` of
    /// every other creature the source's controller controls, read at the
    /// same two damage sites.
    ReplaceDamageToOtherCreaturesYouControlWithCounters { kind: CounterType, how: DamageToCounters },
    /// CR 614 — "If damage would be dealt to you, put that many `kind`
    /// counters on this permanent instead" (Delaying Shield). With `one`,
    /// each damage event puts a single counter instead of that many (Nine
    /// Lives' "prevent that damage and put an incarnation counter") — a
    /// prevention (CR 615), so damage that can't be prevented is dealt.
    ReplaceDamageToYouWithCountersOnSource {
        kind: CounterType,
        #[serde(default)]
        one: bool,
    },
    /// CR 614 — "If damage would be dealt to you, exile that many cards from
    /// your graveyard instead. If you can't, you lose the game" (Nefarious
    /// Lich).
    ReplaceDamageToYouWithGraveyardExile,
    /// CR 615 — "If damage would be dealt to you, prevent that damage and
    /// mill twice that many cards" (Angel of Suffering). A prevention, so
    /// "damage can't be prevented" switches it off.
    PreventDamageToYouMillTwice,
    /// CR 615 — "If damage would be dealt to you, prevent that damage. Exile
    /// a card from your graveyard for each 1 damage prevented this way"
    /// (Immortal Coil). Exiles what there is; the loss is the card's state
    /// trigger, not this.
    PreventDamageToYouExileFromGraveyard,
    /// CR 614 — "If you would gain life, draw that many cards instead"
    /// (Nefarious Lich).
    LifeGainBecomesDraw,
    /// CR 615 — "If damage would be dealt to this creature, prevent that
    /// damage, remove that many `counter` counters from it, and create that
    /// many `token` tokens." Sekki, Seasons' Guide. Consulted at both the
    /// combat and noncombat self-damage sites; the removal is capped at the
    /// counters actually present.
    PreventDamageToSelfTradingCounters {
        counter: crate::card::CounterType,
        token: std::sync::Arc<crate::card::TokenDefinition>,
    },
    /// CR 615 — "If damage would be dealt to this creature while it has a
    /// `counter` counter on it, prevent that damage, remove that many
    /// `counter` counters from it, then give each player a rad counter for
    /// each counter removed this way" (Bloatfly Swarm). Read by the same
    /// funnel as `PreventDamageToSelfTradingCounters`.
    PreventDamageToSelfWhileCountersForRad { counter: crate::card::CounterType },
    /// CR 615 / CR 800.4 — "If damage would be dealt to this creature,
    /// prevent that damage and an opponent of your choice gains control of
    /// it" (Khârn the Betrayer). Read by the same funnel as
    /// `PreventDamageToSelfTradingCounters`; the new controller is the next
    /// living opponent in turn order.
    PreventDamageToSelfOpponentGainsControl,
    /// CR 615 — "If a source would deal damage to this creature, prevent
    /// that damage. The source's controller draws cards equal to the damage
    /// prevented this way" (Swans of Bryn Argoll).
    PreventDamageToSelfSourceControllerDraws,
    /// CR 508.1d — "Each opponent must attack with at least one creature
    /// each combat if able" (Seeker of Slaanesh). An empty declaration by an
    /// opponent of this permanent's controller is rejected while one of their
    /// creatures is able to attack (`declare_attackers_banded`); the bot's
    /// forced-attacker repair adds one.
    OpponentsMustAttackWithAtLeastOne,
    /// CR 508.1d — "Each opponent must attack you or a planeswalker you
    /// control with at least one creature each combat if able" (Trove of
    /// Temptation): the aimed sibling of `OpponentsMustAttackWithAtLeastOne`.
    /// A declaration that leaves this controller unattacked is rejected while
    /// an able creature is idle or aimed at a seat no such static names.
    OpponentsMustAttackYouWithAtLeastOne,
    /// CR 508.1d — on an Aura: "All creatures attack enchanted creature's
    /// controller each combat if able" (Public Enemy). Read by
    /// `GameState::public_enemies`.
    AllCreaturesAttackEnchantedController,
    /// "Lands you control and land cards in your library are basic" (Rootpath
    /// Purifier). Read by the `IsBasicLand` / `IsNonbasicLand` walkers through
    /// `GameState::rootpath_basic`.
    LandsAndLibraryLandsAreBasic,
    /// CR 508.1 — "Planeswalkers you control have 'No more than `n`
    /// creatures can attack this planeswalker each combat'" (Tomik, Orzhov
    /// Lawmage): the per-planeswalker sibling of `AttackerCapAgainstController`.
    YourPlaneswalkersAttackerCap { n: usize },
    /// "No more than `n` creatures can attack this planeswalker each combat"
    /// on the planeswalker itself (The Eternal Wanderer).
    SelfAttackerCap { n: usize },
    /// CR 506.2 — "As long as this creature is attacking, defending player
    /// can't cast spells" (Wardscale Dragon): the attacked seat (or the
    /// controller of the attacked planeswalker/battle) is cast-locked.
    DefendingPlayerCantCastWhileAttacking,
    /// "Players can't cast spells from graveyards or activate abilities of
    /// cards in graveyards" (Ashes of the Abhorrent) — the cast-and-activate
    /// half of a graveyard lock, without Grafdigger's Cage's entry ban.
    GraveyardCastAndActivationLock,
    /// CR 614 — "If you would draw a card while your library has no cards in
    /// it, instead put `amount` [kind] counters on this" (Ormos, Archive
    /// Keeper). Read by the draw funnel beside Out of the Tombs.
    CountersInsteadOfDrawFromEmpty { kind: crate::card::CounterType, amount: u32 },
    /// CR 701.55 — "If an opponent would face a villainous choice, they face
    /// that choice an additional time" (The Valeyard). Read where a
    /// villainous choice is posed; each such permanent adds one more.
    OpponentsFaceVillainousChoicesTwice,
    /// CR 702.153 — "The first nonlegendary artifact spell you cast each turn
    /// has casualty N" (Ashad, the Lone Cyberman). Read in `casualty_for`.
    FirstNonlegendaryArtifactSpellHasCasualty(u32),
    /// CR 614 — "If this creature would deal combat damage to a player,
    /// instead put that many +1/+1 counters on it and that player mills that
    /// many cards." Szadek, Lord of Secrets. A dealer-side combat-damage
    /// replacement consulted in the attack-a-player branch.
    CombatDamageToPlayerBecomesCountersAndMill,
    /// CR 614 — "If a [filter] you control would deal combat damage to a
    /// player, instead that player mills that many cards" (Undead Alchemist).
    /// Read at the combat damage site; the damage is never dealt.
    CombatDamageToPlayersBecomesMill { filter: SelectionRequirement },
    /// CR 615 — "Prevent all damage that would be dealt to attacking
    /// creatures you control." Iroas, God of Victory. Consulted at both the
    /// combat strike-back and the shared non-combat damage funnel.
    PreventDamageToYourAttackers,
    /// CR 615 — "Prevent all damage that would be dealt to you." Glacial Chasm.
    /// Consulted at the player-directed branch of the shared damage funnel
    /// (combat and noncombat alike), unless prevention is shut off this turn.
    PreventAllDamageToController,
    /// CR 614.1b — "If damage would be dealt to a player, that player exiles
    /// that many cards from the top of their library instead" (Crumbling
    /// Sanctuary). Symmetric; applied at the player branch of the damage
    /// funnel, after prevention shields.
    PlayerDamageBecomesExileFromLibrary,
    /// CR 614.1a — "If you would pay life while your library has at least
    /// that many cards in it, exile that many cards from the top of your
    /// library instead." Ashiok, Wicked Manipulator. Applied at the life-
    /// *payment* funnel (`replace_life_payment`), never at life loss; the
    /// CR 119.4 affordability gate (life ≥ amount) is unchanged.
    PayLifeExilesLibraryTopInstead,
    /// The Mindskinner — "If a source you control would deal damage to an
    /// opponent, prevent that damage and each opponent mills that many
    /// cards." Read at the damage-to-player chokepoint.
    YourDamageToOpponentsBecomesMill,
    /// CR 615 — "Prevent all noncombat damage that would be dealt to creatures
    /// you control." Mark of Asylum. Consulted at the shared (noncombat) damage
    /// funnel for creature targets; combat damage is marked on a separate path
    /// and is unaffected.
    PreventNoncombatDamageToYourCreatures,
    /// CR 615 — "Prevent all noncombat damage that would be dealt to
    /// [filter]", the filter read with the static's controller as "you"
    /// (Drogskol Reinforcements' "Spirits you control"). The filtered sibling
    /// of `PreventNoncombatDamageToYourCreatures`.
    PreventNoncombatDamageToMatching { filter: crate::card::SelectionRequirement },
    /// CR 615 — "Prevent all noncombat damage that would be dealt to you and
    /// [other] permanents you control." Broader than
    /// `PreventNoncombatDamageToYourCreatures`: it also shields the controller
    /// (player) and their noncreature permanents. The Wanderer. Consulted at
    /// the noncombat funnel for both player and permanent targets.
    PreventNoncombatDamageToYouAndYourPermanents,
    /// CR 615 — "Prevent all noncombat damage that would be dealt to you"
    /// (Blessed Sanctuary's player half; its creature half is
    /// `PreventNoncombatDamageToYourCreatures`). The player-only sibling of
    /// `PreventNoncombatDamageToYouAndYourPermanents`, read at the same check.
    PreventNoncombatDamageToYou,
    /// CR 615 — "If noncombat damage would be dealt to you, prevent that
    /// damage. You gain life equal to the damage prevented this way" (Purity).
    /// Read at the noncombat funnel beside `PreventNoncombatDamageToYou`.
    PreventNoncombatDamageToYouGainLife,
    /// CR 615 — "Prevent all damage that would be dealt to creature tokens you
    /// control" (Emmara Tandris). Consulted on both the combat and noncombat
    /// damage paths for token creatures controlled by this static's controller.
    PreventAllDamageToYourCreatureTokens,
    /// CR 615 — "Prevent all damage that would be dealt to creatures you
    /// control" (Rune-Tail's Essence). The unconditional, all-creatures
    /// sibling of `PreventAllDamageToYourCreatureTokens`; consulted on both
    /// the combat and noncombat damage paths.
    PreventAllDamageToYourCreatures,
    /// CR 615 — "Prevent all damage that would be dealt to creatures" (Bubble
    /// Matrix). The table-wide sibling of `PreventAllDamageToYourCreatures`.
    PreventAllDamageToCreatures,
    /// CR 615 — "Prevent all combat damage that would be dealt to and dealt by
    /// creatures you control" (Statecraft). The controller-scoped,
    /// both-directions sibling of `PreventAllDamageToAndFromEnchanted`;
    /// consulted at both combat-damage funnels.
    PreventAllCombatDamageToAndFromYourCreatures,
    /// CR 615 — "Prevent all damage that the source would deal to creatures of
    /// the given color" (Indentured Oaf — prevents its own damage to red
    /// creatures). Keyed on the damage source having this static.
    PreventThisDamageToColor(crate::mana::Color),
    /// The same for any permanent matching `filter` (Goblin Furrier's snow
    /// creatures).
    PreventThisDamageToMatching { filter: SelectionRequirement },
    /// CR 615 — "Prevent all damage that would be dealt to creatures you
    /// control by sources you control." Light of Sanction. Consulted at both
    /// the combat strike-back and the shared non-combat damage funnel; the
    /// source and target must share a controller who has this static.
    PreventDamageToYourCreaturesFromYourSources,
    /// CR 615 self-replacement: "If noncombat damage would be dealt to
    /// this creature, prevent that damage. Put a +1/+1 counter on this
    /// creature for each 1 damage prevented this way." Checked in the
    /// noncombat damage funnel (`deal_damage_to_from`), after scaling,
    /// unless prevention is off (CR 615.12). Stormwild Capridor.
    PreventNoncombatDamageToSelfAddCounters,
    /// CR 106.4 override — "If you would lose unspent mana, that mana
    /// becomes colorless instead." Kruphix, God of Horizons. Consulted at
    /// the step/phase pool-empty sites.
    UnspentManaBecomesColorless,
    /// "If you would lose unspent mana, that mana becomes black instead"
    /// (Omnath, Locus of All). Kruphix's twin; read at the same sites.
    UnspentManaBecomesBlack,
    /// "... becomes red instead" (Ozai, the Phoenix King); the same sites.
    UnspentManaBecomesRed,
    /// "A player losing unspent mana causes that player to lose that much
    /// life" (Yurlok of Scorch Thrash). Global; applied as pools empty.
    PlayersLoseLifeForUnspentMana,
    /// "Whenever a player loses one or more unspent mana, each of that player's opponents creates a Treasure token" (Mana Max):
    /// a trigger pushed where the pools empty.
    UnspentManaBecomesOpponentsTreasure,
    /// "If a creature would get + some amount of power or toughness until end of turn, instead it gets - that amount"
    /// (Surprise, Nerd!). Two of them cancel out.
    BoostsThisTurnInverted,
    /// CR 500.4 exception — "Players don't lose unspent mana as steps and
    /// phases end" (Upwelling). Every player's pool survives step/phase ends
    /// with its colors intact (it still empties at end of turn via cleanup's
    /// separate path only if no keeper remains — Upwelling has no such carve-out,
    /// so pools persist across the whole game while it's in play).
    ManaPoolsNeverEmpty,
    /// CR 106.4 exception — "You don't lose unspent [color] mana as steps and
    /// phases end" (Omnath, Locus of Mana keeps green). The controller keeps
    /// that color's mana; all other mana empties normally.
    UnspentColorManaPersists(crate::mana::Color),
    /// "As long as this card is in your graveyard and you control a
    /// [land subtype], creatures you control have [keyword]" — the Judgment
    /// Incarnation cycle (Anger, Wonder, Brawn, Valor, Filth). Zone-special:
    /// gathered from graveyards, not the battlefield.
    GraveyardAnthem { land_type: crate::card::LandType, keyword: Keyword },
    /// "As long as this card is in your graveyard, each [filter] creature you
    /// control enters with an additional `kind` counter on it" (Dearly
    /// Departed, CR 614.1c). Zone-special like `GraveyardAnthem`: read off
    /// the entering creature's controller's graveyard by
    /// `chosen_type_etb_counter_specs`, one counter per copy there.
    GraveyardMatchingEntersWithExtraCounters {
        filter: SelectionRequirement,
        kind: CounterType,
    },
    /// "[Filter] spells you control can't be countered" — Destiny Spinner
    /// (creature and enchantment spells). Read at cast time by
    /// `caster_grants_uncounterable_with_x` off the caster's battlefield.
    SpellsUncounterable { filter: SelectionRequirement },
    /// "Creature spells can't be countered" — a *symmetric* uncounterable
    /// static (any player's copy protects every player's creature spells,
    /// unlike `SpellsUncounterable` which is scoped to the caster's own
    /// permanents). Leyline of Lifeforce.
    CreatureSpellsCantBeCountered,
    /// The filtered sibling of `CreatureSpellsCantBeCountered`: any player's
    /// copy protects every player's matching spells (Root Sliver's "Sliver
    /// spells can't be countered").
    SpellsCantBeCounteredMatching { filter: SelectionRequirement },
    /// "Spells and abilities can't be countered" (Spider-Punk) — symmetric:
    /// every spell is stamped uncounterable at cast, and an ability on the
    /// stack survives every counter path (`abilities_uncounterable`),
    /// including a ward trigger (CR 702.21a).
    SpellsAndAbilitiesCantBeCountered,
    /// "If a nontoken creature would enter the battlefield and it wasn't cast,
    /// exile it instead" (Containment Priest). A global replacement in
    /// `place_card_in_dest`'s battlefield arm (reanimation, blink, put-onto).
    /// Cast creature spells enter via `resolve_spell` and are unaffected.
    ExileNontokenCreaturesNotCast,
    /// CR 614.1a / 614.12 — "If this creature would enter and it wasn't
    /// cast or no mana was spent to cast it, exile it instead." A self
    /// replacement read off the entering card (Primeval Spawn).
    ExileSelfIfEntersUncastOrFree,
    /// CR 614.1c — "If this would enter, [cost] instead. If you do, put it
    /// onto the battlefield. If you don't, put it into its owner's
    /// graveyard." Read off the entering card by every entry hop
    /// (`game::entry_cost`); `optional` is Mox Diamond's "you may".
    EntersOnlyIfPaid { cost: crate::card::WardCost, optional: bool },
    /// CR 402.2 — "You have no maximum hand size." While the controller has
    /// a permanent carrying this static, their cleanup-step discard is
    /// skipped entirely. Read by `effective_max_hand_size`; Reliquary Tower,
    /// Thought Vessel, Spellbook, Library of Leng-adjacent statics.
    NoMaximumHandSize,
    /// "Enchanted creature has 'You have no maximum hand size'" (Nerd Rage):
    /// [`NoMaximumHandSize`](Self::NoMaximumHandSize) for the host's
    /// controller, not the Aura's.
    HostControllerNoMaximumHandSize,
    /// "Creatures you control can boast twice during each of your turns
    /// rather than once" (Birgi, CR 702.142a): a boast's per-turn cap is 2.
    YourCreaturesBoastTwice,
    /// CR 614 — "The first time you would draw a card each turn except the
    /// first card you draw during each of your draw steps, you draw `count`
    /// cards instead" (Reed Richards, Smartest Man). Read in `draw_one`.
    FirstExtraDrawEachTurnBecomes { count: u32 },
    /// CR 614 — "If an effect causes you to discard a card, discard it, but
    /// you may put it on top of your library instead of into your graveyard"
    /// (Library of Leng). Read by `discard_card`; keeping the card is always
    /// taken, so the "may" is not offered.
    DiscardToLibraryTop,
    /// CR 509.1a — "Tapped creatures you control can block as though they were
    /// untapped." While the controller has a permanent carrying this static, a
    /// tapped creature they control is a legal blocker (Masako the Humorless).
    TappedCreaturesCanBlock,
    /// CR 508.1a — "Creatures you control can attack as though they didn't have
    /// defender." The team-wide sibling of the per-card
    /// `CanAttackIgnoringDefenderWhile`; while the controller has a permanent
    /// carrying this static, all their creatures ignore Defender for attacking
    /// (High Alert, Assault Formation, Belligerent Brontodon).
    YourCreaturesCanAttackAsThoughNoDefender,
    /// "Spells with the chosen name cost {N} more to cast" — reads the
    /// source's `named_card` (stamped at ETB via `Effect::NameCard`).
    /// Disruptor Flute. Folded into `extra_cost_for_spell`.
    NamedSpellTax { amount: u32 },
    /// "Spells your opponents cast with the chosen name cost {N} more"
    /// (Anointed Peacekeeper): `NamedSpellTax` its controller's side skips.
    OpponentsNamedSpellTax { amount: u32 },
    /// "Spells with the chosen name enchanted player casts cost {N} more"
    /// (Curse of Silence): `NamedSpellTax` paid only by the player the
    /// source Aura enchants.
    EnchantedPlayerNamedSpellTax { amount: u32 },
    /// Meddling Mage — spells with the source's `named_card` can't be cast.
    NamedSpellCantBeCast,
    /// Null Chamber — spells with either of the source's chosen names can't be cast and lands with
    /// them can't be played.
    ChosenNamesCantBePlayed,
    /// Ghostly Flame — black and/or red permanents and spells are colorless sources of damage.
    BlackAndRedDamageIsColorless,
    /// Ashiok's Erasure — the controller's *opponents* can't cast spells with
    /// the source's `named_card` (the exiled card's name). Unlike
    /// `NamedSpellCantBeCast` (which locks everyone), this is controller-scoped.
    OpponentsCantCastNamed,
    /// "Your opponents can't cast [filter] spells" (Llawan, Cephalid Empress).
    OpponentsCantCastMatching { filter: SelectionRequirement },
    /// "Players can't cast spells or play lands matching `filter`" — a
    /// symmetric lock that also binds the source's controller (City in a
    /// Bottle).
    PlayersCantPlayMatching { filter: SelectionRequirement },
    /// CR 614.13 — "Lands can't enter the battlefield" (Worms of the Earth).
    /// A replacement that removes the land from the event entirely, so it
    /// stops effects that put lands in without playing them too.
    LandsCantEnterTheBattlefield,
    /// Circu, Dimir Lobotomist — the controller's opponents can't cast spells
    /// sharing a name with any card exiled with the source (`exiled_with`).
    /// The broad sibling of `OpponentsCantCastNamed`, which reads one name.
    OpponentsCantCastNamesExiledWithSource,
    /// Exclusion Ritual — "Players can't cast spells with the same name as the
    /// exiled card": [`Self::OpponentsCantCastNamesExiledWithSource`] binding
    /// every player, its controller included.
    PlayersCantCastNamesExiledWithSource,
    /// Chorus of the Conclave — "as an additional cost to cast creature
    /// spells, you may pay any amount of mana; that creature enters with that
    /// many additional +1/+1 counters."
    CreatureSpellsMayPayExtraForCounters,
    /// Djinn Illuminatus — "each instant and sorcery spell you cast has
    /// replicate; the replicate cost equals its mana cost" (CR 702.107).
    YourISSpellsHaveReplicate,
    /// Hatchery Sliver — "each [filter] spell you cast has replicate; the
    /// replicate cost is equal to its mana cost" (CR 702.107). The filtered
    /// sibling of `YourISSpellsHaveReplicate`.
    YourSpellsHaveReplicate { filter: SelectionRequirement },
    /// "[filter] spells you cast have replicate [cost]" (Hugh, First of Many's
    /// artifact spells, {2}{U}) — a printed replicate cost rather than the
    /// spell's own.
    YourSpellsHaveReplicateFor { filter: SelectionRequirement, cost: crate::mana::ManaCost },
    /// Experiment Kraj — the source has all activated abilities of each other
    /// creature with a +1/+1 counter on it. Surfaced as virtual abilities by
    /// `granted_abilities_for`, like Necrotic Ooze's graveyard sibling.
    HasActivatedAbilitiesOfCounteredCreatures,
    /// Dress Down / Humility-lite — all creatures lose all abilities
    /// (layer 6 `RemoveAllAbilities`).
    CreaturesLoseAllAbilities,
    /// "[Permanents the selector picks] lose all abilities" — the filtered
    /// sibling of `CreaturesLoseAllAbilities` (layer 6 `RemoveAllAbilities`
    /// over `applies_to`). Sludge Monster: "Non-Horror creatures with slime
    /// counters on them lose all abilities".
    MatchingLoseAllAbilities { applies_to: Selector },
    /// CR 113.10b / 605 — Blood Sun: "all lands lose all abilities except
    /// mana abilities" (layer 6 `RemoveAllAbilitiesButMana`). A land keeps its
    /// printed mana abilities unless a full strip applies too.
    LandsLoseNonManaAbilities,
    /// Lantern of Insight — every player plays with their library top
    /// revealed (the all-players sibling of `TopOfLibraryRevealed`).
    AllLibraryTopsRevealed,
    /// "Each opponent's maximum hand size is reduced by N" (Jin-Gitaxias,
    /// Core Augur). Folded into `effective_max_hand_size` for every seat
    /// not on the source controller's team.
    OpponentsMaxHandSizeReduced(u32),
    /// "Your maximum hand size is N" (Necrodominance, Cursed Rack-likes
    /// scoped to the controller). Overrides the base seven; the smallest
    /// active override wins.
    ControllerMaxHandSize(u32),
    /// "Your maximum hand size is equal to the number of [kind] counters on
    /// this" (Midnight Oil) — [`Self::ControllerMaxHandSize`] read off the
    /// source's live counter count.
    ControllerMaxHandSizeFromSourceCounters(crate::card::CounterType),
    /// Delirium — "as long as there are four or more card types among cards
    /// in your graveyard, each opponent's maximum hand size is equal to seven
    /// minus the number of those card types" (Winter, Misanthropic Guide). A
    /// set-to override, timestamp-ordered with the others (CR 613.11).
    OpponentsMaxHandSizeSevenMinusDelirium,
    /// "Your maximum hand size is increased by N" (Minamo Scrollkeeper,
    /// Trusted Advisor). Copies stack; folded into `effective_max_hand_size`
    /// after any `ControllerMaxHandSize` override.
    ControllerMaxHandSizeIncreased(u32),
    /// "Your maximum hand size is reduced by N" (Thought Nibbler). The
    /// controller-scoped mirror of `OpponentsMaxHandSizeReduced`.
    ControllerMaxHandSizeReduced(u32),
    /// CR 305 / 719 — "You may play lands from your graveyard." Crucible of
    /// Worlds, Ramunap Excavator. Read by the land-play legality + the
    /// `PlayLandFromGraveyard` action: a land in the controller's graveyard
    /// becomes a legal land play (still bound by the one-land-per-turn cap).
    MayPlayLandsFromGraveyard,
    /// `MayPlayLandsFromGraveyard` for lands matching the filter only —
    /// Titania, Nature's Force's "you may play Forests from your graveyard".
    MayPlayLandsFromGraveyardMatching(SelectionRequirement),
    /// "During your turn, you may play cards from your graveyard" (Hades,
    /// Sorcerer of Eld). The broad sibling of `MayPlayLandsFromGraveyard`:
    /// covers casts as well as land plays, and only on the controller's turn.
    PlayCardsFromGraveyardDuringYourTurn,
    /// "As long as this card is in your graveyard, if you would learn, you may
    /// instead return this card to the battlefield." Consulted at the top of
    /// `Effect::Learn`; no layer effect. — Retriever Phoenix.
    MayReturnFromGraveyardInsteadOfLearn,
    /// CR 701.10f — "If you tap a permanent for mana, it produces twice as
    /// much of that mana instead." Mana Reflection. Each instance the
    /// controller of the resolving mana ability has on the battlefield
    /// doubles the produced pip count (2 instances → 4×, …). Read by
    /// `mana_production_multiplier_for` just before a mana ability resolves.
    ManaProductionDoubled,
    /// CR 614.5 — "If you tap a permanent for mana, it produces three times
    /// as much of that mana instead." Nyxbloom Ancient. Composes with
    /// `ManaProductionDoubled` multiplicatively (2 + 3 → 6×).
    ManaProductionTripled,
    /// CR 614.5 — "If you tap a basic land for mana, it produces three times
    /// as much of that mana instead" (Virtue of Strength). The
    /// source-scoped sibling of `ManaProductionTripled`.
    BasicLandManaTripled,
    /// "If damage would be dealt to this permanent while it has a [kind]
    /// counter on it, prevent that damage and remove that many [kind]
    /// counters from it." Polukranos, Unchained. Consulted at both damage
    /// funnels for the source permanent itself.
    PreventDamageByRemovingCounters {
        kind: crate::card::CounterType,
        /// Remove exactly *one* counter per damage event rather than one per
        /// point of damage — the Judgment Phantom cycle ("prevent that damage.
        /// Remove a +1/+1 counter from this creature"). Polukranos, Unchained
        /// removes "that many", so it leaves this `false`.
        #[serde(default)]
        single: bool,
        /// Prevents even with no `kind` counter left — the printed "If damage
        /// would be dealt to this creature, prevent that damage" with no
        /// "while it has a counter" (the Phantom cycle, Protean Hydra).
        #[serde(default)]
        even_without: bool,
        /// "When one or more counters are removed from this creature this
        /// way, it deals that much damage to any target" (Magma Pummeler): a
        /// reflexive trigger off this prevention only, not any removal.
        #[serde(default)]
        deal_removed: bool,
        /// "If you can't, sacrifice it" (Underdark Beholder): fewer counters than damage.
        #[serde(default)]
        or_sacrifice: bool,
    },
    /// Mindsplice Apparatus — "[filter] spells you cast cost {1} less to
    /// cast for each [kind] counter on this artifact."
    CostReductionPerCounterOnSource {
        filter: SelectionRequirement,
        kind: crate::card::CounterType,
    },
    /// Mirran Safehouse — "has all activated abilities of all land cards in
    /// all graveyards." Sibling of
    /// `HasActivatedAbilitiesOfGraveyardCreatures`.
    HasActivatedAbilitiesOfGraveyardLands,
    /// Manascape Refractor — "has all activated abilities of all lands on
    /// the battlefield." The battlefield sibling of
    /// `HasActivatedAbilitiesOfGraveyardLands`.
    HasActivatedAbilitiesOfBattlefieldLands,
    /// Sharkey, Tyrant of the Shire — "has all activated abilities of lands
    /// your opponents control except mana abilities", spent with mana of any
    /// type (the `any_color` activation flag, as Manascape Refractor's).
    /// Read live by `granted_abilities_of`.
    HasNonmanaActivatedAbilitiesOfOpponentLands,
    /// Sharkey — "activated abilities of lands your opponents control can't
    /// be activated unless they're mana abilities." Checked in
    /// `activate_ability` against the land's controller's opponents.
    OpponentsLandNonmanaAbilitiesLocked,
    /// Phyrexian Vindicator — "If damage would be dealt to this creature,
    /// prevent it. When damage is prevented this way, this creature deals
    /// CR 118.9 — "Rather than pay the mana cost for a spell, its controller
    /// may discard a card that shares a color with that spell" (Dream Halls).
    /// Applies to every seat; read by `effective_alternative_cost`, which
    /// concretizes the colour clause against the spell being cast.
    DiscardColorSharingCardAlternativeCost,
    /// "The attacking player chooses how each creature blocks each combat"
    /// (Invasion Plans) — the block declaration is submitted by the active
    /// player. Read via `GameState::block_chooser`, the standing sibling of
    /// Master Warcraft's one-shot `combat_chooser`.
    AttackingPlayerChoosesBlocks,
    /// that much damage to any other target" (auto-picked, preferring an
    /// opposing creature, then the opponent).
    PreventDamageToThisRedirect,
    /// "Players can cast spells and activate abilities only during their own
    /// turns" (City of Solitude). Symmetric, and mana abilities are not
    /// exempt. The broader sibling of `PlayersCastOnlyOnOwnTurn` (Dosan).
    PlayersActOnlyOnTheirOwnTurn,
    /// "Activated abilities of creatures can't be activated unless they're
    /// mana abilities" (Damping Matrix), the sibling of
    /// `ArtifactActivatedAbilitiesLocked`.
    CreatureActivatedAbilitiesLocked,
    /// `CreatureActivatedAbilitiesLocked` without the mana-ability exception
    /// (Clarion Conqueror). In `dispatch_bits::MANA_STATIC`.
    CreatureActivatedAbilitiesLockedInclMana,
    /// Drana and Linvala — "activated abilities of creatures your opponents
    /// control can't be activated" (mana abilities included). The one-sided
    /// sibling of `CreatureActivatedAbilitiesLocked`, checked in
    /// `activate_ability` against the creature's controller's opponents.
    OpponentsCreatureAbilitiesLocked,
    /// "You may activate abilities of creatures you control as though those
    /// creatures had haste." Exempts the controller's creatures from the
    /// CR 602.5a summoning-sickness gate on {T}/{Q} costs (Tyvar, Jubilant
    /// Brawler; Thousand-Year Elixir kin).
    ControllerCreatureAbilitiesAsThoughHaste,
    /// CR 122.1 — Solemnity: "Players can't get counters. Counters can't be put on
    /// artifacts, creatures, enchantments, or lands." While any instance is on the battlefield, every placement
    /// site (`Effect::AddCounter`, `Effect::Proliferate`, enters-with-counters)
    /// drops the counters.
    CountersCantBePlaced,
    /// CR 122.1 / 614.17 — "[it] can't have counters put on it": the per-object
    /// sibling of `CountersCantBePlaced`. `applies_to` is `This` (Melira's
    /// Keepers), `AttachedTo(This)` (Blossombind) or `ChosenPermanentOfSource`
    /// (Suncleanser); read by `GameState::counters_locked_on`.
    CantHaveCountersPutOn { applies_to: Selector },
    /// CR 701.26b / 614.17 — "[it] can't become untapped": neither the untap step nor
    /// an effect untaps it (Blossombind, Frozen in Ice). `applies_to` is
    /// `This` or `AttachedTo(This)`; read by `GameState::cant_become_untapped`.
    CantBecomeUntapped { applies_to: Selector },
    /// CR 702.26 — "Permanents can't phase in" (Disciple of Caelus Nin):
    /// every phase-in path holds while it is on the battlefield; read by
    /// `GameState::phase_in_locked`.
    PermanentsCantPhaseIn,
    /// CR 706.6 — "If you would roll one or more six-sided dice, instead roll
    /// them and you may exchange one result with this creature's base power or
    /// base toughness" (Vedalken Squirrel-Whacker); read in `roll_one_die`.
    MayExchangeD6WithSelfBasePt,
    /// CR 706.6 — "Once each turn, you may pay {N} to reroll one or more dice
    /// you rolled" (Monitor Monitor); read in `roll_one_die`.
    MayPayToRerollDieOncePerTurn { generic: u32 },
    /// CR 614.1a — while the source's `PlayerMayStampSourceTurn` stamp holds
    /// ("until your next upkeep"), each 1 damage that would be dealt to its
    /// controller removes a `kind` counter from it instead (Soul Echo).
    ReplaceDamageToYouRemovingStampedCounters { kind: crate::card::CounterType },
    /// CR 614.6 — "if a card would be put into enchanted player's graveyard
    /// from anywhere, instead put it on the bottom of that player's library"
    /// (Wheel of Sun and Moon). Read by `graveyard_bottomed_for`.
    EnchantedPlayersGraveyardCardsGoToLibraryBottom,
    /// CR 614.6 — "If a card would be put into a graveyard from anywhere, exile
    /// it instead" (Rest in Peace). `opponents_only` limits it to graveyards of
    /// the static controller's opponents (Leyline of the Void); `colors:
    /// Some(..)` to cards of those printed colours (Sanctifier en-Vec).
    /// Consulted at every graveyard placement via `graveyard_exiled_for`.
    ExileCardsBoundForGraveyard {
        opponents_only: bool,
        /// Restrict the redirect to the static's controller's own cards
        /// (Necrodominance's "if a card or token would be put into YOUR
        /// graveyard").
        #[serde(default)]
        own_only: bool,
        #[serde(default)]
        colors: Option<Vec<crate::mana::Color>>,
        /// Restrict the redirect to cards whose printed types intersect this
        /// list (Dryad Militant / Scavenging Ooze's instant-and-sorcery-only
        /// graveyard hate). `None` = every card type.
        #[serde(default)]
        card_types: Option<Vec<crate::card::CardType>>,
        /// Stamp a void counter on each card this redirect exiles
        /// (Dauthi Voidwalker — its sac ability frees one for a free play).
        #[serde(default)]
        void_counter: bool,
        /// "If a card or token would be put", "if a black or red permanent"; else a token dies past it (CR 111.1).
        #[serde(default)]
        tokens: bool,
        /// Link each exiled card back to this static's source
        /// (`exiled_with`), so "you may play cards exiled with this" can find
        /// them (Valgavoth, Terror Eater).
        #[serde(default)]
        stamp_source: bool,
    },
    /// CR 614 — "If [a matching permanent] would be put into a graveyard,
    /// put it on top of its owner's library instead." Consulted in
    /// `remove_from_battlefield_to_graveyard_raw`; the printed "may" is
    /// auto-taken. Pulmonic Sliver ("All Slivers have …").
    /// `may`: its controller is asked (Pulmonic Sliver); a headless seat does.
    DiesToLibraryTopInstead {
        filter: crate::card::SelectionRequirement,
        #[serde(default)]
        may: bool,
    },
    /// CR 614 — "If [a matching permanent] would die, return it to its owner's
    /// hand instead." Sibling of `DiesToLibraryTopInstead`, consulted at the
    /// same site. Necromancer's Magemark ("If a creature you control that's
    /// enchanted would die, return it to its owner's hand instead").
    DiesToOwnersHandInstead { filter: crate::card::SelectionRequirement },
    /// CR 614.1a — this permanent's own: "If this would die, return it to its owner's
    /// hand instead. Until that player's next turn, that player … can't play it."
    /// (Firestorm Phoenix; `Player::hand_cards_locked`).
    SelfDiesToHandLocked,
    /// CR 614.1a — this permanent's own: "If this would die, shuffle it into
    /// its owner's library instead" (Saiba Syphoner).
    SelfDiesShuffledIntoLibrary,
    /// CR 614 — "If a [matching permanent] you control would die, exile it
    /// instead" (Lorcan, Warlock Collector's Warlocks). Read against the
    /// battlefield (layered) permanent just before it leaves, so a type an
    /// effect gave it counts; "you" is the static's controller.
    DiesToExileInstead { filter: crate::card::SelectionRequirement },
    /// CR 614 — "If [this] would die, instead exile it with `count` `counter`
    /// counters on it" (Darigaaz Reincarnated). Read off the dying card's own
    /// snapshot, so it needs no board lane.
    SelfDiesToExileWithCounters { counter: crate::card::CounterType, count: u32 },
    /// CR 614.5 — "If an opponent would mill one or more cards, they mill
    /// twice that many cards instead." (Bruvac the Grandiloquent.) Consulted
    /// by `GameState::mill_count_for` at every mill site.
    OpponentMillDoubled,
    /// CR 614.5 — "If an opponent would mill one or more cards, they mill
    /// that many plus `count` instead." (The Water Crystal.) Consulted with
    /// the doubling at `GameState::mill_count_for`; the milling player orders
    /// the replacements (CR 616.1), so the doubling applies first.
    OpponentMillExtra { count: u32 },
    /// CR 701.23c — "If an opponent would search a library, that player
    /// searches the top `count` cards of that library instead." Consulted by
    /// `Effect::Search`: an opponent of this static's controller only sees
    /// candidates among the top N. Aven Mindcensor.
    OpponentsSearchTopN { count: u32 },
    /// "Players can't search libraries. Any player may pay {amount} for that
    /// player to ignore this effect until end of turn." Leonin Arbiter. The
    /// searcher auto-pays from floating mana (once per turn per player); an
    /// unpayable tax makes the search find nothing.
    SearchTax { amount: u32 },
    /// CR 502.3 — "Untap all permanents you control during each other player's
    /// untap step." Seedborn Muse. Consulted by
    /// `do_untap`: while the active player is *not* this static's controller,
    /// the controller's permanents untap alongside the active player's (subject
    /// to the same Stun / `PreventUntap` / exert gates). No layer effect.
    UntapAllYoursEachUntapStep,
    /// The filtered sibling — "untap all creatures and lands you control during
    /// each other player's untap step" (Prophet of Kruphix). Only the
    /// controller's permanents matching the filter untap off-turn.
    UntapYoursEachUntapStepFiltered(SelectionRequirement),
    /// "You draw a card during each opponent's draw step" (Teferi, Who Slows
    /// the Sunset's emblem): not a trigger — the draw follows the active
    /// player's turn-based draw with no priority between. Read by the draw step.
    DrawDuringEachOpponentsDrawStep,
    /// "Cards in graveyards can't be the targets of spells or abilities"
    /// (Underworld Cerberus, Ground Seal). Enforced in
    /// `check_target_legality_with_source` — a target card id found in any
    /// graveyard is rejected while such a source is on the battlefield.
    GraveyardCardsUntargetable,
    /// CR 502.3 — "Untap this permanent during each other player's untap step."
    /// The source untaps itself on every untap step it doesn't already untap on
    /// (i.e. whenever the active player is someone else). Thousand Moons
    /// Infantry. Consulted by `do_untap` in a follow-up pass.
    UntapSelfEachUntapStep,
    /// CR 502.3 — an Aura's "Enchanted [permanent] untaps during each other
    /// player's untap step" (Urban Burgeoning). The source's attached host
    /// untaps on every untap step its controller doesn't already untap on.
    /// Consulted by `do_untap` alongside `UntapSelfEachUntapStep`.
    UntapAttachedEachUntapStep,
    /// CR 502.3 — "Players can't untap more than one `filter` during their
    /// untap steps." Winter Moon (nonbasic lands) / Imi Statue (artifacts).
    /// Consulted by `do_untap`: each untapping player untaps at most one
    /// matching permanent, the rest stay tapped. Global — applies to every
    /// player, not just the controller. Multiple copies each cap their own
    /// filter independently.
    MaxOneUntapPerStep { filter: SelectionRequirement },
    /// CR 502.3 — the `n`-permanent sibling of `MaxOneUntapPerStep`: "players
    /// can't untap more than `max` `filter` during their untap steps" (Static
    /// Orb, which wraps it in a `WhileCondition` gate on its own untapped
    /// state).
    MaxUntapsPerStep { filter: SelectionRequirement, max: u32 },
    /// "Your opponents can't untap more than `n` permanents during their
    /// untap steps" — Dovin Baan's emblem (CR 114), read from the owner's
    /// emblems by the untap step, one cap per opposing seat.
    OpponentsMaxUntapsPerStep(u32),
    /// CR 508.1d — "If a [`filter`] creature attacks, all [`filter`] creatures
    /// attack if able" (Magnetic Web). Checked against the *declared* batch in
    /// `declare_attackers`, so it costs nothing when none of them attacks.
    AttackTogether { filter: SelectionRequirement },
    /// CR 506 — "During combat, players can't cast instant spells or activate
    /// abilities that aren't mana abilities" (Hand to Hand). Global; mana
    /// abilities and sorcery-speed activations outside combat are unaffected.
    NoInstantsOrAbilitiesDuringCombat,
    /// CR 121.2a — "If a player would draw a card, that player skips that draw
    /// instead" (Possessed Portal). Global draw replacement consulted in
    /// `draw_one`.
    PlayersSkipDraws,
    /// CR 121.3 — "Players can't draw cards" (Omen Machine): a draw is
    /// skipped as under [`PlayersSkipDraws`](Self::PlayersSkipDraws), and a
    /// choice to draw — a cumulative upkeep of "draw a card" — can't be taken.
    PlayersCantDraw,
    /// Titania's Song — each noncreature artifact loses all abilities. Pairs
    /// with `NoncreatureArtifactsAreCreatures` for the animation half.
    NoncreatureArtifactsLoseAbilities,
    /// "Each planeswalker with one or more loyalty counters on it loses all abilities and is a
    /// creature with power and toughness each equal to the number of loyalty counters on it"
    /// (Spark Rupture; no longer a planeswalker, by its ruling).
    LoyalPlaneswalkersAreCreatures,
    /// Power Artifact — the enchanted permanent's activated abilities cost
    /// `amount` less to activate, never below one mana.
    AttachedActivatedAbilitiesCostLess { amount: u32 },
    /// Cursed Rack — "the chosen player's maximum hand size is N", read off
    /// the source's `chosen_player` slot.
    ChosenPlayerMaxHandSize(u32),
    /// CR 614.9 — Martyrs of Korlis: while the source is untapped, all damage
    /// artifacts would deal to its controller is dealt to it instead.
    RedirectArtifactDamageToSourceWhileUntapped,
    /// CR 121.2a — Chains of Mephistopheles: every draw except a player's
    /// turn-based draw-step draw becomes "discard a card; if you do, draw a
    /// card, otherwise mill a card". CR 614.5 keeps the replacement from
    /// re-applying to the draw it hands back.
    ChainsOfMephistopheles,
    /// CR 508.1 — Arboria: "Creatures can't attack a player unless that player
    /// cast a spell or put a nontoken permanent onto the battlefield during
    /// their last turn." Global; read off `GameState`'s
    /// `acted_on_their_last_turn`.
    PlayersCantBeAttackedUnlessTheyActedLastTurn,
    /// CR 614 — Land Equilibrium: a land entering under an opponent who
    /// controls at least as many lands as the source's controller brings a
    /// sacrifice with it. Applied in the battlefield-entry funnel, so the
    /// sacrifice happens without using the stack.
    OpponentLandsEnterThenSacrifice,
    /// Shared Fate — "If a player would draw a card, that player exiles the
    /// top card of one of their opponents' libraries face down instead. Each
    /// player may look at and play the cards they exiled this way." The draw
    /// replacement rides `draw_one`; the play permission rides the exile
    /// zone's `may_play_by`.
    SharedFate,
    /// Uba Mask — "If a player would draw a card, that player exiles that card
    /// face up instead. Each player may play lands and cast spells from among
    /// cards they exiled with this artifact this turn." The draw replacement
    /// rides `draw_one`; the permission rides the exile zone's `may_play_by`,
    /// scoped to the turn the card was exiled.
    PlayersDrawExiledPlayable,
    /// CR 506.2 — "No more than N creatures can attack each combat" (Silent
    /// Arbiter). Global; enforced in `declare_attackers` against the whole
    /// declared batch.
    MaxAttackersPerCombat(u32),
    /// CR 509.1b — "No more than N creatures can block each combat" (Silent
    /// Arbiter). Global; enforced in `declare_blockers` against the distinct
    /// blockers already declared plus the incoming batch.
    MaxBlockersPerCombat(u32),
    /// CR 118.9 — "You may pay {W}{U}{B}{R}{G} rather than pay the mana cost
    /// for spells you cast" (Fist of Suns). Surfaces a WUBRG alternative cost
    /// on every spell the controller casts.
    FiveColorAlternativeCost,
    /// A marker: this permanent's `ExileUntilSourceLeaves` return is printed
    /// as its own triggered ability ("When this leaves the battlefield,
    /// return the exiled card" — Oblivion Ring, Fiend Hunter), not as the
    /// duration "until this leaves". CR 800.4a: when its owner leaves the
    /// game that trigger never goes on the stack, so the card stays exiled;
    /// a duration-worded card's exile ends (Cast Out's ruling).
    ExileReturnIsLeaveTrigger,
    /// CR 702.76 — "[filter] spells you cast have prowl [cost]" (Hunting
    /// Velociraptor). Read by `effective_alternative_cost`, which builds the
    /// prowl alternative cost against the spell's own printed creature types.
    /// A printed alternative cost wins (a card carries one alt cost).
    GrantProwlToSpells { filter: SelectionRequirement, cost: crate::mana::ManaCost },
    /// CR 702.74 — "[filter] spells you cast from your hand gain evoke
    /// [cost] as you cast them" (Ashling, the Limitless). Read by
    /// `effective_alternative_cost` on the hand zone only; a printed
    /// alternative cost wins (a card carries one alt cost).
    GrantEvokeToSpells { filter: SelectionRequirement, cost: crate::mana::ManaCost },
    /// CR 702.119 — "Each [filter] spell you cast has emerge. The emerge cost
    /// is equal to its mana cost" (Herigast, Erupting Nullkite): from any zone
    /// it's cast from; a printed alternative cost wins.
    GrantEmergeToSpells { filter: SelectionRequirement },
    /// CR 614 — "If a nontoken creature an opponent controls would die, exile
    /// it instead." Consulted in `remove_from_battlefield_to_graveyard`: an
    /// opponent's nontoken creature bound for a graveyard from the battlefield
    /// is routed to exile. When `when_you_do` is `Some`, that reflexive effect
    /// is pushed onto the stack for the static's controller each time the
    /// redirect fires ("When you do, …"). Valentin, Dean of the Vein.
    ExileDyingOpponentCreatures {
        #[serde(default)]
        when_you_do: Option<Box<Effect>>,
        /// "If a creature an opponent controls would die" — tokens too (Kalitas
        /// and Valentin print "nontoken"; Vren, Gisa and Liesa don't).
        #[serde(default)]
        tokens_too: bool,
    },
    /// CR 614 — "If a creature an opponent controls would die, instead exile it
    /// and put a number of +1/+1 counters equal to that creature's power on
    /// this creature" (Ravenous Slime). Tokens too; the counters are part of
    /// the replacement, not a trigger.
    ExileDyingOpponentCreaturesGrowingThis,
    /// CR 613.1f — "Cards in graveyards lose all abilities" (Yixlid Jailer).
    /// Written onto the cards as they arrive (`game/graveyard_mute.rs`), back
    /// off them as they leave.
    GraveyardCardsLoseAbilities,
    /// CR 614 — "If another creature would die, exile it instead", the card
    /// exiled with this permanent (Void Maw): anyone's, tokens too.
    ExileOtherDyingCreaturesWithThis,
    /// CR 702.15 — "Instant and sorcery spells you control have lifelink."
    /// Consulted in the non-combat damage path (`deal_damage_to_from`): when
    /// an instant/sorcery spell whose controller has this static deals damage,
    /// that controller gains that much life. Radiant Scrollwielder.
    YourInstantSorcerySpellsHaveLifelink,
    /// `YourInstantSorcerySpellsHaveLifelink` for only the instant and sorcery
    /// spells matching `filter` ("Red instant and sorcery spells you control
    /// have lifelink" — Firesong and Sunspeaker).
    YourMatchingInstantSorcerySpellsHaveLifelink { filter: SelectionRequirement },
    /// "Spells and abilities your opponents control can't cause you to
    /// sacrifice permanents." Consulted in the `Effect::Sacrifice` resolver:
    /// when an opponent-controlled effect would force this static's controller
    /// to sacrifice, that player is skipped. Sigarda, Host of Herons; Tamiyo,
    /// Collector of Tales (the discard half is a separate gap).
    OpponentsCantMakeYouSacrifice,
    /// "Spells and abilities your opponents control can't cause you to
    /// discard cards." (Tamiyo, Collector of Tales.) Consulted by the
    /// `Effect::Discard` resolver; the sacrifice half is the sibling above.
    OpponentsCantMakeYouDiscard,
    /// CR 614.5 — "If one or more -1/-1 counters would be put on a creature
    /// you control, that many minus one are put on it instead." Vizier of
    /// Remedies. Stacks: each copy shaves one more counter.
    MinusCounterReduction,
    /// "Your opponents can't cast spells during your turn." Voice of
    /// Victory. Gated at the cast-action dispatch.
    OpponentsCantCastDuringYourTurn,
    /// "As long as this Equipment is attached to a creature, your opponents
    /// can't cast spells during your turn." (Conqueror's Flail.) The
    /// `OpponentsCantCastDuringYourTurn` lock, live only while the source is
    /// attached.
    OpponentsCantCastDuringYourTurnWhileAttached,
    /// "The first card you foretell each turn costs {0} to foretell."
    /// (Ranar the Ever-Watchful.) Read by the foretell special action.
    FirstForetellEachTurnFree,
    /// "Foretelling cards from your hand costs {1} less and can be done on
    /// any player's turn" (Cosmos Charger). Read by the foretell special action.
    ForetellCostsLessAnyTurn,
    /// CR 601 — "Players can cast spells only during their own turns." Dosan
    /// the Falling Leaf. Symmetric: gated at the cast dispatch for *every*
    /// seat that isn't the active player, including the static's controller.
    PlayersCastOnlyOnOwnTurn,
    /// CR 118.9 — "Players can't cast spells by paying alternative costs or without paying their mana costs" (Htbr).
    NoAlternativeCosts,
    /// "During your turn, your opponents can't cast spells or activate
    /// abilities of artifacts, creatures, or enchantments." Grand Abolisher.
    /// Blocks both the cast dispatch (like `OpponentsCantCastDuringYourTurn`)
    /// and the activated-ability dispatch for A/C/E sources.
    OpponentsCantActDuringYourTurn,
    /// CR 601 — "Your opponents can't cast spells from anywhere other than
    /// their hands." Drannith Magistrate. Checked in `cast_from_zone_blocked`
    /// for every non-hand cast path (flashback / escape / retrace / free-cast).
    OpponentsCantCastFromAnywhereButHand,
    /// Storage Matrix — "as long as this is untapped, each player chooses
    /// artifact, creature, or land during their untap step; they can untap
    /// only permanents of the chosen type this step." Consulted in `do_untap`.
    UntapOnlyChosenTypeWhileUntapped,
    /// "Skip your draw step" (Yawgmoth's Bargain, Necropotence). Consulted at
    /// the draw step's turn-based action.
    ControllerSkipsDrawStep,
    /// CR 614 — "If you would begin your draw step, you may skip that step
    /// instead. If you do, you gain N life" (Fasting). Optional twin of
    /// `ControllerSkipsDrawStep`, asked at the draw step's turn-based action.
    ControllerMaySkipDrawStepForLife { life: u32 },
    /// CR 614.1a / 508.1 — "If you would draw a card during your draw step,
    /// instead you may skip that draw. If you do, until your next turn, you
    /// can't be attacked except by creatures matching `attackers`" (Island
    /// Sanctuary). Asked per turn-based draw (`game::draw_skip_shield`); the
    /// shield lives on `Player.attackable_only_by_until_next_turn`.
    ControllerMaySkipDrawStepDrawForAttackShield { attackers: SelectionRequirement },
    /// "You can't play lands." Aggressive Mining. Gated in `play_land`.
    ControllerCantPlayLands,
    /// CR 101.2 — "You can't play lands or cast spells from your hand"
    /// (Experimental Frenzy). The `cast_lock::FROM_HAND` bit of
    /// `cast_lock_scan`, read by `action_lock_rejection` for a land play or
    /// any `Cast*` action whose card is in its controller's hand.
    ControllerCantPlayFromHand,
    /// CR 614 — "If a spell or ability an opponent controls causes you to
    /// discard a card, you may reveal that card and put it on top of your
    /// library instead of putting it anywhere else" (Nephalia Academy). Read
    /// by `discard_card` beside Library of Leng; always taken.
    OpponentDiscardToLibraryTop,
    /// CR 702.88 — "Instant and sorcery spells you control have rebound"
    /// (Cast Through Time). Read where a resolving spell's rebound is checked.
    YourInstantsAndSorceriesHaveRebound,
    /// Mistform Warchief — "Creature spells you cast that share a creature
    /// type with this creature cost `amount` less to cast."
    SharedCreatureTypeSpellCostReduction { amount: u32 },
    /// Grip of Chaos — "Whenever a spell or ability is put onto the stack, if
    /// it has a single target, reselect its target at random."
    RandomizeSingleTargets,
    /// Parallel Thoughts — "If you would draw a card, you may instead put the
    /// top card of the pile you exiled into your hand."
    MayDrawFromSourceExilePile,
    /// The symmetric sibling: "*Players* can't play lands" (Territorial
    /// Dispute) — binds every seat, not just the source's controller.
    NoPlayerCanPlayLands,
    /// Damping Engine — "a player who controls more permanents than each other
    /// player can't play lands or cast artifact, creature, or enchantment
    /// spells." Symmetric (any player's Damping Engine binds every player);
    /// escapable for the turn via `Effect::IgnoreStaticFromSourceThisTurn`.
    MostPermanentsCantPlay,
    /// Ward of Bones — "Each opponent who controls more creatures than you
    /// can't cast creature spells. The same is true for artifacts and
    /// enchantments. Each opponent who controls more lands than you can't
    /// play lands." Counted per type against the static's controller (CR 101.2).
    OpponentsWithMoreCantPlayThatType,
    /// CR 509.1c — on an Equipment: "as long as equipped creature is
    /// attacking, it must be blocked by a [filter] if able" (Ace's Baseball
    /// Bat: a Dalek). One matching blocker satisfies it; read by
    /// `GameState::must_be_blocked_by` at the block declaration.
    EquippedMustBeBlockedByIfAble { filter: SelectionRequirement },
    /// "Creature spells you control and creature cards you own in any zone other
    /// than the battlefield or the stack get +N/+N" (The Muckslinger Gang).
    OffBoardCreaturesGet { amount: i32 },
    /// Narrows this creature's own `Keyword::AllMustBlock` to the creatures
    /// matching `filter` ("all creatures with flying able to block this
    /// creature do so" — Talruum Piper).
    LuresOnly { filter: SelectionRequirement },
    /// "[filter] spells you cast have convoke" (CR 702.51 — Chief Engineer).
    /// Consulted by the convoke cast path alongside the printed keyword.
    GrantConvokeToSpells { filter: SelectionRequirement },
    /// "[filter] spells you cast have assist" (CR 702.132a — Yume, Chronicler
    /// of Valor, gated to the first spell of your turn). Read by `game::assist`.
    GrantAssistToSpells { filter: SelectionRequirement },
    /// "Creature spells you cast gain offspring {cost} as you cast them"
    /// (CR 702.175 — Zinnia, Valley's Voice). Read by the kicked cast path
    /// (`GameState::granted_offspring_cost`) for a creature spell with no
    /// kicker or offspring of its own; the copy is made by the granting
    /// permanent's trigger over `SelectionRequirement::PaidGrantedOffspring`.
    /// `commanders`: only commander spells do, and the copy isn't legendary (Proud Parent).
    CreatureSpellsGainOffspring { cost: crate::mana::ManaCost, commanders: bool },
    /// "[filter] spells you cast have squad {cost}. Tokens created this way aren't legendary" (CR 702.157 — Robby, Another
    /// Dwarf). Read by `GameState::squad_cost_for`; the trigger is `game/offspring.rs`'s.
    SpellsHaveSquad { filter: SelectionRequirement, cost: crate::mana::ManaCost },
    /// "[filter] spells you cast have improvise" (CR 702.126 — Inspiring
    /// Statuary). Rides the convoke grant's cast gate and helper paths.
    GrantImproviseToSpells { filter: SelectionRequirement },
    /// "If a source would deal damage to the attached creature, prevent N of
    /// that damage, where N is the number of `filter` permanents the source's
    /// controller controls." Shield of the Avatar.
    PreventDamageToAttachedPerPermanent { filter: SelectionRequirement },
    /// CR 615 — "If a source would deal damage to the attached permanent, prevent
    /// `amount` of that damage" (Shield of the Realm; `None` = all of it).
    /// `chosen_color` narrows it to sources of the color last chosen for this
    /// (Prismatic Ward, Chromatic Armor).
    PreventDamageToAttached { amount: Option<u32>, chosen_color: bool },
    /// "If a source would deal damage to you or a planeswalker you control,
    /// prevent all but 1 of that damage." Ajani Steadfast's emblem.
    PreventAllButOneDamageToYouAndYourPlaneswalkers,
    /// "If a source would deal damage to you or a Hero you control, prevent
    /// all but 1 of that damage" (Hyperion, Supreme Hero) — the battlefield
    /// sibling of the emblem above, folded into the prevention lane.
    PreventAllButOneDamageToYouAndYourHeroes,
    /// "Enchanted player can't activate abilities that aren't mana abilities
    /// or loyalty abilities" (Overwhelming Splendor). Read at the activation
    /// gate off an Aura attached to the activating player.
    EnchantedPlayerCantActivateNonManaAbilities,
    /// "Your opponents play with their hands revealed" (Telepathy): the
    /// controller sees each opponent's hand (`GameState::hand_visible_to`).
    OpponentsPlayWithHandsRevealed,
    /// "Players play with their hands revealed" (Revelation, Wandering Eye,
    /// Zur's Weirding): every player sees every hand, the controller's too.
    PlayersPlayWithHandsRevealed,
    /// "Play with your hand revealed" (Enduring Renewal): every player sees
    /// the controller's hand while the source is on the battlefield.
    ControllerPlaysWithHandRevealed,
    /// "Cycling abilities you activate cost {N} less to activate"
    /// (Fluctuator). Consulted where the Cycling keyword's cost is paid.
    CyclingCostReduction(u32),
    /// "You may pay {0} rather than pay the cycling cost of the first card
    /// you cycle each turn" (Gavi, Nest Warden).
    FirstCyclingEachTurnFree,
    /// "As long as you have `n` or more cards in hand, you may pay {0} rather
    /// than pay cycling costs" (New Perspectives).
    CyclingFreeWhileHandAtLeast(u32),
    /// "You may cast spells that have a cycling ability from your graveyard"
    /// (Abandoned Sarcophagus; Haakon's Knights): a graveyard-cast grant for
    /// `filter`, on any turn, with no budget. Read by `graveyard_cast_type_available`.
    CastFromGraveyardMatching { filter: SelectionRequirement },
    /// CR 123.7 — has the abilities of ability stickers elsewhere:
    /// `equipped` gives its host those on this Equipment (Pin Collection),
    /// else this has those on other permanents its controller owns and on
    /// cards in their graveyard (Clandestine Chameleon). `game/stickers.rs`.
    BorrowsAbilityStickers { equipped: bool },
    /// Creature spells you cast have sticker kicker {`generic`} (CR 702.33h):
    /// paid, you get {TK} and may put a sticker on the spell (Wicker Picker).
    CreatureSpellsHaveStickerKicker { generic: u32 },
    /// "You may cast this card from your graveyard" (Hogaak, Arisen
    /// Necropolis): the card's own permission, read off the graveyard card by
    /// `graveyard_cast_type_available` — any turn, no budget, no rider.
    CastSelfFromGraveyard,
    /// "You may cast this card from your graveyard by [cost] in addition to
    /// paying its other costs" (Quilled Greatwurm's "removing six counters
    /// from among creatures you control"): `CastSelfFromGraveyard` whose
    /// graveyard cast also pays `cost`.
    CastSelfFromGraveyardWithCost(crate::card::AdditionalCastCost),
    /// "Bestow—[mana], [`cost`]" (CR 702.103a): what the bestow cost asks beside its
    /// mana; `from_graveyard`: "you may cast this card from your graveyard using its
    /// bestow ability" (Detective's Phoenix).
    BestowAlsoCosts { cost: crate::card::AdditionalCastCost, from_graveyard: bool },
    /// "You may cast this card from your graveyard if you pay {1} more for each …"
    /// (Risen Executioner): `extra` generic, counted as it is cast.
    CastSelfFromGraveyardForMore { extra: Value },
    /// "If a card that has a cycling ability would be put into your graveyard
    /// from anywhere and it wasn't cycled, exile it instead" (Abandoned
    /// Sarcophagus). A death-redirect-lane static; the cycle path marks
    /// `Player.cycling_card` while it discards.
    ExileOwnCyclingCardsUnlessCycled,
    /// CR 614.x — "If a `color` spell would deal damage to a permanent or
    /// player, it deals that much damage plus `amount` instead" (Sulfuric
    /// Vapors). Unlike `AddDamageFromColorToPlayers` the source must be a
    /// spell, but the recipient may be a permanent.
    AddDamageFromColorSpells { color: crate::mana::Color, amount: u32 },
    /// CR 614.1a — "If a `color` instant or sorcery spell you control or a
    /// `color` planeswalker you control would deal damage to a permanent or
    /// player, it deals that much damage plus `amount` instead" (Pyromancer's
    /// Gauntlet). Read in `scale_damage_to` beside `AddDamageFromColorSpells`.
    ColorSpellsAndPlaneswalkersYouControlDealExtraDamage { color: crate::mana::Color, amount: u32 },
    /// "If a land is tapped for mana, it produces `color` instead of any other
    /// type and amount" (Contamination).
    LandsProduceColorInstead(crate::mana::Color),
    /// "Prevent all damage that would be dealt to you by sources you don't
    /// control" (Energy Field).
    PreventAllDamageToControllerFromOthersSources,
    /// CR 510.1a — "Rather than the attacking player, you assign the combat
    /// damage of each creature attacking you" (Defensive Formation). Rides the
    /// same assigner hook as Banding.
    ControllerAssignsAttackersCombatDamage,
    /// CR 615 — "Prevent all damage that would be dealt to a creature by
    /// another creature if they share a color" (Well-Laid Plans). Global.
    PreventDamageBetweenSharedColorCreatures,
    /// CR 614.9 — "If an instant or sorcery spell of the chosen color would
    /// deal damage to you, it deals that damage to its controller instead"
    /// (Harsh Judgment). Reads the source's `chosen_color`.
    RedirectChosenColorSpellDamageToController,
    /// CR 614 — "If a basic land you control is tapped for mana, it produces mana of a color of your choice instead
    /// of any other type" (Pulse of Llanowar): chosen at each tap, the amount kept.
    YourBasicLandsProduceAnyColorInstead,
    /// CR 614 — "If a land is tapped for two or more mana, it produces {C} instead of any other type and amount"
    /// (Damping Sphere): read off what the tap made, so a dual land is untouched.
    LandsTappedForTwoOrMoreMakeOneColorless,
    /// CR 614 — "If a [land type] is tapped for mana, it produces [mana] instead of any other type", each row a land
    /// type (`None` = any land) and what it makes (`None` = {C}). The amount is kept, unlike
    /// `LandsProduceColorInstead`'s (Infernal Darkness, Ritual of Subdual, Naked Singularity, Reality Twist).
    LandsProduceTypeInstead(Vec<(Option<crate::card::LandType>, Option<crate::mana::Color>)>),
    /// CR 601.2 — "Players can't cast spells that share a color with the spell
    /// most recently cast this turn" (Mana Maze).
    CantCastSharingColorWithLastCastSpell,
    /// CR 121.2a — "If you would draw a card, you may instead choose land or
    /// nonland and reveal cards from the top of your library until you reveal a
    /// card of the chosen kind. Put that card into your hand and put all other
    /// cards revealed this way on the bottom of your library in any order."
    /// Abundance.
    MayReplaceDrawWithRevealUntilKind,
    /// CR 502.4 — "Permanents don't untap during their controllers' untap
    /// steps" (Mist of Stagnation). Global; skips every seat's untap step.
    PermanentsDontUntap,
    /// CR 509.1b — "Creatures with [type]walk can be blocked as though they
    /// didn't have [type]walk" (Great Wall, Deadfall, Quagmire, Crevasse,
    /// Gosta Dirk, Lord Magnus). Global; blanks that one landwalk flavor for
    /// every player's attackers.
    LandwalkIgnored(crate::card::LandType),
    /// "Creatures with landwalk abilities can be blocked as though they didn't
    /// have those abilities" (Staff of the Ages): every flavor.
    AllLandwalkIgnored,
    /// CR 702.30a — "You may pay {0} rather than pay the echo cost for
    /// permanents you control" (Thick-Skinned Goblin).
    EchoCostsZero,
    /// CR 500.7 / 614 — "If an opponent would begin an extra turn, that player
    /// skips that turn instead" (Trouble in Pairs). It replaces the turn's
    /// beginning, so the extra turn is still spent (the charge comes off
    /// `Player.extra_turns`), which stops a lone Time Warp looping under it.
    /// "Opponent" is relative to this static's controller, whose own extra
    /// turns are unaffected. Read where `extra_turns` is consumed (`stack.rs`'s
    /// turn advance), off printed statics.
    OpponentsSkipExtraTurns,
    /// "Poison Tolerance +N" — the poison total that loses you the game is N
    /// higher (CR 104.3d; Burn the Phyresis).
    PoisonTolerance(u32),
    /// CR 614.10 — "if you would begin your turn while this is tapped, you may
    /// skip that turn instead. If you do, untap this" (Time Vault).
    MaySkipTurnToUntap,
    /// The symmetric form — "if a player would begin an extra turn, that
    /// player skips that turn instead" (Gerrard's Hourglass Pendant): binds
    /// its controller too.
    PlayersSkipExtraTurns,
    /// Oath of Teferi — "you may activate the loyalty abilities of
    /// planeswalkers you control twice each turn rather than only once"
    /// (CR 606.3).
    LoyaltyAbilitiesTwiceEachTurn,
    /// Like `GrantActivatedAbility`, but the granting card is active from its
    /// owner's **graveyard** rather than the battlefield ("as long as this card
    /// is in your graveyard, lands you control have …" — Riftstone Portal).
    GrantActivatedAbilityFromGraveyard {
        applies_to: Selector,
        ability: Box<crate::card::ActivatedAbility>,
    },
    /// CR 702.61 — "instant and sorcery spells you control have split second"
    /// (Samut, Tyrant of Naktamun). Read live by `stack_has_split_second`
    /// off the spell's controller, like
    /// `YourSpellsHaveSplitSecondIfArtifactManaSpent`.
    YourISSpellsHaveSplitSecond,
    /// "Spells you cast have split second" (The Misty Stepper).
    YourSpellsHaveSplitSecond,
    /// "Creatures your opponents control can't have +1/+1 counters put on
    /// them" (Blightbeetle). Read by `scaled_counter_count`, which zeroes any
    /// +1/+1 placement onto a creature an opponent of this static's
    /// controller controls (entering-with counters included).
    OpponentsCreaturesCantHavePlusOneCounters,
    /// CR 614 — "If a creature an opponent controls would die, instead exile it
    /// and put a `counter` counter on it" (Ravenloft Adventurer): tokens too,
    /// and no cast grant (Draugr Necromancer's castable sibling is nontoken).
    ExileDyingOpponentCreaturesWithCounter { counter: crate::card::CounterType },
    /// CR 702.122b — `CrewSaddlePowerBonus`'s crew-only sibling: "crews
    /// Vehicles as though its power were N greater" (Hotshot Mechanic).
    CrewPowerBonus { applies_to: Selector, amount: i32 },
    /// `SelfCrewsSaddlesWithToughness`'s crew-only sibling: "crews Vehicles
    /// using its toughness rather than its power" (Giant Ox).
    SelfCrewsWithToughness,
    /// CR 702.122 / 702.184a — "stations Spacecraft and crews Vehicles as
    /// though its power were multiplied by `factor`" (Sulu, Heroic Helmsman:
    /// 3). Read by `crew`, the Station cost and the bot's crew pick.
    SelfCrewsStationsPowerTimes { factor: i32 },
    /// CR 702.184a — "Each creature you control with toughness greater than
    /// its power stations permanents using its toughness rather than its
    /// power" (Tapestry Warden): a Station cost's tapped creature matching
    /// `filter` (read as this static's controller) counts its toughness.
    StationsWithToughness { filter: SelectionRequirement },
}

impl StaticEffect {
    /// The effect under every gate wrapper (`While*`), gates ignored — for a
    /// definition-only lane that must see a gated static at all (the live
    /// read is `GameState::active_static`).
    pub fn ungated(&self) -> &StaticEffect {
        let mut e = self;
        loop {
            match e {
                Self::WhileClassLevelAtLeast { inner, .. }
                | Self::WhileYourTurn { inner }
                | Self::WhileNotYourTurn { inner }
                | Self::WhileCondition { inner, .. }
                | Self::WhileCountersAtLeast { inner, .. } => e = inner,
                _ => return e,
            }
        }
    }
}

// ── Triggered / activated / loyalty ability shells ───────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggeredAbility {
    pub event: EventSpec,
    pub effect: Effect,
}

/// CR 603.8 — a state-triggered ability: "When [condition], [effect]." It
/// triggers as soon as the condition holds and won't trigger again until the
/// condition has been false in between.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateTriggeredAbility {
    pub condition: Predicate,
    pub effect: Effect,
}

/// "Sacrifice a [filter] with mana value X: … target …" — which permanents pay
/// for a chosen target ([`ActivatedAbility::sac_other_mv`]). The slot's filter
/// says the same of the board (`ManaValueLessThanOneAmong`,
/// `ManaValueOneAboveOneAmong`), so only a payable target can be named.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SacOtherMv {
    #[default]
    Any,
    /// "… with mana value less than X" (Scrap Welder).
    AboveTarget,
    /// "… with mana value X plus 1" (Sidisi, Regent of the Mire).
    OneBelowTarget,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ActivatedAbility {
    pub tap_cost: bool,
    /// CR 107.17 — the untap symbol `{Q}`: the source must be tapped and
    /// untaps as a cost (Pili-Pala). Shares `{T}`'s CR 602.5a
    /// summoning-sickness gate.
    #[serde(default)]
    pub untap_self_cost: bool,
    pub mana_cost: crate::mana::ManaCost,
    pub effect: Effect,
    pub once_per_turn: bool,
    /// CR 602.5f — "Activate no more than N times each turn" (Roterothopter).
    /// The generalization of [`Self::once_per_turn`]; both share the
    /// permanent's `once_per_turn_used` tally, so `Some(1)` is equivalent.
    #[serde(default)]
    pub max_activations_per_turn: Option<u32>,
    pub sorcery_speed: bool,
    /// Sacrifice the source as part of the cost (Mind Stone, Greater Good). The
    /// sacrifice happens after tap and mana payment succeed and before the
    /// effect is queued, so the source is already in the graveyard when it
    /// runs.
    pub sac_cost: bool,
    /// "Return N [filter] you control to their owner's hand" as an activation
    /// cost (Floodbringer, Flooded Shoreline's two Islands). Paid before the
    /// ability goes on the stack; rejected when fewer than N match.
    #[serde(default)]
    pub return_permanent_cost: Option<(SelectionRequirement, u32)>,
    /// "Tap N untapped [filter] you control" as an activation cost (Crookclaw
    /// Elder, Keeper of the Nine Gales). Paid before the ability goes on the
    /// stack; activation is rejected when fewer than N untapped matches are
    /// available. The source itself is eligible only if it matches.
    #[serde(default)]
    pub tap_others_cost: Option<(SelectionRequirement, u32)>,
    /// "Untap N tapped [filter] you control" as an activation cost (Halo
    /// Fountain). The mirror of `tap_others_cost`: rejected when fewer than N
    /// tapped matches are available; the pay picks the highest-power ones.
    #[serde(default)]
    pub untap_others_cost: Option<(SelectionRequirement, u32)>,
    /// CR 702.6 — "Unattach this Equipment" as an activation cost: the source
    /// must currently be attached, and detaching it is part of the cost
    /// (Sunforger). Paid alongside `sac_cost` in `activate_ability`.
    #[serde(default)]
    pub unattach_cost: bool,
    /// "Unattach an Equipment from [this creature]" as a cost (Captain
    /// America, First Avenger's Throw): the greatest-mana-value Equipment on
    /// the source detaches, and `Value::ExiledForCostManaValue` reads its MV.
    /// Gate the ability's `condition` on one being attached.
    #[serde(default)]
    pub unattach_equipment_cost: bool,
    /// "Exile [this Equipment]" as an activation cost, for an ability the
    /// Equipment *grants to its bearer* — the cost exiles the attachment, not
    /// the creature paying it (The Dominion Bracelet).
    #[serde(default)]
    pub exile_attachment_cost: bool,
    /// "Sacrifice [this Equipment]" as an activation cost on an ability the
    /// Equipment *grants to its bearer* — the sacrifice-side twin of
    /// [`exile_attachment_cost`](Self::exile_attachment_cost), and for the same
    /// reason: `sac_cost` would sacrifice the creature paying, which is not
    /// what the card says. Deconstruction Hammer, Blazing Torch, Ninja's Kunai,
    /// Citizen's Crowbar — every printed instance of the shape.
    #[serde(default)]
    pub sac_attachment_cost: bool,
    /// "This ability costs {X} less to activate, where X is this creature's
    /// power" (The Dominion Bracelet). Reduces generic mana only.
    #[serde(default)]
    pub cost_reduction_per_equipped_power: bool,
    /// CR 902.5 — this ability functions while its source is in the command
    /// zone (a Vanguard avatar).
    #[serde(default)]
    pub from_command_zone: bool,
    /// CR 114.4 — an emblem's ability granted to the permanent that pays it
    /// ("Tap an untapped artifact you control: this emblem deals …"): the
    /// `tap_cost` is not a {T} (CR 302.6 doesn't gate it) and the emblem is the source.
    #[serde(default)]
    pub emblem_ability: bool,
    /// Gating predicate for a printed "activate only if …" clause (Resonating
    /// Lute: seven or more cards in hand); the activation is rejected before
    /// any cost is paid unless it holds against the source / controller
    /// context. Sorcery timing is `sorcery_speed`, not this.
    #[serde(default)]
    pub condition: Option<Predicate>,
    /// Additional "Pay N life" cost (Great Hall of the Biblioplex), paid up
    /// front. Rejected with `GameError::InsufficientLife` when the controller's
    /// life is below `life_cost`, like the mana pre-pay check.
    #[serde(default)]
    pub life_cost: u32,
    /// "Pay half your life, rounded up" as the activation cost (CR 118.4 —
    /// Lurking Evil). A real cost, so it's paid up front and can't be declined;
    /// a player at 0 or less life can't activate.
    #[serde(default)]
    pub half_life_cost: bool,
    /// "Pay life equal to [a value]" in the cost line, added to the fixed
    /// [`Self::life_cost`]. Evaluated once during activation, so the
    /// pre-flight gate and the payment read the same number even if the
    /// board moves under them. War Room's "Pay life equal to the number of
    /// colors in your commanders' color identity"; distinct from
    /// [`Self::x_life_cost`], which reads the activation's announced X.
    #[serde(default)]
    pub life_cost_value: Option<Value>,
    /// "Pay X life" as a variable additional cost, X being the activation's
    /// `x_value` (CR 107.16; Krumar Initiate). The body reads X via
    /// `Value::XFromCost`. Like `energy_x_cost` but life; independent of
    /// `life_cost`.
    #[serde(default)]
    pub x_life_cost: bool,
    /// CR 601.2g — "Spend only [colour] mana on X" (Atalya, Samite Master).
    /// The announced X becomes that many coloured pips instead of generic.
    #[serde(default)]
    pub x_mana_color: Option<crate::mana::Color>,
    /// CR 106.6 — "Spend only mana of the chosen color to activate this
    /// ability" (Throne of Eldraine). The final cost's generic pips become
    /// pips of the source's chosen color: paying {3} with only that color's
    /// mana IS paying three of its pips. No chosen color leaves it unchanged.
    #[serde(default)]
    pub spend_only_chosen_color: bool,
    /// CR 609.4b — "you may spend `color` mana as though it were mana of any
    /// color to activate" this ability (Grell Philosopher's borrowed ones).
    #[serde(default)]
    pub spend_color_as_any: Option<crate::mana::Color>,
    /// Activated from the controller's graveyard rather than the battlefield
    /// ("activate only from your graveyard"; Summoned Dromedary). The
    /// activation walker looks for the source there; pair with
    /// `exile_self_cost` for "exile this card from your graveyard" costs (Stone
    /// Docent).
    #[serde(default)]
    pub from_graveyard: bool,
    /// True if this ability is activated from the **exile zone** (the card
    /// must be owned by the activator). Squee, the Immortal's "cast from
    /// exile" half rides the same Move-to-battlefield approximation as
    /// `from_graveyard`. Defaults to false via `#[serde(default)]`.
    #[serde(default)]
    pub from_exile: bool,
    /// Exile the source as part of the cost — with `from_graveyard`, "Exile
    /// this card from your graveyard: …" (Stone Docent). Timed like `sac_cost`:
    /// after mana and life payments, before the effect resolves.
    #[serde(default)]
    pub exile_self_cost: bool,
    /// Exile `count` other cards matching the filter from the controller's
    /// graveyard ("Exile a [filter] card from your graveyard:"; Lorehold
    /// Pledgemage; count 2 for Grim Lavamancer). Timed like `sac_cost`;
    /// rejected with `GameError::SelectionRequirementViolated` when too few
    /// match. The auto-picker takes the lowest-CMC cards. The bare-filter
    /// helpers default the count to 1.
    #[serde(default)]
    pub exile_other_filter: Option<(SelectionRequirement, u32)>,
    /// Optional additional cost: exile one card matching the filter from the
    /// controller's **hand**, stamped `exiled_with = source` so the body can
    /// read it back (`SelectionRequirement::SharesCardTypeWithExiledBySource`
    /// — Holistic Wisdom). Auto-pay exiles the cheapest match.
    #[serde(default)]
    pub exile_from_hand_cost: Option<SelectionRequirement>,
    /// When true, `exile_other_filter`'s count is the activation's X value
    /// rather than the fixed `u32` (which is then ignored). Mirrors
    /// `sac_other_x`. Used by "{X}, {T}, Exile X cards from your graveyard:"
    /// costs — Necropolis Fiend's "-X/-X".
    #[serde(default)]
    pub exile_other_x: bool,
    /// `exile_other_filter`'s count is this value, read as the ability is
    /// activated ("Exile cards from your graveyard equal to the number of
    /// opponents you have" — Araumi of the Dead Tide, `Value::OpponentCount`).
    #[serde(default)]
    pub exile_other_count: Option<Value>,
    /// When true, `exile_other_filter` names the *top* matching card of the
    /// graveyard rather than any of them ("Exile the top creature card of your
    /// graveyard:" — Necratog, Zombie Scavengers). The graveyard is ordered,
    /// so there's no pick to make and no chooser is offered.
    #[serde(default)]
    pub exile_other_top: bool,
    /// When true, `exile_other_filter`'s cards come from **a single
    /// graveyard** — any player's, not only the activator's ("Exile two
    /// creature cards from a single graveyard:" — Night Soil).
    #[serde(default)]
    pub exile_other_any_graveyard: bool,
    /// `exile_other_filter`'s cards are "exiled with" the source, stamped
    /// `exiled_with` so its effects can read them back (CR 607.2a — Ludevic).
    #[serde(default)]
    pub exile_other_linked: bool,
    /// `exile_other_filter`'s cards go to the bottom of the library instead of
    /// exile ("Put three cards from your graveyard on the bottom of your
    /// library:" — Battlefield Scrounger).
    #[serde(default)]
    pub exile_other_to_library_bottom: bool,
    /// "Exile any number of [filter] cards from your graveyard with total mana
    /// value N or greater" (The Capitoline Triad): `exile_other_filter`'s
    /// count is ignored and the pick is the fewest matching cards, highest
    /// mana value first, whose mana values sum to at least N.
    #[serde(default)]
    pub exile_other_total_mv: Option<u32>,
    /// "Exile any number of [filter] cards from your graveyard with N or more
    /// [color] mana symbols among their mana costs" (Baron Helmut Zemo's
    /// boast): the `exile_other_total_mv` shape measured in `color` pips
    /// (`ManaCost::pips_of`) instead of mana value.
    #[serde(default)]
    pub exile_other_total_pips: Option<(crate::mana::Color, u32)>,
    /// "X can't be 0" (Ludevic, Necrogenius): an activation at X = 0 is
    /// rejected.
    #[serde(default)]
    pub x_nonzero: bool,
    /// "This ability costs {1} less to activate for each [kind] counter on
    /// this" (Diary of Dreams). Reduces the generic cost by the source's `kind`
    /// counters, clamped at the printed generic — `affinity_filter` for
    /// activations.
    #[serde(default)]
    pub self_counter_cost_reduction: Option<crate::card::CounterType>,
    /// "Pay {1} for each [kind] counter on this creature" — the surcharge
    /// mirror of `self_counter_cost_reduction`, added to the generic cost at
    /// payment time (Skeleton Scavengers). Defaults to None.
    #[serde(default)]
    pub mana_cost_per_self_counter: Option<crate::card::CounterType>,
    /// "This ability costs {1} more to activate for each [value]", read from
    /// the activator's side at payment time (Loreseeker's Stone: cards in
    /// your hand). Defaults to None.
    #[serde(default)]
    pub mana_cost_increase: Option<Value>,
    /// "Pay enchanted creature's mana cost:" (Merseine) — the host's printed cost is added
    /// to this one as the ability is activated (CR 602.2b).
    #[serde(default)]
    pub host_mana_cost: bool,
    /// "This ability costs {1} less to activate for each [filter] you
    /// control" — generic-only reduction counted off the activator's
    /// battlefield at payment time (the Kamigawa channel lands' legendary
    /// discount). Defaults to None via `#[serde(default)]`.
    #[serde(default)]
    pub cost_reduction_per: Option<SelectionRequirement>,
    /// "This ability costs {N} less to activate if you control a [filter]" —
    /// a flat generic-only reduction taken once when at least one permanent
    /// the activator controls matches (Starport Security's "{2} less if you
    /// control a creature with a +1/+1 counter on it"). Defaults to None.
    #[serde(default)]
    pub cost_reduction_if_control: Option<(SelectionRequirement, u32)>,
    /// "This ability costs {N} less to activate if [predicate]" — a flat
    /// generic-only reduction, evaluated for the activator at payment time
    /// (Razorlash Transmogrant's "if an opponent controls four or more
    /// nonbasic lands"). Defaults to None.
    #[serde(default)]
    pub cost_reduction_if: Option<(crate::effect::Predicate, u32)>,
    /// [`Self::cost_reduction_if`] by a mana cost, coloured pips included
    /// (Flying Drone's "{1}{U} less if …").
    #[serde(default)]
    pub cost_reduction_if_mana: Option<(crate::effect::Predicate, crate::mana::ManaCost)>,
    /// "This ability costs {1} less to activate for each [Value]" (Mariposa
    /// Military Base's rad counters). Generic-only, evaluated for the
    /// activator at payment time.
    #[serde(default)]
    pub cost_reduction_value: Option<crate::effect::Value>,
    /// "This ability costs {N} less to activate if it targets [filter]" —
    /// taken when every chosen target matches (Wayta, Trainer Prodigy's
    /// "{2} less if it targets two creatures you control"). Generic-only;
    /// evaluated against the activation's own targets at payment time.
    #[serde(default)]
    pub cost_reduction_if_targets: Option<(SelectionRequirement, u32)>,
    /// "This ability costs {1} less to activate for each [filter] card in your
    /// graveyard" — generic-only reduction counted off the activator's
    /// graveyard at payment time (Battlefield Butcher). Defaults to None.
    #[serde(default)]
    pub cost_reduction_per_graveyard: Option<SelectionRequirement>,
    /// Sacrifice `count` other permanents matching the filter ("Sacrifice a
    /// [filter]:"; Greater Good, Korlash). Timed like `sac_cost`; rejected with
    /// `GameError::SelectionRequirementViolated` when nothing matches. The
    /// auto-picker takes the lowest-power creature (or first matching
    /// noncreature). With `sac_cost` too, both the source and these are
    /// sacrificed. The bare-filter helpers default the count to 1.
    #[serde(default)]
    pub sac_other_filter: Option<(SelectionRequirement, u32)>,
    /// "Sacrifice N [filter] with different names" — the `sac_other_filter`
    /// picks must carry distinct names (Transmutation Font's artifact tokens).
    #[serde(default)]
    pub sac_other_distinct_names: bool,
    /// How the mana value of what pays `sac_other_filter` stands to the slot-0
    /// target's; the auto-pick takes the cheapest that fits.
    #[serde(default)]
    pub sac_other_mv: SacOtherMv,
    /// "Sacrifice **a** creature:" printed on a creature, not "another" (Viscera
    /// Seer, Carrion Feeder): the source itself may pay `sac_other_filter`.
    /// The auto-pick takes it only when nothing else matches.
    #[serde(default)]
    pub sac_other_may_be_source: bool,
    /// A second, different sacrifice in the same cost line — "Sacrifice a Swamp
    /// and a Forest:" (Jarad, Golgari Lich Lord).
    ///
    /// ⚠ One `(filter, count)` can't say this: `(Swamp-or-Forest, 2)` is paid
    /// by two Swamps, and `(Swamp, 1)` drops half the cost. The card once
    /// spelled both sacrifices in its effect behind a `condition` — the shape
    /// CR 602.5b forbids, which let Greater Good stack thousands of
    /// activations. Picked disjointly from `sac_other_filter`, so a Bayou can't
    /// pay both.
    #[serde(default)]
    pub sac_other_second: Option<(SelectionRequirement, u32)>,
    /// CR 602.5b — "Sacrifice a red creature, a green creature, and a white
    /// creature" (the Heralds of Alara): one distinct permanent per filter, so
    /// a gold creature pays for whichever leaves the rest payable.
    #[serde(default)]
    pub sac_other_each: Vec<SelectionRequirement>,
    /// "Sacrifice all [filter] you control" as an activation cost (Tomb of
    /// Urami's "Sacrifice all lands you control"). Paid alongside
    /// `sac_other_filter`; the source itself is included when it matches.
    #[serde(default)]
    pub sac_all_matching_cost: Option<SelectionRequirement>,
    /// "…and any number of [filter] you control" as an activation cost
    /// (Sword of the Ages). A hand-paying activator picks the subset via a
    /// `ChooseCards` modal (zero is legal); everything else sacrifices every
    /// candidate, which is the shape's only sensible auto-line. Feeds the
    /// same `Value::Sacrificed{Count,TotalPower}` batch as `sac_other_filter`.
    #[serde(default)]
    pub sac_any_number_filter: Option<SelectionRequirement>,
    /// Caps `sac_any_number_filter` — "Sacrifice up to three permanents"
    /// (Baba Lysaga, Night Witch). The auto-line then sacrifices a full batch
    /// of distinct-card-type permanents or nothing (its payoff reads
    /// `Value::CardTypesAmongCostSacrificed`).
    #[serde(default)]
    pub sac_any_number_max: Option<u32>,
    /// When true, `sac_other_filter`'s count is the activation's X value
    /// ("Sacrifice X [filter]:" costs — Lonis, Genetics Expert). The X is
    /// threaded to the effect as `Value::XFromCost`.
    #[serde(default)]
    pub sac_other_x: bool,
    /// Tap an untapped other permanent matching the filter (CR 602.5b;
    /// Opposition: "Tap an untapped creature you control: …"). The auto-picker
    /// takes the lowest-power match; rejected with
    /// `GameError::SelectionRequirementViolated` when nothing matches.
    #[serde(default)]
    pub tap_other_filter: Option<SelectionRequirement>,
    /// "Tap an untapped [X] you control" with no "other" (Patron Wizard): the
    /// source may pay `tap_other_filter` itself (no {T}, so summoning sickness
    /// doesn't stop it, CR 302.6). The auto-pick takes it only when nothing
    /// else matches.
    #[serde(default)]
    pub tap_other_may_be_source: bool,
    /// What `tap_other_filter` taps is noted on the source for the turn
    /// (`Selector::TappedToPayForSourceThisTurn`).
    #[serde(default)]
    pub remembers_tapped: bool,
    /// Optional cost: tap *N* untapped, different permanents the activator
    /// controls matching this filter (CR 602.5b "Tap N untapped … you
    /// control:" costs — Heritage Druid's "Tap three untapped Elves you
    /// control: Add {G}{G}{G}."). The count-bearing sibling of
    /// `tap_other_filter`; rejected when fewer than `u32` untapped matches
    /// exist. Auto-picks the lowest-power matches. Defaults to None.
    #[serde(default)]
    pub tap_n_filter: Option<(SelectionRequirement, u32)>,
    /// "Tap X untapped [`tap_n_filter`] you control:" — the count is the
    /// activation's X; with no X given, X is the target permanent's power,
    /// the least that makes a "power X or less" target legal (Aryel).
    #[serde(default)]
    pub tap_n_x: bool,
    /// The `tap_n_filter` picks must all share a creature type — "tap two
    /// untapped creatures you control that share a creature type" (Weight of
    /// Conscience). Changelings share every type.
    #[serde(default)]
    pub tap_n_share_creature_type: bool,
    /// "Tap any number of untapped [`tap_n_filter`] you control with total
    /// power N or greater:" (Mossbridge Troll): the count is ignored; the
    /// highest-power matches other than the source are tapped until their
    /// power reaches N.
    #[serde(default)]
    pub tap_total_power: Option<u32>,
    /// Return another permanent matching the filter to its owner's hand (CR
    /// 602.5b; Quirion Ranger: "Return a Forest you control …"). The
    /// auto-picker takes the lowest-power match (or first matching
    /// noncreature); rejected with `GameError::SelectionRequirementViolated`
    /// when nothing matches. Timed like `sac_cost`.
    #[serde(default)]
    pub bounce_other_filter: Option<(SelectionRequirement, u32)>,
    /// Activated from the controller's hand rather than the battlefield. Pairs
    /// with `exile_self_cost` for "Exile this card from your hand:" (Elvish
    /// Spirit Guide). Tap costs are illegal from hand and rejected.
    #[serde(default)]
    pub from_hand: bool,
    /// {E} (energy) cost (CR 107.16): the activator must have this many energy
    /// counters, spent up front like the mana / life pre-pay (Aether Hub).
    #[serde(default)]
    pub energy_cost: u32,
    /// Optional cost: pay `X` energy, where `X` is the activation's chosen
    /// `x_value` (CR 107.16 + a variable cost). The target filter reads the
    /// same `X` via `ManaValueExactlyXFromCost`, so "Pay X {E}: return a
    /// creature card with mana value X" (Chthonian Nightmare) is one field
    /// plus that filter. Mutually exclusive with a fixed `energy_cost`.
    #[serde(default)]
    pub energy_x_cost: bool,
    /// Discard `count` cards matching the filter (CR 602.5b "Discard a [filter]
    /// card:"; Fauna Shaman). Timed like `sac_cost`; the auto-picker takes the
    /// lowest-CMC match; rejected with
    /// `GameError::SelectionRequirementViolated` when nothing matches.
    #[serde(default)]
    pub discard_cost: Option<(SelectionRequirement, u32)>,
    /// "Mill N cards:" as a cost (CR 701.13, 602.5b) — The Warring Triad.
    /// Unpayable with fewer than N cards in the library (CR 701.13b).
    #[serde(default)]
    pub mill_cost: u32,
    /// When set with `discard_cost`, the discarded cards must all share a
    /// name (Sphinx of the Chimes — "Discard two nonland cards with the same
    /// name:"). The pre-flight picks a name with enough matching copies.
    #[serde(default)]
    pub discard_cost_same_name: bool,
    /// When set with `discard_cost`, the discarded cards must all have
    /// different names (Ormos — "Discard three cards with different names:").
    #[serde(default)]
    pub discard_cost_distinct_names: bool,
    /// When set with `discard_cost`, the discard is at RANDOM rather than the
    /// controller's choice (Pyromancy's "{3}, Discard a card at random:").
    #[serde(default)]
    pub discard_cost_random: bool,
    /// With `discard_cost`, discard X cards, X the activation's chosen X
    /// (`Value::XFromCost` in the effect), instead of the fixed count — Gix,
    /// Yawgmoth Praetor's "Discard X cards:" (CR 107.3).
    #[serde(default)]
    pub discard_cost_x: bool,
    /// When set with `discard_cost`, the discarded card's mana value must equal
    /// the target's — the linked-X shape of "Discard a card with mana value X:
    /// Counter target spell with mana value X" (Kozilek, the Great Distortion).
    /// The pre-flight narrows the hand to that mana value, so an activation
    /// with no matching card is rejected.
    #[serde(default)]
    pub discard_cost_matches_target_mv: bool,
    /// "Discard your hand" as an activation cost (Diamond Lion / Lion's Eye
    /// Diamond). The whole hand is discarded, firing discard triggers.
    #[serde(default)]
    pub discard_hand_cost: bool,
    /// Process (Battle for Zendikar) as an activation cost: "Put `N` cards an
    /// opponent owns from exile into that player's graveyard:". Unlike
    /// `Effect::Process` (a resolution-time "you may"), this gates activation —
    /// with too few eligible exile cards the ability can't be activated at all.
    /// Cryptic Cruiser, Oracle of Dust, Void Attendant.
    #[serde(default)]
    pub process_cost: Option<u32>,
    /// "Put a [filter] card exiled with [this] into its owner's graveyard:"
    /// as an activation cost (Shelob, Dread Weaver, CR 602.2b): with no such
    /// card the ability can't be activated. The least valuable one goes.
    #[serde(default)]
    pub exiled_with_self_to_graveyard_cost: Option<crate::card::SelectionRequirement>,
    /// "{N} less to activate for each `counter_type` counter on permanents
    /// matching the filter" (Deepwood Denizen — {1} less per +1/+1 counter
    /// on creatures you control). Generic-only reduction.
    #[serde(default)]
    pub cost_reduction_per_counter: Option<(crate::card::CounterType, SelectionRequirement)>,
    /// Remove `count` counters of the kind from the source (CR 602.5b; Walking
    /// Ballista). A real cost, not an effect, so each activation must pay from
    /// the counters present when it's announced. Timed like `sac_cost`;
    /// rejected with `GameError::SelectionRequirementViolated` when the source
    /// is short.
    #[serde(default)]
    pub remove_counter_cost: Option<(crate::card::CounterType, u32)>,
    /// CR 122.1b + 602.5b — "Remove a [keyword] counter from this:" (Myojin
    /// of Cryptic Dreams' indestructible counter). Gated and paid like
    /// `remove_counter_cost`, off the source's keyword counters.
    #[serde(default)]
    pub remove_keyword_counter_cost: Option<crate::card::Keyword>,
    /// Optional cost: "Remove all [kind] counters from this:" (Essence
    /// Bottle). At least one counter is required; the tally paid is stamped on
    /// the state for `Value::CountersRemovedAsCost` to read at resolution.
    #[serde(default)]
    pub remove_all_counters_cost: Option<crate::card::CounterType>,
    /// `remove_all_counters_cost` comes off the attachment that grants the
    /// ability to its host, not the host (Hankyu's aim counters).
    #[serde(default)]
    pub counters_from_attachment: bool,
    /// Optional cost: tap `count` untapped permanents matching the filter
    /// (Lullmage Mentor's "Tap seven untapped Merfolk you control:"). The
    /// source itself is eligible when it matches. Rejected before any other
    /// payment when too few untapped matches exist; the auto-picker taps the
    /// lowest-impact ones. Defaults to None.
    #[serde(default)]
    pub tap_permanents_cost: Option<(SelectionRequirement, u32)>,
    /// Optional cost: return the source to its owner's hand (Magosi, the
    /// Waterveil's "…, Remove an eon counter from this land and return it to
    /// its owner's hand:"). Applied alongside `sac_cost`, after tap/mana/
    /// counter payments and before the effect resolves. Defaults to false.
    #[serde(default)]
    pub bounce_self_cost: bool,
    /// "Remove X [kind] counters from this creature:" (Arcbound Javelineer).
    /// X comes from the activation's `x_value`; the pre-flight gate requires
    /// that many counters, and the body reads `Value::XFromCost`.
    #[serde(default)]
    pub remove_counter_x: Option<crate::card::CounterType>,
    /// "[Cost], Roll a dN:" (CR 602.2b) — the die is rolled as the ability
    /// is activated, its result the ability's X (`Value::XFromCost`), so it is
    /// known while the ability waits on the stack (Clay Golem). 0 = none.
    #[serde(default)]
    pub roll_die_cost: u8,
    /// Remove N counters of the kind (`None` = any mix, Tekuthal) from among
    /// matching permanents the activator controls (CR 602.5b; Hopeful
    /// Initiate). Unlike `remove_counter_cost`, any mix of permanents may pay.
    /// Rejected when too few are available; the auto-picker drains the
    /// lowest-value permanents first.
    #[serde(default)]
    pub remove_counter_among_filter:
        Option<(Option<crate::card::CounterType>, u32, SelectionRequirement)>,
    /// Variable sibling of `remove_counter_among_filter`: remove `x_value`
    /// counters of the named kind (`None` = any kinds — Moxite Refinery) from
    /// among permanents matching the filter the activator controls ("Remove one or more +1/+1 counters from among
    /// creatures you control:" — Ooze Flux). The body reads the count via
    /// `Value::XFromCost`. Rejected when fewer than X (or fewer than one) are
    /// available; the auto-picker drains lowest-value permanents first.
    #[serde(default)]
    pub remove_counter_among_x: Option<(Option<crate::card::CounterType>, SelectionRequirement)>,
    /// With `remove_counter_among_x`: all X come off ONE matching permanent
    /// ("Remove X counters from an artifact or creature you control" — Moxite
    /// Refinery), not from among several.
    #[serde(default)]
    pub remove_counter_among_x_one: bool,
    /// Kind-restricted sibling of `remove_counter_among_filter`: remove `count`
    /// counters of any of the listed kinds from among matching permanents you
    /// control ("Remove a +1/+1 counter or a charge counter from a permanent
    /// you control" — Ion Storm).
    #[serde(default)]
    pub remove_counter_among_kinds:
        Option<(Vec<crate::card::CounterType>, u32, SelectionRequirement)>,
    /// With `remove_counter_among_filter`: "… from a permanent you control
    /// **or suspended card you own**" (Rift Elemental) — time counters on the
    /// activator's suspended cards in exile count and pay too, drained first
    /// (`game/suspended_counter_cost.rs`; the last one casts the card).
    #[serde(default)]
    pub remove_counter_among_or_suspended: bool,
    /// Return the source to its owner's hand as part of the cost (CR 602.5b;
    /// Grinning Ignus). Timed like `sac_cost`.
    #[serde(default)]
    pub return_self_cost: bool,
    /// "Put this on the bottom of its owner's library:" as a cost (CR 602.5b —
    /// Timestream Navigator). Paid with `return_self_cost`'s timing.
    #[serde(default)]
    pub bottom_self_cost: bool,
    /// CR 602.5 — "Only your opponents may activate this ability." When true,
    /// the source permanent's controller is barred from activating it; only an
    /// opponent (a player not on the controller's team) may. Powers Detention
    /// Vortex's `{3}: Destroy this Aura` escape clause. Defaults to false.
    #[serde(default)]
    pub opponents_only: bool,
    /// CR 113.3d — "Any player may activate this ability." The permanent's
    /// controller has no monopoly on it; costs are paid by (and the effect
    /// resolves for) whoever activates. Damping Engine's sacrifice-to-ignore.
    /// Defaults to false.
    #[serde(default)]
    pub any_player: bool,
    /// Discard the source from hand as part of the cost (CR 602.5b "Discard
    /// this card:"; Elemental Masterpiece). Pairs with `from_hand`; the discard
    /// fires `CardDiscarded` and is timed like `exile_self_cost`.
    #[serde(default)]
    pub discard_self_cost: bool,
    /// CR 602.5b — "Put a card from your hand on top of your library:" as an
    /// activation cost (Hidden Retreat). Gated on a non-empty hand; the
    /// lowest-mana-value card is auto-picked, like `discard_cost`.
    #[serde(default)]
    pub put_hand_on_library_cost: bool,
    /// CR 702.177 — Exhaust: this activated ability can be activated only
    /// once (per game, not per turn). Tracked per-permanent-instance in
    /// `CardInstance.exhausted_abilities`, which — unlike `once_per_turn_used`
    /// — is never cleared at turn start. Defaults to false.
    #[serde(default)]
    pub exhaust: bool,
    /// "Activate only once." A plain once-per-game gate (Possessed Goat) that
    /// reuses `exhausted_abilities` bookkeeping like `exhaust` but is *not* the
    /// Exhaust keyword — it fires no `AbilityActivatedWith(Exhaust)` event. Defaults
    /// to false.
    #[serde(default)]
    pub activate_once: bool,
    /// CR 702.193 — Power-up: "activate only once" (the `activate_once`
    /// bookkeeping), and if the source entered this turn the cost is reduced
    /// by its mana cost, colored pips matching colored (CR 702.193b).
    #[serde(default)]
    pub power_up: bool,
    /// Craft (CR 702.167) — exile `count` other matching objects from your
    /// permanents and/or graveyard as an additional cost. Pairs with
    /// `Effect::ExileSelfReturnTransformed` and `sorcery_speed`. The
    /// auto-picker exiles graveyard cards first, then the lowest-power
    /// permanents. Count 0 is "craft with one or more": every matching
    /// graveyard card, else one permanent.
    #[serde(default)]
    pub craft_exile_cost: Option<(SelectionRequirement, u32)>,
    /// "Craft with N **or more**" (The Enigma Jewel): N is a floor, and the
    /// auto-picker exiles every matching graveyard card past it.
    #[serde(default)]
    pub craft_or_more: bool,
    /// CR 702.167a — "Craft with a Dinosaur, a Merfolk, a Pirate, and a
    /// Vampire": one distinct object per requirement, each from among
    /// permanents you control and/or cards in your graveyard (Throne of the
    /// Grim Captain). Matched by `game/craft_each.rs`; paid and linked exactly
    /// like `craft_exile_cost`'s picks. Empty for every other ability.
    #[serde(default)]
    pub craft_exile_each: Vec<SelectionRequirement>,
    /// CR 702.167a — "Craft with two that share a card type" (Eye of Ojer
    /// Taq): this many objects sharing a card type, from among other
    /// permanents you control and/or cards in your graveyard
    /// (`game/craft_each.rs`), paid and linked like `craft_exile_cost`'s.
    #[serde(default)]
    pub craft_exile_sharing_type: Option<u32>,
    /// CR 701.67 — Waterbend N as part of this ability's cost ("Waterbend {N}:
    /// …"). The N generic lives in `mana_cost`; this flag marks the ability so
    /// activation accepts waterbend helpers (tap an untapped artifact/creature
    /// you control to pay {1} of the generic, clamped to the generic total).
    /// Defaults to false.
    #[serde(default)]
    pub waterbend: bool,
    /// CR 702.51 — convoke on the *ability*: "for each mana in this ability's
    /// activation cost, you may tap an untapped creature you control rather
    /// than pay that mana" (Heirloom Epic). Shares waterbend's helper slot on
    /// `GameAction::ActivateAbilityWaterbend`, but only creatures qualify.
    #[serde(default)]
    pub convoke: bool,
    /// CR 701.59 — "Collect evidence N" as part of this ability's cost
    /// ("{T}, Collect evidence N: …"). Exiles the cheapest set of graveyard
    /// cards whose total mana value is ≥ N and emits `EvidenceCollected`.
    /// Pre-flight-gated on `graveyard_can_collect_evidence`; paid after
    /// tap/mana/life succeed but before the effect resolves. Powers Forensic
    /// Researcher's tap-untap sibling. Defaults to None.
    #[serde(default)]
    pub collect_evidence_cost: Option<u32>,
    /// CR 701.61 — "Forage" as part of this ability's cost (Camellia): exile
    /// three cards from your graveyard or sacrifice a Food.
    #[serde(default)]
    pub forage_cost: bool,
    /// Exile a spell you control matching the filter from the stack (CR 602.5b;
    /// Nivmagus Elemental); it won't resolve. The auto-picker takes the most
    /// recently cast match; rejected with
    /// `GameError::SelectionRequirementViolated` when none matches.
    #[serde(default)]
    pub exile_spell_cost: Option<SelectionRequirement>,
    /// Optional cost: put `u32` counters of the given kind on the source
    /// ("Put a verse counter on this:" — Yisan, the Wanderer Bard). Paid
    /// before the effect goes on the stack, so a body reading
    /// `Value::CountersOn { This, kind }` sees the new total.
    #[serde(default)]
    pub add_counter_cost: Option<(crate::card::CounterType, u32)>,
    /// CR 701.68 — "Blight N" as an activation cost: put N -1/-1 counters
    /// on a creature you control (Dawnhand Dissident). 0 = none. Paid with
    /// the other non-mana costs (`game/blight_cost.rs`).
    #[serde(default)]
    pub blight_cost: u32,
    /// "Blight X" (Blighted Nightmare): X is the activation's, at most the
    /// greatest toughness you could put it on.
    #[serde(default)]
    pub blight_x: bool,
    /// CR 701.43a — "Exert this creature" as an activation cost (Angel of
    /// Condemnation): it won't untap during its controller's next untap step.
    /// Always payable (CR 701.43b), and paid even if the ability fizzles.
    #[serde(default)]
    pub exert_cost: bool,
    /// CR 602.5b — "Exile the top N cards of your library:" as an activation
    /// cost (Arc-Slogger). Gated on the library holding that many; paid after
    /// tap/mana but before the effect resolves.
    #[serde(default)]
    pub exile_top_cost: u32,
    /// CR 602.5b — "Exile a [filter] you control:" as an activation cost
    /// (Food Chain). The battlefield sibling of `exile_other_filter`; the
    /// exiled permanent's mana value is stamped for `Value::ExiledForCostManaValue`.
    #[serde(default)]
    pub exile_permanent_cost: Option<(SelectionRequirement, u32)>,
    /// "Exile one or more other [filter] you control with total mana value X:
    /// return target … card with mana value X or less" (Fabrication Foundry).
    /// `exile_permanent_cost`'s count is then ignored: the cost exiles at least
    /// one match whose mana values sum to at least the slot-0 target's (the
    /// activator names X; the auto-pick is the cheapest cover). No target, or
    /// too little mana value on board, rejects the activation.
    #[serde(default)]
    pub exile_permanent_cost_covers_target_mv: bool,
    /// CR 107.3 — a generic cost whose amount is defined by the game state
    /// rather than chosen ("{X}, {T}: … X is the number of cards in an
    /// opponent's hand" — Bargaining Table). Added to the printed generic at
    /// activation time; the body reads the same amount via `Value::XFromCost`.
    #[serde(default)]
    pub generic_cost_value: Option<Value>,
}

impl ActivatedAbility {
    /// CR 702.84 — `shortcut::unearth`'s shape.
    pub fn is_unearth(&self) -> bool {
        self.from_graveyard
            && matches!(&self.effect, Effect::Seq(v)
                if v.iter().any(|e| matches!(e, Effect::ExileIfLeavesBattlefield { what: Selector::This })))
    }

    /// CR 702.128a / 702.129a — the shape `shortcut::embalm` / `eternalize`
    /// build: exile this card from your graveyard for a Zombie token copy of
    /// it with no mana cost.
    /// CR 702.142a — boast: once each turn, only if this attacked this turn
    /// (the `shortcut::boast` shape).
    pub fn is_boast(&self) -> bool {
        self.once_per_turn && matches!(self.condition, Some(Predicate::SourceAttackedThisTurn))
    }

    /// CR 702.107a — outlast: "[cost], {T}: put a +1/+1 counter on this.
    /// Activate only as a sorcery".
    pub fn is_outlast(&self) -> bool {
        self.tap_cost
            && self.sorcery_speed
            && matches!(
                self.effect,
                Effect::AddCounter {
                    what: Selector::This,
                    kind: crate::card::CounterType::PlusOnePlusOne,
                    amount: Value::Const(1),
                }
            )
    }

    pub fn is_embalm_like(&self) -> bool {
        self.from_graveyard
            && self.exile_self_cost
            && matches!(
                &self.effect,
                Effect::CreateTokenCopyOf { source: Selector::This, no_mana_cost: true, extra_creature_types, .. }
                    if extra_creature_types.contains(&crate::card::CreatureType::Zombie)
            )
    }

    /// True when activating this costs and restricts nothing — every field but
    /// the body sits at its default, so it can be re-activated without bound.
    /// Read by the CR 104.4b mandatory-loop watchdog. Deliberately conservative:
    /// any cost, gate or per-turn cap makes it non-free, which at worst means a
    /// loop goes undetected.
    pub fn is_free(&self) -> bool {
        // Cheap veto before the exhaustive comparison, which deep-clones
        // `self` — an `Effect` plus a `ManaCost`, several filters and an
        // `Option<Predicate>` — on a path both loop watchdogs take per
        // activation. Every field named here is at its `Default` in a free
        // ability, so a non-default one is a `false` the full check would
        // reach anyway: this only short-circuits, it never decides.
        if self.tap_cost
            || self.untap_self_cost
            || self.sac_cost
            || self.sorcery_speed
            || self.once_per_turn
            || self.life_cost > 0
            || self.energy_cost > 0
            || !self.mana_cost.symbols.is_empty()
            || self.condition.is_some()
        {
            return false;
        }
        let mut probe = self.clone();
        probe.effect = Self::default().effect;
        probe == Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoyaltyAbility {
    pub loyalty_cost: i32,
    pub effect: Effect,
    /// Variable `-X` loyalty ability (CR 606.5): the player picks X (0..=current
    /// loyalty) on activation, loyalty drops by X, and the body reads X via
    /// `Value::XFromCost`. `loyalty_cost` is ignored when set. — Kasmina.
    #[serde(default)]
    pub x_cost: bool,
    /// CR 602.5b — "Activate only if …": checked as the ability is
    /// activated, before any loyalty is paid (Jace, Reality Sculptor's 0 with
    /// twenty-five loyalty among your Jaces).
    #[serde(default)]
    pub condition: Option<Predicate>,
}

/// The cards a `StaticEffect::GainKeywordsOfCards` reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeywordDonors {
    /// Cards exiled with the source (Death-Mask Duplicant).
    ExiledWithSource,
    /// Creature cards exiled with the source (Soulflayer).
    CreatureCardsExiledWithSource,
    /// Creature cards in any graveyard (Cairn Wanderer).
    CreatureCardsInGraveyards,
    /// Exiled creature cards with a counter of this kind (Rayami's blood).
    ExiledCreatureCardsWithCounter(CounterType),
}

/// The cards a Rulebreaker commander lets its deck hold whatever their color
/// identity (`StaticEffect::RulebreakerAnyColorIdentity`); basic land cards
/// always come along.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RulebreakerCards {
    /// Creature cards with mana value `n` or greater (Maular, the Next
    /// Evolution).
    CreaturesWithManaValueAtLeast(u32),
    /// Creature cards with power `n` or greater (Hadran, Naya Sunseeder).
    CreaturesWithPowerAtLeast(i32),
    /// Instant and sorcery cards (Daxiver, Izzet Electromancer).
    InstantsAndSorceries,
    /// Legendary permanent cards (Arvad of the Weatherlight).
    LegendaryPermanents,
    /// Cards of this creature type, changelings included (Seluma's Angels).
    OfCreatureType(crate::card::CreatureType),
    /// Artifact creature and Equipment cards (The Everforger).
    ArtifactCreaturesAndEquipment,
    /// Aura cards (The Unluckiest Planeswalker).
    Auras,
    /// Land cards (Grizzlegom, Hurloon Hero: "can have any land cards").
    Lands,
    /// Every card (The Paradise Bird).
    Any,
    /// Cards that can create a token of this name (The Waffle Restaurant's Food).
    CreatingToken(String),
}

/// Where [`Effect::SettleUncast`](super::Effect::SettleUncast) puts a card
/// nobody cast.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UncastDest {
    /// The bottom of its library.
    Bottom,
    /// Its owner's hand.
    Hand,
    Exile,
    /// A copy of a card, off the stack: it ceases to exist (CR 704.5e).
    Cease,
    /// It stays, and `player` draws a card.
    StayAndDraw,
}

/// The keywords whose "at the beginning of …" half is a trigger on their own
/// permanent ([`Effect::KeywordTick`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum KeywordTick {
    /// CR 702.32a — a fade counter off, or sacrifice it.
    Fading,
    /// CR 702.63a — a time counter off.
    Vanishing,
    /// CR 702.176a — a time counter off, in the end step.
    Impending,
    /// CR 702.24a — an age counter on, then pay or sacrifice.
    CumulativeUpkeep(crate::card::CumulativeUpkeepCost),
    /// CR 702.30a — pay or sacrifice; `None` is echo—discard a card.
    Echo(Option<crate::mana::ManaCost>),
    /// CR 720.3a — a Case's "To solve".
    SolveCase,
    /// CR 310.12b — a defeated Siege: exile it, then you may cast it transformed.
    SiegeDefeated,
    /// CR 702.50a — copy the controller's `n`-th epic spell, sourceless.
    Epic(u32),
    /// CR 729.1 — the rad counters' trigger, sourceless.
    Radiation,
    /// "When you cast this spell, copy it" (storm, replicate, conspire, casualty …)
    /// `times`; `loyalty` is Ob Nixilis's casualty rewrite of the copy.
    CastCopies { times: u32, loyalty: Option<u32> },
    /// An exiled card's own "at the beginning of your upkeep, remove a counter":
    /// All Hallow's Eve (scream), Ertai's Meddling (delay), Uvilda (hone).
    ExiledCounter(crate::card::CounterType),
}
