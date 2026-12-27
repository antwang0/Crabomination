//! Query / targeting methods on [`Effect`]: target requirements, per-slot
//! target filters, friendly/graveyard target hints, and short-text
//! rendering. Split out of `effect.rs` (no behavior change).

use super::*;

/// Implicit creature restriction for a bare `Selector::Target(n)` on a
/// creature-only pump: you can't give +3/+3 to (or set the base P/T of) a land,
/// so cast-time legality and the auto-targeter reject non-creatures.
/// (`TargetFiltered` selectors carry their own stricter filter;
/// `BecomeCreature` deliberately targets non-creatures and is excluded.)
static IMPLICIT_CREATURE_TARGET: SelectionRequirement = SelectionRequirement::Creature;

/// Chef's Kiss, a variant of its own: "target spell that targets only a single permanent or player".
static SINGLE_TARGET_SPELL: SelectionRequirement = SelectionRequirement::SpellTargetsSinglePermanentOrPlayer;

/// Earthbend (CR 701.66a) targets "a land you control" — surfaced for the
/// auto-targeter / cast-time legality. Built lazily since `.and()` boxes.
static EARTHBEND_TARGET: std::sync::LazyLock<SelectionRequirement> =
    std::sync::LazyLock::new(|| {
        SelectionRequirement::Land.and(SelectionRequirement::ControlledByYou)
    });

/// Finale of Promise — slot 0 (instant) / slot 1 (sorcery), each a graveyard
/// card of mana value X or less. Built lazily since `.and()` boxes.
static FINALE_INSTANT_SLOT: std::sync::LazyLock<SelectionRequirement> =
    std::sync::LazyLock::new(|| {
        SelectionRequirement::HasCardType(crate::card::CardType::Instant)
            .and(SelectionRequirement::InYourGraveyard)
            .and(SelectionRequirement::ManaValueAtMostXFromCost)
    });
static FINALE_SORCERY_SLOT: std::sync::LazyLock<SelectionRequirement> =
    std::sync::LazyLock::new(|| {
        SelectionRequirement::HasCardType(crate::card::CardType::Sorcery)
            .and(SelectionRequirement::InYourGraveyard)
            .and(SelectionRequirement::ManaValueAtMostXFromCost)
    });

/// Player restriction synthesized for the player slot referenced by a
/// `Selector::ControlledBy { who: PlayerRef::Target(n) }` — the spell targets
/// a player and then acts on the permanents that player controls (Sleep).
static IMPLICIT_PLAYER_TARGET: SelectionRequirement = SelectionRequirement::Player;

/// Player restriction synthesized for an `Effect::GainControl { to: Target(n) }`
/// recipient. Handing control to a *target* player is always handing it to an
/// opponent (Wishclaw Talisman, Risky Move); "you" is spelled `to: None`.
static IMPLICIT_OPPONENT_TARGET: SelectionRequirement = SelectionRequirement::OpponentPlayer;

/// `Some(&Player)` when `what` is `ControlledBy { who: Target(n) }` for `slot`.
fn implicit_player_for_slot(what: &Selector, slot: u8) -> Option<&'static SelectionRequirement> {
    matches!(
        what,
        Selector::ControlledBy { who: PlayerRef::Target(n), .. }
            | Selector::OwnedBy { who: PlayerRef::Target(n), .. } if *n == slot
    )
    .then_some(&IMPLICIT_PLAYER_TARGET)
}

/// Slot-agnostic sibling of [`implicit_player_for_slot`] for the primary
/// target filter ("tap all lands target player controls" — Mistbind Clique).
fn implicit_player_if_controlled_by_target(
    what: &Selector,
) -> Option<&'static SelectionRequirement> {
    matches!(
        what,
        Selector::ControlledBy { who: PlayerRef::Target(_), .. }
            | Selector::OwnedBy { who: PlayerRef::Target(_), .. }
    )
    .then_some(&IMPLICIT_PLAYER_TARGET)
}

/// `Some(&Player)` when a `Value` reads something about a **target player**
/// and the body names that slot nowhere a `Selector` walk can see it —
/// Officious Interrogation counts what "target player" controls, Jeska's Will
/// reads "target opponent"'s hand size, Tithe compares their land count. Both
/// target walkers descend `Selector`s, not `Value`s, so without this the slot
/// has no filter at all and the enumerator offers the whole board.
fn implicit_player_in_value(v: &Value) -> Option<&'static SelectionRequirement> {
    match v {
        Value::HandSizeOf(who) => implicit_player_if_bare_player_ref(who),
        Value::CountMatching { sel, .. } => match &**sel {
            Selector::ControlledBy { who, .. } | Selector::CardsInZone { who, .. } => {
                implicit_player_if_bare_player_ref(who)
            }
            _ => None,
        },
        Value::Sum(vs) => vs.iter().find_map(implicit_player_in_value),
        _ => None,
    }
}

/// [`implicit_player_in_value`] through a mana payload — Jeska's Will adds
/// `{R}` per card in *target opponent's* hand, and that `Value` is the only
/// place its slot is named.
fn implicit_player_in_payload(p: &ManaPayload) -> Option<&'static SelectionRequirement> {
    match p {
        ManaPayload::Colorless(v)
        | ManaPayload::OfColor(_, v)
        | ManaPayload::AnyOneColor(v)
        | ManaPayload::AnyColors(v)
        | ManaPayload::DifferentColors(v) => implicit_player_in_value(v),
        _ => None,
    }
}

/// [`implicit_player_in_value`] through a condition — Tithe's slot is named
/// only inside its `If`'s `Predicate::ValueAtLeast`.
fn implicit_player_in_predicate(p: &Predicate) -> Option<&'static SelectionRequirement> {
    match p {
        Predicate::ValueAtLeast(a, b) => {
            implicit_player_in_value(a).or_else(|| implicit_player_in_value(b))
        }
        Predicate::All(ps) | Predicate::Any(ps) => {
            ps.iter().find_map(implicit_player_in_predicate)
        }
        Predicate::Not(inner) => implicit_player_in_predicate(inner),
        _ => None,
    }
}

/// CR 115.4's narrower cousin: "target player or planeswalker" — the recipient
/// set of a damage effect that cannot hit a creature (Flaming Gambit).
static IMPLICIT_PLAYER_OR_PLANESWALKER: std::sync::LazyLock<SelectionRequirement> =
    std::sync::LazyLock::new(|| {
        SelectionRequirement::Player.or(SelectionRequirement::Planeswalker)
    });

/// `Some(&Player)` for a field the effect reads as a player whose selector is a
/// bare numbered target (`Discard { who: Target(0) }`, "target player discards
/// a card"); the caller's arm supplies the "it's a player" half. Without it
/// both target walkers fall back to `SelectionRequirement::Any`, and Disrupting
/// Scepter offered every permanent — a pick the `PlayerRef` can't resolve, so
/// the ability did nothing.
fn implicit_player_if_bare_player_field(who: &Selector) -> Option<&'static SelectionRequirement> {
    matches!(who, Selector::Target(_) | Selector::Player(PlayerRef::Target(_)))
        .then_some(&IMPLICIT_PLAYER_TARGET)
}

/// Slot-keyed sibling of [`implicit_player_if_bare_player_target`].
fn implicit_player_for_bare_player_slot(
    what: &Selector,
    slot: u8,
) -> Option<&'static SelectionRequirement> {
    matches!(what, Selector::Player(PlayerRef::Target(n)) if *n == slot)
        .then_some(&IMPLICIT_PLAYER_TARGET)
}

/// Every node of a `Selector` a target can hide in: inner selectors, the
/// player it reads, a counted value. One exhaustive list for two readers,
/// `requires_target`'s census and `target_filter_for_slot`'s filter walk, which
/// drifted twice: the filter walk missed `CardsInZone` / `TopOfLibrary` (Mudhole
/// aimed at a land), and the census missed `CreaturesBlockedByThisTurn` and
/// `GreatestManaValueControlledMatching`, so the bot cast Glyph of Doom and
/// Juxtapose with no target (CR 115.1). A new variant stops compiling here.
struct SelectorParts<'a> {
    sels: [Option<&'a Selector>; 2],
    who: Option<&'a PlayerRef>,
    val: Option<&'a Value>,
}
fn selector_parts(s: &Selector) -> SelectorParts<'_> {
    use Selector as S;
    let (mut sels, mut who, mut val) = ([None, None], None, None);
    match s {
        S::RandomOf(i)
        | S::CreaturesInCombatWith(i)
        | S::CreaturesBlockedByThisTurn(i)
        | S::BlockPartnersThisTurn(i)
        | S::LastDamagerOf(i)
        | S::RadianceGroup { subject: i }
        | S::OtherCreaturesControlledByControllerOf(i)
        | S::AttachedTo(i)
        | S::SoulbondPartnerOf(i)
        | S::AttachedToMe(i)
        | S::BandedWith(i)
        | S::SharingNameWith(i)
        | S::SharingColorWith(i)
        | S::SharingCreatureTypeWith(i)
        | S::MatchingAmong { inner: i, .. } => sels[0] = Some(&**i),
        S::Both(a, b) | S::Except(a, b) => sels = [Some(&**a), Some(&**b)],
        S::PowerAbove { inner, than: count }
        | S::Take { inner, count }
        | S::TakeRandom { inner, count }
        | S::TakeLast { inner, count }
        | S::TakeGreatestPower { inner, count }
        | S::TakeGreatestManaValue { inner, count } => {
            sels[0] = Some(&**inner);
            val = Some(&**count);
        }
        S::GreatestPowerTopN { count, .. } => val = Some(count),
        S::TopOfLibrary { who: w, count }
        | S::BottomOfLibrary { who: w, count }
        | S::TopOfLibraryUntilMvAtLeast { who: w, threshold: count } => {
            who = Some(w);
            val = Some(count);
        }
        S::CardsInZone { who: w, .. }
        | S::ControlledBy { who: w, .. }
        | S::OwnedBy { who: w, .. }
        | S::GreatestManaValueControlledMatching { who: w, .. }
        | S::RingBearerOf(w)
        | S::Player(w) => who = Some(w),
        // Leaves: a target itself (the callers' own arm), or no node at all.
        S::Target(_)
        | S::TargetFiltered { .. }
        | S::This
        | S::You
        | S::TriggerBatch
        | S::BoundTriggerBatch
        | S::AllTargets
        | S::TargetsFrom(_)
        | S::TriggerSource
        | S::ChosenPermanentOfSource
        | S::CostTappedPermanentOfSource
        | S::BlockedAttacker
        | S::AttackedBySource
        | S::AttackedByTriggerSource
        | S::BlockingCreatures
        | S::CreaturesBlockingTriggerSource
        | S::CreatorOfSource
        | S::CardsYouOwn(_)
        | S::TokensCreatedBySource
        | S::FirstNamedAlphabetically(_)
        | S::CreaturesBlockedBySourceThisCombat
        | S::CreaturesThatSaddledSource
        | S::CardExiledWithSource
        | S::ExiledForCost
        | S::SoulbondPartner
        | S::LastCardYouDrew
        | S::LastCreatedToken
        | S::AmassedArmy
        | S::LastRevealedCard
        | S::LastCreatedTokens
        | S::TappedToPayForSourceThisTurn
        | S::ProliferatedThisResolution
        | S::CreaturesThatConvokedSource
        | S::PlayersControlling(_)
        | S::OnePerDistinctName(_)
        | S::LastMoved
        | S::CreaturesInChosenSector
        | S::SacrificedCard
        | S::CostExiledCards
        | S::SacrificedThisResolution { .. }
        | S::DamagedBySourceThisGame
        | S::OpponentsCombatDamagedByOwnName
        | S::CastSpellTarget(_)
        | S::AllCastSpellTargets
        | S::NewestCopyYouCast
        | S::EachMatching { .. }
        | S::EachPermanent(_)
        | S::EachPermanentExceptTargets(_)
        | S::EachPermanentExceptLastCreated(_)
        | S::GreatestPowerYouControl
        | S::GreatestPowerControlledMatching(_)
        | S::GreatestToughnessYouControl
        | S::AttachmentGranting
        | S::RandomOfARandomGraveyard(_)
        | S::ChosenCardInHand(_)
        | S::RandomAmong(_)
        | S::DiscardedThisResolution { .. }
        | S::ExiledThisResolution { .. }
        | S::DamagedThisResolution { .. }
        | S::DestroyedThisResolution { .. }
        | S::AssimilatedBySource
        | S::SeparatedPile { .. }
        | S::ExactObjects(_)
        | S::None => {}
    }
    SelectorParts { sels, who, val }
}

/// Every node of a `Value` a target can hide in — the [`selector_parts`] of
/// values, one exhaustive list for `requires_target`'s census and the slot-filter
/// walk (`val_find` read `TotalCountersOn` and the census didn't; the census read
/// `MarkedDamageOn` and `val_find` didn't). A new variant stops compiling here.
#[derive(Default)]
struct ValueParts<'a> {
    sel: Option<&'a Selector>,
    who: Option<&'a PlayerRef>,
    vals: [Option<&'a Value>; 3],
    list: &'a [Value],
    pred: Option<&'a Predicate>,
}
fn value_parts(v: &Value) -> ValueParts<'_> {
    use Value as V;
    let mut p = ValueParts::default();
    match v {
        V::GreatestManaValueInExile
        | V::ArtifactsToGraveyardFromBattlefieldThisTurn
        | V::PermanentsPutIntoGraveyardThisTurn
        | V::Const(_)
        | V::PartyCount
        | V::DevotionToHybrid
        | V::LongestManaCurve
        | V::LowestLifeTotal
        | V::LowestOpponentLife
        | V::MostControlledByAnOpponent(_)
        | V::HighestLifeTotal
        | V::OpponentsWithHandSizeAtMost(_)
        | V::OpponentsBelowHalfStartingLife
        | V::SourceActivationsThisTurn
        | V::SourceResolutionsThisTurn
        | V::OpponentsWithHandSizeAtLeast(_)
        | V::PlayersWithGreaterTally(_)
        | V::PlayersWithFewerTally(_)
        | V::OpponentCount
        | V::PlayersWithLandsAtLeastMore(_)
        | V::DamageDealtToSourceThisTurn
        | V::DamageToSourceThisTurnFromOthersNamedSame
        | V::CreaturesDiedThisResolution
        | V::CastSpellTargetsMatching(_)
        | V::LastDiscardedCardTypes
        | V::LastDiscardedManaValue
        | V::CastDiscardedManaValue
        | V::LastRevealedManaValue
        | V::GreatestSameStoredResult
        | V::CardTypesInAllGraveyards
        | V::SpellsCastThisTurnTotal
        | V::PileOrGuessEffectsThisTurn
        | V::GreatestManaValueNotedForSource
        | V::OpponentsAttackedThisCombat
        | V::OpponentsYouAttackedThisCombat
        | V::OpponentsAttackedThisTurn
        | V::TurnNumber
        | V::DraftNoteNumber { .. }
        | V::CardsInAllGraveyardsMatching { .. }
        | V::CardsInOpponentsGraveyardsMatching { .. }
        | V::MaxGraveyardSize
        | V::GraveyardsWithAtLeast(_)
        | V::XFromCost
        | V::StormCount
        | V::DungeonsCompleted
        | V::ControllerExperience
        | V::MutateCount
        | V::DevotionTo(_)
        | V::LargestCreatureTypeCount
        | V::CreatureTypesInPlay
        | V::CreaturesShorterThanSource
        | V::DistinctCreatureTypesAmongYourCreatures
        | V::DistinctCreatureTypesAmongYourNonBorgCreatures
        | V::DistinctCreatureTypesAmongYourOtherNonBorgCreatures
        | V::GreatestCardsDrawnThisTurnByAnOpponent
        | V::ExcessDamageDealtThisResolution
        | V::FaceDownCreatures
        | V::DamageDealtThisResolution
        | V::CounteredSpellManaSpent
        | V::CounteredSpellManaValue
        | V::StartingLifeTotal
        | V::ChosenNumber
        | V::ChosenNumberOfSource
        | V::EmergeSacrificedToughness
        | V::NonlandCardsExiledThisEffect
        | V::SourceCastManaOfColor(_)
        | V::DevouredMatching(_)
        | V::RevealedForCostPower
        | V::RevealedForCostManaValue
        | V::SacrificedPower
        | V::CountersRemovedThisEffect
        | V::CountersRemovedAsCost
        | V::SacrificedTotalPower
        | V::SacrificedCount
        | V::CardTypesAmongCostSacrificed
        | V::CommandersSacrificedThisResolution
        | V::TappedForCostPower
        | V::ChosenForCostPower | V::ChosenForCostPowerOr(_)
        | V::TreasureManaSpentToActivate
        | V::TimesPaidThisEffect
        | V::SacrificedToughness
        | V::SacrificedManaValue
        | V::ExiledForCostManaValue
        | V::CardsNamedLikeSourceInAllGraveyards
        | V::NoncreatureSubtypesInAllGraveyards
        | V::CardsNamedLikeTriggerSpellInAllGraveyards
        | V::CardsDiscardedThisEffect
        | V::CardsDrawnThisEffect
        | V::LastExiledManaValue
        | V::LastExiledPower
        | V::PermanentsReturnedThisEffect
        | V::PermanentsTappedThisEffect
        | V::CardsRevealedThisEffect
        | V::SurveilKeptOnTopThisEffect
        | V::DiscoveredManaValue
        | V::LandCardsRevealedThisEffect
        | V::ParleyGreatestManaValue
        | V::EnergyPaidThisEffect
        | V::MaxCardsDiscardedThisEffectByAnyPlayer
        | V::CreatureCardsDiscardedThisEffect
        | V::GreatestDiscardedManaValueThisEffect
        | V::CreatureCardsMilledThisEffect
        | V::CardsMilledThisEffectMatching { .. }
        | V::DistinctManaValuesInExileWithCounter { .. }
        | V::DistinctManaValuesAmongControlledNonland
        | V::GreatestPowerControlledAndGraveyard
        | V::ColorsAmongYoursAndSpellsCastThisTurn
        | V::CardTypesAmongSpellsCastThisTurn
        | V::ConvergedValue
        | V::DistinctColorsSpent
        | V::ArtifactManaSpentToCastSource
        | V::CreatureManaSpentToCastTriggerSource
        | V::DesertManaSpentToCastSource
        | V::CaveManaSpentToCastSource
        | V::MostCardsInAnOpponentsGraveyard { .. }
        | V::SnowManaSpentToCastSource
        | V::TreasureManaSpentToCastSource
        | V::SquadCount
        | V::TimesKicked
        | V::CastSpellTimesKicked
        | V::CastSpellPipsOf(_)
        | V::CastSpellManaSpent
        | V::DistinctCardTypesExiledWith
        | V::DistinctManaValuesExiledWith
        | V::CardsExiledWithSourceCount
        | V::UntappedLandsActivePlayerHadAtTurnStart
        | V::DistinctPowerYouControl
        | V::TotalToughnessControlled
        | V::TotalPowerControlled
        | V::SourceCrewerCount
        | V::DistinctNamesControlledMatching(_)
        | V::DistinctlyNamedGatesControlled
        | V::DifferentlyNamedCreatureTokensControlled
        | V::OozesInExileAndGraveyard
        | V::CardsDrawnThisTurnByOpponents
        | V::OtherCreaturesOfTypeEnteredThisTurn(_)
        | V::LastRollFaceCount(_)
        | V::CountersAmongPlayers
        | V::OpponentsWhoLostLifeThisTurn
        | V::OpponentsDealtDamageThisTurn
        | V::PlayersWhoLostLifeThisTurn
        | V::PlayerCount
        | V::TimesDescendedThisTurn
        | V::GreatestSharedCreatureTypeCount
        | V::TriggerEventAmount
        | V::TriggerManaProduced
        | V::AurasYouControlledOnDyingSubject
        | V::AttachmentsOnDyingSubject { .. }
        | V::CardsExiledWithSourceMatching(_)
        | V::LastDieRoll
        | V::LastRollDistinctResults
        | V::LastRollSpread
        | V::LastRollDice
        | V::LifeGainEventsThisTurn
        | V::DistinctManaValuesPlayedThisTurn
        | V::CreaturesDiedThisTurnTotal
        | V::ControllerCreaturesDiedThisTurn
        | V::GreatestDamageFromOneSourceThisTurn
        | V::DamageDealtBySourceThisTurn
        | V::GreatestSacrificedPowerThisResolution
        | V::CreatureDeathsThisTurnMatching { .. }
        | V::CreatureDeathsThisTurnTotalPower { .. }
        | V::ZuberasDiedThisTurnTotal
        | V::PermanentsDestroyedThisResolution
        | V::PlayersWithPermanentsDestroyedThisResolution
        | V::NonartifactCreaturesDestroyedThisResolution
        | V::SameNamedInAllGraveyards
        | V::RememberedAmountOfSource
        | V::SourceIntensity
        | V::TimesSourceAttackedThisGame
        | V::StartingDeckSizeOf(_)
        | V::NoncreatureSpellsSinceLastTurn(_)
        | V::LifeGainedThisGame(_)
        | V::TurnsBegunSinceForetold
        | V::SpellsCastFromOutsideDeck(_)
        | V::NameStickerUniqueVowels
        | V::DistinctDungeonsCompleted => {}
        V::Sum(l0) => { p.list = l0.as_slice(); }
        V::OneIf(p0) => { p.pred = Some(&**p0); }
        V::CountOf(s0)
        | V::IntensityOf(s0)
        | V::CountMatching { sel: s0, .. }
        | V::TotalManaValueOf(s0)
        | V::PowerOf(s0)
        | V::BasePowerOf(s0)
        | V::BlockersOf(s0)
        | V::StickersOn(s0, _)
        | V::GenericManaIn(s0)
        | V::TypeLineWords(s0)
        | V::CreaturesBlockedBy(s0)
        | V::ToughnessOf(s0)
        | V::BaseToughnessOf(s0)
        | V::MarkedDamageOn(s0)
        | V::DamageDealtThisTurnTo(s0)
        | V::ExcessDamageDealtThisTurnTo(s0)
        | V::ModesChosenOf(s0)
        | V::TypeLineCountOf(s0)
        | V::CardTypesAmong(s0)
        | V::OpponentsControllingAnyOf(s0)
        | V::GreatestPowerAmongCards(s0)
        | V::GreatestPowerOrToughnessAmong(s0)
        | V::CountersOn { what: s0, .. }
        | V::TotalCountersOn { what: s0 }
        | V::CommanderCastsOf(s0)
        | V::ManaValueOf(s0)
        | V::WordsInNameOf(s0)
        | V::TotalToxicOf(s0)
        | V::MostWordsInNameAmong(s0)
        | V::UniqueVowelsInNameOf(s0)
        | V::PickedLettersInNameOf(s0)
        | V::ManaSymbolsIn { what: s0, .. }
        | V::HighestManaValueAmong(s0)
        | V::ColorCountOf(s0)
        | V::NotedCreatureTypesOf(s0)
        | V::DistinctColorsAmong(s0)
        | V::DistinctPlaneswalkerTypesAmong(s0)
        | V::CreaturesSharingTypeWith(s0)
        | V::LoyaltyOf(s0)
        | V::AttachmentsOn { what: s0, .. } => { p.sel = Some(&**s0); }
        V::NonNeg(v0)
        | V::DivDown(v0, _)
        | V::HalvedRoundUp(v0)
        | V::RootUp(v0)
        | V::HalvedRoundDown(v0)
        | V::Negate(v0)
        | V::AsTriggered(v0)
        | V::Pow2(v0)
        | V::HalfDown(v0)
        | V::CastCounterRemovalOr(v0) => { p.vals[0] = Some(&**v0); }
        V::HalfLibrarySizeRoundedUp(w0)
        | V::HalfLifeRoundedUp(w0)
        | V::DistinctTwoColorPairsControlled(w0)
        | V::GreatestManaValueInGraveyard(w0)
        | V::GreatestManaValueAmongPermanents(w0)
        | V::LifeOf(w0)
        | V::PlayerSpeed(w0)
        | V::LifeAtTurnStart(w0)
        | V::HandSizeOf(w0)
        | V::UnspentManaOf(w0)
        | V::UnlockedDoorsControlled(w0)
        | V::CreaturesExiledFromControlThisTurn(w0)
        | V::LifeGainedThisTurn(w0)
        | V::DilemmasFacedThisTurn(w0)
        | V::ReturnedToHandThisTurn(w0)
        | V::LifeLostThisTurn(w0)
        | V::TotalLifeLostThisTurn(w0)
        | V::PlusOneCountersPutOnYourCreaturesThisTurn(w0)
        | V::PlusOneCounterOnYourPermanentThisTurn(w0)
        | V::LandYouControlledDiedThisTurn(w0)
        | V::EnergyOf(w0)
        | V::EnergySpentThisTurn(w0)
        | V::DamageTakenThisTurn(w0)
        | V::MostDamageTakenThisTurn(w0)
        | V::DiceRolledThisTurn(w0)
        | V::PlayersWhoRolledThisTurn(w0, _)
        | V::AttractionsVisitedThisTurn(w0)
        | V::AttachedToPlayerMatching { who: w0, .. }
        | V::NoncombatDamageTakenThisTurn(w0)
        | V::RedNoncombatDamageDealtThisTurn(w0)
        | V::CombatDamageTakenThisTurn(w0)
        | V::PlayersDealtCombatDamageThisTurn(w0)
        | V::PlayersDealtCombatDamageThisTurnBy { who: w0, .. }
        | V::CardsInExileOwnedBy(w0)
        | V::CardsInExileOwnedMatching { who: w0, .. }
        | V::CardTypesInGraveyard(w0)
        | V::PermanentTypesInGraveyard(w0)
        | V::CardTypesAmongPermanentsAndGraveyard(w0)
        | V::CardsDiscardedThisTurn(w0)
        | V::CardsPutIntoGraveyardThisTurn(w0)
        | V::CardsPutIntoGraveyardNotFromBattlefieldThisTurn(w0)
        | V::CreatureCardsPutIntoGraveyardThisTurn(w0)
        | V::DistinctManaCostsInGraveyard(w0)
        | V::CardsPutIntoGraveyardFromHandOrLibraryThisTurn(w0)
        | V::NoncreatureSpellsCastThisTurn(w0)
        | V::SpellsCastThisTurn(w0)
        | V::HistoricSpellsCastThisTurn(w0)
        | V::OtherSpellsCastThisTurn(w0)
        | V::SpellsOfColorCastThisTurn(w0, _)
        | V::InstantsOrSorceriesCastThisTurn(w0)
        | V::InstantsCastThisTurn(w0)
        | V::DamageToPlayerBySourceThisTurn(w0)
        | V::TotalManaValueOfOtherSpellsCastThisTurn(w0)
        | V::GreatestInstantOrSorceryManaValueCastThisTurn(w0)
        | V::CreaturesAttackedWithThisTurn(w0)
        | V::CreaturesAttackingPlayer(w0)
        | V::AttackersOfPlayerMatching { who: w0, .. }
        | V::EquipsActivatedThisTurn(w0)
        | V::TurnsBegunBy(w0)
        | V::GraveyardSizeOf(w0)
        | V::GreatestGraveyardSizeAmong(w0)
        | V::SmallestHandSizeAmong(w0)
        | V::CardsInGraveyardMatching { who: w0, .. }
        | V::CardsInHandMatching { who: w0, .. }
        | V::LibrarySizeOf(w0)
        | V::ForetoldCardsOwnedInExile(w0)
        | V::SacrificedThisResolutionBy { who: w0, .. }
        | V::NonlandCardsDiscardedThisEffectBy(w0)
        | V::DistinctManaValuesInGraveyard(w0)
        | V::DistinctManaValuesInHand(w0)
        | V::DistinctManaValuesInGraveyardMatching { who: w0, .. }
        | V::CommanderCastsFromCommandZone(w0)
        | V::HighestCommanderTax(w0)
        | V::GreatestPowerControlled { who: w0 }
        | V::GreatestPowerControlledLookBack { who: w0 }
        | V::CommandersColorIdentityCount(w0)
        | V::GreatestCommanderManaValue(w0)
        | V::CreaturesThatCombatDamagedAPlayerThisTurn(w0)
        | V::DistinctTypesInGraveyard { who: w0 }
        | V::ArtifactDamageToPlayerThisTurn { who: w0 }
        | V::HalfGreatestSorceryDamageThisTurn { who: w0 }
        | V::CounterKindsAmong { who: w0, .. }
        | V::CardsDrawnThisTurn(w0)
        | V::CluesSacrificedThisTurn(w0)
        | V::FoodsSacrificedThisTurn(w0)
        | V::CardsDrawnThisStep(w0)
        | V::LandsPlayedThisTurn(w0)
        | V::LandsEnteredThisTurn(w0)
        | V::ArtifactsEnteredThisTurn(w0)
        | V::TokensCreatedThisTurn(w0)
        | V::TreasuresCreatedThisTurn(w0)
        | V::CardsCycledThisTurn(w0)
        | V::MountsVehiclesEnteredThisTurn(w0)
        | V::EquipmentSpacecraftEnteredThisTurn(w0)
        | V::NontokenCreaturesEnteredThisTurn(w0)
        | V::CreaturesEnteredThisTurn(w0)
        | V::DistinctPowersAmongCreaturesControlled(w0)
        | V::PoisonCountersOf(w0)
        | V::ContractCountersOf(w0)
        | V::PoisonCountersAmong(w0)
        | V::RadCountersAmong(w0)
        | V::PlayersWithPoisonAtLeast { who: w0, .. }
        | V::MulticoloredSpellsCastThisTurn(w0)
        | V::GreatestToxicAmongControlled(w0)
        | V::GraveyardSizeBeforeDeaths(w0)
        | V::PermanentCountControlledBy(w0)
        | V::PermanentCountControlledByMatching(w0, _)
        | V::PlayersIn(w0)
        | V::CreatureCountControlledBy(w0)
        | V::NonbasicLandCountControlledBy(w0)
        | V::SpellsCastNotFromHandThisTurn(w0)
        | V::CreaturesDiedThisTurn(w0)
        | V::CreaturesLeftBattlefieldThisTurn(w0)
        | V::PermanentsSacrificedThisTurn(w0)
        | V::ArtifactsOrCreaturesSacrificedThisTurn(w0)
        | V::CardTypesSacrificedThisTurn(w0)
        | V::CreaturesDestroyedThisResolutionControlledBy(w0)
        | V::NontokenCreaturesDestroyedThisResolutionControlledBy(w0)
        | V::PermanentsDestroyedThisResolutionControlledBy(w0)
        | V::PermanentsDestroyedThisResolutionControlledByOrToken(w0)
        | V::SnowPermanentCountControlledBy(w0)
        | V::DomainCount(w0)
        | V::GreatestCommanderManaValueInPlayOrCommandZone(w0)
        | V::CardsPutIntoGraveyardFromLibraryThisTurn(w0) => { p.who = Some(w0); }
        V::Diff(v0, v1)
        | V::DivDownBy(v0, v1)
        | V::Times(v0, v1)
        | V::Min(v0, v1)
        | V::Max(v0, v1) => { p.vals[0] = Some(&**v0); p.vals[1] = Some(&**v1); }
        V::DistinctTypesInTopOfLibrary { who: w0, count: v0 } => { p.who = Some(w0); p.vals[0] = Some(&**v0); }
        V::IfPred { pred: p0, then: v0, else_: v1 } => { p.pred = Some(&**p0); p.vals[0] = Some(&**v0); p.vals[1] = Some(&**v1); }
        V::IfAtLeast { value: v0, then: v1, else_: v2, .. } => { p.vals[0] = Some(&**v0); p.vals[1] = Some(&**v1); p.vals[2] = Some(&**v2); }
    }
    p
}

/// The `Selector` a [`PlayerRef`] reads a player out of, if any — the inverse
/// of [`selector_player_ref`], one list for `requires_target`'s census and both
/// filter walks. For "the owner of X" and the like the target is X's;
/// `EachPlayerExceptControllerOf`, `CombatDamagerController` and
/// `LastDamagerControllerOf` were once in none of the three, so a
/// `Selector::Target` under them read as untargeted (latent; see
/// `audit_target_fields`). Exhaustive on purpose: a new `PlayerRef` carrying a
/// `Selector` stops compiling here.
fn player_ref_selector(p: &PlayerRef) -> Option<&Selector> {
    match p {
        PlayerRef::OwnerOf(s)
        | PlayerRef::ControllerOf(s)
        | PlayerRef::EachPlayerExceptControllerOf(s)
        | PlayerRef::CombatDamagerController(s)
        | PlayerRef::DefendingPlayerOf(s)
        | PlayerRef::LastDamagerControllerOf(s) => Some(s),
        // A filter, not a selector — it cannot hold a target.
        PlayerRef::MostControlledMatching(_)
        | PlayerRef::EachWithFewestControlled(_)
        | PlayerRef::EachWithMostControlled(_)
        // A nested ref, peeled by the callers that recurse.
        | PlayerRef::OpponentOf(_)
        | PlayerRef::Target(_)
        | PlayerRef::CounteredSpellController
        | PlayerRef::LastRedSpellDamagerOfYou
        | PlayerRef::AcceptingPlayer
        | PlayerRef::AssisterOfTriggerSpell
        | PlayerRef::CurrentVoter
        | PlayerRef::You
        | PlayerRef::EachOpponent
        | PlayerRef::EachPlayer
        | PlayerRef::EachTeammate
        | PlayerRef::EachPlayerWithoutMaxSpeed
        | PlayerRef::ActivePlayer
        | PlayerRef::PlayerWithMostLife
        | PlayerRef::OwnerOfMoved
        | PlayerRef::EnchantedPlayer
        | PlayerRef::EachOpponentExceptTriggerer
        | PlayerRef::Triggerer
        | PlayerRef::TriggerEventPlayer
        | PlayerRef::Seat(_)
        | PlayerRef::DefendingPlayer
        | PlayerRef::LowestLife
        | PlayerRef::HighestLife
        | PlayerRef::HighestLifeOpponent
        | PlayerRef::MostCardsInHand
        | PlayerRef::MostCreatures
        | PlayerRef::ChosenPlayerOfSource
        | PlayerRef::EachPlayerSourceAttackedThisTurn
        | PlayerRef::EachPlayerYouAreAttacking
        | PlayerRef::RandomOpponent
        | PlayerRef::OpponentToYourLeft
        | PlayerRef::RandomOtherOpponentThanEnchanted
        | PlayerRef::RandomPlayer
        | PlayerRef::PlayerToYourRight
        | PlayerRef::HostileOpponent
        | PlayerRef::PlayerOfYourChoice
        | PlayerRef::OpponentsWhoVotedDifferently
        | PlayerRef::OpponentsWhoVotedTheSame => None,
    }
}

/// `Some(&Player)` when a bare `PlayerRef::Target(n)` fills `slot` — effects
/// that target a player directly through a `PlayerRef` field
/// (`ExilePlayerGraveyard`, `ExileHand`, `DiscardUnlessKind`).
fn implicit_player_for_ref_slot(
    who: &PlayerRef,
    slot: u8,
) -> Option<&'static SelectionRequirement> {
    matches!(who, PlayerRef::Target(n) if *n == slot).then_some(&IMPLICIT_PLAYER_TARGET)
}

/// Slot-agnostic sibling of [`implicit_player_for_ref_slot`]: `Some(&Player)`
/// when a `PlayerRef` field is itself the target ("target player creates a
/// token").
fn implicit_player_if_bare_player_ref(who: &PlayerRef) -> Option<&'static SelectionRequirement> {
    matches!(who, PlayerRef::Target(_)).then_some(&IMPLICIT_PLAYER_TARGET)
}

/// `Some(&Creature)` when `what` is any bare numbered target (slot-agnostic —
/// used for the "primary" target filter).
fn implicit_creature_if_bare_target(what: &Selector) -> Option<&'static SelectionRequirement> {
    matches!(what, Selector::Target(_)).then_some(&IMPLICIT_CREATURE_TARGET)
}

/// `Some(&Creature)` when `what` is the bare numbered target for `slot`.
fn implicit_creature_for_slot(what: &Selector, slot: u8) -> Option<&'static SelectionRequirement> {
    matches!(what, Selector::Target(n) if *n == slot).then_some(&IMPLICIT_CREATURE_TARGET)
}

/// CR 115.4 "any target" — a creature, a planeswalker, a battle or a player.
/// The catalog writes Lightning Bolt as `DealDamage { to: Selector::Target(0)
/// }` with no filter, and the walkers' filterless fallback `Any` matches a land
/// (Banefire listed the opponent's Forest). Only those four kinds can be dealt
/// damage, so this is a damage slot's fallback.
static IMPLICIT_ANY_TARGET: std::sync::LazyLock<SelectionRequirement> =
    std::sync::LazyLock::new(|| {
        SelectionRequirement::Creature
            .or(SelectionRequirement::Planeswalker)
            .or(SelectionRequirement::HasCardType(crate::card::CardType::Battle))
            .or(SelectionRequirement::Player)
    });

/// `Some(&any target)` when `what` is a bare numbered target — the damage
/// family's implicit filter, the same shape as
/// [`implicit_creature_if_bare_target`] for the pump family.
fn implicit_any_target_if_bare(what: &Selector) -> Option<&'static SelectionRequirement> {
    matches!(what, Selector::Target(_)).then_some(&*IMPLICIT_ANY_TARGET)
}

/// "a creature card", "an artifact card", "a card", of a filter's noun.
fn a_card(noun: &str) -> String {
    let noun = noun.trim_end_matches("card").trim_end();
    let an = if noun.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" };
    if noun.is_empty() { "a card".into() } else { format!("{an} {noun} card") }
}

/// "target creature gains flying until end of turn"; "can't block" isn't gained.
fn gains(who: &str, keywords: &[crate::card::Keyword], until: &str) -> String {
    let words: Vec<String> = keywords.iter().map(|k| k.words()).collect();
    match words.as_slice() {
        [one] if one == "unblockable" => format!("{who} can't be blocked{}", until.replace(" until end of turn", " this turn")),
        [one] if one.starts_with("cant ") => format!("{who} can't {}{}", &one[5..], until.replace(" until end of turn", " this turn")),
        [one] if one.starts_with("must ") || one.starts_with("can't ") => format!("{who} {one}{until}"),
        _ => format!("{who} gains {}{until}", words.join(", ")),
    }
}

impl Effect {
    /// Narrow the slot of every "return target card to the battlefield" here to
    /// the card `id` (an Aura spell's target, handed to its enters trigger).
    pub fn aim_returns_at(&mut self, id: crate::card::CardId) {
        match self {
            Effect::Seq(steps) => steps.iter_mut().for_each(|e| e.aim_returns_at(id)),
            Effect::If { then, else_, .. } => {
                then.aim_returns_at(id);
                else_.aim_returns_at(id);
            }
            Effect::Move { what: Selector::TargetFiltered { filter, .. }, to: ZoneDest::Battlefield { .. } } => {
                *filter = filter.clone().and(SelectionRequirement::IsObject(id));
            }
            _ => {}
        }
    }

    /// True when the effect copies a target spell (Reverberate, Twincast,
    /// Tempt with Mayhem's tempting offer) — the first step decides.
    pub fn copies_target_spell(&self) -> bool {
        match self {
            Effect::CopySpell { .. }
            | Effect::CopySpellMayChooseTargets { .. }
            | Effect::CopySpellForPlayer { .. }
            | Effect::CopySpellWithRiders { .. } => true,
            Effect::TemptingOffer { body, .. } | Effect::CopiesAreColor { body, .. } => body.copies_target_spell(),
            // Increasing Vengeance copies once or twice by where it was cast.
            Effect::If { then, else_, .. } => then.copies_target_spell() && else_.copies_target_spell(),
            // Wild Ricochet retargets the spell before it copies it.
            Effect::Seq(v) => match v.as_slice() {
                [Effect::ChooseNewTargetsForSpell { .. }, copy, ..] => copy.copies_target_spell(),
                _ => v.first().is_some_and(Effect::copies_target_spell),
            },
            _ => false,
        }
    }


    /// CR 702.165a — a backup ability's effect ([`TriggeredAbility::is_backup`] for the ability itself): +1/+1 counters on target creature, then nothing but grants
    /// to that creature until end of turn (`shortcut::backup_with`'s shape, read rather than tagged).
    pub fn is_backup(&self) -> bool {
        use crate::card::CounterType;
        use crate::card::SelectionRequirement as R;
        let slot = |s: &Selector| matches!(s, Selector::TargetFiltered { slot: 0, filter: R::Creature });
        let Effect::Seq(steps) = self else { return false };
        // A card that adds a grant of its own kind wraps the shape (Voldaren Thrillseeker).
        if let [inner @ Effect::Seq(_), Effect::If { .. }] = &steps[..] {
            return inner.is_backup();
        }
        let Some((Effect::AddCounter { what, kind: CounterType::PlusOnePlusOne, .. }, grants)) = steps.split_first()
        else {
            return false;
        };
        slot(what)
            && grants.iter().all(|e| match e {
                Effect::GrantKeyword { what, duration: Duration::EndOfTurn, .. } => slot(what),
                Effect::If { cond: Predicate::EntityMatches { filter, .. }, .. } => {
                    *filter == R::OtherThanSource
                }
                _ => false,
            })
    }

    /// True if this effect is an *adapt* effect (CR 702.108) — the
    /// counter-check shape produced by `shortcut::adapt`: "if this creature
    /// has no +1/+1 counters, put N +1/+1 counters on it." Recognizes the
    /// bare effect and the same shape as the head of a `Seq` (adapt cards that
    /// bundle a rider). Used to flag `AbilityActivated` events as adapt-ability
    /// activations without tagging every adapt card by hand.
    pub fn is_adapt(&self) -> bool {
        use crate::card::{CounterType, SelectionRequirement};
        match self {
            Effect::Adapt { .. } => true,
            Effect::If { cond, then, .. } => {
                let counter_check = matches!(
                    cond,
                    Predicate::Not(inner) if matches!(
                        &**inner,
                        Predicate::EntityMatches {
                            what: Selector::This,
                            filter: SelectionRequirement::WithCounter(CounterType::PlusOnePlusOne),
                        }
                    )
                );
                let adds_counter = matches!(
                    &**then,
                    Effect::AddCounter {
                        what: Selector::This,
                        kind: CounterType::PlusOnePlusOne,
                        ..
                    }
                );
                counter_check && adds_counter
            }
            Effect::Seq(effects) => effects.first().is_some_and(Effect::is_adapt),
            _ => false,
        }
    }

    pub fn seq(effects: Vec<Effect>) -> Self {
        if effects.is_empty() {
            Effect::Noop
        } else if effects.len() == 1 {
            effects.into_iter().next().unwrap()
        } else {
            Effect::Seq(effects)
        }
    }

    /// True if `pred` holds for this effect or any effect nested in it
    /// (depth-first over `for_each_inner`).
    pub fn any_nested(&self, pred: &impl Fn(&Effect) -> bool) -> bool {
        if pred(self) {
            return true;
        }
        let mut hit = false;
        self.for_each_inner(&mut |e| {
            if !hit && e.any_nested(pred) {
                hit = true;
            }
        });
        hit
    }

    /// The first `Some` `pred` answers for this effect or any effect nested in
    /// it (depth-first over `for_each_inner`) — `any_nested` that returns.
    pub fn find_nested<'a, T>(&'a self, pred: &impl Fn(&'a Effect) -> Option<T>) -> Option<T> {
        if let Some(t) = pred(self) {
            return Some(t);
        }
        let mut hit = None;
        self.for_each_inner(&mut |e| {
            if hit.is_none() {
                hit = e.find_nested(pred);
            }
        });
        hit
    }

    /// Every `Effect` nested directly inside this one, in declaration order:
    /// the one recursion the target walkers used to hand-write.
    /// `requires_target` is exhaustive, but the others end in `_ => …` and
    /// named only some wrappers, so an unnamed wrapper silently answered the
    /// fallback for its whole subtree (shipped as card bugs three times;
    /// ENGINE_BACKLOG's "the gate's own wrappers"). One arm per wrapper here,
    /// so a new wrapper is one edit and forgetting it breaks every walker
    /// together.
    /// `core_rules::target_walkers::the_shared_recursion_names_every_effect_wrapper`
    /// checks it against `effect.rs` with the same extraction as
    /// `scripts/audit_target_walkers.py`.
    ///
    /// The lifetime is explicit so `primary_target_filter` can return a
    /// reference borrowed from the tree. Bodies are yielded unconditionally: a
    /// caller that must not descend into a resolution-time body (`Reflexive`,
    /// `ReflexiveTrigger` — CR 603.7, targets chosen when they resolve) says so
    /// itself.
    pub fn for_each_inner<'a>(&'a self, f: &mut impl FnMut(&'a Effect)) {
        match self {
            Effect::Seq(v)
            | Effect::SlotGroups(v)
            | Effect::ChooseMode(v)
            | Effect::ChooseModeAtRandom(v)
            | Effect::ChooseDistinctPlayers(v)
            | Effect::AsEntersChooseMode(v) => {
                for e in v {
                    f(e);
                }
            }
            Effect::EachPlayerVotesForAPlayer { on_opponent, on_you } => {
                f(on_opponent);
                f(on_you);
            }
            Effect::FriendOrFoe { friend, foe } => {
                f(friend);
                f(foe);
            }
            Effect::GuessTopCardKind { right, wrong } => {
                f(right);
                f(wrong);
            }
            Effect::SecretCouncilPlayerVote { per_vote, unvoted } => {
                f(per_vote);
                f(unvoted);
            }
            Effect::SecretCouncilPermanentVote { per_vote, .. } => f(per_vote),
            Effect::EnlistThen { then } => f(then),
            Effect::WhenWinsFight { body, .. } => f(body),
            Effect::StakeLife { won, .. } => f(won),
            Effect::BlightThen { then, .. } => f(then),
            Effect::IfCountersPut { body, then, .. } => {
                f(body);
                f(then);
            }
            Effect::ReattachPlayerAurasToOpponents { then: Some(then), .. } => f(then),
            // Magar's puppet's on-hit body runs later, under the puppet.
            Effect::PutFaceDownAsNotedSpell { on_hit, .. } => f(on_hit),
            Effect::AsSubjectsAbility(e) => f(e),
            Effect::LookPickToHand(lp) => {
                if let Some(e) = lp.then_if_picked.as_deref() {
                    f(e);
                }
                if let Some(e) = lp.then_if_not_picked.as_deref() {
                    f(e);
                }
            }
            Effect::GuessManaValueAgainstValue { otherwise, .. } => f(otherwise),
            Effect::RemoveCountersFromAmongThen { then, .. }
            | Effect::RemoveAnyCounterFromAmongThen { then, .. } => f(then),
            Effect::SecretCouncilPermanentVoteMost { on_most, on_none, .. } => {
                f(on_most);
                f(on_none);
            }
            Effect::PutAuraFromHandAttachedTo { else_: Some(e), .. } => f(e),
            Effect::TemptingOffer { body, declined } => {
                f(body);
                if let Some(d) = declined {
                    f(d);
                }
            }
            Effect::If { then, else_, .. }
            | Effect::IfRevealFromHand { then, else_, .. }
            | Effect::LookTopMayBottomAllElse { then, else_, .. } => {
                f(then);
                f(else_);
            }
            Effect::ForEach { body, .. }
            | Effect::ForEachChosen { body, .. }
            | Effect::WatchCombatDamageUntilYourNextTurn { body, .. }
            | Effect::Repeat { body, .. }
            | Effect::RepeatWhileClashWon { body }
            | Effect::RepeatWhileMay { body, .. }
            | Effect::RepeatWhile { body, .. }
            | Effect::EachPlayerDoes { body, .. }
            | Effect::MayDo { body, .. }
            | Effect::RevealTopNamedToHandElse { miss: body, .. }
            | Effect::NameCardThenExileFromZones { per_hand_card: body, .. }
            | Effect::ExileNamesakes { per_hand_card: body, .. }
            | Effect::IfTriggerDamageNoncombat { body }
            | Effect::MayDoBy { body, .. }
            | Effect::MayPayX { body, .. } | Effect::MayPayXTimes { body, .. } | Effect::MayPayXPlus { body, .. } | Effect::MayPayXOfColor { body, .. } | Effect::MayPayXUpTo { body, .. }
            | Effect::MayPayGenericUpTo { body, .. }
            | Effect::MayPayRepeatedly { body, .. }
            | Effect::Reflexive { body, .. }
            | Effect::ForEachOpponent { body, .. }
            | Effect::JoinForces { body, .. }
            | Effect::ReplaceYourNextDrawThisTurn { body, .. }
            | Effect::AtNextEndStep { body, .. }
            | Effect::AtEndOfCombat { body, .. }
            | Effect::AtYourNextUpkeep { body, .. }
            | Effect::AtNextTurnsUpkeep { body, .. }
            | Effect::MayExileSelfThen { body, .. }
            | Effect::HauntCreature { body, .. }
            | Effect::ChooseSector { body, .. }
            | Effect::MayRepeat { body, .. }
            | Effect::OnEachSpellYouCastUntilEndOfYourNextTurn { body, .. }
            | Effect::ReflexiveTrigger { body, .. }
            | Effect::EachPushesTrigger { body, .. }
            | Effect::CapTargetsAtX { body, .. }
            | Effect::TargetsExactlyX { body, .. }
            | Effect::CapTargetsAt { body, .. }
            | Effect::DamageThisWayExiles { body }
            | Effect::ForEachOpponentTarget { body }
            | Effect::ForEachPlayerTarget { body }
            | Effect::BindTargetSlot { body, .. }
            | Effect::BindTargetObjects { body, .. }
            | Effect::OverTriggerBatch { body, .. }
            | Effect::BindScratch { body, .. }
            | Effect::PickLetterThen { then: body, .. }
            | Effect::WithRandomOpponent { body }
            | Effect::WithRandomPlayer { body }
            | Effect::IgnoreAllButHighestRoll { roll: body, .. }
            | Effect::OptionalTargets { body, .. }
            | Effect::WithX { body, .. }
            | Effect::TapAnyNumberThen { body, .. }
            | Effect::OathCatchUp { body, .. }
            | Effect::OnAttackedUntilYourNextTurn { body, .. }
            | Effect::OnMatchingAttacksThisTurn { body, .. }
            | Effect::OnMatchingBlocksThisTurn { body, .. }
            | Effect::WithSacrificedPt { body, .. }
            | Effect::WithTappedPower { body, .. }
            | Effect::WithTreasureManaSpent { body, .. }
            | Effect::WithCountersRemovedAsCost { body, .. }
            | Effect::WithTriggerBatch { body, .. }
            | Effect::WithPaidCosts { body, .. }
            | Effect::WithCastDiscards { body, .. }
            | Effect::WithRevealedForCost { body, .. }
            | Effect::WithDiscardedForCost { body, .. }
            | Effect::IfDiscardedForCost { then: body, .. }
            | Effect::ExileFaceDown { body }
            | Effect::MayPickFromHand { body }
            | Effect::CopiesAreColor { body, .. }
            | Effect::Investigate { body }
            | Effect::OneSearch { body, .. }
            | Effect::DelayUntil { body, .. }
            | Effect::DelayUntilWithCapture { body, .. }
            | Effect::WhenTargetDiesThisTurn { body, .. }
            | Effect::WhenSourceDiesThisTurn { body }
            | Effect::WhenTargetDies { body, .. }
            | Effect::WhenTargetAttacksOpponentThisTurn { body, .. }
            | Effect::WhenTargetAttacksUnblockedThisTurn { body, .. }
            | Effect::DamageCantBePrevented { body }
            | Effect::DamageToStands { body: Some(body), .. }
            | Effect::CreaturesYouControlEnteringThisTurn { body, .. }
            | Effect::WhenTargetDealsCombatDamageToPlayerThisTurn { body, .. }
            | Effect::CreaturesYouControlDyingThisTurn { body, .. }
            | Effect::WheneverCreatureDiesThisTurn { body, .. }
            | Effect::WheneverCreatureDamagedByDiesThisTurn { body, .. }
            | Effect::WheneverDealtDamageThisTurn { body, .. }
            | Effect::WheneverCreatureEntersThisTurn { body, .. }
            | Effect::WheneverCreatureEntersUntilYourNextTurn { body, .. }
            | Effect::CreaturesYouControlDealingCombatDamageThisTurn { body, .. }
            | Effect::MatchingCreaturesDealingCombatDamageBatchThisTurn { body, .. }
            | Effect::NameCardThenNamedCreatureCombatDamageThisTurn { body }
            | Effect::WheneverYouGainLifeThisTurn { body, .. }
            | Effect::WheneverCombatDamageToYouPreventedThisTurn { body, .. }
            | Effect::WheneverOpponentMakesYouDiscardThisTurn { body, .. }
            | Effect::WheneverCardEntersOpponentGraveyardThisTurn { body, .. }
            | Effect::OnEachSpellCastThisTurn { body, .. }
            | Effect::WhenPlayedThisWayThisTurn { body, .. }
            | Effect::OnYourNextSpellCastThisTurn { body, .. }
            | Effect::OnYourNextExhaustActivationThisTurn { body, .. }
            | Effect::OnYourNextAttackThisTurn { body, .. }
            | Effect::OnYourNextInstantSorceryThisTurn { body, .. }
            | Effect::OnYourNextSpellOfTypeThisTurn { body, .. }
            | Effect::OnYourNextSpellMatchingThisTurn { body, .. }
            | Effect::OnYourNextNamedSpellThisTurn { body, .. }
            | Effect::WhenTargetLeavesBattlefieldThisTurn { body, .. }
            | Effect::WhenObjectDealsCombatDamageToPlayerThisTurn { body, .. }
            | Effect::AtEachCombatThisTurn { body, .. }
            | Effect::AtTheAddedCombat { body }
            | Effect::WhenLastCreatedTokenLeaves { body, .. } => {
                f(body);
            }
            Effect::SecretNumbersMatch { on_match, on_miss, .. } => {
                f(on_match);
                f(on_miss);
            }
            Effect::FlipCoin { on_heads, on_tails, .. }
            | Effect::FlipCoinBy { on_heads, on_tails, .. }
            | Effect::EachPlayerFlipsCoin { on_heads, on_tails, .. } => {
                f(on_heads);
                f(on_tails);
            }
            Effect::RollTwoDiceAssign { first, second, .. }
            | Effect::AssignTwoDieResults { first, second, .. } => {
                f(first);
                f(second);
            }
            Effect::FlipCoinsUntilLoseOrStop { tiers, .. } => {
                for (_, e) in tiers {
                    f(e);
                }
            }
            Effect::RollDie { results, on_doubles, .. } => {
                for (_, _, e) in results {
                    f(e);
                }
                if let Some(e) = on_doubles {
                    f(e);
                }
            }
            Effect::ChooseN { modes, .. }
            | Effect::ChooseUpToN { modes, .. }
            | Effect::ChooseModesCast { modes, .. }
            | Effect::ChooseModesByPoints { modes, .. }
            | Effect::ChooseUnchosenMode { modes, .. }
            | Effect::ChooseUnchosenModeThisTurn { modes } | Effect::ChooseModeNotLastCombat { modes }
            | Effect::EscalatingThisTurn { modes, .. } => {
                for e in modes {
                    f(e);
                }
            }
            Effect::Escalate { modes, cost, .. } => {
                for e in modes {
                    f(e);
                }
                f(cost);
            }
            Effect::MayPayBy { body, else_, .. }
            | Effect::MayPay { body, else_, .. }
            | Effect::MayPayLife { body, else_, .. } => {
                f(body);
                if let Some(e) = else_ {
                    f(e);
                }
            }
            Effect::MayPayValue { body, .. } => f(body),
            Effect::PayAnyTime { paid, unpaid, .. } => {
                f(paid);
                f(unpaid);
            }
            Effect::MayDoElse { body, else_, .. } => {
                f(body);
                f(else_);
            }
            Effect::RevealTopThenIf { then, else_, .. } => {
                f(then);
                if let Some(e) = else_ {
                    f(e);
                }
            }
            Effect::PlayerChoosesNumber { then, .. }
            | Effect::LifeBidding { then, .. }
            | Effect::PayEnergy { then, .. }
            | Effect::PayEnergyValue { then, .. }
            | Effect::PayAnyEnergy { then, .. }
            | Effect::Process { then, .. }
            | Effect::CollectEvidence { then, .. }
            | Effect::CollectEvidenceX { then, .. }
            | Effect::Forage { then, .. }
            | Effect::ExileTopBatchesUntilLandLast { then, .. }
            | Effect::DiscardUnlessPutCardOnTop { then, .. }
            | Effect::MayExileFromYourGraveyard { then, .. }
            | Effect::TargetPlayerThen { then, .. }
            | Effect::RevealUntilNonlandThen { then, .. }
            | Effect::ChooseCreatureTypeThen { then, .. }
            | Effect::EachPlayerChoosesCreatureTypeThen { then, .. }
            | Effect::ChooseOpponentThen { then }
            | Effect::ChooseOpponentLedBy { then, .. }
            | Effect::ChooseOpponentWithMostLifeThen { then }
            | Effect::ChoosePlayerWithLowestLifeThen { then }
            | Effect::AsPlayer { body: then, .. }
            | Effect::OpponentChoosesPermanentThen { body: then, .. }
            | Effect::EachOtherPlayerMayDraw { per_draw: then }
            | Effect::RevealDrawnCardThenIf { then, .. }
            | Effect::Parley { then, .. }
            | Effect::ExileTopPushingLuck { then, .. }
            | Effect::RevealAnyNumberFromHand { then, .. }
            | Effect::PayPerCounterOrSacrifice { then, .. }
            | Effect::AnyPlayerMayExileFromGraveyard { then, .. }
            | Effect::EachPlayerMayExileAnyNumberFromGraveyard { then, .. } => {
                f(then);
            }
            Effect::MaySacrifice { then, else_, .. }
            | Effect::MaySacrificeSource { then, else_, .. }
            | Effect::MayTap { then, else_, .. }
            | Effect::MayDiscard { then, else_, .. }
            | Effect::MayDiscardMatching { then, else_, .. } => {
                f(then);
                if let Some(e) = else_ {
                    f(e);
                }
            }
            Effect::WithTargets { body, .. } => f(body),
            Effect::SeparateIntoPiles { chosen, other, .. }
            | Effect::ChooseOneAmong { chosen, other, .. }
            | Effect::ChooseSomeAmong { chosen, other, .. }
            | Effect::ChoosePerDistinctPower { chosen, other, .. }
            | Effect::ChoosePerManaValue { chosen, other, .. }
            | Effect::ChooseOneAtRandomAmong { chosen, other, .. } => {
                f(chosen);
                f(other);
            }
            Effect::ForgePlaneswalker { pools, .. } => {
                for a in pools.iter().flatten() {
                    f(&a.effect);
                }
            }
            Effect::PlayerChoosesOne { options, .. } | Effect::ChooseAmongRandom { options, .. } => {
                for o in options {
                    f(&o.effect);
                }
            }
            Effect::OpponentVetoesOne { then, .. } => f(then),
            Effect::PayEnergyOrElse { otherwise, .. }
            | Effect::PayEnergyOrElseValue { otherwise, .. }
            | Effect::PayManaOrElse { otherwise, .. }
            | Effect::Tribute { otherwise, .. }
            | Effect::MayExileFromGraveyardElse { otherwise, .. } => {
                f(otherwise);
            }
            Effect::MillThenToHand { otherwise, .. }
            | Effect::MillThenToHandN { otherwise, .. } => {
                if let Some(e) = otherwise {
                    f(e);
                }
            }
            Effect::MillThenBranchByType { land, creature, noncreature, .. } => {
                f(land);
                f(creature);
                f(noncreature);
            }
            Effect::PlayerMayCastFromHandFree { if_cast, else_, .. } => {
                f(if_cast);
                f(else_);
            }
            Effect::MayCastPermanentFromHandFree { else_, .. }
            | Effect::MayCastFromHandFreeMatching { else_, .. }
            | Effect::PlayerMayPayLifeElse { else_, .. } => {
                f(else_);
            }
            Effect::PlayersMayAccept { on_accept, if_any, otherwise, .. } => {
                f(on_accept);
                f(if_any);
                f(otherwise);
            }
            Effect::TurnFaceUpFree { if_cant: Some(e), .. } => {
                f(e);
            }
            Effect::RevealTopThenShuffle { on_match, .. } => {
                f(on_match);
            }
            Effect::LookTopPutMatchingOntoBattlefield { then, .. }
            | Effect::PutFromHandOntoBattlefield { then, .. }
            | Effect::PutFromHandOrCommandZoneOntoBattlefield { then, .. } => {
                if let Some(e) = then {
                    f(e);
                }
            }
            Effect::FlipUntilLoss { per_win, .. } => {
                f(per_win);
            }
            Effect::FlipCoinsChooseCount { per_win, per_loss, all_won, .. } => {
                f(per_win);
                f(per_loss);
                f(all_won);
            }
            Effect::ApplyToTargets { effect, .. } => {
                f(effect);
            }
            Effect::UnlessPlayerPays { then, if_paid, .. } => {
                f(then);
                if let Some(e) = if_paid {
                    f(e);
                }
            }
            // Only the paid rider is an inner `Effect` — `what` is the
            // counterspell's own target slot, not a subtree.
            Effect::CounterUnlessPaid { if_paid: Some(e), .. } => {
                f(e);
            }
            Effect::ExileTopAndGrantMayPlay { uncast_penalty: Some(e), .. } => {
                f(e);
            }
            Effect::SacrificeAnyNumber { per_each, .. } => {
                f(per_each);
            }
            Effect::ClashWithOpponent { on_win, on_lose, .. } => {
                f(on_win);
                if let Some(e) = on_lose {
                    f(e);
                }
            }
            Effect::Punisher { options, otherwise, .. } => {
                for e in options {
                    f(e);
                }
                f(otherwise);
            }
            Effect::VillainousChoice { option_a, option_b, .. } => {
                f(option_a);
                f(option_b);
            }
            Effect::ExileThenBranchByController { theirs, .. } => {
                f(theirs);
            }
            Effect::EachPlayerChoosesNumberHighestLoses { on_you_win, .. } => {
                f(on_you_win);
            }
            Effect::NthResolutionThisTurn { branches, .. } => {
                for e in branches {
                    f(e);
                }
            }
            Effect::PreventNextDamageToYouFromChosenSourceWithRider { rider, .. } => {
                f(rider);
            }
            Effect::AnyPlayerMayAccept { accepted, otherwise, .. } => {
                f(accepted);
                f(otherwise);
            }
            Effect::AnteTopOfLibrary { then, else_, .. } => {
                if let Some(e) = then {
                    f(e);
                }
                if let Some(e) = else_ {
                    f(e);
                }
            }
            _ => {}
        }
    }

    /// True if this effect (transitively) requires a chosen target (i.e.
    /// references `Selector::Target(_)` anywhere). Used for cast-time
    /// validation.
    pub fn requires_target(&self) -> bool {
        match self {
            Effect::ConniveFinish { .. }
            | Effect::MarkSourceThisTurn
            | Effect::AttackingDoesntTapThisCombat
            | Effect::EndCopiesFromThis
            | Effect::HoldPhasedOutWhileYouControlSource
            | Effect::Voyage { .. }
            | Effect::ShuffleIntoTopPile { .. }
            | Effect::DestroyAllNoRegenGainControllerLifePerManaValue { .. }
            | Effect::SecretCouncilPlayerVote { .. }
            | Effect::SecretCouncilPermanentVote { .. }
            | Effect::SecretCouncilPermanentVoteMost { .. }
            | Effect::RemoveCountersFromAmongThen { .. }
            | Effect::RemoveAnyCounterFromAmongThen { .. }
            | Effect::ReturnOneYouControl { .. }
            | Effect::EachPlayerTakesCreatureOfNext
            | Effect::LookTopFiveDigForLife
            | Effect::PlayLandAmongNow { .. }
            | Effect::OwnersGainControlOfNontokens
            | Effect::OwnersGainControlOf { .. }
            | Effect::PumpOtherAttackersOnSamePlayer { .. }
            | Effect::ExileRandomFromGraveyardWithSource { .. }
            | Effect::DoublePlayerCounters { .. }
            | Effect::SpreadCounterKindToOthers { .. }
            | Effect::ReverseTurnOrder
            | Effect::RedistributeLifeTotals
            | Effect::OpponentsCantCastFromNonHandUntilYourNextTurn
            | Effect::AddManaAmongColorsOf { .. }
            | Effect::ExileUntilCastOneTakeOne { .. }
            | Effect::RevealDeployOneTakeOne { .. }
            | Effect::ChooseModeAtRandom(_)
            | Effect::EachOpponentReturnsFromYourGraveyard { .. }
            | Effect::GrantCastSpellRiders { .. }
            | Effect::GrantReboundToSpell { .. }
            | Effect::TriggersThisTurn { .. }
            | Effect::StaticsThisTurn { .. }
            | Effect::TriggersUntilYourNextTurn { .. }
            | Effect::StaticsUntilYourNextTurn { .. }
            | Effect::CapSpellsThisTurn { .. }
            | Effect::CastExiledFreeOwnersLoseLife { .. }
            | Effect::CastExiledFree { .. }
            | Effect::CastFreeIfAble { .. }
            | Effect::DestroyOnePerOpponent { .. }
            | Effect::DamageEachCreatureOfChosenColor { .. }
            | Effect::ForetellFromHand { .. }
            | Effect::EachPlayerCreatesTokenPerControlled { .. }
            | Effect::SourceEntersTapped
            | Effect::AbandonThisScheme | Effect::GameIsADraw | Effect::GrantAdventureFromGraveyard
            | Effect::CastExiledFreeAsking { .. }
            | Effect::CastFreeNaming { .. }
            | Effect::SettleUncast { .. }
            | Effect::MarkDoneThisTurn
            | Effect::RemoveTimeCounterFromSuspendedSource
            | Effect::CastSuspendedSourceFree
            | Effect::CastReboundSourceFree
            | Effect::PhaseInHeldBySource
            | Effect::AcquireAbilitiesOfExiledWithSource
            | Effect::BorrowAbilitiesOfChosenExiled { .. }
            | Effect::ExileOtherCreaturesKeepingUpTo { .. }
            | Effect::PumpAttackersThisTurn { .. }
            | Effect::TruceThisTurnAndNext
            | Effect::LegendRuleOffThisTurn { .. }
            | Effect::IgnoreOpponentHexproofThisTurn
            | Effect::BecomeEquipment { .. }
            | Effect::NextLossThisTurnDraws { .. }
            | Effect::EachCreatureSacrificedUnlessLife { .. }
            | Effect::MayRepeat { .. }
            | Effect::DrainDefendersLandsForManaNextMain
            | Effect::ExileRandomFromHandMayPlayThisTurn { .. }
            | Effect::ReturnToHandAtYourNextUntapStep { .. }
            | Effect::SwapPhasedState { .. }
            | Effect::ExileCostSacrificedBatch
            | Effect::ExileEachMatchingThenControllerDraws { .. }
            | Effect::YourLandsProduceColorThisTurn(_)
            | Effect::PreventNextHalfDamageToYouThisTurn
            | Effect::MirrorNextDamageToYouThisTurn
            | Effect::RedirectCreatureDamageToYouThisTurn
            | Effect::EachPlayerMayDiscardUpToThenDamage { .. }
            | Effect::CoffinReturn
            | Effect::TransmuteArtifact
            | Effect::SacrificeSourceUnlessTapMatching { .. }
            | Effect::SearchForOtherChosenName
            | Effect::BasicLandFromOutsideGameToHand
            | Effect::ExileTokensCreatedBySourceForCounters { .. }
            | Effect::RemoveCountersToCreateTokens { .. }
            | Effect::OpponentChoosesTargetForDamage { .. }
            | Effect::PayAnyAmountOfLifeCapped { .. }
            | Effect::AsEntersSacrificeForTotalPt
            | Effect::PlaySubgame
            | Effect::EnterExilingGraveyardCreaturesForCounters { .. }
            | Effect::AsEntersExileFromYourGraveyard { .. }
            | Effect::ExileSelfWithCountdown
            | Effect::ExileSelfSuspended
            | Effect::DestroyEachUnlessPaysLife { .. }
            | Effect::VentureInto { .. }
            | Effect::TakeInitiative { .. }
            | Effect::WillOfTheCouncilOnCards { .. }
            | Effect::BottomCardToGraveyardThenDeploy { .. }
            | Effect::EachPlayerDestroysChosenFromLeftNeighbor { .. }
            | Effect::EachPlayerChoosesToDestroy { .. }
            | Effect::CastCommanderWithoutPaying
            | Effect::PutCommandersFromCommandZonesOntoBattlefield
            | Effect::NextSpellHasAffinityForArtifacts
            | Effect::NextNoncreatureSpellHasAffinityForArtifacts
            | Effect::JaceLoyaltyAtInstantSpeedThisTurn
            | Effect::LoyaltyAbilitiesTwiceThisTurn
            | Effect::ReorderGraveyard
            | Effect::ShieldYouThisTurn { .. }
            | Effect::ShieldYouFromGroundAttackersThisTurn
            | Effect::NoteCountersBefore { .. }
            | Effect::RemoveNewCountersAtNextCleanup { .. }
            | Effect::RemoveNewCountersAtNextEndStep { .. }
            | Effect::PutHandFaceDownAsConstructs
            | Effect::NoteTypeForNextSpell
            | Effect::EachPlayerExilesPermanentsOrHand { .. }
            | Effect::EachPlayerSecretlyDooms
            | Effect::RedirectUnblockedCombatDamageToSource
            | Effect::EachPlayerPaysLifeForTokens { .. } => false,
            Effect::PayPerCounterOrSacrifice { then, .. } => then.requires_target(),
            Effect::MayPayRepeatedly { body, .. } => body.requires_target(),
            Effect::CoffinExile { what }
            | Effect::ReturnSourceWhenTargetLeaves { what }
            | Effect::GrantSuspendManaValueCounters { what }
            | Effect::DealDamageToTargetAndTypeSharers { what, .. } => sel_has_target(what),
            Effect::AddCounterCapped { what, amount, cap, .. } => {
                sel_has_target(what) || value_has_target(amount) || value_has_target(cap)
            }
            Effect::AddCountersUpTo { what, max, .. } => {
                sel_has_target(what) || value_has_target(max)
            }
            Effect::RedirectSpellDamageToItsController { what }
            | Effect::TapAndHoldWhileSourceTapped { what } => sel_has_target(what),
            Effect::AnteTopOfLibrary { who, then, else_, .. } => {
                player_has_target(who)
                    || then.as_ref().is_some_and(|e| e.requires_target())
                    || else_.as_ref().is_some_and(|e| e.requires_target())
            }
            Effect::Ante { what }
            | Effect::CantAttackNextTurn { what }
            | Effect::CantAttackThisTurn { what }
            | Effect::LicidAttach { host: what, .. }
            | Effect::ReplaceTargetLandManaWithColorless { what, .. }
            | Effect::PreventTargetingDamageThisTurn { what } => sel_has_target(what),
            Effect::NameCardRevealRandomDiscardNamed { who, .. } => player_has_target(who),
            Effect::AtYourNextUpkeep { body } | Effect::AtNextTurnsUpkeep { body } => {
                body.requires_target()
            }
            Effect::AnteToGraveyard { who }
            | Effect::TakeAnteCardForLibraryTop { who }
            | Effect::MaySpendManaAsAnyTypeOnOneSpell { who }
            | Effect::MaySpendManaAsAnyColorThisTurn { who } => player_has_target(who),
            Effect::ExchangeOwnership { a, b, .. } => sel_has_target(a) || sel_has_target(b),
            Effect::PlayerMayPayLifeElse { who, else_, .. } => {
                player_has_target(who) || else_.requires_target()
            }
            Effect::FlipUntilLoss { per_win } => per_win.requires_target(),
            Effect::HeadGames { who } | Effect::TradeSecrets { who } => player_has_target(who),
            Effect::LookAtFaceDown { what } => sel_has_target(what),
            Effect::EachPlayerChoosesNumberHighestLoses { on_you_win, .. } => {
                on_you_win.requires_target()
            }
            Effect::CreateTokenOfChosenColorAndType { .. }
            | Effect::WheelOfMisfortune { .. }
            | Effect::EachPlayerDiscardsElseLosesLife { .. }
            | Effect::EachPlayerRevealsCreaturesForTokens { .. }
            | Effect::AnyLifeGainPunishedThisTurn { .. } => false,
            Effect::RevealUntilNonlandThen { then, .. }
            | Effect::BlightThen { then, .. }
            | Effect::ChooseCreatureTypeThen { then, .. }
            | Effect::EachPlayerChoosesCreatureTypeThen { then, .. }
            | Effect::ChooseOpponentThen { then }
            | Effect::ChooseOpponentLedBy { then, .. }
            | Effect::ChooseOpponentWithMostLifeThen { then }
            | Effect::ChoosePlayerWithLowestLifeThen { then } => then.requires_target(),
            Effect::AsPlayer { who, body } => player_has_target(who) || body.requires_target(),
            Effect::IfCountersPut { body, then, .. } => body.requires_target() || then.requires_target(),
            Effect::DealDamageToPlayerOrPlaneswalker { who, .. } => player_has_target(who),
            Effect::LoseUnspentMana { who } => player_has_target(who),
            Effect::SetArtifactSubtypes { what, .. } | Effect::BecomeArtifactSubtypesFor { what, .. } | Effect::AddArtifactSubtypeFor { what, .. } => sel_has_target(what),
            Effect::SpellsCostMoreThisTurn { who, .. } => player_has_target(who),
            Effect::DealDamageToChosenCreatureOrPlayer { .. } => false,
            Effect::NextSpellCantBeCountered { .. } => false,
            Effect::GrantNextMatchingSpellDiscountThisTurn { .. }
            | Effect::GrantNextMatchingSpellUndauntedThisTurn { .. } => false,
            Effect::GrantNextMatchingSpellFreeThisTurn { .. } => false,
            Effect::WhenPlayedThisWayThisTurn { .. } => false,
            Effect::Noop
            | Effect::LockOpponentsManaValueUntilYourNextTurn { .. }
            | Effect::DamageToPlayersAndBattlesPlusThisTurn { .. }
            | Effect::ClearLastMoved
            | Effect::RemoveCountersOfKindAmongUpTo { .. }
            | Effect::NoteSpentManaTypeOnSource
            | Effect::LicidDetach
            | Effect::BecomeCrewed { .. }
            | Effect::BecomeSaddled { .. }
            | Effect::NinjutsuEnter { .. }
            | Effect::CycleDraw { .. }
            | Effect::SearchEachBasicLandType { .. }
            | Effect::SearchAnyNumber { .. }
            | Effect::CounterOnMatchingOfEachColor { .. }
            | Effect::YourNoncombatDamageBonusThisTurn { .. }
            | Effect::PlotSpellOnResolve { .. }
            | Effect::ExileSpellOnResolveWithCounter { .. }
            | Effect::SuspendSpellOnResolve { .. }
            | Effect::MayCastFromExileFree { .. }
            | Effect::CastUpToFreeFromHandAndGraveyard { .. }
            | Effect::CastOneFreeFromHandGraveyardOrExile { .. }
            | Effect::PutLandsFromHandOntoBattlefieldTapped { .. }
            | Effect::MayCastPermanentFromHandFree { .. }
            | Effect::MayCastFromHandFreeMatching { .. }
            | Effect::PlayerMayCastFromHandFree { .. }
            | Effect::RevealUntilCreatureAssimilate { .. }
            | Effect::PreventNextDamageToYouFromChosenSourceWithRider { .. }
            | Effect::SacrificeSourceUnlessReturn { .. }
            | Effect::SacrificeSourceUnlessCost { .. }
            | Effect::ColoredManaBecomesThisTurn { .. }
            | Effect::OtherPlayerMayPayToCounter { .. }
            | Effect::HighestLifeWinsElseDraw
            | Effect::ReplaceLandManaThisTurn { .. }
            | Effect::ExileTopThenRevealUntilNamed { .. }
            | Effect::RevealChosenCardsLowestCreaturesEnter
            | Effect::AttackingCreaturesBecomeBlocked
            | Effect::GrantTriggeredAbilityThisTurnToMatching { .. }
            | Effect::TurnOffDamagePreventionThisTurn { .. }
            | Effect::EachPlayerSacrificesDownTo { .. }
            | Effect::MassPolymorph
            | Effect::CopyForEachOtherTargetableCreature
            | Effect::CopyForChosenOtherTargetableCreature
            | Effect::LookTopExileOneFaceDownWithCounter { .. }
            | Effect::MayPayToCopyOntoOtherCreatures { .. }
            | Effect::SearchRevealPunishSameNameCasters { .. }
            | Effect::ExileTopGreatestManaValueTakesExtraTurn
            | Effect::ChooseStepToSkipThisTurn { .. }
            | Effect::SearchExileThenTokensPerCard { .. }
            | Effect::SearchAuraAttachToSource { .. }
            | Effect::SetSourceChosenNumber(_)
            | Effect::BumpSourceChosenNumber
            | Effect::ChooseLetterForSource
            | Effect::YourLandsEnterTappedThisTurn
            | Effect::CastHandSpellsFreeThisTurn
            | Effect::OpponentsCreaturesEnterTappedUntilYourNextTurn
            | Effect::PutOntoBattlefieldAttached { .. }
            | Effect::RevealTopPutAttached { .. }
            | Effect::RevealUntilPutAttachedElseHand { .. }
            | Effect::RevealUntilNonlandsExileOnePerColor { .. }
            | Effect::NextSpellGainsConvokeThisTurn
            | Effect::NextSpellGainsImproviseThisTurn
            | Effect::NextInstantOrSorceryGainsStormThisTurn
            | Effect::KeepUnspentColorManaThisTurn { .. }
            | Effect::KeywordCountersFromGraveyard { .. }
            | Effect::RevealTopChooseByKeyword { .. }
            | Effect::ChooseCardTypeAmongForSource(_)
            | Effect::RevealTopCastFreeIfLesserElseHand
            | Effect::RevealTopPutLandsRestBottomRandom { .. }
            | Effect::LookTopMayPutLandOrCreatureMvAtMost { .. }
            | Effect::ExileOnePerCardTypeFromGraveyardGrow { .. }
            | Effect::TakeContestedLand
            | Effect::OpponentChoosesXFromHandCastOneFree { .. }
            | Effect::ExileTopMayCastFreeIfNonland { .. }
            | Effect::ExileTopOfEachLibraryMayPlayForLife
            | Effect::ManifestTopOfLibraryUnderYou { .. }
            | Effect::CounterAllAbilitiesOf { .. }
            | Effect::CounterOpponentsSpellsAndAbilities { .. }
            | Effect::EachPlayerChoosesOpponentPermanentExile { .. }
            | Effect::NextSpellHasFlashThisTurn
            | Effect::NextCreatureSpellHasFlashThisTurn
            | Effect::NextMatchingSpellHasFlashThisTurn { .. }
            | Effect::AnyPlayerMayPayLifeToCounterThis { .. }
            | Effect::AnyPlayerMaySacrificeToTopdeckSource { .. }
            | Effect::EachPlayerDiscardsAnyThenDrawsThatMany
            | Effect::EachPlayerShufflesHandAndPermanentsThenDraws
            | Effect::EachPlayerKeepsUpToFromHandShufflesRest { .. }
            | Effect::EachPlayerKeepsUpToPermanentsRestPhaseOut { .. }
            | Effect::RollDiceSetBasePt { .. }
            | Effect::BinExiledWithSourceNamedLike { .. }
            | Effect::ChooseCardTypeSharedByExiledWithSource
            | Effect::NextSpellOfSourceChosenTypeFreeThisTurn
            | Effect::GainTickets { .. }
            | Effect::NextSpellOfChosenTypeHasFlashThisTurn
            | Effect::PreventNextDamageFromSourceThisTurn { .. }
            | Effect::SacrificeSourceUnlessPayValue { .. }
            | Effect::DestroySourceUnlessPayValue { .. }
            | Effect::AddAttackTaxThisTurn { .. }
            | Effect::AddBlockTaxThisTurn { .. }
            | Effect::ShuffleAnyNumberFromHandThenDraw { .. }
            | Effect::EachPlayerRevealTopNKeepLandsExileRest { .. }
            | Effect::EachPlayerRevealTopAllEnterIfAllCreatures
            | Effect::GrantExtraLoyaltyActivations
            | Effect::GuessManaValueAboveElseCastFree { .. }
            | Effect::EachPlayerSplitsAndSacrificesRandomPile { .. }
            | Effect::EachPlayerKeepsNSacrificesRest { .. }
            | Effect::EachPlayerKeepsCreaturesTotalPower { .. }
            | Effect::ChooseOnePerPlayerDestroyRest { .. }
            | Effect::EachPlayerReturnsAMatchingPermanent { .. }
            | Effect::RemoveAllCountersFromAnyNumber { .. }
            | Effect::DealDamageToEachPlayerPerPermanent { .. }
            | Effect::GrantKeywordToMatchingThisTurn { .. }
            | Effect::RevealTopDeployIfMatch { .. }
            | Effect::LookTopEachPayLifeOrBin { .. }
            | Effect::PayLifeOrPutBackDrawnThisTurn { .. }
            | Effect::ShareKeywordsAmongYourCreatures { .. }
            | Effect::ExchangeControlWithTriggeringSpell { .. }
            | Effect::ExileAnyNumberUntilSourceLeaves { .. }
            | Effect::EachPlayerExilesChosenUntilSourceLeaves { .. }
            | Effect::RevealUntilCreatureDoubleBasePt
            | Effect::CopyActivatedAbilityMayChooseTargets
            | Effect::CopyAbilityTargetingSourceForEachOtherCreature
            | Effect::AdvanceClassLevel
            | Effect::SignalTheClans
            | Effect::NivMizzetReveal
            | Effect::MarkExileReturnOnResolve { .. }
            | Effect::EachOpponentExilesHandCardOrPermanent
            | Effect::OpenAnAttraction
            | Effect::CrankNextSprocket
            | Effect::HostsAbility
            | Effect::NextSixSidedRollIsTwo
            | Effect::BlockUnblockedAttackersOfYou
            | Effect::AssembleContraptions { .. }
            | Effect::ExileSelfReturnFrontFace
            | Effect::EachOpponentExilesHandCardMayPlay { .. }
            | Effect::EachOpponentExilesOwnCreature
            | Effect::EachOpponentWithoutLegendaryLoses
            | Effect::UnexpectedResults
            | Effect::ChannelLifeForMana
            | Effect::CantLoseThisTurn { .. }
            | Effect::DamageFloorThisTurn
            | Effect::SkipDrawStepThisTurn
            | Effect::Venture
            | Effect::DoubleYourSourcesDamageThisTurn
            | Effect::YourRedSourcesDealExtraDamageThisTurn { .. }
            | Effect::PlaysAmongGranted { .. }
            | Effect::CreaturesCantAttackYouUntilYourNextTurn
            | Effect::GrantSorcerySpellsFlashThisTurn
            | Effect::GrantMatchingSpellsFlashThisTurn { .. }
            | Effect::RagingRiver
            | Effect::RaidingParty
            | Effect::NameCardsWithAnOpponent
            | Effect::TapAnyLandsThisTurn
            | Effect::BlocksInRandomPiles
            | Effect::IceASpell
            | Effect::CastMaskedCreature
            | Effect::DrainMireCounters
            | Effect::ChooseSecondBasicLandTypeForSource
            | Effect::YourCreaturesUntargetableByOpponentsThisTurn
            | Effect::TargetAttackersNowAttackTargetPlayer
            | Effect::Parade
            | Effect::TimeCountersOnEachPermanentAndSuspended { .. }
            | Effect::TripleYourSourcesDamageToOpponentsThisTurn
            | Effect::DoubleYourSourcesDamageToOpponentPlayersThisTurn
            | Effect::ExileUncastCreaturesThisTurn
            | Effect::ExileUncastNontokenCreaturesThisTurn
            | Effect::ReturnSelfTransformedAttached
            | Effect::ReturnSelfAttachedToTarget
            | Effect::ReturnSelfAttachedToTrigger
            | Effect::ReturnSelfAttachedToChoiceOf { .. }
            | Effect::EachPlayerNamesCard { .. }
            | Effect::EachPlayerRevealTopKeepIfNamed { .. }
            | Effect::RevealTopNamedToHandElse { .. }
            | Effect::SectorBlockLockThisTurn
            | Effect::SearchTheCityReturn
            | Effect::LinkLastMovedExilesToSource
            | Effect::SecondSunrise
            | Effect::TapAnyNumberThenPumpPerTapped { .. }
            | Effect::ReturnAnyNumberToHand { .. }
            | Effect::ExileTopUntilNonland { .. }
            | Effect::ExileTopUntilNonlandWithSource { .. }
            | Effect::ExileUntilNonlandToHandRepeat { .. }
            | Effect::EachPlayerMayExileHandDraw { .. }
            | Effect::EachPlayerGainsChosenFromRightNeighbor { .. }
            | Effect::TapAnyNumberThenCounters { .. }
            | Effect::TapAnyNumberThenDraw { .. }
            | Effect::TapAnyNumberThen { .. }
            | Effect::GrantExtraPlusOneCountersThisTurn { .. }
            | Effect::GrantExtraCountersThisTurn { .. }
            // Amount is a scratch read (CounteredSpellManaSpent), no slots.
            | Effect::AddManaAtNextMainPhase { .. }
            // Free-cast offers pick their own targets at cast time.
            | Effect::CastAnyOrderWithoutPaying { .. }
            // A reflexive sub-trigger's body picks its targets when it's
            // pushed (CR 603.7d), not at the containing cast/activation.
            | Effect::ReflexiveTrigger { .. }
            | Effect::PutResolvingSpellInLibraryFromTop(_)
            | Effect::PutResolvingSpellOnBattlefieldTransformed { .. }
            | Effect::ControlVotesThisTurn { .. }
            | Effect::CompleteDungeon
            | Effect::EachPlayerMayDiscardThenTutorBasic
            // Group / each-player effects with no cast-time target slot.
            | Effect::EachPlayerPutsHandCardOnTop { .. }
            | Effect::ChooseBasicLandTypeForSource
            | Effect::ChooseLandTypeForSource
            | Effect::ChooseLandTypeForSourceAmong { .. }
            | Effect::ExileTopSelfPumpIfCreature
            | Effect::RandomGraveyardCardToBattlefieldElse { .. }
            | Effect::DistributeCountersAmongLastCreated { .. }
            | Effect::RevealAndReplayNamedPermanent
            | Effect::ChoosePlayerForSource { .. }
            | Effect::CopyEachCreatureToken => false,
            // Turn-scoped registrations whose "target" is a player slot or
            // nothing at all.
            Effect::RememberPlayerOnSource { who }
            | Effect::RevealHandWhileSourceRemains { who }
            | Effect::RegenerateThenMayDraw { who }
            | Effect::MustAttackPlayerThisCombat { who }
            | Effect::RedirectDrawsThisTurn { from: who } => {
                matches!(who, PlayerRef::Target(_))
            }
            Effect::AnyPlayerMayExileFromGraveyard { then, .. } => then.requires_target(),
            Effect::DamageBecomesThisTurn { .. } | Effect::RedealLandsAtRandom | Effect::ExileUntilLesserMayCastFree { .. } => false,
            Effect::SacrificeUnlessItsCostPaid { what, .. } => sel_has_target(what),
            Effect::DamageTargetPlayerMayRedirect { .. } => true,
            Effect::CopySpellForEachOtherTarget { what } => sel_has_target(what),
            Effect::ExchangeGraveyardAndLibrary { who } => matches!(who, PlayerRef::Target(_)),
            Effect::RevealFromHandExileChosen { who, .. } => matches!(who, PlayerRef::Target(_)),
            Effect::FlipCoinBy { on_heads, on_tails, .. }
            | Effect::EachPlayerFlipsCoin { on_heads, on_tails, .. } => {
                on_heads.requires_target() || on_tails.requires_target()
            }
            Effect::EachPlayerMayExileAnyNumberFromGraveyard { then } => then.requires_target(),
            Effect::LoseLifePerCardInGraveyard { who, .. } => sel_has_target(who),
            Effect::MayExileFromGraveyardElse { who, otherwise } => {
                player_has_target(who) || otherwise.requires_target()
            }
            Effect::CounterSpellExileMayPlayFree { what } => sel_has_target(what),
            Effect::NoteAmountOnSource { .. } => false,
            Effect::IfTriggerDamageNoncombat { body } => body.requires_target(),
            Effect::MayPlayLibraryTopOfThisTurn { who } | Effect::MayPlayHandOfThisTurn { who } => player_has_target(who),
            Effect::ExileTopRepeatOnDuplicateNames { who, .. }
            | Effect::LoseAllButLifeRemembered { who, .. }
            | Effect::UntapChosenPerCardInGraveyard { who } => player_has_target(who),
            Effect::CantAttackPlayerThisTurn { who, defender }
            | Effect::CantAttackPlayerThisCombat { who, defender }
            | Effect::CantAttackPlayerOrWalkersThisTurn { who, defender }
            | Effect::CantAttackPlaneswalkerTypeThisTurn { who, defender, .. } => {
                player_has_target(who) || player_has_target(defender)
            }
            Effect::CantAttackYouDuringTheirNextTurn { who } => player_has_target(who),
            Effect::LifeLockUntilNextTurn { who } => sel_has_target(who),
            Effect::DistributeControlAmongOpponents { what } => sel_has_target(what),
            Effect::EachPlayerMillsYouMayCastOne { count } => value_has_target(count),
            Effect::ExileAnyNumberFromGraveyardOnSource { .. }
            | Effect::PreventAllDamageFromChosenColorGlobally
            | Effect::PreventDamageFromColorsThisTurn { .. }
            | Effect::ShamansTrance => false,
            Effect::AnyPlayerMayAccept { who, accepted, otherwise, .. } => {
                matches!(who, PlayerRef::Target(_))
                    || matches!(who, PlayerRef::ControllerOf(s) if sel_has_target(s))
                    || accepted.requires_target()
                    || otherwise.requires_target()
            }
            // Mills the controller's own library, then branches on the milled
            // card's type into token-minting sub-effects — no cast-time target.
            Effect::MillThenBranchByType { .. } => false,
            // "As this enters, choose a number" — no cast-time target.
            Effect::ChooseNumberForSource { .. } => false,
            // "Choose a number; destroy all creatures with power ≥ it" — the
            // number is picked at resolution; the wipe is untargeted.
            Effect::ChooseNumberDestroyByPower { .. } => false,
            Effect::ChooseNumberEachPlayerSacrifices { .. } => false,
            // "As this enters, choose a permanent" — chosen at resolution.
            Effect::ChoosePermanentForSource { .. } => false,
            // CR 603.7 — a reflexive payoff is opaque to cast-time target
            // validation; its body's targets are chosen when it resolves.
            Effect::Reflexive { .. } => false,
            // "You may pay {X}" — the paid amount and body resolve later.
            Effect::MayPayGenericUpTo { .. } => false,
            // CR 701.54 — untargeted; the Ring-bearer is chosen at resolution.
            Effect::RingTempts { .. } => false,
            Effect::SacrificeAtEndOfCombat { .. } | Effect::ExileAtEndOfCombat { .. } => false,
            // CR 603.7e — registers a player-scoped rider; no cast-time target.
            Effect::GrantNextCreatureSpellCounters { .. } => false,
            Effect::GrantNextCreatureSpellKeyword { .. } => false,
            // Removes counters from your creatures and doubles onto self — untargeted.
            Effect::DoubleP1P1CountersFromYourCreatures => false,
            // Locks opponents' weak creatures out of blocking — untargeted.
            Effect::OpponentWeakCreaturesCantBlockByYourCounters => false,
            // Symmetric discard-and-make-tokens — untargeted.
            Effect::EachPlayerDiscardsHandMakeTokens { .. } => false,
            // Coin-flip board wipe — untargeted.
            Effect::CoinFlipEachCreatureDestroyOnTails { .. } => false,
            // Installs a player-scoped attack tax; no cast-time target.
            Effect::TaxAttackersUntilYourNextTurn { .. }
            | Effect::ExileDyingCreaturesThisTurn { .. }
            | Effect::TaxAttackersAtYouUntilYourNextTurn { .. }
            | Effect::TaxAttackersInLifeUntilYourNextTurn { .. } => false,
            // Player-scoped ETB-counter grant; no cast-time target.
            Effect::CreaturesEnterWithExtraCounterThisTurn { .. }
            | Effect::NextEnchantmentCreaturesEnterWithCountersThisTurn { .. } => false,
            Effect::CreaturesEnterWithExtraCounterUntilYourNextTurn { .. } => false,
            // Random graveyard pick at resolution — no cast-time target.
            Effect::ExileRandomGraveyardCopyTapped { .. } => false,
            // Registers a floating trigger; no cast-time target.
            Effect::OnMatchingAttacksThisTurn { .. } | Effect::OnMatchingBlocksThisTurn { .. } => false,
            Effect::SeparateIntoPiles { what, splitter, chooser, .. } => {
                sel_has_target(what) || player_has_target(splitter) || player_has_target(chooser)
            }
            Effect::SacrificeSelected { what } => sel_has_target(what),
            Effect::GrantChosenTypeLandwalk { what, .. } => sel_has_target(what),
            Effect::BidLifeToCounterTargetSpell { what } => sel_has_target(what),
            Effect::RevealTopGreatestMayChangeTargets
            | Effect::RevealTopTakeNamedExileRest { .. }
            | Effect::EachPlayerKeepsOneOfEachBasicTypeSacrificesRest
            | Effect::ChoosePerDistinctPower { .. } => false,
            // The picked / unpicked bodies run on the enclosing targets
            // (`run_piles_then_clear`): Crush Underfoot's "target creature".
            Effect::ChooseOneAmong { what, chooser, chosen, other }
            | Effect::ChooseSomeAmong { what, chooser, chosen, other, .. } => {
                sel_has_target(what) || player_has_target(chooser) || chosen.requires_target() || other.requires_target()
            }
            Effect::ChoosePerManaValue { what, .. } => sel_has_target(what),
            // The body's targets are the bound objects, not chosen at cast.
            Effect::WithTargets { what, .. } => sel_has_target(what),
            Effect::OpponentVetoesOne { what, .. }
            | Effect::ChooseOneAtRandomAmong { what, .. } => sel_has_target(what),
            Effect::FaceDownFaceUpPiles { .. } => false,
            Effect::CopyAbility { what, .. } | Effect::CopyBackupAbilityOn { what } | Effect::WordOfCommand { what } => sel_has_target(what),
            Effect::StaggerPlayerUntilYourNextTurn { who } => player_has_target(who),
            Effect::LookTopKeepOneRestToGraveyard { who, .. } => {
                who.as_ref().is_some_and(player_has_target)
            }
            Effect::LookTopPutMatchingOntoBattlefield { .. } => false,
            Effect::MillDeployCreaturesUntilEndStep { .. } => false,
            Effect::ExileEachTopFreePlayLesser => false,
            Effect::LookTopTakeOneDeployLandsRestGraveyard { .. } => false,
            Effect::LookTopPutOneOnBottom { .. }
            | Effect::DoubleCombatDamageToCreaturesThisTurn => false,
            Effect::AllLandsProduceChosenColorThisTurn { chooser } => player_has_target(chooser),
            Effect::ReduceEquipCost { .. } => false,
            // Five that sat in the `| … => false` group above and each hold a
            // `PlayerRef` a shipped card aims (`audit_target_fields.py`).
            // Autumn Willow is the clearest: its whole ability is
            // `WaiveShroudForPlayerThisTurn { player: Target(0) }`, so the
            // group answered "targets nothing" for an ability whose only
            // content is a target.
            Effect::WaiveShroudForPlayerThisTurn { player } => player_has_target(player),
            Effect::TopOfGraveyardToLibraryTop { who, .. }
            | Effect::LookTopMayPayLifeToBin { who, .. }
            | Effect::RevealHandDiscardMatchingUnlessPayLife { who, .. } => {
                player_has_target(who)
            }
            Effect::ExileTopFaceDownGrantPlay { library, grantee, .. } => {
                player_has_target(library) || player_has_target(grantee)
            }
            Effect::ExileTopFaceDownPlayIfYouControl { .. } => false,
            Effect::SacrificeAtNextUpkeep { what, .. }
            | Effect::ExileAtYourNextUpkeep { what }
            | Effect::SacrificeAtNextEndStep { what }
            | Effect::DestroyAtNextEndStep { what }
            | Effect::ReturnToOwnersHandAtNextEndStep { what } => sel_has_target(what),
            Effect::ExileAtNextEndStep { what }
            | Effect::ExileAtNextEndStepUnless { what, .. }
            | Effect::AssignsNoCombatDamageThisTurn { what } => sel_has_target(what),
            Effect::SacrificeSourceUnlessSacrificeTotalPower { .. } => false,
            Effect::DiscardUnlessPutCardOnTop { who, then } => {
                player_has_target(who) || then.requires_target()
            }
            Effect::Unattach { what } => sel_has_target(what),
            Effect::SetSaddled { what } => sel_has_target(what),
            Effect::AtNextEndStep { body } | Effect::AtEndOfCombat { body } => {
                body.requires_target()
            }
            Effect::LookTopMayBottomAllElse { then, else_, .. } => {
                then.requires_target() || else_.requires_target()
            }
            Effect::ReturnEachUnlessPays { .. }
            | Effect::CreateTokenReturnSelfWhenItDies { .. } => false,
            Effect::TopTwoGraveyardOpponentSplits { who }
            | Effect::LoreChain { who, .. }
            | Effect::DrainPower { who }
            | Effect::RedirectSpellTargetToHost { what: who } => sel_has_target(who),
            Effect::RedirectNextCombatDamageTo { what, to } => {
                sel_has_target(what) || sel_has_target(to)
            }
            Effect::GrantSacrificedLandTypesLandwalk { what, .. } => sel_has_target(what),
            Effect::DestroyBlockPairWeakerSide { .. }
            | Effect::ScrollRack => false,
            Effect::MoveChosenKeyword { from, to, .. } => {
                sel_has_target(from) || sel_has_target(to)
            }
            Effect::PutSticker(put) => sel_has_target(&put.on) || put.free_up_to.as_ref().is_some_and(value_has_target),
            Effect::PumpPerStickerLetter { what } => sel_has_target(what),
            Effect::LockActivatedAbilitiesThisTurn { what } => sel_has_target(what),
            Effect::RevealFiveDraftAgainstOpponent => false,
            Effect::EncoreTokens => false,
            // Targets an opponent, but resolution auto-binds slot 0 / the
            // lowest-seat opponent, so no cast-time target is demanded.
            Effect::RevealOpponentTopPutOntoBattlefield { .. } => false,
            Effect::NameCardRevealTop { .. } => false,
            Effect::RevealTopToHandLoseMv { .. } => false,
            Effect::PutFromHandOrGraveyardOntoBattlefield { .. } => false,
            Effect::ReturnExiledBySourceToBattlefield { .. } => false,
            Effect::StealCreatureEtbThisTurn
            | Effect::StealOpponentTokensThisTurn
            | Effect::ExileAllThenTokenPerPlayerByPower { .. } => false,
            // Sundering Titan auto-picks one land per basic type at resolution.
            Effect::DestroyLandOfEachBasicType => false,
            // Untargeted mass destroy keyed on a mana-value count.
            Effect::DestroyEachNonlandWithManaValue { .. } => false,
            Effect::DestroyEachCreatureWithManaValue { .. } => false,
            Effect::AttackDespiteDefenderThisTurn { .. } => false,
            Effect::LookTopExileOneMayPlay { count, who, .. } => {
                value_has_target(count) || player_has_target(who)
            }
            Effect::LookTopDeployLandOrHand { .. } => false,
            Effect::LookTopMayDeployLand { .. } => false,
            // Targets are chosen at resolution (Decision::ChooseCards), so no
            // cast-time target slot is demanded.
            Effect::TapUpToValue { .. } => false,
            // CR 702.55 — the haunted creature is auto-picked at resolution.
            Effect::HauntCreature { what, .. } => sel_has_target(what),
            // CR 701.38 — voting is untargeted; choices happen at resolution.
            Effect::WillOfTheCouncilExile { .. } => false,
            // CR 701.38 votes are untargeted; the chosen option's body may
            // target, but it's chosen at resolution.
            Effect::Vote { options, .. } | Effect::PlayerChoosesOne { options, .. } | Effect::ChooseAmongRandom { options, .. } => {
                options.iter().any(|o| o.effect.requires_target())
            }
            Effect::EachPlayerVotesForAPlayer { on_opponent, on_you } => {
                on_opponent.requires_target() || on_you.requires_target()
            }
            Effect::FriendOrFoe { friend, foe } => friend.requires_target() || foe.requires_target(),
            Effect::GuessTopCardKind { right, wrong } => right.requires_target() || wrong.requires_target(),
            Effect::ChooseDistinctPlayers(v) => v.iter().any(|e| e.requires_target()),
            Effect::CycleRecurFromGraveyard { .. } => false,
            Effect::ReturnGraveyardPermanentsDifferentNames
            | Effect::ReturnAllMatchingFromGraveyardToBattlefield { .. } => false,
            Effect::NameCardThenExileFromZones { who, .. } | Effect::ExileNamesakes { owner: who, .. } => player_has_target(who),
            Effect::ReturnGraveyardCardsToHand { .. }
            | Effect::PutGraveyardCardOntoBattlefield { .. }
            | Effect::RevealTopExileOnePerCardType { .. }
            | Effect::GrantForageGraveyardCreatureCastsThisTurn
            | Effect::MayCastCreatureFromGraveyardThisTurn
            | Effect::MayCastCreatureFromGraveyardThisTurnAs { .. }
            | Effect::GainControlWhileTriggerAuraAttached => false,
            // The fan-out ref can itself name a target ("each player other
            // than *its controller*" — Fractured Identity), so both halves.
            Effect::EachPlayerDoes { who, body } => {
                player_has_target(who) || body.requires_target()
            }
            // Resolution-time ChooseCards by the affected player; untargeted.
            // A `who: PlayerRef::Target(n)` makes the affected player a
            // real cast-time target (Quandrix Command mode 3).
            Effect::ShuffleGraveyardCardsIntoLibrary { who, .. } => player_has_target(who),
            Effect::LookTopNDeployPermanentsRestToHand { .. } => false,
            Effect::LookTopMayDeployAttacking { .. } => false,
            Effect::ExileTopUntilPermanentToBattlefieldOrHand => false,
            Effect::ExileTopUntilNonlandMayPlay { who, hand_unless_mv_below, .. } => {
                player_has_target(who)
                    || hand_unless_mv_below.as_ref().is_some_and(value_has_target)
            }
            Effect::ReturnGraveyardCreaturesUpToTotalPower { .. } => false,
            Effect::ReturnGraveyardCreaturesUpToTotalManaValue { .. } => false,
            Effect::ReturnGraveyardCardsToHandUpToTotalManaValue { .. } => false,
            Effect::LookTopMayRevealMatchToHandElseBottom { .. } => false,
            Effect::RevealHandDiscardAllMatching { who, .. }
            | Effect::RevealHand { who }
            | Effect::RevealTopOfLibrary { who }
            | Effect::RevealTopThenShuffle { who, .. }
            | Effect::RemoveAllPoison { who }
            | Effect::RemoveAllPlayerCounters { who }
            | Effect::RemoveAllRadCounters { who }
            | Effect::PlayerCantCastMatchingThisTurn { who, .. }
            | Effect::PlayerCantCastMatchingDuringTheirNextTurn { who, .. }
            | Effect::PlayersCantPlayFromHandUntilYourNextTurn { who }
            | Effect::PlayerCantActivateNonManaAbilitiesThisTurn { who }
            | Effect::PlayerCantActivateAbilitiesThisTurn { who }
            | Effect::ChooseFromHandToTopOfLibrary { who, .. }
            | Effect::GrantCreatureSpellsFlashThisTurn { who }
            | Effect::EachPlayerDrawsUpToElseGainsLife { who, .. }
            | Effect::GrantCreatureSpellsFlashUntilYourNextTurn { who } => player_has_target(who),
            Effect::CastFromGraveyardTopThisTurn
            | Effect::Doomsday
            | Effect::EachPlayerSacrificesGreatestManaValueUnlessPays
            | Effect::CoinFlipDoubleOrPreventNextDamage { .. } => false,
            Effect::TapLandsSharingProductionWith { land } => sel_has_target(land),
            Effect::DamageEachCreaturePerAura { .. }
            | Effect::SacrificeSourceUnlessTapCreature => false,
            Effect::NameCardTargetDiscardsMatching
            | Effect::NameCardExileMatchingAllZones
            | Effect::FertileImagination { .. }
            | Effect::GuildFeud
            | Effect::NameCardTargetDiscardsOneOrYouDraw => true,
            Effect::ChooseTypeRevealTopPartition { .. } => false,
            Effect::AethermagesTouch { .. } => false,
            Effect::IgnorantBliss => false,
            Effect::Dovescape => false,
            Effect::IsperiaReveal | Effect::ReflectNextSpellDamage => false,
            Effect::KindleTheCarnage => false,
            Effect::ChooseTwoColorsForSource | Effect::GainLifePerChosenColorOfCast => false,
            Effect::GraveBetrayalRegister | Effect::GraveBetrayalReanimate => false,
            Effect::TemptingOffer { body, .. } => body.requires_target(),
            Effect::ForEachOpponent { body } => body.requires_target(),
            Effect::JoinForces { body, .. } => body.requires_target(),
            // The accept branch's slot-0 player is bound at resolution; the
            // two that run in the controller's own context can demand a
            // cast-time target (Browbeat's drawer).
            Effect::PlayersMayAccept { if_any, otherwise, .. } => {
                if_any.requires_target() || otherwise.requires_target()
            }
            Effect::OnEachSpellCastThisTurn { .. } => false,
            Effect::PutExiledCreatureOntoBattlefield { .. } => false,
            Effect::DeployExiledCreature { what, .. } => sel_has_target(what),
            Effect::CopyCardAndCastFree { what }
            | Effect::CopyCardMayCast { what }
            | Effect::ExileOntoAttractionWithMidway { what }
            | Effect::ReassembleContraption { what }
            | Effect::CopyCardsAndCastFreeUpTo { what, .. }
            | Effect::CopyCardsAndCastFreeTotalMv { what, .. } => sel_has_target(what),
            Effect::ExileHand { who }
            | Effect::PlayerReturnsPermanentUnlessPaysLife { who, .. }
            | Effect::ChooseColorThenDiscardMatching { who }
            | Effect::ChooseCardTypeRevealHandDamage { who, .. }
            | Effect::ReturnCreaturesWithPowerGreaterThanHand { who } => player_has_target(who),
            Effect::CoinFlipDestroyLoop { win, lose, .. } => {
                sel_has_target(win) || sel_has_target(lose)
            }
            Effect::ThievesAuction
            | Effect::DimensionalBreach
            | Effect::MatchingCantBlockThisTurn { .. }
            | Effect::DimensionalBreachReturn
            | Effect::ExileYourCreaturesForDragons { .. }
            | Effect::ShuffleExiledPile
            | Effect::GrantActivatedAbilityToMatching { .. }
            | Effect::RevokeGrantedActivatedAbility { .. }
            | Effect::NextSpellThisTurnMayCostLife { .. }
            | Effect::EachPlayerSparesOneTheyDontControl
            | Effect::ReturnOnePerPermanentType { .. }
            | Effect::DistributeCountersFromSource { .. }
            | Effect::PlayerGainsShroudThisTurn { .. }
            | Effect::PlayerGainsProtectionFromChosenColor { .. }
            | Effect::PlayersWithMostSacrifice { .. }
            | Effect::OpponentsBlockWithAtMost { .. } => false,
            Effect::RedirectDamageToThisThisTurn { to } => sel_has_target(to),
            Effect::RedirectNextCombatDamageToController { what } => sel_has_target(what),
            Effect::ReselectAttackTarget { what, .. } => sel_has_target(what),
            Effect::RevealDrawnCardThenIf { then, .. } => then.requires_target(),
            Effect::MayDealPowerThenNoCombatDamage { dealer, to } => {
                sel_has_target(dealer) || sel_has_target(to)
            }
            Effect::SearchSameNameAs { who, subject, .. } => {
                player_has_target(who) || sel_has_target(subject)
            }
            Effect::ExileChosenFromHandOrGraveyard { who, .. }
            | Effect::ExileFromGraveyard { who, .. }
            | Effect::ExileBottomOfGraveyard { who }
            | Effect::RevealTopChooseToGraveyard { who, .. }
            | Effect::MillAddManaForColoredSymbols { who } => player_has_target(who),
            Effect::GainControlAndReattachAura { what } | Effect::ReattachAura { what, .. } => sel_has_target(what),
            Effect::AddMusicCounterGrantUpkeepToll { what } => sel_has_target(what),
            Effect::RemoveBlockerThenReblock { what, .. } | Effect::RemoveFromCombatUnblocking { what } => sel_has_target(what),
            Effect::BounceStealAttachmentsReattach { what } => sel_has_target(what),
            Effect::DiscardUnlessKind { who, count, .. } => {
                player_has_target(who) || value_has_target(count)
            }
            Effect::RevealTopToHandLoseLifeRepeat => false,
            Effect::Demonstrate => false,
            Effect::Cipher => false,
            Effect::Myriad | Effect::CopiesAttackEachOtherOpponent { .. } => false,
            Effect::TokenCopyAttackingUntilEndOfCombat { source, .. } => sel_has_target(source),
            Effect::RevealUntilSharesCardTypeToBattlefield { with } => sel_has_target(with),
            Effect::JoinCombatAttacking { what }
            | Effect::JoinCombatAttackingChosen { what, .. }
            | Effect::JoinCombatAttackingUntapped { what, .. }
            | Effect::JoinCombatAttackingPlayer { what, .. } => sel_has_target(what),
            Effect::Enlist | Effect::NoteExploited => false,
            Effect::EnlistThen { then } => then.requires_target(),
            Effect::StudyTopCard { .. } => false,
            Effect::ExileTopWithCounters { .. } => false,
            Effect::GrantPlayFromTopThisTurn | Effect::GrantPlayFromTopPayLifeThisTurn => false,
            Effect::HoneFromHand { .. } => false,
            // "Target opponent may put …" (Wumpus Aberration) rides `who`.
            Effect::PutFromHandOntoBattlefield { who, .. } => player_has_target(who),
            Effect::PutFromHandOrCommandZoneOntoBattlefield { .. } | Effect::OverTriggerBatch { .. } => false,
            Effect::DeployCreatureFromHandAttacking { .. } => false,
            Effect::LockCreatureAndPlaneswalkerCasts => false,
            Effect::ExileTopFaceDownTokenReturns { .. } => false,
            Effect::DeployLandsFromHandAndGraveyard { .. } => false,
            Effect::Manifest { who, amount } => {
                player_has_target(who) || value_has_target(amount)
            }
            Effect::ManifestFromHand { who, count, .. } => {
                sel_has_target(who) || value_has_target(count)
            }
            Effect::WishToHand { .. } | Effect::PlayFromOutsideThisTurn => false,
            Effect::WishPairOpponentChooses => false,
            Effect::WishToHandOrFaceUpExile { .. } => false,
            Effect::SacrificeAllButOnePerType { who, .. }
            | Effect::SacrificeAllButOnePerTypeYouChoose { who } => sel_has_target(who),
            // The Oath cycle picks its own opponent at resolution.
            Effect::OathCatchUp { .. }
            | Effect::GainControlWhileSourceAttached
            | Effect::SacrificeEachUnlessPays { .. } => false,
            Effect::AttackMandateNextTurn { who } => player_has_target(who),
            Effect::ExileSpellWithDelayCounters { what, count } => {
                sel_has_target(what) || value_has_target(count)
            }
            Effect::MoveAllCountersOfKind { from, to, .. } | Effect::MoveOneOfEachAbsentKind { from, to } => {
                sel_has_target(from) || sel_has_target(to)
            }
            Effect::EachPlayerKeepsOneSacrificeRest { who, .. } => sel_has_target(who),
            Effect::RevealRandomDiscardNonland { who, .. }
            | Effect::RevealRandomFromHand { who }
            | Effect::RandomHandCardDeployOrCastFree { who } => sel_has_target(who),
            // Search-library / counter-all effects pick no cast-time target.
            Effect::SearchLibraryCreaturesUpToTotalManaValue { .. }
            | Effect::CounterAllOtherSpellsDrawPer
            | Effect::CounterAllOtherSpells
            | Effect::GuessManaValueAgainstValue { .. }
            | Effect::AddOneOfAChosenCounterToEach { .. } => false,
            Effect::CopySpellNonLegendary { what } => sel_has_target(what),
            Effect::DestroyTargetsPolymorph { .. } => true,
            Effect::DestroyTargets { .. } => true,
            Effect::DealHalfLifeDamage { .. } => false,
            Effect::Champion { .. } | Effect::SoulbondPair => false,
            Effect::ExileUpToNFromGraveyards { count, of, .. } => {
                value_has_target(count) || of.as_ref().is_some_and(player_has_target)
            }
            Effect::SpellTaxUntilYourNextTurn { .. } => false,
            Effect::CreateTokenAttachedTo { target, .. } => sel_has_target(target),
            Effect::CreateTokenAttachedToEach { target, .. } => sel_has_target(target),
            Effect::ReturnDyingSubjectAttachmentsTo { host, .. } | Effect::AttachSourcesFormerEquipmentTo { host } => {
                sel_has_target(host)
            }
            Effect::CreateTokenCopyOfAttachedToEach { source, hosts } => {
                sel_has_target(source) || sel_has_target(hosts)
            }
            Effect::TreasurePerPairedManaValueInHand { .. } => false,
            Effect::ExileSelfForetold => false,
            Effect::ManifestDread { who } => player_has_target(who),
            Effect::ManifestDreadRepeatThenCounters { .. } => false,
            Effect::Cloak { .. } => false,
            Effect::CloakPileWithTop { what, count, .. } => sel_has_target(what) || value_has_target(count),
            Effect::CatchUpBasicLands { .. } => false,
            Effect::ExileUntilDuplicateName { .. } => false,
            Effect::ExileFromHandTaxed { from, .. } => sel_has_target(from),
            Effect::Hideaway { .. } => false,
            Effect::NthResolutionThisTurn { branches } => {
                branches.iter().any(|e| e.requires_target())
            }
            Effect::SacrificeSource => false,
            Effect::ExileSource => false,
            Effect::SacrificeSourceUnlessSacrifice { .. } => false,
            Effect::GrantNextInstantOrSorceryDiscountThisTurn { .. } => false,
            Effect::GrantNextSpellDiscountThisTurn { amount } => value_has_target(amount),
            Effect::ReturnSelfAsEnchantment => false,
            Effect::ReturnSelfRetypedWithCounters { .. } => false,
            Effect::ReturnSelfTappedWithCounters { .. } => false,
            Effect::ReturnSelfTapped => false,
            Effect::ReturnSelf => false,
            Effect::ExileAndReturnSelfWithSaddler => false,
            Effect::ReturnTopCreatureFromGraveyard { .. } => false,
            Effect::Transform { what } => sel_has_target(what),
            Effect::BecomeRenowned { what } | Effect::Harness { what } => sel_has_target(what),
            Effect::Flip { what } => sel_has_target(what),
            Effect::Meld { .. } => false,
            Effect::SpellsCostLessThisTurn { .. } => false,
            Effect::SpellsCostLessThisTurnByValue { .. } => false,
            Effect::NameSpellsCostLessThisTurn { .. } => false,
            Effect::FaceDownSpellsCostLessThisTurn { .. } => false,
            Effect::NextFaceDownSpellCostsLessThisTurn { .. } => false,
            Effect::GrantSpellsFlashThisTurn { .. } => false,
            Effect::EachPlayerKeepsTotalPowerAtMost { .. } => false,
            Effect::ExchangeLifeWithSourceToughness | Effect::ExchangeLifeWithSourcePower => false,
            Effect::ExchangePlayerLifeWithSourceToughness { .. } => false,
            Effect::RadOnCastUntilEndOfTheirNextTurn { .. } => false,
            Effect::NoteCreatureTypeOf { what } => sel_has_target(what),
            Effect::OpponentsBidDamageForFreeCast { .. } => false,
            Effect::GiveContractCounter { .. } => false,
            Effect::SetXOfTriggering { .. } => false,
            Effect::ManifestOneOfTopTwoRestTopOrBottom { .. } => false,
            Effect::SecretNumbersMatch { on_match, on_miss, .. } => {
                on_match.requires_target() || on_miss.requires_target()
            }
            Effect::EnchantedPlayerPaysPerArtifactOrNoAttacks => false,
            Effect::ReturnSomeExiledWithSourceRestToBottom { .. } => false,
            Effect::DestroyWithinTotalManaValue { .. } => false,
            Effect::ReturnToBattlefieldAttachedToPlayer { what, host } => {
                sel_has_target(what) || player_has_target(host)
            }
            Effect::SearchAttachToPlayer { host, .. } => player_has_target(host),
            Effect::ReattachPlayerAurasToOpponents { from, then, .. } => {
                player_has_target(from) || then.as_deref().is_some_and(Effect::requires_target)
            }
            Effect::EachOtherPlayerMayCopy { what, except } => sel_has_target(what) || player_has_target(except),
            Effect::SwitchBlockers { first, second } => sel_has_target(first) || sel_has_target(second),
            Effect::SearchCombine { host, .. } => sel_has_target(host),
            Effect::CombineWithHost { card, host } => sel_has_target(card) || sel_has_target(host),
            Effect::RollToVisitAttractions | Effect::ClaimThePrize => false,
            Effect::NextRollExtraDieThisTurn { who } => player_has_target(who),
            Effect::RemoveCountersFromAmongDrawAndLoseLife => false,
            Effect::RepeatWhileClashWon { body } => body.requires_target(),
            Effect::RepeatWhileMay { body, .. } | Effect::RepeatWhile { body, .. } => body.requires_target(),
            Effect::TokenCopyTappedAttacking { source } => sel_has_target(source),
            Effect::OwnerShufflesInExilesTopPlaysOrCasts { what } => sel_has_target(what),
            Effect::DoubleXOfSpell { .. } | Effect::EntryCounterRider { .. } => false,
            Effect::PutFaceDownOntoBattlefield { what, .. } | Effect::PutFaceDownAsNotedSpell { what, .. } => {
                sel_has_target(what)
            }
            Effect::GrantKeywordsToSpell { what, .. }
            | Effect::SpellEntersWithCounters { what, .. }
            | Effect::SpellGainsKeyword { what, .. }
            | Effect::SpellBecomesCreature { what, .. }
            | Effect::SpellReturnsToHandOnResolve { what }
            | Effect::SpellGainsTrigger { what, .. } => sel_has_target(what),
            Effect::CastFromHandWithoutPaying { .. }
            | Effect::MayCastFromHandOrGraveyardForLife { .. }
            | Effect::GraveyardCardsGainUnearthThisTurn { .. } => false,
            // The chosen source is a choice, not a target (CR 615.7), but `to`
            // (where the shield lands) and `redirect_to` (where the damage
            // goes) are printed "target" (Charm Peddler). Answering `false`
            // left `ctx.targets` empty, so no `PreventionShield` was built and
            // the Circle-shaped cards did nothing.
            Effect::PreventAllButOneFromChosenSource { .. } => false,
            Effect::PreventNextDamageFromChosenSource { to, redirect_to, .. } => {
                to.as_ref().is_some_and(sel_has_target)
                    || redirect_to.as_ref().is_some_and(sel_has_target)
            }
            // "Target spell becomes the color of your choice" — the colour is
            // the choice, the spell is the target.
            Effect::SpellBecomesChosenColor { what, .. } => sel_has_target(what),
            // "Exile target permanent, then …" — the branch body runs on the
            // victim's side and can declare its own slot.
            Effect::ExileThenBranchByController { what, theirs } => {
                sel_has_target(what) || theirs.requires_target()
            }
            Effect::RevealTopPayOrTake { .. } => false,
            Effect::DigForLandToBattlefield { .. } => false,
            Effect::Tribute { otherwise, .. } => otherwise.requires_target(),
            Effect::Seq(v) | Effect::SlotGroups(v) => v.iter().any(|e| e.requires_target()),
            Effect::AsSubjectsAbility(e) => e.requires_target(),
            Effect::If { cond, then, else_ } => {
                pred_has_target(cond) || then.requires_target() || else_.requires_target()
            }
            Effect::ForEach { selector, body } | Effect::ForEachChosen { from: selector, body, .. } => {
                sel_has_target(selector) || body.requires_target()
            }
            Effect::Repeat { count, body } => value_has_target(count) || body.requires_target(),
            Effect::FlipCoin { count, on_heads, on_tails } => {
                value_has_target(count)
                    || on_heads.requires_target()
                    || on_tails.requires_target()
            }
            Effect::ManaClash { opponent } => sel_has_target(opponent),
            Effect::FlipCoinsUntilLoseOrStop { tiers } => {
                tiers.iter().any(|(_, e)| e.requires_target())
            }
            Effect::FlipCoinsChooseCount { per_win, per_loss, all_won, .. } => {
                per_win.requires_target()
                    || per_loss.requires_target()
                    || all_won.requires_target()
            }
            Effect::MoveCounters { from, to, amount, .. } => {
                sel_has_target(from) || sel_has_target(to) || value_has_target(amount)
            }
            Effect::PutCountersOf { from, to } => sel_has_target(from) || sel_has_target(to),
            Effect::SpellGainsSunburst { what } => sel_has_target(what),
            Effect::FreeSpellsFromHandThisTurn => false,
            Effect::ChooseCardTypeForSource | Effect::ChooseCardTypeFromForSource { .. } => false,
            Effect::PlayFromGraveyardThisTurn
            | Effect::Adapt { .. }
            | Effect::CastFromGraveyardsThisTurn { .. }
            | Effect::ExileYourGraveyardBoundThisTurn
            | Effect::GlimpseOfTomorrow
            | Effect::AttackElsewhereUntilYourNextTurn { .. }
            | Effect::CollisionOfRealms
            | Effect::GarthOneEye { .. }
            | Effect::GristPlusOne => false,
            // Targets a spell on the stack.
            Effect::ChefsKiss => true,
            Effect::AdjustBattleDefense { what } => sel_has_target(what),
            // Sorrow's Path: both blocker slots are targets (slot 1 lives
            // in `b`, which the shared `a: what` group could not see).
            Effect::SwapBlockAssignments { a, b } => sel_has_target(a) || sel_has_target(b),
            // Targets an opponent (player slot 0).
            Effect::OpponentRevealsPickToBattlefield { .. } => true,
            Effect::RollDie { count, results, .. } => {
                value_has_target(count) || results.iter().any(|(_, _, e)| e.requires_target())
            }
            Effect::RollTwoDiceAssign { first, second, .. }
            | Effect::AssignTwoDieResults { first, second, .. } => {
                first.requires_target() || second.requires_target()
            }
            Effect::EachPlayerRollsSourceCantAttackHighest { .. } => false,
            Effect::CopySpellForEachOtherLegalTarget { what } => sel_has_target(what),
            Effect::CasterCopiesSpellForEachOtherMatchingTarget { what, .. } => sel_has_target(what),
            Effect::SpellDiscountUntilYourNextTurn { who, .. } => player_has_target(who),
            Effect::ChooseMode(modes) | Effect::AsEntersChooseMode(modes) => {
                modes.iter().any(|e| e.requires_target())
            }
            Effect::ChooseN { modes, .. } => modes.iter().any(|e| e.requires_target()),
            // ChooseUpToN's modes are self-targeting (chosen at resolution).
            Effect::ChooseUpToN { .. } => false,
            Effect::Escalate { modes, .. } => modes.iter().any(|e| e.requires_target()),
            // Spree targets are supplied per chosen mode at cast time and
            // consumed at resolution; no fixed cast-time slot is demanded.
            Effect::Spree { .. }
            | Effect::Tiered { .. }
            | Effect::ChooseModesCast { .. }
            | Effect::ChooseModesByPoints { .. }
            | Effect::ChooseUnchosenMode { .. }
            | Effect::ChooseUnchosenModeThisTurn { .. } | Effect::ChooseModeNotLastCombat { .. } => false,
            Effect::MayDoBy { who, body, .. } => {
                player_has_target(who) || body.requires_target()
            }
            Effect::MayDo { body, .. }
            | Effect::CapTargetsAtX { body }
            | Effect::TargetsExactlyX { body }
            | Effect::OneSearch { body, .. }
            | Effect::CapTargetsAt { body, .. }
            | Effect::DamageThisWayExiles { body }
            | Effect::ForEachOpponentTarget { body }
            | Effect::ForEachPlayerTarget { body }
            | Effect::BindTargetSlot { body, .. }
            | Effect::BindTargetObjects { body, .. }
            | Effect::BindScratch { body, .. }
            | Effect::PickLetterThen { then: body, .. }
            | Effect::WithRandomOpponent { body }
            | Effect::WithRandomPlayer { body }
            | Effect::IgnoreAllButHighestRoll { roll: body, .. } => body.requires_target(),
            Effect::MayPayX { body, .. } | Effect::MayPayXTimes { body, .. } | Effect::MayPayXPlus { body, .. } | Effect::MayPayXOfColor { body, .. } | Effect::MayPayXUpTo { body, .. } => body.requires_target(),
            Effect::OptionalTargets { body, .. } => body.requires_target(),
            Effect::WithX { body, .. } => body.requires_target(),
            Effect::WithSacrificedPt { body, .. } => body.requires_target(),
            Effect::WithTappedPower { body, .. }
            | Effect::WithTreasureManaSpent { body, .. }
            | Effect::WithCountersRemovedAsCost { body, .. }
            | Effect::WithTriggerBatch { body, .. }
            | Effect::WithPaidCosts { body, .. } => {
                body.requires_target()
            }
            Effect::WithCastDiscards { body, .. } | Effect::WithRevealedForCost { body, .. }
            | Effect::WithDiscardedForCost { body, .. }
            | Effect::IfDiscardedForCost { then: body, .. }
            | Effect::ExileFaceDown { body }
            | Effect::MayPickFromHand { body }
            | Effect::CopiesAreColor { body, .. }
            | Effect::Investigate { body } => {
                body.requires_target()
            }
            Effect::OnYourNextSpellCastThisTurn { body }
            | Effect::OnYourNextExhaustActivationThisTurn { body }
            | Effect::OnYourNextAttackThisTurn { body }
            | Effect::OnYourNextInstantSorceryThisTurn { body }
            | Effect::OnYourNextSpellOfTypeThisTurn { body, .. }
            | Effect::OnYourNextSpellMatchingThisTurn { body, .. }
            | Effect::OnEachSpellYouCastUntilEndOfYourNextTurn { body }
            | Effect::OnYourNextNamedSpellThisTurn { body } => body.requires_target(),
            Effect::SearchSplitWithOpponent { .. } => false,
            Effect::FactOrFiction { .. } => false,
            Effect::ReanimateAurasExileEot => false,
            Effect::AllureOfTheUnknown => false,
            Effect::PossibilityStorm
            | Effect::KnowledgePool
            | Effect::PermanentsEnterTappedThisTurn
            | Effect::CreaturesFromExileShuffleThisTurn
            | Effect::MayExileFromHandSuspended { .. }
            | Effect::ExileFromHandWithTimeCountersThenTick { .. }
            | Effect::RemoveTimeCountersFromSuspended { .. }
            | Effect::ExileAllButConvokerKin
            | Effect::CastFromHandPayingSuspendCost => false,

            Effect::ReturnResolvingSpellToHand => false,
            Effect::ExileResolvingSpell => false,
            Effect::EndMayPlayOnCardsExiledWithSource => false,
            Effect::SilencePlayersThisTurn { who }
            | Effect::SilencePlayersUntilTheirNextTurn { who }
            | Effect::NextDrawThisTurnBecomesImpulse { who } => player_has_target(who),
            Effect::PayAnyTime { who, paid, unpaid, .. } => {
                player_has_target(who) || paid.requires_target() || unpaid.requires_target()
            }
            Effect::MayPayBy { who, body, else_, .. } => {
                player_has_target(who)
                    || body.requires_target()
                    || else_.as_ref().is_some_and(|e| e.requires_target())
            }
            Effect::MayPay { body, .. } | Effect::MayPayValue { body, .. } | Effect::MayPayLife { body, .. } => {
                body.requires_target()
            }
            Effect::MaySacrifice { then, else_, .. }
            | Effect::MaySacrificeSource { then, else_, .. }
            | Effect::MayTap { then, else_, .. }
            | Effect::MayDiscard { then, else_, .. }
            | Effect::MayDiscardMatching { then, else_, .. } => {
                then.requires_target()
                    || else_.as_ref().is_some_and(|e| e.requires_target())
            }
            Effect::Process { then, .. } => then.requires_target(),
            Effect::CollectEvidence { amount, then } => {
                value_has_target(amount) || then.requires_target()
            }
            Effect::CollectEvidenceX { then } => then.requires_target(),
            Effect::Forage { then } => then.requires_target(),
            Effect::Endure { target, n } => sel_has_target(target) || value_has_target(n),
            // Earthbend targets a land you control; blight chooses at resolution.
            Effect::Earthbend { .. } => true,
            Effect::Blight { .. } => false,
            Effect::Airbend { what } => sel_has_target(what),
            Effect::IfRevealFromHand { then, else_, .. } => {
                then.requires_target() || else_.requires_target()
            }
            Effect::DealDamage { to, amount }
            | Effect::EachControlledCreatureDealsDamage { to, amount } => {
                sel_has_target(to) || value_has_target(amount)
            }
            Effect::DealDamageExcessToController { to, amount } => {
                sel_has_target(to) || value_has_target(amount)
            }
            Effect::RadianceDamage { subject, amount }
            | Effect::SameNameDamage { subject, amount } => {
                sel_has_target(subject) || value_has_target(amount)
            }
            // Divided damage always targets (one or more chosen targets).
            Effect::DealDamageDivided { .. } | Effect::PreventNextDamageDivided { .. } => true,
            Effect::DealDamageDividedEvenly { .. } => true,
            Effect::CreateTokenBlocking { .. } => true,
            Effect::CreateTokenBlockingThat { .. } => false,
            Effect::SupportCounters { .. } => true,
            Effect::DistributeCounters { .. } => true,
            Effect::ApplyToTargets { .. } => true,
            Effect::DeliverUntoEvil { .. } | Effect::ReanimateTargetsForLife { .. } => true,
            Effect::FinaleOfPromise => true,
            Effect::Fight { attacker, defender } => {
                sel_has_target(attacker) || sel_has_target(defender)
            }
            Effect::DealDamageToEachOther { first, second, first_amount, second_amount } => {
                sel_has_target(first)
                    || sel_has_target(second)
                    || value_has_target(first_amount)
                    || value_has_target(second_amount)
            }
            Effect::TapMatchingDealPowerAndTakeDivided { target, .. } => sel_has_target(target),
            Effect::CreateTokensToFightEach { .. } => false,
            Effect::DealDamageEqualToPower { source, target } => {
                sel_has_target(source) || sel_has_target(target)
            }
            Effect::DealDamageFrom { source, to, amount } => {
                sel_has_target(source) || sel_has_target(to) || value_has_target(amount)
            }
            Effect::DealDamageEqualToPowerToEach { source, targets, .. } => {
                sel_has_target(source) || sel_has_target(targets)
            }
            Effect::EachDealsDamageEqualToPower { dealers, target } => {
                sel_has_target(dealers) || sel_has_target(target)
            }
            Effect::EachDealsDamage { dealers, to, amount } => {
                sel_has_target(dealers) || sel_has_target(to) || value_has_target(amount)
            }
            Effect::ExchangeControl { a, b }
            | Effect::ExchangeSpellAndCreatureControl { a, b }
            | Effect::ExchangeTextBoxes { a, b, .. }
            | Effect::ExchangePower { a, b, .. }
            | Effect::WeldArtifacts { a, b } => {
                sel_has_target(a) || sel_has_target(b)
            }
            Effect::RedirectNextDamage { target, to, .. }
            | Effect::PreventNextDamageAndDeal { target, to, .. } => {
                sel_has_target(target) || sel_has_target(to)
            }
            Effect::ExchangeControlChoosing { with, .. } => sel_has_target(with),
            Effect::GainLife { who, amount } | Effect::LoseLife { who, amount } => {
                sel_has_target(who) || value_has_target(amount)
            }
            Effect::LoseHalfLife { who, .. }
            | Effect::LoseLifePerControlled { who, .. }
            | Effect::MillHalf { who, .. }
            | Effect::MillThenDrawPerType { who, .. }
            | Effect::DiscardHalf { who, .. }
            | Effect::DoubleLife { who }
            | Effect::SacrificeHalf { who, .. }
            | Effect::SacrificeAllButN { who, .. }
            | Effect::SacrificeOneOfEach { who, .. } => sel_has_target(who),
            Effect::ShuffleSelfIntoLibrary => false,
            Effect::ShuffleSelfRevealUntilSameNameToBattlefield => false,
            Effect::SetLifeTotal { who, amount } => {
                sel_has_target(who) || value_has_target(amount)
            }
            Effect::Learn { who } => player_has_target(who),
            Effect::ExchangeLifeTotals { a, b } | Effect::ExchangeCreaturesBetween { a, b } => sel_has_target(a) || sel_has_target(b),
            Effect::Drain { from, to, amount } | Effect::DrainLifeLost { from, to, amount } => {
                sel_has_target(from) || sel_has_target(to) || value_has_target(amount)
            }
            Effect::DiscardHandDrawThatMany { who } | Effect::DiscardHandDrawThatManyLess { who, .. } => {
                sel_has_target(who)
            }
            Effect::LureCreaturesToSourceNextTurn { who, .. }
            | Effect::AttackIfAbleDuringTheirNextTurn { who }
            | Effect::AttackIfAbleThisTurn { who } => sel_has_target(who),
            Effect::Draw { who, amount }
            | Effect::Mill { who, amount }
            | Effect::MillUntilLands { who, lands: amount }
            | Effect::MillUntilMatching { who, max: amount, .. }
            | Effect::ExileTopOfLibrary { who, amount, .. }
            | Effect::ExileTopMintPerChosenColor { who, amount, .. } => {
                sel_has_target(who) || value_has_target(amount)
            }
            Effect::MillTwoRepeatSharing { who, .. } => sel_has_target(who),
            Effect::ExileBottomOfLibraryLinked { amount } => value_has_target(amount),
            Effect::MillThenToHand { amount, .. } => value_has_target(amount),
            Effect::MillThenToHandN { amount, take, .. } => {
                value_has_target(amount) || value_has_target(take)
            }
            Effect::Discard { who, amount, .. } => sel_has_target(who) || value_has_target(amount),
            Effect::DiscardOneOfDrawn { count } => value_has_target(count),
            Effect::PlayerMayStampSourceTurn { who } => sel_has_target(who),
            Effect::DiscardMatchingAtRandom { who, .. } => player_has_target(who),
            Effect::ExileFromHand { who, amount } | Effect::ExileFromHandLinked { who, amount } => {
                sel_has_target(who) || value_has_target(amount)
            }
            Effect::ExileFromHandCopyCreature { who } => sel_has_target(who),
            Effect::CastUpToNFromOpponentsExile { count } => value_has_target(count),
            Effect::DiscardAnyNumber { who, .. } => sel_has_target(who),
            Effect::SetNoMaxHandSize { who }
            | Effect::NoMaxHandSizeUntilNextTurn { who }
            | Effect::LookAtHand { who }
            | Effect::PutCardFromHandOnTopOfLibrary { who } => sel_has_target(who),
            Effect::PutCardsFromHandOnBottom { who, count } => {
                sel_has_target(who) || value_has_target(count)
            }
            Effect::LookTopExileOneOfN { who, .. }
            | Effect::LookTopExileOneFaceDownMayPlay { who, .. }
            | Effect::NameCardRevealUntilThenBin { who }
            | Effect::NameCardThenRevealTopBin { who }
            | Effect::BottomHandThenDrawThatMany { who } => {
                matches!(who, PlayerRef::Target(_))
            }
            Effect::SetMaxHandSize { who, size } | Effect::ReduceMaxHandSize { who, by: size } => {
                sel_has_target(who) || value_has_target(size)
            }
            Effect::Scry { who, amount }
            | Effect::Surveil { who, amount }
            | Effect::LookAtTop { who, amount }
            | Effect::RearrangeTop { who, amount }
            | Effect::LookTopArrangeTopOrBottom { who, amount }
            | Effect::OrderLibraryBottom { who, count: amount } => {
                player_has_target(who) || value_has_target(amount)
            }
            Effect::LookPickToHand(lp) => {
                player_has_target(&lp.who) || value_has_target(&lp.count)
            }
            Effect::LookTopKeepMatchingOnTop { who, count, .. } => {
                player_has_target(who) || value_has_target(count)
            }
            Effect::RevealTopTakeOnePerType { who, count } => {
                player_has_target(who) || value_has_target(count)
            }
            Effect::RevealTopTakeMatchingToHand { who, count, .. }
            | Effect::RevealTopMatchingToGraveyard { who, count, .. }
            | Effect::RevealTopTakeMatchingRestToGraveyard { who, count, .. } => {
                player_has_target(who) || value_has_target(count)
            }
            Effect::ExileLibraryExceptBottom { who, keep } => {
                player_has_target(who) || value_has_target(keep)
            }
            Effect::ExileLibraryThenTopFromExile { .. } => false,
            Effect::PersistUndyingReturn { .. } => false,
            Effect::Explore { who } | Effect::ExploreAfterScry { who } => sel_has_target(who),
            Effect::Goad { what }
            | Effect::LureTargetToSourceNextTurn { what }
            | Effect::GoadForTheGame { what }
            | Effect::Ungoad { what }
            | Effect::GoadWhile { what, .. }
            | Effect::ReturnSelfAttachedTo { host: what }
            | Effect::ReturnSelfTransformedAttachedTo { host: what }
            | Effect::GrantCantAttackYou { what, .. } => sel_has_target(what),
            Effect::Suspect { what } | Effect::ClearSuspected { what } | Effect::StripCommander { what } => sel_has_target(what),
            Effect::ReplaceCreatureTypeText { what, .. } => sel_has_target(what),
            Effect::Detain { what } => sel_has_target(what),
            Effect::Fateseal { who, amount } => {
                player_has_target(who) || value_has_target(amount)
            }
            Effect::DigToHandLoseLife { count, life_per_card } => {
                value_has_target(count) || value_has_target(life_per_card)
            }
            Effect::Discover { n, .. } => value_has_target(n),
            Effect::Monstrosity { n } => value_has_target(n),
            Effect::Move { what, to } => sel_has_target(what) || zonedest_has_target(to),
            Effect::BottomInRandomOrder { what } => sel_has_target(what),
            Effect::MoveChosen { from, to, .. }
            | Effect::MoveWithinTotalManaValue { from, to, .. } => {
                sel_has_target(from) || zonedest_has_target(to)
            }
            Effect::Search { who, to, .. } | Effect::SearchZones { who, to, .. } => {
                player_has_target(who) || zonedest_has_target(to)
            }
            // `count` may name the target the search is keyed on ("the same
            // name as target creature" — Pack Hunt, Mask of the Mimic).
            Effect::SearchUpToN { who, to, count, .. } => {
                player_has_target(who) || zonedest_has_target(to) || value_has_target(count)
            }
            Effect::SearchPickedBy { who, picker, to, .. } => {
                player_has_target(who) || player_has_target(picker) || zonedest_has_target(to)
            }
            Effect::Specialize { .. } | Effect::GetBoonNoting { .. } | Effect::SeekPrevalentType => false,
            Effect::NotePrevalentTypes { who, .. } => player_has_target(who),
            Effect::Heist { who } => player_has_target(who),
            Effect::HeistTake { what } => sel_has_target(what),
            Effect::SeekAmongTop { count, .. } => value_has_target(count),
            Effect::ForgetChosenModes | Effect::RandomMissingToken { .. } | Effect::SearchTopThird | Effect::DoubleTeam | Effect::GetBoon { .. } | Effect::SpendBoon { .. } | Effect::MarkTriggeredOnce => false,
            Effect::SpellEntersWithKeywordCounter { what, .. }
            | Effect::SpellEntersTapped { what }
            | Effect::GainRandomMissingColor { what }
            | Effect::FaceUpCostsLess { what, .. } => sel_has_target(what),
            Effect::AddCounterToBuriedSource { .. }
            | Effect::WatchHandArrivals
            | Effect::ChooseHandColorsForSource { .. }
            | Effect::CastRandomCopyFree { .. }
            | Effect::TokenOfRandomCard { .. } => false,
            Effect::PreventRandomEachTimeThisTurn { target, .. } => sel_has_target(target),
            Effect::NextSpellCosts { who, less, .. } => player_has_target(who) || value_has_target(less),
            Effect::ForgePlaneswalker { from: what, .. }
            | Effect::GrantWarpThisTurn { what, .. }
            | Effect::ManifestCards { what }
            | Effect::LoseNonManaAbilities { what } => sel_has_target(what),
            Effect::WhenWinsFight { winner, loser, .. } => sel_has_target(winner) || sel_has_target(loser),
            Effect::ExchangeBasePowerPerpetually { a, b } => sel_has_target(a) || sel_has_target(b),
            Effect::SeekByCardType { with, count, .. } => sel_has_target(with) || value_has_target(count),
            Effect::DiscardThese { what, .. } | Effect::DiscardTheseLater { what, .. } => sel_has_target(what),
            Effect::Conjure(c) => {
                player_has_target(&c.who)
                    || value_has_target(&c.count)
                    || zonedest_has_target(&c.to)
                    || matches!(&c.what, crate::effect::Conjured::DuplicateOf(s) if sel_has_target(s))
            }
            Effect::Perpetually { what, change } => {
                sel_has_target(what)
                    || [&change.pump, &change.base_pt]
                        .into_iter()
                        .flatten()
                        .any(|(p, t)| value_has_target(p) || value_has_target(t))
                    || [&change.cost_less, &change.intensify, &change.base_power].into_iter().flatten().any(value_has_target)
            }
            Effect::Seek { who, to, count, .. } => {
                player_has_target(who) || zonedest_has_target(to) || value_has_target(count)
            }
            Effect::ReturnRandomFromGraveyard { who, count, .. } => {
                player_has_target(who) || value_has_target(count)
            }
            Effect::ShuffleGraveyardIntoLibrary { who }
            | Effect::ShuffleHandAndGraveyardIntoLibrary { who }
            | Effect::ShuffleEverythingOwnedIntoLibrary { who }
            | Effect::ShuffleFilteredGraveyardIntoLibraryGainLife { who, .. } => {
                player_has_target(who)
            }
            Effect::ExchangeHandAndGraveyard { who } | Effect::ExchangeHandAndLibrary { who } => {
                player_has_target(who)
            }
            Effect::GameOfChaosRound { opponent, .. } => player_has_target(opponent),
            Effect::CopyNextInstantSorceryThisTurn { .. } => false,
            Effect::ShuffleLibrary { who } | Effect::ExchangeGreatest { with: who, .. } => player_has_target(who),
            Effect::ReduceSpeedIfFastest { who } => player_has_target(who),
            Effect::ResetCommanderTax | Effect::EndMonarchy => false,
            Effect::BecomeCopyOfRandomCard { what, .. }
            | Effect::SpellBecomesCopyOf { what, .. }
            | Effect::CopyChapterOf { what, .. } => sel_has_target(what),
            Effect::StakeLife { against, won } => player_has_target(against) || won.requires_target(),
            Effect::ForgetCommanderDamage { what } | Effect::MakeCommander { what } => sel_has_target(what),
            Effect::SearchSplitOpponentChooses { opponent, .. } => sel_has_target(opponent),
            Effect::RedirectSpellTargetToSelf { what } => sel_has_target(what),
            Effect::ExchangeCreatureControlWith { who, .. } => sel_has_target(who),
            Effect::DoubleDamageFromSourceThisTurn { what }
            | Effect::NextCombatDamageThisTurn { what, .. }
            | Effect::TripleCombatDamageToYourOpponentsUntilYourNextTurn { what } => sel_has_target(what),
            Effect::RedirectYourDamageToChosen { what, .. }
            | Effect::BearYourCreaturesDamage { what }
            | Effect::RedirectYourCombatDamageToTarget { what }
            | Effect::PreventAllDamageFromTargetThisTurn { what, .. }
            | Effect::BottomThenRevealUntilCreature { what }
            | Effect::ExchangeControlWithSharedType { what }
            | Effect::GainAllActivatedAbilitiesOf { what, .. } => sel_has_target(what),
            Effect::AddManaKeptThisTurn { who, .. }
            | Effect::AddManaKeptThisTurnCount { who, .. }
            | Effect::AddManaKeptThisTurnAnyColors { who, .. }
            | Effect::AddManaKeptThisTurnOfColors { who, .. }
            | Effect::AddManaKeptThisTurnAnyOneColor { who, .. }
            | Effect::AddColorlessKeptThisTurn { who, .. }
            | Effect::CommanderToHand { who }
            | Effect::PutCommanderOntoBattlefield { who, .. } => player_has_target(who),
            Effect::AddManaEqualToPermanentCost { .. }
            | Effect::Firebend { .. }
            | Effect::AddRedUntilEndOfCombat { .. } => false,
            Effect::AddMana { who, pool } => {
                player_has_target(who) || match pool {
                    ManaPayload::Colorless(v)
                    | ManaPayload::AnyOneColor(v)
                    | ManaPayload::AnyColors(v)
                    | ManaPayload::DifferentColors(v)
                    | ManaPayload::AnyTypeALandYouControlCouldProduce(v) => value_has_target(v),
                    ManaPayload::OfColor(_, v) | ManaPayload::OfColors(_, v) => value_has_target(v),
                    ManaPayload::EachOfDifferentColors { .. }
                    | ManaPayload::AnyTypeTriggerSourceProduces
                    | ManaPayload::AnyTypeAGateYouControlCouldProduce
                    | ManaPayload::AnyTypeSacrificedLandProduces
                    | ManaPayload::AnyTypeUntappedLandCouldProduce
                    | ManaPayload::NotedForLastExiled
                    | ManaPayload::AnyColorAmongExiledWithSource
                    | ManaPayload::AnyColorAmongYourPermanents
                    | ManaPayload::AnyColorAmongPermanents
                    | ManaPayload::OneOfEachColorAmongYourPermanents
                    | ManaPayload::OneOfEachColorAmongYourMonocoloredPermanents
                    | ManaPayload::OneOfEachColorAmongExiledWithSource => false,
                    ManaPayload::Restricted(inner, _)
                    | ManaPayload::RestrictedToChosenType(inner)
                    | ManaPayload::RestrictedToChosenTypePlain(inner)
                    | ManaPayload::RestrictedToChosenTypeOrAbility(inner)
                    | ManaPayload::RestrictedToChosenTypeSpellOrAbility(inner)
                    | ManaPayload::RestrictedToChosenTypeOrLegendary(inner)
                    | ManaPayload::RestrictedToChosenColorMono(inner) => match inner.as_ref() {
                        ManaPayload::Colorless(v)
                        | ManaPayload::AnyOneColor(v)
                        | ManaPayload::AnyColors(v)
                        | ManaPayload::DifferentColors(v)
                        | ManaPayload::OfColor(_, v)
                        | ManaPayload::OfColors(_, v) => value_has_target(v),
                        _ => false,
                    },
                    ManaPayload::Colors(_)
                    | ManaPayload::DevotionOfChosenColor
                    | ManaPayload::ChosenColorOfSource
                    | ManaPayload::ImprintedCardColor
                    | ManaPayload::AnyColorOpponentCouldProduce
                    | ManaPayload::AnyColorYouCouldProduce
                    | ManaPayload::AnyColorABasicLandYouControlCouldProduce
                    | ManaPayload::AnyColorAGateYouControlCouldProduce
                    | ManaPayload::AnyColorAmongLegendaries
                    | ManaPayload::AnyColorAmongLegendaryCreatureCardsInYourGraveyard
                    | ManaPayload::AnyColorAmongCardsInYourGraveyard
                    | ManaPayload::AnyColorOfSource
                    | ManaPayload::AnyColorInCommanderIdentity
                    | ManaPayload::CircledColors
                    | ManaPayload::DraftNotedColorOfSource => false,
                }
            }
            Effect::Destroy { what }
            | Effect::DestroyAndRemember { what }
            | Effect::DestroyNoRegen { what }
            | Effect::Regenerate { what }
            | Effect::HealInsteadOfDestroyedThisTurn { what }
            | Effect::AdaptAsThoughNoCounters { what }
            | Effect::RegenerateThenGainControl { what }
            | Effect::CantBeRegeneratedThisTurn { what }
            | Effect::DamageToStands { what, .. }
            | Effect::ExileIfWouldDieThisTurn { what }
            | Effect::ExileIfWouldDieThisTurnLinked { what }
            | Effect::ExileIfLeavesBattlefield { what }
            | Effect::ExileIfLeavesBattlefieldThisTurn { what }
            | Effect::ExileLinkedTo { what, .. }
            | Effect::GrantDamageExilesVictimThisTurn { what }
            | Effect::GrantDamageDeniesRegenerationThisTurn { what }
            | Effect::WhenTargetLeavesBattlefieldThisTurn { what, .. }
            | Effect::WhenObjectDealsCombatDamageToPlayerThisTurn { what, .. }
            | Effect::GrantFlashbackThisTurn { what }
            | Effect::GrantJumpStartThisTurn { what }
            | Effect::GrantFlashbackWithCostThisTurn { what, .. }
            | Effect::GrantEscapeThisTurn { what, .. }
            | Effect::GrantEscapeWithCostThisTurn { what, .. }
            | Effect::GrantEmbalmThisTurn { what }
            | Effect::GrantEncoreThisTurn { what }
            | Effect::GrantHarmonizeThisTurn { what }
            | Effect::GrantMiracle { what, .. }
            | Effect::GrantMiracleReduced { what, .. }
            | Effect::Exile { what }
            | Effect::ReturnFaceDownAsForest { what }
            | Effect::PutFaceDownAsCyberman { what, .. }
            | Effect::ExileWithSource { what }
            | Effect::RemoveAllCountersDiscountNextSpell { what }
            | Effect::ExileSameNameAsTarget { what, .. }
            | Effect::ExileTaggedWithSource { what }
            | Effect::ExileLinked { what }
            | Effect::ExileUntilSourceLeaves { what, .. }
            | Effect::ExileUntilOpponentMonarch { what }
            | Effect::ExileReturnNextEndStep { what, .. }
            | Effect::Assimilate { what }
            | Effect::FlipUntilLossThenTokenCopies { what }
            | Effect::ExileReturnAtYourNextUpkeep { what }
            | Effect::ExileReturnToOwnerNextEndStep { what, .. }
            | Effect::ExileReturnAtOwnersNextEndStep { what }
            | Effect::PhaseOut { what, .. }
            | Effect::PhaseOutUntilYourNextTurnEnds { what }
            | Effect::UntargetableByYourOpponentsThisTurn { what }
            | Effect::GrantSuspend { what, .. }
            | Effect::Clockspin { what }
            | Effect::RestrictMayPlayToCasting { what }
            | Effect::SetCopiableNameAndTypes { what, .. }
            | Effect::SetCopiableCreatureTypes { what, .. }
            | Effect::ModularCounters { what }
            | Effect::BecomeBlocked { what }
            | Effect::RememberPermanentOnSource { what }
            | Effect::PutAuraFromHandAttachedTo { host: what, .. }
            | Effect::TurnFaceUpFree { what, .. }
            | Effect::Tap { what }
            | Effect::DistributeCountersAmong { what, .. }
            | Effect::TapAndUntapLock { what }
            | Effect::TapAndLockWhileSourcePresent { what, .. }
            | Effect::TapBlockedByAndSkipUntap { what }
            | Effect::RemoveFromCombat { what }
            | Effect::Untap { what, .. }
            | Effect::Provoke { what }
            | Effect::MustBlockSource { what, .. }
            | Effect::ChangeSpellTarget { what }
            | Effect::ChangeSpellTargetAmong { what, .. }
            | Effect::CounterSpell { what }
            | Effect::CounterSpellIfNameExiledWithSource { what }
            | Effect::CounterSpellExileSameNamed { what, .. }
            | Effect::CounterSpellDrawIfUnderpaid { what }
            | Effect::CounterSpellToZone { what, .. }
            | Effect::MoveSpellToZone { what, .. }
            | Effect::CounterSpellExileNameLock { what }
            | Effect::ExileSpellLinked { what }
            | Effect::CounterAbility { what }
            | Effect::CounterSpellOrAbility { what }
            | Effect::CounterUnlessPaid { what, .. }
            | Effect::CounterUnless { what, .. }
            | Effect::DestroyThenVictimControllersMakeToken { what, .. }
            | Effect::MakeSpellUncounterable { what } => sel_has_target(what),
            Effect::SacrificeEachWhenOtherLeavesThisTurn { a, b } => sel_has_target(a) || sel_has_target(b),
            Effect::MustBlockTarget { blocker, attacker } => {
                sel_has_target(blocker) || sel_has_target(attacker)
            }
            Effect::MustAttackPlayerThisTurn { attacker, defender }
            | Effect::MustAttackPlayerFor { attacker, defender, .. } => {
                sel_has_target(attacker) || sel_has_target(defender)
            }
            Effect::PreventNextFromChosenSourceTo { what, amount, .. } => {
                sel_has_target(what) || amount.as_ref().is_some_and(value_has_target)
            }
            Effect::PreventNextFromChosenSourceToTeam { amount, to, .. } | Effect::ShieldTeamDealing { amount, to } => {
                value_has_target(amount) || sel_has_target(to)
            }
            Effect::EnchantmentsBiteControllersAndHosts { .. } => false,
            Effect::CounterSpellDiscardSplicedNames { what } => sel_has_target(what),
            Effect::UnlessPlayerPays { who, then, if_paid, .. } => {
                player_has_target(who)
                    || then.requires_target()
                    || if_paid.as_ref().is_some_and(|e| e.requires_target())
            }
            Effect::PumpPT { what, power, toughness, .. } => {
                sel_has_target(what) || value_has_target(power) || value_has_target(toughness)
            }
            Effect::DoublePower { what, times, .. } => {
                sel_has_target(what) || value_has_target(times)
            }
            Effect::SetBasePT { what, power, toughness, .. }
            | Effect::SetBasePtLive { what, power, toughness, .. } => {
                sel_has_target(what) || value_has_target(power) || value_has_target(toughness)
            }
            Effect::SwitchPT { what, .. } => sel_has_target(what),
            Effect::BecomeCreature { what, power, toughness, .. }
            | Effect::BecomeCreatureLosingTypes { what, power, toughness, .. } => {
                sel_has_target(what) || value_has_target(power) || value_has_target(toughness)
            }
            Effect::SetCardTypesTo { what, .. }
            | Effect::SetCardTypesFor { what, .. }
            | Effect::AmendCopiableValues { what, .. }
            | Effect::AddCopiableStaticAbilities { what, .. }
            | Effect::BecomeFoodArtifact { what }
            | Effect::BecomeNamed { what, .. } => sel_has_target(what),
            Effect::GrantKeyword { what, .. }
            | Effect::GrantKeywordThroughControllersNextCombat { what, .. } => sel_has_target(what),
            Effect::GrantKeywords { what, .. } => sel_has_target(what),
            Effect::AnimateAsCreature { what, .. } => sel_has_target(what),
            Effect::SetBaseToughness { what, toughness: power, .. } | Effect::SetBasePower { what, power, .. } => {
                sel_has_target(what) || value_has_target(power)
            }
            Effect::LoseKeyword { what, .. }
            | Effect::CantHaveKeywordThisTurn { what, .. }
            | Effect::LoseAllLandwalk { what, .. }
            | Effect::LoseProtectiveKeywords { what, .. } => sel_has_target(what),
            Effect::SkipNextUntap { what } | Effect::SkipNextUntaps { what, .. } => sel_has_target(what),
            Effect::SkipPlayerUntapStep { player } => player_has_target(player),
            Effect::LandsDontUntapNextUntapStep { who }
            | Effect::ArtifactsDontUntapNextUntapStep { who }
            | Effect::CreaturesDontUntapNextUntapStep { who } => sel_has_target(who),
            Effect::SacrificeAllMatching { who, .. } => sel_has_target(who),
            Effect::LivingDeath => false,
            Effect::ExileYourDyingPermanentsThisTurn | Effect::ReturnCardsExiledInsteadBySource => false,
            Effect::SacrificeOthersThenReanimate => false,
            Effect::EscalatingThisTurn { modes } => modes.iter().any(|e| e.requires_target()),
            Effect::EachPlayerMayPutPermanentFromHand { .. } => false,
            Effect::BecomeChosenColor { what, .. }
            | Effect::BecomeChosenColors { what, .. }
            | Effect::BecomeChosenCreatureType { what, .. }
            | Effect::GainChosenCreatureType { what, .. }
            | Effect::BecomeColor { what, .. }
            | Effect::BecomeLegendary { what, .. }
            | Effect::ChangeSupertype { what, .. }
            | Effect::BecomeCreatureType { what, .. }
            | Effect::SwitchPowerToughness { what, .. }
            | Effect::AddCreatureTypes { what, .. }
            | Effect::CopyExceptionAddTypes { what, .. }
            | Effect::GainAllCreatureTypes { what, .. }
            | Effect::LoseCreatureType { what, .. }
            | Effect::ReplaceColorWord { what, .. }
            | Effect::ReplaceBasicLandType { what, .. }
            | Effect::GrantProtectionFromChosenColor { what, .. }
            | Effect::GrantProtectionFromChosenColorOrColorless { what, .. }
            | Effect::GrantProtectionFromChosenCardType { what, .. }
            | Effect::GrantHexproofAndEvasionFromChosenColor { what, .. }
            | Effect::BecomeChosenColorWithHexproof { what, .. }
            | Effect::GainProtectionFromPlayer { what, .. }
            | Effect::CantBeBlockedByPlayer { what, .. }
            | Effect::GrantKeywordWhileSourceTapped { what, .. }
            | Effect::DoubleTriggersWhileSourceTapped { what }
            | Effect::SacrificeThenRevealUntilSharedType { what }
            | Effect::ExileThenRevealUntilSharedType { what } => sel_has_target(what),
            Effect::RevealLibraryNamedCountPunish { who, .. }
            | Effect::AlternatingExileFromHand { who } => sel_has_target(who),
            Effect::ExileHandThenReclaimLinked => false,
            Effect::ExileHandLinked { who } | Effect::ReturnLinkedExilesToHand { who } => {
                player_has_target(who)
            }
            Effect::LookExileAnyNumberRestBack { who, count } => {
                sel_has_target(who) || value_has_target(count)
            }
            Effect::ExileFromGraveyardBecomeCopy { what }
            | Effect::BecomeCopyOfExiledCard { what, .. }
            | Effect::ReturnSameNameFromAllGraveyards { what } => sel_has_target(what),
            Effect::PutTopOnBottom { who }
            | Effect::LookAtHandCastFree { who, .. } => sel_has_target(who),
            Effect::MayReturnSharingPermanentType { with: what }
            | Effect::ChangeTargetOfAbility { what } => sel_has_target(what),
            Effect::WishToLibrary { .. }
            | Effect::ChooseCombatThisTurn
            | Effect::ChooseBlocksThisTurn
            | Effect::ChooseBlocksThisCombat
            | Effect::OnlyTargetsCanAttackNextCombat
            | Effect::CantAttackThisCombatExcept { .. }
            | Effect::SearchAndCastFree { .. }
            | Effect::FlickerHostWithAuras
            | Effect::ReturnLinkedExilesToBattlefieldAttached { .. }
            | Effect::SacrificeEnchantedForExtraCombat
            | Effect::WarpWorld { .. }
            | Effect::OverTheTop
            | Effect::SpellweaverVolute { .. }
            | Effect::ReturnSelfDeployBlocker
            | Effect::TokenUnlessOpponentLetsYouDraw { .. } => false,
            Effect::CopySpellForEachOtherLegalCreature { what, .. }
            | Effect::CopySpellTargeting { what, .. }
            | Effect::EyeOfTheStorm { what }
            | Effect::SearchOpponentLibraryForSameName { what } => sel_has_target(what),
            Effect::SearchSameNameToBattlefield { who, what, .. } => {
                player_has_target(who) || sel_has_target(what)
            }
            Effect::ChooseColorForSelf
            | Effect::ChooseColorForSelfOtherThan(_)
            | Effect::ChooseColorForSelfAmong(_) => false,
            Effect::Populate { .. } => false,
            Effect::LoseAllAbilities { what, .. } => sel_has_target(what),
            Effect::AddCounter { what, amount, .. }
            | Effect::AddCounterOfTriggerKind { what, amount, .. }
            | Effect::RemoveCounter { what, amount, .. }
            | Effect::AddKeywordCounter { what, amount, .. }
            | Effect::RemoveKeywordCounter { what, amount, .. } => {
                sel_has_target(what) || value_has_target(amount)
            }
            Effect::AddRandomMissingCounter { what, .. } => sel_has_target(what),
            // Untargeted fan-out over creatures you control (Okinec Ahau).
            Effect::AddCountersForPowerOverBase { .. } => false,
            Effect::MoveAllCounters { from, to }
            | Effect::MoveAnyNumberOfCounters { from, to, .. }
            | Effect::MoveOneCounter { from, to } => sel_has_target(from) || sel_has_target(to),
            Effect::MoveCounter { from, to, amount, .. } => {
                sel_has_target(from) || sel_has_target(to) || value_has_target(amount)
            }
            Effect::RemoveAllCounters { what } | Effect::RemoveAnyCounter { what } => sel_has_target(what),
            Effect::RemoveCountersUpTo { what, amount, .. } => sel_has_target(what) || value_has_target(amount),
            Effect::RemoveAnyNumberOfCounters { what } => sel_has_target(what),
            Effect::SetLoyalty { what, value } => sel_has_target(what) || value_has_target(value),
            Effect::GrantLoyaltyTwiceThisTurn { what }
            | Effect::LoyaltyTwoMoreTimesThisTurn { what }
            | Effect::BecomeTreasure { what, .. }
            | Effect::AddCounterOfPresentKind { what } => sel_has_target(what),
            Effect::AddCounterOfEachKindAmong { onto: what, .. }
            | Effect::AddCounterOfEachKindOn { what }
            | Effect::AddOrRemoveCounterOfEachKindOn { what }
            | Effect::AddMissingCounterKindFromYours { what }
            | Effect::ExileSameNameInvestigate { what } => sel_has_target(what),
            Effect::CopyCountersOnto { from, to } => sel_has_target(from) || sel_has_target(to),
            Effect::Proliferate | Effect::ChooseNewTargetsForAnyNumber => false,
            Effect::BlockersPoisonedThisTurn { .. } => false,
            Effect::AuraSwapFromHand
            | Effect::DoubleUnspentMana
            | Effect::RevealImprintDeployCreature
            | Effect::TurnExiledWithSourceFaceUp
            | Effect::EachPlayerSacrificesUnlessDiscards
            | Effect::ReturnVictimAndAttachSelf
            | Effect::SpellweaverCopy => false,
            // Liar's Pendulum and Reversal of Fortune target an opponent.
            Effect::LiarsPendulum | Effect::ReversalOfFortune => true,
            // Targets slot 0 (a creature) but reads it straight off ctx.
            Effect::PreventNextDamageByTargetMintMites => true,
            // `to` is a target too: "target opponent gains control of this
            // creature" (Witch Engine) is `to: Some(PlayerRef::Target(n))`;
            // `to: None` is "you". Reading only `what` made Witch Engine a mana
            // ability (CR 605.1a) resolving with no target.
            // `IMPLICIT_OPPONENT_TARGET` above is the filter the enumerator
            // gives this slot, so the two agree.
            Effect::GainControl { what, to, .. } => {
                sel_has_target(what) || to.as_ref().is_some_and(player_has_target)
            }
            Effect::GainControlWhileSourceRemains { what }
            | Effect::GainControlWhileYouControlSource { what }
            | Effect::GainControlWhileSourceTapped { what } | Effect::GainControlWhileSourceTappedAndMatches { what, .. }
            | Effect::GainControlWhileYouControlSourceTapped { what }
            | Effect::GainControlWhileCounter { what, .. }
            | Effect::GainControlWhileMatches { what, .. }
            | Effect::GainControlWhileMonarch { what, .. }
            | Effect::GainKeywordsYourCreaturesHave { what, .. }
            | Effect::CounterAbilityAndDestroySource { what }
            | Effect::CounterAbilityAndStripSource { what }
            | Effect::CounterAbilityAndLockSource { what } => sel_has_target(what),
            Effect::CreateToken { who, count, .. }
            | Effect::CreateTokenAttacking { who, count, .. }
            | Effect::Amass { who, count, .. }
            | Effect::EmpowerJace { who, count } => {
                player_has_target(who) || value_has_target(count)
            }
            Effect::Incubate { who, amount } => {
                player_has_target(who) || value_has_target(amount)
            }
            Effect::DoubleTokensThisTurn { who } => player_has_target(who),
            Effect::BecomeBasicLand { what, .. }
            | Effect::LandsBecomeChosenBasicType { what, .. }
            | Effect::GainAllBasicLandTypes { what, .. }
            | Effect::GainLandType { what, .. }
            | Effect::GainChosenBasicLandType { what, .. }
            | Effect::ResetCreature { what, .. } => sel_has_target(what),
            Effect::BecomeCopyOf { what, source, .. }
            | Effect::BecomeCopyKeepingIdentity { what, source }
            | Effect::BecomeCopyKeepingColorAndThisAbility { what, source }
            | Effect::BecomeCopyKeepingName { what, source, .. }
            | Effect::BecomeCopyOfFor { what, source, .. } => {
                sel_has_target(what) || sel_has_target(source)
            }
            Effect::NextEntriesEnterAsCopy { of } => sel_has_target(of),
            Effect::AmendCopy { what, .. }
            | Effect::SetCopyTypeLine { what, .. }
            | Effect::CombatDamageToPlayersBecomesDrawsThisTurn { what } => sel_has_target(what),
            Effect::Attach { what, to }
            | Effect::AttachAnyNumberTo { what, to }
            | Effect::AttachDistinctToEach { what, to } => sel_has_target(what) || sel_has_target(to),
            Effect::KeywordAttach { to } => sel_has_target(to),
            Effect::AttachEachToCreatureYouControl { what } => sel_has_target(what),
            Effect::TargetPlayerThen { .. } => true,
            Effect::CopySpell { what, count }
            | Effect::CopySpellWithRiders { what, count, .. }
            | Effect::CopySpellMayChooseTargets { what, count } => {
                sel_has_target(what) || value_has_target(count)
            }
            Effect::CopySpellAsOneOne { what, .. }
            | Effect::CopySpellNotLegendary { what, .. }
            | Effect::CopySpellAddingTypes { what, .. } => sel_has_target(what),
            Effect::CopySpellForPlayer { what, who } => sel_has_target(what) || player_has_target(who),
            Effect::Connive { what, amount } => sel_has_target(what) || value_has_target(amount),
            Effect::ChooseNewTargetsForSpell { what } | Effect::GainControlOfSpell { what } => {
                sel_has_target(what)
            }
            Effect::CopySpellUnlessPaid { what, count, .. } => {
                sel_has_target(what) || value_has_target(count)
            }
            Effect::GrantMayPlay { what, .. }
            | Effect::GrantMayPlayForLife { what, .. }
            | Effect::StampMayPlaySurcharge { what, .. }
            | Effect::LockSpellsAfterGrantedCast { what }
            | Effect::BottomInsteadAfterGrantedCast { what }
            | Effect::EntersTappedAfterGrantedPlay { what }
            | Effect::AffinityAfterGrantedCast { what }
            | Effect::OneCastAmongGranted { what }
            | Effect::GrantedCastOnly { what }
            | Effect::OneCastPerTurnAmongGranted { what }
            | Effect::CapGrantedCastsAtCast { what, .. } => sel_has_target(what),
            Effect::GrantCastBackFromGraveyard { what } => sel_has_target(what),
            Effect::GainActivatedAbility { what, .. } => sel_has_target(what),
            Effect::AddCardTypeIndefinitely { what, .. }
            | Effect::LoseCardTypeUntilEot { what, .. } => sel_has_target(what),
            Effect::CastWithoutPayingImmediate { what, .. }
            | Effect::CastImmediateForLife { what, .. }
            | Effect::CastImmediateAnyManaType { what, .. }
            | Effect::CastCopyForCost { what, .. }
            | Effect::CastImmediatePayingExtra { what, .. } => {
                sel_has_target(what)
            }
            Effect::RegisterParadigm | Effect::CastFreeParadigmCopy => false,
            Effect::Cascade { .. } => false,
            Effect::Ripple { .. } => false,
            Effect::RevealTopMayCastOneFree { .. }
            | Effect::RevealTopMayCastFreeKeepOnTop { .. }
            | Effect::RevealTopCastOrLandElseDraw { .. }
            | Effect::RevealUntilMayCastFree { .. } => false,
            Effect::EachPlayerDrawsDamageTheyDealtToSource => false,
            Effect::CopySpellOntoAnotherOpponentsPermanent { .. } | Effect::CopySpellForEachOtherOpponent { .. } => false,
            Effect::Sacrifice { who, count, .. } => sel_has_target(who) || value_has_target(count),
            Effect::PlayerExilesPermanents { count, .. }
            | Effect::PlayerReturnsPermanentsToHand { count, .. } => value_has_target(count),
            Effect::SacrificeGreatestMV { who, count, .. } => {
                sel_has_target(who) || value_has_target(count)
            }
            Effect::Punisher { chooser, options, otherwise } => {
                sel_has_target(chooser)
                    || options.iter().any(|e| e.requires_target())
                    || otherwise.requires_target()
            }
            Effect::VillainousChoice { who, option_a, option_b } => {
                sel_has_target(who)
                    || option_a.requires_target()
                    || option_b.requires_target()
            }
            Effect::AddPoison { who, amount } => sel_has_target(who) || value_has_target(amount),
            Effect::AddRadCounters { who, amount } => {
                sel_has_target(who) || value_has_target(amount)
            }
            Effect::RevealTopAndDrawIf { who, .. }
            | Effect::RevealTopCard { who }
            | Effect::RevealTopLandToBattlefieldElseHand { who, .. }
            | Effect::LookTopLandToHandElseBin { who }
            | Effect::RevealTopPutPermanentMvElseHand { who, .. }
            | Effect::RevealTopNPutMatchingToBattlefield { who, .. }
            | Effect::RevealTopMayPutOntoBattlefield { who, .. }
            | Effect::RevealTopPutPermanentOntoBattlefield { who } => {
                player_has_target(who)
            }
            Effect::RevealTopThenIf { who, then, else_, .. } => {
                player_has_target(who)
                    || then.requires_target()
                    || else_.as_ref().is_some_and(|e| e.requires_target())
            }
            Effect::RevealTopOpponentChoosesToHand { .. }
            | Effect::RevealTopEachOpponentChoosesToHand { .. }
            | Effect::ReturnFromGraveyardOpponentChooses { .. }
            | Effect::ReturnFromExileWithCounter { .. } => false,
            Effect::BecomeMonarch { who } | Effect::CantBecomeMonarchThisTurn { who } | Effect::Ascend { who } => {
                player_has_target(who)
            }
            Effect::BecomeDay | Effect::BecomeNight | Effect::EndDayAndNight | Effect::EndTheTurn | Effect::EndTheCombatPhase => false,
            Effect::PreventAllDamageFromChosenSourceThisTurn { .. }
            | Effect::DamagedCreaturesDieThisTurn
            | Effect::CreatureDeathsDrainToughnessThisTurn => false,
            Effect::ReturnDistinctManaValuesFromGraveyard { who, .. } => player_has_target(who),
            Effect::AddCountersOfChosenKind { amount, .. } => value_has_target(amount),
            Effect::ExileSelfReturnTransformed
            | Effect::ExileSelfReturnTransformedToOwner
            | Effect::ReturnSelfTransformedTappedToOwner | Effect::ReturnSelfTransformedTapped => false,
            Effect::PutOnLibraryFromHand { who, count } => {
                player_has_target(who) || value_has_target(count)
            }
            Effect::ChooseSector { body } => body.requires_target(),
            // The captured selector is a target too — a delayed trigger that
            // remembers "target creature" (`capture: Target(0)`) picks it at
            // cast time, not at the delayed resolution. The body's slot 0 IS
            // the captured object, so it declares no target of its own (a
            // `capture: LastMoved` body's `Target(0)` is not a cast target).
            Effect::DelayUntilWithCapture { capture, .. } => sel_has_target(capture),
            Effect::DelayUntil { body, .. } => body.requires_target(),
            Effect::DamageCantBePrevented { body } => body.requires_target(),
            // Needs a creature to watch for death (the watched target).
            Effect::WhenTargetDiesThisTurn { .. }
            | Effect::WhenTargetDies { .. }
            | Effect::WhenTargetAttacksOpponentThisTurn { .. }
            | Effect::WhenTargetAttacksUnblockedThisTurn { .. } => true,
            Effect::WhenSourceDiesThisTurn { .. } => false,
            // Needs a creature to watch for damage (Paladin's Forecast).
            Effect::GainLifeWhenTargetDealsDamageThisTurn { .. }
            | Effect::WhenTargetDealsCombatDamageToPlayerThisTurn { .. } => true,
            // Registers a turn-scoped delayed trigger; no cast-time target.
            Effect::CreaturesYouControlEnteringThisTurn { .. } => false,
            Effect::CreaturesYouControlDyingThisTurn { .. } => false,
            // The watched creature is a target a sibling declares (Touch of Moonglove's pump).
            Effect::WheneverCreatureDamagedByDiesThisTurn { .. } => false,
            Effect::WheneverDealtDamageThisTurn { what, .. } => sel_has_target(what),
            Effect::WheneverCreatureDiesThisTurn { .. }
            | Effect::WheneverCreatureEntersThisTurn { .. }
            | Effect::WheneverCreatureEntersUntilYourNextTurn { .. }
            | Effect::EachOpponentChoosesFromGraveyard { .. }
            | Effect::PlayerChoosesFromGraveyard { .. }
            | Effect::EachOtherPlayerMayDraw { .. }
            | Effect::GreatestDiscardersLoseLife
            | Effect::EachPlayerChoosesWarOrPeace
            | Effect::EachOpponentSacrificesSharingTypeWith { .. } => false,
            Effect::CreaturesYouControlDealingCombatDamageThisTurn { .. } => false,
            Effect::MatchingCreaturesDealingCombatDamageBatchThisTurn { .. } => false,
            Effect::NameCardThenNamedCreatureCombatDamageThisTurn { .. } => false,
            Effect::WheneverYouGainLifeThisTurn { .. } => false,
            Effect::WheneverCombatDamageToYouPreventedThisTurn { .. } => false,
            Effect::WheneverCardEntersOpponentGraveyardThisTurn { .. } => false,
            Effect::MayExileSelfReturnNextUpkeepHaste
            | Effect::ReturnSelfAtNextUpkeepTapped
            | Effect::PreventAllCombatDamageByMatchingThisTurn { .. }
            | Effect::PreventAllDamageByMatchingThisTurn { .. }
            | Effect::PreventAllDamageByCreaturesThisTurn { .. }
            | Effect::PreventCombatDamageToMatchingThisTurn { .. } => false,
            Effect::PayOrLoseGame { .. } => false,
            Effect::SacrificeAndRemember { who, .. } => player_has_target(who),
            Effect::SacrificeAnyNumber { per_each, .. } => per_each.requires_target(),
            Effect::PayLifeLookTake { .. } => false,
            Effect::PayLifeDraw { .. } => false,
            Effect::RevealUntilLandDamage { to, .. } => sel_has_target(to),
            Effect::RevealUntilNonlandDamage { to } | Effect::RevealUntilNonlandDamageToHand { to } => sel_has_target(to),
            // Reveals from your own library — no target slot.
            Effect::RevealUntilLandsToBattlefield { .. }
            | Effect::RevealUntilOneToBattlefieldRestBottom { .. }
            | Effect::RevealUntilCreatureAboveLastMovedToBattlefield
            | Effect::ExileTopUntilMatching { .. } => false,
            Effect::CopyAttackersAsBlockers => false,
            Effect::ChooseGraveyardCreaturesEachMayReturn
            | Effect::ExileTypeSpreadReturnPermanent { .. } => false,
            Effect::SearchTheirLibraryAgainstNamedCard { who } => player_has_target(who),
            Effect::EachPlayerSacrificesUnlikeChosen => false,
            Effect::ReturnTargetCardsAtRandom { .. } => false,
            Effect::EachPlayerRecyclesArtifacts => false,
            Effect::OpponentChoosesPermanentThen { .. } => false,
            Effect::YouAndPlayerChooseTheirPermanentsToSacrifice { who, .. } => player_has_target(who),
            Effect::RevealUntilMatchingToBattlefield { count, .. } => value_has_target(count),
            Effect::ClashWithOpponent { on_win, on_lose, .. } => {
                on_win.requires_target() || on_lose.as_ref().is_some_and(|e| e.requires_target())
            }
            Effect::OnAttackedUntilYourNextTurn { .. } => false,
            Effect::ExileAnyNumberFromGraveyards { .. } => false,
            Effect::MayExileFromYourGraveyard { then, .. } => then.requires_target(),
            Effect::ExileAllGraveyards { .. } => false,
            Effect::LivingEnd => false,
            Effect::ExilePlayerGraveyard { who, .. }
            | Effect::ExileLibraryCardsNamedLikeExiledThisResolution { who, .. } => {
                player_has_target(who)
            }
            Effect::GrantSorceriesAsFlash { who } => player_has_target(who),
            Effect::GrantExtraLandPlay { who, count } => {
                player_has_target(who) || value_has_target(count)
            }
            Effect::RevealUntilFind { who, to, cap, .. }
            | Effect::RevealUntilNFound { who, to, count: cap, .. } => {
                player_has_target(who)
                    || zonedest_has_target(to)
                    || value_has_target(cap)
            }
            Effect::DiscardChosenFromRevealed { from, reveal: count, .. }
            | Effect::DiscardChosen { from, count, .. }
            | Effect::BottomChosenFromHandAndDraw { from, count, .. }
            | Effect::TopChosenFromHand { from, count, .. }
            | Effect::ExileChosenUntilSourceLeaves { from, count, .. }
            | Effect::ExileChosenFromHand { from, count, .. } => {
                sel_has_target(from) || value_has_target(count)
            }
            Effect::NameCreatureType { what }
            | Effect::NamePlaneswalkerType { what }
            | Effect::NameCreatureTypeBy { what, .. }
            | Effect::NameCreatureTypeAmong { what, .. } => sel_has_target(what),
            Effect::NameCard { what, .. }
            | Effect::NameCardAmongOpponentsHands { what, .. }
            | Effect::RememberNamedCard { what } => sel_has_target(what),
            Effect::LockTargetNameUntilYourNextTurn { what } => sel_has_target(what),
            Effect::NameOpponentCastLock | Effect::NamePlayLockForAll => false,
            Effect::WinGame { who } | Effect::LoseGame { who } => player_has_target(who),
            Effect::ControlPlayerNextTurn { who } | Effect::ExtraTurnAfterNext { who }
            | Effect::ControlPlayerNextCombat { who }
            | Effect::ManifestFromGraveyard { who, .. } => {
                player_has_target(who)
            }
            Effect::PlayersControlEachOthersNextTurn { first, second } => {
                player_has_target(first) || player_has_target(second)
            }
            Effect::SkipTurns { who, count } => {
                player_has_target(who) || value_has_target(count)
            }
            Effect::SkipNextCombatPhase { who, .. } | Effect::SkipCombatPhasesOfNextTurn { who } => player_has_target(who),
            // Vizkopa Confessor's "**target opponent** reveals that many
            // cards from their hand" — the seat is a target, not a fan-out.
            Effect::PayLifeRevealExileFromHand { opp } => player_has_target(opp),
            Effect::RevealUntilCreatureBecomeCopy { who } => player_has_target(who),
            Effect::ReturnCommandersToCommandZone { who } => player_has_target(who),
            Effect::PowerUpLockedDuringExtraTurn { who } => player_has_target(who),
            Effect::TakeExtraTurn { who, count } => {
                player_has_target(who) || value_has_target(count)
            }
            Effect::AdditionalCombatPhase { count }
            | Effect::AdditionalCombatPhaseAfterMain { count }
            | Effect::AdditionalCombatPhaseOnly { count }
            | Effect::AdditionalEndStep { count }
            | Effect::AdditionalUpkeepStep { count }
            | Effect::AdditionalBeginningPhase { count } => value_has_target(count),
            // Registers a delayed trigger; its body targets at fire time, not cast.
            Effect::AtEachCombatThisTurn { .. } | Effect::AtTheAddedCombat { .. } => false,
            Effect::UnlockRoomDoor { what } | Effect::LockOrUnlockRoomDoor { what } => {
                sel_has_target(what)
            }
            Effect::CreateEmblem { who, .. } => player_has_target(who),
            Effect::CreateTokenCopyOf { who, count, source, .. }
            | Effect::CreateTokenCopiesHasteSac { who, count, source, .. } => {
                player_has_target(who) || value_has_target(count) || sel_has_target(source)
            }
            Effect::GrantTriggeredAbility { what, .. } | Effect::GrantStateTrigger { what, .. } | Effect::GainStaticAbility { what, .. } => {
                sel_has_target(what)
            }
            Effect::WatchCombatDamageUntilYourNextTurn { what, .. } => sel_has_target(what),
            Effect::PreventAllCombatDamageThisTurn => false,
            // The copy retargets itself; the chain rider declares no slot.
            Effect::MayCopyThisSpell { who, .. } => player_has_target(who),
            // The queued body picks its own targets when the draw is replaced.
            Effect::ReplaceYourNextDrawThisTurn { .. } => false,
            Effect::PreventCombatDamageExceptDealtBy { .. } => false,
            Effect::PreventAllCombatDamageToPlayerThisTurn { .. }
            | Effect::PreventAllCombatDamageToPlayerThisCombat { .. }
            | Effect::PreventAllCombatDamageToPlayerAndWalkersThisTurn { .. }
            | Effect::PreventAllDamageToPlayerThisTurn { .. }
            | Effect::PreventAllDamageToPlayerUntilTheirNextTurn { .. }
            | Effect::EachPlayerMayCounterForPeace { .. }
            | Effect::EachPlayerMayCounterThenGoad { .. }
            | Effect::OpponentsChooseSilenceOrSnitch { .. }
            | Effect::ChooseRandomOpponentNotAttackedLastCombat
            | Effect::ExileAllOtherSpellsCounterAllAbilities
            | Effect::SagaFinalChapterResolved
            | Effect::EachPlayerKeepsPartySacrificesRest
            | Effect::LookTopTakeParty { .. }
            | Effect::RevealTopTakeOnePerCastType { .. }
            | Effect::ChooseCreaturesByPowerExileRest
            | Effect::SearchDistinctPowersOpponentReturnsTwo { .. }
            | Effect::StampTokenCopyExceptions { .. }
            | Effect::EachPushesTrigger { .. }
            | Effect::EachOpponentChooses { .. }
            | Effect::EachPlayerMayDrawThenTakersGainLife { .. }
            | Effect::EachPlayerMayShuffleHandAndGraveyardThenDraw { .. }
            | Effect::ChooseAttackDirection
            | Effect::ChooseAttackDirectionUntilYourNextTurn
            | Effect::EachPlayerChoosesColorExileOthers
            | Effect::ManifestTopAttachSource
            | Effect::SourceBecomesAura
            | Effect::ExileSourceAndTopThenManifest
            | Effect::ChooseTwoPlayersForSource { .. }
            | Effect::OtherChosenPlayerLosesLife { .. }
            | Effect::RotateNonlandPermanents
            | Effect::CastTopFreeIfElseDraw { .. }
            | Effect::PlayTopFreeElseExile
            | Effect::CopyAllSpellsAndAbilitiesYouControl
            | Effect::CopyOnePerOpponentWithTotalStats
            | Effect::CopyNextLoyaltyAbility { .. }
            | Effect::DropLinkedLoyaltyCopies
            | Effect::CopyNextXAbilityThisTurn { .. }
            | Effect::CopyNextCostlyAbilityThisTurn { .. }
            | Effect::CopyLoyaltyAbilitiesOfChosenTypeThisTurn => false,
            Effect::ShuffleInThenCastFromTopFree { what } => sel_has_target(what),
            Effect::GrantFreeCastOnePerCardType { what } => sel_has_target(what),
            Effect::RollPlanarDie { who }
            | Effect::PlayerTapsUntapped { who, .. }
            | Effect::Planeswalk { who }
            | Effect::ChaosEnsues { who }
            | Effect::Planar(crate::effect::PlanarAct::Silence { who }) => player_has_target(who),
            Effect::Planar(crate::effect::PlanarAct::PraiseHim { what }) => sel_has_target(what),
            Effect::Planar(_) => false,
            Effect::SacrificeSourceUnlessPayManaValue | Effect::SacrificeSourceUnlessPay { .. } => false,
            Effect::PreventAllCombatDamageInvolving { target, .. } => sel_has_target(target),
            Effect::PreventCombatDamageToTargetThisTurn { target } => sel_has_target(target),
            Effect::PreventCombatDamageByTargetThisTurn { target }
            | Effect::PreventCombatDamageExceptByTarget { target }
            | Effect::PreventAllDamageByTargetThisTurn { target } => sel_has_target(target),
            Effect::CantBlockSourceThisTurn { target } => sel_has_target(target),
            Effect::PreventNextDamage { target, amount }
            | Effect::PreventNextCombatDamage { target, amount }
            | Effect::PreventNextDamageWithCounters { target, amount, .. }
            | Effect::PreventNextDamageAndGainLife { target, amount } => {
                sel_has_target(target) || value_has_target(amount)
            }
            Effect::PreventAllDamageThisTurn { target, .. }
            | Effect::TurnFaceDown { what: target }
            | Effect::TurnFaceDownAs { what: target, .. }
            | Effect::PreventAllDamageThisTurnWithCounters { target, .. }
            | Effect::PreventAllDamageFromChosenColorThisTurn { target }
            | Effect::PreventDamageToAndByUntilYourNextTurn { target } => sel_has_target(target),
            Effect::PreventOpposingDamageThisTurnReflecting { target, reflect_to } => {
                sel_has_target(target) || reflect_to.as_ref().is_some_and(sel_has_target)
            }
            Effect::PreventAllDamageBetweenThisTurn { from, to }
            | Effect::RedirectAllDamageBetweenThisTurn { from, to, .. } => {
                sel_has_target(from) || sel_has_target(to)
            }
            Effect::TapOrUntap { what } => sel_has_target(what),
            Effect::MayDoElse { body, else_, .. } => {
                body.requires_target() || else_.requires_target()
            }
            Effect::PlayerChoosesNumber { who, max, then, .. } => {
                sel_has_target(who) || value_has_target(max) || then.requires_target()
            }
            Effect::LifeBidding { then, .. } => then.requires_target(),
            Effect::WheneverOpponentMakesYouDiscardThisTurn { .. } => false,
            Effect::ExileTopBatchesUntilLandLast { then, .. } => then.requires_target(),
            Effect::RevealTopOpponentBinsOne { .. } => false,
            Effect::MayCastExiledWithSource { .. } => false,
            Effect::ShuffleFilteredGraveyardIntoLibrary { who, .. } => player_has_target(who),
            Effect::PutIntoLibraryBeneathTop { what, count } => {
                sel_has_target(what) || value_has_target(count)
            }
            Effect::ReplaceNextDamageWithDestroy { target } => sel_has_target(target),
            Effect::DamageCantBePreventedThisTurn => false,
            Effect::PreventSearchesThisTurn => false,
            Effect::PlayerProtectionUntilNextTurn { .. } => false,
            Effect::WhenLastCreatedTokenLeaves { .. } => false,
            Effect::DiminishCreaturesExceptChosenType { power, toughness } => {
                value_has_target(power) || value_has_target(toughness)
            }
            Effect::LifeGainLockThisTurn { who }
            | Effect::LifeLockThisTurn { who }
            | Effect::PlayerHexproofThisTurn { who }
            | Effect::CantLoseLifeThisTurn { who } => sel_has_target(who),
            Effect::LifeGainLockGame { who } => sel_has_target(who),
            Effect::GrantSpellsUncounterableThisTurn { who }
            | Effect::GrantCreatureSpellsUncounterableThisTurn { who } => sel_has_target(who),
            Effect::GrantHexproofFromColorThisTurn { who, .. } => sel_has_target(who),
            Effect::ShieldFromColoredSpellsThisTurn { who, .. } => sel_has_target(who),
            Effect::GainHexproofUntilYourNextTurn { who } => player_has_target(who),
            Effect::CantCastNoncreatureThisTurn { who } | Effect::CantCastNoncreatureUntilYourNextTurn { who } => sel_has_target(who),
            Effect::ExileTopAndGrantMayPlay { who, count, max_mana_value, .. } => {
                player_has_target(who)
                    || value_has_target(count)
                    || max_mana_value.as_ref().is_some_and(value_has_target)
            }
            Effect::ExileTopLandTokenElseMayPlay { .. } => false,
            Effect::AddEnergy(amount) => value_has_target(amount),
            Effect::AddExperience(amount) => value_has_target(amount),
            Effect::PayEnergyValue { amount, then } => {
                value_has_target(amount) || then.requires_target()
            }
            Effect::PayEnergy { then, .. } | Effect::PayAnyEnergy { then } => {
                then.requires_target()
            }
            Effect::PayAnyEnergyDealDamage { to } => sel_has_target(to),
            Effect::TimeTravel { who } => player_has_target(who),
            Effect::PayEnergyOrElseValue { amount, otherwise } => {
                value_has_target(amount) || otherwise.requires_target()
            }
            Effect::PayEnergyOrElse { otherwise, .. } => otherwise.requires_target(),
            Effect::PayManaOrElse { otherwise, .. } => otherwise.requires_target(),
            Effect::ExileUntilNonlandMayPayEnergyToCast => false,
            Effect::DoubleCountersOnEach { what, .. } => sel_has_target(what),
            Effect::DoubleAllCountersOn { what } => sel_has_target(what),
            Effect::SacrificePermanent { what } => sel_has_target(what),
            Effect::ExileLastCreatedTokensAtNextEndStep
            | Effect::ExileLastCreatedTokensAtNextCleanup
            | Effect::SacrificeLastCreatedTokensAtNextEndStep => false,
            Effect::EchoPayOrSacrifice { .. } => false,
            Effect::CumulativeUpkeepPayOrSacrifice { .. } | Effect::KeywordTick(_) | Effect::MadnessCast { .. } => false,
            Effect::Balance | Effect::BalanceMatching { .. } => false,
            Effect::GenesisWave => false,
            Effect::ShuffleHandsDrawSame { who } => player_has_target(who),
            Effect::RevealAnyNumberFromHand { then, .. }
            | Effect::Parley { then }
            | Effect::ExileTopPushingLuck { then, .. } => {
                then.requires_target()
            }
            Effect::DestroyEachMatchingWithManaValue { .. }
            | Effect::DestroyEachMatchingWithPowerAtLeast { .. }
            | Effect::ExtraManaOnLandTapThisTurn { .. } => false,
            Effect::GuessColorCountInHand { who, .. } => player_has_target(who),
            Effect::MayExileSelfThen { body } => body.requires_target(),
            Effect::AttachSourceTo { host } => sel_has_target(host),
            Effect::AttachAuraFromGraveyardTo { aura, host } => {
                sel_has_target(aura) || sel_has_target(host)
            }
            Effect::DestroyAllSharingNameWith { what } => sel_has_target(what),
            Effect::SkipPlayerDrawStep { player }
            | Effect::PlayerCantPlayLandsThisTurn { player } => player_has_target(player),
            Effect::RestartGame { .. } => false,
            Effect::SwapTappedState { what } => sel_has_target(what),
            Effect::ExileAllCopiesOfTargetName { what }
            | Effect::ExileTokensSharingNameWith { what, .. }
            | Effect::ExileAndReturnToOwner { what }
            | Effect::ExileAndReturnToOwnerTapped { what }
            | Effect::ExileAndReturnUnderYourControl { what } => sel_has_target(what),
            Effect::RedirectNextDamageBackAtSource { what, to } => {
                sel_has_target(what) || sel_has_target(to)
            }
            Effect::DealDamageExcessTo { to, excess_to, .. } => {
                sel_has_target(to) || sel_has_target(excess_to)
            }
            Effect::EachPlayerExilesHandDrawsSeven
            | Effect::EachPlayerDiscardsHandReturnsExiledWithSource
            | Effect::IgnoreStaticFromSourceThisTurn
            | Effect::PreventNextEventFromChosenSourceAnywhere { .. }
            | Effect::ReturnRandomExiledWithSource
            | Effect::ReturnOtherLinkedExiles
            | Effect::GoblinGame
            | Effect::EachPlayerKeepsOneOfEachColorDiscardsRest
            | Effect::EachPlayerReturnsALandOfEachBasicType => false,
            Effect::SearchExileLinked { who, count, .. } => {
                player_has_target(who) || value_has_target(count)
            }
            Effect::RollAndStoreDice { what, count, .. } => {
                sel_has_target(what) || value_has_target(count)
            }
            Effect::RerollStoredResults { what } => sel_has_target(what),
            Effect::RedirectNextDamageTo { what, to, .. } => {
                sel_has_target(what) || sel_has_target(to)
            }
            Effect::ExileUntilAnchorLeaves { what, anchor, .. } => {
                sel_has_target(what) || sel_has_target(anchor)
            }
            Effect::GrantProtectionFromColorsOf { what, of, .. } => {
                sel_has_target(what) || sel_has_target(of)
            }
        }
    }

    /// Extract the target's filter if this effect's top-level "what" / "to" is
    /// `Selector::Target(0)`, for UI and bot target selection.
    ///
    /// Slot 0's own filter wins when the effect has one: this walk aims and
    /// [`target_filter_for_slot`](Self::target_filter_for_slot) re-checks at CR
    /// 608.2b, and a census at the seventy-fifth pass found them disagreeing on
    /// 65 definitions — two of them bugs (`sel_filter` had no arm for a player
    /// target, so Feedback Bolt reported its subject filter and Reins of Power
    /// its `Untap` clause). Deferring makes aim and check the same function
    /// wherever slot 0 is declared, leaving the walk below for mass effects
    /// with no target, whose subject filter the UI noun and random retarget
    /// want. See ENGINE_BACKLOG's P3.
    pub fn primary_target_filter(&self) -> Option<&SelectionRequirement> {
        if let Some(f) = self.target_filter_for_slot(0) {
            return Some(f);
        }
        fn sel_filter(s: &Selector) -> Option<&SelectionRequirement> {
            match s {
                // A selector that is a player names a player slot (the arm the
                // seventy-fifth-pass census predicted). Without it `LoseLife {
                // who: Player(Target(0)) }` reports no filter and Geth's
                // Verdict offered every permanent. "The controller/owner of X"
                // is X's filter, not a player one (Parallectric Feedback:
                // target spell's controller, so slot 0 is the spell); read off
                // `player_ref_selector` so this and `requires_target` agree.
                Selector::Player(who) if player_ref_selector(who).is_some() => {
                    sel_filter(player_ref_selector(who).expect("checked"))
                }
                Selector::Player(who) => implicit_player_if_bare_player_ref(who),
                Selector::EachMatching { filter, .. } => Some(filter),
                Selector::EachPermanent(f) => Some(f),
                Selector::CardsInZone { filter, .. } => Some(filter),
                Selector::TargetFiltered { filter, .. } => Some(filter),
                Selector::MatchingAmong { inner, .. }
                | Selector::PowerAbove { inner, .. }
                | Selector::Take { inner, .. }
                | Selector::TakeRandom { inner, .. }
                | Selector::TakeLast { inner, .. }
                | Selector::TakeGreatestPower { inner, .. }
                | Selector::TakeGreatestManaValue { inner, .. } => {
                    sel_filter(inner)
                }
                Selector::RadianceGroup { subject } => sel_filter(subject),
                Selector::CreaturesInCombatWith(subject) => sel_filter(subject),
                _ => None,
            }
        }
        match self {
            Effect::MayDealPowerThenNoCombatDamage { to, .. } => sel_filter(to),
            Effect::TapAndHoldWhileSourceTapped { what }
            | Effect::ReselectAttackTarget { what, .. }
            | Effect::GrantSacrificedLandTypesLandwalk { what, .. } => sel_filter(what),
            Effect::SwapBlockAssignments { a, b } => sel_filter(a).or_else(|| sel_filter(b)),
            // The Aura slot is the targeted one; the host is usually `This`
            // (Iridescent Drake, Hakim, Loreweaver).
            Effect::AttachAuraFromGraveyardTo { aura, host } => {
                sel_filter(aura).or_else(|| sel_filter(host))
            }
            Effect::RedirectNextCombatDamageTo { to, .. } => sel_filter(to),
            Effect::MoveChosenKeyword { from, .. } => sel_filter(from),
            // Prefer the damage target's own filter; fall back to a filter
            // hidden in the damage amount (Rabid Bite: `PowerOf(slot 0)`).
            Effect::DealDamage { to, amount }
            | Effect::EachControlledCreatureDealsDamage { to, amount } => sel_filter(to)
                .or_else(|| match amount {
                    Value::CountOf(s) | Value::PowerOf(s) | Value::ToughnessOf(s) => sel_filter(s),
                    _ => None,
                })
                // CR 115.4 — a bare `Target(n)` here is "any target", not
                // "anything at all"; without this the picker offers a land.
                .or_else(|| implicit_any_target_if_bare(to)),
            Effect::RadianceDamage { subject, .. } | Effect::SameNameDamage { subject, .. } => {
                sel_filter(subject)
            }
            Effect::CreateTokenBlocking { filter, .. }
            | Effect::DealDamageDivided { filter, .. }
            | Effect::PreventNextDamageDivided { filter, .. }
            | Effect::DealDamageDividedEvenly { filter, .. }
            | Effect::DistributeCounters { filter, .. }
            | Effect::DestroyTargetsPolymorph { filter }
            | Effect::ApplyToTargets { filter, .. }
            | Effect::DeliverUntoEvil { filter, .. }
            | Effect::ReanimateTargetsForLife { filter, .. }
            | Effect::DestroyTargets { filter } => Some(filter),
            // CR 115.4 — the same implicit "any target" as `DealDamage`:
            // these deal or prevent damage, and a land is not a legal
            // recipient. `RedirectDamageToThisThisTurn`'s target is a damage
            // *source*, not a recipient, so it keeps the plain answer.
            Effect::PayAnyEnergyDealDamage { to }
            | Effect::DealDamageExcessToController { to, .. }
            | Effect::RevealUntilLandDamage { to, .. } => {
                sel_filter(to).or_else(|| implicit_any_target_if_bare(to))
            }
            // "Prevent the next N damage that would be dealt to any target"
            // (Healing Salve, Candles' Glow, Militant Monk) — the recipient
            // side of CR 115.4, same four kinds.
            Effect::PreventNextDamage { target, .. }
            | Effect::PreventRandomEachTimeThisTurn { target, .. }
            | Effect::PreventNextCombatDamage { target, .. }
            | Effect::PreventNextDamageAndGainLife { target, .. } => {
                sel_filter(target).or_else(|| implicit_any_target_if_bare(target))
            }
            // Guard Dogs prevents the damage a target *creature* would deal —
            // the target is the source, so it is the pump family's filter.
            Effect::PreventCombatDamageByTargetThisTurn { target }
            | Effect::PreventCombatDamageExceptByTarget { target } => {
                sel_filter(target).or_else(|| implicit_creature_if_bare_target(target))
            }
            Effect::RedirectDamageToThisThisTurn { to } => sel_filter(to),
            // Fight surfaces the *defender's* filter (the opp creature
            // we want to fight). The attacker is usually the friendly
            // already-on-bf source/target.
            Effect::Fight { defender, .. } => sel_filter(defender),
            Effect::CombineWithHost { host, .. } | Effect::SearchCombine { host, .. } => sel_filter(host),
            Effect::DealDamageToEachOther { first, second, .. } => sel_filter(first).or_else(|| sel_filter(second)),
            Effect::TapMatchingDealPowerAndTakeDivided { target, .. } => sel_filter(target),
            // Either slot can be the target: Feral Contest picks the attacker,
            // Turntimber Basilisk's landfall picks the lured blocker.
            Effect::Planar(crate::effect::PlanarAct::PraiseHim { what }) => sel_filter(what),
            Effect::MustBlockTarget { blocker, attacker } => {
                sel_filter(blocker).or_else(|| sel_filter(attacker))
            }
            Effect::MustAttackPlayerThisTurn { attacker, .. } | Effect::MustAttackPlayerFor { attacker, .. } => {
                sel_filter(attacker)
            }
            Effect::DealDamageEqualToPower { target, .. } => {
                sel_filter(target).or_else(|| implicit_any_target_if_bare(target))
            }
            Effect::DealDamageFrom { source, to, .. } => sel_filter(to).or_else(|| sel_filter(source)),
            // Land hosing targets the land slot (Tide Shaper's kicked mode).
            Effect::BecomeBasicLand { what, .. }
            | Effect::GainLandType { what, .. }
            | Effect::GainChosenBasicLandType { what, .. } => sel_filter(what),
            // The chosen creature (`source`) is the targeted object; the
            // per-creature/opponent recipients are not targeted.
            Effect::DealDamageEqualToPowerToEach { source, .. } => sel_filter(source),
            Effect::EachDealsDamageEqualToPower { target, .. }
            | Effect::EachDealsDamage { to: target, .. } => {
                sel_filter(target).or_else(|| implicit_any_target_if_bare(target))
            }
            // The targeted side may be `b` when `a` is the source itself
            // (Volatile Stormdrake exchanges `This` with a targeted creature).
            Effect::ExchangeControl { a, b }
            | Effect::ExchangeSpellAndCreatureControl { a, b }
            | Effect::ExchangeTextBoxes { a, b, .. }
            | Effect::ExchangePower { a, b, .. }
            | Effect::WeldArtifacts { a, b } => {
                sel_filter(a).or_else(|| sel_filter(b))
            }
            // "Move a counter from this onto target creature" (Afiya Grove):
            // `requires_target` already saw the slot, so the filter walker has
            // to as well or the trigger binds nothing.
            Effect::MoveCounters { from, to, .. } => sel_filter(from).or_else(|| sel_filter(to)),
            Effect::PutCountersOf { from, to } => sel_filter(from).or_else(|| sel_filter(to)),
            Effect::RedirectNextDamage { target, to, .. }
            | Effect::PreventNextDamageAndDeal { target, to, .. } => {
                sel_filter(target).or_else(|| sel_filter(to))
            }
            Effect::PreventNextFromChosenSourceTo { what: to, .. }
            | Effect::PreventNextFromChosenSourceToTeam { to, .. }
            | Effect::ShieldTeamDealing { to, .. } => sel_filter(to),
            Effect::ExchangeControlChoosing { with, .. } => sel_filter(with),
            // "Target player creates a … token" (Emeritus of Truce): the
            // only slot is a player, so the UI target picker must offer
            // seats and *not* every permanent on the board — which is what
            // an unclassified effect falls back to (`Any`).
            Effect::CreateToken { who, count, .. } => implicit_player_if_bare_player_ref(who)
                .or_else(|| implicit_player_in_value(count)),
            Effect::CreateTokenAttacking { who, .. }
            | Effect::Amass { who, .. }
            | Effect::EmpowerJace { who, .. }
            | Effect::Incubate { who, .. } => implicit_player_if_bare_player_ref(who),
            Effect::GainLife { who, .. } | Effect::LoseLife { who, .. } => {
                sel_filter(who).or_else(|| implicit_player_if_bare_player_field(who))
            }
            Effect::LoseHalfLife { who, .. }
            | Effect::LoseLifePerControlled { who, .. }
            | Effect::MillHalf { who, .. }
            | Effect::MillThenDrawPerType { who, .. }
            | Effect::DiscardHalf { who, .. }
            | Effect::DoubleLife { who }
            | Effect::SacrificeHalf { who, .. }
            | Effect::SacrificeAllButN { who, .. }
            | Effect::SacrificeOneOfEach { who, .. } => sel_filter(who),
            Effect::SetLifeTotal { who, .. } => sel_filter(who),
            Effect::Destroy { what }
            | Effect::DestroyAndRemember { what }
            | Effect::DestroyNoRegen { what }
            | Effect::ForgetCommanderDamage { what }
            | Effect::MakeCommander { what }
            | Effect::SpellBecomesCopyOf { what, .. }
            | Effect::Regenerate { what }
            | Effect::HealInsteadOfDestroyedThisTurn { what }
            | Effect::AdaptAsThoughNoCounters { what }
            | Effect::RegenerateThenGainControl { what }
            | Effect::CantBeRegeneratedThisTurn { what }
            | Effect::DamageToStands { what, .. }
            | Effect::ExileIfWouldDieThisTurn { what }
            | Effect::ExileIfWouldDieThisTurnLinked { what }
            | Effect::ExileIfLeavesBattlefield { what }
            | Effect::ExileIfLeavesBattlefieldThisTurn { what }
            | Effect::ExileLinkedTo { what, .. }
            | Effect::GrantDamageExilesVictimThisTurn { what }
            | Effect::GrantDamageDeniesRegenerationThisTurn { what }
            | Effect::WhenTargetLeavesBattlefieldThisTurn { what, .. }
            | Effect::WhenObjectDealsCombatDamageToPlayerThisTurn { what, .. }
            | Effect::GrantFlashbackThisTurn { what }
            | Effect::GrantJumpStartThisTurn { what }
            | Effect::GrantFlashbackWithCostThisTurn { what, .. }
            | Effect::GrantEscapeThisTurn { what, .. }
            | Effect::GrantEscapeWithCostThisTurn { what, .. }
            | Effect::GrantEmbalmThisTurn { what }
            | Effect::GrantEncoreThisTurn { what }
            | Effect::GrantHarmonizeThisTurn { what }
            | Effect::GrantMiracle { what, .. }
            | Effect::GrantMiracleReduced { what, .. }
            | Effect::Exile { what }
            | Effect::ReturnFaceDownAsForest { what }
            | Effect::CloakPileWithTop { what, .. }
            | Effect::PutFaceDownAsCyberman { what, .. }
            | Effect::ExileWithSource { what }
            | Effect::RemoveAllCountersDiscountNextSpell { what }
            | Effect::ExileSameNameAsTarget { what, .. }
            | Effect::ExileTaggedWithSource { what }
            | Effect::ExileLinked { what }
            | Effect::ExileOntoAttractionWithMidway { what }
            | Effect::ReassembleContraption { what }
            | Effect::ExileUntilSourceLeaves { what, .. }
            | Effect::ExileUntilAnchorLeaves { what, .. }
            | Effect::ExileUntilOpponentMonarch { what }
            | Effect::ExileReturnNextEndStep { what, .. }
            | Effect::Assimilate { what }
            | Effect::FlipUntilLossThenTokenCopies { what }
            | Effect::ExileReturnAtYourNextUpkeep { what }
            | Effect::ExileReturnToOwnerNextEndStep { what, .. }
            | Effect::ExileReturnAtOwnersNextEndStep { what }
            | Effect::Provoke { what }
            | Effect::MustBlockSource { what, .. }
            | Effect::DestroyThenVictimControllersMakeToken { what, .. }
            | Effect::Suspect { what }
            | Effect::ClearSuspected { what }
            | Effect::ReplaceCreatureTypeText { what, .. }
            | Effect::Detain { what }
            | Effect::CounterSpell { what }
            | Effect::CopySpellForEachOtherLegalTarget { what }
            | Effect::CasterCopiesSpellForEachOtherMatchingTarget { what, .. }
            | Effect::CounterSpellIfNameExiledWithSource { what }
            | Effect::CounterSpellExileSameNamed { what, .. }
            | Effect::CounterSpellExileMayPlayFree { what }
            | Effect::CounterSpellDrawIfUnderpaid { what }
            | Effect::CounterSpellToZone { what, .. }
            | Effect::MoveSpellToZone { what, .. }
            | Effect::CounterSpellExileNameLock { what }
            | Effect::ExileSpellLinked { what }
            | Effect::CounterAbility { what }
            | Effect::CounterSpellOrAbility { what }
            | Effect::CounterUnlessPaid { what, .. }
            | Effect::CounterUnless { what, .. }
            | Effect::MakeSpellUncounterable { what }
            | Effect::CastWithoutPayingImmediate { what, .. }
            | Effect::CastImmediateForLife { what, .. }
            | Effect::CastImmediateAnyManaType { what, .. }
            | Effect::CastCopyForCost { what, .. }
            | Effect::CastImmediatePayingExtra { what, .. }
            | Effect::CopySpell { what, .. }
            | Effect::CopySpellWithRiders { what, .. }
            | Effect::CopySpellAsOneOne { what, .. }
            | Effect::CopySpellNotLegendary { what, .. }
            | Effect::CopySpellAddingTypes { what, .. }
            | Effect::Connive { what, .. }
            | Effect::CopySpellMayChooseTargets { what, .. }
            | Effect::CopySpellForPlayer { what, .. }
            | Effect::GainControl { what, .. }
            | Effect::GainControlWhileSourceRemains { what }
            | Effect::GainControlWhileYouControlSource { what }
            | Effect::GainControlWhileSourceTapped { what } | Effect::GainControlWhileSourceTappedAndMatches { what, .. }
            | Effect::GainControlWhileYouControlSourceTapped { what }
            | Effect::GainControlWhileCounter { what, .. }
            | Effect::GainControlWhileMatches { what, .. }
            | Effect::GainControlWhileMonarch { what, .. }
            | Effect::GainKeywordsYourCreaturesHave { what, .. }
            | Effect::GrantKeywordWhileSourceTapped { what, .. }
            | Effect::DoubleTriggersWhileSourceTapped { what }
            | Effect::SacrificeThenRevealUntilSharedType { what }
            | Effect::ExileThenRevealUntilSharedType { what }
            | Effect::ExileFromGraveyardBecomeCopy { what }
            | Effect::BecomeCopyOfExiledCard { what, .. }
            | Effect::ReturnSameNameFromAllGraveyards { what }
            | Effect::CounterAbilityAndDestroySource { what }
            | Effect::CounterAbilityAndStripSource { what }
            | Effect::CounterAbilityAndLockSource { what }
            | Effect::GainControlAndReattachAura { what }
            | Effect::ReattachAura { what, .. }
            | Effect::BounceStealAttachmentsReattach { what }
            | Effect::AddMusicCounterGrantUpkeepToll { what }
            | Effect::RemoveFromCombatUnblocking { what }
            | Effect::RemoveBlockerThenReblock { what, .. } => sel_filter(what),
            Effect::SacrificeEachWhenOtherLeavesThisTurn { a, b } => sel_filter(a).or_else(|| sel_filter(b)),
            Effect::LookExileAnyNumberRestBack { who, .. }
            | Effect::PutTopOnBottom { who }
            | Effect::LookAtHandCastFree { who, .. } => sel_filter(who),
            Effect::MayReturnSharingPermanentType { with: what }
            | Effect::ChangeTargetOfAbility { what }
            | Effect::CopySpellForEachOtherLegalCreature { what, .. }
            | Effect::CopySpellTargeting { what, .. }
            | Effect::EyeOfTheStorm { what }
            | Effect::SearchOpponentLibraryForSameName { what } => sel_filter(what),
            Effect::RevealLibraryNamedCountPunish { who, .. }
            | Effect::AlternatingExileFromHand { who } => sel_filter(who),
            // The target may be the moved object (`what`: Kor Outfitter's
            // "target Equipment") or the host (`to`: Maul's "attach this to
            // target creature"). Prefer whichever sub-selector carries slot 0.
            // Chef's Kiss targets a spell on the stack.
            Effect::ChefsKiss => Some(&SINGLE_TARGET_SPELL),
            Effect::Attach { what, to }
            | Effect::AttachAnyNumberTo { what, to }
            | Effect::AttachDistinctToEach { what, to } => sel_filter(what).or_else(|| sel_filter(to)),
            Effect::KeywordAttach { to } => sel_filter(to),
            Effect::TargetPlayerThen { filter, .. } => Some(filter),
            // "Tap all lands target player controls" surfaces the implicit
            // Player filter (Mistbind Clique); plain selectors keep theirs.
            Effect::PhaseOut { what, .. }
            | Effect::PhaseOutUntilYourNextTurnEnds { what }
            | Effect::UntargetableByYourOpponentsThisTurn { what }
            | Effect::TurnFaceDown { what }
            | Effect::TurnFaceDownAs { what, .. }
            | Effect::OwnerShufflesInExilesTopPlaysOrCasts { what }
            | Effect::PutFaceDownOntoBattlefield { what, .. }
            | Effect::PutFaceDownAsNotedSpell { what, .. }
            | Effect::TokenCopyTappedAttacking { source: what }
            | Effect::GrantSuspend { what, .. }
            | Effect::Clockspin { what }
            | Effect::RestrictMayPlayToCasting { what }
            | Effect::SetCopiableNameAndTypes { what, .. }
            | Effect::SetCopiableCreatureTypes { what, .. }
            | Effect::ModularCounters { what }
            | Effect::BecomeBlocked { what }
            | Effect::RememberPermanentOnSource { what }
            | Effect::Tap { what }
            | Effect::DistributeCountersAmong { what, .. }
            | Effect::SetSaddled { what }
            | Effect::TapAndUntapLock { what }
            | Effect::TapAndLockWhileSourcePresent { what, .. }
            | Effect::TapBlockedByAndSkipUntap { what }
            | Effect::TapOrUntap { what }
            | Effect::Untap { what, .. } => {
                sel_filter(what).or_else(|| implicit_player_if_controlled_by_target(what))
            }
            Effect::UnlessPlayerPays { then, .. } => then.primary_target_filter(),
            Effect::AddCounter { what, .. }
            | Effect::AddCounterOfTriggerKind { what, .. }
            | Effect::RemoveCounter { what, .. }
            | Effect::RemoveAllCounters { what }
            | Effect::RemoveAnyCounter { what }
            | Effect::RemoveCountersUpTo { what, .. }
            | Effect::RemoveAnyNumberOfCounters { what }
            | Effect::SetLoyalty { what, .. }
            | Effect::GrantLoyaltyTwiceThisTurn { what }
            | Effect::LoyaltyTwoMoreTimesThisTurn { what }
            | Effect::BecomeTreasure { what, .. }
            | Effect::AddCounterOfPresentKind { what }
            | Effect::AddCounterOfEachKindAmong { onto: what, .. }
            | Effect::AddCounterOfEachKindOn { what }
            | Effect::AddOrRemoveCounterOfEachKindOn { what }
            | Effect::AddMissingCounterKindFromYours { what }
            | Effect::ExileSameNameInvestigate { what }
            | Effect::AddKeywordCounter { what, .. }
            | Effect::RemoveKeywordCounter { what, .. }
            | Effect::AddRandomMissingCounter { what, .. } => sel_filter(what),
            // CreateTokenCopyOf — the `source` is the targeted permanent to
            // copy (Esika's Chariot "copy target token you control").
            Effect::CreateTokenCopyOf { source, .. }
            | Effect::CreateTokenCopiesHasteSac { source, .. } => sel_filter(source),
            // CreateTokenAttachedTo — the `target` is the creature the minted
            // Aura/Role token attaches to (Splashy Spellcaster's Role).
            Effect::CreateTokenAttachedTo { target, .. }
            | Effect::CreateTokenAttachedToEach { target, .. }
            | Effect::ReturnDyingSubjectAttachmentsTo { host: target, .. }
            | Effect::AttachSourcesFormerEquipmentTo { host: target } => sel_filter(target),
            Effect::PumpPT { what, .. }
            | Effect::SetBasePT { what, .. }
            | Effect::SetBasePtLive { what, .. }
            | Effect::SwitchPT { what, .. }
            | Effect::DoublePower { what, .. } => {
                sel_filter(what).or_else(|| implicit_creature_if_bare_target(what))
            }
            Effect::BecomeCreature { what, .. }
            | Effect::BecomeCreatureLosingTypes { what, .. }
            | Effect::SetCardTypesTo { what, .. }
            | Effect::SetCardTypesFor { what, .. }
            | Effect::AmendCopiableValues { what, .. }
            | Effect::AddCopiableStaticAbilities { what, .. }
            | Effect::BecomeFoodArtifact { what }
            | Effect::BecomeNamed { what, .. } => sel_filter(what),
            Effect::AnimateAsCreature { what, .. } => sel_filter(what),
            // Riptide Mangler: the target hides in the power value ("base
            // power becomes target creature's power"), not in `what`.
            Effect::SetBaseToughness { what, toughness: power, .. }
            | Effect::SetBasePower { what, power, .. } => sel_filter(what).or_else(|| match power {
                Value::CountOf(s) | Value::PowerOf(s) | Value::ToughnessOf(s) => sel_filter(s),
                _ => None,
            }),
            Effect::GrantKeyword { what, .. }
            | Effect::GrantKeywordThroughControllersNextCombat { what, .. }
            | Effect::GrantKeywords { what, .. }
            | Effect::ReplaceColorWord { what, .. }
            | Effect::ReplaceBasicLandType { what, .. }
            | Effect::GrantProtectionFromChosenColor { what, .. }
            | Effect::GrantProtectionFromChosenColorOrColorless { what, .. }
            | Effect::GrantProtectionFromChosenCardType { what, .. }
            | Effect::GrantHexproofAndEvasionFromChosenColor { what, .. }
            | Effect::BecomeChosenColorWithHexproof { what, .. }
            | Effect::GainProtectionFromPlayer { what, .. }
            | Effect::CantBeBlockedByPlayer { what, .. } => sel_filter(what),
            Effect::Move { what, .. } | Effect::BottomInRandomOrder { what } => sel_filter(what),
            // Player-targeting effects: surface the filter so the bot's
            // auto-target heuristic can find the opp / caster without a
            // manual Target. The filter is typically `Player` (Mind Rot,
            // Sign in Blood) but can be narrower (Howling Mine-style "you").
            Effect::Discard { who, .. }
            | Effect::PlayerMayStampSourceTurn { who }
            | Effect::LureCreaturesToSourceNextTurn { who, .. }
            | Effect::AttackIfAbleDuringTheirNextTurn { who }
            | Effect::AttackIfAbleThisTurn { who }
            | Effect::DiscardAnyNumber { who, .. }
            | Effect::SetNoMaxHandSize { who }
            | Effect::NoMaxHandSizeUntilNextTurn { who }
            | Effect::SetMaxHandSize { who, .. }
            | Effect::ReduceMaxHandSize { who, .. }
            | Effect::Draw { who, .. }
            | Effect::Mill { who, .. }
            | Effect::MillUntilLands { who, .. }
            | Effect::MillUntilMatching { who, .. }
            | Effect::MillTwoRepeatSharing { who, .. }
            | Effect::ExileTopOfLibrary { who, .. }
            | Effect::ExileTopMintPerChosenColor { who, .. } => {
                sel_filter(who).or_else(|| implicit_player_if_bare_player_field(who))
            }
            Effect::Drain { to, .. } | Effect::DrainLifeLost { to, .. } => {
                sel_filter(to).or_else(|| implicit_player_if_bare_player_field(to))
            }
            Effect::AddPoison { who, .. } => {
                sel_filter(who).or_else(|| implicit_player_if_bare_player_field(who))
            }
            Effect::DiscardChosen { from, .. } | Effect::DiscardChosenFromRevealed { from, .. } => {
                sel_filter(from).or_else(|| implicit_player_if_bare_player_field(from))
            }
            Effect::BottomChosenFromHandAndDraw { from, .. }
            | Effect::TopChosenFromHand { from, .. } => {
                sel_filter(from).or_else(|| implicit_player_if_bare_player_field(from))
            }
            Effect::SearchSplitOpponentChooses { opponent, .. } => {
                sel_filter(opponent).or_else(|| implicit_player_if_bare_player_field(opponent))
            }
            Effect::RedirectSpellTargetToSelf { what } => sel_filter(what),
            Effect::DoubleDamageFromSourceThisTurn { what }
            | Effect::NextCombatDamageThisTurn { what, .. }
            | Effect::TripleCombatDamageToYourOpponentsUntilYourNextTurn { what } => sel_filter(what),
            Effect::CounterSpellDiscardSplicedNames { what } => sel_filter(what),
            Effect::ExchangeCreatureControlWith { who, .. } => sel_filter(who),
            Effect::RedirectYourDamageToChosen { what, .. }
            | Effect::BearYourCreaturesDamage { what }
            | Effect::RedirectYourCombatDamageToTarget { what }
            | Effect::PreventAllDamageFromTargetThisTurn { what, .. } => sel_filter(what),
            Effect::ManaClash { opponent } => {
                sel_filter(opponent).or_else(|| implicit_player_if_bare_player_field(opponent))
            }
            // The rest of the "target player <does something to their own
            // stuff>" family. Every field below is a player by construction,
            // so a bare `PlayerRef::Target(n)` in it names a player slot and
            // the fallback is `Player`, not `Any`. Ungated, Disrupting
            // Scepter's "target player discards a card" offered every
            // battlefield permanent and the pick then resolved to nothing.
            Effect::ExileChosenFromHandOrGraveyard { who, .. }
            | Effect::RevealTopChooseToGraveyard { who, .. }
            | Effect::ExileTopAndGrantMayPlay { who, .. }
            | Effect::RevealHandDiscardAllMatching { who, .. }
            | Effect::RevealHandDiscardMatchingUnlessPayLife { who, .. }
            | Effect::SearchPickedBy { who, .. }
            | Effect::SearchUpToN { who, .. }
            | Effect::ShuffleGraveyardIntoLibrary { who }
            | Effect::ShuffleFilteredGraveyardIntoLibrary { who, .. }
            | Effect::ControlPlayerNextTurn { who } | Effect::ExtraTurnAfterNext { who }
            | Effect::ControlPlayerNextCombat { who }
            | Effect::ManifestFromGraveyard { who, .. }
            | Effect::PlayersControlEachOthersNextTurn { first: who, .. }
            | Effect::ChooseStepToSkipThisTurn { who }
            | Effect::LookAtTop { who, .. }
            | Effect::RearrangeTop { who, .. }
            | Effect::LookTopArrangeTopOrBottom { who, .. }
            | Effect::OrderLibraryBottom { who, .. }
            | Effect::LookTopExileOneOfN { who, .. }
            | Effect::LookTopExileOneFaceDownMayPlay { who, .. }
            | Effect::TakeExtraTurn { who, .. }
            | Effect::PowerUpLockedDuringExtraTurn { who }
            | Effect::RevealUntilCreatureBecomeCopy { who }
            | Effect::LoseGame { who }
            | Effect::RevealHand { who }
            | Effect::RevealTopOfLibrary { who }
            | Effect::ShuffleLibrary { who }
            | Effect::ExchangeGreatest { with: who, .. }
            | Effect::SkipNextCombatPhase { who, .. }
            | Effect::SkipCombatPhasesOfNextTurn { who }
            | Effect::PayLifeRevealExileFromHand { opp: who }
            | Effect::ExileFromGraveyard { who, .. }
            | Effect::Fateseal { who, .. }
            | Effect::PlayerCantCastMatchingThisTurn { who, .. }
            | Effect::PlayerCantCastMatchingDuringTheirNextTurn { who, .. }
            | Effect::PlayersCantPlayFromHandUntilYourNextTurn { who } => {
                implicit_player_if_bare_player_ref(who)
            }
            Effect::PlayerCantPlayLandsThisTurn { player }
            | Effect::SkipPlayerDrawStep { player }
            | Effect::SkipPlayerUntapStep { player } => {
                implicit_player_if_bare_player_ref(player)
            }
            Effect::StaggerPlayerUntilYourNextTurn { who }
            | Effect::ChooseColorThenDiscardMatching { who }
            | Effect::ChooseCardTypeRevealHandDamage { who, .. }
            | Effect::HeadGames { who }
            | Effect::TradeSecrets { who }
            | Effect::NameCardRevealRandomDiscardNamed { who, .. }
            | Effect::NameCardThenRevealTopBin { who }
            | Effect::NameCardRevealUntilThenBin { who }
            | Effect::GuessColorCountInHand { who, .. }
            | Effect::ExileBottomOfGraveyard { who }
            | Effect::AttackMandateNextTurn { who } => {
                implicit_player_if_bare_player_ref(who)
            }
            Effect::RedirectDrawsThisTurn { from } => implicit_player_if_bare_player_ref(from),
            Effect::AddMana { who, pool } => implicit_player_if_bare_player_ref(who)
                .or_else(|| implicit_player_in_payload(pool)),
            // "deals X damage to target player or planeswalker" — the slot has
            // no selector field at all, so the shape is the whole answer.
            Effect::DamageTargetPlayerMayRedirect { .. } => {
                Some(&IMPLICIT_PLAYER_OR_PLANESWALKER)
            }
            // "Target opponent gets an emblem with …" (Ob Nixilis Reignited's
            // ultimate) — the emblem's recipient is the slot.
            Effect::CreateEmblem { who, .. } => implicit_player_if_bare_player_ref(who),
            // Same five, slot-agnostically — see the slot walker's note.
            // Autumn Willow's `{G}` is the one whose *whole* body is the
            // player ref; the rest ride a `Seq` (Questing Phelddagrif's
            // `{U}`: grant flying, then `MayDoBy { who: Target(0) }`).
            Effect::TopOfGraveyardToLibraryTop { who, .. }
            | Effect::LookTopMayPayLifeToBin { who, .. } => {
                implicit_player_if_bare_player_ref(who)
            }
            Effect::WaiveShroudForPlayerThisTurn { player } => {
                implicit_player_if_bare_player_ref(player)
            }
            Effect::ExileUpToNFromGraveyards { of, .. } => {
                of.as_ref().and_then(implicit_player_if_bare_player_ref)
            }
            // Unit variants whose whole shape is "target player <names a card
            // and loses it>": the slot is a player by construction, there is
            // no field to read it off, and without an arm here the enumerator
            // falls back to `Any` and offers the board.
            Effect::NameCardTargetDiscardsOneOrYouDraw
            | Effect::NameCardTargetDiscardsMatching
            | Effect::NameCardExileMatchingAllZones => Some(&IMPLICIT_PLAYER_TARGET),
            // The same shape whose print says "target **opponent**" (Lonis,
            // Fertile Imagination, Liar's Pendulum, Reversal of Fortune): the
            // caster is not a legal choice.
            Effect::LiarsPendulum
            | Effect::ReversalOfFortune
            | Effect::GuildFeud
            | Effect::FertileImagination { .. }
            | Effect::OpponentRevealsPickToBattlefield { .. } => Some(&IMPLICIT_OPPONENT_TARGET),
            Effect::Search { who, .. } | Effect::RevealTopThenShuffle { who, .. } => {
                implicit_player_if_bare_player_ref(who)
            }
            Effect::SacrificeAndRemember { who, .. } => implicit_player_if_bare_player_ref(who),
            // "Exile X target cards from a single graveyard" (Rats' Feast) —
            // the slot is the graveyard's *owner*.
            Effect::MoveChosen { from, .. } => match from {
                Selector::CardsInZone { who, .. } => implicit_player_if_bare_player_ref(who),
                _ => sel_filter(from),
            },
            Effect::DiscardHandDrawThatMany { who } | Effect::DiscardHandDrawThatManyLess { who, .. } => {
                sel_filter(who).or_else(|| implicit_player_if_bare_player_field(who))
            }
            Effect::ExileChosenFromHand { from, .. }
            | Effect::ExileChosenUntilSourceLeaves { from, .. }
            | Effect::ExileFromHandTaxed { from, .. } => {
                sel_filter(from).or_else(|| implicit_player_if_bare_player_field(from))
            }
            Effect::PutCardFromHandOnTopOfLibrary { who }
            | Effect::PutCardsFromHandOnBottom { who, .. } => {
                sel_filter(who).or_else(|| implicit_player_if_bare_player_field(who))
            }
            // Edicts: "target player sacrifices a permanent." `who` usually
            // carries a `target_filtered(Player)`; a bare `Selector::Target(0)`
            // (Diabolic Edict) gets the same `Player` answer from the fallback.
            // This changes only what the enumerator offers (it used to include
            // every permanent), not what needs a target — that is
            // `requires_target`.
            Effect::Sacrifice { who, .. } | Effect::SacrificeGreatestMV { who, .. } => {
                sel_filter(who).or_else(|| implicit_player_if_bare_player_field(who))
            }
            // Compound effects: walk into the children. Spells like Goryo's
            // Vengeance wrap a `Move` (target legendary creature) in a
            // `Seq` alongside a delayed exile trigger; the primary target
            // is still the Move's target.
            Effect::Seq(v) => v.iter().find_map(|e| e.primary_target_filter()),
            // Slot 0 is the first targeting member's own slot 0.
            Effect::SlotGroups(v) => v.iter().find(|e| e.requires_target()).and_then(|e| e.primary_target_filter()),
            Effect::If { then, else_, cond } => then
                .primary_target_filter()
                .or_else(|| else_.primary_target_filter())
                // Tithe names its target player only inside the condition.
                .or_else(|| implicit_player_in_predicate(cond)),
            Effect::DelayUntilWithCapture { capture, body, .. } => {
                body.primary_target_filter().filter(|_| sel_has_target(capture))
            }
            Effect::DelayUntil { body, .. } => body.primary_target_filter(),
            Effect::OptionalTargets { body, .. } => body.primary_target_filter(),
            Effect::WithX { body, .. } | Effect::DamageCantBePrevented { body } => body.primary_target_filter(),
            // The copy *source* is the targeted slot ("becomes a copy of
            // target land").
            Effect::BecomeCopyOf { source, .. }
            | Effect::BecomeCopyKeepingIdentity { source, .. }
            | Effect::BecomeCopyKeepingColorAndThisAbility { source, .. }
            | Effect::BecomeCopyKeepingName { source, .. }
            | Effect::BecomeCopyOfFor { source, .. }
            | Effect::NextEntriesEnterAsCopy { of: source } => sel_filter(source),
            Effect::WhenTargetDiesThisTurn { filter, .. } => {
                filter.as_ref().or(Some(&SelectionRequirement::Creature))
            }
            Effect::WhenTargetDies { .. }
            | Effect::WhenTargetAttacksOpponentThisTurn { .. }
            | Effect::WhenTargetAttacksUnblockedThisTurn { .. } => {
                Some(&SelectionRequirement::Creature)
            }
            Effect::GainLifeWhenTargetDealsDamageThisTurn { .. }
            | Effect::WhenTargetDealsCombatDamageToPlayerThisTurn { .. } => {
                Some(&SelectionRequirement::Creature)
            }
            // Modal cards: surface the first mode's filter as the
            // representative one (UI/bot still need *some* filter to
            // narrow target candidates). Mode-specific validation lives
            // in `target_filter_for_slot_in_mode`, which the cast paths
            // consult once the user/bot has picked a mode.
            Effect::ChooseMode(modes) => modes.iter().find_map(|e| e.primary_target_filter()),
            // Slot 0 is the first *picked* targeting mode, as the slot walk
            // binds it — mode order put Bumi's scry ahead of its earthbend.
            Effect::ChooseN { picks, modes, .. } => picks
                .iter()
                .filter_map(|&i| modes.get(i as usize))
                .find(|m| m.requires_target())
                .and_then(|m| m.primary_target_filter())
                .or_else(|| modes.iter().find_map(|e| e.primary_target_filter())),
            Effect::Escalate { modes, .. } => modes.iter().find_map(|e| e.primary_target_filter()),
            // MayDo wraps an inner effect — surface its filter so the
            // cast prompt narrows correctly when the inner effect needs
            // a target (e.g. "you may sacrifice [target permanent]").
            Effect::Parley { then: body }
            | Effect::ExileTopPushingLuck { then: body, .. }
            | Effect::RevealAnyNumberFromHand { then: body, .. }
            | Effect::MayExileSelfThen { body }
            | Effect::MayExileFromYourGraveyard { then: body, .. }
            | Effect::MayDo { body, .. }
            | Effect::MayPayX { body, .. } | Effect::MayPayXTimes { body, .. } | Effect::MayPayXPlus { body, .. } | Effect::MayPayXOfColor { body, .. } | Effect::MayPayXUpTo { body, .. }
            | Effect::CapTargetsAtX { body }
            | Effect::TargetsExactlyX { body }
            | Effect::RepeatWhileMay { body, .. }
            | Effect::OneSearch { body, .. }
            | Effect::CapTargetsAt { body, .. }
            | Effect::DamageThisWayExiles { body }
            | Effect::ForEachOpponentTarget { body }
            | Effect::ForEachPlayerTarget { body }
            | Effect::BindTargetSlot { body, .. }
            | Effect::BindTargetObjects { body, .. }
            | Effect::PickLetterThen { then: body, .. }
            | Effect::BindScratch { body, .. } => body.primary_target_filter(),
            // "**Target player** may draw a card" (Questing Phelddagrif's
            // `{U}`) — the chooser is a slot of its own, and the body's is
            // still the fallback, so this cannot shadow it.
            Effect::MayDoBy { who, body, .. } => implicit_player_if_bare_player_ref(who)
                .or_else(|| body.primary_target_filter()),
            Effect::MayPay { body, .. } | Effect::MayPayValue { body, .. }
            | Effect::MayPayBy { body, .. } | Effect::PayAnyTime { unpaid: body, .. }
            | Effect::MayPayLife { body, .. }
            | Effect::MaySacrifice { then: body, .. }
            | Effect::MaySacrificeSource { then: body, .. }
            | Effect::MayTap { then: body, .. }
            | Effect::MayDiscard { then: body, .. }
            | Effect::MayDiscardMatching { then: body, .. } => body.primary_target_filter(),
            Effect::PayEnergy { then, .. }
            | Effect::PayEnergyValue { then, .. }
            | Effect::PayAnyEnergy { then } => then.primary_target_filter(),
            // "…unless you pay {cost}" — the target lives in the fallback arm
            // (Knight of the Mists), so a trigger can auto-target it.
            Effect::PayManaOrElse { otherwise, .. }
            | Effect::PayEnergyOrElse { otherwise, .. }
            | Effect::PayEnergyOrElseValue { otherwise, .. } => {
                otherwise.primary_target_filter()
            }
            Effect::Process { then, .. } => then.primary_target_filter(),
            Effect::CollectEvidence { then, .. }
            | Effect::CollectEvidenceX { then }
            | Effect::Forage { then } => then.primary_target_filter(),
            Effect::WithSacrificedPt { body, .. }
            | Effect::WithTappedPower { body, .. }
            | Effect::WithTreasureManaSpent { body, .. }
            | Effect::WithCountersRemovedAsCost { body, .. }
            | Effect::WithTriggerBatch { body, .. }
            | Effect::WithPaidCosts { body, .. }
            | Effect::WithCastDiscards { body, .. }
            | Effect::WithRevealedForCost { body, .. }
            | Effect::WithDiscardedForCost { body, .. }
            | Effect::IfDiscardedForCost { then: body, .. }
            | Effect::ExileFaceDown { body }
            | Effect::MayPickFromHand { body }
            | Effect::CopiesAreColor { body, .. }
            | Effect::Investigate { body }
            | Effect::OnYourNextSpellCastThisTurn { body }
            | Effect::OnYourNextExhaustActivationThisTurn { body }
            | Effect::OnYourNextAttackThisTurn { body }
            | Effect::OnYourNextInstantSorceryThisTurn { body }
            | Effect::OnYourNextSpellOfTypeThisTurn { body, .. }
            | Effect::OnYourNextSpellMatchingThisTurn { body, .. }
            | Effect::OnEachSpellYouCastUntilEndOfYourNextTurn { body }
            | Effect::OnYourNextNamedSpellThisTurn { body }
            | Effect::Repeat { body, .. }
            | Effect::ForEach { body, .. } => body.primary_target_filter(),
            Effect::Endure { target, .. } => sel_filter(target),
            Effect::Perpetually { what, .. } => sel_filter(what),
            Effect::ExchangeBasePowerPerpetually { a, .. } => sel_filter(a),
            Effect::ForgePlaneswalker { from: what, .. } | Effect::LoseNonManaAbilities { what } => sel_filter(what),
            Effect::Conjure(c) => match &c.what {
                crate::effect::Conjured::DuplicateOf(s) => sel_filter(s),
                _ => implicit_player_if_bare_player_ref(&c.who),
            },
            // Earthbend targets a land you control (CR 701.66a).
            Effect::Earthbend { .. } => Some(&EARTHBEND_TARGET),
            Effect::Airbend { what } => sel_filter(what),
            Effect::Goad { what }
            | Effect::LureTargetToSourceNextTurn { what }
            | Effect::GoadForTheGame { what }
            | Effect::Ungoad { what }
            | Effect::GoadWhile { what, .. }
            | Effect::ReturnSelfAttachedTo { host: what }
            | Effect::ReturnSelfTransformedAttachedTo { host: what }
            | Effect::GrantCantAttackYou { what, .. }
            | Effect::Transform { what }
            | Effect::Flip { what }
            | Effect::LoseAllAbilities { what, .. }
            | Effect::LoseKeyword { what, .. }
            | Effect::CantHaveKeywordThisTurn { what, .. }
            | Effect::LoseAllLandwalk { what, .. }
            | Effect::LoseProtectiveKeywords { what, .. }
            | Effect::SkipNextUntap { what }
            | Effect::SkipNextUntaps { what, .. }
            | Effect::GrantTriggeredAbility { what, .. }
            | Effect::WheneverDealtDamageThisTurn { what, .. }
            | Effect::GrantStateTrigger { what, .. }
            | Effect::GainStaticAbility { what, .. }
            | Effect::WatchCombatDamageUntilYourNextTurn { what, .. }
            | Effect::GainActivatedAbility { what, .. }
            | Effect::AddCardTypeIndefinitely { what, .. }
            | Effect::LoseCardTypeUntilEot { what, .. }
            | Effect::BecomeChosenColor { what, .. }
            | Effect::BecomeChosenColors { what, .. }
            | Effect::BecomeChosenCreatureType { what, .. }
            | Effect::GainChosenCreatureType { what, .. }
            | Effect::BecomeColor { what, .. }
            | Effect::BecomeLegendary { what, .. }
            | Effect::ChangeSupertype { what, .. }
            | Effect::BecomeCreatureType { what, .. }
            | Effect::SwitchPowerToughness { what, .. }
            | Effect::AddCreatureTypes { what, .. }
            | Effect::CopyExceptionAddTypes { what, .. }
            | Effect::GainAllCreatureTypes { what, .. }
            | Effect::LoseCreatureType { what, .. }
            | Effect::GrantMayPlay { what, .. }
            | Effect::GrantMayPlayForLife { what, .. }
            | Effect::StampMayPlaySurcharge { what, .. }
            | Effect::LockSpellsAfterGrantedCast { what }
            | Effect::BottomInsteadAfterGrantedCast { what }
            | Effect::EntersTappedAfterGrantedPlay { what }
            | Effect::AffinityAfterGrantedCast { what }
            | Effect::OneCastAmongGranted { what }
            | Effect::GrantedCastOnly { what }
            | Effect::OneCastPerTurnAmongGranted { what }
            | Effect::CapGrantedCastsAtCast { what, .. }
            | Effect::DoubleCountersOnEach { what, .. }
            | Effect::DoubleAllCountersOn { what }
            | Effect::NameCreatureType { what }
            | Effect::NameCreatureTypeBy { what, .. }
            | Effect::NamePlaneswalkerType { what }
            | Effect::NameCard { what, .. }
            | Effect::NameCardAmongOpponentsHands { what, .. }
            | Effect::RememberNamedCard { what }
            | Effect::LockTargetNameUntilYourNextTurn { what }
            | Effect::Explore { who: what }
            | Effect::ExploreAfterScry { who: what } => sel_filter(what),
            Effect::MoveAllCounters { from, to }
            | Effect::MoveAnyNumberOfCounters { from, to, .. }
            | Effect::MoveCounter { from, to, .. }
            | Effect::MoveOneCounter { from, to }
            | Effect::MoveOneOfEachAbsentKind { from, to }
            | Effect::CopyCountersOnto { from, to } => {
                sel_filter(from).or_else(|| sel_filter(to))
            }
            Effect::Tribute { otherwise, .. } => otherwise.primary_target_filter(),
            Effect::TemptingOffer { body, .. } => body.primary_target_filter(),
            Effect::ForEachOpponent { body } => body.primary_target_filter(),
            Effect::JoinForces { body, .. } => body.primary_target_filter(),
            Effect::PlayersMayAccept { if_any, otherwise, .. } => {
                if_any.primary_target_filter().or_else(|| otherwise.primary_target_filter())
            }
            Effect::Punisher {
                options, otherwise, ..
            } => options
                .iter()
                .find_map(|e| e.primary_target_filter())
                .or_else(|| otherwise.primary_target_filter()),
            Effect::NthResolutionThisTurn { branches } => {
                branches.iter().find_map(|e| e.primary_target_filter())
            }
            Effect::SacrificeAnyNumber { per_each, .. } => per_each.primary_target_filter(),
            Effect::IfRevealFromHand { then, else_, .. } => then
                .primary_target_filter()
                .or_else(|| else_.primary_target_filter()),
            // FlipCoin: surface the heads branch first (the active
            // outcome) — same pattern as If/IfRevealFromHand. Falls back
            // to the tails branch if heads has no target.
            Effect::FlipCoin {
                on_heads, on_tails, ..
            } => on_heads
                .primary_target_filter()
                .or_else(|| on_tails.primary_target_filter()),
            // RollDie: surface the first results arm's filter as the
            // representative one (mirrors ChooseMode's pattern). The
            // auto-target picker walks the result-table arm that fires
            // for the rolled face; we surface the first arm for the
            // cast prompt.
            Effect::FlipCoinsUntilLoseOrStop { tiers } => {
                tiers.iter().find_map(|(_, e)| e.primary_target_filter())
            }
            Effect::RollDie { results, .. } => results
                .iter()
                .find_map(|(_, _, e)| e.primary_target_filter()),
            // CR 603.7 — a reflexive body's targets are picked fresh when it
            // resolves, with its own slot numbering, so the enclosing effect's
            // slot-0 filter is not its. Named because the fallthrough recurses.
            Effect::Reflexive { .. } | Effect::ReflexiveTrigger { .. } => None,
            // The first inner effect that has one — the convention the explicit
            // arms above follow (`If`'s `then` before `else_`, heads before
            // tails). `for_each_inner` yields in declaration order, so this
            // applies it to the wrappers no arm named, which used to answer
            // `None` and leave the auto-picker choosing slot 0 against `Any`.
            other => {
                let mut found = None;
                other.for_each_inner(&mut |e| {
                    if found.is_none() {
                        found = e.primary_target_filter();
                    }
                });
                found
            }
        }
    }

    /// Friendliness of the children that actually declare a target slot,
    /// falling back to every child when none of them target.
    fn friendliness_of_targeting_children(children: &[Effect]) -> bool {
        // The first targeting child decides, not `any`: a rider aimed at the
        // same seat as the clause before it isn't a second opinion. Oildeep
        // Gearhulk is `Seq[DiscardChosen(target player), Draw(that player)]`,
        // and `any` read the draw as a gift and made its caster discard.
        // Shadrix Silverquill's `Seq[Draw, LoseLife]` mode stays friendly
        // either way.
        // "Untap target creature and gain control of it" (Overtaker, Bringer of
        // the Red Dawn): the theft decides, whichever half is written first.
        if children.iter().any(|e| matches!(e, Effect::GainControl { what: Selector::Target(0) | Selector::TargetFiltered { slot: 0, .. }, to: None, .. })) {
            return false;
        }
        if let Some(friendly) = Self::sequence_side(children) {
            return friendly;
        }
        let targeting = || children.iter().filter(|e| e.requires_target());
        match targeting().find(|e| !e.says_nothing_of_sides()).or_else(|| targeting().next()) {
            Some(first) => first.prefers_friendly_target(),
            None => children.iter().any(|e| e.prefers_friendly_target()),
        }
    }

    /// Whose slot 0 a sequence wants, where no one step says: held out of
    /// phase, an opponent's (The Pandorica put its own best away); a card out
    /// of a graveyard whose owner gets a token for it, yours (Pharika, God of
    /// Affliction and Funeral Pyre armed an opponent); under a fetched Aura
    /// of one name, an opponent's (Arachnus Spinner's Web); a copy of any
    /// creature you choose, yours (Duplication Device).
    fn sequence_side(children: &[Effect]) -> Option<bool> {
        let held = |e: &Effect| {
            matches!(
                e,
                Effect::PhaseOut { what: Selector::Target(0), until_source_leaves: true }
                    | Effect::PutOntoBattlefieldAttached {
                        host: Some(Selector::Target(0)),
                        filter: SelectionRequirement::HasName(_),
                        ..
                    }
            )
        };
        if children.iter().any(held) {
            return Some(false);
        }
        let any_copy = |e: &Effect| {
            matches!(e, Effect::ChooseOneAmong { chooser: PlayerRef::You, chosen, .. }
                if chosen.any_nested(&|c| matches!(c, Effect::BecomeCopyOfFor { what: Selector::Target(0), .. })))
        };
        if children.iter().any(any_copy) {
            return Some(true);
        }
        // Blinked and back with a counter: yours (Planar Incision, Spaceshift).
        let back = |e: &Effect| {
            matches!(e, Effect::ExileAndReturnToOwner { .. } | Effect::Move { what: Selector::Target(0), to: ZoneDest::Battlefield { .. } })
        };
        let grows = |e: &Effect| {
            matches!(e, Effect::AddCounter { what: Selector::Target(0), kind: CounterType::PlusOnePlusOne, .. }
                | Effect::SpellEntersWithCounters { what: Selector::Target(0), kind: CounterType::PlusOnePlusOne, .. })
        };
        if children.iter().any(back) && children.iter().any(grows) {
            return Some(true);
        }
        let paid_for = |e: &Effect| {
            matches!(e, Effect::CreateToken { who: PlayerRef::OwnerOf(s), .. } if matches!(**s, Selector::Target(0)))
        };
        let unearths = |e: &Effect| {
            matches!(e, Effect::Exile { what: Selector::TargetFiltered { filter, .. } }
                | Effect::Move { what: Selector::TargetFiltered { filter, .. }, to: ZoneDest::Exile } if filter.mentions_offboard_zone())
        };
        (children.iter().any(paid_for) && children.iter().any(unearths)).then_some(true)
    }

    /// A step that only names the target (+0/+0) or recolors it: the one after
    /// it says whose it should be (Arachnus Spinner webbed its own creature,
    /// Cerulean Wisps untapped an opponent's).
    fn says_nothing_of_sides(&self) -> bool {
        matches!(
            self,
            Effect::PumpPT { power: Value::Const(0), toughness: Value::Const(0), .. }
                | Effect::BecomeColor { .. }
                | Effect::AddCounter { amount: Value::Const(0), .. }
        )
    }

    /// Whose side slot `slot` wants — the per-slot answer to
    /// [`prefers_friendly_target`](Self::prefers_friendly_target). One boolean
    /// per effect can't describe Homesickness (`Seq["target player draws two",
    /// "tap target creature", "put a stun counter on it"]`): the friendly Draw
    /// made the whole spell read friendly and the bot stunned its own board.
    /// The child that declares the slot decides (found by
    /// `target_filter_for_slot_in_mode_kicked`); with no single owner, the
    /// whole-effect answer stands.
    pub fn prefers_friendly_target_for_slot(&self, slot: u8, mode: Option<usize>) -> bool {
        if self.slot_draws_for_its_price(slot) {
            return true;
        }
        // "Untap target creature and gain control of it": the untap declares the
        // slot, the theft says whose it should be.
        let steals = |e: &Effect| {
            matches!(e, Effect::Seq(v) if v.iter().any(|c| matches!(c, Effect::GainControl {
                what: Selector::Target(n) | Selector::TargetFiltered { slot: n, .. },
                to: None | Some(PlayerRef::You),
                ..
            } if *n == slot)))
        };
        if steals(self) || matches!((self, mode), (Effect::ChooseMode(ms), Some(m)) if ms.get(m).is_some_and(steals)) {
            return false;
        }
        if let (0, Effect::Seq(v)) = (slot, self)
            && let Some(friendly) = Self::sequence_side(v)
        {
            return friendly;
        }
        self.slot_owner(slot, mode)
            .map(|e| match e {
                // Your worst for their best (Cultural Exchange).
                Effect::ExchangeCreaturesBetween { .. } => slot == 0,
                e if slot == 0 && e.says_nothing_of_sides() && matches!(self, Effect::Seq(_)) => self.prefers_friendly_target(),
                e => e.prefers_friendly_target(),
            })
            .unwrap_or_else(|| self.prefers_friendly_target())
    }

    /// What "you may pay / discard / reveal / exile …; if you do" does: the body
    /// its targets belong to (Jubilant Mascot, Ivy Seer, Forgotten Harvest).
    fn paid_body(&self) -> Option<&Effect> {
        match self {
            Effect::MayPay { body, .. }
            | Effect::MayPayBy { body, .. } | Effect::PayAnyTime { unpaid: body, .. }
            | Effect::MayPayLife { body, .. }
            | Effect::MayPayValue { body, .. }
            | Effect::MayPayGenericUpTo { body, .. }
            | Effect::MayPayRepeatedly { body, .. }
            | Effect::MayDiscard { then: body, .. }
            | Effect::MayDiscardMatching { then: body, .. }
            | Effect::MayExileFromYourGraveyard { then: body, .. }
            | Effect::RevealAnyNumberFromHand { then: body, .. } => Some(body),
            _ => None,
        }
    }

    /// The child that declares target slot `slot` (in `mode`, for a modal
    /// effect), or `None` when no single child owns it. The walk behind
    /// [`prefers_friendly_target_for_slot`](Self::prefers_friendly_target_for_slot)
    /// and [`player_slot_is_hostile`](Self::player_slot_is_hostile).
    pub fn slot_owner(&self, slot: u8, mode: Option<usize>) -> Option<&Effect> {
        match self {
            Effect::Seq(v) => v.iter().find_map(|c| c.slot_owner(slot, None)),
            Effect::SlotGroups(v) => Self::slot_group_owner(v, slot).and_then(|(m, rel)| m.slot_owner(rel, None)),
            // A "choose N" numbers one slot per target-bearing mode, in
            // `picks` order (the `ChooseN` resolution arm's binding): slot k
            // is that mode's own slot 0.
            Effect::ChooseN { picks, modes, .. } if mode.is_none() => {
                let mut owners = picks.iter().filter_map(|&i| modes.get(i as usize)).filter(|m| m.requires_target());
                match owners.nth(slot as usize) {
                    Some(m) => m.slot_owner(0, None),
                    None => modes.iter().find_map(|e| e.slot_owner(slot, None)),
                }
            }
            Effect::ChooseMode(modes) | Effect::ChooseN { modes, .. } => match mode {
                Some(m) => modes.get(m).and_then(|e| e.slot_owner(slot, None)),
                None => modes.iter().find_map(|e| e.slot_owner(slot, None)),
            },
            Effect::If { then, else_, .. } => {
                then.slot_owner(slot, mode).or_else(|| else_.slot_owner(slot, mode))
            }
            Effect::MayDo { body, .. }
            | Effect::MayDoBy { body, .. }
            | Effect::CapTargetsAtX { body }
            | Effect::TargetsExactlyX { body }
            | Effect::RepeatWhileMay { body, .. }
            | Effect::OneSearch { body, .. }
            | Effect::CapTargetsAt { body, .. }
            | Effect::DamageThisWayExiles { body }
            | Effect::ForEachOpponentTarget { body }
            | Effect::ForEachPlayerTarget { body }
            | Effect::BindTargetSlot { body, .. }
            | Effect::BindTargetObjects { body, .. }
            | Effect::BindScratch { body, .. }
            | Effect::PickLetterThen { then: body, .. }
            | Effect::OptionalTargets { body, .. }
            | Effect::MayPayX { body, .. } | Effect::MayPayXTimes { body, .. } | Effect::MayPayXPlus { body, .. } | Effect::MayPayXOfColor { body, .. } | Effect::MayPayXUpTo { body, .. }
            | Effect::Repeat { body, .. } => body.slot_owner(slot, mode),
            other if other.paid_body().is_some_and(|b| b.requires_target()) => {
                other.paid_body().and_then(|b| b.slot_owner(slot, mode))
            }
            Effect::RollDie { results, .. } if results.iter().any(|(_, _, e)| e.requires_target()) => {
                results.iter().find_map(|(_, _, e)| e.slot_owner(slot, mode))
            }
            other => other
                .target_filter_for_slot_in_mode_kicked(slot, None, false)
                .is_some()
                .then_some(other),
        }
    }

    /// Is `slot` one of "return any number of target permanents you control to
    /// their owners' hands" (Paradoxical Outcome)? The auto-picker fills it with
    /// cheap permanents only: recasting is the price of each return.
    pub fn slot_bounces_own_to_hand(&self, slot: u8, mode: Option<usize>) -> bool {
        fn returns_target(e: &Effect) -> bool {
            match e {
                Effect::Move { what: Selector::Target(0), to: ZoneDest::Hand(_) } => true,
                Effect::Seq(v) => v.iter().any(returns_target),
                _ => false,
            }
        }
        matches!(self.slot_owner(slot, mode), Some(Effect::ApplyToTargets { max_targets, filter, effect, .. })
            if *max_targets > 1 && filter.excludes_opponents_side() && returns_target(effect))
    }

    /// Is player slot `slot` a gift — the named player may take a free copy of
    /// a spell (Parnesse), or each of "any number of target players" searches
    /// for a land, gains life or draws (Turtle Tracks, Hunters' Feast)? An
    /// optional gift slot is one the auto-picker leaves empty rather than hand
    /// an opponent the upside.
    pub fn player_slot_is_gift(&self, slot: u8) -> bool {
        fn names(sel: &Selector, slot: u8) -> bool {
            matches!(sel, Selector::Target(n) | Selector::Player(PlayerRef::Target(n)) if *n == slot)
        }
        fn walk(e: &Effect, slot: u8, found: &mut bool) {
            match e {
                Effect::CopySpellForPlayer { who: PlayerRef::Target(n), .. } if *n == slot => *found = true,
                // Every slot of a player fan-out binds its body's `Target(0)`.
                Effect::ApplyToTargets { max_targets, filter, effect, .. }
                    if slot < *max_targets && filter.is_player_only() =>
                {
                    // Wheel and Deal's "discard, then draw seven" is no gift.
                    let mut gift = false;
                    walk(effect, 0, &mut gift);
                    *found |= gift && !effect.player_slot_is_hostile(0, None);
                    return;
                }
                Effect::Search { who: PlayerRef::Target(n), .. } if *n == slot => *found = true,
                Effect::GainLife { who, .. } | Effect::Draw { who, .. } if names(who, slot) => *found = true,
                _ => {}
            }
            e.for_each_inner(&mut |i| walk(i, slot, found));
        }
        let mut found = false;
        walk(self, slot, &mut found);
        found
    }

    /// "Target player [mills a few,] draws N cards and loses at most N life"
    /// (Sign in Blood, Atrocious Experiment, Vault Plunderer): a gift, whichever
    /// step declares the slot.
    fn slot_draws_for_its_price(&self, slot: u8) -> bool {
        let steps = match self {
            Effect::TargetPlayerThen { then, .. } if slot == 0 => return then.slot_draws_for_its_price(0),
            Effect::Seq(v) => v,
            _ => return false,
        };
        let names = |sel: &Selector| match sel {
            Selector::Target(n) | Selector::Player(PlayerRef::Target(n)) | Selector::TargetFiltered { slot: n, .. } => *n == slot,
            _ => false,
        };
        let (mut drawn, mut lost) = (0, 0);
        for e in steps {
            match e {
                Effect::Draw { who, amount: Value::Const(n) } if names(who) => drawn += n,
                Effect::LoseLife { who, amount: Value::Const(n) } if names(who) => lost += n,
                Effect::Mill { who, amount: Value::Const(n) } if names(who) && *n <= 4 => {}
                _ => return false,
            }
        }
        drawn > 0 && drawn >= lost
    }

    /// Slot `slot` is a player target the effect wants to hurt: a discard,
    /// damage, life loss, mill, sacrifice or hand / graveyard exile whose slot
    /// admits a player. The pickers used to try the caster first for every
    /// player slot, so Arcane Omens discarded its caster's hand. Only shapes of
    /// certain polarity are listed; a loot or a gift stays caster-first, so the
    /// answer is "hostile", not "friendly or not".
    pub fn player_slot_is_hostile(&self, slot: u8, mode: Option<usize>) -> bool {
        /// What it takes from the player's board rather than their hand or face.
        fn whole_side(sel: &Selector) -> bool {
            matches!(sel, Selector::ControlledBy { who: PlayerRef::Target(_), .. } | Selector::EachMatching { .. } | Selector::CardsInZone { .. })
        }
        /// Says nothing of whose side it is for; its neighbours do.
        fn neutral(e: &Effect) -> bool {
            matches!(
                e,
                Effect::BecomeColor { .. }
                    | Effect::BecomeCreatureType { .. }
                    | Effect::RevealHand { .. }
                    | Effect::ReturnResolvingSpellToHand
                    | Effect::ReturnLinkedExilesToHand { .. }
                    | Effect::DelayUntil { .. }
            )
        }
        fn hostile(e: &Effect) -> bool {
            match e {
                // What strips a hand, a library, a pool or a whole board.
                Effect::ExileHand { .. }
                | Effect::ExileHandLinked { .. }
                | Effect::DiscardChosenFromRevealed { .. }
                | Effect::DiscardUnlessKind { .. }
                | Effect::DiscardUnlessPutCardOnTop { .. }
                | Effect::DiscardThese { .. }
                | Effect::PutOnLibraryFromHand { .. }
                | Effect::PutCardFromHandOnTopOfLibrary { .. }
                | Effect::NameCardExileMatchingAllZones
                | Effect::NameCardThenExileFromZones { .. }
                | Effect::NameCardTargetDiscardsOneOrYouDraw
                | Effect::ExileAllCopiesOfTargetName { .. }
                | Effect::LifeGainLockThisTurn { .. }
                | Effect::LoseUnspentMana { .. }
                | Effect::DrainPower { .. }
                | Effect::AddPoison { .. }
                | Effect::DestroyEachMatchingWithManaValue { .. } => true,
                // "Each player other than target player creates …" (Death by Dragons).
                Effect::CreateToken { who: PlayerRef::EachPlayerExceptControllerOf(_), .. } => true,
                Effect::LoseAllAbilities { what, .. }
                | Effect::Tap { what }
                | Effect::Destroy { what }
                | Effect::DestroyNoRegen { what }
                | Effect::Exile { what }
                | Effect::ExileReturnToOwnerNextEndStep { what, .. } => whole_side(what),
                // Their board or hand to anywhere but the battlefield; their
                // graveyard to their hand is a gift.
                Effect::Move { what: what @ Selector::ControlledBy { .. }, to } => {
                    whole_side(what) && !matches!(to, ZoneDest::Battlefield { .. })
                }
                Effect::AsPlayer { who: PlayerRef::Target(_), body } if matches!(&**body, Effect::Seq(v)
                    if v.iter().any(|e| matches!(e, Effect::PumpPT { power, toughness, .. }
                        if !(Effect::value_is_non_negative(power) && Effect::value_is_non_negative(toughness))))) => true,
                Effect::PumpPT { what, power, toughness, .. } => {
                    whole_side(what) && !(Effect::value_is_non_negative(power) && Effect::value_is_non_negative(toughness))
                }
                Effect::SetBasePT { what, power: Value::Const(p), .. } => whole_side(what) && *p <= 1,
                Effect::ForEach { selector, body } if whole_side(selector) => {
                    matches!(**body, Effect::Destroy { .. } | Effect::DestroyNoRegen { .. } | Effect::Exile { .. })
                }
                Effect::SeparateIntoPiles { what, chosen, .. } => {
                    whole_side(what) && matches!(**chosen, Effect::Destroy { .. } | Effect::DestroyNoRegen { .. })
                }
                Effect::MoveChosen { from, to, .. } => whole_side(from) && !matches!(to, ZoneDest::Battlefield { .. }),
                Effect::ChooseSomeAmong { chosen, .. } | Effect::ChooseOneAmong { chosen, .. } => match &**chosen {
                    Effect::Move { to, .. } => !matches!(to, ZoneDest::Hand(_) | ZoneDest::Battlefield { .. }),
                    Effect::Exile { .. } | Effect::DiscardThese { .. } | Effect::ExileAllCopiesOfTargetName { .. } => true,
                    _ => false,
                },
                Effect::UnlessPlayerPays { then: body, .. }
                | Effect::DamageCantBePrevented { body }
                | Effect::PlayerChoosesNumber { then: body, .. }
                | Effect::AsPlayer { who: PlayerRef::Target(_), body } => hostile(body),
                Effect::ClashWithOpponent { on_win, on_lose, .. } => hostile(on_win) && on_lose.as_deref().is_none_or(hostile),
                Effect::Discard { .. }
                | Effect::PlayerMayStampSourceTurn { .. }
                | Effect::DiscardChosen { .. }
                | Effect::DiscardHalf { .. }
                | Effect::DealDamage { .. }
                | Effect::DealDamageDivided { .. }
                | Effect::DealDamageEqualToPower { .. }
                | Effect::DealDamageFrom { .. }
                // Princess Snowfall: the Dwarves shot their own controller.
                | Effect::EachDealsDamage { .. }
                | Effect::EachDealsDamageEqualToPower { .. }
                | Effect::LoseLife { .. }
                | Effect::Drain { .. }
                | Effect::DrainLifeLost { .. }
                | Effect::Mill { .. }
                | Effect::Sacrifice { .. }
                | Effect::SacrificeHalf { .. }
                | Effect::SacrificeAllButN { .. }
                | Effect::SacrificeOneOfEach { .. }
                | Effect::EachCreatureSacrificedUnlessLife { .. }
                | Effect::SacrificeAndRemember { .. }
                | Effect::ExileFromHand { .. }
                | Effect::ExileFromHandLinked { .. }
                | Effect::ExileChosenFromHand { .. }
                | Effect::ExilePlayerGraveyard { .. }
                | Effect::ExileTopOfLibrary { .. }
                | Effect::LookAtHand { .. }
                | Effect::RevealHandDiscardAllMatching { .. }
                // Cabal Therapist: the bot stripped its own hand.
                | Effect::NameCardTargetDiscardsMatching
                // An Aura attached to a player is a Curse (Curse of
                // Predation, Curse of Opulence): the bot cursed itself.
                | Effect::Attach { .. }
                // "Goad each creature target player controls" (Maestros
                // Confluence): the bot goaded its own team.
                | Effect::Goad { .. }
                | Effect::GoadForTheGame { .. }
                | Effect::GoadWhile { .. }
                // Kozilek, the Broken Reality: the manifests come out of the
                // player's hand and its controller draws for them.
                | Effect::ManifestFromHand { .. }
                // Vendilion Clique: you pick their best nonland card to bottom.
                | Effect::BottomChosenFromHandAndDraw { .. }
                // Yosei, the Morning Star: the bot locked its own untap step.
                | Effect::SkipPlayerUntapStep { .. } => true,
                Effect::ApplyToTargets { effect, .. } => hostile(effect),
                Effect::TargetPlayerThen { then, .. } => hostile(then),
                Effect::MayDo { body, .. }
                | Effect::MayDoBy { body, .. }
                | Effect::CapTargetsAtX { body }
                | Effect::TargetsExactlyX { body }
                | Effect::RepeatWhileMay { body, .. }
                | Effect::OneSearch { body, .. }
                | Effect::CapTargetsAt { body, .. }
                | Effect::DamageThisWayExiles { body }
                | Effect::ForEachOpponentTarget { body }
                | Effect::ForEachPlayerTarget { body }
                | Effect::BindTargetSlot { body, .. }
                | Effect::BindTargetObjects { body, .. }
                | Effect::BindScratch { body, .. }
                | Effect::PickLetterThen { then: body, .. }
                | Effect::OptionalTargets { body, .. }
                | Effect::MayPayX { body, .. } | Effect::MayPayXTimes { body, .. } | Effect::MayPayXPlus { body, .. } | Effect::MayPayXOfColor { body, .. } | Effect::MayPayXUpTo { body, .. }
                // Each Dwarf's damage (Princess Snowfall), a pinned X, a paid rider.
                | Effect::ForEach { body, .. }
                | Effect::WithX { body, .. }
                | Effect::MayPay { body, .. }
                | Effect::Repeat { body, .. } => hostile(body),
                // Every step that aims at anyone hostile ("each lose 2 life and
                // sacrifice a creature" — Priest of Forgotten Gods; "exile the
                // top card, then damage that player" — Soulfire Eruption); a
                // mixed body ("draws two and loses 2 life") stays friendly.
                Effect::Seq(v) => {
                    let mut aimed = v.iter().filter(|e| e.requires_target() && !neutral(e)).peekable();
                    aimed.peek().is_some() && aimed.all(hostile)
                }
                Effect::If { then, else_, .. } => match (then.requires_target(), else_.requires_target()) {
                    (true, true) => hostile(then) && hostile(else_),
                    (true, false) => hostile(then),
                    (false, true) => hostile(else_),
                    (false, false) => false,
                },
                _ => false,
            }
        }
        // "Target player draws two cards, then discards four" (Wistful Thinking).
        if let Effect::Seq(v) = self {
            let cards = |wanted: fn(&Effect) -> Option<&Value>| -> i32 {
                v.iter().filter_map(wanted).map(|n| if let Value::Const(k) = n { *k } else { 0 }).sum()
            };
            let drawn = cards(|e| match e {
                Effect::Draw { who: Selector::Target(_) | Selector::TargetFiltered { .. }, amount } => Some(amount),
                _ => None,
            });
            let lost = cards(|e| match e {
                Effect::Discard { who: Selector::Target(_) | Selector::TargetFiltered { .. }, amount, .. } => Some(amount),
                _ => None,
            });
            if drawn > 0 && lost > drawn {
                return true;
            }
        }
        !self.slot_draws_for_its_price(slot) && self.slot_owner(slot, mode).is_some_and(|e| {
            // "Target player reveals their hand, then discards …": the reveal
            // declares the slot, the rest says what it is for.
            hostile(if neutral(e) && matches!(self, Effect::Seq(_)) { self } else { e })
        })
    }

    /// Is target slot `slot` (in `mode`) removal-shaped against the permanent
    /// it names — destroy, exile or bounce it, damage it, fight it, make its
    /// controller sacrifice it, steal it, shrink it? The permanent-slot mirror
    /// of [`player_slot_is_hostile`](Self::player_slot_is_hostile): only
    /// shapes whose polarity is not in doubt are listed, so a neutral body
    /// (double its counters, tap or untap it) answers false.
    pub fn permanent_slot_is_hostile(&self, slot: u8, mode: Option<usize>) -> bool {
        fn hostile(e: &Effect) -> bool {
            match e {
                // Exile and tap (Solitude, Splash Lasher) are as hostile as a
                // destroy: an optional "up to one" slot of either spares your own.
                Effect::Destroy { .. }
                | Effect::Exile { .. }
                | Effect::Tap { .. }
                | Effect::ExileUntilSourceLeaves { .. }
                | Effect::ExileUntilAnchorLeaves { .. }
                | Effect::ExileLinked { .. }
                | Effect::ExileWithSource { .. }
                | Effect::DealDamage { .. }
                | Effect::EachDealsDamage { .. }
                | Effect::EachDealsDamageEqualToPower { .. }
                | Effect::Fight { .. }
                | Effect::DealDamageToEachOther { .. }
                | Effect::TapMatchingDealPowerAndTakeDivided { .. }
                | Effect::SacrificePermanent { .. }
                | Effect::GainControl { .. }
                | Effect::GainControlWhileSourceRemains { .. }
                | Effect::GainControlWhileYouControlSource { .. }
                | Effect::GainControlWhileSourceTapped { .. } | Effect::GainControlWhileSourceTappedAndMatches { .. }
                | Effect::GainControlWhileYouControlSourceTapped { .. }
                | Effect::GainControlWhileMatches { .. }
                | Effect::GainControlWhileMonarch { .. }
                // A stack slot (Subtlety) — the spell's caster loses it.
                | Effect::CounterSpell { .. }
                | Effect::MoveSpellToZone { .. }
                // Its controller pays the morph cost again (Weaver of Lies).
                | Effect::TurnFaceDown { .. }
                | Effect::TurnFaceDownAs { .. } => true,
                Effect::Move { to, .. } => {
                    !matches!(to, ZoneDest::Battlefield { .. } | ZoneDest::BattlefieldAttached { .. })
                }
                Effect::PumpPT { power, toughness, .. } => {
                    !(Effect::value_is_non_negative(power) && Effect::value_is_non_negative(toughness))
                }
                Effect::AddCounter { kind, .. } => matches!(kind, CounterType::MinusOneMinusOne | CounterType::Stun),
                // "Can't attack or block" (Boros Battleshaper), "has base power and toughness 1/1" (Storvald).
                Effect::GrantKeyword { keyword, .. } => !Effect::keyword_is_friendly(keyword),
                Effect::SetBasePT { power: Value::Const(p), toughness: Value::Const(t), .. } => *p <= 1 && *t <= 1,
                Effect::PlayersMayAccept { on_accept, otherwise, .. } => hostile(on_accept) || hostile(otherwise),
                Effect::ApplyToTargets { effect, .. } => hostile(effect),
                Effect::Seq(v) => v.iter().any(hostile),
                Effect::If { then, else_, .. } => hostile(then) || hostile(else_),
                _ => false,
            }
        }
        self.slot_owner(slot, mode).is_some_and(hostile)
    }

    /// True when slot `slot`'s card, if it is a graveyard card, is exiled —
    /// graveyard hate (Raven Eagle). Returning one to hand or to the
    /// battlefield is the friendly reading, so only an exile counts.
    pub fn graveyard_slot_is_hostile(&self, slot: u8, mode: Option<usize>) -> bool {
        fn exiles(e: &Effect) -> bool {
            match e {
                Effect::Exile { .. } => true,
                Effect::Move { to, .. } => matches!(to, ZoneDest::Exile),
                Effect::ApplyToTargets { effect, .. } => exiles(effect),
                Effect::Seq(v) => v.iter().any(exiles),
                _ => false,
            }
        }
        self.slot_owner(slot, mode).is_some_and(exiles)
    }

    /// Heuristic: does this effect's primary target want to be a friendly
    /// permanent? Drives `auto_target_for_effect` so the bot doesn't put Vines
    /// of Vastwood on the opponent's bear or Reckless Charge on its own. True
    /// for unconditional self-buffs (positive `PumpPT`, `GrantKeyword`, +1/+1
    /// `AddCounter`); false for hostile (Destroy, Exile, DealDamage, …) and
    /// ambiguous effects.
    pub fn prefers_friendly_target(&self) -> bool {
        match self {
            e @ (Effect::Seq(_) | Effect::TargetPlayerThen { .. }) if e.slot_draws_for_its_price(0) => true,
            Effect::PumpPT {
                power, toughness, ..
            } => {
                // Pump is friendly when the bonus is non-negative; debuffs
                // (Tragic Slip, Last Gasp) want opponent targets.
                Self::value_is_non_negative(power) && Self::value_is_non_negative(toughness)
            }
            Effect::Perpetually { change, .. } => change.is_a_gift(),
            // A duplicate leaves its original alone (Sinister Reflections).
            Effect::Conjure(_) => true,
            // SetBasePT to 0/N (Square Up) is hostile when the base
            // power drops below the printed body — used as a removal-
            // adjacent effect to neutralize attackers. The bot prefers
            // an opp creature unless the toughness bump is the bigger
            // tell.
            // A base of 4/4 and up is a gift (Octavia, Genemorph Imago).
            Effect::SetBasePT { power: Value::Const(p), toughness: Value::Const(t), .. }
            | Effect::SetBasePtLive { power: Value::Const(p), toughness: Value::Const(t), .. } => *p >= 4 && *t >= 4,
            // Three more of the creature you name (Pack Hunt).
            Effect::SearchUpToN { filter: SelectionRequirement::SameNameAsTarget, to: ZoneDest::Hand(PlayerRef::You), .. } => true,
            Effect::SetBasePT { .. } | Effect::SetBasePtLive { .. } => false,
            // Animating your own land into a creature is a friendly self-buff.
            Effect::BecomeCreature { .. } | Effect::BecomeCreatureLosingTypes { .. } => true,
            Effect::AnimateAsCreature { .. } => true,
            // "Base power becomes equal to …" is a self-pump (Belligerent Yearling).
            // "Has base power 0" isn't (Island of Wak-Wak).
            Effect::SetBasePower { power: Value::Const(p), .. } | Effect::SetBaseToughness { toughness: Value::Const(p), .. } => *p > 1,
            Effect::SetBasePower { .. } | Effect::SetBaseToughness { .. } => true,
            Effect::DoublePower { .. } | Effect::SearchSameNameAs { .. } => true,
            Effect::AddKeywordCounter { keyword, .. } => Self::keyword_is_friendly(keyword),
            // A card from any graveyard back to its owner's hand: yours first
            // (Revive the Fallen, Pulse of Murasa).
            Effect::Move { what: Selector::TargetFiltered { filter, .. }, to: ZoneDest::Hand(PlayerRef::OwnerOf(_) | PlayerRef::OwnerOfMoved) }
                if filter.mentions_offboard_zone() && !matches!(filter, SelectionRequirement::Or(..)) => true,
            // Doubling a life total is a gift — point Beacon of Immortality at
            // the caster, not the opponent.
            Effect::DoubleLife { .. } => true,
            // Rad counters are only ever a burden (Survivor's Med Kit).
            Effect::RemoveAllRadCounters { .. } => true,
            // A granted activated ability is its host controller's to use:
            // Emrakul, the Exigent Doom's "target land gains '{T}: Add
            // {C}{C}'" went to an opponent's land. A card that means the
            // opponent's permanent says so in its filter.
            Effect::GainActivatedAbility { .. } => true,
            // So is a granted trigger (Acidic Dagger, Trash the Town, Sygg's
            // "whenever this creature deals combat damage to a player, draw a
            // card"), unless what it does is a burden.
            Effect::GrantTriggeredAbility { trigger, .. } => {
                let has = |f: fn(&Effect) -> bool| trigger.effect.any_nested(&f);
                has(|e| matches!(e, Effect::Draw { who: Selector::You, .. }))
                    || !has(|e| {
                        matches!(e, Effect::SacrificeSource | Effect::LoseLife { who: Selector::You, .. } | Effect::Discard { who: Selector::You, .. })
                    })
            }
            // As it was when it was a granted trigger (Arcbond).
            Effect::WheneverDealtDamageThisTurn { .. } => true,
            // "Target player becomes the monarch" is a gift (Éomer, Denethor).
            Effect::BecomeMonarch { who: PlayerRef::Target(_) } => true,
            Effect::GainProtectionFromPlayer { .. } | Effect::CantBeBlockedByPlayer { .. } => true,
            // Shielding from your opponents is a gift (Vines of Vastwood).
            Effect::UntargetableByYourOpponentsThisTurn { .. } => true,
            // Copying "target token you control" is friendly (Esika's Chariot).
            Effect::CreateTokenCopyOf { .. } | Effect::CreateTokenCopiesHasteSac { .. } => true,
            Effect::GrantKeyword { keyword, .. }
            | Effect::GrantKeywordThroughControllersNextCombat { keyword, .. } => Self::keyword_is_friendly(keyword),
            Effect::GrantKeywords { keywords, .. } => {
                keywords.iter().any(Self::keyword_is_friendly)
            }
            // A shield counter is a creature's to keep, a charge counter an
            // artifact's to spend (Boon of Safety, Coretapper).
            Effect::AddCounter { kind, .. } => matches!(
                kind,
                CounterType::PlusOnePlusOne
                    | CounterType::PlusOnePlusZero
                    | CounterType::PlusZeroPlusOne
                    | CounterType::PlusTwoPlusZero
                    | CounterType::PlusZeroPlusTwo
                    | CounterType::PlusTwoPlusTwo
                    | CounterType::PlusOnePlusTwo
                    | CounterType::Shield
                    | CounterType::Charge
                    | CounterType::Loyalty
            ),
            // "Your choice of" is judged by the first option that has the target (Orcish Medicine,
            // Éowyn, Lady of Rohan armed an opponent's creature).
            Effect::PlayerChoosesOne { who: PlayerRef::You, options } => {
                options.iter().map(|o| &o.effect).find(|e| e.requires_target()).is_some_and(|e| e.prefers_friendly_target())
            }
            // As whoever: what is done to the target is the same (Wishmonger).
            Effect::AsPlayer { body, .. } => body.prefers_friendly_target(),
            Effect::LicidAttach { gift, .. } => *gift,
            // An Aura or a Role that adds something is yours to wear (Questing Cosplayer).
            Effect::CreateTokenAttachedTo { definition, .. } => definition.equipped_bonus.as_ref().is_some_and(|b| b.is_a_gift()),
            // Saving a creature is for your own (Death Ward, Samite Pilgrim,
            // Indestructible Aura): each went to an opponent's.
            Effect::Regenerate { .. }
            | Effect::PreventNextDamage { .. }
            | Effect::PreventNextDamageWithCounters { .. }
            | Effect::PreventAllDamageThisTurn { .. }
            | Effect::PreventAllDamageThisTurnWithCounters { .. }
            | Effect::PreventAllDamageFromChosenColorThisTurn { .. }
            | Effect::PreventTargetingDamageThisTurn { .. }
            | Effect::RedirectNextDamageTo { to: Selector::This | Selector::You, .. }
            | Effect::RedirectNextDamage { to: Selector::This | Selector::You, .. }
            | Effect::GrantProtectionFromChosenColor { .. }
            | Effect::GrantProtectionFromChosenColorOrColorless { .. } => true,
            // So is a fog that spares one creature, and doubling its damage.
            Effect::PreventCombatDamageExceptByTarget { .. } | Effect::DoubleDamageFromSourceThisTurn { .. } => true,
            Effect::ClashWithOpponent { on_win: body, .. }
            | Effect::ChooseOpponentWithMostLifeThen { then: body } => body.prefers_friendly_target(),
            // "When target creature dies this turn, return it" (Undying Malice,
            // Feign Death, Graceful Reprieve).
            Effect::WhenTargetDiesThisTurn { body, .. } => {
                body.any_nested(&|e| matches!(e, Effect::Move { to: ZoneDest::Battlefield { .. } | ZoneDest::Hand(_), .. }))
            }
            // "Support N" only ever wants the caster's own creatures, and
            // a distributed +1/+1 spread (Jugan) likewise. Without these
            // the slot walk ranks the caster's own side last and an
            // optional support slot is declined outright.
            Effect::SupportCounters { .. } => true,
            // Conniving draws its controller cards and grows the creature.
            Effect::Connive { .. } => true,
            Effect::DistributeCounters { counter, .. } => {
                matches!(counter, CounterType::PlusOnePlusOne)
            }
            // Only the sub-effects that actually surface a target slot get a
            // say: a non-targeting friendly prelude (Ordeal of Purphoros's
            // "+1/+1 counter on it") must not aim the hostile payload ("3
            // damage to any target") at its own controller. With no targeting
            // child, fall back to the whole batch's flavor.
            Effect::Seq(v) => Self::friendliness_of_targeting_children(v),
            Effect::SlotGroups(v) => Self::slot_group_owner(v, 0).is_some_and(|(m, _)| m.prefers_friendly_target()),
            Effect::If { then, else_, .. } => Self::friendliness_of_targeting_children(
                std::slice::from_ref(then.as_ref())
                    .iter()
                    .chain(std::slice::from_ref(else_.as_ref()))
                    .cloned()
                    .collect::<Vec<_>>()
                    .as_slice(),
            ),
            Effect::DelayUntilWithCapture { capture, body, .. } => {
                sel_has_target(capture) && body.prefers_friendly_target()
            }
            Effect::DelayUntil { body, .. } | Effect::Repeat { body, .. } => {
                body.prefers_friendly_target()
            }
            Effect::ForEach { body, .. }
            | Effect::MayDo { body, .. } | Effect::MayDoBy { body, .. }
            | Effect::CapTargetsAtX { body }
            | Effect::TargetsExactlyX { body }
            | Effect::RepeatWhileMay { body, .. }
            | Effect::OneSearch { body, .. }
            | Effect::CapTargetsAt { body, .. }
            | Effect::DamageThisWayExiles { body }
            | Effect::ForEachOpponentTarget { body }
            | Effect::ForEachPlayerTarget { body }
            | Effect::BindTargetSlot { body, .. }
            | Effect::BindTargetObjects { body, .. }
            | Effect::BindScratch { body, .. }
            | Effect::PickLetterThen { then: body, .. }
            | Effect::OptionalTargets { body, .. }
            | Effect::MayPayX { body, .. } | Effect::MayPayXTimes { body, .. } | Effect::MayPayXPlus { body, .. } | Effect::MayPayXOfColor { body, .. } | Effect::MayPayXUpTo { body, .. } => body.prefers_friendly_target(),
            // "Each of up to N targets" rebinds every slot to the body's
            // `Target(0)`, so the body's flavor is every slot's. Without this
            // arm the wrapper read hostile and an optional slot of a friendly
            // body (Silkguard's counters) was never spent on the caster's side.
            Effect::ApplyToTargets { effect, .. } => effect.prefers_friendly_target(),
            // Gathering your own Auras and Equipment onto a target is a
            // self-buff (Ardenn, Intrepid Archaeologist).
            Effect::AttachAnyNumberTo { .. } | Effect::AttachDistinctToEach { .. } => true,
            // "TARGET player draws a card" is a gift — aim slot 0 at the
            // caster (Shadrix Silverquill's draw mode is the mode you take
            // yourself in the canonical two-pick line). A non-targeted
            // Draw (who: You / EachPlayer) declares no preference, so
            // hostile siblings (Keranos's reveal-bolt branch) keep their
            // opponent-facing default.
            // So is "target player gains N life": it went to an opponent.
            Effect::Draw { who, .. } | Effect::GainLife { who, .. } => matches!(
                who,
                Selector::Player(crate::effect::PlayerRef::Target(_))
                    | Selector::Target(_)
                    | Selector::TargetFiltered { .. }
            ),
            // CR 702.124c — "target player may put [name] into their hand from
            // their library" is a gift, so aim it at the caster; otherwise a
            // Partner-with fetch handed the partner to an opponent. `MayDoBy`
            // already recurses into its body above, so this arm is the whole
            // fix.
            Effect::SearchUpToN { who: crate::effect::PlayerRef::Target(_), to, .. } => matches!(
                to,
                crate::effect::ZoneDest::Hand(crate::effect::PlayerRef::Target(_))
            ),
            // Modal: friendly when the first slot-owning mode (default
            // picks order — slot 0's owner) is friendly.
            Effect::ChooseN { picks, modes, .. } => picks
                .iter()
                .filter_map(|&i| modes.get(i as usize))
                .find(|m| m.requires_target())
                .is_some_and(|m| m.prefers_friendly_target()),
            Effect::Process { then, .. } => then.prefers_friendly_target(),
            // Reanimate-style spells move target → caster's hand or battlefield.
            // Without this, `auto_target_for_effect` picks an opp's battlefield
            // creature first, and Disentomb / Raise Dead happily steal it.
            Effect::Move { to, .. } => matches!(
                to,
                ZoneDest::Hand(PlayerRef::You)
                    | ZoneDest::Battlefield {
                        controller: PlayerRef::You,
                        ..
                    }
                    | ZoneDest::BattlefieldAttached { .. }
            ),
            // Untapping a land or creature is mana or a blocker back (Garruk
            // Wildspeaker, Tezzeret the Seeker).
            Effect::Untap { .. } => true,
            // "Target player creates a token" is a gift (Gravedig).
            Effect::TargetPlayerThen { then, .. } => {
                matches!(**then, Effect::CreateToken { who: PlayerRef::Target(0), .. })
            }
            Effect::CreateToken { who: PlayerRef::Target(_), .. } => true,
            Effect::RollDie { results, .. } => results.iter().find(|(_, _, e)| e.requires_target()).is_some_and(|(_, _, e)| e.prefers_friendly_target()),
            e => e.paid_body().is_some_and(|b| b.prefers_friendly_target()),
        }
    }

    /// This effect's primary target is meant to be a card in some graveyard:
    /// reanimation (Disentomb: `Move target → Hand(You)` / `Battlefield(You)`)
    /// or graveyard hate (Ghost Vacuum: `Move target → Exile`). The auto-target
    /// heuristic then walks graveyards before the battlefield, so an
    /// `Any`-filtered Move-to-Exile picks a graveyard card. Safe to merge both
    /// cases because battlefield exile is `Effect::Exile`, not `Move`.
    pub fn prefers_graveyard_target(&self) -> bool {
        match self {
            Effect::Move { to, .. } => matches!(
                to,
                ZoneDest::Hand(PlayerRef::You)
                    | ZoneDest::Battlefield {
                        controller: PlayerRef::You,
                        ..
                    }
                    | ZoneDest::BattlefieldAttached { .. }
                    // Both exile destinations: `ExileWithSourceStamp` is
                    // `Exile` plus an `exiled_with` link (Ghost Vacuum, so its
                    // second ability can find what the first ate), and a
                    // classifier that knows only one of them sends the picker
                    // to the battlefield instead of the graveyard.
                    | ZoneDest::Exile
                    | ZoneDest::ExileWithSourceStamp
            ),
            Effect::Seq(v) => v.iter().any(|e| e.prefers_graveyard_target()),
            Effect::SlotGroups(v) => {
                Self::slot_group_owner(v, 0).is_some_and(|(m, _)| m.prefers_graveyard_target())
            }
            Effect::If { then, else_, .. } => {
                then.prefers_graveyard_target() || else_.prefers_graveyard_target()
            }
            // "Exile target card from a graveyard until this leaves"
            // (Gravegouger) — the pick only ever lives in a graveyard.
            Effect::ExileUntilSourceLeaves { return_to, .. } => {
                matches!(return_to, crate::card::ExileReturnZone::Graveyard)
            }
            Effect::ApplyToTargets { effect, .. } => effect.prefers_graveyard_target(),
            // "Return up to X target cards from your graveyard" (Reap, Rise
            // from the Wreck): the wrapper only makes the slots optional, so
            // the body's answer is its answer. Without this arm the walk
            // aimed both cards at the battlefield and bounced a permanent —
            // see `core_rules::target_walkers::
            // every_reachable_reanimation_is_visible_to_the_offboard_gate`.
            Effect::OptionalTargets { body, .. } => body.prefers_graveyard_target(),
            Effect::WithX { body, .. } => body.prefers_graveyard_target(),
            Effect::DelayUntilWithCapture { capture, body, .. } => {
                sel_has_target(capture) && body.prefers_graveyard_target()
            }
            Effect::DelayUntil { body, .. }
            | Effect::Repeat { body, .. }
            | Effect::ForEach { body, .. }
            | Effect::MayDo { body, .. } | Effect::MayDoBy { body, .. }
            | Effect::CapTargetsAtX { body }
            | Effect::TargetsExactlyX { body }
            | Effect::RepeatWhileMay { body, .. }
            | Effect::OneSearch { body, .. }
            | Effect::CapTargetsAt { body, .. }
            | Effect::DamageThisWayExiles { body }
            | Effect::ForEachOpponentTarget { body }
            | Effect::ForEachPlayerTarget { body }
            | Effect::BindTargetSlot { body, .. }
            | Effect::BindTargetObjects { body, .. }
            | Effect::BindScratch { body, .. }
            | Effect::PickLetterThen { then: body, .. }
            | Effect::MayPayX { body, .. } | Effect::MayPayXTimes { body, .. } | Effect::MayPayXPlus { body, .. } | Effect::MayPayXOfColor { body, .. } | Effect::MayPayXUpTo { body, .. }
            | Effect::MayPay { body, .. } | Effect::MayPayValue { body, .. }
            | Effect::MayPayBy { body, .. } | Effect::PayAnyTime { unpaid: body, .. }
            | Effect::MaySacrifice { then: body, .. }
            | Effect::MaySacrificeSource { then: body, .. }
            | Effect::MayTap { then: body, .. }
            | Effect::MayDiscard { then: body, .. }
            | Effect::MayDiscardMatching { then: body, .. }
            | Effect::MayPayLife { body, .. } => body.prefers_graveyard_target(),
            Effect::Process { then, .. } => then.prefers_graveyard_target(),
            // Recasting a target card *from the graveyard* (Efreet Flamepainter,
            // The Dawning Archaic) wants the graveyard walked for the target.
            Effect::CastWithoutPayingImmediate { source_zone, .. }
            | Effect::CastImmediateForLife { source_zone, .. }
            | Effect::CastImmediateAnyManaType { source_zone, .. } => {
                matches!(source_zone, crate::card::Zone::Graveyard)
            }
            // Granting flashback to a card always targets one in a graveyard
            // (Snapcaster Mage, Slickshot Lockpicker).
            Effect::GrantFlashbackThisTurn { .. }
            | Effect::GrantJumpStartThisTurn { .. }
            | Effect::GrantFlashbackWithCostThisTurn { .. }
            | Effect::GrantEscapeThisTurn { .. }
            | Effect::GrantEscapeWithCostThisTurn { .. }
            | Effect::GrantEmbalmThisTurn { .. }
            | Effect::GrantEncoreThisTurn { .. }
            | Effect::GrantHarmonizeThisTurn { .. } => true,
            // "Return target Aura card from your graveyard" — the pick only
            // ever lives in a graveyard (Hakim, Iridescent Drake).
            Effect::AttachAuraFromGraveyardTo { .. } => true,
            // CR 603.7 — a reflexive body's targets are picked fresh when it
            // resolves, with its own slot numbering, so the enclosing effect's
            // slot is not about them (`core_rules::target_walkers` calls this
            // set `RESOLUTION_TIME_TARGETING`). Named explicitly because the
            // fallthrough below now recurses.
            Effect::Reflexive { .. } | Effect::ReflexiveTrigger { .. } => false,
            // Every other wrapper defers to the shared recursion instead of
            // answering `false` for its whole subtree. That silent `false` is
            // the drift ENGINE_BACKLOG's "the gate's own wrappers" is about,
            // and it has shipped as card bugs three times; `for_each_inner` is
            // held to every wrapper by a test, so a new wrapper is covered here
            // the moment it is covered there.
            other => {
                let mut found = false;
                other.for_each_inner(&mut |e| found |= e.prefers_graveyard_target());
                found
            }
        }
    }

    /// CR 109.2 — whether a target slot filtered by `req` reaches cards off the
    /// battlefield: its filter names the zone, or the effect moves its target
    /// and the slot names no kind of permanent, or the effect only ever takes a
    /// graveyard card. The one scope the auto-picker, the enumerator and the
    /// cast-time check share.
    pub fn offboard_target_scope(&self, req: &SelectionRequirement) -> bool {
        req.mentions_offboard_zone()
            || (self.may_target_offboard_card() && (!req.is_board_only() || self.takes_only_graveyard_cards()))
    }

    /// Whether the slot filtered by `req` is looked for in graveyards first:
    /// [`prefers_graveyard_target`](Self::prefers_graveyard_target), where the
    /// slot reaches one at all.
    pub fn graveyard_first(&self, req: &SelectionRequirement) -> bool {
        self.prefers_graveyard_target() && self.offboard_target_scope(req)
    }

    /// The target is a graveyard card by the effect's own nature, whatever its
    /// filter leaves unsaid ("target creature card in your graveyard gains
    /// embalm", an Aura fetched back, a target put into your hand or onto the
    /// battlefield under your control). A blink's second half names what its
    /// first exiled (a bare `Target(0)`), and says nothing; a slot that names
    /// its own zone speaks for itself alone (Cruel Revival).
    fn takes_only_graveyard_cards(&self) -> bool {
        match self {
            Effect::Move { what: Selector::TargetFiltered { filter, .. }, to } => {
                !filter.mentions_offboard_zone()
                    && matches!(
                        to,
                        ZoneDest::Hand(PlayerRef::You)
                            | ZoneDest::Battlefield { controller: PlayerRef::You, .. }
                            | ZoneDest::BattlefieldAttached { .. }
                    )
            }
            Effect::GrantFlashbackThisTurn { .. }
            | Effect::GrantJumpStartThisTurn { .. }
            | Effect::GrantFlashbackWithCostThisTurn { .. }
            | Effect::GrantEscapeThisTurn { .. }
            | Effect::GrantEscapeWithCostThisTurn { .. }
            | Effect::GrantEmbalmThisTurn { .. }
            | Effect::GrantEncoreThisTurn { .. }
            | Effect::GrantHarmonizeThisTurn { .. }
            | Effect::AttachAuraFromGraveyardTo { .. } => true,
            Effect::ExileUntilSourceLeaves { return_to, .. } => {
                matches!(return_to, crate::card::ExileReturnZone::Graveyard)
            }
            Effect::CastWithoutPayingImmediate { source_zone, .. }
            | Effect::CastImmediateForLife { source_zone, .. }
            | Effect::CastImmediateAnyManaType { source_zone, .. } => {
                matches!(source_zone, crate::card::Zone::Graveyard)
            }
            Effect::Reflexive { .. } | Effect::ReflexiveTrigger { .. } => false,
            other => {
                let mut found = false;
                other.for_each_inner(&mut |e| found |= e.takes_only_graveyard_cards());
                found
            }
        }
    }

    /// May this effect's target be a card in a graveyard or exile rather than a
    /// permanent? Gates the auto-picker's last-resort off-board walk.
    /// Deliberately not [`prefers_graveyard_target`], which decides walk order
    /// and must stay narrow (Condemn must not prefer a graveyard). This is the
    /// superset — every zone-change destination — because the filter language
    /// has no implicit zone, so the `Move` destination is all that tells
    /// Mortuary Mire's "target creature card from your graveyard" from Condemn.
    /// A non-zone-change effect (destroy, damage, pump, …) only applies to
    /// permanents, and aiming it at an exiled card fizzles silently
    /// (ENGINE_BACKLOG, "the target enumerator is zone-blind").
    ///
    /// [`prefers_graveyard_target`]: Self::prefers_graveyard_target
    pub fn may_target_offboard_card(&self) -> bool {
        if self.prefers_graveyard_target() {
            return true;
        }
        match self {
            Effect::Move { .. } => true,
            Effect::Seq(v) | Effect::SlotGroups(v) => v.iter().any(|e| e.may_target_offboard_card()),
            // The modal bodies, the same `any` shape `requires_target`,
            // `primary_target_filter` and `accepts_player_target` use.
            Effect::ChooseMode(modes)
            | Effect::ChooseN { modes, .. }
            | Effect::ChooseModesCast { modes, .. }
            | Effect::ChooseModesByPoints { modes, .. } => {
                modes.iter().any(|e| e.may_target_offboard_card())
            }
            Effect::If { then, else_, .. } => {
                then.may_target_offboard_card() || else_.may_target_offboard_card()
            }
            Effect::ApplyToTargets { effect, .. } => effect.may_target_offboard_card(),
            Effect::DelayUntilWithCapture { capture, body, .. } => {
                sel_has_target(capture) && body.may_target_offboard_card()
            }
            Effect::DelayUntil { body, .. }
            | Effect::Repeat { body, .. }
            | Effect::ForEach { body, .. }
            | Effect::MayDo { body, .. }
            | Effect::MayDoBy { body, .. }
            | Effect::CapTargetsAtX { body }
            | Effect::TargetsExactlyX { body }
            | Effect::RepeatWhileMay { body, .. }
            | Effect::OneSearch { body, .. }
            | Effect::CapTargetsAt { body, .. }
            | Effect::DamageThisWayExiles { body }
            | Effect::ForEachOpponentTarget { body }
            | Effect::ForEachPlayerTarget { body }
            | Effect::BindTargetSlot { body, .. }
            | Effect::BindTargetObjects { body, .. }
            | Effect::BindScratch { body, .. }
            | Effect::PickLetterThen { then: body, .. }
            | Effect::MayPayX { body, .. } | Effect::MayPayXTimes { body, .. } | Effect::MayPayXPlus { body, .. } | Effect::MayPayXOfColor { body, .. } | Effect::MayPayXUpTo { body, .. }
            | Effect::MayPay { body, .. } | Effect::MayPayValue { body, .. }
            | Effect::MayPayBy { body, .. } | Effect::PayAnyTime { unpaid: body, .. }
            | Effect::MaySacrifice { then: body, .. }
            | Effect::MaySacrificeSource { then: body, .. }
            | Effect::MayTap { then: body, .. }
            | Effect::MayDiscard { then: body, .. }
            | Effect::MayDiscardMatching { then: body, .. }
            | Effect::MayPayLife { body, .. } => body.may_target_offboard_card(),
            Effect::Process { then, .. } => then.may_target_offboard_card(),
            // CR 603.7 — a reflexive body's targets are picked fresh when it
            // resolves, with its own slot numbering, so the enclosing effect's
            // slot is not about them (`core_rules::target_walkers` calls this
            // set `RESOLUTION_TIME_TARGETING`). Named explicitly because the
            // fallthrough below now recurses.
            Effect::Reflexive { .. } | Effect::ReflexiveTrigger { .. } => false,
            // Every other wrapper defers to the shared recursion instead of
            // answering `false` for its whole subtree. That silent `false` is
            // the drift ENGINE_BACKLOG's "the gate's own wrappers" is about,
            // and it has shipped as card bugs three times; `for_each_inner` is
            // held to every wrapper by a test, so a new wrapper is covered here
            // the moment it is covered there.
            other => {
                let mut found = false;
                other.for_each_inner(&mut |e| found |= e.may_target_offboard_card());
                found
            }
        }
    }

    /// The slot-0 target phrase for label text — "target creature",
    /// "any target", or a plain "target" when the slot-0 filter has no clean
    /// noun (complex `Or`/`Not`/stat gates) or there is no slot-0 target.
    /// Lets `effect_short_text` surface a target's restriction so a modal like
    /// Abrade reads "destroy target artifact" rather than "destroy target".
    pub fn target_phrase(&self) -> String {
        match self.target_filter_for_slot(0) {
            Some(crate::card::SelectionRequirement::Any) => "any target".to_string(),
            Some(req) => match req.target_noun() {
                Some(noun) => match noun.strip_prefix("other ") {
                    Some(noun) => format!("another target {noun}"),
                    None => format!("target {noun}"),
                },
                None => "target".to_string(),
            },
            None => self.untargeted_phrase().unwrap_or_else(|| "target".to_string()),
        }
    }

    /// What an effect that targets nothing acts on: "each creature", "this", "each opponent".
    fn untargeted_phrase(&self) -> Option<String> {
        let what = match self {
            Effect::Destroy { what, .. }
            | Effect::DestroyNoRegen { what, .. }
            | Effect::Exile { what, .. }
            | Effect::Tap { what, .. }
            | Effect::Untap { what, .. }
            | Effect::Move { what, .. }
            | Effect::AddCounter { what, .. }
            | Effect::RemoveCounter { what, .. }
            | Effect::AddKeywordCounter { what, .. }
            | Effect::PumpPT { what, .. }
            | Effect::GrantKeyword { what, .. }
            | Effect::GrantKeywords { what, .. }
            | Effect::LoseAllAbilities { what, .. }
            | Effect::SetBasePT { what, .. }
            | Effect::Regenerate { what }
            | Effect::DealDamage { to: what, .. } => what,
            _ => return None,
        };
        Some(match what {
            Selector::EachPermanent(req) => format!("each {}", req.target_noun().unwrap_or_else(|| "matching permanent".into())),
            Selector::This => "this".into(),
            Selector::TriggerSource => "it".into(),
            Selector::You | Selector::Player(PlayerRef::You) => "you".into(),
            Selector::Player(PlayerRef::EachOpponent) => "each opponent".into(),
            Selector::Player(PlayerRef::EachPlayer) => "each player".into(),
            _ => return None,
        })
    }

    /// [`target_phrase`](Self::target_phrase) for the counter family, whose
    /// slot is always a spell even when its filter names no noun ("target"
    /// alone reads as a missing word in "counter target unless …").
    fn spell_target_phrase(&self) -> String {
        let phrase = self.target_phrase();
        if phrase == "target" { "target spell".to_string() } else { phrase }
    }

    /// Human-readable text for one slot, for a multi-target spell's per-slot
    /// prompt. [`effect_short_text`](Self::effect_short_text) describes the
    /// whole effect and reports a `Seq`'s first informative child, so both
    /// halves of Together as One read as the draw; this describes the child
    /// that declares `slot`. `None` when no child does or it has no useful
    /// phrasing; callers fall back to a generic prompt.
    pub fn target_slot_text(&self, slot: u8, mode: Option<usize>) -> Option<String> {
        // A child that declares the slot is a better answer than `self`, so
        // recurse first and only describe `self` as the leaf case.
        let children: &[Effect] = match self {
            Effect::Seq(v) => v,
            Effect::SlotGroups(v) => {
                return Self::slot_group_owner(v, slot).and_then(|(m, rel)| m.target_slot_text(rel, None));
            }
            Effect::ChooseMode(modes) => match mode.and_then(|m| modes.get(m)) {
                Some(m) => return m.target_slot_text(slot, mode),
                // No mode chosen yet: any mode declaring the slot will do.
                None => modes,
            },
            Effect::If { then, else_, .. } => {
                return then
                    .target_slot_text(slot, mode)
                    .or_else(|| else_.target_slot_text(slot, mode));
            }
            Effect::MayDo { body, .. }
            | Effect::MayDoBy { body, .. }
            | Effect::OptionalTargets { body, .. }
            | Effect::CollectEvidence { then: body, .. }
            | Effect::CollectEvidenceX { then: body } => return body.target_slot_text(slot, mode),
            Effect::TargetPlayerThen { then, .. } if slot > 0 => return then.target_slot_text(slot, mode),
            _ => &[],
        };
        for child in children {
            if let Some(text) = child.target_slot_text(slot, mode) {
                return Some(text);
            }
        }
        if children.is_empty()
            && self.target_filter_for_slot_in_mode(slot, mode).is_some()
        {
            let text = self.effect_short_text();
            if !text.is_empty() {
                return Some(text);
            }
        }
        None
    }

    /// [`effect_short_text`](Self::effect_short_text), or for a shape it has no words for the choice itself ("choose target
    /// creature"): what a person is asked is never a blank line.
    pub fn prompt_text(&self) -> String {
        let said = self.effect_short_text();
        if said.trim().is_empty() { format!("choose {}", self.target_phrase()) } else { said }
    }

    /// Short human-readable summary of this effect's target shape, used
    /// in trigger prompts ("<source name> — exile target card from a
    /// graveyard"). Covers the common cases (Move-to-zone, Destroy,
    /// Exile, AddCounter, DealDamage, PumpPT); returns an empty string
    /// for effect shapes that aren't worth phrasing. Walks into Seq /
    /// If / MayDo / ForEach to find the first informative inner effect.
    pub fn effect_short_text(&self) -> String {
        match self {
            Effect::Move { to, .. } => {
                // The slot is the player whose card it is (Cellar Door).
                let t = match self.target_phrase() {
                    t if matches!(t.as_str(), "target player" | "target opponent") => format!("a card of {t}'s"),
                    t => t,
                };
                match to {
                    ZoneDest::Exile => format!("exile {t}"),
                    ZoneDest::ExilePlotted => format!("exile {t}; it becomes plotted"),
                    ZoneDest::ExileWithSourceStamp => format!("exile {t}"),
                    ZoneDest::Hand(_) => format!("return {t} to its owner's hand"),
                    ZoneDest::Graveyard => format!("put {t} into its owner's graveyard"),
                    ZoneDest::Battlefield { .. } => format!("put {t} onto the battlefield"),
                    ZoneDest::BattlefieldAttached { .. } => format!("put {t} onto the battlefield attached"),
                    ZoneDest::Library { .. } => format!("put {t} into its owner's library"),
                    ZoneDest::Ante => format!("ante {t}"),
                    ZoneDest::Command => format!("put {t} into the command zone"),
                    ZoneDest::IfCard { .. } => format!("move {t}"),
                }
            }
            Effect::Destroy { .. } | Effect::DestroyAndRemember { .. } => {
                format!("destroy {}", self.target_phrase())
            }
            // The counter family had no arm at all, so every "counter target
            // spell" mode of a charm rendered blank — and the client's mode
            // picker showed the index ("Mode 1") instead of the text.
            Effect::CounterUnlessPaid { mana_cost, .. } => format!(
                "counter {} unless its controller pays {}",
                self.spell_target_phrase(),
                mana_cost.summary(),
            ),
            Effect::CounterUnless { .. } => {
                format!("counter {} unless its cost is paid", self.spell_target_phrase())
            }
            Effect::CounterAbility { .. } => {
                "counter target activated or triggered ability".to_string()
            }
            Effect::CounterSpellOrAbility { .. } => {
                format!("counter {} or ability", self.spell_target_phrase())
            }
            Effect::DestroyLandOfEachBasicType => {
                "choose a land of each basic land type, then destroy those lands".into()
            }
            Effect::ExilePlayerGraveyard { who, .. } => match who {
                crate::effect::PlayerRef::EachOpponent => "exile each opponent's graveyard".into(),
                crate::effect::PlayerRef::You => "exile your graveyard".into(),
                _ => "exile target player's graveyard".into(),
            },
            Effect::Spree { .. } => "spree (choose one or more additional costs)".into(),
            Effect::Tiered { .. } => "tiered (choose one additional cost)".into(),
            Effect::ChooseModesCast { min, max, .. } => {
                format!("choose {min}-{max} modes")
            }
            Effect::ChooseModesByPoints { budget, .. } => {
                format!("choose up to {budget} points of modes")
            }
            Effect::DestroyNoRegen { .. } => {
                format!("destroy {} (can't be regenerated)", self.target_phrase())
            }
            Effect::Exile { .. } => format!("exile {}", self.target_phrase()),
            Effect::ExileUntilSourceLeaves { .. } => {
                format!(
                    "exile {} until this leaves the battlefield",
                    self.target_phrase()
                )
            }
            Effect::ExileUntilAnchorLeaves { .. } => {
                format!("exile {} until another target leaves the battlefield", self.target_phrase())
            }
            Effect::ExileUntilOpponentMonarch { .. } => {
                format!(
                    "exile {} until an opponent becomes the monarch",
                    self.target_phrase()
                )
            }
            Effect::DealDamage { amount, .. } => {
                let t = self.target_phrase();
                match amount {
                    Value::Const(n) => format!("deal {n} damage to {t}"),
                    _ => format!("deal damage to {t}"),
                }
            }
            Effect::DealDamageExcessToController { amount, .. } => {
                let t = self.target_phrase();
                match amount {
                    Value::Const(n) => {
                        format!("deal {n} damage to {t}; excess is dealt to its controller")
                    }
                    _ => format!("deal damage to {t}; excess is dealt to its controller"),
                }
            }
            Effect::PreventNextDamageDivided { total, .. }
            | Effect::DealDamageDivided { total, .. } => match total {
                Value::Const(n) => format!("deal {n} damage divided among targets"),
                _ => "deal damage divided among targets".into(),
            },
            Effect::DealDamageDividedEvenly { total, .. } => match total {
                Value::Const(n) => format!("deal {n} damage divided evenly among targets"),
                _ => "deal damage divided evenly among targets".into(),
            },
            Effect::DistributeCounters { total, counter, .. } => match total {
                Value::Const(n) => format!("distribute {} among targets", counter.counted(*n as u32)),
                _ => "distribute counters among targets".into(),
            },
            Effect::ApplyToTargets { effect, max_targets, min_targets, filter } => {
                let done = effect.effect_short_text();
                let what = filter.target_noun().map_or_else(|| "target".into(), |noun| format!("target {noun}"));
                let many = match (min_targets, max_targets) {
                    (1, 1) => String::new(),
                    (lo, hi) if lo == hi => format!(" ({hi} targets)"),
                    (0, 1) => " (up to one)".into(),
                    (_, hi) if *hi >= 20 => " (any number)".into(),
                    (_, hi) => format!(" (up to {hi})"),
                };
                if done.is_empty() { format!("choose {what}{many}") } else { format!("{done}{many}") }
            }
            Effect::AddCounter { kind, amount, .. } => {
                let t = self.target_phrase();
                match amount {
                    Value::Const(n) => format!("put {} on {t}", kind.counted((*n).max(0) as u32)),
                    _ => format!("put {} counters on {t}", kind.label().to_lowercase()),
                }
            }
            Effect::PumpPT { power, toughness, duration, .. } => {
                let (t, end) = (self.target_phrase(), duration.words());
                match (power, toughness) {
                    (Value::Const(p), Value::Const(tn)) => {
                        format!("{t} gets {p:+}/{tn:+}{end}")
                    }
                    _ => format!("pump {t}{end}"),
                }
            }
            Effect::Tap { .. }
            | Effect::TapAndUntapLock { .. }
            | Effect::TapAndLockWhileSourcePresent { .. }
            | Effect::TapBlockedByAndSkipUntap { .. } => format!("tap {}", self.target_phrase()),
            Effect::PhaseOut { .. } => format!("phase out {}", self.target_phrase()),
            Effect::PhaseOutUntilYourNextTurnEnds { .. } => format!("phase out {} until the end of your next turn", self.target_phrase()),
            Effect::UntargetableByYourOpponentsThisTurn { .. } => format!("{} can't be the target of spells or abilities your opponents control this turn", self.target_phrase()),
            Effect::RemoveFromCombat { .. } => {
                format!("remove {} from combat", self.target_phrase())
            }
            Effect::Untap { .. } => format!("untap {}", self.target_phrase()),
            Effect::CounterSpell { .. }
            | Effect::CounterSpellDrawIfUnderpaid { .. }
            | Effect::CounterSpellToZone { .. }
            | Effect::CounterSpellExileNameLock { .. } => "counter target spell".into(),
            Effect::MoveSpellToZone { .. } => "move target spell".into(),
            Effect::Fight { .. } => "fight".into(),
            Effect::DealDamageEqualToPower { .. } => "deal damage equal to power".into(),
            Effect::DealDamageFrom { .. } | Effect::EachDealsDamage { .. } | Effect::DealDamageToEachOther { .. } => {
                "deal damage".into()
            }
            Effect::DealDamageEqualToPowerToEach { .. }
            | Effect::EachDealsDamageEqualToPower { .. } => {
                "deal damage equal to power to each".into()
            }
            Effect::ExchangeControl { .. }
            | Effect::ExchangeControlChoosing { .. }
            | Effect::ExchangeGreatest { .. }
            | Effect::ExchangeCreaturesBetween { .. } => {
                "exchange control".into()
            }
            Effect::CreateToken {
                count, definition, ..
            } => {
                let n = match count {
                    Value::Const(n) => *n,
                    _ => 1,
                };
                let count_word = if n <= 1 {
                    "a".to_string()
                } else {
                    n.to_string()
                };
                let pt = if definition
                    .card_types
                    .contains(&crate::card::CardType::Creature)
                {
                    format!(" {}/{}", definition.power, definition.toughness)
                } else {
                    String::new()
                };
                let kw = if definition.keywords.is_empty() {
                    String::new()
                } else {
                    let words: Vec<String> = definition
                        .keywords
                        .iter()
                        .map(crate::card::Keyword::words)
                        .collect();
                    format!(" with {}", words.join(", "))
                };
                let pluralised = if n > 1 && !definition.name.ends_with('s') {
                    format!("{} tokens", definition.name)
                } else {
                    definition.name.clone()
                };
                format!("create {count_word}{pt} {pluralised}{kw}")
            }
            Effect::GrantKeyword { keyword, duration, .. } => {
                gains(&self.target_phrase(), std::slice::from_ref(keyword), duration.words())
            }
            Effect::GrantKeywordThroughControllersNextCombat { keyword, .. } => {
                format!("grant {}", keyword.words())
            }
            Effect::GrantKeywords { keywords, duration, .. } => gains(&self.target_phrase(), keywords, duration.words()),
            Effect::Draw { amount, .. } => match amount {
                Value::Const(n) => {
                    if *n == 1 {
                        "draw a card".into()
                    } else {
                        format!("draw {n} cards")
                    }
                }
                _ => "draw cards".into(),
            },
            Effect::GainLife { amount, .. } => match amount {
                Value::Const(n) => format!("gain {n} life"),
                _ => "gain life".into(),
            },
            Effect::LoseLife { amount, .. } => match amount {
                Value::Const(n) => format!("lose {n} life"),
                _ => "lose life".into(),
            },
            Effect::DrainLifeLost { amount, .. } => match amount {
                Value::Const(n) => format!("each opponent loses {n} life, you gain the life lost"),
                _ => "drain life".into(),
            },
            Effect::Drain { amount, .. } => match amount {
                Value::Const(n) => format!("each opponent loses {n} life, you gain {n} life"),
                _ => "drain life".into(),
            },
            Effect::DoubleLife { .. } => "double target player's life total".into(),
            Effect::ShuffleSelfIntoLibrary => "shuffle this card into its owner's library".into(),
            Effect::ShuffleSelfRevealUntilSameNameToBattlefield => {
                "shuffle this into its owner's library, then reveal until a card with its name and put it onto the battlefield".into()
            }
            Effect::Scry { amount, .. } => match amount {
                Value::Const(n) => format!("scry {n}"),
                _ => "scry".into(),
            },
            Effect::Surveil { amount, .. } => match amount {
                Value::Const(n) => format!("surveil {n}"),
                _ => "surveil".into(),
            },
            Effect::Mill { amount, .. } => match amount {
                Value::Const(n) => format!("mill {n}"),
                _ => "mill".into(),
            },
            Effect::MillUntilLands { .. } => "mill until lands".into(),
            Effect::MillUntilMatching { .. } => "mill until a match".into(),
            Effect::MillTwoRepeatSharing { .. } => "mill two, maybe repeat".into(),
            Effect::ExileTopOfLibrary { amount, .. } => match amount {
                Value::Const(n) => format!("exile top {n} of library"),
                _ => "exile top of library".into(),
            },
            Effect::ExileTopMintPerChosenColor { .. } => {
                "exile top of library; a token per chosen-color card".into()
            }
            Effect::DestroyTargets { .. } => "destroy the chosen targets".into(),
            Effect::Champion { .. } => "champion a permanent".into(),
            Effect::SoulbondPair => "pair two creatures".into(),
            Effect::ExileUpToNFromGraveyards { .. } => "exile cards from graveyards".into(),
            Effect::SpellTaxUntilYourNextTurn { amount, .. } => {
                format!("opponents' spells cost {{{amount}}} more until your next turn")
            }
            Effect::Discard { amount, .. } => match amount {
                Value::Const(1) => "discard a card".into(),
                Value::Const(n) => format!("discard {n} cards"),
                _ => "discard".into(),
            },
            Effect::Sacrifice { .. } => "sacrifice".into(),
            Effect::SacrificeSource => "sacrifice this".into(),
            Effect::ExileSource => "exile this".into(),
            Effect::Explore { .. } | Effect::ExploreAfterScry { .. } => "explore".into(),
            Effect::Investigate { .. } => "investigate".into(),
            Effect::Goad { .. } | Effect::GoadForTheGame { .. } | Effect::GoadWhile { .. } => {
                "goad target creature".into()
            }
            Effect::Ungoad { .. } => "end goad".into(),
            Effect::Suspect { .. } => "suspect target creature".into(),
            Effect::ReplaceCreatureTypeText { .. } => {
                "change all instances of one creature type to another".into()
            }
            Effect::Discover { .. } => "discover".into(),
            Effect::ExileTopUntilNonlandMayPlay { free, .. } => {
                if *free {
                    "exile from the top of your library until a nonland card; you may cast it"
                        .into()
                } else {
                    "exile from the top of your library until a nonland card; you may play it this turn".into()
                }
            }
            // Walk every child and concatenate the non-empty pieces. The
            // earlier "first non-empty wins" version produced a misleading
            // summary for cards like Artistic Process mode 2 — Seq([
            // CreateToken, GrantKeyword]) returned the GrantKeyword text
            // alone (CreateToken had no arm), dropping the headline create
            // action.
            Effect::NamePlayLockForAll => {
                "nobody can play cards with the named name until your next turn".into()
            }
            Effect::NameOpponentCastLock => {
                "opponents can't cast the named card until your next turn".into()
            }
            Effect::ResetCreature {
                power,
                toughness,
                creature_types,
                ..
            } => {
                let ty = creature_types
                    .first()
                    .map(|t| format!("{t:?}").to_lowercase())
                    .unwrap_or_else(|| "creature".into());
                match (power, toughness) {
                    (Value::Const(p), Value::Const(tn)) => {
                        format!("{} becomes a {p}/{tn} {ty}", self.target_phrase())
                    }
                    _ => format!("{} becomes a {ty}", self.target_phrase()),
                }
            }
            Effect::BecomeColor { colors, .. } => {
                let words: Vec<String> = colors
                    .iter()
                    .map(|c| format!("{c:?}").to_lowercase())
                    .collect();
                format!("{} becomes {}", self.target_phrase(), words.join(" and "))
            }
            Effect::BecomeCreatureType { creature_types, .. }
            | Effect::AddCreatureTypes { creature_types, .. } => {
                let words: Vec<String> = creature_types.iter().map(|t| format!("{t:?}")).collect();
                format!("{} becomes a {}", self.target_phrase(), words.join(" "))
            }
            Effect::GainAllCreatureTypes { .. } => format!("{} gains all creature types", self.target_phrase()),
            Effect::LoseCreatureType { creature_type, .. } => {
                format!("{} isn't a {creature_type:?}", self.target_phrase())
            }
            Effect::LoseAllAbilities { .. } => {
                format!("{} loses all abilities", self.target_phrase())
            }
            Effect::SetBasePT {
                power, toughness, ..
            }
            | Effect::SetBasePtLive {
                power, toughness, ..
            } => {
                let t = self.target_phrase();
                match (power, toughness) {
                    (Value::Const(p), Value::Const(tn)) => {
                        format!("{t} has base power and toughness {p}/{tn}")
                    }
                    _ => format!("{t} has a new base power and toughness"),
                }
            }
            Effect::SourceEntersTapped => "it enters tapped".into(),
            Effect::AddKeywordCounter { keyword, .. } => {
                format!("put a {} counter on {}", keyword.words(), self.target_phrase())
            }
            Effect::RemoveCounter { kind, amount: Value::Const(n), .. } => {
                format!("remove {} from {}", kind.counted((*n).max(1) as u32), self.target_phrase())
            }
            Effect::BecomeBasicLand { land_type, .. } => format!("{} becomes a {land_type:?}", self.target_phrase()),
            Effect::PreventNextDamage { amount: Value::Const(n), .. } => {
                format!("prevent the next {n} damage to {}", self.target_phrase())
            }
            Effect::DiscardChosen { filter, .. } => {
                let noun = filter.target_noun().unwrap_or_else(|| "card".into());
                format!("look at their hand and choose {} to be discarded", a_card(&noun.replace(" permanent", "")))
            }
            Effect::ExileReturnToOwnerNextEndStep { .. } => {
                format!("exile {}, and return it at the next end step", self.target_phrase())
            }
            Effect::PutFromHandOntoBattlefield { filter, .. } => {
                let noun = filter.target_noun().unwrap_or_else(|| "permanent".into());
                format!("put {} from your hand onto the battlefield", a_card(&noun))
            }
            Effect::Regenerate { .. } => format!("regenerate {}", self.target_phrase()),
            Effect::GainControl { .. } => format!("gain control of {}", self.target_phrase()),
            Effect::TapOrUntap { .. } => format!("tap or untap {}", self.target_phrase()),
            Effect::Proliferate => "proliferate".into(),
            Effect::CreateTokenAttacking { definition, .. } => format!("create {} tokens, attacking", definition.name),
            Effect::CreateTokenAttachedTo { definition, .. } => {
                format!("create a {} token attached to {}", definition.name, self.target_phrase())
            }
            Effect::SearchUpToN { count: Value::Const(n), .. } => format!("search your library for up to {n} cards"),
            Effect::ExileTopAndGrantMayPlay { count: Value::Const(n), .. } => {
                format!("exile the top {} of your library; you may play {}", if *n == 1 { "card".into() } else { format!("{n} cards") }, if *n == 1 { "it" } else { "them" })
            }
            Effect::TargetPlayerThen { then, .. } => then.effect_short_text(),
            Effect::OptionalTargets { body, .. } => body.effect_short_text(),
            Effect::EachPlayerDoes { body, .. } => said_of("each player", body),
            Effect::ForEachOpponent { body } => said_of("for each opponent", body),
            Effect::Seq(v) | Effect::SlotGroups(v) => {
                let parts: Vec<String> = v
                    .iter()
                    .map(|e| e.effect_short_text())
                    .filter(|s| !s.is_empty())
                    .collect();
                parts.join(", then ")
            }
            Effect::If { then, else_, .. } => {
                let t = then.effect_short_text();
                if !t.is_empty() {
                    t
                } else {
                    else_.effect_short_text()
                }
            }
            Effect::MayDo { body, .. } | Effect::MayDoBy { body, .. }
            | Effect::CapTargetsAtX { body }
            | Effect::TargetsExactlyX { body }
            | Effect::RepeatWhileMay { body, .. }
            | Effect::OneSearch { body, .. }
            | Effect::CapTargetsAt { body, .. }
            | Effect::DamageThisWayExiles { body }
            | Effect::ForEachOpponentTarget { body }
            | Effect::ForEachPlayerTarget { body }
            | Effect::BindTargetSlot { body, .. }
            | Effect::BindTargetObjects { body, .. }
            | Effect::BindScratch { body, .. }
            | Effect::PickLetterThen { then: body, .. }
            | Effect::MayPayX { body, .. } | Effect::MayPayXTimes { body, .. } | Effect::MayPayXPlus { body, .. } | Effect::MayPayXOfColor { body, .. } | Effect::MayPayXUpTo { body, .. }
            | Effect::MayPay { body, .. } | Effect::MayPayValue { body, .. }
            | Effect::MayPayBy { body, .. } | Effect::PayAnyTime { unpaid: body, .. }
            | Effect::MayPayLife { body, .. }
            | Effect::DelayUntilWithCapture { body, .. }
            | Effect::DelayUntil { body, .. }
            | Effect::Repeat { body, .. }
            | Effect::Reflexive { body }
            | Effect::MaySacrifice { then: body, .. }
            | Effect::MaySacrificeSource { then: body, .. }
            | Effect::MayTap { then: body, .. }
            | Effect::MayDiscard { then: body, .. }
            | Effect::MayDiscardMatching { then: body, .. }
            | Effect::ForEach { body, .. } => body.effect_short_text(),
            Effect::Process { then, .. } => then.effect_short_text(),
            // Library tutor / dig — surfaced so modal pickers (Glimpse the Core,
            // the Confluence cycle) render a real label instead of a blank row.
            Effect::Search { to, .. } => {
                use crate::effect::ZoneDest;
                match to {
                    ZoneDest::Battlefield { .. } => {
                        "search your library for a card and put it onto the battlefield".into()
                    }
                    ZoneDest::Hand(_) => {
                        "search your library for a card and put it into your hand".into()
                    }
                    _ => "search your library for a card".into(),
                }
            }
            Effect::SearchZones { zones, .. } => {
                let names: Vec<&str> = zones
                    .iter()
                    .map(|z| match z {
                        crate::card::Zone::Library => "library",
                        crate::card::Zone::Graveyard => "graveyard",
                        crate::card::Zone::Hand => "hand",
                        _ => "zone",
                    })
                    .collect();
                format!("search your {} for a card", names.join(" and/or "))
            }
            Effect::AddManaEqualToPermanentCost { .. } => {
                "add mana equal to the enchanted permanent's mana cost".into()
            }
            Effect::NameCardExileMatchingAllZones => {
                "name a card; exile every copy from that player's hand, graveyard, and library"
                    .into()
            }
            Effect::ChooseTypeRevealTopPartition { count } => match count {
                Value::Const(n) => format!(
                    "choose a card type, then reveal the top {n}; keep that type, bin the rest"
                ),
                _ => "choose a card type, then reveal cards; keep that type, bin the rest".into(),
            },
            Effect::FertileImagination { per } => match per {
                Value::Const(n) => format!(
                    "choose a card type; make {n} Saprolings per matching card in target hand"
                ),
                _ => "choose a card type; make Saprolings per matching card in target hand".into(),
            },
            Effect::GuildFeud => {
                "each side reveals three, deploys a creature; the two deployed creatures fight"
                    .into()
            }
            Effect::IgnorantBliss => {
                "exile your hand face down; return it and draw at the next end step".into()
            }
            Effect::Dovescape => {
                "counter that noncreature spell; its caster makes a Bird per mana value".into()
            }
            Effect::ReflectNextSpellDamage => {
                "the next instant or sorcery damage to you this turn hits its controller instead".into()
            }
            Effect::IsperiaReveal => {
                "name a card; if the defender reveals it, tutor a flying creature".into()
            }
            Effect::GraveBetrayalRegister => {
                "reanimate that creature under your control at the next end step".into()
            }
            Effect::GraveBetrayalReanimate => "reanimate the fallen creature".into(),
            Effect::KindleTheCarnage => {
                "discard at random → deal its mana value to each creature, repeatable".into()
            }
            Effect::Seek { count: Value::Const(1), .. } => "seek a card".into(),
            Effect::Seek { .. } => "seek cards".into(),
            Effect::Conjure(c) => {
                use crate::effect::Conjured as C;
                match &c.what {
                    C::Named(names) => format!("conjure {}", names.join(" and ")),
                    C::Draft(_) => "draft a card from a spellbook".into(),
                    C::ChosenFrom(_) | C::RandomFrom(_) => "conjure a card from a spellbook".into(),
                    C::RandomMatching(_) | C::RandomPerManaValueUpToX(_) => "conjure a random card".into(),
                    C::RandomFromMatching(..) => "conjure a random card from a spellbook".into(),
                    C::FromOutsideTheGame(_) => "conjure a card you own from outside the game".into(),
                    C::DuplicateOf(_) => format!("conjure a duplicate of {}", self.target_phrase()),
                }
            }
            Effect::Perpetually { change, .. } => change.short_text(),
            Effect::Specialize { into, quiet: false } => format!("specialize into {into}"),
            Effect::Specialize { .. } => "unspecialize".into(),
            Effect::Heist { .. } => "heist a library".into(),
            Effect::SeekAmongTop { depth, .. } => format!("seek among your top {depth} cards"),
            Effect::ExchangeBasePowerPerpetually { .. } => "perpetually exchange base power".into(),
            Effect::ForgePlaneswalker { .. } => "make it a planeswalker".into(),
            Effect::LoseNonManaAbilities { .. } => format!("{} loses its other abilities", self.target_phrase()),
            Effect::NextSpellCosts { .. } => "the next such spell costs less or more".into(),
            Effect::SeekPrevalentType => "seek a creature card of your most common type".into(),
            Effect::GetBoon { .. } | Effect::GetBoonNoting { .. } => "get a boon".into(),
            Effect::ChooseTwoColorsForSource => "choose two colors".into(),
            Effect::GainLifePerChosenColorOfCast => {
                "gain 1 life per chosen color the cast spell is".into()
            }
            Effect::AethermagesTouch { count } => match count {
                Value::Const(n) => format!(
                    "reveal the top {n}; put a creature onto the battlefield until your end step, bottom the rest"
                ),
                _ => "reveal cards; deploy a creature until your end step, bottom the rest".into(),
            },
            _ => String::new(),
        }
    }

    /// True if a `Target::Player(_)` is a meaningful primary target: body
    /// classification or a player-only slot-0 filter. The fold is the point:
    /// [`accepts_player_target_by_body`] calls `Move` / `Attach` / `PumpPT`
    /// permanent-targeting — right for Regrowth, wrong for "return all
    /// artifacts target player owns", and that left Mudhole, Hurkyl's Recall
    /// and the "enchant player" Curses with zero legal targets. The slot read
    /// lives here so no call site can miss it. The body match runs first, so
    /// the slot walk only runs for permanent-operating effects.
    ///
    /// [`accepts_player_target_by_body`]: Self::accepts_player_target_by_body
    pub fn accepts_player_target(&self) -> bool {
        self.accepts_player_target_by_body()
            || self.target_filter_for_slot(0).is_some_and(|f| f.is_player_only())
    }

    /// What the effect does with a target, ignoring the slot's own filter — the
    /// inner half of [`accepts_player_target`](Self::accepts_player_target),
    /// private so no caller takes it alone. True for player-facing effects
    /// (damage, life gain / loss, drain, mill / draw / discard, surveil / scry
    /// / look); false for those that move, tap, destroy or exile cards —
    /// otherwise an `Any`-filtered Move (Regrowth) auto-targets the caster and
    /// fizzles.
    fn accepts_player_target_by_body(&self) -> bool {
        match self {
            Effect::DealDamage { .. }
            | Effect::GainLife { .. }
            | Effect::LoseLife { .. }
            | Effect::SetLifeTotal { .. }
            | Effect::Drain { .. }
            | Effect::DrainLifeLost { .. }
            | Effect::Discard { .. }
            | Effect::PlayerMayStampSourceTurn { .. }
            | Effect::LureCreaturesToSourceNextTurn { .. }
            | Effect::AttackIfAbleDuringTheirNextTurn { .. }
            | Effect::AttackIfAbleThisTurn { .. }
            | Effect::DiscardAnyNumber { .. }
            | Effect::SetNoMaxHandSize { .. }
            | Effect::NoMaxHandSizeUntilNextTurn { .. }
            | Effect::SetMaxHandSize { .. }
            | Effect::ReduceMaxHandSize { .. }
            | Effect::Draw { .. }
            | Effect::Mill { .. }
            | Effect::MillUntilLands { .. }
            | Effect::MillUntilMatching { .. }
            | Effect::MillTwoRepeatSharing { .. }
            | Effect::ExileTopOfLibrary { .. }
            | Effect::ExileTopMintPerChosenColor { .. }
            | Effect::MillHalf { .. }
            | Effect::DiscardHalf { .. }
            | Effect::SacrificeHalf { .. }
            | Effect::SacrificeAllButN { .. }
            | Effect::SacrificeOneOfEach { .. }
            | Effect::EachCreatureSacrificedUnlessLife { .. }
            | Effect::AddPoison { .. } => true,
            // Cross-library searches target the searched player.
            Effect::SearchPickedBy {
                who: PlayerRef::Target(_),
                ..
            } => true,
            Effect::Search {
                who: PlayerRef::Target(_),
                ..
            } => true,
            // Same shape, the "up to N" spelling — CR 702.124c's Partner-with
            // fetch is one ("target player may put [name] into their hand").
            Effect::SearchUpToN {
                who: PlayerRef::Target(_),
                ..
            } => true,
            // A "may" addressed to a target player is itself a player target:
            // the yes/no is theirs, whatever the body then does.
            Effect::MayDoBy {
                who: PlayerRef::Target(_),
                ..
            } => true,
            // Divided damage allows player targets only when its filter can
            // match a player (Crackle with Power "any target"); creature-only
            // divide spells (Forked Bolt, Pyrokinesis) reject players.
            Effect::DealDamageDivided { filter, .. }
            | Effect::PreventNextDamageDivided { filter, .. }
            | Effect::DealDamageDividedEvenly { filter, .. } => filter.can_match_player(),
            Effect::ApplyToTargets { filter, .. } => filter.can_match_player(),
            // Refraction Trap's redirect slot is "any target".
            Effect::PreventNextFromChosenSourceTo { what: to, .. }
            | Effect::PreventNextFromChosenSourceToTeam { to, .. }
            | Effect::ShieldTeamDealing { to, .. } => {
                matches!(to, Selector::TargetFiltered { filter, .. } if filter.can_match_player())
            }
            Effect::DeliverUntoEvil { filter, .. } | Effect::ReanimateTargetsForLife { filter, .. } => {
                filter.can_match_player()
            }
            // "Deals damage equal to its power to any target" (Stalking
            // Vengeance, Pyrogoyf): with no arm here the picker skipped
            // players and aimed at a creature — often the dealer itself.
            Effect::DealDamageEqualToPower { target, .. }
            | Effect::DealDamageFrom { to: target, .. }
            | Effect::EachDealsDamageEqualToPower { target, .. }
            | Effect::EachDealsDamage { to: target, .. } => match target {
                Selector::TargetFiltered { filter, .. } => filter.can_match_player(),
                Selector::Target(_) => true,
                _ => false,
            },
            // Support / distribute put counters on creatures only — never players.
            Effect::SupportCounters { .. } => false,
            Effect::DistributeCounters { .. } => false,
            // Stack-targeted counter spells take a permanent slot but the
            // target is a stack item, not a player. Reject player target.
            // The four siblings below were missing: an auto-targeted
            // trigger (Kheru Spellsnatcher turned face up) took a player.
            Effect::CounterSpell { .. }
            | Effect::CounterSpellExileMayPlayFree { .. }
            | Effect::CounterSpellExileSameNamed { .. }
            | Effect::CounterSpellDiscardSplicedNames { .. }
            | Effect::CounterSpellIfNameExiledWithSource { .. }
            | Effect::CounterSpellDrawIfUnderpaid { .. }
            | Effect::CounterSpellToZone { .. }
            | Effect::MoveSpellToZone { .. }
            | Effect::CounterSpellExileNameLock { .. }
            | Effect::ExileSpellLinked { .. }
            | Effect::CounterAbility { .. }
            | Effect::CounterSpellOrAbility { .. }
            | Effect::CounterUnlessPaid { .. }
            | Effect::CounterUnless { .. }
            | Effect::MakeSpellUncounterable { .. } => false,
            Effect::UnlessPlayerPays { then, .. } => then.accepts_player_target_by_body(),
            // "Gain control of all creatures target PLAYER controls"
            // (Emrakul, the World Anew) takes a player; the plain
            // permanent-steal form doesn't.
            Effect::GainControl { what, .. } => {
                matches!(
                    what,
                    Selector::ControlledBy {
                        who: PlayerRef::Target(_),
                        ..
                    }
                )
            }
            // Targets a card to recast (graveyard/exile), not a player.
            Effect::CastWithoutPayingImmediate { .. }
            | Effect::CastImmediateForLife { .. }
            | Effect::CastImmediateAnyManaType { .. } => false,
            Effect::TapAndHoldWhileSourceTapped { .. }
            | Effect::MoveChosenKeyword { .. }
            | Effect::RedirectNextCombatDamageTo { .. }
            | Effect::GrantSacrificedLandTypesLandwalk { .. } => false,
            // "Tap all lands target player controls" takes a player
            // (Mistbind Clique); the plain selector forms don't.
            Effect::PhaseOut { what, .. }
            | Effect::PhaseOutUntilYourNextTurnEnds { what }
            | Effect::UntargetableByYourOpponentsThisTurn { what }
            | Effect::GrantSuspend { what, .. }
            | Effect::Clockspin { what }
            | Effect::RestrictMayPlayToCasting { what }
            | Effect::SetCopiableNameAndTypes { what, .. }
            | Effect::SetCopiableCreatureTypes { what, .. }
            | Effect::ModularCounters { what }
            | Effect::BecomeBlocked { what }
            | Effect::RememberPermanentOnSource { what }
            | Effect::Tap { what }
            | Effect::DistributeCountersAmong { what, .. }
            | Effect::SetSaddled { what }
            | Effect::TapAndUntapLock { what }
            | Effect::TapAndLockWhileSourcePresent { what, .. }
            | Effect::TapBlockedByAndSkipUntap { what }
            | Effect::Untap { what, .. } => {
                matches!(
                    what,
                    Selector::ControlledBy {
                        who: PlayerRef::Target(_),
                        ..
                    }
                )
            }
            // Permanent-targeting effects: skip Player.
            Effect::Destroy { .. }
            | Effect::DestroyAndRemember { .. }
            | Effect::DestroyNoRegen { .. }
            | Effect::Exile { .. }
            | Effect::Move { .. }
            | Effect::AddCounter { .. }
            | Effect::RemoveCounter { .. }
            | Effect::AddKeywordCounter { .. }
            | Effect::RemoveKeywordCounter { .. }
            | Effect::AddRandomMissingCounter { .. }
            | Effect::PumpPT { .. }
            | Effect::SetBasePT { .. }
            | Effect::SetBasePtLive { .. }
            | Effect::SwitchPT { .. }
            | Effect::BecomeCreature { .. }
            | Effect::BecomeCreatureLosingTypes { .. }
            | Effect::SetCardTypesTo { .. }
            | Effect::SetCardTypesFor { .. }
            | Effect::AmendCopiableValues { .. }
            | Effect::AddCopiableStaticAbilities { .. }
            | Effect::BecomeFoodArtifact { .. }
            | Effect::GrantKeywordToMatchingThisTurn { .. }
            | Effect::AnimateAsCreature { .. }
            | Effect::SetBasePower { .. }
            | Effect::SetBaseToughness { .. }
            | Effect::GrantKeyword { .. }
            | Effect::GrantKeywordThroughControllersNextCombat { .. }
            | Effect::GrantKeywords { .. }
            | Effect::ResetCreature { .. }
            | Effect::BecomeBasicLand { .. }
            | Effect::GainLandType { .. }
            | Effect::GainChosenBasicLandType { .. }
            | Effect::Attach { .. }
            | Effect::KeywordAttach { .. }
            | Effect::ExchangeControl { .. }
            | Effect::ExchangeControlChoosing { .. }
            | Effect::DealDamageEqualToPowerToEach { .. }
            | Effect::TapMatchingDealPowerAndTakeDivided { .. }
            | Effect::DealDamageToEachOther { .. }
            | Effect::Fight { .. } => false,
            // Compound effects: the child that owns slot 0 decides the whole
            // spell's target type, since the heuristic's slot 0 is shared
            // across the `Seq` (Cling to Dust: a leading `Move(target → Exile)`
            // wins over a trailing `If(… GainLife)`, else the bot picked a
            // player and the Move fizzled). Slot ownership is checked before
            // `primary_target_filter`, which also answers for untargeted
            // subject selectors: Reins of Power's leading `Untap(each
            // creature)` made the spell permanent-targeting and its target list
            // empty.
            Effect::SlotGroups(v) => {
                Self::slot_group_owner(v, 0).is_some_and(|(m, _)| m.accepts_player_target_by_body())
            }
            Effect::Seq(v) => v
                .iter()
                .find(|e| e.target_filter_for_slot(0).is_some())
                .or_else(|| v.iter().find(|e| e.primary_target_filter().is_some()))
                .map(|e| e.accepts_player_target_by_body())
                .unwrap_or_else(|| v.iter().any(|e| e.accepts_player_target_by_body())),
            Effect::If { then, else_, .. } => {
                // Prefer the `then` branch (the active outcome) — same
                // logic as `ability_effect_label`. Fall back to else_'s
                // classification if `then` doesn't have a primary target.
                // Slot 0 first, for the reason the `Seq` arm above gives.
                if then.target_filter_for_slot(0).is_some() {
                    then.accepts_player_target_by_body()
                } else if else_.target_filter_for_slot(0).is_some() {
                    else_.accepts_player_target_by_body()
                } else if then.primary_target_filter().is_some() {
                    then.accepts_player_target_by_body()
                } else if else_.primary_target_filter().is_some() {
                    else_.accepts_player_target_by_body()
                } else {
                    then.accepts_player_target_by_body() || else_.accepts_player_target_by_body()
                }
            }
            Effect::DelayUntilWithCapture { capture, body, .. } => {
                sel_has_target(capture) && body.accepts_player_target_by_body()
            }
            Effect::DelayUntil { body, .. }
            | Effect::Repeat { body, .. }
            | Effect::ForEach { body, .. } => body.accepts_player_target_by_body(),
            Effect::MayDo { body, .. } | Effect::MayDoBy { body, .. }
            | Effect::CapTargetsAtX { body }
            | Effect::TargetsExactlyX { body }
            | Effect::RepeatWhileMay { body, .. }
            | Effect::OneSearch { body, .. }
            | Effect::CapTargetsAt { body, .. }
            | Effect::DamageThisWayExiles { body }
            | Effect::ForEachOpponentTarget { body }
            | Effect::ForEachPlayerTarget { body }
            | Effect::BindTargetSlot { body, .. }
            | Effect::BindTargetObjects { body, .. }
            | Effect::BindScratch { body, .. }
            | Effect::PickLetterThen { then: body, .. }
            | Effect::WithRandomOpponent { body }
            | Effect::WithRandomPlayer { body }
            | Effect::IgnoreAllButHighestRoll { roll: body, .. }
            | Effect::OptionalTargets { body, .. }
            | Effect::WithX { body, .. }
            | Effect::MayPayX { body, .. } | Effect::MayPayXTimes { body, .. } | Effect::MayPayXPlus { body, .. } | Effect::MayPayXOfColor { body, .. } | Effect::MayPayXUpTo { body, .. }
            | Effect::MayPay { body, .. } | Effect::MayPayValue { body, .. }
            | Effect::MayPayBy { body, .. } | Effect::PayAnyTime { unpaid: body, .. }
            | Effect::MaySacrifice { then: body, .. }
            | Effect::MaySacrificeSource { then: body, .. }
            | Effect::MayTap { then: body, .. }
            | Effect::MayDiscard { then: body, .. }
            | Effect::MayDiscardMatching { then: body, .. }
            | Effect::MayPayLife { body, .. } => body.accepts_player_target_by_body(),
            Effect::Process { then, .. } => then.accepts_player_target_by_body(),
            Effect::ChooseMode(modes) => modes.iter().any(|e| e.accepts_player_target_by_body()),
            Effect::ChooseN { modes, .. } => modes.iter().any(|e| e.accepts_player_target_by_body()),
            Effect::FlipCoin {
                on_heads, on_tails, ..
            } => on_heads.accepts_player_target_by_body() || on_tails.accepts_player_target_by_body(),
            Effect::FlipCoinsUntilLoseOrStop { tiers } => {
                tiers.iter().any(|(_, e)| e.accepts_player_target_by_body())
            }
            Effect::RollDie { results, .. } => {
                results.iter().any(|(_, _, e)| e.accepts_player_target_by_body())
            }
            // Conservative default: anything we don't classify is permitted.
            // The legality gate (filter + check_target_legality) still rejects
            // mismatched types, this just changes the heuristic's preference
            // order.
            _ => true,
        }
    }

    pub fn value_is_non_negative(v: &Value) -> bool {
        match v {
            Value::Const(n) => *n >= 0,
            // "-X/-X where X is …" (Grim Hireling's sacrificed Treasures): a
            // negated count is a debuff, so the pump wants an opponent's
            // creature. It read as a friendly pump and aimed at its own.
            Value::Negate(inner) => !Self::value_is_non_negative(inner),
            // "-X" as `Times(Const(-1), X)` (Yuriko, Hope from the Shadows'
            // -X/-0 shrank its own creatures 26 of 39 times): the sign of a
            // product is the product of the signs.
            Value::Times(a, b) => Self::value_is_non_negative(a) == Self::value_is_non_negative(b),
            // "-X" as `0 - X`, "-2 - X" (Death Wind, Drown in Filth and some
            // forty more shrank their caster's own creature).
            Value::Diff(a, _) => !matches!(**a, Value::Const(n) if n <= 0),
            Value::Min(a, b) => Self::value_is_non_negative(a) && Self::value_is_non_negative(b) && ![a, b].iter().any(|v| matches!(***v, Value::Const(0))),
            // Dynamic values (`SacrificedPower`, `XFromCost`, etc.) are always
            // ≥ 0 in practice.
            _ => true,
        }
    }

    pub(crate) fn keyword_is_friendly(kw: &Keyword) -> bool {
        // Most keywords benefit the bearer, so a grant defaults to a friendly
        // pick. The exceptions are the "can't act" / restriction keywords —
        // a "target creature can't block" grant should hit an *opponent's*
        // creature, so classify those as hostile — and "blocks this turn if
        // able" (Culling Mark, Vortex Elemental), a lure aimed at theirs.
        !matches!(
            kw,
            Keyword::MustBlock
                | Keyword::Defender
                | Keyword::Decayed
                | Keyword::CantBlock
                | Keyword::CantAttack
                | Keyword::CantAttackAlone
                | Keyword::CantAttackOrBlockAlone
                | Keyword::DealsNoDamage
                | Keyword::TapsOnlyToAttack
                | Keyword::DealsNoCombatDamage
                // "Attacks this turn if able" (Incite, Boiling Blood, Heckling
                // Fiends) sent a headless seat's own creature to its death.
                | Keyword::MustAttack
                | Keyword::MustAttackOrBlock
                | Keyword::MustAttackChosenPlayer
                | Keyword::CantActivateAbilities
                | Keyword::CantActivateNonManaAbilities
                | Keyword::CantActivateTapAbilities
                | Keyword::CantBlockMatching(_)
                | Keyword::CantAttackOwner
                | Keyword::CantAttackUnlessPay(_)
                | Keyword::CantAttackOrBlockUnlessPay(_)
                // Whipgrass Entangler taxed its own side.
                | Keyword::CantAttackOrBlockUnlessPayPerPermanent(_)
                | Keyword::CumulativeUpkeep(_)
                | Keyword::Fading(_)
        )
    }

    /// The effect a trigger's targets are chosen for: the picked mode of a
    /// top-level `ChooseMode` (CR 700.2a — modes are chosen before targets),
    /// else the whole effect. A deferred or absent pick keeps the whole effect.
    pub fn targeting_view(&self, mode: Option<usize>) -> &Effect {
        match (self, mode) {
            (Effect::ChooseMode(modes), Some(m)) => modes.get(m).unwrap_or(self),
            _ => self,
        }
    }

    /// The first `SelectionRequirement` bound to target slot `slot`, for
    /// cast-time target validation. `mode` restricts a `ChooseMode` search to
    /// the chosen branch; `None` searches every mode (first match).
    pub fn target_filter_for_slot_in_mode(
        &self,
        slot: u8,
        mode: Option<usize>,
    ) -> Option<&SelectionRequirement> {
        self.target_filter_for_slot_in_mode_kicked(slot, mode, false)
    }

    /// Kicker-aware variant: when `kicked`, an `If(SpellWasKicked, …)`
    /// resolves to its `then` branch's filter (and `else_`'s otherwise) so
    /// the cast-time target legality matches the branch that will resolve
    /// (Tear Asunder's kicked "nonland permanent" vs base "artifact or
    /// enchantment"). The non-kicked callers use the default-`false` wrapper.
    pub fn target_filter_for_slot_in_mode_kicked(
        &self,
        slot: u8,
        mode: Option<usize>,
        kicked: bool,
    ) -> Option<&SelectionRequirement> {
        /// A player ref's slot: a bare `Target(n)` is an implicit player target;
        /// one read out of a selector (`ControllerOf(TargetFiltered { .. })` —
        /// Tariel's "target opponent's graveyard") carries its own filter.
        fn pref_find(p: &PlayerRef, slot: u8) -> Option<&SelectionRequirement> {
            player_ref_selector(p)
                .and_then(|s| sel_find(s, slot))
                .or_else(|| implicit_player_for_ref_slot(p, slot))
        }
        fn sel_find(s: &Selector, slot: u8) -> Option<&SelectionRequirement> {
            // A `ControlledBy { who: Target(n) }` selector declares slot `n`
            // as a *player* target (How to Start a Riot's "creatures target
            // player controls get +2/+0"). Surface a Player filter so the
            // cast/auto-target walk prompts for that slot. `selector_player_ref`
            // is the shared list of selectors that read a player, so this walk
            // and `requires_target`'s census cannot disagree about which ones.
            const PLAYER: SelectionRequirement = SelectionRequirement::Player;
            match s {
                Selector::TargetFiltered { slot: s2, filter } if *s2 == slot => Some(filter),
                Selector::GreatestManaValueControlledMatching {
                    who: PlayerRef::Target(s2),
                    ..
                } if *s2 == slot => Some(&PLAYER),
                // "the controller/owner **of** X" declares whatever X does —
                // Parallectric Feedback's slot 0 is the *spell*, reached
                // through `Player(ControllerOf(TargetFiltered))`. Same one
                // list as the census; see [`player_ref_selector`].
                // Everything else from the one exhaustive list: an inner
                // selector, a player ref (a bare `PlayerRef::Target(n)` declares
                // slot `n` as a player — Lord of the Void's `Player(Target(0))`,
                // Mudhole's "target player's graveyard"; "the controller **of**
                // X" declares whatever X does — Parallectric Feedback), a value.
                _ => {
                    let p = selector_parts(s);
                    p.sels
                        .iter()
                        .flatten()
                        .find_map(|i| sel_find(i, slot))
                        .or_else(|| p.who.and_then(|w| pref_find(w, slot)))
                        .or_else(|| p.val.and_then(|v| val_find(v, slot)))
                }
            }
        }
        // A target slot can hide inside a `Value` sub-tree — Rabid Bite
        // deals damage equal to `Value::PowerOf(TargetFiltered{slot:0})`.
        // Descend so slot 0's filter is discoverable for cast/auto-target.
        fn val_find(v: &Value, slot: u8) -> Option<&SelectionRequirement> {
            // Rabid Bite's `PowerOf(slot 0)`, Polliwallop's `Times(..)`, Channeled
            // Force's "the chosen opponent's hand size" (a bare player ref) —
            // every node from the one exhaustive list, [`value_parts`].
            let p = value_parts(v);
            p.sel
                .and_then(|s| sel_find(s, slot))
                .or_else(|| p.who.and_then(|w| pref_find(w, slot)))
                .or_else(|| p.vals.iter().copied().flatten().chain(p.list).find_map(|x| val_find(x, slot)))
        }
        fn eff_find(
            e: &Effect,
            slot: u8,
            mode: Option<usize>,
            kicked: bool,
        ) -> Option<&SelectionRequirement> {
            // "Counter target spell" with a bare slot names a spell (CR 701.5a).
            const SPELL: SelectionRequirement = SelectionRequirement::IsSpellOnStack;
            match e {
                Effect::StakeLife { against, won } => pref_find(against, slot).or_else(|| eff_find(won, slot, mode, kicked)),
                Effect::CounterSpell { what: Selector::Target(s) }
                | Effect::CounterSpellToZone { what: Selector::Target(s), .. }
                | Effect::CounterSpellExileMayPlayFree { what: Selector::Target(s) }
                | Effect::CounterUnlessPaid { what: Selector::Target(s), .. }
                    if *s == slot =>
                {
                    Some(&SPELL)
                }
                // CR 608.2b — the "target player <acts>" families
                // `primary_target_filter` aims with an implicit `Player`: a
                // bare `Target(n)` in a player field is a player slot, so the
                // checker re-tests it too (Hymn to Tourach's target player
                // gaining hexproof in response). Guarded: a field that isn't
                // the bare slot falls through to the arms below.
                Effect::Discard { who, .. }
                | Effect::PlayerMayStampSourceTurn { who }
                | Effect::LureCreaturesToSourceNextTurn { who, .. }
                | Effect::AttackIfAbleDuringTheirNextTurn { who }
                | Effect::AttackIfAbleThisTurn { who }
                | Effect::DiscardAnyNumber { who, .. }
                | Effect::SetNoMaxHandSize { who }
                | Effect::NoMaxHandSizeUntilNextTurn { who }
                | Effect::SetMaxHandSize { who, .. }
                | Effect::ReduceMaxHandSize { who, .. }
                | Effect::Draw { who, .. }
                | Effect::Mill { who, .. }
                | Effect::MillUntilLands { who, .. }
                | Effect::MillUntilMatching { who, .. }
                | Effect::MillTwoRepeatSharing { who, .. }
                | Effect::ExileTopOfLibrary { who, .. }
                | Effect::ExileTopMintPerChosenColor { who, .. }
                | Effect::Drain { to: who, .. }
                | Effect::DrainLifeLost { to: who, .. }
                | Effect::AddPoison { who, .. }
                | Effect::DiscardChosen { from: who, .. }
                | Effect::DiscardChosenFromRevealed { from: who, .. }
                | Effect::BottomChosenFromHandAndDraw { from: who, .. }
                | Effect::TopChosenFromHand { from: who, .. }
                | Effect::SearchSplitOpponentChooses { opponent: who, .. }
                | Effect::ManaClash { opponent: who }
                | Effect::Sacrifice { who, .. }
                | Effect::LoseLife { who, .. }
                | Effect::GainLife { who, .. }
                | Effect::PutCardFromHandOnTopOfLibrary { who, .. }
                    if matches!(who, Selector::Target(n) | Selector::Player(PlayerRef::Target(n)) if *n == slot) =>
                {
                    Some(&IMPLICIT_PLAYER_TARGET)
                }
                Effect::ExileChosenFromHandOrGraveyard { who, .. }
                | Effect::RevealTopChooseToGraveyard { who, .. }
                | Effect::ExileTopAndGrantMayPlay { who, .. }
                | Effect::RevealHandDiscardAllMatching { who, .. }
                | Effect::RevealHandDiscardMatchingUnlessPayLife { who, .. }
                | Effect::SearchPickedBy { who, .. }
                | Effect::SearchUpToN { who, .. }
                | Effect::ShuffleGraveyardIntoLibrary { who }
                | Effect::ShuffleFilteredGraveyardIntoLibrary { who, .. }
                | Effect::ControlPlayerNextTurn { who } | Effect::ExtraTurnAfterNext { who }
                | Effect::ControlPlayerNextCombat { who }
                | Effect::ManifestFromGraveyard { who, .. }
                | Effect::ChooseStepToSkipThisTurn { who }
                | Effect::LookTopExileOneOfN { who, .. }
                | Effect::LookTopExileOneFaceDownMayPlay { who, .. }
                | Effect::TakeExtraTurn { who, .. }
                | Effect::PowerUpLockedDuringExtraTurn { who }
                | Effect::RevealUntilCreatureBecomeCopy { who }
                | Effect::RevealHand { who }
                | Effect::RevealTopOfLibrary { who }
                | Effect::ShuffleLibrary { who }
                | Effect::ExchangeGreatest { with: who, .. }
                | Effect::SkipNextCombatPhase { who, .. }
                | Effect::SkipCombatPhasesOfNextTurn { who }
                | Effect::PayLifeRevealExileFromHand { opp: who }
                | Effect::ExileFromGraveyard { who, .. }
                | Effect::Fateseal { who, .. }
                | Effect::PlayerCantCastMatchingThisTurn { who, .. }
                | Effect::PlayerCantCastMatchingDuringTheirNextTurn { who, .. }
                | Effect::PlayersCantPlayFromHandUntilYourNextTurn { who }
                | Effect::PlayerCantPlayLandsThisTurn { player: who }
                | Effect::SkipPlayerDrawStep { player: who }
                | Effect::SkipPlayerUntapStep { player: who }
                | Effect::StaggerPlayerUntilYourNextTurn { who }
                | Effect::ChooseColorThenDiscardMatching { who }
                | Effect::ChooseCardTypeRevealHandDamage { who, .. }
                | Effect::HeadGames { who }
                | Effect::TradeSecrets { who }
                | Effect::NameCardRevealRandomDiscardNamed { who, .. }
                | Effect::NameCardThenRevealTopBin { who }
                | Effect::NameCardRevealUntilThenBin { who }
                | Effect::GuessColorCountInHand { who, .. }
                | Effect::ExileBottomOfGraveyard { who }
                | Effect::AttackMandateNextTurn { who }
                | Effect::RedirectDrawsThisTurn { from: who }
                | Effect::AddMana { who, .. }
                | Effect::CreateEmblem { who, .. }
                | Effect::SacrificeAndRemember { who, .. }
                | Effect::RevealTopThenShuffle { who, .. }
                    if matches!(who, PlayerRef::Target(n) if *n == slot) =>
                {
                    Some(&IMPLICIT_PLAYER_TARGET)
                }
                Effect::DamageTargetPlayerMayRedirect { .. } if slot == 0 => Some(&IMPLICIT_PLAYER_OR_PLANESWALKER),
                // CR 115.4 — damage to a bare slot is "any target".
                Effect::DealDamage { to: Selector::Target(n), .. } | Effect::RevealUntilLandDamage { to: Selector::Target(n), .. }
                    if *n == slot =>
                {
                    Some(&*IMPLICIT_ANY_TARGET)
                }
                Effect::CreateTokenBlocking { filter, .. } if slot == 0 => Some(filter),
                Effect::ExileUntilOpponentMonarch { what } => sel_find(what, slot),
                Effect::Seq(v) => v.iter().find_map(|x| eff_find(x, slot, mode, kicked)),
                Effect::SlotGroups(v) => {
                    Effect::slot_group_owner(v, slot).and_then(|(m, rel)| eff_find(m, rel, None, kicked))
                }
                // `If(SpellWasKicked, …)` chooses the branch that will
                // actually resolve so cast-time target legality matches it.
                Effect::If {
                    cond: Predicate::SpellWasKicked,
                    then,
                    else_,
                } => {
                    if kicked {
                        eff_find(then, slot, mode, kicked)
                    } else {
                        eff_find(else_, slot, mode, kicked)
                    }
                }
                Effect::If { then, else_, .. } => eff_find(then, slot, mode, kicked)
                    .or_else(|| eff_find(else_, slot, mode, kicked)),
                // Grave Endeavor's reanimate target sits in one die branch.
                Effect::RollTwoDiceAssign { first, second, .. }
                | Effect::AssignTwoDieResults { first, second, .. } => eff_find(first, slot, mode, kicked)
                    .or_else(|| eff_find(second, slot, mode, kicked)),
                // A death-watch that is its slot's only mention declares the
                // filter itself (Melira's "another target creature or artifact").
                Effect::WhenTargetDiesThisTurn {
                    filter: Some(f),
                    slot: s,
                    ..
                } if *s as u8 == slot => Some(f),
                Effect::GainLifeWhenTargetDealsDamageThisTurn { slot: s }
                | Effect::WhenTargetDealsCombatDamageToPlayerThisTurn { slot: s, .. }
                    if *s as u8 == slot =>
                {
                    Some(&SelectionRequirement::Creature)
                }
                Effect::ForEach { selector, body } | Effect::ForEachChosen { from: selector, body, .. } => {
                    sel_find(selector, slot).or_else(|| eff_find(body, slot, mode, kicked))
                }
                Effect::Repeat { body, .. } => eff_find(body, slot, mode, kicked),
                // `EachPlayerDoes` only re-seats "you" for its body; the body
                // is the same effect tree and its slots are the spell's own
                // (Fractured Identity's "each player other than its
                // controller creates a copy of *target* nonland permanent").
                Effect::EachPlayerDoes { body, .. } => eff_find(body, slot, mode, kicked),
                Effect::ChooseMode(modes) => match mode {
                    // Mode-aware path: only look in the chosen branch.
                    Some(m) if m < modes.len() => eff_find(&modes[m], slot, None, kicked),
                    // Legacy path: first hit across all modes.
                    _ => modes.iter().find_map(|m| eff_find(m, slot, None, kicked)),
                },
                // ChooseN: each target-bearing picked mode occupies one
                // cast-time slot in pick order — slot 0 = the first picked
                // mode that needs a target, slot 1 = the second, etc. This
                // mirrors the resolution-time slot assignment so a "choose
                // one or both" spell (Steal the Show) can take a player
                // target for one mode and a creature target for the other.
                Effect::ChooseN { picks, modes, .. } => {
                    let mut s = 0u8;
                    for &i in picks {
                        if let Some(m) = modes.get(i as usize)
                            && m.requires_target()
                        {
                            if s == slot {
                                return eff_find(m, 0, None, kicked);
                            }
                            s += 1;
                        }
                    }
                    // The definition's `picks` are only a default — real
                    // picks may be deferred to resolution. Fall back to the
                    // first mode that surfaces the slot so a submitted
                    // target is validated against *some* filter instead of
                    // none (Confluence cycle, Defend the Campus).
                    modes
                        .iter()
                        .find_map(|m| eff_find(m, slot.saturating_sub(s), None, kicked))
                }
                // Escalate: cast-time slot 0 validates against the base mode
                // (the cast-time `mode`), mirroring ChooseMode. Additional
                // escalate modes are chosen at resolution, so their later
                // slots aren't cast-validated (same approximation as ChooseN).
                Effect::Escalate { modes, .. } => match mode {
                    Some(m) if m < modes.len() => eff_find(&modes[m], slot, None, kicked),
                    _ => modes.iter().find_map(|m| eff_find(m, slot, None, kicked)),
                },
                // Spree slots belong to the chosen modes, which the single
                // `mode` field doesn't carry (a mode-agnostic filter would
                // reject a cast of any non-first mode): the cast validates
                // them through `spree_targets::chosen_mode_slot_filter`.
                Effect::Spree { .. } | Effect::Tiered { .. } => None,
                // ChooseModesCast: the plain single-mode cast path
                // (`CastSpell { mode }`) validates like ChooseMode; a
                // multi-mode `CastSpellSpree` cast validates its per-instance
                // targets at resolution (falling back to the first mode that
                // surfaces the slot, mirroring ChooseN).
                Effect::ChooseModesCast { modes, .. }
                | Effect::ChooseModesByPoints { modes, .. } => match mode {
                    Some(m) if m < modes.len() => eff_find(&modes[m], slot, None, kicked),
                    _ => modes.iter().find_map(|m| eff_find(m, slot, None, kicked)),
                },
                // See `primary_target_filter`'s note: the chooser is a slot
                // of its own and the body's is the fallback.
                Effect::MayDoBy { who, body, .. } => pref_find(who, slot)
                    .or_else(|| eff_find(body, slot, None, kicked)),
                Effect::Parley { then: body }
                | Effect::ExileTopPushingLuck { then: body, .. }
                | Effect::RevealAnyNumberFromHand { then: body, .. }
                | Effect::MayDo { body, .. }
                | Effect::CapTargetsAtX { body }
                | Effect::TargetsExactlyX { body }
                | Effect::RepeatWhileMay { body, .. }
                | Effect::OneSearch { body, .. }
                | Effect::CapTargetsAt { body, .. }
                | Effect::DamageThisWayExiles { body }
                | Effect::ForEachOpponentTarget { body }
                | Effect::ForEachPlayerTarget { body }
                | Effect::BindTargetSlot { body, .. }
                | Effect::BindTargetObjects { body, .. }
                | Effect::BindScratch { body, .. }
                | Effect::PickLetterThen { then: body, .. }
                | Effect::MayPayX { body, .. } | Effect::MayPayXTimes { body, .. } | Effect::MayPayXPlus { body, .. } | Effect::MayPayXOfColor { body, .. } | Effect::MayPayXUpTo { body, .. }
                | Effect::MayPay { body, .. } | Effect::MayPayValue { body, .. }
                | Effect::MaySacrifice { then: body, .. }
                | Effect::MaySacrificeSource { then: body, .. }
                | Effect::MayTap { then: body, .. }
                | Effect::MayDiscard { then: body, .. }
                | Effect::MayDiscardMatching { then: body, .. }
            | Effect::MayPayBy { body, .. } | Effect::PayAnyTime { unpaid: body, .. }
                | Effect::MayPayLife { body, .. } => eff_find(body, slot, mode, kicked),
                // Both run their chosen branch on the *outer* context, so the
                // branch's slots are the enclosing ability's and have to be
                // surfaced here (Dwarven Scorcher / Driller; Silent
                // Hallcreeper). `ChooseUnchosenMode` picks at resolution, so
                // every mode is searched — as `ChooseMode` does with no mode.
                Effect::AnyPlayerMayAccept { accepted, otherwise, .. } => {
                    eff_find(accepted, slot, mode, kicked)
                        .or_else(|| eff_find(otherwise, slot, mode, kicked))
                }
                Effect::ChooseUnchosenMode { modes }
                | Effect::ChooseUnchosenModeThisTurn { modes } | Effect::ChooseModeNotLastCombat { modes } => {
                    modes.iter().find_map(|m| eff_find(m, slot, None, kicked))
                }
                Effect::AnteTopOfLibrary { then, else_, .. } => then
                    .as_deref()
                    .and_then(|t| eff_find(t, slot, mode, kicked))
                    .or_else(|| {
                        else_.as_deref().and_then(|e| eff_find(e, slot, mode, kicked))
                    }),
                Effect::ExileThenBranchByController { what, theirs } => sel_find(what, slot)
                    .or_else(|| eff_find(theirs, slot, mode, kicked)),
                // Leaf effects whose selector had no arm at all: the slot was
                // declared, never surfaced, and the effect resolved against an
                // empty target list.
                Effect::AdjustBattleDefense { what }
                | Effect::BottomThenRevealUntilCreature { what }
                | Effect::CopyAbility { what, .. }
                | Effect::CopyBackupAbilityOn { what }
                | Effect::WordOfCommand { what }
                | Effect::GainAllActivatedAbilitiesOf { what, .. }
                | Effect::LockOrUnlockRoomDoor { what } => sel_find(what, slot),
                Effect::ExileFromHand { who, .. }
                | Effect::ExileFromHandLinked { who, .. }
                | Effect::ExileFromHandCopyCreature { who }
                | Effect::ManifestFromHand { who, .. } => {
                    sel_find(who, slot)
                }
                Effect::GrantProtectionFromColorsOf { what, of, .. } => {
                    sel_find(what, slot).or_else(|| sel_find(of, slot))
                }
                Effect::SwapBlockAssignments { a, b } => {
                    sel_find(a, slot).or_else(|| sel_find(b, slot))
                }
                // Halfdane / Sentinel: the only mention of the slot is inside
                // the `Value::PowerOf` / `ToughnessOf` the base P/T is set from.
                Effect::SetBasePT { what, power, toughness, .. }
                | Effect::SetBasePtLive { what, power, toughness, .. } => sel_find(what, slot)
                    .or_else(|| implicit_creature_for_slot(what, slot))
                    .or_else(|| val_find(power, slot))
                    .or_else(|| val_find(toughness, slot)),
                Effect::CollectEvidence { then, .. } | Effect::CollectEvidenceX { then } => {
                    eff_find(then, slot, mode, kicked)
                }
                Effect::IfRevealFromHand { then, else_, .. } => eff_find(then, slot, mode, kicked)
                    .or_else(|| eff_find(else_, slot, mode, kicked)),
                Effect::FlipCoin {
                    on_heads, on_tails, ..
                } => eff_find(on_heads, slot, mode, kicked)
                    .or_else(|| eff_find(on_tails, slot, mode, kicked)),
                Effect::FlipCoinsUntilLoseOrStop { tiers } => tiers
                    .iter()
                    .find_map(|(_, e)| eff_find(e, slot, mode, kicked)),
                Effect::RollDie { results, .. } => results
                    .iter()
                    .find_map(|(_, _, e)| eff_find(e, slot, mode, kicked)),
                Effect::DealDamage { to, amount }
                | Effect::EachControlledCreatureDealsDamage { to, amount }
                | Effect::DealDamageExcessToController { to, amount } => {
                    sel_find(to, slot).or_else(|| val_find(amount, slot))
                }
                Effect::MayExileSelfThen { body }
                | Effect::MayExileFromYourGraveyard { then: body, .. } => {
                    eff_find(body, slot, mode, kicked)
                }
                Effect::AttachAuraFromGraveyardTo { aura, host } => {
                    sel_find(aura, slot).or_else(|| sel_find(host, slot))
                }
                Effect::ExileAllCopiesOfTargetName { what }
                | Effect::ExileTokensSharingNameWith { what, .. }
                | Effect::DestroyAllSharingNameWith { what }
                | Effect::ExileAndReturnToOwner { what }
                | Effect::ExileAndReturnToOwnerTapped { what }
                | Effect::ExileAndReturnUnderYourControl { what }
                | Effect::ReselectAttackTarget { what, .. } => sel_find(what, slot),
                Effect::RedirectNextDamageBackAtSource { what, to } => {
                    sel_find(what, slot).or_else(|| sel_find(to, slot))
                }
                Effect::PreventTargetingDamageThisTurn { what }
                | Effect::RedirectSpellDamageToItsController { what }
                | Effect::TapAndHoldWhileSourceTapped { what }
                | Effect::ReplaceTargetLandManaWithColorless { what, .. } => sel_find(what, slot),
                Effect::DealDamageExcessTo { to, amount, excess_to, .. } => sel_find(to, slot)
                    .or_else(|| val_find(amount, slot))
                    .or_else(|| sel_find(excess_to, slot)),
                Effect::RadianceDamage { subject, amount }
                | Effect::SameNameDamage { subject, amount } => {
                    sel_find(subject, slot).or_else(|| val_find(amount, slot))
                }
                Effect::PayAnyEnergyDealDamage { to } => sel_find(to, slot),
                // Each of slots 0..max_targets carries the divide filter, so
                // the cast/auto-target machinery collects "up to N targets".
                Effect::DealDamageDivided {
                    filter,
                    max_targets,
                    ..
                }
                | Effect::PreventNextDamageDivided {
                    filter,
                    max_targets,
                    ..
                }
                | Effect::DealDamageDividedEvenly {
                    filter,
                    max_targets,
                    ..
                }
                | Effect::DistributeCounters {
                    filter,
                    max_targets,
                    ..
                } => {
                    if slot < *max_targets {
                        Some(filter)
                    } else {
                        None
                    }
                }
                // X targets — every slot carries the filter.
                Effect::DestroyTargetsPolymorph { filter } => Some(filter),
                Effect::SupportCounters {
                    filter,
                    max_targets,
                } => {
                    if slot < *max_targets {
                        Some(filter)
                    } else {
                        None
                    }
                }
                Effect::ApplyToTargets {
                    filter,
                    max_targets,
                    ..
                }
                | Effect::ReanimateTargetsForLife { filter, max_targets }
                | Effect::DeliverUntoEvil {
                    filter,
                    max_targets,
                    ..
                } => {
                    if slot < *max_targets {
                        Some(filter)
                    } else {
                        None
                    }
                }
                // Finale of Promise — slot 0 instant, slot 1 sorcery, each a
                // graveyard card of mana value X or less.
                Effect::FinaleOfPromise => match slot {
                    0 => Some(&FINALE_INSTANT_SLOT),
                    1 => Some(&FINALE_SORCERY_SLOT),
                    _ => None,
                },
                Effect::LookAtFaceDown { what: target }
                | Effect::TurnFaceDown { what: target }
                | Effect::TurnFaceDownAs { what: target, .. }
                | Effect::LookAtHand { who: target }
                | Effect::PreventNextDamage { target, .. }
                | Effect::PreventRandomEachTimeThisTurn { target, .. }
                | Effect::PreventNextCombatDamage { target, .. }
                | Effect::PreventNextDamageWithCounters { target, .. }
                | Effect::PreventNextDamageAndGainLife { target, .. }
                | Effect::PreventAllDamageThisTurn { target, .. }
                | Effect::PreventAllDamageThisTurnWithCounters { target, .. }
                | Effect::PreventAllDamageFromChosenColorThisTurn { target }
                | Effect::PreventDamageToAndByUntilYourNextTurn { target }
                | Effect::ReplaceNextDamageWithDestroy { target }
                | Effect::PreventAllCombatDamageInvolving { target, .. }
                | Effect::PreventCombatDamageToTargetThisTurn { target }
                | Effect::PreventCombatDamageByTargetThisTurn { target }
                | Effect::PreventCombatDamageExceptByTarget { target }
            | Effect::PreventAllDamageByTargetThisTurn { target } => sel_find(target, slot),
                Effect::PreventOpposingDamageThisTurnReflecting { target, reflect_to } => {
                    sel_find(target, slot).or_else(|| reflect_to.as_ref().and_then(|t| sel_find(t, slot)))
                }
                Effect::PreventAllDamageBetweenThisTurn { from, to }
                | Effect::RedirectAllDamageBetweenThisTurn { from, to, .. } => {
                    sel_find(from, slot).or_else(|| sel_find(to, slot))
                }
                Effect::TapOrUntap { what } => sel_find(what, slot),
                Effect::Vote { options, .. } | Effect::PlayerChoosesOne { options, .. } | Effect::ChooseAmongRandom { options, .. } => {
                    options.iter().find_map(|o| eff_find(&o.effect, slot, mode, kicked))
                }
                Effect::AtEndOfCombat { body } | Effect::AtNextTurnsUpkeep { body } => {
                    eff_find(body, slot, mode, kicked)
                }
                Effect::MayDoElse { body, else_, .. } => body
                    .target_filter_for_slot(slot)
                    .or_else(|| else_.target_filter_for_slot(slot)),
                Effect::PlayerChoosesNumber { who, max, then, .. } => sel_find(who, slot)
                    .or_else(|| val_find(max, slot))
                    .or_else(|| then.target_filter_for_slot(slot)),
                Effect::LifeBidding { then, .. }
                | Effect::ExileTopBatchesUntilLandLast { then, .. } => {
                    then.target_filter_for_slot(slot)
                }
                Effect::PutIntoLibraryBeneathTop { what, .. } => sel_find(what, slot),
                Effect::Fight { attacker, defender } => {
                    sel_find(attacker, slot).or_else(|| sel_find(defender, slot))
                }
                Effect::DealDamageToEachOther { first, second, .. } => {
                    sel_find(first, slot).or_else(|| sel_find(second, slot))
                }
                Effect::SwitchBlockers { first, second } => sel_find(first, slot).or_else(|| sel_find(second, slot)),
                Effect::SearchCombine { host, .. } => sel_find(host, slot),
                Effect::CombineWithHost { card, host } => sel_find(card, slot).or_else(|| sel_find(host, slot)),
                Effect::TapMatchingDealPowerAndTakeDivided { target, .. } => sel_find(target, slot),
                Effect::Planar(crate::effect::PlanarAct::PraiseHim { what }) => sel_find(what, slot),
                Effect::MustBlockTarget { blocker, attacker } => {
                    sel_find(blocker, slot).or_else(|| sel_find(attacker, slot))
                }
                Effect::MustAttackPlayerThisTurn { attacker, defender }
                | Effect::MustAttackPlayerFor { attacker, defender, .. } => {
                    sel_find(attacker, slot).or_else(|| sel_find(defender, slot))
                }
                // Two-slot effects whose slots carry their own filters:
                // Crooked Scales picks an opponent's creature and one of
                // yours, Phyrexian Splicer moves a keyword between two.
                Effect::CoinFlipDestroyLoop { win, lose, .. } => {
                    sel_find(win, slot).or_else(|| sel_find(lose, slot))
                }
                Effect::MoveChosenKeyword { from, to, .. } => {
                    sel_find(from, slot).or_else(|| sel_find(to, slot))
                }
                Effect::DealDamageEqualToPower { source, target } => {
                    sel_find(source, slot).or_else(|| sel_find(target, slot))
                }
                Effect::DealDamageFrom { source, to, .. } => {
                    sel_find(to, slot).or_else(|| sel_find(source, slot))
                }
                Effect::DealDamageEqualToPowerToEach {
                    source, targets, ..
                } => sel_find(source, slot).or_else(|| sel_find(targets, slot)),
                Effect::EachDealsDamageEqualToPower { dealers, target } => {
                    sel_find(dealers, slot).or_else(|| sel_find(target, slot))
                }
                Effect::EachDealsDamage { dealers, to, amount } => sel_find(dealers, slot)
                    .or_else(|| sel_find(to, slot))
                    .or_else(|| val_find(amount, slot)),
                Effect::ExchangeControl { a, b }
                | Effect::ExchangeSpellAndCreatureControl { a, b }
                | Effect::ExchangeTextBoxes { a, b, .. }
                | Effect::ExchangePower { a, b, .. }
                | Effect::WeldArtifacts { a, b } => {
                    sel_find(a, slot).or_else(|| sel_find(b, slot))
                }
                Effect::MoveCounters { from, to, .. } => {
                    sel_find(from, slot).or_else(|| sel_find(to, slot))
                }
                Effect::PutCountersOf { from, to } => sel_find(from, slot).or_else(|| sel_find(to, slot)),
                Effect::RedirectNextDamage { target, to, .. }
                | Effect::PreventNextDamageAndDeal { target, to, .. } => {
                    sel_find(target, slot).or_else(|| sel_find(to, slot))
                }
                Effect::PreventNextFromChosenSourceTo { what: to, .. }
                | Effect::PreventNextFromChosenSourceToTeam { to, .. }
                | Effect::ShieldTeamDealing { to, .. } => sel_find(to, slot),
                Effect::ExchangeControlChoosing { with, .. } => sel_find(with, slot),
                // `amount` may read a target's power (Soul's Grace gains life
                // equal to target creature's power).
                Effect::GainLife { who, amount } | Effect::LoseLife { who, amount } => {
                    sel_find(who, slot).or_else(|| val_find(amount, slot))
                }
                Effect::SearchUpToN { who, count, .. } => pref_find(who, slot).or_else(|| val_find(count, slot)),
                Effect::LoseHalfLife { who, .. }
                | Effect::LoseLifePerControlled { who, .. }
                | Effect::MillHalf { who, .. }
                | Effect::MillThenDrawPerType { who, .. }
                | Effect::DiscardHalf { who, .. }
                | Effect::SacrificeHalf { who, .. }
                | Effect::SacrificeAllButN { who, .. }
                | Effect::SacrificeOneOfEach { who, .. } => sel_find(who, slot),
                Effect::SetLifeTotal { who, .. } => sel_find(who, slot),
                Effect::LureCreaturesToSourceNextTurn { who, .. }
            | Effect::AttackIfAbleDuringTheirNextTurn { who }
            | Effect::AttackIfAbleThisTurn { who } => sel_find(who, slot),
                Effect::Drain { from, to, .. } | Effect::DrainLifeLost { from, to, .. } => {
                    sel_find(from, slot).or_else(|| sel_find(to, slot))
                }
                // `amount` may read a target's power/toughness (Soul's Majesty
                // draws equal to target creature's power).
                Effect::Draw { who, amount }
                | Effect::Mill { who, amount }
                | Effect::ExileTopOfLibrary { who, amount, .. } => {
                    sel_find(who, slot).or_else(|| val_find(amount, slot))
                }
                Effect::MillUntilLands { who, .. }
                | Effect::MillUntilMatching { who, .. }
                | Effect::MillTwoRepeatSharing { who, .. } => {
                    sel_find(who, slot)
                }
                Effect::ExileTopMintPerChosenColor { who, .. } => {
                    sel_find(who, slot).or_else(|| implicit_player_for_bare_player_slot(who, slot))
                }
                Effect::DestroyTargets { filter } => Some(filter),
                Effect::Discard { who, .. } => sel_find(who, slot),
                Effect::PlayerMayStampSourceTurn { who } => sel_find(who, slot),
                Effect::DiscardAnyNumber { who, .. } => sel_find(who, slot),
                Effect::DiscardChosen { from, .. }
                | Effect::DiscardChosenFromRevealed { from, .. }
                | Effect::ExileChosenFromHand { from, .. }
                | Effect::ExileChosenUntilSourceLeaves { from, .. }
                | Effect::ExileFromHandTaxed { from, .. } => sel_find(from, slot),
                Effect::BottomChosenFromHandAndDraw { from, .. }
                | Effect::TopChosenFromHand { from, .. } => sel_find(from, slot),
                Effect::SearchSplitOpponentChooses { opponent, .. } => sel_find(opponent, slot),
                Effect::RedirectSpellTargetToSelf { what } => sel_find(what, slot),
                Effect::DoubleDamageFromSourceThisTurn { what }
                | Effect::NextCombatDamageThisTurn { what, .. }
                | Effect::TripleCombatDamageToYourOpponentsUntilYourNextTurn { what } => sel_find(what, slot),
                Effect::CounterSpellDiscardSplicedNames { what } => sel_find(what, slot),
                Effect::ExchangeCreatureControlWith { who, .. } => sel_find(who, slot),
                Effect::RedirectYourDamageToChosen { what, .. }
                | Effect::BearYourCreaturesDamage { what }
                | Effect::RedirectYourCombatDamageToTarget { what }
                | Effect::PreventAllDamageFromTargetThisTurn { what, .. } => sel_find(what, slot),
                Effect::ExileSpellWithDelayCounters { what, .. } => sel_find(what, slot),
                Effect::RedirectNextDamageTo { what, to, .. } => {
                    sel_find(what, slot).or_else(|| sel_find(to, slot))
                }
                Effect::ExileUntilAnchorLeaves { what, anchor, .. } => {
                    sel_find(what, slot).or_else(|| sel_find(anchor, slot))
                }
                Effect::ManaClash { opponent } => sel_find(opponent, slot),
                // Variants that declare a target slot but had no arm here —
                // `requires_target` saw them, so the cast path asked for a
                // target and then resolved against an empty list.
                Effect::LicidAttach { host: what, .. }
                | Effect::AttachSourceTo { host: what, .. }
                | Effect::RemoveFromCombat { what }
                | Effect::SpellBecomesChosenColor { what, .. }
                | Effect::UnlockRoomDoor { what }
                | Effect::RevealRandomFromHand { who: what, .. }
                | Effect::TopTwoGraveyardOpponentSplits { who: what }
                | Effect::LoreChain { who: what, .. }
                | Effect::DrainPower { who: what }
                | Effect::CoffinExile { what, .. }
                | Effect::ReturnSourceWhenTargetLeaves { what }
                | Effect::GrantSuspendManaValueCounters { what }
                | Effect::DealDamageToTargetAndTypeSharers { what, .. } => sel_find(what, slot),
                Effect::ExchangeOwnership { a, b, .. } => {
                    sel_find(a, slot).or_else(|| sel_find(b, slot))
                }
                Effect::PreventNextDamageFromChosenSource { to, redirect_to, .. } => to
                    .as_ref()
                    .and_then(|t| sel_find(t, slot))
                    .or_else(|| redirect_to.as_ref().and_then(|t| sel_find(t, slot))),
                Effect::HauntCreature { what, .. } => sel_find(what, slot),
                Effect::PlayerMayPayLifeElse { else_, .. } => eff_find(else_, slot, mode, kicked),
                Effect::ReplaceYourNextDrawThisTurn { body, .. } => {
                    eff_find(body, slot, mode, kicked)
                }
                Effect::SetNoMaxHandSize { who } | Effect::NoMaxHandSizeUntilNextTurn { who } => sel_find(who, slot),
                Effect::SetMaxHandSize { who, .. } => sel_find(who, slot),
                Effect::Move { what, .. }
                | Effect::BottomInRandomOrder { what }
                | Effect::MoveChosen { from: what, .. } => sel_find(what, slot),
                Effect::Destroy { what }
                | Effect::DestroyAndRemember { what }
                | Effect::DestroyNoRegen { what }
                | Effect::ForgetCommanderDamage { what }
                | Effect::MakeCommander { what }
                | Effect::SpellBecomesCopyOf { what, .. }
                // `requires_target` reads these two too; the walks must agree.
                | Effect::SacrificeSelected { what }
                | Effect::SacrificePermanent { what }
                | Effect::Unattach { what }
                | Effect::ExileIfWouldDieThisTurn { what }
            | Effect::ExileIfWouldDieThisTurnLinked { what }
                | Effect::ExileIfLeavesBattlefield { what }
                | Effect::ExileIfLeavesBattlefieldThisTurn { what }
                | Effect::ExileLinkedTo { what, .. }
                | Effect::GrantDamageExilesVictimThisTurn { what }
                | Effect::GrantDamageDeniesRegenerationThisTurn { what }
                | Effect::WhenTargetLeavesBattlefieldThisTurn { what, .. }
                | Effect::WhenObjectDealsCombatDamageToPlayerThisTurn { what, .. }
                | Effect::GrantFlashbackThisTurn { what }
                | Effect::GrantJumpStartThisTurn { what }
                | Effect::GrantFlashbackWithCostThisTurn { what, .. }
                | Effect::GrantEscapeThisTurn { what, .. }
            | Effect::GrantEscapeWithCostThisTurn { what, .. }
                | Effect::GrantEmbalmThisTurn { what }
                | Effect::GrantEncoreThisTurn { what }
                | Effect::GrantMiracle { what, .. }
                | Effect::GrantMiracleReduced { what, .. }
                | Effect::Exile { what }
            | Effect::ReturnFaceDownAsForest { what }
            | Effect::CloakPileWithTop { what, .. }
            | Effect::PutFaceDownAsCyberman { what, .. }
                | Effect::ChangeSpellTarget { what }
                | Effect::ChangeSpellTargetAmong { what, .. }
                | Effect::CounterSpell { what }
                | Effect::CopySpellForEachOtherLegalTarget { what }
                | Effect::CasterCopiesSpellForEachOtherMatchingTarget { what, .. }
                | Effect::CounterSpellIfNameExiledWithSource { what }
                | Effect::CounterSpellExileSameNamed { what, .. }
                | Effect::CounterSpellExileMayPlayFree { what }
                | Effect::CounterSpellDrawIfUnderpaid { what }
                | Effect::CounterSpellToZone { what, .. }
                | Effect::MoveSpellToZone { what, .. }
                | Effect::CounterSpellExileNameLock { what }
                | Effect::ExileSpellLinked { what }
                | Effect::CounterAbility { what }
                | Effect::CounterSpellOrAbility { what }
                | Effect::CounterUnlessPaid { what, .. }
                | Effect::CounterUnless { what, .. }
                | Effect::MakeSpellUncounterable { what }
                | Effect::Suspect { what }
                | Effect::ClearSuspected { what }
                | Effect::ReplaceCreatureTypeText { what, .. } => sel_find(what, slot),
                Effect::SacrificeEachWhenOtherLeavesThisTurn { a, b } => sel_find(a, slot).or_else(|| sel_find(b, slot)),
                // `to: Target(n)` declares slot `n` as a player target — the
                // recipient's only mention (Risky Move's "that opponent gains
                // control of that creature").
                // A recipient read out of a selector (`ControllerOf(TargetFiltered
                // {..})`) carries its own filter — Crown of Doom's "target player
                // other than this artifact's owner".
                Effect::GainControl { what, to, .. } => sel_find(what, slot)
                    .or_else(|| to.as_ref().and_then(player_ref_selector).and_then(|s| sel_find(s, slot)))
                    .or_else(|| {
                    to.as_ref()
                        .is_some_and(|p| matches!(p, PlayerRef::Target(n) if *n == slot))
                        .then_some(&IMPLICIT_OPPONENT_TARGET)
                }),
                Effect::GainControlWhileSourceRemains { what }
                | Effect::GainControlWhileYouControlSource { what }
                | Effect::GainControlWhileSourceTapped { what } | Effect::GainControlWhileSourceTappedAndMatches { what, .. }
            | Effect::GainControlWhileYouControlSourceTapped { what }
                | Effect::GainControlWhileCounter { what, .. }
            | Effect::GainControlWhileMatches { what, .. }
            | Effect::GainControlWhileMonarch { what, .. }
                | Effect::GainKeywordsYourCreaturesHave { what, .. }
                    | Effect::GrantKeywordWhileSourceTapped { what, .. }
                    | Effect::DoubleTriggersWhileSourceTapped { what }
                | Effect::SacrificeThenRevealUntilSharedType { what }
                | Effect::ExileThenRevealUntilSharedType { what }
                | Effect::CounterAbilityAndDestroySource { what }
                | Effect::CounterAbilityAndStripSource { what }
            | Effect::CounterAbilityAndLockSource { what } => sel_find(what, slot),
                Effect::RevealLibraryNamedCountPunish { who, .. }
                | Effect::AlternatingExileFromHand { who } => sel_find(who, slot),
                Effect::ExileHandThenReclaimLinked => None,
                Effect::LookExileAnyNumberRestBack { who, .. }
                | Effect::PutTopOnBottom { who }
                | Effect::LookAtHandCastFree { who, .. } => sel_find(who, slot),
                Effect::MayReturnSharingPermanentType { with: what }
                | Effect::ChangeTargetOfAbility { what } => sel_find(what, slot),
                Effect::WishToLibrary { .. }
                | Effect::ChooseCombatThisTurn
                | Effect::ChooseBlocksThisTurn
                | Effect::ChooseBlocksThisCombat
                | Effect::SearchAndCastFree { .. }
                | Effect::FlickerHostWithAuras
                | Effect::SacrificeEnchantedForExtraCombat
                | Effect::WarpWorld { .. }
                | Effect::OverTheTop
                | Effect::SpellweaverVolute { .. }
                | Effect::ReturnSelfDeployBlocker
                | Effect::TokenUnlessOpponentLetsYouDraw { .. } => None,
                Effect::CopySpellForEachOtherLegalCreature { what, .. }
                | Effect::CopySpellTargeting { what, .. }
                | Effect::EyeOfTheStorm { what }
                | Effect::SearchOpponentLibraryForSameName { what }
                | Effect::GainControlAndReattachAura { what }
            | Effect::ReattachAura { what, .. }
                | Effect::BounceStealAttachmentsReattach { what }
                | Effect::AddMusicCounterGrantUpkeepToll { what }
                | Effect::RemoveFromCombatUnblocking { what }
            | Effect::RemoveBlockerThenReblock { what, .. } => sel_find(what, slot),
                Effect::ExileFromGraveyardBecomeCopy { what }
                | Effect::BecomeCopyOfExiledCard { what, .. }
                | Effect::ReturnSameNameFromAllGraveyards { what } => sel_find(what, slot),
                Effect::UnlessPlayerPays { then, .. } => eff_find(then, slot, mode, kicked),
                // Whirlpool Whelm's clash-won branch carries its target.
                Effect::ClashWithOpponent { on_win, on_lose, .. } => eff_find(on_win, slot, mode, kicked)
                    .or_else(|| on_lose.as_ref().and_then(|e| eff_find(e, slot, mode, kicked))),
                Effect::ExilePlayerGraveyard { who, .. }
                | Effect::ExileLibraryCardsNamedLikeExiledThisResolution { who, .. }
                | Effect::ExileHand { who }
                | Effect::ShuffleGraveyardCardsIntoLibrary { who, .. }
                | Effect::NameCardThenExileFromZones { who, .. }
                | Effect::ExileNamesakes { owner: who, .. }
                | Effect::RevealUntilFind { who, .. }
                | Effect::RevealUntilNFound { who, .. }
                | Effect::PutFromHandOntoBattlefield { who, .. }
                | Effect::RearrangeTop { who, .. }
                | Effect::LookTopArrangeTopOrBottom { who, .. }
                | Effect::OrderLibraryBottom { who, .. }
                | Effect::ShuffleHandsDrawSame { who }
                | Effect::ExileHandLinked { who }
                | Effect::ReturnLinkedExilesToHand { who }
                // The five `requires_target` started answering `true` for at
                // the hundred-and-fifteenth pass. A body that needs a target
                // and gives slot 0 no filter is offered `Any` — every
                // permanent and a player — which is what
                // `core_rules::target_walkers` fails on, and rightly: the two
                // walkers have to agree about which slots exist.
                | Effect::TopOfGraveyardToLibraryTop { who, .. }
                | Effect::LookTopMayPayLifeToBin { who, .. }
                | Effect::DiscardUnlessKind { who, .. }
                // "Target player searches their library and/or graveyard"
                // (Auditore Ambush's second mode).
                | Effect::SearchZones { who, .. }
                // "Target opponent loses all counters" (Suncleanser).
                | Effect::RemoveAllPlayerCounters { who }
                | Effect::RemoveAllRadCounters { who }
                // `requires_target` counts these (`player_has_target`); a slot
                // read through `ControllerOf(TargetFiltered)` carries its own
                // filter ("target opponent loses the game" — Mirrodin
                // Besieged).
                | Effect::WinGame { who }
                | Effect::LoseGame { who }
                // "Target player searches their library" — the slot rides
                // `who` (Scheming Symmetry's two target players).
                | Effect::Search { who, .. }
                // "Target opponent becomes the monarch" (Jared Carthalion,
                // Garland) reads its slot out of `ControllerOf(TargetFiltered)`.
                | Effect::BecomeMonarch { who }
                | Effect::CantBecomeMonarchThisTurn { who }
                // "Target player can't cast spells this turn" (Orim's Chant,
                // whose kicked half names no slot of its own).
                | Effect::SilencePlayersThisTurn { who }
                | Effect::SilencePlayersUntilTheirNextTurn { who }
                | Effect::NextDrawThisTurnBecomesImpulse { who }
                | Effect::YouAndPlayerChooseTheirPermanentsToSacrifice { who, .. } => pref_find(who, slot),
                // "Look at the top three cards of target player's library"
                // (Dimir Charm's third mode).
                Effect::LookTopKeepOneRestToGraveyard { who: Some(who), .. } => pref_find(who, slot),
                // "Target player scries / surveils / looks at the top N"
                // (Precognition, Bumi's second mode): `requires_target` counts
                // the player ref, so the slot must answer here too.
                Effect::Scry { who, amount }
                | Effect::Surveil { who, amount }
                | Effect::LookAtTop { who, amount } => pref_find(who, slot).or_else(|| val_find(amount, slot)),
                // CR 701.66a — earthbend targets a land you control; the
                // `primary_target_filter` arm's filter, so the two agree.
                Effect::ChefsKiss if slot == 0 => Some(&SINGLE_TARGET_SPELL),
                Effect::Earthbend { .. } if slot == 0 => Some(&EARTHBEND_TARGET),
                Effect::WaiveShroudForPlayerThisTurn { player } => {
                    pref_find(player, slot)
                }
                Effect::PlayersControlEachOthersNextTurn { first, second } => {
                    pref_find(first, slot).or_else(|| pref_find(second, slot))
                }
                Effect::ExileUpToNFromGraveyards { of, .. } => {
                    of.as_ref().and_then(|p| pref_find(p, slot))
                }
                Effect::PhaseOut { what, .. }
            | Effect::PhaseOutUntilYourNextTurnEnds { what }
            | Effect::UntargetableByYourOpponentsThisTurn { what }
                | Effect::GrantSuspend { what, .. }
            | Effect::Clockspin { what }
            | Effect::RestrictMayPlayToCasting { what }
            | Effect::SetCopiableNameAndTypes { what, .. }
            | Effect::SetCopiableCreatureTypes { what, .. }
                | Effect::ModularCounters { what }
                | Effect::BecomeBlocked { what }
                | Effect::RememberPermanentOnSource { what }
                | Effect::CantAttackThisTurn { what }
                | Effect::CombatDamageToPlayersBecomesDrawsThisTurn { what }
                | Effect::TurnFaceUpFree { what, .. }
                | Effect::OwnerShufflesInExilesTopPlaysOrCasts { what }
                | Effect::PutFaceDownOntoBattlefield { what, .. }
                | Effect::PutFaceDownAsNotedSpell { what, .. }
                | Effect::TokenCopyTappedAttacking { source: what }
                | Effect::Tap { what }
                | Effect::DistributeCountersAmong { what, .. }
                | Effect::SetSaddled { what }
                | Effect::TapAndUntapLock { what }
                | Effect::TapAndLockWhileSourcePresent { what, .. }
                | Effect::TapBlockedByAndSkipUntap { what }
                | Effect::Untap { what, .. } => {
                    sel_find(what, slot).or_else(|| implicit_player_for_slot(what, slot))
                }
                Effect::PumpPT { what, .. }
                | Effect::SwitchPT { what, .. }
                | Effect::DoublePower { what, .. } => {
                    sel_find(what, slot).or_else(|| implicit_creature_for_slot(what, slot))
                }
                Effect::BecomeCreature { what, .. } => sel_find(what, slot),
                Effect::AnimateAsCreature { what, .. } => sel_find(what, slot),
                Effect::SetBaseToughness { what, toughness: power, .. }
                | Effect::SetBasePower { what, power, .. } => {
                    sel_find(what, slot).or_else(|| val_find(power, slot))
                }
                Effect::GrantKeyword { what, .. }
                | Effect::GrantKeywordThroughControllersNextCombat { what, .. }
                | Effect::GrantKeywords { what, .. }
                | Effect::GrantProtectionFromChosenColor { what, .. }
                | Effect::GrantProtectionFromChosenColorOrColorless { what, .. }
                | Effect::GrantProtectionFromChosenCardType { what, .. }
                | Effect::GrantHexproofAndEvasionFromChosenColor { what, .. }
                | Effect::BecomeChosenColorWithHexproof { what, .. }
                | Effect::GainProtectionFromPlayer { what, .. }
                | Effect::CantBeBlockedByPlayer { what, .. }
                // `primary_target_filter` read these three and this walker did
                // not, so their filters were never checked at cast (Soltari
                // Guerrillas, Soul Sculptor, Excavator).
                | Effect::GrantSacrificedLandTypesLandwalk { what, .. }
                | Effect::SetCardTypesTo { what, .. }
            | Effect::SetCardTypesFor { what, .. }
                | Effect::AmendCopiableValues { what, .. }
                | Effect::AddCopiableStaticAbilities { what, .. }
                | Effect::BecomeFoodArtifact { what }
                | Effect::BecomeNamed { what, .. }
                | Effect::SpellEntersWithCounters { what, .. } => sel_find(what, slot),
                Effect::RedirectNextCombatDamageTo { what, to }
                | Effect::MayDealPowerThenNoCombatDamage { dealer: what, to } => {
                    sel_find(what, slot).or_else(|| sel_find(to, slot))
                }
                Effect::RedirectDamageToThisThisTurn { to } => sel_find(to, slot),
                Effect::AddCounter { what, .. }
                | Effect::AddCounterOfTriggerKind { what, .. }
                | Effect::RemoveCounter { what, .. } => sel_find(what, slot),
                Effect::RemoveAllCounters { what } | Effect::RemoveAnyCounter { what } => {
                    sel_find(what, slot)
                }
                Effect::RemoveCountersUpTo { what, .. } | Effect::RemoveAnyNumberOfCounters { what } => {
                    sel_find(what, slot)
                }
                Effect::AddKeywordCounter { what, .. }
                | Effect::RemoveKeywordCounter { what, .. }
                | Effect::AddRandomMissingCounter { what, .. } => sel_find(what, slot),
                Effect::BecomeBasicLand { what, .. }
                | Effect::LandsBecomeChosenBasicType { what, .. }
                | Effect::GainLandType { what, .. }
                | Effect::GainChosenBasicLandType { what, .. }
                | Effect::ResetCreature { what, .. } => sel_find(what, slot),
                Effect::RevealUntilLandDamage { to, .. }
                | Effect::RevealUntilNonlandDamage { to }
                | Effect::RevealUntilNonlandDamageToHand { to } => sel_find(to, slot),
                Effect::Attach { what, to }
                | Effect::AttachAnyNumberTo { what, to }
                | Effect::AttachDistinctToEach { what, to } => sel_find(what, slot).or_else(|| sel_find(to, slot)),
                Effect::KeywordAttach { to } => sel_find(to, slot),
                Effect::AttachEachToCreatureYouControl { what } => sel_find(what, slot),
                Effect::TargetPlayerThen { filter, then } => (slot == 0)
                    .then_some(filter)
                    .or_else(|| eff_find(then, slot, mode, kicked)),
                Effect::CreateTokenAttachedTo { target, .. }
                | Effect::CreateTokenAttachedToEach { target, .. }
                | Effect::ReturnDyingSubjectAttachmentsTo { host: target, .. }
                | Effect::AttachSourcesFormerEquipmentTo { host: target } => sel_find(target, slot),
                Effect::CopySpell { what, .. }
                | Effect::CopySpellWithRiders { what, .. }
                | Effect::CopySpellAsOneOne { what, .. }
                | Effect::CopySpellNotLegendary { what, .. }
                | Effect::CopySpellAddingTypes { what, .. }
                | Effect::Connive { what, .. }
                | Effect::CopySpellMayChooseTargets { what, .. }
                | Effect::CopySpellForPlayer { what, .. }
                | Effect::CopySpellUnlessPaid { what, .. }
                | Effect::CopySpellForEachOtherTarget { what }
                | Effect::ChooseNewTargetsForSpell { what }
                | Effect::GainControlOfSpell { what } => sel_find(what, slot),
                Effect::Sacrifice { who, .. } | Effect::SacrificeGreatestMV { who, .. } => {
                    sel_find(who, slot)
                }
                Effect::AddPoison { who, .. } => sel_find(who, slot),
                // Single-selector targeted effects (cast-time filter
                // enforcement, CR 115.1a/601.2c). Keep in sync with
                // `requires_target` / `primary_target_filter` — the
                // `targeted_effects_carry_slot_filters` test guards this set.
                Effect::Regenerate { what }
                | Effect::HealInsteadOfDestroyedThisTurn { what }
                | Effect::AdaptAsThoughNoCounters { what }
                | Effect::RegenerateThenGainControl { what }
                | Effect::CantBeRegeneratedThisTurn { what }
                | Effect::DamageToStands { what, .. }
                | Effect::ExileWithSource { what }
                | Effect::ExileSameNameAsTarget { what, .. }
                | Effect::ExileTaggedWithSource { what }
                | Effect::ExileLinked { what }
                | Effect::ExileOntoAttractionWithMidway { what }
                | Effect::ReassembleContraption { what }
                | Effect::ExileUntilSourceLeaves { what, .. }
                | Effect::ExileReturnAtYourNextUpkeep { what }
            | Effect::ExileReturnToOwnerNextEndStep { what, .. }
            | Effect::ExileReturnAtOwnersNextEndStep { what }
                | Effect::ExileReturnNextEndStep { what, .. }
                | Effect::Assimilate { what }
                | Effect::FlipUntilLossThenTokenCopies { what }
                | Effect::RemoveAllCountersDiscountNextSpell { what }
                | Effect::Goad { what }
                | Effect::LureTargetToSourceNextTurn { what }
                | Effect::GoadForTheGame { what }
                | Effect::Ungoad { what }
                | Effect::GoadWhile { what, .. }
            | Effect::ReturnSelfAttachedTo { host: what }
            | Effect::ReturnSelfTransformedAttachedTo { host: what }
                | Effect::Detain { what }
                | Effect::Provoke { what }
                | Effect::MustBlockSource { what, .. }
                | Effect::DestroyThenVictimControllersMakeToken { what, .. }
                | Effect::Transform { what }
                | Effect::Flip { what }
                | Effect::LoseAllAbilities { what, .. }
                | Effect::LoseKeyword { what, .. }
                | Effect::CantHaveKeywordThisTurn { what, .. }
                | Effect::LoseAllLandwalk { what, .. }
            | Effect::LoseProtectiveKeywords { what, .. }
                | Effect::SkipNextUntap { what }
                | Effect::SkipNextUntaps { what, .. }
                | Effect::GrantTriggeredAbility { what, .. }
                | Effect::WheneverDealtDamageThisTurn { what, .. }
                | Effect::GrantStateTrigger { what, .. }
                | Effect::GainStaticAbility { what, .. }
                | Effect::WatchCombatDamageUntilYourNextTurn { what, .. }
                | Effect::GainActivatedAbility { what, .. }
                | Effect::AddCardTypeIndefinitely { what, .. }
                | Effect::LoseCardTypeUntilEot { what, .. }
                | Effect::SetLoyalty { what, .. }
                | Effect::GrantLoyaltyTwiceThisTurn { what }
                | Effect::LoyaltyTwoMoreTimesThisTurn { what }
                | Effect::BecomeTreasure { what, .. }
                | Effect::AddCounterOfPresentKind { what }
                | Effect::AddCounterOfEachKindAmong { onto: what, .. }
                | Effect::AddCounterOfEachKindOn { what }
                | Effect::AddOrRemoveCounterOfEachKindOn { what }
                | Effect::AddMissingCounterKindFromYours { what }
                | Effect::ExileSameNameInvestigate { what }
                | Effect::BecomeChosenColor { what, .. }
                | Effect::BecomeChosenColors { what, .. }
                | Effect::BecomeChosenCreatureType { what, .. }
                | Effect::GainChosenCreatureType { what, .. }
                | Effect::BecomeColor { what, .. }
                | Effect::BecomeLegendary { what, .. }
            | Effect::ChangeSupertype { what, .. }
                | Effect::BecomeCreatureType { what, .. }
                | Effect::SwitchPowerToughness { what, .. }
                | Effect::AddCreatureTypes { what, .. }
                | Effect::CopyExceptionAddTypes { what, .. }
                | Effect::GainAllCreatureTypes { what, .. }
                | Effect::LoseCreatureType { what, .. }
                | Effect::ReplaceColorWord { what, .. }
                | Effect::ReplaceBasicLandType { what, .. }
                | Effect::GrantMayPlay { what, .. }
                | Effect::GrantMayPlayForLife { what, .. }
                | Effect::CastWithoutPayingImmediate { what, .. }
                | Effect::CastImmediateForLife { what, .. }
                | Effect::CastImmediateAnyManaType { what, .. }
                | Effect::CastCopyForCost { what, .. }
                | Effect::CastImmediatePayingExtra { what, .. }
                | Effect::DoubleCountersOnEach { what, .. }
                | Effect::DoubleAllCountersOn { what }
                | Effect::NameCreatureType { what }
                | Effect::NameCreatureTypeBy { what, .. }
                | Effect::NamePlaneswalkerType { what }
                | Effect::NameCard { what, .. }
                | Effect::NameCardAmongOpponentsHands { what, .. }
                | Effect::RememberNamedCard { what }
                | Effect::LockTargetNameUntilYourNextTurn { what }
                | Effect::Explore { who: what }
                | Effect::ExploreAfterScry { who: what } => sel_find(what, slot),
                Effect::CantBlockSourceThisTurn { target } => sel_find(target, slot),
                Effect::SearchSameNameAs { subject, .. } => sel_find(subject, slot),
                Effect::LandsDontUntapNextUntapStep { who }
                | Effect::ArtifactsDontUntapNextUntapStep { who }
                | Effect::CreaturesDontUntapNextUntapStep { who } => sel_find(who, slot),
                Effect::MoveAllCounters { from, to }
                | Effect::MoveAnyNumberOfCounters { from, to, .. }
                | Effect::MoveCounter { from, to, .. }
                | Effect::MoveOneCounter { from, to }
                | Effect::MoveOneOfEachAbsentKind { from, to }
                | Effect::CopyCountersOnto { from, to } => {
                    sel_find(from, slot).or_else(|| sel_find(to, slot))
                }
                Effect::BecomeCopyOf { what, source, .. }
                | Effect::BecomeCopyKeepingIdentity { what, source }
                | Effect::BecomeCopyKeepingColorAndThisAbility { what, source }
                | Effect::BecomeCopyKeepingName { what, source, .. }
                | Effect::BecomeCopyOfFor { what, source, .. } => {
                    sel_find(what, slot).or_else(|| sel_find(source, slot))
                }
                Effect::NextEntriesEnterAsCopy { of } => sel_find(of, slot),
                // The token RECEIVER ("target player creates ...",
                // Echocasting Symposium / Emeritus of Truce) is a player
                // slot alongside the copied source's own slot.
                Effect::CreateTokenCopyOf { who, source, .. } => {
                    sel_find(source, slot).or_else(|| pref_find(who, slot))
                }
                Effect::CreateToken { who, .. } => pref_find(who, slot),
                // Excise the Imperfect: "its controller incubates" reads the
                // spell's target through the receiver.
                Effect::Incubate { who, .. } => pref_find(who, slot),
                Effect::CreateTokenCopiesHasteSac { source, .. } => sel_find(source, slot),
                Effect::Endure { target, .. } => sel_find(target, slot),
                Effect::Perpetually { what, .. } => sel_find(what, slot),
                Effect::ExchangeBasePowerPerpetually { a, b } => sel_find(a, slot).or_else(|| sel_find(b, slot)),
                Effect::ForgePlaneswalker { from: what, .. } | Effect::LoseNonManaAbilities { what } => sel_find(what, slot),
                Effect::Conjure(c) => match &c.what {
                    crate::effect::Conjured::DuplicateOf(s) => sel_find(s, slot),
                    _ => pref_find(&c.who, slot),
                },
                Effect::Airbend { what } => sel_find(what, slot),
                Effect::LifeGainLockThisTurn { who }
                | Effect::LifeLockThisTurn { who }
                | Effect::PlayerHexproofThisTurn { who }
                | Effect::CantLoseLifeThisTurn { who }
                | Effect::LifeLockUntilNextTurn { who }
                | Effect::DistributeControlAmongOpponents { what: who }
                | Effect::GrantSpellsUncounterableThisTurn { who }
                | Effect::GrantCreatureSpellsUncounterableThisTurn { who }
                | Effect::GrantHexproofFromColorThisTurn { who, .. }
                | Effect::CantCastNoncreatureThisTurn { who }
                | Effect::CantCastNoncreatureUntilYourNextTurn { who } => sel_find(who, slot),
                Effect::ExchangeLifeTotals { a, b } | Effect::ExchangeCreaturesBetween { a, b } => {
                    sel_find(a, slot).or_else(|| sel_find(b, slot))
                }
                Effect::DoubleLife { who } => sel_find(who, slot),
                Effect::GrantChosenTypeLandwalk { what, .. }
                | Effect::BidLifeToCounterTargetSpell { what } => sel_find(what, slot),
                Effect::ChooseOneAmong { what, chooser, chosen, other }
                | Effect::ChooseSomeAmong { what, chooser, chosen, other, .. } => sel_find(what, slot)
                    .or_else(|| pref_find(chooser, slot))
                    .or_else(|| eff_find(chosen, slot, mode, kicked))
                    .or_else(|| eff_find(other, slot, mode, kicked)),
                Effect::ChoosePerManaValue { what, .. } => sel_find(what, slot),
                Effect::WithTargets { what, .. } => sel_find(what, slot),
                Effect::OpponentVetoesOne { what, .. } => sel_find(what, slot),
                Effect::SeparateIntoPiles { what, splitter, chooser, .. } => sel_find(what, slot)
                    .or_else(|| pref_find(splitter, slot))
                    .or_else(|| pref_find(chooser, slot)),
                // Wrappers that defer their target to an inner body.
                Effect::Forage { then } | Effect::Process { then, .. } => {
                    eff_find(then, slot, mode, kicked)
                }
                Effect::WithSacrificedPt { body, .. }
                | Effect::WithTappedPower { body, .. }
                | Effect::WithTreasureManaSpent { body, .. }
                | Effect::WithCountersRemovedAsCost { body, .. }
            | Effect::WithTriggerBatch { body, .. }
                | Effect::WithPaidCosts { body, .. }
                | Effect::WithCastDiscards { body, .. }
                | Effect::WithRevealedForCost { body, .. }
            | Effect::WithDiscardedForCost { body, .. }
            | Effect::IfDiscardedForCost { then: body, .. }
            | Effect::ExileFaceDown { body }
            | Effect::MayPickFromHand { body }
            | Effect::CopiesAreColor { body, .. }
            | Effect::Investigate { body }
                | Effect::OnYourNextSpellCastThisTurn { body }
                | Effect::OnYourNextExhaustActivationThisTurn { body }
                | Effect::OnYourNextAttackThisTurn { body }
                | Effect::OnYourNextInstantSorceryThisTurn { body }
                | Effect::OnYourNextSpellOfTypeThisTurn { body, .. }
                | Effect::OnYourNextSpellMatchingThisTurn { body, .. }
                | Effect::OnEachSpellYouCastUntilEndOfYourNextTurn { body }
                | Effect::OnYourNextNamedSpellThisTurn { body }
                | Effect::OptionalTargets { body, .. }
                | Effect::WithX { body, .. }
                | Effect::DamageCantBePrevented { body }
                | Effect::RepeatWhileClashWon { body }
                | Effect::IfTriggerDamageNoncombat { body }
                | Effect::WithRandomOpponent { body }
                | Effect::DelayUntil { body, .. } => eff_find(body, slot, mode, kicked),
                Effect::DelayUntilWithCapture { capture, body, .. } if sel_has_target(capture) => {
                    eff_find(body, slot, mode, kicked)
                }
                Effect::PayEnergy { then, .. }
                | Effect::PayEnergyValue { then, .. }
                | Effect::PayAnyEnergy { then } => eff_find(then, slot, mode, kicked),
                Effect::PayEnergyOrElse { otherwise, .. }
                | Effect::PayEnergyOrElseValue { otherwise, .. }
                | Effect::PayManaOrElse { otherwise, .. } => {
                    eff_find(otherwise, slot, mode, kicked)
                }
                Effect::Tribute { otherwise, .. } => eff_find(otherwise, slot, mode, kicked),
                Effect::TemptingOffer { body, .. } => eff_find(body, slot, mode, kicked),
                Effect::ForEachOpponent { body } => eff_find(body, slot, mode, kicked),
                Effect::JoinForces { body, .. } => eff_find(body, slot, mode, kicked),
                Effect::PlayersMayAccept { if_any, otherwise, .. } => {
                    eff_find(if_any, slot, mode, kicked)
                        .or_else(|| eff_find(otherwise, slot, mode, kicked))
                }
                Effect::Punisher {
                    chooser,
                    options,
                    otherwise,
                } => sel_find(chooser, slot)
                    .or_else(|| options.iter().find_map(|e| eff_find(e, slot, mode, kicked)))
                    .or_else(|| eff_find(otherwise, slot, mode, kicked)),
                Effect::NthResolutionThisTurn { branches } => branches
                    .iter()
                    .find_map(|e| eff_find(e, slot, mode, kicked)),
                Effect::SacrificeAnyNumber { per_each, .. } => {
                    eff_find(per_each, slot, mode, kicked)
                }
                // ── The wrappers `requires_target` descends into. ──────────
                // Each arm mirrors one in `requires_target`, a pairing
                // `audit_target_walkers.py` gates: a wrapper the census says
                // carries a target but this walk doesn't name declares a slot
                // whose filter the cast path can't find, and
                // `check_target_legality` then falls back to the restrictive
                // default. Latent (no catalog card nests a target under these
                // yet); ENGINE_BACKLOG rule 5c.
                Effect::FlipCoinBy { on_heads, on_tails, .. }
                | Effect::EachPlayerFlipsCoin { on_heads, on_tails, .. } => {
                    eff_find(on_heads, slot, mode, kicked)
                        .or_else(|| eff_find(on_tails, slot, mode, kicked))
                }
                Effect::FlipCoinsChooseCount {
                    per_win,
                    per_loss,
                    all_won,
                    ..
                } => eff_find(per_win, slot, mode, kicked)
                    .or_else(|| eff_find(per_loss, slot, mode, kicked))
                    .or_else(|| eff_find(all_won, slot, mode, kicked)),
                Effect::FlipUntilLoss { per_win } => eff_find(per_win, slot, mode, kicked),
                Effect::EachPlayerChoosesNumberHighestLoses { on_you_win, .. } => {
                    eff_find(on_you_win, slot, mode, kicked)
                }
                Effect::MayPayRepeatedly { body, .. }
                | Effect::AtNextEndStep { body }
                | Effect::AtYourNextUpkeep { body }
                | Effect::ChooseSector { body } => eff_find(body, slot, mode, kicked),
                Effect::PayPerCounterOrSacrifice { then, .. }
                | Effect::RevealUntilNonlandThen { then, .. }
                | Effect::ChooseCreatureTypeThen { then, .. }
                | Effect::EachPlayerChoosesCreatureTypeThen { then, .. }
                | Effect::ChooseOpponentThen { then }
                | Effect::ChooseOpponentLedBy { then, .. }
                | Effect::ChooseOpponentWithMostLifeThen { then }
                | Effect::ChoosePlayerWithLowestLifeThen { then }
                | Effect::RevealDrawnCardThenIf { then, .. }
                | Effect::AnyPlayerMayExileFromGraveyard { then, .. }
                | Effect::EachPlayerMayExileAnyNumberFromGraveyard { then } => {
                    eff_find(then, slot, mode, kicked)
                }
                Effect::LookTopMayBottomAllElse { then, else_, .. } => {
                    eff_find(then, slot, mode, kicked)
                        .or_else(|| eff_find(else_, slot, mode, kicked))
                }
                Effect::EscalatingThisTurn { modes } => modes
                    .iter()
                    .find_map(|e| eff_find(e, slot, mode, kicked)),
                // "Target player [does body]": `who` declares the slot.
                Effect::AsPlayer { who, body } => {
                    pref_find(who, slot).or_else(|| eff_find(body, slot, mode, kicked))
                }
                Effect::DiscardUnlessPutCardOnTop { who, then } => {
                    pref_find(who, slot)
                        .or_else(|| eff_find(then, slot, mode, kicked))
                }
                Effect::MayExileFromGraveyardElse { who, otherwise } => {
                    pref_find(who, slot)
                        .or_else(|| eff_find(otherwise, slot, mode, kicked))
                }
                Effect::RevealTopThenIf { who, then, else_, .. } => {
                    pref_find(who, slot)
                        .or_else(|| eff_find(then, slot, mode, kicked))
                        .or_else(|| {
                            else_
                                .as_ref()
                                .and_then(|e| eff_find(e, slot, mode, kicked))
                        })
                }
                Effect::VillainousChoice {
                    who,
                    option_a,
                    option_b,
                } => sel_find(who, slot)
                    .or_else(|| eff_find(option_a, slot, mode, kicked))
                    .or_else(|| eff_find(option_b, slot, mode, kicked)),
                // The unit variants whose whole shape is "target player / target
                // opponent <acts>": slot 0 is a player by construction, with no
                // field to read it off. `primary_target_filter` carries the same
                // two lists — a slot walk that answers `None` here lets the
                // ACTIVATION validator accept a target the enumerator never
                // offered (Lonis could be aimed at its own controller).
                Effect::NameCardTargetDiscardsOneOrYouDraw
                | Effect::NameCardTargetDiscardsMatching
                | Effect::NameCardExileMatchingAllZones
                    if slot == 0 =>
                {
                    Some(&IMPLICIT_PLAYER_TARGET)
                }
                Effect::LiarsPendulum
                | Effect::ReversalOfFortune
                | Effect::GuildFeud
                | Effect::FertileImagination { .. }
                | Effect::OpponentRevealsPickToBattlefield { .. }
                    if slot == 0 =>
                {
                    Some(&IMPLICIT_OPPONENT_TARGET)
                }
                _ => None,
            }
        }
        eff_find(self, slot, mode, kicked)
    }

    /// Mode-agnostic shorthand for `target_filter_for_slot_in_mode(slot, None)`.
    /// For modal effects, returns the first filter from any mode (legacy
    /// behaviour preserved for callers that don't yet thread mode info).
    pub fn target_filter_for_slot(&self, slot: u8) -> Option<&SelectionRequirement> {
        self.target_filter_for_slot_in_mode(slot, None)
    }

    /// How many consecutive target slots, from slot 0, this effect declares —
    /// where a fused split card's right half starts reading its targets
    /// (CR 702.102: the left half's slots come first).
    pub fn target_slot_count(&self) -> usize {
        (0..32u8).take_while(|&s| self.target_filter_for_slot(s).is_some()).count()
    }

    /// The member of an [`Effect::SlotGroups`] owning absolute `slot`, with
    /// the slot's index inside that member (each targeting member owns
    /// `target_slot_count` consecutive slots, at least one).
    pub fn slot_group_owner(groups: &[Effect], slot: u8) -> Option<(&Effect, u8)> {
        let mut first = 0u8;
        for m in groups.iter().filter(|m| m.requires_target()) {
            let k = m.target_slot_count().max(1) as u8;
            if slot < first.saturating_add(k) {
                return Some((m, slot - first));
            }
            first = first.saturating_add(k);
        }
        None
    }

    /// The number of targets the effect's multi-target instance requires
    /// (`ApplyToTargets.min_targets`), or `None` when the slot-bearing effect
    /// isn't an `ApplyToTargets` (slot 0 stays mandatory). Slot `n` is optional
    /// iff `n >= min_targets_in_mode(mode).unwrap_or(u8::MAX)`: "up to N"
    /// (`min_targets: 0`) may decline all, "one or two" (`1`) requires slot 0.
    /// Walks the same wrappers as `distinct_target_count`.
    pub fn min_targets_in_mode(&self, mode: Option<usize>) -> Option<u8> {
        match self {
            Effect::ApplyToTargets { min_targets, .. } => Some(*min_targets),
            // "up to four target cards" — every slot optional.
            Effect::DeliverUntoEvil { .. } | Effect::ReanimateTargetsForLife { .. } => Some(0),
            // "up to one instant and/or up to one sorcery" — both optional.
            Effect::FinaleOfPromise => Some(0),
            Effect::OptionalTargets { min, .. } => Some(*min),
            // "divided as you choose among any number of targets" — one target
            // is required, the rest are the caster's option (CR 115.3).
            Effect::DealDamageDivided { .. }
            | Effect::PreventNextDamageDivided { .. }
            | Effect::DealDamageDividedEvenly { .. }
            | Effect::DistributeCounters { .. } => Some(1),
            // CR 701.41a — support N is "each of **up to** N target
            // creatures": zero is a legal choice (Lead by Example with no
            // creature in play was uncastable).
            Effect::SupportCounters { .. } => Some(0),
            Effect::Seq(v) => v.iter().find_map(|e| e.min_targets_in_mode(None)),
            // The required slots run up to the first member with an optional
            // one; a member with no minimum of its own requires all its slots.
            Effect::SlotGroups(v) => {
                let mut min = 0u8;
                for m in v.iter().filter(|m| m.requires_target()) {
                    let k = m.target_slot_count().max(1) as u8;
                    match m.min_targets_in_mode(None) {
                        Some(n) if n < k => return Some(min.saturating_add(n)),
                        _ => min = min.saturating_add(k),
                    }
                }
                Some(min)
            }
            Effect::ChooseMode(modes) => match mode {
                Some(m) => modes.get(m).and_then(|e| e.min_targets_in_mode(None)),
                None => modes.iter().find_map(|e| e.min_targets_in_mode(None)),
            },
            Effect::MayDo { body, .. } | Effect::MayDoBy { body, .. }
            | Effect::CapTargetsAtX { body }
            | Effect::TargetsExactlyX { body }
            | Effect::RepeatWhileMay { body, .. }
            | Effect::OneSearch { body, .. }
            | Effect::CapTargetsAt { body, .. }
            | Effect::DamageThisWayExiles { body }
            | Effect::ForEachOpponentTarget { body }
            | Effect::ForEachPlayerTarget { body }
            | Effect::BindTargetSlot { body, .. }
            | Effect::BindTargetObjects { body, .. }
            | Effect::BindScratch { body, .. }
            | Effect::PickLetterThen { then: body, .. }
            | Effect::MayPayX { body, .. } | Effect::MayPayXTimes { body, .. } | Effect::MayPayXPlus { body, .. } | Effect::MayPayXOfColor { body, .. } | Effect::MayPayXUpTo { body, .. }
            | Effect::MayPay { body, .. } | Effect::MayPayValue { body, .. }
            | Effect::MayPayBy { body, .. } | Effect::PayAnyTime { unpaid: body, .. }
            | Effect::MaySacrifice { then: body, .. }
            | Effect::MaySacrificeSource { then: body, .. }
            | Effect::MayTap { then: body, .. }
            | Effect::MayDiscard { then: body, .. }
            | Effect::MayDiscardMatching { then: body, .. }
            | Effect::MayPayLife { body, .. } => body.min_targets_in_mode(mode),
            // Absolute-slot wrappers: Domineering Will's player slot 0 is
            // required, its body's `OptionalTargets` says the rest aren't.
            Effect::TargetPlayerThen { then: body, .. } => body.min_targets_in_mode(mode).map(|m| m.max(1)),
            Effect::CollectEvidence { then: body, .. } | Effect::CollectEvidenceX { then: body } => {
                body.min_targets_in_mode(mode)
            }
            // The target walkers read these delayed bodies' slots as the
            // spell's own, so their "up to one" is too (Ride the Avalanche,
            // Season of the Bold).
            Effect::OnYourNextSpellCastThisTurn { body }
            | Effect::OnYourNextExhaustActivationThisTurn { body }
            | Effect::OnYourNextAttackThisTurn { body }
            | Effect::OnYourNextInstantSorceryThisTurn { body }
            | Effect::OnYourNextSpellOfTypeThisTurn { body, .. }
            | Effect::OnYourNextSpellMatchingThisTurn { body, .. }
            | Effect::OnYourNextNamedSpellThisTurn { body, .. }
            | Effect::OnEachSpellCastThisTurn { body, .. }
            | Effect::OnEachSpellYouCastUntilEndOfYourNextTurn { body, .. }
            | Effect::OnAttackedUntilYourNextTurn { body, .. }
            | Effect::OnMatchingAttacksThisTurn { body, .. }
            | Effect::OnMatchingBlocksThisTurn { body, .. }
            | Effect::DelayUntil { body, .. }
            | Effect::AtEachCombatThisTurn { body, .. }
            | Effect::AtTheAddedCombat { body } => body.min_targets_in_mode(mode),
            Effect::DelayUntilWithCapture { capture, body, .. } if sel_has_target(capture) => {
                body.min_targets_in_mode(mode)
            }
            _ => None,
        }
    }

    /// True when the effect's slot-`slot` target pick may be declined by
    /// the chooser ("up to N targets" / "any number of targets").
    pub fn target_slot_optional(&self, slot: u8, mode: Option<usize>) -> bool {
        self.target_slot_optional_x(slot, mode, 0)
    }

    /// The amount a divided split / distribution shares out, at the root or
    /// in a `Seq` (whose members share the slots). Each target takes at least
    /// 1 (CR 601.2d), so a known amount caps the target count.
    pub fn divided_total(&self) -> Option<&crate::effect::Value> {
        match self {
            Effect::DealDamageDivided { total, .. }
            | Effect::PreventNextDamageDivided { total, .. }
            | Effect::DistributeCounters { total, .. } => Some(total),
            Effect::Seq(steps) => steps.iter().find_map(Effect::divided_total),
            _ => None,
        }
    }

    /// True when slot `slot` lies past an "X targets" / "up to X targets"
    /// wrapper's paid X, so the slot does not exist for this cast (Immoral
    /// Bargain's X, Pest Infestation's up to X) and no extra target is asked.
    pub fn slot_past_x_cap(&self, slot: u8, x: u32) -> bool {
        match self {
            Effect::TargetsExactlyX { .. } | Effect::CapTargetsAtX { .. } => u32::from(slot) >= x,
            // "Destroy X target …" (By Force, Heliod's Intervention, Indomitable
            // Creativity): every slot carries the filter, so X is the cap.
            Effect::DestroyTargets { .. } | Effect::DestroyTargetsPolymorph { .. } => u32::from(slot) >= x,
            // CR 601.2d — an X split "among any number of targets" gives each
            // at least 1, so X is the cap (Rolling Thunder, Fire Covenant).
            Effect::DealDamageDivided { total: crate::effect::Value::XFromCost, .. }
            | Effect::DistributeCounters { total: crate::effect::Value::XFromCost, .. } => u32::from(slot) >= x,
            // "N divided …; X instead if its madness cost was paid" (Avacyn's
            // Judgment): a paid X caps the targets, else the printed N.
            Effect::DealDamageDivided { total: crate::effect::Value::IfPred { pred, then, else_ }, .. }
                if matches!(**pred, crate::effect::Predicate::SpellWasMadness)
                    && matches!(**then, crate::effect::Value::XFromCost) =>
            {
                match **else_ {
                    crate::effect::Value::Const(n) if x == 0 => u32::from(slot) >= n.max(0) as u32,
                    _ => u32::from(slot) >= x,
                }
            }
            // "Destroy up to X target …" written as a cap on the paid X
            // (Klauth's Will): no slot prompt past the X-th.
            Effect::CapTargetsAt { amount: crate::effect::Value::XFromCost, .. } => u32::from(slot) >= x,
            // "Up to twice X target …" (Erebos's Intervention).
            Effect::CapTargetsAt { amount: crate::effect::Value::Times(a, k), .. }
                if matches!(**a, crate::effect::Value::XFromCost) =>
            {
                match **k {
                    crate::effect::Value::Const(k) => u32::from(slot) >= x.saturating_mul(k.max(0) as u32),
                    _ => false,
                }
            }
            Effect::Seq(steps) => steps.iter().any(|e| e.slot_past_x_cap(slot, x)),
            // Past every member's slots is past the cap too.
            Effect::SlotGroups(v) => Self::slot_group_owner(v, slot).is_none_or(|(m, rel)| m.slot_past_x_cap(rel, x)),
            // Modal and conditional wrappers answer for the bodies they may
            // run — Klauth's Will's commander `If` over `ChooseN` / `ChooseMode`.
            Effect::If { then, else_, .. } => then.slot_past_x_cap(slot, x) || else_.slot_past_x_cap(slot, x),
            Effect::ChooseN { modes, .. } | Effect::ChooseMode(modes) => {
                modes.iter().any(|e| e.slot_past_x_cap(slot, x))
            }
            _ => false,
        }
    }

    /// [`target_slot_optional`](Self::target_slot_optional) with the cast's /
    /// activation's paid {X}, so an `Effect::TargetsExactlyX` requires exactly
    /// that many slots (Synod Artificer). Callers with no X use the wrapper.
    pub fn target_slot_optional_x(&self, slot: u8, mode: Option<usize>, x: u32) -> bool {
        match self {
            Effect::TargetsExactlyX { .. } => u32::from(slot) >= x,
            Effect::MayDo { body, .. } | Effect::MayDoBy { body, .. }
            | Effect::CapTargetsAtX { body }
            | Effect::CapTargetsAt { body, .. }
            | Effect::DamageThisWayExiles { body }
            | Effect::ForEachOpponentTarget { body }
            | Effect::ForEachPlayerTarget { body }
            | Effect::BindTargetSlot { body, .. }
            | Effect::BindTargetObjects { body, .. }
            | Effect::BindScratch { body, .. }
            | Effect::PickLetterThen { then: body, .. }
            | Effect::MayPayX { body, .. } | Effect::MayPayXTimes { body, .. } | Effect::MayPayXPlus { body, .. } | Effect::MayPayXOfColor { body, .. } | Effect::MayPayXUpTo { body, .. }
            | Effect::MayPay { body, .. } | Effect::MayPayValue { body, .. }
            | Effect::MayPayBy { body, .. } | Effect::PayAnyTime { unpaid: body, .. }
            | Effect::MaySacrifice { then: body, .. }
            | Effect::MaySacrificeSource { then: body, .. }
            | Effect::MayTap { then: body, .. }
            | Effect::MayDiscard { then: body, .. }
            | Effect::MayDiscardMatching { then: body, .. }
            | Effect::MayPayLife { body, .. } => body.target_slot_optional_x(slot, mode, x),
            Effect::CollectEvidence { then: body, .. } | Effect::CollectEvidenceX { then: body } => {
                body.target_slot_optional_x(slot, mode, x)
            }
            Effect::TargetPlayerThen { then, .. } => slot > 0 && then.target_slot_optional_x(slot, mode, x),
            Effect::ChooseMode(modes) => match mode {
                Some(m) => modes
                    .get(m)
                    .is_some_and(|e| e.target_slot_optional_x(slot, None, x)),
                None => self
                    .min_targets_in_mode(mode)
                    .is_some_and(|min| slot >= min),
            },
            // Klauth's Will: "up to X target artifacts" behind a commander
            // `If` and a `ChooseN` — the slot is optional when a body it may
            // run says so (the slot prompt was mandatory, so a prompting seat
            // could never finish the cast).
            Effect::If { then, else_, .. } => {
                then.target_slot_optional_x(slot, mode, x) || else_.target_slot_optional_x(slot, mode, x)
            }
            Effect::ChooseN { modes, .. } => modes.iter().any(|e| e.target_slot_optional_x(slot, None, x)),
            Effect::SlotGroups(v) => {
                Self::slot_group_owner(v, slot).is_none_or(|(m, rel)| m.target_slot_optional_x(rel, None, x))
            }
            // The step that declares the slot decides (Waste Management's
            // `Seq[If { kicked, …, up to two }, tokens]`).
            Effect::Seq(steps)
                if self.min_targets_in_mode(mode).is_none()
                    || steps.iter().any(|e| matches!(e, Effect::SlotGroups(_))) =>
            {
                steps
                    .iter()
                    .find(|e| e.target_filter_for_slot_in_mode_kicked(slot, None, false).is_some())
                    .is_some_and(|e| e.target_slot_optional_x(slot, None, x))
            }
            _ => self
                .min_targets_in_mode(mode)
                .is_some_and(|min| slot >= min),
        }
    }

    /// "Choose any target, then choose another target for each time this spell
    /// was kicked" (Comet Storm): exactly one target more than its kicks.
    pub fn targets_one_plus_kicks(&self) -> bool {
        matches!(self, Effect::CapTargetsAt { amount: Value::Sum(v), .. }
            if matches!(v[..], [Value::Const(1), Value::TimesKicked]))
    }

    /// CR 601.2c — how many leading target slots a cast of this spell must
    /// fill: every declared slot up to the first one the caster may decline
    /// (or one past a paid {X} cap). `None` for a cast-time mode set
    /// (`ChooseN`, Spree, …), whose slots depend on the modes picked.
    pub fn required_target_slots(&self, mode: Option<usize>, x: u32, kicked: bool) -> Option<u8> {
        let mode_set = |e: &Effect| {
            matches!(
                e,
                Effect::ChooseN { .. }
                    | Effect::ChooseModesCast { .. }
                    | Effect::ChooseModesByPoints { .. }
                    | Effect::Spree { .. }
                    | Effect::Tiered { .. }
                    | Effect::Escalate { .. }
            )
        };
        if self.any_nested(&mode_set) {
            return None;
        }
        // A bare `Target(0)` declares no filter, so the slot count is one past
        // the last slot that does (Combat Tutorial's player, then its creature).
        let slots = (0..32u8)
            .rev()
            .find(|&s| self.target_filter_for_slot_in_mode_kicked(s, mode, kicked).is_some())
            .map_or(0, |s| s + 1);
        Some(
            (0..slots)
                .take_while(|&s| !self.target_slot_optional_x(s, mode, x) && !self.slot_past_x_cap(s, x))
                .count() as u8,
        )
    }

    /// CR 601.2c — true when this effect's targets are "one per opponent"
    /// (`Effect::ForEachOpponentTarget`), so no two may share a controller. The
    /// stricter sibling of [`Self::distinct_target_count`], walking the same
    /// wrappers.
    pub fn per_opponent_targets(&self, mode: Option<usize>) -> bool {
        match self {
            Effect::ForEachOpponentTarget { .. } | Effect::ForEachPlayerTarget { .. } => true,
            Effect::ChooseMode(modes) => match mode {
                Some(m) => modes.get(m).is_some_and(|e| e.per_opponent_targets(None)),
                None => modes.iter().any(|e| e.per_opponent_targets(None)),
            },
            // The same transparent wrappers `distinct_target_count` walks, and
            // a `Seq` because Omega's clause sits beside a once-only life gain.
            // Deliberately **not** `for_each_inner`: the cast path asks this of
            // every spell, and a whole-tree walk per cast is a hot-path cost
            // for a question eight cards ask.
            Effect::Seq(parts) | Effect::SlotGroups(parts) => parts.iter().any(|e| e.per_opponent_targets(mode)),
            Effect::MayDo { body, .. }
            | Effect::MayDoBy { body, .. }
            | Effect::CapTargetsAtX { body }
            | Effect::TargetsExactlyX { body }
            | Effect::RepeatWhileMay { body, .. }
            | Effect::OneSearch { body, .. }
            | Effect::CapTargetsAt { body, .. }
            | Effect::DamageThisWayExiles { body }
            | Effect::OptionalTargets { body, .. }
            | Effect::WithX { body, .. }
            | Effect::MayPayX { body, .. } | Effect::MayPayXTimes { body, .. } | Effect::MayPayXPlus { body, .. } | Effect::MayPayXOfColor { body, .. } | Effect::MayPayXUpTo { body, .. }
            | Effect::MayPay { body, .. } | Effect::MayPayValue { body, .. }
            | Effect::MayPayBy { body, .. } | Effect::PayAnyTime { unpaid: body, .. }
            | Effect::MaySacrifice { then: body, .. }
            | Effect::MaySacrificeSource { then: body, .. }
            | Effect::MayTap { then: body, .. }
            | Effect::MayDiscard { then: body, .. }
            | Effect::MayDiscardMatching { then: body, .. }
            | Effect::MayPayLife { body, .. } => body.per_opponent_targets(mode),
            _ => false,
        }
    }

    /// [`Self::per_opponent_targets`] for the "for each **player**" form
    /// (`Effect::ForEachPlayerTarget`): the target cap counts you too.
    pub fn per_player_targets(&self, mode: Option<usize>) -> bool {
        match self {
            Effect::ForEachPlayerTarget { .. } => true,
            Effect::ChooseMode(modes) => match mode {
                Some(m) => modes.get(m).is_some_and(|e| e.per_player_targets(None)),
                None => modes.iter().any(|e| e.per_player_targets(None)),
            },
            Effect::Seq(parts) | Effect::SlotGroups(parts) => parts.iter().any(|e| e.per_player_targets(mode)),
            Effect::MayDo { body, .. }
            | Effect::MayDoBy { body, .. }
            | Effect::CapTargetsAtX { body }
            | Effect::TargetsExactlyX { body }
            | Effect::RepeatWhileMay { body, .. }
            | Effect::OneSearch { body, .. }
            | Effect::CapTargetsAt { body, .. }
            | Effect::DamageThisWayExiles { body }
            | Effect::OptionalTargets { body, .. }
            | Effect::WithX { body, .. }
            | Effect::MayPayX { body, .. } | Effect::MayPayXTimes { body, .. } | Effect::MayPayXPlus { body, .. } | Effect::MayPayXOfColor { body, .. } | Effect::MayPayXUpTo { body, .. }
            | Effect::MayPay { body, .. } | Effect::MayPayValue { body, .. }
            | Effect::MayPayBy { body, .. } | Effect::PayAnyTime { unpaid: body, .. }
            | Effect::MaySacrifice { then: body, .. }
            | Effect::MaySacrificeSource { then: body, .. }
            | Effect::MayTap { then: body, .. }
            | Effect::MayDiscard { then: body, .. }
            | Effect::MayDiscardMatching { then: body, .. }
            | Effect::MayPayLife { body, .. } => body.per_player_targets(mode),
            _ => false,
        }
    }

    /// The slots `(first, len)` of the effect's one multi-target instance
    /// (CR 115.3: they name distinct objects): [`Self::distinct_target_count`]
    /// placed among an [`Effect::SlotGroups`]' consecutive groups, so Fiery
    /// Justice's divided damage may still hit the opponent its slot 0 named.
    pub fn distinct_target_range(&self, mode: Option<usize>) -> Option<(u8, u8)> {
        let v = match self {
            Effect::SlotGroups(v) => v,
            // The groups beside an untargeted rider (Loaming Shaman's shuffle).
            Effect::Seq(v) => return v.iter().find_map(|e| e.distinct_target_range(mode)),
            _ => return self.distinct_target_count(mode).map(|n| (0, n)),
        };
        let mut first = 0u8;
        for m in v.iter().filter(|m| m.requires_target()) {
            if let Some(n) = m.distinct_target_count(None) {
                return Some((first, n));
            }
            first = first.saturating_add(m.target_slot_count().max(1) as u8);
        }
        None
    }

    /// CR 115.3 — how many mutually distinct targets a single multi-target
    /// instance consumes (`DealDamageDivided`, `SupportCounters`): slots
    /// `0..N`, all different. `None` when the `target` clauses are separate
    /// instances (a `Seq` of single-target effects), where one object may fill
    /// each. Walks modal wrappers to find a chosen mode's effect.
    pub fn distinct_target_count(&self, mode: Option<usize>) -> Option<u8> {
        match self {
            Effect::DealDamageDivided { max_targets, .. }
            | Effect::PreventNextDamageDivided { max_targets, .. }
            | Effect::DealDamageDividedEvenly { max_targets, .. }
            | Effect::SupportCounters { max_targets, .. }
            | Effect::ApplyToTargets { max_targets, .. }
            | Effect::DeliverUntoEvil { max_targets, .. }
            | Effect::ReanimateTargetsForLife { max_targets, .. }
            | Effect::DistributeCounters { max_targets, .. } => Some(*max_targets),
            Effect::FinaleOfPromise => Some(2),
            // "Destroy X target …" is one instance of "target" (CR 115.3).
            Effect::DestroyTargets { .. } | Effect::DestroyTargetsPolymorph { .. } => Some(u8::MAX),
            Effect::ChooseMode(modes) => match mode {
                Some(m) => modes.get(m).and_then(|e| e.distinct_target_count(None)),
                None => modes.iter().find_map(|e| e.distinct_target_count(None)),
            },
            // A conditional body's instance is still one instance (Shower of
            // Coals' threshold `If` named one opponent three times).
            Effect::If { then, else_, .. } => {
                then.distinct_target_count(mode).or_else(|| else_.distinct_target_count(mode))
            }
            // CR 115.3 — a multi-target instance followed by an untargeted
            // rider ("exile any number of target players' graveyards. Draw a
            // card.") is still one instance: Stonespeaker Crystal and Wheel and
            // Deal named one player in all eight slots.
            Effect::Seq(v) => v.iter().find_map(|e| e.distinct_target_count(mode)),
            Effect::OptionalTargets { body, .. }
            | Effect::CollectEvidence { then: body, .. }
            | Effect::CollectEvidenceX { then: body }
            | Effect::PayEnergy { then: body, .. } => body.distinct_target_count(mode),
            Effect::MayDo { body, .. } | Effect::MayDoBy { body, .. }
            | Effect::CapTargetsAtX { body }
            | Effect::TargetsExactlyX { body }
            | Effect::RepeatWhileMay { body, .. }
            | Effect::OneSearch { body, .. }
            | Effect::CapTargetsAt { body, .. }
            | Effect::DamageThisWayExiles { body }
            | Effect::ForEachOpponentTarget { body }
            | Effect::ForEachPlayerTarget { body }
            | Effect::BindTargetSlot { body, .. }
            | Effect::BindTargetObjects { body, .. }
            | Effect::BindScratch { body, .. }
            | Effect::PickLetterThen { then: body, .. }
            | Effect::MayPayX { body, .. } | Effect::MayPayXTimes { body, .. } | Effect::MayPayXPlus { body, .. } | Effect::MayPayXOfColor { body, .. } | Effect::MayPayXUpTo { body, .. }
            | Effect::MayPay { body, .. } | Effect::MayPayValue { body, .. }
            | Effect::MayPayBy { body, .. } | Effect::PayAnyTime { unpaid: body, .. }
            | Effect::MaySacrifice { then: body, .. }
            | Effect::MaySacrificeSource { then: body, .. }
            | Effect::MayTap { then: body, .. }
            | Effect::MayDiscard { then: body, .. }
            | Effect::MayDiscardMatching { then: body, .. }
            | Effect::UnlessPlayerPays { then: body, .. }
            | Effect::MayPayLife { body, .. } => body.distinct_target_count(mode),
            _ => None,
        }
    }

    /// This effect with the asked seat written into the `who` field the arm
    /// re-derives it from. A suspending ask's continuation is the arm's own
    /// effect, and re-running it resolves `who` against a board the first pass
    /// already changed: in Ghost Quarter's `Seq[Destroy target land,
    /// MayDoBy{ControllerOf(Target(0)), …}]` the land is gone by then, so a
    /// `wants_ui` seat never got its search (ENGINE_BACKLOG's seventeenth
    /// find). A walker rather than per-arm patches, since thirteen arms share
    /// the shape.
    ///
    /// Called only from the `ask_seat_*` helpers' suspend branch, which clones
    /// the continuation anyway, so non-suspending asks pay nothing.
    ///
    /// Listed, not defaulted: an arm whose `who` is the asked seat belongs
    /// here; one that asks `ctx.controller` about another seat's stuff
    /// (`Fateseal`, `MoveChosen`, …) must not — pinning `who` would rewrite the
    /// victim. Nor one that asks two seats (`RevealFromHandExileChosen`: the
    /// second ask would pin the first's victim to the second asker). Nor a loop
    /// over `resolve_players`: one pinned seat would drop
    /// the others. `scripts/audit_seat_from_selector.py` reports asking arms
    /// still outside the list.
    pub fn with_asked_seat(&self, seat: usize) -> Effect {
        let mut out = self.clone();
        match &mut out {
            Effect::MayDoBy { who, .. }
            | Effect::MayPayBy { who, .. }
            | Effect::MayPayRepeatedly { who, .. }
            | Effect::PlayerMayPayLifeElse { who, .. }
            | Effect::Learn { who, .. }
            | Effect::AttackMandateNextTurn { who, .. }
            | Effect::UnlessPlayerPays { who, .. }
            | Effect::PutFromHandOntoBattlefield { who, .. }
            | Effect::SearchAnyNumber { who, .. }
            | Effect::RevealHandDiscardMatchingUnlessPayLife { who, .. }
            | Effect::UntapChosenPerCardInGraveyard { who, .. }
            | Effect::MayExileFromGraveyardElse { who, .. }
            | Effect::TradeSecrets { who, .. }
            | Effect::ExileUntilDuplicateName { who, .. }
            | Effect::DiscardUnlessKind { who, .. }
            | Effect::DiscardUnlessPutCardOnTop { who, .. }
            | Effect::ReturnDistinctManaValuesFromGraveyard { who, .. }
            | Effect::PlayerMayCastFromHandFree { who, .. }
            | Effect::RevealTopTakeOnePerCastType { who, .. }
            | Effect::ExileFromHandWithTimeCountersThenTick { who }
            | Effect::MayExileFromHandSuspended { who, .. }
            | Effect::ChooseOneAmong { chooser: who, .. }
            | Effect::ChooseSomeAmong { chooser: who, .. }
            | Effect::Populate { who }
            | Effect::RingTempts { who }
            | Effect::SacrificeAndRemember { who, .. } => *who = PlayerRef::Seat(seat),
            Effect::MustBlockSource { chooser: Some(who), .. } => *who = PlayerRef::Seat(seat),
            _ => {}
        }
        out
    }
}


// The target walkers `Effect::requires_target` shares with its siblings.
fn sel_has_target(s: &Selector) -> bool {
    if matches!(s, Selector::Target(_) | Selector::TargetFiltered { .. }) {
        return true;
    }
    let p = selector_parts(s);
    p.sels.iter().flatten().any(|i| sel_has_target(i))
        || p.who.is_some_and(player_has_target)
        || p.val.is_some_and(value_has_target)
}
fn player_has_target(p: &PlayerRef) -> bool {
    match p {
        PlayerRef::Target(_) => true,
        PlayerRef::OpponentOf(inner) => player_has_target(inner),
        // Every ref that reads a player *out of* a selector, from the
        // one list — see [`player_ref_selector`].
        _ => player_ref_selector(p).is_some_and(sel_has_target),
    }
}
fn value_has_target(v: &Value) -> bool {
    let p = value_parts(v);
    p.sel.is_some_and(sel_has_target)
        || p.who.is_some_and(player_has_target)
        || p.vals.iter().copied().flatten().chain(p.list).any(value_has_target)
        || p.pred.is_some_and(pred_has_target)
}
fn pred_has_target(p: &Predicate) -> bool {
    match p {
        Predicate::Not(q) => pred_has_target(q),
        Predicate::All(v) | Predicate::Any(v) => v.iter().any(pred_has_target),
        Predicate::SelectorExists(s) => sel_has_target(s),
        Predicate::SelectorCountAtLeast { sel, n } => {
            sel_has_target(sel) || value_has_target(n)
        }
        Predicate::ValueAtLeast(a, b)
        | Predicate::ValueAtMost(a, b)
        | Predicate::ValueEquals(a, b) => value_has_target(a) || value_has_target(b),
        Predicate::IsTurnOf(p) | Predicate::CanPlayLandNow(p) => player_has_target(p),
        Predicate::EntityMatches { what, .. } => sel_has_target(what),
        _ => false,
    }
}

impl crate::effect::TriggeredAbility {
    /// CR 702.165a — "when this creature enters, …" in [`Effect::is_backup`]'s shape.
    pub fn is_backup(&self) -> bool {
        self.event.kind == EventKind::EntersBattlefield
            && self.event.scope == EventScope::SelfSource
            && self.effect.is_backup()
    }
}

/// "`who`: `body`", or nothing for a body with no words.
fn said_of(who: &str, body: &Effect) -> String {
    let said = body.effect_short_text();
    if said.is_empty() { said } else { format!("{who}: {said}") }
}
